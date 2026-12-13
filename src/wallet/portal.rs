//! `client.wallet().portal(customer_key, &store)`: the customer's own wallet
//! routes (`/me/*`, `auth/email-change`) with a merchant-vouched customer
//! session.

use super::client::call_session;
use super::customer_tokens::{
    Refresher, WalletCustomerSessionInfo, WalletCustomerTokenStore, now_seconds, read, refresh,
    session_ended, session_record, typed_error,
};
use super::portal_values::{
    WALLET_PORTAL_AMOUNT_FIELDS, WALLET_PORTAL_ROUTES, wallet_portal_key_rule,
    wallet_portal_pass_through, wallet_portal_rules,
};
use super::rules::{apply_rules, checked_query, rule_matches};
use super::values::wallet_customer_session_error_code as code;
use crate::{
    Client, Error, Request, Response, Result,
    client::{JSON_ACCEPT, SendOptions, error_code, wallet_fee_error},
    route_table::{
        CursorPage, Route, check_fields, fill_path, find, minor_text, object_of, to_page, unwrap,
        valid_wallet_key,
    },
};
use serde_json::{Value, json};
use std::{fmt, time::Duration};

/// Default seconds before expiry at which the access token is refreshed.
pub const WALLET_PORTAL_DEFAULT_REFRESH_SKEW_SECONDS: u32 = 30;
const CUSTOMER_KEY_MAX: usize = 512;

/// Wallet portal for one customer: `/api/portal/v1/wallet/me/*` with the
/// session stored under `customer_key` (`client.wallet().portal(…)`).
///
/// Every call sends `Authorization: Bearer <accessToken>` and the Ed25519
/// signature of the client's key. The access token is refreshed when it
/// expires within the refresh skew (default 30 s) or when the gateway answers
/// 401 `AUTH_CUSTOMER_SESSION_INVALID` (the request is then sent once more
/// with the new token), one refresh at a time per customer for every portal
/// of the same [`Client`]; a 409 `AUTH_REFRESH_IN_PROGRESS` waits for the
/// other process (250 / 500 / 1000 / 1500 ms) instead of sending the refresh
/// token again.
///
/// Bodies are JSON objects taken whole and checked against
/// [`WALLET_PORTAL_ROUTES`](crate::WALLET_PORTAL_ROUTES): an unknown field
/// (`otpChannel`, `channel` …), a missing field, a value a field rule
/// refuses, an amount that is not minor-unit text, or a key on a route that
/// takes none is `Error::Invalid` before anything is sent.
///
/// Errors: [`Error::WalletCustomerSession`] with `session_ended` (the stored
/// record is deleted; start a new session) or kind `Binding` (signed with
/// another key; the record is kept); [`Error::WalletFeeRequoteRequired`] when a
/// start that carried a `feeQuoteToken` is refused because the fee changed;
/// otherwise `Error::Api`.
pub struct WalletPortal<'a, S> {
    client: &'a Client,
    store: &'a S,
    customer_key: String,
    refresh_skew_seconds: u32,
    end_user_ip: Option<String>,
}
impl<S> fmt::Debug for WalletPortal<'_, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WalletPortal")
            .field("customer_key", &self.customer_key)
            .field("refresh_skew_seconds", &self.refresh_skew_seconds)
            .field("end_user_ip", &self.end_user_ip)
            .finish_non_exhaustive()
    }
}

/// The SDK's refresh: the signed merchant call `customer_sessions().refresh`.
struct SessionRefresher<'a> {
    client: &'a Client,
}
impl Refresher for SessionRefresher<'_> {
    async fn refresh(&self, refresh_token: &str) -> Result<Value> {
        let body = json!({ "refreshToken": refresh_token });
        call_session(
            self.client,
            "refreshCustomerSession",
            &Value::Null,
            Some(&body),
            None,
            None,
        )
        .await
    }
    async fn pause(&self, wait: Duration) {
        tokio::time::sleep(wait).await;
    }
}

