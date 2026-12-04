//! Readers of verified `bank_account.*`, `bank_transfer.*`, `bank_pos.*`
//! and `bank_connection.*` webhooks.

use super::values::{
    BANK_CONNECT_EVENT_TYPES, BANK_CONNECTION_EVENT_TYPES, BANK_POS_EVENT_TYPES,
    BANK_TRANSFER_EVENT_TYPES,
};
use crate::{
    Result, WebhookEvent,
    route_table::{webhook_data, webhook_minor, webhook_text},
};
use serde_json::Value;
use std::fmt;

/// The `data` of a verified `bank_account.transaction.received` webhook
/// ([`bank_connect_events`](crate::bank_connect_events)). Only the
/// allow-listed fields are read; fields without a value are `None`. Dedupe
/// on `event_id` (the same on every redelivery).
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankAccountTransactionReceived {
    /// The event id.
    pub event_id: String,
    pub transaction_id: String,
    pub account_id: String,
    pub connection_id: Option<String>,
    pub bank_eft_code: Option<String>,
    pub bank_name: Option<String>,
    /// `CREDIT` or `DEBIT`.
    pub direction: String,
    /// Positive minor-unit text.
    pub amount_minor: String,
    pub currency: String,
    pub booked_at: Option<String>,
    pub value_at: Option<String>,
    pub received_at: Option<String>,
    /// [`bank_transaction_type`](crate::bank_transaction_type) value.
    pub canonical_type: Option<String>,
    /// The bank's own text, as sent.
    pub description: Option<String>,
    pub counterparty_name_masked: Option<String>,
    pub counterparty_iban_masked: Option<String>,
    pub receipt_no: Option<String>,
}
impl fmt::Debug for BankAccountTransactionReceived {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BankAccountTransactionReceived")
            .field("event_id", &self.event_id)
            .field("transaction_id", &self.transaction_id)
            .field("direction", &self.direction)
            .finish_non_exhaustive()
    }
}
impl BankAccountTransactionReceived {
    /// Reads an event the [`WebhookVerifier`](crate::WebhookVerifier)
    /// accepted. Another event type, missing core fields or a malformed
    /// amount is `Error::Invalid`.
    pub fn from_event(event: &WebhookEvent) -> Result<Self> {
        let data = webhook_data(
            event,
            BANK_CONNECT_EVENT_TYPES,
            "not a bank_account.* webhook event",
        )?;
        let text = |key| webhook_text(data, key);
        let required =
            |key| webhook_text(data, key).ok_or(crate::Error::Invalid("bank account webhook data"));
        Ok(Self {
            event_id: event.id().to_owned(),
            transaction_id: required("transactionId")?,
            account_id: required("accountId")?,
            connection_id: text("connectionId"),
            bank_eft_code: text("bankEftCode"),
            bank_name: text("bankName"),
            direction: required("direction")?,
            amount_minor: webhook_minor(data, "amountMinor", "bank account webhook amount")?,
            currency: required("currency")?,
            booked_at: text("bookedAt"),
            value_at: text("valueAt"),
            received_at: text("receivedAt"),
            canonical_type: text("canonicalType"),
            description: text("description"),
            counterparty_name_masked: text("counterpartyNameMasked"),
            counterparty_iban_masked: text("counterpartyIbanMasked"),
            receipt_no: text("receiptNo"),
        })
    }
}

