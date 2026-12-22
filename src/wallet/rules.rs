//! Field rules of the wallet customer session and portal routes, checked
//! before anything is sent. A failure is `Error::Invalid(<field name>)`: the
//! field is named, its value never (passwords and codes included).

use super::values::{
    WALLET_CUSTOMER_CONTACT_EMAIL_MAX, WALLET_CUSTOMER_CONTACT_FIELDS, wallet_account_type,
    wallet_customer_session_revoke_reason,
};
use crate::{Error, Result, route_table::Route};
use serde_json::{Map, Value};

/// The characters a [`WalletFieldRule::Chars`] / [`WalletFieldRule::List`]
/// value may contain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WalletCharClass {
    /// `0-9`.
    Digits,
    /// `A-Za-z`.
    Letters,
    /// `A-Za-z0-9_`.
    LettersDigitsUnderscore,
    /// `A-Z0-9_`.
    UpperDigitsUnderscore,
    /// `A-Z_`.
    UpperUnderscore,
    /// `+0-9 ()-` (a phone number as typed).
    Phone,
    /// `A-Za-z0-9_-` (request keys).
    KeyChars,
}
impl WalletCharClass {
    fn accepts(self, c: char) -> bool {
        match self {
            Self::Digits => c.is_ascii_digit(),
            Self::Letters => c.is_ascii_alphabetic(),
            Self::LettersDigitsUnderscore => c.is_ascii_alphanumeric() || c == '_',
            Self::UpperDigitsUnderscore => c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_',
            Self::UpperUnderscore => c.is_ascii_uppercase() || c == '_',
            Self::Phone => c.is_ascii_digit() || "+ ()-".contains(c),
            Self::KeyChars => c.is_ascii_alphanumeric() || c == '_' || c == '-',
        }
    }
    fn matches(self, text: &str, min: usize, max: usize) -> bool {
        let count = text.chars().count();
        (min..=max).contains(&count) && text.chars().all(|c| self.accepts(c))
    }
}

/// One field rule (the gateway DTO's check). Lengths of text are UTF-16 code
/// units, as the gateway counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WalletFieldRule {
    /// A UUID (`8-4-4-4-12` hex digits, any case).
    Uuid,
    /// A string of `min`–`max` UTF-16 code units; `trim`: the gateway trims
    /// it, so the SDK checks and sends it trimmed.
    Text { trim: bool, min: usize, max: usize },
    /// `min`–`max` characters, each in `class`.
    Chars {
        class: WalletCharClass,
        min: usize,
        max: usize,
    },
    /// `^[A-Za-z0-9][A-Za-z0-9._:-]{7,127}$`.
    ClientInstanceId,
    /// Trimmed; `^[\p{L}\p{N}][^<>{}"\r\n\u0000-\u001f\u007f]{1,63}$`.
    ClientLabel,
    /// `^[a-z]{2,3}(-[A-Za-z]{2,4})?$`.
    Locale,
    /// `^\d{4}-\d{2}-\d{2}(T[\d:.]+(Z|[+-]\d{2}:\d{2})?)?$`.
    IsoDate,
    /// Starts with `prefix`, at most `max` UTF-16 code units.
    Prefix { prefix: &'static str, max: usize },
    /// An e-mail address (`^[^\s@]+@[^\s@]+\.[^\s@]+$`), at most `max` UTF-16 code units.
    Email { max: usize },
    /// One of the listed strings.
    OneOf(&'static [&'static str]),
    /// An integer (a number or a digit string), sent as a number.
    Integer { min: u64, max: Option<u64> },
    /// 1–`max` values (an array of strings or a comma-separated string), each
    /// `min_len`–`max_len` characters of `class`; sent comma-separated.
    List {
        max: usize,
        class: WalletCharClass,
        min_len: usize,
        max_len: usize,
    },
}

const fn text(max: usize) -> WalletFieldRule {
    WalletFieldRule::Text {
        trim: false,
        min: 0,
        max,
    }
}
const fn chars(class: WalletCharClass, min: usize, max: usize) -> WalletFieldRule {
    WalletFieldRule::Chars { class, min, max }
}
const UUID: WalletFieldRule = WalletFieldRule::Uuid;
const CURRENCY: WalletFieldRule = chars(WalletCharClass::Letters, 3, 8);

