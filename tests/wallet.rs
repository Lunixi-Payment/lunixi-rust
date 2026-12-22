//! Wallet: route-table checks, signed requests, keys and binary QR images
//! against a local TLS gateway double.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway, with_order_details};
use lunixi::{
    API_ERROR_REASON_FEE_REQUOTE_REQUIRED, Error, WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS,
    WALLET_ROUTES, is_wallet_fee_requote_error, is_wallet_fee_requote_required,
    wallet_fee_card_entry_mode, wallet_fee_error_code, wallet_fee_operation_type, wallet_fee_rail,
    wallet_fee_reason, wallet_fee_result_kind, wallet_fee_spend_region, wallet_initiation_channel,
    wallet_operation_type, wallet_route,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const KEY: &str = "wallet-key-1";

fn ok(_: usize, _: &Incoming) -> Reply {
    Reply::json(200, r#"{"data":{"operationId":"op_1"}}"#)
}

fn transfer() -> Value {
    json!({
        "endUserId": "eu_1",
        "sourceWalletAccountId": "wa_1",
        "amount": "12550",
        "currency": "TRY",
        "destinationWalletNo": "1000000001",
    })
}

#[test]
fn route_table_lookup() {
    assert_eq!(WALLET_ROUTES.len(), 151);
    let route = wallet_route("completeW2W").unwrap();
    assert_eq!(route.method, "POST");
    assert!(route.idempotency_key);
    assert!(route.accepts("integrityHash"));
    assert!(wallet_route("getQrImage").unwrap().binary);
    assert!(wallet_route("nope").is_none());
}

#[tokio::test]
async fn initiate_sends_the_checked_body_signed_with_the_key() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let data = client
        .wallet()
        .transfers()
        .initiate_w2w(&transfer(), &format!("  {KEY} "))
        .await
        .unwrap();
    assert_eq!(data["operationId"], "op_1");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/wallet/transfers/w2w");
    assert_eq!(seen[0].headers["idempotency-key"], KEY);
    assert_eq!(seen[0].body()["amount"], "12550");
}

#[tokio::test]
async fn business_end_user_without_phone_cancel_and_operation_lookup() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let wallet = client.wallet();
    let business =
        json!({"programId": "pr_1", "accountType": "BUSINESS", "externalCustomerId": "biz-1"});
    wallet.end_users().create(&business, KEY).await.unwrap();
    wallet
        .transfers()
        .cancel_w2w("op_1", &json!({"endUserId": "eu_1"}))
        .await
        .unwrap();
    wallet
        .operations()
        .list(&json!({
            "createdFrom": "2026-12-22T00:00:00Z",
            "orderRefPrefix": "TABLE-12-",
            "idempotencyKey": "ord-1",
        }))
        .await
        .unwrap();
    for refused in [
        json!({"programId": "pr_1", "accountType": "PERSONAL", "externalCustomerId": "cust-1"}),
        json!({"programId": "pr_1", "accountType": "BUSINESS"}),
    ] {
        let result = wallet.end_users().create(&refused, KEY).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{refused}");
    }
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].body(), business);
    assert_eq!(seen[1].method, "POST");
    assert_eq!(seen[1].path, "/api/v1/wallet/transfers/w2w/op_1/cancel");
    assert!(!seen[1].headers.contains_key("idempotency-key"));
    assert_eq!(seen[1].body(), json!({"endUserId": "eu_1"}));
    assert!(
        seen[2].path.contains("createdFrom=2026-12-22T00"),
        "{}",
        seen[2].path
    );
    assert!(
        seen[2].path.contains("orderRefPrefix=TABLE-12-"),
        "{}",
        seen[2].path
    );
    assert!(
        seen[2].path.contains("idempotencyKey=ord-1"),
        "{}",
        seen[2].path
    );
}

