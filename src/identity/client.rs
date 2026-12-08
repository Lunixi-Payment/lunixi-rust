//! `client.identity()`: device and account-linking signals, agent
//! verification and agent sessions (`agents()`), agent mandates
//! (`agent_mandates()`) and user confirmation keys
//! (`agent_confirmation_keys()`).

use super::agent_request::{
    commit_body, confirm_body, confirmation_key_body, confirmation_key_query_body, content_digest,
    create_mandate_body, delegation_body, directory_id as checked_directory_id,
    domain_id as checked_domain_id, emergency_stop_body, end_session_body, endpoint_domain_body,
    introspect_session_body, issuer_history_query, issuer_id as checked_issuer_id,
    key_id as checked_key_id, mandate_challenge_body, mandate_id as checked_mandate_id,
    mandate_list_query, mandate_search_body, open_session_body, refresh_session_body,
    reject_failure, release_body, reservation_challenge_body,
    reservation_id as checked_reservation_id, reservation_list_query, revoke_all_body, revoke_body,
    session_id as checked_session_id, session_list_query,
    verification_id as checked_verification_id, verification_list_query, verify_body,
};
use super::values::{IDENTITY_REQUEST_NONCE_MAX_LENGTH, IDENTITY_ROUTES};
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
/// records what a user allowed an agent to do;
/// [`agent_confirmation_keys`](Identity::agent_confirmation_keys) registers
/// the passkeys that let the user confirm a mandate or a held amount.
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
    /// metadata?, paymentId?, requestNonce?}`. Returns `{traceId,
    /// analysisStatus, riskFlags, reasonCodes, identitySnapshot, …}`.
    ///
    /// Replay protection: the server refuses a synchronous analysis without
    /// `requestNonce` (`identity.analysis.nonce_required`). Without one the
    /// SDK generates a random nonce for the call (32 hex characters); every
    /// attempt of the call sends the same nonce, so a repeat gets the stored
    /// result. Give your own (1-200 characters) to repeat a call yourself; a
    /// nonce reused with a different body is refused
    /// (`identity.analysis.nonce_reuse`).
    pub async fn analyze_sync(&self, request: &Value) -> Result<Value> {
        let body = analyze_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        self.entity("analyzeSync", call).await
    }
    /// Queues the analysis and returns the `traceId` at once; the same body
    /// (`requestNonce` included) as [`IdentityClient::analyze_sync`].
    pub async fn analyze(&self, request: &Value) -> Result<Value> {
        let body = analyze_body(request)?;
        let call = RouteCall {
            body: Some(&body),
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
    /// User confirmation keys (passkeys). The handle borrows the client,
    /// not this facade.
    pub fn agent_confirmation_keys(&self) -> IdentityAgentConfirmationKeys<'a> {
        IdentityAgentConfirmationKeys {
            client: self.client,
        }
    }
}

/// Sends `call` on the identity table and returns `data`, raising an
/// envelope with `success: false` as [`Error::Api`].
async fn agent_entity(client: &Client, name: &str, call: RouteCall<'_>) -> Result<Value> {
    let response = send_route(client, IDENTITY_ROUTES, name, call).await?;
    reject_failure(&response)?;
    Ok(data(&response))
}

/// Same as [`agent_entity`] for a list: the rows and `pageInfo`.
async fn agent_page(client: &Client, name: &str, call: RouteCall<'_>) -> Result<CursorPage> {
    let response = send_route(client, IDENTITY_ROUTES, name, call).await?;
    reject_failure(&response)?;
    Ok(list_page(&response))
}

/// Agent verification without a browser — `POST /api/v1/identity/agents/verify`
/// (`client.identity().agents()`). Call it from your server with your API key.
///
/// The answer is evidence, not an allow / deny decision, and it never starts
/// a payment: your own rule decides. An agent that could not be verified is
/// an answer (`agent.classification` `verification_failed` or `none`), not an
/// error.
///
/// The answer also carries `bodyBound`: true when the verified signature
/// covers `content-digest` and that header matches the `bodyDigest` you
/// computed over the body you received (then `bodyDigestAlgorithm` names the
/// algorithm compared). When you chose an agent policy in the panel it
/// carries `recommendation` (`decision` `allow`, `deny` or
/// `require_confirmation`, `reasonCodes`, `policy`, `policyVersion`; with
/// `observe` also `wouldDecide` and `wouldDecideReasonCodes`). The
/// recommendation is advice about the agent's call: it never starts or
/// stops a payment, is not a fraud decision, and Lunixi does not act on it
/// (a hold made by the call stays held until you release it); your own rule
/// still decides. When a debit or hold is attempted (`consume` / `reserve`),
/// `agent.mandate.userConfirmed` is true when the mandate itself was
/// confirmed with a passkey when it was created (`mandateUserConfirmed` of
/// the debit / hold); that is not a confirmation of this use. Answers may
/// carry fields added later: keep what you do not know.
pub struct IdentityAgents<'a> {
    client: &'a Client,
}

