use ind_domain::DocumentId;
use ind_mcp_types::tool;
use ind_test_support::AuthedClient;
use serde_json::{Value, json};

use super::mcp_support::{McpFixture, save_document};

async fn listed(mcp: &AuthedClient<'_>, document_id: &str) -> Value {
    let documents = mcp.mcp_call(tool::LIST_DOCUMENTS, json!({})).await.unwrap();
    documents["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|document| document["id"] == document_id)
        .expect("document is listed")
        .clone()
}

#[tokio::test]
async fn documents_are_edited_one_by_one_and_edits_can_be_repeated() {
    let fixture = McpFixture::new().await;
    let first = fixture.saved_document("First", "body").await;
    let second = fixture.saved_document("Second", "body").await;
    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);

    let request = json!({"documents": [
        {
            "document": first.document_id,
            "title": " Renamed ",
            "author": "Ada Lovelace",
            "favorite": true,
            "shortlisted": true,
            "read": true
        },
        {"document": second.library_id, "favorite": true},
        {"document": DocumentId::new().to_string(), "favorite": true},
        {"document": theirs.document_id, "title": "Mine now"},
        {"document": first.document_id},
        {"document": first.document_id, "title": "  "}
    ]});
    let edited = mcp
        .mcp_call(tool::EDIT_DOCUMENTS, request.clone())
        .await
        .unwrap();
    let statuses: Vec<&str> = edited["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["status"].as_str().unwrap())
        .collect();
    assert_eq!(
        statuses,
        ["ok", "ok", "not_found", "not_found", "invalid", "invalid"]
    );
    assert_eq!(
        (&edited["succeeded"], &edited["failed"]),
        (&json!(2), &json!(4))
    );

    let renamed = listed(&mcp, &first.document_id).await;
    assert_eq!(renamed["title"], "Renamed");
    assert_eq!(renamed["author"], "Ada Lovelace");
    assert_eq!(renamed["favorite"], true);
    assert_eq!(renamed["shortlisted"], true);
    assert_eq!(renamed["reading_progress"], 100);
    let other = listed(&mcp, &second.document_id).await;
    assert_eq!(
        (&other["title"], &other["favorite"]),
        (&json!("Second"), &json!(true))
    );
    assert_eq!(other["shortlisted"], false);

    let repeated = mcp.mcp_call(tool::EDIT_DOCUMENTS, request).await.unwrap();
    assert_eq!(repeated, edited);
    let favorited: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM domain_events \
         WHERE event_type = 'library_entry.favorited' AND payload->>'library_entry_id' = $1",
    )
    .bind(&first.library_id)
    .fetch_one(fixture.app.pool())
    .await
    .unwrap();
    assert_eq!(favorited, 1, "a repeated edit changes nothing");

    let undone = mcp
        .mcp_call(
            tool::EDIT_DOCUMENTS,
            json!({"documents": [{
                "document": first.library_id,
                "author": "",
                "favorite": false,
                "shortlisted": false,
                "read": false
            }]}),
        )
        .await
        .unwrap();
    assert_eq!(undone["succeeded"], 1);
    let reverted = listed(&mcp, &first.document_id).await;
    assert_eq!(reverted["title"], "Renamed");
    assert_eq!(reverted["author"], Value::Null);
    assert_eq!(reverted["favorite"], false);
    assert_eq!(reverted["shortlisted"], false);
    assert_ne!(reverted["reading_progress"], 100);

    let web = fixture.app.authed_client(&stranger);
    let untouched = web
        .get(&format!("/api/v1/documents/{}", theirs.document_id))
        .await
        .json::<Value>()
        .await
        .unwrap();
    assert_eq!(untouched["title"], "Theirs");
}

async fn titles(mcp: &AuthedClient<'_>, filter: Value) -> Vec<String> {
    let listed = mcp.mcp_call(tool::LIST_DOCUMENTS, filter).await.unwrap();
    let mut titles: Vec<String> = listed["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|document| document["title"].as_str().unwrap().to_owned())
        .collect();
    titles.sort();
    titles
}

#[tokio::test]
async fn the_document_list_narrows_by_every_filter_given() {
    let fixture = McpFixture::new().await;
    let plain = fixture.saved_document("Plain", "body").await;
    let marked = fixture.saved_document("Marked", "body").await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let before_the_edit = chrono::Utc::now().to_rfc3339();

    mcp.mcp_call(
        tool::EDIT_DOCUMENTS,
        json!({"documents": [{
            "document": marked.document_id,
            "favorite": true,
            "shortlisted": true,
            "read": true
        }]}),
    )
    .await
    .unwrap();
    mcp.mcp_call(
        tool::ADD_TAGS_TO_DOCUMENT,
        json!({"document": marked.document_id, "tags": ["Keep"]}),
    )
    .await
    .unwrap();
    mcp.mcp_call(
        tool::MOVE_DOCUMENTS,
        json!({"documents": [marked.document_id], "location": "later"}),
    )
    .await
    .unwrap();

    assert_eq!(titles(&mcp, json!({})).await, ["Marked", "Plain"]);
    for only_marked in [
        json!({"favorite": true}),
        json!({"shortlisted": true}),
        json!({"read": true}),
        json!({"tag": " keep "}),
        json!({"location": "later"}),
        json!({"updated_since": before_the_edit}),
        json!({"favorite": true, "read": true, "tag": "keep", "kind": "article"}),
    ] {
        assert_eq!(
            titles(&mcp, only_marked.clone()).await,
            ["Marked"],
            "{only_marked}"
        );
    }
    for only_plain in [
        json!({"favorite": false}),
        json!({"read": false}),
        json!({"location": "inbox"}),
    ] {
        assert_eq!(
            titles(&mcp, only_plain.clone()).await,
            ["Plain"],
            "{only_plain}"
        );
    }
    assert!(titles(&mcp, json!({"kind": "pdf"})).await.is_empty());
    assert!(
        titles(&mcp, json!({"favorite": true, "location": "inbox"}))
            .await
            .is_empty()
    );
    assert_eq!(listed(&mcp, &plain.document_id).await["kind"], "article");

    let bad_time = mcp
        .mcp_call(tool::LIST_DOCUMENTS, json!({"updated_since": "yesterday"}))
        .await
        .unwrap_err();
    assert!(bad_time.contains("not a valid timestamp"), "{bad_time}");
}
