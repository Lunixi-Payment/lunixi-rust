//! Bank accounts, POS accounts, transfers, saved recipients and FX: filter
//! rules, transfer keys and retries, body checks and webhook readers against
//! a local TLS gateway double.
#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway, verified_event};
use lunixi::{
    BANK_CONNECTION_EVENT_PATTERN, BANK_CONNECTION_EVENT_TYPES, BankAccountTransactionReceived,
    BankConnectionProviderChanged, BankPosDayClosed, BankTransferWebhookData, Error,
    bank_account_link_matched_by, bank_capability_status, bank_capability_status_reason,
    bank_connect_error_code, bank_connect_events, bank_connection_events,
    bank_connection_status_reason, bank_onboarding_mode, bank_pos_day_status, bank_pos_events,
    bank_provider_kind, bank_transfer_arrival, bank_transfer_events, bank_transfer_preview_note,
    payment_bank_transfer_events,
};
use serde_json::{Value, json};

const PAGE: &str = r#"{"data":{"items":[{"accountId":"a1"}]},"pageInfo":{"hasMore":true,"nextCursor":"c2","totalCount":null}}"#;
const CREATED: &str = r#"{"data":{"transfer":{"id":"t1","status":"SUBMITTED","amountMinor":"150075"},"stepUp":null,"replayed":false}}"#;
const PREVIEW: &str = r#"{"data":{"rail":"FAST","arrival":"INSTANT","receiverBank":{"code":"0134","name":"DenizBank","logoUrl":null},"receiverIbanMasked":"TR** **26","ownAccount":null,"fastStatus":"ACTIVE","notes":["fast_participants_unknown"]}}"#;
const IBAN: &str = "TR330006100519786457841326";

fn page(_: usize, _: &Incoming) -> Reply {
    Reply::json(200, PAGE)
}
fn created(_: usize, _: &Incoming) -> Reply {
    Reply::json(201, CREATED)
}
fn transfer() -> Value {
    json!({
        "accountId": "a1",
        "receiverIban": "TR330006100519786457841326",
        "receiverName": "Ada Lovelace",
        "amountMinor": "150075",
        "currency": "try",
        "paymentPurpose": "OTHER_01",
    })
}

#[tokio::test]
async fn list_transactions_sends_checked_filters_signed() {
    let (_server, client, seen) = recording_gateway(page, 0).await;
    let result = client
        .bank_connect()
        .list_transactions(&json!({
            "accountId": ["a1", "a2"],
            "bookedFrom": "2026-11-01T00:00:00Z",
            "bookedTo": "2026-11-15T00:00:00Z",
            "direction": "CREDIT",
            "canonicalType": ["TRANSFER_IN", "FEE"],
            "minAmountMinor": "0",
            "maxAmountMinor": "500000",
            "limit": 50,
        }))
        .await
        .unwrap();
    assert!(result.has_more);
    assert_eq!(result.next_cursor.as_deref(), Some("c2"));
    assert_eq!(result.total_count, None);
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "GET");
    assert_eq!(
        seen[0].path,
        "/api/v1/bank-connect/transactions?limit=50&accountId=a1%2Ca2&bookedFrom=2026-11-01T00%3A00%3A00Z&bookedTo=2026-11-15T00%3A00%3A00Z&direction=CREDIT&minAmountMinor=0&maxAmountMinor=500000&canonicalType=TRANSFER_IN%2CFEE"
    );
}

