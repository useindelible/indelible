use bytes::Bytes;
use ind_domain::DocumentType;
use ind_mcp_types::tool;
use ind_test_support::{DocumentFactory, LibraryEntryFactory};
use serde_json::{Value, json};

use super::mcp_support::{McpFixture, issue_key, save_document};

#[tokio::test]
async fn a_document_is_read_as_markdown_in_pages() {
    let fixture = McpFixture::new().await;
    let saved = fixture.saved_document("Ownership in Rust", "body").await;
    fixture
        .app
        .storage()
        .await
        .upload(
            &format!("tests/mcp/{}", saved.document_id),
            "text/html",
            Bytes::from_static(
                b"<html><body><h1>Ownership</h1><p>Each value has <em>one</em> owner.</p></body></html>",
            ),
        )
        .await
        .unwrap();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    mcp.mcp_call(
        tool::ADD_TAGS_TO_DOCUMENT,
        json!({"document": saved.document_id, "tags": ["rust"]}),
    )
    .await
    .unwrap();

    let whole = mcp
        .mcp_call(tool::GET_DOCUMENT, json!({"document": saved.library_id}))
        .await
        .unwrap();
    assert_eq!(whole["document"]["id"], saved.document_id);
    assert_eq!(whole["document"]["title"], "Ownership in Rust");
    assert_eq!(whole["tags"], json!(["rust"]));
    assert_eq!(whole["content"]["format"], "markdown");
    let text = whole["content"]["text"].as_str().unwrap();
    assert!(text.contains("Ownership"), "{text}");
    assert!(text.contains("Each value has *one* owner."), "{text}");
    assert!(!text.contains('<'), "{text}");
    assert_eq!(whole["content"]["next_offset"], Value::Null);

    let mut pieces = String::new();
    let mut offset = json!(0);
    while !offset.is_null() {
        let page = mcp
            .mcp_call(
                tool::GET_DOCUMENT,
                json!({"document": saved.document_id, "offset": offset, "max_chars": 10}),
            )
            .await
            .unwrap();
        let content = &page["content"];
        assert_eq!(content["total_chars"], whole["content"]["total_chars"]);
        pieces.push_str(content["text"].as_str().unwrap());
        offset = content["next_offset"].clone();
    }
    assert_eq!(pieces, text);

    let past_the_end = mcp
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": saved.document_id, "offset": 100_000}),
        )
        .await
        .unwrap_err();
    assert!(past_the_end.contains("past the end"), "{past_the_end}");
}

#[tokio::test]
async fn a_document_without_readable_content_or_owned_by_someone_else() {
    let fixture = McpFixture::new().await;
    let unprepared = DocumentFactory::new(fixture.web.user.id)
        .with_document_type(DocumentType::Article)
        .with_title("Still rendering")
        .insert(fixture.app.pool())
        .await;
    LibraryEntryFactory::new(fixture.web.user.id, unprepared.id)
        .insert(fixture.app.pool())
        .await;
    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);

    let pending = mcp
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": unprepared.id.to_string()}),
        )
        .await
        .unwrap();
    assert_eq!(pending["document"]["title"], "Still rendering");
    assert_eq!(pending["content"], Value::Null);

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let not_mine = mcp
        .mcp_call(tool::GET_DOCUMENT, json!({"document": theirs.document_id}))
        .await
        .unwrap_err();
    assert!(not_mine.contains("no saved document"), "{not_mine}");
    let their_key = issue_key(&fixture.app, &stranger, &["library:read"]).await;
    let unknown = fixture
        .app
        .authed_client(&their_key)
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": unprepared.id.to_string()}),
        )
        .await
        .unwrap_err();
    assert!(unknown.contains("no saved document"), "{unknown}");
}
