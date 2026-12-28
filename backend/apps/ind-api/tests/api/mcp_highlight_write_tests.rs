use ind_domain::{DocumentId, DocumentType};
use ind_mcp_types::tool;
use ind_test_support::{DocumentFactory, LibraryEntryFactory};
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::common::assert_json_response;
use super::mcp_support::{McpFixture, highlight_at, reader_slice};

const PAGE: &str = "<html><body><h1>Ownership</h1>\
    <p>Each value has <em>one</em> owner. Values move.</p>\
    <p>Each value is dropped once.</p></body></html>";

#[tokio::test]
async fn a_quoted_passage_is_highlighted_once() {
    let fixture = McpFixture::new().await;
    let saved = fixture.readable_document("Ownership", PAGE).await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);

    let created = mcp
        .mcp_call(
            tool::CREATE_HIGHLIGHT,
            json!({
                "document": saved.library_id,
                "quote": "has one owner.",
                "note": "the key rule",
                "color": "blue",
                "tags": ["Rust"]
            }),
        )
        .await
        .unwrap();
    assert_eq!(created["created"], true);
    assert_eq!(created["document_id"], saved.document_id);

    let repeated = mcp
        .mcp_call(
            tool::CREATE_HIGHLIGHT,
            json!({
                "document": saved.document_id,
                "quote": "has  one\nowner.",
                "note": "a second opinion",
                "tags": ["ownership"]
            }),
        )
        .await
        .unwrap();
    assert_eq!(repeated["created"], false);
    assert_eq!(repeated["highlight_id"], created["highlight_id"]);

    let stored = assert_json_response(
        fixture
            .web_client()
            .get(&format!(
                "/api/v1/documents/{}/highlights",
                saved.document_id
            ))
            .await,
        StatusCode::OK,
    )
    .await;
    let highlights = stored["highlights"].as_array().unwrap();
    assert_eq!(highlights.len(), 1);
    assert_eq!(highlights[0]["text_content"], "has one owner.");
    let locator = &highlights[0]["locator"];
    assert_eq!(locator["type"], "html");
    assert_eq!(
        reader_slice(PAGE, &locator["start_offset"], &locator["end_offset"]),
        "has one owner."
    );
    assert_eq!(highlights[0]["color"], "blue");
    assert_eq!(
        highlights[0]["note"]["body"], "the key rule",
        "highlighting a passage again keeps the note it has"
    );
    let tags: Vec<&str> = highlights[0]["tags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tag| tag.as_str().unwrap())
        .collect();
    assert_eq!(tags, ["ownership", "rust"]);
    let anchor = &highlights[0]["source_locator"];
    assert_eq!(anchor["type"], "text_quote");
    assert!(
        anchor["prefix"].as_str().unwrap().ends_with("Each value "),
        "{anchor}"
    );
    assert!(
        anchor["suffix"]
            .as_str()
            .unwrap()
            .starts_with(" Values move."),
        "{anchor}"
    );

    let unprepared = DocumentFactory::new(fixture.web.user.id)
        .with_document_type(DocumentType::Article)
        .insert(fixture.app.pool())
        .await;
    LibraryEntryFactory::new(fixture.web.user.id, unprepared.id)
        .insert(fixture.app.pool())
        .await;
    for (document, quote, reason) in [
        (saved.document_id.clone(), "Each value", "occurs 2 times"),
        (
            saved.document_id.clone(),
            "no such words",
            "not in the document",
        ),
        (saved.document_id.clone(), " ", "blank"),
        (DocumentId::new().to_string(), "has one owner.", "not found"),
        (
            unprepared.id.to_string(),
            "anything",
            "still being prepared",
        ),
    ] {
        let error = mcp
            .mcp_call(
                tool::CREATE_HIGHLIGHT,
                json!({"document": document, "quote": quote}),
            )
            .await
            .unwrap_err();
        assert!(error.contains(reason), "{quote}: {error}");
    }
    let listed = mcp
        .mcp_call(
            tool::LIST_HIGHLIGHTS,
            json!({"document": saved.document_id}),
        )
        .await
        .unwrap();
    assert_eq!(
        listed["highlights"].as_array().unwrap().len(),
        1,
        "a refused quote stores nothing"
    );
}

