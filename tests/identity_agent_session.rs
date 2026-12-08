//! Agent sessions against a local TLS gateway double.
//!
//! Contract source: api-gateway `identity-agent.controller.ts` (the five
//! session routes), `identity-agent-mandate.controller.ts`
//! (`GET :id/sessions`), `dtos/agent-session.dto.ts`, `dtos/verify-agent.dto.ts`
//! (`sessionToken`), `dtos/query-agent-verification.dto.ts` (`sessionId`);
//! identity-service `interfaces/agent-session.interface.ts`. Every id, token
//! and reference here is made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Reply, recording_gateway};
use lunixi::{
    Error, IDENTITY_AGENT_ACTION_CATALOG_VERSION, IDENTITY_AGENT_ACTION_FAMILIES,
    IDENTITY_AGENT_ACTION_NATURES, IDENTITY_AGENT_ACTIONS, IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS,
    IDENTITY_AGENT_RECOMMENDATION_REASON_CODES, IDENTITY_AGENT_SESSION_BINDINGS,
    IDENTITY_AGENT_SESSION_END_FIELDS, IDENTITY_AGENT_SESSION_END_REASONS,
    IDENTITY_AGENT_SESSION_INTROSPECT_FIELDS, IDENTITY_AGENT_SESSION_LOOKUP_STATUSES,
    IDENTITY_AGENT_SESSION_OPEN_FIELDS, IDENTITY_AGENT_SESSION_REFRESH_FIELDS,
    IDENTITY_AGENT_SESSION_REQUESTED_END_REASONS, IDENTITY_AGENT_SESSION_STATUSES,
    IDENTITY_AGENT_VERIFY_FIELDS, IDENTITY_ROUTES,
};
use serde_json::{Value, json};

const MANDATE_ID: &str = "3b2e8f4a-1c5d-4e7f-9a0b-c1d2e3f4a5b6";
const SESSION_ID: &str = "5d6e7f80-9a1b-4c2d-8e3f-405162738495";
const TOKEN: &str = "ags_TESTtokenTESTtokenTESTtokenTESTtokenTESTtok";
const SESSIONS: &str = "/api/v1/identity/agents/sessions";

fn envelope(data: &Value) -> String {
    json!({"success": true, "data": data}).to_string()
}

fn invalid<T: std::fmt::Debug>(result: lunixi::Result<T>, case: &str) -> &'static str {
    match result {
        Err(Error::Invalid(message)) => message,
        other => panic!("{case}: expected Error::Invalid, got {other:?}"),
    }
}

fn signature() -> Value {
    json!({
        "signature": "sig1=:ZmFrZS1zaWduYXR1cmU=:",
        "signatureInput": "sig1=(\"@method\" \"@authority\" \"@path\");created=1765180800;nonce=\"n-test-1\"",
        "signatureAgent": "\"https://agent.example\"",
        "method": "post",
        "authority": "shop.example.com",
        "path": "/mcp",
    })
}

fn login() -> Value {
    json!({
        "agentProof": {"httpSignature": signature()},
        "surface": "mcp",
        "mandateId": MANDATE_ID,
        "subjectRef": "customer-test-42",
        "idempotencyKey": "login-test-0001",
    })
}

fn view(status: &str) -> Value {
    json!({
        "id": SESSION_ID, "mandateId": MANDATE_ID, "status": status,
        "endReason": if status == "ended" { json!("logout") } else { Value::Null },
        "agent": {"issuerId": "agent.example", "keyId": "kid-test"},
        "createdAt": "2026-12-08T10:00:00.000Z", "expiresAt": "2026-12-08T10:15:00.000Z",
        "idleExpiresAt": null, "lastSeenAt": null, "endedAt": null, "endedBy": null,
        "verificationId": "agv_0123456789abcdef0123456789abcdef", "subjectErased": false,
    })
}

