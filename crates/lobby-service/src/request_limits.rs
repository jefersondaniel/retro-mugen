//! The request limits: how often one address may enter a queue, make an invite or join a room.
//!
//! Each of the three requests wakes a Durable Object and, with a relay provider, registers its
//! player with it when it is seated or queued; the provider limits registrations and credentials
//! per project, so one address asking without pause could leave every other player without a
//! relay. Each request has its own Workers [rate limiting binding] in `wrangler.jsonc`, which holds
//! the limit and its period, and counts by [`address_key`]; every request to the path counts, a
//! WebSocket upgrade or not. A request over its limit is refused before any Durable Object is
//! woken and before the provider is asked: a game's request, a WebSocket upgrade, gets a socket
//! that says `Busy` and closes, which every version of the game shows as the service being busy,
//! since no socket API lets a game read a refused upgrade's status; any other request gets `429`
//! with `Retry-After`.
//!
//! The limits are a safeguard, never a reason to fail: a binding that is absent (a configuration
//! without it), not a rate limiter, or that fails to answer, lets the request through, and a fault
//! is logged once. Cloudflare counts per location and only roughly, which is enough to stop one
//! address from asking without pause.
//!
//! [rate limiting binding]: https://developers.cloudflare.com/workers/runtime-apis/bindings/rate-limit/

use std::sync::atomic::AtomicBool;

use netplay_protocol::{LobbyReply, Refusal};
use worker::wasm_bindgen::{JsCast, JsValue};
use worker::{js_sys, Env, RateLimiter, Request, Response, Result};

use crate::address_key::address_key;
use crate::configuration_faults::log_once;
use crate::lobby_socket::reply_and_close;
use crate::player_client::CONNECTING_ADDRESS_HEADER;

/// The period of every limit in `wrangler.jsonc`, in seconds. A refused client is told to wait one
/// whole period, the longest it may take its count to start again.
const LIMIT_PERIOD_SECONDS: u32 = 60;
const STATUS_TOO_MANY_REQUESTS: u16 = 429;
const RETRY_AFTER_HEADER: &str = "Retry-After";
/// The method a rate limiting binding is asked through.
const LIMIT_METHOD: &str = "limit";

static UNUSABLE_FAULT_LOGGED: AtomicBool = AtomicBool::new(false);
static FAILURE_FAULT_LOGGED: AtomicBool = AtomicBool::new(false);

/// A request that is limited per address, each by its own binding.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LimitedRequest {
    /// `queue`: one registration with the relay provider each.
    QueueEntry,
    /// `rooms/new`: a room, and one registration with the provider.
    Invite,
    /// `rooms/<code>/join`: a room asked, and one registration when the seat is given.
    Join,
}

impl LimitedRequest {
    /// The name of the request's binding in `wrangler.jsonc`.
    fn binding(self) -> &'static str {
        match self {
            Self::QueueEntry => "QUEUE_ENTRY_LIMIT",
            Self::Invite => "INVITE_LIMIT",
            Self::Join => "JOIN_LIMIT",
        }
    }
}

/// What a limit said of a request.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum LimitAnswer {
    /// No binding under the name, or no address to count: nothing is limited.
    NotCounted,
    /// Something is bound under the name, but not a rate limiter.
    Unusable,
    /// The binding failed to answer.
    Failed,
    Counted {
        within_limit: bool,
    },
}

impl LimitAnswer {
    /// Whether the request may go on: only one counted over its limit is refused.
    fn admits(self) -> bool {
        !matches!(self, Self::Counted { within_limit: false })
    }

    /// Logs, once, a fault that turned a limit off.
    fn log_fault(self) {
        match self {
            Self::Unusable => log_once(
                &UNUSABLE_FAULT_LOGGED,
                "a request limit is off: its binding is not a rate limiter",
            ),
            Self::Failed => log_once(
                &FAILURE_FAULT_LOGGED,
                "a request limit let a request through: its binding failed to answer",
            ),
            Self::NotCounted | Self::Counted { .. } => {}
        }
    }
}

/// Whether `request` may go on under the limit of `limited`. The address is read only when the
/// binding is there, and only to count it.
pub async fn within_limit(request: &Request, env: &Env, limited: LimitedRequest) -> bool {
    let answer = answer(request, env, limited).await;
    answer.log_fault();
    answer.admits()
}

