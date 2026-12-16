//! HTTP transport: a tiny trait so adapters can be tested without a network,
//! and the real `ureq` implementation behind it.
//!
//! Every request carries `User-Agent: maxtokens/<version>` unless an adapter
//! overrides it for a specific provider.

use std::sync::Arc;
use std::time::Duration;

use crate::error::{Error, Result};
use crate::model::Provider;

/// How long a single request may take, end to end.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// An HTTP request. The key travels in a header, never in the URL.
/// Deliberately not `Debug`: a printed request would show the Bearer token.
#[derive(Clone)]
pub struct Request {
    pub method: Method,
    pub url: String,
    /// Extra headers (`Authorization`, `Accept`, …).
    pub headers: Vec<(&'static str, String)>,
    /// POST body, `None` for GET.
    pub body: Option<String>,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Request {
        Request {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: None,
        }
    }

    pub fn post(url: impl Into<String>, body: impl Into<String>) -> Request {
        Request {
            method: Method::Post,
            url: url.into(),
            headers: Vec::new(),
            body: Some(body.into()),
        }
    }

    pub fn header(mut self, name: &'static str, value: impl Into<String>) -> Request {
        self.headers.push((name, value.into()));
        self
    }

    pub fn bearer(self, key: &str) -> Request {
        self.header("Authorization", format!("Bearer {key}"))
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    pub fn ok(body: impl Into<String>) -> Response {
        Response {
            status: 200,
            body: body.into(),
        }
    }
}

/// A blocking HTTP client. `Arc<dyn Http>` lets several adapters share one
/// connection pool.
pub trait Http: Send + Sync {
    fn send(&self, request: &Request) -> Result<Response>;
}

impl<T: Http + ?Sized> Http for Arc<T> {
    fn send(&self, request: &Request) -> Result<Response> {
        (**self).send(request)
    }
}

impl<T: Http + ?Sized> Http for Box<T> {
    fn send(&self, request: &Request) -> Result<Response> {
        (**self).send(request)
    }
}

/// `maxtokens/<version>` — the crate version comes from the workspace.
pub fn user_agent() -> String {
    format!("maxtokens/{}", env!("CARGO_PKG_VERSION"))
}

/// The real client: `ureq`, blocking, rustls, redirects and cookies off.
pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> Result<Self> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .user_agent(user_agent())
            .timeout_global(Some(REQUEST_TIMEOUT))
            .http_status_as_error(false)
            .max_redirects(0)
            .build()
            .into();
        Ok(UreqHttp { agent })
    }

    pub fn shared() -> Result<Arc<dyn Http>> {
        Ok(Arc::new(UreqHttp::new()?))
    }
}

impl Default for UreqHttp {
    fn default() -> Self {
        UreqHttp::new().expect("building the ureq agent cannot fail with a static config")
    }
}

impl Http for UreqHttp {
    fn send(&self, request: &Request) -> Result<Response> {
        let transport = |message: String| Error::Transport {
            provider: String::new(),
            url: request.url.clone(),
            message,
        };
        let map_error = |e: ureq::Error| match e {
            ureq::Error::Timeout(t) => transport(format!("timed out ({t})")),
            other => transport(other.to_string()),
        };
        let mut response = match request.method {
            Method::Get => {
                let mut call = self.agent.get(&request.url);
                for (name, value) in request.headers.iter().map(|(n, v)| (*n, v.as_str())) {
                    call = call.header(name, value);
                }
                call.call().map_err(map_error)?
            }
            Method::Post => {
                let mut call = self.agent.post(&request.url);
                for (name, value) in request.headers.iter().map(|(n, v)| (*n, v.as_str())) {
                    call = call.header(name, value);
                }
                call.send(request.body.as_deref().unwrap_or(""))
                    .map_err(map_error)?
            }
        };
        let status = response.status().as_u16();
        let body = response
            .body_mut()
            .read_to_string()
            .map_err(|e| transport(format!("reading the body failed: {e}")))?;
        Ok(Response { status, body })
    }
}

/// Performs the request and maps transport errors to the provider. The status
/// is yours to interpret ([`is_success`], [`status_error`]).
pub fn send(http: &dyn Http, provider: Provider, request: &Request) -> Result<Response> {
    http.send(request).map_err(|e| with_provider(e, provider))
}

pub fn is_success(status: u16) -> bool {
    (200..=299).contains(&status)
}

/// The error for a non-2xx [`Response`]: 401/403 become [`Error::Unauthorized`]
/// (with the env-var hint), anything else [`Error::Http`] with a body snippet.
pub fn status_error(provider: Provider, request: &Request, response: Response) -> Error {
    match response.status {
        401 | 403 => Error::unauthorized(provider, response.status),
        status => Error::Http {
            provider: provider.id().to_string(),
            url: request.url.clone(),
            status,
            body: Error::snippet(&response.body),
        },
    }
}

/// Shared helper for adapters that do not read anything from error bodies:
/// [`send`] plus [`status_error`] on non-2xx.
pub fn get_json(http: &dyn Http, provider: Provider, request: &Request) -> Result<Response> {
    let response = send(http, provider, request)?;
    if is_success(response.status) {
        Ok(response)
    } else {
        Err(status_error(provider, request, response))
    }
}

