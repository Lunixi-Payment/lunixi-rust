//! Identity (device and account-linking signals, agent verification, agent
//! mandates and agent sessions) values and the route table (`/api/v1/identity`).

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
    "requestNonce",
    "telemetry",
];

/// Longest `requestNonce` of the analysis the gateway accepts.
pub const IDENTITY_REQUEST_NONCE_MAX_LENGTH: usize = 200;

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
    "sessionToken",
    "include",
];

/// Body of `agents().open_session`.
pub const IDENTITY_AGENT_SESSION_OPEN_FIELDS: &[&str] = &[
    "agentProof",
    "surface",
    "mandateId",
    "subjectRef",
    "idempotencyKey",
    "ttlSeconds",
    "idleTimeoutSeconds",
    "context",
];

/// `context` of `agents().open_session`.
pub const IDENTITY_AGENT_SESSION_OPEN_CONTEXT_FIELDS: &[&str] = &["toolName"];

/// Body of `agents().introspect_session`: the token travels in the body,
/// never in the URL.
pub const IDENTITY_AGENT_SESSION_INTROSPECT_FIELDS: &[&str] = &["sessionToken", "agentProof"];

/// Body of `agents().refresh_session` (the session id is in the path).
pub const IDENTITY_AGENT_SESSION_REFRESH_FIELDS: &[&str] = &["idempotencyKey", "ttlSeconds"];

/// Body of `agents().end_session` (the session id is in the path).
pub const IDENTITY_AGENT_SESSION_END_FIELDS: &[&str] = &["endReason"];

/// Stored status of an agent session (the `status` filter of
/// `agent_mandates().list_sessions`). An active session past its expiry or
/// idle timeout reads `expired`.
pub const IDENTITY_AGENT_SESSION_STATUSES: &[&str] = &["active", "ended", "expired"];

/// `session.status` of `agents().introspect_session` and of
/// `agents().verify` with a `sessionToken`: a stored status or `not_found`
/// (an unknown token and another merchant's token get the same answer).
pub const IDENTITY_AGENT_SESSION_LOOKUP_STATUSES: &[&str] =
    &["active", "ended", "expired", "not_found"];

/// `endReason` of a session.
pub const IDENTITY_AGENT_SESSION_END_REASONS: &[&str] = &[
    "logout",
    "mandate_revoked",
    "subject_erased",
    "expired",
    "idle_timeout",
    "ended_by_merchant",
];

/// `endReason` you can send to `agents().end_session` (the others are
/// written by Lunixi).
pub const IDENTITY_AGENT_SESSION_REQUESTED_END_REASONS: &[&str] = &["logout", "ended_by_merchant"];

/// `session.binding`: whether the agent that signed the call opened the
/// session. Present only when the call carried an agent proof and the
/// session was found.
pub const IDENTITY_AGENT_SESSION_BINDINGS: &[&str] = &[
    "matched",
    "issuer_mismatch",
    "key_mismatch",
    "proof_failed",
    "proof_missing",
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
    "currency",
    "action",
    "recipientRef",
    "agentKeyId",
];

/// Body of `agents().create_reservation_confirmation_challenge_with` (the
/// reservation id is in the path; the body is optional).
pub const IDENTITY_AGENT_RESERVATION_CHALLENGE_FIELDS: &[&str] = &["recipientDisplay"];

/// `integrity` of `agent_mandates().create`.
pub const IDENTITY_AGENT_MANDATE_INTEGRITY_FIELDS: &[&str] = &["requireBodyBound"];

/// One `actions[]` entry of `agent_mandates().create`.
pub const IDENTITY_AGENT_MANDATE_ACTION_FIELDS: &[&str] = &[
    "code",
    "attributes",
    "limits",
    "requiresConfirmation",
    "requireBodyBound",
];

/// `context` of a reservation challenge answer (`recipientHash` only when
/// the hold has a recipient).
pub const IDENTITY_AGENT_CONFIRMATION_CONTEXT_FIELDS: &[&str] = &[
    "typ",
    "v",
    "mandateId",
    "reservationId",
    "action",
    "amount",
    "currency",
    "recipientHash",
    "argumentsDigest",
    "agentIssuerId",
    "agentKeyId",
    "expiresAt",
];

