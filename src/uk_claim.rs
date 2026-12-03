//! UK APP reimbursement claims — wire values of `POST /api/v1/fraud/uk-claims`
//! and the local body check.
//!
//! The gateway rejects an unknown key with 400; these lists let the SDK fail
//! before sending.
use crate::{Error, Result};
use serde_json::{Map, Value};

/// Body fields of `fraud().uk_claims().open`. `merchantId` / `tenantId` are
/// never accepted: the tenant comes from the credentials.
pub const UK_CLAIM_FIELDS: &[&str] = &[
    "role",
    "reportedAt",
    "externalClaimRef",
    "linkedClaimIds",
    "subMerchantRef",
    "victimRef",
    "payerType",
    "payerStaffCount",
    "payerTurnoverOrBalanceEurMinor",
    "payerAnnualIncomeGbpMinor",
    "reportedBy",
    "scamType",
    "currency",
    "counterpartyPspCode",
    "payments",
];

/// Fields of one entry of `payments`.
pub const UK_CLAIM_PAYMENT_FIELDS: &[&str] = &[
    "paymentRef",
    "fraudDecisionLogId",
    "traceId",
    "scheme",
    "executedAt",
    "amountMinor",
    "receivingPspCode",
    "payeeIban",
    "payeeSortCode",
    "payeeAccountNumber",
    "warningRecord",
    "delayRecord",
];

/// `role`: whether you sent or received the claimed payments.
pub const UK_CLAIM_ROLES: &[&str] = &["sending", "receiving"];

/// `payerType`.
pub const UK_CLAIM_PAYER_TYPES: &[&str] = &[
    "individual",
    "micro_enterprise",
    "charity",
    "business_other",
];

/// `reportedBy`.
pub const UK_CLAIM_REPORTED_BY: &[&str] = &["victim", "agent"];

/// `scamType`.
pub const UK_CLAIM_SCAM_TYPES: &[&str] = &[
    "impersonation_bank_police",
    "impersonation_other",
    "investment",
    "romance",
    "purchase",
    "advance_fee",
    "invoice_mandate",
    "ceo_fraud",
    "other",
];

/// `payments[].scheme`.
pub const UK_CLAIM_SCHEMES: &[&str] = &[
    "faster_payments",
    "chaps",
    "bacs",
    "sepa",
    "swift",
    "on_us",
    "card",
    "other",
];

/// Deadline kinds carried by the `fraud.uk_claim.deadline` webhook event.
pub const UK_CLAIM_DEADLINE_KINDS: &[&str] = &["receiving_notify", "reimburse", "hard_close"];

/// Most payments in one claim.
pub const UK_CLAIM_MAX_PAYMENTS: usize = 200;
/// Most `linkedClaimIds` in one claim.
pub const UK_CLAIM_MAX_LINKED_CLAIMS: usize = 20;

/// Validates the `X-Actor-Id` value (the analyst recording the claim) and
/// returns it trimmed.
pub(crate) fn actor_id(value: &str) -> Result<&str> {
    let value = value.trim();
    if !crate::client::valid_actor_id(value) {
        return Err(Error::Invalid(
            "actor id (X-Actor-Id) is required: the analyst recording the claim, 1-64 characters of letters, digits and . _ @ + -",
        ));
    }
    Ok(value)
}

fn reject_unknown(
    object: &Map<String, Value>,
    allowed: &[&str],
    error: &'static str,
) -> Result<()> {
    if object.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(Error::Invalid(error));
    }
    Ok(())
}

fn require_date_time(value: Option<&Value>, error: &'static str) -> Result<()> {
    value
        .and_then(Value::as_str)
        .and_then(crate::timestamp::parse_rfc3339)
        .map(|_| ())
        .ok_or(Error::Invalid(error))
}

fn require_one_of(value: Option<&Value>, values: &[&str], error: &'static str) -> Result<()> {
    match value {
        None => Ok(()),
        Some(v) if v.as_str().is_some_and(|s| values.contains(&s)) => Ok(()),
        Some(_) => Err(Error::Invalid(error)),
    }
}

