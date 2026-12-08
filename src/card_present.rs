//! Card-present (physical POS) wire values.
//!
//! Terminal, store, cashier and card-reading details travel with the decision
//! request in `pointOfSale` (with channel `card_present`) and flat on an
//! ingested event. Every field is optional. A value outside a dictionary is
//! dropped from a decision request (the decision still runs) and is a 400 at
//! event ingest. There is no field for a card number, track data, PIN or CVV:
//! identify the card with your own digest or token (`payment.cardFingerprint`).
//! Ids are letters, digits and `. _ : @ / -` (1-128 characters); amounts are
//! minor-unit integer strings with a currency.

use serde_json::Value;

use crate::{Error, Result};

/// Channel of a card-present decision request.
pub const FRAUD_CARD_PRESENT_CHANNEL: &str = "card_present";
/// Card-present operation kinds (`operationKind`).
pub const FRAUD_POS_OPERATION_KINDS: &[&str] = &[
    "pos_sale",
    "pos_preauth",
    "pos_preauth_close",
    "pos_void",
    "pos_refund",
    "pos_unmatched_refund",
];
/// Payment instrument; separates cards from non-card instruments.
pub const FRAUD_POS_PAYMENT_INSTRUMENTS: &[&str] = &[
    "card",
    "meal_card",
    "gift_card",
    "city_card",
    "qr",
    "wallet",
    "cash",
    "bank_transfer",
    "other",
];
/// How the card was read at the terminal.
pub const FRAUD_POS_ENTRY_MODES: &[&str] =
    &["chip", "contactless", "swipe", "manual", "qr", "other"];
/// Cardholder verification method (CVM).
pub const FRAUD_POS_CARDHOLDER_VERIFICATIONS: &[&str] =
    &["pin", "signature", "consumer_device", "none"];
/// Card type.
pub const FRAUD_POS_CARD_TYPES: &[&str] = &["credit", "debit", "prepaid"];
/// Terminal events at event ingest; not money movements.
pub const FRAUD_POS_TERMINAL_EVENT_TYPES: &[&str] = &[
    "terminal_relocated",
    "terminal_bank_list_changed",
    "terminal_software_changed",
    "terminal_went_offline",
    "terminal_came_online",
    "terminal_paired",
    "terminal_pairing_rejected",
    "terminal_key_rotated",
];
/// Cashier events at event ingest.
pub const FRAUD_POS_CASHIER_EVENT_TYPES: &[&str] = &["cashier_login_failed", "cashier_locked"];
/// The bank's end-of-day versus your system; needs `settlement.bankCount` or
/// `settlement.bankAmount`.
pub const FRAUD_POS_SETTLEMENT_EVENT_TYPE: &str = "settlement_reported";
/// Every card-present context event type accepted by event ingest.
pub const FRAUD_POS_CONTEXT_EVENT_TYPES: &[&str] = &[
    "terminal_relocated",
    "terminal_bank_list_changed",
    "terminal_software_changed",
    "terminal_went_offline",
    "terminal_came_online",
    "terminal_paired",
    "terminal_pairing_rejected",
    "terminal_key_rotated",
    "cashier_login_failed",
    "cashier_locked",
    "settlement_reported",
];
/// Keys of `pointOfSale`.
pub const FRAUD_POINT_OF_SALE_FIELDS: &[&str] = &[
    "terminalId",
    "terminalLocation",
    "storeId",
    "registerId",
    "cashierId",
    "timezone",
    "paymentInstrument",
    "entryMode",
    "cardholderVerification",
    "offlineApproved",
    "fallbackUsed",
    "cardType",
    "cardDomestic",
    "terminalSoftwareVersion",
    "original",
];
/// Keys of `pointOfSale.terminalLocation`.
pub const FRAUD_POINT_OF_SALE_LOCATION_FIELDS: &[&str] = &["country", "city", "district"];
/// Keys of `original`: the original transaction of a refund, void or
/// pre-authorization close.
pub const FRAUD_POINT_OF_SALE_ORIGINAL_FIELDS: &[&str] = &[
    "paymentId",
    "transactionRef",
    "occurredAt",
    "amount",
    "currency",
    "terminalId",
    "storeId",
    "cashierId",
    "cardFingerprint",
];
/// Card-present fields that sit flat on an ingested event.
pub const FRAUD_POS_EVENT_FIELDS: &[&str] = &[
    "terminalCountry",
    "terminalCity",
    "terminalDistrict",
    "terminalTimezone",
    "terminalSoftwareVersion",
    "storeId",
    "registerId",
    "cashierId",
    "paymentInstrument",
    "entryMode",
    "cardholderVerification",
    "offlineApproved",
    "fallbackUsed",
    "cardType",
    "cardDomestic",
    "cardCountry",
    "original",
    "settlement",
];
/// Keys of an event's `settlement` object.
pub const FRAUD_POS_SETTLEMENT_FIELDS: &[&str] = &[
    "businessDate",
    "bankCount",
    "bankAmount",
    "systemCount",
    "systemAmount",
    "currency",
];

/// Checks only the key set of `pointOfSale`: a value outside a dictionary is
/// dropped by the service and the decision still runs. An unknown key fails
/// locally, which also keeps raw card data out of the request.
pub(crate) fn validate_point_of_sale(value: &Value) -> Result<()> {
    let object = keys(value, FRAUD_POINT_OF_SALE_FIELDS)?;
    for (name, allowed) in [
        ("terminalLocation", FRAUD_POINT_OF_SALE_LOCATION_FIELDS),
        ("original", FRAUD_POINT_OF_SALE_ORIGINAL_FIELDS),
    ] {
        if let Some(nested) = object.get(name).filter(|v| !v.is_null()) {
            keys(nested, allowed)?;
        }
    }
    Ok(())
}

fn keys<'a>(value: &'a Value, allowed: &[&str]) -> Result<&'a serde_json::Map<String, Value>> {
    let object = value
        .as_object()
        .ok_or(Error::Invalid("pointOfSale (must be an object)"))?;
    if object.keys().any(|k| !allowed.contains(&k.as_str())) {
        return Err(Error::Invalid(
            "pointOfSale key (never send a card number, track data, PIN or CVV; use payment.cardFingerprint)",
        ));
    }
    Ok(object)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn point_of_sale_keys_are_checked_locally() {
        let valid = json!({
            "terminalId": "T-0042",
            "terminalLocation": { "country": "TR", "city": "Istanbul" },
            "entryMode": "fallback_swipe",
            "original": { "paymentId": "pay_1", "amount": "125000", "currency": "TRY" }
        });
        assert!(validate_point_of_sale(&valid).is_ok());
        for pos in [
            json!({ "cardNumber": "4111" }),
            json!({ "terminalLocation": { "street": "x" } }),
            json!({ "original": { "pan": "x" } }),
            json!("T-1"),
        ] {
            assert!(validate_point_of_sale(&pos).is_err(), "{pos}");
        }
    }

    #[test]
    fn context_event_types_join_terminal_cashier_and_settlement() {
        let joined: Vec<&str> = FRAUD_POS_TERMINAL_EVENT_TYPES
            .iter()
            .chain(FRAUD_POS_CASHIER_EVENT_TYPES)
            .chain(&[FRAUD_POS_SETTLEMENT_EVENT_TYPE])
            .copied()
            .collect();
        assert_eq!(joined, FRAUD_POS_CONTEXT_EVENT_TYPES);
    }
}
