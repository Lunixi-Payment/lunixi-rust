//! Request checks of the agent routes (`agents().*`, `agent_mandates().*`,
//! `agent_confirmation_keys().*`).
//!
//! The rules mirror the gateway and identity validation of
//! `POST /api/v1/identity/agents/verify` and `/api/v1/identity/agent-mandates`
//! so that a request the gateway would refuse fails before it leaves the
//! process. Errors name the field, never its value: signature headers,
//! customer and recipient references stay out of messages.
//!
//! Amounts are canonical minor-unit strings (`"12500"`); they are never
//! turned into numbers on the wire.

use super::values::{
    IDENTITY_AGENT_ACTION_LIMIT_FORMS, IDENTITY_AGENT_ACTION_NATURES, IDENTITY_AGENT_ACTION_RISKS,
    IDENTITY_AGENT_CLASSIFICATIONS, IDENTITY_AGENT_CONFIRMATION_ALGORITHMS,
    IDENTITY_AGENT_CONFIRMATION_FIELDS, IDENTITY_AGENT_CONFIRMATION_KEY_PUBLIC_KEY_FIELDS,
    IDENTITY_AGENT_CONFIRMATION_KEY_REGISTER_FIELDS, IDENTITY_AGENT_CONFIRMATION_KEY_STATUSES,
    IDENTITY_AGENT_MANDATE_STATUSES, IDENTITY_AGENT_PRODUCT_CONTEXTS,
    IDENTITY_AGENT_RECOMMENDATION_DECISIONS, IDENTITY_AGENT_RESERVATION_STATUSES,
    IDENTITY_AGENT_SURFACES, is_identity_agent_action_code,
};
use crate::{Error, Response, Result, route_table::minor_text};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

const MAX_SIGNATURE_HEADER: usize = 8192;
const MAX_AUTHORITY: usize = 255;
const MAX_PATH: usize = 2048;
const MAX_CURSOR: usize = 512;
const MAX_REASON: usize = 256;
const MAX_REFERENCE: usize = 256;
const MAX_RECIPIENTS: usize = 50;
const MAX_COUNT: i64 = 1_000_000;
const MAX_PAGE: i64 = 100;
const MAX_INSTANT: usize = 40;
const MAX_LOOKBACK_DAYS: i64 = 3660;
const MAX_LIST: usize = 50;
const MAX_VELOCITY: usize = 5;
const MAX_AUDIENCE: usize = 260;
const MAX_BODY_DIGEST: usize = 160;
const MAX_CREDENTIAL_ID: usize = 1364;
const MAX_CLIENT_DATA_JSON: usize = 4096;
const MAX_AUTHENTICATOR_DATA: usize = 2048;
const MAX_ASSERTION_SIGNATURE: usize = 1024;
const MAX_JWK_MEMBER: usize = 700;
const MAX_JWK_ALG: usize = 16;
const MAX_JWK_KID: usize = 128;
const MAX_RP_ID: usize = 253;

const VERIFY_FIELDS: &[&str] = super::values::IDENTITY_AGENT_VERIFY_FIELDS;
const SIGNATURE_FIELDS: &[&str] = super::values::IDENTITY_AGENT_HTTP_SIGNATURE_FIELDS;
const CONTEXT_FIELDS: &[&str] = super::values::IDENTITY_AGENT_VERIFY_CONTEXT_FIELDS;
const CREATE_FIELDS: &[&str] = super::values::IDENTITY_AGENT_MANDATE_CREATE_FIELDS;

fn fail<T>(message: &'static str) -> Result<T> {
    Err(Error::Invalid(message))
}

/// Not missing, not `null`, not `""`.
fn given(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::String(text)) => !text.is_empty(),
        Some(_) => true,
    }
}

/// An object with only the listed keys (`null` members dropped).
fn closed(
    value: Option<&Value>,
    allowed: &[&str],
    not_object: &'static str,
    unknown: &'static str,
) -> Result<Map<String, Value>> {
    let Some(Value::Object(object)) = value else {
        return fail(not_object);
    };
    let mut out = Map::new();
    for (key, entry) in object {
        if !allowed.contains(&key.as_str()) {
            return fail(unknown);
        }
        if !entry.is_null() {
            out.insert(key.clone(), entry.clone());
        }
    }
    Ok(out)
}

/// The allowed characters, `min..=max` of them.
fn charset(value: &str, min: usize, max: usize, extra: &[u8]) -> bool {
    (min..=max).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || extra.contains(&b))
}

fn idempotency_key(value: &str) -> bool {
    charset(value, 8, 128, b"._:-")
}

fn tool_name(value: &str) -> bool {
    charset(value, 1, 128, b"._:/-")
}

fn agent_id(value: &str) -> bool {
    charset(value, 1, 128, b"._:/@-")
}

fn method(value: &str) -> bool {
    (1..=16).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphabetic())
}

fn currency_code(value: &str) -> bool {
    value.len() == 3 && value.bytes().all(|b| b.is_ascii_uppercase())
}

/// 1-256 characters, no leading or trailing whitespace, no line breaks
/// (the identity reference rule).
fn reference(value: &str) -> bool {
    let (Some(first), Some(last)) = (value.chars().next(), value.chars().last()) else {
        return false;
    };
    value.chars().count() <= MAX_REFERENCE
        && !first.is_whitespace()
        && !last.is_whitespace()
        && !value
            .chars()
            .any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
}

/// A UUID (versions 1-8, RFC 4122 variant), any letter case.
fn uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            14 => (b'1'..=b'8').contains(b),
            19 => matches!(b.to_ascii_lowercase(), b'8' | b'9' | b'a' | b'b'),
            _ => b.is_ascii_hexdigit(),
        })
}

/// Optional text: `None` when missing / `null` / `""`; otherwise a string
/// of at most `max` characters accepted by `check`.
fn text(
    value: Option<&Value>,
    max: usize,
    check: fn(&str) -> bool,
    message: &'static str,
) -> Result<Option<String>> {
    if !given(value) {
        return Ok(None);
    }
    match value {
        Some(Value::String(text)) if text.chars().count() <= max && check(text) => {
            Ok(Some(text.clone()))
        }
        _ => fail(message),
    }
}

fn required_text(
    value: Option<&Value>,
    max: usize,
    check: fn(&str) -> bool,
    missing: &'static str,
    message: &'static str,
) -> Result<String> {
    text(value, max, check, message)?.map_or_else(|| fail(missing), Ok)
}

fn any(_: &str) -> bool {
    true
}

fn one_of(value: Option<&Value>, allowed: &[&str], message: &'static str) -> Result<String> {
    match value.and_then(Value::as_str) {
        Some(text) if allowed.contains(&text) => Ok(text.to_owned()),
        _ => fail(message),
    }
}

/// A canonical positive minor-unit amount (`"12500"`), never a number.
fn amount(value: Option<&Value>, message: &'static str) -> Result<String> {
    minor_text(value.unwrap_or(&Value::Null), true, message)
}

