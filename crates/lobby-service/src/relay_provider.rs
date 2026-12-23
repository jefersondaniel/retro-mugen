//! [`RelayProvider`]: the service the lobby asks for a seat's TURN relay, over the contract in this
//! crate's `operator-guide.md`. The lobby holds no relay of its own and no relay secret.
//!
//! It is configured by three optional settings:
//!
//! - `RELAY_PROVIDER`, a service binding to a Worker on the same account;
//! - `RELAY_PROVIDER_ADDRESS`, a plain variable, the `https://` origin of a provider elsewhere;
//! - `RELAY_PROVIDER_KEY`, a Worker secret, the bearer key sent on either.
//!
//! The binding is used when it is bound, the address otherwise; a request never falls back from
//! one to the other. A `RELAY_PROVIDER` that is bound but is not a usable service binding turns
//! the provider off rather than letting the address be used. Without either, or without the key,
//! nothing is asked and nothing about the player is read for a relay: seats carry STUN only.
//!
//! Each request is made afresh: it holds nothing of the player's request, follows no redirect, and
//! is abandoned at its allowance, counted to the last byte of the answer.

use std::pin::pin;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use futures_util::future::{select, Either};
use futures_util::StreamExt;
use serde::Serialize;
use worker::wasm_bindgen::JsValue;
use worker::{
    js_sys, web_sys, AbortController, AbortSignal, Date, Delay, Env, EnvBinding, Fetch, Fetcher, Headers, Method,
    Request, RequestInit, RequestRedirect, Response, Url,
};

use crate::configuration_faults::log_once;
use crate::player_client::PlayerClient;
use crate::relay_provider_contract::{
    read_client_answer, read_credentials_answer, CredentialsRequest, ProvidedRelay, ProvidedToken, CLIENTS_PATH,
    CREDENTIALS_PATH, LARGEST_PROVIDER_ANSWER_BYTES,
};

const PROVIDER_BINDING: &str = "RELAY_PROVIDER";
const PROVIDER_ADDRESS_VARIABLE: &str = "RELAY_PROVIDER_ADDRESS";
const PROVIDER_KEY_SECRET: &str = "RELAY_PROVIDER_KEY";
/// Any host: a service binding hands the provider's Worker the path, whatever the host.
const BINDING_ORIGIN: &str = "https://relay-provider";
/// Hosts a provider may be reached on over plain HTTP: the loopback, which a deployed Worker
/// cannot reach, for a provider stub on the machine that runs `wrangler dev`.
const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];
const STATUS_OK: u16 = 200;
const MILLISECONDS_PER_SECOND: u64 = 1_000;

/// The service's clock, in seconds since the Unix epoch: the unit of the contract's times.
pub fn seconds_since_epoch() -> u64 {
    Date::now().as_millis() / MILLISECONDS_PER_SECOND
}

/// Each configuration fault is logged once per isolate, never per request.
static ADDRESS_FAULT_LOGGED: AtomicBool = AtomicBool::new(false);
static BINDING_FAULT_LOGGED: AtomicBool = AtomicBool::new(false);
static KEY_FAULT_LOGGED: AtomicBool = AtomicBool::new(false);

/// How the provider is reached, chosen once before a call.
#[derive(Debug, PartialEq)]
enum Transport<Binding> {
    Binding(Binding),
    Address(Url),
}

/// What the environment holds under `RELAY_PROVIDER`.
#[derive(Debug, PartialEq)]
enum BindingState<Binding> {
    /// Nothing is bound under the name: the address may be used.
    Absent,
    Usable(Binding),
    /// Something is bound under the name, but not a service binding.
    Unusable,
}

/// A setting that turns the provider off, logged once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ConfigurationFault {
    /// `RELAY_PROVIDER` is bound to something that is not a service binding. The address is not
    /// used instead: it may be an old one, and would be sent the key and players' addresses.
    UnusableBinding,
    AddressNotAnOrigin,
}

impl ConfigurationFault {
    fn log_once(self) {
        match self {
            Self::UnusableBinding => log_once(
                &BINDING_FAULT_LOGGED,
                "the relay provider is not asked: RELAY_PROVIDER is bound, but not to a service",
            ),
            Self::AddressNotAnOrigin => log_once(
                &ADDRESS_FAULT_LOGGED,
                "RELAY_PROVIDER_ADDRESS is ignored: not an https:// origin",
            ),
        }
    }
}

/// The transport to the provider, from what `RELAY_PROVIDER` holds and the text of
/// `RELAY_PROVIDER_ADDRESS`: the binding when usable; the address only when nothing is bound;
/// nothing when neither is set.
fn choose_transport<Binding>(
    binding: BindingState<Binding>,
    address: Option<&str>,
) -> Result<Option<Transport<Binding>>, ConfigurationFault> {
    match binding {
        BindingState::Usable(binding) => Ok(Some(Transport::Binding(binding))),
        BindingState::Unusable => Err(ConfigurationFault::UnusableBinding),
        BindingState::Absent => match address {
            None => Ok(None),
            Some(address) => provider_origin(address)
                .map(|origin| Some(Transport::Address(origin)))
                .ok_or(ConfigurationFault::AddressNotAnOrigin),
        },
    }
}