#[tokio::test]
async fn filter_rules_fail_before_sending() {
    let (_server, client, seen) = recording_gateway(page, 0).await;
    let bank = client.bank_connect();
    let ids: Vec<String> = (0..101).map(|i| format!("a{i}")).collect();
    let refused = [
        json!({"limit": 0}),
        json!({"limit": 101}),
        json!({"limit": "10"}),
        json!({"environment": "LIVE"}),
        json!({"direction": "IN"}),
        json!({"canonicalType": ["FEE", "BONUS"]}),
        json!({"accountId": ids}),
        json!({"accountId": "a1,a2"}),
        json!({"minAmountMinor": "10.5"}),
        json!({"minAmountMinor": 100}),
        json!({"minAmountMinor": "900", "maxAmountMinor": "100"}),
        json!({"bookedTo": "2026-11-15T00:00:00Z"}),
        json!({"bookedFrom": "2026-11-15T00:00:00Z", "bookedTo": "2026-11-01T00:00:00Z"}),
        json!({"bookedFrom": "2026-01-01T00:00:00Z", "bookedTo": "2026-06-01T00:00:00Z"}),
    ];
    for filters in refused {
        let result = bank.list_transactions(&filters).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{filters}");
    }
    let result = bank.list_accounts(&json!({"status": "DEGRADED"})).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = bank.list_accounts(&json!({"currency": "TL"})).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    assert!(seen.lock().unwrap().is_empty());
    bank.list_connections(&json!({"status": ["ACTIVE", "DEGRADED"]}))
        .await
        .unwrap();
    bank.list_accounts(&json!({"currency": " try "}))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0].path,
        "/api/v1/bank-connect/connections?status=ACTIVE%2CDEGRADED"
    );
    assert_eq!(seen[1].path, "/api/v1/bank-connect/accounts?currency=TRY");
}

#[tokio::test]
async fn request_sync_posts_without_a_body() {
    let (_server, client, seen) = recording_gateway(
        |_, _| Reply::json(202, r#"{"data":{"accountId":"a1","syncStatus":"QUEUED"}}"#),
        0,
    )
    .await;
    let data = client.bank_connect().request_sync("a1").await.unwrap();
    assert_eq!(data["syncStatus"], "QUEUED");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/bank-connect/accounts/a1/sync");
    assert!(seen[0].raw.is_empty());
}

#[tokio::test]
async fn create_transfer_generates_a_uuid_key_and_normalizes_the_body() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let data = client
        .bank_connect()
        .transfers()
        .create(&transfer(), None)
        .await
        .unwrap();
    assert_eq!(data["transfer"]["id"], "t1");
    let seen = seen.lock().unwrap();
    assert_eq!(seen[0].path, "/api/v1/bank-connect/transfers");
    let key = &seen[0].headers["idempotency-key"];
    assert_eq!(key.len(), 36);
    assert_eq!(key.matches('-').count(), 4);
    let body = seen[0].body();
    assert_eq!(body["currency"], "TRY");
    assert_eq!(body["amountMinor"], "150075");
}

#[tokio::test]
async fn a_5xx_is_retried_with_the_same_key_and_body() {
    let (_server, client, seen) = recording_gateway(
        |call, _| {
            if call == 0 {
                Reply::json(503, r#"{"code":"SERVICE_UNAVAILABLE"}"#)
            } else {
                Reply::json(201, CREATED)
            }
        },
        1,
    )
    .await;
    client
        .bank_connect()
        .transfers()
        .create(&transfer(), Some("payout-2026-000123"))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].headers["idempotency-key"], "payout-2026-000123");
    assert_eq!(seen[1].headers["idempotency-key"], "payout-2026-000123");
    assert_eq!(seen[0].raw, seen[1].raw);
}