/// `statement` of a reservation challenge answer (`recipient` only when you
/// sent `recipientDisplay`).
pub const IDENTITY_AGENT_CONFIRMATION_STATEMENT_FIELDS: &[&str] = &[
    "action",
    "amount",
    "currency",
    "recipient",
    "agentPublisher",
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
    "integrity",
    "delegation",
    "confirmation",
];

/// `delegation` of `agent_mandates().create`.
pub const IDENTITY_AGENT_MANDATE_DELEGATION_FIELDS: &[&str] = &["allowed", "maxDepth"];

/// Body of `agent_mandates().create_delegation` (the parent mandate id is in
/// the path): the create fields without `confirmation`, plus the delegating
/// agent's proof and the idempotency key.
pub const IDENTITY_AGENT_DELEGATION_CREATE_FIELDS: &[&str] = &[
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
    "integrity",
    "delegation",
    "agentProof",
    "idempotencyKey",
];

/// Body of `agent_mandates().revoke_all`: exactly one of `subjectRef` and
/// `issuerId`.
pub const IDENTITY_AGENT_REVOKE_ALL_FIELDS: &[&str] = &["subjectRef", "issuerId", "reason"];

/// Body of `agent_mandates().search`: `subjectRef` (required; your customer
/// id, sent in the body and never in a URL), `status`, `issuerId`, `limit`,
/// `cursor`.
pub const IDENTITY_AGENT_MANDATE_SEARCH_FIELDS: &[&str] =
    &["subjectRef", "status", "issuerId", "limit", "cursor"];

/// Body of `agents().set_emergency_stop`.
pub const IDENTITY_AGENT_EMERGENCY_STOP_FIELDS: &[&str] = &["suspended", "reason"];

/// Body of `agents().add_endpoint_domain`.
pub const IDENTITY_AGENT_ENDPOINT_DOMAIN_FIELDS: &[&str] = &["domain"];

/// `include` of `agents().verify`: `trust` (the trust layers named
/// separately) and `agentHistory` (facts about the publisher at your
/// account).
pub const IDENTITY_AGENT_VERIFY_INCLUDE_VALUES: &[&str] = &["trust", "agentHistory"];

/// `trust.publisher` of `agents().verify`: `verified` means the publisher's
/// signature checked out, not that the agent is trustworthy.
pub const IDENTITY_AGENT_TRUST_PUBLISHER_STATES: &[&str] = &["verified", "unverified", "failed"];

/// `selector` of the answer of `agent_mandates().revoke_all`.
pub const IDENTITY_AGENT_REVOKE_ALL_SELECTORS: &[&str] = &["subject", "issuer"];

/// Known `details.reason` values of 400
/// `identity.agent_mandate.delegation_refused` (`details.field` names the
/// body field). A failed `agentProof` carries the verification reason
/// instead, so the list is not closed.
pub const IDENTITY_AGENT_DELEGATION_REFUSAL_REASONS: &[&str] = &[
    "not_subset",
    "exceeds_parent",
    "looser_than_parent",
    "currency_mismatch",
    "before_parent",
    "after_parent",
    "differs_from_parent",
    "not_allowed",
    "exceeds_max_depth",
    "same_issuer",
    "subject_mismatch",
    "parent_not_active",
    "agent_operations_suspended",
    "issuer_inactive",
    "issuer_not_registered",
    "issuer_mismatch",
    "not_supported",
];

/// `trust.session.status` of `agents().verify` (`not_presented`: no session
/// token sent).
pub const IDENTITY_AGENT_TRUST_SESSION_STATUSES: &[&str] = &[
    "active",
    "ended",
    "expired",
    "not_found",
    "not_presented",
    "not_opened",
];

/// `trust` of a verify answer with `include` `trust`.
pub const IDENTITY_AGENT_TRUST_FIELDS: &[&str] = &[
    "publisher",
    "session",
    "bodyBound",
    "userConfirmed",
    "history",
];

/// `agentHistory` of a verify answer with `include` `agentHistory`.
pub const IDENTITY_AGENT_HISTORY_FIELDS: &[&str] = &[
    "issuerId",
    "firstSeenAt",
    "lastSeenAt",
    "last24h",
    "last30d",
    "windowCapped",
];