/// What `env` holds under `RELAY_PROVIDER`. `Env::service` fails alike for nothing and for the
/// wrong kind of binding, so the property is read here.
fn binding_state(env: &Env) -> BindingState<Fetcher> {
    let value = match js_sys::Reflect::get(env.as_ref(), &JsValue::from_str(PROVIDER_BINDING)) {
        Ok(value) => value,
        Err(_) => return BindingState::Unusable,
    };
    if value.is_undefined() {
        return BindingState::Absent;
    }
    // The conversion below reads the name of the value's constructor and throws when there is none
    // to read, as for `null` or an object a configuration file made up. So the name is read here
    // first, step by step, and only a value that names itself a service is converted.
    if !names_itself_a_service(&value) {
        return BindingState::Unusable;
    }
    match Fetcher::get(value) {
        Ok(fetcher) => BindingState::Usable(fetcher),
        Err(_) => BindingState::Unusable,
    }
}

/// Whether `value` is an object that can be asked as a service binding is: its constructor is a
/// function named as a service binding's is, and it has a `fetch` to call. Data a configuration
/// file can hold has neither a function for a constructor nor a function to call.
fn names_itself_a_service(value: &JsValue) -> bool {
    if !value.is_object() {
        return false;
    }
    let property = |of: &JsValue, name: &str| js_sys::Reflect::get(of, &JsValue::from_str(name)).ok();
    let Some(constructor) = property(value, "constructor").filter(JsValue::is_function) else {
        return false;
    };
    let named_a_service = property(&constructor, "name")
        .and_then(|name| name.as_string())
        .is_some_and(|name| name == Fetcher::TYPE_NAME);
    let can_be_asked = property(value, "fetch").is_some_and(|fetch| fetch.is_function());
    named_a_service && can_be_asked
}

/// The text `env` holds under `name`: nothing when it holds nothing, and an empty text, which is
/// no origin and no key, when it holds something that is not text (`null`, a number, a binding).
/// The property is read here because `Env::var` and `Env::secret` read a property of the value,
/// which throws for `null`.
fn text_setting(env: &Env, name: &str) -> Option<String> {
    let value = js_sys::Reflect::get(env.as_ref(), &JsValue::from_str(name)).ok()?;
    if value.is_undefined() {
        return None;
    }
    Some(value.as_string().unwrap_or_default())
}

/// A configured relay provider: how it is reached, and the key it knows the lobby by.
pub struct RelayProvider {
    transport: Transport<Fetcher>,
    key: String,
}

/// `text` as a provider's origin: `https://host[:port]`, or `http://` on a loopback host. No user,
/// no path other than `/`, no query, no fragment.
fn provider_origin(text: &str) -> Option<Url> {
    let origin = Url::parse(text.trim()).ok()?;
    let host = origin.host_str()?;
    let scheme_allowed = match origin.scheme() {
        "https" => true,
        "http" => LOOPBACK_HOSTS.contains(&host),
        _ => false,
    };
    let bare = origin.username().is_empty()
        && origin.password().is_none()
        && origin.path() == "/"
        && origin.query().is_none()
        && origin.fragment().is_none();
    (scheme_allowed && bare).then_some(origin)
}

impl RelayProvider {
    /// The provider the operator configured, or nothing. A fault is logged once, without the
    /// value.
    pub fn configured(env: &Env) -> Option<Self> {
        let address = text_setting(env, PROVIDER_ADDRESS_VARIABLE);
        let transport = match choose_transport(binding_state(env), address.as_deref()) {
            Ok(transport) => transport?,
            Err(fault) => {
                fault.log_once();
                return None;
            }
        };
        let key = text_setting(env, PROVIDER_KEY_SECRET).unwrap_or_default();
        if key.is_empty() {
            log_once(
                &KEY_FAULT_LOGGED,
                "the relay provider is not asked: the secret RELAY_PROVIDER_KEY is not set",
            );
            return None;
        }
        Some(Self { transport, key })
    }

    /// Registers a player, and returns the provider's token for them with its expiry, or nothing.
    pub async fn register_client(&self, client: &PlayerClient, allowance: Duration) -> Option<ProvidedToken> {
        let body = self.post(CLIENTS_PATH, client, allowance).await?;
        read_client_answer(&body, seconds_since_epoch())
    }

    /// The relay and credential the provider gives for `request`, with the expiry it answered, or
    /// nothing.
    pub async fn relay(&self, request: &CredentialsRequest, allowance: Duration) -> Option<ProvidedRelay> {
        let body = self.post(CREDENTIALS_PATH, request, allowance).await?;
        read_credentials_answer(&body, request.latest_expires_at(), request.asked_at())
    }

