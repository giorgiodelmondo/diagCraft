//! The HTTP layer, injectable so tests replay recorded responses without network: a
//! [`Transport`] posts one request and returns the status and a body reader (read as it streams).
//! [`UreqTransport`] is the real one (blocking `ureq` over rustls, on the assistant's thread).

use crate::credentials::ApiKey;
use std::fmt;
use std::io::Read;
use std::time::Duration;

/// The Messages API version (`anthropic-version`).
pub const API_VERSION: &str = "2026-10-21";
/// The API's base URL.
pub const DEFAULT_BASE_URL: &str = "https://api.anthropic.com";

/// One POST.
#[derive(Clone)]
pub struct HttpRequest {
    pub url: String,
    /// Lower-case names.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpRequest {
    /// The value of header `name` (lower case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

impl fmt::Debug for HttpRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let headers: Vec<(&str, String)> = self
            .headers
            .iter()
            .map(|(k, v)| (k.as_str(), if k == "x-api-key" { crate::credentials::mask_key(v) } else { v.clone() }))
            .collect();
        f.debug_struct("HttpRequest")
            .field("url", &self.url)
            .field("headers", &headers)
            .field("body_len", &self.body.len())
            .finish()
    }
}

/// The response: the status as soon as the headers arrived, the body as a stream.
pub struct HttpResponse {
    pub status: u16,
    pub body: Box<dyn Read + Send>,
}

impl fmt::Debug for HttpResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpResponse").field("status", &self.status).finish_non_exhaustive()
    }
}

/// Posts requests. `Err` is a transport failure (no HTTP response); an HTTP error status is an
/// `Ok` response whose body holds the API's error JSON.
pub trait Transport: Send + Sync {
    fn post(&self, request: &HttpRequest) -> Result<HttpResponse, String>;
}

/// The request headers: content type, `x-api-key`, `anthropic-version`, user agent and the
/// `anthropic-beta` list when not empty.
pub fn request_headers(key: &ApiKey, betas: &[&str]) -> Vec<(String, String)> {
    let mut h = vec![
        ("content-type".to_owned(), "application/json".to_owned()),
        ("x-api-key".to_owned(), key.expose().to_owned()),
        ("anthropic-version".to_owned(), API_VERSION.to_owned()),
        ("user-agent".to_owned(), concat!("DiagCraft/", env!("CARGO_PKG_VERSION")).to_owned()),
    ];
    if !betas.is_empty() {
        h.push(("anthropic-beta".to_owned(), betas.join(",")));
    }
    h
}

/// `base` + `/v1/messages`.
pub fn messages_url(base: &str) -> String {
    format!("{}/v1/messages", base.trim_end_matches('/'))
}

/// HTTPS with `ureq` (rustls, the OS certificate verifier, the proxy from the environment).
pub struct UreqTransport {
    agent: ureq::Agent,
}

impl UreqTransport {
    pub fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(30)))
            // The headers come once the request is accepted; the stream then sends pings.
            .timeout_recv_response(Some(Duration::from_secs(10 * 60)))
            .timeout_global(Some(Duration::from_secs(30 * 60)))
            .max_redirects(0)
            .build()
            .new_agent();
        UreqTransport { agent }
    }
}

impl Default for UreqTransport {
    fn default() -> Self {
        UreqTransport::new()
    }
}

impl fmt::Debug for UreqTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("UreqTransport")
    }
}

impl Transport for UreqTransport {
    fn post(&self, request: &HttpRequest) -> Result<HttpResponse, String> {
        let mut req = self.agent.post(&request.url);
        for (k, v) in &request.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let response = req.send(&request.body[..]).map_err(|e| e.to_string())?;
        let status = response.status().as_u16();
        let body = response.into_body().into_reader();
        Ok(HttpResponse { status, body: Box::new(body) })
    }
}