/// The answer of `agents().get_issuer_history`.
pub const IDENTITY_AGENT_ISSUER_HISTORY_FIELDS: &[&str] = &[
    "issuerId",
    "firstSeenAt",
    "lastSeenAt",
    "last24h",
    "last30d",
    "windowCapped",
    "keyId",
    "mandateRefusals",
    "invalidConfirmations",
    "sessionsEnded",
    "computedAt",
];

/// `limits` of `agent_mandates().create`.
pub const IDENTITY_AGENT_MANDATE_LIMITS_FIELDS: &[&str] =
    &["perTransactionMax", "totalMax", "currency", "maxCount"];

/// One link (`ancestors[]`, `children[]`) of `agent_mandates().get_chain`.
pub const IDENTITY_AGENT_MANDATE_CHAIN_LINK_FIELDS: &[&str] = &[
    "id",
    "depth",
    "status",
    "agentIssuerId",
    "delegatedByIssuerId",
    "validUntil",
];

/// The answer of `agent_mandates().revoke_all`.
pub const IDENTITY_AGENT_REVOKE_ALL_RESULT_FIELDS: &[&str] = &[
    "selector",
    "mandatesRevoked",
    "alreadyRevoked",
    "reservationsReleased",
    "sessionsEnded",
    "processed",
    "hasMore",
    "batchLimit",
];

/// One entry (`items[]`) of `agents().list_publisher_directory`.
pub const IDENTITY_AGENT_PUBLISHER_DIRECTORY_ENTRY_FIELDS: &[&str] = &[
    "directoryId",
    "displayName",
    "issuerId",
    "signatureAgent",
    "keyDirectoryUrl",
    "status",
    "enabled",
    "issuerStatus",
    "updatedAt",
];

/// `details.reason` of 400 `identity.agent_endpoint_domain.invalid_input`;
/// the SDK refuses the same domains before sending.
pub const IDENTITY_AGENT_ENDPOINT_DOMAIN_REJECTIONS: &[&str] = &[
    "required",
    "too_long",
    "scheme_not_allowed",
    "path_not_allowed",
    "wildcard_not_allowed",
    "userinfo_not_allowed",
    "whitespace_not_allowed",
    "ip_literal_not_allowed",
    "invalid_port",
    "invalid_hostname",
];

/// `status` of a shared publisher directory entry.
pub const IDENTITY_AGENT_PUBLISHER_DIRECTORY_STATUSES: &[&str] = &["listed", "suspended"];

/// `releaseReason` of a released hold; `mandate_revoked`: the mandate (or an
/// ancestor) was revoked.
pub const IDENTITY_AGENT_RESERVATION_RELEASE_REASONS: &[&str] =
    &["requested", "expired", "subject_erased", "mandate_revoked"];

/// The most mandates one `agent_mandates().revoke_all` call handles; repeat
/// while `hasMore` is true.
pub const IDENTITY_AGENT_REVOKE_ALL_BATCH_LIMIT: u32 = 500;

/// The shallowest `delegation.maxDepth` (the root mandate is depth 0).
pub const IDENTITY_AGENT_DELEGATION_MIN_DEPTH: u32 = 1;

/// The deepest delegation chain (`delegation.maxDepth` 1-3; the root mandate
/// is depth 0).
pub const IDENTITY_AGENT_DELEGATION_MAX_DEPTH: u32 = 3;

/// The most agent endpoint domains per account.
pub const IDENTITY_AGENT_ENDPOINT_DOMAIN_MAX: u32 = 50;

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
/// `agent_operations_suspended`: your emergency stop is on;
/// `issuer_inactive`: the agent publisher of the mandate (or of an ancestor)
/// is inactive for your account; `parent_not_active`: an ancestor of a
/// delegated mandate is no longer active; `amount_not_allowed`: a mandate
/// that moves no money was used with an amount.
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
    "body_not_bound",
    "agent_operations_suspended",
    "issuer_inactive",
    "parent_not_active",
    "amount_not_allowed",
];

