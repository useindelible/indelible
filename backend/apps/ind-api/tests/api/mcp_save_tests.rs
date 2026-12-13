use ind_mcp_types::tool;
use serde_json::json;

use super::mcp_support::McpFixture;

#[tokio::test]
async fn a_document_is_saved_with_its_content_once() {
    let fixture = McpFixture::new().await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);

    let request = json!({
        "url": "https://example.com/notes/one",
        "title": "My notes",
        "author": "Ada Lovelace",
        "markdown": "# Heading\n\nSome *text*.\n\n<script>alert(1)</script>",
        "tags": ["Saved"],
        "location": "later"
    });
    let saved = mcp
        .mcp_call(tool::SAVE_DOCUMENT, request.clone())
        .await
        .unwrap();
    assert_eq!(saved["created"], true);

    let read = mcp
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": saved["document_id"]}),
        )
        .await
        .unwrap();
    assert_eq!(read["document"]["title"], "My notes");
    assert_eq!(read["document"]["author"], "Ada Lovelace");
    assert_eq!(read["document"]["location"], "later");
    assert_eq!(read["document"]["library_id"], saved["library_id"]);
    assert_eq!(read["tags"], json!(["saved"]));
    let text = read["content"]["text"].as_str().unwrap();
    assert!(
        text.contains("Heading") && text.contains("Some *text*."),
        "{text}"
    );
    assert!(!text.contains("alert"), "scripts are stripped: {text}");

    let again = mcp.mcp_call(tool::SAVE_DOCUMENT, request).await.unwrap();
    assert_eq!(again["created"], false);
    assert_eq!(again["document_id"], saved["document_id"]);
    assert_eq!(again["library_id"], saved["library_id"]);

    for (refused, reason) in [
        (json!({"url": "example.com/a"}), "http or https"),
        (
            json!({"url": "https://example.com/b", "html": "<p>a</p>", "markdown": "b"}),
            "not both",
        ),
        (
            json!({"url": "https://example.com/c", "html": " "}),
            "empty",
        ),
    ] {
        let error = mcp
            .mcp_call(tool::SAVE_DOCUMENT, refused)
            .await
            .unwrap_err();
        assert!(error.contains(reason), "{error}");
    }
}

#[tokio::test]
async fn a_url_is_saved_without_content_and_only_once() {
    let fixture = McpFixture::new().await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);

    let refused = mcp
        .mcp_call(
            tool::SAVE_DOCUMENT,
            json!({"url": "https://example.com/articles/two", "author": "a".repeat(201)}),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("at most 200"), "{refused}");
    let listed = mcp.mcp_call("list_documents", json!({})).await.unwrap();
    assert_eq!(
        listed["documents"],
        json!([]),
        "a refused author saves nothing"
    );

    let request = json!({"url": "https://example.com/articles/two", "author": "Grace Hopper"});
    let saved = mcp
        .mcp_call(tool::SAVE_DOCUMENT, request.clone())
        .await
        .unwrap();
    assert_eq!(saved["created"], true);
    let again = mcp.mcp_call(tool::SAVE_DOCUMENT, request).await.unwrap();
    assert_eq!(again["created"], false);
    assert_eq!(again["library_id"], saved["library_id"]);

    let read = mcp
        .mcp_call(tool::GET_DOCUMENT, json!({"document": saved["library_id"]}))
        .await
        .unwrap();
    assert_eq!(read["document"]["author"], "Grace Hopper");
    assert_eq!(read["document"]["location"], "inbox");
    assert_eq!(read["content"], serde_json::Value::Null);
}
