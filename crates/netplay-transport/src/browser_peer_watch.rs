//! [`watch_browser_peer_connections`]: the browser's own view of its peer connections, in the
//! connection log, so that the console names the ICE server that does not answer. Browser only.
//!
//! matchbox makes its `RTCPeerConnection` itself, so the only way to see it is the page's global
//! constructor: once, `window.RTCPeerConnection` is replaced by a class that extends it, whose
//! constructor listens to each new connection and reports to Rust, which logs:
//!
//! - `icegatheringstatechange`: listing the network addresses began, and how long it took;
//! - `icecandidateerror`: a warning with the server's URL, the error's code and text (never the
//!   event's address or port), at most [`MOST_CANDIDATE_ERRORS_TOLD`] a connection, then one line
//!   that says more came;
//! - `iceconnectionstatechange` and `connectionstatechange`: the new state, with the time since
//!   the connection was made;
//! - once connected, the chosen candidate pair from `getStats()`: the two candidates' types and
//!   the transport, never an address.
//!
//! A subclass keeps the static members (`generateCertificate`) and `instanceof`. Every listener's
//! body is guarded, so a failure of the log never reaches the game; without `RTCPeerConnection`
//! nothing is done. The listeners are added with `addEventListener`, beside the `on…` handlers
//! matchbox sets, which they leave alone. The connection `ice_configuration` makes only to try the
//! seat's servers is made with the watch paused, so it adds no line.

use std::sync::Once;

use wasm_bindgen::prelude::*;

/// How many ICE server errors a connection tells, each a line; a server that does not answer
/// raises one for each of the machine's addresses.
const MOST_CANDIDATE_ERRORS_TOLD: u32 = 4;

#[wasm_bindgen(inline_js = r#"
const WATCHED = Symbol.for("retro-mugen.watched-peer-connection");
let paused = false;
let made = 0;

export function set_peer_connection_watch_paused(value) {
    paused = value;
}

export function watch_peer_connections(report, mostCandidateErrorsTold) {
    const Original = globalThis.RTCPeerConnection;
    if (typeof Original !== "function" || Original[WATCHED]) {
        return;
    }
    class WatchedPeerConnection extends Original {
        constructor(...parameters) {
            super(...parameters);
            if (!paused) {
                try {
                    follow(this, report, mostCandidateErrorsTold);
                } catch (_) {}
            }
        }
    }
    Object.defineProperty(WatchedPeerConnection, WATCHED, { value: true });
    globalThis.RTCPeerConnection = WatchedPeerConnection;
}

function guarded(listener) {
    return (event) => {
        try {
            listener(event);
        } catch (_) {}
    };
}

function follow(connection, report, mostCandidateErrorsTold) {
    made += 1;
    const number = made;
    const madeAt = performance.now();
    const sinceMade = () => performance.now() - madeAt;
    let gatheringSince = null;
    let candidateErrors = 0;
    let pairTold = false;
    const tellPair = () => {
        if (pairTold) {
            return;
        }
        connection.getStats().then(guarded((stats) => {
            if (!pairTold) {
                pairTold = tellSelectedPair(stats, number, report);
            }
        }), () => {});
    };
    connection.addEventListener("icegatheringstatechange", guarded(() => {
        const state = connection.iceGatheringState;
        if (state === "gathering") {
            gatheringSince = performance.now();
            report(number, "gathering", sinceMade(), 0, "", "");
        } else if (state === "complete") {
            const took = gatheringSince === null ? sinceMade() : performance.now() - gatheringSince;
            report(number, "gathered", took, 0, "", "");
        }
    }));
    connection.addEventListener("icecandidateerror", guarded((event) => {
        candidateErrors += 1;
        if (candidateErrors <= mostCandidateErrorsTold) {
            report(number, "candidate-error", sinceMade(), Number(event.errorCode) || 0, String(event.url || ""), String(event.errorText || ""));
        } else if (candidateErrors === mostCandidateErrorsTold + 1) {
            report(number, "more-candidate-errors", sinceMade(), 0, "", "");
        }
    }));
    connection.addEventListener("iceconnectionstatechange", guarded(() => {
        const state = String(connection.iceConnectionState);
        report(number, "ice", sinceMade(), 0, state, "");
        if (state === "connected" || state === "completed") {
            tellPair();
        }
    }));
    connection.addEventListener("connectionstatechange", guarded(() => {
        const state = String(connection.connectionState);
        report(number, "connection", sinceMade(), 0, state, "");
        if (state === "connected") {
            tellPair();
        }
    }));
}