/// `sha256:` and 64 lowercase hex characters.
fn arguments_digest(value: &str) -> bool {
    value.strip_prefix("sha256:").is_some_and(|hex| {
        hex.len() == 64
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// An integer in `min..=max` when given (not missing, not `null`).
fn integer(
    value: Option<&Value>,
    min: i64,
    max: i64,
    message: &'static str,
) -> Result<Option<i64>> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(entry) => match entry.as_i64() {
            Some(n) if (min..=max).contains(&n) => Ok(Some(n)),
            _ => fail(message),
        },
    }
}

fn boolean(value: Option<&Value>, message: &'static str) -> Result<Option<bool>> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(flag)) => Ok(Some(*flag)),
        Some(_) => fail(message),
    }
}

/// A list of `1..=max` entries.
fn bounded<'v>(value: &'v Value, max: usize, message: &'static str) -> Result<&'v Vec<Value>> {
    match value.as_array() {
        Some(list) if (1..=max).contains(&list.len()) => Ok(list),
        _ => fail(message),
    }
}

/// 1-50 references (1-256 characters, no leading or trailing whitespace).
fn references(value: &Value, message: &'static str) -> Result<Value> {
    let checked = bounded(value, MAX_LIST, message)?
        .iter()
        .map(|entry| {
            required_text(Some(entry), MAX_REFERENCE, reference, message, message)
                .map(Value::String)
        })
        .collect::<Result<Vec<Value>>>()?;
    Ok(Value::Array(checked))
}

