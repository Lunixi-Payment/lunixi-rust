//! Identity agent verification (`agents().verify`) and agent mandates
//! (`agent_mandates()`) against a local TLS gateway double.
//!
//! Contract source: api-gateway `identity-agent.controller.ts` /
//! `dtos/verify-agent.dto.ts` (POST /api/v1/identity/agents/verify) and
//! `identity-agent-mandate.controller.ts` / `dtos/create-agent-mandate.dto.ts`
//! (/api/v1/identity/agent-mandates). Every key, id, header and reference
//! here is made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway};
use lunixi::{
    Error, IDENTITY_AGENT_ACTION_FAMILIES, IDENTITY_AGENT_ACTIONS,
    IDENTITY_AGENT_MANDATE_REASON_CODES, IDENTITY_AGENT_PRODUCT_CONTEXTS,
    IDENTITY_AGENT_RESERVATION_STATUSES, IDENTITY_AGENT_SURFACES, IDENTITY_ROUTES, IdentityAgents,
    identity_agent_error_code, is_identity_agent_action_code,
};
use serde_json::{Value, json};

const MANDATE_ID: &str = "3b2e8f4a-1c5d-4e7f-9a0b-c1d2e3f4a5b6";

fn signature() -> Value {
    json!({
        "signature": "sig1=:ZmFrZS1zaWduYXR1cmUtZm9yLXRlc3Rz:",
        "signatureInput": "sig1=(\"@method\" \"@authority\" \"@path\" \"signature-agent\");created=1765180800;expires=1765181100;nonce=\"n-test-1\";keyid=\"kid-test\";tag=\"web-bot-auth\"",
        "signatureAgent": "\"https://agent.example\"",
        "method": "post",
        "authority": "shop.example.com",
        "path": "/mcp?session=abc",
    })
}

fn verification() -> Value {
    json!({
        "verificationId": "agv_0123456789abcdef0123456789abcdef",
        "snapshotId": "idsnp_agv_0123456789abcdef0123456789abcdef",
        "surface": "mcp",
        "agent": {
            "classification": "verified_agent",
            "declaredBy": "signature",
            "inputModes": [],
            "humanEvidence": "not_measured",
            "mandate": {"status": "valid", "userConfirmed": false},
            "evidence": [],
            "reasonCodes": [],
            "observations": [],
        },
        "mandateConsumption": {"requested": true, "performed": true, "outcome": "allowed", "replayed": false, "status": "active", "remainingTotal": "187500"},
        "proof": {"verifiable": true, "token": "eyJhbGciOiJFUzI1NiJ9.e30.c2ln", "alg": "ES256", "kid": "kid-es-1"},
        "computedAt": "2026-12-08T10:00:00.000Z",
        "expiresAt": "2026-12-08T10:05:00.000Z",
        "replayed": false,
    })
}

fn mandate(status: &str) -> Value {
    json!({
        "id": MANDATE_ID,
        "status": status,
        "subject": {"type": "account", "hash": "h_0f0f0f"},
        "agent": {"issuerId": "agent.example", "actorId": "assistant-01"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY", "maxCount": 10},
        "scope": {"productContexts": ["direct_api"], "recipientHashes": null},
        "usage": {"consumedTotal": "0", "consumedCount": 0, "remainingTotal": "200000"},
        "validFrom": "2026-12-08T00:00:00.000Z",
        "validUntil": "2027-01-08T00:00:00.000Z",
        "documentVerifiable": false,
        "signingAlg": "HS256",
        "revokedAt": null,
    })
}

fn envelope(data: &Value) -> String {
    json!({"success": true, "data": data}).to_string()
}

fn invalid<T: std::fmt::Debug>(result: lunixi::Result<T>, case: &str) -> &'static str {
    match result {
        Err(Error::Invalid(message)) => message,
        other => panic!("{case}: expected Error::Invalid, got {other:?}"),
    }
}

