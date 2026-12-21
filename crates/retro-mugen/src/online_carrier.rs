//! [`OnlineCarrier`]: carries the game's transport desk ([`RetroMugenGame::online`]) to the network on a
//! host built with the `netplay` feature: what came is brought in at the start of each
//! frame, and what the game's update wrote is sent right after it, in the same frame. The game's
//! online clock is the host's, finer than a frame, and the game is told when the transport brought
//! things in, so that the time a datagram waits in the program counts as held in the echo of its
//! clock.
//!
//! The host may name the online service in place of `mugen.cfg`'s `[Online] Service`: on a
//! native host the environment variable `RETRO_MUGEN_ONLINE_SERVICE`, on the web the page's
//! `online` query parameter (`index.html?online=wss://example.org`). The transport is made once the
//! game names a service, which, without the host's, is only once `mugen.cfg` has loaded. A host
//! built without the feature tells the game it carries nothing, so the title offers no online
//! play.

use engine::prelude::*;
use retro_mugen_game::RetroMugenGame;

/// Carries [`RetroMugenGame::online`], or, built without the `netplay` feature, nothing.
pub(crate) struct OnlineCarrier {
    /// Made once the game names a service.
    #[cfg(feature = "netplay")]
    transport: Option<netplay_transport::NetplayTransport>,
    /// Whether this host can make a peer connection: when it can't, no transport is ever made.
    #[cfg(feature = "netplay")]
    available: bool,
}

#[cfg(feature = "netplay")]
impl OnlineCarrier {
    /// Tells `game`, before its first frame, whether the host carries its desk, and the service
    /// the host names, if it names one: the title's items are chosen as it loads. A host that
    /// can't list its network interfaces (Android before 7.0) carries nothing.
    pub(crate) fn new(game: &mut RetroMugenGame) -> Self {
        let available = netplay_transport::can_discover_network_interfaces();
        engine::log::info!("online play can list network interfaces: {available}");
        game.set_online_service(host_service());
        game.set_online_transport_available(available);
        game.set_online_clock(Box::new(crate::host_clock::HostClock::new()));
        Self {
            transport: None,
            available,
        }
    }

    /// Takes what the game asked of the network and brings back what came, without waiting. It
    /// is called every frame, the frames that run no tick, load or wait for uploads included,
    /// so that sockets keep draining and the transport's deadlines keep their time.
    pub(crate) fn carry(&mut self, game: &mut RetroMugenGame, time: FrameTime) {
        if !self.available {
            return;
        }
        if self.transport.is_none() {
            let Some(service) = game.online_service() else {
                return;
            };
            engine::log::info!("online play goes through {service}");
            self.transport = Some(netplay_transport::NetplayTransport::new(service));
        }
        if let Some(transport) = &mut self.transport {
            transport.carry(&mut game.online, transport_milliseconds(time));
            if let Some(note) = transport.take_seat_note() {
                match &note.relay {
                    Some(relay) => engine::log::info!("online play: seated, with the relay {relay}"),
                    None => engine::log::info!("online play: seated, with no relay"),
                }
                if note.ice_servers.is_empty() {
                    engine::log::info!(
                        "online play: no ICE server: the peer connection tries with its own addresses only"
                    );
                } else {
                    engine::log::info!("online play: ICE servers {}", note.ice_servers.join(", "));
                }
                if note.unusable_ice_servers > 0 {
                    engine::log::warn!(
                        "online play: {} of the seat's ICE servers were malformed and left out",
                        note.unusable_ice_servers
                    );
                }
                if let Some(refusal) = &note.browser_refusal {
                    engine::log::warn!(
                        "online play: the browser refused the seat's ICE servers, which were left out: {refusal}"
                    );
                }
            }
            game.online_transport_carried();
        }
    }

    /// Sends what the game's update just wrote, so that it leaves in this frame and not at the
    /// next [`carry`](Self::carry). Called after the update, on the frames that run it.
    pub(crate) fn send(&mut self, game: &mut RetroMugenGame, time: FrameTime) {
        if let Some(transport) = &mut self.transport {
            transport.send(&mut game.online, transport_milliseconds(time));
        }
    }
}

/// The time the transport's deadlines are measured on: the engine's monotonic clock, as `Instant`
/// panics in a browser.
#[cfg(feature = "netplay")]
fn transport_milliseconds(time: FrameTime) -> u64 {
    u64::try_from(time.elapsed().as_millis()).unwrap_or(u64::MAX)
}

#[cfg(not(feature = "netplay"))]
impl OnlineCarrier {
    /// Tells `game` that this host carries no transport, so its title offers no online play.
    pub(crate) fn new(game: &mut RetroMugenGame) -> Self {
        game.set_online_transport_available(false);
        Self {}
    }

    pub(crate) fn carry(&mut self, _game: &mut RetroMugenGame, _time: FrameTime) {}

    pub(crate) fn send(&mut self, _game: &mut RetroMugenGame, _time: FrameTime) {}
}

/// The environment variable a native host's service is named in.
#[cfg(all(feature = "netplay", not(target_arch = "wasm32")))]
const SERVICE_VARIABLE: &str = "RETRO_MUGEN_ONLINE_SERVICE";

/// The service the environment names, when it names one.
#[cfg(all(feature = "netplay", not(target_arch = "wasm32")))]
fn host_service() -> Option<String> {
    std::env::var(SERVICE_VARIABLE)
        .ok()
        .filter(|service| !service.is_empty())
}

/// The query parameter of the page's address a web host's service is named in.
#[cfg(all(feature = "netplay", target_arch = "wasm32"))]
const SERVICE_PARAMETER: &str = "online";

/// The service the page's address names, when it names one.
#[cfg(all(feature = "netplay", target_arch = "wasm32"))]
fn host_service() -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let parameters = web_sys::UrlSearchParams::new_with_str(&search).ok()?;
    parameters.get(SERVICE_PARAMETER).filter(|service| !service.is_empty())
}