/// Per-field checks of the customer session routes (the gateway DTO rules).
pub const WALLET_CUSTOMER_SESSION_RULES: &[(&str, WalletFieldRule)] = &[
    ("programId", UUID),
    (
        "externalCustomerId",
        WalletFieldRule::Text {
            trim: true,
            min: 1,
            max: 128,
        },
    ),
    ("clientInstanceId", WalletFieldRule::ClientInstanceId),
    ("clientLabel", WalletFieldRule::ClientLabel),
    ("locale", WalletFieldRule::Locale),
    (
        "password",
        WalletFieldRule::Text {
            trim: false,
            min: 1,
            max: 256,
        },
    ),
    ("challengeId", UUID),
    ("code", chars(WalletCharClass::Digits, 4, 10)),
    (
        "newPassword",
        WalletFieldRule::Text {
            trim: false,
            min: 8,
            max: 256,
        },
    ),
    (
        "refreshToken",
        WalletFieldRule::Prefix {
            prefix: "at_custr_",
            max: 200,
        },
    ),
    (
        "reason",
        WalletFieldRule::OneOf(wallet_customer_session_revoke_reason::ALL),
    ),
];

const TRANSFER_RULES: &[(&str, WalletFieldRule)] = &[
    ("easyAddressResolutionId", UUID),
    ("sourceWalletAccountId", UUID),
    (
        "destinationWalletNo",
        chars(WalletCharClass::Digits, 10, 10),
    ),
    ("destinationPhone", chars(WalletCharClass::Phone, 8, 20)),
    ("currency", CURRENCY),
    ("paymentPurpose", text(64)),
    ("scheduleVersionId", text(64)),
    ("feeQuoteToken", text(2048)),
    ("locale", text(8)),
];

/// The field rules of one wallet route (merchant or portal) by name; empty
/// when the route has none.
pub fn wallet_route_rules(name: &str) -> &'static [(&'static str, WalletFieldRule)] {
    match name {
        "startCustomerSession"
        | "resendCustomerSession"
        | "completeCustomerSession"
        | "refreshCustomerSession"
        | "revokeCustomerSession" => WALLET_CUSTOMER_SESSION_RULES,
        "portal.getLimits" => {
            const {
                &[
                    (
                        "operationType",
                        chars(WalletCharClass::LettersDigitsUnderscore, 1, 32),
                    ),
                    ("currency", CURRENCY),
                ]
            }
        }
        "portal.listOperations" => {
            const {
                &[
                    (
                        "operationType",
                        chars(WalletCharClass::UpperDigitsUnderscore, 3, 64),
                    ),
                    ("createdFrom", WalletFieldRule::IsoDate),
                    ("createdTo", WalletFieldRule::IsoDate),
                    ("search", text(140)),
                    (
                        "statuses",
                        WalletFieldRule::List {
                            max: 12,
                            class: WalletCharClass::UpperUnderscore,
                            min_len: 3,
                            max_len: 24,
                        },
                    ),
                    ("walletAccountId", UUID),
                    ("status", chars(WalletCharClass::UpperUnderscore, 3, 24)),
                    (
                        "limit",
                        WalletFieldRule::Integer {
                            min: 1,
                            max: Some(100),
                        },
                    ),
                    ("cursor", text(512)),
                ]
            }
        }
        "portal.startCardTopup" => {
            const {
                &[
                    ("creditWalletAccountId", UUID),
                    ("currency", CURRENCY),
                    ("fundingCardId", UUID),
                    ("returnUrl", text(2048)),
                ]
            }
        }
        "portal.quoteW2W" | "portal.initiateW2W" => TRANSFER_RULES,
        "portal.completeW2W" => {
            const {
                &[
                    ("integrityHash", text(128)),
                    ("nonce", text(64)),
                    ("otpCode", text(16)),
                    ("trustedActionToken", text(2048)),
                ]
            }
        }
        "portal.startOperationStepUp" => {
            const {
                &[
                    (
                        "password",
                        WalletFieldRule::Text {
                            trim: false,
                            min: 1,
                            max: 256,
                        },
                    ),
                    ("locale", text(8)),
                ]
            }
        }
        "portal.verifyOperationStepUp" => {
            const {
                &[
                    ("challengeId", UUID),
                    ("code", chars(WalletCharClass::Digits, 6, 10)),
                ]
            }
        }
        "portal.payQr" => {
            const {
                &[
                    ("payload", text(2048)),
                    ("sourceWalletAccountId", UUID),
                    ("locale", text(8)),
                ]
            }
        }
        "portal.completeQrPay" => {
            const {
                &[
                    ("operationId", UUID),
                    ("integrityHash", text(256)),
                    ("nonce", text(128)),
                    ("otpCode", text(16)),
                    ("trustedActionToken", text(2048)),
                ]
            }
        }
        "portal.mintPaymentCode" => const { &[("currency", CURRENCY)] },
        "portal.getLoyaltyBalance" => {
            const {
                &[
                    ("loyaltyProgramId", UUID),
                    (
                        "lotLimit",
                        WalletFieldRule::Integer {
                            min: 1,
                            max: Some(500),
                        },
                    ),
                ]
            }
        }
        "portal.getLoyaltyHistory" => {
            const {
                &[
                    ("loyaltyProgramId", UUID),
                    (
                        "limit",
                        WalletFieldRule::Integer {
                            min: 1,
                            max: Some(200),
                        },
                    ),
                ]
            }
        }
        "portal.redeemLoyaltyPoints" => {
            const {
                &[
                    ("loyaltyProgramId", UUID),
                    ("walletAccountId", UUID),
                    ("points", chars(WalletCharClass::Digits, 1, 19)),
                    (
                        "idempotencyKey",
                        WalletFieldRule::Text {
                            trim: false,
                            min: 8,
                            max: 128,
                        },
                    ),
                ]
            }
        }
        "portal.getCashback" => {
            const { &[("limit", WalletFieldRule::Integer { min: 1, max: None })] }
        }
        "portal.startPhoneVerification" => const { &[("locale", WalletFieldRule::Locale)] },
        "portal.completePhoneVerification" => {
            const {
                &[
                    ("challengeId", UUID),
                    ("code", chars(WalletCharClass::Digits, 4, 10)),
                ]
            }
        }
        "portal.startEmailChange" => {
            const {
                &[
                    ("newEmail", WalletFieldRule::Email { max: 160 }),
                    (
                        "password",
                        WalletFieldRule::Text {
                            trim: false,
                            min: 1,
                            max: 256,
                        },
                    ),
                    ("locale", text(8)),
                ]
            }
        }
        "portal.resendEmailChange" => const { &[("locale", text(8))] },
        "portal.verifyCurrentEmailChange" | "portal.completeEmailChange" => {
            const {
                &[
                    ("code", chars(WalletCharClass::Digits, 6, 10)),
                    ("locale", text(8)),
                ]
            }
        }
        _ => &[],
    }
}