#[test]
fn route_rows_and_value_sets() {
    let route = |name: &str| IDENTITY_ROUTES.iter().find(|r| r.name == name).unwrap();
    assert_eq!(route("verifyAgent").path, "/api/v1/identity/agents/verify");
    assert_eq!(
        route("verifyAgent").required,
        ["agentProof", "surface", "idempotencyKey"]
    );
    assert!(!route("verifyAgent").idempotency_key);
    assert_eq!(
        route("createAgentMandate").path,
        "/api/v1/identity/agent-mandates"
    );
    assert_eq!(
        route("listAgentMandates").query,
        ["limit", "cursor", "status", "parentMandateId"]
    );
    assert_eq!(route("revokeAgentMandate").optional, ["reason"]);
    assert_eq!(IDENTITY_AGENT_SURFACES, ["api", "mcp"]);
    assert_eq!(IDENTITY_AGENT_PRODUCT_CONTEXTS.len(), 7);
    assert_eq!(
        identity_agent_error_code::MANDATE_NOT_FOUND,
        "identity.agent_mandate.not_found"
    );
    assert_eq!(identity_agent_error_code::ALL.len(), 49);
    assert_eq!(
        route("commitAgentReservation").path,
        "/api/v1/identity/agents/reservations/:reservationId/commit"
    );
    assert_eq!(
        route("releaseAgentReservation").required,
        ["idempotencyKey"]
    );
    assert_eq!(IDENTITY_AGENT_ACTIONS.len(), 76);
    assert_eq!(IDENTITY_AGENT_ACTION_FAMILIES.len(), 14);
    assert_eq!(IDENTITY_AGENT_MANDATE_REASON_CODES.len(), 31);
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_STATUSES,
        ["reserved", "committed", "released", "expired", "rejected"]
    );
    for code in IDENTITY_AGENT_ACTIONS {
        assert!(is_identity_agent_action_code(code), "{code}");
        let family = code.split('.').next().unwrap();
        assert!(IDENTITY_AGENT_ACTION_FAMILIES.contains(&family), "{code}");
    }
    for code in ["custom:gift_card_order", "unlisted.read_only"] {
        assert!(is_identity_agent_action_code(code), "{code}");
    }
    for code in ["Transfer.Fast", "transfer", "custom:", "a.b.c", "1x.y"] {
        assert!(!is_identity_agent_action_code(code), "{code}");
    }
}

#[tokio::test]
async fn verify_sends_signature_mandate_and_context_without_idempotency_header() {
    let (_server, client, seen) = recording_gateway(
        |_, _| {
            Reply::json(
                200,
                &json!({"success": true, "code": "identity.agent_verify.verified", "data": verification()}).to_string(),
            )
        },
        0,
    )
    .await;
    let result = client
        .identity()
        .agents()
        .verify(&json!({
            "agentProof": {"httpSignature": signature()},
            "surface": "mcp",
            "idempotencyKey": "agk_test-0001",
            "mandateId": MANDATE_ID,
            "amount": "12500",
            "currency": "TRY",
            "subjectRef": "customer-test-42",
            "context": {"toolName": "start_payment", "productContext": "direct_api", "recipientRef": "merchant-order-1"},
            "consume": true,
        }))
        .await
        .unwrap();
    assert_eq!(result, verification());
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/identity/agents/verify");
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    let body = seen[0].body();
    assert_eq!(body["idempotencyKey"], "agk_test-0001");
    assert_eq!(body["amount"], json!("12500"));
    assert!(body["amount"].is_string());
    assert_eq!(body["agentProof"]["httpSignature"]["method"], "POST");
    assert_eq!(
        body["agentProof"]["httpSignature"]["path"],
        "/mcp?session=abc"
    );
    assert_eq!(body["consume"], true);
}

#[tokio::test]
async fn verify_without_proof_sends_empty_agent_proof_and_failure_is_an_answer() {
    let mut failed = verification();
    failed["agent"]["classification"] = json!("verification_failed");
    failed["proof"] = json!({"verifiable": false, "alg": "HS256"});
    let reply = envelope(&failed);
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let result = client
        .identity()
        .agents()
        .verify(&json!({"surface": "api", "idempotencyKey": "order-7f3a-0001"}))
        .await
        .unwrap();
    assert_eq!(result["agent"]["classification"], "verification_failed");
    assert_eq!(result["proof"]["verifiable"], false);
    assert!(result["proof"].get("token").is_none());
    assert_eq!(seen.lock().unwrap()[0].body()["agentProof"], json!({}));
}

