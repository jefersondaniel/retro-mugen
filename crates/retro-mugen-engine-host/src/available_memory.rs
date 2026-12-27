//! [`available_memory`]: how much memory the device can give the game, where its system says.

/// What Linux and Android tell of the device's memory: a line for each figure.
#[cfg(any(target_os = "linux", target_os = "android"))]
const MEMORY_FILE: &str = "/proc/meminfo";

/// The figure of [`MEMORY_FILE`] for what programs can take before the system runs short: what is
/// free, and what the system can take back from its caches.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const AVAILABLE_KEY: &str = "MemAvailable:";

/// [`MEMORY_FILE`] counts in units it writes as `kB`, which are kibibytes.
#[cfg(any(target_os = "linux", target_os = "android", test))]
const BYTES_PER_UNIT: u64 = 1024;

/// The bytes of memory programs can take now. `None` on a system that isn't asked, as Windows,
/// macOS and browsers, or one that doesn't say.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub fn available_memory() -> Option<u64> {
    available_in(&std::fs::read_to_string(MEMORY_FILE).ok()?)
}

/// The bytes of memory programs can take now. `None` on a system that isn't asked, as Windows,
/// macOS and browsers, or one that doesn't say.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub fn available_memory() -> Option<u64> {
    None
}

/// The available memory a text in the format of `/proc/meminfo` tells, in bytes.
#[cfg(any(target_os = "linux", target_os = "android", test))]
fn available_in(text: &str) -> Option<u64> {
    let figure = text.lines().find_map(|line| line.strip_prefix(AVAILABLE_KEY))?;
    let units: u64 = figure.split_whitespace().next()?.parse().ok()?;
    units.checked_mul(BYTES_PER_UNIT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_available_memory_is_read_in_bytes() {
        let text = "MemTotal:         253952 kB\nMemFree:           20480 kB\nMemAvailable:     153600 kB\n";
        assert_eq!(available_in(text), Some(150 * 1024 * 1024));
    }

    #[test]
    fn a_system_that_doesnt_say_has_none() {
        assert_eq!(available_in(""), None);
        assert_eq!(available_in("MemFree: 20480 kB\n"), None, "kernels before 3.14");
        assert_eq!(available_in("MemAvailable: much\n"), None);
    }
}