impl<'a, S: WalletCustomerTokenStore> WalletPortal<'a, S> {
    pub(crate) fn new(client: &'a Client, store: &'a S, customer_key: &str) -> Result<Self> {
        if customer_key.trim().is_empty() || customer_key.encode_utf16().count() > CUSTOMER_KEY_MAX
        {
            return Err(Error::Invalid(
                "customer key (a non-empty string of at most 512 characters)",
            ));
        }
        Ok(Self {
            client,
            store,
            customer_key: customer_key.to_owned(),
            refresh_skew_seconds: WALLET_PORTAL_DEFAULT_REFRESH_SKEW_SECONDS,
            end_user_ip: None,
        })
    }

    /// Sends the end user's IP (IPv4 or IPv6, trimmed) as
    /// `X-Lunixi-End-User-Ip` on every call of this portal (a signal only).
    pub fn with_end_user_ip(mut self, end_user_ip: &str) -> Result<Self> {
        self.end_user_ip = Some(super::rules::end_user_ip(end_user_ip)?);
        Ok(self)
    }

    /// Refreshes the access token this many seconds (0–600) before it expires.
    pub fn with_refresh_skew_seconds(mut self, seconds: u32) -> Result<Self> {
        if seconds > 600 {
            return Err(Error::Invalid("refresh skew (0-600 seconds)"));
        }
        self.refresh_skew_seconds = seconds;
        Ok(self)
    }

    /// The customer key of this portal.
    pub fn customer_key(&self) -> &str {
        &self.customer_key
    }

    // ── Session record ──────────────────────────────────────────────────

    /// Stores the answer of `customer_sessions().complete` (or of a refresh
    /// you made yourself) for this customer.
    pub async fn save_session(&self, issued: &Value) -> Result<WalletCustomerSessionInfo> {
        let record = session_record(issued, None, now_seconds())?;
        self.store.set(&self.customer_key, &record).await?;
        Ok(WalletCustomerSessionInfo {
            session_id: record.session_id,
            expires_at: record.expires_at,
            refresh_expires_at: record.refresh_expires_at,
        })
    }

    /// `true` when a session is stored whose refresh token has not expired.
    pub async fn has_session(&self) -> Result<bool> {
        Ok(self
            .store
            .get(&self.customer_key)
            .await?
            .is_some_and(|record| record.refresh_expires_at > now_seconds()))
    }

    /// Deletes the stored tokens (your logout). Nothing is revoked at the
    /// gateway; revoke the installation with `customer_sessions().revoke`.
    pub async fn forget_session(&self) -> Result<()> {
        self.store.delete(&self.customer_key).await
    }

    // ── Account ─────────────────────────────────────────────────────────

    /// Identity, program and wallet provisioning state (`GET /me`).
    pub async fn get_me(&self) -> Result<Value> {
        self.data("getMe", &[], &Value::Null, None, None).await
    }
    /// Balances (`GET /me/balances`).
    pub async fn get_balances(&self) -> Result<Value> {
        self.data("getBalances", &[], &Value::Null, None, None)
            .await
    }
    /// Wallets and accounts (`GET /me/wallets`).
    pub async fn list_wallets(&self) -> Result<Value> {
        self.data("listWallets", &[], &Value::Null, None, None)
            .await
    }
    /// Limit usage (`GET /me/limits`): `{operationType?, currency?}`.
    pub async fn get_limits(&self, filters: &Value) -> Result<Value> {
        self.data("getLimits", &[], filters, None, None).await
    }
    /// Current and effective KYC level (`GET /me/kyc-level`).
    pub async fn get_kyc_level(&self) -> Result<Value> {
        self.data("getKycLevel", &[], &Value::Null, None, None)
            .await
    }

    // ── Operations ──────────────────────────────────────────────────────

