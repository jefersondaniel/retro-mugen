//! [`can_discover_network_interfaces`]: whether this host can list its network interfaces, which
//! the WebRTC connection needs to gather its local addresses.
//!
//! WebRTC lists them with the C library's `getifaddrs`, which Android's C library only has from
//! Android 7.0 (API 24). The program still supports Android 5.1 (API 22), where a library
//! that names a function its system lacks fails to load at all. So on Android this crate defines
//! `getifaddrs` and `freeifaddrs` itself, forwarding to the system's own when it has them; where
//! it has none, the transport cannot work and online play is not offered.

#[cfg(target_os = "android")]
#[path = "network_interfaces/android.rs"]
mod platform;

/// Whether this host can list its network interfaces, so that a peer connection can be made: on
/// every host but Android before 7.0. A host that can't should offer no online play.
pub fn can_discover_network_interfaces() -> bool {
    #[cfg(target_os = "android")]
    {
        platform::system_has_interface_listing()
    }
    #[cfg(not(target_os = "android"))]
    {
        true
    }
}
