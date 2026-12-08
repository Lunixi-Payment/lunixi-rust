//! Mandate integrity, commit binding fields, the confirmation statement and
//! the transaction receipt (P16 / P17) against a local TLS gateway double.
//!
//! Contract source: api-gateway `dtos/create-agent-mandate.dto.ts`,
//! `dtos/agent-mandate-reservation.dto.ts`, `identity-agent.controller.ts`
//! and identity-service `agent-confirmation.policy.ts`
//! (`buildConfirmationContext`, `confirmationContextDigest`,
//! `deriveConfirmationChallenge`, `parseRecipientDisplay`). Every id, key,
//! digest and recipient here is made up.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Reply, recording_gateway};
use lunixi::{
    Error, IDENTITY_AGENT_MANDATE_INTEGRITY_FIELDS, IDENTITY_AGENT_MANDATE_REASON_CODES,
    IDENTITY_AGENT_RECOMMENDATION_REASON_CODES, IDENTITY_AGENT_RESERVATION_CHALLENGE_FIELDS,
    IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS, IDENTITY_AGENT_RESERVATION_OUTCOMES, IDENTITY_ROUTES,
    IdentityAgents, identity_agent_error_code,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const MANDATE_ID: &str = "3b2e8f4a-1c5d-4e7f-9a0b-c1d2e3f4a5b6";
const RESERVATION_ID: &str = "7c9e6679-7425-40de-944b-e07fc1f90ae7";
const CHALLENGE_ID: &str = "9a8b7c6d-5e4f-4a3b-8c2d-1e0f9a8b7c6d";

/// Computed with a throw-away copy of the backend's `canonicalJson` /
/// `confirmationContextDigest` / `deriveConfirmationChallenge`: name,
/// serverNonce, context, contextDigest, challenge.
const CASES: [(&str, &str, &str, &str, &str); 2] = [
    (
        "transfer with recipient",
        "AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8",
        r#"{"typ":"agent_confirmation_context","v":1,"mandateId":"3f1c2a7e-0b4d-4e8a-9c21-5d6e7f8a9b01","reservationId":"7a2b9c4d-1e3f-4a5b-8c6d-0e1f2a3b4c5d","action":"transfer.fast","amount":"12500","currency":"TRY","recipientHash":"a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90","argumentsDigest":"sha256:9f2c0a7e5b1d4c3a8e6f0b2d4a6c8e0f1a3b5c7d9e1f3a5b7c9d1e3f5a7b9c1d","agentIssuerId":"agent.example.com","agentKeyId":"agent-key-2026-01","expiresAt":"2026-12-08T10:05:00.000Z"}"#,
        "27af6174e22939b98abb0f4f21e974c9d0fde7d0cdb1c2e91611038e575a56c0",
        "9sfNyAp2QghhByu6twblVE2W3RYCHWX2ak7NwwZxg3g",
    ),
    (
        "action without amount or recipient",
        "__________________________________________8",
        r#"{"typ":"agent_confirmation_context","v":1,"mandateId":"5e4d3c2b-1a09-4f8e-8d7c-6b5a4f3e2d1c","reservationId":"0c9d8e7f-6a5b-4c3d-9e2f-1a0b9c8d7e6f","action":"account.balance_read","amount":null,"currency":null,"argumentsDigest":null,"agentIssuerId":"assistant.example.org","agentKeyId":null,"expiresAt":"2026-12-08T09:00:30.250Z"}"#,
        "af96debbcd57b5fed51ae9e23680857227f73193bd6eba674e025efd039ad327",
        "NcwtoU1OVV_2o66LVAf9ylMP7OB1PmkZbdHfM600X60",
    ),
];

fn answer(challenge: &str, server_nonce: &str, context_digest: &str, context: &str) -> Value {
    json!({
        "challengeId": CHALLENGE_ID, "challenge": challenge, "purpose": "reservation_commit",
        "expiresAt": "2026-12-08T10:05:00.000Z", "serverNonce": server_nonce, "contextDigest": context_digest,
        "context": serde_json::from_str::<Value>(context).unwrap(),
        "statement": {"action": "transfer.fast", "amount": "12500", "currency": "TRY",
            "recipient": "TR** **** **** **** **** **26", "agentPublisher": "agent.example.com"},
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
fn derived_challenges_verify() {
    for (name, nonce, context, digest, challenge) in CASES {
        assert!(
            IdentityAgents::verify_confirmation_challenge(&answer(
                challenge, nonce, digest, context
            )),
            "{name}"
        );
    }
    let (_, nonce, context, digest, challenge) = CASES[0];
    let upper = digest.to_uppercase();
    let padded = format!("{nonce}=");
    let tampered = [
        ("amount changed", answer(challenge, nonce, digest, &context.replace(r#""12500""#, r#""12501""#))),
        (
            "recipient hash dropped",
            answer(
                challenge,
                nonce,
                digest,
                &context.replace(
                    r#""recipientHash":"a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90","#,
                    "",
                ),
            ),
        ),
        ("other nonce", answer(challenge, CASES[1].1, digest, context)),
        ("other challenge", answer(CASES[1].4, nonce, digest, context)),
        ("upper-case digest", answer(challenge, nonce, &upper, context)),
        ("padded nonce", answer(challenge, &padded, digest, context)),
        ("short nonce", answer(challenge, "AAECAwQFBgcICQoLDA0ODw", digest, context)),
        ("context not an object", answer(challenge, nonce, digest, r#""context""#)),
        (
            "context version 2",
            answer(challenge, nonce, digest, &context.replace(r#""v":1"#, r#""v":2"#)),
        ),
        (
            "context version text",
            answer(challenge, nonce, digest, &context.replace(r#""v":1"#, r#""v":"1""#)),
        ),
        (
            "number member",
            answer(
                challenge,
                nonce,
                digest,
                &context.replace(r#""amount":"12500""#, r#""amount":12500"#),
            ),
        ),
        (
            "null context digest",
            json!({"challenge": challenge, "serverNonce": nonce, "contextDigest": null,
                "context": serde_json::from_str::<Value>(context).unwrap()}),
        ),
        (
            "mandate challenge",
            json!({"challengeId": CHALLENGE_ID, "challenge": "Y2hhbGxlbmdl", "purpose": "mandate_create", "expiresAt": "2026-12-08T10:05:00.000Z"}),
        ),
        ("not an object", json!([])),
    ];
    for (name, value) in tampered {
        assert!(
            !IdentityAgents::verify_confirmation_challenge(&value),
            "{name}"
        );
    }
    assert!(
        IdentityAgents::verify_confirmation_challenge(
            &json!({"challenge": challenge, "serverNonce": nonce, "context": serde_json::from_str::<Value>(context).unwrap()})
        ),
        "contextDigest is optional"
    );
    for (name, nonce, context, digest, challenge) in CASES {
        let context: Value = serde_json::from_str(context).unwrap();
        assert_eq!(
            IdentityAgents::confirmation_context_digest(&context).unwrap(),
            digest,
            "{name}"
        );
        assert_eq!(
            IdentityAgents::derive_confirmation_challenge(nonce, digest).unwrap(),
            challenge,
            "{name}"
        );
    }
    assert!(IdentityAgents::confirmation_context_digest(&json!([])).is_err());
    assert!(IdentityAgents::derive_confirmation_challenge(&nonce[1..], digest).is_err());
    assert!(IdentityAgents::derive_confirmation_challenge(nonce, &digest.to_uppercase()).is_err());
}

#[test]
fn every_shared_vector_verifies_and_every_rejected_answer_does_not() {
    // A byte-identical copy of the monorepo's
    // contracts/vectors/identity-confirmation-challenge.json, compared with
    // the original when that is present.
    let text = include_str!("fixtures/identity-confirmation-challenge.json");
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../contracts/vectors/identity-confirmation-challenge.json");
    if let Ok(shared) = std::fs::read_to_string(&path) {
        assert_eq!(text, shared, "{} differs from the copy", path.display());
    }
    let file: Value = serde_json::from_str(text).unwrap();
    let vectors = file["vectors"].as_array().unwrap();
    let rejected = file["rejected"].as_array().unwrap();
    assert!(vectors.len() >= 3 && rejected.len() >= 3);
    for vector in vectors {
        let name = &vector["name"];
        let canonical = vector["canonical"].as_str().unwrap();
        let canonical_digest: String = Sha256::digest(canonical.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        // The same canonical JSON: argumentsDigest is "sha256:" + its SHA-256.
        assert_eq!(
            IdentityAgents::arguments_digest(&vector["context"]).unwrap(),
            format!("sha256:{canonical_digest}"),
            "{name}"
        );
        assert_eq!(
            IdentityAgents::confirmation_context_digest(&vector["context"]).unwrap(),
            vector["contextDigest"].as_str().unwrap(),
            "{name}"
        );
        assert_eq!(
            IdentityAgents::derive_confirmation_challenge(
                vector["serverNonce"].as_str().unwrap(),
                vector["contextDigest"].as_str().unwrap()
            )
            .unwrap(),
            vector["challenge"].as_str().unwrap(),
            "{name}"
        );
        assert!(
            IdentityAgents::verify_confirmation_challenge(vector),
            "{name}"
        );
        let mut without_digest = vector.clone();
        without_digest
            .as_object_mut()
            .unwrap()
            .remove("contextDigest");
        assert!(
            IdentityAgents::verify_confirmation_challenge(&without_digest),
            "{name} without contextDigest"
        );
    }
    for answer in rejected {
        assert!(
            !IdentityAgents::verify_confirmation_challenge(answer),
            "{}",
            answer["name"]
        );
    }
}

#[tokio::test]
async fn a_challenge_with_recipient_display_carries_the_statement() {
    let (_, nonce, context, digest, challenge) = CASES[0];
    let reply = envelope(&answer(challenge, nonce, digest, context));
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let agents = client.identity().agents();
    let result = agents
        .create_reservation_confirmation_challenge_with(
            RESERVATION_ID,
            &json!({"recipientDisplay": " TR** **** **** **** **** **26 "}),
        )
        .await
        .unwrap();
    assert!(IdentityAgents::verify_confirmation_challenge(&result));
    assert_eq!(
        result["statement"]["recipient"],
        "TR** **** **** **** **** **26"
    );
    agents
        .create_reservation_confirmation_challenge(RESERVATION_ID)
        .await
        .unwrap();

    let refusals = [
        (" \t ", "recipientDisplay must be 1 to 128 characters"),
        ("", "recipientDisplay must be 1 to 128 characters"),
        (
            "*".repeat(129).leak() as &str,
            "recipientDisplay must be 1 to 128 characters",
        ),
        (
            format!(" {}", "*".repeat(128)).leak() as &str,
            "recipientDisplay must be 1 to 128 characters",
        ),
        ("A***\u{7}Y****", "recipientDisplay has an invalid format"),
        (
            "A***\u{2028}Y****",
            "recipientDisplay has an invalid format",
        ),
        (
            "TR33 0006 1005 1978 6457 8413 26",
            "recipientDisplay must be masked: at most 6 digits",
        ),
        (
            "**** **** \u{661}\u{662}\u{663}\u{664}\u{665}\u{666}\u{667}",
            "recipientDisplay must be masked: at most 6 digits",
        ),
    ];
    for (display, expected) in refusals {
        let message = invalid(
            agents
                .create_reservation_confirmation_challenge_with(
                    RESERVATION_ID,
                    &json!({"recipientDisplay": display}),
                )
                .await,
            expected,
        );
        assert_eq!(message, expected);
        assert!(!message.contains("TR33"));
    }
    invalid(
        agents
            .create_reservation_confirmation_challenge_with(
                RESERVATION_ID,
                &json!({"recipientDisplay": format!("ab{}", "\u{1F600}".repeat(64))}),
            )
            .await,
        "130 UTF-16 code units",
    );
    invalid(
        agents
            .create_reservation_confirmation_challenge_with(RESERVATION_ID, &json!({"other": "x"}))
            .await,
        "unknown field",
    );
    agents
        .create_reservation_confirmation_challenge_with(
            RESERVATION_ID,
            &json!({"recipientDisplay": "\u{e9}".repeat(128)}),
        )
        .await
        .unwrap();

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(
        seen[0].path,
        format!("/api/v1/identity/agents/reservations/{RESERVATION_ID}/confirmation-challenge")
    );
    assert_eq!(
        seen[0].body(),
        json!({"recipientDisplay": " TR** **** **** **** **** **26 "})
    );
    assert!(seen[1].raw.is_empty(), "no recipient sends no body");
}

#[tokio::test]
async fn a_commit_carries_the_binding_fields() {
    let step = json!({"mandateId": MANDATE_ID, "reservationId": RESERVATION_ID, "outcome": "recipient_mismatch",
        "applied": false, "replayed": false, "reservationStatus": "reserved", "status": "active",
        "consumedTotal": "0", "consumedCount": 0, "availableTotal": "200000", "userConfirmed": true});
    let reply = envelope(&step);
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let agents = client.identity().agents();
    let answer = agents
        .commit_reservation(
            RESERVATION_ID,
            &json!({"amount": "12500", "idempotencyKey": "commit-test-0201", "currency": "TRY",
                "action": "transfer.fast", "recipientRef": "beneficiary-42", "agentKeyId": "agent-key-2026-01"}),
        )
        .await
        .unwrap();
    assert_eq!(answer["outcome"], "recipient_mismatch");
    let cases = [
        (json!({"currency": "try"}), "currency must be"),
        (
            json!({"action": "Transfer.Fast"}),
            "action has an invalid format",
        ),
        (
            json!({"recipientRef": " beneficiary-42"}),
            "recipientRef has an invalid format",
        ),
        (
            json!({"recipientRef": "r".repeat(257)}),
            "recipientRef has an invalid format",
        ),
        (
            json!({"agentKeyId": "agent key"}),
            "agentKeyId has an invalid format",
        ),
        (
            json!({"agentKeyId": "k".repeat(129)}),
            "agentKeyId has an invalid format",
        ),
    ];
    for (mut request, expected) in cases {
        request["idempotencyKey"] = json!("commit-test-0202");
        let message = invalid(
            agents.commit_reservation(RESERVATION_ID, &request).await,
            expected,
        );
        assert!(message.contains(expected), "{expected}: {message}");
        assert!(!message.contains("beneficiary"));
    }
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].body(),
        json!({"amount": "12500", "idempotencyKey": "commit-test-0201", "currency": "TRY",
            "action": "transfer.fast", "recipientRef": "beneficiary-42", "agentKeyId": "agent-key-2026-01"})
    );
}

#[tokio::test]
async fn a_mandate_carries_integrity() {
    let reply = envelope(&json!({"id": MANDATE_ID, "integrity": {"requireBodyBound": true}}));
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let mandates = client.identity().agent_mandates();
    let request = json!({
        "subject": {"type": "account", "id": "customer-test-42"},
        "agent": {"issuerId": "agent.example"},
        "limits": {"perTransactionMax": "50000", "totalMax": "200000", "currency": "TRY"},
        "validUntil": "2027-01-08T00:00:00.000Z",
        "integrity": {"requireBodyBound": true},
        "actions": [
            {"code": "transfer.fast", "requireBodyBound": false},
            {"code": "payment.card", "requireBodyBound": true},
            {"code": "account.balance_read"},
        ],
    });
    let mandate = mandates.create(&request).await.unwrap();
    assert_eq!(mandate["integrity"]["requireBodyBound"], true);
    let cases = [
        (json!({}), "integrity.requireBodyBound is required"),
        (
            json!({"requireBodyBound": "yes"}),
            "integrity.requireBodyBound must be a boolean",
        ),
        (
            json!({"requireBodyBound": true, "other": 1}),
            "integrity does not accept this field",
        ),
        (json!(true), "integrity must be a JSON object"),
    ];
    for (integrity, expected) in cases {
        let mut bad = request.clone();
        bad["integrity"] = integrity;
        let message = invalid(mandates.create(&bad).await, expected);
        assert!(message.contains(expected), "{expected}: {message}");
    }
    let mut bad_action = request.clone();
    bad_action["actions"][0]["requireBodyBound"] = json!("no");
    assert!(
        invalid(mandates.create(&bad_action).await, "action flag")
            .contains("actions[].requireBodyBound must be a boolean")
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    let body = seen[0].body();
    assert_eq!(body["integrity"], json!({"requireBodyBound": true}));
    assert_eq!(body["actions"][0]["requireBodyBound"], false);
    assert_eq!(body["actions"][1]["requireBodyBound"], true);
    assert!(body["actions"][2].get("requireBodyBound").is_none());
}

#[tokio::test]
async fn the_receipt_of_a_committed_hold() {
    let receipt = json!({
        "reservationId": RESERVATION_ID, "mandateId": MANDATE_ID,
        "receipt": {"typ": "agent_transaction_receipt", "v": 1, "merchantId": "merchant-test-1",
            "agentVerification": {"verificationId": "agv_0123456789abcdef0123456789abcdef", "bodyBound": true},
            "confirmation": null, "committedAt": "2026-12-08T10:02:00.000Z"},
        "receiptDigest": "ef".repeat(32), "signingAlg": "ES256", "verifiable": true,
        "receiptJws": "eyJhbGciOiJFUzI1NiJ9.e30.c2ln", "signingKid": "kid-es-1", "createdAt": "2026-12-08T10:02:00.000Z",
    });
    let reply = envelope(&receipt);
    let (_server, client, seen) = recording_gateway(move |_, _| Reply::json(200, &reply), 0).await;
    let view = client
        .identity()
        .agents()
        .get_reservation_receipt(&format!(" {RESERVATION_ID} "))
        .await
        .unwrap();
    assert_eq!(view["verifiable"], true);
    assert_eq!(view["receipt"]["agentVerification"]["bodyBound"], true);
    assert!(
        invalid(
            client
                .identity()
                .agents()
                .get_reservation_receipt("42")
                .await,
            "id"
        )
        .contains("reservationId")
    );
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].method, "GET");
        assert_eq!(
            seen[0].path,
            format!("/api/v1/identity/agents/reservations/{RESERVATION_ID}/receipt")
        );
    }

    for code in [
        identity_agent_error_code::RECEIPT_NOT_FOUND,
        identity_agent_error_code::RESERVATION_NOT_FOUND,
    ] {
        let body = json!({"success": false, "code": code, "message": "Not found."}).to_string();
        let (_server, client, _seen) =
            recording_gateway(move |_, _| Reply::json(404, &body), 0).await;
        let result = client
            .identity()
            .agents()
            .get_reservation_receipt(RESERVATION_ID)
            .await;
        assert!(
            matches!(&result, Err(Error::Api { status: 404, code: got, .. }) if got == code),
            "{code}: {result:?}"
        );
    }
}

#[test]
fn the_new_values_and_routes() {
    let receipt = IDENTITY_ROUTES
        .iter()
        .find(|route| route.name == "getAgentReservationReceipt")
        .unwrap();
    assert_eq!(receipt.method, "GET");
    assert_eq!(
        receipt.path,
        "/api/v1/identity/agents/reservations/:reservationId/receipt"
    );
    assert!(
        IDENTITY_ROUTES
            .iter()
            .find(|route| route.name == "createAgentReservationConfirmationChallenge")
            .unwrap()
            .optional_body
    );
    assert_eq!(
        IDENTITY_AGENT_MANDATE_REASON_CODES.get(26),
        Some(&"body_not_bound")
    );
    assert_eq!(
        IDENTITY_AGENT_RECOMMENDATION_REASON_CODES.get(7),
        Some(&"body_not_bound")
    );
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_OUTCOMES[10..14],
        [
            "currency_mismatch",
            "action_mismatch",
            "recipient_mismatch",
            "agent_key_mismatch"
        ]
    );
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS
            [IDENTITY_AGENT_RESERVATION_COMMIT_FIELDS.len() - 4..],
        ["currency", "action", "recipientRef", "agentKeyId"]
    );
    assert_eq!(
        IDENTITY_AGENT_RESERVATION_CHALLENGE_FIELDS,
        ["recipientDisplay"]
    );
    assert_eq!(
        IDENTITY_AGENT_MANDATE_INTEGRITY_FIELDS,
        ["requireBodyBound"]
    );
}
