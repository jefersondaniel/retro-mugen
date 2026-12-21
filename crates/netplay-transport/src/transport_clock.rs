//! [`TransportClock`]: the transport's own clock, for the times its connection log gives. The
//! signalling runs in matchbox's loop, away from the host's clock, so it reads this one. Natively
//! it is `Instant`; a browser has none (`Instant` panics there), so there it is the page's
//! `performance.now()`, as the program's own clock for its logs is
//! (`crates/retro-mugen/src/host_clock.rs`).

/// A monotonic clock in milliseconds from when it was made.
#[derive(Debug)]
pub(crate) struct TransportClock {
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
    /// The page's clock when this one was made, in milliseconds since the page began.
    #[cfg(target_arch = "wasm32")]
    started: f64,
}

impl TransportClock {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            started: std::time::Instant::now(),
            #[cfg(target_arch = "wasm32")]
            started: page_milliseconds(),
        }
    }

    /// Milliseconds since the clock was made.
    pub(crate) fn now_milliseconds(&self) -> u64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
        }
        #[cfg(target_arch = "wasm32")]
        {
            (page_milliseconds() - self.started).max(0.0) as u64
        }
    }
}

/// The page's `performance.now()`, or 0 where the page has none. Read afresh each time: the clock
/// is shared with matchbox's loop, which a JavaScript handle could not be.
#[cfg(target_arch = "wasm32")]
fn page_milliseconds() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}