// Says the pair the connection chose, and whether it found one: Chrome and Safari name it in the
// transport's statistics, Firefox marks it selected.
function tellSelectedPair(stats, number, report) {
    let pair = null;
    stats.forEach((entry) => {
        if (pair === null && entry.type === "transport" && entry.selectedCandidatePairId) {
            pair = stats.get(entry.selectedCandidatePairId) || null;
        }
    });
    if (pair === null) {
        stats.forEach((entry) => {
            if (pair === null && entry.type === "candidate-pair" && (entry.selected || (entry.nominated && entry.state === "succeeded"))) {
                pair = entry;
            }
        });
    }
    if (pair === null) {
        return false;
    }
    const local = stats.get(pair.localCandidateId);
    const remote = stats.get(pair.remoteCandidateId);
    if (!local || !remote) {
        return false;
    }
    let transport = String(local.protocol || "an unknown transport");
    if (local.candidateType === "relay" && local.relayProtocol) {
        transport += ", to the relay over " + String(local.relayProtocol);
    }
    report(number, "pair", 0, 0, String(local.candidateType) + " to " + String(remote.candidateType), transport);
    return true;
}
"#)]
extern "C" {
    #[wasm_bindgen(catch)]
    fn watch_peer_connections(
        report: &Closure<dyn Fn(u32, String, f64, f64, String, String)>,
        most_candidate_errors_told: u32,
    ) -> Result<(), JsValue>;

    fn set_peer_connection_watch_paused(paused: bool);
}

static INSTALLED: Once = Once::new();

/// Puts the watch on the page's `RTCPeerConnection`, once; later calls do nothing.
pub(crate) fn watch_browser_peer_connections() {
    INSTALLED.call_once(|| {
        let report = Closure::<dyn Fn(u32, String, f64, f64, String, String)>::new(report);
        if watch_peer_connections(&report, MOST_CANDIDATE_ERRORS_TOLD).is_ok() {
            // The page keeps calling it for every connection made from now on.
            report.forget();
        }
    });
}

/// Makes `make`'s peer connections unwatched: the one `ice_configuration` tries the seat's
/// servers on.
pub(crate) fn unwatched<T>(make: impl FnOnce() -> T) -> T {
    set_peer_connection_watch_paused(true);
    let made = make();
    set_peer_connection_watch_paused(false);
    made
}

/// What a watched connection reports: its number in the page, what happened, when (or how long it
/// took) in milliseconds, a number and two texts whose meaning depends on what happened.
fn report(connection: u32, what: String, milliseconds: f64, number: f64, first: String, second: String) {
    let milliseconds = milliseconds.max(0.0) as u64;
    match what.as_str() {
        "gathering" => log::info!(
            "online play: browser peer connection {connection}: listing its network addresses, {milliseconds} ms after it was made"
        ),
        "gathered" => log::info!(
            "online play: browser peer connection {connection}: listed its network addresses in {milliseconds} ms"
        ),
        "candidate-error" => log::warn!(
            "online play: browser peer connection {connection}: the ICE server {first} failed with error {}: {second} ({milliseconds} ms after it was made)",
            number as u32
        ),
        "more-candidate-errors" => log::warn!(
            "online play: browser peer connection {connection}: more ICE server errors, not told past the first {MOST_CANDIDATE_ERRORS_TOLD}"
        ),
        "ice" => log::info!(
            "online play: browser peer connection {connection}: ICE {first}, {milliseconds} ms after it was made"
        ),
        "connection" if first == "failed" => log::warn!(
            "online play: browser peer connection {connection}: connection failed, {milliseconds} ms after it was made"
        ),
        "connection" => log::info!(
            "online play: browser peer connection {connection}: connection {first}, {milliseconds} ms after it was made"
        ),
        "pair" => log::info!(
            "online play: browser peer connection {connection}: the chosen candidate pair is {first}, over {second}"
        ),
        _ => {}
    }
}