impl IdentityAgents<'_> {
    /// Verifies the agent proof that reached your server and checks
    /// (optionally debits) an agent mandate.
    ///
    /// `request`: `{agentProof: {httpSignature?: {signature, signatureInput,
    /// signatureAgent, method, authority, path, query?, contentDigest?,
    /// bodyDigest?}}, surface: "api" |
    /// "mcp", idempotencyKey, mandateId?, amount?, currency?, subjectRef?,
    /// context?: {toolName?, productContext?, recipientRef?, accountRef?,
    /// lookbackDays?, instrumentRef?, institutionRef?}, consume?, reserve?,
    /// reserveTtlSeconds?, action?, argumentsDigest?}`.
    /// Only an HTTP message signature is accepted as proof;
    /// `agentProof.botTrust` is refused before sending. A missing
    /// `agentProof` is sent as `{}` (classification `none`). `method` is sent
    /// upper-cased. The idempotency key travels in the body (8-128 of
    /// `A-Z a-z 0-9 . _ : -`), not as an `Idempotency-Key` header: send the
    /// same key for a retry of the same request and the first answer comes
    /// back with `replayed: true` (the mandate is not debited twice); the
    /// same key with another request is 409
    /// `identity.agent_verify.idempotency_conflict`. `mandateId` needs
    /// `amount` unless `action` is given (an action that moves no money);
    /// `amount` (canonical minor-unit text) and `currency` go together.
    ///
    /// `reserve: true` holds the amount (or the count) instead of debiting
    /// it: commit the answer's `mandateReservation.reservationId` with
    /// [`commit_reservation`](Self::commit_reservation) once your tool
    /// succeeded, or give it back with
    /// [`release_reservation`](Self::release_reservation); a hold that is
    /// neither is given back when it expires. `reserve` and `consume` cannot
    /// both be true; `reserveTtlSeconds` (10-900, default 300) needs
    /// `reserve: true`. `action` is an action code (`<family>.<type>` from
    /// [`IDENTITY_AGENT_ACTIONS`](crate::IDENTITY_AGENT_ACTIONS) or
    /// `custom:<name>`); `argumentsDigest` comes from
    /// [`arguments_digest`](Self::arguments_digest) and binds the hold to the
    /// exact tool arguments.
    ///
    /// Returns `{verificationId, snapshotId, surface, agent,
    /// mandateConsumption, proof, computedAt, expiresAt, replayed}`; with
    /// `reserve` also `mandateReservation` (`requested`, `performed`,
    /// `skippedReason`, `outcome`, `reservationId`, `expiresAt`,
    /// `reservationStatus`, `replayed`, `status`, `availableTotal`), with
    /// `action` also `action`.
    /// `proof.token` (the signed evidence) is present only when
    /// `proof.verifiable` is true.
    ///
    /// `include` (distinct values of
    /// [`IDENTITY_AGENT_VERIFY_INCLUDE_VALUES`](crate::IDENTITY_AGENT_VERIFY_INCLUDE_VALUES))
    /// adds `trust` (`{publisher, session, bodyBound, userConfirmed,
    /// history}`: the trust layers named separately; "verified" is not
    /// "trusted") and `agentHistory` (`{issuerId, firstSeenAt, lastSeenAt,
    /// last24h, last30d, windowCapped}` or `null`: facts about the publisher
    /// at your account, not a score). A refusal under a delegated mandate
    /// carries `refusedByMandateId`.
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

    async fn reservation_step(
        &self,
        name: &str,
        reservation_id: &str,
        body: &Value,
    ) -> Result<Value> {
        let id = checked_reservation_id(reservation_id)?;
        let call = RouteCall {
            params: &[&id],
            body: Some(body),
            ..RouteCall::default()
        };
        let response = send_route(self.client, IDENTITY_ROUTES, name, call).await?;
        reject_failure(&response)?;
        Ok(data(&response))
    }

    /// Confirms a hold made by [`verify`](Self::verify) with `reserve: true`
    /// once your tool succeeded
    /// (`POST /api/v1/identity/agents/reservations/{reservationId}/commit`).
    ///
    /// `request`: `{amount?, argumentsDigest?, idempotencyKey,
    /// confirmation?, currency?, action?, recipientRef?, agentKeyId?}`: the
    /// amount and the digest the hold was made with (no
    /// amount for an action that moves no money), a key of 8-128 of
    /// `A-Z a-z 0-9 . _ : -`, and the passkey assertion `{type: "webauthn",
    /// challengeId, credentialId, clientDataJSON, authenticatorData,
    /// signature}` (base64url except `type` and `challengeId`) for the
    /// challenge of
    /// [`create_reservation_confirmation_challenge`](Self::create_reservation_confirmation_challenge).
    ///
    /// Returns `{mandateId, reservationId, outcome, applied, replayed,
    /// reservationStatus, status, consumedTotal, consumedCount,
    /// availableTotal, userConfirmed}` (`userConfirmed` is always present: a
    /// verified confirmation is recorded on the hold) and, when they apply,
    /// `confirmationRequired` and `confirmationReason`; `outcome` is `committed` or
    /// why not (`reservation_expired`, `reservation_released`,
    /// `amount_mismatch`, `arguments_mismatch`, `confirmation_required`,
    /// `confirmation_invalid`). With `confirmation_required` or
    /// `confirmation_invalid` the hold stays open: get a new challenge and
    /// commit again.
    ///
    /// `currency`, `action`, `recipientRef` (your recipient reference,
    /// hashed by the server and never stored) and `agentKeyId` (the `keyid`
    /// of the agent call that runs the tool) are compared with the hold only
    /// when given: a mismatch answers `currency_mismatch`, `action_mismatch`,
    /// `recipient_mismatch` or `agent_key_mismatch` and the hold stays open.
    /// A committed hold gets a transaction receipt
    /// ([`get_reservation_receipt`](Self::get_reservation_receipt)). A
    /// reservation that is not found is [`Error::Api`] with status 404 and
    /// code `identity.agent_mandate.reservation_not_found`.
    pub async fn commit_reservation(&self, reservation_id: &str, request: &Value) -> Result<Value> {
        let body = commit_body(request)?;
        self.reservation_step("commitAgentReservation", reservation_id, &body)
            .await
    }

    /// Records the user's passkey confirmation of an open hold before your
    /// tool runs
    /// (`POST /api/v1/identity/agents/reservations/{reservationId}/confirm`).
    /// Lunixi verifies the assertion and keeps it on the hold; the hold stays
    /// `reserved`, keeps its expiry and can still be released. A later
    /// [`commit_reservation`](Self::commit_reservation) then needs no
    /// assertion.
    ///
    /// `request`: `{confirmation: {type: "webauthn", challengeId,
    /// credentialId, clientDataJSON, authenticatorData, signature},
    /// idempotencyKey}`, both required; the challenge comes from
    /// [`create_reservation_confirmation_challenge`](Self::create_reservation_confirmation_challenge).
    ///
    /// Same answer shape as [`commit_reservation`](Self::commit_reservation);
    /// `outcome` is `confirmed`, or why not: `confirmation_invalid` (with
    /// `confirmationReason`), `reservation_expired`, `reservation_committed`,
    /// `reservation_released`. A hold that is already confirmed answers
    /// `confirmed` with `applied: false`. A reservation that is not found is
    /// [`Error::Api`] with status 404 and code
    /// `identity.agent_mandate.reservation_not_found`.
    pub async fn confirm_reservation(
        &self,
        reservation_id: &str,
        request: &Value,
    ) -> Result<Value> {
        let body = confirm_body(request)?;
        self.reservation_step("confirmAgentReservation", reservation_id, &body)
            .await
    }

    /// Gives a hold back when your tool failed or your own rule refused
    /// (`POST /api/v1/identity/agents/reservations/{reservationId}/release`).
    ///
    /// `request`: `{idempotencyKey}`. A committed hold is never reversed
    /// (`outcome` `reservation_committed`, `applied` false); an expired one
    /// was already given back (`reservation_expired`). Same answer shape and
    /// not-found error as [`commit_reservation`](Self::commit_reservation).
    pub async fn release_reservation(
        &self,
        reservation_id: &str,
        request: &Value,
    ) -> Result<Value> {
        let body = release_body(request)?;
        self.reservation_step("releaseAgentReservation", reservation_id, &body)
            .await
    }

    /// [`create_reservation_confirmation_challenge_with`](Self::create_reservation_confirmation_challenge_with)
    /// without a recipient: the statement then has no `recipient`.
    pub async fn create_reservation_confirmation_challenge(
        &self,
        reservation_id: &str,
    ) -> Result<Value> {
        self.create_reservation_confirmation_challenge_with(reservation_id, &Value::Null)
            .await
    }

    /// A single-use challenge (5 minutes, never past the hold's expiry) for
    /// the user's confirmation of an open hold
    /// (`POST /api/v1/identity/agents/reservations/{reservationId}/confirmation-challenge`).
    /// The challenge is derived from the transaction: check the answer with
    /// [`verify_confirmation_challenge`](Self::verify_confirmation_challenge),
    /// show `statement` to the user exactly as returned, and only then run
    /// the passkey prompt on your page with `challenge` (base64url, used as
    /// is). Send the assertion to
    /// [`confirm_reservation`](Self::confirm_reservation) or as
    /// `confirmation` of [`commit_reservation`](Self::commit_reservation).
    ///
    /// `request`: `null` (no body) or `{recipientDisplay?}`: the recipient
    /// as you will show it, masked by you (`"TR** **** **** **** **** **26"`):
    /// at most 128 characters, not blank, no control characters, at most 6
    /// digits; sent as given (the server trims it), returned in
    /// `statement.recipient` and not stored.
    ///
    /// Returns `{challengeId, challenge, purpose: "reservation_commit",
    /// expiresAt, serverNonce, contextDigest, context: {typ, v, mandateId,
    /// reservationId, action, amount, currency, recipientHash?,
    /// argumentsDigest, agentIssuerId, agentKeyId, expiresAt}, statement:
    /// {action, amount, currency, recipient?, agentPublisher}}`. A
    /// reservation that is not found is [`Error::Api`] with status 404 and
    /// code `identity.agent_mandate.reservation_not_found`; one that is no
    /// longer open, 409 `identity.agent_mandate.reservation_not_open`.
    pub async fn create_reservation_confirmation_challenge_with(
        &self,
        reservation_id: &str,
        request: &Value,
    ) -> Result<Value> {
        let id = checked_reservation_id(reservation_id)?;
        let body = reservation_challenge_body(request)?;
        let call = RouteCall {
            params: &[&id],
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(
            self.client,
            "createAgentReservationConfirmationChallenge",
            call,
        )
        .await
    }

    /// The transaction receipt of a committed hold
    /// (`GET /api/v1/identity/agents/reservations/{reservationId}/receipt`):
    /// `{reservationId, mandateId, receipt, receiptDigest, signingAlg,
    /// verifiable, receiptJws?, signingKid?, createdAt, subjectErasedAt?}`.
    /// `receipt` holds the agent verification (`verificationId`,
    /// `bodyBound`, the signature digest), the hold, the user's confirmation
    /// (credential hash, challenge, context and statement digests) and the
    /// commit time; it is `null` after the customer's data was erased.
    /// `receiptDigest` is the SHA-256 of its canonical JSON; `receiptJws` and
    /// `signingKid` are present only when `verifiable` (asymmetric
    /// signature). A reservation that is not found is [`Error::Api`] with
    /// status 404 and code `identity.agent_mandate.reservation_not_found`;
    /// one without a receipt (not committed), 404
    /// `identity.agent_mandate.receipt_not_found`.
    pub async fn get_reservation_receipt(&self, reservation_id: &str) -> Result<Value> {
        let id = checked_reservation_id(reservation_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(self.client, "getAgentReservationReceipt", call).await
    }

    /// The durable record of every agent verification, newest first
    /// (keyset). Filters: `limit` (1-100), `cursor` (send `next_cursor` back
    /// unchanged), `classification`, `mandateId`, `action`, `recommendation`
    /// (`allow`, `deny`, `require_confirmation`), `createdFrom`, `createdTo`
    /// (RFC 3339 text).
    ///
    /// A record carries `verificationId`, `snapshotId`, `surface`,
    /// `createdAt`, `computedAt`, `classification`, `declaredBy`,
    /// `verificationOutcome`, `verificationPath`, `agent`, `reasonCodes`,
    /// `proofPresent`, `signatureVerified`, `replayProtected`, `bodyBound`,
    /// `bodyDigestAlgorithm`, `toolName`, `productContext`, `action`,
    /// `argumentsDigest`, `amount`, `currency`, `mandate`, `consumption`,
    /// `reservation`, `recommendation` (`null` without a policy) and
    /// `subjectErased`. No signature, customer reference or body is kept.
    pub async fn list_verifications(&self, filters: &Value) -> Result<CursorPage> {
        let query = verification_list_query(filters)?;
        let call = RouteCall {
            query: Some(&query),
            ..RouteCall::default()
        };
        agent_page(self.client, "listAgentVerifications", call).await
    }

    /// One verification record (see
    /// [`list_verifications`](Self::list_verifications)); `verification_id`
    /// is `verificationId` of a verify answer (`agv_` and 32 lowercase hex).
    /// A record that is not found is [`Error::Api`] with status 404 and code
    /// `identity.agent_verification.not_found`.
    pub async fn get_verification(&self, verification_id: &str) -> Result<Value> {
        let id = checked_verification_id(verification_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(self.client, "getAgentVerification", call).await
    }

    /// The agent policy chosen in the panel and its recent changes:
    /// `{policy: {preset, version, changedBy, changedAt} | null, history}`
    /// (newest first). Without a chosen policy verify answers carry no
    /// recommendation. Read only: the policy is changed in the panel.
    pub async fn get_policy(&self) -> Result<Value> {
        agent_entity(self.client, "getAgentPolicy", RouteCall::default()).await
    }

    /// The agent emergency stop
    /// (`GET /api/v1/identity/agents/policy/emergency-stop`): `{suspended,
    /// version, changedBy, changedAt, reason, history}` (the last change;
    /// `null` when never changed; `history` newest first).
    pub async fn get_emergency_stop(&self) -> Result<Value> {
        agent_entity(self.client, "getAgentEmergencyStop", RouteCall::default()).await
    }

    /// Turns the agent emergency stop on or off
    /// (`PUT /api/v1/identity/agents/policy/emergency-stop`).
    ///
    /// `request`: `{suspended, reason?}`; `reason` (not blank, at most 256
    /// characters) is required when `suspended` is true. While the stop is
    /// on, no agent debit, hold, confirmation, commit, session opening or
    /// session refresh happens (reason `agent_operations_suspended`);
    /// [`verify`](Self::verify) still returns evidence and, with an agent
    /// policy, recommends `deny`. Ending sessions, revoking mandates and
    /// releasing holds keep working. Setting the current state again changes
    /// nothing (`changed: false`). Returns `{changed, suspended, version,
    /// changedBy, changedAt, reason, history}`.
    pub async fn set_emergency_stop(&self, request: &Value) -> Result<Value> {
        let body = emergency_stop_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "setAgentEmergencyStop", call).await
    }

    /// Facts about one agent publisher registered for your account
    /// (`GET /api/v1/identity/agents/issuers/{issuerId}/history`; the issuer
    /// id is percent-encoded): `{issuerId, keyId, firstSeenAt, lastSeenAt,
    /// last24h, last30d, windowCapped, mandateRefusals, invalidConfirmations,
    /// sessionsEnded, computedAt}`. Facts, not a score. A publisher that is
    /// not registered is [`Error::Api`] with status 404 and code
    /// `identity.agent_history.issuer_not_found`.
    pub async fn get_issuer_history(&self, issuer_id: &str) -> Result<Value> {
        self.get_issuer_history_with(issuer_id, &Value::Null).await
    }

    /// [`get_issuer_history`](Self::get_issuer_history) with options:
    /// `{keyId?}` (one signing key of the publisher).
    pub async fn get_issuer_history_with(&self, issuer_id: &str, options: &Value) -> Result<Value> {
        let id = checked_issuer_id(issuer_id)?;
        let query = issuer_history_query(options)?;
        let call = RouteCall {
            params: &[&id],
            query: Some(&query),
            ..RouteCall::default()
        };
        agent_entity(self.client, "getAgentIssuerHistory", call).await
    }

    /// Your agent endpoint domains
    /// (`GET /api/v1/identity/agents/endpoint-domains`): `{items: [{id,
    /// domain, createdBy, createdAt}], maxItems}`. A verify signature whose
    /// `@authority` is one of them, or one of the origins of your identity
    /// publishable keys, is accepted. Passkey origins are not affected.
    pub async fn list_endpoint_domains(&self) -> Result<Value> {
        agent_entity(
            self.client,
            "listAgentEndpointDomains",
            RouteCall::default(),
        )
        .await
    }

    /// Adds an agent endpoint domain
    /// (`POST /api/v1/identity/agents/endpoint-domains`): `request` is
    /// `{domain}`, a host with an optional port (`mcp.shop.example`,
    /// `api.shop.example:8443`), sent as given. A domain the server would
    /// refuse (scheme, path, wildcard, user info, whitespace, IP address, a
    /// single label) is [`Error::Invalid`] before sending. Adding a
    /// registered domain again changes nothing (`added: false`). At most 50
    /// per account: one more is [`Error::Api`] 409
    /// `identity.agent_endpoint_domain.limit_reached`. Returns `{added,
    /// domain}`.
    pub async fn add_endpoint_domain(&self, request: &Value) -> Result<Value> {
        let body = endpoint_domain_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "addAgentEndpointDomain", call).await
    }

    /// Removes an agent endpoint domain by its `id`
    /// (`DELETE /api/v1/identity/agents/endpoint-domains/{domainId}`); it
    /// takes effect for the next verification. Returns `{removed, domain}`.
    /// Not found is [`Error::Api`] 404
    /// `identity.agent_endpoint_domain.not_found`.
    pub async fn remove_endpoint_domain(&self, domain_id: &str) -> Result<Value> {
        let id = checked_domain_id(domain_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(self.client, "removeAgentEndpointDomain", call).await
    }

    /// The shared agent publisher directory curated by Lunixi
    /// (`GET /api/v1/identity/agents/publisher-directory`): `{items:
    /// [{directoryId, displayName, issuerId, signatureAgent, keyDirectoryUrl,
    /// status, enabled, issuerStatus, updatedAt}]}`. A suspended entry makes
    /// the publisher inactive for every account that enabled it.
    pub async fn list_publisher_directory(&self) -> Result<Value> {
        agent_entity(
            self.client,
            "listAgentPublisherDirectory",
            RouteCall::default(),
        )
        .await
    }

    /// Registers a directory publisher for your account without manual setup
    /// (`POST /api/v1/identity/agents/publisher-directory/{directoryId}/enable`);
    /// idempotent (`changed: false` when already enabled). Returns `{changed,
    /// entry}`. Unknown: 404 `identity.agent_publisher_directory.not_found`;
    /// suspended: 409 `identity.agent_publisher_directory.entry_suspended`;
    /// registered by hand: 409
    /// `identity.agent_publisher_directory.issuer_conflict`.
    pub async fn enable_publisher_directory_entry(&self, directory_id: &str) -> Result<Value> {
        let id = checked_directory_id(directory_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(self.client, "enableAgentPublisherDirectoryEntry", call).await
    }

    /// Makes a directory publisher inactive for your account
    /// (`DELETE /api/v1/identity/agents/publisher-directory/{directoryId}`).
    /// Returns `{changed, directoryId}`. An entry that is not enabled for
    /// your account is [`Error::Api`] 404
    /// `identity.agent_publisher_directory.not_enabled`.
    pub async fn disable_publisher_directory_entry(&self, directory_id: &str) -> Result<Value> {
        let id = checked_directory_id(directory_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(self.client, "disableAgentPublisherDirectoryEntry", call).await
    }

    /// Opens an agent session (`POST /api/v1/identity/agents/sessions`): the
    /// agent logs in with the user's mandate instead of the user's password.
    ///
    /// `request`: `{agentProof: {httpSignature: {…}}, surface: "api" |
    /// "mcp", mandateId, subjectRef, idempotencyKey, ttlSeconds?,
    /// idleTimeoutSeconds?, context?: {toolName?}}`. The proof is verified as
    /// in [`verify`](Self::verify), the mandate must allow `auth.login` (a
    /// mandate created before action catalog version 2 cannot open
    /// sessions) and one login is debited; the session is bound to the
    /// mandate, the customer and the agent (publisher and signing key).
    /// `ttlSeconds` is 60-86400 (default 900, never past the mandate's
    /// `validUntil`); `idleTimeoutSeconds` 60-3600.
    ///
    /// Returns the evidence of [`verify`](Self::verify) plus `session`:
    /// `{opened: true, id, mandateId, token, tokenReturned, expiresAt,
    /// idleExpiresAt}` or `{opened: false, reason}`. Gate on
    /// `session.opened`, not on the HTTP status. The token is returned once:
    /// keep it on your server (never in a URL or a log); a replay with the
    /// same `idempotencyKey` returns the same session id without `token`
    /// (`tokenReturned: false`, top-level `replayed: true`). At most 10 open
    /// sessions per mandate (`session_limit`). Evidence only: whether to let
    /// the agent in is your decision.
    pub async fn open_session(&self, request: &Value) -> Result<Value> {
        let body = open_session_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "openAgentSession", call).await
    }

    /// Whether a session token is still valid and, with the signature of the
    /// agent's current call, whether that agent opened it
    /// (`POST /api/v1/identity/agents/sessions/introspect`).
    ///
    /// `request`: `{sessionToken, agentProof?}` (`ags_` and 43 base64url
    /// characters). Returns `{session: {status, id?, mandateId?, expiresAt?,
    /// idleExpiresAt?, endReason?, binding?}, recommendation?, checkedAt}`:
    /// `status` is one of
    /// [`IDENTITY_AGENT_SESSION_LOOKUP_STATUSES`](crate::IDENTITY_AGENT_SESSION_LOOKUP_STATUSES),
    /// `binding` (only with `agentProof`) one of
    /// [`IDENTITY_AGENT_SESSION_BINDINGS`](crate::IDENTITY_AGENT_SESSION_BINDINGS).
    /// Allow the call only for `active` (and `matched` when you sent a
    /// proof). An unknown token and another merchant's token both answer
    /// `not_found`. An active session's idle timeout is renewed; an ended or
    /// expired one is never revived. The token travels in the body and never
    /// appears in an error.
    pub async fn introspect_session(&self, request: &Value) -> Result<Value> {
        let body = introspect_session_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "introspectAgentSession", call).await
    }

    /// Extends an active session within the mandate's validity
    /// (`POST /api/v1/identity/agents/sessions/{sessionId}/refresh`); the
    /// token does not change. The mandate must allow `auth.token_refresh`
    /// (one use is debited).
    ///
    /// `request`: `{idempotencyKey, ttlSeconds?}`. Returns `{refreshed,
    /// replayed, reason?, session}` (`reason` when not refreshed:
    /// `session_not_active` or a mandate reason; `session` is the session
    /// view, never the token). A session that is not found is
    /// [`Error::Api`] with status 404.
    pub async fn refresh_session(&self, session_id: &str, request: &Value) -> Result<Value> {
        let id = checked_session_id(session_id)?;
        let body = refresh_session_body(request)?;
        let call = RouteCall {
            params: &[&id],
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "refreshAgentSession", call).await
    }

    /// Ends a session at once
    /// (`POST /api/v1/identity/agents/sessions/{sessionId}/end`).
    ///
    /// `request`: `{endReason?}` (`logout`, the default, or
    /// `ended_by_merchant`); `Value::Null` sends `{}`. Idempotent: an already
    /// ended or expired session answers `ended: false`. Returns `{ended,
    /// session}`. A session that is not found is [`Error::Api`] with status
    /// 404.
    pub async fn end_session(&self, session_id: &str, request: &Value) -> Result<Value> {
        let id = checked_session_id(session_id)?;
        let body = end_session_body(request)?;
        let call = RouteCall {
            params: &[&id],
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "endAgentSession", call).await
    }

    /// The `Content-Digest` (RFC 9530) of a request body, for
    /// `agentProof.httpSignature.bodyDigest` of [`verify`](Self::verify):
    /// `sha-256=:`, the standard base64 (with padding) of the SHA-256 of the
    /// bytes, then `:`. A `&str` is hashed as its UTF-8 bytes; hash the body
    /// exactly as it arrived.
    pub fn content_digest(body: impl AsRef<[u8]>) -> String {
        content_digest(body.as_ref())
    }

    /// The digest of a tool call's arguments for `argumentsDigest` of
    /// [`verify`](Self::verify) and
    /// [`commit_reservation`](Self::commit_reservation): `"sha256:"` and the
    /// lowercase hex SHA-256 of the canonical JSON (RFC 8785, integers only)
    /// of `value`. Object members are sorted by key (UTF-16 order), so the
    /// order you build them in does not matter.
    ///
    /// Numbers are decided by value: a whole `f64` such as `1.0` is the
    /// integer `1`. A fraction, a number beyond ±9007199254740991 (2^53 - 1)
    /// or a non-finite number is [`Error::Invalid`]: pass amounts and
    /// decimals as strings.
    pub fn arguments_digest(value: &Value) -> Result<String> {
        super::arguments_digest::digest(value)
    }

    /// Whether a reservation challenge (the answer of
    /// [`create_reservation_confirmation_challenge_with`](Self::create_reservation_confirmation_challenge_with))
    /// is consistent: `challenge` is `base64url(SHA-256(serverNonce bytes ‖
    /// contextDigest bytes))` of the digest of `context`, and
    /// `contextDigest`, when present, is that digest (the lowercase hex
    /// SHA-256 of the canonical JSON of `context`); both compared in
    /// constant time. Anything malformed, a context whose `typ` is not
    /// `agent_confirmation_context`, whose `v` is not 1 or with a member
    /// other than `v` that is not a string or null, an answer without
    /// `serverNonce` / `context` (a challenge that is not derived) or an
    /// answer that is not a JSON object answers `false`. It does not check
    /// that the context is the transaction you expect: compare `context`
    /// with your own record before showing the statement. No request is
    /// sent.
    pub fn verify_confirmation_challenge(answer: &Value) -> bool {
        super::confirmation_challenge::verify(answer)
    }

    /// `contextDigest` of a confirmation context: the lowercase hex SHA-256
    /// of its canonical JSON. A value that is not a JSON object, or that
    /// canonical JSON cannot encode, is [`Error::Invalid`].
    pub fn confirmation_context_digest(context: &Value) -> Result<String> {
        super::confirmation_challenge::context_digest(context)
    }

    /// The `challenge` derived from a server nonce (base64url of 32 bytes)
    /// and a context digest (64 lowercase hex): `base64url(SHA-256(serverNonce
    /// bytes ‖ contextDigest bytes))` without padding. A malformed input is
    /// [`Error::Invalid`] (the message never carries it).
    pub fn derive_confirmation_challenge(
        server_nonce: &str,
        context_digest: &str,
    ) -> Result<String> {
        super::confirmation_challenge::derive(server_nonce, context_digest)
    }
}

/// Agent mandates — `/api/v1/identity/agent-mandates`
/// (`client.identity().agent_mandates()`).
///
/// `create` also accepts `actions` (1-50: `{code, attributes?: {nature,
/// limitForms, risk, reversible}, limits?: {perTransactionMax, totalMax,
/// maxCount, dataScope: {accountRefs, lookbackDays}, allowList:
/// {recipientRefs, instrumentRefs, institutionRefs}},
/// requiresConfirmation?, requireBodyBound?}`; attributes only for a code
/// outside the catalog), `tools` (1-50 names), `audience`, `velocity` (1-5:
/// `{windowSeconds, maxAmount?, maxCount?}`), `confirmationAbove` (a
/// non-negative minor-unit string, `"0"` allowed) and `integrity:
/// {requireBodyBound}` (a call whose agent signature does not cover the
/// request body is then neither debited nor held: `body_not_bound`; an
/// action's `requireBodyBound` overrides it). The mandate view then
/// returns them, with references as keyed hashes (`accountHashes`,
/// `recipientHashes`, `instrumentHashes`, `institutionHashes`), plus
/// `actionCatalogVersion` and `actionUsage`.
///
/// `delegation: {allowed, maxDepth}` (1-3) lets the mandate's agent create
/// delegated mandates ([`create_delegation`](IdentityAgentMandates::create_delegation));
/// a mandate view then carries `delegation`, and a delegated mandate
/// `parentMandateId`, `rootMandateId`, `depth` and `delegatedByIssuerId`.
/// The money limits may be left out only when `actions` lists catalog codes
/// alone (no `custom:` or unknown code; a no-money mandate), and then
/// `confirmationAbove` and `velocity[].maxAmount` are refused. The server
/// accepts it only when every one of those actions carries no amount; such a
/// mandate refuses a use with an amount (`amount_not_allowed`) and its view
/// has `limits.perTransactionMax`, `totalMax` and `currency` `null`.
///
/// A mandate records what a user allowed an agent to do: for which customer
/// (`subject.id`, stored only as a keyed hash), which agent, the amount
/// limits (minor-unit strings) and the validity window. It is evidence; it
/// does not start or stop a payment. Debiting happens through
/// [`IdentityAgents::verify`] with `consume: true`. Another merchant's
/// mandate answers as not found: [`Error::Api`] with status 404 and code
/// `identity.agent_mandate.not_found`.
///
/// Every mandate carries `userConfirmation` (`method` `none` or `passkey`,
/// `confirmed`, and when confirmed `confirmedAt` and `credentialIdHash`).
/// After the customer's data is erased, `subject.hash` is `null`,
/// `subjectErasedAt` is set and the mandate is revoked.
///
/// A mandate is granted to the publisher's agent (`agent.issuerId`);
/// `create` refuses `agent.actorId` before sending (the server refuses it
/// too). `agent.actorId` may be present in the view of mandates created
/// before this change; such a mandate refuses a call that does not present
/// that actor (`agent_mismatch`).
pub struct IdentityAgentMandates<'a> {
    client: &'a Client,
}

