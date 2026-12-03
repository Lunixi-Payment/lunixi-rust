#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway};
use lunixi::{
    Error, FRAUD_EVENT_TYPES, UK_CLAIM_DEADLINE_KINDS, UK_CLAIM_FIELDS, UK_CLAIM_PAYMENT_FIELDS,
    fraud_events,
};
use serde_json::{Value, json};

fn created(_: usize, r: &Incoming) -> Reply {
    if r.path.starts_with("/api/v1/fraud/decision-logs") {
        return Reply::json(200, r#"{"data":[],"pageInfo":{}}"#);
    }
    Reply::json(
        201,
        r#"{"success":true,"data":{"id":"claim_1","caseId":"case_1","regime":"UK_APP_FPS","claimState":"open","channel":"api","deadlineAlerts":[]}}"#,
    )
}

fn uk_claim() -> Value {
    json!({
        "role": "sending",
        "reportedAt": "2026-11-24T09:15:00Z",
        "externalClaimRef": "RCMS-2026-000123",
        "payerType": "individual",
        "scamType": "impersonation_bank_police",
        "payments": [{
            "executedAt": "2026-11-23T16:02:00Z",
            "amountMinor": "250000",
            "scheme": "faster_payments",
            "receivingPspCode": "040004"
        }]
    })
}

fn with(field: &str, value: Value) -> Value {
    let mut claim = uk_claim();
    claim[field] = value;
    claim
}

fn invalid<T: std::fmt::Debug>(result: lunixi::Result<T>, case: &str) {
    assert!(
        matches!(result, Err(Error::Invalid(_))),
        "{case}: {result:?}"
    );
}

#[tokio::test]
async fn uk_claims_open_posts_the_claim_with_x_actor_id() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let response = client
        .fraud()
        .uk_claims()
        .open(uk_claim(), "analyst.7")
        .await
        .unwrap();
    let claim = response.data.unwrap();
    assert_eq!(claim["id"], "claim_1");
    assert_eq!(claim["channel"], "api");
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/fraud/uk-claims");
    assert_eq!(seen[0].headers["x-actor-id"], "analyst.7");
    assert_eq!(seen[0].body()["payments"][0]["amountMinor"], "250000");
    assert_eq!(seen[0].body(), uk_claim());
}

#[tokio::test]
async fn uk_claims_open_requires_a_valid_actor_id_before_any_request() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let too_long = "x".repeat(65);
    for actor in ["", "   ", "a:b", "a b", too_long.as_str()] {
        invalid(
            client.fraud().uk_claims().open(uk_claim(), actor).await,
            actor,
        );
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn uk_claims_open_rejects_bad_bodies_locally() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let open = |claim: Value| {
        let client = &client;
        async move { client.fraud().uk_claims().open(claim, "analyst.7").await }
    };
    invalid(open(with("merchantId", json!("other"))).await, "merchantId");
    invalid(open(with("tenantId", json!("other"))).await, "tenantId");
    let mut numeric = uk_claim();
    numeric["payments"][0]["amountMinor"] = json!(250000);
    invalid(open(numeric).await, "numeric payment amount");
    invalid(
        open(with("payerAnnualIncomeGbpMinor", json!(3_000_000))).await,
        "numeric income",
    );
    invalid(
        open(with("payerTurnoverOrBalanceEurMinor", json!("1.5"))).await,
        "decimal turnover",
    );
    invalid(open(with("currency", json!("EUR"))).await, "EUR");
    invalid(open(with("payments", json!([]))).await, "no payments");
    let too_many: Vec<Value> = (0..201)
        .map(|_| uk_claim()["payments"][0].clone())
        .collect();
    invalid(
        open(with("payments", json!(too_many))).await,
        "201 payments",
    );
    invalid(open(with("role", json!("payer"))).await, "role");
    let mut no_role = uk_claim();
    no_role.as_object_mut().unwrap().remove("role");
    invalid(open(no_role).await, "missing role");
    invalid(
        open(with("reportedAt", json!("yesterday"))).await,
        "reportedAt",
    );
    invalid(
        open(with("payerStaffCount", json!(2.5))).await,
        "staff count",
    );
    invalid(open(with("scamType", json!("phishing"))).await, "scamType");
    let mut unknown_payment = uk_claim();
    unknown_payment["payments"][0]["merchantId"] = json!("other");
    invalid(open(unknown_payment).await, "unknown payment field");
    let mut no_amount = uk_claim();
    no_amount["payments"][0]
        .as_object_mut()
        .unwrap()
        .remove("amountMinor");
    invalid(open(no_amount).await, "missing amountMinor");
    let mut no_date = uk_claim();
    no_date["payments"][0]
        .as_object_mut()
        .unwrap()
        .remove("executedAt");
    invalid(open(no_date).await, "missing executedAt");
    invalid(open(json!([])).await, "not an object");
    assert!(seen.lock().unwrap().is_empty());

    let max: Vec<Value> = (0..200)
        .map(|_| uk_claim()["payments"][0].clone())
        .collect();
    let mut full = with("payments", json!(max));
    full["currency"] = json!("GBP");
    full["payerStaffCount"] = json!(4);
    full["payerAnnualIncomeGbpMinor"] = json!("0");
    open(full).await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn x_actor_id_is_not_sent_on_other_fraud_calls() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    client.fraud().decisions(vec![]).await.unwrap();
    let seen = seen.lock().unwrap();
    assert!(seen[0].path.starts_with("/api/v1/fraud/decision-logs"));
    assert!(!seen[0].headers.contains_key("x-actor-id"));
}