#[tokio::test]
async fn complete_puts_the_operation_id_in_the_body() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let request =
        json!({"endUserId": "eu_1", "integrityHash": "h", "nonce": "n", "otpCode": "123456"});
    client
        .wallet()
        .transfers()
        .complete_w2_iban("op_1", &request, KEY)
        .await
        .unwrap();
    let mismatch =
        json!({"endUserId": "eu_1", "operationId": "op_2", "integrityHash": "h", "nonce": "n"});
    let refused = client
        .wallet()
        .withdrawals()
        .complete("op_1", &mismatch, KEY)
        .await;
    assert!(matches!(refused, Err(Error::Invalid(_))));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(
        seen[0].path,
        "/api/v1/wallet/transfers/w2iban/op_1/complete"
    );
    assert_eq!(seen[0].body()["operationId"], "op_1");
}

#[tokio::test]
async fn reads_are_signed_with_filters_and_encoded_ids() {
    let (_server, client, seen) = recording_gateway(
        |_, _| {
            Reply::json(
                200,
                r#"{"data":{"items":[{"id":"eu_1"}],"nextCursor":"c2"},"pageInfo":{"hasMore":true,"nextCursor":"c2"}}"#,
            )
        },
        0,
    )
    .await;
    let page = client
        .wallet()
        .end_users()
        .list(&json!({"programId": "pr_1", "limit": 20, "status": null}))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert!(page.has_more);
    assert_eq!(page.next_cursor.as_deref(), Some("c2"));
    client
        .wallet()
        .end_users()
        .get_by_external_id("cust/1", Some("pr_1"))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "GET");
    assert_eq!(
        seen[0].path,
        "/api/v1/wallet/end-users?programId=pr_1&limit=20"
    );
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    assert_eq!(
        seen[1].path,
        "/api/v1/wallet/end-users/by-external/cust%2F1?programId=pr_1"
    );
}

#[tokio::test]
async fn local_errors_send_nothing() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let wallet = client.wallet();
    let mut unknown = transfer();
    unknown["businessAccountId"] = json!("ba_1");
    let mut missing = transfer();
    missing.as_object_mut().unwrap().remove("currency");
    let mut decimal = transfer();
    decimal["amount"] = json!("125.50");
    let mut number = transfer();
    number["amount"] = json!(12550);
    for body in [unknown, missing, decimal, number] {
        let result = wallet.transfers().initiate_w2w(&body, KEY).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{body}");
    }
    for key in ["", "   ", &"k".repeat(129), "bad\nkey"] {
        let result = wallet.transfers().initiate_w2w(&transfer(), key).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{key:?}");
    }
    let rows = json!([{"phone": "+905550000000", "salary": "1"}]);
    let result = wallet
        .corporate()
        .import_employees("ca_1", &rows, KEY)
        .await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let items = json!([{"targetType": "IBAN", "targetRef": "TR00", "amount": "0"}]);
    let batch =
        json!({"programId": "p", "sourceWalletAccountId": "w", "currency": "TRY", "items": items});
    let result = wallet.bulk_payouts().create(&batch, KEY).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = wallet.end_users().list(&json!({"q": "x"})).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = wallet.qr().image("qr_1", Some("gif"), None).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = wallet.qr().image("qr_1", None, Some(21)).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = wallet.end_users().get("").await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn qr_image_is_returned_as_bytes() {
    const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
    let (_server, client, seen) = recording_gateway(
        |_, _| Reply {
            status: 200,
            body: SVG.into(),
            headers: vec![("Content-Type".into(), "image/svg+xml".into())],
        },
        0,
    )
    .await;
    let image = client
        .wallet()
        .qr()
        .image("qr_1", Some("svg"), Some(4))
        .await
        .unwrap();
    assert_eq!(image.bytes, SVG.as_bytes());
    assert_eq!(image.content_type.as_deref(), Some("image/svg+xml"));
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0].path,
        "/api/v1/wallet/qr/qr_1/image?format=svg&scale=4"
    );
    assert_eq!(
        seen[0].headers["accept"],
        "image/svg+xml, image/png, application/json"
    );
}

