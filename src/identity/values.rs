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
    "reserve",
    "reserveTtlSeconds",
    "action",
    "argumentsDigest",
];

/// `context` of `agents().verify`.
pub const IDENTITY_AGENT_VERIFY_CONTEXT_FIELDS: &[&str] = &[
    "toolName",
    "productContext",
    "recipientRef",
    "accountRef",
    "lookbackDays",
    "instrumentRef",
    "institutionRef",
];

/// `agentProof.httpSignature` of `agents().verify`: the agent's signature
/// headers and the request components they cover, forwarded exactly as they
/// reached your server; `contentDigest` is the request's `Content-Digest`
/// header and `bodyDigest` the digest you computed over the body you
/// received.
pub const IDENTITY_AGENT_HTTP_SIGNATURE_FIELDS: &[&str] = &[
    "signature",
    "signatureInput",
    "signatureAgent",
    "method",
    "authority",
    "path",
    "query",
    "contentDigest",
    "bodyDigest",
];

/// Body of `agents().commit_reservation` (the reservation id is in the path).
pub const IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS: &[&str] = &[
    "amount",
    "argumentsDigest",
    "idempotencyKey",
    "confirmation",
];

/// Body of `agents().confirm_reservation` (the reservation id is in the
/// path): the passkey assertion and the idempotency key, both required.
pub const IDENTITY_AGENT_RESERVATION_CONFIRM_FIELDS: &[&str] = &["confirmation", "idempotencyKey"];

/// Body of `agents().release_reservation` (the reservation id is in the path).
pub const IDENTITY_AGENT_RESERVATION_RELEASE_FIELDS: &[&str] = &["idempotencyKey"];

/// Body of `agent_mandates().create`.
pub const IDENTITY_AGENT_MANDATE_CREATE_FIELDS: &[&str] = &[
    "subject",
    "agent",
    "limits",
    "scope",
    "validFrom",
    "validUntil",
    "actions",
    "tools",
    "audience",
    "velocity",
    "confirmationAbove",
    "confirmation",
];

/// `confirmation` of `agent_mandates().create` and
/// `agents().commit_reservation`: the passkey assertion (`type` is
/// `webauthn`; the other values except `challengeId` are base64url).
pub const IDENTITY_AGENT_CONFIRMATION_FIELDS: &[&str] = &[
    "type",
    "challengeId",
    "credentialId",
    "clientDataJSON",
    "authenticatorData",
    "signature",
];

/// Body of `agent_confirmation_keys().register`.
pub const IDENTITY_AGENT_CONFIRMATION_KEY_REGISTER_FIELDS: &[&str] =
    &["subject", "credentialId", "publicKey", "algorithm", "rpId"];

/// `publicKey` (JWK) of `agent_confirmation_keys().register`: public
/// members only.
pub const IDENTITY_AGENT_CONFIRMATION_KEY_PUBLIC_KEY_FIELDS: &[&str] =
    &["kty", "crv", "x", "y", "n", "e", "alg", "use", "kid"];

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
    "action_not_allowed",
    "tool_not_allowed",
    "audience_mismatch",
    "amount_missing",
    "data_scope_not_allowed",
    "instrument_not_allowed",
    "institution_not_allowed",
    "action_per_transaction_limit",
    "action_count_limit",
    "action_total_limit",
    "velocity_amount_limit",
    "velocity_count_limit",
    "confirmation_required",
];

/// `mandateConsumption.skippedReason` and `mandateReservation.skippedReason`:
/// why the mandate was not debited or held.
pub const IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS: &[&str] = &[
    "consume_not_requested",
    "mandate_not_provided",
    "agent_not_verified",
    "subject_ref_missing",
    "replay_unprotected",
];

/// `outcome` of `agents().commit_reservation` / `release_reservation`.
/// With `confirmation_required` (no confirmation sent) and
/// `confirmation_invalid` (the assertion did not verify; the reason is in
/// `confirmationReason`) the hold stays open. `confirmed` is the outcome of
/// `agents().confirm_reservation`: the assertion is recorded and the hold
/// stays `reserved`.
pub const IDENTITY_AGENT_RESERVATION_OUTCOMES: &[&str] = &[
    "committed",
    "released",
    "reservation_expired",
    "reservation_committed",
    "reservation_released",
    "amount_mismatch",
    "arguments_mismatch",
    "confirmation_required",
    "confirmation_invalid",
    "confirmed",
];