/// Base64url without padding (`A-Z a-z 0-9 _ -`), at least one character.
fn base64url(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// One `Content-Digest` member: `sha-256=:<base64>:` or `sha-512=:<base64>:`
/// (standard base64, up to two `=` of padding).
fn body_digest(value: &str) -> bool {
    let Some(encoded) = value
        .strip_prefix("sha-256=:")
        .or_else(|| value.strip_prefix("sha-512=:"))
        .and_then(|rest| rest.strip_suffix(':'))
    else {
        return false;
    };
    let data = encoded.trim_end_matches('=');
    encoded.len() - data.len() <= 2
        && !data.is_empty()
        && data
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// `agv_` and 32 lowercase hex characters.
fn verification_id_format(value: &str) -> bool {
    value.strip_prefix("agv_").is_some_and(|hex| {
        hex.len() == 32
            && hex
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// `sha-256=:<base64>:` over the bytes: the `Content-Digest` (RFC 9530) of
/// a body, standard base64 with padding.
pub(crate) fn content_digest(body: &[u8]) -> String {
    format!("sha-256=:{}:", STANDARD.encode(Sha256::digest(body)))
}

/// A UUID path value (trimmed); `message` names the field.
fn checked_uuid(value: &str, message: &'static str) -> Result<String> {
    let value = value.trim();
    if uuid(value) {
        Ok(value.to_owned())
    } else {
        fail(message)
    }
}

/// A confirmation key id: the UUID of the registered key (trimmed).
pub(crate) fn key_id(value: &str) -> Result<String> {
    checked_uuid(value, "keyId must be a UUID")
}

/// A verification id: `verificationId` of a verify answer (trimmed).
pub(crate) fn verification_id(value: &str) -> Result<String> {
    let value = value.trim();
    if verification_id_format(value) {
        Ok(value.to_owned())
    } else {
        fail("verificationId has an invalid format (agv_ and 32 lowercase hex characters)")
    }
}

/// A reservation id: the UUID of `mandateReservation.reservationId`
/// (trimmed).
pub(crate) fn reservation_id(value: &str) -> Result<String> {
    checked_uuid(value, "reservationId must be a UUID")
}

/// A mandate id: the UUID the create call returned (trimmed).
pub(crate) fn mandate_id(value: &str) -> Result<String> {
    checked_uuid(value, "mandateId must be a UUID")
}

fn http_signature(value: &Value) -> Result<Value> {
    let proof = closed(
        Some(value),
        SIGNATURE_FIELDS,
        "agentProof.httpSignature must be a JSON object",
        "agentProof.httpSignature does not accept this field (signature, signatureInput, signatureAgent, method, authority, path, query, contentDigest, bodyDigest)",
    )?;
    let mut out = Map::new();
    let headers: [(&str, &'static str); 3] = [
        (
            "signature",
            "agentProof.httpSignature.signature must be a string of at most 8192 characters",
        ),
        (
            "signatureInput",
            "agentProof.httpSignature.signatureInput must be a string of at most 8192 characters",
        ),
        (
            "signatureAgent",
            "agentProof.httpSignature.signatureAgent must be a string of at most 8192 characters",
        ),
    ];
    for (header, message) in headers {
        if let Some(entry) = text(proof.get(header), MAX_SIGNATURE_HEADER, any, message)? {
            out.insert(header.into(), Value::String(entry));
        }
    }
    let verb = required_text(
        proof.get("method"),
        16,
        method,
        "agentProof.httpSignature.method is required",
        "agentProof.httpSignature.method has an invalid format",
    )?;
    out.insert("method".into(), Value::String(verb.to_ascii_uppercase()));
    let authority = required_text(
        proof.get("authority"),
        MAX_AUTHORITY,
        any,
        "agentProof.httpSignature.authority is required",
        "agentProof.httpSignature.authority must be a string of at most 255 characters",
    )?;
    out.insert("authority".into(), Value::String(authority));
    let path = required_text(
        proof.get("path"),
        MAX_PATH,
        any,
        "agentProof.httpSignature.path is required",
        "agentProof.httpSignature.path must be a string of at most 2048 characters",
    )?;
    if !path.starts_with('/') {
        return fail("agentProof.httpSignature.path must start with \"/\"");
    }
    out.insert("path".into(), Value::String(path));
    if let Some(query) = text(
        proof.get("query"),
        MAX_PATH,
        any,
        "agentProof.httpSignature.query must be a string of at most 2048 characters",
    )? {
        let query = query.strip_prefix('?').unwrap_or(&query).to_owned();
        out.insert("query".into(), Value::String(query));
    }
    if let Some(digest) = text(
        proof.get("contentDigest"),
        MAX_SIGNATURE_HEADER,
        any,
        "agentProof.httpSignature.contentDigest must be a string of at most 8192 characters",
    )? {
        out.insert("contentDigest".into(), Value::String(digest));
    }
    if let Some(digest) = text(
        proof.get("bodyDigest"),
        MAX_BODY_DIGEST,
        body_digest,
        "agentProof.httpSignature.bodyDigest has an invalid format (sha-256=:<base64>: or sha-512=:<base64>:, at most 160 characters)",
    )? {
        out.insert("bodyDigest".into(), Value::String(digest));
    }
    Ok(Value::Object(out))
}

/// `confirmation`: `{type: "webauthn", challengeId, credentialId,
/// clientDataJSON, authenticatorData, signature}`; shape and sizes only
/// (Lunixi verifies the assertion).
fn confirmation(value: &Value) -> Result<Value> {
    let assertion = closed(
        Some(value),
        IDENTITY_AGENT_CONFIRMATION_FIELDS,
        "confirmation must be a JSON object",
        "confirmation does not accept this field (type, challengeId, credentialId, clientDataJSON, authenticatorData, signature)",
    )?;
    if assertion.get("type").and_then(Value::as_str) != Some("webauthn") {
        return fail("confirmation.type must be webauthn");
    }
    let mut out = Map::new();
    out.insert("type".into(), Value::String("webauthn".into()));
    let challenge = required_text(
        assertion.get("challengeId"),
        36,
        uuid,
        "confirmation.challengeId is required",
        "confirmation.challengeId must be a UUID",
    )?;
    out.insert("challengeId".into(), Value::String(challenge));
    let members: [(&str, usize, &'static str, &'static str); 4] = [
        (
            "credentialId",
            MAX_CREDENTIAL_ID,
            "confirmation.credentialId is required",
            "confirmation.credentialId must be base64url of at most 1364 characters",
        ),
        (
            "clientDataJSON",
            MAX_CLIENT_DATA_JSON,
            "confirmation.clientDataJSON is required",
            "confirmation.clientDataJSON must be base64url of at most 4096 characters",
        ),
        (
            "authenticatorData",
            MAX_AUTHENTICATOR_DATA,
            "confirmation.authenticatorData is required",
            "confirmation.authenticatorData must be base64url of at most 2048 characters",
        ),
        (
            "signature",
            MAX_ASSERTION_SIGNATURE,
            "confirmation.signature is required",
            "confirmation.signature must be base64url of at most 1024 characters",
        ),
    ];
    for (field, max, missing, message) in members {
        let entry = required_text(assertion.get(field), max, base64url, missing, message)?;
        out.insert(field.into(), Value::String(entry));
    }
    Ok(Value::Object(out))
}

/// `agentProof`: only an HTTP message signature forwarded exactly as it
/// reached your server. None (or an empty object) means "no proof": the
/// answer then carries classification `none`.
fn agent_proof(value: Option<&Value>) -> Result<Value> {
    let Some(value) = value.filter(|value| !value.is_null()) else {
        return Ok(Value::Object(Map::new()));
    };
    let Value::Object(object) = value else {
        return fail("agentProof must be a JSON object");
    };
    if object.get("botTrust").is_some_and(|entry| !entry.is_null()) {
        return fail(
            "agentProof.botTrust: only an HTTP message signature (agentProof.httpSignature) is accepted by agents.verify (the gateway answers 400 identity.agent_verify.proof_type_unsupported)",
        );
    }
    let proof = closed(
        Some(value),
        &["httpSignature", "botTrust"],
        "agentProof must be a JSON object",
        "agentProof does not accept this field (only httpSignature)",
    )?;
    let mut out = Map::new();
    if let Some(signature) = proof.get("httpSignature") {
        out.insert("httpSignature".into(), http_signature(signature)?);
    }
    Ok(Value::Object(out))
}

fn verify_context(value: Option<&Value>) -> Result<Option<Value>> {
    if value.is_none_or(Value::is_null) {
        return Ok(None);
    }
    let context = closed(
        value,
        CONTEXT_FIELDS,
        "context must be a JSON object",
        "context does not accept this field (toolName, productContext, recipientRef)",
    )?;
    let mut out = Map::new();
    if let Some(name) = text(
        context.get("toolName"),
        128,
        tool_name,
        "context.toolName has an invalid format (1-128 of A-Z a-z 0-9 . _ : / -)",
    )? {
        out.insert("toolName".into(), Value::String(name));
    }
    if given(context.get("productContext")) {
        let product = one_of(
            context.get("productContext"),
            IDENTITY_AGENT_PRODUCT_CONTEXTS,
            "context.productContext must be one of IDENTITY_AGENT_PRODUCT_CONTEXTS",
        )?;
        out.insert("productContext".into(), Value::String(product));
    }
    let references: [(&str, &'static str); 4] = [
        (
            "recipientRef",
            "context.recipientRef must be 1-256 characters without leading or trailing whitespace",
        ),
        (
            "accountRef",
            "context.accountRef must be 1-256 characters without leading or trailing whitespace",
        ),
        (
            "instrumentRef",
            "context.instrumentRef must be 1-256 characters without leading or trailing whitespace",
        ),
        (
            "institutionRef",
            "context.institutionRef must be 1-256 characters without leading or trailing whitespace",
        ),
    ];
    for (field, message) in references {
        if let Some(entry) = text(context.get(field), MAX_REFERENCE, reference, message)? {
            out.insert(field.into(), Value::String(entry));
        }
    }
    if let Some(days) = integer(
        context.get("lookbackDays"),
        0,
        MAX_LOOKBACK_DAYS,
        "context.lookbackDays must be an integer from 0 to 3660",
    )? {
        out.insert("lookbackDays".into(), Value::from(days));
    }
    Ok((!out.is_empty()).then_some(Value::Object(out)))
}

/// Body of `POST /api/v1/identity/agents/verify`.
///
/// `surface` and `idempotencyKey` (8-128 of `A-Z a-z 0-9 . _ : -`) are
/// required. `mandateId` needs `amount` unless `action` is given; `amount`
/// and `currency` go together; `reserve` and `consume` are exclusive and
/// `reserveTtlSeconds` (10-900) needs `reserve: true`.
pub(crate) fn verify_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        VERIFY_FIELDS,
        "agents.verify request must be a JSON object",
        "agents.verify request does not accept this field (see IDENTITY_AGENT_VERIFY_FIELDS)",
    )?;
    let mut out = Map::new();
    out.insert("agentProof".into(), agent_proof(body.get("agentProof"))?);
    out.insert(
        "surface".into(),
        Value::String(one_of(
            body.get("surface"),
            IDENTITY_AGENT_SURFACES,
            "surface must be one of api, mcp",
        )?),
    );
    out.insert(
        "idempotencyKey".into(),
        Value::String(required_text(
            body.get("idempotencyKey"),
            128,
            idempotency_key,
            "idempotencyKey is required",
            "idempotencyKey has an invalid format (8-128 of A-Z a-z 0-9 . _ : -)",
        )?),
    );
    let has_mandate = given(body.get("mandateId"));
    if has_mandate {
        let Some(id) = body.get("mandateId").and_then(Value::as_str) else {
            return fail("mandateId must be a UUID");
        };
        out.insert("mandateId".into(), Value::String(mandate_id(id)?));
    }
    let action = text(
        body.get("action"),
        128,
        is_identity_agent_action_code,
        "action has an invalid format (<family>.<type> or custom:<name>)",
    )?;
    let has_amount = given(body.get("amount"));
    if has_mandate && !has_amount && action.is_none() {
        return fail("amount is required with mandateId when no action is given");
    }
    if has_amount != given(body.get("currency")) {
        return fail("amount and currency go together");
    }
    if has_amount {
        out.insert(
            "amount".into(),
            Value::String(amount(
                body.get("amount"),
                "amount must be a canonical string in minor units (\"12500\" = 125.00)",
            )?),
        );
        out.insert(
            "currency".into(),
            Value::String(required_text(
                body.get("currency"),
                3,
                currency_code,
                "currency is required",
                "currency must be a three-letter upper-case ISO 4217 code",
            )?),
        );
    }
    if let Some(subject) = text(
        body.get("subjectRef"),
        MAX_REFERENCE,
        reference,
        "subjectRef must be 1-256 characters without leading or trailing whitespace",
    )? {
        out.insert("subjectRef".into(), Value::String(subject));
    }
    if let Some(context) = verify_context(body.get("context"))? {
        out.insert("context".into(), context);
    }
    let consume = boolean(body.get("consume"), "consume must be a boolean")?;
    let reserve = boolean(body.get("reserve"), "reserve must be a boolean")?;
    if consume == Some(true) && reserve == Some(true) {
        return fail("reserve and consume cannot both be true");
    }
    if let Some(flag) = consume {
        out.insert("consume".into(), Value::Bool(flag));
    }
    if let Some(flag) = reserve {
        out.insert("reserve".into(), Value::Bool(flag));
    }
    if body.contains_key("reserveTtlSeconds") {
        if reserve != Some(true) {
            return fail("reserveTtlSeconds is only accepted with reserve: true");
        }
        if let Some(ttl) = integer(
            body.get("reserveTtlSeconds"),
            10,
            900,
            "reserveTtlSeconds must be an integer from 10 to 900",
        )? {
            out.insert("reserveTtlSeconds".into(), Value::from(ttl));
        }
    }
    if let Some(action) = action {
        out.insert("action".into(), Value::String(action));
    }
    if let Some(digest) = text(
        body.get("argumentsDigest"),
        71,
        arguments_digest,
        "argumentsDigest has an invalid format (sha256: and 64 lowercase hex characters)",
    )? {
        out.insert("argumentsDigest".into(), Value::String(digest));
    }
    Ok(Value::Object(out))
}

/// An RFC 3339 date-time text.
fn instant(value: Option<&Value>, missing: Option<&'static str>) -> Result<Option<String>> {
    let message = "validFrom and validUntil must be ISO 8601 date-times (2027-01-08T00:00:00Z)";
    let parsed = text(
        value,
        MAX_INSTANT,
        |text| crate::timestamp::parse_rfc3339(text).is_some(),
        message,
    )?;
    match (parsed, missing) {
        (None, Some(missing)) => fail(missing),
        (parsed, _) => Ok(parsed),
    }
}

fn scope(value: &Value) -> Result<Value> {
    let scope = closed(
        Some(value),
        &["productContexts", "recipientRefs"],
        "scope must be a JSON object",
        "scope does not accept this field (productContexts, recipientRefs)",
    )?;
    let mut out = Map::new();
    if let Some(contexts) = scope.get("productContexts") {
        let message =
            "scope.productContexts must be a list of IDENTITY_AGENT_PRODUCT_CONTEXTS values";
        let Some(list) = contexts
            .as_array()
            .filter(|list| list.len() <= IDENTITY_AGENT_PRODUCT_CONTEXTS.len())
        else {
            return fail(message);
        };
        let checked = list
            .iter()
            .map(|entry| {
                one_of(Some(entry), IDENTITY_AGENT_PRODUCT_CONTEXTS, message).map(Value::String)
            })
            .collect::<Result<Vec<Value>>>()?;
        out.insert("productContexts".into(), Value::Array(checked));
    }
    if let Some(recipients) = scope.get("recipientRefs") {
        let message = "scope.recipientRefs must be a list of at most 50 references (1-256 characters without leading or trailing whitespace)";
        let Some(list) = recipients
            .as_array()
            .filter(|list| list.len() <= MAX_RECIPIENTS)
        else {
            return fail(message);
        };
        let checked = list
            .iter()
            .map(|entry| {
                required_text(Some(entry), MAX_REFERENCE, reference, message, message)
                    .map(Value::String)
            })
            .collect::<Result<Vec<Value>>>()?;
        out.insert("recipientRefs".into(), Value::Array(checked));
    }
    Ok(Value::Object(out))
}

/// Body of `POST /api/v1/identity/agent-mandates`:
/// `{subject: {type: "account", id}, agent: {issuerId, actorId?},
/// limits: {perTransactionMax, totalMax, currency, maxCount?},
/// scope?: {productContexts?, recipientRefs?}, validFrom?, validUntil}`.
/// `perTransactionMax` cannot exceed `totalMax` (compared exactly).
pub(crate) fn create_mandate_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        CREATE_FIELDS,
        "agentMandates.create request must be a JSON object",
        "agentMandates.create request does not accept this field (see IDENTITY_AGENT_MANDATE_CREATE_FIELDS)",
    )?;

    let out_subject = subject(body.get("subject"))?;

    let agent = closed(
        body.get("agent"),
        &["issuerId", "actorId"],
        "agent must be a JSON object",
        "agent does not accept this field (issuerId, actorId)",
    )?;
    let mut out_agent = Map::new();
    out_agent.insert(
        "issuerId".into(),
        Value::String(required_text(
            agent.get("issuerId"),
            128,
            agent_id,
            "agent.issuerId is required",
            "agent.issuerId has an invalid format (1-128 of A-Z a-z 0-9 . _ : / @ -)",
        )?),
    );
    if let Some(actor) = text(
        agent.get("actorId"),
        128,
        agent_id,
        "agent.actorId has an invalid format (1-128 of A-Z a-z 0-9 . _ : / @ -)",
    )? {
        out_agent.insert("actorId".into(), Value::String(actor));
    }

    let limits = closed(
        body.get("limits"),
        &["perTransactionMax", "totalMax", "currency", "maxCount"],
        "limits must be a JSON object",
        "limits does not accept this field (perTransactionMax, totalMax, currency, maxCount)",
    )?;
    let per_transaction = amount(
        limits.get("perTransactionMax"),
        "limits.perTransactionMax must be a canonical string in minor units (\"50000\" = 500.00)",
    )?;
    let total = amount(
        limits.get("totalMax"),
        "limits.totalMax must be a canonical string in minor units (\"200000\" = 2000.00)",
    )?;
    let exceeds = crate::money::parse_minor(&per_transaction, true, false)?
        > crate::money::parse_minor(&total, true, false)?;
    if exceeds {
        return fail("limits.perTransactionMax cannot exceed limits.totalMax");
    }
    let mut out_limits = Map::new();
    out_limits.insert("perTransactionMax".into(), Value::String(per_transaction));
    out_limits.insert("totalMax".into(), Value::String(total));
    out_limits.insert(
        "currency".into(),
        Value::String(required_text(
            limits.get("currency"),
            3,
            currency_code,
            "limits.currency is required",
            "limits.currency must be a three-letter upper-case ISO 4217 code",
        )?),
    );
    if let Some(count) = limits.get("maxCount") {
        match count.as_i64() {
            Some(n) if (1..=MAX_COUNT).contains(&n) => {
                out_limits.insert("maxCount".into(), Value::from(n));
            }
            _ => return fail("limits.maxCount must be an integer from 1 to 1000000"),
        }
    }

    let mut out = Map::new();
    out.insert("subject".into(), out_subject);
    out.insert("agent".into(), Value::Object(out_agent));
    out.insert("limits".into(), Value::Object(out_limits));
    if let Some(value) = body.get("scope") {
        out.insert("scope".into(), scope(value)?);
    }
    if let Some(from) = instant(body.get("validFrom"), None)? {
        out.insert("validFrom".into(), Value::String(from));
    }
    if let Some(until) = instant(body.get("validUntil"), Some("validUntil is required"))? {
        out.insert("validUntil".into(), Value::String(until));
    }
    if let Some(value) = body.get("actions") {
        out.insert("actions".into(), actions(value)?);
    }
    if let Some(value) = body.get("tools") {
        let message = "tools must be a list of 1 to 50 tool names (1-128 of A-Z a-z 0-9 . _ : / -)";
        let checked = bounded(value, MAX_LIST, message)?
            .iter()
            .map(|entry| {
                required_text(Some(entry), 128, tool_name, message, message).map(Value::String)
            })
            .collect::<Result<Vec<Value>>>()?;
        out.insert("tools".into(), Value::Array(checked));
    }
    if let Some(audience) = text(
        body.get("audience"),
        MAX_AUDIENCE,
        any,
        "audience must be a string of at most 260 characters",
    )? {
        out.insert("audience".into(), Value::String(audience));
    }
    if let Some(value) = body.get("velocity") {
        out.insert("velocity".into(), velocity(value)?);
    }
    if let Some(value) = body.get("confirmationAbove") {
        out.insert(
            "confirmationAbove".into(),
            Value::String(minor_text(
                value,
                false,
                "confirmationAbove must be a non-negative canonical string in minor units (\"0\" allowed)",
            )?),
        );
    }
    if let Some(value) = body.get("confirmation") {
        out.insert("confirmation".into(), confirmation(value)?);
    }
    Ok(Value::Object(out))
}

/// Body of `POST /api/v1/identity/agent-mandates/confirmation-challenges`:
/// the create body the confirmation will be bound to, without
/// `confirmation`.
pub(crate) fn mandate_challenge_body(request: &Value) -> Result<Value> {
    let mut body = create_mandate_body(request)?;
    if let Value::Object(object) = &mut body {
        object.remove("confirmation");
    }
    Ok(body)
}

/// `subject`: `{type: "account", id}` (your customer id, 1-256 characters
/// without leading or trailing whitespace).
fn subject(value: Option<&Value>) -> Result<Value> {
    let subject = closed(
        value,
        &["type", "id"],
        "subject must be a JSON object",
        "subject does not accept this field (type, id)",
    )?;
    if subject.get("type").and_then(Value::as_str) != Some("account") {
        return fail("subject.type must be account");
    }
    let id = required_text(
        subject.get("id"),
        MAX_REFERENCE,
        reference,
        "subject.id is required",
        "subject.id must be 1-256 characters without leading or trailing whitespace",
    )?;
    let mut out = Map::new();
    out.insert("type".into(), Value::String("account".into()));
    out.insert("id".into(), Value::String(id));
    Ok(Value::Object(out))
}

/// `publicKey`: a public JWK with the members of
/// [`IDENTITY_AGENT_CONFIRMATION_KEY_PUBLIC_KEY_FIELDS`] only (a private
/// member such as `d` is refused), string values, matching the algorithm:
/// ES256 `EC` `P-256` with `x` and `y`, RS256 `RSA` with `n` and `e`, EdDSA
/// `OKP` `Ed25519` with `x`.
fn public_key(value: Option<&Value>, algorithm: &str) -> Result<Value> {
    let jwk = closed(
        value,
        IDENTITY_AGENT_CONFIRMATION_KEY_PUBLIC_KEY_FIELDS,
        "publicKey must be a JSON object (a public JWK)",
        "publicKey does not accept this member; send the public key members only (kty, crv, x, y, n, e, alg, use, kid)",
    )?;
    let mut out = Map::new();
    out.insert(
        "kty".into(),
        Value::String(one_of(
            jwk.get("kty"),
            &["EC", "RSA", "OKP"],
            "publicKey.kty must be one of EC, RSA, OKP",
        )?),
    );
    if jwk.contains_key("crv") {
        let curve = one_of(
            jwk.get("crv"),
            &["P-256", "Ed25519"],
            "publicKey.crv must be one of P-256, Ed25519",
        )?;
        out.insert("crv".into(), Value::String(curve));
    }
    let members: [(&str, &'static str); 4] = [
        (
            "x",
            "publicKey.x must be base64url of at most 700 characters",
        ),
        (
            "y",
            "publicKey.y must be base64url of at most 700 characters",
        ),
        (
            "n",
            "publicKey.n must be base64url of at most 700 characters",
        ),
        (
            "e",
            "publicKey.e must be base64url of at most 700 characters",
        ),
    ];
    for (member, message) in members {
        if let Some(entry) = text(jwk.get(member), MAX_JWK_MEMBER, base64url, message)? {
            out.insert(member.into(), Value::String(entry));
        }
    }
    if let Some(alg) = text(
        jwk.get("alg"),
        MAX_JWK_ALG,
        any,
        "publicKey.alg must be a string of at most 16 characters",
    )? {
        out.insert("alg".into(), Value::String(alg));
    }
    if jwk.contains_key("use") {
        let usage = one_of(jwk.get("use"), &["sig"], "publicKey.use must be one of sig")?;
        out.insert("use".into(), Value::String(usage));
    }
    if let Some(kid) = text(
        jwk.get("kid"),
        MAX_JWK_KID,
        any,
        "publicKey.kid must be a string of at most 128 characters",
    )? {
        out.insert("kid".into(), Value::String(kid));
    }
    let (key_type, curve, members, missing): (&str, Option<&str>, &[&str], &'static str) =
        match algorithm {
            "ES256" => (
                "EC",
                Some("P-256"),
                &["x", "y"],
                "publicKey.x and publicKey.y are required for ES256",
            ),
            "RS256" => (
                "RSA",
                None,
                &["n", "e"],
                "publicKey.n and publicKey.e are required for RS256",
            ),
            _ => (
                "OKP",
                Some("Ed25519"),
                &["x"],
                "publicKey.x is required for EdDSA",
            ),
        };
    let curve_fits =
        curve.is_none_or(|curve| out.get("crv").and_then(Value::as_str) == Some(curve));
    if out.get("kty").and_then(Value::as_str) != Some(key_type) || !curve_fits {
        return fail(
            "publicKey does not match algorithm (ES256: EC P-256, RS256: RSA, EdDSA: OKP Ed25519)",
        );
    }
    if members.iter().any(|member| !out.contains_key(*member)) {
        return fail(missing);
    }
    Ok(Value::Object(out))
}

/// Body of `POST /api/v1/identity/agent-confirmation-keys`.
pub(crate) fn confirmation_key_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        IDENTITY_AGENT_CONFIRMATION_KEY_REGISTER_FIELDS,
        "agentConfirmationKeys.register request must be a JSON object",
        "agentConfirmationKeys.register request does not accept this field (subject, credentialId, publicKey, algorithm, rpId)",
    )?;
    let mut out = Map::new();
    out.insert("subject".into(), subject(body.get("subject"))?);
    out.insert(
        "credentialId".into(),
        Value::String(required_text(
            body.get("credentialId"),
            MAX_CREDENTIAL_ID,
            base64url,
            "credentialId is required",
            "credentialId must be base64url of at most 1364 characters",
        )?),
    );
    let algorithm = one_of(
        body.get("algorithm"),
        IDENTITY_AGENT_CONFIRMATION_ALGORITHMS,
        "algorithm must be one of ES256, RS256, EdDSA",
    )?;
    out.insert(
        "publicKey".into(),
        public_key(body.get("publicKey"), &algorithm)?,
    );
    out.insert("algorithm".into(), Value::String(algorithm));
    out.insert(
        "rpId".into(),
        Value::String(required_text(
            body.get("rpId"),
            MAX_RP_ID,
            any,
            "rpId is required",
            "rpId must be a string of at most 253 characters",
        )?),
    );
    Ok(Value::Object(out))
}

/// `limit` (1-100) and `cursor` (at most 512 characters) of a page.
fn page(query: &Map<String, Value>, out: &mut Map<String, Value>) -> Result<()> {
    if let Some(limit) = integer(
        query.get("limit"),
        1,
        MAX_PAGE,
        "limit must be an integer from 1 to 100",
    )? {
        out.insert("limit".into(), Value::from(limit));
    }
    if let Some(cursor) = text(
        query.get("cursor"),
        MAX_CURSOR,
        any,
        "cursor must be a string of at most 512 characters",
    )? {
        out.insert("cursor".into(), Value::String(cursor));
    }
    Ok(())
}

/// Body of `POST /api/v1/identity/agent-confirmation-keys/query`:
/// `{subject, status?, limit?, cursor?}`.
pub(crate) fn confirmation_key_query_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        &["subject", "status", "limit", "cursor"],
        "agentConfirmationKeys.list request must be a JSON object",
        "agentConfirmationKeys.list request does not accept this field (subject, status, limit, cursor)",
    )?;
    let mut out = Map::new();
    out.insert("subject".into(), subject(body.get("subject"))?);
    if given(body.get("status")) {
        let status = one_of(
            body.get("status"),
            IDENTITY_AGENT_CONFIRMATION_KEY_STATUSES,
            "status must be one of active, revoked",
        )?;
        out.insert("status".into(), Value::String(status));
    }
    page(&body, &mut out)?;
    Ok(Value::Object(out))
}

/// Filters of `agent_mandates().list_reservations`: `limit` (1-100),
/// `cursor`, `status`.
pub(crate) fn reservation_list_query(filters: &Value) -> Result<Value> {
    let empty = Value::Object(Map::new());
    let filters = if filters.is_null() { &empty } else { filters };
    let query = closed(
        Some(filters),
        &["limit", "cursor", "status"],
        "agentMandates.listReservations filters must be a JSON object",
        "agentMandates.listReservations filters do not accept this field (limit, cursor, status)",
    )?;
    let mut out = Map::new();
    page(&query, &mut out)?;
    if given(query.get("status")) {
        let status = one_of(
            query.get("status"),
            &IDENTITY_AGENT_RESERVATION_STATUSES[..4],
            "status must be one of reserved, committed, released, expired",
        )?;
        out.insert("status".into(), Value::String(status));
    }
    Ok(Value::Object(out))
}

/// Filters of `agents().list_verifications`: `limit` (1-100), `cursor`,
/// `classification`, `mandateId`, `action`, `recommendation`, `createdFrom`,
/// `createdTo` (RFC 3339 date-times).
pub(crate) fn verification_list_query(filters: &Value) -> Result<Value> {
    let empty = Value::Object(Map::new());
    let filters = if filters.is_null() { &empty } else { filters };
    let query = closed(
        Some(filters),
        &[
            "limit",
            "cursor",
            "classification",
            "mandateId",
            "action",
            "recommendation",
            "createdFrom",
            "createdTo",
        ],
        "agents.listVerifications filters must be a JSON object",
        "agents.listVerifications filters do not accept this field (limit, cursor, classification, mandateId, action, recommendation, createdFrom, createdTo)",
    )?;
    let mut out = Map::new();
    page(&query, &mut out)?;
    if given(query.get("classification")) {
        let classification = one_of(
            query.get("classification"),
            IDENTITY_AGENT_CLASSIFICATIONS,
            "classification must be one of IDENTITY_AGENT_CLASSIFICATIONS",
        )?;
        out.insert("classification".into(), Value::String(classification));
    }
    if let Some(mandate) = text(query.get("mandateId"), 36, uuid, "mandateId must be a UUID")? {
        out.insert("mandateId".into(), Value::String(mandate));
    }
    if let Some(action) = text(
        query.get("action"),
        128,
        is_identity_agent_action_code,
        "action has an invalid format (<family>.<type> or custom:<name>)",
    )? {
        out.insert("action".into(), Value::String(action));
    }
    if given(query.get("recommendation")) {
        let recommendation = one_of(
            query.get("recommendation"),
            IDENTITY_AGENT_RECOMMENDATION_DECISIONS,
            "recommendation must be one of allow, deny, require_confirmation",
        )?;
        out.insert("recommendation".into(), Value::String(recommendation));
    }
    let instants: [(&str, &'static str); 2] = [
        (
            "createdFrom",
            "createdFrom must be an ISO 8601 date-time (2026-12-01T00:00:00Z)",
        ),
        (
            "createdTo",
            "createdTo must be an ISO 8601 date-time (2026-12-08T23:59:59Z)",
        ),
    ];
    let mut bounds = Vec::with_capacity(2);
    for (field, message) in instants {
        if let Some(instant) = text(
            query.get(field),
            MAX_INSTANT,
            |text| crate::timestamp::parse_rfc3339(text).is_some(),
            message,
        )? {
            bounds.push(crate::timestamp::parse_rfc3339(&instant));
            out.insert(field.into(), Value::String(instant));
        } else {
            bounds.push(None);
        }
    }
    if let [Some(from), Some(to)] = bounds[..]
        && from > to
    {
        return fail("createdFrom cannot be after createdTo");
    }
    Ok(Value::Object(out))
}

/// `actions[]`: 1-50, each code once; amount limits as positive canonical
/// strings (`perTransactionMax` at most `totalMax`); a data scope or
/// allow-list is not empty. Whether attributes or a limit form fit a
/// catalog action is checked by the server.
fn actions(value: &Value) -> Result<Value> {
    let list = bounded(value, MAX_LIST, "actions must be a list of 1 to 50 actions")?;
    let mut seen: Vec<String> = Vec::with_capacity(list.len());
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let action = closed(
            Some(entry),
            &["code", "attributes", "limits", "requiresConfirmation"],
            "actions[] must be JSON objects",
            "actions[] does not accept this field (code, attributes, limits, requiresConfirmation)",
        )?;
        let code = required_text(
            action.get("code"),
            128,
            is_identity_agent_action_code,
            "actions[].code is required",
            "actions[].code has an invalid format (<family>.<type> or custom:<name>)",
        )?;
        if seen.contains(&code) {
            return fail("actions[].code is listed twice");
        }
        seen.push(code.clone());
        let mut rule = Map::new();
        rule.insert("code".into(), Value::String(code.clone()));
        if let Some(attributes) = action.get("attributes") {
            rule.insert("attributes".into(), action_attributes(attributes)?);
        }
        if let Some(limits) = action.get("limits") {
            rule.insert("limits".into(), action_limits(limits)?);
        }
        if let Some(flag) = boolean(
            action.get("requiresConfirmation"),
            "actions[].requiresConfirmation must be a boolean",
        )? {
            rule.insert("requiresConfirmation".into(), Value::Bool(flag));
        }
        out.push(Value::Object(rule));
    }
    Ok(Value::Array(out))
}

fn action_attributes(value: &Value) -> Result<Value> {
    let attributes = closed(
        Some(value),
        &["nature", "limitForms", "risk", "reversible"],
        "actions[].attributes must be a JSON object",
        "actions[].attributes does not accept this field (nature, limitForms, risk, reversible)",
    )?;
    let mut out = Map::new();
    if given(attributes.get("nature")) {
        let nature = one_of(
            attributes.get("nature"),
            IDENTITY_AGENT_ACTION_NATURES,
            "actions[].attributes.nature must be one of IDENTITY_AGENT_ACTION_NATURES",
        )?;
        out.insert("nature".into(), Value::String(nature));
    }
    if let Some(forms) = attributes.get("limitForms") {
        let message = "actions[].attributes.limitForms must be a list of 1 to 4 IDENTITY_AGENT_ACTION_LIMIT_FORMS values";
        let checked = bounded(forms, IDENTITY_AGENT_ACTION_LIMIT_FORMS.len(), message)?
            .iter()
            .map(|entry| {
                one_of(Some(entry), IDENTITY_AGENT_ACTION_LIMIT_FORMS, message).map(Value::String)
            })
            .collect::<Result<Vec<Value>>>()?;
        out.insert("limitForms".into(), Value::Array(checked));
    }
    if given(attributes.get("risk")) {
        let risk = one_of(
            attributes.get("risk"),
            IDENTITY_AGENT_ACTION_RISKS,
            "actions[].attributes.risk must be one of low, medium, high",
        )?;
        out.insert("risk".into(), Value::String(risk));
    }
    if let Some(flag) = boolean(
        attributes.get("reversible"),
        "actions[].attributes.reversible must be a boolean",
    )? {
        out.insert("reversible".into(), Value::Bool(flag));
    }
    Ok(Value::Object(out))
}

fn action_limits(value: &Value) -> Result<Value> {
    let limits = closed(
        Some(value),
        &[
            "perTransactionMax",
            "totalMax",
            "maxCount",
            "dataScope",
            "allowList",
        ],
        "actions[].limits must be a JSON object",
        "actions[].limits does not accept this field (perTransactionMax, totalMax, maxCount, dataScope, allowList)",
    )?;
    let mut out = Map::new();
    let per_transaction = limits
        .get("perTransactionMax")
        .map(|entry| {
            minor_text(
                entry,
                true,
                "actions[].limits.perTransactionMax must be a canonical string in minor units",
            )
        })
        .transpose()?;
    let total = limits
        .get("totalMax")
        .map(|entry| {
            minor_text(
                entry,
                true,
                "actions[].limits.totalMax must be a canonical string in minor units",
            )
        })
        .transpose()?;
    let exceeds = match (&per_transaction, &total) {
        (Some(per_transaction), Some(total)) => {
            crate::money::parse_minor(per_transaction, true, false)?
                > crate::money::parse_minor(total, true, false)?
        }
        _ => false,
    };
    if exceeds {
        return fail("actions[].limits.perTransactionMax cannot exceed actions[].limits.totalMax");
    }
    if let Some(amount) = per_transaction {
        out.insert("perTransactionMax".into(), Value::String(amount));
    }
    if let Some(amount) = total {
        out.insert("totalMax".into(), Value::String(amount));
    }
    if let Some(count) = integer(
        limits.get("maxCount"),
        1,
        MAX_COUNT,
        "actions[].limits.maxCount must be an integer from 1 to 1000000",
    )? {
        out.insert("maxCount".into(), Value::from(count));
    }
    if let Some(scope) = limits.get("dataScope") {
        let scope = closed(
            Some(scope),
            &["accountRefs", "lookbackDays"],
            "actions[].limits.dataScope must be a JSON object",
            "actions[].limits.dataScope does not accept this field (accountRefs, lookbackDays)",
        )?;
        let mut checked = Map::new();
        if let Some(accounts) = scope.get("accountRefs") {
            checked.insert(
                "accountRefs".into(),
                references(
                    accounts,
                    "actions[].limits.dataScope.accountRefs must be a list of 1 to 50 references (1-256 characters without leading or trailing whitespace)",
                )?,
            );
        }
        if let Some(days) = integer(
            scope.get("lookbackDays"),
            1,
            MAX_LOOKBACK_DAYS,
            "actions[].limits.dataScope.lookbackDays must be an integer from 1 to 3660",
        )? {
            checked.insert("lookbackDays".into(), Value::from(days));
        }
        if checked.is_empty() {
            return fail("actions[].limits.dataScope needs accountRefs or lookbackDays");
        }
        out.insert("dataScope".into(), Value::Object(checked));
    }
    if let Some(list) = limits.get("allowList") {
        let list = closed(
            Some(list),
            &["recipientRefs", "instrumentRefs", "institutionRefs"],
            "actions[].limits.allowList must be a JSON object",
            "actions[].limits.allowList does not accept this field (recipientRefs, instrumentRefs, institutionRefs)",
        )?;
        let fields: [(&str, &'static str); 3] = [
            (
                "recipientRefs",
                "actions[].limits.allowList.recipientRefs must be a list of 1 to 50 references (1-256 characters without leading or trailing whitespace)",
            ),
            (
                "instrumentRefs",
                "actions[].limits.allowList.instrumentRefs must be a list of 1 to 50 references (1-256 characters without leading or trailing whitespace)",
            ),
            (
                "institutionRefs",
                "actions[].limits.allowList.institutionRefs must be a list of 1 to 50 references (1-256 characters without leading or trailing whitespace)",
            ),
        ];
        let mut checked = Map::new();
        for (field, message) in fields {
            if let Some(entries) = list.get(field) {
                checked.insert(field.into(), references(entries, message)?);
            }
        }
        if checked.is_empty() {
            return fail(
                "actions[].limits.allowList needs recipientRefs, instrumentRefs or institutionRefs",
            );
        }
        out.insert("allowList".into(), Value::Object(checked));
    }
    Ok(Value::Object(out))
}

/// `velocity[]`: 1-5 rules, one per window (60-2678400 seconds), each with
/// `maxAmount` and / or `maxCount`.
fn velocity(value: &Value) -> Result<Value> {
    let list = bounded(
        value,
        MAX_VELOCITY,
        "velocity must be a list of 1 to 5 rules",
    )?;
    let mut windows: Vec<i64> = Vec::with_capacity(list.len());
    let mut out = Vec::with_capacity(list.len());
    for entry in list {
        let rule = closed(
            Some(entry),
            &["windowSeconds", "maxAmount", "maxCount"],
            "velocity[] must be JSON objects",
            "velocity[] does not accept this field (windowSeconds, maxAmount, maxCount)",
        )?;
        let message = "velocity[].windowSeconds must be an integer from 60 to 2678400";
        let Some(window) = integer(rule.get("windowSeconds"), 60, 2_678_400, message)? else {
            return fail(message);
        };
        if windows.contains(&window) {
            return fail("velocity[].windowSeconds is listed twice");
        }
        windows.push(window);
        let mut checked = Map::new();
        checked.insert("windowSeconds".into(), Value::from(window));
        if let Some(amount) = rule.get("maxAmount") {
            checked.insert(
                "maxAmount".into(),
                Value::String(minor_text(
                    amount,
                    true,
                    "velocity[].maxAmount must be a canonical string in minor units",
                )?),
            );
        }
        if let Some(count) = integer(
            rule.get("maxCount"),
            1,
            MAX_COUNT,
            "velocity[].maxCount must be an integer from 1 to 1000000",
        )? {
            checked.insert("maxCount".into(), Value::from(count));
        }
        if checked.len() == 1 {
            return fail("velocity[] needs maxAmount or maxCount");
        }
        out.push(Value::Object(checked));
    }
    Ok(Value::Array(out))
}

/// Body of `POST /api/v1/identity/agents/reservations/{reservationId}/commit`:
/// `{amount?, argumentsDigest?, idempotencyKey}`; the amount and digest as
/// the hold was made.
pub(crate) fn commit_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        super::values::IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS,
        "agents.commitReservation request must be a JSON object",
        "agents.commitReservation request does not accept this field (amount, argumentsDigest, idempotencyKey, confirmation)",
    )?;
    let mut out = Map::new();
    if given(body.get("amount")) {
        out.insert(
            "amount".into(),
            Value::String(amount(
                body.get("amount"),
                "amount must be a canonical string in minor units (\"12500\" = 125.00)",
            )?),
        );
    }
    if let Some(digest) = text(
        body.get("argumentsDigest"),
        71,
        arguments_digest,
        "argumentsDigest has an invalid format (sha256: and 64 lowercase hex characters)",
    )? {
        out.insert("argumentsDigest".into(), Value::String(digest));
    }
    out.insert(
        "idempotencyKey".into(),
        Value::String(key(body.get("idempotencyKey"))?),
    );
    if let Some(value) = body.get("confirmation") {
        out.insert("confirmation".into(), confirmation(value)?);
    }
    Ok(Value::Object(out))
}

