//! History import — `/api/v1/fraud/history-imports`.
//!
//! A job imports up to 13 months of past events, outcome labels, block /
//! trusted list entries and declared customer profiles, in batches. Imported
//! rows are not billed and raise no alerts; counters are built once the job is
//! sealed. Same lists as the Node SDK `fraud/history-import-values.js`.
use crate::{Error, Result};
use serde_json::{Map, Value};
use std::fmt;

/// Kinds of rows a job can import (`kinds` of `create`, `kind` of `upload`).
pub const HISTORY_IMPORT_KINDS: &[&str] =
    &["events", "labels", "list_entries", "customer_profiles"];
/// `status` of a job.
pub const HISTORY_IMPORT_STATUSES: &[&str] = &[
    "OPEN",
    "SEALED",
    "REBUILDING",
    "DONE",
    "FAILED",
    "CANCELLED",
    "ROLLED_BACK",
];
/// `label` of an outcome label row.
pub const HISTORY_IMPORT_LABEL_OUTCOMES: &[&str] = &["fraud", "legit", "loss_non_fraud"];
/// `listType` of a list entry row.
pub const HISTORY_IMPORT_LIST_TYPES: &[&str] = &["block", "trusted"];
/// Fields accepted when opening a job.
pub const HISTORY_IMPORT_CREATE_FIELDS: &[&str] = &["rangeFrom", "cutoverAt", "kinds", "label"];
/// Fields of an outcome label row.
pub const HISTORY_IMPORT_LABEL_FIELDS: &[&str] =
    &["eventId", "paymentId", "label", "labeledAt", "reasonCode"];
/// Fields of a list entry row.
pub const HISTORY_IMPORT_LIST_ENTRY_FIELDS: &[&str] = &[
    "ref",
    "listType",
    "dataType",
    "value",
    "description",
    "expiresAt",
];
/// Fields of a declared customer profile row.
pub const HISTORY_IMPORT_CUSTOMER_PROFILE_FIELDS: &[&str] = &[
    "ref",
    "customerId",
    "declaredMonthlyIncome",
    "expectedMonthlyVolume",
    "declaredAt",
];
/// ISO 8601 with an explicit offset (`Z` or `±hh:mm`), case-insensitive; a
/// timestamp without one is rejected. Checked without a regex engine.
pub const HISTORY_IMPORT_TIMESTAMP_PATTERN: &str =
    r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d{1,9})?)?(?:Z|[+-]\d{2}:?\d{2})$";
/// Events per batch.
pub const HISTORY_IMPORT_MAX_EVENTS_PER_BATCH: usize = 500;
/// Outcome labels per batch.
pub const HISTORY_IMPORT_MAX_LABELS_PER_BATCH: usize = 1_000;
/// List entries per batch.
pub const HISTORY_IMPORT_MAX_LIST_ENTRIES_PER_BATCH: usize = 1_000;
/// Customer profiles per batch.
pub const HISTORY_IMPORT_MAX_CUSTOMER_PROFILES_PER_BATCH: usize = 1_000;
/// Longest import range: `rangeFrom` at most this many months before
/// `cutoverAt` (checked by the gateway).
pub const HISTORY_IMPORT_MAX_DEPTH_MONTHS: u32 = 13;
/// Longest job `label`.
pub const HISTORY_IMPORT_MAX_LABEL: usize = 120;
/// Largest `batchSeq`.
pub const HISTORY_IMPORT_MAX_BATCH_SEQ: u32 = 2_147_483_647;
/// Largest `limit` of `list`.
pub const HISTORY_IMPORT_MAX_PAGE_SIZE: u32 = 100;
/// Largest `limit` of `list_rejections`.
pub const HISTORY_IMPORT_MAX_REJECTIONS_PAGE_SIZE: u32 = 500;

pub(crate) const PATH: &str = "/api/v1/fraud/history-imports";

/// Per kind: batch endpoint path segment, body key, batch size and the row
/// fields checked before sending (events follow the live event contract and
/// are only checked to be objects).
struct BatchKind {
    path: &'static str,
    key: &'static str,
    max: usize,
    fields: Option<&'static [&'static str]>,
}