#[test]
fn uk_claim_values_and_deadline_event() {
    assert_eq!(fraud_events::UK_CLAIM_DEADLINE, "fraud.uk_claim.deadline");
    assert_eq!(
        FRAUD_EVENT_TYPES.last(),
        Some(&fraud_events::UK_CLAIM_DEADLINE)
    );
    assert_eq!(FRAUD_EVENT_TYPES.len(), 8);
    assert_eq!(
        UK_CLAIM_DEADLINE_KINDS,
        ["receiving_notify", "reimburse", "hard_close"]
    );
    for forbidden in ["merchantId", "tenantId"] {
        assert!(!UK_CLAIM_FIELDS.contains(&forbidden));
        assert!(!UK_CLAIM_PAYMENT_FIELDS.contains(&forbidden));
    }
}

/// The value lists match the catalog (`contracts/products/fraud.json`) in
/// order; a copy of this crate without the catalog skips the check.
#[test]
fn uk_claim_values_match_the_catalog() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../contracts/products/fraud.json");
    let Ok(raw) = std::fs::read(&path) else {
        eprintln!("fraud catalog not found; value parity skipped");
        return;
    };
    let catalog: Value = serde_json::from_slice(&raw).unwrap();
    let lists: &[(&str, &[&str])] = &[
        ("UK_CLAIM_FIELDS", UK_CLAIM_FIELDS),
        ("UK_CLAIM_PAYMENT_FIELDS", UK_CLAIM_PAYMENT_FIELDS),
        ("UK_CLAIM_ROLES", lunixi::UK_CLAIM_ROLES),
        ("UK_CLAIM_PAYER_TYPES", lunixi::UK_CLAIM_PAYER_TYPES),
        ("UK_CLAIM_REPORTED_BY", lunixi::UK_CLAIM_REPORTED_BY),
        ("UK_CLAIM_SCAM_TYPES", lunixi::UK_CLAIM_SCAM_TYPES),
        ("UK_CLAIM_SCHEMES", lunixi::UK_CLAIM_SCHEMES),
        ("UK_CLAIM_DEADLINE_KINDS", UK_CLAIM_DEADLINE_KINDS),
        ("FRAUD_EVENT_TYPES", FRAUD_EVENT_TYPES),
    ];
    for (name, values) in lists {
        let expected: Vec<&str> = catalog["groups"][name]["values"]
            .as_array()
            .unwrap_or_else(|| panic!("{name} in the catalog"))
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(*values, expected.as_slice(), "{name}");
    }
}
