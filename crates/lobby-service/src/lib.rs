//! The online service of retro-mugen: one Worker and two Durable Object classes.
//!
//! - `routes`: the Worker's entry, which reads a request's path and hands it on.
//! - [`Room`]: one per invite code; the match key, two seat tokens and the WebRTC signalling.
//! - [`Matchmaker`]: one per match key; the players waiting for a quick match, paired by the rule
//!   of `queue_pairing`.
//! - `relay_provider`: the service a seat's TURN relay is asked of, when one is configured;
//!   the lobby runs no relay and holds no relay secret.
//! - `request_limits`: how often one address may enter a queue, make an invite or join a room.
//!
//! The service introduces peers and never sees a button. It keeps no address and logs nothing
//! about a request: with a relay provider, a player's address goes to the provider alone, and a
//! queue keeps only the token the provider answers for it.

mod address_key;
mod close_codes;
mod configuration_faults;
mod ice_servers;
mod limits;
mod lobby_socket;
mod matchmaker;
mod player_client;
mod player_place;
mod queue_pairing;
mod relay_provider;
mod relay_provider_allowances;
mod relay_provider_contract;
mod request_limits;
mod room;
mod room_client;
mod room_messages;
mod routes;
mod seat_relays;
mod secrets;
mod signalling;

pub use matchmaker::Matchmaker;
pub use room::Room;