/// A canonical minor-unit integer string; `positive` excludes `"0"`.
fn is_minor(value: &Value, positive: bool) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let bytes = text.as_bytes();
    !bytes.is_empty()
        && bytes.iter().all(u8::is_ascii_digit)
        && if positive {
            bytes[0] != b'0'
        } else {
            bytes[0] != b'0' || bytes.len() == 1
        }
}

const MINOR_ERROR: &str =
    "UK claim amount (a minor-unit integer string such as \"250000\", not a number)";

fn require_minor(value: Option<&Value>, positive: bool) -> Result<()> {
    match value {
        Some(v) if !is_minor(v, positive) => Err(Error::Invalid(MINOR_ERROR)),
        _ => Ok(()),
    }
}

fn payment(entry: &Value) -> Result<()> {
    let object = entry
        .as_object()
        .ok_or(Error::Invalid("UK claim payment object"))?;
    reject_unknown(
        object,
        UK_CLAIM_PAYMENT_FIELDS,
        "unknown UK claim payment field (the gateway rejects it with 400)",
    )?;
    require_date_time(
        object.get("executedAt"),
        "UK claim payments[].executedAt (an RFC 3339 date-time string)",
    )?;
    let amount = object.get("amountMinor").ok_or(Error::Invalid(
        "UK claim payments[].amountMinor is required",
    ))?;
    require_minor(Some(amount), true)?;
    require_one_of(
        object.get("scheme"),
        UK_CLAIM_SCHEMES,
        "UK claim payments[].scheme",
    )
}

/// Checks a claim body against the gateway contract. Currency is GBP only;
/// amounts are canonical minor-unit strings.
pub(crate) fn validate(claim: &Value) -> Result<()> {
    let object = claim.as_object().ok_or(Error::Invalid("UK claim object"))?;
    reject_unknown(
        object,
        UK_CLAIM_FIELDS,
        "unknown UK claim field (the gateway rejects it with 400)",
    )?;
    require_one_of(
        object.get("role"),
        UK_CLAIM_ROLES,
        "UK claim role (sending | receiving)",
    )?;
    if !object.contains_key("role") {
        return Err(Error::Invalid(
            "UK claim role is required (sending | receiving)",
        ));
    }
    require_date_time(
        object.get("reportedAt"),
        "UK claim reportedAt (an RFC 3339 date-time string)",
    )?;
    require_one_of(
        object.get("payerType"),
        UK_CLAIM_PAYER_TYPES,
        "UK claim payerType",
    )?;
    require_one_of(
        object.get("reportedBy"),
        UK_CLAIM_REPORTED_BY,
        "UK claim reportedBy",
    )?;
    require_one_of(
        object.get("scamType"),
        UK_CLAIM_SCAM_TYPES,
        "UK claim scamType",
    )?;
    if object.get("currency").is_some_and(|c| c != "GBP") {
        return Err(Error::Invalid(
            "UK claim currency (UK reimbursement claims are GBP only)",
        ));
    }
    if object
        .get("payerStaffCount")
        .is_some_and(|count| !count.is_u64())
    {
        return Err(Error::Invalid(
            "UK claim payerStaffCount (a non-negative integer)",
        ));
    }
    require_minor(object.get("payerTurnoverOrBalanceEurMinor"), false)?;
    require_minor(object.get("payerAnnualIncomeGbpMinor"), false)?;
    if object.get("linkedClaimIds").is_some_and(|ids| {
        ids.as_array()
            .is_none_or(|list| list.len() > UK_CLAIM_MAX_LINKED_CLAIMS)
    }) {
        return Err(Error::Invalid(
            "UK claim linkedClaimIds (an array of at most 20 ids)",
        ));
    }
    let payments = object
        .get("payments")
        .and_then(Value::as_array)
        .filter(|list| (1..=UK_CLAIM_MAX_PAYMENTS).contains(&list.len()))
        .ok_or(Error::Invalid("UK claim payments (1 to 200 payments)"))?;
    payments.iter().try_for_each(payment)
}