/// `mandateConsumption.skippedReason` and `mandateReservation.skippedReason`:
/// why the mandate was not debited or held. `session_not_active` /
/// `session_binding_mismatch` come with a `sessionToken`; `session_limit` /
/// `catalog_version_unsupported` are also the `reason` of a session that
/// was not opened.
pub const IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS: &[&str] = &[
    "consume_not_requested",
    "mandate_not_provided",
    "agent_not_verified",
    "subject_ref_missing",
    "replay_unprotected",
    "session_not_active",
    "session_binding_mismatch",
    "session_limit",
    "catalog_version_unsupported",
    "agent_operations_suspended",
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
    "currency_mismatch",
    "action_mismatch",
    "recipient_mismatch",
    "agent_key_mismatch",
    "agent_operations_suspended",
    "issuer_inactive",
    "parent_not_active",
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
    "session_not_active",
    "session_binding_mismatch",
    "body_not_bound",
    "agent_operations_suspended",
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

/// Version of the action catalog below (`actionCatalogVersion` of a
/// mandate). Version 2 added the `auth` family and the `access` nature; a
/// mandate created before version 2 cannot open agent sessions
/// (`catalog_version_unsupported`).
pub const IDENTITY_AGENT_ACTION_CATALOG_VERSION: u32 = 2;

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
    "auth",
];

/// Action codes of catalog version 2 (`<family>.<type>`) for `action` of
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
    "auth.login",
    "auth.token_refresh",
    "auth.logout",
    "auth.signup",
    "auth.password_reset",
    "auth.session_list",
];

