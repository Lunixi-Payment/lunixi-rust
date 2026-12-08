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
    Error, IDENTITY_AGENT_PRODUCT_CONTEXTS, IDENTITY_AGENT_SURFACES, IDENTITY_ROUTES,
    identity_agent_error_code,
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
        ["limit", "cursor", "status"]
    );
    assert_eq!(route("revokeAgentMandate").optional, ["reason"]);
    assert_eq!(IDENTITY_AGENT_SURFACES, ["api", "mcp"]);
    assert_eq!(IDENTITY_AGENT_PRODUCT_CONTEXTS.len(), 7);
    assert_eq!(
        identity_agent_error_code::MANDATE_NOT_FOUND,
        "identity.agent_mandate.not_found"
    );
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
            "agent": {"issuerId": "agent.example", "actorId": "assistant-01"},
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
