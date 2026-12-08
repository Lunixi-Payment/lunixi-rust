//! User confirmation (passkey), the agent policy recommendation,
//! verification records and the body digest against a local TLS gateway
//! double.
//!
//! Contract source: api-gateway `identity-agent-confirmation-key.controller.ts`,
//! `identity-agent.controller.ts`, `identity-agent-mandate.controller.ts` and
//! their DTOs (`agent-confirmation.dto.ts`,
//! `agent-confirmation-assertion.dto.ts`, `query-agent-verification.dto.ts`,
//! `verify-agent.dto.ts`). Every key, id, credential and reference here is
//! made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway};
use lunixi::{
    Error, IDENTITY_AGENT_CONFIRMATION_ALGORITHMS, IDENTITY_AGENT_CONFIRMATION_KEY_STATUSES,
    IDENTITY_AGENT_CONFIRMATION_REASON_CODES, IDENTITY_AGENT_CONTENT_DIGEST_ALGORITHMS,
    IDENTITY_AGENT_CONTENT_DIGEST_REASON_CODES, IDENTITY_AGENT_MANDATE_CREATE_FIELDS,
    IDENTITY_AGENT_MANDATE_REASON_CODES, IDENTITY_AGENT_POLICY_PRESETS,
    IDENTITY_AGENT_RECOMMENDATION_DECISIONS, IDENTITY_AGENT_RECOMMENDATION_REASON_CODES,
    IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS, IDENTITY_AGENT_RESERVATION_CONFIRM_FIELDS,
    IDENTITY_AGENT_RESERVATION_OUTCOMES, IDENTITY_ROUTES, IdentityAgents,
    identity_agent_error_code,
};
use serde_json::{Value, json};

const MANDATE_ID: &str = "3b2e8f4a-1c5d-4e7f-9a0b-c1d2e3f4a5b6";
const RESERVATION_ID: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";
const KEY_ID: &str = "5f0c3b1e-2a4d-4c6e-8f10-a2b3c4d5e6f7";
const CHALLENGE_ID: &str = "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d";
const VERIFICATION_ID: &str = "agv_0123456789abcdef0123456789abcdef";

fn envelope(data: &Value) -> String {
    json!({"success": true, "data": data}).to_string()
}

fn page(rows: Value, next: Option<&str>) -> String {
    json!({"success": true, "data": rows, "pageInfo": {"hasMore": next.is_some(), "nextCursor": next, "totalCount": null}}).to_string()
}

fn invalid<T: std::fmt::Debug>(result: lunixi::Result<T>, case: &str) -> &'static str {
    match result {
        Err(Error::Invalid(message)) => message,
        other => panic!("{case}: expected Error::Invalid, got {other:?}"),
    }
}

fn assertion() -> Value {
    json!({
        "type": "webauthn",
        "challengeId": CHALLENGE_ID,
        "credentialId": "Y3JlZC10ZXN0LTAx",
        "clientDataJSON": "eyJ0eXBlIjoid2ViYXV0aG4uZ2V0In0",
        "authenticatorData": "AAAAAAAAAAAAAAAAAAAA",
        "signature": "c2lnbmF0dXJlLXRlc3Q",
    })
}

fn jwk() -> Value {
    json!({"kty": "EC", "crv": "P-256", "x": "eC1jb29yZGluYXRlLXRlc3Q", "y": "eS1jb29yZGluYXRlLXRlc3Q"})
}

fn key_request() -> Value {
    json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "credentialId": "Y3JlZC10ZXN0LTAx",
        "publicKey": jwk(),
        "algorithm": "ES256",
        "rpId": "shop.example.com",
    })
}

fn key(status: &str) -> Value {
    json!({
        "id": KEY_ID, "status": status, "subject": {"type": "account", "hash": "h_0a0a0a"},
        "credentialIdHash": "c_0b0b0b", "algorithm": "ES256", "rpId": "shop.example.com",
        "createdBy": "api_key", "createdAt": "2026-12-08T10:00:00.000Z", "lastUsedAt": null, "revokedAt": null,
    })
}

fn mandate_request() -> Value {
    json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "agent": {"issuerId": "agent.example"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"},
        "confirmationAbove": "0",
        "validUntil": "2027-01-08T00:00:00Z",
    })
}

fn challenge(purpose: &str) -> Value {
    json!({"challengeId": CHALLENGE_ID, "challenge": "Y2hhbGxlbmdlLXRlc3Q", "purpose": purpose, "expiresAt": "2026-12-08T10:05:00.000Z"})
}