    /// Operations (`GET /me/operations`): `operationType`, `createdFrom`,
    /// `createdTo`, `search`, `statuses` (an array or comma-separated),
    /// `walletAccountId`, `status`, `limit` (1–100), `cursor`.
    pub async fn list_operations(&self, filters: &Value) -> Result<CursorPage> {
        Ok(to_page(
            &self
                .send("listOperations", &[], filters, None, None)
                .await?,
        ))
    }
    /// Every operation of every page (follows `next_cursor`).
    pub async fn iterate_operations(&self, filters: &Value) -> Result<Vec<Value>> {
        let mut filters = if filters.is_null() {
            json!({})
        } else {
            filters.clone()
        };
        let mut items = vec![];
        loop {
            let page = self.list_operations(&filters).await?;
            items.extend(page.items);
            match page.next_cursor {
                Some(cursor) if page.has_more => {
                    filters["cursor"] = Value::String(cursor);
                }
                _ => return Ok(items),
            }
        }
    }
    /// One operation (`GET /me/operations/{operationId}`).
    pub async fn get_operation(&self, operation_id: &str) -> Result<Value> {
        self.data("getOperation", &[operation_id], &Value::Null, None, None)
            .await
    }
    /// The operation's receipt (`GET /me/operations/{operationId}/receipt`).
    pub async fn get_operation_receipt(&self, operation_id: &str) -> Result<Value> {
        self.data(
            "getOperationReceipt",
            &[operation_id],
            &Value::Null,
            None,
            None,
        )
        .await
    }

    // ── Top-up ──────────────────────────────────────────────────────────

