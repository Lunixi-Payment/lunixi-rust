//! The derived challenge of a reservation confirmation, checked on your side
//! (the Node SDK's `confirmation-challenge.js`):
//!
//! - `contextDigest` = lowercase hex of SHA-256 over the UTF-8 canonical
//!   JSON of `context` (the canonical JSON of the arguments digest; the
//!   context holds only strings, null and the integer `v`);
//! - `challenge` = base64url (no padding) of SHA-256(serverNonce bytes (32)
//!   ‖ contextDigest bytes (32)).

use crate::{Error, Result};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

/// `typ` of a confirmation context.
pub(crate) const CONTEXT_TYPE: &str = "agent_confirmation_context";
/// `v` of a confirmation context this SDK verifies.
pub(crate) const CONTEXT_VERSION: u64 = 1;
const NONCE_BYTES: usize = 32;

pub(crate) fn context_digest(context: &Value) -> Result<String> {
    if !context.is_object() {
        return Err(Error::Invalid(
            "confirmationContextDigest takes the context object of the challenge answer",
        ));
    }
    digest_of(context)
}

pub(crate) fn derive(server_nonce: &str, context_digest: &str) -> Result<String> {
    let Some(nonce) = nonce(server_nonce) else {
        return Err(Error::Invalid(
            "serverNonce must be the base64url of 32 bytes",
        ));
    };
    if !lower_hex_64(context_digest) {
        return Err(Error::Invalid(
            "contextDigest must be 64 lowercase hex characters",
        ));
    }
    Ok(challenge_of(&nonce, context_digest))
}

pub(crate) fn verify(answer: &Value) -> bool {
    let Some(answer) = answer.as_object() else {
        return false;
    };
    let Some(nonce) = answer
        .get("serverNonce")
        .and_then(Value::as_str)
        .and_then(nonce)
    else {
        return false;
    };
    let Some(context) = answer.get("context").filter(|context| verifiable(context)) else {
        return false;
    };
    let Some(challenge) = answer
        .get("challenge")
        .and_then(Value::as_str)
        .filter(|challenge| base64url_43(challenge))
    else {
        return false;
    };
    let given = match answer.get("contextDigest") {
        None => None,
        Some(Value::String(digest)) if lower_hex_64(digest) => Some(digest.as_str()),
        Some(_) => return false,
    };
    let Ok(digest) = digest_of(context) else {
        return false;
    };
    let digest_matches = given.is_none_or(|given| same(&digest, given));
    let challenge_matches = same(&challenge_of(&nonce, &digest), challenge);
    digest_matches & challenge_matches
}

/// `typ` and `v` known, every other member a string or null.
fn verifiable(context: &Value) -> bool {
    let Some(members) = context.as_object() else {
        return false;
    };
    let version = members.get("v").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f == 1.0).map(|_| 1))
    });
    members.get("typ").and_then(Value::as_str) == Some(CONTEXT_TYPE)
        && version == Some(CONTEXT_VERSION)
        && members
            .iter()
            .all(|(key, value)| key == "v" || value.is_null() || value.is_string())
}

fn digest_of(context: &Value) -> Result<String> {
    let canonical = super::arguments_digest::canonical(context)?;
    let mut hex = String::with_capacity(64);
    for byte in Sha256::digest(canonical.as_bytes()) {
        let _ = write!(hex, "{byte:02x}");
    }
    Ok(hex)
}

fn challenge_of(nonce: &[u8], context_digest: &str) -> String {
    let mut joined = nonce.to_vec();
    for index in (0..context_digest.len()).step_by(2) {
        joined.push(u8::from_str_radix(&context_digest[index..index + 2], 16).unwrap_or_default());
    }
    URL_SAFE_NO_PAD.encode(Sha256::digest(&joined))
}

fn base64url_43(value: &str) -> bool {
    value.len() == 43
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn lower_hex_64(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Strict unpadded base64url of exactly 32 bytes.
fn nonce(value: &str) -> Option<Vec<u8>> {
    if !base64url_43(value) {
        return None;
    }
    let decoded = URL_SAFE_NO_PAD.decode(value).ok()?;
    (decoded.len() == NONCE_BYTES && URL_SAFE_NO_PAD.encode(&decoded) == value).then_some(decoded)
}

/// Equality that does not stop at the first difference: both sides are
/// hashed to the same length first, and the lengths are compared too.
fn same(left: &str, right: &str) -> bool {
    let a = Sha256::digest(left.as_bytes());
    let b = Sha256::digest(right.as_bytes());
    let mut difference = u8::from(left.len() != right.len());
    for (x, y) in a.iter().zip(b.iter()) {
        difference |= x ^ y;
    }
    difference == 0
}