fn step(outcome: &str) -> Value {
    json!({
        "mandateId": MANDATE_ID, "reservationId": RESERVATION_ID, "outcome": outcome,
        "applied": outcome == "committed", "replayed": false,
        "reservationStatus": if outcome == "committed" { "committed" } else { "reserved" },
        "status": "active", "consumedTotal": "12500", "consumedCount": 1, "availableTotal": "187500",
        "confirmationRequired": true, "userConfirmed": outcome == "committed",
    })
}

#[test]
fn new_route_rows_and_value_sets() {
    let route = |name: &str| IDENTITY_ROUTES.iter().find(|r| r.name == name).unwrap();
    let rows = [
        (
            "registerAgentConfirmationKey",
            "POST",
            "/api/v1/identity/agent-confirmation-keys",
        ),
        (
            "listAgentConfirmationKeys",
            "POST",
            "/api/v1/identity/agent-confirmation-keys/query",
        ),
        (
            "revokeAgentConfirmationKey",
            "POST",
            "/api/v1/identity/agent-confirmation-keys/:keyId/revoke",
        ),
        (
            "createAgentMandateConfirmationChallenge",
            "POST",
            "/api/v1/identity/agent-mandates/confirmation-challenges",
        ),
        (
            "listAgentMandateReservations",
            "GET",
            "/api/v1/identity/agent-mandates/:mandateId/reservations",
        ),
        (
            "createAgentReservationConfirmationChallenge",
            "POST",
            "/api/v1/identity/agents/reservations/:reservationId/confirmation-challenge",
        ),
        (
            "listAgentVerifications",
            "GET",
            "/api/v1/identity/agents/verifications",
        ),
        (
            "getAgentVerification",
            "GET",
            "/api/v1/identity/agents/verifications/:verificationId",
        ),
        ("getAgentPolicy", "GET", "/api/v1/identity/agents/policy"),
    ];
    for (name, method, path) in rows {
        assert_eq!(route(name).method, method, "{name}");
        assert_eq!(route(name).path, path, "{name}");
    }
    assert!(IDENTITY_AGENT_MANDATE_CREATE_FIELDS.contains(&"confirmation"));
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS,
        [
            "amount",
            "argumentsDigest",
            "idempotencyKey",
            "confirmation",
            "currency",
            "action",
            "recipientRef",
            "agentKeyId",
        ]
    );
    assert!(
        !route("createAgentMandateConfirmationChallenge")
            .optional
            .contains(&"confirmation")
    );
    assert_eq!(
        IDENTITY_AGENT_RECOMMENDATION_DECISIONS,
        ["allow", "deny", "require_confirmation"]
    );
    assert_eq!(
        IDENTITY_AGENT_POLICY_PRESETS,
        ["strict", "balanced", "observe"]
    );
    assert_eq!(
        IDENTITY_AGENT_CONFIRMATION_ALGORITHMS,
        ["ES256", "RS256", "EdDSA"]
    );
    assert_eq!(
        IDENTITY_AGENT_CONFIRMATION_KEY_STATUSES,
        ["active", "revoked"]
    );
    assert_eq!(
        IDENTITY_AGENT_CONTENT_DIGEST_ALGORITHMS,
        ["sha-256", "sha-512"]
    );
    assert_eq!(IDENTITY_AGENT_CONFIRMATION_REASON_CODES.len(), 17);
    assert_eq!(IDENTITY_AGENT_RECOMMENDATION_REASON_CODES.len(), 9);
    assert_eq!(IDENTITY_AGENT_CONTENT_DIGEST_REASON_CODES.len(), 7);
    assert!(IDENTITY_AGENT_RESERVATION_OUTCOMES.contains(&"confirmation_required"));
    assert!(IDENTITY_AGENT_RESERVATION_OUTCOMES.contains(&"confirmation_invalid"));
    assert!(IDENTITY_AGENT_MANDATE_REASON_CODES.contains(&"confirmation_required"));
    assert_eq!(identity_agent_error_code::ALL.len(), 49);
}

fn key_routes(_: usize, r: &Incoming) -> Reply {
    if r.path.ends_with("/query") {
        return Reply::json(200, &page(json!([key("active")]), Some("cur_test_2")));
    }
    if r.path.ends_with("/revoke") {
        return Reply::json(200, &envelope(&key("revoked")));
    }
    Reply::json(200, &envelope(&key("active")))
}