#[test]
fn the_session_routes_and_values_are_on_the_table() {
    assert!(TOKEN.len() == 47 && TOKEN.starts_with("ags_"));
    let route = |name: &str| IDENTITY_ROUTES.iter().find(|r| r.name == name).unwrap();
    for (name, method, path) in [
        ("openAgentSession", "POST", SESSIONS.to_owned()),
        (
            "introspectAgentSession",
            "POST",
            format!("{SESSIONS}/introspect"),
        ),
        (
            "refreshAgentSession",
            "POST",
            format!("{SESSIONS}/:sessionId/refresh"),
        ),
        (
            "endAgentSession",
            "POST",
            format!("{SESSIONS}/:sessionId/end"),
        ),
        (
            "listAgentMandateSessions",
            "GET",
            "/api/v1/identity/agent-mandates/:mandateId/sessions".to_owned(),
        ),
    ] {
        assert_eq!(route(name).method, method, "{name}");
        assert_eq!(route(name).path, path, "{name}");
    }
    assert_eq!(
        route("openAgentSession").required,
        [
            "agentProof",
            "surface",
            "mandateId",
            "subjectRef",
            "idempotencyKey"
        ]
    );
    assert_eq!(
        route("openAgentSession").optional,
        ["ttlSeconds", "idleTimeoutSeconds", "context"]
    );
    assert_eq!(route("introspectAgentSession").required, ["sessionToken"]);
    assert_eq!(route("refreshAgentSession").optional, ["ttlSeconds"]);
    assert_eq!(route("endAgentSession").optional, ["endReason"]);
    assert!(route("verifyAgent").optional.contains(&"sessionToken"));
    assert!(route("listAgentVerifications").query.contains(&"sessionId"));
    assert_eq!(IDENTITY_AGENT_VERIFY_FIELDS.get(13), Some(&"sessionToken"));
    assert_eq!(
        IDENTITY_AGENT_SESSION_OPEN_FIELDS,
        [
            "agentProof",
            "surface",
            "mandateId",
            "subjectRef",
            "idempotencyKey",
            "ttlSeconds",
            "idleTimeoutSeconds",
            "context"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_INTROSPECT_FIELDS,
        ["sessionToken", "agentProof"]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_REFRESH_FIELDS,
        ["idempotencyKey", "ttlSeconds"]
    );
    assert_eq!(IDENTITY_AGENT_SESSION_END_FIELDS, ["endReason"]);
    assert_eq!(
        lunixi::IDENTITY_AGENT_SESSION_OPEN_CONTEXT_FIELDS,
        ["toolName"]
    );
    assert_eq!(
        lunixi::identity_agent_error_code::ALL[29..36],
        [
            "identity.agent_session.invalid_input",
            "identity.agent_session.invalid_payload",
            "identity.agent_session.invalid_token",
            "identity.agent_session.not_found",
            "identity.agent_session.unavailable",
            "identity.agent_session.invalid_cursor",
            "identity.agent_session.invalid_status_filter",
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_STATUSES,
        ["active", "ended", "expired"]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_LOOKUP_STATUSES,
        ["active", "ended", "expired", "not_found"]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_END_REASONS,
        [
            "logout",
            "mandate_revoked",
            "subject_erased",
            "expired",
            "idle_timeout",
            "ended_by_merchant"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_REQUESTED_END_REASONS,
        ["logout", "ended_by_merchant"]
    );
    assert_eq!(
        IDENTITY_AGENT_SESSION_BINDINGS,
        [
            "matched",
            "issuer_mismatch",
            "key_mismatch",
            "proof_failed",
            "proof_missing"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS[5..9],
        [
            "session_not_active",
            "session_binding_mismatch",
            "session_limit",
            "catalog_version_unsupported"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_RECOMMENDATION_REASON_CODES[5..7],
        ["session_not_active", "session_binding_mismatch"]
    );
    assert_eq!(IDENTITY_AGENT_ACTION_CATALOG_VERSION, 2);
    assert_eq!(IDENTITY_AGENT_ACTION_FAMILIES[13], "auth");
    assert_eq!(
        IDENTITY_AGENT_ACTIONS[70..],
        [
            "auth.login",
            "auth.token_refresh",
            "auth.logout",
            "auth.signup",
            "auth.password_reset",
            "auth.session_list"
        ]
    );
    assert_eq!(IDENTITY_AGENT_ACTION_NATURES[4], "access");
}

#[tokio::test]
async fn open_session_sends_the_login_and_returns_the_token_once() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            let data = match index {
                0 => json!({"verificationId": "agv_0123456789abcdef0123456789abcdef", "replayed": false, "session": {
                    "opened": true, "id": SESSION_ID, "mandateId": MANDATE_ID, "token": TOKEN, "tokenReturned": true,
                    "expiresAt": "2026-12-08T10:15:00.000Z", "idleExpiresAt": "2026-12-08T10:05:00.000Z"}}),
                1 => json!({"replayed": true, "session": {"opened": true, "id": SESSION_ID, "mandateId": MANDATE_ID,
                    "tokenReturned": false, "expiresAt": "2026-12-08T10:15:00.000Z", "idleExpiresAt": null}}),
                _ => json!({"replayed": false, "session": {"opened": false, "reason": "session_limit"}}),
            };
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let mut request = login();
    request["ttlSeconds"] = json!(900);
    request["idleTimeoutSeconds"] = json!(300);
    request["context"] = json!({"toolName": "login"});
    let first = agents.open_session(&request).await.unwrap();
    assert_eq!(first["session"]["opened"], true);
    assert_eq!(first["session"]["token"], TOKEN);
    let replay = agents.open_session(&login()).await.unwrap();
    assert_eq!(replay["replayed"], true);
    assert_eq!(replay["session"]["tokenReturned"], false);
    assert!(replay["session"].get("token").is_none());
    let refused = agents.open_session(&login()).await.unwrap();
    assert_eq!(refused["session"]["opened"], false);
    assert_eq!(refused["session"]["reason"], "session_limit");

    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, SESSIONS);
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    let body = seen[0].body();
    assert_eq!(body["agentProof"]["httpSignature"]["method"], "POST");
    assert_eq!(body["mandateId"], MANDATE_ID);
    assert_eq!(body["subjectRef"], "customer-test-42");
    assert_eq!(body["ttlSeconds"], 900);
    assert_eq!(body["idleTimeoutSeconds"], 300);
    assert_eq!(body["context"], json!({"toolName": "login"}));
    let minimal = seen[1].body();
    let mut keys: Vec<&String> = minimal.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "agentProof",
            "idempotencyKey",
            "mandateId",
            "subjectRef",
            "surface"
        ]
    );
}

#[tokio::test]
async fn open_session_refuses_bad_input_naming_the_field() {
    let (_server, client, seen) =
        recording_gateway(|_, _| Reply::json(200, r#"{"success":true,"data":{}}"#), 0).await;
    let agents = client.identity().agents();
    let with = |field: &str, value: Value| {
        let mut request = login();
        request[field] = value;
        request
    };
    let cases = [
        (with("surface", json!("web")), "surface must be one of"),
        (with("mandateId", json!("42")), "mandateId must be a UUID"),
        (with("subjectRef", Value::Null), "subjectRef is required"),
        (
            with("subjectRef", json!(" customer-test-42")),
            "subjectRef must be 1-256 characters",
        ),
        (
            with("idempotencyKey", json!("short")),
            "idempotencyKey has an invalid format",
        ),
        (
            with("ttlSeconds", json!(59)),
            "ttlSeconds must be an integer from 60 to 86400",
        ),
        (
            with("ttlSeconds", json!(86_401)),
            "ttlSeconds must be an integer from 60 to 86400",
        ),
        (
            with("idleTimeoutSeconds", json!(3_601)),
            "idleTimeoutSeconds must be an integer from 60 to 3600",
        ),
        (
            with("context", json!({"toolName": "log in"})),
            "context.toolName has an invalid format",
        ),
        (
            with("context", json!({"productContext": "kyc"})),
            "context does not accept this field",
        ),
        (with("amount", json!("100")), "does not accept this field"),
    ];
    for (request, expected) in cases {
        let message = invalid(agents.open_session(&request).await, expected);
        assert!(message.contains(expected), "{expected}: {message}");
        assert!(!message.contains("customer-test-42"));
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn introspect_session_sends_the_token_in_the_body_only() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            let data = if index == 0 {
                json!({"session": {"status": "active", "id": SESSION_ID, "mandateId": MANDATE_ID,
                    "expiresAt": "2026-12-08T10:15:00.000Z", "idleExpiresAt": null, "binding": "matched"},
                    "checkedAt": "2026-12-08T10:01:00.000Z"})
            } else {
                json!({"session": {"status": "not_found"}, "checkedAt": "2026-12-08T10:01:00.000Z"})
            };
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let active = agents
        .introspect_session(
            &json!({"sessionToken": TOKEN, "agentProof": {"httpSignature": signature()}}),
        )
        .await
        .unwrap();
    assert_eq!(active["session"]["binding"], "matched");
    let unknown = agents
        .introspect_session(&json!({"sessionToken": TOKEN}))
        .await
        .unwrap();
    assert_eq!(unknown["session"]["status"], "not_found");
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].path, format!("{SESSIONS}/introspect"));
        assert!(!seen[0].path.contains("ags_"));
        assert_eq!(seen[0].body()["sessionToken"], TOKEN);
        assert!(seen[0].body()["agentProof"]["httpSignature"].is_object());
        assert_eq!(seen[1].body(), json!({"sessionToken": TOKEN}));
    }
    let bad = [
        format!("agt_{}", &TOKEN[4..]),
        TOKEN[..46].to_owned(),
        format!("{TOKEN}A"),
        format!("{}=", &TOKEN[..46]),
    ];
    for token in &bad {
        let message = invalid(
            agents
                .introspect_session(&json!({"sessionToken": token}))
                .await,
            token,
        );
        assert!(
            message.contains("sessionToken has an invalid format"),
            "{message}"
        );
        assert!(!message.contains(token.as_str()));
    }
    assert!(
        invalid(agents.introspect_session(&json!({})).await, "missing")
            .contains("sessionToken is required")
    );
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn refresh_and_end_session() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            let data = match index {
                0 => json!({"refreshed": true, "replayed": false, "session": view("active")}),
                1 => json!({"refreshed": false, "replayed": false, "reason": "session_not_active", "session": view("expired")}),
                2 => json!({"ended": true, "session": view("ended")}),
                _ => json!({"ended": false, "session": view("ended")}),
            };
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let refreshed = agents
        .refresh_session(
            SESSION_ID,
            &json!({"idempotencyKey": "refresh-test-0001", "ttlSeconds": 1800}),
        )
        .await
        .unwrap();
    assert_eq!(refreshed["refreshed"], true);
    let not_refreshed = agents
        .refresh_session(SESSION_ID, &json!({"idempotencyKey": "refresh-test-0002"}))
        .await
        .unwrap();
    assert_eq!(not_refreshed["reason"], "session_not_active");
    let ended = agents
        .end_session(SESSION_ID, &json!({"endReason": "ended_by_merchant"}))
        .await
        .unwrap();
    assert_eq!(ended["session"]["endReason"], "logout");
    let again = agents.end_session(SESSION_ID, &Value::Null).await.unwrap();
    assert_eq!(again["ended"], false);
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].path, format!("{SESSIONS}/{SESSION_ID}/refresh"));
        assert_eq!(seen[2].path, format!("{SESSIONS}/{SESSION_ID}/end"));
        assert_eq!(
            seen[0].body(),
            json!({"idempotencyKey": "refresh-test-0001", "ttlSeconds": 1800})
        );
        assert_eq!(
            seen[1].body(),
            json!({"idempotencyKey": "refresh-test-0002"})
        );
        assert_eq!(seen[2].body(), json!({"endReason": "ended_by_merchant"}));
        assert_eq!(seen[3].body(), json!({}));
    }
    assert!(
        invalid(
            agents
                .refresh_session("42", &json!({"idempotencyKey": "refresh-test-0003"}))
                .await,
            "id"
        )
        .contains("sessionId must be a UUID")
    );
    assert!(
        invalid(agents.refresh_session(SESSION_ID, &json!({})).await, "key")
            .contains("idempotencyKey is required")
    );
    assert!(
        invalid(
            agents
                .refresh_session(
                    SESSION_ID,
                    &json!({"idempotencyKey": "refresh-test-0004", "ttlSeconds": 30})
                )
                .await,
            "ttl"
        )
        .contains("ttlSeconds must be an integer from 60 to 86400")
    );
    assert!(
        invalid(agents.end_session("42", &Value::Null).await, "end id")
            .contains("sessionId must be a UUID")
    );
    assert!(
        invalid(
            agents
                .end_session(SESSION_ID, &json!({"endReason": "expired"}))
                .await,
            "reason"
        )
        .contains("endReason must be one of")
    );
    assert_eq!(seen.lock().unwrap().len(), 4);

    let (_missing_server, missing, _) = recording_gateway(
        |_, _| {
            Reply::json(
                404,
                r#"{"success":false,"code":"identity.agent_session.not_found","message":"Agent session not found."}"#,
            )
        },
        0,
    )
    .await;
    let result = missing
        .identity()
        .agents()
        .end_session(SESSION_ID, &Value::Null)
        .await;
    assert!(
        matches!(&result, Err(Error::Api { status: 404, code, .. }) if code == lunixi::identity_agent_error_code::SESSION_NOT_FOUND),
        "{result:?}"
    );
}