#[tokio::test]
async fn transfer_and_fx_bodies_are_checked_before_sending() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let transfers = client.bank_connect().transfers();
    let mut bodies = vec![];
    for (field, value) in [
        ("environment", json!("LIVE")),
        ("amountMinor", json!("0")),
        ("amountMinor", json!(150075)),
        ("receiverName", json!("A")),
        ("receiverIban", json!("TR".repeat(22))),
        ("paymentPurpose", json!("bad purpose")),
        ("description", json!("x".repeat(141))),
        ("currency", json!("TURKISH")),
    ] {
        let mut body = transfer();
        body[field] = value;
        bodies.push(body);
    }
    let mut missing = transfer();
    missing.as_object_mut().unwrap().remove("accountId");
    bodies.push(missing);
    for body in bodies {
        let result = transfers.create(&body, None).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{body}");
    }
    for key in ["short", "with space key", &"k".repeat(201)] {
        let result = transfers.create(&transfer(), Some(key)).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{key:?}");
    }
    let fx = client.bank_connect().fx();
    for quote in [
        json!({"sourceAccountId": "a1", "targetAccountId": "a2"}),
        json!({"sourceAccountId": "a1", "targetAccountId": "a2", "sourceAmountMinor": "100", "targetAmountMinor": "100"}),
        json!({"sourceAccountId": "a1", "targetAccountId": "a1", "sourceAmountMinor": "100"}),
    ] {
        let result = fx.create_quote(&quote).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{quote}");
    }
    let result = fx
        .create_order(
            &json!({"quoteId": "q1", "description": "x".repeat(141)}),
            None,
        )
        .await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = transfers.list(&json!({"status": "DONE"})).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    let result = fx.list_orders(&json!({"status": "PROCESSING"})).await;
    assert!(matches!(result, Err(Error::Invalid(_))));
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn fx_flow_paths() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let fx = client.bank_connect().fx();
    fx.list_rates("c1").await.unwrap();
    fx.create_quote(
        &json!({"sourceAccountId": "a1", "targetAccountId": "a2", "targetAmountMinor": "10000"}),
    )
    .await
    .unwrap();
    fx.create_order(&json!({"quoteId": "q1"}), Some("fx-order-0001"))
        .await
        .unwrap();
    fx.list_orders(&json!({"status": ["SUBMITTED", "FAILED"], "limit": 10}))
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(
        seen[0].path,
        "/api/v1/bank-connect/fx/rates?connectionId=c1"
    );
    assert_eq!(seen[1].path, "/api/v1/bank-connect/fx/quotes");
    assert!(!seen[1].headers.contains_key("idempotency-key"));
    assert_eq!(seen[2].path, "/api/v1/bank-connect/fx/orders");
    assert_eq!(seen[2].headers["idempotency-key"], "fx-order-0001");
    assert_eq!(
        seen[3].path,
        "/api/v1/bank-connect/fx/orders?limit=10&status=SUBMITTED%2CFAILED"
    );
}

#[test]
fn webhook_readers() {
    let event = verified_event(&json!({
        "id": "evt_bt_1",
        "type": bank_transfer_events::COMPLETED,
        "data": {
            "transferId": "t1", "status": "COMPLETED", "rail": "FAST",
            "amountMinor": "150075", "currency": "TRY", "failureCode": null,
        },
    }));
    let data = BankTransferWebhookData::from_event(&event).unwrap();
    assert_eq!(data.transfer_id, "t1");
    assert_eq!(data.rail.as_deref(), Some("FAST"));
    assert_eq!(data.failure_code, None);
    assert!(BankAccountTransactionReceived::from_event(&event).is_err());

    let event = verified_event(&json!({
        "id": "evt_tx_1",
        "type": bank_connect_events::TRANSACTION_RECEIVED,
        "data": {
            "transactionId": "tx1", "accountId": "a1", "direction": "CREDIT",
            "amountMinor": "2500", "currency": "TRY", "valueAt": null,
        },
    }));
    let data = BankAccountTransactionReceived::from_event(&event).unwrap();
    assert_eq!(data.amount_minor, "2500");
    assert_eq!(data.value_at, None);

    let payment = verified_event(&json!({
        "id": "evt_p_1",
        "type": payment_bank_transfer_events::UNDERPAID,
        "data": {"transferId": "t1", "status": "x", "amountMinor": "1", "currency": "TRY"},
    }));
    assert!(matches!(
        BankTransferWebhookData::from_event(&payment),
        Err(Error::Invalid(_))
    ));
    let bad_amount = verified_event(&json!({
        "id": "evt_bt_2",
        "type": bank_transfer_events::FAILED,
        "data": {"transferId": "t1", "status": "FAILED", "amountMinor": 1, "currency": "TRY"},
    }));
    assert!(BankTransferWebhookData::from_event(&bad_amount).is_err());
}

