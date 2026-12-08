//! The tool arguments digest of
//! [`IdentityAgents::arguments_digest`](super::IdentityAgents::arguments_digest):
//! `"sha256:"` and the lowercase hex SHA-256 of the UTF-8 bytes of the
//! canonical JSON of the value.
//!
//! Canonical JSON is RFC 8785 restricted to integers, written by hand over
//! [`serde_json::Value`] (not `serde_json`'s own output): object members
//! sorted by key in UTF-16 code-unit order (`str` ordering is by UTF-8
//! bytes, which differs for supplementary characters against
//! U+E000-U+FFFF), no whitespace, strings escaped only for `"`, `\` and
//! control characters below U+0020 (`\b \t \n \f \r` short forms, other
//! controls as lowercase `\u00xx`; everything else raw), `true` / `false` /
//! `null`, and whole numbers whose magnitude is at most 2^53 - 1 as plain
//! decimal, decided by value, not by type (`1.0` is `1`, `1e3` is `1000`,
//! `-0.0` is `0`; a fractional part is refused, nothing is rounded). Anything else is [`Error::Invalid`] naming no value.

use crate::{Error, Result};
use serde_json::{Number, Value};
use sha2::{Digest, Sha256};
use std::fmt::Write as _;

const UNSUPPORTED: &str = "argumentsDigest accepts objects, arrays, strings, booleans, null and integers from -9007199254740991 to 9007199254740991; pass amounts and decimals as strings";

/// Largest integer every JSON implementation reads exactly (2^53 - 1).
const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub(crate) fn digest(value: &Value) -> Result<String> {
    let canonical = canonical(value)?;
    let mut out = String::with_capacity(71);
    out.push_str("sha256:");
    for byte in Sha256::digest(canonical.as_bytes()) {
        let _ = write!(out, "{byte:02x}");
    }
    Ok(out)
}

/// The canonical JSON text of the value.
pub(crate) fn canonical(value: &Value) -> Result<String> {
    let mut out = String::new();
    write_value(value, &mut out)?;
    Ok(out)
}

fn write_value(value: &Value, out: &mut String) -> Result<()> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::String(text) => write_string(text, out),
        Value::Number(number) => out.push_str(&integer(number)?),
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_value(item, out)?;
            }
            out.push(']');
        }
        Value::Object(members) => {
            let mut keys: Vec<&String> = members.keys().collect();
            keys.sort_by(|left, right| left.encode_utf16().cmp(right.encode_utf16()));
            out.push('{');
            for (index, key) in keys.into_iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                write_string(key, out);
                out.push(':');
                write_value(&members[key.as_str()], out)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// An integer within the safe range. `serde_json` keeps `i64`, `u64` and
/// `f64` apart; an integral `f64` (`12.0`) is written without a fraction.
fn integer(number: &Number) -> Result<String> {
    let range = -MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER;
    if let Some(value) = number.as_i64() {
        return if range.contains(&value) {
            Ok(value.to_string())
        } else {
            Err(Error::Invalid(UNSUPPORTED))
        };
    }
    if number.is_u64() {
        // Every u64 that is not an i64 is beyond 2^63 - 1.
        return Err(Error::Invalid(UNSUPPORTED));
    }
    number
        .as_f64()
        .and_then(integral)
        .map(|value| value.to_string())
        .ok_or(Error::Invalid(UNSUPPORTED))
}

/// A finite `f64` without a fraction, within the safe range (exact in `f64`).
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn integral(real: f64) -> Option<i64> {
    (real.is_finite() && real.fract() == 0.0 && real.abs() <= MAX_SAFE_INTEGER as f64)
        .then_some(real as i64)
}

/// RFC 8785 string: only `"`, `\` and controls below U+0020 are escaped;
/// the rest is raw UTF-8.
fn write_string(text: &str, out: &mut String) {
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}