/// Checks the present fields of `fields` against `rules` and replaces each
/// value with the one to send (trimmed text, integers as numbers, lists
/// comma-separated).
pub(crate) fn apply_rules(
    rules: &[(&'static str, WalletFieldRule)],
    fields: &mut Map<String, Value>,
) -> Result<()> {
    for (field, rule) in rules {
        if let Some(value) = fields.get(*field) {
            let checked = check_rule(field, *rule, value)?;
            fields.insert((*field).to_owned(), checked);
        }
    }
    Ok(())
}

fn check_rule(field: &'static str, rule: WalletFieldRule, value: &Value) -> Result<Value> {
    let invalid = Error::Invalid(field);
    match rule {
        WalletFieldRule::Integer { min, max } => {
            let number = match value {
                Value::Number(number) => number.as_u64(),
                Value::String(text)
                    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    text.parse::<u64>().ok()
                }
                _ => None,
            };
            number
                .filter(|n| *n >= min && max.is_none_or(|max| *n <= max))
                .map(Value::from)
                .ok_or(invalid)
        }
        WalletFieldRule::List {
            max,
            class,
            min_len,
            max_len,
        } => {
            let items: Vec<&str> = match value {
                Value::String(text) => text.split(',').collect(),
                Value::Array(list) => list
                    .iter()
                    .map(|item| item.as_str().ok_or(Error::Invalid(field)))
                    .collect::<Result<_>>()?,
                _ => return Err(invalid),
            };
            if items.is_empty()
                || items.len() > max
                || !items
                    .iter()
                    .all(|item| class.matches(item, min_len, max_len))
            {
                return Err(invalid);
            }
            Ok(Value::String(items.join(",")))
        }
        _ => {
            let raw = value.as_str().ok_or(Error::Invalid(field))?;
            let trims = matches!(
                rule,
                WalletFieldRule::Text { trim: true, .. } | WalletFieldRule::ClientLabel
            );
            let text = if trims { raw.trim() } else { raw };
            if valid_text(rule, text) {
                Ok(Value::String(text.to_owned()))
            } else {
                Err(invalid)
            }
        }
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn valid_text(rule: WalletFieldRule, text: &str) -> bool {
    match rule {
        WalletFieldRule::Uuid => valid_uuid(text),
        WalletFieldRule::Text { min, max, .. } => (min..=max).contains(&utf16_len(text)),
        WalletFieldRule::Chars { class, min, max } => class.matches(text, min, max),
        WalletFieldRule::ClientInstanceId => {
            let mut chars = text.chars();
            chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
                && (8..=128).contains(&text.chars().count())
                && chars.all(|c| c.is_ascii_alphanumeric() || "._:-".contains(c))
        }
        WalletFieldRule::ClientLabel => valid_client_label(text),
        WalletFieldRule::Locale => valid_locale(text),
        WalletFieldRule::IsoDate => valid_iso_date(text),
        WalletFieldRule::Prefix { prefix, max } => {
            text.starts_with(prefix) && utf16_len(text) <= max
        }
        WalletFieldRule::OneOf(values) => values.contains(&text),
        WalletFieldRule::Email { max } => utf16_len(text) <= max && valid_email(text),
        WalletFieldRule::Integer { .. } | WalletFieldRule::List { .. } => false,
    }
}

/// `true` when the text satisfies a text rule (keys checked against a pattern).
pub(crate) fn rule_matches(rule: WalletFieldRule, text: &str) -> bool {
    valid_text(rule, text)
}

pub(crate) fn valid_uuid(text: &str) -> bool {
    let groups: Vec<&str> = text.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(group, len)| group.len() == len && group.bytes().all(|b| b.is_ascii_hexdigit()))
}

fn valid_client_label(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let rest: Vec<char> = chars.collect();
    (first.is_alphabetic() || first.is_numeric())
        && (1..=63).contains(&rest.len())
        && rest
            .iter()
            .all(|c| !"<>{}\"".contains(*c) && !c.is_ascii_control())
}

fn valid_locale(text: &str) -> bool {
    let (language, region) = match text.split_once('-') {
        Some((language, region)) => (language, Some(region)),
        None => (text, None),
    };
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && region.is_none_or(|region| {
            (2..=4).contains(&region.len()) && region.bytes().all(|b| b.is_ascii_alphabetic())
        })
}

fn valid_iso_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 10 {
        return false;
    }
    let date_ok = bytes[..10].iter().enumerate().all(|(i, b)| match i {
        4 | 7 => *b == b'-',
        _ => b.is_ascii_digit(),
    });
    if !date_ok {
        return false;
    }
    let rest = &bytes[10..];
    if rest.is_empty() {
        return true;
    }
    if rest[0] != b'T' {
        return false;
    }
    let time = &rest[1..];
    let run = time
        .iter()
        .take_while(|b| b.is_ascii_digit() || **b == b':' || **b == b'.')
        .count();
    if run == 0 {
        return false;
    }
    match &time[run..] {
        [] | [b'Z'] => true,
        [sign, h1, h2, b':', m1, m2] => {
            (*sign == b'+' || *sign == b'-') && [h1, h2, m1, m2].iter().all(|b| b.is_ascii_digit())
        }
        _ => false,
    }
}

/// The query of a route from a JSON object (`Value::Null` for none): unknown
/// filters refused, `null` and `""` left out, `required_query` present, the
/// rules applied; strings, numbers and booleans are sent as text, in the
/// route's order.
pub(crate) fn checked_query(
    route: &Route,
    rules: &[(&'static str, WalletFieldRule)],
    filters: &Value,
) -> Result<Vec<(String, String)>> {
    let mut given = Map::new();
    if !filters.is_null() {
        let object = filters
            .as_object()
            .ok_or(Error::Invalid("filters must be a JSON object"))?;
        for (key, value) in object {
            if value.is_null() || value.as_str() == Some("") {
                continue;
            }
            if !route.query.contains(&key.as_str()) {
                return Err(Error::Invalid(
                    "filter not accepted by this route (the gateway rejects unknown query fields)",
                ));
            }
            given.insert(key.clone(), value.clone());
        }
    }
    if let Some(missing) = route
        .required_query
        .iter()
        .find(|key| !given.contains_key(**key))
    {
        return Err(Error::Invalid(missing));
    }
    apply_rules(rules, &mut given)?;
    let mut pairs = vec![];
    for key in route.query {
        let Some(value) = given.get(*key) else {
            continue;
        };
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(flag) => flag.to_string(),
            _ => {
                return Err(Error::Invalid(
                    "filter must be a string, a number or a boolean",
                ));
            }
        };
        pairs.push(((*key).to_owned(), text));
    }
    Ok(pairs)
}

/// `phone` of create end user is required for PERSONAL. A BUSINESS end user
/// may be opened without it; then `externalCustomerId` is required (the wallet
/// cannot be found by phone).
pub(crate) fn end_user_phone(fields: &Map<String, Value>) -> Result<()> {
    let has_text = |name: &str| {
        fields
            .get(name)
            .and_then(Value::as_str)
            .is_some_and(|text| !text.trim().is_empty())
    };
    if has_text("phone") {
        return Ok(());
    }
    if fields.get("accountType").and_then(Value::as_str) != Some(wallet_account_type::BUSINESS) {
        return Err(Error::Invalid("phone (required for accountType PERSONAL)"));
    }
    if !has_text("externalCustomerId") {
        return Err(Error::Invalid(
            "externalCustomerId (required for a BUSINESS end user without phone)",
        ));
    }
    Ok(())
}

/// `customerContact: {email}` of create end user: the address the customer
/// session code goes to, pinned for good. Requires `externalCustomerId` and
/// `accountType: PERSONAL`. Returns the contact to send (the e-mail trimmed).
pub(crate) fn customer_contact(fields: &Map<String, Value>, contact: &Value) -> Result<Value> {
    let object = contact
        .as_object()
        .ok_or(Error::Invalid("customerContact (a JSON object)"))?;
    if object.iter().any(|(key, value)| {
        !value.is_null() && !WALLET_CUSTOMER_CONTACT_FIELDS.contains(&key.as_str())
    }) {
        return Err(Error::Invalid("customerContact field (only email)"));
    }
    let email = object
        .get("email")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if email.is_empty()
        || utf16_len(email) > WALLET_CUSTOMER_CONTACT_EMAIL_MAX
        || !valid_email(email)
    {
        return Err(Error::Invalid(
            "customerContact.email (an e-mail address of at most 160 characters)",
        ));
    }
    if fields
        .get("externalCustomerId")
        .and_then(Value::as_str)
        .is_none_or(|id| id.trim().is_empty())
    {
        return Err(Error::Invalid(
            "externalCustomerId (required with customerContact)",
        ));
    }
    if fields.get("accountType").and_then(Value::as_str) != Some(wallet_account_type::PERSONAL) {
        return Err(Error::Invalid(
            "customerContact (only with accountType PERSONAL)",
        ));
    }
    let mut out = Map::new();
    out.insert("email".to_owned(), Value::String(email.to_owned()));
    Ok(Value::Object(out))
}

/// `^[^\s@]+@[^\s@]+\.[^\s@]+$`.
fn valid_email(email: &str) -> bool {
    if email.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && !domain.contains('@')
        && domain
            .char_indices()
            .any(|(i, c)| c == '.' && i > 0 && i + 1 < domain.len())
}

/// `X-Lunixi-End-User-Ip`: the end user's IP as you saw it (IPv4 or IPv6),
/// trimmed; a signal only.
pub(crate) fn end_user_ip(value: &str) -> Result<String> {
    let text = value.trim();
    text.parse::<std::net::IpAddr>()
        .map(|_| text.to_owned())
        .map_err(|_| Error::Invalid("end-user IP (IPv4 or IPv6)"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_rules_follow_the_gateway_patterns() {
        assert!(valid_text(
            WalletFieldRule::ClientInstanceId,
            "wp-7f3c9a1e2b4d"
        ));
        assert!(!valid_text(WalletFieldRule::ClientInstanceId, "short"));
        assert!(!valid_text(
            WalletFieldRule::ClientInstanceId,
            ".wp-7f3c9a1e"
        ));
        assert!(valid_client_label("Mağaza: example.com"));
        assert!(!valid_client_label("-shop"));
        assert!(!valid_client_label("a"));
        assert!(!valid_client_label("Shop \"x\""));
        assert!(!valid_client_label("Shop\nexample"));
        assert!(valid_locale("tr") && valid_locale("en-GB") && !valid_locale("Turkish"));
        assert!(valid_iso_date("2026-12-03") && valid_iso_date("2026-12-03T10:00:00+03:00"));
        assert!(valid_iso_date("2026-12-03T10:00:00.5Z") && !valid_iso_date("2026-12-3"));
        assert!(valid_uuid("10000000-0000-4000-8000-000000000001") && !valid_uuid("abc"));
        assert!(valid_email("ayse@example.com") && !valid_email("not-an-email"));
    }
}
