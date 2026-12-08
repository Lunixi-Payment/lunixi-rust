//! Agent controls against a local TLS gateway double: emergency stop and
//! bulk revoke (P18), delegation chains (P20), trust layers and history
//! (P19), endpoint domains (K11), the shared publisher directory (P21) and
//! mandates that move no money.
//!
//! Contract source: api-gateway `identity-agent-mandate.controller.ts`
//! (`revoke-all`, `:id/chain`, `:id/delegations`), `identity-agent.controller.ts`
//! (`policy/emergency-stop`, `issuers/:issuerId/history`, `endpoint-domains`,
//! `publisher-directory`), `dtos/create-agent-mandate.dto.ts`,
//! `agent-policy.dto.ts`, `agent-registry.dto.ts`, `verify-agent.dto.ts`
//! (`include`); identity-service `agent-endpoint-domain.policy.ts`. Every id,
//! reference and domain here is made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Reply, recording_gateway};
use lunixi::{
    Error, IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS, IDENTITY_AGENT_DELEGATION_CREATE_FIELDS,
    IDENTITY_AGENT_MANDATE_CREATE_FIELDS, IDENTITY_AGENT_MANDATE_REASON_CODES,
    IDENTITY_AGENT_RECOMMENDATION_REASON_CODES, IDENTITY_AGENT_RESERVATION_OUTCOMES,
    IDENTITY_AGENT_RESERVATION_RELEASE_REASONS, IDENTITY_AGENT_VERIFY_FIELDS,
    IDENTITY_AGENT_VERIFY_INCLUDE_VALUES, IDENTITY_ROUTES, identity_agent_error_code,
};
use serde_json::{Value, json};

const MANDATE_ID: &str = "3b2e8f4a-1c5d-4e7f-9a0b-c1d2e3f4a5b6";
const CHILD_ID: &str = "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d";
const DOMAIN_ID: &str = "1f2e3d4c-5b6a-4978-8a9b-0c1d2e3f4a5b";
const AGENTS: &str = "/api/v1/identity/agents";
const MANDATES: &str = "/api/v1/identity/agent-mandates";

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

fn mandate() -> Value {
    json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "agent": {"issuerId": "agent.example"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"},
        "validUntil": "2027-01-08T00:00:00Z",
    })
}

fn keys(value: &Value) -> Vec<String> {
    value.as_object().unwrap().keys().cloned().collect()
}

