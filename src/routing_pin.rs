//! Routing pin (`routing`) and provider connections (`GET /payments/connections`).
//!
//! A payment can be pinned to a provider and/or one of your connections with
//! `routing: { providerCode?, credentialId?, mode? }` on direct payments,
//! checkout and marketplace intents, marketplace card charges, split payment
//! legs, a payment link's `checkout.routing`, subscriptions and the
//! installment quote. `PREFER` (the gateway's default) sends the first attempt to the
//! target and falls back to normal routing (`routing.outcome` `FALLBACK` with
//! a `reason`); `STRICT` uses only the target and answers 422
//! `payment.routing.pin_not_eligible` before any bank call. On a method other
//! than card the provider pin is always strict (the method block's
//! `providerCode`); the mode then applies to the connection choice.

use crate::{
    Client, Error, Method, Request, Response, Result, WebhookEvent,
    method_payment::valid_provider_code, payment_method, payments::Payments,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `routing.mode` values.
pub mod routing_pin_mode {
    /// The gateway's default: the target first, then normal routing.
    pub const PREFER: &str = "PREFER";
    /// Only the target; 422 `payment.routing.pin_not_eligible` otherwise.
    pub const STRICT: &str = "STRICT";
    /// Every value.
    pub const ALL: &[&str] = &[PREFER, STRICT];
}

/// `routing.outcome` of a pinned payment's response, detail and webhooks, and
/// of an installment quote's `data.routing`. In a quote with a `STRICT` pin
/// whose target does not offer the installment the outcome is empty (`null`
/// on the wire): the installment is answered as not offered (`offered:
/// false`) and the reason says why.
pub mod routing_pin_outcome {
    /// The payment went to the pinned target.
    pub const APPLIED: &str = "APPLIED";
    /// `PREFER` only: the target could not take the payment (see `reason`).
    pub const FALLBACK: &str = "FALLBACK";
    /// Every value.
    pub const ALL: &[&str] = &[APPLIED, FALLBACK];
}

/// `routing.reason` of a `FALLBACK` and `details.reason` of 422
/// `payment.routing.pin_not_eligible`. The list may grow; treat an unknown
/// value as "not eligible".
pub mod routing_pin_reason {
    pub const INACTIVE: &str = "INACTIVE";
    pub const MAINTENANCE: &str = "MAINTENANCE";
    pub const CAPACITY: &str = "CAPACITY";
    pub const ENVIRONMENT_MISMATCH: &str = "ENVIRONMENT_MISMATCH";
    pub const CURRENCY_NOT_SUPPORTED: &str = "CURRENCY_NOT_SUPPORTED";
    pub const AMOUNT_OUT_OF_RANGE: &str = "AMOUNT_OUT_OF_RANGE";
    pub const INSTALLMENT_NOT_AUTHORIZED: &str = "INSTALLMENT_NOT_AUTHORIZED";
    pub const THREE_DS_NOT_SUPPORTED: &str = "THREE_DS_NOT_SUPPORTED";
    pub const TWO_D_NOT_SUPPORTED: &str = "TWO_D_NOT_SUPPORTED";
    pub const BANK_NOT_ENABLED: &str = "BANK_NOT_ENABLED";
    /// A card reward selection is bound to another connection (`PREFER`: the pin is dropped).
    pub const REWARD_BINDING: &str = "REWARD_BINDING";
    /// Every value known to this SDK version.
    pub const ALL: &[&str] = &[
        INACTIVE,
        MAINTENANCE,
        CAPACITY,
        ENVIRONMENT_MISMATCH,
        CURRENCY_NOT_SUPPORTED,
        AMOUNT_OUT_OF_RANGE,
        INSTALLMENT_NOT_AUTHORIZED,
        THREE_DS_NOT_SUPPORTED,
        TWO_D_NOT_SUPPORTED,
        BANK_NOT_ENABLED,
        REWARD_BINDING,
    ];
}

/// Error codes of the routing pin (`Error::Api` `code`).
pub mod routing_pin_error_code {
    /// 400: `credentialId` is not one of your connections.
    pub const CREDENTIAL_UNKNOWN: &str = "payment.routing.credential_unknown";
    /// 400: `providerCode` is not connected to your account.
    pub const PROVIDER_NOT_CONNECTED: &str = "payment.routing.provider_not_connected";
    /// 400: the pin does not fit the request; `details.mismatch` is a [`routing_pin_mismatch`](super::routing_pin_mismatch) value.
    pub const PIN_MISMATCH: &str = "payment.routing.pin_mismatch";
    /// 422 (`STRICT`): the target cannot take this payment; `details.reason`. Nothing was charged.
    pub const PIN_NOT_ELIGIBLE: &str = "payment.routing.pin_not_eligible";
    /// 422 (`STRICT`): the pin conflicts with a card reward selection bound elsewhere.
    pub const PIN_CONFLICT: &str = "payment.routing.pin_conflict";
    /// 500: the payment could not be completed; nothing was charged. Retry later.
    pub const PIN_VIOLATION: &str = "payment.routing.pin_violation";
    /// 422: the installment quote was made with another pin (or without one).
    pub const INSTALLMENT_QUOTE_PIN_MISMATCH: &str = "installment.quote.pin_mismatch";
}

/// `details.mismatch` of 400 `payment.routing.pin_mismatch`: what does not fit.
pub mod routing_pin_mismatch {
    /// The connection (`credentialId`) does not belong to `routing.providerCode`.
    pub const PROVIDER_CREDENTIAL: &str = "PROVIDER_CREDENTIAL";
    /// The method block's `providerCode` differs from `routing.providerCode`.
    pub const BLOCK_PROVIDER: &str = "BLOCK_PROVIDER";
    /// The target does not support this payment method (or none of the checkout's methods).
    pub const PAYMENT_METHOD: &str = "PAYMENT_METHOD";
    /// Payment link: the target has no connection in the link's environment (`details.environment`).
    pub const ENVIRONMENT: &str = "ENVIRONMENT";
    /// Every value.
    pub const ALL: &[&str] = &[
        PROVIDER_CREDENTIAL,
        BLOCK_PROVIDER,
        PAYMENT_METHOD,
        ENVIRONMENT,
    ];
}

/// `status` of a connection in [`PaymentConnections::list`] (`ACTIVE`,
/// `MAINTENANCE`, `INACTIVE`) and in the `payment.connection.status_changed`
/// event (`status`, `previousStatus`; also `DELETED`).
pub mod payment_connection_status {
    pub const ACTIVE: &str = "ACTIVE";
    /// Listed so you can see why a `STRICT` pin to it answers 422.
    pub const MAINTENANCE: &str = "MAINTENANCE";
    pub const INACTIVE: &str = "INACTIVE";
    /// Only in the event: the connection was deleted. A deleted connection is not listed.
    pub const DELETED: &str = "DELETED";
    /// Every value.
    pub const ALL: &[&str] = &[ACTIVE, MAINTENANCE, INACTIVE, DELETED];
}

/// `environment` of a connection.
pub mod payment_connection_environment {
    pub const LIVE: &str = "LIVE";
    pub const TEST: &str = "TEST";
    /// Every value.
    pub const ALL: &[&str] = &[LIVE, TEST];
}

/// Webhook event of a connection (one of the `payment.*` events): the status
/// of a connection changed (put into or taken out of maintenance,
/// deactivated, reactivated or deleted), so a `STRICT` integration learns
/// about it before a payment is refused.
pub mod payment_connection_events {
    /// Read the data with [`PaymentConnectionStatusChanged::from_event`](crate::PaymentConnectionStatusChanged::from_event).
    pub const STATUS_CHANGED: &str = "payment.connection.status_changed";
}

/// Fields of the `payment.connection.status_changed` event `data`.
pub const PAYMENT_CONNECTION_STATUS_CHANGED_FIELDS: &[&str] = &[
    "credentialId",
    "merchantId",
    "providerCode",
    "displayName",
    "environment",
    "status",
    "previousStatus",
];

/// Fields of the `routing` request object.
pub const ROUTING_PIN_FIELDS: &[&str] = &["providerCode", "credentialId", "mode"];
/// Fields of the `routing` result of a pinned payment.
pub const ROUTING_PIN_RESULT_FIELDS: &[&str] = &["requested", "outcome", "reason"];
/// Fields of one row of `GET /payments/connections`. Secrets and
/// provider-side account numbers are never returned.
pub const PAYMENT_CONNECTION_FIELDS: &[&str] = &[
    "credentialId",
    "providerCode",
    "providerName",
    "displayName",
    "paymentMethods",
    "environment",
    "status",
    "supports2D",
    "supports3DS",
    "installment",
    "currencies",
];

/// The `routing` object. At least one of `provider_code` and `credential_id`
/// is required; `None` fields are left out. `credential_id` comes from
/// [`PaymentConnections::list`] or the panel and does not change, so keep it
/// in your configuration. Whether the connection is yours and belongs to the
/// provider is checked by the gateway.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutingPin {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_id: Option<String>,
    /// [`routing_pin_mode`]; `None` is `PREFER` on the gateway.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
}