/// Body of `POST /api/v1/identity/agents/reservations/{reservationId}/confirm`:
/// `{confirmation, idempotencyKey}`, both required.
pub(crate) fn confirm_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        super::values::IDENTITY_AGENT_RESERVATION_CONFIRM_FIELDS,
        "agents.confirmReservation request must be a JSON object",
        "agents.confirmReservation request does not accept this field (confirmation, idempotencyKey)",
    )?;
    let Some(assertion) = body.get("confirmation") else {
        return fail("confirmation is required");
    };
    let mut out = Map::new();
    out.insert("confirmation".into(), confirmation(assertion)?);
    out.insert(
        "idempotencyKey".into(),
        Value::String(key(body.get("idempotencyKey"))?),
    );
    Ok(Value::Object(out))
}

/// Body of `POST /api/v1/identity/agents/reservations/{reservationId}/release`:
/// `{idempotencyKey}`.
pub(crate) fn release_body(request: &Value) -> Result<Value> {
    let body = closed(
        Some(request),
        super::values::IDENTITY_AGENT_RESERVATION_RELEASE_FIELDS,
        "agents.releaseReservation request must be a JSON object",
        "agents.releaseReservation request does not accept this field (idempotencyKey)",
    )?;
    let mut out = Map::new();
    out.insert(
        "idempotencyKey".into(),
        Value::String(key(body.get("idempotencyKey"))?),
    );
    Ok(Value::Object(out))
}

