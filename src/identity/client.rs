//! `client.identity()`: device and account-linking signals, agent
//! verification (`agents()`), agent mandates (`agent_mandates()`) and user
//! confirmation keys (`agent_confirmation_keys()`).

use super::agent_request::{
    commit_body, confirm_body, confirmation_key_body, confirmation_key_query_body, content_digest,
    create_mandate_body, key_id as checked_key_id, mandate_challenge_body,
    mandate_id as checked_mandate_id, mandate_list_query, reject_failure, release_body,
    reservation_id as checked_reservation_id, reservation_list_query, revoke_body,
    verification_id as checked_verification_id, verification_list_query, verify_body,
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
    /// confirmation?}`: the amount and the digest the hold was made with (no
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
    /// commit again. A reservation that is not found is
    /// [`Error::Api`] with status 404 and code
    /// `identity.agent_mandate.reservation_not_found`.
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

    /// A single-use challenge (5 minutes, never past the hold's expiry) for
    /// the user's confirmation of an open hold
    /// (`POST /api/v1/identity/agents/reservations/{reservationId}/confirmation-challenge`).
    /// Run the passkey prompt on your page with `challenge` (base64url, used
    /// as is), then send the assertion as `confirmation` of
    /// [`commit_reservation`](Self::commit_reservation).
    ///
    /// Returns `{challengeId, challenge, purpose: "reservation_commit",
    /// expiresAt}`. A reservation that is not found is [`Error::Api`] with
    /// status 404 and code `identity.agent_mandate.reservation_not_found`;
    /// one that is no longer open, 409
    /// `identity.agent_mandate.reservation_not_open`.
    pub async fn create_reservation_confirmation_challenge(
        &self,
        reservation_id: &str,
    ) -> Result<Value> {
        let id = checked_reservation_id(reservation_id)?;
        let call = RouteCall {
            params: &[&id],
            ..RouteCall::default()
        };
        agent_entity(
            self.client,
            "createAgentReservationConfirmationChallenge",
            call,
        )
        .await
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
}

/// Agent mandates — `/api/v1/identity/agent-mandates`
/// (`client.identity().agent_mandates()`).
///
/// `create` also accepts `actions` (1-50: `{code, attributes?: {nature,
/// limitForms, risk, reversible}, limits?: {perTransactionMax, totalMax,
/// maxCount, dataScope: {accountRefs, lookbackDays}, allowList:
/// {recipientRefs, instrumentRefs, institutionRefs}},
/// requiresConfirmation?}`; attributes only for a code outside the
/// catalog), `tools` (1-50 names), `audience`, `velocity` (1-5:
/// `{windowSeconds, maxAmount?, maxCount?}`) and `confirmationAbove` (a
/// non-negative minor-unit string, `"0"` allowed). The mandate view then
/// returns them, with references as keyed hashes (`accountHashes`,
/// `recipientHashes`, `instrumentHashes`, `institutionHashes`), plus
/// `actionCatalogVersion` and `actionUsage`.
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
/// `subjectErasedAt` is set and the mandate is revoked. A mandate limited to
/// one agent actor (`agent.actorId`) refuses a call that does not present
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

    /// `{subject: {type: "account", id}, agent: {issuerId, actorId?},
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