/// The `data` of a verified `bank_transfer.*` webhook
/// ([`bank_transfer_events`](crate::bank_transfer_events)). Only the
/// allow-listed fields are read; fields without a value are `None`. One
/// event per transfer and type; dedupe on `event_id`.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankTransferWebhookData {
    /// The event id.
    pub event_id: String,
    /// The event type ([`bank_transfer_events`](crate::bank_transfer_events)).
    pub event_type: String,
    pub transfer_id: String,
    pub connection_id: Option<String>,
    pub account_id: Option<String>,
    pub bank_eft_code: Option<String>,
    pub bank_name: Option<String>,
    /// [`bank_transfer_status`](crate::bank_transfer_status) value.
    pub status: String,
    /// [`bank_transfer_rail`](crate::bank_transfer_rail) value, when known.
    pub rail: Option<String>,
    /// Positive minor-unit text.
    pub amount_minor: String,
    pub currency: String,
    pub receiver_iban_masked: Option<String>,
    pub receiver_name_masked: Option<String>,
    pub payment_purpose: Option<String>,
    pub description: Option<String>,
    /// `bank_connect.transfer.*` on a failed transfer.
    pub failure_code: Option<String>,
    pub idempotency_key: Option<String>,
    pub created_at: Option<String>,
    pub completed_at: Option<String>,
    pub failed_at: Option<String>,
    pub returned_at: Option<String>,
}
impl fmt::Debug for BankTransferWebhookData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BankTransferWebhookData")
            .field("event_id", &self.event_id)
            .field("event_type", &self.event_type)
            .field("transfer_id", &self.transfer_id)
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}
impl BankTransferWebhookData {
    /// Reads an event the [`WebhookVerifier`](crate::WebhookVerifier)
    /// accepted. Another event type (a payment `payment.bank_transfer.*`
    /// event included), missing core fields or a malformed amount is
    /// `Error::Invalid`.
    pub fn from_event(event: &WebhookEvent) -> Result<Self> {
        let data = webhook_data(
            event,
            BANK_TRANSFER_EVENT_TYPES,
            "not a bank_transfer.* webhook event",
        )?;
        let text = |key| webhook_text(data, key);
        let required = |key| {
            webhook_text(data, key).ok_or(crate::Error::Invalid("bank transfer webhook data"))
        };
        Ok(Self {
            event_id: event.id().to_owned(),
            event_type: event.event_type().to_owned(),
            transfer_id: required("transferId")?,
            connection_id: text("connectionId"),
            account_id: text("accountId"),
            bank_eft_code: text("bankEftCode"),
            bank_name: text("bankName"),
            status: required("status")?,
            rail: text("rail"),
            amount_minor: webhook_minor(data, "amountMinor", "bank transfer webhook amount")?,
            currency: required("currency")?,
            receiver_iban_masked: text("receiverIbanMasked"),
            receiver_name_masked: text("receiverNameMasked"),
            payment_purpose: text("paymentPurpose"),
            description: text("description"),
            failure_code: text("failureCode"),
            idempotency_key: text("idempotencyKey"),
            created_at: text("createdAt"),
            completed_at: text("completedAt"),
            failed_at: text("failedAt"),
            returned_at: text("returnedAt"),
        })
    }
}

/// The `data` of a verified `bank_pos.day_closed` webhook
/// ([`bank_pos_events`](crate::bank_pos_events)): a POS account's day
/// closed (the bank's end of day was read for the first time). Only the
/// allow-listed fields are read; fields without a value are `None`. Dedupe
/// on `event_id`.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankPosDayClosed {
    /// The event id.
    pub event_id: String,
    /// The POS account (`acquiringAccountId`).
    pub acquiring_account_id: String,
    pub connection_id: Option<String>,
    pub bank_eft_code: Option<String>,
    pub bank_name: Option<String>,
    pub merchant_number: Option<String>,
    /// `YYYY-MM-DD`, Turkey time.
    pub business_date: String,
    pub sale_count: i64,
    /// Non-negative minor-unit text.
    pub sale_amount_minor: String,
    pub refund_count: i64,
    /// Non-negative minor-unit text.
    pub refund_amount_minor: String,
    /// Minor-unit text; negative when refunds exceed sales.
    pub net_amount_minor: String,
    /// Non-negative minor-unit text.
    pub commission_amount_minor: String,
    pub currency: String,
}
impl fmt::Debug for BankPosDayClosed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BankPosDayClosed")
            .field("event_id", &self.event_id)
            .field("acquiring_account_id", &self.acquiring_account_id)
            .field("business_date", &self.business_date)
            .finish_non_exhaustive()
    }
}
impl BankPosDayClosed {
    /// Reads an event the [`WebhookVerifier`](crate::WebhookVerifier)
    /// accepted. Another event type, missing core fields, a count that is
    /// not an integer or a malformed amount is `Error::Invalid`.
    pub fn from_event(event: &WebhookEvent) -> Result<Self> {
        let data = webhook_data(
            event,
            BANK_POS_EVENT_TYPES,
            "not a bank_pos.* webhook event",
        )?;
        let text = |key| webhook_text(data, key);
        let required = |key| {
            webhook_text(data, key).ok_or(crate::Error::Invalid("POS day closed webhook data"))
        };
        let count = |key: &str| {
            data.get(key)
                .and_then(Value::as_i64)
                .ok_or(crate::Error::Invalid("POS day closed webhook count"))
        };
        let net_amount_minor = webhook_text(data, "netAmountMinor")
            .filter(|amount| crate::money::parse_minor(amount, false, true).is_ok())
            .ok_or(crate::Error::Invalid("POS day closed webhook amount"))?;
        Ok(Self {
            event_id: event.id().to_owned(),
            acquiring_account_id: required("acquiringAccountId")?,
            connection_id: text("connectionId"),
            bank_eft_code: text("bankEftCode"),
            bank_name: text("bankName"),
            merchant_number: text("merchantNumber"),
            business_date: required("businessDate")?,
            sale_count: count("saleCount")?,
            sale_amount_minor: webhook_minor(
                data,
                "saleAmountMinor",
                "POS day closed webhook amount",
            )?,
            refund_count: count("refundCount")?,
            refund_amount_minor: webhook_minor(
                data,
                "refundAmountMinor",
                "POS day closed webhook amount",
            )?,
            net_amount_minor,
            commission_amount_minor: webhook_minor(
                data,
                "commissionAmountMinor",
                "POS day closed webhook amount",
            )?,
            currency: required("currency")?,
        })
    }
}

