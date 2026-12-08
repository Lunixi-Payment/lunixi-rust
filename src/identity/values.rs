//! Identity (device and account-linking signals, agent verification and
//! agent mandates) values and the route table (`/api/v1/identity`).

use crate::route_table::Route;
use serde_json::Value;

/// Body of `analyze` / `analyze_sync`; the nested objects are forwarded as given.
pub const IDENTITY_ANALYZE_FIELDS: &[&str] = &[
    "subjectType",
    "subjectId",
    "productContext",
    "integrationMode",
    "customer",
    "device",
    "session",
    "source",
    "account",
    "metadata",
    "paymentId",
];

/// Body of `agents().verify`. The idempotency key travels in the body
/// (`idempotencyKey`), not as an `Idempotency-Key` header.
pub const IDENTITY_AGENT_VERIFY_FIELDS: &[&str] = &[
    "agentProof",
    "surface",
    "idempotencyKey",
    "mandateId",
    "amount",
    "currency",
    "subjectRef",
    "context",
    "consume",
];

/// Body of `agent_mandates().create`.
pub const IDENTITY_AGENT_MANDATE_CREATE_FIELDS: &[&str] = &[
    "subject",
    "agent",
    "limits",
    "scope",
    "validFrom",
    "validUntil",
];

/// Where the agent's request reached you (`surface` of `agents().verify`).
pub const IDENTITY_AGENT_SURFACES: &[&str] = &["api", "mcp"];

/// `context.productContext` of `agents().verify` and `scope.productContexts`
/// of a mandate.
pub const IDENTITY_AGENT_PRODUCT_CONTEXTS: &[&str] = &[
    "live_session",
    "payment_form",
    "hosted_payment_form",
    "kyc",
    "direct_api",
    "manual_review",
    "simulation",
];

/// `agent.classification`. `none` means no agent proof (not "a human");
/// `verification_failed` is an answer, not an error.
pub const IDENTITY_AGENT_CLASSIFICATIONS: &[&str] = &[
    "none",
    "suspected_agent",
    "declared_unverified",
    "verified_agent",
    "verification_failed",
];

/// `agent.mandate.status` in the evidence.
pub const IDENTITY_AGENT_MANDATE_EVIDENCE_STATUSES: &[&str] = &[
    "none",
    "valid",
    "exceeded",
    "expired",
    "revoked",
    "mismatch",
    "not_yet_valid",
];

/// Stored status of a mandate (`status` filter of `agent_mandates().list`).
pub const IDENTITY_AGENT_MANDATE_STATUSES: &[&str] = &["active", "revoked", "exhausted", "expired"];

/// `agent.mandate.reason` and `mandateConsumption.outcome` (besides `allowed`).
pub const IDENTITY_AGENT_MANDATE_REASON_CODES: &[&str] = &[
    "subject_mismatch",
    "revoked",
    "expired",
    "not_yet_valid",
    "exhausted",
    "agent_mismatch",
    "context_not_allowed",
    "recipient_not_allowed",
    "currency_mismatch",
    "per_transaction_limit",
    "count_limit",
    "total_limit",
    "not_found",
];

/// `mandateConsumption.skippedReason`: why the mandate was not debited.
pub const IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS: &[&str] = &[
    "consume_not_requested",
    "mandate_not_provided",
    "agent_not_verified",
    "subject_ref_missing",
    "replay_unprotected",
];

/// Error codes of the agent routes (the `code` of [`Error::Api`](crate::Error::Api)).
pub mod identity_agent_error_code {
    /// The verify body failed validation.
    pub const VERIFY_INVALID_INPUT: &str = "identity.agent_verify.invalid_input";
    /// A proof other than an HTTP message signature (`botTrust`) was sent.
    pub const VERIFY_PROOF_TYPE_UNSUPPORTED: &str = "identity.agent_verify.proof_type_unsupported";
    /// The idempotency key was already used with a different request (409).
    pub const VERIFY_IDEMPOTENCY_CONFLICT: &str = "identity.agent_verify.idempotency_conflict";
    /// The first request with this idempotency key is still running (409).
    pub const VERIFY_IN_PROGRESS: &str = "identity.agent_verify.in_progress";
    /// Verification is temporarily unavailable (503); retry.
    pub const VERIFY_VERIFICATION_UNAVAILABLE: &str =
        "identity.agent_verify.verification_unavailable";
    /// Evidence signing is temporarily unavailable (503); retry.
    pub const VERIFY_SIGNING_UNAVAILABLE: &str = "identity.agent_verify.signing_unavailable";
    /// The idempotency store is temporarily unavailable (503); retry.
    pub const VERIFY_IDEMPOTENCY_UNAVAILABLE: &str =
        "identity.agent_verify.idempotency_unavailable";
    /// Whether the mandate was debited is unknown; retry with the same key.
    pub const VERIFY_CONSUMPTION_UNCERTAIN: &str = "identity.agent_verify.consumption_uncertain";
    /// The merchant's registered domains could not be read (503); retry.
    pub const VERIFY_MERCHANT_DOMAINS_UNAVAILABLE: &str =
        "identity.agent_verify.merchant_domains_unavailable";
    /// The mandate body failed validation.
    pub const MANDATE_INVALID_INPUT: &str = "identity.agent_mandate.invalid_input";
    /// The mandate does not exist or belongs to another merchant.
    pub const MANDATE_NOT_FOUND: &str = "identity.agent_mandate.not_found";
    /// Every code.
    pub const ALL: &[&str] = &[
        VERIFY_INVALID_INPUT,
        VERIFY_PROOF_TYPE_UNSUPPORTED,
        VERIFY_IDEMPOTENCY_CONFLICT,
        VERIFY_IN_PROGRESS,
        VERIFY_VERIFICATION_UNAVAILABLE,
        VERIFY_SIGNING_UNAVAILABLE,
        VERIFY_IDEMPOTENCY_UNAVAILABLE,
        VERIFY_CONSUMPTION_UNCERTAIN,
        VERIFY_MERCHANT_DOMAINS_UNAVAILABLE,
        MANDATE_INVALID_INPUT,
        MANDATE_NOT_FOUND,
    ];
}

