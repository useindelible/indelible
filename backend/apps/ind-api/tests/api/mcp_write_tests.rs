use ind_domain::DocumentId;
use ind_mcp_types::tool;
use serde_json::{Value, json};

use super::mcp_support::{McpFixture, highlight, issue_key, save_document};

async fn titles_in(mcp: &ind_test_support::AuthedClient<'_>, location: &str) -> Vec<String> {
    let listed = mcp
        .mcp_call("list_documents", json!({"location": location}))
        .await
        .unwrap();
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
async fn write_tools_are_listed_and_run_only_for_keys_that_may_write() {
    let fixture = McpFixture::new().await;
    let saved = fixture.saved_document("Stays put", "body").await;
    let reader = fixture.key(&["library:read"]).await;
    let editor = fixture.key(&["library:read", "library:write"]).await;

    let read_only = fixture.app.authed_client(&reader);
    assert_eq!(read_only.mcp_tool_names().await, tool::READ);
    for name in tool::WRITE {
        let refused = read_only.mcp_call(name, json!({})).await.unwrap_err();
        assert!(refused.contains("library:write"), "{name}: {refused}");
    }
    let refused = read_only
        .mcp_call(
            tool::MOVE_DOCUMENTS,
            json!({"documents": [saved.document_id], "location": "archive"}),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("library:write"), "{refused}");
    assert_eq!(titles_in(&read_only, "inbox").await, ["Stays put"]);

    let listed = fixture
        .app
        .authed_client(&editor)
        .mcp_reply("tools/list", json!({}))
        .await
        .unwrap();
    let tools = listed["tools"].as_array().unwrap();
    let mut expected: Vec<&str> = tool::READ.iter().chain(tool::WRITE).copied().collect();
    expected.sort_unstable();
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, expected);
    for listed in tools {
        let name = listed["name"].as_str().unwrap();
        assert_eq!(
            listed["annotations"]["readOnlyHint"],
            tool::READ.contains(&name),
            "{name}"
        );
        assert_eq!(listed["outputSchema"]["type"], "object", "{name}");
    }
}

#[tokio::test]
async fn moving_documents_reports_each_one_and_is_safe_to_repeat() {
    let fixture = McpFixture::new().await;
    let first = fixture.saved_document("First", "body").await;
    let second = fixture.saved_document("Second", "body").await;
    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);

    let unknown = DocumentId::new().to_string();
    let request = json!({
        "documents": [first.document_id, second.library_id, unknown, theirs.document_id, "nonsense"],
        "location": "archive"
    });
    let moved = mcp
        .mcp_call(tool::MOVE_DOCUMENTS, request.clone())
        .await
        .unwrap();
    let statuses: Vec<&str> = moved["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| result["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["ok", "ok", "not_found", "not_found", "invalid"]);
    assert_eq!(moved["results"][1]["id"], second.library_id);
    assert_eq!(moved["succeeded"], 2);
    assert_eq!(moved["failed"], 3);
    assert_eq!(titles_in(&mcp, "archive").await, ["First", "Second"]);
    assert!(titles_in(&mcp, "inbox").await.is_empty());

    let changed_at = || async {
        let listed = mcp
            .mcp_call("list_documents", json!({"location": "archive"}))
            .await
            .unwrap();
        listed["documents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|document| document["updated_at"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    let before_repeat = changed_at().await;
    let repeated = mcp.mcp_call(tool::MOVE_DOCUMENTS, request).await.unwrap();
    assert_eq!(repeated, moved);
    assert_eq!(
        changed_at().await,
        before_repeat,
        "moving a document to where it already is changes nothing"
    );

    let their_key = issue_key(&fixture.app, &stranger, &["library:read"]).await;
    assert_eq!(
        titles_in(&fixture.app.authed_client(&their_key), "inbox").await,
        ["Theirs"]
    );

    let none = mcp
        .mcp_call(
            tool::MOVE_DOCUMENTS,
            json!({"documents": [], "location": "later"}),
        )
        .await
        .unwrap_err();
    assert_eq!(none, "name at least one item");
    let too_many: Vec<Value> = (0..51).map(|_| json!(first.document_id)).collect();
    let refused = mcp
        .mcp_call(
            tool::MOVE_DOCUMENTS,
            json!({"documents": too_many, "location": "later"}),
        )
        .await
        .unwrap_err();
    assert!(refused.contains("at most 50"), "{refused}");
    assert_eq!(titles_in(&mcp, "archive").await, ["First", "Second"]);
}

#[tokio::test]
async fn highlight_notes_and_deletion_can_be_repeated() {
    let fixture = McpFixture::new().await;
    let saved = fixture.saved_document("Annotated", "ownership").await;
    let highlight_id = highlight(&fixture.web_client(), &saved.document_id, "ownership").await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let note_on_document = || async {
        let highlights = mcp
            .mcp_call(
                tool::GET_DOCUMENT_HIGHLIGHTS,
                json!({"document": saved.document_id}),
            )
            .await
            .unwrap();
        highlights["highlights"][0]["note"].clone()
    };

    for note in ["first thought", "second thought"] {
        let set = mcp
            .mcp_call(
                tool::SET_HIGHLIGHT_NOTE,
                json!({"highlight": highlight_id, "note": note}),
            )
            .await
            .unwrap();
        assert_eq!(set["note"], note);
        assert_eq!(note_on_document().await, note);
    }
    for _ in 0..2 {
        let cleared = mcp
            .mcp_call(
                tool::SET_HIGHLIGHT_NOTE,
                json!({"highlight": highlight_id, "note": " "}),
            )
            .await
            .unwrap();
        assert_eq!(cleared["note"], Value::Null);
        assert_eq!(note_on_document().await, Value::Null);
    }

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let their_highlight = highlight(
        &fixture.app.authed_client(&stranger),
        &theirs.document_id,
        "body",
    )
    .await;
    let not_mine = mcp
        .mcp_call(
            tool::SET_HIGHLIGHT_NOTE,
            json!({"highlight": their_highlight, "note": "x"}),
        )
        .await
        .unwrap_err();
    assert!(not_mine.contains("not found"), "{not_mine}");

    for (id, expected) in [
        (&highlight_id, true),
        (&highlight_id, false),
        (&their_highlight, false),
    ] {
        let deleted = mcp
            .mcp_call(tool::DELETE_HIGHLIGHT, json!({"highlight": id}))
            .await
            .unwrap();
        assert_eq!(deleted["deleted"], expected, "{id}");
    }
    assert_eq!(note_on_document().await, Value::Null);
    let their_key = issue_key(&fixture.app, &stranger, &["library:read"]).await;
    let kept = fixture
        .app
        .authed_client(&their_key)
        .mcp_call(
            tool::GET_DOCUMENT_HIGHLIGHTS,
            json!({"document": theirs.document_id}),
        )
        .await
        .unwrap();
    assert_eq!(kept["highlights"][0]["id"], their_highlight);

    let malformed = mcp
        .mcp_call(tool::DELETE_HIGHLIGHT, json!({"highlight": "nonsense"}))
        .await
        .unwrap_err();
    assert!(malformed.contains("hlt_"), "{malformed}");
}