/// One account of the previous connection and the same account on the new
/// one (`accountLinks[]` of `bank_connection.provider_changed`).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankConnectionAccountLink {
    /// The account on the previous connection.
    pub from_account_id: String,
    /// The account on the new connection.
    pub to_account_id: String,
    /// [`bank_account_link_matched_by`](crate::bank_account_link_matched_by)
    /// value; an unlisted value is kept as it is.
    pub matched_by: Option<String>,
}

/// The `data` of a verified `bank_connection.provider_changed` webhook
/// ([`bank_connection_events`](crate::bank_connection_events)): the
/// connection `previous_connection_id` (now `DISCONNECTED`) was replaced by
/// `connection_id` on the provider `provider_code`. Only the allow-listed
/// fields are read; fields without a value are `None`. Dedupe on
/// `event_id`.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct BankConnectionProviderChanged {
    /// The event id.
    pub event_id: String,
    pub previous_connection_id: String,
    pub connection_id: String,
    pub bank_eft_code: Option<String>,
    pub bank_name: Option<String>,
    pub previous_provider_code: Option<String>,
    pub provider_code: String,
    pub provider_display_name: Option<String>,
    /// The new connection's
    /// [`bank_connection_status`](crate::bank_connection_status).
    pub status: Option<String>,
    /// Each account of the previous connection with its new account.
    pub account_links: Vec<BankConnectionAccountLink>,
    pub changed_at: Option<String>,
}
impl fmt::Debug for BankConnectionProviderChanged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BankConnectionProviderChanged")
            .field("event_id", &self.event_id)
            .field("previous_connection_id", &self.previous_connection_id)
            .field("connection_id", &self.connection_id)
            .field("provider_code", &self.provider_code)
            .finish_non_exhaustive()
    }
}
impl BankConnectionProviderChanged {
    /// Reads an event the [`WebhookVerifier`](crate::WebhookVerifier)
    /// accepted. Another event type, a missing `previousConnectionId`,
    /// `connectionId` or `providerCode`, or an `accountLinks` that is not a
    /// list of `{fromAccountId, toAccountId}` objects is `Error::Invalid`.
    pub fn from_event(event: &WebhookEvent) -> Result<Self> {
        let data = webhook_data(
            event,
            BANK_CONNECTION_EVENT_TYPES,
            "not a bank_connection.* webhook event",
        )?;
        let text = |key| webhook_text(data, key);
        let required = |key| {
            webhook_text(data, key).ok_or(crate::Error::Invalid("bank connection webhook data"))
        };
        let account_links = match data.get("accountLinks") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(links)) => {
                links.iter().map(account_link).collect::<Result<Vec<_>>>()?
            }
            Some(_) => {
                return Err(crate::Error::Invalid(
                    "bank connection webhook account links",
                ));
            }
        };
        Ok(Self {
            event_id: event.id().to_owned(),
            previous_connection_id: required("previousConnectionId")?,
            connection_id: required("connectionId")?,
            bank_eft_code: text("bankEftCode"),
            bank_name: text("bankName"),
            previous_provider_code: text("previousProviderCode"),
            provider_code: required("providerCode")?,
            provider_display_name: text("providerDisplayName"),
            status: text("status"),
            account_links,
            changed_at: text("changedAt"),
        })
    }
}

fn account_link(link: &Value) -> Result<BankConnectionAccountLink> {
    let invalid = || crate::Error::Invalid("bank connection webhook account links");
    let link = link.as_object().ok_or_else(invalid)?;
    Ok(BankConnectionAccountLink {
        from_account_id: webhook_text(link, "fromAccountId").ok_or_else(invalid)?,
        to_account_id: webhook_text(link, "toAccountId").ok_or_else(invalid)?,
        matched_by: webhook_text(link, "matchedBy"),
    })
}