/// Every identity route the SDK calls (bearer-only on the gateway). The
/// browser fingerprint SDK uses the publishable key, which is not here. The
/// agent routes accept an API key only (a dashboard session gets 403).
pub const IDENTITY_ROUTES: &[Route] = &[
    Route::new(
        "analyzeSync",
        "POST",
        "/api/v1/identity/live-sessions/analyze-sync",
    )
    .with_body(&[], IDENTITY_ANALYZE_FIELDS),
    Route::new("analyze", "POST", "/api/v1/identity/live-sessions/analyze")
        .with_body(&[], IDENTITY_ANALYZE_FIELDS),
    Route::new(
        "accountLinks",
        "GET",
        "/api/v1/identity/live-sessions/:traceId/account-links",
    ),
    Route::new(
        "getSession",
        "GET",
        "/api/v1/identity/live-sessions/:traceId",
    ),
    Route::new(
        "relatedSessions",
        "GET",
        "/api/v1/identity/live-sessions/:traceId/related-sessions",
    )
    .with_query(&["limit"]),
    Route::new(
        "timeline",
        "GET",
        "/api/v1/identity/live-sessions/:traceId/timeline",
    ),
    Route::new(
        "topSources",
        "GET",
        "/api/v1/identity/live-sessions/top-sources",
    )
    .with_query(&["days", "limit"]),
    Route::new("listSessions", "GET", "/api/v1/identity/live-sessions").with_query(&[
        "fingerprintId",
        "deviceId",
        "paymentId",
        "limit",
    ]),
    Route::new("verifyAgent", "POST", "/api/v1/identity/agents/verify").with_body(
        &["agentProof", "surface", "idempotencyKey"],
        &[
            "mandateId",
            "amount",
            "currency",
            "subjectRef",
            "context",
            "consume",
        ],
    ),
    Route::new(
        "createAgentMandate",
        "POST",
        "/api/v1/identity/agent-mandates",
    )
    .with_body(
        &["subject", "agent", "limits", "validUntil"],
        &["scope", "validFrom"],
    ),
    Route::new(
        "getAgentMandate",
        "GET",
        "/api/v1/identity/agent-mandates/:mandateId",
    ),
    Route::new(
        "listAgentMandates",
        "GET",
        "/api/v1/identity/agent-mandates",
    )
    .with_query(&["limit", "cursor", "status"]),
    Route::new(
        "revokeAgentMandate",
        "POST",
        "/api/v1/identity/agent-mandates/:mandateId/revoke",
    )
    .with_body(&[], &["reason"]),
];

/// `true` when the device of an `account_links` answer is shared by at least
/// `threshold` accounts, counting the current one (`linkedAccounts` excludes
/// it). With 2 (the smallest threshold), a second account on the device
/// trips it.
pub fn is_identity_device_shared(account_links: &Value, threshold: usize) -> bool {
    let linked = account_links
        .get("linkedAccounts")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    linked + 1 >= threshold.max(2)
}

/// The distinct `linkReasons` of an `account_links` answer's sessions
/// (`same_device_cluster`, `same_fingerprint` …), in first-seen order.
pub fn identity_link_reasons(account_links: &Value) -> Vec<String> {
    let mut reasons: Vec<String> = vec![];
    let sessions = account_links
        .get("sessions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    for session in sessions {
        let Some(list) = session.get("linkReasons").and_then(Value::as_array) else {
            continue;
        };
        for reason in list {
            let text = match reason {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            };
            if !reasons.contains(&text) {
                reasons.push(text);
            }
        }
    }
    reasons
}
