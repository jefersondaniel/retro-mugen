//! The service's limits, which keep one client from costing the free plan's allowance.

use std::time::Duration;

/// The longest text frame a client may send, in bytes. The biggest signalling message, an SDP offer
/// with its ICE candidates, is a few kilobytes.
pub const LARGEST_TEXT_FRAME: usize = 16 * 1024;

/// The most players one queue holds waiting.
pub const QUEUE_CAPACITY: usize = 512;

/// A room is deleted this long after it was made, whatever is happening in it.
pub const ROOM_LIFETIME: Duration = Duration::from_secs(2 * 60 * 60);

/// How many fresh codes a new room tries before the service gives up as busy. With a million codes,
/// failing this many times in a row means the rooms are nearly all taken.
pub const ROOM_CODE_ATTEMPTS: u32 = 8;