fn key(value: Option<&Value>) -> Result<String> {
    required_text(
        value,
        128,
        idempotency_key,
        "idempotencyKey is required",
        "idempotencyKey has an invalid format (8-128 of A-Z a-z 0-9 . _ : -)",
    )
}

/// Filters of `agent_mandates().list`: `limit` (1-100), `cursor`, `status`.
pub(crate) fn mandate_list_query(filters: &Value) -> Result<Value> {
    let empty = Value::Object(Map::new());
    let filters = if filters.is_null() { &empty } else { filters };
    let query = closed(
        Some(filters),
        &["limit", "cursor", "status"],
        "agentMandates.list filters must be a JSON object",
        "agentMandates.list filters do not accept this field (limit, cursor, status)",
    )?;
    let mut out = Map::new();
    if let Some(limit) = query.get("limit") {
        match limit.as_i64() {
            Some(n) if (1..=MAX_PAGE).contains(&n) => {
                out.insert("limit".into(), Value::from(n));
            }
            _ => return fail("limit must be an integer from 1 to 100"),
        }
    }
    if let Some(cursor) = text(
        query.get("cursor"),
        MAX_CURSOR,
        any,
        "cursor must be a string of at most 512 characters",
    )? {
        out.insert("cursor".into(), Value::String(cursor));
    }
    if given(query.get("status")) {
        let status = one_of(
            query.get("status"),
            IDENTITY_AGENT_MANDATE_STATUSES,
            "status must be one of active, revoked, exhausted, expired",
        )?;
        out.insert("status".into(), Value::String(status));
    }
    Ok(Value::Object(out))
}

