use ind_mcp_types::tool;
use ind_test_support::{AuthedClient, TestApp};
use reqwest::StatusCode;
use serde_json::json;

use super::mcp_support::{McpFixture, highlight, issue_key, save_document};

async fn events(app: &TestApp, event_type: &str, id_field: &str, id: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(&format!(
        "SELECT count(*) FROM domain_events \
         WHERE event_type = $1 AND payload->>'{id_field}' = $2"
    ))
    .bind(event_type)
    .bind(id)
    .fetch_one(app.pool())
    .await
    .expect("count domain events")
}

async fn tag_names(mcp: &AuthedClient<'_>) -> Vec<String> {
    let listed = mcp.mcp_call(tool::LIST_TAGS, json!({})).await.unwrap();
    listed["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag["name"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn document_tags_are_added_and_removed_without_replacing_the_rest() {
    let fixture = McpFixture::new().await;
    let saved = fixture.saved_document("Tagged", "body").await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let tagged = || {
        events(
            &fixture.app,
            "library_entry.tagged",
            "library_entry_id",
            &saved.library_id,
        )
    };

    let added = mcp
        .mcp_call(
            tool::ADD_TAGS_TO_DOCUMENT,
            json!({"document": saved.document_id, "tags": ["Rust", " rust ", "async"]}),
        )
        .await
        .unwrap();
    assert_eq!(added["tags"], json!(["async", "rust"]));
    assert_eq!(added["library_id"], saved.library_id);

    let more = json!({"document": saved.library_id, "tags": ["async", "web"]});
    for _ in 0..2 {
        let added = mcp
            .mcp_call(tool::ADD_TAGS_TO_DOCUMENT, more.clone())
            .await
            .unwrap();
        assert_eq!(added["tags"], json!(["async", "rust", "web"]));
        assert_eq!(added["document_id"], saved.document_id);
    }
    assert_eq!(tagged().await, 2, "a repeated add changes nothing");

    let removal = json!({"document": saved.document_id, "tags": ["rust", "never-used"]});
    for _ in 0..2 {
        let removed = mcp
            .mcp_call(tool::REMOVE_TAGS_FROM_DOCUMENT, removal.clone())
            .await
            .unwrap();
        assert_eq!(removed["tags"], json!(["async", "web"]));
    }
    assert_eq!(tagged().await, 3);
    assert_eq!(tag_names(&mcp).await, ["async", "rust", "web"]);

    let too_many: Vec<String> = (0..19).map(|n| format!("extra-{n}")).collect();
    let refused = mcp
        .mcp_call(
            tool::ADD_TAGS_TO_DOCUMENT,
            json!({"document": saved.document_id, "tags": too_many}),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("maximum 20 tags"), "{refused}");
    let unchanged = mcp
        .mcp_call(
            tool::REMOVE_TAGS_FROM_DOCUMENT,
            json!({"document": saved.document_id, "tags": ["extra-0"]}),
        )
        .await
        .unwrap();
    assert_eq!(unchanged["tags"], json!(["async", "web"]));
    assert_eq!(tagged().await, 3);
    assert_eq!(
        tag_names(&mcp).await,
        ["async", "rust", "web"],
        "a refused add creates no tags"
    );

    let blank = mcp
        .mcp_call(
            tool::ADD_TAGS_TO_DOCUMENT,
            json!({"document": saved.document_id, "tags": [" "]}),
        )
        .await
        .unwrap_err();
    assert_eq!(blank, "name at least one tag");

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    for name in [tool::ADD_TAGS_TO_DOCUMENT, tool::REMOVE_TAGS_FROM_DOCUMENT] {
        let not_mine = mcp
            .mcp_call(
                name,
                json!({"document": theirs.document_id, "tags": ["web"]}),
            )
            .await
            .unwrap_err();
        assert!(not_mine.contains("no saved document"), "{name}: {not_mine}");
    }
    let their_key = issue_key(&fixture.app, &stranger, &["library:read"]).await;
    assert!(
        tag_names(&fixture.app.authed_client(&their_key))
            .await
            .is_empty()
    );
}

#[tokio::test]
async fn highlight_tags_are_added_and_removed_without_replacing_the_rest() {
    let fixture = McpFixture::new().await;
    let saved = fixture.saved_document("Annotated", "ownership").await;
    let highlight_id = highlight(&fixture.web_client(), &saved.document_id, "ownership").await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let updated = || {
        events(
            &fixture.app,
            "highlight.updated",
            "highlight_id",
            &highlight_id,
        )
    };
    let tags_on_document = || async {
        let highlights = mcp
            .mcp_call(
                tool::GET_DOCUMENT_HIGHLIGHTS,
                json!({"document": saved.document_id}),
            )
            .await
            .unwrap();
        highlights["highlights"][0]["tags"].clone()
    };

    let addition = json!({"highlight": highlight_id, "tags": ["Quote", "memory"]});
    for _ in 0..2 {
        let added = mcp
            .mcp_call(tool::ADD_TAGS_TO_HIGHLIGHT, addition.clone())
            .await
            .unwrap();
        assert_eq!(added["tags"], json!(["memory", "quote"]));
        assert_eq!(added["highlight_id"], highlight_id);
    }
    assert_eq!(updated().await, 1, "a repeated add changes nothing");
    assert_eq!(tags_on_document().await, json!(["memory", "quote"]));

    let removal = json!({"highlight": highlight_id, "tags": ["quote", "never-used"]});
    for _ in 0..2 {
        let removed = mcp
            .mcp_call(tool::REMOVE_TAGS_FROM_HIGHLIGHT, removal.clone())
            .await
            .unwrap();
        assert_eq!(removed["tags"], json!(["memory"]));
    }
    assert_eq!(updated().await, 2);
    assert_eq!(tags_on_document().await, json!(["memory"]));
    assert_eq!(tag_names(&mcp).await, ["memory", "quote"]);

    let too_many: Vec<String> = (0..20).map(|n| format!("extra-{n}")).collect();
    let refused = mcp
        .mcp_call(
            tool::ADD_TAGS_TO_HIGHLIGHT,
            json!({"highlight": highlight_id, "tags": too_many}),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("maximum 20 tags"), "{refused}");
    assert_eq!(tags_on_document().await, json!(["memory"]));

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let their_highlight = highlight(
        &fixture.app.authed_client(&stranger),
        &theirs.document_id,
        "body",
    )
    .await;
    for name in [
        tool::ADD_TAGS_TO_HIGHLIGHT,
        tool::REMOVE_TAGS_FROM_HIGHLIGHT,
    ] {
        let not_mine = mcp
            .mcp_call(
                name,
                json!({"highlight": their_highlight, "tags": ["memory"]}),
            )
            .await
            .unwrap_err();
        assert!(not_mine.contains("not found"), "{name}: {not_mine}");
    }
    let malformed = mcp
        .mcp_call(
            tool::ADD_TAGS_TO_HIGHLIGHT,
            json!({"highlight": "nonsense", "tags": ["memory"]}),
        )
        .await
        .unwrap_err();
    assert!(malformed.contains("hlt_"), "{malformed}");

    let replaced = fixture
        .web_client()
        .put_json(
            &format!("/api/v1/highlights/{highlight_id}/tags"),
            &json!({"tags": ["replaced"]}),
        )
        .await;
    assert_eq!(replaced.status(), StatusCode::OK);
    assert_eq!(tags_on_document().await, json!(["replaced"]));
    assert_eq!(
        updated().await,
        3,
        "replacing the tags is a highlight update"
    );
}
