//! Where a player is, as Cloudflare placed the request: the continent the queue pairs by, and the
//! coordinates a relay provider chooses a relay by. Only the continent reaches the matchmaker: a
//! queued player's coordinates go to the provider as they enter the queue, and no further.
//!
//! The smoke test may pretend a place: `test_continent=EU` (or `unknown`) and
//! `test_position=<latitude>,<longitude>` (or `unknown`). They are read only when
//! [`TEST_PLACES_VARIABLE`] says so and the request was made to a loopback address, which
//! Cloudflare never routes to a deployed Worker.

use serde::{Deserialize, Serialize};
use worker::{Env, Request, Url};

/// The field the Worker passes a queued player's continent to the matchmaker in; absent when
/// unknown.
const CONTINENT_FIELD: &str = "continent";

const TEST_CONTINENT_FIELD: &str = "test_continent";
const TEST_POSITION_FIELD: &str = "test_position";
const TEST_UNKNOWN: &str = "unknown";
/// Set to [`TEST_PLACES_ALLOWED`] on the `wrangler dev` command line, never in `wrangler.jsonc`.
const TEST_PLACES_VARIABLE: &str = "QUEUE_TEST_CONTINENTS";
const TEST_PLACES_ALLOWED: &str = "allowed";
const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];
/// A continent is two capital letters or digits, as Cloudflare writes it (`EU`, `T1` for Tor).
const CONTINENT_LENGTH: usize = 2;
/// Latitudes run from the South Pole to the North, longitudes half way round each side.
const LARGEST_LATITUDE: f64 = 90.0;
const LARGEST_LONGITUDE: f64 = 180.0;

/// A place on the Earth, in degrees.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

impl Coordinates {
    /// Coordinates on the Earth, or nothing for numbers that are not.
    pub fn new(latitude: f64, longitude: f64) -> Option<Self> {
        let on_earth = latitude.abs() <= LARGEST_LATITUDE && longitude.abs() <= LARGEST_LONGITUDE;
        on_earth.then_some(Self { latitude, longitude })
    }
}

/// Where Cloudflare placed a player's request; either may be unknown.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PlayerPlace {
    pub coordinates: Option<Coordinates>,
    pub continent: Option<String>,
}

fn field(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value.into_owned())
}

fn well_formed_continent(continent: String) -> Option<String> {
    let well_formed = continent.len() == CONTINENT_LENGTH
        && continent
            .bytes()
            .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit());
    well_formed.then_some(continent)
}

fn coordinates(latitude: &str, longitude: &str) -> Option<Coordinates> {
    Coordinates::new(latitude.trim().parse().ok()?, longitude.trim().parse().ok()?)
}

/// The place of the player who made `request`.
pub fn player_place(request: &Request, env: &Env, url: &Url) -> PlayerPlace {
    let properties = request.cf();
    let mut place = PlayerPlace {
        coordinates: properties
            .and_then(|properties| properties.coordinates())
            .and_then(|(latitude, longitude)| Coordinates::new(f64::from(latitude), f64::from(longitude))),
        continent: properties
            .and_then(|properties| properties.continent())
            .and_then(well_formed_continent),
    };
    let allowed = env
        .var(TEST_PLACES_VARIABLE)
        .is_ok_and(|variable| variable.to_string() == TEST_PLACES_ALLOWED);
    let loopback = url.host_str().is_some_and(|host| LOOPBACK_HOSTS.contains(&host));
    if allowed && loopback {
        if let Some(continent) = field(url, TEST_CONTINENT_FIELD) {
            place.continent = (continent != TEST_UNKNOWN)
                .then_some(continent)
                .and_then(well_formed_continent);
        }
        if let Some(position) = field(url, TEST_POSITION_FIELD) {
            place.coordinates = position
                .split_once(',')
                .and_then(|(latitude, longitude)| coordinates(latitude, longitude));
        }
    }
    place
}

/// Writes the continent of `place`, all the matchmaker pairs by, into the query of a request to
/// it.
pub fn write_continent(place: &PlayerPlace, url: &mut Url) {
    if let Some(continent) = &place.continent {
        url.query_pairs_mut().append_pair(CONTINENT_FIELD, continent);
    }
}

/// The continent the Worker wrote with [`write_continent`].
pub fn read_continent(url: &Url) -> Option<String> {
    field(url, CONTINENT_FIELD).and_then(well_formed_continent)
}