#[tokio::test]
async fn verify_refuses_what_the_gateway_refuses_before_sending() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let with = |extra: Value| {
        let mut request = json!({"surface": "mcp", "idempotencyKey": "agk_test-0002"});
        for (key, value) in extra.as_object().unwrap() {
            request[key] = value.clone();
        }
        request
    };
    let mut bad_path = signature();
    bad_path["path"] = json!("mcp");
    let cases: Vec<(Value, &str)> = vec![
        (
            with(json!({"agentProof": {"botTrust": {"token": "x"}}})),
            "proof_type_unsupported",
        ),
        (
            with(json!({"surface": "browser"})),
            "surface must be one of api, mcp",
        ),
        (
            with(json!({"idempotencyKey": "short"})),
            "idempotencyKey has an invalid format",
        ),
        (
            with(json!({"mandateId": MANDATE_ID})),
            "amount is required with mandateId",
        ),
        (
            with(json!({"amount": "100"})),
            "amount and currency go together",
        ),
        (
            with(json!({"amount": 125, "currency": "TRY"})),
            "canonical string in minor units",
        ),
        (
            with(json!({"amount": "12.50", "currency": "TRY"})),
            "canonical string in minor units",
        ),
        (
            with(json!({"amount": "100", "currency": "try"})),
            "currency must be",
        ),
        (
            with(json!({"mandateId": "not-a-uuid", "amount": "1", "currency": "TRY"})),
            "mandateId must be a UUID",
        ),
        (
            with(json!({"merchantId": "m_1"})),
            "does not accept this field",
        ),
        (
            with(json!({"context": {"toolName": "bad name"}})),
            "context.toolName",
        ),
        (
            with(json!({"context": {"productContext": "checkout"}})),
            "context.productContext",
        ),
        (
            with(json!({"agentProof": {"httpSignature": bad_path}})),
            "must start with",
        ),
        (with(json!({"consume": "yes"})), "consume must be a boolean"),
    ];
    for (request, expected) in cases {
        let message = invalid(agents.verify(&request).await, expected);
        assert!(message.contains(expected), "{expected}: {message}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn verify_errors_name_the_field_never_the_value() {
    let (_server, client, _seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let secret = "sig1=:c2VjcmV0LXNpZ25hdHVyZQ==:";
    let mut long = signature();
    long["signature"] = json!(secret.repeat(400));
    let message = invalid(
        agents
            .verify(&json!({"surface": "mcp", "idempotencyKey": "agk_test-0003", "agentProof": {"httpSignature": long}}))
            .await,
        "long signature",
    );
    assert!(message.contains("agentProof.httpSignature.signature"));
    assert!(!message.contains(secret));
    let message = invalid(
        agents
            .verify(&json!({"surface": "mcp", "idempotencyKey": "agk_test-0004", "subjectRef": " customer-with-space "}))
            .await,
        "subjectRef",
    );
    assert!(message.contains("subjectRef"));
    assert!(!message.contains("customer-with-space"));
}

#[tokio::test]
async fn verify_passes_gateway_errors_through() {
    let (_server, client, _seen) = recording_gateway(
        |call, _| {
            if call == 0 {
                Reply::json(
                    409,
                    r#"{"success":false,"code":"identity.agent_verify.idempotency_conflict","message":"Idempotency key was already used with a different request."}"#,
                )
            } else {
                Reply::json(
                    503,
                    r#"{"success":false,"code":"identity.agent_verify.verification_unavailable","message":"Agent verification is temporarily unavailable."}"#,
                )
            }
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let conflict = agents
        .verify(&json!({"surface": "mcp", "idempotencyKey": "agk_test-0005"}))
        .await;
    assert!(
        matches!(&conflict, Err(Error::Api { status: 409, code, .. }) if code == identity_agent_error_code::VERIFY_IDEMPOTENCY_CONFLICT),
        "{conflict:?}"
    );
    let down = agents
        .verify(&json!({"surface": "mcp", "idempotencyKey": "agk_test-0006"}))
        .await;
    assert!(
        matches!(&down, Err(Error::Api { status: 503, code, .. }) if code == identity_agent_error_code::VERIFY_VERIFICATION_UNAVAILABLE),
        "{down:?}"
    );
}

#[tokio::test]
async fn create_sends_the_mandate_with_string_limits() {
    let reply = envelope(&mandate("active"));
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let created = client
        .identity()
        .agent_mandates()
        .create(&json!({
            "subject": {"type": "account", "id": "customer-test-42"},
            "agent": {"issuerId": "agent.example"},
            "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY", "maxCount": 10},
            "scope": {"productContexts": ["direct_api"]},
            "validUntil": "2027-01-08T00:00:00Z",
        }))
        .await
        .unwrap();
    assert_eq!(created["documentVerifiable"], false);
    assert!(created.get("documentJws").is_none());
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/identity/agent-mandates");
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    let body = seen[0].body();
    assert_eq!(
        body["limits"],
        json!({"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY", "maxCount": 10})
    );
    assert_eq!(body["validUntil"], "2027-01-08T00:00:00Z");
    // A mandate is granted to the publisher's agent: only issuerId is sent.
    assert_eq!(body["agent"], json!({"issuerId": "agent.example"}));
    // A mandate created before actors were removed still shows agent.actorId in the view.
    assert_eq!(created["agent"]["actorId"], "assistant-01");
}

#[tokio::test]
async fn create_and_its_challenge_refuse_an_agent_actor_naming_the_field() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let mandates = client.identity().agent_mandates();
    let request = json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "agent": {"issuerId": "agent.example", "actorId": "assistant-secret-01"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"},
        "validUntil": "2027-01-08T00:00:00Z",
    });
    for message in [
        invalid(mandates.create(&request).await, "create"),
        invalid(
            mandates.create_confirmation_challenge(&request).await,
            "challenge",
        ),
    ] {
        assert_eq!(
            message,
            "agent.actorId is not supported: a mandate is granted to the publisher's agent (agent.issuerId)"
        );
        assert!(!message.contains("assistant-secret-01"));
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn create_refuses_bad_limits_and_fields_before_sending() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let mandates = client.identity().agent_mandates();
    let valid = json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "agent": {"issuerId": "agent.example"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"},
        "validUntil": "2027-01-08T00:00:00Z",
    });
    let change = |path: &[&str], value: Value| {
        let mut request = valid.clone();
        let mut target = &mut request;
        for key in &path[..path.len() - 1] {
            target = &mut target[*key];
        }
        target[path[path.len() - 1]] = value;
        request
    };
    let mut without_until = valid.clone();
    without_until.as_object_mut().unwrap().remove("validUntil");
    let cases: Vec<(Value, &str)> = vec![
        (
            change(&["limits", "perTransactionMax"], json!("300000")),
            "cannot exceed",
        ),
        (
            change(&["limits", "totalMax"], json!(200000)),
            "canonical string",
        ),
        (change(&["limits", "maxCount"], json!(0)), "maxCount"),
        (
            change(&["subject", "type"], json!("email")),
            "subject.type must be account",
        ),
        (
            change(&["scope"], json!({"productContexts": ["checkout"]})),
            "scope.productContexts",
        ),
        (change(&["validUntil"], json!("next month")), "ISO 8601"),
        (without_until, "validUntil is required"),
        (
            change(&["merchantId"], json!("m_1")),
            "does not accept this field",
        ),
    ];
    for (request, expected) in cases {
        let message = invalid(mandates.create(&request).await, expected);
        assert!(message.contains(expected), "{expected}: {message}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

fn mandate_routes(_: usize, r: &Incoming) -> Reply {
    if r.method == "GET" && r.path.starts_with("/api/v1/identity/agent-mandates?") {
        let page = if r.path.contains("cursor=cur_test_2") {
            json!({"success": true, "data": [mandate("revoked")], "pageInfo": {"hasMore": false, "nextCursor": null, "totalCount": null}})
        } else {
            json!({"success": true, "data": [mandate("active")], "pageInfo": {"hasMore": true, "nextCursor": "cur_test_2", "totalCount": null}})
        };
        return Reply::json(200, &page.to_string());
    }
    if r.method == "POST" {
        let mut revoked = mandate("revoked");
        revoked["revokedAt"] = json!("2026-12-08T11:00:00.000Z");
        return Reply::json(200, &envelope(&revoked));
    }
    Reply::json(200, &envelope(&mandate("active")))
}

#[tokio::test]
async fn get_list_and_revoke() {
    let (_server, client, seen) = recording_gateway(mandate_routes, 0).await;
    let mandates = client.identity().agent_mandates();

    let one = mandates.get(MANDATE_ID).await.unwrap();
    assert_eq!(one["id"], MANDATE_ID);

    let first = mandates
        .list(&json!({"limit": 1, "status": "active"}))
        .await
        .unwrap();
    assert_eq!(first.items.len(), 1);
    assert_eq!(first.next_cursor.as_deref(), Some("cur_test_2"));
    assert!(first.has_more);
    let second = mandates
        .list(&json!({"limit": 1, "cursor": first.next_cursor}))
        .await
        .unwrap();
    assert_eq!(second.items[0]["status"], "revoked");
    assert!(!second.has_more);

    let revoked = mandates
        .revoke(MANDATE_ID, Some("user_request"))
        .await
        .unwrap();
    assert_eq!(revoked["status"], "revoked");
    mandates.revoke(MANDATE_ID, None).await.unwrap();

    invalid(mandates.get("42").await, "short id");
    invalid(mandates.list(&json!({"limit": 101})).await, "limit");
    invalid(mandates.list(&json!({"status": "deleted"})).await, "status");
    invalid(
        mandates.list(&json!({"subjectId": "x"})).await,
        "unknown filter",
    );

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 5);
    assert_eq!(seen[0].method, "GET");
    assert_eq!(
        seen[0].path,
        format!("/api/v1/identity/agent-mandates/{MANDATE_ID}")
    );
    assert_eq!(
        seen[1].path,
        "/api/v1/identity/agent-mandates?limit=1&status=active"
    );
    assert!(seen[2].path.contains("cursor=cur_test_2"));
    assert_eq!(
        seen[3].path,
        format!("/api/v1/identity/agent-mandates/{MANDATE_ID}/revoke")
    );
    assert_eq!(seen[3].body(), json!({"reason": "user_request"}));
    assert_eq!(seen[4].body(), json!({}));
}

#[tokio::test]
async fn not_found_mandate_with_http_200_is_an_api_error() {
    let (_server, client, _seen) = recording_gateway(
        |_, _| {
            Reply::json(
                200,
                r#"{"success":false,"code":"identity.agent_mandate.not_found","message":"Agent mandate not found.","meta":{"statusCode":404}}"#,
            )
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let not_found = |result: lunixi::Result<Value>| matches!(&result, Err(Error::Api { status: 404, code, .. }) if code == identity_agent_error_code::MANDATE_NOT_FOUND);
    assert!(not_found(mandates.get(MANDATE_ID).await));
    assert!(not_found(mandates.revoke(MANDATE_ID, None).await));
    let page = mandates.list(&Value::Null).await;
    assert!(
        matches!(&page, Err(Error::Api { status: 404, .. })),
        "{page:?}"
    );
}

const RESERVATION_ID: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";

fn digest() -> String {
    format!("sha256:{}", "0f".repeat(32))
}

fn step(outcome: &str, applied: bool) -> Value {
    json!({
        "mandateId": MANDATE_ID,
        "reservationId": RESERVATION_ID,
        "outcome": outcome,
        "applied": applied,
        "replayed": false,
        "reservationStatus": "committed",
        "status": "active",
        "consumedTotal": "12500",
        "consumedCount": 1,
        "availableTotal": "187500",
    })
}

#[tokio::test]
async fn verify_sends_reserve_action_digest_and_scope_context() {
    let mut reserved = verification();
    reserved["mandateReservation"] = json!({
        "requested": true, "performed": true, "outcome": "allowed", "reservationId": RESERVATION_ID,
        "expiresAt": "2026-12-08T10:02:00.000Z", "reservationStatus": "reserved", "replayed": false,
        "status": "active", "availableTotal": "187500", "futureField": 1,
    });
    let reply = envelope(&reserved);
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let result = client
        .identity()
        .agents()
        .verify(&json!({
            "agentProof": {"httpSignature": signature()},
            "surface": "mcp",
            "idempotencyKey": "agk_test-0007",
            "mandateId": MANDATE_ID,
            "amount": "12500",
            "currency": "TRY",
            "subjectRef": "customer-test-42",
            "action": "transfer.fast",
            "argumentsDigest": digest(),
            "reserve": true,
            "reserveTtlSeconds": 120,
            "context": {"accountRef": "account-001", "lookbackDays": 0, "instrumentRef": "instrument-001", "institutionRef": "institution-001"},
        }))
        .await
        .unwrap();
    assert_eq!(
        result["mandateReservation"]["reservationId"],
        RESERVATION_ID
    );
    let body = seen.lock().unwrap()[0].body();
    assert_eq!(body["reserve"], true);
    assert_eq!(body["reserveTtlSeconds"], 120);
    assert_eq!(body["action"], "transfer.fast");
    assert_eq!(body["argumentsDigest"], json!(digest()));
    assert!(body.get("consume").is_none());
    assert_eq!(
        body["context"],
        json!({"accountRef": "account-001", "instrumentRef": "instrument-001", "institutionRef": "institution-001", "lookbackDays": 0})
    );
}

#[tokio::test]
async fn an_action_that_moves_no_money_needs_no_amount_with_a_mandate() {
    let reply = envelope(&verification());
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    for action in [
        "account.balance_read",
        "custom:loyalty-lookup",
        "unlisted.read_only",
    ] {
        client
            .identity()
            .agents()
            .verify(&json!({"surface": "mcp", "idempotencyKey": "agk_test-0008", "mandateId": MANDATE_ID, "action": action}))
            .await
            .unwrap();
    }
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert!(seen[0].body().get("amount").is_none());
}

#[tokio::test]
async fn verify_refuses_the_new_fields_before_sending() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let with = |extra: Value| {
        let mut request = json!({"surface": "mcp", "idempotencyKey": "agk_test-0002"});
        for (key, value) in extra.as_object().unwrap() {
            request[key] = value.clone();
        }
        request
    };
    let cases: Vec<(Value, &str)> = vec![
        (
            with(json!({"reserve": true, "consume": true})),
            "reserve and consume cannot both be true",
        ),
        (
            with(json!({"reserveTtlSeconds": 120})),
            "reserveTtlSeconds is only accepted with reserve: true",
        ),
        (
            with(json!({"reserve": false, "reserveTtlSeconds": 120})),
            "reserveTtlSeconds is only accepted with reserve: true",
        ),
        (
            with(json!({"reserve": true, "reserveTtlSeconds": 9})),
            "reserveTtlSeconds must be an integer from 10 to 900",
        ),
        (
            with(json!({"reserve": true, "reserveTtlSeconds": 901})),
            "reserveTtlSeconds must be an integer from 10 to 900",
        ),
        (with(json!({"reserve": "yes"})), "reserve must be a boolean"),
        (
            with(json!({"action": "Transfer.Fast"})),
            "action has an invalid format",
        ),
        (
            with(json!({"action": "custom:"})),
            "action has an invalid format",
        ),
        (
            with(json!({"argumentsDigest": format!("sha256:{}", "0F".repeat(32))})),
            "argumentsDigest has an invalid format",
        ),
        (
            with(json!({"mandateId": MANDATE_ID})),
            "amount is required with mandateId",
        ),
        (
            with(json!({"action": "transfer.fast", "amount": "100"})),
            "amount and currency go together",
        ),
        (
            with(json!({"context": {"lookbackDays": -1}})),
            "context.lookbackDays",
        ),
        (
            with(json!({"context": {"lookbackDays": 3661}})),
            "context.lookbackDays",
        ),
        (
            with(json!({"context": {"accountRef": " account-with-space "}})),
            "context.accountRef",
        ),
        (
            with(json!({"context": {"instrumentRef": "i".repeat(257)}})),
            "context.instrumentRef",
        ),
        (
            with(json!({"context": {"institutionRef": " "}})),
            "context.institutionRef",
        ),
    ];
    for (request, expected) in cases {
        let message = invalid(agents.verify(&request).await, expected);
        assert!(message.contains(expected), "{expected}: {message}");
        assert!(!message.contains("account-with-space"), "{message}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn commit_and_release_go_to_the_reservation_routes() {
    let (_server, client, seen) = recording_gateway(
        |_, request: &Incoming| {
            let data = if request.path.ends_with("/release") {
                step("reservation_committed", false)
            } else {
                step("committed", true)
            };
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let committed = agents
        .commit_reservation(
            RESERVATION_ID,
            &json!({"amount": "12500", "argumentsDigest": digest(), "idempotencyKey": "commit-test-0001"}),
        )
        .await
        .unwrap();
    assert_eq!(committed["outcome"], "committed");
    let released = agents
        .release_reservation(
            RESERVATION_ID,
            &json!({"idempotencyKey": "release-test-0001"}),
        )
        .await
        .unwrap();
    assert_eq!(released["applied"], false);
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        format!("/api/v1/identity/agents/reservations/{RESERVATION_ID}/commit")
    );
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    assert_eq!(
        seen[0].body(),
        json!({"amount": "12500", "argumentsDigest": digest(), "idempotencyKey": "commit-test-0001"})
    );
    assert_eq!(
        seen[1].path,
        format!("/api/v1/identity/agents/reservations/{RESERVATION_ID}/release")
    );
    assert_eq!(
        seen[1].body(),
        json!({"idempotencyKey": "release-test-0001"})
    );
}

#[tokio::test]
async fn commit_and_release_refuse_bad_input_before_sending() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let key = json!({"idempotencyKey": "commit-test-0001"});
    assert!(
        invalid(agents.commit_reservation("42", &key).await, "id")
            .contains("reservationId must be a UUID")
    );
    assert!(
        invalid(agents.release_reservation("", &key).await, "id")
            .contains("reservationId must be a UUID")
    );
    assert!(
        invalid(
            agents
                .commit_reservation(RESERVATION_ID, &json!({"idempotencyKey": "x"}))
                .await,
            "key"
        )
        .contains("idempotencyKey has an invalid format")
    );
    assert!(
        invalid(
            agents
                .commit_reservation(
                    RESERVATION_ID,
                    &json!({"idempotencyKey": "commit-test-0001", "amount": "125.00"})
                )
                .await,
            "amount"
        )
        .contains("amount must be a canonical string")
    );
    assert!(
        invalid(
            agents
                .commit_reservation(
                    RESERVATION_ID,
                    &json!({"idempotencyKey": "commit-test-0001", "argumentsDigest": "sha256:abc"})
                )
                .await,
            "digest"
        )
        .contains("argumentsDigest")
    );
    assert!(
        invalid(
            agents
                .commit_reservation(
                    RESERVATION_ID,
                    &json!({"idempotencyKey": "commit-test-0001", "mandateId": MANDATE_ID})
                )
                .await,
            "unknown"
        )
        .contains("does not accept")
    );
    assert!(
        invalid(
            agents.release_reservation(RESERVATION_ID, &json!({})).await,
            "missing"
        )
        .contains("idempotencyKey is required")
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn reservation_not_found_is_an_api_error_with_404() {
    for status in [404, 200] {
        let (_server, client, _seen) = recording_gateway(
            move |_, _| {
                Reply::json(
                    status,
                    r#"{"success":false,"code":"identity.agent_mandate.reservation_not_found","message":"Agent mandate reservation not found.","meta":{"statusCode":404}}"#,
                )
            },
            0,
        )
        .await;
        let agents = client.identity().agents();
        let not_found = |result: lunixi::Result<Value>| matches!(&result, Err(Error::Api { status: 404, code, .. }) if code == identity_agent_error_code::RESERVATION_NOT_FOUND);
        assert!(not_found(
            agents
                .commit_reservation(
                    RESERVATION_ID,
                    &json!({"idempotencyKey": "commit-test-0001"})
                )
                .await
        ));
        assert!(not_found(
            agents
                .release_reservation(
                    RESERVATION_ID,
                    &json!({"idempotencyKey": "release-test-0001"})
                )
                .await
        ));
    }
}

fn scoped_mandate() -> Value {
    json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "agent": {"issuerId": "agent.example"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"},
        "validUntil": "2027-01-08T00:00:00Z",
    })
}

#[tokio::test]
async fn create_sends_actions_tools_audience_velocity_and_confirmation_above() {
    let mut view = mandate("active");
    view["actions"] = json!([{"code": "account.transactions_read", "limits": {"dataScope": {"accountHashes": ["h_0a0a0a"], "lookbackDays": 90}}}]);
    view["actionCatalogVersion"] = json!(1);
    view["actionUsage"] = json!({"transfer.fast": {"consumedTotal": "0", "consumedCount": 0}});
    view["futureField"] = json!(true);
    let reply = envelope(&view);
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let mut request = scoped_mandate();
    let actions = json!([
        {"code": "transfer.fast", "limits": {"perTransactionMax": "25000", "totalMax": "100000", "maxCount": 20,
            "allowList": {"recipientRefs": ["payee-001"], "instrumentRefs": ["instrument-001"], "institutionRefs": ["institution-001"]}},
         "requiresConfirmation": true},
        {"code": "account.transactions_read", "limits": {"dataScope": {"accountRefs": ["account-001"], "lookbackDays": 90}}},
        {"code": "custom:gift_card_order", "attributes": {"nature": "money_movement", "limitForms": ["amount", "count"], "risk": "medium", "reversible": false}},
        {"code": "transfer.eft", "attributes": {"risk": "low"}},
    ]);
    request["actions"] = actions.clone();
    request["tools"] = json!(["create_transfer", "read_transactions"]);
    request["audience"] = json!("mcp.example.com");
    request["velocity"] = json!([{"windowSeconds": 86400, "maxAmount": "100000", "maxCount": 5}, {"windowSeconds": 3600, "maxCount": 2}]);
    request["confirmationAbove"] = json!("0");
    let created = client
        .identity()
        .agent_mandates()
        .create(&request)
        .await
        .unwrap();
    assert_eq!(created["actionCatalogVersion"], 1);
    let body = seen.lock().unwrap()[0].body();
    assert_eq!(body["actions"], actions);
    assert_eq!(body["tools"], request["tools"]);
    assert_eq!(body["audience"], "mcp.example.com");
    assert_eq!(body["velocity"], request["velocity"]);
    assert_eq!(body["confirmationAbove"], "0");
}

#[tokio::test]
async fn create_refuses_bad_actions_tools_and_velocity_before_sending() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let mandates = client.identity().agent_mandates();
    let with = |field: &str, value: Value| {
        let mut request = scoped_mandate();
        request[field] = value;
        request
    };
    let many: Vec<Value> = (0..51)
        .map(|i| json!({"code": format!("custom:action-{i}")}))
        .collect();
    let six: Vec<Value> = (0..6)
        .map(|i| json!({"windowSeconds": 60 + i, "maxCount": 1}))
        .collect();
    let cases: Vec<(Value, &str)> = vec![
        (
            with("actions", json!([])),
            "actions must be a list of 1 to 50",
        ),
        (
            with("actions", Value::Array(many)),
            "actions must be a list of 1 to 50",
        ),
        (
            with("actions", json!([{"code": "Transfer"}])),
            "actions[].code has an invalid format",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast"}, {"code": "transfer.fast"}]),
            ),
            "actions[].code is listed twice",
        ),
        (
            with(
                "actions",
                json!([{"code": "custom:x", "attributes": {"nature": "payment"}}]),
            ),
            "actions[].attributes.nature",
        ),
        (
            with(
                "actions",
                json!([{"code": "custom:x", "attributes": {"limitForms": []}}]),
            ),
            "actions[].attributes.limitForms",
        ),
        (
            with(
                "actions",
                json!([{"code": "custom:x", "attributes": {"limitForms": ["amount", "size"]}}]),
            ),
            "actions[].attributes.limitForms",
        ),
        (
            with(
                "actions",
                json!([{"code": "custom:x", "attributes": {"risk": "critical"}}]),
            ),
            "actions[].attributes.risk",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast", "limits": {"perTransactionMax": "300", "totalMax": "200"}}]),
            ),
            "cannot exceed",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast", "limits": {"totalMax": "0"}}]),
            ),
            "actions[].limits.totalMax",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast", "limits": {"totalMax": 100}}]),
            ),
            "actions[].limits.totalMax",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast", "limits": {"maxCount": 0}}]),
            ),
            "actions[].limits.maxCount",
        ),
        (
            with(
                "actions",
                json!([{"code": "account.balance_read", "limits": {"dataScope": {"lookbackDays": 0}}}]),
            ),
            "dataScope.lookbackDays",
        ),
        (
            with(
                "actions",
                json!([{"code": "account.balance_read", "limits": {"dataScope": {"accountRefs": []}}}]),
            ),
            "dataScope.accountRefs",
        ),
        (
            with(
                "actions",
                json!([{"code": "account.balance_read", "limits": {"dataScope": {}}}]),
            ),
            "dataScope needs",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast", "limits": {"allowList": {}}}]),
            ),
            "allowList needs",
        ),
        (
            with(
                "actions",
                json!([{"code": "transfer.fast", "limits": {"allowList": {"recipientRefs": [" payee-secret "]}}}]),
            ),
            "allowList.recipientRefs",
        ),
        (
            with("actions", json!([{"code": "transfer.fast", "scope": {}}])),
            "does not accept",
        ),
        (with("tools", json!([])), "tools must be a list"),
        (
            with("tools", json!(["ok", "bad tool"])),
            "tools must be a list",
        ),
        (with("audience", json!("a".repeat(261))), "audience"),
        (
            with("velocity", json!([])),
            "velocity must be a list of 1 to 5",
        ),
        (
            with("velocity", Value::Array(six)),
            "velocity must be a list of 1 to 5",
        ),
        (
            with("velocity", json!([{"windowSeconds": 59, "maxCount": 1}])),
            "velocity[].windowSeconds",
        ),
        (
            with(
                "velocity",
                json!([{"windowSeconds": 2_678_401, "maxCount": 1}]),
            ),
            "velocity[].windowSeconds",
        ),
        (
            with("velocity", json!([{"maxCount": 1}])),
            "velocity[].windowSeconds",
        ),
        (
            with("velocity", json!([{"windowSeconds": 3600}])),
            "needs maxAmount or maxCount",
        ),
        (
            with(
                "velocity",
                json!([{"windowSeconds": 3600, "maxCount": 1}, {"windowSeconds": 3600, "maxAmount": "100"}]),
            ),
            "listed twice",
        ),
        (
            with(
                "velocity",
                json!([{"windowSeconds": 3600, "maxAmount": "1e3"}]),
            ),
            "velocity[].maxAmount",
        ),
        (with("confirmationAbove", json!("-1")), "confirmationAbove"),
        (with("confirmationAbove", json!("01")), "confirmationAbove"),
        (with("confirmationAbove", json!(0)), "confirmationAbove"),
    ];
    for (request, expected) in cases {
        let message = invalid(mandates.create(&request).await, expected);
        assert!(message.contains(expected), "{expected}: {message}");
        assert!(!message.contains("payee-secret"), "{message}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn arguments_digest_matches_the_shared_vectors() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../contracts/vectors/identity-arguments-digest.json");
    let embedded: Value =
        serde_json::from_str(include_str!("fixtures/identity-arguments-digest.json")).unwrap();
    let file: Value = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or(embedded);
    let vectors = file["vectors"].as_array().unwrap();
    assert!(!vectors.is_empty());
    for vector in vectors {
        assert_eq!(
            IdentityAgents::arguments_digest(&vector["value"]).unwrap(),
            vector["digest"].as_str().unwrap(),
            "{}",
            vector["name"]
        );
    }
    for vector in file["equivalent"].as_array().into_iter().flatten() {
        let value: Value = serde_json::from_str(vector["json"].as_str().unwrap()).unwrap();
        assert_eq!(
            IdentityAgents::arguments_digest(&value).unwrap(),
            vector["digest"].as_str().unwrap(),
            "{}",
            vector["name"]
        );
    }
    let rejected = file["rejected"].as_array().unwrap();
    assert!(!rejected.is_empty());
    for vector in rejected {
        let value: Value = serde_json::from_str(vector["json"].as_str().unwrap()).unwrap();
        match IdentityAgents::arguments_digest(&value) {
            Err(Error::Invalid(message)) => {
                assert!(
                    message.contains("pass amounts and decimals as strings"),
                    "{message}"
                );
                assert!(!message.contains("12.5"), "{message}");
            }
            other => panic!("{}: expected Error::Invalid, got {other:?}", vector["name"]),
        }
    }
}

#[test]
fn whole_valued_numbers_are_integers_and_key_order_is_utf16() {
    let value: Value = serde_json::from_str(r#"{"n":1.0,"m":-0.0,"k":1e3}"#).unwrap();
    assert_eq!(
        IdentityAgents::arguments_digest(&value).unwrap(),
        "sha256:32bf1dbb47e6334a2af3d7753a9e73ecd26c7982d79969fb9fe220fa19854427"
    );
    let keys = json!({"\u{FB33}": 1, "\u{1F600}": 2, "z": 3, "é": 4, "A": 5});
    assert_eq!(
        IdentityAgents::arguments_digest(&keys).unwrap(),
        "sha256:cfe52c2abea67e10dbb735856d53b4e8780cc54c4aedcbfa010383f083380b95"
    );
    for refused in [
        json!(12.5),
        json!(9_007_199_254_740_992_i64),
        json!(-9_007_199_254_740_992_i64),
        json!(u64::MAX),
        json!({"a": [0.1]}),
    ] {
        assert!(
            matches!(
                IdentityAgents::arguments_digest(&refused),
                Err(Error::Invalid(_))
            ),
            "{refused}"
        );
    }
}