#[tokio::test]
async fn bulk_payout_approval_and_bodiless_posts() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let bulk = client.wallet().bulk_payouts();
    bulk.approve("b_1", false, Some("wrong total"))
        .await
        .unwrap();
    bulk.submit("b_1").await.unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].path, "/api/v1/wallet/bulk-payouts/b_1/approve");
    assert_eq!(
        seen[0].body(),
        json!({"approve": false, "reason": "wrong total"})
    );
    assert_eq!(seen[1].path, "/api/v1/wallet/bulk-payouts/b_1/submit");
    assert!(seen[1].raw.is_empty());
}

#[tokio::test]
async fn card_topup_requires_the_buyer_and_billing_address() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let topups = client.wallet().topups();
    let bare = json!({"creditWalletAccountId": "wa_1", "amount": "12550", "currency": "TRY"});
    assert_eq!(
        topups.start_card(&bare, KEY).await.unwrap_err(),
        Error::MissingOrderDetails {
            operation: "A wallet card top-up",
            fields: vec!["buyer".into(), "billingAddress".into()],
        }
    );
    let mut body = with_order_details(bare, "12550");
    body.as_object_mut().unwrap().remove("basketItems");
    let mut no_ip = body.clone();
    no_ip["buyer"].as_object_mut().unwrap().remove("ip");
    assert_eq!(
        topups.start_card(&no_ip, KEY).await.unwrap_err(),
        Error::MissingOrderDetails {
            operation: "A wallet card top-up",
            fields: vec!["buyer.ip".into()],
        }
    );
    assert!(seen.lock().unwrap().is_empty());
    let route = wallet_route("startCardTopup").unwrap();
    assert!(route.required.contains(&"buyer") && route.required.contains(&"billingAddress"));
    assert!(route.accepts("shippingAddress"));
    topups.start_card(&body, KEY).await.unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].path, "/api/v1/wallet/topups/card");
    assert_eq!(seen[0].body()["buyer"]["ip"], "203.0.113.7");
    assert_eq!(seen[0].body()["billingAddress"]["city"], "Istanbul");
}

fn iban(token: &str) -> Value {
    json!({
        "endUserId": "eu_1",
        "sourceWalletAccountId": "wa_1",
        "beneficiaryName": "Ada",
        "iban": "TR330006100519786457841326",
        "amount": "50000",
        "currency": "TRY",
        "feeQuoteToken": token,
    })
}

#[tokio::test]
async fn fee_quote_takes_the_customer_and_initiate_takes_the_signed_quote_back() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    let wallet = client.wallet();
    wallet
        .fees()
        .quote(&json!({
            "programId": "pr_1",
            "operationType": wallet_fee_operation_type::W2IBAN_WITHDRAW,
            "currency": "TRY",
            "amount": "50000",
            "endUserId": "eu_1",
            "rail": wallet_fee_rail::FAST,
            "recipientType": "PERSONAL",
            "merchantEndUserId": "biz_1",
        }))
        .await
        .unwrap();
    wallet
        .transfers()
        .initiate_w2_iban(&iban("signed.quote"), KEY)
        .await
        .unwrap();
    wallet
        .withdrawals()
        .initiate(&iban("signed.quote"), KEY)
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].body()["rail"], "FAST");
    assert_eq!(seen[0].body()["endUserId"], "eu_1");
    assert_eq!(seen[1].body()["feeQuoteToken"], "signed.quote");
    assert_eq!(seen[2].body()["feeQuoteToken"], "signed.quote");
}

