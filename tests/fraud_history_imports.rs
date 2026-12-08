#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway};
use lunixi::{
    Error, FRAUD_DECISION_WARNING_AFFECTS, FRAUD_DECISION_WARNING_CODES, HISTORY_IMPORT_KINDS,
    HISTORY_IMPORT_MAX_EVENTS_PER_BATCH, HISTORY_IMPORT_MAX_LABELS_PER_BATCH,
    HISTORY_IMPORT_STATUSES, HistoryImportListQuery, HistoryImportRejectionsQuery,
};
use serde_json::json;

const JOB_ID: &str = "3f2b6c1d-8e4a-4b7c-9d10-2a3b4c5d6e7f";
const KEY: &str = "hist-import-create-0001";

fn answer(_: usize, r: &Incoming) -> Reply {
    if r.path.contains("/rejections") {
        return Reply::json(
            200,
            r#"{"success":true,"data":[{"kind":"labels","ref":"evt_9","code":"FRAUD_HISTORY_IMPORT_LABEL_REFERENCE_NOT_FOUND"}],"pageInfo":{"hasMore":true,"nextCursor":"42","totalCount":3}}"#,
        );
    }
    if r.method == "GET" && r.path.starts_with("/api/v1/fraud/history-imports?") {
        return Reply::json(
            200,
            r#"{"success":true,"data":[{"id":"j1","status":"OPEN"}],"pageInfo":{"hasMore":false,"nextCursor":null,"totalCount":1}}"#,
        );
    }
    if r.path.ends_with("/events") || r.path.ends_with("/labels") {
        return Reply::json(
            200,
            r#"{"success":true,"data":{"received":2,"inserted":1,"deduplicated":0,"rejected":1,"replayed":false,"rejections":[{"index":1,"ref":"evt_2","code":"event_after_cutover"}]}}"#,
        );
    }
    Reply::json(
        201,
        r#"{"success":true,"data":{"id":"j1","status":"OPEN"}}"#,
    )
}

fn fraud_calls(seen: &common::Log) -> Vec<common::Seen> {
    seen.lock()
        .unwrap()
        .iter()
        .filter(|r| r.path.starts_with("/api/v1/fraud"))
        .map(|r| common::Seen {
            method: r.method.clone(),
            path: r.path.clone(),
            headers: r.headers.clone(),
            raw: r.raw.clone(),
        })
        .collect()
}

fn invalid<T: std::fmt::Debug>(result: lunixi::Result<T>, case: &str) {
    assert!(
        matches!(result, Err(Error::Invalid(_))),
        "{case}: {result:?}"
    );
}

#[test]
fn constants_match_the_gateway_contract() {
    assert_eq!(
        HISTORY_IMPORT_KINDS,
        ["events", "labels", "list_entries", "customer_profiles"]
    );
    assert_eq!(HISTORY_IMPORT_STATUSES.len(), 7);
    assert_eq!(HISTORY_IMPORT_MAX_EVENTS_PER_BATCH, 500);
    assert_eq!(HISTORY_IMPORT_MAX_LABELS_PER_BATCH, 1_000);
    assert_eq!(FRAUD_DECISION_WARNING_CODES, ["field_missing"]);
    assert_eq!(FRAUD_DECISION_WARNING_AFFECTS.len(), 7);
}