/// Plain GET for something that is not a provider quota call (the tray app's
/// update check): the body of a 2xx answer, or an error naming the URL and
/// the status. Same agent and `User-Agent: maxtokens/<version>` as the rest.
pub fn get_text(http: &dyn Http, url: &str, accept: &str) -> Result<String> {
    let request = Request::get(url).header("Accept", accept);
    let response = http.send(&request).map_err(|e| match e {
        Error::Transport { message, .. } => {
            Error::Other(format!("request to {url} failed: {message}"))
        }
        other => other,
    })?;
    if is_success(response.status) {
        Ok(response.body)
    } else {
        Err(Error::Other(format!(
            "HTTP {} from {url}: {}",
            response.status,
            Error::snippet(&response.body)
        )))
    }
}

fn with_provider(error: Error, provider: Provider) -> Error {
    match error {
        Error::Transport { url, message, .. } => Error::Transport {
            provider: provider.id().to_string(),
            url,
            message,
        },
        other => other,
    }
}

/// Test support: a scripted [`Http`] that never touches the network.
#[cfg(test)]
pub mod testing {
    use super::*;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Returns queued responses in order and records every request it saw, so
    /// tests can assert on the URL and the headers (e.g. that the key is sent
    /// as a Bearer token and never in the URL).
    #[derive(Default)]
    pub struct MockHttp {
        requests: Mutex<Vec<Request>>,
        responses: Mutex<VecDeque<Response>>,
    }

    impl MockHttp {
        pub fn with(status: u16, body: &str) -> MockHttp {
            let m = MockHttp::default();
            m.responses.lock().unwrap().push_back(Response {
                status,
                body: body.to_string(),
            });
            m
        }

        pub fn ok(body: &str) -> MockHttp {
            MockHttp::with(200, body)
        }

        pub fn seen(&self) -> Vec<Request> {
            self.requests.lock().unwrap().clone()
        }
    }

    impl Http for MockHttp {
        fn send(&self, request: &Request) -> Result<Response> {
            self.requests.lock().unwrap().push(request.clone());
            self.responses
                .lock()
                .unwrap()
                .pop_front()
                .ok_or_else(|| Error::Other("MockHttp has no response queued".into()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::MockHttp;
    use super::*;

    #[test]
    fn user_agent_carries_the_version() {
        let ua = user_agent();
        assert!(ua.starts_with("maxtokens/"), "{ua}");
        assert!(ua.len() > "maxtokens/".len());
    }

    #[test]
    fn ureq_agent_builds() {
        let UreqHttp { agent } = UreqHttp::new().unwrap();
        let config = agent.config();
        match config.user_agent() {
            ureq::config::AutoHeaderValue::Provided(v) => assert_eq!(v.as_str(), user_agent()),
            other => panic!("user agent not set: {other:?}"),
        }
        assert_eq!(config.timeouts().global, Some(REQUEST_TIMEOUT));
        assert!(!config.http_status_as_error());
        assert_eq!(config.max_redirects(), 0);
    }

    #[test]
    fn get_json_maps_status_codes() {
        let req = Request::get("https://example.invalid/x").bearer("k");

        let http = MockHttp::with(401, "");
        let err = get_json(&http, Provider::Zai, &req).unwrap_err();
        assert!(
            matches!(err, Error::Unauthorized { status: 401, .. }),
            "{err}"
        );
        assert!(err.to_string().contains("ZAI_API_KEY"), "{err}");

        let http = MockHttp::with(429, "{\"error\":\"slow down\"}");
        let err = get_json(&http, Provider::Zai, &req).unwrap_err();
        match err {
            Error::Http { status, body, .. } => {
                assert_eq!((status, body.as_str()), (429, "{\"error\":\"slow down\"}"))
            }
            other => panic!("{other:?}"),
        }

        let http = MockHttp::with(204, "");
        let ok = get_json(&http, Provider::Zai, &req).unwrap();
        assert_eq!(ok.status, 204);

        let seen = http.seen();
        assert_eq!(seen.len(), 1);
        assert_eq!(
            seen[0].headers[0],
            ("Authorization", "Bearer k".to_string())
        );
    }

    #[test]
    fn mock_records_requests() {
        let http = MockHttp::ok("{}");
        let req = Request::get("https://example.invalid/").header("Accept", "application/json");
        http.send(&req).unwrap();
        let seen = http.seen();
        assert_eq!(seen[0].url, "https://example.invalid/");
        assert_eq!(seen[0].headers[0].0, "Accept");
        assert!(http.send(&req).is_err(), "nothing queued");
    }

    #[test]
    fn get_text_returns_the_body_or_names_the_status() {
        let url = "https://example.invalid/latest";
        let http = MockHttp::with(200, r#"{"tag_name":"v0.1.1"}"#);
        let body = get_text(&http, url, "application/vnd.github+json").unwrap();
        assert_eq!(body, r#"{"tag_name":"v0.1.1"}"#);
        assert_eq!(
            http.seen()[0].headers[0],
            ("Accept", "application/vnd.github+json".to_string())
        );

        let http = MockHttp::with(403, r#"{"message":"rate limit"}"#);
        let err = get_text(&http, url, "*/*").unwrap_err().to_string();
        assert_eq!(
            err,
            "HTTP 403 from https://example.invalid/latest: {\"message\":\"rate limit\"}"
        );
    }

    struct Offline;
    impl Http for Offline {
        fn send(&self, _request: &Request) -> Result<Response> {
            Err(Error::Transport {
                provider: String::new(),
                url: "https://example.invalid/latest".into(),
                message: "timed out".into(),
            })
        }
    }

    #[test]
    fn get_text_transport_errors_read_as_sentences() {
        let err = get_text(&Offline, "https://example.invalid/latest", "*/*").unwrap_err();
        // No leading ": " from the empty provider field.
        assert_eq!(
            err.to_string(),
            "request to https://example.invalid/latest failed: timed out"
        );
    }
}
