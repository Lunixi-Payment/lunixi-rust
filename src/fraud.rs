use crate::{
    Client, CursorPage, Error, Method, Request, Response, Result,
    client::{require_key, valid_id},
};
use serde_json::Value;
/// Fraud webhook event types deliverable to a merchant endpoint.
pub mod fraud_events {
    pub const FLOW_ASYNC_COMPLETED: &str = "fraud.flow.async_completed";
    pub const FLOW_ACTION_TRIGGERED: &str = "fraud.flow.action_triggered";
    pub const QUOTA_THRESHOLD_REACHED: &str = "fraud.quota.threshold_reached";
    pub const ALERT_TRIGGERED: &str = "fraud.alert.triggered";
    pub const SERVICE_DEGRADED: &str = "fraud.service.degraded";
    pub const SERVICE_RECOVERED: &str = "fraud.service.recovered";
    pub const REPORT_READY: &str = "fraud.report.ready";
    /// A UK APP claim obligation (receiving-firm notice, reimbursement, hard
    /// close) is due soon or overdue; the kinds are
    /// [`UK_CLAIM_DEADLINE_KINDS`](crate::UK_CLAIM_DEADLINE_KINDS).
    pub const UK_CLAIM_DEADLINE: &str = "fraud.uk_claim.deadline";
}
/// Every fraud webhook event type, in catalogue order.
pub const FRAUD_EVENT_TYPES: &[&str] = &[
    fraud_events::FLOW_ASYNC_COMPLETED,
    fraud_events::FLOW_ACTION_TRIGGERED,
    fraud_events::QUOTA_THRESHOLD_REACHED,
    fraud_events::ALERT_TRIGGERED,
    fraud_events::SERVICE_DEGRADED,
    fraud_events::SERVICE_RECOVERED,
    fraud_events::REPORT_READY,
    fraud_events::UK_CLAIM_DEADLINE,
];
/// `code` of a decision warning (`data.warnings[]` of `evaluate`). Each
/// warning names a request field that was missing and the check family that
/// is weaker without it. Warnings are informational: they never change the
/// decision. New codes may be added; ignore unknown ones.
pub const FRAUD_DECISION_WARNING_CODES: &[&str] = &["field_missing"];
/// `affects` of a decision warning: the check family that is weaker without
/// the missing field. New families may be added; ignore unknown ones.
pub const FRAUD_DECISION_WARNING_AFFECTS: &[&str] = &[
    "customer_history",
    "amount_rules",
    "outcome_labels",
    "device_signals",
    "network_signals",
    "card_signals",
    "payee_history",
];
/// Most events in one `record_batch` call.
pub const FRAUD_EVENT_BATCH_LIMIT: usize = 500;
const FRAUD_EVENT_REQUIRED_FIELDS: [&str; 4] =
    ["eventId", "subjectType", "eventType", "occurredAt"];