#[test]
fn the_control_routes_and_values_are_on_the_table() {
    let route = |name: &str| IDENTITY_ROUTES.iter().find(|r| r.name == name).unwrap();
    for (name, method, path) in [
        (
            "revokeAllAgentMandates",
            "POST",
            format!("{MANDATES}/revoke-all"),
        ),
        (
            "createAgentMandateDelegation",
            "POST",
            format!("{MANDATES}/:mandateId/delegations"),
        ),
        (
            "getAgentMandateChain",
            "GET",
            format!("{MANDATES}/:mandateId/chain"),
        ),
        (
            "getAgentEmergencyStop",
            "GET",
            format!("{AGENTS}/policy/emergency-stop"),
        ),
        (
            "setAgentEmergencyStop",
            "PUT",
            format!("{AGENTS}/policy/emergency-stop"),
        ),
        (
            "getAgentIssuerHistory",
            "GET",
            format!("{AGENTS}/issuers/:issuerId/history"),
        ),
        (
            "listAgentEndpointDomains",
            "GET",
            format!("{AGENTS}/endpoint-domains"),
        ),
        (
            "addAgentEndpointDomain",
            "POST",
            format!("{AGENTS}/endpoint-domains"),
        ),
        (
            "removeAgentEndpointDomain",
            "DELETE",
            format!("{AGENTS}/endpoint-domains/:domainId"),
        ),
        (
            "listAgentPublisherDirectory",
            "GET",
            format!("{AGENTS}/publisher-directory"),
        ),
        (
            "enableAgentPublisherDirectoryEntry",
            "POST",
            format!("{AGENTS}/publisher-directory/:directoryId/enable"),
        ),
        (
            "disableAgentPublisherDirectoryEntry",
            "DELETE",
            format!("{AGENTS}/publisher-directory/:directoryId"),
        ),
    ] {
        assert_eq!(route(name).method, method, "{name}");
        assert_eq!(route(name).path, path, "{name}");
    }
    assert!(!route("createAgentMandate").required.contains(&"limits"));
    assert!(route("createAgentMandate").optional.contains(&"delegation"));
    assert!(
        route("listAgentMandates")
            .query
            .contains(&"parentMandateId")
    );
    assert_eq!(IDENTITY_AGENT_VERIFY_FIELDS.get(14), Some(&"include"));
    assert_eq!(
        IDENTITY_AGENT_MANDATE_CREATE_FIELDS[11..],
        ["integrity", "delegation", "confirmation"]
    );
    assert!(!IDENTITY_AGENT_DELEGATION_CREATE_FIELDS.contains(&"confirmation"));
    assert_eq!(
        IDENTITY_AGENT_MANDATE_REASON_CODES[27..],
        [
            "agent_operations_suspended",
            "issuer_inactive",
            "parent_not_active",
            "amount_not_allowed"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_OUTCOMES[14..],
        [
            "agent_operations_suspended",
            "issuer_inactive",
            "parent_not_active"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_CONSUMPTION_SKIP_REASONS.get(9),
        Some(&"agent_operations_suspended")
    );
    assert_eq!(
        IDENTITY_AGENT_RECOMMENDATION_REASON_CODES.get(8),
        Some(&"agent_operations_suspended")
    );
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_RELEASE_REASONS.get(3),
        Some(&"mandate_revoked")
    );
    assert_eq!(
        IDENTITY_AGENT_VERIFY_INCLUDE_VALUES,
        ["trust", "agentHistory"]
    );
    assert_eq!(lunixi::IDENTITY_AGENT_ENDPOINT_DOMAIN_REJECTIONS.len(), 10);
    assert_eq!(lunixi::IDENTITY_AGENT_REVOKE_ALL_BATCH_LIMIT, 500);
    assert_eq!(
        identity_agent_error_code::ALL[36..],
        [
            "identity.agent_mandate.delegation_refused",
            "identity.agent_policy.invalid_input",
            "identity.agent_history.invalid_input",
            "identity.agent_history.issuer_not_found",
            "identity.agent_registry.invalid_input",
            "identity.agent_endpoint_domain.invalid_input",
            "identity.agent_endpoint_domain.limit_reached",
            "identity.agent_endpoint_domain.not_found",
            "identity.agent_publisher_directory.invalid_input",
            "identity.agent_publisher_directory.not_found",
            "identity.agent_publisher_directory.not_enabled",
            "identity.agent_publisher_directory.entry_suspended",
            "identity.agent_publisher_directory.issuer_conflict",
        ]
    );
}

#[tokio::test]
async fn revoke_all_repeats_while_has_more() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            let data = json!({"selector": "subject", "mandatesRevoked": if index == 0 { 500 } else { 4 },
                "alreadyRevoked": 0, "reservationsReleased": 0, "sessionsEnded": 0, "processed": 500,
                "hasMore": index == 0, "batchLimit": 500});
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let request = json!({"subjectRef": "customer-test-42", "reason": "customer_request"});
    let mut revoked = 0;
    loop {
        let result = mandates.revoke_all(&request).await.unwrap();
        revoked += result["mandatesRevoked"].as_i64().unwrap();
        if result["hasMore"] != true {
            break;
        }
    }
    assert_eq!(revoked, 504);
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].path, format!("{MANDATES}/revoke-all"));
        assert_eq!(seen[0].body(), request);
    }
    for (case, body, needle) in [
        ("none", json!({}), "exactly one of subjectRef and issuerId"),
        (
            "both",
            json!({"subjectRef": "customer-test-42", "issuerId": "agent.example"}),
            "exactly one",
        ),
        (
            "subject",
            json!({"subjectRef": " customer-test-42"}),
            "subjectRef must be",
        ),
        (
            "issuer",
            json!({"issuerId": "bad issuer"}),
            "issuerId has an invalid format",
        ),
    ] {
        let message = invalid(mandates.revoke_all(&body).await, case);
        assert!(message.contains(needle), "{case}: {message}");
        assert!(!message.contains("customer-test-42"), "{case}");
    }
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn search_posts_the_customer_id_in_the_body_and_returns_a_page() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            let body = if index == 0 {
                json!({"success": true, "data": [{"id": MANDATE_ID, "status": "active"}],
                    "pageInfo": {"hasMore": true, "nextCursor": "cur_test_2"}})
            } else {
                json!({"success": true, "data": [], "pageInfo": {"hasMore": false}})
            };
            Reply::json(200, &body.to_string())
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let request = json!({"subjectRef": "customer-test-42", "status": "active", "issuerId": "agent.example",
        "limit": 20, "cursor": "cur_test_1"});
    let page = mandates.search(&request).await.unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);
    assert_eq!(page.next_cursor.as_deref(), Some("cur_test_2"));
    mandates
        .search(&json!({"subjectRef": "customer-test-42"}))
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0].path, format!("{MANDATES}/search"));
        assert!(!seen[0].path.contains("customer-test-42"));
        assert_eq!(seen[0].body(), request);
        assert_eq!(seen[1].body(), json!({"subjectRef": "customer-test-42"}));
    }
    for (case, body, needle) in [
        ("missing", json!({}), "subjectRef is required"),
        (
            "subject",
            json!({"subjectRef": " customer-test-42"}),
            "subjectRef must be",
        ),
        (
            "status",
            json!({"subjectRef": "customer-test-42", "status": "paused"}),
            "status must be one of",
        ),
        (
            "issuer",
            json!({"subjectRef": "customer-test-42", "issuerId": "bad issuer"}),
            "issuerId has an invalid format",
        ),
        (
            "limit",
            json!({"subjectRef": "customer-test-42", "limit": 101}),
            "limit must be an integer from 1 to 100",
        ),
        (
            "unknown",
            json!({"subjectRef": "customer-test-42", "parentMandateId": MANDATE_ID}),
            "does not accept this field",
        ),
    ] {
        let message = invalid(mandates.search(&body).await, case);
        assert!(message.contains(needle), "{case}: {message}");
        assert!(!message.contains("customer-test-42"), "{case}");
    }
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn emergency_stop_needs_a_reason_to_turn_on() {
    let (_server, client, seen) = recording_gateway(
        |index, _| {
            let data = if index == 1 {
                json!({"suspended": false, "version": null, "changedBy": null, "changedAt": null, "reason": null, "history": []})
            } else {
                json!({"changed": true, "suspended": index == 0, "version": 4, "history": []})
            };
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let set = agents
        .set_emergency_stop(&json!({"suspended": true, "reason": "suspected agent abuse"}))
        .await
        .unwrap();
    assert_eq!(set["changed"], true);
    assert!(agents.get_emergency_stop().await.unwrap()["version"].is_null());
    agents
        .set_emergency_stop(&json!({"suspended": false, "reason": "   "})) // a blank reason is dropped
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].method, "PUT");
        assert_eq!(seen[0].path, format!("{AGENTS}/policy/emergency-stop"));
        assert_eq!(seen[1].method, "GET");
        assert_eq!(seen[2].body(), json!({"suspended": false}));
    }
    for (case, body) in [
        ("no reason", json!({"suspended": true})),
        ("blank", json!({"suspended": true, "reason": "   "})),
        (
            "long",
            json!({"suspended": true, "reason": "r".repeat(257)}),
        ),
        ("no flag", json!({"reason": "x"})),
    ] {
        invalid(agents.set_emergency_stop(&body).await, case);
    }
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn delegation_chain_and_parent_filter() {
    let (_server, client, seen) = recording_gateway(
        |index, _| match index {
            2 => Reply::json(200, &envelope(&json!({"mandateId": CHILD_ID, "depth": 1, "ancestors": [{"id": MANDATE_ID,
                "depth": 0, "status": "active", "agentIssuerId": "agent.example", "delegatedByIssuerId": null,
                "validUntil": "2027-01-08T00:00:00.000Z"}], "children": [], "childrenHasMore": false}))),
            3 => Reply::json(200, &json!({"success": true, "data": [], "pageInfo": {"hasMore": false, "nextCursor": null}}).to_string()),
            _ => Reply::json(200, &envelope(&json!({"id": CHILD_ID, "parentMandateId": MANDATE_ID, "depth": 1,
                "delegatedByIssuerId": "agent.example", "replayed": false}))),
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let mut parent = mandate();
    parent["delegation"] = json!({"allowed": true, "maxDepth": 2});
    mandates.create(&parent).await.unwrap();
    let mut child = mandate();
    child["agent"] = json!({"issuerId": "partner-agent.example"});
    child["agentProof"] = json!({"httpSignature": signature()});
    child["idempotencyKey"] = json!("deleg-test-0001");
    assert_eq!(
        mandates
            .create_delegation(MANDATE_ID, &child)
            .await
            .unwrap()["depth"],
        1
    );
    assert_eq!(
        mandates.get_chain(CHILD_ID).await.unwrap()["ancestors"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    mandates
        .list(&json!({"parentMandateId": MANDATE_ID}))
        .await
        .unwrap();
    let mut inherited = child.clone();
    inherited.as_object_mut().unwrap().remove("limits");
    inherited["actions"] = json!([{"code": "account.balance_read"}]);
    mandates
        .create_delegation(MANDATE_ID, &inherited)
        .await
        .unwrap();
    {
        let seen = seen.lock().unwrap();
        assert_eq!(
            seen[0].body()["delegation"],
            json!({"allowed": true, "maxDepth": 2})
        );
        assert_eq!(seen[1].path, format!("{MANDATES}/{MANDATE_ID}/delegations"));
        let names = keys(&seen[1].body());
        assert!(
            names.contains(&"agentProof".to_owned())
                && names.contains(&"idempotencyKey".to_owned())
        );
        assert_eq!(seen[2].path, format!("{MANDATES}/{CHILD_ID}/chain"));
        assert_eq!(
            seen[3].path,
            format!("{MANDATES}?parentMandateId={MANDATE_ID}")
        );
        assert!(seen[4].body().get("limits").is_none());
    }
    let mut no_proof = child.clone();
    no_proof.as_object_mut().unwrap().remove("agentProof");
    assert!(
        invalid(
            mandates.create_delegation(MANDATE_ID, &no_proof).await,
            "no proof"
        )
        .contains("agentProof is required")
    );
    let mut unsigned = child.clone();
    unsigned["agentProof"] = json!({});
    assert!(
        invalid(
            mandates.create_delegation(MANDATE_ID, &unsigned).await,
            "unsigned"
        )
        .contains("agentProof.httpSignature is required")
    );
    // The no-money rule applies to a delegation as to a create.
    let mut no_limits = child.clone();
    no_limits.as_object_mut().unwrap().remove("limits");
    assert!(
        invalid(
            mandates.create_delegation(MANDATE_ID, &no_limits).await,
            "no limits"
        )
        .contains("a no-money mandate")
    );
    let mut confirmed = child.clone();
    confirmed["confirmation"] = json!({"type": "webauthn"});
    invalid(
        mandates.create_delegation(MANDATE_ID, &confirmed).await,
        "confirmation",
    );
    for (case, delegation) in [
        ("too deep", json!({"allowed": true, "maxDepth": 4})),
        ("no depth", json!({"allowed": true})),
        (
            "depth without allowed",
            json!({"allowed": false, "maxDepth": 1}),
        ),
    ] {
        let mut request = mandate();
        request["delegation"] = delegation;
        invalid(mandates.create(&request).await, case);
    }
    assert_eq!(seen.lock().unwrap().len(), 5);
}

#[tokio::test]
async fn a_mandate_without_money_needs_actions() {
    let (_server, client, seen) = recording_gateway(
        |_, _| {
            Reply::json(
                200,
                &envelope(
                    &json!({"id": MANDATE_ID, "limits": {"perTransactionMax": null,
                "totalMax": null, "currency": null, "maxCount": null}}),
                ),
            )
        },
        0,
    )
    .await;
    let mandates = client.identity().agent_mandates();
    let mut reads = mandate();
    reads.as_object_mut().unwrap().remove("limits");
    reads["actions"] = json!([{"code": "account.balance_read"}]);
    let answer = mandates.create(&reads).await.unwrap();
    assert!(answer["limits"]["currency"].is_null());
    assert!(seen.lock().unwrap()[0].body().get("limits").is_none());
    let mut bare = mandate();
    bare.as_object_mut().unwrap().remove("limits");
    assert!(invalid(mandates.create(&bare).await, "no limits").contains("a no-money mandate"));
    bare["limits"] = json!({"maxCount": 5});
    invalid(mandates.create(&bare).await, "count only");
    for (case, actions) in [
        ("custom", json!([{"code": "custom:read_points"}])),
        ("unknown", json!([{"code": "account.unknown_read"}])),
    ] {
        let mut request = mandate();
        request.as_object_mut().unwrap().remove("limits");
        request["actions"] = actions;
        invalid(mandates.create(&request).await, case);
    }
    let mut above = reads.clone();
    above["confirmationAbove"] = json!("0");
    assert!(
        invalid(mandates.create(&above).await, "confirmation above")
            .contains("confirmationAbove needs the money limits")
    );
    let mut velocity = reads.clone();
    velocity["velocity"] = json!([{"windowSeconds": 3600, "maxAmount": "1000"}]);
    assert!(
        invalid(mandates.create(&velocity).await, "velocity amount")
            .contains("maxAmount needs the money limits")
    );
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn verify_include_and_issuer_history() {
    let (_server, client, seen) = recording_gateway(
        |_, incoming| {
            if incoming.path.contains("unknown.example") {
                return Reply::json(404, r#"{"success":false,"code":"identity.agent_history.issuer_not_found","message":"Agent issuer not found."}"#);
            }
            Reply::json(200, &envelope(&json!({"trust": {"publisher": "verified", "session": {"status": "not_presented"},
                "bodyBound": false, "userConfirmed": false, "history": null}, "agentHistory": null})))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    let request = json!({"agentProof": {"httpSignature": signature()}, "surface": "mcp",
        "idempotencyKey": "verify-test-0001", "include": ["trust", "agentHistory"]});
    assert_eq!(
        agents.verify(&request).await.unwrap()["trust"]["publisher"],
        "verified"
    );
    agents
        .get_issuer_history_with("agent.example/v1:bot@x", &json!({"keyId": "kid-test"}))
        .await
        .unwrap();
    let missing = agents.get_issuer_history("unknown.example").await;
    assert!(matches!(&missing, Err(Error::Api { status: 404, code, .. })
        if code == identity_agent_error_code::HISTORY_ISSUER_NOT_FOUND));
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].body()["include"], json!(["trust", "agentHistory"]));
        assert_eq!(
            seen[1].path,
            // The same bytes as Node's encodeURIComponent("agent.example/v1:bot@x").
            format!("{AGENTS}/issuers/agent.example%2Fv1%3Abot%40x/history?keyId=kid-test")
        );
    }
    let mut unknown = request.clone();
    unknown["include"] = json!(["score"]);
    invalid(agents.verify(&unknown).await, "unknown include");
    unknown["include"] = json!(["trust", "agentHistory", "trust"]);
    invalid(agents.verify(&unknown).await, "three");
    unknown["include"] = json!(["trust", "trust"]);
    assert!(invalid(agents.verify(&unknown).await, "twice").contains("twice"));
    invalid(agents.get_issuer_history("bad issuer").await, "issuer");
    invalid(
        agents
            .get_issuer_history_with("agent.example", &json!({"keyId": "bad key"}))
            .await,
        "key",
    );
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn endpoint_domains_follow_the_server_rules() {
    let domain = json!({"id": DOMAIN_ID, "domain": "mcp.shop.example", "createdBy": "api_key:mk_test",
        "createdAt": "2026-12-08T10:00:00.000Z"});
    let (_server, client, seen) = recording_gateway(
        move |index, _| {
            let data = match index {
                0 => json!({"items": [domain.clone()], "maxItems": 50}),
                1 => json!({"added": true, "domain": domain.clone()}),
                _ => json!({"removed": true, "domain": domain.clone()}),
            };
            Reply::json(200, &envelope(&data))
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    assert_eq!(
        agents.list_endpoint_domains().await.unwrap()["maxItems"],
        50
    );
    assert_eq!(
        agents
            .add_endpoint_domain(&json!({"domain": "MCP.Shop.Example"}))
            .await
            .unwrap()["added"],
        true
    );
    assert_eq!(
        agents.remove_endpoint_domain(DOMAIN_ID).await.unwrap()["removed"],
        true
    );
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[1].body(), json!({"domain": "MCP.Shop.Example"}));
        assert_eq!(seen[2].method, "DELETE");
        assert_eq!(
            seen[2].path,
            format!("{AGENTS}/endpoint-domains/{DOMAIN_ID}")
        );
    }
    for (raw, reason) in [
        ("", "required"),
        ("https://mcp.shop.example", "scheme_not_allowed"),
        ("mcp.shop .example", "whitespace_not_allowed"),
        ("*.shop.example", "wildcard_not_allowed"),
        ("user@shop.example", "userinfo_not_allowed"),
        ("shop.example/mcp", "path_not_allowed"),
        ("[::1]", "ip_literal_not_allowed"),
        ("shop.example:0", "invalid_port"),
        ("shop.example:65536", "invalid_port"),
        ("10.0.0.1", "ip_literal_not_allowed"),
        ("::1", "ip_literal_not_allowed"),
        ("localhost", "invalid_hostname"),
        ("-shop.example", "invalid_hostname"),
        ("shop.123", "invalid_hostname"),
        ("sh_op.example", "invalid_hostname"),
    ] {
        let message = invalid(
            agents.add_endpoint_domain(&json!({"domain": raw})).await,
            raw,
        );
        assert!(message.contains(reason), "{raw}: {message}");
    }
    let long = "a".repeat(261);
    assert!(
        invalid(
            agents.add_endpoint_domain(&json!({"domain": long})).await,
            "long"
        )
        .contains("too_long")
    );
    invalid(agents.remove_endpoint_domain("domain-1").await, "domain id");
    assert_eq!(seen.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn endpoint_domains_the_server_accepts_are_sent() {
    let (_server, client, seen) = recording_gateway(
        |_, _| Reply::json(200, &envelope(&json!({"added": false}))),
        0,
    )
    .await;
    let agents = client.identity().agents();
    for valid in [
        "mcp.shop.example",
        "api.shop.example:8443",
        "shop.example.",
        " a-b.example:443 ",
    ] {
        agents
            .add_endpoint_domain(&json!({"domain": valid}))
            .await
            .unwrap();
    }
    assert_eq!(seen.lock().unwrap().len(), 4);
}

#[tokio::test]
async fn publisher_directory() {
    let entry = json!({"directoryId": "example-agent", "displayName": "Example Agent", "issuerId": "agent.example",
        "signatureAgent": "https://agent.example", "keyDirectoryUrl": "https://agent.example/keys", "status": "listed",
        "enabled": true, "issuerStatus": "active", "updatedAt": "2026-12-08T10:00:00.000Z"});
    let (_server, client, seen) = recording_gateway(
        move |index, _| match index {
            0 => Reply::json(200, &envelope(&json!({"items": [entry.clone()]}))),
            1 => Reply::json(200, &envelope(&json!({"changed": true, "entry": entry.clone()}))),
            2 => Reply::json(200, &envelope(&json!({"changed": false, "directoryId": "example-agent"}))),
            _ => Reply::json(409, r#"{"success":false,"code":"identity.agent_publisher_directory.entry_suspended","message":"Suspended."}"#),
        },
        0,
    )
    .await;
    let agents = client.identity().agents();
    assert_eq!(
        agents.list_publisher_directory().await.unwrap()["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        agents
            .enable_publisher_directory_entry("example-agent")
            .await
            .unwrap()["changed"],
        true
    );
    assert_eq!(
        agents
            .disable_publisher_directory_entry("example-agent")
            .await
            .unwrap()["changed"],
        false
    );
    let suspended = agents
        .enable_publisher_directory_entry("example-agent")
        .await;
    assert!(matches!(&suspended, Err(Error::Api { status: 409, .. })));
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[1].method, "POST");
        assert_eq!(
            seen[1].path,
            format!("{AGENTS}/publisher-directory/example-agent/enable")
        );
        assert_eq!(seen[2].method, "DELETE");
        assert_eq!(
            seen[2].path,
            format!("{AGENTS}/publisher-directory/example-agent")
        );
    }
    for id in ["Example", "-agent", &"a".repeat(65), "agent/x"] {
        invalid(agents.enable_publisher_directory_entry(id).await, id);
    }
    assert_eq!(seen.lock().unwrap().len(), 4);
}
