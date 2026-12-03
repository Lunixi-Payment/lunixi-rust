//! Customer session tokens of the merchant-vouched wallet session: the token
//! store contract, an in-memory store, typed session errors and the
//! single-flight refresh.

use super::values::wallet_customer_session_error_code as code;
use crate::{Error, Result, WalletCustomerSessionErrorKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    fmt,
    future::Future,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::OnceCell;

/// One stored customer session: `{accessToken, refreshToken, sessionId,
/// expiresAt, refreshExpiresAt}` (epoch seconds). The tokens are secrets:
/// encrypt the record at rest (the serde form uses these camelCase names).
/// Debug output redacts the tokens.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WalletCustomerTokenRecord {
    /// `at_cust_…`, sent as `Authorization: Bearer` on portal calls.
    pub access_token: String,
    /// `at_custr_…`, rotated by every refresh (a reused one revokes the session).
    pub refresh_token: String,
    /// The gateway's session id.
    pub session_id: Option<String>,
    /// When the access token expires (epoch seconds).
    pub expires_at: i64,
    /// When the refresh token expires (epoch seconds).
    pub refresh_expires_at: i64,
}
impl fmt::Debug for WalletCustomerTokenRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WalletCustomerTokenRecord")
            .field("access_token", &"[REDACTED]")
            .field("refresh_token", &"[REDACTED]")
            .field("session_id", &self.session_id)
            .field("expires_at", &self.expires_at)
            .field("refresh_expires_at", &self.refresh_expires_at)
            .finish()
    }
}

/// What `save_session` stored (no tokens).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct WalletCustomerSessionInfo {
    /// The gateway's session id.
    pub session_id: Option<String>,
    /// When the access token expires (epoch seconds).
    pub expires_at: i64,
    /// When the refresh token expires (epoch seconds).
    pub refresh_expires_at: i64,
}

/// Where the portal keeps each customer's session tokens, one record per
/// customer key. Encrypt the records at rest. A failing store returns
/// [`Error::TokenStore`].
///
/// Refresh is single-flight per customer key inside one [`Client`](crate::Client).
/// Implement `with_lock` when several processes or servers share the store:
/// a refresh token sent twice revokes the whole session (401
/// `AUTH_REFRESH_REUSED`). The default runs `work` without a lock.
pub trait WalletCustomerTokenStore: Send + Sync {
    /// The customer's record, `None` when there is none.
    fn get(
        &self,
        customer_key: &str,
    ) -> impl Future<Output = Result<Option<WalletCustomerTokenRecord>>> + Send;
    /// Stores (replaces) the customer's record.
    fn set(
        &self,
        customer_key: &str,
        record: &WalletCustomerTokenRecord,
    ) -> impl Future<Output = Result<()>> + Send;
    /// Removes the customer's record.
    fn delete(&self, customer_key: &str) -> impl Future<Output = Result<()>> + Send;
    /// Runs `work` while holding a lock that other processes sharing the
    /// store respect, and returns its result.
    fn with_lock<T, F>(&self, customer_key: &str, work: F) -> impl Future<Output = Result<T>> + Send
    where
        T: Send,
        F: Future<Output = Result<T>> + Send,
    {
        let _ = customer_key;
        work
    }
}

/// In-memory token store: one process only (tests, single-process apps). It
/// hands out copies.
#[derive(Default)]
pub struct InMemoryWalletCustomerTokenStore {
    records: Mutex<HashMap<String, WalletCustomerTokenRecord>>,
}
impl InMemoryWalletCustomerTokenStore {
    /// An empty store.
    pub fn new() -> Self {
        Self::default()
    }
    fn records(&self) -> std::sync::MutexGuard<'_, HashMap<String, WalletCustomerTokenRecord>> {
        self.records.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
impl fmt::Debug for InMemoryWalletCustomerTokenStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("InMemoryWalletCustomerTokenStore")
    }
}
impl WalletCustomerTokenStore for InMemoryWalletCustomerTokenStore {
    async fn get(&self, customer_key: &str) -> Result<Option<WalletCustomerTokenRecord>> {
        Ok(self.records().get(customer_key).cloned())
    }
    async fn set(&self, customer_key: &str, record: &WalletCustomerTokenRecord) -> Result<()> {
        self.records()
            .insert(customer_key.to_owned(), record.clone());
        Ok(())
    }
    async fn delete(&self, customer_key: &str) -> Result<()> {
        self.records().remove(customer_key);
        Ok(())
    }
}