#[tokio::test]
async fn several_passages_are_highlighted_and_a_highlight_is_updated() {
    let fixture = McpFixture::new().await;
    let saved = fixture.readable_document("Ownership", PAGE).await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);

    let request = json!({"highlights": [
        {"document": saved.document_id, "quote": "Values move."},
        {"document": saved.library_id, "quote": "is **dropped** once", "note": "RAII"},
        {"document": saved.document_id, "quote": "never written"},
        {"document": DocumentId::new().to_string(), "quote": "Values move."}
    ]});
    let first = mcp
        .mcp_call(tool::CREATE_HIGHLIGHTS, request.clone())
        .await
        .unwrap();
    let outcomes = |output: &Value| -> Vec<(String, Value)> {
        output["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| {
                (
                    result["status"].as_str().unwrap().to_owned(),
                    result["created"].clone(),
                )
            })
            .collect()
    };
    assert_eq!(
        outcomes(&first),
        [
            ("ok".to_owned(), json!(true)),
            ("ok".to_owned(), json!(true)),
            ("invalid".to_owned(), Value::Null),
            ("not_found".to_owned(), Value::Null),
        ]
    );
    assert_eq!(
        (&first["succeeded"], &first["failed"]),
        (&json!(2), &json!(2))
    );
    assert_eq!(first["results"][2]["index"], 2);

    let second = mcp
        .mcp_call(tool::CREATE_HIGHLIGHTS, request)
        .await
        .unwrap();
    assert_eq!(
        outcomes(&second)[..2],
        [
            ("ok".to_owned(), json!(false)),
            ("ok".to_owned(), json!(false)),
        ]
    );
    assert_eq!(
        second["results"][1]["highlight_id"],
        first["results"][1]["highlight_id"]
    );

    let noted = first["results"][1]["highlight_id"].clone();
    let updated = mcp
        .mcp_call(
            tool::UPDATE_HIGHLIGHT,
            json!({"highlight": noted, "note": "", "color": "green"}),
        )
        .await
        .unwrap();
    assert_eq!(updated["color"], "green");
    assert_eq!(updated["note"], Value::Null);
    let listed = mcp
        .mcp_call(
            tool::LIST_HIGHLIGHTS,
            json!({"document": saved.document_id}),
        )
        .await
        .unwrap();
    let changed = listed["highlights"]
        .as_array()
        .unwrap()
        .iter()
        .find(|highlight| highlight["id"] == noted)
        .unwrap();
    assert_eq!(changed["color"], "green");
    assert_eq!(changed["note"], Value::Null);
    assert_eq!(listed["highlights"].as_array().unwrap().len(), 2);

    let nothing = mcp
        .mcp_call(tool::UPDATE_HIGHLIGHT, json!({"highlight": noted}))
        .await
        .unwrap_err();
    assert!(nothing.contains("note or a color"), "{nothing}");
}

#[tokio::test]
async fn words_apart_and_run_together_are_different_passages() {
    const PLACES: &str = "<html><body><p>It is nowhere; now here we are.</p>\
        <p>Set in <b>bold</b>face type.</p>\
        <h2>Reading order</h2><p>Read <a href=\"https://example.com/docs\">the docs</a> first.</p>\
        <p>Type &lt;br&gt;, &amp;amp; and `ticks`.</p></body></html>";
    let fixture = McpFixture::new().await;
    let saved = fixture.readable_document("Places", PLACES).await;
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let highlight_quote = |quote: &'static str| {
        let mcp = &mcp;
        let document = saved.document_id.clone();
        async move {
            mcp.mcp_call(
                tool::CREATE_HIGHLIGHT,
                json!({"document": document, "quote": quote}),
            )
            .await
        }
    };

    let apart = highlight_quote("now here").await.unwrap();
    let together = highlight_quote("nowhere").await.unwrap();
    assert_eq!(
        (&apart["created"], &together["created"]),
        (&json!(true), &json!(true))
    );
    assert_ne!(apart["highlight_id"], together["highlight_id"]);
    assert_eq!(
        highlight_quote("nowhere").await.unwrap()["highlight_id"],
        together["highlight_id"]
    );
    // The page runs the bold word into the next, so a quote that parts them is another
    // passage, which the document does not have.
    let parted = highlight_quote("bold face").await.unwrap_err();
    assert!(parted.contains("not in the document"), "{parted}");

    // A selection in the reader can take in a space after the words, and parts two blocks
    // the page's text runs together.
    let text = ind_html::reader_text(PLACES).text;
    for (selected, in_page, quote) in [
        ("boldface", "boldface ", "boldface"),
        ("order\n\nRead", "orderRead", "order Read"),
    ] {
        let start = text.find(in_page).unwrap();
        let in_reader = highlight_at(
            &fixture.web_client(),
            &saved.document_id,
            selected,
            (start, start + in_page.len()),
        )
        .await;
        let found = highlight_quote(quote).await.unwrap();
        assert_eq!(found["created"], false, "{quote}");
        assert_eq!(found["highlight_id"], in_reader.as_str(), "{quote}");
    }

    // A quote taken from the Markdown the document is offered as is read as the text it
    // renders to.
    let linked = highlight_quote("Read [the docs](https://example.com/docs) first.")
        .await
        .unwrap();
    let plain = highlight_quote("Read the docs first.").await.unwrap();
    assert_eq!(
        (&linked["created"], &plain["created"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(linked["highlight_id"], plain["highlight_id"]);

    // Characters the page shows as text stay text in that Markdown, so a quote copied
    // from it is still found.
    let read = mcp
        .mcp_call(tool::GET_DOCUMENT, json!({"document": saved.library_id}))
        .await
        .unwrap();
    let copied = read["content"]["text"]
        .as_str()
        .unwrap()
        .lines()
        .find(|line| line.starts_with("Type"))
        .unwrap()
        .to_owned();
    let escaped = mcp
        .mcp_call(
            tool::CREATE_HIGHLIGHT,
            json!({"document": saved.document_id, "quote": copied}),
        )
        .await
        .unwrap();
    let as_shown = highlight_quote("Type <br>, &amp; and `ticks`.")
        .await
        .unwrap();
    assert_eq!(
        escaped["highlight_id"], as_shown["highlight_id"],
        "{copied}"
    );
}
