//! `client.identity()`: device and account-linking signals, agent
//! verification (`agents()`) and agent mandates (`agent_mandates()`).

use super::agent_request::{
    create_mandate_body, mandate_id as checked_mandate_id, mandate_list_query, reject_failure,
    revoke_body, verify_body,
};
use super::values::IDENTITY_ROUTES;
use crate::{
    Client, Error, Result,
    route_request::{RouteCall, data, list_page, object_member, send_route},
    route_table::{CursorPage, object_of},
};
use serde_json::{Value, json};

/// Identity signals — `/api/v1/identity/*` (`client.identity()`).
///
/// The browser fingerprint SDK produces a `traceId`; your server reads the
/// linked accounts of that trace and flags or blocks when the device is
/// shared ("one person, many accounts",
/// [`is_identity_device_shared`](crate::is_identity_device_shared)).
///
/// This is a signal surface: it carries risk flags, reason codes,
/// similarity probabilities and the identity snapshot, not an allow /
/// review / block verdict (that is the fraud decision). Bodies and filters
/// are checked against [`IDENTITY_ROUTES`](crate::IDENTITY_ROUTES). Calls
/// return the envelope's `data`; `list_sessions` returns a [`CursorPage`].
///
/// [`agents`](Identity::agents) verifies an agent that called your API or
/// MCP tool without a browser; [`agent_mandates`](Identity::agent_mandates)
/// records what a user allowed an agent to do.
pub struct Identity<'a> {
    client: &'a Client,
}
impl Client {
    /// Returns the identity facade; no independent HTTP client is constructed.
    pub fn identity(&self) -> Identity<'_> {
        Identity { client: self }
    }
}

impl Identity<'_> {
    async fn entity(&self, name: &str, call: RouteCall<'_>) -> Result<Value> {
        Ok(data(
            &send_route(self.client, IDENTITY_ROUTES, name, call).await?,
        ))
    }
    async fn on_trace(&self, name: &str, trace_id: &str, query: Option<&Value>) -> Result<Value> {
        let call = RouteCall {
            params: &[trace_id],
            query,
            ..RouteCall::default()
        };
        self.entity(name, call).await
    }

    /// Synchronous analysis: `{subjectType?, subjectId?, productContext?,
    /// integrationMode?, customer?, device?, session?, source?, account?,
    /// metadata?, paymentId?}`. Returns `{traceId, analysisStatus,
    /// riskFlags, reasonCodes, identitySnapshot, …}`.
    pub async fn analyze_sync(&self, request: &Value) -> Result<Value> {
        let call = RouteCall {
            body: Some(analyze_body(request)?),
            ..RouteCall::default()
        };
        self.entity("analyzeSync", call).await
    }
    /// Queues the analysis and returns the `traceId` at once.
    pub async fn analyze(&self, request: &Value) -> Result<Value> {
        let call = RouteCall {
            body: Some(analyze_body(request)?),
            ..RouteCall::default()
        };
        self.entity("analyze", call).await
    }
    /// Other accounts seen on this device / fingerprint / IP (account keys hashed).
    pub async fn account_links(&self, trace_id: &str) -> Result<Value> {
        self.on_trace("accountLinks", trace_id, None).await
    }
    /// One analysed session.
    pub async fn get_session(&self, trace_id: &str) -> Result<Value> {
        self.on_trace("getSession", trace_id, None).await
    }
    /// Recent sessions of the same device-identity cluster.
    pub async fn related_sessions(&self, trace_id: &str, limit: Option<u32>) -> Result<Value> {
        let query = json!({ "limit": limit });
        self.on_trace("relatedSessions", trace_id, Some(&query))
            .await
    }
    /// Session summary and recorded lifecycle events.
    pub async fn timeline(&self, trace_id: &str) -> Result<Value> {
        self.on_trace("timeline", trace_id, None).await
    }
    /// Source domains ranked by repeated risky activity; filters `days`, `limit`.
    pub async fn top_sources(&self, filters: &Value) -> Result<Value> {
        let call = RouteCall {
            query: Some(filters),
            ..RouteCall::default()
        };
        self.entity("topSources", call).await
    }
    /// Analysed sessions; filters `fingerprintId`, `deviceId`, `paymentId`, `limit`.
    pub async fn list_sessions(&self, filters: &Value) -> Result<CursorPage> {
        let call = RouteCall {
            query: Some(filters),
            ..RouteCall::default()
        };
        Ok(list_page(
            &send_route(self.client, IDENTITY_ROUTES, "listSessions", call).await?,
        ))
    }
}

impl<'a> Identity<'a> {
    /// Agent verification without a browser. The handle borrows the client,
    /// not this facade, so it can be kept in a variable.
    pub fn agents(&self) -> IdentityAgents<'a> {
        IdentityAgents {
            client: self.client,
        }
    }
    /// Agent mandates. The handle borrows the client, not this facade.
    pub fn agent_mandates(&self) -> IdentityAgentMandates<'a> {
        IdentityAgentMandates {
            client: self.client,
        }
    }
}

/// Agent verification without a browser — `POST /api/v1/identity/agents/verify`
/// (`client.identity().agents()`). Call it from your server with your API key.
///
/// The answer is evidence, not an allow / deny decision, and it never starts
/// a payment: your own rule decides. An agent that could not be verified is
/// an answer (`agent.classification` `verification_failed` or `none`), not an
/// error.
pub struct IdentityAgents<'a> {
    client: &'a Client,
}