#[tokio::test]
async fn preview_and_receiver_variants() {
    let (_server, client, seen) = recording_gateway(
        |_, r| {
            if r.path.ends_with("/preview") {
                Reply::json(200, PREVIEW)
            } else {
                Reply::json(201, CREATED)
            }
        },
        0,
    )
    .await;
    let transfers = client.bank_connect().transfers();
    let preview = transfers
        .preview(&json!({
            "accountId": "a1",
            "recipientId": " rcp-1 ",
            "amountMinor": "150075",
            "currency": "try",
            "receiverIban": "",
        }))
        .await
        .unwrap();
    assert_eq!(preview["arrival"], bank_transfer_arrival::INSTANT);
    assert_eq!(
        preview["notes"][0],
        bank_transfer_preview_note::FAST_PARTICIPANTS_UNKNOWN
    );
    transfers
        .create(
            &json!({
                "accountId": "a1",
                "recipientId": "rcp-1",
                "amountMinor": "100",
                "saveRecipient": {"nickname": " Landlord "},
            }),
            Some("payout-2026-000124"),
        )
        .await
        .unwrap();
    transfers
        .create(
            &json!({
                "accountId": "a1",
                "receiverAccountId": "a2",
                "amountMinor": "100",
                "saveRecipient": {"nickname": ""},
            }),
            None,
        )
        .await
        .unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0].method, "POST");
    assert_eq!(seen[0].path, "/api/v1/bank-connect/transfers/preview");
    assert!(!seen[0].headers.contains_key("idempotency-key"));
    assert_eq!(
        seen[0].body(),
        json!({"accountId": "a1", "recipientId": "rcp-1", "amountMinor": "150075", "currency": "TRY"})
    );
    assert_eq!(seen[1].path, "/api/v1/bank-connect/transfers");
    assert_eq!(seen[1].headers["idempotency-key"], "payout-2026-000124");
    assert_eq!(
        seen[1].body(),
        json!({"accountId": "a1", "recipientId": "rcp-1", "amountMinor": "100", "saveRecipient": {"nickname": "Landlord"}})
    );
    assert_eq!(seen[2].headers["idempotency-key"].len(), 36);
    assert_eq!(
        seen[2].body(),
        json!({"accountId": "a1", "receiverAccountId": "a2", "amountMinor": "100", "saveRecipient": {}})
    );
}

