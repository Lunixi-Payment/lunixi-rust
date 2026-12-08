#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(dead_code)]
mod common;
use common::{Incoming, Reply, recording_gateway};
use lunixi::{
    Error, NAMED_LIST_ITEM_VERDICTS, NAMED_LIST_MAX_ITEMS_PER_CALL, NAMED_LIST_PERSONAL_DATA_KINDS,
    NAMED_LIST_VALUE_KINDS, NamedListItemsQuery,
};
use serde_json::json;

const LIST_ID: &str = "0b8f2c1e-4a7d-4c55-9a51-2f0e6c1d9b10";
const ITEM_ID: &str = "7c1d2e3f-0a1b-4c2d-8e3f-405162738495";

fn answer(_: usize, r: &Incoming) -> Reply {
    if r.path.starts_with("/api/v1/fraud/named-lists?")
        || r.path == "/api/v1/fraud/named-lists" && r.method == "GET"
    {
        return Reply::json(
            200,
            r#"{"success":true,"data":{"lists":[{"id":"l1","slug":"blocked_bins","reference":"@list:blocked_bins"}]}}"#,
        );
    }
    if r.path.contains("/items/remove") {
        return Reply::json(
            200,
            r#"{"removed":1,"notFound":0,"invalid":0,"listVersion":3,"itemCount":4}"#,
        );
    }
    if r.path.contains("/items") && r.method == "POST" {
        return Reply::json(
            200,
            r#"{"success":true,"data":{"dryRun":true,"listVersion":2,"itemCount":5,"added":1,"duplicates":0,"invalid":1,"rows":[{"index":0,"verdict":"new","value":"411111"},{"index":1,"verdict":"invalid","reason":"invalid_value"}]}}"#,
        );
    }
    if r.path.contains("/items") {
        return Reply::json(
            200,
            r#"{"success":true,"data":{"list":{"id":"l1"},"items":[],"total":0,"limit":20,"offset":40}}"#,
        );
    }
    Reply::json(
        201,
        r#"{"success":true,"data":{"id":"l1","slug":"blocked_bins","status":"ACTIVE"}}"#,
    )
}

fn invalid<T: std::fmt::Debug>(result: lunixi::Result<T>, case: &str) {
    assert!(
        matches!(result, Err(Error::Invalid(_))),
        "{case}: {result:?}"
    );
}

#[test]
fn constants_match_the_gateway_contract() {
    assert_eq!(NAMED_LIST_VALUE_KINDS.len(), 13);
    assert!(
        NAMED_LIST_PERSONAL_DATA_KINDS
            .iter()
            .all(|k| NAMED_LIST_VALUE_KINDS.contains(k))
    );
    assert_eq!(
        NAMED_LIST_ITEM_VERDICTS,
        ["new", "duplicate_in_request", "already_listed", "invalid"]
    );
    assert_eq!(NAMED_LIST_MAX_ITEMS_PER_CALL, 5_000);
}

#[tokio::test]
async fn list_reads_without_an_actor_and_passes_include_archived() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let lists = client.fraud().named_lists();
    let response = lists.list(true).await.unwrap();
    assert_eq!(
        response.data.unwrap()["lists"][0]["reference"],
        "@list:blocked_bins"
    );
    lists.list(false).await.unwrap();
    let seen = seen.lock().unwrap();
    let calls: Vec<_> = seen
        .iter()
        .filter(|r| r.path.starts_with("/api/v1/fraud"))
        .collect();
    assert_eq!(calls[0].method, "GET");
    assert_eq!(
        calls[0].path,
        "/api/v1/fraud/named-lists?includeArchived=true"
    );
    assert_eq!(calls[1].path, "/api/v1/fraud/named-lists");
    assert!(!calls[0].headers.contains_key("x-actor-id"));
}

