//! Named lists — `/api/v1/fraud/named-lists`.
//!
//! A named list is referenced in a rule value as `@list:<slug>` and resolved
//! at decision time, so a change reaches decisions within seconds without
//! republishing the flow. Same lists as the Node SDK
//! `fraud/named-list-values.js`.
use crate::{Error, Result};
use serde_json::{Map, Value};

/// Value kinds a list can hold. Fixed when the list is created.
pub const NAMED_LIST_VALUE_KINDS: &[&str] = &[
    "country",
    "currency",
    "mcc",
    "bin",
    "ip",
    "asn",
    "customer_id",
    "terminal_id",
    "text",
    "email",
    "phone",
    "tc_number",
    "card_fingerprint",
];
/// Kinds stored only as a keyed digest plus a mask; returned masked.
pub const NAMED_LIST_PERSONAL_DATA_KINDS: &[&str] =
    &["email", "phone", "tc_number", "card_fingerprint"];
/// Per-row `verdict` of `add_items`.
pub const NAMED_LIST_ITEM_VERDICTS: &[&str] =
    &["new", "duplicate_in_request", "already_listed", "invalid"];
/// `reason` of an `invalid` row.
pub const NAMED_LIST_ITEM_REASONS: &[&str] =
    &["invalid_value", "note_too_long", "invalid_expires_at"];
/// `scope` of a list: the platform's ready-made lists or your own.
pub const NAMED_LIST_SCOPES: &[&str] = &["platform", "merchant"];
/// `status` of a list.
pub const NAMED_LIST_STATUSES: &[&str] = &["ACTIVE", "ARCHIVED"];
/// Fields accepted when creating a list.
pub const NAMED_LIST_CREATE_FIELDS: &[&str] = &["slug", "label", "valueKind", "description"];
/// Fields accepted when changing a list.
pub const NAMED_LIST_UPDATE_FIELDS: &[&str] = &["label", "description"];
/// Fields of one value in `add_items`.
pub const NAMED_LIST_ITEM_FIELDS: &[&str] = &["value", "note", "expiresAt"];
/// Keys of a `remove_items` body.
pub const NAMED_LIST_REMOVE_FIELDS: &[&str] = &["values", "itemIds"];
/// Prefix of a list reference in a rule value (`@list:<slug>`).
pub const NAMED_LIST_REFERENCE_PREFIX: &str = "@list:";
/// Lists per merchant.
pub const NAMED_LIST_MAX_LISTS: usize = 200;
/// Values per list.
pub const NAMED_LIST_MAX_ITEMS: usize = 100_000;
/// Values (or values and item ids together) per call.
pub const NAMED_LIST_MAX_ITEMS_PER_CALL: usize = 5_000;
/// Longest `label`.
pub const NAMED_LIST_MAX_LABEL: usize = 120;
/// Longest `description`.
pub const NAMED_LIST_MAX_DESCRIPTION: usize = 500;
/// Longest item `note`.
pub const NAMED_LIST_MAX_NOTE: usize = 200;
/// Longest item `value`.
pub const NAMED_LIST_MAX_VALUE: usize = 256;
/// Largest `limit` of `list_items`.
pub const NAMED_LIST_MAX_PAGE_SIZE: u32 = 500;

pub(crate) const PATH: &str = "/api/v1/fraud/named-lists";

/// Validates the `X-Actor-Id` value (the person making the change) and
/// returns it trimmed.
pub(crate) fn actor_id(value: &str) -> Result<&str> {
    let value = value.trim();
    if !crate::client::valid_actor_id(value) {
        return Err(Error::Invalid(
            "actor id (X-Actor-Id) is required: the person in your organization making the change, 1-64 characters of letters, digits and . _ @ + -",
        ));
    }
    Ok(value)
}

pub(crate) fn is_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    bytes.len() == 36
        && bytes.iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// `/api/v1/fraud/named-lists/{id}`; the id must be the list's UUID.