#[tokio::test]
async fn receivers_and_recipients_are_checked_before_sending() {
    let (_server, client, seen) = recording_gateway(created, 0).await;
    let transfers = client.bank_connect().transfers();
    let refused = [
        json!({"accountId": "a1", "amountMinor": "100"}),
        json!({"accountId": "a1", "amountMinor": "100", "receiverIban": IBAN, "receiverName": "Ada", "recipientId": "rcp-1"}),
        json!({"accountId": "a1", "amountMinor": "100", "receiverIban": IBAN}),
        json!({"accountId": "a1", "amountMinor": "100", "receiverAccountId": "  "}),
        json!({"accountId": "a1", "amountMinor": "100", "recipientId": "rcp-1", "saveRecipient": {"name": "Ada"}}),
        json!({"accountId": "a1", "amountMinor": "100", "recipientId": "rcp-1", "saveRecipient": true}),
        json!({"accountId": "a1", "amountMinor": "100", "recipientId": "rcp-1", "saveRecipient": {"nickname": "n".repeat(65)}}),
    ];
    for body in refused {
        let result = transfers.create(&body, None).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{body}");
    }
    for body in [
        json!({"accountId": "a1", "amountMinor": "100"}),
        json!({"accountId": "a1", "amountMinor": "100", "recipientId": "rcp-1", "receiverName": "Ada"}),
        json!({"accountId": "a1", "amountMinor": "100", "recipientId": "rcp-1", "receiverAccountId": "a2"}),
        json!({"accountId": "a1", "amountMinor": "100", "recipientId": "rcp-1", "currency": "TL"}),
    ] {
        let result = transfers.preview(&body).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{body}");
    }
    let recipients = client.bank_connect().transfer_recipients();
    for body in [
        json!({"name": "Ada Lovelace"}),
        json!({"iban": IBAN, "name": " A "}),
        json!({"iban": IBAN, "name": "Ada", "nickname": "n".repeat(65)}),
        json!({"iban": IBAN, "name": "Ada", "bankName": "Bank"}),
    ] {
        let result = recipients.create(&body).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{body}");
    }
    for (id, changes) in [
        ("rcp-1", json!({"iban": IBAN})),
        ("rcp-1", json!({"name": null})),
        ("rcp-1", Value::Null),
        (" ", json!({"name": "Ada"})),
    ] {
        let result = recipients.update(id, &changes).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{changes}");
    }
    assert!(matches!(
        recipients.delete("").await,
        Err(Error::Invalid(_))
    ));
    for filters in [json!({"q": "q".repeat(65)}), json!({"status": "COMPLETED"})] {
        let result = recipients.list(&filters).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{filters}");
    }
    assert!(seen.lock().unwrap().is_empty());
}