fn event_fields(event: &Value) -> Result<()> {
    if !event.is_object() {
        return Err(Error::Invalid("fraud event object"));
    }
    for field in FRAUD_EVENT_REQUIRED_FIELDS {
        if event
            .get(field)
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return Err(Error::Invalid("fraud event required fields"));
        }
    }
    Ok(())
}
/// Fraud decision/event facade. Tenant identity comes from credentials.
pub struct Fraud<'a> {
    pub(crate) client: &'a Client,
}
impl Client {
    /// Returns the fraud facade sharing the same authenticated transport.
    pub fn fraud(&self) -> Fraud<'_> {
        Fraud { client: self }
    }
}
/// UK APP reimbursement claims. Opening a claim is the only claim action
/// available with an API key; the assessment, approval, milestones and clock
/// stops are done in the panel.
pub struct FraudUkClaims<'a> {
    client: &'a Client,
}
impl FraudUkClaims<'_> {
    /// Records a UK APP reimbursement claim (`POST /api/v1/fraud/uk-claims`)
    /// and returns the claim view (`id`, `caseId`, `regime`, `claimState`,
    /// `amounts`, `deadlines`, `deadlineAlerts`, `channel: "api"`).
    ///
    /// `actor_id` is sent as `X-Actor-Id`: the analyst recording the claim
    /// (1–64 characters of letters, digits and `. _ @ + -`). It is required
    /// with an API key and is stored as your declaration. Sending the same
    /// `externalClaimRef` again returns the existing claim.
    ///
    /// The body takes the [`UK_CLAIM_FIELDS`](crate::UK_CLAIM_FIELDS); `role`,
    /// `reportedAt` and 1–200 `payments` (each with `executedAt` and
    /// `amountMinor`) are required. Amounts are canonical minor-unit strings
    /// (`"250000"` = £2,500.00) and the currency is GBP only. An unknown field,
    /// a numeric amount or another currency fails before sending.
    pub async fn open(&self, claim: Value, actor_id: &str) -> Result<Response> {
        let actor = crate::uk_claim::actor_id(actor_id)?;
        crate::uk_claim::validate(&claim)?;
        self.client
            .send_as(
                Request::new(Method::POST, "/api/v1/fraud/uk-claims").json(claim),
                crate::client::JSON_ACCEPT,
                Some(actor),
            )
            .await
    }
}
/// Named lists, referenced in rule values as `@list:<slug>`.
///
/// Needs the `fraud:manage_lists` permission. Writes take `actor_id`, sent as
/// `X-Actor-Id` (the person in your organization making the change, 1–64
/// characters of letters, digits and `. _ @ + -`) and written to the audit
/// log. Changes reach decisions within seconds; flows do not need to be
/// republished. Ready-made lists (`scope: "platform"`, `readOnly: true`) can
/// be read but not changed.
pub struct FraudNamedLists<'a> {
    client: &'a Client,
}
impl FraudNamedLists<'_> {
    async fn write(
        &self,
        method: Method,
        path: String,
        body: Option<Value>,
        actor_id: &str,
    ) -> Result<Response> {
        let actor = crate::named_list::actor_id(actor_id)?;
        let mut request = Request::new(method, path);
        if let Some(body) = body {
            request = request.json(body);
        }
        self.client
            .send_as(request, crate::client::JSON_ACCEPT, Some(actor))
            .await
    }
    /// Your lists and the platform's ready-made lists
    /// (`GET /api/v1/fraud/named-lists`); `data.lists` holds them.
    pub async fn list(&self, include_archived: bool) -> Result<Response> {
        let mut request = Request::new(Method::GET, crate::named_list::PATH);
        if include_archived {
            request.query = vec![("includeArchived".into(), "true".into())];
        }
        self.client.send(request).await
    }
    /// Creates a list (`slug`, `label`, `valueKind`, optional `description`).
    /// The slug and value kind cannot be changed later.
    pub async fn create(&self, list: Value, actor_id: &str) -> Result<Response> {
        crate::named_list::validate_create(&list)?;
        self.write(
            Method::POST,
            crate::named_list::PATH.to_string(),
            Some(list),
            actor_id,
        )
        .await
    }
    /// Changes the `label` and/or `description`.
    pub async fn update(&self, list_id: &str, changes: Value, actor_id: &str) -> Result<Response> {
        let path = crate::named_list::list_path(list_id)?;
        crate::named_list::validate_update(&changes)?;
        self.write(Method::PATCH, path, Some(changes), actor_id)
            .await
    }
    /// Archives a list. A list used by a flow or rule group that is not
    /// archived is refused with 409 `fraud.named_list.in_use`
    /// (`details.usage`).
    pub async fn archive(&self, list_id: &str, actor_id: &str) -> Result<Response> {
        let path = crate::named_list::list_path(list_id)?;
        self.write(Method::DELETE, path, None, actor_id).await
    }
    /// One page of a list's values: `list`, `items`, `total`, `limit`,
    /// `offset`. Personal data kinds are returned masked.
    pub async fn list_items(
        &self,
        list_id: &str,
        query: &crate::NamedListItemsQuery,
    ) -> Result<Response> {
        let mut request = Request::new(
            Method::GET,
            format!("{}/items", crate::named_list::list_path(list_id)?),
        );
        request.query = crate::named_list::items_query(query)?;
        self.client.send(request).await
    }
    /// Adds up to 5,000 values (`value`, optional `note`, `expiresAt`).
    /// Values already on the list are reported, not rewritten. Every row comes
    /// back with a `verdict` (`new`, `already_listed`, `duplicate_in_request`,
    /// `invalid`) and, when invalid, a `reason`. With `dry_run` nothing is
    /// written.
    pub async fn add_items(
        &self,
        list_id: &str,
        items: Vec<Value>,
        actor_id: &str,
        dry_run: bool,
    ) -> Result<Response> {
        let path = format!("{}/items", crate::named_list::list_path(list_id)?);
        crate::named_list::validate_items(&items)?;
        let mut body = serde_json::Map::new();
        body.insert("items".into(), Value::Array(items));
        if dry_run {
            body.insert("dryRun".into(), Value::Bool(true));
        }
        self.write(Method::POST, path, Some(Value::Object(body)), actor_id)
            .await
    }
    /// Removes values by value and/or by item id (up to 5,000 together).
    /// Returns `removed`, `notFound`, `invalid`, `listVersion`, `itemCount`.
    pub async fn remove_items(
        &self,
        list_id: &str,
        values: &[&str],
        item_ids: &[&str],
        actor_id: &str,
    ) -> Result<Response> {
        let path = format!("{}/items/remove", crate::named_list::list_path(list_id)?);
        let body = crate::named_list::remove_body(values, item_ids)?;
        self.write(Method::POST, path, Some(body), actor_id).await
    }
}
/// History import: up to 13 months of past events, outcome labels, block /
/// trusted list entries and declared customer profiles, sent before going
/// live so customer history, amount rules and outcome-based checks work from
/// the first decision. Imported rows are not billed and raise no alerts.
///
/// Writes need the `fraud:override` permission and take `actor_id`, sent as
/// `X-Actor-Id` (the person in your organization running the import, 1–64
/// characters of letters, digits and `. _ @ + -`); reads need
/// `fraud:view_decisions`. A batch is identified by kind + `batchSeq`:
/// sending the same batch again returns the stored result
/// (`replayed: true`). A bad row is rejected with a code (`rejections[]`);
/// the rest of the batch is kept.
pub struct FraudHistoryImports<'a> {
    client: &'a Client,
}
impl FraudHistoryImports<'_> {
    async fn write(
        &self,
        path: String,
        body: Option<Value>,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        let actor = crate::named_list::actor_id(actor_id)?;
        let mut request = Request::new(Method::POST, path);
        if let Some(body) = body {
            request = request.json(body);
        }
        if let Some(key) = idempotency_key.filter(|key| !key.is_empty()) {
            request = request.idempotency_key(key);
        }
        self.client
            .send_as(request, crate::client::JSON_ACCEPT, Some(actor))
            .await
    }
    async fn record(
        &self,
        kind: &str,
        job_id: &str,
        batch_seq: u32,
        rows: Vec<Value>,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        let path = crate::history_import::batch_path(job_id, kind)?;
        let body = crate::history_import::batch_body(kind, batch_seq, rows)?;
        self.write(path, Some(body), actor_id, idempotency_key)
            .await
    }
    async fn action(&self, job_id: &str, action: &str, actor_id: &str) -> Result<Response> {
        let path = format!("{}/{action}", crate::history_import::job_path(job_id)?);
        self.write(path, None, actor_id, None).await
    }
    /// Opens a job (`rangeFrom`, optional `cutoverAt`, `kinds`, `label`).
    /// `rangeFrom` is at most 13 months before `cutoverAt` (default: now);
    /// timestamps need an explicit offset. `idempotency_key` is optional.
    pub async fn create(
        &self,
        job: Value,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        crate::history_import::validate_create(&job)?;
        self.write(
            crate::history_import::PATH.to_string(),
            Some(job),
            actor_id,
            idempotency_key,
        )
        .await
    }
    /// Job status, per-kind counters, imported time range and field coverage.
    pub async fn get(&self, job_id: &str) -> Result<Response> {
        let path = crate::history_import::job_path(job_id)?;
        self.client.send(Request::new(Method::GET, path)).await
    }
    /// Your jobs, newest first.
    pub async fn list(&self, query: &crate::HistoryImportListQuery) -> Result<CursorPage> {
        let mut request = Request::new(Method::GET, crate::history_import::PATH);
        request.query = crate::history_import::list_query(query)?;
        let response = self.client.send(request).await?;
        Ok(crate::route_table::to_page(&response))
    }
    /// Rejected rows of a job (your `eventId` / `ref` and a code; values are
    /// not stored).
    pub async fn list_rejections(
        &self,
        job_id: &str,
        query: &crate::HistoryImportRejectionsQuery,
    ) -> Result<CursorPage> {
        let mut request = Request::new(
            Method::GET,
            format!("{}/rejections", crate::history_import::job_path(job_id)?),
        );
        request.query = crate::history_import::rejections_query(query)?;
        let response = self.client.send(request).await?;
        Ok(crate::route_table::to_page(&response))
    }
    /// Uploads up to 500 past events in the live event format. Events must be
    /// before the job's `cutoverAt` and not before `rangeFrom`. `batch_seq`
    /// is 1, 2, 3, … per kind.
    pub async fn record_events(
        &self,
        job_id: &str,
        batch_seq: u32,
        events: Vec<Value>,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        self.record(
            "events",
            job_id,
            batch_seq,
            events,
            actor_id,
            idempotency_key,
        )
        .await
    }
    /// Uploads up to 1,000 outcome labels (`fraud`, `legit`,
    /// `loss_non_fraud`), each bound to one of your events by `eventId` (or
    /// the `paymentId` of an imported event). Needs the `labels` kind.
    pub async fn record_labels(
        &self,
        job_id: &str,
        batch_seq: u32,
        labels: Vec<Value>,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        self.record(
            "labels",
            job_id,
            batch_seq,
            labels,
            actor_id,
            idempotency_key,
        )
        .await
    }
    /// Uploads up to 1,000 block / trusted list entries. They take effect on
    /// live decisions as soon as they are written. Needs the `list_entries`
    /// kind.
    pub async fn record_list_entries(
        &self,
        job_id: &str,
        batch_seq: u32,
        entries: Vec<Value>,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        self.record(
            "list_entries",
            job_id,
            batch_seq,
            entries,
            actor_id,
            idempotency_key,
        )
        .await
    }
    /// Uploads up to 1,000 declared customer profiles (monthly income and/or
    /// expected monthly volume as `{ amount, currency }` with a minor-unit
    /// string amount). For each customer the latest `declaredAt` wins. Needs
    /// the `customer_profiles` kind.
    pub async fn record_customer_profiles(
        &self,
        job_id: &str,
        batch_seq: u32,
        profiles: Vec<Value>,
        actor_id: &str,
        idempotency_key: Option<&str>,
    ) -> Result<Response> {
        self.record(
            "customer_profiles",
            job_id,
            batch_seq,
            profiles,
            actor_id,
            idempotency_key,
        )
        .await
    }
    /// Splits `rows` of one kind (one of
    /// [`HISTORY_IMPORT_KINDS`](crate::HISTORY_IMPORT_KINDS)) into batches of
    /// the largest allowed size and uploads them one after another, numbering
    /// them from `start_batch_seq` (default 1). Every batch is checked before
    /// the first one is sent. To resume after an error, call again with the
    /// remaining rows and the next `batchSeq`; an already uploaded batch with
    /// the same content is returned as stored, not written twice.
    pub async fn upload(
        &self,
        job_id: &str,
        kind: &str,
        rows: Vec<Value>,
        actor_id: &str,
        start_batch_seq: Option<u32>,
    ) -> Result<crate::HistoryImportUploadSummary> {
        let size = crate::history_import::batch_size(kind)?;
        if rows.is_empty() {
            return Err(Error::Invalid("rows: a non-empty list"));
        }
        crate::history_import::job_path(job_id)?;
        crate::named_list::actor_id(actor_id)?;
        let start = crate::history_import::batch_seq(start_batch_seq.unwrap_or(1))?;
        let batches = rows.len().div_ceil(size);
        let last = u32::try_from(batches - 1)
            .ok()
            .and_then(|extra| start.checked_add(extra))
            .ok_or(Error::Invalid("batchSeq: 1 to 2147483647"))?;
        crate::history_import::batch_seq(last)?;
        for chunk in rows.chunks(size) {
            crate::history_import::validate_rows(kind, chunk)?;
        }
        let mut summary = crate::HistoryImportUploadSummary::default();
        for (seq, chunk) in (start..=last).zip(rows.chunks(size)) {
            let response = self
                .record(kind, job_id, seq, chunk.to_vec(), actor_id, None)
                .await?;
            summary.add(seq, response.data.as_ref());
        }
        Ok(summary)
    }
    /// Marks the upload as finished; counters are built in the background.
    pub async fn seal(&self, job_id: &str, actor_id: &str) -> Result<Response> {
        self.action(job_id, "seal", actor_id).await
    }
    /// Stops an open job. Imported rows are kept; use `rollback` to remove
    /// them.
    pub async fn cancel(&self, job_id: &str, actor_id: &str) -> Result<Response> {
        self.action(job_id, "cancel", actor_id).await
    }
    /// Removes the rows written by this job (live data is never touched).
    /// Allowed before counters are built. Large jobs are removed in parts:
    /// call again while the result's `completed` is false.
    pub async fn rollback(&self, job_id: &str, actor_id: &str) -> Result<Response> {
        self.action(job_id, "rollback", actor_id).await
    }
    /// Queues a failed job again; building continues from the last completed
    /// step.
    pub async fn retry_rebuild(&self, job_id: &str, actor_id: &str) -> Result<Response> {
        self.action(job_id, "retry-rebuild", actor_id).await
    }
}
impl<'a> Fraud<'a> {
    /// Named lists (`@list:<slug>` in rule values). The handle borrows the
    /// client, not this facade, so it can be kept in a variable.
    pub fn named_lists(&self) -> FraudNamedLists<'a> {
        FraudNamedLists {
            client: self.client,
        }
    }
    /// History import (`/api/v1/fraud/history-imports`). The handle borrows
    /// the client, not this facade, so it can be kept in a variable.
    pub fn history_imports(&self) -> FraudHistoryImports<'a> {
        FraudHistoryImports {
            client: self.client,
        }
    }
}
impl Fraud<'_> {
    /// UK APP reimbursement claims.
    pub fn uk_claims(&self) -> FraudUkClaims<'_> {
        FraudUkClaims {
            client: self.client,
        }
    }
    /// Evaluates a transaction; unknown fields and tenant spoofing fail locally.
    /// A card-present transaction sends channel `card_present` and
    /// `pointOfSale`; only the `pointOfSale` key set is checked locally.
    pub async fn evaluate(&self, body: Value) -> Result<Response> {
        let object = body.as_object().ok_or(Error::Invalid("fraud object"))?;
        let fields = [
            "integrationMode",
            "productContext",
            "transactionRef",
            "channel",
            "surface",
            "stage",
            "operationKind",
            "authModeRequested",
            "authModeApplied",
            "subMerchantRef",
            "subjectType",
            "subjectId",
            "paymentRail",
            "transferDirection",
            "merchantGroupIds",
            "paymentId",
            "payment",
            "bankTransfer",
            "cryptoTransfer",
            "walletOperation",
            "billPayment",
            "loanApplication",
            "payout",
            "pointOfSale",
            "customer",
            "device",
            "session",
            "merchant",
            "mobileApp",
            "telemetry",
            "metadata",
            "identitySnapshot",
            "identityAssertion",
        ];
        if object.keys().any(|k| !fields.contains(&k.as_str())) {
            return Err(Error::Invalid("unknown fraud field"));
        }
        if let Some(pos) = object.get("pointOfSale").filter(|v| !v.is_null()) {
            crate::card_present::validate_point_of_sale(pos)?;
        }
        self.client
            .send(Request::new(Method::POST, "/api/v1/fraud/decisions/evaluate").json(body))
            .await
    }
    /// Ingests a stable transaction event with an idempotency key.
    pub async fn record_event(&self, body: Value, key: &str) -> Result<Response> {
        require_key(key)?;
        event_fields(&body)?;
        self.client
            .send(
                Request::new(Method::POST, "/api/v1/fraud/events/transactions")
                    .json(body)
                    .idempotency_key(key),
            )
            .await
    }
    /// Ingests up to [`FRAUD_EVENT_BATCH_LIMIT`] transaction events in one
    /// request (`POST /fraud/events/transactions/batch`, sent as a JSON array).
    /// Every event needs `eventId`, `subjectType`, `eventType` and
    /// `occurredAt`; the merchant comes from the signing key, never the body.
    pub async fn record_batch(&self, events: Vec<Value>, key: &str) -> Result<Response> {
        require_key(key)?;
        if events.is_empty() || events.len() > FRAUD_EVENT_BATCH_LIMIT {
            return Err(Error::Invalid("fraud event batch (1-500 events)"));
        }
        for event in &events {
            event_fields(event)?;
        }
        self.client
            .send(
                Request::new(Method::POST, "/api/v1/fraud/events/transactions/batch")
                    .json(Value::Array(events))
                    .idempotency_key(key),
            )
            .await
    }
    /// The most recent decision for a payment, or `None` when there is none
    /// (`GET /fraud/decision-logs?paymentId=&limit=1`).
    pub async fn latest_for_payment(&self, payment_id: &str) -> Result<Option<Value>> {
        let query = vec![
            ("paymentId".to_owned(), valid_id(payment_id)?.to_owned()),
            ("limit".to_owned(), "1".to_owned()),
        ];
        let response = self.decisions(query).await?;
        let data = response.data.as_ref();
        Ok(data
            .and_then(Value::as_array)
            .or_else(|| data.and_then(|d| d.get("items")).and_then(Value::as_array))
            .and_then(|items| items.first())
            .cloned())
    }
    /// Lists decisions without discarding pageInfo.
    pub async fn decisions(&self, query: Vec<(String, String)>) -> Result<Response> {
        let mut r = Request::new(Method::GET, "/api/v1/fraud/decision-logs");
        r.query = query;
        self.client.send(r).await
    }
    /// Reads one decision by its trace ID.
    pub async fn decision(&self, trace_id: &str) -> Result<Response> {
        self.client
            .send(Request::new(
                Method::GET,
                format!("/api/v1/fraud/decision-logs/{}", valid_id(trace_id)?),
            ))
            .await
    }
}