pub(crate) fn list_path(list_id: &str) -> Result<String> {
    if !is_uuid(list_id) {
        return Err(Error::Invalid("list id must be the list's UUID"));
    }
    Ok(format!("{PATH}/{list_id}"))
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

fn text(value: Option<&Value>, max: usize, error: &'static str) -> Result<()> {
    match value {
        None => Ok(()),
        Some(Value::String(s)) if s.chars().count() <= max => Ok(()),
        Some(_) => Err(Error::Invalid(error)),
    }
}

fn valid_slug(slug: &str) -> bool {
    let bytes = slug.as_bytes();
    (2..=64).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
}

/// Checks a `create` body. The slug and value kind cannot be changed later.
pub(crate) fn validate_create(list: &Value) -> Result<()> {
    let object = list
        .as_object()
        .ok_or(Error::Invalid("named list object"))?;
    reject_unknown(object, NAMED_LIST_CREATE_FIELDS, "unknown named list field")?;
    if !object
        .get("slug")
        .and_then(Value::as_str)
        .is_some_and(valid_slug)
    {
        return Err(Error::Invalid(
            "slug: a lowercase letter, then 1-63 lowercase letters, digits or underscores",
        ));
    }
    if object
        .get("label")
        .and_then(Value::as_str)
        .is_none_or(|label| label.trim().is_empty())
    {
        return Err(Error::Invalid("label is required"));
    }
    text(
        object.get("label"),
        NAMED_LIST_MAX_LABEL,
        "label: at most 120 characters",
    )?;
    if !object
        .get("valueKind")
        .and_then(Value::as_str)
        .is_some_and(|kind| NAMED_LIST_VALUE_KINDS.contains(&kind))
    {
        return Err(Error::Invalid("valueKind: one of NAMED_LIST_VALUE_KINDS"));
    }
    text(
        object.get("description"),
        NAMED_LIST_MAX_DESCRIPTION,
        "description: at most 500 characters",
    )
}

/// Checks an `update` body: label and/or description.
pub(crate) fn validate_update(changes: &Value) -> Result<()> {
    let object = changes
        .as_object()
        .filter(|c| !c.is_empty())
        .ok_or(Error::Invalid("pass label and/or description to change"))?;
    reject_unknown(
        object,
        NAMED_LIST_UPDATE_FIELDS,
        "unknown named list update field",
    )?;
    text(
        object.get("label"),
        NAMED_LIST_MAX_LABEL,
        "label: at most 120 characters",
    )?;
    text(
        object.get("description"),
        NAMED_LIST_MAX_DESCRIPTION,
        "description: at most 500 characters",
    )
}

fn call_size(count: usize, error: &'static str) -> Result<()> {
    if count == 0 || count > NAMED_LIST_MAX_ITEMS_PER_CALL {
        return Err(Error::Invalid(error));
    }
    Ok(())
}

/// Checks the values of `add_items`. The value format of each kind is checked
/// by the gateway and reported per row (`verdict: "invalid"`), not here.
pub(crate) fn validate_items(items: &[Value]) -> Result<()> {
    call_size(items.len(), "items: 1 to 5,000 per call")?;
    for item in items {
        let object = item.as_object().ok_or(Error::Invalid("item object"))?;
        reject_unknown(
            object,
            NAMED_LIST_ITEM_FIELDS,
            "unknown named list item field",
        )?;
        if object
            .get("value")
            .and_then(Value::as_str)
            .is_none_or(|v| v.is_empty() || v.chars().count() > NAMED_LIST_MAX_VALUE)
        {
            return Err(Error::Invalid(
                "item value: a non-empty string of at most 256 characters",
            ));
        }
        text(
            object.get("note"),
            NAMED_LIST_MAX_NOTE,
            "item note: at most 200 characters",
        )?;
        if let Some(expires_at) = object.get("expiresAt") {
            let valid = expires_at
                .as_str()
                .and_then(crate::timestamp::parse_rfc3339)
                .is_some();
            if !valid {
                return Err(Error::Invalid("item expiresAt: an ISO 8601 date-time"));
            }
        }
    }
    Ok(())
}

/// Builds the `remove_items` body from values and/or item ids.
pub(crate) fn remove_body(values: &[&str], item_ids: &[&str]) -> Result<Value> {
    call_size(
        values.len() + item_ids.len(),
        "values and item ids: 1 to 5,000 together per call",
    )?;
    if values.iter().chain(item_ids).any(|entry| entry.is_empty()) {
        return Err(Error::Invalid("values and item ids must not be empty"));
    }
    if item_ids.iter().any(|id| !is_uuid(id)) {
        return Err(Error::Invalid("item ids must be item UUIDs"));
    }
    let mut body = Map::new();
    if !values.is_empty() {
        body.insert("values".into(), Value::from(values.to_vec()));
    }
    if !item_ids.is_empty() {
        body.insert("itemIds".into(), Value::from(item_ids.to_vec()));
    }
    Ok(Value::Object(body))
}

/// Query of `list_items`. `search` matches an exact value.
#[derive(Debug, Clone, Default)]
pub struct NamedListItemsQuery {
    /// 1–500, default 50.
    pub limit: Option<u32>,
    pub offset: Option<u32>,
    pub search: Option<String>,
}

pub(crate) fn items_query(query: &NamedListItemsQuery) -> Result<Vec<(String, String)>> {
    let mut pairs = vec![];
    if let Some(limit) = query.limit {
        if limit == 0 || limit > NAMED_LIST_MAX_PAGE_SIZE {
            return Err(Error::Invalid("limit: 1 to 500"));
        }
        pairs.push(("limit".to_string(), limit.to_string()));
    }
    if let Some(offset) = query.offset {
        pairs.push(("offset".to_string(), offset.to_string()));
    }
    if let Some(search) = query.search.as_deref().filter(|s| !s.is_empty()) {
        if search.chars().count() > NAMED_LIST_MAX_VALUE {
            return Err(Error::Invalid("search: at most 256 characters"));
        }
        pairs.push(("search".to_string(), search.to_string()));
    }
    Ok(pairs)
}