#[tokio::test]
async fn transfer_recipient_paths() {
    let (_server, client, seen) = recording_gateway(
        |_, r| match r.method.as_str() {
            "GET" => Reply::json(200, PAGE),
            "DELETE" => Reply::json(200, r#"{"data":{"deleted":true}}"#),
            _ => Reply::json(200, r#"{"data":{"recipientId":"rcp-1"}}"#),
        },
        0,
    )
    .await;
    let recipients = client.bank_connect().transfer_recipients();
    let page = recipients
        .list(&json!({"q": " ada ", "limit": 10, "cursor": ""}))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    recipients
        .create(
            &json!({"iban": format!(" {IBAN} "), "name": " Ada Lovelace ", "nickname": " Ada "}),
        )
        .await
        .unwrap();
    recipients
        .update("rcp-1", &json!({"nickname": ""}))
        .await
        .unwrap();
    let deleted = recipients.delete("rcp-1").await.unwrap();
    assert_eq!(deleted["deleted"], true);
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 4);
    assert_eq!(
        seen[0].path,
        "/api/v1/bank-connect/transfer-recipients?limit=10&q=ada"
    );
    assert_eq!(seen[1].method, "POST");
    assert_eq!(seen[1].path, "/api/v1/bank-connect/transfer-recipients");
    assert!(!seen[1].headers.contains_key("idempotency-key"));
    assert_eq!(
        seen[1].body(),
        json!({"iban": IBAN, "name": "Ada Lovelace", "nickname": "Ada"})
    );
    assert_eq!(seen[2].method, "PATCH");
    assert_eq!(
        seen[2].path,
        "/api/v1/bank-connect/transfer-recipients/rcp-1"
    );
    assert_eq!(seen[2].body(), json!({"nickname": ""}));
    assert_eq!(seen[3].method, "DELETE");
    assert_eq!(
        seen[3].path,
        "/api/v1/bank-connect/transfer-recipients/rcp-1"
    );
    assert!(seen[3].raw.is_empty());
}

#[tokio::test]
async fn pos_account_reads_send_checked_filters_signed() {
    let (_server, client, seen) = recording_gateway(
        |_, r| {
            if r.method == "POST" {
                Reply::json(
                    202,
                    r#"{"data":{"acquiringAccountId":"pa-1","syncStatus":"SCHEDULED","scheduledAt":"2026-12-02T10:15:00Z","coalesced":true}}"#,
                )
            } else if r.path.contains("/days/") {
                Reply::json(
                    200,
                    r#"{"data":{"acquiringAccountId":"pa-1","businessDate":"2026-12-01","status":"COMPLETE","completedAt":null}}"#,
                )
            } else {
                Reply::json(200, PAGE)
            }
        },
        0,
    )
    .await;
    let pos = client.bank_connect().pos_accounts();
    let accounts = pos
        .list_accounts(&json!({"connectionId": " c1 ", "limit": 25}))
        .await
        .unwrap();
    assert!(accounts.has_more);
    pos.get_account("pa-1").await.unwrap();
    pos.list_terminals("pa-1", &Value::Null).await.unwrap();
    pos.list_transactions(
        "pa-1",
        &json!({
            "from": "2026-11-01T00:00:00Z",
            "to": "2026-12-01T00:00:00+03:00",
            "type": ["SALE", "REFUND"],
            "cardBrand": " visa ",
            "minAmountMinor": "0",
            "maxAmountMinor": "100000",
            "provisional": false,
            "terminalId": "t-1",
        }),
    )
    .await
    .unwrap();
    pos.list_statement("pa-1", &json!({"from": "2026-12-01", "to": " 2026-12-31 "}))
        .await
        .unwrap();
    let day = pos.get_day_summary("pa-1", " 2026-12-01 ").await.unwrap();
    assert_eq!(day["status"], bank_pos_day_status::COMPLETE);
    let sync = pos.request_sync("pa-1").await.unwrap();
    assert_eq!(sync["coalesced"], true);
    let seen = seen.lock().unwrap();
    let calls: Vec<String> = seen
        .iter()
        .map(|call| format!("{} {}", call.method, call.path))
        .collect();
    assert_eq!(
        calls,
        [
            "GET /api/v1/bank-connect/pos-accounts?limit=25&connectionId=c1",
            "GET /api/v1/bank-connect/pos-accounts/pa-1",
            "GET /api/v1/bank-connect/pos-accounts/pa-1/terminals",
            "GET /api/v1/bank-connect/pos-accounts/pa-1/transactions?terminalId=t-1&from=2026-11-01T00%3A00%3A00Z&to=2026-12-01T00%3A00%3A00%2B03%3A00&type=SALE%2CREFUND&cardBrand=visa&minAmountMinor=0&maxAmountMinor=100000&provisional=false",
            "GET /api/v1/bank-connect/pos-accounts/pa-1/statement?from=2026-12-01&to=2026-12-31",
            "GET /api/v1/bank-connect/pos-accounts/pa-1/days/2026-12-01",
            "POST /api/v1/bank-connect/pos-accounts/pa-1/sync",
        ]
    );
    assert!(
        seen.iter()
            .all(|call| call.raw.is_empty() && !call.headers.contains_key("idempotency-key"))
    );
}

#[tokio::test]
async fn pos_account_filters_fail_before_sending() {
    let (_server, client, seen) = recording_gateway(page, 0).await;
    let pos = client.bank_connect().pos_accounts();
    for filters in [
        json!({"limit": 101}),
        json!({"type": ["SALE", "CHARGEBACK"]}),
        json!({"cardBrand": "VISA-1"}),
        json!({"minAmountMinor": "-1"}),
        json!({"maxAmountMinor": 100}),
        json!({"minAmountMinor": "500", "maxAmountMinor": "100"}),
        json!({"from": "2026-11-02T00:00:00Z", "to": "2026-11-01T00:00:00Z"}),
        json!({"from": "2026-01-01T00:00:00Z", "to": "2026-04-03T00:00:01Z"}),
        json!({"provisional": "true"}),
        json!({"bookedFrom": "2026-11-01T00:00:00Z"}),
    ] {
        let result = pos.list_transactions("pa-1", &filters).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{filters}");
    }
    for filters in [
        json!({"from": "2026/12/01"}),
        json!({"to": 20261231}),
        json!({"minAmountMinor": "0"}),
    ] {
        let result = pos.list_statement("pa-1", &filters).await;
        assert!(matches!(result, Err(Error::Invalid(_))), "{filters}");
    }
    assert!(matches!(
        pos.list_accounts(&json!({"bankId": "b1"})).await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(
        pos.list_terminals("pa-1", &json!({"status": "ACTIVE"}))
            .await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(pos.get_account(" ").await, Err(Error::Invalid(_))));
    assert!(matches!(
        pos.get_day_summary("pa-1", "2026-12-1").await,
        Err(Error::Invalid(_))
    ));
    assert!(matches!(pos.request_sync("").await, Err(Error::Invalid(_))));
    assert!(seen.lock().unwrap().is_empty());
}

#[test]
fn pos_day_closed_webhook() {
    let event = verified_event(&json!({
        "id": "evt_pos_1",
        "type": bank_pos_events::DAY_CLOSED,
        "data": {
            "acquiringAccountId": "pa-1", "connectionId": "c1", "bankEftCode": "0134",
            "bankName": "DenizBank", "merchantNumber": "000123", "businessDate": "2026-12-01",
            "saleCount": 3, "saleAmountMinor": "450000", "refundCount": 1,
            "refundAmountMinor": "500000", "netAmountMinor": "-59000",
            "commissionAmountMinor": "9000", "currency": "TRY",
        },
    }));
    let data = BankPosDayClosed::from_event(&event).unwrap();
    assert_eq!(data.acquiring_account_id, "pa-1");
    assert_eq!(data.business_date, "2026-12-01");
    assert_eq!(data.sale_count, 3);
    assert_eq!(data.net_amount_minor, "-59000");
    assert_eq!(data.merchant_number.as_deref(), Some("000123"));
    assert!(BankTransferWebhookData::from_event(&event).is_err());

    let numeric = verified_event(&json!({
        "id": "evt_pos_2",
        "type": bank_pos_events::DAY_CLOSED,
        "data": {
            "acquiringAccountId": "pa-1", "businessDate": "2026-12-01", "saleCount": 3,
            "saleAmountMinor": 450000, "refundCount": 0, "refundAmountMinor": "0",
            "netAmountMinor": "450000", "commissionAmountMinor": "0", "currency": "TRY",
        },
    }));
    assert!(matches!(
        BankPosDayClosed::from_event(&numeric),
        Err(Error::Invalid(_))
    ));
    let transfer = verified_event(&json!({
        "id": "evt_bt_3",
        "type": bank_transfer_events::CREATED,
        "data": {"transferId": "t1", "status": "SUBMITTED", "amountMinor": "1", "currency": "TRY"},
    }));
    assert!(matches!(
        BankPosDayClosed::from_event(&transfer),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn connection_provider_changed_webhook() {
    let event = verified_event(&json!({
        "id": "evt_conn_1",
        "type": bank_connection_events::PROVIDER_CHANGED,
        "data": {
            "previousConnectionId": "c1", "connectionId": "c2", "bankEftCode": "0134",
            "bankName": "Bank", "previousProviderCode": "PROVIDER_A",
            "providerCode": "PROVIDER_B", "providerDisplayName": "Provider B",
            "status": "ACTIVE",
            "accountLinks": [
                {"fromAccountId": "a1", "toAccountId": "a2", "matchedBy": "IBAN"},
                {"fromAccountId": "a3", "toAccountId": "a4", "matchedBy": "FUTURE_RULE"},
            ],
            "changedAt": "2026-12-04T10:00:00.000Z",
        },
    }));
    let data = BankConnectionProviderChanged::from_event(&event).unwrap();
    assert_eq!(data.event_id, "evt_conn_1");
    assert_eq!(data.previous_connection_id, "c1");
    assert_eq!(data.connection_id, "c2");
    assert_eq!(data.previous_provider_code.as_deref(), Some("PROVIDER_A"));
    assert_eq!(data.provider_code, "PROVIDER_B");
    assert_eq!(data.status.as_deref(), Some("ACTIVE"));
    assert_eq!(data.changed_at.as_deref(), Some("2026-12-04T10:00:00.000Z"));
    assert_eq!(data.account_links.len(), 2);
    assert_eq!(data.account_links[0].from_account_id, "a1");
    assert_eq!(data.account_links[0].to_account_id, "a2");
    assert_eq!(
        data.account_links[0].matched_by.as_deref(),
        Some(bank_account_link_matched_by::IBAN)
    );
    assert_eq!(
        data.account_links[1].matched_by.as_deref(),
        Some("FUTURE_RULE")
    );
    assert!(BankTransferWebhookData::from_event(&event).is_err());
    assert!(BankPosDayClosed::from_event(&event).is_err());

    let nulls = verified_event(&json!({
        "id": "evt_conn_2",
        "type": bank_connection_events::PROVIDER_CHANGED,
        "data": {
            "previousConnectionId": "c1", "connectionId": "c2", "bankName": null,
            "providerCode": "PROVIDER_B", "providerDisplayName": null, "accountLinks": null,
        },
    }));
    let data = BankConnectionProviderChanged::from_event(&nulls).unwrap();
    assert_eq!(data.bank_name, None);
    assert_eq!(data.provider_display_name, None);
    assert!(data.account_links.is_empty());

    for broken in [
        json!({"previousConnectionId": "c1", "providerCode": "PROVIDER_B"}),
        json!({"previousConnectionId": "c1", "connectionId": "c2", "providerCode": "PROVIDER_B", "accountLinks": {"fromAccountId": "a1"}}),
        json!({"previousConnectionId": "c1", "connectionId": "c2", "providerCode": "PROVIDER_B", "accountLinks": [{"fromAccountId": "a1"}]}),
    ] {
        let event = verified_event(&json!({
            "id": "evt_conn_3",
            "type": bank_connection_events::PROVIDER_CHANGED,
            "data": broken,
        }));
        assert!(matches!(
            BankConnectionProviderChanged::from_event(&event),
            Err(Error::Invalid(_))
        ));
    }
    let pos = verified_event(&json!({
        "id": "evt_pos_3",
        "type": bank_pos_events::DAY_CLOSED,
        "data": {"acquiringAccountId": "pa-1"},
    }));
    assert!(matches!(
        BankConnectionProviderChanged::from_event(&pos),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn provider_and_capability_values() {
    assert_eq!(
        BANK_CONNECTION_EVENT_TYPES,
        ["bank_connection.provider_changed"]
    );
    assert_eq!(BANK_CONNECTION_EVENT_PATTERN, "bank_connection.*");
    assert_eq!(
        bank_provider_kind::ALL,
        ["BANK_DIRECT", "AGGREGATOR", "SIMULATOR"]
    );
    assert_eq!(bank_onboarding_mode::ALL, ["MANUAL", "API"]);
    assert_eq!(
        bank_capability_status::ALL,
        [
            "ENABLED",
            "DISABLED",
            "SETUP_REQUIRED",
            "BANK_DENIED",
            "UNAVAILABLE"
        ]
    );
    assert_eq!(
        bank_capability_status_reason::ALL,
        [
            "merchant_disabled",
            "credential_fields",
            "signing_certificate",
            "provider_denied",
            "not_supported_by_provider"
        ]
    );
    assert_eq!(
        bank_account_link_matched_by::ALL,
        ["IBAN", "ACCOUNT_NUMBER"]
    );
    assert_eq!(
        bank_connection_status_reason::PROVIDER_MIGRATED,
        "provider_migrated"
    );
    assert_eq!(
        bank_connect_error_code::ALL,
        [
            "bank_connect.capability.disabled",
            "bank_connect.capability.in_use_by_collection",
            "bank_connect.connection.provider_not_available"
        ]
    );
}