impl IdentityAgentMandates<'_> {
    async fn send(&self, name: &str, call: RouteCall<'_>) -> Result<Value> {
        let response = send_route(self.client, IDENTITY_ROUTES, name, call).await?;
        reject_failure(&response)?;
        Ok(data(&response))
    }

    /// `{subject: {type: "account", id}, agent: {issuerId},
    /// limits: {perTransactionMax, totalMax, currency, maxCount?},
    /// scope?: {productContexts?, recipientRefs?}, validFrom?, validUntil}`
    /// (dates as RFC 3339 text), and `confirmation?` (the passkey assertion
    /// `{type: "webauthn", challengeId, credentialId, clientDataJSON,
    /// authenticatorData, signature}` for the challenge of
    /// [`create_confirmation_challenge`](Self::create_confirmation_challenge);
    /// one that does not verify is 400
    /// `identity.agent_mandate.confirmation_invalid` with `details.reason`).
    /// Returns the mandate; `documentJws` is present only when
    /// `documentVerifiable` is true.
    pub async fn create(&self, request: &Value) -> Result<Value> {
        let body = create_mandate_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        self.send("createAgentMandate", call).await
    }
    /// A single-use challenge (5 minutes) for the user's confirmation of the
    /// mandate you are about to create
    /// (`POST /api/v1/identity/agent-mandates/confirmation-challenges`).
    /// Send the exact request you will create the mandate with; the
    /// confirmation is bound to it (a `confirmation` in the request is not
    /// sent here). Run the passkey prompt on your page with `challenge`
    /// (base64url, used as is), then call [`create`](Self::create) with the
    /// same request and `confirmation`.
    ///
    /// Returns `{challengeId, challenge, purpose: "mandate_create",
    /// expiresAt}`.
    pub async fn create_confirmation_challenge(&self, request: &Value) -> Result<Value> {
        let body = mandate_challenge_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        self.send("createAgentMandateConfirmationChallenge", call)
            .await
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
    /// `exhausted`, `expired`), `parentMandateId` (only the direct delegated
    /// mandates of that mandate).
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
    /// The holds of a mandate, newest first (keyset). Filters: `limit`
    /// (1-100), `cursor` (send `next_cursor` back unchanged), `status`
    /// (`reserved`, `committed`, `released`, `expired`). A hold carries `id`,
    /// `status` (an open hold past its expiry reads `expired`),
    /// `releaseReason`, `action`, `toolName`, `amount`, `currency`,
    /// `confirmationRequired`, `userConfirmed`, `createdAt`, `expiresAt`,
    /// `committedAt`, `releasedAt`. A mandate that is not found is
    /// [`Error::Api`] with status 404 and code
    /// `identity.agent_mandate.not_found`.
    pub async fn list_reservations(&self, mandate_id: &str, filters: &Value) -> Result<CursorPage> {
        let id = checked_mandate_id(mandate_id)?;
        let query = reservation_list_query(filters)?;
        let call = RouteCall {
            params: &[&id],
            query: Some(&query),
            ..RouteCall::default()
        };
        agent_page(self.client, "listAgentMandateReservations", call).await
    }
    /// The agent sessions of a mandate, newest first (keyset). Filters:
    /// `limit` (1-100), `cursor` (send `next_cursor` back unchanged),
    /// `status` (`active`, `ended`, `expired`). A session carries `id`,
    /// `mandateId`, `status`, `endReason`, `agent` (`issuerId`, `keyId`),
    /// `createdAt`, `expiresAt`, `idleExpiresAt`, `lastSeenAt`, `endedAt`,
    /// `endedBy`, `verificationId`, `subjectErased`; never the token. A
    /// mandate that is not found is [`Error::Api`] with status 404 and code
    /// `identity.agent_mandate.not_found`.
    pub async fn list_sessions(&self, mandate_id: &str, filters: &Value) -> Result<CursorPage> {
        let id = checked_mandate_id(mandate_id)?;
        let query = session_list_query(filters)?;
        let call = RouteCall {
            params: &[&id],
            query: Some(&query),
            ..RouteCall::default()
        };
        agent_page(self.client, "listAgentMandateSessions", call).await
    }
    /// Every mandate one customer granted (delegated mandates of the same
    /// customer included), newest first, in the same page shape as
    /// [`list`](Self::list) (`POST /api/v1/identity/agent-mandates/search`).
    ///
    /// `request`: `subjectRef` (required, your customer id; sent in the body,
    /// never in a URL, and not stored by Lunixi), `status?`, `issuerId?`
    /// (one agent publisher), `limit?` (1-100), `cursor?` (send
    /// `next_cursor` back with the same request). A refusal before sending
    /// never contains the customer id. Mandates of an erased customer are not
    /// matched.
    pub async fn search(&self, request: &Value) -> Result<CursorPage> {
        let body = mandate_search_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        let response =
            send_route(self.client, IDENTITY_ROUTES, "searchAgentMandates", call).await?;
        reject_failure(&response)?;
        Ok(list_page(&response))
    }
    /// Revokes every mandate of one customer (`subjectRef`) or of one agent
    /// publisher (`issuerId`)
    /// (`POST /api/v1/identity/agent-mandates/revoke-all`).
    ///
    /// `request`: exactly one of `subjectRef` and `issuerId`, and `reason?`.
    /// Each mandate is revoked like [`revoke`](Self::revoke): its open holds
    /// are released (`releaseReason` `mandate_revoked`), its agent sessions
    /// end and its delegated mandates are revoked too. At most
    /// [`IDENTITY_AGENT_REVOKE_ALL_BATCH_LIMIT`](crate::IDENTITY_AGENT_REVOKE_ALL_BATCH_LIMIT)
    /// mandates per call: send the same request again while `hasMore` is
    /// true. Returns `{selector, mandatesRevoked, alreadyRevoked,
    /// reservationsReleased, sessionsEnded, processed, hasMore, batchLimit}`.
    /// Idempotent.
    pub async fn revoke_all(&self, request: &Value) -> Result<Value> {
        let body = revoke_all_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        self.send("revokeAllAgentMandates", call).await
    }
    /// Creates a delegated mandate under `mandate_id`
    /// (`POST /api/v1/identity/agent-mandates/{mandateId}/delegations`): the
    /// agent holding the parent mandate lets another publisher's agent
    /// (`agent.issuerId`) act under a narrower mandate.
    ///
    /// `request`: the create fields without `confirmation` (checked as a
    /// create, the no-money rule included; constraints the server inherits
    /// from the parent may be left out), plus `agentProof` (the delegating
    /// agent's `httpSignature`, verified like
    /// [`IdentityAgents::verify`] and replay-protected) and `idempotencyKey`.
    /// The parent must allow delegation; the child must fit inside it (same
    /// customer and currency, scope a subset, limits and validity within the
    /// parent's, depth at most `delegation.maxDepth`). Every use of the child
    /// also counts against every ancestor. Returns the delegated mandate with
    /// `replayed`. A refusal is [`Error::Api`] 400
    /// `identity.agent_mandate.delegation_refused` (`details.field`,
    /// `details.reason`).
    pub async fn create_delegation(&self, mandate_id: &str, request: &Value) -> Result<Value> {
        let id = checked_mandate_id(mandate_id)?;
        let body = delegation_body(request)?;
        let call = RouteCall {
            params: &[&id],
            body: Some(&body),
            ..RouteCall::default()
        };
        self.send("createAgentMandateDelegation", call).await
    }
    /// The delegation chain of a mandate
    /// (`GET /api/v1/identity/agent-mandates/{mandateId}/chain`): `{mandateId,
    /// depth, ancestors, children, childrenHasMore}`; `ancestors` root first,
    /// each link `{id, depth, status, agentIssuerId, delegatedByIssuerId,
    /// validUntil}`.
    pub async fn get_chain(&self, mandate_id: &str) -> Result<Value> {
        let id = checked_mandate_id(mandate_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        self.send("getAgentMandateChain", call).await
    }
    /// Revokes a mandate; revoking a revoked mandate returns it unchanged.
    /// Its open holds are released, its agent sessions end and its delegated
    /// mandates are revoked too. `reason`: at most 256 characters.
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

/// User confirmation keys — `/api/v1/identity/agent-confirmation-keys`
/// (`client.identity().agent_confirmation_keys()`). Call it from your server
/// with your API key.
///
/// The user creates a passkey on your domain (the registration ceremony runs
/// on your page); you register its public key here. Afterwards the user's
/// confirmation of an agent mandate
/// ([`IdentityAgentMandates::create_confirmation_challenge`]) or of a held
/// amount ([`IdentityAgents::create_reservation_confirmation_challenge`]) is
/// verified against it. A key is returned as `id`, `status` (`active`,
/// `revoked`), `subject` (`type`, `hash`), `credentialIdHash`, `algorithm`,
/// `rpId`, `createdBy`, `createdAt`, `lastUsedAt`, `revokedAt`; neither the
/// public key nor the raw credential id is returned. After the customer's
/// data is erased, `subject.hash` and `credentialIdHash` are `null` and the
/// key is revoked.
pub struct IdentityAgentConfirmationKeys<'a> {
    client: &'a Client,
}

impl IdentityAgentConfirmationKeys<'_> {
    /// Registers a passkey's public key: `{subject: {type: "account", id},
    /// credentialId, publicKey, algorithm, rpId}`. `credentialId` is the
    /// base64url `rawId` (at most 1364 characters); `publicKey` a public JWK
    /// (`kty` `EC`, `RSA` or `OKP` and the members of
    /// [`IDENTITY_AGENT_CONFIRMATION_KEY_PUBLIC_KEY_FIELDS`](crate::IDENTITY_AGENT_CONFIRMATION_KEY_PUBLIC_KEY_FIELDS);
    /// matching the algorithm — ES256 `EC` `P-256` with `x`, `y`; RS256 `RSA`
    /// with `n`, `e`; EdDSA `OKP` `Ed25519` with `x`; a private member is
    /// refused); `algorithm` one of `ES256`, `RS256`,
    /// `EdDSA`; `rpId` one of your registered domains. The gateway answers
    /// 400 `identity.agent_confirmation_key.rp_id_not_registered` for
    /// another domain and 409
    /// `identity.agent_confirmation_key.already_registered` when the
    /// credential is already an active key.
    pub async fn register(&self, request: &Value) -> Result<Value> {
        let body = confirmation_key_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_entity(self.client, "registerAgentConfirmationKey", call).await
    }

    /// One page of a customer's keys, newest first (keyset): `{subject:
    /// {type: "account", id}, status?, limit?, cursor?}`. The customer
    /// travels in the body, not in the URL.
    pub async fn list(&self, request: &Value) -> Result<CursorPage> {
        let body = confirmation_key_query_body(request)?;
        let call = RouteCall {
            body: Some(&body),
            ..RouteCall::default()
        };
        agent_page(self.client, "listAgentConfirmationKeys", call).await
    }

    /// Revokes a key; revoking a revoked key returns it unchanged. A revoked
    /// key verifies nothing. A key that is not found is [`Error::Api`] with
    /// status 404 and code `identity.agent_confirmation_key.not_found`.
    pub async fn revoke(&self, key_id: &str) -> Result<Value> {
        let id = checked_key_id(key_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(self.client, "revokeAgentConfirmationKey", call).await
    }
}

/// The nested signal blocks are objects; `subjectType` and `subjectId` go together.
fn analyze_body(request: &Value) -> Result<Value> {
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
    let nonce = request_nonce(body.get("requestNonce"))?;
    let mut body = body.clone();
    body.insert("requestNonce".to_owned(), Value::String(nonce));
    Ok(Value::Object(body))
}

/// The caller's nonce (checked, never shown in an error) or a new random one
/// (a v4 UUID from the operating system's CSPRNG, 32 hex characters). Runs
/// once per call, before the transport, so a repeated attempt carries the
/// same nonce and the server answers it idempotently.
fn request_nonce(value: Option<&Value>) -> Result<String> {
    match value {
        None | Some(Value::Null) => Ok(uuid::Uuid::new_v4().simple().to_string()),
        Some(Value::String(text))
            if !text.trim().is_empty()
                && text.chars().count() <= IDENTITY_REQUEST_NONCE_MAX_LENGTH =>
        {
            Ok(text.clone())
        }
        Some(_) => Err(Error::Invalid(
            "requestNonce must be a non-blank string of at most 200 characters",
        )),
    }
}