async fn answer(request: &Request, env: &Env, limited: LimitedRequest) -> LimitAnswer {
    let limiter = match limiter(env, limited.binding()) {
        Ok(Some(limiter)) => limiter,
        Ok(None) => return LimitAnswer::NotCounted,
        Err(answer) => return answer,
    };
    let header = request.headers().get(CONNECTING_ADDRESS_HEADER).ok().flatten();
    let Some(key) = header.as_deref().and_then(address_key) else {
        return LimitAnswer::NotCounted;
    };
    match limiter.limit(key).await {
        Ok(outcome) => LimitAnswer::Counted {
            within_limit: outcome.success,
        },
        Err(_) => LimitAnswer::Failed,
    }
}

/// The rate limiter `env` holds under `name`, nothing when it holds nothing, or
/// [`LimitAnswer::Unusable`]. Anything with a `limit` method is taken for one, rather than checked
/// by its constructor's name, which reading throws for values a configuration file can hold, and
/// which the limiter's implementation may name otherwise: a wrong one fails when asked, and lets
/// the request through.
fn limiter(env: &Env, name: &str) -> std::result::Result<Option<RateLimiter>, LimitAnswer> {
    let value = js_sys::Reflect::get(env.as_ref(), &JsValue::from_str(name)).map_err(|_| LimitAnswer::Unusable)?;
    if value.is_undefined() {
        return Ok(None);
    }
    let has_limit = value.is_object()
        && js_sys::Reflect::get(&value, &JsValue::from_str(LIMIT_METHOD)).is_ok_and(|method| method.is_function());
    if !has_limit {
        return Err(LimitAnswer::Unusable);
    }
    Ok(Some(value.unchecked_into::<RateLimiter>()))
}

/// The answer to a request over its limit, the refusal `Busy`: on a lobby socket that closes at
/// once for a request that `asks_for_a_socket`, as a game's do; otherwise `429`, how long to wait,
/// and the refusal as a lobby socket would carry it (`{"Refused":"Busy"}`).
pub fn too_many_requests(asks_for_a_socket: bool) -> Result<Response> {
    if asks_for_a_socket {
        return reply_and_close(&LobbyReply::Refused(Refusal::Busy));
    }
    let response = Response::from_json(&LobbyReply::Refused(Refusal::Busy))?.with_status(STATUS_TOO_MANY_REQUESTS);
    response
        .headers()
        .set(RETRY_AFTER_HEADER, &LIMIT_PERIOD_SECONDS.to_string())?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_request_counted_over_its_limit_is_refused() {
        assert!(!LimitAnswer::Counted { within_limit: false }.admits());
        for answer in [
            LimitAnswer::Counted { within_limit: true },
            LimitAnswer::NotCounted,
            LimitAnswer::Unusable,
            LimitAnswer::Failed,
        ] {
            assert!(answer.admits(), "{answer:?}");
        }
    }

    /// The configuration the repository deploys, with its whole-line comments left out: JSON
    /// itself has none.
    fn deployed_configuration() -> serde_json::Value {
        let text: String = include_str!("../wrangler.jsonc")
            .lines()
            .filter(|line| !line.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        serde_json::from_str(&text).expect("wrangler.jsonc reads as JSON without its comments")
    }

    /// Each request has its own binding in `wrangler.jsonc`, with its own counters, and the period
    /// a refusal names.
    #[test]
    fn each_request_has_its_own_binding_in_the_deployed_configuration() {
        let configuration = deployed_configuration();
        let limits = configuration["ratelimits"].as_array().expect("ratelimits");
        let mut namespaces = Vec::new();
        for limited in [LimitedRequest::QueueEntry, LimitedRequest::Invite, LimitedRequest::Join] {
            let binding = limited.binding();
            let limit = limits
                .iter()
                .find(|limit| limit["name"] == binding)
                .unwrap_or_else(|| panic!("no binding {binding}"));
            assert_eq!(limit["simple"]["period"], LIMIT_PERIOD_SECONDS, "{binding}");
            assert!(
                limit["simple"]["limit"].as_u64().is_some_and(|count| count > 0),
                "{binding}"
            );
            let namespace = limit["namespace_id"].as_str().expect("namespace_id");
            assert!(!namespaces.contains(&namespace), "{binding} shares a namespace");
            namespaces.push(namespace);
        }
    }
}
