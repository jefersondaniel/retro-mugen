//! Faults in the operator's configuration, logged once per isolate rather than on every request
//! that meets them: the Worker's observability is off, and a log line per seat would tell nothing
//! new. No message quotes a configured value.

use std::sync::atomic::{AtomicBool, Ordering};
use worker::console_log;

/// Whether this is the first time `logged` is asked about, marking it asked.
fn first_time(logged: &AtomicBool) -> bool {
    !logged.swap(true, Ordering::Relaxed)
}

/// Logs `message` the first time `logged` is asked about in this isolate.
pub fn log_once(logged: &AtomicBool, message: &str) {
    if first_time(logged) {
        console_log!("{message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fault_is_reported_the_first_time_only() {
        let logged = AtomicBool::new(false);
        assert!(first_time(&logged));
        assert!(!first_time(&logged));
        assert!(!first_time(&logged));
    }
}