#[tokio::test]
async fn a_card_spending_quote_carries_the_merchant_code_spend_region_and_card_entry_mode() {
    let (_server, client, seen) = recording_gateway(ok, 0).await;
    client
        .wallet()
        .fees()
        .quote(&json!({
            "programId": "pr_1",
            "operationType": wallet_fee_operation_type::CARD_AUTH,
            "currency": "TRY",
            "amount": "50000",
            "merchantCode": "5411",
            "spendRegion": wallet_fee_spend_region::INTERNATIONAL,
            "cardEntryMode": wallet_fee_card_entry_mode::CONTACTLESS,
        }))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].path, "/api/v1/wallet/fees/quote");
    assert_eq!(seen[0].body()["operationType"], "CARD_AUTH");
    assert_eq!(seen[0].body()["merchantCode"], "5411");
    assert_eq!(seen[0].body()["spendRegion"], "INTERNATIONAL");
    assert_eq!(seen[0].body()["cardEntryMode"], "CONTACTLESS");
    let route = wallet_route("quoteFees").unwrap();
    for field in ["merchantCode", "spendRegion", "cardEntryMode"] {
        assert!(route.accepts(field), "{field}");
    }
    assert_eq!(wallet_fee_spend_region::ALL, &["DOMESTIC", "INTERNATIONAL"]);
    assert_eq!(
        wallet_fee_card_entry_mode::ALL,
        &["CONTACTLESS", "CHIP", "ECOMMERCE", "OTHER"]
    );
}