type Flight = Arc<OnceCell<Result<WalletCustomerTokenRecord>>>;

/// Refreshes in flight, one per customer key (owned by the `Client`).
#[derive(Default)]
pub(crate) struct WalletRefreshFlights {
    inflight: Mutex<HashMap<String, Flight>>,
}
impl WalletRefreshFlights {
    fn join(&self, customer_key: &str) -> Flight {
        self.inflight
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(customer_key.to_owned())
            .or_default()
            .clone()
    }
    fn leave(&self, customer_key: &str, flight: &Flight) {
        let mut map = self.inflight.lock().unwrap_or_else(PoisonError::into_inner);
        if map
            .get(customer_key)
            .is_some_and(|current| Arc::ptr_eq(current, flight))
        {
            map.remove(customer_key);
        }
    }
}

/// Sends one refresh and waits between store reads (the HTTP refresh in the
/// SDK; fakes in tests).
pub(crate) trait Refresher: Sync {
    fn refresh(&self, refresh_token: &str) -> impl Future<Output = Result<Value>> + Send;
    fn pause(&self, wait: Duration) -> impl Future<Output = ()> + Send;
}

/// How long to wait for another process's refresh (gateway lock: 5 s).
pub(crate) const REFRESH_IN_PROGRESS_WAITS_MS: [u64; 4] = [250, 500, 1000, 1500];

/// Codes after which the session cannot be used any more.
const SESSION_ENDED_CODES: &[&str] = &[
    code::SESSION_EXPIRED,
    code::REFRESH_INVALID,
    code::CUSTOMER_REAUTH_REQUIRED,
    code::DEVICE_REVERIFY_REQUIRED,
];

pub(crate) fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
        })
}

/// A gateway answer of a customer session route or portal call as the typed
/// session error; other codes stay `Error::Api`. `session_ended` turns any
/// other code into an ended session.
pub(crate) fn typed_error(
    status: u16,
    error_code: String,
    request_id: Option<String>,
    retry_after: Option<u64>,
    customer_key: Option<&str>,
    session_ended: bool,
) -> Error {
    let (kind, ended) = match classify(&error_code, session_ended) {
        Class::NotIssued => {
            return Error::WalletCustomerSessionNotIssued {
                request_id,
                retry_after,
            };
        }
        Class::RevokeIncomplete => {
            return Error::WalletCustomerRevokeIncomplete {
                request_id,
                retry_after,
            };
        }
        Class::Other => {
            return Error::Api {
                status,
                code: error_code,
                request_id,
            };
        }
        Class::Session(kind, ended) => (kind, ended),
    };
    Error::WalletCustomerSession {
        kind,
        status,
        code: Some(error_code),
        request_id,
        session_ended: ended,
        customer_key: customer_key.map(str::to_owned),
    }
}

enum Class {
    NotIssued,
    RevokeIncomplete,
    Session(WalletCustomerSessionErrorKind, bool),
    Other,
}

fn classify(error_code: &str, session_ended: bool) -> Class {
    match error_code {
        code::SESSION_NOT_ISSUED => Class::NotIssued,
        code::REVOKE_INCOMPLETE => Class::RevokeIncomplete,
        code::SESSION_BINDING_MISMATCH | code::SESSION_BINDING_REQUIRED => {
            Class::Session(WalletCustomerSessionErrorKind::Binding, false)
        }
        code::REFRESH_REUSED => Class::Session(WalletCustomerSessionErrorKind::RefreshReused, true),
        other if SESSION_ENDED_CODES.contains(&other) || session_ended => {
            Class::Session(WalletCustomerSessionErrorKind::Expired, true)
        }
        _ => Class::Other,
    }
}

