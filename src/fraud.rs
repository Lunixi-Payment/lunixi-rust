use crate::{
    Client, Error, Method, Request, Response, Result,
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
impl Fraud<'_> {
    /// UK APP reimbursement claims.
    pub fn uk_claims(&self) -> FraudUkClaims<'_> {
        FraudUkClaims {
            client: self.client,
        }
    }
    /// Evaluates a transaction; unknown fields and tenant spoofing fail locally.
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
