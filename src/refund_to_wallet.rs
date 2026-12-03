//! Refund to wallet: `POST /api/v1/payments/{id}/refund-to-wallet` and the
//! read-only `POST /api/v1/payments/{id}/refund-to-wallet/eligibility`
//! (permission `payment:refund-to-wallet`, signed). Source of truth:
//! nest-payment-gateway `payments/controllers/refund-to-wallet.controller.ts`,
//! `payments/dtos/refund-to-wallet.dto.ts` and
//! `libs/proto/payment/payment-mgmt.proto`.

use crate::{
    Error, Method, Request, Response, Result,
    client::{require_key, valid_id},
    payments::{Payments, money},
};
use serde_json::{Map, Value};

/// Body members of [`Payments::refund_to_wallet`] (gateway `RefundToWalletDto`).
pub const REFUND_TO_WALLET_FIELDS: &[&str] = &["amount", "reason", "programId", "customerId"];
/// Body members of [`Payments::refund_to_wallet_eligibility`] (gateway
/// `RefundToWalletEligibilityDto`).
pub const REFUND_TO_WALLET_ELIGIBILITY_FIELDS: &[&str] = &["customerId", "programId"];
/// A payment paid with the wallet is refunded only in full: a partial
/// [`Payments::refund`] is answered with this code.
pub const WALLET_PARTIAL_REFUND_UNSUPPORTED: &str = "payment.refund.wallet_partial_unsupported";

/// `matchStrength` of a refund-to-wallet eligibility answer.
pub mod refund_to_wallet_match_strength {
    /// Found by your `customerId` inside the wallet program.
    pub const STRONG: &str = "STRONG";
    /// Found only by the phone recorded on the order.
    pub const WEAK: &str = "WEAK";
    pub const NONE: &str = "NONE";
    pub const ALL: &[&str] = &[STRONG, WEAK, NONE];
}

/// `matchedBy` of a refund-to-wallet eligibility answer.
pub mod refund_to_wallet_matched_by {
    pub const CUSTOMER_ID: &str = "CUSTOMER_ID";
    pub const PHONE: &str = "PHONE";
    pub const NONE: &str = "NONE";
    pub const ALL: &[&str] = &[CUSTOMER_ID, PHONE, NONE];
}

/// `reason` of a refund-to-wallet eligibility answer.
pub mod refund_to_wallet_eligibility_reason {
    pub const MATCHED: &str = "MATCHED";
    /// No `customerId` and no phone on the order.
    pub const NO_CANDIDATE: &str = "NO_CANDIDATE";
    pub const NOT_FOUND: &str = "NOT_FOUND";
    /// The wallet could not be asked; the refund would go to the card.
    pub const LOOKUP_UNAVAILABLE: &str = "LOOKUP_UNAVAILABLE";
    /// Marketplace / split payments are refunded to the card.
    pub const MARKETPLACE_EXCLUDED: &str = "MARKETPLACE_EXCLUDED";
    /// Only a LIVE payment can be refunded to a wallet.
    pub const WALLET_REQUIRES_LIVE_PAYMENT: &str = "WALLET_REQUIRES_LIVE_PAYMENT";
    pub const ALL: &[&str] = &[
        MATCHED,
        NO_CANDIDATE,
        NOT_FOUND,
        LOOKUP_UNAVAILABLE,
        MARKETPLACE_EXCLUDED,
        WALLET_REQUIRES_LIVE_PAYMENT,
    ];
}

/// Which body a request belongs to; picks the field list and the error texts.
#[derive(Clone, Copy)]
enum Operation {
    Refund,
    Eligibility,
}
impl Operation {
    fn allowed(self) -> &'static [&'static str] {
        match self {
            Self::Refund => REFUND_TO_WALLET_FIELDS,
            Self::Eligibility => REFUND_TO_WALLET_ELIGIBILITY_FIELDS,
        }
    }
    fn unknown_field(self) -> &'static str {
        match self {
            Self::Refund => {
                "refund_to_wallet accepts only amount, reason, programId, customerId (the gateway rejects unknown fields)"
            }
            Self::Eligibility => {
                "refund_to_wallet_eligibility accepts only customerId, programId (the gateway rejects unknown fields)"
            }
        }
    }
}

fn empty_text(field: &str) -> &'static str {
    match field {
        "reason" => "refund_to_wallet reason must be a non-empty string",
        "programId" => "refund_to_wallet programId must be a non-empty string",
        _ => "refund_to_wallet customerId must be a non-empty string",
    }
}

