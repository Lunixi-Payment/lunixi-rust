//! Wallet customer session (`customer_sessions()`) and the portal BFF client
//! (`portal()`) against a local TLS gateway double. Ids, tokens and values
//! are synthetic.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Log, Reply, Seen, Server, validate_signature};
use lunixi::{
    Client, Error, InMemoryWalletCustomerTokenStore, WALLET_CUSTOMER_PASSWORD_POLICY_CODES,
    WALLET_PORTAL_ROUTES, WalletCustomerSessionErrorKind, WalletCustomerTokenRecord,
    WalletCustomerTokenStore, wallet_customer_session_error_code, wallet_portal_route,
    wallet_route,
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

const PROGRAM: &str = "10000000-0000-4000-8000-000000000001";
const CHALLENGE: &str = "b0000000-0000-4000-8000-00000000000b";
const OPERATION: &str = "50000000-0000-4000-8000-000000000005";
const ACCOUNT: &str = "40000000-0000-4000-8000-000000000004";
const QR: &str = "70000000-0000-4000-8000-000000000007";
const LOYALTY: &str = "c0000000-0000-4000-8000-00000000000c";
const CUSTOMER_KEY: &str = "10000000-0000-4000-8000-000000000001:cust-1";
const REFRESH_PATH: &str = "/api/v1/wallet/customer-sessions/refresh";

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn target() -> Value {
    json!({"programId": PROGRAM, "externalCustomerId": "cust-1", "clientInstanceId": "wp-7f3c9a1e2b4d"})
}

fn with(mut base: Value, extra: Value) -> Value {
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

fn start() -> Value {
    with(
        target(),
        json!({"clientLabel": "Mağaza: example.com", "locale": "tr"}),
    )
}

fn issued(n: u32) -> Value {
    json!({
        "tokenType": "Bearer",
        "accessToken": format!("at_cust_access_{n}"),
        "refreshToken": format!("at_custr_refresh_{n}"),
        "sessionId": "cs_session_1",
        "expiresIn": 900,
        "refreshExpiresAt": now() + 30 * 86400,
    })
}

fn stored(n: u32, expires_at: i64) -> WalletCustomerTokenRecord {
    WalletCustomerTokenRecord {
        access_token: format!("at_cust_access_{n}"),
        refresh_token: format!("at_custr_refresh_{n}"),
        session_id: Some("cs_session_1".to_owned()),
        expires_at,
        refresh_expires_at: now() + 30 * 86400,
    }
}

fn envelope(data: Value) -> Reply {
    Reply::json(200, &json!({"status": "success", "data": data}).to_string())
}

fn error(status: u16, code: &str) -> Reply {
    Reply::json(status, &json!({"code": code, "message": "x"}).to_string())
}

fn ok(_: &Incoming) -> Reply {
    envelope(json!({"ok": true}))
}

/// Answers the merchant token and records every other call after checking
/// its signature (the bearer is not asserted: portal calls carry the
/// customer's). Returns the merchant token call count too.
async fn gateway(
    reply: impl Fn(&Incoming) -> Reply + Send + Sync + 'static,
    max_retries: u8,
) -> (Server, Client, Log, Arc<AtomicUsize>) {
    let seen: Log = Arc::new(Mutex::new(vec![]));
    let log = seen.clone();
    let tokens = Arc::new(AtomicUsize::new(0));
    let token_calls = tokens.clone();
    let server = Server::start(move |r| {
        validate_signature(&r);
        if r.path == "/api/v1/auth/token" {
            token_calls.fetch_add(1, Ordering::SeqCst);
            return Reply::json(
                200,
                r#"{"access_token":"at_TEST_fixture","expires_in":1800}"#,
            );
        }
        let answer = reply(&r);
        log.lock().unwrap().push(Seen {
            method: r.method.clone(),
            path: r.path.clone(),
            headers: r.headers.clone(),
            raw: r.body.clone(),
        });
        answer
    })
    .await;
    let mut config = server.config();
    config.max_retries = max_retries;
    let client = Client::new(config).unwrap();
    (server, client, seen, tokens)
}

fn bearer(seen: &Seen) -> &str {
    seen.headers["authorization"]
        .strip_prefix("Bearer ")
        .unwrap()
}

// ── Route table ──────────────────────────────────────────────────────────

#[test]
fn the_customer_session_routes_match_the_gateway_contract() {
    let start = wallet_route("startCustomerSession").unwrap();
    assert_eq!(
        (start.method, start.path, start.idempotency_key),
        ("POST", "/api/v1/wallet/customer-sessions", true)
    );
    assert_eq!(
        start.required,
        [
            "programId",
            "externalCustomerId",
            "clientInstanceId",
            "clientLabel",
            "locale"
        ]
    );
    assert_eq!(start.optional, ["password"]);
    let resend = wallet_route("resendCustomerSession").unwrap();
    assert!(!resend.idempotency_key && resend.idempotency_key_optional);
    assert_eq!(
        resend.required,
        [
            "programId",
            "externalCustomerId",
            "clientInstanceId",
            "challengeId"
        ]
    );
    let complete = wallet_route("completeCustomerSession").unwrap();
    assert!(complete.idempotency_key_optional);
    assert_eq!(complete.optional, ["newPassword", "locale"]);
    let refresh = wallet_route("refreshCustomerSession").unwrap();
    assert_eq!(refresh.idempotency_key_rule(), "none");
    assert_eq!(refresh.required, ["refreshToken"]);
    let revoke = wallet_route("revokeCustomerSession").unwrap();
    assert_eq!(revoke.method, "DELETE");
    assert!(revoke.required.is_empty() && !revoke.has_body());
    assert_eq!(
        revoke.query,
        [
            "programId",
            "externalCustomerId",
            "clientInstanceId",
            "reason"
        ]
    );
    assert_eq!(
        revoke.required_query,
        ["programId", "externalCustomerId", "clientInstanceId"]
    );
    assert!(
        wallet_route("createEndUser")
            .unwrap()
            .accepts("customerContact")
    );
    for name in [
        "startCustomerSession",
        "resendCustomerSession",
        "completeCustomerSession",
    ] {
        let route = wallet_route(name).unwrap();
        for forbidden in [
            "otpChannel",
            "channel",
            "endUserId",
            "customerIdentityId",
            "tenantId",
            "storeDisplayName",
        ] {
            assert!(
                !route.accepts(forbidden),
                "{name} must not take {forbidden}"
            );
        }
    }
}

#[test]
fn the_portal_routes_never_take_an_end_user_id_or_an_otp_channel() {
    assert_eq!(WALLET_PORTAL_ROUTES.len(), 32);
    for route in WALLET_PORTAL_ROUTES {
        assert!(
            route.path.starts_with("/api/portal/v1/wallet/"),
            "{}",
            route.name
        );
        for forbidden in [
            "endUserId",
            "otpChannel",
            "otpDestination",
            "customerIdentityId",
        ] {
            assert!(
                !route.accepts(forbidden) && !route.query.contains(&forbidden),
                "{}: {forbidden}",
                route.name
            );
        }
    }
    assert_eq!(
        wallet_portal_route("startOperationStepUp").unwrap().path,
        "/api/portal/v1/wallet/me/operations/:operationId/step-up"
    );
    assert_eq!(
        wallet_portal_route("completeQrPay").unwrap().path,
        "/api/portal/v1/wallet/me/qr/pay/:qrId/complete"
    );
    assert_eq!(
        wallet_portal_route("revokePaymentCode").unwrap().method,
        "DELETE"
    );
}

#[test]
fn the_error_code_table_carries_only_the_codes_the_gateway_returns() {
    let codes = wallet_customer_session_error_code::ALL;
    for removed in [
        "AUTH_PASSWORD_POLICY_VIOLATION",
        "AUTH_PASSWORD_SETUP_REQUIRED",
        "AUTH_PASSWORD_REQUIRED",
        "AUTH_PASSWORD_NOT_ALLOWED",
        "WALLET_INSUFFICIENT_SCOPE",
    ] {
        assert!(!codes.contains(&removed), "{removed}");
        assert!(!WALLET_CUSTOMER_PASSWORD_POLICY_CODES.contains(&removed));
    }
    assert_eq!(
        wallet_customer_session_error_code::PERMISSION_FORBIDDEN,
        "auth.permission.forbidden"
    );
    for code in [
        "AUTH_CREDENTIAL_BINDING_MISMATCH",
        "AUTH_INTERNAL_ERROR",
        "AUTH_UPSTREAM_ERROR",
        "WALLET_CUSTOMER_REVOKE_INCOMPLETE",
        "AUTH_MERCHANT_SESSION_PASSWORD_NOT_EXPECTED",
    ] {
        assert!(codes.contains(&code), "{code}");
    }
}

// ── Local validation ─────────────────────────────────────────────────────

#[tokio::test]
async fn customer_session_fields_are_validated_before_anything_is_sent() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let wallet = client.wallet();
    let s = wallet.customer_sessions();
    let k = "k1";
    let starts = [
        (json!({"clientLabel": "<script>"}), "clientLabel"),
        (json!({"clientLabel": "a"}), "clientLabel"),
        (json!({"clientLabel": "-shop"}), "clientLabel"),
        (json!({"clientLabel": "Shop\nexample"}), "clientLabel"),
        (json!({"clientLabel": "Shop \"x\""}), "clientLabel"),
        (json!({"clientLabel": "S".repeat(65)}), "clientLabel"),
        (json!({"clientInstanceId": "short"}), "clientInstanceId"),
        (
            json!({"clientInstanceId": ".wp-7f3c9a1e"}),
            "clientInstanceId",
        ),
        (
            json!({"clientInstanceId": "w".repeat(129)}),
            "clientInstanceId",
        ),
        (json!({"locale": "Turkish"}), "locale"),
        (json!({"programId": "not-a-uuid"}), "programId"),
        (
            json!({"externalCustomerId": "x".repeat(129)}),
            "externalCustomerId",
        ),
        (json!({"password": "p".repeat(257)}), "password"),
    ];
    for (extra, field) in starts {
        let error = s.start(&with(start(), extra), k, None).await.unwrap_err();
        assert_eq!(error, Error::Invalid(field), "{field}");
    }
    for unknown in ["otpChannel", "endUserId", "storeDisplayName"] {
        let request = with(start(), json!({ unknown: "x" }));
        assert!(matches!(
            s.start(&request, k, None).await,
            Err(Error::Invalid(_))
        ));
    }
    assert!(matches!(
        s.start(&start(), k, Some("not-an-ip")).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        s.start(&start(), " ", None).await,
        Err(Error::Invalid(_))
    ));
    let challenge = with(target(), json!({"challengeId": CHALLENGE}));
    assert_eq!(
        s.resend(&with(target(), json!({"challengeId": "abc"})), None, None)
            .await
            .unwrap_err(),
        Error::Invalid("challengeId")
    );
    for code in [
        json!("12a456"),
        json!("123"),
        json!("12345678901"),
        json!(123456),
    ] {
        let request = with(challenge.clone(), json!({ "code": code }));
        assert_eq!(
            s.complete(&request, None, None).await.unwrap_err(),
            Error::Invalid("code")
        );
    }
    let short = with(
        challenge.clone(),
        json!({"code": "123456", "newPassword": "short"}),
    );
    assert_eq!(
        s.complete(&short, None, None).await.unwrap_err(),
        Error::Invalid("newPassword")
    );
    assert!(matches!(
        s.complete(&challenge, None, None).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(
        s.refresh("at_cust_access_not_refresh", None)
            .await
            .unwrap_err(),
        Error::Invalid("refreshToken")
    );
    let partial = json!({"programId": PROGRAM, "externalCustomerId": "cust-1"});
    assert_eq!(
        s.revoke(&partial, None).await.unwrap_err(),
        Error::Invalid("clientInstanceId")
    );
    assert_eq!(
        s.revoke(&with(target(), json!({"reason": "LOGOUT"})), None)
            .await
            .unwrap_err(),
        Error::Invalid("reason")
    );
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn resend_and_complete_send_a_key_only_when_given() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let s = client.wallet().customer_sessions();
    let challenge = with(target(), json!({"challengeId": CHALLENGE}));
    s.resend(&challenge, Some("resend-1"), None).await.unwrap();
    s.resend(&challenge, None, None).await.unwrap();
    let complete = with(challenge, json!({"code": "123456"}));
    s.complete(&complete, Some("complete-1"), None)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    let keys: Vec<Option<&str>> = seen
        .iter()
        .map(|call| call.headers.get("idempotency-key").map(String::as_str))
        .collect();
    assert_eq!(keys, [Some("resend-1"), None, Some("complete-1")]);
}

#[tokio::test]
async fn customer_contact_takes_only_an_email_with_an_external_id_and_a_personal_account() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let users = client.wallet().end_users();
    let base = json!({"programId": PROGRAM, "accountType": "PERSONAL", "phone": "+905301234567", "externalCustomerId": "cust-1"});
    let refused = [
        json!({"customerContact": {"email": "ayse@example.com", "phone": "+90"}}),
        json!({"customerContact": {"email": "not-an-email"}}),
        json!({"customerContact": {"email": format!("{}@example.com", "a".repeat(150))}}),
        json!({"customerContact": "ayse@example.com"}),
        json!({"externalCustomerId": null, "customerContact": {"email": "ayse@example.com"}}),
        json!({"accountType": "BUSINESS", "customerContact": {"email": "ayse@example.com"}}),
    ];
    for extra in refused {
        assert!(matches!(
            users.create(&with(base.clone(), extra), "eu-1").await,
            Err(Error::Invalid(_))
        ));
    }
    assert!(seen.lock().unwrap().is_empty());
    let request = with(
        base,
        json!({"customerContact": {"email": "  ayse@example.com "}}),
    );
    users.create(&request, "eu-1").await.unwrap();
    assert_eq!(
        seen.lock().unwrap()[0].body()["customerContact"],
        json!({"email": "ayse@example.com"})
    );
}

#[tokio::test]
async fn trimmed_fields_the_ip_header_and_a_signed_revoke_query() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let s = client.wallet().customer_sessions();
    let request = with(
        start(),
        json!({"externalCustomerId": "  cust-1 ", "clientLabel": " Mağaza: example.com "}),
    );
    s.start(&request, "start-1", Some("2001:db8::1"))
        .await
        .unwrap();
    s.revoke(
        &with(target(), json!({"reason": "CREDENTIALS_CHANGED"})),
        None,
    )
    .await
    .unwrap();
    let seen = seen.lock().unwrap();
    let body = seen[0].body();
    assert_eq!(body["externalCustomerId"], "cust-1");
    assert_eq!(body["clientLabel"], "Mağaza: example.com");
    assert_eq!(seen[0].headers["x-lunixi-end-user-ip"], "2001:db8::1");
    assert_eq!(seen[0].headers["idempotency-key"], "start-1");
    assert_eq!(seen[1].method, "DELETE");
    assert!(seen[1].raw.is_empty());
    assert_eq!(
        seen[1].path,
        "/api/v1/wallet/customer-sessions?programId=10000000-0000-4000-8000-000000000001&externalCustomerId=cust-1&clientInstanceId=wp-7f3c9a1e2b4d&reason=CREDENTIALS_CHANGED"
    );
}

// ── Typed errors and single sends ────────────────────────────────────────

#[tokio::test]
async fn every_customer_session_call_is_sent_once() {
    let (_server, client, seen, _) = gateway(|_| error(503, "AUTH_SERVICE_UNAVAILABLE"), 3).await;
    let s = client.wallet().customer_sessions();
    let challenge = with(target(), json!({"challengeId": CHALLENGE}));
    assert!(s.start(&start(), "start-1", None).await.is_err());
    assert!(s.resend(&challenge, Some("resend-1"), None).await.is_err());
    let complete = with(challenge, json!({"code": "123456"}));
    assert!(
        s.complete(&complete, Some("complete-1"), None)
            .await
            .is_err()
    );
    assert!(s.refresh("at_custr_refresh_1", None).await.is_err());
    assert!(s.revoke(&target(), None).await.is_err());
    assert_eq!(seen.lock().unwrap().len(), 5, "no automatic retry");
}

#[tokio::test]
async fn not_issued_and_revoke_incomplete_are_typed() {
    let (_server, client, seen, _) = gateway(
        |r| {
            if r.method == "DELETE" {
                error(503, "WALLET_CUSTOMER_REVOKE_INCOMPLETE")
            } else {
                error(503, "WALLET_CUSTOMER_SESSION_NOT_ISSUED")
            }
        },
        2,
    )
    .await;
    let s = client.wallet().customer_sessions();
    let complete = with(
        target(),
        json!({"challengeId": CHALLENGE, "code": "123456"}),
    );
    assert!(matches!(
        s.complete(&complete, Some("complete-1"), None).await,
        Err(Error::WalletCustomerSessionNotIssued { .. })
    ));
    assert!(matches!(
        s.revoke(&target(), None).await,
        Err(Error::WalletCustomerRevokeIncomplete { .. })
    ));
    assert_eq!(seen.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn a_401_is_not_answered_by_re_sending_and_refresh_errors_are_typed() {
    let (_server, client, seen, tokens) = gateway(
        |r| {
            let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
            match body["refreshToken"].as_str() {
                Some("at_custr_reused") => error(401, "AUTH_REFRESH_REUSED"),
                Some(_) => error(401, "AUTH_SESSION_BINDING_MISMATCH"),
                None => error(401, "AUTH_INVALID_CREDENTIALS"),
            }
        },
        2,
    )
    .await;
    let s = client.wallet().customer_sessions();
    let request = with(start(), json!({"password": "wrong-pass"}));
    assert!(matches!(
        s.start(&request, "start-1", None).await,
        Err(Error::Api { status: 401, .. })
    ));
    assert_eq!(tokens.load(Ordering::SeqCst), 1, "no second merchant token");
    assert!(matches!(
        s.refresh("at_custr_reused", None).await,
        Err(Error::WalletCustomerSession {
            kind: WalletCustomerSessionErrorKind::RefreshReused,
            session_ended: true,
            ..
        })
    ));
    assert!(matches!(
        s.refresh("at_custr_other", None).await,
        Err(Error::WalletCustomerSession {
            kind: WalletCustomerSessionErrorKind::Binding,
            session_ended: false,
            ..
        })
    ));
    assert_eq!(seen.lock().unwrap().len(), 3);
}

// ── Portal: Bearer + signature ───────────────────────────────────────────

#[tokio::test]
async fn portal_calls_carry_the_customer_bearer_and_the_signature_of_the_same_key() {
    let (_server, client, seen, tokens) = gateway(ok, 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    portal.save_session(&issued(1)).await.unwrap();
    portal.get_me().await.unwrap();
    portal
        .quote_w2w(&json!({"sourceWalletAccountId": ACCOUNT, "destinationWalletNo": "5810763412", "amount": "12550", "currency": "TRY"}))
        .await
        .unwrap();
    portal
        .get_loyalty_balance(&json!({"loyaltyProgramId": LOYALTY, "lotLimit": 10}))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    for call in seen.iter() {
        assert_eq!(bearer(call), "at_cust_access_1");
        assert_eq!(call.headers["x-key-id"], "mk_test_fixture");
    }
    assert_eq!(seen[0].path, "/api/portal/v1/wallet/me");
    assert!(seen[1].headers.contains_key("digest"));
    assert_eq!(
        seen[2].path,
        format!("/api/portal/v1/wallet/me/loyalty/balance?loyaltyProgramId={LOYALTY}&lotLimit=10")
    );
    assert_eq!(
        tokens.load(Ordering::SeqCst),
        0,
        "no merchant token for portal calls"
    );
}

#[tokio::test]
async fn a_stale_fee_quote_on_the_portal_is_the_typed_refusal_and_the_session_is_kept() {
    let (_server, client, seen, _tokens) = gateway(
        |_| {
            Reply::json(
                400,
                &json!({
                    "code": "WALLET_VALIDATION",
                    "message": "quote expired: fee quote is no longer valid — re-quote required",
                })
                .to_string(),
            )
        },
        0,
    )
    .await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    portal.save_session(&issued(1)).await.unwrap();
    let error = portal
        .initiate_w2w(
            &json!({"sourceWalletAccountId": ACCOUNT, "destinationWalletNo": "5810763412", "amount": "12550", "currency": "TRY", "feeQuoteToken": "signed.quote"}),
            "w2w-init-1",
        )
        .await
        .unwrap_err();
    assert_eq!(
        error,
        Error::WalletFeeRequoteRequired {
            status: 400,
            code: "WALLET_VALIDATION".into(),
            request_id: None,
        }
    );
    assert!(lunixi::is_wallet_fee_requote_error(&error));
    assert!(portal.has_session().await.unwrap());
    assert_eq!(seen.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn every_portal_route_is_reachable_and_keyed_as_its_route_says() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    let p = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    p.save_session(&issued(1)).await.unwrap();
    let hash = "a".repeat(64);
    let nonce = "b".repeat(32);
    let mut names = vec![];
    macro_rules! call {
        ($name:literal, $call:expr) => {{
            names.push($name);
            $call.await.unwrap();
        }};
    }
    call!("getMe", p.get_me());
    call!("getBalances", p.get_balances());
    call!("listWallets", p.list_wallets());
    call!(
        "getLimits",
        p.get_limits(&json!({"operationType": "W2W", "currency": "TRY"}))
    );
    call!("getKycLevel", p.get_kyc_level());
    call!(
        "listOperations",
        p.list_operations(&json!({"statuses": ["COMPLETED", "FAILED"], "limit": 20}))
    );
    call!("getOperation", p.get_operation(OPERATION));
    call!("getOperationReceipt", p.get_operation_receipt(OPERATION));
    call!("startCardTopup", p.start_card_topup(&json!({"creditWalletAccountId": ACCOUNT, "amount": "25000", "currency": "TRY", "returnUrl": "https://shop.example/return"}), "topup-1"));
    call!("getTopup", p.get_topup(OPERATION));
    call!("quoteW2W", p.quote_w2w(&json!({"sourceWalletAccountId": ACCOUNT, "destinationWalletNo": "5810763412", "amount": "12550", "currency": "TRY"})));
    call!("initiateW2W", p.initiate_w2w(&json!({"sourceWalletAccountId": ACCOUNT, "destinationWalletNo": "5810763412", "amount": "12550", "currency": "TRY", "locale": "tr"}), "w2w-init-1"));
    call!(
        "completeW2W",
        p.complete_w2w(
            OPERATION,
            &json!({"integrityHash": hash, "nonce": nonce, "trustedActionToken": "tat_1"}),
            "w2w-complete-1"
        )
    );
    call!(
        "startOperationStepUp",
        p.start_operation_step_up(
            OPERATION,
            &json!({"password": "wallet-pass-2026", "locale": "tr"}),
            Some("stepup_req_0001")
        )
    );
    call!(
        "verifyOperationStepUp",
        p.verify_operation_step_up(
            OPERATION,
            &json!({"challengeId": CHALLENGE, "code": "123456"}),
            None
        )
    );
    call!("payQr", p.pay_qr(&json!({"payload": "LNX1|P2P_STATIC|TRY|sig", "sourceWalletAccountId": ACCOUNT, "amount": "7500"}), "qr-pay-1"));
    call!("completeQrPay", p.complete_qr_pay(QR, &json!({"operationId": OPERATION, "integrityHash": hash, "nonce": nonce, "otpCode": "123456"}), "qr-complete-1"));
    call!("mintPaymentCode", p.mint_payment_code("TRY"));
    call!("revokePaymentCode", p.revoke_payment_code());
    call!("listLoyaltyPrograms", p.list_loyalty_programs());
    call!(
        "getLoyaltyBalance",
        p.get_loyalty_balance(&json!({"loyaltyProgramId": LOYALTY}))
    );
    call!(
        "getLoyaltyHistory",
        p.get_loyalty_history(&json!({"loyaltyProgramId": LOYALTY, "limit": 50}))
    );
    call!(
        "redeemLoyaltyPoints",
        p.redeem_loyalty_points(
            &json!({"loyaltyProgramId": LOYALTY, "walletAccountId": ACCOUNT, "points": "500"}),
            "redeem-key-0001"
        )
    );
    call!("getCashback", p.get_cashback(&json!({"limit": 10})));
    call!("getTier", p.get_tier());
    call!(
        "startPhoneVerification",
        p.start_phone_verification(&json!({"locale": "tr"}), None)
    );
    call!(
        "completePhoneVerification",
        p.complete_phone_verification(&json!({"challengeId": CHALLENGE, "code": "483920"}), None)
    );
    call!(
        "startEmailChange",
        p.start_email_change(
            &json!({"newEmail": "new@example.com", "password": "wallet-pass", "locale": "tr"}),
            "email-change-000000042"
        )
    );
    call!("getEmailChange", p.get_email_change(CHALLENGE));
    call!(
        "resendEmailChange",
        p.resend_email_change(CHALLENGE, &json!({"locale": "tr"}), None)
    );
    call!(
        "verifyCurrentEmailChange",
        p.verify_current_email_change(CHALLENGE, &json!({"code": "111111"}), None)
    );
    call!(
        "completeEmailChange",
        p.complete_email_change(CHALLENGE, &json!({"code": "222222"}), None)
    );
    let mut expected: Vec<&str> = WALLET_PORTAL_ROUTES
        .iter()
        .map(|route| route.name)
        .collect();
    let mut called = names.clone();
    expected.sort_unstable();
    called.sort_unstable();
    assert_eq!(called, expected);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), names.len());
    for (call, name) in seen.iter().zip(&names) {
        let route = wallet_portal_route(name).unwrap();
        assert_eq!(call.method, route.method, "{name}");
        assert_eq!(
            call.headers.contains_key("idempotency-key"),
            route.idempotency_key,
            "{name}: Idempotency-Key"
        );
        assert_eq!(bearer(call), "at_cust_access_1", "{name}");
        if !call.raw.is_empty() {
            for key in call.body().as_object().unwrap().keys() {
                assert!(route.accepts(key), "{name}: {key}");
            }
        }
    }
    let list = seen
        .iter()
        .find(|c| c.path.contains("/me/operations?"))
        .unwrap();
    assert!(list.path.contains("statuses=COMPLETED%2CFAILED"));
    let redeem = seen
        .iter()
        .find(|c| c.path.ends_with("/me/loyalty/redeem"))
        .unwrap();
    assert_eq!(redeem.body()["idempotencyKey"], "redeem-key-0001");
    assert!(!redeem.headers.contains_key("idempotency-key"));
}

#[tokio::test]
async fn phone_verification_key_is_optional_and_an_empty_body_is_signed() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    portal.save_session(&issued(1)).await.unwrap();
    portal
        .start_phone_verification(&Value::Null, Some("phone-verify-key-0001"))
        .await
        .unwrap();
    portal
        .start_phone_verification(&Value::Null, None)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0].path,
        "/api/portal/v1/wallet/me/phone-verification/start"
    );
    assert_eq!(seen[0].headers["idempotency-key"], "phone-verify-key-0001");
    assert!(!seen[1].headers.contains_key("idempotency-key"));
    assert_eq!(seen[1].raw, b"{}");
}