/// Body of `agent_mandates().revoke`: `{reason?}` (at most 256 characters).
pub(crate) fn revoke_body(reason: Option<&str>) -> Result<Value> {
    let mut out = Map::new();
    if let Some(reason) = reason.filter(|reason| !reason.is_empty()) {
        if reason.chars().count() > MAX_REASON {
            return fail("reason is longer than 256 characters");
        }
        out.insert("reason".into(), Value::String(reason.to_owned()));
    }
    Ok(Value::Object(out))
}

/// A mandate or reservation that is not found is answered with HTTP 404
/// (`code` `identity.agent_mandate.not_found` /
/// `identity.agent_mandate.reservation_not_found`), which the transport
/// raises. An envelope with `success: false` that still arrives with a 2xx
/// status is raised the same way: [`Error::Api`] with the envelope's
/// `meta.statusCode` and code instead of returning an empty value.
pub(crate) fn reject_failure(response: &Response) -> Result<()> {
    let Some(envelope) = response.envelope.as_ref() else {
        return Ok(());
    };
    if envelope.get("success") != Some(&Value::Bool(false)) {
        return Ok(());
    }
    let status = envelope
        .get("meta")
        .and_then(|meta| meta.get("statusCode"))
        .and_then(Value::as_u64)
        .and_then(|code| u16::try_from(code).ok())
        .unwrap_or(0);
    Err(Error::Api {
        status,
        code: crate::client::error_code(response).unwrap_or_else(|| "HTTP_ERROR".to_owned()),
        request_id: response.request_id.clone(),
    })
}