/// An error of the refresh call, typed and naming the customer.
fn with_customer(error: Error, customer_key: &str) -> Error {
    match error {
        Error::WalletCustomerSession {
            kind,
            status,
            code,
            request_id,
            session_ended,
            customer_key: None,
        } => Error::WalletCustomerSession {
            kind,
            status,
            code,
            request_id,
            session_ended,
            customer_key: Some(customer_key.to_owned()),
        },
        Error::Api {
            status,
            code,
            request_id,
        } => typed_error(status, code, request_id, None, Some(customer_key), false),
        other => other,
    }
}

/// `true` for a session error after which the session cannot be used.
pub(crate) fn session_ended(error: &Error) -> bool {
    matches!(
        error,
        Error::WalletCustomerSession {
            session_ended: true,
            ..
        }
    )
}

fn error_code_of(error: &Error) -> Option<&str> {
    match error {
        Error::Api { code, .. } => Some(code.as_str()),
        Error::WalletCustomerSession { code, .. } => code.as_deref(),
        _ => None,
    }
}

/// No session stored (or its refresh token expired): `status` 0, no code.
pub(crate) fn missing_session(customer_key: &str) -> Error {
    Error::WalletCustomerSession {
        kind: WalletCustomerSessionErrorKind::Expired,
        status: 0,
        code: None,
        request_id: None,
        session_ended: true,
        customer_key: Some(customer_key.to_owned()),
    }
}

/// The stored record of a complete / refresh answer (its `data`).
pub(crate) fn session_record(
    issued: &Value,
    previous: Option<&WalletCustomerTokenRecord>,
    now: i64,
) -> Result<WalletCustomerTokenRecord> {
    let token = |name: &str, prefix: &str| {
        issued
            .get(name)
            .and_then(Value::as_str)
            .filter(|token| token.starts_with(prefix))
            .map(str::to_owned)
    };
    let access_token = token("accessToken", "at_cust_");
    let refresh_token = token("refreshToken", "at_custr_");
    let expires_in = issued
        .get("expiresIn")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite() && *n > 0.0);
    let refresh_expires_at = issued
        .get("refreshExpiresAt")
        .and_then(Value::as_f64)
        .filter(|n| n.is_finite());
    match (access_token, refresh_token, expires_in, refresh_expires_at) {
        (Some(access_token), Some(refresh_token), Some(expires_in), Some(refresh_expires_at)) => {
            Ok(WalletCustomerTokenRecord {
                access_token,
                refresh_token,
                session_id: issued
                    .get("sessionId")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| previous.and_then(|record| record.session_id.clone())),
                expires_at: now.saturating_add(expires_in.floor() as i64),
                refresh_expires_at: refresh_expires_at.floor() as i64,
            })
        }
        _ => Err(Error::Response("customer session tokens")),
    }
}

/// The stored record; a missing one is an ended session (`status` 0).
pub(crate) async fn read<S: WalletCustomerTokenStore>(
    store: &S,
    customer_key: &str,
) -> Result<WalletCustomerTokenRecord> {
    store
        .get(customer_key)
        .await?
        .ok_or_else(|| missing_session(customer_key))
}

/// Refreshes the customer's session once, however many calls ask at the same
/// time (every portal facade of one `Client` shares the flight).
/// `stale_access_token` is the token the caller found unusable: when the store
/// already holds another, unexpired one, that one is used and no refresh is
/// sent.
pub(crate) async fn refresh<S: WalletCustomerTokenStore, R: Refresher>(
    flights: &WalletRefreshFlights,
    refresher: &R,
    store: &S,
    customer_key: &str,
    stale_access_token: &str,
) -> Result<WalletCustomerTokenRecord> {
    let flight = flights.join(customer_key);
    let result = flight
        .get_or_init(|| {
            store.with_lock(
                customer_key,
                rotate(refresher, store, customer_key, stale_access_token),
            )
        })
        .await
        .clone();
    flights.leave(customer_key, &flight);
    result
}