#[tokio::test]
async fn writes_send_x_actor_id_and_the_documented_routes() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let lists = client.fraud().named_lists();
    lists
        .create(
            json!({"slug":"blocked_bins","label":"Blocked BINs","valueKind":"bin"}),
            " risk.lead ",
        )
        .await
        .unwrap();
    lists
        .update(LIST_ID, json!({"label":"Blocked card BINs"}), "risk.lead")
        .await
        .unwrap();
    lists.archive(LIST_ID, "risk.lead").await.unwrap();
    let added = lists
        .add_items(
            LIST_ID,
            vec![
                json!({"value":"411111","note":"chargebacks"}),
                json!({"value":"x"}),
            ],
            "risk.lead",
            true,
        )
        .await
        .unwrap();
    assert_eq!(added.data.unwrap()["rows"][1]["reason"], "invalid_value");
    let removed = lists
        .remove_items(LIST_ID, &["411111"], &[ITEM_ID], "risk.lead")
        .await
        .unwrap();
    assert_eq!(removed.data.unwrap()["removed"], 1);

    let seen = seen.lock().unwrap();
    let calls: Vec<_> = seen
        .iter()
        .filter(|r| r.path.starts_with("/api/v1/fraud"))
        .collect();
    let routes: Vec<_> = calls
        .iter()
        .map(|r| (r.method.as_str(), r.path.as_str()))
        .collect();
    let item_path = format!("/api/v1/fraud/named-lists/{LIST_ID}");
    assert_eq!(
        routes,
        [
            ("POST", "/api/v1/fraud/named-lists"),
            ("PATCH", item_path.as_str()),
            ("DELETE", item_path.as_str()),
            ("POST", format!("{item_path}/items").as_str()),
            ("POST", format!("{item_path}/items/remove").as_str()),
        ]
    );
    assert!(calls.iter().all(|r| r.headers["x-actor-id"] == "risk.lead"));
    assert_eq!(calls[3].body()["dryRun"], true);
    assert_eq!(calls[3].body()["items"][0]["note"], "chargebacks");
    assert_eq!(
        calls[4].body(),
        json!({"values":["411111"],"itemIds":[ITEM_ID]})
    );
}

#[tokio::test]
async fn list_items_sends_the_page_query() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let query = NamedListItemsQuery {
        limit: Some(20),
        offset: Some(40),
        search: Some("411111".into()),
    };
    let page = client
        .fraud()
        .named_lists()
        .list_items(LIST_ID, &query)
        .await
        .unwrap();
    assert_eq!(page.data.unwrap()["offset"], 40);
    let seen = seen.lock().unwrap();
    let call = seen.iter().find(|r| r.path.contains("/items")).unwrap();
    assert_eq!(call.method, "GET");
    assert_eq!(
        call.path,
        format!("/api/v1/fraud/named-lists/{LIST_ID}/items?limit=20&offset=40&search=411111")
    );
}

#[tokio::test]
async fn invalid_input_fails_before_sending() {
    let (_server, client, seen) = recording_gateway(answer, 0).await;
    let lists = client.fraud().named_lists();
    let ok = json!({"slug":"blocked_bins","label":"Blocked","valueKind":"bin"});
    invalid(lists.create(ok.clone(), "").await, "missing actor");
    invalid(
        lists.create(ok.clone(), "risk lead").await,
        "actor with a space",
    );
    invalid(
        lists
            .create(json!({"slug":"Blocked","label":"B","valueKind":"bin"}), "a")
            .await,
        "slug",
    );
    invalid(
        lists
            .create(json!({"slug":"blocked","label":" ","valueKind":"bin"}), "a")
            .await,
        "label",
    );
    invalid(
        lists
            .create(
                json!({"slug":"blocked","label":"B","valueKind":"iban"}),
                "a",
            )
            .await,
        "kind",
    );
    invalid(
        lists
            .create(
                json!({"slug":"blocked","label":"B","valueKind":"bin","merchantId":"m"}),
                "a",
            )
            .await,
        "unknown field",
    );
    invalid(
        lists.update("not-a-uuid", json!({"label":"B"}), "a").await,
        "list id",
    );
    invalid(lists.update(LIST_ID, json!({}), "a").await, "empty update");
    invalid(
        lists.update(LIST_ID, json!({"slug":"x"}), "a").await,
        "slug is fixed",
    );
    invalid(lists.archive("../x", "a").await, "path id");
    invalid(
        lists.add_items(LIST_ID, vec![], "a", false).await,
        "no items",
    );
    invalid(
        lists
            .add_items(LIST_ID, vec![json!({"value":""})], "a", false)
            .await,
        "empty value",
    );
    invalid(
        lists
            .add_items(
                LIST_ID,
                vec![json!({"value":"1","expiresAt":"tomorrow"})],
                "a",
                false,
            )
            .await,
        "expiresAt",
    );
    invalid(
        lists
            .add_items(LIST_ID, vec![json!({"value":"1","listId":"x"})], "a", false)
            .await,
        "unknown item field",
    );
    let too_many = vec![json!({"value":"1"}); NAMED_LIST_MAX_ITEMS_PER_CALL + 1];
    invalid(
        lists.add_items(LIST_ID, too_many, "a", false).await,
        "too many",
    );
    invalid(
        lists.remove_items(LIST_ID, &[], &[], "a").await,
        "nothing to remove",
    );
    invalid(
        lists.remove_items(LIST_ID, &[], &["item_1"], "a").await,
        "item id",
    );
    let query = NamedListItemsQuery {
        limit: Some(501),
        ..Default::default()
    };
    invalid(lists.list_items(LIST_ID, &query).await, "page size");
    assert!(
        !seen
            .lock()
            .unwrap()
            .iter()
            .any(|r| r.path.starts_with("/api/v1/fraud"))
    );
}
