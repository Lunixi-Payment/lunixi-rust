//! The routing pin of a subscription (`routing` of the read model) and the
//! `subscription.routing_pin_blocked` webhook.

use super::values::subscription_events;
use crate::{Error, Result, RoutingPin, WebhookEvent};
use serde_json::Value;

fn text(source: &Value, key: &str) -> Option<String> {
    source
        .get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn pin_of(value: &Value) -> RoutingPin {
    RoutingPin {
        provider_code: text(value, "providerCode"),
        credential_id: text(value, "credentialId"),
        mode: text(value, "mode"),
    }
}

/// `routing` of a subscription with a pin
/// ([`SUBSCRIPTION_ROUTING_FIELDS`](crate::SUBSCRIPTION_ROUTING_FIELDS)): the
/// pin of its charges and, while they are stopped by the pin, the block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SubscriptionRouting {
    /// The pin of the charges.
    pub requested: RoutingPin,
    /// The `payment.routing.*` code of the block; `None` when the charges are not stopped.
    pub block_code: Option<String>,
    /// A [`routing_pin_reason`](crate::routing_pin_reason) value, or `None`.
    pub block_reason: Option<String>,
    /// The ISO 8601 time the block was first seen, or `None`.
    pub blocked_at: Option<String>,
}

impl SubscriptionRouting {
    /// Reads `routing` of a subscription (the data of a subscription call,
    /// or one list row); `None` without a pin.
    pub fn from_data(subscription: &Value) -> Option<Self> {
        let routing = subscription
            .get("routing")
            .filter(|value| value.is_object())?;
        let block = routing.get("blocked").filter(|value| value.is_object());
        Some(Self {
            requested: routing.get("requested").map(pin_of).unwrap_or_default(),
            block_code: block.and_then(|block| text(block, "code")),
            block_reason: block.and_then(|block| text(block, "reason")),
            blocked_at: block.and_then(|block| text(block, "at")),
        })
    }

    /// Whether the charges are stopped by the pin.
    pub fn blocked(&self) -> bool {
        self.block_code.is_some()
    }
}

/// The data of a verified `subscription.routing_pin_blocked` webhook
/// ([`SUBSCRIPTION_ROUTING_PIN_BLOCKED_FIELDS`](crate::SUBSCRIPTION_ROUTING_PIN_BLOCKED_FIELDS)):
/// a charge of the subscription stopped because of its routing pin.
#[derive(Clone, Debug, PartialEq)]
pub struct SubscriptionRoutingPinBlocked {
    pub subscription_id: String,
    pub invoice_id: String,
    /// The pin; `None` when the event carries none.
    pub routing: Option<RoutingPin>,
    /// The `payment.routing.*` error code.
    pub code: String,
    /// A [`routing_pin_reason`](crate::routing_pin_reason) value, or `None`.
    pub reason: Option<String>,
    /// ISO 8601, or `None`.
    pub blocked_at: Option<String>,
    /// The whole event data.
    pub raw: Value,
}

impl SubscriptionRoutingPinBlocked {
    /// Reads a verified event; another event type is `Error::Invalid`.
    pub fn from_event(event: &WebhookEvent) -> Result<Self> {
        if event.event_type() != subscription_events::ROUTING_PIN_BLOCKED {
            return Err(Error::Invalid(
                "expected a subscription.routing_pin_blocked event",
            ));
        }
        let data = event.data();
        Ok(Self {
            subscription_id: text(data, "subscriptionId").unwrap_or_default(),
            invoice_id: text(data, "invoiceId").unwrap_or_default(),
            routing: data
                .get("routing")
                .filter(|value| value.is_object())
                .map(pin_of),
            code: text(data, "code").unwrap_or_default(),
            reason: text(data, "reason"),
            blocked_at: text(data, "blockedAt"),
            raw: data.clone(),
        })
    }
}