    /// Posts `body` to `path` and returns the body of a `200` answer, or nothing: for any other
    /// status, a body over the limit, a failure, or when `allowance` runs out before the body's
    /// last byte.
    ///
    /// Cancellation: the request carries an `AbortSignal` on both transports, and the whole
    /// exchange is raced against a timer. When the timer wins, the exchange is dropped and the
    /// signal aborted, so the deadline holds whether or not the transport honours the signal.
    async fn post(&self, path: &str, body: &impl Serialize, allowance: Duration) -> Option<Vec<u8>> {
        let body = serde_json::to_string(body).ok()?;
        let controller = AbortController::default();
        let signal = controller.signal();
        let request = self.request(path, &body, &signal)?;
        let exchange = pin!(self.exchange(request, &signal));
        let answer = match select(exchange, Delay::from(allowance)).await {
            Either::Left((answer, _)) => answer,
            Either::Right(_) => None,
        };
        // Whatever is still open, a body not read or a request still waiting, is let go.
        controller.abort();
        answer
    }

    /// A fresh request: the method, the key, the content type and the body, nothing else.
    fn request(&self, path: &str, body: &str, signal: &AbortSignal) -> Option<Request> {
        let url = match &self.transport {
            Transport::Binding(_) => format!("{BINDING_ORIGIN}{path}"),
            Transport::Address(origin) => origin.join(path).ok()?.to_string(),
        };
        let headers = Headers::new();
        headers.set("Authorization", &format!("Bearer {}", self.key)).ok()?;
        headers.set("Content-Type", "application/json").ok()?;
        let mut init = RequestInit::new();
        init.with_method(Method::Post)
            .with_headers(headers)
            .with_redirect(RequestRedirect::Manual)
            .with_body(Some(JsValue::from_str(body)));
        let init: web_sys::RequestInit = (&init).into();
        init.set_signal(Some(signal));
        web_sys::Request::new_with_str_and_init(&url, &init)
            .ok()
            .map(Request::from)
    }

    async fn exchange(&self, request: Request, signal: &AbortSignal) -> Option<Vec<u8>> {
        let mut response = match &self.transport {
            Transport::Binding(fetcher) => fetcher.fetch_request(request).await,
            Transport::Address(_) => Fetch::Request(request).send_with_signal(signal).await,
        }
        .ok()?;
        if response.status_code() != STATUS_OK {
            return None;
        }
        read_bounded_body(&mut response).await
    }
}

/// The body of `response`, or nothing once it passes [`LARGEST_PROVIDER_ANSWER_BYTES`]: counted
/// as it arrives, so a provider cannot make the lobby hold more.
async fn read_bounded_body(response: &mut Response) -> Option<Vec<u8>> {
    let mut stream = response.stream().ok()?;
    let mut body = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.ok()?;
        if body.len() + chunk.len() > LARGEST_PROVIDER_ANSWER_BYTES {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    Some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_an_https_origin_or_the_loopback() {
        for text in [
            "https://relays.example.org",
            "https://relays.example.org/",
            "https://relays.example.org:8443",
            "http://127.0.0.1:8790",
            "http://localhost:8790",
            "http://[::1]:8790",
        ] {
            assert!(provider_origin(text).is_some(), "{text}");
        }
        for text in [
            "",
            "relays.example.org",
            "http://relays.example.org",
            "https://relays.example.org/v1",
            "https://relays.example.org/?key=1",
            "https://relays.example.org/#part",
            "https://user:secret@relays.example.org",
            "ftp://relays.example.org",
        ] {
            assert!(provider_origin(text).is_none(), "{text}");
        }
        let origin = provider_origin("https://relays.example.org").unwrap();
        assert_eq!(origin.as_str(), "https://relays.example.org/");
        assert_eq!(
            origin.join(CREDENTIALS_PATH).unwrap().as_str(),
            "https://relays.example.org/v1/credentials"
        );
    }

    /// A stand-in for a service binding: the choice does not look inside it.
    #[derive(Debug, PartialEq)]
    struct Bound;

    const ADDRESS: &str = "https://relays.example.org";

    #[test]
    fn a_usable_binding_wins_and_an_absent_one_lets_the_address_be_used() {
        let address = provider_origin(ADDRESS).unwrap();
        assert_eq!(
            choose_transport(BindingState::Usable(Bound), Some(ADDRESS)),
            Ok(Some(Transport::Binding(Bound)))
        );
        assert_eq!(
            choose_transport(BindingState::<Bound>::Absent, Some(ADDRESS)),
            Ok(Some(Transport::Address(address)))
        );
        assert_eq!(choose_transport(BindingState::<Bound>::Absent, None), Ok(None));
        assert_eq!(
            choose_transport(BindingState::<Bound>::Absent, Some("http://relays.example.org")),
            Err(ConfigurationFault::AddressNotAnOrigin)
        );
    }

    /// A binding of the wrong kind next to an old address must not send the key and players'
    /// addresses to that address.
    #[test]
    fn an_unusable_binding_turns_the_provider_off_and_never_falls_back_to_the_address() {
        assert_eq!(
            choose_transport(BindingState::<Bound>::Unusable, Some(ADDRESS)),
            Err(ConfigurationFault::UnusableBinding)
        );
        assert_eq!(
            choose_transport(BindingState::<Bound>::Unusable, None),
            Err(ConfigurationFault::UnusableBinding)
        );
    }
}
