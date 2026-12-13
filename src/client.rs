use crate::{Error, Result, canonical_json, canonical_request, digest, parse_json_strict};
use base64::{Engine, engine::general_purpose::STANDARD};
use ed25519_dalek::{Signer, SigningKey, pkcs8::DecodePrivateKey};
pub use reqwest::Method;
use reqwest::{Url, redirect::Policy};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fmt,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use uuid::Uuid;
use zeroize::Zeroizing;

/// Trusted deployment configuration. Debug output redacts credentials.
pub struct Config {
    pub base_url: String,
    pub key_id: String,
    private_key: Zeroizing<String>,
    pub timeout: Duration,
    pub max_retries: u8,
    pub max_response_bytes: usize,
    /// Explicit loopback-only HTTP option for local tests. Default false.
    pub allow_insecure_localhost: bool,
    /// Additional trusted DER CA certificates; certificate verification stays on.
    pub additional_root_certificates: Vec<Vec<u8>>,
}
impl Config {
    /// Configures one merchant. Construction does not make a network request.
    pub fn new(
        base_url: impl Into<String>,
        key_id: impl Into<String>,
        private_key: impl Into<String>,
    ) -> Self {
        Self {
            base_url: base_url.into(),
            key_id: key_id.into(),
            private_key: Zeroizing::new(private_key.into()),
            timeout: Duration::from_secs(30),
            max_retries: 0,
            max_response_bytes: 8 << 20,
            allow_insecure_localhost: false,
            additional_root_certificates: vec![],
        }
    }
}
impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("credentials", &"[REDACTED]")
            .field("timeout", &self.timeout)
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

struct Token {
    value: Zeroizing<String>,
    expires: Instant,
}
struct Inner {
    base: Url,
    key_id: String,
    key: SigningKey,
    http: reqwest::Client,
    max_retries: u8,
    max_response: usize,
    allow_insecure_localhost: bool,
    token: Mutex<Option<Token>>,
    /// Wallet customer session refreshes in flight, one per customer key,
    /// shared by every portal facade of this client.
    wallet_refresh: crate::wallet::WalletRefreshFlights,
}
/// Cloneable asynchronous client. Clones share the token cache and HTTP pool.
#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}
impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LunixiClient { credentials: [REDACTED] }")
    }
}