#[tokio::test]
async fn portal_validation_runs_before_anything_is_sent() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    let p = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    p.save_session(&issued(1)).await.unwrap();
    let step = json!({"password": "p"});
    let transfer = json!({"sourceWalletAccountId": ACCOUNT, "amount": "100", "currency": "TRY"});
    let results = [
        p.start_operation_step_up(OPERATION, &step, Some("short")).await,
        p.start_operation_step_up(OPERATION, &step, Some("has space 123")).await,
        p.start_operation_step_up(OPERATION, &step, None).await,
        p.start_operation_step_up(OPERATION, &json!({"password": "p", "channel": "SMS"}), Some("stepup_req_0001")).await,
        p.verify_operation_step_up(OPERATION, &json!({"challengeId": CHALLENGE, "code": "1234"}), None).await,
        p.verify_operation_step_up(OPERATION, &json!({"challengeId": CHALLENGE, "code": "123456"}), Some("stepup_req_0001")).await,
        p.initiate_w2w(&with(transfer.clone(), json!({"otpChannel": "SMS"})), "k1").await,
        p.quote_w2w(&with(transfer.clone(), json!({"amount": 125.5}))).await,
        p.quote_w2w(&with(transfer.clone(), json!({"destinationWalletNo": "123"}))).await,
        p.get_loyalty_balance(&Value::Null).await,
        p.get_loyalty_history(&json!({"loyaltyProgramId": LOYALTY, "limit": 201})).await,
        p.list_operations(&json!({"endUserId": "x"})).await.map(|_| Value::Null),
        p.redeem_loyalty_points(&json!({"loyaltyProgramId": LOYALTY, "walletAccountId": ACCOUNT, "points": "5"}), "short").await,
        p.redeem_loyalty_points(&json!({"loyaltyProgramId": LOYALTY, "walletAccountId": ACCOUNT, "points": "5", "note": "x"}), "redeem-key-0001").await,
        p.start_phone_verification(&json!({}), Some("too-short-key")).await,
        p.start_phone_verification(&json!({"locale": "Turkish"}), None).await,
        p.start_phone_verification(&json!({"locale": "tr", "channel": "EMAIL"}), None).await,
        p.complete_phone_verification(&json!({"challengeId": CHALLENGE, "code": "12"}), None).await,
        p.complete_phone_verification(&json!({"challengeId": CHALLENGE, "code": "123456"}), Some("phone-verify-key-0001")).await,
    ];
    for (index, result) in results.into_iter().enumerate() {
        assert!(matches!(result, Err(Error::Invalid(_))), "case {index}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn email_change_verifies_both_addresses_then_forgets_the_session() {
    let (_server, client, seen, _) = gateway(
        |r| {
            if r.path.ends_with("/complete") {
                envelope(
                    json!({"changeId": CHALLENGE, "phase": "COMPLETED", "reauthRequired": true}),
                )
            } else {
                envelope(json!({"changeId": CHALLENGE, "phase": "CURRENT"}))
            }
        },
        0,
    )
    .await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    let portal = wallet
        .portal(CUSTOMER_KEY, &store)
        .unwrap()
        .with_end_user_ip(" 203.0.113.7 ")
        .unwrap();
    portal.save_session(&issued(1)).await.unwrap();
    portal
        .start_email_change(
            &json!({"newEmail": "new@example.com", "password": "wallet-pass", "locale": "tr"}),
            "email-change-000000042",
        )
        .await
        .unwrap();
    portal
        .verify_current_email_change(CHALLENGE, &json!({"code": "111111"}), None)
        .await
        .unwrap();
    let done = portal
        .complete_email_change(CHALLENGE, &json!({"code": "222222"}), None)
        .await
        .unwrap();
    assert_eq!(done["phase"], "COMPLETED");
    assert!(
        store.get(CUSTOMER_KEY).await.unwrap().is_none(),
        "sign in again"
    );
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].path, "/api/portal/v1/wallet/auth/email-change");
    assert_eq!(seen[0].headers["idempotency-key"], "email-change-000000042");
    assert_eq!(
        seen[0].body(),
        json!({"newEmail": "new@example.com", "password": "wallet-pass", "locale": "tr"})
    );
    assert_eq!(
        seen[1].path,
        format!("/api/portal/v1/wallet/auth/email-change/{CHALLENGE}/current")
    );
    for call in seen.iter() {
        assert_eq!(bearer(call), "at_cust_access_1");
        assert_eq!(call.headers["x-lunixi-end-user-ip"], "203.0.113.7");
    }
}

