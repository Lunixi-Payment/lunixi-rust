use std::{collections::BTreeMap, fmt};

/// [`Error::reason`] of a wallet start refused because the fee shown to the
/// customer is stale ([`Error::WalletFeeRequoteRequired`]): quote again and ask
/// the customer to confirm the new fee. The same fixed value as in the other
/// Lunixi SDKs.
pub const API_ERROR_REASON_FEE_REQUOTE_REQUIRED: &str = "fee_requote_required";

/// A safe SDK error. Upstream bodies, credentials and URLs are never retained.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// Configuration/request validation failed before network access.
    Invalid(&'static str),
    /// A payment body lacks the order details the endpoint requires (see
    /// [`missing_order_details`](crate::missing_order_details)); checked
    /// before network access. `fields` are the missing paths in the gateway's
    /// format (`buyer.email`, `basketItems.0.category1`, `shippingAddress`).
    MissingOrderDetails {
        operation: &'static str,
        fields: Vec<String>,
    },
    /// HTTP/API failure with safe diagnostics only.
    Api {
        status: u16,
        code: String,
        request_id: Option<String>,
    },
    /// Transport failure; underlying errors may contain URLs and are omitted.
    Transport,
    /// The bounded response could not be read or decoded.
    Response(&'static str),
    /// A webhook was invalid, stale, tampered with or collided with an event ID.
    Webhook,
    /// Durable storage failed. Do not acknowledge this webhook with HTTP 2xx.
    Inbox,
    /// Physical POS: a request carried card data (a card-data field name, or
    /// a card number in a scanned free-text value). The card is read on the
    /// device; card numbers, expiry dates and security codes are never sent.
    /// `status` is 0 when the SDK refused it before sending, otherwise the
    /// gateway's answer (`physical_pos.payment.card_data_rejected`). `field`
    /// is the field path (`items[1].cvv`); the value is never kept.
    PhysicalPosCardDataRejected {
        field: Option<String>,
        status: u16,
        request_id: Option<String>,
    },
    /// Physical POS: the outcome of a payment write (start, reversal, cancel)
    /// is unknown — the payment may exist. Raised when an attempt got no HTTP
    /// answer, a 2xx without a readable payment, or a 5xx that does not say
    /// "not started", and then for the whole call whatever a later attempt
    /// answered. Call again with the SAME `idempotency_key` (an existing
    /// payment comes back with `replayed: true`) or look it up with
    /// `list_payments` by `merchantReference`; never use a new key for it.
    /// `status` / `code` are the last HTTP answer's (0 / `None` without one).
    PhysicalPosOutcomeUnknown {
        idempotency_key: String,
        attempts: u32,
        status: u16,
        code: Option<String>,
        request_id: Option<String>,
        retry_after: Option<u64>,
    },
    /// Physical POS: HTTP 429 (payment writes are limited per API key).
    /// `retry_after` is the `Retry-After` header in seconds, or
    /// `details.retryAfterSeconds` when the header is missing.
    PhysicalPosRateLimit {
        code: String,
        request_id: Option<String>,
        retry_after: Option<u64>,
    },
    /// Physical POS: 409 `physical_pos.payment.void_after_settlement` — the
    /// payment is already in a device end-of-day and can no longer be voided.
    /// Return the amount with a `REFUND` reversal (with a new key).
    /// `allowed_operation` is `details.allowedOperation` (`REFUND`).
    PhysicalPosVoidAfterSettlement {
        allowed_operation: Option<String>,
        request_id: Option<String>,
    },
    /// Wallet customer session (`/api/v1/wallet/customer-sessions` and the
    /// portal calls made with its tokens). `session_ended`: the session can no
    /// longer be used; start a new one (through the portal the stored record
    /// of `customer_key` is already deleted). `status` is 0 and `code` `None`
    /// when no session is stored for the customer.
    WalletCustomerSession {
        kind: WalletCustomerSessionErrorKind,
        status: u16,
        code: Option<String>,
        request_id: Option<String>,
        session_ended: bool,
        customer_key: Option<String>,
    },
    /// 503 `WALLET_CUSTOMER_SESSION_NOT_ISSUED`: the code was accepted and
    /// consumed but no session was opened. Do not retry the completion; start
    /// a new session.
    WalletCustomerSessionNotIssued {
        request_id: Option<String>,
        retry_after: Option<u64>,
    },
    /// 503 `WALLET_CUSTOMER_REVOKE_INCOMPLETE`: the revocation was recorded but
    /// closing the access did not finish. Send the same revoke again (it is
    /// idempotent).
    WalletCustomerRevokeIncomplete {
        request_id: Option<String>,
        retry_after: Option<u64>,
    },
    /// Your wallet customer token store failed (`get`, `set`, `delete` or
    /// `with_lock`). Return it from a store implementation.
    TokenStore,
    /// Wallet: an `initiate_*` call was refused because the fee shown to the
    /// customer is no longer the fee that would be charged (400
    /// `WALLET_VALIDATION` "quote expired: … re-quote required": the fee
    /// changed, the `feeQuoteToken` expired after 10 minutes, or it belongs to
    /// another request). No money moved. Quote again, show the new fee and ask
    /// the customer to confirm again with a new key; never retry silently.
    /// The gateway message is read only to recognise this refusal and is not
    /// kept; [`Error::reason`] is [`API_ERROR_REASON_FEE_REQUOTE_REQUIRED`].
    /// `status` / `code` are the HTTP answer's.
    WalletFeeRequoteRequired {
        status: u16,
        code: String,
        request_id: Option<String>,
    },
    /// Wallet: 422 `WALLET_BULK_INSUFFICIENT_FUNDS` — a bulk payout with fees
    /// was not approved because the balance does not cover amounts + fees +
    /// taxes. `details` keeps only the keys of
    /// [`WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS`](crate::WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS)
    /// (`requiredMinor`, `availableMinor`, `shortfallMinor`, `amountMinor`,
    /// `feeTotalMinor`, `taxTotalMinor`, `currency`) whose value is a text of
    /// 1–64 letters, digits and `_ . : -`: minor-unit amounts in the batch
    /// currency. A key the gateway did not send (or sent in another form) is
    /// absent; nothing else of the answer is kept.
    WalletBulkInsufficientFunds {
        details: BTreeMap<String, String>,
        request_id: Option<String>,
    },
}

/// The kind of an [`Error::WalletCustomerSession`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WalletCustomerSessionErrorKind {
    /// The session is not ended but cannot be used right now (409
    /// `AUTH_REFRESH_IN_PROGRESS`: another process is refreshing it).
    Session,
    /// 401 `AUTH_SESSION_BINDING_MISMATCH` / `AUTH_SESSION_BINDING_REQUIRED`:
    /// signed with another key than the one that opened the session. The
    /// session is not burned.
    Binding,
    /// 401 `AUTH_REFRESH_REUSED`: a rotated refresh token was sent again; the
    /// gateway revoked the whole session.
    RefreshReused,
    /// Expired, revoked, refresh token invalid, re-authentication required,
    /// or no session stored for the customer.
    Expired,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(field) => write!(f, "lunixi: invalid {field}"),
            Self::MissingOrderDetails { operation, fields } => write!(
                f,
                "lunixi: {operation} requires the order details: {}",
                fields.join(", ")
            ),
            Self::Api { status, code, .. } => {
                write!(f, "lunixi: API request failed (HTTP {status}, code {code})")
            }
            Self::Transport => f.write_str("lunixi: transport failed"),
            Self::Response(reason) => write!(f, "lunixi: invalid response ({reason})"),
            Self::Webhook => f.write_str("lunixi: webhook verification failed"),
            Self::Inbox => f.write_str("lunixi: webhook persistence failed"),
            Self::PhysicalPosCardDataRejected { field, .. } => write!(
                f,
                "lunixi: physical POS requests must not contain card data (field {}); the card is read on the device",
                field.as_deref().unwrap_or("unknown")
            ),
            Self::PhysicalPosOutcomeUnknown { attempts, .. } => write!(
                f,
                "lunixi: physical POS payment outcome unknown after {attempts} attempt(s); call again with the same idempotency key"
            ),
            Self::PhysicalPosRateLimit { retry_after, .. } => match retry_after {
                Some(seconds) => write!(
                    f,
                    "lunixi: physical POS rate limit (HTTP 429), retry after {seconds} s"
                ),
                None => f.write_str("lunixi: physical POS rate limit (HTTP 429)"),
            },
            Self::PhysicalPosVoidAfterSettlement { .. } => f.write_str(
                "lunixi: physical POS payment is already settled; use a REFUND reversal",
            ),
            Self::WalletCustomerSession {
                kind,
                status,
                session_ended,
                ..
            } => write!(
                f,
                "lunixi: wallet customer session error ({kind:?}, HTTP {status}){}",
                if *session_ended {
                    "; start a new session"
                } else {
                    ""
                }
            ),
            Self::WalletCustomerSessionNotIssued { .. } => f.write_str(
                "lunixi: the wallet customer session was not issued; start a new session",
            ),
            Self::WalletCustomerRevokeIncomplete { .. } => f.write_str(
                "lunixi: the wallet customer session revoke did not finish; send the same revoke again",
            ),
            Self::TokenStore => f.write_str("lunixi: wallet customer token store failed"),
            Self::WalletFeeRequoteRequired { status, code, .. } => write!(
                f,
                "lunixi: the wallet fee changed since the quote (HTTP {status}, code {code}); quote again and ask the customer to confirm"
            ),
            Self::WalletBulkInsufficientFunds { .. } => f.write_str(
                "lunixi: the wallet bulk payout balance does not cover amounts, fees and taxes (HTTP 422, code WALLET_BULK_INSUFFICIENT_FUNDS)",
            ),
        }
    }
}
impl std::error::Error for Error {}
impl Error {
    /// `physical_pos.payment.card_data_rejected`.
    pub const PHYSICAL_POS_CARD_DATA_REJECTED_CODE: &str =
        "physical_pos.payment.card_data_rejected";
    /// `physical_pos.payment.void_after_settlement`.
    pub const PHYSICAL_POS_VOID_AFTER_SETTLEMENT_CODE: &str =
        "physical_pos.payment.void_after_settlement";

    /// What the SDK itself recognised about a refusal, as a fixed value (never
    /// the gateway's text); `None` otherwise. Today
    /// [`API_ERROR_REASON_FEE_REQUOTE_REQUIRED`] for
    /// [`Error::WalletFeeRequoteRequired`].
    pub fn reason(&self) -> Option<&'static str> {
        match self {
            Self::WalletFeeRequoteRequired { .. } => Some(API_ERROR_REASON_FEE_REQUOTE_REQUIRED),
            _ => None,
        }
    }
}
/// SDK result type.
pub type Result<T> = std::result::Result<T, Error>;