/// A request to a documented merchant API. Do not accept Path/BaseURL from an
/// untrusted incoming request. Endpoint-specific schemas remain the caller's job.
pub struct Request {
    pub method: Method,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub body: Option<Value>,
    pub idempotency_key: Option<String>,
}
impl Request {
    /// Creates an unsigned request description; Client::send validates/signs it.
    pub fn new(method: Method, path: impl Into<String>) -> Self {
        Self {
            method,
            path: path.into(),
            query: vec![],
            body: None,
            idempotency_key: None,
        }
    }
    /// Sets the JSON body. The transport canonicalizes the actual sent bytes.
    pub fn json(mut self, body: Value) -> Self {
        self.body = Some(body);
        self
    }
    /// Sets a persisted key, reused unchanged on automatic retries.
    pub fn idempotency_key(mut self, key: impl Into<String>) -> Self {
        self.idempotency_key = Some(key.into());
        self
    }
}
/// Preserved gateway response. Debug output excludes the body and data.
pub struct Response {
    pub status: u16,
    pub request_id: Option<String>,
    pub envelope: Option<Value>,
    pub data: Option<Value>,
    pub page_info: Option<Value>,
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
}
impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LunixiResponse")
            .field("status", &self.status)
            .field("request_id", &self.request_id)
            .finish_non_exhaustive()
    }
}
impl Response {
    /// Decodes the data member without discarding the original envelope.
    pub fn decode_data<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_value(self.data.clone().ok_or(Error::Response("missing data"))?)
            .map_err(|_| Error::Response("data schema"))
    }
}
impl Client {
    /// Builds a secure reusable client. HTTPS and no redirects are mandatory,
    /// except explicitly enabled loopback HTTP tests. No network is performed.
    pub fn new(config: Config) -> Result<Self> {
        let base = Url::parse(&config.base_url).map_err(|_| Error::Invalid("BaseURL"))?;
        let loopback = is_loopback(&base);
        if base.host_str().is_none()
            || !base.username().is_empty()
            || base.password().is_some()
            || base.query().is_some()
            || base.fragment().is_some()
            || base.path() != "/"
            || (base.scheme() != "https"
                && !(base.scheme() == "http" && config.allow_insecure_localhost && loopback))
        {
            return Err(Error::Invalid("HTTPS origin"));
        }
        if !safe_header(&config.key_id, 200)
            || config.timeout.is_zero()
            || config.timeout > Duration::from_secs(120)
            || config.max_retries > 5
            || config.max_response_bytes == 0
            || config.max_response_bytes > 32 << 20
        {
            return Err(Error::Invalid("client configuration"));
        }
        let key = parse_key(&config.private_key)?;
        let mut builder = reqwest::Client::builder()
            .redirect(Policy::none())
            .referer(false)
            .no_proxy()
            .retry(reqwest::retry::never())
            .timeout(config.timeout)
            .connect_timeout(config.timeout.min(Duration::from_secs(10)))
            .user_agent(concat!("lunixi-rust/", env!("CARGO_PKG_VERSION")));
        if config.additional_root_certificates.len() > 8 {
            return Err(Error::Invalid("CA certificate count"));
        }
        for cert in &config.additional_root_certificates {
            if cert.len() > 64 << 10 {
                return Err(Error::Invalid("CA certificate size"));
            }
            builder = builder.add_root_certificate(
                reqwest::Certificate::from_der(cert)
                    .map_err(|_| Error::Invalid("CA certificate"))?,
            );
        }
        let http = builder.build().map_err(|_| Error::Invalid("TLS client"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                base,
                key_id: config.key_id,
                key,
                http,
                max_retries: config.max_retries,
                max_response: config.max_response_bytes,
                allow_insecure_localhost: config.allow_insecure_localhost,
                token: Mutex::new(None),
                wallet_refresh: crate::wallet::WalletRefreshFlights::default(),
            }),
        })
    }
    pub(crate) fn allow_insecure_localhost(&self) -> bool {
        self.inner.allow_insecure_localhost
    }
    /// The wallet customer session refreshes in flight of this client.
    pub(crate) fn wallet_refresh_flights(&self) -> &crate::wallet::WalletRefreshFlights {
        &self.inner.wallet_refresh
    }
    /// Clears the token cache. Key rotation requires a new Client.
    pub async fn invalidate_token(&self) {
        *self.inner.token.lock().await = None;
    }
    /// Sends a validated signed public merchant request. Retry only occurs for
    /// GET or a caller-provided stable key; unkeyed mutations never retry.
    pub async fn send(&self, request: Request) -> Result<Response> {
        self.send_binary(request, JSON_ACCEPT).await
    }
    /// Same as `send` with another `Accept` header (a binary document). A
    /// non-JSON answer is kept as `Response::bytes` within
    /// `max_response_bytes`; a JSON answer (the gateway envelope of an error)
    /// is decoded as usual.
    pub(crate) async fn send_binary(
        &self,
        request: Request,
        accept: &'static str,
    ) -> Result<Response> {
        self.send_as(request, accept, None).await
    }
    /// Same as `send_binary`, with `X-Actor-Id` (the person in the
    /// organization acting) on endpoints that record a person's action.
    pub(crate) async fn send_as(
        &self,
        request: Request,
        accept: &'static str,
        actor_id: Option<&str>,
    ) -> Result<Response> {
        let path = request.path.clone();
        let response = self
            .dispatch_as(request, accept, true, actor_id)
            .await?
            .response;
        if (200..300).contains(&response.status) || split_pending(&path, &response) {
            if crate::money::fiat_route(&path)
                && let Some(value) = &response.envelope
            {
                crate::money::validate_fields(value, true)?;
            }
            return Ok(response);
        }
        Err(api_error(&response))
    }
    /// Validates, signs and sends one request. Any HTTP answer is `Ok` (after
    /// the automatic retries when `retry` is true); `Err` is a local
    /// validation failure, a transport failure or an unreadable answer.
    /// `retry: false` sends once (the 401 re-authentication still happens);
    /// the caller runs its own attempts.
    pub(crate) async fn dispatch(
        &self,
        request: Request,
        accept: &'static str,
        retry: bool,
    ) -> Result<Exchange> {
        self.dispatch_as(request, accept, retry, None).await
    }
    /// `dispatch` with an optional `X-Actor-Id`.
    pub(crate) async fn dispatch_as(
        &self,
        request: Request,
        accept: &'static str,
        retry: bool,
        actor_id: Option<&str>,
    ) -> Result<Exchange> {
        self.dispatch_with(
            request,
            accept,
            SendOptions {
                retry,
                actor_id,
                ..SendOptions::default()
            },
        )
        .await
    }
    /// `dispatch` with every per-request option (see [`SendOptions`]).
    pub(crate) async fn dispatch_with(
        &self,
        request: Request,
        accept: &'static str,
        options: SendOptions<'_>,
    ) -> Result<Exchange> {
        let SendOptions {
            retry,
            actor_id,
            bearer,
            reauth,
            end_user_ip,
        } = options;
        validate_path(&request.path)?;
        if actor_id.is_some_and(|actor| !valid_actor_id(actor)) {
            return Err(Error::Invalid("actor id (X-Actor-Id)"));
        }
        if bearer.is_some_and(|token| !safe_header(token, 8192)) {
            return Err(Error::Invalid("bearer token"));
        }
        if end_user_ip.is_some_and(|ip| ip.parse::<std::net::IpAddr>().is_err()) {
            return Err(Error::Invalid("end-user IP (IPv4 or IPv6)"));
        }
        if ![
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ]
        .contains(&request.method)
        {
            return Err(Error::Invalid("HTTP method"));
        }
        let key_rule = crate::route_table::key_rule(&request.path);
        if request
            .idempotency_key
            .as_ref()
            .is_some_and(|k| !key_rule(k))
        {
            return Err(Error::Invalid("idempotency key"));
        }
        if request.body.is_some() && request.method == Method::GET {
            return Err(Error::Invalid("GET body"));
        }
        validate_payment_body(&request.path, request.body.as_ref())?;
        if request.method == Method::POST && financial_mutation(&request.path) {
            require_key(request.idempotency_key.as_deref().unwrap_or(""))?;
        }

        if crate::money::fiat_route(&request.path)
            && let Some(value) = &request.body
        {
            crate::money::validate_fields(value, false)?;
        }
        let body = request.body.as_ref().map(canonical_json).transpose()?;
        if body.as_ref().is_some_and(|b| b.len() > 8 << 20) {
            return Err(Error::Invalid("request body size"));
        }
        let mut url = self.inner.base.clone();
        url.set_path(&request.path);
        if !request.query.is_empty() {
            url.query_pairs_mut().extend_pairs(request.query.iter());
        }
        if url.as_str().len() > 16384 {
            return Err(Error::Invalid("request URL length"));
        }
        let path = if let Some(query) = url.query() {
            format!("{}?{query}", url.path())
        } else {
            url.path().to_owned()
        };
        let safe = request.method == Method::GET || request.idempotency_key.is_some();
        let max_retries = if retry { self.inner.max_retries } else { 0 };
        let mut refreshed = false;
        let mut retries = 0;
        loop {
            let token = match bearer {
                Some(customer) => Zeroizing::new(customer.to_owned()),
                None => self.access_token().await?,
            };
            let result = self
                .exchange(
                    &request.method,
                    &url,
                    &path,
                    body.as_deref(),
                    Headers {
                        idempotency_key: request.idempotency_key.as_deref(),
                        actor_id,
                        token: Some(&token),
                        accept,
                        end_user_ip,
                    },
                )
                .await;
            match result {
                Ok(answer)
                    if (200..300).contains(&answer.response.status)
                        || split_pending(&request.path, &answer.response) =>
                {
                    return Ok(answer);
                }
                Ok(answer)
                    if answer.response.status == 401
                        && safe
                        && !refreshed
                        && reauth
                        && bearer.is_none() =>
                {
                    let mut cache = self.inner.token.lock().await;
                    if cache
                        .as_ref()
                        .is_some_and(|t| t.value.as_str() == token.as_str())
                    {
                        *cache = None
                    }
                    refreshed = true;
                }
                result => {
                    let again = match &result {
                        Err(Error::Transport | Error::Response(_)) => true,
                        Ok(answer) => [429, 500, 502, 503, 504].contains(&answer.response.status),
                        _ => false,
                    };
                    if safe && again && retries < max_retries {
                        tokio::time::sleep(Duration::from_millis(100u64 << retries)).await;
                        retries += 1;
                        continue;
                    }
                    return result;
                }
            }
        }
    }
    /// Configured automatic retries (`Config::max_retries`).
    pub(crate) fn max_retries(&self) -> u8 {
        self.inner.max_retries
    }
    /// PUT of `body` to a presigned storage URL (a payment-link image). It
    /// does not take the gateway path: no access token, no `X-Key-Id`,
    /// `X-Date`, `X-Nonce`, `X-Signature`, `Digest` or `Idempotency-Key` is
    /// sent, only `headers` (the `uploadHeaders` the URL was signed for).
    /// Not retried; redirects are not followed. A non-2xx answer is
    /// `Error::Api` with the storage status and its error code when present.
    pub(crate) async fn put_presigned(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<()> {
        let url = upload_url(url, self.inner.allow_insecure_localhost)?;
        let mut request = self.inner.http.request(Method::PUT, url);
        for (name, value) in headers {
            if !upload_header_allowed(name) {
                return Err(Error::Invalid("upload header"));
            }
            let name = reqwest::header::HeaderName::from_bytes(name.as_bytes())
                .map_err(|_| Error::Invalid("upload header"))?;
            let value = reqwest::header::HeaderValue::from_str(value)
                .map_err(|_| Error::Invalid("upload header"))?;
            request = request.header(name, value);
        }
        let mut response = request
            .body(body.to_vec())
            .send()
            .await
            .map_err(|_| Error::Transport)?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let mut raw = vec![];
        while let Ok(Some(chunk)) = response.chunk().await {
            if raw.len() + chunk.len() > 64 << 10 {
                break;
            }
            raw.extend_from_slice(&chunk);
        }
        Err(Error::Api {
            status,
            code: storage_error_code(&raw).unwrap_or("HTTP_ERROR").to_owned(),
            request_id: None,
        })
    }
    /// PUT of one bulk screening file part to its signed storage URL: only
    /// the body (its length is set by the HTTP client), no access token,
    /// signature or key. Returns the part's `ETag`, verbatim. Not retried.
    pub(crate) async fn put_part(&self, url: &str, body: &[u8]) -> Result<String> {
        let url = upload_url(url, self.inner.allow_insecure_localhost)?;
        let mut response = self
            .inner
            .http
            .request(Method::PUT, url)
            .body(body.to_vec())
            .send()
            .await
            .map_err(|_| Error::Transport)?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .filter(|etag| !etag.is_empty())
                .map(str::to_owned)
                .ok_or(Error::Api {
                    status,
                    code: "STORAGE_ETAG_MISSING".to_owned(),
                    request_id: None,
                });
        }
        let mut raw = vec![];
        while let Ok(Some(chunk)) = response.chunk().await {
            if raw.len() + chunk.len() > 64 << 10 {
                break;
            }
            raw.extend_from_slice(&chunk);
        }
        Err(Error::Api {
            status,
            code: storage_error_code(&raw).unwrap_or("HTTP_ERROR").to_owned(),
            request_id: None,
        })
    }
    async fn access_token(&self) -> Result<Zeroizing<String>> {
        // Holding the async mutex across one auth request gives single-flight
        // acquisition. Cancellation drops the lock without claiming a token.
        let mut cache = self.inner.token.lock().await;
        if let Some(t) = cache.as_ref().filter(|t| Instant::now() < t.expires) {
            return Ok(Zeroizing::new(t.value.to_string()));
        }
        let url = self
            .inner
            .base
            .join("api/v1/auth/token")
            .map_err(|_| Error::Invalid("auth URL"))?;
        let r = self
            .exchange(
                &Method::POST,
                &url,
                "/api/v1/auth/token",
                None,
                Headers {
                    idempotency_key: None,
                    actor_id: None,
                    token: None,
                    accept: JSON_ACCEPT,
                    end_user_ip: None,
                },
            )
            .await?
            .response;
        if !(200..300).contains(&r.status) {
            return Err(api_error(&r));
        }
        let auth = r.data.as_ref().ok_or(Error::Response("auth data"))?;
        let value = auth
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|v| safe_header(v, 8192))
            .ok_or(Error::Response("access token"))?;
        let ttl = auth
            .get("expires_in")
            .and_then(Value::as_u64)
            .filter(|v| *v > 0 && *v <= 86400)
            .ok_or(Error::Response("token expiry"))?;
        let duration = Duration::from_secs(ttl);
        let skew = if ttl <= 30 {
            duration / 2
        } else {
            Duration::from_secs(30)
        };
        *cache = Some(Token {
            value: Zeroizing::new(value.to_owned()),
            expires: Instant::now() + duration - skew,
        });
        Ok(Zeroizing::new(value.to_owned()))
    }
    async fn exchange(
        &self,
        method: &Method,
        url: &Url,
        path: &str,
        body: Option<&[u8]>,
        headers: Headers<'_>,
    ) -> Result<Exchange> {
        let Headers {
            idempotency_key: key,
            actor_id,
            token,
            accept,
            end_user_ip,
        } = headers;
        let nonce = Uuid::new_v4().to_string();
        let date = crate::timestamp::format_rfc3339_millis(std::time::SystemTime::now());
        let digest = body.map(digest);
        let canonical = canonical_request(method.as_str(), path, &date, &nonce, digest.as_deref());
        let signature = STANDARD.encode(self.inner.key.sign(canonical.as_bytes()).to_bytes());
        let mut request = self
            .inner
            .http
            .request(method.clone(), url.clone())
            .header("Accept", accept)
            .header("X-Key-Id", &self.inner.key_id)
            .header("X-Date", date)
            .header("X-Nonce", nonce)
            .header("X-Signature", signature);
        if let Some(b) = body {
            request = request
                .header("Digest", digest.ok_or(Error::Invalid("digest"))?)
                .header("Content-Type", "application/json")
                .body(b.to_vec())
        }
        if let Some(k) = key {
            request = request.header("Idempotency-Key", k)
        }
        if let Some(actor) = actor_id {
            request = request.header("X-Actor-Id", actor)
        }
        if let Some(ip) = end_user_ip {
            request = request.header("X-Lunixi-End-User-Ip", ip)
        }
        if let Some(t) = token {
            request = request.bearer_auth(t)
        }
        let mut response = request.send().await.map_err(|_| Error::Transport)?;
        let status = response.status().as_u16();
        let request_id = response
            .headers()
            .get("X-Request-Id")
            .and_then(|h| h.to_str().ok())
            .filter(|s| safe_header(s, 200))
            .map(str::to_owned);
        let retry_after = response
            .headers()
            .get("Retry-After")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.trim().parse::<u64>().ok());
        let content_type = response
            .headers()
            .get("Content-Type")
            .and_then(|h| h.to_str().ok())
            .map(str::to_owned);
        if response
            .content_length()
            .is_some_and(|n| n > self.inner.max_response as u64)
        {
            return Err(Error::Response("size limit"));
        }
        let mut raw = vec![];
        while let Some(chunk) = response
            .chunk()
            .await
            .map_err(|_| Error::Response("read failure"))?
        {
            if chunk.len() > self.inner.max_response.saturating_sub(raw.len()) {
                return Err(Error::Response("size limit"));
            }
            raw.extend_from_slice(&chunk)
        }
        let declared_json = content_type
            .as_ref()
            .is_some_and(|s| s.to_ascii_lowercase().contains("json"));
        let binary = accept != JSON_ACCEPT;
        let looks_json = declared_json
            || (!binary
                && raw
                    .iter()
                    .find(|b| !b.is_ascii_whitespace())
                    .is_some_and(|b| *b == b'{' || *b == b'['));
        let mut r = Response {
            status,
            request_id,
            envelope: None,
            data: None,
            page_info: None,
            bytes: vec![],
            content_type,
        };
        if looks_json {
            let value = parse_json_strict(&raw).map_err(|_| Error::Response("JSON body"))?;
            r.data = Some(value.get("data").cloned().unwrap_or_else(|| value.clone()));
            r.page_info = value.get("pageInfo").cloned();
            r.envelope = Some(value)
        } else {
            r.bytes = raw
        }
        Ok(Exchange {
            response: r,
            retry_after,
        })
    }
}
pub(crate) const JSON_ACCEPT: &str = "application/json";
/// One HTTP answer with the transport details that `Response` does not carry.
pub(crate) struct Exchange {
    pub(crate) response: Response,
    /// `Retry-After` in whole seconds, when the answer carried one.
    pub(crate) retry_after: Option<u64>,
}
/// Per-request headers of one exchange.
struct Headers<'a> {
    idempotency_key: Option<&'a str>,
    actor_id: Option<&'a str>,
    token: Option<&'a str>,
    accept: &'static str,
    end_user_ip: Option<&'a str>,
}
/// Per-request options of `dispatch_with`.
#[derive(Clone, Copy)]
pub(crate) struct SendOptions<'a> {
    /// Automatic retries of a GET or a keyed request (`false`: one attempt).
    pub(crate) retry: bool,
    /// `X-Actor-Id`.
    pub(crate) actor_id: Option<&'a str>,
    /// Sent as `Authorization: Bearer` instead of the merchant access token
    /// (the wallet customer session); a 401 is then returned, never answered
    /// by minting a merchant token.
    pub(crate) bearer: Option<&'a str>,
    /// `false`: a 401 is returned at once (a verdict on the request).
    pub(crate) reauth: bool,
    /// `X-Lunixi-End-User-Ip` (a signal only; not signed).
    pub(crate) end_user_ip: Option<&'a str>,
}
impl Default for SendOptions<'_> {
    fn default() -> Self {
        Self {
            retry: true,
            actor_id: None,
            bearer: None,
            reauth: true,
            end_user_ip: None,
        }
    }
}
fn is_loopback(url: &Url) -> bool {
    url.host_str().is_some_and(|h| {
        h == "localhost"
            || h.parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
            || h.strip_prefix('[')
                .and_then(|v| v.strip_suffix(']'))
                .and_then(|v| v.parse::<std::net::IpAddr>().ok())
                .is_some_and(|ip| ip.is_loopback())
    })
}
/// An absolute HTTPS URL without credentials or fragment (HTTP only for an
/// explicitly allowed loopback test host).
/// The `X-Actor-Id` format the gateway accepts: 1–64 characters of letters,
/// digits and `. _ @ + -`.
pub(crate) fn valid_actor_id(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._@+-".contains(&b))
}
pub(crate) fn upload_url(value: &str, allow_insecure_localhost: bool) -> Result<Url> {
    let url = Url::parse(value).map_err(|_| Error::Invalid("upload URL"))?;
    let scheme_allowed = url.scheme() == "https"
        || (url.scheme() == "http" && allow_insecure_localhost && is_loopback(&url));
    if !scheme_allowed
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || value.len() > 16384
    {
        return Err(Error::Invalid("upload URL"));
    }
    Ok(url)
}
/// Credentials and transport framing never come from `uploadHeaders`.
pub(crate) fn upload_header_allowed(name: &str) -> bool {
    ![
        "authorization",
        "proxy-authorization",
        "cookie",
        "host",
        "content-length",
        "transfer-encoding",
        "connection",
        "x-key-id",
        "x-date",
        "x-nonce",
        "x-signature",
        "digest",
        "idempotency-key",
    ]
    .contains(&name.to_ascii_lowercase().as_str())
}
/// S3-compatible storage answers errors as XML: `<Error><Code>AccessDenied</Code>…`.
fn storage_error_code(raw: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(raw).ok()?;
    let start = text.find("<Code>")? + "<Code>".len();
    let code = &text[start..start + text[start..].find("</Code>")?];
    ((1..=64).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'))
        .then_some(code)
}
fn parse_key(value: &str) -> Result<SigningKey> {
    if value.contains("-----BEGIN") {
        return SigningKey::from_pkcs8_pem(value).map_err(|_| Error::Invalid("Ed25519 PKCS8 key"));
    }
    let raw = Zeroizing::new(
        STANDARD
            .decode(value.trim())
            .map_err(|_| Error::Invalid("base64 private key"))?,
    );
    if let Ok(key) = SigningKey::from_pkcs8_der(&raw) {
        return Ok(key);
    }
    if let Ok(seed) = <&[u8; 32]>::try_from(raw.as_slice()) {
        return Ok(SigningKey::from_bytes(seed));
    }
    if let Ok(pair) = <&[u8; 64]>::try_from(raw.as_slice()) {
        return SigningKey::from_keypair_bytes(pair)
            .map_err(|_| Error::Invalid("Ed25519 private/public pair"));
    }
    Err(Error::Invalid("Ed25519 PKCS8 key or seed"))
}
pub(crate) fn safe_header(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}
pub(crate) fn valid_key(s: &str) -> bool {
    s.len() >= 16 && safe_header(s, 128)
}
pub(crate) fn require_key(s: &str) -> Result<()> {
    if valid_key(s) {
        Ok(())
    } else {
        Err(Error::Invalid("stable idempotency key (16-128 ASCII)"))
    }
}
pub(crate) fn valid_id(s: &str) -> Result<&str> {
    if s.len() > 200
        || s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        || s == "."
        || s == ".."
    {
        Err(Error::Invalid("resource ID"))
    } else {
        Ok(s)
    }
}
/// The customer-portal link routes of subscriptions live on the panel API;
/// they are the only `/api/panel/` paths a merchant key may call.
pub(crate) const PORTAL_PANEL_BASE: &str = "/api/panel/v1/subscriptions/portal";
const PORTAL_PANEL_PREFIX: &str = "/api/panel/v1/subscriptions/portal/";
/// The wallet customer portal routes (`/api/portal/v1/wallet/me/*`), called
/// with a customer session's bearer token and the merchant key's signature.
pub(crate) const WALLET_PORTAL_BASE: &str = "/api/portal/v1/wallet";
const WALLET_PORTAL_PREFIX: &str = "/api/portal/v1/wallet/";
fn validate_path(path: &str) -> Result<()> {
    // An encoded slash (`a%2Fb` in an identifier) must not hide a `..`
    // segment or the auth routes from the checks below.
    let decoded = path.replace("%2F", "/").replace("%2f", "/");
    if decoded.split('/').any(|s| s == "." || s == "..")
        || decoded.starts_with("/api/v1/auth/")
        || decoded == "/api/v1/auth"
    {
        return Err(Error::Invalid("merchant API path"));
    }
    let merchant = path.starts_with("/api/v1/")
        || path.starts_with(PORTAL_PANEL_PREFIX)
        || path.starts_with(WALLET_PORTAL_PREFIX);
    if !merchant
        || path.len() > 4096
        || path.contains("//")
        || path.split('/').any(|s| s == "." || s == "..")
        || path == "/api/v1/auth"
        || path.starts_with("/api/v1/auth/")
        || !path_characters(path)
    {
        Err(Error::Invalid("merchant API path"))
    } else {
        Ok(())
    }
}
/// Unreserved characters, `/`, `:` and `%HH` escapes (an encoded path
/// identifier such as `a%2Fb`). An escaped dot is refused: URL parsing would
/// read `%2E%2E` as a `..` segment.
fn path_characters(path: &str) -> bool {
    let bytes = path.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' {
            let escape = bytes.get(i + 1..i + 3);
            let Some([high, low]) = escape else {
                return false;
            };
            if !high.is_ascii_hexdigit()
                || !low.is_ascii_hexdigit()
                || (*high == b'2' && low.eq_ignore_ascii_case(&b'e'))
            {
                return false;
            }
            i += 3;
            continue;
        }
        if !(b.is_ascii_alphanumeric() || b"-._~/:".contains(&b)) {
            return false;
        }
        i += 1;
    }
    true
}
fn validate_payment_body(path: &str, body: Option<&Value>) -> Result<()> {
    let segments: Vec<_> = path.trim_start_matches('/').split('/').collect();
    let optional_operation = segments.len() == 5
        && segments[..3] == ["api", "v1", "payments"]
        && matches!(segments[4], "capture" | "refund")
        || segments.len() == 6
            && segments[..4] == ["api", "v1", "payments", "split"]
            && segments[5] == "refund";
    if optional_operation {
        if let Some(amount) = body.and_then(|value| value.get("amount")) {
            crate::money::parse_minor(
                amount
                    .as_str()
                    .ok_or(Error::Invalid("explicit operation amount"))?,
                true,
                false,
            )?;
        }
        return Ok(());
    }
    if ![
        "/api/v1/payments/intents",
        "/api/v1/payments/marketplace/intents",
        "/api/v1/payments/direct/payment",
    ]
    .contains(&path)
    {
        return Ok(());
    }
    let object = body
        .and_then(Value::as_object)
        .ok_or(Error::Invalid("payment JSON object"))?;
    if ["price", "paidPrice", "autoCapture"]
        .iter()
        .any(|k| object.contains_key(*k))
    {
        return Err(Error::Invalid("removed payment field"));
    }
    if object
        .get("amount")
        .and_then(Value::as_str)
        .is_none_or(|v| crate::money::parse_minor(v, true, false).is_err())
    {
        return Err(Error::Invalid("positive integer minor-unit amount"));
    }
    Ok(())
}
pub(crate) fn api_error(r: &Response) -> Error {
    if let Some(error) = wallet_fee_error(r) {
        return error;
    }
    Error::Api {
        status: r.status,
        code: error_code(r).unwrap_or_else(|| "HTTP_ERROR".to_owned()),
        request_id: r.request_id.clone(),
    }
}
/// The wallet fee refusals recognised from an answer: a bulk payout whose
/// balance does not cover its fees (with the allow-listed amounts) and a start
/// whose quoted fee is stale. The gateway message is read only to recognise the
/// second one; it is never kept.
pub(crate) fn wallet_fee_error(r: &Response) -> Option<Error> {
    let envelope = r.envelope.as_ref()?;
    let code = error_code(r)?;
    if code == crate::wallet_fee_error_code::BULK_INSUFFICIENT_FUNDS {
        return Some(Error::WalletBulkInsufficientFunds {
            details: safe_text_details(
                envelope.get("details"),
                crate::WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS,
            ),
            request_id: r.request_id.clone(),
        });
    }
    let message = envelope.get("message").and_then(Value::as_str);
    if code == crate::wallet_fee_error_code::VALIDATION
        && crate::is_wallet_fee_requote_required(&code, message)
    {
        return Some(Error::WalletFeeRequoteRequired {
            status: r.status,
            code,
            request_id: r.request_id.clone(),
        });
    }
    None
}
/// The listed keys of `details` whose value is a short code-like text (1–64
/// letters, digits and `_ . : -`): an amount in minor units, a currency.
fn safe_text_details(details: Option<&Value>, keys: &[&str]) -> BTreeMap<String, String> {
    let Some(details) = details.and_then(Value::as_object) else {
        return BTreeMap::new();
    };
    keys.iter()
        .filter_map(|key| {
            let text = details.get(*key)?.as_str()?;
            let safe = (1..=64).contains(&text.len())
                && text
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b));
            safe.then(|| ((*key).to_owned(), text.to_owned()))
        })
        .collect()
}
/// The envelope's `code` when it is a safe identifier.
pub(crate) fn error_code(r: &Response) -> Option<String> {
    r.envelope
        .as_ref()
        .and_then(|v| v.get("code"))
        .and_then(Value::as_str)
        .filter(|s| {
            s.len() <= 128
                && !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
        })
        .map(str::to_owned)
}
fn split_pending(path: &str, r: &Response) -> bool {
    if path != "/api/v1/payments/split" || r.status != 400 {
        return false;
    }
    let Some(data) = r.data.as_ref() else {
        return false;
    };
    data.get("splitPaymentId")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
        && data.get("status").and_then(Value::as_str).is_some_and(|s| {
            [
                "COMPOSING",
                "AUTHORIZING",
                "AWAITING_3DS",
                "AWAITING_ACTION",
                "AWAITING_CREDIT_APPROVAL",
                "AWAITING_REPLACEMENT_CARD",
                "AUTHORIZED",
                "CAPTURING",
            ]
            .contains(&s)
        })
}

fn financial_mutation(path: &str) -> bool {
    path == "/api/v1/payments/intents"
        || path == "/api/v1/payments/direct/payment"
        || path == "/api/v1/payments/marketplace/intents"
        || path == "/api/v1/payments/split"
        || (path.starts_with("/api/v1/payments/")
            && ["/capture", "/refund", "/refund-to-wallet", "/void"]
                .iter()
                .any(|suffix| path.ends_with(suffix)))
}
