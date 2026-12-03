#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Reply, Server, validate_signature, with_order_details};
use lunixi::{
    CreatePaymentLinkRequest, DIRECT_METHOD_PAYMENT_FIELDS, DirectMethodPaymentBody,
    DirectMethodPaymentRequest, Error, InstallmentOptionsRequest,
    PAYMENT_CONNECTION_STATUS_CHANGED_FIELDS, PAYMENT_LINK_CREATE_ONLY_FIELDS, PaymentConnection,
    ROUTING_PIN_FIELDS, RoutingPin, RoutingPinResult, SPLIT_PAYMENT_LEG_FIELDS,
    SUBSCRIPTION_ROUTING_BLOCK_FIELDS, SUBSCRIPTION_ROUTING_FIELDS,
    SUBSCRIPTION_ROUTING_PIN_BLOCKED_FIELDS, SubscriptionRouting, payment_connection_events,
    payment_connection_status, payment_link_usage, routing_pin_error_code, routing_pin_mismatch,
    routing_pin_mode, routing_pin_outcome, routing_pin_reason, subscription_events,
};
use serde_json::json;
use std::sync::{Arc, Mutex};

const CREDENTIAL: &str = "8b1f2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";
const TOKEN: &str = r#"{"access_token":"at_TEST_fixture","expires_in":1800}"#;

#[test]
fn values_match_the_contract() {
    assert_eq!(routing_pin_mode::ALL, ["PREFER", "STRICT"]);
    assert_eq!(routing_pin_outcome::ALL, ["APPLIED", "FALLBACK"]);
    assert_eq!(
        routing_pin_error_code::PIN_NOT_ELIGIBLE,
        "payment.routing.pin_not_eligible"
    );
    assert_eq!(
        payment_connection_events::STATUS_CHANGED,
        "payment.connection.status_changed"
    );
    assert_eq!(
        routing_pin_error_code::PIN_VIOLATION,
        "payment.routing.pin_violation"
    );
    assert_eq!(
        routing_pin_mismatch::ALL,
        [
            "PROVIDER_CREDENTIAL",
            "BLOCK_PROVIDER",
            "PAYMENT_METHOD",
            "ENVIRONMENT"
        ]
    );
    assert_eq!(
        payment_connection_status::ALL,
        ["ACTIVE", "MAINTENANCE", "INACTIVE", "DELETED"]
    );
    assert_eq!(
        PAYMENT_CONNECTION_STATUS_CHANGED_FIELDS,
        [
            "credentialId",
            "merchantId",
            "providerCode",
            "displayName",
            "environment",
            "status",
            "previousStatus"
        ]
    );
    assert_eq!(
        subscription_events::ROUTING_PIN_BLOCKED,
        "subscription.routing_pin_blocked"
    );
    assert_eq!(SUBSCRIPTION_ROUTING_FIELDS, ["requested", "blocked"]);
    assert_eq!(SUBSCRIPTION_ROUTING_BLOCK_FIELDS, ["code", "reason", "at"]);
    assert_eq!(
        SUBSCRIPTION_ROUTING_PIN_BLOCKED_FIELDS,
        [
            "subscriptionId",
            "invoiceId",
            "routing",
            "code",
            "reason",
            "blockedAt"
        ]
    );
    assert_eq!(ROUTING_PIN_FIELDS, ["providerCode", "credentialId", "mode"]);
    assert!(DIRECT_METHOD_PAYMENT_FIELDS.contains(&"routing"));
    assert!(SPLIT_PAYMENT_LEG_FIELDS.contains(&"routing"));
    assert_eq!(PAYMENT_LINK_CREATE_ONLY_FIELDS, ["environment"]);
}