#[tokio::test]
async fn writes_send_x_actor_id_and_the_documented_routes() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let imports = client.fraud().history_imports();
    imports
        .create(
            json!({"rangeFrom":"2025-11-01T00:00:00Z","cutoverAt":"2026-12-01T00:00:00+03:00","kinds":["events","labels"],"label":"Backfill"}),
            " risk.lead ",
            Some(KEY),
        )
        .await
        .unwrap();
    let batch = imports
        .record_events(
            JOB_ID,
            1,
            vec![json!({"eventId":"evt_1"}), json!({"eventId":"evt_2"})],
            "risk.lead",
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        batch.data.unwrap()["rejections"][0]["code"],
        "event_after_cutover"
    );
    imports
        .record_labels(
            JOB_ID,
            2,
            vec![json!({"eventId":"evt_1","label":"fraud","labeledAt":"2026-01-02T10:00:00Z"})],
            "risk.lead",
            None,
        )
        .await
        .unwrap();
    imports
        .record_list_entries(
            JOB_ID,
            1,
            vec![json!({"ref":"r1","listType":"block","dataType":"email","value":"a@example.com"})],
            "risk.lead",
            None,
        )
        .await
        .unwrap();
    imports
        .record_customer_profiles(
            JOB_ID,
            1,
            vec![json!({"ref":"p1","customerId":"c1","declaredMonthlyIncome":{"amount":"2500000","currency":"TRY"},"declaredAt":"2026-01-01T00:00:00Z"})],
            "risk.lead",
            None,
        )
        .await
        .unwrap();
    imports.seal(JOB_ID, "risk.lead").await.unwrap();
    imports.cancel(JOB_ID, "risk.lead").await.unwrap();
    imports.rollback(JOB_ID, "risk.lead").await.unwrap();
    imports.retry_rebuild(JOB_ID, "risk.lead").await.unwrap();

    let calls = fraud_calls(&seen);
    let job = format!("/api/v1/fraud/history-imports/{JOB_ID}");
    let routes: Vec<_> = calls
        .iter()
        .map(|r| (r.method.clone(), r.path.clone()))
        .collect();
    let expected: Vec<(String, String)> = [
        "/api/v1/fraud/history-imports".to_string(),
        format!("{job}/events"),
        format!("{job}/labels"),
        format!("{job}/list-entries"),
        format!("{job}/customer-profiles"),
        format!("{job}/seal"),
        format!("{job}/cancel"),
        format!("{job}/rollback"),
        format!("{job}/retry-rebuild"),
    ]
    .into_iter()
    .map(|path| ("POST".to_string(), path))
    .collect();
    assert_eq!(routes, expected);
    assert!(calls.iter().all(|r| r.headers["x-actor-id"] == "risk.lead"));
    assert_eq!(calls[0].headers["idempotency-key"], KEY);
    assert!(!calls[1].headers.contains_key("idempotency-key"));
    assert_eq!(calls[0].body()["kinds"], json!(["events", "labels"]));
    assert_eq!(calls[1].body()["batchSeq"], 1);
    assert_eq!(calls[1].body()["events"][1]["eventId"], "evt_2");
    assert_eq!(calls[2].body()["labels"][0]["label"], "fraud");
    assert_eq!(calls[3].body()["entries"][0]["listType"], "block");
    assert_eq!(
        calls[4].body()["profiles"][0]["declaredMonthlyIncome"]["amount"],
        "2500000"
    );
    assert!(calls[5].raw.is_empty());
}

#[tokio::test]
async fn reads_need_no_actor_and_return_pages() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let imports = client.fraud().history_imports();
    imports.get(JOB_ID).await.unwrap();
    let jobs = imports
        .list(&HistoryImportListQuery {
            limit: Some(20),
            cursor: Some("c_1".into()),
            status: Some("OPEN".into()),
        })
        .await
        .unwrap();
    assert_eq!(jobs.items.len(), 1);
    assert!(!jobs.has_more);
    let rejections = imports
        .list_rejections(
            JOB_ID,
            &HistoryImportRejectionsQuery {
                limit: Some(500),
                cursor: Some("17".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        rejections.items[0]["code"],
        "FRAUD_HISTORY_IMPORT_LABEL_REFERENCE_NOT_FOUND"
    );
    assert!(rejections.has_more);
    assert_eq!(rejections.next_cursor.as_deref(), Some("42"));
    assert_eq!(rejections.total_count, Some(3));

    let calls = fraud_calls(&seen);
    assert!(calls.iter().all(|r| r.method == "GET"));
    assert_eq!(
        calls[0].path,
        format!("/api/v1/fraud/history-imports/{JOB_ID}")
    );
    assert_eq!(
        calls[1].path,
        "/api/v1/fraud/history-imports?limit=20&cursor=c_1&status=OPEN"
    );
    assert_eq!(
        calls[2].path,
        format!("/api/v1/fraud/history-imports/{JOB_ID}/rejections?limit=500&cursor=17")
    );
    assert!(calls.iter().all(|r| !r.headers.contains_key("x-actor-id")));
}

#[tokio::test]
async fn upload_splits_rows_into_numbered_batches() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let rows: Vec<_> = (0..HISTORY_IMPORT_MAX_EVENTS_PER_BATCH * 2 + 1)
        .map(|i| json!({"eventId": format!("evt_{i}")}))
        .collect();
    let summary = client
        .fraud()
        .history_imports()
        .upload(JOB_ID, "events", rows, "risk.lead", Some(4))
        .await
        .unwrap();
    assert_eq!(summary.batches, 3);
    assert_eq!(summary.last_batch_seq, Some(6));
    assert_eq!(summary.received, 6);
    assert_eq!(summary.inserted, 3);
    assert_eq!(summary.rejected, 3);
    assert_eq!(summary.rejections.len(), 3);
    assert_eq!(summary.rejections[2]["batchSeq"], 6);
    assert_eq!(summary.rejections[0]["code"], "event_after_cutover");

    let calls = fraud_calls(&seen);
    let seqs: Vec<_> = calls.iter().map(|r| r.body()["batchSeq"].clone()).collect();
    assert_eq!(seqs, [json!(4), json!(5), json!(6)]);
    let sizes: Vec<_> = calls
        .iter()
        .map(|r| r.body()["events"].as_array().unwrap().len())
        .collect();
    assert_eq!(sizes, [500, 500, 1]);
    assert!(calls.iter().all(|r| r.headers["x-actor-id"] == "risk.lead"));
}