#[tokio::test]
async fn register_list_and_revoke_confirmation_keys() {
    let (_server, client, seen) = recording_gateway(key_routes, 0).await;
    let keys = client.identity().agent_confirmation_keys();
    let registered = keys.register(&key_request()).await.unwrap();
    assert_eq!(registered["id"], KEY_ID);
    let listed = keys
        .list(&json!({"subject": {"type": "account", "id": "customer-test-42"}, "status": "active", "limit": 20, "cursor": "cur_test_1"}))
        .await
        .unwrap();
    assert_eq!(listed.items.len(), 1);
    assert_eq!(listed.next_cursor.as_deref(), Some("cur_test_2"));
    let revoked = keys.revoke(KEY_ID).await.unwrap();
    assert_eq!(revoked["status"], "revoked");

    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/identity/agent-confirmation-keys");
    assert_eq!(seen[0].body(), key_request());
    assert_eq!(seen[1].method, "POST");
    assert_eq!(
        seen[1].path,
        "/api/v1/identity/agent-confirmation-keys/query"
    );
    assert_eq!(
        seen[1].body(),
        json!({"subject": {"type": "account", "id": "customer-test-42"}, "status": "active", "limit": 20, "cursor": "cur_test_1"})
    );
    assert_eq!(seen[2].method, "POST");
    assert_eq!(
        seen[2].path,
        format!("/api/v1/identity/agent-confirmation-keys/{KEY_ID}/revoke")
    );
}