#[test]
fn an_invalid_pin_is_refused_locally() {
    for pin in [
        RoutingPin::default(),
        RoutingPin::credential("not-a-uuid"),
        RoutingPin::provider("test_bank").with_mode("ALWAYS"),
        RoutingPin::provider("bad code"),
    ] {
        assert!(matches!(pin.validate(), Err(Error::Invalid(_))), "{pin:?}");
    }
    RoutingPin::credential(CREDENTIAL)
        .with_mode(routing_pin_mode::STRICT)
        .validate()
        .unwrap();
}

#[test]
fn direct_payment_pin_rules() {
    let card = with_order_details(
        json!({"paymentMethod":"CARD","amount":"10000","currency":"TRY","orderId":"o-1",
               "card":{"cardUserKey":"u","cardToken":"t"},"routing":{"credentialId":CREDENTIAL}}),
        "10000",
    );
    card.to_body().unwrap();
    let wallet = with_order_details(
        json!({"paymentMethod":"WALLET","amount":"10000","currency":"TRY","orderId":"o-1",
               "wallet":{"providerCode":"wallet_a"},"routing":{"providerCode":"wallet_b"}}),
        "10000",
    );
    assert!(matches!(wallet.to_body(), Err(Error::Invalid(_))));
    let transfer = DirectMethodPaymentRequest::new("10000", "TRY", "o-1")
        .with_method_fields("BANK_TRANSFER", None, json!({"bankCode":"0062"}))
        .with_routing(&RoutingPin::credential(CREDENTIAL));
    assert!(matches!(transfer.to_body(), Err(Error::Invalid(_))));
    let unknown = with_order_details(
        json!({"paymentMethod":"CARD","amount":"10000","currency":"TRY","orderId":"o-1",
               "card":{"cardToken":"t"},"routing":{"providerCode":"p","extra":"x"}}),
        "10000",
    );
    assert!(matches!(unknown.to_body(), Err(Error::Invalid(_))));
}

#[test]
fn installment_quote_serializes_the_pin() {
    let request = InstallmentOptionsRequest::new("1000", "TRY")
        .with_routing(RoutingPin::provider("test_bank"));
    assert_eq!(
        serde_json::to_value(&request).unwrap()["routing"],
        json!({"providerCode":"test_bank"})
    );
}

#[tokio::test]
async fn connections_are_listed_with_a_signed_get() {
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let server = Server::start(move |r| {
        validate_signature(&r);
        if r.path == "/api/v1/auth/token" {
            return Reply::json(200, TOKEN);
        }
        log.lock().unwrap().push((r.method.clone(), r.path.clone()));
        Reply::json(
            200,
            r#"{"data":{"connections":[{"credentialId":"8b1f2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d","providerCode":"p","status":"MAINTENANCE","supports3DS":true}]}}"#,
        )
    })
    .await;
    let client = server.client();
    let response = client
        .payments()
        .connections()
        .list(Some("QR"))
        .await
        .unwrap();
    let rows = PaymentConnection::list_from(&response);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, payment_connection_status::MAINTENANCE);
    assert!(rows[0].supports_3ds);
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0],
        (
            "GET".to_owned(),
            "/api/v1/payments/connections?paymentMethod=QR_CODE".to_owned()
        )
    );
}

#[test]
fn routing_result_keeps_an_unknown_reason() {
    let result = RoutingPinResult::from_data(
        &json!({"routing":{"requested":{"providerCode":"p"},"outcome":"FALLBACK","reason":"NEW_REASON"}}),
    )
    .unwrap();
    assert_eq!(result.outcome, routing_pin_outcome::FALLBACK);
    assert_eq!(result.reason.as_deref(), Some("NEW_REASON"));
    assert_eq!(result.requested.provider_code.as_deref(), Some("p"));
    assert!(RoutingPinResult::from_data(&json!({"paymentId":"p"})).is_none());
}

