//! Refund to wallet: the signed refund and the read-only eligibility check
//! (mirrors node/test/refund-to-wallet.test.js).
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Reply, recording_gateway};
use lunixi::{
    Error, REFUND_TO_WALLET_ELIGIBILITY_FIELDS, REFUND_TO_WALLET_FIELDS,
    WALLET_PARTIAL_REFUND_UNSUPPORTED, refund_to_wallet_eligibility_reason,
    refund_to_wallet_match_strength, refund_to_wallet_matched_by,
};
use serde_json::{Value, json};

const INTENT: &str = "pi_01HZX";
const KEY: &str = "rtw-order-key-0001";

fn refunded(_: usize, _: &common::Incoming) -> Reply {
    Reply::json(200, r#"{"data":{"id":"pi_01HZX","status":"REFUNDED"}}"#)
}

#[test]
fn the_field_lists_and_values_match_the_gateway() {
    assert_eq!(
        REFUND_TO_WALLET_FIELDS,
        &["amount", "reason", "programId", "customerId"]
    );
    assert_eq!(
        REFUND_TO_WALLET_ELIGIBILITY_FIELDS,
        &["customerId", "programId"]
    );
    assert_eq!(
        refund_to_wallet_match_strength::ALL,
        &["STRONG", "WEAK", "NONE"]
    );
    assert_eq!(
        refund_to_wallet_matched_by::ALL,
        &["CUSTOMER_ID", "PHONE", "NONE"]
    );
    assert_eq!(
        refund_to_wallet_eligibility_reason::ALL,
        &[
            "MATCHED",
            "NO_CANDIDATE",
            "NOT_FOUND",
            "LOOKUP_UNAVAILABLE",
            "MARKETPLACE_EXCLUDED",
            "WALLET_REQUIRES_LIVE_PAYMENT"
        ]
    );
    assert_eq!(
        WALLET_PARTIAL_REFUND_UNSUPPORTED,
        "payment.refund.wallet_partial_unsupported"
    );
}

#[tokio::test]
async fn refund_to_wallet_is_signed_with_the_key_and_the_given_fields() {
    // recording_gateway checks the signature (and the Digest of a body) of every call.
    let (_server, client, seen) = recording_gateway(refunded, 0).await;
    let request = json!({
        "amount": "1500", "reason": "store credit", "programId": "wp_1", "customerId": "cust_10241"
    });
    client
        .payments()
        .refund_to_wallet(INTENT, &request, KEY)
        .await
        .unwrap();
    client
        .payments()
        .refund_to_wallet(INTENT, &json!({}), "rtw-order-key-0002")
        .await
        .unwrap();
    client
        .payments()
        .refund_to_wallet(INTENT, &json!({"amount": null}), "rtw-order-key-0003")
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        format!("/api/v1/payments/{INTENT}/refund-to-wallet")
    );
    assert_eq!(seen[0].body(), request);
    assert_eq!(
        seen[0].headers.get("idempotency-key").map(String::as_str),
        Some(KEY)
    );
    for call in &seen[1..] {
        assert!(
            call.raw.is_empty(),
            "no amount: the remaining refundable amount, no body"
        );
        assert!(!call.headers.contains_key("digest"));
        assert!(call.headers.contains_key("x-signature"));
    }
    assert_eq!(
        seen[1].headers.get("idempotency-key").map(String::as_str),
        Some("rtw-order-key-0002")
    );
}

#[tokio::test]
async fn eligibility_posts_the_customer_id_without_a_key() {
    let (_server, client, seen) = recording_gateway(
        |_, _| {
            Reply::json(
                200,
                r#"{"data":{"eligible":true,"matchedBy":"CUSTOMER_ID","matchStrength":"STRONG","maskedTarget":"A*** L***","defaultDestination":"CARD","reason":"MATCHED"}}"#,
            )
        },
        0,
    )
    .await;
    let answer = client
        .payments()
        .refund_to_wallet_eligibility(INTENT, &json!({"customerId": "cust_10241"}))
        .await
        .unwrap();
    assert_eq!(answer.data.unwrap()["defaultDestination"], "CARD");
    client
        .payments()
        .refund_to_wallet_eligibility(INTENT, &Value::Null)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(
        seen[0].path,
        format!("/api/v1/payments/{INTENT}/refund-to-wallet/eligibility")
    );
    assert_eq!(seen[0].body(), json!({"customerId": "cust_10241"}));
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    assert_eq!(seen[1].raw, b"{}", "an empty body is sent (signed)");
    assert!(seen[1].headers.contains_key("digest"));
}

#[tokio::test]
async fn refund_to_wallet_calls_are_checked_before_sending() {
    let (_server, client, seen) = recording_gateway(refunded, 0).await;
    let payments = client.payments();
    let refund_cases: Vec<(&str, Value, &str, &str)> = vec![
        (
            INTENT,
            json!({"amount": "1500"}),
            "",
            "stable idempotency key",
        ),
        (
            INTENT,
            json!({"amount": "1500"}),
            "short",
            "stable idempotency key",
        ),
        (
            INTENT,
            json!({"amount": 1500}),
            KEY,
            "positive canonical minor-unit",
        ),
        (
            INTENT,
            json!({"amount": "0"}),
            KEY,
            "positive canonical minor-unit",
        ),
        (
            INTENT,
            json!({"amount": "15.00"}),
            KEY,
            "positive canonical minor-unit",
        ),
        (
            INTENT,
            json!({"phone": "+905551112233"}),
            KEY,
            "accepts only amount",
        ),
        (
            INTENT,
            json!({"paymentIntentId": INTENT}),
            KEY,
            "accepts only amount",
        ),
        (
            INTENT,
            json!({"customerId": ""}),
            KEY,
            "customerId must be a non-empty string",
        ),
        (
            INTENT,
            json!({"programId": 7}),
            KEY,
            "programId must be a non-empty string",
        ),
        (
            INTENT,
            json!(["amount", "1500"]),
            KEY,
            "must be a JSON object",
        ),
        ("", json!({}), KEY, "resource ID"),
        ("pi/../x", json!({}), KEY, "resource ID"),
    ];
    for (id, request, key, message) in refund_cases {
        match payments.refund_to_wallet(id, &request, key).await {
            Err(Error::Invalid(text)) => assert!(text.contains(message), "{request}: {text}"),
            other => panic!("{request}: {other:?}"),
        }
    }
    let eligibility_cases: Vec<(&str, Value, &str)> = vec![
        (INTENT, json!({"amount": "1500"}), "accepts only customerId"),
        (
            INTENT,
            json!({"customerId": " "}),
            "customerId must be a non-empty string",
        ),
        (" ", json!({}), "resource ID"),
    ];
    for (id, request, message) in eligibility_cases {
        match payments.refund_to_wallet_eligibility(id, &request).await {
            Err(Error::Invalid(text)) => assert!(text.contains(message), "{request}: {text}"),
            other => panic!("{request}: {other:?}"),
        }
    }
    assert!(seen.lock().unwrap().is_empty());
}