#[tokio::test]
async fn confirmation_keys_refuse_what_the_gateway_refuses_before_sending() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let keys = client.identity().agent_confirmation_keys();
    let with = |field: &str, value: Value| {
        let mut request = key_request();
        request[field] = value;
        request
    };
    let with_jwk = |member: &str, value: Value| {
        let mut request = key_request();
        request["publicKey"][member] = value;
        request
    };
    assert!(invalid(keys.register(&json!([])).await, "array").contains("must be a JSON object"));
    assert!(
        invalid(
            keys.register(&with("subject", json!({"type": "account", "id": " "})))
                .await,
            "subject"
        )
        .contains("subject.id")
    );
    assert!(
        invalid(
            keys.register(&with("credentialId", json!("not base64url!")))
                .await,
            "credential"
        )
        .contains("credentialId must be base64url")
    );
    assert!(
        invalid(
            keys.register(&with("credentialId", json!("A".repeat(1365))))
                .await,
            "credential length"
        )
        .contains("credentialId must be base64url of at most 1364")
    );
    assert!(
        invalid(
            keys.register(&with("algorithm", json!("PS256"))).await,
            "algorithm"
        )
        .contains("algorithm must be one of")
    );
    assert!(
        invalid(
            keys.register(&with("rpId", json!("a".repeat(254)))).await,
            "rpId"
        )
        .contains("rpId must be a string of at most 253")
    );
    let message = invalid(
        keys.register(&with_jwk("d", json!("cHJpdmF0ZS1tZW1iZXI")))
            .await,
        "private member",
    );
    assert!(message.contains("publicKey does not accept this member"));
    assert!(!message.contains("cHJpdmF0ZS1tZW1iZXI"));
    assert!(
        invalid(keys.register(&with_jwk("kty", json!("oct"))).await, "kty")
            .contains("publicKey.kty must be one of")
    );
    assert!(
        invalid(keys.register(&with_jwk("crv", json!("P-384"))).await, "crv")
            .contains("publicKey.crv must be one of")
    );
    assert!(
        invalid(
            keys.register(&with_jwk("x", json!("A".repeat(701)))).await,
            "x"
        )
        .contains("publicKey.x must be base64url of at most 700")
    );
    let mut rsa = key_request();
    rsa["publicKey"] = json!({"kty": "RSA", "n": "bi1tb2R1bHVz", "e": "AQAB"});
    assert!(
        invalid(keys.register(&rsa).await, "rsa for es256")
            .contains("publicKey does not match algorithm")
    );
    let mut no_y = key_request();
    no_y["publicKey"].as_object_mut().unwrap().remove("y");
    assert!(
        invalid(keys.register(&no_y).await, "no y")
            .contains("publicKey.x and publicKey.y are required for ES256")
    );
    assert!(
        invalid(keys.register(&with_jwk("use", json!("enc"))).await, "use")
            .contains("publicKey.use must be one of")
    );
    assert!(
        invalid(keys.register(&with("rpIds", json!("x"))).await, "unknown")
            .contains("does not accept")
    );
    let subject = json!({"type": "account", "id": "customer-test-42"});
    assert!(
        invalid(
            keys.list(&json!({"subject": subject, "status": "deleted"}))
                .await,
            "status"
        )
        .contains("status must be one of")
    );
    assert!(
        invalid(
            keys.list(&json!({"subject": subject, "limit": 101})).await,
            "limit"
        )
        .contains("limit must be an integer")
    );
    assert!(
        invalid(
            keys.list(&json!({"subject": subject, "cursor": "c".repeat(513)}))
                .await,
            "cursor"
        )
        .contains("cursor must be a string of at most 512")
    );
    assert!(invalid(keys.list(&json!({})).await, "no subject").contains("subject must be"));
    assert!(invalid(keys.revoke("42").await, "key id").contains("keyId must be a UUID"));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_mandate_challenge_is_the_create_body_and_create_carries_the_confirmation() {
    let (_server, client, seen) = recording_gateway(
        |_, r: &Incoming| {
            if r.path.ends_with("/confirmation-challenges") {
                return Reply::json(200, &envelope(&challenge("mandate_create")));
            }
            Reply::json(
                200,
                &envelope(&json!({
                    "id": MANDATE_ID, "status": "active",
                    "subject": {"type": "account", "hash": null},
                    "subjectErasedAt": "2026-12-09T00:00:00.000Z",
                    "userConfirmation": {"method": "passkey", "confirmed": true, "confirmedAt": "2026-12-08T10:01:00.000Z", "credentialIdHash": "c_0b0b0b"},
                    "futureField": 1,
                })),
            )
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let mut request = mandate_request();
    request["confirmation"] = assertion();
    let answer = mandates
        .create_confirmation_challenge(&request)
        .await
        .unwrap();
    assert_eq!(answer["challengeId"], CHALLENGE_ID);
    let created = mandates.create(&request).await.unwrap();
    assert_eq!(created["userConfirmation"]["method"], "passkey");
    assert!(created["subject"]["hash"].is_null());
    assert_eq!(created["futureField"], 1);

    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        "/api/v1/identity/agent-mandates/confirmation-challenges"
    );
    let challenge_body = seen[0].body();
    assert!(challenge_body.get("confirmation").is_none());
    assert_eq!(challenge_body["confirmationAbove"], "0");
    let mut expected = challenge_body.clone();
    expected["confirmation"] = assertion();
    assert_eq!(seen[1].body(), expected);
}

#[tokio::test]
async fn confirmation_refuses_bad_shapes_naming_the_field() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let mandates = client.identity().agent_mandates();
    let with = |field: &str, value: Value| {
        let mut request = mandate_request();
        let mut confirmation = assertion();
        confirmation[field] = value;
        request["confirmation"] = confirmation;
        request
    };
    let cases = [
        (
            with("challengeId", json!("42")),
            "confirmation.challengeId must be a UUID",
        ),
        (
            with("type", json!("password")),
            "confirmation.type must be webauthn",
        ),
        (
            with("type", Value::Null),
            "confirmation.type must be webauthn",
        ),
        (
            with("credentialId", json!("Y3JlZA==")),
            "confirmation.credentialId must be base64url",
        ),
        (
            with("clientDataJSON", json!("A".repeat(4097))),
            "confirmation.clientDataJSON must be base64url of at most 4096",
        ),
        (
            with("authenticatorData", json!("A".repeat(2049))),
            "confirmation.authenticatorData must be base64url of at most 2048",
        ),
        (
            with("signature", json!("A".repeat(1025))),
            "confirmation.signature must be base64url of at most 1024",
        ),
        (
            with("rawId", json!("Y3JlZA")),
            "confirmation does not accept this field",
        ),
    ];
    for (request, expected) in cases {
        let message = invalid(mandates.create(&request).await, expected);
        assert!(message.contains(expected), "{message}");
    }
    let message = invalid(
        mandates
            .create(&with("signature", json!("sig+value/")))
            .await,
        "signature format",
    );
    assert!(message.contains("confirmation.signature"));
    assert!(!message.contains("sig+value/"));
    let mut missing = assertion();
    missing["credentialId"] = Value::Null;
    assert!(
        invalid(
            client
                .identity()
                .agents()
                .commit_reservation(
                    RESERVATION_ID,
                    &json!({"idempotencyKey": "commit-test-0001", "confirmation": missing})
                )
                .await,
            "commit"
        )
        .contains("confirmation.credentialId is required")
    );
    assert!(
        invalid(
            mandates.create_confirmation_challenge(&json!([])).await,
            "challenge"
        )
        .contains("must be a JSON object")
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_reservation_challenge_and_a_commit_with_confirmation() {
    let (_server, client, seen) = recording_gateway(
        |index, r: &Incoming| {
            if r.path.ends_with("/confirmation-challenge") {
                return Reply::json(200, &envelope(&challenge("reservation_commit")));
            }
            if index == 1 {
                return Reply::json(200, &envelope(&step("committed")));
            }
            let mut refused = step("confirmation_invalid");
            refused["confirmationReason"] = json!("challenge_expired");
            Reply::json(
                200,
                &json!({"success": true, "code": "identity.agent_mandate.commit_rejected", "data": refused}).to_string(),
            )
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let answer = agents
        .create_reservation_confirmation_challenge(RESERVATION_ID)
        .await
        .unwrap();
    assert_eq!(answer["purpose"], "reservation_commit");
    let digest = format!("sha256:{}", "0f".repeat(32));
    let committed = agents
        .commit_reservation(
            RESERVATION_ID,
            &json!({"amount": "12500", "argumentsDigest": digest, "idempotencyKey": "commit-test-0001", "confirmation": assertion()}),
        )
        .await
        .unwrap();
    assert_eq!(committed["userConfirmed"], true);
    let refused = agents
        .commit_reservation(
            RESERVATION_ID,
            &json!({"idempotencyKey": "commit-test-0002", "confirmation": assertion()}),
        )
        .await
        .unwrap();
    assert_eq!(refused["outcome"], "confirmation_invalid");
    assert_eq!(refused["confirmationReason"], "challenge_expired");
    assert!(
        invalid(
            agents.create_reservation_confirmation_challenge("42").await,
            "id"
        )
        .contains("reservationId must be a UUID")
    );

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        format!("/api/v1/identity/agents/reservations/{RESERVATION_ID}/confirmation-challenge")
    );
    let body = seen[1].body();
    let fields: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        fields,
        [
            "amount",
            "argumentsDigest",
            "idempotencyKey",
            "confirmation"
        ]
    );
    assert_eq!(body["confirmation"], assertion());
}

#[tokio::test]
async fn list_reservations_of_a_mandate() {
    let hold = json!({
        "id": RESERVATION_ID, "status": "reserved", "releaseReason": null, "action": "transfer.fast",
        "toolName": "create_transfer", "amount": "12500", "currency": "TRY", "confirmationRequired": true,
        "userConfirmed": false, "createdAt": "2026-12-08T10:00:00.000Z", "expiresAt": "2026-12-08T10:05:00.000Z",
        "committedAt": null, "releasedAt": null,
    });
    let rows = json!([hold]);
    let (_server, client, seen) =
        recording_gateway(move |_, _| Reply::json(200, &page(rows.clone(), None)), 0).await;
    let mandates = client.identity().agent_mandates();
    let listed = mandates
        .list_reservations(
            MANDATE_ID,
            &json!({"status": "reserved", "limit": 10, "cursor": "cur_test_1"}),
        )
        .await
        .unwrap();
    assert_eq!(listed.items[0]["status"], "reserved");
    mandates
        .list_reservations(MANDATE_ID, &Value::Null)
        .await
        .unwrap();
    assert!(
        invalid(mandates.list_reservations("42", &Value::Null).await, "id")
            .contains("mandateId must be a UUID")
    );
    assert!(
        invalid(
            mandates
                .list_reservations(MANDATE_ID, &json!({"status": "rejected"}))
                .await,
            "status"
        )
        .contains("status must be one of")
    );
    assert!(
        invalid(
            mandates
                .list_reservations(MANDATE_ID, &json!({"limit": 0}))
                .await,
            "limit"
        )
        .contains("limit must be an integer")
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].method, "GET");
    assert_eq!(
        seen[0].path,
        format!(
            "/api/v1/identity/agent-mandates/{MANDATE_ID}/reservations?limit=10&cursor=cur_test_1&status=reserved"
        )
    );
    assert_eq!(
        seen[1].path,
        format!("/api/v1/identity/agent-mandates/{MANDATE_ID}/reservations")
    );
}

fn record() -> Value {
    json!({
        "verificationId": VERIFICATION_ID, "classification": "verified_agent", "bodyBound": true,
        "bodyDigestAlgorithm": "sha-256",
        "recommendation": {"decision": "deny", "reasonCodes": ["mandate_refused", "total_limit"], "policy": "strict", "policyVersion": 2, "wouldDecide": null, "wouldDecideReasonCodes": null},
        "subjectErased": false,
    })
}

#[tokio::test]
async fn list_and_get_verifications_and_the_policy() {
    let (_server, client, seen) = recording_gateway(
        |_, r: &Incoming| {
            if r.path.starts_with("/api/v1/identity/agents/verifications?") {
                return Reply::json(200, &page(json!([record()]), Some("cur_test_2")));
            }
            if r.path == "/api/v1/identity/agents/policy" {
                return Reply::json(
                    200,
                    &envelope(&json!({"policy": {"preset": "observe", "version": 3, "changedBy": "user-test", "changedAt": "2026-12-08T09:00:00.000Z"}, "history": []})),
                );
            }
            Reply::json(200, &envelope(&record()))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let listed = agents
        .list_verifications(&json!({
            "limit": 5, "classification": "verified_agent", "mandateId": MANDATE_ID, "action": "transfer.fast",
            "recommendation": "deny", "createdFrom": "2026-12-01T00:00:00Z", "createdTo": "2026-12-08T23:59:59Z",
        }))
        .await
        .unwrap();
    assert_eq!(listed.items[0]["verificationId"], VERIFICATION_ID);
    let one = agents.get_verification(VERIFICATION_ID).await.unwrap();
    assert_eq!(one["bodyBound"], true);
    let policy = agents.get_policy().await.unwrap();
    assert_eq!(policy["policy"]["preset"], "observe");

    let cases = [
        (
            agents.get_verification("agv_XYZ").await.map(|_| ()),
            "verificationId has an invalid format",
        ),
        (
            agents
                .list_verifications(&json!({"classification": "human"}))
                .await
                .map(|_| ()),
            "classification must be one of",
        ),
        (
            agents
                .list_verifications(&json!({"recommendation": "review"}))
                .await
                .map(|_| ()),
            "recommendation must be one of",
        ),
        (
            agents
                .list_verifications(&json!({"mandateId": "42"}))
                .await
                .map(|_| ()),
            "mandateId must be a UUID",
        ),
        (
            agents
                .list_verifications(&json!({"action": "Transfer"}))
                .await
                .map(|_| ()),
            "action has an invalid format",
        ),
        (
            agents
                .list_verifications(&json!({"limit": 101}))
                .await
                .map(|_| ()),
            "limit must be an integer",
        ),
        (
            agents
                .list_verifications(&json!({"createdFrom": "yesterday"}))
                .await
                .map(|_| ()),
            "createdFrom must be an ISO 8601",
        ),
        (
            agents
                .list_verifications(
                    &json!({"createdFrom": "2026-12-08T00:00:00Z", "createdTo": "2026-12-01T00:00:00Z"}),
                )
                .await
                .map(|_| ()),
            "createdFrom cannot be after createdTo",
        ),
        (
            agents
                .list_verifications(&json!({"subjectRef": "x"}))
                .await
                .map(|_| ()),
            "do not accept this field",
        ),
    ];
    for (result, expected) in cases {
        assert!(invalid(result, expected).contains(expected), "{expected}");
    }

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].method, "GET");
    assert!(seen[0].path.starts_with(&format!(
        "/api/v1/identity/agents/verifications?limit=5&classification=verified_agent&mandateId={MANDATE_ID}&action=transfer.fast&recommendation=deny&createdFrom=2026-12-01T00"
    )));
    assert_eq!(
        seen[1].path,
        format!("/api/v1/identity/agents/verifications/{VERIFICATION_ID}")
    );
    assert_eq!(seen[2].method, "GET");
    assert_eq!(seen[2].path, "/api/v1/identity/agents/policy");
}

#[tokio::test]
async fn not_found_is_an_api_error_whether_the_status_is_404_or_the_envelope_says_so() {
    let codes = [
        identity_agent_error_code::CONFIRMATION_KEY_NOT_FOUND,
        identity_agent_error_code::MANDATE_NOT_FOUND,
        identity_agent_error_code::RESERVATION_NOT_FOUND,
        identity_agent_error_code::VERIFICATION_NOT_FOUND,
    ];
    for (index, code) in codes.into_iter().enumerate() {
        for status in [404, 200] {
            let body = json!({"success": false, "code": code, "message": "Not found.", "meta": {"statusCode": 404}}).to_string();
            let (_server, client, _seen) =
                recording_gateway(move |_, _| Reply::json(status, &body), 0).await;
            let identity = client.identity();
            let result = match index {
                0 => identity.agent_confirmation_keys().revoke(KEY_ID).await,
                1 => identity
                    .agent_mandates()
                    .list_reservations(MANDATE_ID, &Value::Null)
                    .await
                    .map(|_| Value::Null),
                2 => {
                    identity
                        .agents()
                        .create_reservation_confirmation_challenge(RESERVATION_ID)
                        .await
                }
                _ => identity.agents().get_verification(VERIFICATION_ID).await,
            };
            assert!(
                matches!(&result, Err(Error::Api { status: 404, code: got, .. }) if got == code),
                "{code} {status}: {result:?}"
            );
        }
    }
}

#[tokio::test]
async fn verify_sends_the_body_digests_and_passes_the_new_answer_fields_through() {
    let answer = json!({
        "verificationId": VERIFICATION_ID, "snapshotId": "idsnp_test", "surface": "mcp",
        "agent": {"classification": "verified_agent"}, "bodyBound": true, "bodyDigestAlgorithm": "sha-256",
        "recommendation": {"decision": "require_confirmation", "reasonCodes": ["confirmation_required"], "policy": "balanced", "policyVersion": 1},
        "futureBlock": {"nested": [1, 2]}, "replayed": false,
    });
    let reply = envelope(&answer);
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let digest = IdentityAgents::content_digest(r#"{"hello":"world"}"#);
    let result = client
        .identity()
        .agents()
        .verify(&json!({
            "surface": "mcp",
            "idempotencyKey": "agk_test-0003",
            "agentProof": {"httpSignature": {
                "method": "POST", "authority": "shop.example.com", "path": "/mcp",
                "signature": "sig1=:ZmFrZQ==:", "signatureInput": "sig1=(\"@method\" \"content-digest\")",
                "contentDigest": digest, "bodyDigest": digest,
            }},
        }))
        .await
        .unwrap();
    assert_eq!(result["bodyBound"], true);
    assert_eq!(result["bodyDigestAlgorithm"], "sha-256");
    assert_eq!(result["recommendation"]["decision"], "require_confirmation");
    assert_eq!(result["futureBlock"]["nested"], json!([1, 2]));
    let seen = seen.lock().unwrap();
    let signature = &seen[0].body()["agentProof"]["httpSignature"];
    assert_eq!(signature["contentDigest"], digest);
    assert_eq!(signature["bodyDigest"], digest);
}

#[tokio::test]
async fn verify_refuses_bad_body_digests_naming_the_field() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let request = |member: &str, value: Value| {
        let mut signature =
            json!({"method": "POST", "authority": "shop.example.com", "path": "/mcp"});
        signature[member] = value;
        json!({"surface": "mcp", "idempotencyKey": "agk_test-0004", "agentProof": {"httpSignature": signature}})
    };
    let message = invalid(
        agents
            .verify(&request("bodyDigest", json!("sha=:ZmFrZQ==:")))
            .await,
        "algorithm",
    );
    assert!(message.contains("agentProof.httpSignature.bodyDigest has an invalid format"));
    assert!(!message.contains("ZmFrZQ"));
    for bad in [
        format!("sha-256=:{}:", "A".repeat(160)),
        "sha-256=:k6I5cakU5erL8KjSUVTNownDwccvu5kU1Hxg88toFYg:extra".to_owned(),
        "sha-256=:k6I5cakU5erL8KjSUVTNownDwccvu5kU1Hxg88toFYg===:".to_owned(),
        "sha-256=::".to_owned(),
    ] {
        assert!(
            invalid(
                agents.verify(&request("bodyDigest", json!(bad))).await,
                "bad"
            )
            .contains("bodyDigest")
        );
    }
    assert!(
        invalid(
            agents
                .verify(&request("contentDigest", json!("c".repeat(8193))))
                .await,
            "content digest"
        )
        .contains("agentProof.httpSignature.contentDigest")
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn content_digest_is_sha256_over_the_body_bytes_in_standard_base64() {
    assert_eq!(
        IdentityAgents::content_digest(""),
        "sha-256=:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=:"
    );
    assert_eq!(
        IdentityAgents::content_digest(b""),
        "sha-256=:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=:"
    );
    assert_eq!(
        IdentityAgents::content_digest(r#"{"hello":"world"}"#),
        "sha-256=:k6I5cakU5erL8KjSUVTNownDwccvu5kU1Hxg88toFYg=:"
    );
    assert_eq!(
        IdentityAgents::content_digest(r#"{"hello":"world"}"#),
        IdentityAgents::content_digest(br#"{"hello":"world"}"#)
    );
    assert_eq!(
        IdentityAgents::content_digest("ğ"),
        IdentityAgents::content_digest([0xc4_u8, 0x9f])
    );
}

#[tokio::test]
async fn confirm_reservation_records_the_assertion_and_the_hold_stays_open() {
    let route = |name: &str| IDENTITY_ROUTES.iter().position(|r| r.name == name).unwrap();
    let row = &IDENTITY_ROUTES[route("confirmAgentReservation")];
    assert_eq!(row.method, "POST");
    assert_eq!(
        row.path,
        "/api/v1/identity/agents/reservations/:reservationId/confirm"
    );
    assert_eq!(row.required, ["confirmation", "idempotencyKey"]);
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_CONFIRM_FIELDS,
        ["confirmation", "idempotencyKey"]
    );
    assert_eq!(
        route("commitAgentReservation") + 1,
        route("confirmAgentReservation")
    );
    assert_eq!(
        route("confirmAgentReservation") + 1,
        route("releaseAgentReservation")
    );
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_OUTCOMES.get(9),
        Some(&"confirmed")
    );

    let (_server, client, seen) = recording_gateway(
        |index, _: &Incoming| {
            let mut data = step("confirmed");
            data["reservationStatus"] = json!("reserved");
            data["userConfirmed"] = json!(true);
            data["applied"] = json!(index == 0);
            data["futureField"] = json!({"x": 1});
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let first = agents
        .confirm_reservation(
            RESERVATION_ID,
            &json!({"confirmation": assertion(), "idempotencyKey": "confirm-test-0001"}),
        )
        .await
        .unwrap();
    assert_eq!(first["outcome"], "confirmed");
    assert_eq!(first["reservationStatus"], "reserved");
    assert_eq!(first["userConfirmed"], true);
    assert_eq!(first["futureField"]["x"], 1);
    let again = agents
        .confirm_reservation(
            RESERVATION_ID,
            &json!({"confirmation": assertion(), "idempotencyKey": "confirm-test-0002"}),
        )
        .await
        .unwrap();
    assert_eq!(again["outcome"], "confirmed");
    assert_eq!(again["applied"], false);

    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        format!("/api/v1/identity/agents/reservations/{RESERVATION_ID}/confirm")
    );
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    assert_eq!(
        seen[0].body(),
        json!({"confirmation": assertion(), "idempotencyKey": "confirm-test-0001"})
    );
}

#[tokio::test]
async fn confirm_reservation_refuses_bad_input_naming_the_field() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let valid = json!({"confirmation": assertion(), "idempotencyKey": "confirm-test-0001"});
    assert!(
        invalid(agents.confirm_reservation("42", &valid).await, "id")
            .contains("reservationId must be a UUID")
    );
    let cases = [
        (
            json!({"idempotencyKey": "confirm-test-0001"}),
            "confirmation is required",
        ),
        (
            json!({"confirmation": assertion()}),
            "idempotencyKey is required",
        ),
        (
            json!({"confirmation": assertion(), "idempotencyKey": "short"}),
            "idempotencyKey has an invalid format",
        ),
        (
            json!({"confirmation": assertion(), "idempotencyKey": "confirm-test-0001", "amount": "1"}),
            "does not accept this field",
        ),
    ];
    for (request, expected) in cases {
        let message = invalid(
            agents.confirm_reservation(RESERVATION_ID, &request).await,
            expected,
        );
        assert!(message.contains(expected), "{message}");
    }
    let mut bad = assertion();
    bad["signature"] = json!("sig+value/");
    let message = invalid(
        agents
            .confirm_reservation(
                RESERVATION_ID,
                &json!({"confirmation": bad, "idempotencyKey": "confirm-test-0001"}),
            )
            .await,
        "signature",
    );
    assert!(message.contains("confirmation.signature"));
    assert!(!message.contains("sig+value/"));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn confirm_reservation_not_found_is_an_api_error_with_404() {
    for status in [404, 200] {
        let (_server, client, _seen) = recording_gateway(
            move |_, _| {
                Reply::json(
                    status,
                    r#"{"success":false,"code":"identity.agent_mandate.reservation_not_found","message":"Not found.","meta":{"statusCode":404}}"#,
                )
            },
            0,
        )
        .await;
        let result = client
            .identity()
            .agents()
            .confirm_reservation(
                RESERVATION_ID,
                &json!({"confirmation": assertion(), "idempotencyKey": "confirm-test-0001"}),
            )
            .await;
        assert!(
            matches!(&result, Err(Error::Api { status: 404, code, .. }) if code == identity_agent_error_code::RESERVATION_NOT_FOUND),
            "{status}: {result:?}"
        );
    }
}
