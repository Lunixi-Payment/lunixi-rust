//! Request checks of the agent routes (`agents().verify`,
//! `agent_mandates().*`).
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
    IDENTITY_AGENT_MANDATE_STATUSES, IDENTITY_AGENT_PRODUCT_CONTEXTS, IDENTITY_AGENT_SURFACES,
};
use crate::{Error, Response, Result, route_table::minor_text};
use serde_json::{Map, Value};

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

const VERIFY_FIELDS: &[&str] = super::values::IDENTITY_AGENT_VERIFY_FIELDS;
const SIGNATURE_FIELDS: &[&str] = &[
    "signature",
    "signatureInput",
    "signatureAgent",
    "method",
    "authority",
    "path",
    "query",
];
const CONTEXT_FIELDS: &[&str] = &["toolName", "productContext", "recipientRef"];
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

/// A mandate id: the UUID the create call returned (trimmed).
pub(crate) fn mandate_id(value: &str) -> Result<String> {
    let value = value.trim();
    if uuid(value) {
        Ok(value.to_owned())
    } else {
        fail("mandateId must be a UUID")
    }
}

fn http_signature(value: &Value) -> Result<Value> {
    let proof = closed(
        Some(value),
        SIGNATURE_FIELDS,
        "agentProof.httpSignature must be a JSON object",
        "agentProof.httpSignature does not accept this field (signature, signatureInput, signatureAgent, method, authority, path, query)",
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
    if let Some(recipient) = text(
        context.get("recipientRef"),
        MAX_REFERENCE,
        reference,
        "context.recipientRef must be 1-256 characters without leading or trailing whitespace",
    )? {
        out.insert("recipientRef".into(), Value::String(recipient));
    }
    Ok((!out.is_empty()).then_some(Value::Object(out)))
}

/// Body of `POST /api/v1/identity/agents/verify`.
///
/// `surface` and `idempotencyKey` (8-128 of `A-Z a-z 0-9 . _ : -`) are
/// required. `mandateId` needs `amount`; `amount` and `currency` go
/// together.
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
    let has_amount = given(body.get("amount"));
    if has_mandate && !has_amount {
        return fail("amount is required with mandateId");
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
    match body.get("consume") {
        None => {}
        Some(Value::Bool(flag)) => {
            out.insert("consume".into(), Value::Bool(*flag));
        }
        Some(_) => return fail("consume must be a boolean"),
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

    let subject = closed(
        body.get("subject"),
        &["type", "id"],
        "subject must be a JSON object",
        "subject does not accept this field (type, id)",
    )?;
    if subject.get("type").and_then(Value::as_str) != Some("account") {
        return fail("subject.type must be account");
    }
    let subject_id = required_text(
        subject.get("id"),
        MAX_REFERENCE,
        reference,
        "subject.id is required",
        "subject.id must be 1-256 characters without leading or trailing whitespace",
    )?;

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
    let mut out_subject = Map::new();
    out_subject.insert("type".into(), Value::String("account".into()));
    out_subject.insert("id".into(), Value::String(subject_id));
    out.insert("subject".into(), Value::Object(out_subject));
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
    Ok(Value::Object(out))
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

/// The agent routes can answer HTTP 200 with `success: false` (a mandate
/// that is not found: `code` `identity.agent_mandate.not_found`,
/// `meta.statusCode` 404). That is raised as [`Error::Api`] with the
/// envelope's status and code instead of returning an empty value.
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