/// Only the allowed members (`null` members dropped); `amount` a positive
/// canonical minor-unit string, every other member non-empty text. `null` and
/// `{}` give an empty body.
fn body(request: &Value, operation: Operation) -> Result<Map<String, Value>> {
    let members = match request {
        Value::Null => return Ok(Map::new()),
        Value::Object(members) => members,
        _ => {
            return Err(Error::Invalid(
                "refund_to_wallet request must be a JSON object",
            ));
        }
    };
    let allowed = operation.allowed();
    if members.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(Error::Invalid(operation.unknown_field()));
    }
    let mut body = Map::new();
    for field in allowed {
        let value = match members.get(*field) {
            None | Some(Value::Null) => continue,
            Some(value) => value,
        };
        if *field == "amount" {
            let amount =
                value
                    .as_str()
                    .filter(|text| money(text).is_ok())
                    .ok_or(Error::Invalid(
                        "refund_to_wallet amount must be a positive canonical minor-unit string",
                    ))?;
            body.insert("amount".into(), Value::from(amount));
            continue;
        }
        let text = value
            .as_str()
            .filter(|text| !text.trim().is_empty())
            .ok_or(Error::Invalid(empty_text(field)))?;
        body.insert((*field).into(), Value::from(text));
    }
    Ok(body)
}

impl Payments<'_> {
    /// Refunds a captured LIVE payment to the buyer's wallet in your wallet
    /// program instead of the card (`POST /payments/{id}/refund-to-wallet`,
    /// permission `payment:refund-to-wallet`, signed; the idempotency key is
    /// required and follows the rule of [`Payments::refund`]).
    ///
    /// `request` (a JSON object, or `Value::Null`) takes only
    /// [`REFUND_TO_WALLET_FIELDS`]: `amount` (positive minor-unit string; leave
    /// it out to refund the remaining refundable amount), `reason`,
    /// `programId` (leave it out when you run a single program) and
    /// `customerId` (your own id of the buyer, a STRONG match; without it only
    /// the phone recorded on the order is tried, a WEAK match). When no wallet
    /// user is found the refund goes to the card. Marketplace / split payments
    /// are refused. Any other member is `Error::Invalid` before sending; an
    /// empty request sends no body. A payment paid WITH the wallet is refunded
    /// with [`Payments::refund`] and only in full
    /// ([`WALLET_PARTIAL_REFUND_UNSUPPORTED`]). Answer: the payment, as
    /// [`Payments::refund`].
    pub async fn refund_to_wallet(&self, id: &str, request: &Value, key: &str) -> Result<Response> {
        let id = valid_id(id)?;
        let body = body(request, Operation::Refund)?;
        require_key(key)?;
        let mut request = Request::new(
            Method::POST,
            format!("/api/v1/payments/{id}/refund-to-wallet"),
        )
        .idempotency_key(key);
        if !body.is_empty() {
            request = request.json(Value::Object(body));
        }
        self.client.send(request).await
    }
    /// Read-only: can [`Payments::refund_to_wallet`] be offered for this
    /// payment, to whom (masked) and how strong is the match
    /// (`POST /payments/{id}/refund-to-wallet/eligibility`, same permission,
    /// signed, no idempotency key; a POST keeps `customerId` out of URLs and
    /// logs). `request` takes only [`REFUND_TO_WALLET_ELIGIBILITY_FIELDS`]
    /// (`customerId`, `programId`); an empty request sends `{}`. Answer
    /// `data`: `eligible`, `matchedBy` ([`refund_to_wallet_matched_by`]),
    /// `matchStrength` ([`refund_to_wallet_match_strength`]), `maskedTarget`,
    /// `defaultDestination` (always `CARD`), `reason`
    /// ([`refund_to_wallet_eligibility_reason`]). Nothing moves until
    /// [`Payments::refund_to_wallet`] is called.
    pub async fn refund_to_wallet_eligibility(
        &self,
        id: &str,
        request: &Value,
    ) -> Result<Response> {
        let id = valid_id(id)?;
        let body = body(request, Operation::Eligibility)?;
        self.client
            .send(
                Request::new(
                    Method::POST,
                    format!("/api/v1/payments/{id}/refund-to-wallet/eligibility"),
                )
                .json(Value::Object(body)),
            )
            .await
    }
}
