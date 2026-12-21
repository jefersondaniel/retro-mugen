//! [`MessageLoop`]: runs matchbox's message loop, which hands what the transport sends to the data
//! channels.
//!
//! On native the loop has a thread of its own, and a packet the transport sends is on its way at
//! once. In a browser the loop is a task of the page, and a task runs only once the page's frame
//! callback has returned: a datagram the game's update wrote would wait for the frame to be drawn
//! first (5 ms a frame measured with a software renderer). So the transport can also
//! [`run it now`](MessageLoop::run_now), right after it sent: the loop is polled there with the
//! waker of its task, so that whatever wakes it later still finds its task.

use matchbox_socket::MessageLoopFuture;

#[cfg(not(target_arch = "wasm32"))]
const MESSAGE_LOOP_THREAD_NAME: &str = "online-transport-peer";

/// A started message loop. Dropping it leaves the loop running until the socket closes.
pub(crate) struct MessageLoop {
    #[cfg(target_arch = "wasm32")]
    shared: std::rc::Rc<std::cell::RefCell<browser::SharedLoop>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl MessageLoop {
    pub(crate) fn start(message_loop: MessageLoopFuture) -> Self {
        // matchbox's timers and sockets have threads of their own, so a plain executor is enough.
        // A thread that cannot start drops the loop, which closes the socket: polling then reports
        // it.
        let _ = std::thread::Builder::new()
            .name(MESSAGE_LOOP_THREAD_NAME.into())
            .spawn(move || futures::executor::block_on(message_loop));
        Self {}
    }

    /// Nothing to do: the loop's thread takes what was sent as it comes.
    pub(crate) fn run_now(&self) {}
}

#[cfg(target_arch = "wasm32")]
impl MessageLoop {
    pub(crate) fn start(message_loop: MessageLoopFuture) -> Self {
        let shared = std::rc::Rc::new(std::cell::RefCell::new(browser::SharedLoop {
            future: Some(message_loop),
            waker: None,
        }));
        wasm_bindgen_futures::spawn_local(browser::LoopTask { shared: shared.clone() });
        Self { shared }
    }

    /// Lets the loop take what was just sent, before the page's frame callback returns. Before
    /// its task first ran, and once it ended, there is nothing to do.
    pub(crate) fn run_now(&self) {
        browser::run_now(&self.shared);
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use std::cell::RefCell;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::Rc;
    use std::task::{Context, Poll, Waker};

    use matchbox_socket::MessageLoopFuture;

    /// The loop, polled by its task and by [`run_now`].
    pub(super) struct SharedLoop {
        /// None once it ended.
        pub(super) future: Option<MessageLoopFuture>,
        /// The waker of the task that runs it, once the task first ran.
        pub(super) waker: Option<Waker>,
    }

    impl SharedLoop {
        /// Polls the loop with `context`; true once it ended.
        fn poll_with(&mut self, context: &mut Context<'_>) -> bool {
            let Some(future) = &mut self.future else {
                return true;
            };
            if future.as_mut().poll(context).is_ready() {
                self.future = None;
                return true;
            }
            false
        }
    }

    /// The page's task for the loop.
    pub(super) struct LoopTask {
        pub(super) shared: Rc<RefCell<SharedLoop>>,
    }

    impl Future for LoopTask {
        type Output = ();

        fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
            let mut shared = self.shared.borrow_mut();
            if !shared
                .waker
                .as_ref()
                .is_some_and(|waker| waker.will_wake(context.waker()))
            {
                shared.waker = Some(context.waker().clone());
            }
            if shared.poll_with(context) {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        }
    }

    pub(super) fn run_now(shared: &Rc<RefCell<SharedLoop>>) {
        // Never while its task polls it: the page runs one thing at a time, so this is only a
        // guard.
        let Ok(mut shared) = shared.try_borrow_mut() else {
            return;
        };
        // Taken out and put back, not cloned: nothing is counted or allocated a frame.
        let Some(waker) = shared.waker.take() else {
            return;
        };
        let ended = shared.poll_with(&mut Context::from_waker(&waker));
        if ended {
            // The task finds it ended and ends too.
            waker.wake_by_ref();
        }
        shared.waker = Some(waker);
    }
}