#[tokio::test]
async fn email_change_and_end_user_ip_are_checked_before_sending() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    assert!(
        wallet
            .portal(CUSTOMER_KEY, &store)
            .unwrap()
            .with_end_user_ip("10.0.0.0/8")
            .is_err()
    );
    let p = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    p.save_session(&issued(1)).await.unwrap();
    let start = json!({"newEmail": "new@example.com", "password": "p"});
    let results = [
        p.start_email_change(&start, "short-key").await,
        p.start_email_change(
            &json!({"newEmail": "not-an-address", "password": "p"}),
            "email-change-000000042",
        )
        .await,
        p.start_email_change(
            &with(start.clone(), json!({"otpChannel": "SMS"})),
            "email-change-000000042",
        )
        .await,
        p.complete_email_change(CHALLENGE, &json!({"code": "1234"}), None)
            .await,
        p.verify_current_email_change(
            CHALLENGE,
            &json!({"code": "123456"}),
            Some("email-change-000000042"),
        )
        .await,
    ];
    for (index, result) in results.into_iter().enumerate() {
        assert!(matches!(result, Err(Error::Invalid(_))), "case {index}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

// ── Token store contract and refresh ─────────────────────────────────────

#[tokio::test]
async fn token_store_contract_and_missing_sessions() {
    let (_server, client, seen, _) = gateway(ok, 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    let wallet = client.wallet();
    assert!(wallet.portal("  ", &store).is_err());
    assert!(
        wallet
            .portal(CUSTOMER_KEY, &store)
            .unwrap()
            .with_refresh_skew_seconds(601)
            .is_err()
    );
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    assert!(!portal.has_session().await.unwrap());
    let error = portal.get_me().await.unwrap_err();
    assert!(matches!(
        &error,
        Error::WalletCustomerSession { status: 0, session_ended: true, customer_key: Some(k), .. } if k == CUSTOMER_KEY
    ));
    assert!(
        seen.lock().unwrap().is_empty(),
        "nothing is sent without a session"
    );
    let saved = portal.save_session(&issued(1)).await.unwrap();
    assert_eq!(saved.session_id.as_deref(), Some("cs_session_1"));
    let record = store.get(CUSTOMER_KEY).await.unwrap().unwrap();
    assert!(record.expires_at >= now() + 899 && record.expires_at <= now() + 900);
    assert!(portal.has_session().await.unwrap());
    let mut wrong = issued(2);
    wrong["accessToken"] = json!("at_live_x");
    assert!(portal.save_session(&wrong).await.is_err());
    portal.forget_session().await.unwrap();
    assert!(store.get(CUSTOMER_KEY).await.unwrap().is_none());
    let serialized = serde_json::to_value(&record).unwrap();
    let mut keys: Vec<&String> = serialized.as_object().unwrap().keys().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "accessToken",
            "expiresAt",
            "refreshExpiresAt",
            "refreshToken",
            "sessionId"
        ]
    );
}

#[tokio::test]
async fn an_expiring_token_is_refreshed_once_for_concurrent_calls() {
    let rotation = Arc::new(AtomicUsize::new(1));
    let counter = rotation.clone();
    let (_server, client, seen, _) = gateway(
        move |r| {
            if r.path == REFRESH_PATH {
                let n = counter.fetch_add(1, Ordering::SeqCst) + 1;
                envelope(issued(n as u32))
            } else {
                envelope(json!({"ok": true}))
            }
        },
        0,
    )
    .await;
    let store = InMemoryWalletCustomerTokenStore::new();
    store
        .set(CUSTOMER_KEY, &stored(1, now() + 5))
        .await
        .unwrap();
    let wallet = client.wallet();
    let first = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    let second = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    let (a, b, c, d) = tokio::join!(
        first.get_me(),
        first.get_balances(),
        second.get_tier(),
        second.list_wallets()
    );
    for result in [a, b, c, d] {
        result.unwrap();
    }
    let seen = seen.lock().unwrap();
    let refreshes: Vec<&Seen> = seen.iter().filter(|c| c.path == REFRESH_PATH).collect();
    assert_eq!(refreshes.len(), 1, "one refresh per customer and client");
    assert_eq!(
        refreshes[0].body(),
        json!({"refreshToken": "at_custr_refresh_1"})
    );
    assert_eq!(
        bearer(refreshes[0]),
        "at_TEST_fixture",
        "the refresh is a signed merchant call"
    );
    for call in seen.iter().filter(|c| c.path != REFRESH_PATH) {
        assert_eq!(bearer(call), "at_cust_access_2");
    }
}

#[tokio::test]
async fn a_401_session_invalid_refreshes_once_and_re_sends() {
    let (_server, client, seen, _) = gateway(
        |r| {
            if r.path == REFRESH_PATH {
                envelope(issued(2))
            } else if r.headers["authorization"] == "Bearer at_cust_access_1" {
                error(401, "AUTH_CUSTOMER_SESSION_INVALID")
            } else {
                envelope(json!({"id": "me"}))
            }
        },
        0,
    )
    .await;
    let store = InMemoryWalletCustomerTokenStore::new();
    store
        .set(CUSTOMER_KEY, &stored(1, now() + 900))
        .await
        .unwrap();
    let wallet = client.wallet();
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    assert_eq!(portal.get_me().await.unwrap(), json!({"id": "me"}));
    let order: Vec<String> = seen
        .lock()
        .unwrap()
        .iter()
        .map(|c| {
            if c.path == REFRESH_PATH {
                "refresh".to_owned()
            } else {
                bearer(c).to_owned()
            }
        })
        .collect();
    assert_eq!(order, ["at_cust_access_1", "refresh", "at_cust_access_2"]);
}

#[tokio::test]
async fn a_token_refused_after_a_refresh_ends_the_session() {
    let (_server, client, seen, _) = gateway(
        |r| {
            if r.path == REFRESH_PATH {
                envelope(issued(2))
            } else {
                error(401, "AUTH_CUSTOMER_SESSION_INVALID")
            }
        },
        0,
    )
    .await;
    let store = InMemoryWalletCustomerTokenStore::new();
    store
        .set(CUSTOMER_KEY, &stored(1, now() + 900))
        .await
        .unwrap();
    let wallet = client.wallet();
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    assert!(matches!(
        portal.get_me().await,
        Err(Error::WalletCustomerSession {
            kind: WalletCustomerSessionErrorKind::Expired,
            session_ended: true,
            ..
        })
    ));
    assert_eq!(
        seen.lock()
            .unwrap()
            .iter()
            .filter(|c| c.path == REFRESH_PATH)
            .count(),
        1
    );
    assert!(store.get(CUSTOMER_KEY).await.unwrap().is_none());
}

#[tokio::test]
async fn a_binding_mismatch_keeps_the_stored_session() {
    let (_server, client, _seen, _) =
        gateway(|_| error(401, "AUTH_SESSION_BINDING_MISMATCH"), 0).await;
    let store = InMemoryWalletCustomerTokenStore::new();
    store
        .set(CUSTOMER_KEY, &stored(1, now() + 900))
        .await
        .unwrap();
    let wallet = client.wallet();
    let portal = wallet.portal(CUSTOMER_KEY, &store).unwrap();
    assert!(matches!(
        portal.get_me().await,
        Err(Error::WalletCustomerSession {
            kind: WalletCustomerSessionErrorKind::Binding,
            session_ended: false,
            ..
        })
    ));
    assert_eq!(
        store.get(CUSTOMER_KEY).await.unwrap().unwrap().access_token,
        "at_cust_access_1"
    );
}