#[tokio::test]
async fn a_card_topup_quote_flags_an_amount_the_fee_would_consume() {
    let (_server, client, _seen) = recording_gateway(
        |_, _| Reply::json(200, r#"{"data":{"feeAmount":"500","amountTooLow":true}}"#),
        0,
    )
    .await;
    let quote = client
        .wallet()
        .fees()
        .quote(&json!({
            "programId": "pr_1",
            "operationType": wallet_fee_operation_type::TOPUP_CARD,
            "currency": "TRY",
            "amount": "300",
        }))
        .await
        .unwrap();
    assert_eq!(quote["amountTooLow"], json!(true));
    assert_eq!(
        wallet_fee_error_code::TOPUP_AMOUNT_TOO_LOW,
        "WALLET_TOPUP_AMOUNT_TOO_LOW"
    );
}

#[test]
fn fee_values_follow_the_gateway() {
    assert_eq!(wallet_fee_operation_type::ALL.len(), 15);
    assert!(wallet_fee_operation_type::ALL.contains(&"CARD_AUTH"));
    for value in [
        "CASHOUT_ATM",
        "CASHOUT_QR",
        "TOPUP_TRANSFER",
        "BULK_PAYOUT_WALLET",
        "BULK_PAYOUT_IBAN",
        "CRYPTO_SWAP",
        "CRYPTO_TRANSFER",
    ] {
        assert!(wallet_fee_operation_type::ALL.contains(&value), "{value}");
    }
    assert!(wallet_operation_type::ALL.contains(&"FEE_GOODWILL_CREDIT"));
    assert_eq!(
        wallet_fee_result_kind::ALL,
        &[
            "NO_TARIFF",
            "TARIFF",
            "OWN_FEE",
            "DISCOUNT",
            "FREE",
            "ALLOWANCE"
        ]
    );
    assert_eq!(
        wallet_fee_reason::ALL,
        &[
            "NO_FEE",
            "TARIFF",
            "OWN_FEE",
            "DISCOUNT",
            "FREE",
            "ALLOWANCE"
        ]
    );
    assert_eq!(wallet_initiation_channel::ALL.len(), 14);
    assert_eq!(
        wallet_fee_error_code::BULK_INSUFFICIENT_FUNDS,
        "WALLET_BULK_INSUFFICIENT_FUNDS"
    );
}

#[test]
fn a_changed_fee_asks_for_a_new_quote() {
    for message in [
        "quote expired: fee changed since quote — re-quote required",
        "quote expired: fee quote is no longer valid — re-quote required",
        "quote expired: fee schedule version changed since quote — re-quote required",
    ] {
        assert!(
            is_wallet_fee_requote_required("WALLET_VALIDATION", Some(message)),
            "{message}"
        );
    }
    assert!(is_wallet_fee_requote_required(
        "WALLET_INTEGRITY_INVALID",
        None
    ));
    assert!(!is_wallet_fee_requote_required(
        "WALLET_VALIDATION",
        Some("amount must be positive")
    ));
    assert!(!is_wallet_fee_requote_required(
        "WALLET_LIMIT_EXCEEDED",
        Some("quote expired: re-quote required")
    ));
    assert!(!is_wallet_fee_requote_required("WALLET_VALIDATION", None));
}

/// A gateway refusal with a request id.
fn refusal(status: u16, body: Value) -> Reply {
    Reply {
        status,
        body: body.to_string(),
        headers: vec![
            ("Content-Type".into(), "application/json".into()),
            ("X-Request-Id".into(), "req_fee_1".into()),
        ],
    }
}

#[tokio::test]
async fn a_stale_fee_quote_is_a_typed_refusal_and_the_gateway_message_is_not_kept() {
    let (_server, client, seen) = recording_gateway(
        |_, _| {
            refusal(
                400,
                json!({
                    "success": false,
                    "code": "WALLET_VALIDATION",
                    "message": "quote expired: fee changed since quote — re-quote required",
                }),
            )
        },
        0,
    )
    .await;
    let wallet = client.wallet();
    let error = wallet
        .transfers()
        .initiate_w2_iban(&iban("signed.quote"), KEY)
        .await
        .unwrap_err();
    assert_eq!(
        error,
        Error::WalletFeeRequoteRequired {
            status: 400,
            code: "WALLET_VALIDATION".into(),
            request_id: Some("req_fee_1".into()),
        }
    );
    assert_eq!(error.reason(), Some(API_ERROR_REASON_FEE_REQUOTE_REQUIRED));
    assert_eq!(
        API_ERROR_REASON_FEE_REQUOTE_REQUIRED,
        "fee_requote_required"
    );
    assert!(is_wallet_fee_requote_error(&error));
    // The SDK's own fixed text may say the fee changed; the gateway's wording must not leak.
    assert!(!error.to_string().contains("quote expired"));
    assert!(!format!("{error:?}").contains("quote expired"));
    assert_eq!(seen.lock().unwrap().len(), 1, "never retried silently");
}

#[tokio::test]
async fn other_wallet_refusals_stay_api_errors() {
    let (_server, client, _seen) = recording_gateway(
        |call, _| match call {
            0 => refusal(
                400,
                json!({"code": "WALLET_VALIDATION", "message": "amount must be positive"}),
            ),
            1 => refusal(
                400,
                json!({"code": "WALLET_INTEGRITY_INVALID", "message": "x"}),
            ),
            _ => refusal(
                409,
                json!({
                    "code": "WALLET_LIMIT_EXCEEDED",
                    "message": "quote expired: re-quote required",
                }),
            ),
        },
        0,
    )
    .await;
    let wallet = client.wallet();
    let plain = wallet
        .transfers()
        .initiate_w2_iban(&iban("signed.quote"), KEY)
        .await
        .unwrap_err();
    let Error::Api { status, code, .. } = &plain else {
        panic!("{plain:?}");
    };
    assert_eq!((*status, code.as_str()), (400, "WALLET_VALIDATION"));
    assert_eq!(plain.reason(), None);
    assert!(!is_wallet_fee_requote_error(&plain));
    let altered = wallet
        .transfers()
        .initiate_w2_iban(&iban("altered.quote"), KEY)
        .await
        .unwrap_err();
    let Error::Api { status, code, .. } = &altered else {
        panic!("{altered:?}");
    };
    assert_eq!(
        (*status, code.as_str()),
        (400, wallet_fee_error_code::QUOTE_INVALID)
    );
    assert_eq!(altered.reason(), None);
    assert!(is_wallet_fee_requote_error(&altered));
    let limit = wallet
        .transfers()
        .initiate_w2_iban(&iban("signed.quote"), KEY)
        .await
        .unwrap_err();
    let Error::Api { status, .. } = &limit else {
        panic!("{limit:?}");
    };
    assert_eq!(*status, 409);
    assert!(!is_wallet_fee_requote_error(&limit));
    assert!(!is_wallet_fee_requote_error(&Error::Transport));
}

#[tokio::test]
async fn an_uncovered_bulk_payout_carries_only_the_allowed_amounts() {
    let (_server, client, _seen) = recording_gateway(
        |call, _| {
            let details = if call == 0 {
                json!({
                    "requiredMinor": "105000",
                    "availableMinor": "100000",
                    "shortfallMinor": "5000",
                    "amountMinor": "100000",
                    "feeTotalMinor": "4000",
                    "taxTotalMinor": "1000",
                    "currency": "TRY",
                    "walletAccountId": "wa_1",
                    "note": "free text",
                })
            } else {
                json!({
                    "requiredMinor": 105000,
                    "availableMinor": "100 000",
                    "shortfallMinor": "5".repeat(65),
                    "amountMinor": "",
                    "feeTotalMinor": null,
                    "currency": "TRY",
                })
            };
            refusal(
                422,
                json!({
                    "success": false,
                    "code": "WALLET_BULK_INSUFFICIENT_FUNDS",
                    "message": "balance 100000 does not cover 105000",
                    "details": details,
                }),
            )
        },
        0,
    )
    .await;
    let bulk = client.wallet().bulk_payouts();
    let error = bulk.approve("b_1", true, Some("ok")).await.unwrap_err();
    let Error::WalletBulkInsufficientFunds {
        details,
        request_id,
    } = &error
    else {
        panic!("{error:?}");
    };
    assert_eq!(request_id.as_deref(), Some("req_fee_1"));
    assert_eq!(details.len(), 7);
    for (key, value) in [
        ("requiredMinor", "105000"),
        ("availableMinor", "100000"),
        ("shortfallMinor", "5000"),
        ("amountMinor", "100000"),
        ("feeTotalMinor", "4000"),
        ("taxTotalMinor", "1000"),
        ("currency", "TRY"),
    ] {
        assert_eq!(details.get(key).map(String::as_str), Some(value), "{key}");
    }
    assert!(
        details
            .keys()
            .all(|key| WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS.contains(&key.as_str()))
    );
    assert_eq!(error.reason(), None);
    assert!(!is_wallet_fee_requote_error(&error));
    assert!(!error.to_string().contains("105000"));

    // A number, a text with a space, a text over 64 characters, an empty text
    // and null are not kept.
    let error = bulk.approve("b_1", true, Some("ok")).await.unwrap_err();
    assert_eq!(
        error,
        Error::WalletBulkInsufficientFunds {
            details: BTreeMap::from([("currency".to_owned(), "TRY".to_owned())]),
            request_id: Some("req_fee_1".into()),
        }
    );
}

#[test]
fn card_fee_status_and_fee_refund_purpose() {
    assert_eq!(
        lunixi::wallet_card_fee_status::ALL,
        &["NONE", "RESERVED", "CHARGED", "RETURNED"]
    );
    assert_eq!(
        lunixi::wallet_fee_refund_movement("FEE_REFUND:CASHOUT_ATM"),
        Some("CASHOUT_ATM")
    );
    for purpose in ["", "ORDER", "FEE_REFUND:", "FEE_REFUND:x y"] {
        assert_eq!(
            lunixi::wallet_fee_refund_movement(purpose),
            None,
            "{purpose}"
        );
    }
    assert_eq!(
        lunixi::WALLET_BULK_INSUFFICIENT_FUNDS_DETAIL_FIELDS.len(),
        7
    );
}
