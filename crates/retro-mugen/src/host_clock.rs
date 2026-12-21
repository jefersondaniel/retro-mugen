//! [`HostClock`]: how long something takes on this host, finer than a frame, for the lines online
//! play logs. Natively it is `Instant`; a browser has none (`Instant` panics there), so there it is
//! the page's `performance.now()`. Online play's clock follows it too, so that it moves within a
//! frame (see [`retro_mugen_game::online::OnlineClock`]).

/// A monotonic clock in microseconds from when it was made.
pub(crate) struct HostClock {
    #[cfg(not(target_arch = "wasm32"))]
    started: std::time::Instant,
    /// The page's clock; none where the page has no `performance`, and then every time is 0.
    #[cfg(target_arch = "wasm32")]
    performance: Option<web_sys::Performance>,
}

#[cfg(target_arch = "wasm32")]
const MICROSECONDS_PER_MILLISECOND: f64 = 1_000.0;

impl HostClock {
    pub(crate) fn new() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            started: std::time::Instant::now(),
            #[cfg(target_arch = "wasm32")]
            performance: web_sys::window().and_then(|window| window.performance()),
        }
    }

    /// Microseconds since the clock was made.
    pub(crate) fn now_microseconds(&self) -> u64 {
        #[cfg(not(target_arch = "wasm32"))]
        {
            u64::try_from(self.started.elapsed().as_micros()).unwrap_or(u64::MAX)
        }
        #[cfg(target_arch = "wasm32")]
        {
            // Milliseconds since the page began, with a fraction.
            let milliseconds = self.performance.as_ref().map_or(0.0, web_sys::Performance::now);
            (milliseconds * MICROSECONDS_PER_MILLISECOND) as u64
        }
    }
}

impl retro_mugen_game::online::OnlineClock for HostClock {
    fn now(&self) -> std::time::Duration {
        std::time::Duration::from_micros(self.now_microseconds())
    }
}