/// `actions[].attributes.nature` of an action outside the catalog.
pub const IDENTITY_AGENT_ACTION_NATURES: &[&str] = &[
    "money_movement",
    "commitment",
    "setting_change",
    "data_read",
    "access",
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
    /// 404: the reservation has no transaction receipt (not committed, or
    /// committed before receipts existed); `agents().get_reservation_receipt`.
    pub const RECEIPT_NOT_FOUND: &str = "identity.agent_mandate.receipt_not_found";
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
    /// The agent session request is invalid (400).
    pub const SESSION_INVALID_INPUT: &str = "identity.agent_session.invalid_input";
    /// The agent session request body could not be read (400).
    pub const SESSION_INVALID_PAYLOAD: &str = "identity.agent_session.invalid_payload";
    /// The session token is malformed (400; the token is never echoed).
    pub const SESSION_INVALID_TOKEN: &str = "identity.agent_session.invalid_token";
    /// The agent session does not exist or belongs to another merchant (404).
    pub const SESSION_NOT_FOUND: &str = "identity.agent_session.not_found";
    /// Agent sessions are temporarily unavailable; retry (503).
    pub const SESSION_UNAVAILABLE: &str = "identity.agent_session.unavailable";
    /// The cursor of `agent_mandates().list_sessions` is invalid (400).
    pub const SESSION_INVALID_CURSOR: &str = "identity.agent_session.invalid_cursor";
    /// The `status` filter of `agent_mandates().list_sessions` is invalid (400).
    pub const SESSION_INVALID_STATUS_FILTER: &str = "identity.agent_session.invalid_status_filter";
    /// The delegated mandate breaks a delegation rule (400; `details.field`,
    /// `details.reason`).
    pub const MANDATE_DELEGATION_REFUSED: &str = "identity.agent_mandate.delegation_refused";
    /// The emergency stop request is invalid (400; `reason` is required when
    /// turning it on).
    pub const POLICY_INVALID_INPUT: &str = "identity.agent_policy.invalid_input";
    /// The issuer or key id of `agents().get_issuer_history` is invalid (400).
    pub const HISTORY_INVALID_INPUT: &str = "identity.agent_history.invalid_input";
    /// The agent publisher is not registered for your account (404).
    pub const HISTORY_ISSUER_NOT_FOUND: &str = "identity.agent_history.issuer_not_found";
    /// A publisher registry request (issuer id, directory id) is invalid (400).
    pub const REGISTRY_INVALID_INPUT: &str = "identity.agent_registry.invalid_input";
    /// The agent endpoint domain is invalid (400; `details.reason`).
    pub const ENDPOINT_DOMAIN_INVALID_INPUT: &str = "identity.agent_endpoint_domain.invalid_input";
    /// The account already has the most agent endpoint domains (409).
    pub const ENDPOINT_DOMAIN_LIMIT_REACHED: &str = "identity.agent_endpoint_domain.limit_reached";
    /// The agent endpoint domain does not exist or belongs to another
    /// merchant (404).
    pub const ENDPOINT_DOMAIN_NOT_FOUND: &str = "identity.agent_endpoint_domain.not_found";
    /// The publisher directory id is invalid (400).
    pub const PUBLISHER_DIRECTORY_INVALID_INPUT: &str =
        "identity.agent_publisher_directory.invalid_input";
    /// The publisher directory entry does not exist (404).
    pub const PUBLISHER_DIRECTORY_NOT_FOUND: &str = "identity.agent_publisher_directory.not_found";
    /// The publisher directory entry is not enabled for your account (404).
    pub const PUBLISHER_DIRECTORY_NOT_ENABLED: &str =
        "identity.agent_publisher_directory.not_enabled";
    /// The publisher directory entry is suspended (409).
    pub const PUBLISHER_DIRECTORY_ENTRY_SUSPENDED: &str =
        "identity.agent_publisher_directory.entry_suspended";
    /// The same publisher is registered by hand for your account (409).
    pub const PUBLISHER_DIRECTORY_ISSUER_CONFLICT: &str =
        "identity.agent_publisher_directory.issuer_conflict";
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
        RECEIPT_NOT_FOUND,
        CONFIRMATION_KEY_INVALID_INPUT,
        CONFIRMATION_KEY_ALREADY_REGISTERED,
        CONFIRMATION_KEY_RP_ID_NOT_REGISTERED,
        CONFIRMATION_KEY_NOT_FOUND,
        CONFIRMATION_KEY_INVALID_CURSOR,
        CONFIRMATION_KEY_INVALID_STATUS_FILTER,
        VERIFICATION_INVALID_FILTER,
        VERIFICATION_INVALID_CURSOR,
        VERIFICATION_NOT_FOUND,
        SESSION_INVALID_INPUT,
        SESSION_INVALID_PAYLOAD,
        SESSION_INVALID_TOKEN,
        SESSION_NOT_FOUND,
        SESSION_UNAVAILABLE,
        SESSION_INVALID_CURSOR,
        SESSION_INVALID_STATUS_FILTER,
        MANDATE_DELEGATION_REFUSED,
        POLICY_INVALID_INPUT,
        HISTORY_INVALID_INPUT,
        HISTORY_ISSUER_NOT_FOUND,
        REGISTRY_INVALID_INPUT,
        ENDPOINT_DOMAIN_INVALID_INPUT,
        ENDPOINT_DOMAIN_LIMIT_REACHED,
        ENDPOINT_DOMAIN_NOT_FOUND,
        PUBLISHER_DIRECTORY_INVALID_INPUT,
        PUBLISHER_DIRECTORY_NOT_FOUND,
        PUBLISHER_DIRECTORY_NOT_ENABLED,
        PUBLISHER_DIRECTORY_ENTRY_SUSPENDED,
        PUBLISHER_DIRECTORY_ISSUER_CONFLICT,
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
            "sessionToken",
            "include",
        ],
    ),
    Route::new(
        "commitAgentReservation",
        "POST",
        "/api/v1/identity/agents/reservations/:reservationId/commit",
    )
    .with_body(
        &["idempotencyKey"],
        &[
            "amount",
            "argumentsDigest",
            "confirmation",
            "currency",
            "action",
            "recipientRef",
            "agentKeyId",
        ],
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
    )
    .with_body(&[], IDENTITY_AGENT_RESERVATION_CHALLENGE_FIELDS)
    .with_optional_body(),
    Route::new(
        "getAgentReservationReceipt",
        "GET",
        "/api/v1/identity/agents/reservations/:reservationId/receipt",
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
        "sessionId",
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
        "getAgentEmergencyStop",
        "GET",
        "/api/v1/identity/agents/policy/emergency-stop",
    ),
    Route::new(
        "setAgentEmergencyStop",
        "PUT",
        "/api/v1/identity/agents/policy/emergency-stop",
    )
    .with_body(&["suspended"], &["reason"]),
    Route::new(
        "getAgentIssuerHistory",
        "GET",
        "/api/v1/identity/agents/issuers/:issuerId/history",
    )
    .with_query(&["keyId"]),
    Route::new(
        "listAgentEndpointDomains",
        "GET",
        "/api/v1/identity/agents/endpoint-domains",
    ),
    Route::new(
        "addAgentEndpointDomain",
        "POST",
        "/api/v1/identity/agents/endpoint-domains",
    )
    .with_body(&["domain"], &[]),
    Route::new(
        "removeAgentEndpointDomain",
        "DELETE",
        "/api/v1/identity/agents/endpoint-domains/:domainId",
    ),
    Route::new(
        "listAgentPublisherDirectory",
        "GET",
        "/api/v1/identity/agents/publisher-directory",
    ),
    Route::new(
        "enableAgentPublisherDirectoryEntry",
        "POST",
        "/api/v1/identity/agents/publisher-directory/:directoryId/enable",
    ),
    Route::new(
        "disableAgentPublisherDirectoryEntry",
        "DELETE",
        "/api/v1/identity/agents/publisher-directory/:directoryId",
    ),
    Route::new(
        "openAgentSession",
        "POST",
        "/api/v1/identity/agents/sessions",
    )
    .with_body(
        &[
            "agentProof",
            "surface",
            "mandateId",
            "subjectRef",
            "idempotencyKey",
        ],
        &["ttlSeconds", "idleTimeoutSeconds", "context"],
    ),
    Route::new(
        "introspectAgentSession",
        "POST",
        "/api/v1/identity/agents/sessions/introspect",
    )
    .with_body(&["sessionToken"], &["agentProof"]),
    Route::new(
        "refreshAgentSession",
        "POST",
        "/api/v1/identity/agents/sessions/:sessionId/refresh",
    )
    .with_body(&["idempotencyKey"], &["ttlSeconds"]),
    Route::new(
        "endAgentSession",
        "POST",
        "/api/v1/identity/agents/sessions/:sessionId/end",
    )
    .with_body(&[], &["endReason"]),
    Route::new(
        "createAgentMandate",
        "POST",
        "/api/v1/identity/agent-mandates",
    )
    .with_body(
        &["subject", "agent", "validUntil"],
        &[
            "limits",
            "scope",
            "validFrom",
            "actions",
            "tools",
            "audience",
            "velocity",
            "confirmationAbove",
            "integrity",
            "delegation",
            "confirmation",
        ],
    ),
    Route::new(
        "createAgentMandateConfirmationChallenge",
        "POST",
        "/api/v1/identity/agent-mandates/confirmation-challenges",
    )
    .with_body(
        &["subject", "agent", "validUntil"],
        &[
            "limits",
            "scope",
            "validFrom",
            "actions",
            "tools",
            "audience",
            "velocity",
            "confirmationAbove",
            "integrity",
            "delegation",
        ],
    ),
    Route::new(
        "revokeAllAgentMandates",
        "POST",
        "/api/v1/identity/agent-mandates/revoke-all",
    )
    .with_body(&[], IDENTITY_AGENT_REVOKE_ALL_FIELDS),
    Route::new(
        "searchAgentMandates",
        "POST",
        "/api/v1/identity/agent-mandates/search",
    )
    .with_body(&["subjectRef"], &["status", "issuerId", "limit", "cursor"]),
    Route::new(
        "createAgentMandateDelegation",
        "POST",
        "/api/v1/identity/agent-mandates/:mandateId/delegations",
    )
    .with_body(
        &[
            "subject",
            "agent",
            "validUntil",
            "agentProof",
            "idempotencyKey",
        ],
        &[
            "limits",
            "scope",
            "validFrom",
            "actions",
            "tools",
            "audience",
            "velocity",
            "confirmationAbove",
            "integrity",
            "delegation",
        ],
    ),
    Route::new(
        "getAgentMandateChain",
        "GET",
        "/api/v1/identity/agent-mandates/:mandateId/chain",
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
    .with_query(&["limit", "cursor", "status", "parentMandateId"]),
    Route::new(
        "listAgentMandateReservations",
        "GET",
        "/api/v1/identity/agent-mandates/:mandateId/reservations",
    )
    .with_query(&["limit", "cursor", "status"]),
    Route::new(
        "listAgentMandateSessions",
        "GET",
        "/api/v1/identity/agent-mandates/:mandateId/sessions",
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