/// `reservationStatus` of a reservation (an open reservation past its
/// expiry reads `expired`). The `status` filter of
/// `agent_mandates().list_reservations` takes the first four.
pub const IDENTITY_AGENT_RESERVATION_STATUSES: &[&str] =
    &["reserved", "committed", "released", "expired", "rejected"];

/// `recommendation.decision` of `agents().verify` (and the
/// `recommendation` filter of `agents().list_verifications`). Advice about
/// the agent's call only: it never starts or stops a payment and is not a
/// fraud decision; your own rule still decides.
pub const IDENTITY_AGENT_RECOMMENDATION_DECISIONS: &[&str] =
    &["allow", "deny", "require_confirmation"];

/// The agent policy you choose in the panel (`recommendation.policy`,
/// `agents().get_policy`).
pub const IDENTITY_AGENT_POLICY_PRESETS: &[&str] = &["strict", "balanced", "observe"];

/// `recommendation.reasonCodes` (and `wouldDecideReasonCodes`); with
/// `mandate_refused` the mandate's own reason
/// ([`IDENTITY_AGENT_MANDATE_REASON_CODES`]) is listed too.
pub const IDENTITY_AGENT_RECOMMENDATION_REASON_CODES: &[&str] = &[
    "agent_proof_failed",
    "agent_proof_missing",
    "mandate_not_provided",
    "mandate_refused",
    "confirmation_required",
];

/// Why a confirmation did not verify: `details.reason` of 400
/// `identity.agent_mandate.confirmation_invalid` on create,
/// `confirmationReason` of a commit with `outcome` `confirmation_invalid`.
pub const IDENTITY_AGENT_CONFIRMATION_REASON_CODES: &[&str] = &[
    "challenge_not_found",
    "challenge_used",
    "challenge_expired",
    "challenge_purpose_mismatch",
    "challenge_binding_mismatch",
    "key_not_found",
    "key_revoked",
    "client_data_malformed",
    "client_data_type_mismatch",
    "client_data_challenge_mismatch",
    "origin_not_allowed",
    "authenticator_data_malformed",
    "rp_id_hash_mismatch",
    "user_not_present",
    "user_not_verified",
    "signature_invalid",
    "sign_count_regressed",
];

/// `algorithm` of a confirmation key (WebAuthn COSE ES256 -7, RS256 -257,
/// EdDSA -8).
pub const IDENTITY_AGENT_CONFIRMATION_ALGORITHMS: &[&str] = &["ES256", "RS256", "EdDSA"];

/// `status` of a confirmation key (and the filter of
/// `agent_confirmation_keys().list`).
pub const IDENTITY_AGENT_CONFIRMATION_KEY_STATUSES: &[&str] = &["active", "revoked"];

/// Algorithms of `bodyDigest` and `bodyDigestAlgorithm` of
/// `agents().verify`.
pub const IDENTITY_AGENT_CONTENT_DIGEST_ALGORITHMS: &[&str] = &["sha-256", "sha-512"];

/// `agent.reasonCodes` when the agent's signature covers `content-digest`
/// but the body could not be bound to it.
pub const IDENTITY_AGENT_CONTENT_DIGEST_REASON_CODES: &[&str] = &[
    "signature_content_digest_missing",
    "signature_content_digest_malformed",
    "signature_content_digest_algorithm_unsupported",
    "signature_body_digest_missing",
    "signature_body_digest_malformed",
    "signature_content_digest_algorithm_mismatch",
    "signature_content_digest_mismatch",
];

/// Version of the action catalog below (`actionCatalogVersion` of a mandate
/// with actions).
pub const IDENTITY_AGENT_ACTION_CATALOG_VERSION: u32 = 1;