#[tokio::test]
async fn list_sessions_of_a_mandate() {
    let (_server, client, seen) = recording_gateway(
        |_, _| {
            Reply::json(
                200,
                &json!({"success": true, "data": [view("active")],
                    "pageInfo": {"hasMore": true, "nextCursor": "cur_test_9", "totalCount": null}})
                .to_string(),
            )
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let page = mandates
        .list_sessions(MANDATE_ID, &json!({"limit": 10, "status": "active"}))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next_cursor.as_deref(), Some("cur_test_9"));
    assert_eq!(
        seen.lock().unwrap()[0].path,
        format!("/api/v1/identity/agent-mandates/{MANDATE_ID}/sessions?limit=10&status=active")
    );
    assert!(
        invalid(
            mandates
                .list_sessions(MANDATE_ID, &json!({"status": "not_found"}))
                .await,
            "status"
        )
        .contains("status must be one of")
    );
    assert!(
        invalid(
            mandates
                .list_sessions(MANDATE_ID, &json!({"limit": 101}))
                .await,
            "limit"
        )
        .contains("limit must be an integer from 1 to 100")
    );
    assert!(
        invalid(mandates.list_sessions("42", &Value::Null).await, "mandate")
            .contains("mandateId must be a UUID")
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn verify_carries_the_session_token_and_records_filter_by_session() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            if index == 0 {
                Reply::json(
                    200,
                    &envelope(&json!({"verificationId": "agv_0123456789abcdef0123456789abcdef", "replayed": false,
                        "session": {"status": "active", "binding": "key_mismatch"}})),
                )
            } else {
                Reply::json(
                    200,
                    &json!({"success": true, "data": [{"verificationId": "agv_0123456789abcdef0123456789abcdef",
                        "sessionId": SESSION_ID}], "pageInfo": {"hasMore": false, "nextCursor": null}})
                    .to_string(),
                )
            }
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let answer = agents
        .verify(&json!({
            "agentProof": {"httpSignature": signature()}, "surface": "mcp", "idempotencyKey": "verify-session-0001",
            "mandateId": MANDATE_ID, "action": "account.balance_read", "subjectRef": "customer-test-42",
            "sessionToken": TOKEN,
        }))
        .await
        .unwrap();
    assert_eq!(answer["session"]["binding"], "key_mismatch");
    let page = agents
        .list_verifications(&json!({"sessionId": SESSION_ID}))
        .await
        .unwrap();
    assert_eq!(page.items[0]["sessionId"], SESSION_ID);
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].body()["sessionToken"], TOKEN);
        assert_eq!(
            seen[1].path,
            format!("/api/v1/identity/agents/verifications?sessionId={SESSION_ID}")
        );
    }
    let message = invalid(
        agents
            .verify(&json!({"surface": "mcp", "idempotencyKey": "verify-session-0002", "sessionToken": "ags_short"}))
            .await,
        "token",
    );
    assert!(message.contains("sessionToken has an invalid format"));
    assert!(!message.contains("ags_short"));
    assert!(
        invalid(
            agents.list_verifications(&json!({"sessionId": "42"})).await,
            "session id"
        )
        .contains("sessionId must be a UUID")
    );
    assert_eq!(seen.lock().unwrap().len(), 2);
}