async fn rotate<S: WalletCustomerTokenStore, R: Refresher>(
    refresher: &R,
    store: &S,
    customer_key: &str,
    stale_access_token: &str,
) -> Result<WalletCustomerTokenRecord> {
    let current = read(store, customer_key).await?;
    let now = now_seconds();
    if current.access_token != stale_access_token && current.expires_at > now {
        return Ok(current);
    }
    if current.refresh_expires_at <= now {
        store.delete(customer_key).await?;
        return Err(missing_session(customer_key));
    }
    match refresher.refresh(&current.refresh_token).await {
        Ok(issued) => {
            let record = session_record(&issued, Some(&current), now_seconds())?;
            store.set(customer_key, &record).await?;
            Ok(record)
        }
        Err(error) if error_code_of(&error) == Some(code::REFRESH_IN_PROGRESS) => {
            await_other_refresh(
                refresher,
                store,
                customer_key,
                &current.refresh_token,
                &error,
            )
            .await
        }
        Err(error) => {
            let typed = with_customer(error, customer_key);
            if session_ended(&typed) {
                store.delete(customer_key).await?;
            }
            Err(typed)
        }
    }
}

/// Another process holds the gateway's refresh lock for this session. The
/// same refresh token is never sent again (it may already be rotated, which
/// would revoke the session): wait for the other process to store the new
/// tokens.
async fn await_other_refresh<S: WalletCustomerTokenStore, R: Refresher>(
    refresher: &R,
    store: &S,
    customer_key: &str,
    old_refresh_token: &str,
    error: &Error,
) -> Result<WalletCustomerTokenRecord> {
    for wait in REFRESH_IN_PROGRESS_WAITS_MS {
        refresher.pause(Duration::from_millis(wait)).await;
        if let Some(record) = store.get(customer_key).await?
            && record.refresh_token != old_refresh_token
            && record.expires_at > now_seconds()
        {
            return Ok(record);
        }
    }
    let (status, request_id) = match error {
        Error::Api {
            status, request_id, ..
        }
        | Error::WalletCustomerSession {
            status, request_id, ..
        } => (*status, request_id.clone()),
        _ => (409, None),
    };
    Err(Error::WalletCustomerSession {
        kind: WalletCustomerSessionErrorKind::Session,
        status,
        code: Some(code::REFRESH_IN_PROGRESS.to_owned()),
        request_id,
        session_ended: false,
        customer_key: Some(customer_key.to_owned()),
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    const KEY: &str = "10000000-0000-4000-8000-000000000001:cust-1";

    fn stored(n: u32, expires_at: i64) -> WalletCustomerTokenRecord {
        WalletCustomerTokenRecord {
            access_token: format!("at_cust_access_{n}"),
            refresh_token: format!("at_custr_refresh_{n}"),
            session_id: Some("cs_session_1".to_owned()),
            expires_at,
            refresh_expires_at: now_seconds() + 30 * 86400,
        }
    }

    fn issued(n: u32) -> Value {
        json!({
            "accessToken": format!("at_cust_access_{n}"),
            "refreshToken": format!("at_custr_refresh_{n}"),
            "sessionId": "cs_session_1",
            "expiresIn": 900,
            "refreshExpiresAt": now_seconds() + 30 * 86400,
        })
    }

    /// Answers every refresh with `answer`; records the tokens it was sent and
    /// the waits; `on_pause` runs on each wait.
    struct FakeRefresher<A, P> {
        answer: A,
        on_pause: P,
        sent: Mutex<Vec<String>>,
        waits: Mutex<Vec<u64>>,
    }
    impl<A, P> FakeRefresher<A, P>
    where
        A: Fn() -> Result<Value> + Sync,
        P: Fn(usize) + Sync,
    {
        fn new(answer: A, on_pause: P) -> Self {
            Self {
                answer,
                on_pause,
                sent: Mutex::new(vec![]),
                waits: Mutex::new(vec![]),
            }
        }
    }
    impl<A, P> Refresher for FakeRefresher<A, P>
    where
        A: Fn() -> Result<Value> + Sync,
        P: Fn(usize) + Sync,
    {
        async fn refresh(&self, refresh_token: &str) -> Result<Value> {
            self.sent.lock().unwrap().push(refresh_token.to_owned());
            tokio::task::yield_now().await;
            (self.answer)()
        }
        async fn pause(&self, wait: Duration) {
            let count = {
                let mut waits = self.waits.lock().unwrap();
                waits.push(u64::try_from(wait.as_millis()).unwrap());
                waits.len()
            };
            (self.on_pause)(count);
        }
    }

    fn in_progress() -> Result<Value> {
        Err(Error::Api {
            status: 409,
            code: code::REFRESH_IN_PROGRESS.to_owned(),
            request_id: None,
        })
    }

    #[tokio::test]
    async fn a_refresh_made_by_another_process_is_picked_up() {
        let store = InMemoryWalletCustomerTokenStore::new();
        store
            .set(KEY, &stored(2, now_seconds() + 900))
            .await
            .unwrap();
        let refresher = FakeRefresher::new(|| Ok(issued(9)), |_| {});
        let flights = WalletRefreshFlights::default();
        // The caller still holds token 1 (it read the store before the other process refreshed).
        let record = refresh(&flights, &refresher, &store, KEY, "at_cust_access_1")
            .await
            .unwrap();
        assert_eq!(record.access_token, "at_cust_access_2");
        assert!(refresher.sent.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn refresh_in_progress_waits_and_never_resends_the_refresh_token() {
        let store = Arc::new(InMemoryWalletCustomerTokenStore::new());
        store.set(KEY, &stored(1, now_seconds() - 1)).await.unwrap();
        let other = store.clone();
        let refresher = FakeRefresher::new(in_progress, move |count| {
            if count == 2 {
                // The other process stored its rotation.
                other
                    .records()
                    .insert(KEY.to_owned(), stored(2, now_seconds() + 900));
            }
        });
        let flights = WalletRefreshFlights::default();
        let record = refresh(
            &flights,
            &refresher,
            store.as_ref(),
            KEY,
            "at_cust_access_1",
        )
        .await
        .unwrap();
        assert_eq!(record.access_token, "at_cust_access_2");
        assert_eq!(*refresher.sent.lock().unwrap(), ["at_custr_refresh_1"]);
        assert_eq!(*refresher.waits.lock().unwrap(), [250, 500]);

        let stuck = FakeRefresher::new(in_progress, |_| {});
        store.set(KEY, &stored(3, now_seconds() - 1)).await.unwrap();
        let error = refresh(&flights, &stuck, store.as_ref(), KEY, "at_cust_access_3")
            .await
            .unwrap_err();
        assert!(matches!(
            &error,
            Error::WalletCustomerSession {
                kind: WalletCustomerSessionErrorKind::Session,
                session_ended: false,
                code: Some(c),
                ..
            } if c == code::REFRESH_IN_PROGRESS
        ));
        assert_eq!(*stuck.waits.lock().unwrap(), [250, 500, 1000, 1500]);
        assert_eq!(
            store.get(KEY).await.unwrap().unwrap().refresh_token,
            "at_custr_refresh_3",
            "the record is kept"
        );
    }

    /// An in-memory store that counts `with_lock`.
    #[derive(Default)]
    struct LockingStore {
        inner: InMemoryWalletCustomerTokenStore,
        locks: AtomicUsize,
    }
    impl WalletCustomerTokenStore for LockingStore {
        async fn get(&self, customer_key: &str) -> Result<Option<WalletCustomerTokenRecord>> {
            self.inner.get(customer_key).await
        }
        async fn set(&self, customer_key: &str, record: &WalletCustomerTokenRecord) -> Result<()> {
            self.inner.set(customer_key, record).await
        }
        async fn delete(&self, customer_key: &str) -> Result<()> {
            self.inner.delete(customer_key).await
        }
        async fn with_lock<T, F>(&self, _customer_key: &str, work: F) -> Result<T>
        where
            T: Send,
            F: Future<Output = Result<T>> + Send,
        {
            self.locks.fetch_add(1, Ordering::SeqCst);
            work.await
        }
    }

    #[tokio::test]
    async fn concurrent_refreshes_share_one_flight_inside_the_lock() {
        let store = LockingStore::default();
        store.set(KEY, &stored(1, now_seconds() - 1)).await.unwrap();
        let refresher = FakeRefresher::new(|| Ok(issued(2)), |_| {});
        let flights = WalletRefreshFlights::default();
        let (a, b, c) = tokio::join!(
            refresh(&flights, &refresher, &store, KEY, "at_cust_access_1"),
            refresh(&flights, &refresher, &store, KEY, "at_cust_access_1"),
            refresh(&flights, &refresher, &store, KEY, "at_cust_access_1"),
        );
        for record in [a, b, c] {
            assert_eq!(record.unwrap().access_token, "at_cust_access_2");
        }
        assert_eq!(store.locks.load(Ordering::SeqCst), 1);
        assert_eq!(*refresher.sent.lock().unwrap(), ["at_custr_refresh_1"]);
    }

    #[tokio::test]
    async fn reuse_deletes_the_record_and_an_expired_refresh_token_is_not_sent() {
        let store = InMemoryWalletCustomerTokenStore::new();
        store.set(KEY, &stored(1, now_seconds() - 1)).await.unwrap();
        let reused = FakeRefresher::new(
            || {
                Err(Error::Api {
                    status: 401,
                    code: code::REFRESH_REUSED.to_owned(),
                    request_id: None,
                })
            },
            |_| {},
        );
        let flights = WalletRefreshFlights::default();
        let error = refresh(&flights, &reused, &store, KEY, "at_cust_access_1")
            .await
            .unwrap_err();
        assert!(matches!(
            &error,
            Error::WalletCustomerSession {
                kind: WalletCustomerSessionErrorKind::RefreshReused,
                session_ended: true,
                customer_key: Some(k),
                ..
            } if k == KEY
        ));
        assert!(store.get(KEY).await.unwrap().is_none());

        let mut expired = stored(1, now_seconds() - 10);
        expired.refresh_expires_at = now_seconds() - 1;
        store.set(KEY, &expired).await.unwrap();
        let unused = FakeRefresher::new(|| Ok(issued(2)), |_| {});
        let error = refresh(&flights, &unused, &store, KEY, "at_cust_access_1")
            .await
            .unwrap_err();
        assert!(matches!(
            error,
            Error::WalletCustomerSession { status: 0, .. }
        ));
        assert!(unused.sent.lock().unwrap().is_empty());
        assert!(store.get(KEY).await.unwrap().is_none());
    }

    #[test]
    fn session_records_need_customer_tokens() {
        let now = now_seconds();
        let record = session_record(&issued(1), None, now).unwrap();
        assert_eq!(record.expires_at, now + 900);
        assert!(session_record(&json!({"accessToken": "at_live_x"}), None, now).is_err());
        let mut zero = issued(1);
        zero["expiresIn"] = json!(0);
        assert!(session_record(&zero, None, now).is_err());
        assert!(!format!("{record:?}").contains("at_cust_access_1"));
    }

    #[test]
    fn the_error_table_maps_the_gateway_codes() {
        let typed = |c: &str| typed_error(401, c.to_owned(), None, None, Some(KEY), false);
        assert!(matches!(
            typed(code::SESSION_BINDING_MISMATCH),
            Error::WalletCustomerSession {
                kind: WalletCustomerSessionErrorKind::Binding,
                session_ended: false,
                ..
            }
        ));
        assert!(session_ended(&typed(code::SESSION_EXPIRED)));
        assert!(matches!(
            typed(code::SESSION_NOT_ISSUED),
            Error::WalletCustomerSessionNotIssued { .. }
        ));
        assert!(matches!(
            typed(code::INVALID_CREDENTIALS),
            Error::Api { .. }
        ));
    }
}