impl RoutingPin {
    /// A pin to a provider (a code from `list_payment_methods`).
    pub fn provider(code: impl Into<String>) -> Self {
        Self {
            provider_code: Some(code.into()),
            ..Self::default()
        }
    }
    /// A pin to one of your connections (a `credentialId`).
    pub fn credential(id: impl Into<String>) -> Self {
        Self {
            credential_id: Some(id.into()),
            ..Self::default()
        }
    }
    /// Adds or replaces the provider code.
    pub fn with_provider_code(mut self, code: impl Into<String>) -> Self {
        self.provider_code = Some(code.into());
        self
    }
    /// Sets the mode ([`routing_pin_mode`]).
    pub fn with_mode(mut self, mode: impl Into<String>) -> Self {
        self.mode = Some(mode.into());
        self
    }
    /// Checks the pin before any request.
    pub fn validate(&self) -> Result<()> {
        if self.provider_code.is_none() && self.credential_id.is_none() {
            return Err(Error::Invalid(
                "routing needs providerCode, credentialId or both",
            ));
        }
        if self
            .provider_code
            .as_deref()
            .is_some_and(|code| !valid_provider_code(code))
        {
            return Err(Error::Invalid(
                "routing.providerCode (letters, digits, _ and -)",
            ));
        }
        if self
            .credential_id
            .as_deref()
            .is_some_and(|id| !credential_id(id))
        {
            return Err(Error::Invalid(
                "routing.credentialId must be a connection id (uuid)",
            ));
        }
        if self
            .mode
            .as_deref()
            .is_some_and(|mode| !routing_pin_mode::ALL.contains(&mode))
        {
            return Err(Error::Invalid("routing.mode must be PREFER or STRICT"));
        }
        Ok(())
    }
}