/// Product families of the action catalog: the part of an action code
/// before the dot.
pub const IDENTITY_AGENT_ACTION_FAMILIES: &[&str] = &[
    "account",
    "transfer",
    "payee",
    "card",
    "payment",
    "wallet",
    "loan",
    "investment",
    "insurance",
    "open_banking",
    "commercial",
    "profile",
    "support",
];

/// Action codes of catalog version 1 (`<family>.<type>`) for `action` of
/// `agents().verify` and `actions[].code` of a mandate. The list is not
/// closed: a well-formed code outside it and `custom:<name>` are accepted
/// too (see [`is_identity_agent_action_code`]).
pub const IDENTITY_AGENT_ACTIONS: &[&str] = &[
    "account.balance_read",
    "account.transactions_read",
    "account.statement_read",
    "account.details_read",
    "account.open",
    "account.close",
    "transfer.internal",
    "transfer.havale",
    "transfer.eft",
    "transfer.fast",
    "transfer.swift",
    "transfer.easy_address",
    "transfer.bulk",
    "payee.add",
    "payee.remove",
    "payee.standing_order_create",
    "payee.auto_payment_create",
    "payee.scheduled_transfer_create",
    "card.virtual_create",
    "card.status_change",
    "card.limit_change",
    "card.usage_settings_change",
    "card.installment",
    "card.cash_advance",
    "card.debt_payment",
    "payment.card",
    "payment.wallet",
    "payment.qr",
    "payment.bill",
    "payment.tax",
    "payment.institution",
    "payment.lottery",
    "payment.donation",
    "wallet.transfer",
    "wallet.withdraw_iban",
    "wallet.top_up",
    "wallet.points_spend",
    "loan.application",
    "loan.offer_read",
    "loan.drawdown",
    "loan.early_repayment",
    "loan.restructure",
    "loan.overdraft_limit_change",
    "investment.time_deposit_open",
    "investment.time_deposit_break",
    "investment.fund_trade",
    "investment.equity_trade",
    "investment.bond_trade",
    "investment.fx_trade",
    "investment.gold_trade",
    "investment.order_cancel",
    "insurance.quote_read",
    "insurance.policy_purchase",
    "insurance.policy_cancel",
    "insurance.pension_contribution_change",
    "open_banking.account_consent_grant",
    "open_banking.payment_consent_grant",
    "open_banking.consent_revoke",
    "commercial.cheque_book_request",
    "commercial.letter_of_guarantee",
    "commercial.collection",
    "commercial.supplier_payment",
    "commercial.payroll_payment",
    "profile.contact_change",
    "profile.credential_change",
    "profile.limit_setting_change",
    "profile.notification_change",
    "support.ticket_create",
    "support.dispute_create",
    "support.document_request",
];

/// `actions[].attributes.nature` of an action outside the catalog.
pub const IDENTITY_AGENT_ACTION_NATURES: &[&str] = &[
    "money_movement",
    "commitment",
    "setting_change",
    "data_read",
];

/// `actions[].attributes.limitForms` of an action outside the catalog.
pub const IDENTITY_AGENT_ACTION_LIMIT_FORMS: &[&str] =
    &["amount", "count", "data_scope", "allow_list"];

/// `actions[].attributes.risk` of an action outside the catalog.
pub const IDENTITY_AGENT_ACTION_RISKS: &[&str] = &["low", "medium", "high"];