fn batch_kind(kind: &str) -> Result<BatchKind> {
    let spec = match kind {
        "events" => BatchKind {
            path: "events",
            key: "events",
            max: HISTORY_IMPORT_MAX_EVENTS_PER_BATCH,
            fields: None,
        },
        "labels" => BatchKind {
            path: "labels",
            key: "labels",
            max: HISTORY_IMPORT_MAX_LABELS_PER_BATCH,
            fields: Some(HISTORY_IMPORT_LABEL_FIELDS),
        },
        "list_entries" => BatchKind {
            path: "list-entries",
            key: "entries",
            max: HISTORY_IMPORT_MAX_LIST_ENTRIES_PER_BATCH,
            fields: Some(HISTORY_IMPORT_LIST_ENTRY_FIELDS),
        },
        "customer_profiles" => BatchKind {
            path: "customer-profiles",
            key: "profiles",
            max: HISTORY_IMPORT_MAX_CUSTOMER_PROFILES_PER_BATCH,
            fields: Some(HISTORY_IMPORT_CUSTOMER_PROFILE_FIELDS),
        },
        _ => {
            return Err(Error::Invalid(
                "kind: one of events, labels, list_entries, customer_profiles",
            ));
        }
    };
    Ok(spec)
}

/// The largest batch of a kind (`upload` splits rows into batches of it).
pub(crate) fn batch_size(kind: &str) -> Result<usize> {
    Ok(batch_kind(kind)?.max)
}

/// `/api/v1/fraud/history-imports/{id}`; the id must be the job's UUID.
pub(crate) fn job_path(job_id: &str) -> Result<String> {
    if !crate::named_list::is_uuid(job_id) {
        return Err(Error::Invalid(
            "job id must be the history import job's UUID",
        ));
    }
    Ok(format!("{PATH}/{job_id}"))
}