fn credential_id(id: &str) -> bool {
    let b = id.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| {
            if [8, 13, 18, 23].contains(&i) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// Checks `body.routing` of a raw body when present: an object of the known
/// fields, a valid pin, no pin with `BANK_TRANSFER` and, with a non-card
/// method block, the same provider code as the block.
pub(crate) fn validate_routing_field(
    body: &Value,
    payment_method_code: Option<&str>,
    block_provider_code: Option<&str>,
) -> Result<()> {
    let Some(value) = body.get("routing") else {
        return Ok(());
    };
    let object = value.as_object().ok_or(Error::Invalid(
        "routing must be a JSON object; leave it out for no pin",
    ))?;
    if object
        .keys()
        .any(|k| !ROUTING_PIN_FIELDS.contains(&k.as_str()))
    {
        return Err(Error::Invalid(
            "unknown routing field (providerCode, credentialId, mode)",
        ));
    }
    let text = |key: &str| -> Result<Option<String>> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(Error::Invalid("routing fields must be strings")),
        }
    };
    let pin = RoutingPin {
        provider_code: text("providerCode")?,
        credential_id: text("credentialId")?,
        mode: text("mode")?,
    };
    pin.validate()?;
    if let Some(code) = payment_method_code
        && !code.is_empty()
        && payment_method::normalize(code)? == payment_method::BANK_TRANSFER
    {
        return Err(Error::Invalid(
            "BANK_TRANSFER takes no routing: the platform picks its single provider",
        ));
    }
    if let (Some(block), Some(pinned)) = (block_provider_code, pin.provider_code.as_deref())
        && block != pinned
    {
        return Err(Error::Invalid(
            "routing.providerCode must equal the method block's providerCode",
        ));
    }
    Ok(())
}

/// The `routing` result of a pinned payment's response, detail and
/// webhooks, and of an installment quote.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct RoutingPinResult {
    /// The pin as sent.
    #[serde(default)]
    pub requested: RoutingPin,
    /// [`routing_pin_outcome`]; empty only in an installment quote the
    /// `STRICT` target does not offer (`null` on the wire).
    #[serde(default, deserialize_with = "null_as_empty")]
    pub outcome: String,
    /// [`routing_pin_reason`] when the pin was not applied; an unknown value is kept as it is.
    #[serde(default)]
    pub reason: Option<String>,
}

/// A JSON `null` read as the empty string.
fn null_as_empty<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