    /// Card top-up into one of the customer's accounts (`POST
    /// /me/topups/card`; key required): `{creditWalletAccountId, amount,
    /// currency, fundingCardId?, returnUrl?, buyer?, billingAddress?,
    /// shippingAddress?}`.
    pub async fn start_card_topup(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        self.data(
            "startCardTopup",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// One top-up (`GET /me/topups/{operationId}`).
    pub async fn get_topup(&self, operation_id: &str) -> Result<Value> {
        self.data("getTopup", &[operation_id], &Value::Null, None, None)
            .await
    }

    // ── Wallet-to-wallet transfer ───────────────────────────────────────

    /// Fee quote (`POST /me/transfers/w2w/quote`).
    pub async fn quote_w2w(&self, request: &Value) -> Result<Value> {
        self.data("quoteW2W", &[], &Value::Null, Some(request), None)
            .await
    }
    /// Starts a transfer (`POST /me/transfers/w2w`; key required). The answer
    /// carries `operationId`, `integrityHash`, `nonce`, `otpRequired`,
    /// `stepUpRequired`.
    pub async fn initiate_w2w(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        self.data(
            "initiateW2W",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Completes it (`POST /me/transfers/w2w/{operationId}/complete`; key
    /// required): `{integrityHash, nonce, otpCode?, trustedActionToken?}`.
    pub async fn complete_w2w(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.data(
            "completeW2W",
            &[operation_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }

    // ── Step-up (wallet password + operation code) ─────────────────────

    /// Checks the wallet password and sends a code bound to the operation
    /// (`POST /me/operations/{operationId}/step-up`): `{password, locale?}`.
    /// The key (8–100 of `[A-Za-z0-9_-]`) is required.
    pub async fn start_operation_step_up(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        self.data(
            "startOperationStepUp",
            &[operation_id],
            &Value::Null,
            Some(request),
            idempotency_key,
        )
        .await
    }
    /// `{challengeId, code}` → `{operationId, trustedActionToken, expiresAt}`
    /// (`POST /me/operations/{operationId}/step-up/verify`). The route takes
    /// no key: one given is refused.
    pub async fn verify_operation_step_up(
        &self,
        operation_id: &str,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        self.data(
            "verifyOperationStepUp",
            &[operation_id],
            &Value::Null,
            Some(request),
            idempotency_key,
        )
        .await
    }

    // ── QR payment ──────────────────────────────────────────────────────

    /// Pays a scanned QR (`POST /me/qr/pay`; key required): `{payload,
    /// sourceWalletAccountId, amount?, locale?}` (`amount` only for a static QR).
    pub async fn pay_qr(&self, request: &Value, idempotency_key: &str) -> Result<Value> {
        self.data(
            "payQr",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// Completes it (`POST /me/qr/pay/{qrId}/complete`; key required):
    /// `{operationId, integrityHash, nonce, otpCode?, trustedActionToken?}`.
    pub async fn complete_qr_pay(
        &self,
        qr_id: &str,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.data(
            "completeQrPay",
            &[qr_id],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }

    // ── Payment code ────────────────────────────────────────────────────

    /// Mints the code shown at the till (`POST /me/payment-code`). The plain
    /// code is only in this answer; a new code revokes the previous one.
    pub async fn mint_payment_code(&self, currency: &str) -> Result<Value> {
        let body = json!({ "currency": currency });
        self.data("mintPaymentCode", &[], &Value::Null, Some(&body), None)
            .await
    }
    /// Revokes it (`DELETE /me/payment-code`).
    pub async fn revoke_payment_code(&self) -> Result<Value> {
        self.data("revokePaymentCode", &[], &Value::Null, None, None)
            .await
    }

    // ── Loyalty, cashback, tier ─────────────────────────────────────────

    /// Loyalty programs (`GET /me/loyalty/programs`).
    pub async fn list_loyalty_programs(&self) -> Result<Value> {
        self.data("listLoyaltyPrograms", &[], &Value::Null, None, None)
            .await
    }
    /// Points balance (`GET /me/loyalty/balance`): `{loyaltyProgramId, lotLimit?}`.
    pub async fn get_loyalty_balance(&self, filters: &Value) -> Result<Value> {
        self.data("getLoyaltyBalance", &[], filters, None, None)
            .await
    }
    /// Points history (`GET /me/loyalty/history`): `{loyaltyProgramId, limit?}`.
    pub async fn get_loyalty_history(&self, filters: &Value) -> Result<Value> {
        self.data("getLoyaltyHistory", &[], filters, None, None)
            .await
    }
    /// Redeems points into a wallet account (`POST /me/loyalty/redeem`):
    /// `{loyaltyProgramId, walletAccountId, points}`; the key (8–128
    /// characters) travels in the body as `idempotencyKey`.
    pub async fn redeem_loyalty_points(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        let key = idempotency_key.trim();
        if !valid_wallet_key(key) {
            return Err(Error::Invalid(
                "wallet Idempotency-Key: 1-128 printable ASCII characters",
            ));
        }
        let mut body = object_of(request, "wallet request must be a JSON object")?.clone();
        if body
            .get("idempotencyKey")
            .is_some_and(|value| !value.is_null())
        {
            return Err(Error::Invalid(
                "idempotencyKey (pass it as the idempotency_key argument)",
            ));
        }
        body.insert("idempotencyKey".to_owned(), Value::String(key.to_owned()));
        self.data(
            "redeemLoyaltyPoints",
            &[],
            &Value::Null,
            Some(&Value::Object(body)),
            None,
        )
        .await
    }
    /// Cashback (`GET /me/cashback`): `{limit?}`.
    pub async fn get_cashback(&self, filters: &Value) -> Result<Value> {
        self.data("getCashback", &[], filters, None, None).await
    }
    /// Tier (`GET /me/tier`).
    pub async fn get_tier(&self) -> Result<Value> {
        self.data("getTier", &[], &Value::Null, None, None).await
    }

    // ── Phone verification (SMS) ────────────────────────────────────────

    /// Sends a code by SMS to the identity's phone (`POST
    /// /me/phone-verification/start`): `{locale?}` (`Value::Null` sends `{}`).
    /// The optional key is 16–64 of `[A-Za-z0-9_-]`.
    pub async fn start_phone_verification(
        &self,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        self.data(
            "startPhoneVerification",
            &[],
            &Value::Null,
            Some(request),
            idempotency_key,
        )
        .await
    }
    /// `{challengeId, code}` → `{phoneVerified: true, phoneVerifiedAt}` (`POST
    /// /me/phone-verification/complete`). The route takes no key: one given
    /// is refused.
    pub async fn complete_phone_verification(
        &self,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        self.data(
            "completePhoneVerification",
            &[],
            &Value::Null,
            Some(request),
            idempotency_key,
        )
        .await
    }

    // ── Wallet e-mail change ────────────────────────────────────────────

    /// Starts a wallet e-mail change (`POST /auth/email-change`): `{newEmail,
    /// password, locale?}`; the key (16–64 of `[A-Za-z0-9_-]`) is required. A
    /// code goes to the current address.
    pub async fn start_email_change(
        &self,
        request: &Value,
        idempotency_key: &str,
    ) -> Result<Value> {
        self.data(
            "startEmailChange",
            &[],
            &Value::Null,
            Some(request),
            Some(idempotency_key),
        )
        .await
    }
    /// The change request (`GET /auth/email-change/{changeId}`): `changeId`,
    /// `phase` (`CURRENT`, `NEW`, `COMPLETED`, `EXPIRED` …), masks.
    pub async fn get_email_change(&self, change_id: &str) -> Result<Value> {
        self.data("getEmailChange", &[change_id], &Value::Null, None, None)
            .await
    }
    /// A new code to the address of the current phase (`POST
    /// /auth/email-change/{changeId}/resend`): `{locale?}`.
    pub async fn resend_email_change(
        &self,
        change_id: &str,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        self.data(
            "resendEmailChange",
            &[change_id],
            &Value::Null,
            Some(request),
            idempotency_key,
        )
        .await
    }
    /// The code sent to the current address (`POST
    /// /auth/email-change/{changeId}/current`): `{code, locale?}` (6–10
    /// digits). A code then goes to the new address.
    pub async fn verify_current_email_change(
        &self,
        change_id: &str,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        self.data(
            "verifyCurrentEmailChange",
            &[change_id],
            &Value::Null,
            Some(request),
            idempotency_key,
        )
        .await
    }
    /// The code sent to the new address (`POST
    /// /auth/email-change/{changeId}/complete`): `{code, locale?}`. On
    /// success (`phase: COMPLETED`, `reauthRequired: true`) the platform ends
    /// the customer's sessions: the stored record is deleted and the customer
    /// signs in again.
    pub async fn complete_email_change(
        &self,
        change_id: &str,
        request: &Value,
        idempotency_key: Option<&str>,
    ) -> Result<Value> {
        let answer = self
            .data(
                "completeEmailChange",
                &[change_id],
                &Value::Null,
                Some(request),
                idempotency_key,
            )
            .await?;
        if answer.get("reauthRequired") == Some(&Value::Bool(true)) {
            self.store.delete(&self.customer_key).await?;
        }
        Ok(answer)
    }

    // ── Plumbing ────────────────────────────────────────────────────────

    async fn data(
        &self,
        name: &str,
        params: &[&str],
        filters: &Value,
        body: Option<&Value>,
        key: Option<&str>,
    ) -> Result<Value> {
        Ok(unwrap(&self.send(name, params, filters, body, key).await?))
    }

    async fn refreshed(&self, stale_access_token: &str) -> Result<String> {
        let refresher = SessionRefresher {
            client: self.client,
        };
        Ok(refresh(
            self.client.wallet_refresh_flights(),
            &refresher,
            self.store,
            &self.customer_key,
            stale_access_token,
        )
        .await?
        .access_token)
    }

    async fn access_token(&self) -> Result<String> {
        let record = read(self.store, &self.customer_key).await?;
        if record.expires_at - i64::from(self.refresh_skew_seconds) > now_seconds() {
            return Ok(record.access_token);
        }
        self.refreshed(&record.access_token).await
    }

    /// Sends one portal route with the customer's bearer token and the
    /// client's signature. A 401 `AUTH_CUSTOMER_SESSION_INVALID` refreshes
    /// once and re-sends; a fresh token refused too ends the session (the
    /// record is deleted).
    async fn send(
        &self,
        name: &str,
        params: &[&str],
        filters: &Value,
        body: Option<&Value>,
        key: Option<&str>,
    ) -> Result<Response> {
        let route = find(WALLET_PORTAL_ROUTES, name)?;
        let request = build(route, params, filters, body, key)?;
        let mut token = self.access_token().await?;
        let mut attempt = 0;
        loop {
            let copy = Request {
                method: request.method.clone(),
                path: request.path.clone(),
                query: request.query.clone(),
                body: request.body.clone(),
                idempotency_key: request.idempotency_key.clone(),
            };
            let exchange = self
                .client
                .dispatch_with(
                    copy,
                    JSON_ACCEPT,
                    SendOptions {
                        bearer: Some(&token),
                        reauth: false,
                        end_user_ip: self.end_user_ip.as_deref(),
                        ..SendOptions::default()
                    },
                )
                .await?;
            let response = exchange.response;
            if (200..300).contains(&response.status) {
                return Ok(response);
            }
            let error = error_code(&response).unwrap_or_else(|| "HTTP_ERROR".to_owned());
            let expired = response.status == 401 && error == code::CUSTOMER_SESSION_INVALID;
            if expired && attempt == 0 {
                attempt += 1;
                token = self.refreshed(&token).await?;
                continue;
            }
            if let Some(refusal) = wallet_fee_error(&response) {
                return Err(refusal);
            }
            let typed = typed_error(
                response.status,
                error,
                response.request_id.clone(),
                exchange.retry_after,
                Some(&self.customer_key),
                expired,
            );
            if session_ended(&typed) {
                self.store.delete(&self.customer_key).await?;
            }
            return Err(typed);
        }
    }
}

/// One portal route as a checked request: path, query (unknown filters,
/// `required_query`, rules), body taken whole (unknown or missing fields,
/// rules, pass-through objects, amounts) and the key rule.
fn build(
    route: &Route,
    params: &[&str],
    filters: &Value,
    body: Option<&Value>,
    key: Option<&str>,
) -> Result<Request> {
    let mut request = Request::new(route.http_method(), fill_path(route, params)?);
    let rules = wallet_portal_rules(route.name);
    request.query = checked_query(route, rules, filters)?;
    if route.method == "POST" && route.has_body() {
        let given = body
            .filter(|value| !value.is_null())
            .cloned()
            .unwrap_or_else(|| json!({}));
        let object = object_of(&given, "wallet portal request must be a JSON object")?;
        let mut plain = check_fields(object, route.required, route.optional)?;
        apply_rules(rules, &mut plain)?;
        for field in wallet_portal_pass_through(route.name) {
            if plain.get(*field).is_some_and(|value| !value.is_object()) {
                return Err(Error::Invalid(
                    "buyer / billingAddress / shippingAddress (a JSON object)",
                ));
            }
        }
        for field in WALLET_PORTAL_AMOUNT_FIELDS {
            if let Some(amount) = plain.get(*field) {
                let text = minor_text(
                    amount,
                    true,
                    "wallet amount: minor units as digit text (\"12550\" for 125.50)",
                )?;
                plain.insert((*field).to_owned(), Value::String(text));
            }
        }
        request.body = Some(Value::Object(plain));
    } else if body.is_some_and(|value| !value.is_null()) {
        return Err(Error::Invalid("this wallet portal route takes no body"));
    }
    let required = route.idempotency_key;
    match key {
        None if required => {
            return Err(Error::Invalid(
                "stable Idempotency-Key required for this wallet portal route",
            ));
        }
        None => {}
        Some(_) if !required && !route.idempotency_key_optional => {
            return Err(Error::Invalid(
                "this wallet portal route does not take an Idempotency-Key",
            ));
        }
        Some(key) => {
            let key = key.trim();
            let valid = match wallet_portal_key_rule(route.name) {
                Some(rule) => rule_matches(rule, key),
                None => valid_wallet_key(key),
            };
            if !valid {
                return Err(Error::Invalid("wallet portal Idempotency-Key format"));
            }
            request.idempotency_key = Some(key.to_owned());
        }
    }
    Ok(request)
}