/// Batch endpoint of a kind: `/api/v1/fraud/history-imports/{id}/{events|labels|list-entries|customer-profiles}`.
pub(crate) fn batch_path(job_id: &str, kind: &str) -> Result<String> {
    let spec = batch_kind(kind)?;
    Ok(format!("{}/{}", job_path(job_id)?, spec.path))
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

fn digits(bytes: &[u8]) -> bool {
    bytes.iter().all(u8::is_ascii_digit)
}

/// Matches [`HISTORY_IMPORT_TIMESTAMP_PATTERN`].
pub(crate) fn valid_timestamp(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() < 17
        || !digits(&bytes[0..4])
        || bytes[4] != b'-'
        || !digits(&bytes[5..7])
        || bytes[7] != b'-'
        || !digits(&bytes[8..10])
        || !matches!(bytes[10], b'T' | b't')
        || !digits(&bytes[11..13])
        || bytes[13] != b':'
        || !digits(&bytes[14..16])
    {
        return false;
    }
    let mut rest = &bytes[16..];
    if let [b':', s1, s2, tail @ ..] = rest
        && s1.is_ascii_digit()
        && s2.is_ascii_digit()
    {
        rest = tail;
        if let [b'.', fraction @ ..] = rest {
            let count = fraction.iter().take_while(|b| b.is_ascii_digit()).count();
            if !(1..=9).contains(&count) {
                return false;
            }
            rest = &fraction[count..];
        }
    }
    match rest {
        [b'Z' | b'z'] => true,
        [b'+' | b'-', h1, h2, minutes @ ..] if h1.is_ascii_digit() && h2.is_ascii_digit() => {
            matches!(minutes, [m1, m2] | [b':', m1, m2] if m1.is_ascii_digit() && m2.is_ascii_digit())
        }
        _ => false,
    }
}

fn timestamp(value: Option<&Value>, error: &'static str) -> Result<()> {
    if value.and_then(Value::as_str).is_some_and(valid_timestamp) {
        Ok(())
    } else {
        Err(Error::Invalid(error))
    }
}

/// Checks a `create` body: `rangeFrom` (required), `cutoverAt`, `kinds`,
/// `label`.
pub(crate) fn validate_create(job: &Value) -> Result<()> {
    let object = job
        .as_object()
        .ok_or(Error::Invalid("history import job object"))?;
    reject_unknown(
        object,
        HISTORY_IMPORT_CREATE_FIELDS,
        "unknown history import job field",
    )?;
    timestamp(
        object.get("rangeFrom"),
        "rangeFrom: an ISO 8601 timestamp with an explicit offset (Z or ±hh:mm)",
    )?;
    if object.contains_key("cutoverAt") {
        timestamp(
            object.get("cutoverAt"),
            "cutoverAt: an ISO 8601 timestamp with an explicit offset (Z or ±hh:mm)",
        )?;
    }
    if let Some(kinds) = object.get("kinds") {
        let valid = kinds.as_array().is_some_and(|kinds| {
            !kinds.is_empty()
                && kinds.len() <= HISTORY_IMPORT_KINDS.len()
                && kinds.iter().all(|kind| {
                    kind.as_str()
                        .is_some_and(|kind| HISTORY_IMPORT_KINDS.contains(&kind))
                })
        });
        if !valid {
            return Err(Error::Invalid(
                "kinds: a non-empty array of events, labels, list_entries, customer_profiles",
            ));
        }
    }
    if let Some(label) = object.get("label") {
        let valid = label
            .as_str()
            .is_some_and(|label| label.chars().count() <= HISTORY_IMPORT_MAX_LABEL);
        if !valid {
            return Err(Error::Invalid("label: a string of at most 120 characters"));
        }
    }
    Ok(())
}

/// Checks a `batchSeq`: 1 to [`HISTORY_IMPORT_MAX_BATCH_SEQ`].
pub(crate) fn batch_seq(value: u32) -> Result<u32> {
    if value == 0 || value > HISTORY_IMPORT_MAX_BATCH_SEQ {
        return Err(Error::Invalid("batchSeq: 1 to 2147483647"));
    }
    Ok(value)
}

fn minor_string(value: &str) -> bool {
    value == "0"
        || (value.starts_with(|c: char| ('1'..='9').contains(&c)) && digits(value.as_bytes()))
}

fn money(row: &Map<String, Value>, field: &str) -> Result<()> {
    let Some(value) = row.get(field) else {
        return Ok(());
    };
    let valid = value.as_object().is_some_and(|money| {
        money
            .get("amount")
            .and_then(Value::as_str)
            .is_some_and(minor_string)
            && money
                .get("currency")
                .and_then(Value::as_str)
                .is_some_and(|currency| !currency.is_empty())
    });
    if !valid {
        return Err(Error::Invalid(
            "declaredMonthlyIncome / expectedMonthlyVolume: { amount, currency } with a minor-unit integer string amount (e.g. \"2500000\"), not a number",
        ));
    }
    Ok(())
}

/// Checks the rows of one batch: objects with known fields (events are only
/// checked to be objects) and, for customer profiles, string money amounts.
/// Everything else is checked by the server row by row (a bad row is
/// rejected with a code, not the batch).
pub(crate) fn validate_rows(kind: &str, rows: &[Value]) -> Result<()> {
    let spec = batch_kind(kind)?;
    if rows.is_empty() || rows.len() > spec.max {
        return Err(Error::Invalid(
            "batch rows: 1 to 500 events or 1 to 1,000 labels, list entries or customer profiles",
        ));
    }
    for row in rows {
        let object = row
            .as_object()
            .ok_or(Error::Invalid("history import row object"))?;
        if let Some(fields) = spec.fields {
            reject_unknown(object, fields, "unknown history import row field")?;
        }
        if kind == "customer_profiles" {
            money(object, "declaredMonthlyIncome")?;
            money(object, "expectedMonthlyVolume")?;
        }
    }
    Ok(())
}

/// Batch body for one kind: `{ batchSeq, <events|labels|entries|profiles> }`.
pub(crate) fn batch_body(kind: &str, seq: u32, rows: Vec<Value>) -> Result<Value> {
    let spec = batch_kind(kind)?;
    validate_rows(kind, &rows)?;
    let mut body = Map::new();
    body.insert("batchSeq".into(), Value::from(batch_seq(seq)?));
    body.insert(spec.key.into(), Value::Array(rows));
    Ok(Value::Object(body))
}

/// Query of `list`, newest job first.
#[derive(Debug, Clone, Default)]
pub struct HistoryImportListQuery {
    /// 1–100.
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page.
    pub cursor: Option<String>,
    /// One of [`HISTORY_IMPORT_STATUSES`].
    pub status: Option<String>,
}

/// Query of `list_rejections`.
#[derive(Debug, Clone, Default)]
pub struct HistoryImportRejectionsQuery {
    /// 1–500.
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page (digits only).
    pub cursor: Option<String>,
}

fn limit(value: Option<u32>, max: u32, error: &'static str) -> Result<Option<(String, String)>> {
    match value {
        None => Ok(None),
        Some(limit) if (1..=max).contains(&limit) => Ok(Some(("limit".into(), limit.to_string()))),
        Some(_) => Err(Error::Invalid(error)),
    }
}

pub(crate) fn list_query(query: &HistoryImportListQuery) -> Result<Vec<(String, String)>> {
    let mut pairs: Vec<(String, String)> =
        limit(query.limit, HISTORY_IMPORT_MAX_PAGE_SIZE, "limit: 1 to 100")?
            .into_iter()
            .collect();
    if let Some(cursor) = query.cursor.as_deref().filter(|c| !c.is_empty()) {
        pairs.push(("cursor".into(), cursor.to_string()));
    }
    if let Some(status) = query.status.as_deref() {
        if !HISTORY_IMPORT_STATUSES.contains(&status) {
            return Err(Error::Invalid("status: one of HISTORY_IMPORT_STATUSES"));
        }
        pairs.push(("status".into(), status.to_string()));
    }
    Ok(pairs)
}

pub(crate) fn rejections_query(
    query: &HistoryImportRejectionsQuery,
) -> Result<Vec<(String, String)>> {
    let mut pairs: Vec<(String, String)> = limit(
        query.limit,
        HISTORY_IMPORT_MAX_REJECTIONS_PAGE_SIZE,
        "limit: 1 to 500",
    )?
    .into_iter()
    .collect();
    if let Some(cursor) = query.cursor.as_deref().filter(|c| !c.is_empty()) {
        if cursor.len() > 19 || !digits(cursor.as_bytes()) {
            return Err(Error::Invalid(
                "cursor: the next_cursor of the previous rejections page",
            ));
        }
        pairs.push(("cursor".into(), cursor.to_string()));
    }
    Ok(pairs)
}

/// Totals of `upload`: one entry per batch sent, every rejected row with its
/// `batchSeq`.
#[derive(Clone, Default, PartialEq)]
#[non_exhaustive]
pub struct HistoryImportUploadSummary {
    /// Batches sent.
    pub batches: u32,
    /// `batchSeq` of the last batch sent; the next upload continues from
    /// this plus one.
    pub last_batch_seq: Option<u32>,
    pub received: u64,
    pub inserted: u64,
    pub deduplicated: u64,
    pub rejected: u64,
    /// Rejected rows (your `eventId` / `ref` and a code) with the `batchSeq`
    /// of the batch they were in.
    pub rejections: Vec<Value>,
}
impl fmt::Debug for HistoryImportUploadSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HistoryImportUploadSummary")
            .field("batches", &self.batches)
            .field("last_batch_seq", &self.last_batch_seq)
            .field("received", &self.received)
            .field("inserted", &self.inserted)
            .field("deduplicated", &self.deduplicated)
            .field("rejected", &self.rejected)
            .field("rejections", &self.rejections.len())
            .finish()
    }
}
impl HistoryImportUploadSummary {
    /// Adds one batch result (`data` of the batch answer).
    pub(crate) fn add(&mut self, seq: u32, result: Option<&Value>) {
        self.batches += 1;
        self.last_batch_seq = Some(seq);
        let count = |key: &str| {
            result
                .and_then(|r| r.get(key))
                .and_then(Value::as_u64)
                .unwrap_or(0)
        };
        self.received += count("received");
        self.inserted += count("inserted");
        self.deduplicated += count("deduplicated");
        self.rejected += count("rejected");
        let rejections = result
            .and_then(|r| r.get("rejections"))
            .and_then(Value::as_array);
        for rejection in rejections.into_iter().flatten() {
            let mut entry = rejection.as_object().cloned().unwrap_or_default();
            entry.insert("batchSeq".into(), Value::from(seq));
            self.rejections.push(Value::Object(entry));
        }
    }
}