/// `true` when `code` is well-formed: `<family>.<type>` (lower case, digits
/// and `_`; family 1-32, type 1-64 characters, each starting with a letter)
/// or `custom:<name>` (1-64 of `a-z 0-9 . _ -`, starting with a letter or
/// digit). A code outside [`IDENTITY_AGENT_ACTIONS`] is well-formed too.
pub fn is_identity_agent_action_code(code: &str) -> bool {
    fn word(part: &str, max: usize) -> bool {
        let bytes = part.as_bytes();
        (1..=max).contains(&bytes.len())
            && bytes[0].is_ascii_lowercase()
            && bytes
                .iter()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
    }
    if let Some(name) = code.strip_prefix("custom:") {
        let bytes = name.as_bytes();
        return (1..=64).contains(&bytes.len())
            && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
            && bytes.iter().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
            });
    }
    code.split_once('.')
        .is_some_and(|(family, kind)| word(family, 32) && word(kind, 64))
}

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
    /// The mandate does not exist or belongs to another merchant (404).
    pub const MANDATE_NOT_FOUND: &str = "identity.agent_mandate.not_found";
    /// Whether the mandate was held is unknown; retry with the same key.
    pub const VERIFY_RESERVATION_UNCERTAIN: &str = "identity.agent_verify.reservation_uncertain";
    /// The reservation does not exist or belongs to another merchant (404).
    pub const RESERVATION_NOT_FOUND: &str = "identity.agent_mandate.reservation_not_found";
    /// The commit or release idempotency key was already used with a
    /// different request (409).
    pub const MANDATE_IDEMPOTENCY_CONFLICT: &str = "identity.agent_mandate.idempotency_conflict";
    /// Your agent policy could not be read (503); retry.
    pub const VERIFY_POLICY_UNAVAILABLE: &str = "identity.agent_verify.policy_unavailable";
    /// The user's confirmation did not verify (400); the reason is in
    /// `details.reason`.
    pub const MANDATE_CONFIRMATION_INVALID: &str = "identity.agent_mandate.confirmation_invalid";
    /// The reservation is not open (409: committed, released or expired);
    /// no challenge is issued.
    pub const RESERVATION_NOT_OPEN: &str = "identity.agent_mandate.reservation_not_open";
    /// The cursor of `agent_mandates().list` / `list_reservations` is
    /// invalid (400).
    pub const MANDATE_INVALID_CURSOR: &str = "identity.agent_mandate.invalid_cursor";
    /// The `status` filter of `agent_mandates().list` / `list_reservations`
    /// is invalid (400).
    pub const MANDATE_INVALID_STATUS_FILTER: &str = "identity.agent_mandate.invalid_status_filter";
    /// The cursor of `agent_confirmation_keys().list` is invalid (400).
    pub const CONFIRMATION_KEY_INVALID_CURSOR: &str =
        "identity.agent_confirmation_key.invalid_cursor";
    /// The `status` filter of `agent_confirmation_keys().list` is invalid
    /// (400).
    pub const CONFIRMATION_KEY_INVALID_STATUS_FILTER: &str =
        "identity.agent_confirmation_key.invalid_status_filter";
    /// The confirmation key body failed validation (400).
    pub const CONFIRMATION_KEY_INVALID_INPUT: &str =
        "identity.agent_confirmation_key.invalid_input";
    /// `rpId` is not one of your registered domains (400).
    pub const CONFIRMATION_KEY_RP_ID_NOT_REGISTERED: &str =
        "identity.agent_confirmation_key.rp_id_not_registered";
    /// This credential is already registered as an active key (409).
    pub const CONFIRMATION_KEY_ALREADY_REGISTERED: &str =
        "identity.agent_confirmation_key.already_registered";
    /// The confirmation key does not exist or belongs to another merchant
    /// (404).
    pub const CONFIRMATION_KEY_NOT_FOUND: &str = "identity.agent_confirmation_key.not_found";
    /// A filter of `agents().list_verifications` is invalid (400).
    pub const VERIFICATION_INVALID_FILTER: &str = "identity.agent_verification.invalid_filter";
    /// The cursor of `agents().list_verifications` is invalid (400).
    pub const VERIFICATION_INVALID_CURSOR: &str = "identity.agent_verification.invalid_cursor";
    /// The verification does not exist or belongs to another merchant (404).
    pub const VERIFICATION_NOT_FOUND: &str = "identity.agent_verification.not_found";
    /// Every code, in the Node SDK's order.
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
        VERIFY_RESERVATION_UNCERTAIN,
        VERIFY_POLICY_UNAVAILABLE,
        MANDATE_INVALID_INPUT,
        MANDATE_NOT_FOUND,
        MANDATE_IDEMPOTENCY_CONFLICT,
        MANDATE_CONFIRMATION_INVALID,
        MANDATE_INVALID_CURSOR,
        MANDATE_INVALID_STATUS_FILTER,
        RESERVATION_NOT_FOUND,
        RESERVATION_NOT_OPEN,
        CONFIRMATION_KEY_INVALID_INPUT,
        CONFIRMATION_KEY_ALREADY_REGISTERED,
        CONFIRMATION_KEY_RP_ID_NOT_REGISTERED,
        CONFIRMATION_KEY_NOT_FOUND,
        CONFIRMATION_KEY_INVALID_CURSOR,
        CONFIRMATION_KEY_INVALID_STATUS_FILTER,
        VERIFICATION_INVALID_FILTER,
        VERIFICATION_INVALID_CURSOR,
        VERIFICATION_NOT_FOUND,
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
            "reserve",
            "reserveTtlSeconds",
            "action",
            "argumentsDigest",
        ],
    ),
    Route::new(
        "commitAgentReservation",
        "POST",
        "/api/v1/identity/agents/reservations/:reservationId/commit",
    )
    .with_body(
        &["idempotencyKey"],
        &["amount", "argumentsDigest", "confirmation"],
    ),
    Route::new(
        "confirmAgentReservation",
        "POST",
        "/api/v1/identity/agents/reservations/:reservationId/confirm",
    )
    .with_body(&["confirmation", "idempotencyKey"], &[]),
    Route::new(
        "releaseAgentReservation",
        "POST",
        "/api/v1/identity/agents/reservations/:reservationId/release",
    )
    .with_body(&["idempotencyKey"], &[]),
    Route::new(
        "createAgentReservationConfirmationChallenge",
        "POST",
        "/api/v1/identity/agents/reservations/:reservationId/confirmation-challenge",
    ),
    Route::new(
        "listAgentVerifications",
        "GET",
        "/api/v1/identity/agents/verifications",
    )
    .with_query(&[
        "limit",
        "cursor",
        "classification",
        "mandateId",
        "action",
        "recommendation",
        "createdFrom",
        "createdTo",
    ]),
    Route::new(
        "getAgentVerification",
        "GET",
        "/api/v1/identity/agents/verifications/:verificationId",
    ),
    Route::new("getAgentPolicy", "GET", "/api/v1/identity/agents/policy"),
    Route::new(
        "createAgentMandate",
        "POST",
        "/api/v1/identity/agent-mandates",
    )
    .with_body(
        &["subject", "agent", "limits", "validUntil"],
        &[
            "scope",
            "validFrom",
            "actions",
            "tools",
            "audience",
            "velocity",
            "confirmationAbove",
            "confirmation",
        ],
    ),
    Route::new(
        "createAgentMandateConfirmationChallenge",
        "POST",
        "/api/v1/identity/agent-mandates/confirmation-challenges",
    )
    .with_body(
        &["subject", "agent", "limits", "validUntil"],
        &[
            "scope",
            "validFrom",
            "actions",
            "tools",
            "audience",
            "velocity",
            "confirmationAbove",
        ],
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
        "listAgentMandateReservations",
        "GET",
        "/api/v1/identity/agent-mandates/:mandateId/reservations",
    )
    .with_query(&["limit", "cursor", "status"]),
    Route::new(
        "revokeAgentMandate",
        "POST",
        "/api/v1/identity/agent-mandates/:mandateId/revoke",
    )
    .with_body(&[], &["reason"]),
    Route::new(
        "registerAgentConfirmationKey",
        "POST",
        "/api/v1/identity/agent-confirmation-keys",
    )
    .with_body(
        &["subject", "credentialId", "publicKey", "algorithm", "rpId"],
        &[],
    ),
    Route::new(
        "listAgentConfirmationKeys",
        "POST",
        "/api/v1/identity/agent-confirmation-keys/query",
    )
    .with_body(&["subject"], &["status", "limit", "cursor"]),
    Route::new(
        "revokeAgentConfirmationKey",
        "POST",
        "/api/v1/identity/agent-confirmation-keys/:keyId/revoke",
    ),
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
