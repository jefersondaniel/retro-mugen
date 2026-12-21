//! [`HashingAllowance`]: how many bytes one poll hashes, so working a manifest out never takes a
//! frame's time on a slow device.

/// The bytes one poll hashes at most, but for a file larger than that, which is hashed alone.
/// Inferred, not measured: SHA-256 in plain Rust runs at a few tens of megabytes a second on a
/// Cortex-A7, which puts this around ten milliseconds there. A stock character's text files are
/// about 300 KB together.
pub const BYTES_HASHED_PER_POLL: usize = 256 * 1024;

/// What is left of one poll's allowance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct HashingAllowance {
    remaining: usize,
    /// Whether anything was hashed in this poll: the first file always is, however large.
    hashed_any: bool,
}

impl HashingAllowance {
    pub(crate) fn per_poll() -> Self {
        Self {
            remaining: BYTES_HASHED_PER_POLL,
            hashed_any: false,
        }
    }

    /// Whether a file of `bytes` may be hashed now, and if so counts it.
    pub(crate) fn take(&mut self, bytes: usize) -> bool {
        if self.hashed_any && bytes > self.remaining {
            return false;
        }
        self.remaining = self.remaining.saturating_sub(bytes);
        self.hashed_any = true;
        true
    }
}