#[tokio::test]
async fn invalid_input_fails_before_sending() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let imports = client.fraud().history_imports();
    let ok = json!({"rangeFrom":"2025-11-01T00:00:00Z"});
    invalid(imports.create(ok.clone(), "", None).await, "missing actor");
    invalid(
        imports.create(ok.clone(), "risk lead", None).await,
        "actor with a space",
    );
    invalid(
        imports
            .create(json!({"rangeFrom":"2025-11-01T00:00:00"}), "a", None)
            .await,
        "timestamp without an offset",
    );
    invalid(
        imports
            .create(
                json!({"rangeFrom":"2025-11-01T00:00:00Z","kinds":[]}),
                "a",
                None,
            )
            .await,
        "empty kinds",
    );
    invalid(
        imports
            .create(
                json!({"rangeFrom":"2025-11-01T00:00:00Z","kinds":["payments"]}),
                "a",
                None,
            )
            .await,
        "unknown kind",
    );
    invalid(
        imports
            .create(
                json!({"rangeFrom":"2025-11-01T00:00:00Z","label":"x".repeat(121)}),
                "a",
                None,
            )
            .await,
        "label too long",
    );
    invalid(
        imports
            .create(
                json!({"rangeFrom":"2025-11-01T00:00:00Z","merchantId":"m"}),
                "a",
                None,
            )
            .await,
        "unknown field",
    );
    invalid(imports.get("not-a-uuid").await, "job id");
    invalid(imports.seal("../x", "a").await, "path id");
    invalid(
        imports.record_events(JOB_ID, 1, vec![], "a", None).await,
        "empty batch",
    );
    invalid(
        imports
            .record_events(JOB_ID, 0, vec![json!({"eventId":"e"})], "a", None)
            .await,
        "batchSeq 0",
    );
    invalid(
        imports
            .record_events(
                JOB_ID,
                2_147_483_648,
                vec![json!({"eventId":"e"})],
                "a",
                None,
            )
            .await,
        "batchSeq too large",
    );
    invalid(
        imports
            .record_events(JOB_ID, 1, vec![json!("evt_1")], "a", None)
            .await,
        "row not an object",
    );
    invalid(
        imports
            .record_labels(JOB_ID, 1, vec![json!({"eventId":"e","score":1})], "a", None)
            .await,
        "unknown label field",
    );
    invalid(
        imports
            .record_customer_profiles(
                JOB_ID,
                1,
                vec![
                    json!({"ref":"p","declaredMonthlyIncome":{"amount":2500000,"currency":"TRY"}}),
                ],
                "a",
                None,
            )
            .await,
        "numeric money amount",
    );
    invalid(
        imports
            .record_customer_profiles(
                JOB_ID,
                1,
                vec![json!({"ref":"p","expectedMonthlyVolume":{"amount":"01","currency":"TRY"}})],
                "a",
                None,
            )
            .await,
        "non-canonical money amount",
    );
    let too_many = vec![json!({"eventId":"e"}); HISTORY_IMPORT_MAX_EVENTS_PER_BATCH + 1];
    invalid(
        imports.record_events(JOB_ID, 1, too_many, "a", None).await,
        "oversized batch",
    );
    invalid(
        imports
            .upload(JOB_ID, "payments", vec![json!({})], "a", None)
            .await,
        "upload kind",
    );
    invalid(
        imports.upload(JOB_ID, "events", vec![], "a", None).await,
        "upload without rows",
    );
    invalid(
        imports
            .upload(
                JOB_ID,
                "labels",
                vec![json!({"eventId":"e"}), json!({"eventId":"e","x":1})],
                "a",
                None,
            )
            .await,
        "upload with a bad row",
    );
    invalid(
        imports
            .list(&HistoryImportListQuery {
                limit: Some(101),
                ..Default::default()
            })
            .await,
        "list page size",
    );
    invalid(
        imports
            .list(&HistoryImportListQuery {
                status: Some("open".into()),
                ..Default::default()
            })
            .await,
        "list status",
    );
    invalid(
        imports
            .list_rejections(
                JOB_ID,
                &HistoryImportRejectionsQuery {
                    cursor: Some("abc".into()),
                    ..Default::default()
                },
            )
            .await,
        "rejections cursor",
    );
    assert!(fraud_calls(&seen).is_empty());
}