impl IdentityAgents<'_> {
    /// Verifies the agent proof that reached your server and checks
    /// (optionally debits) an agent mandate.
    ///
    /// `request`: `{agentProof: {httpSignature?: {signature, signatureInput,
    /// signatureAgent, method, authority, path, query?}}, surface: "api" |
    /// "mcp", idempotencyKey, mandateId?, amount?, currency?, subjectRef?,
    /// context?: {toolName?, productContext?, recipientRef?}, consume?}`.
    /// Only an HTTP message signature is accepted as proof;
    /// `agentProof.botTrust` is refused before sending. A missing
    /// `agentProof` is sent as `{}` (classification `none`). `method` is sent
    /// upper-cased. The idempotency key travels in the body (8-128 of
    /// `A-Z a-z 0-9 . _ : -`), not as an `Idempotency-Key` header: send the
    /// same key for a retry of the same request and the first answer comes
    /// back with `replayed: true` (the mandate is not debited twice); the
    /// same key with another request is 409
    /// `identity.agent_verify.idempotency_conflict`. `mandateId` needs
    /// `amount`; `amount` (canonical minor-unit text) and `currency` go
    /// together.
    ///
    /// Returns `{verificationId, snapshotId, surface, agent,
    /// mandateConsumption, proof, computedAt, expiresAt, replayed}`.
    /// `proof.token` (the signed evidence) is present only when
    /// `proof.verifiable` is true.
    pub async fn verify(&self, request: &Value) -> Result<Value> {
        let body = verify_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        let response = send_route(self.client, IDENTITY_ROUTES, "verifyAgent", call).await?;
        reject_failure(&response)?;
        Ok(data(&response))
    }
}

/// Agent mandates — `/api/v1/identity/agent-mandates`
/// (`client.identity().agent_mandates()`).
///
/// A mandate records what a user allowed an agent to do: for which customer
/// (`subject.id`, stored only as a keyed hash), which agent, the amount
/// limits (minor-unit strings) and the validity window. It is evidence; it
/// does not start or stop a payment. Debiting happens through
/// [`IdentityAgents::verify`] with `consume: true`. Another merchant's
/// mandate answers as not found: [`Error::Api`] with status 404 and code
/// `identity.agent_mandate.not_found`.
pub struct IdentityAgentMandates<'a> {
    client: &'a Client,
}

impl IdentityAgentMandates<'_> {
    async fn send(&self, name: &str, call: RouteCall<'_>) -> Result<Value> {
        let response = send_route(self.client, IDENTITY_ROUTES, name, call).await?;
        reject_failure(&response)?;
        Ok(data(&response))
    }

    /// `{subject: {type: "account", id}, agent: {issuerId, actorId?},
    /// limits: {perTransactionMax, totalMax, currency, maxCount?},
    /// scope?: {productContexts?, recipientRefs?}, validFrom?, validUntil}`
    /// (dates as RFC 3339 text). Returns the mandate; `documentJws` is
    /// present only when `documentVerifiable` is true.
    pub async fn create(&self, request: &Value) -> Result<Value> {
        let body = create_mandate_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        self.send("createAgentMandate", call).await
    }
    /// One mandate (`mandate_id` is the UUID `create` returned).
    pub async fn get(&self, mandate_id: &str) -> Result<Value> {
        let id = checked_mandate_id(mandate_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        self.send("getAgentMandate", call).await
    }
    /// One page, newest first. Filters: `limit` (1-100), `cursor` (send
    /// `next_cursor` back unchanged), `status` (`active`, `revoked`,
    /// `exhausted`, `expired`).
    pub async fn list(&self, filters: &Value) -> Result<CursorPage> {
        let query = mandate_list_query(filters)?;
        let call = RouteCall {
            query: Some(&query),
            ..RouteCall::default()
        };
        let response = send_route(self.client, IDENTITY_ROUTES, "listAgentMandates", call).await?;
        reject_failure(&response)?;
        Ok(list_page(&response))
    }
    /// Revokes a mandate; revoking a revoked mandate returns it unchanged.
    /// `reason`: at most 256 characters.
    pub async fn revoke(&self, mandate_id: &str, reason: Option<&str>) -> Result<Value> {
        let id = checked_mandate_id(mandate_id)?;
        let body = revoke_body(reason)?;
        let call = RouteCall {
            params: &[&id],
            body: Some(&body),
            ..RouteCall::default()
        };
        self.send("revokeAgentMandate", call).await
    }
}

/// The nested signal blocks are objects; `subjectType` and `subjectId` go together.
fn analyze_body(request: &Value) -> Result<&Value> {
    let body = object_of(request, "identity analyze request must be a JSON object")?;
    for field in [
        "customer", "device", "session", "source", "account", "metadata",
    ] {
        object_member(
            body,
            field,
            "customer, device, session, source, account and metadata must be JSON objects",
        )?;
    }
    let given = |field: &str| body.get(field).is_some_and(|value| !value.is_null());
    if given("subjectType") != given("subjectId") {
        return Err(Error::Invalid("subjectType and subjectId go together"));
    }
    Ok(request)
}