#[test]
fn an_installment_quote_the_strict_target_does_not_offer_keeps_routing_without_an_outcome() {
    let result = RoutingPinResult::from_data(&json!({"binding": false, "routing": {
        "requested": {"providerCode": null, "credentialId": CREDENTIAL, "mode": "STRICT"},
        "outcome": null,
        "reason": "MAINTENANCE"
    }}))
    .unwrap();
    assert_eq!(result.outcome, "");
    assert_eq!(
        result.reason.as_deref(),
        Some(routing_pin_reason::MAINTENANCE)
    );
    assert_eq!(result.requested.credential_id.as_deref(), Some(CREDENTIAL));
}

#[test]
fn a_payment_link_pin_is_checkout_routing() {
    use lunixi::PaymentLinkBody;
    let body =
        CreatePaymentLinkRequest::fixed(payment_link_usage::SINGLE_USE, "1000", "TRY", "Order")
            .with_routing(&RoutingPin::credential(CREDENTIAL))
            .with_checkout(true, vec![], None)
            .to_body()
            .unwrap();
    assert!(body.get("routing").is_none());
    assert_eq!(
        body["checkout"]["routing"],
        json!({"credentialId": CREDENTIAL})
    );
    assert_eq!(body["checkout"]["requireThreeDs"], json!(true));
    let bad = json!({"usage": "SINGLE_USE", "amountMode": "FIXED", "currency": "TRY", "title": "Order",
        "amountMinor": "1000", "checkout": {"routing": {"mode": "STRICT"}}});
    assert!(PaymentLinkBody::to_body(&bad).is_err());
    let top = json!({"usage": "SINGLE_USE", "amountMode": "FIXED", "currency": "TRY", "title": "Order",
        "amountMinor": "1000", "routing": {"credentialId": CREDENTIAL}});
    assert!(PaymentLinkBody::to_body(&top).is_err());
}

#[tokio::test]
async fn subscription_update_routing_sends_a_pin_or_null() {
    let seen = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let server = Server::start(move |r| {
        if r.path == "/api/v1/auth/token" {
            return Reply::json(200, TOKEN);
        }
        log.lock().unwrap().push((r.method.clone(), r.path.clone(), String::from_utf8(r.body.clone()).unwrap()));
        Reply::json(
            200,
            r#"{"data":{"id":"sub_1","status":"PAST_DUE","routing":{"requested":{"providerCode":null,"credentialId":"8b1f2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d","mode":"STRICT"},"blocked":{"code":"payment.routing.pin_not_eligible","reason":"TWO_D_NOT_SUPPORTED","at":"2026-11-25T10:00:00.000Z"}}}}"#,
        )
    })
    .await;
    let client = server.client();
    let pin = RoutingPin::credential(CREDENTIAL).with_mode(routing_pin_mode::STRICT);
    let subscription = client
        .subscriptions()
        .update_routing("sub_1", Some(&pin), Some("new account"))
        .await
        .unwrap();
    client
        .subscriptions()
        .update_routing("sub_1", None, None)
        .await
        .unwrap();
    let routing = SubscriptionRouting::from_data(&subscription).unwrap();
    assert!(routing.blocked());
    assert_eq!(
        routing.block_code.as_deref(),
        Some(routing_pin_error_code::PIN_NOT_ELIGIBLE)
    );
    assert_eq!(routing.requested.credential_id.as_deref(), Some(CREDENTIAL));
    {
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].0, "POST");
        assert_eq!(
            seen[0].1,
            "/api/v1/subscriptions/subscriptions/sub_1/routing"
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[0].2).unwrap(),
            json!({"routing": {"credentialId": CREDENTIAL, "mode": "STRICT"}, "reason": "new account"})
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&seen[1].2).unwrap(),
            json!({"routing": null})
        );
    }
    let long = "x".repeat(501);
    assert!(
        client
            .subscriptions()
            .update_routing("sub_1", None, Some(&long))
            .await
            .is_err()
    );
    assert!(
        client
            .subscriptions()
            .update_routing("sub_1", Some(&RoutingPin::default()), None)
            .await
            .is_err()
    );
}