impl RoutingPinResult {
    /// Reads `routing` of a payment object (a response's or a webhook's
    /// `data`) or of an installment quote's `data`; `None` when the request
    /// carried no pin.
    pub fn from_data(data: &Value) -> Option<Self> {
        let routing = data.get("routing").filter(|v| v.is_object())?;
        serde_json::from_value(routing.clone()).ok()
    }
    /// Reads `data.routing` of a response; `None` when there is none.
    pub fn from_response(response: &Response) -> Option<Self> {
        response.data.as_ref().and_then(Self::from_data)
    }
}

/// One row of `GET /payments/connections`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PaymentConnection {
    /// The id to send as `routing.credentialId`.
    pub credential_id: String,
    /// The code to send as `routing.providerCode`.
    pub provider_code: String,
    pub provider_name: String,
    /// The name you gave the connection.
    pub display_name: String,
    pub payment_methods: Vec<String>,
    /// [`payment_connection_environment`].
    pub environment: String,
    /// [`payment_connection_status`].
    pub status: String,
    #[serde(rename = "supports2D")]
    pub supports_2d: bool,
    #[serde(rename = "supports3DS")]
    pub supports_3ds: bool,
    pub installment: bool,
    pub currencies: Vec<String>,
}

impl PaymentConnection {
    /// The rows of a [`PaymentConnections::list`] answer.
    pub fn list_from(response: &Response) -> Vec<Self> {
        response
            .data
            .as_ref()
            .and_then(|data| data.get("connections"))
            .and_then(|rows| serde_json::from_value(rows.clone()).ok())
            .unwrap_or_default()
    }
}

/// Your payment provider connections (`client.payments().connections()`):
/// the accounts a payment can be pinned to with `routing.credentialId`. Call
/// it when you set up your integration, not before each payment: a
/// connection's id does not change for its lifetime. A pin with a provider
/// code only needs no listing.
pub struct PaymentConnections<'a> {
    client: &'a Client,
}

impl Payments<'_> {
    /// Your provider connections, the targets of `routing.credentialId`.
    pub fn connections(&self) -> PaymentConnections<'_> {
        PaymentConnections {
            client: self.client,
        }
    }
}

impl PaymentConnections<'_> {
    /// `GET /api/v1/payments/connections` (signed, server only); read the
    /// rows with [`PaymentConnection::list_from`]. Ordered by `providerCode`,
    /// then `displayName`; connections in maintenance and inactive ones are
    /// listed too, deleted ones are not. `Some(code)` lists the connections of
    /// that method only (`QR` is sent as `QR_CODE`); an unknown code is a 400
    /// `payment.method.unknown`.
    pub async fn list(&self, payment_method: Option<&str>) -> Result<Response> {
        let mut r = Request::new(Method::GET, "/api/v1/payments/connections");
        if let Some(m) = payment_method {
            r.query
                .push(("paymentMethod".into(), payment_method::normalize(m)?.into()));
        }
        self.client.send(r).await
    }
}

/// The connection of a verified `payment.connection.status_changed` webhook
/// ([`PAYMENT_CONNECTION_STATUS_CHANGED_FIELDS`]); other fields are in `raw`.
#[derive(Clone, Debug, PartialEq)]
pub struct PaymentConnectionStatusChanged {
    pub credential_id: String,
    pub merchant_id: String,
    pub provider_code: String,
    /// The name of the connection.
    pub display_name: String,
    /// The connection's environment ([`payment_connection_environment`]).
    pub environment: String,
    /// The new status ([`payment_connection_status`]; `DELETED` when the connection was deleted).
    pub status: String,
    /// The status before the change.
    pub previous_status: String,
    /// The whole event data.
    pub raw: Value,
}

impl PaymentConnectionStatusChanged {
    /// Reads a verified event; another event type is `Error::Invalid`.
    pub fn from_event(event: &WebhookEvent) -> Result<Self> {
        if event.event_type() != payment_connection_events::STATUS_CHANGED {
            return Err(Error::Invalid(
                "expected a payment.connection.status_changed event",
            ));
        }
        let data = event.data();
        let text = |key: &str| {
            data.get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        Ok(Self {
            credential_id: text("credentialId"),
            merchant_id: text("merchantId"),
            provider_code: text("providerCode"),
            display_name: text("displayName"),
            environment: text("environment"),
            status: text("status"),
            previous_status: text("previousStatus"),
            raw: data.clone(),
        })
    }

    /// Whether the connection was deleted.
    pub fn deleted(&self) -> bool {
        self.status == payment_connection_status::DELETED
    }
}
