use ind_domain::job_types::HIGHLIGHT_PLACE_DOCUMENT;
use ind_mcp_types::tool;
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::common::{SaveScenario, assert_json_response, document_id_from_response};
use super::mcp_support::McpFixture;
use super::placement_support::{
    by_id, offsets, place_again, slice, synced_highlights, unplaced, updates,
};

const PAGE: &str = "<article><h1>Two Rules</h1>\
    <p>Every value has one owner.</p>\
    <p>The rule is simple. Borrowing ends early.</p>\
    <p>The rule is simple, and it holds.</p></article>";

/// A page saved from the extension, with the copy the reader shows.
pub(super) async fn saved_page(scenario: &SaveScenario) -> (String, String, String) {
    let client = scenario.extension_client();
    let saved = assert_json_response(
        client
            .post_json(
                "/api/v1/extension/reader-save",
                &json!({"url": "https://example.com/rules", "title": "Rules", "reader_html": PAGE}),
            )
            .await,
        StatusCode::ACCEPTED,
    )
    .await;
    let entry = saved["library_entry_id"].as_str().unwrap().to_owned();
    let asset = assert_json_response(
        client
            .get(&format!(
                "/api/v1/extension/entries/{entry}/assets/readable_html"
            ))
            .await,
        StatusCode::OK,
    )
    .await;
    let copy = scenario
        .app
        .client()
        .get(asset["download_url"].as_str().unwrap())
        .bearer_auth(&scenario.extension.token)
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    (entry, document_id_from_response(&saved), copy)
}

pub(super) async fn highlight(scenario: &SaveScenario, entry: &str, body: Value) -> Value {
    assert_json_response(
        scenario
            .extension_client()
            .post_json(
                &format!("/api/v1/extension/entries/{entry}/highlights"),
                &body,
            )
            .await,
        StatusCode::CREATED,
    )
    .await
}

#[tokio::test]
async fn an_extension_highlight_without_a_position_is_placed_and_synced() {
    let scenario = SaveScenario::new().await;
    let (entry, document, copy) = saved_page(&scenario).await;
    let (start, end) = offsets(&copy, "Two Rules", 0);
    let in_place = highlight(
        &scenario,
        &entry,
        json!({"color": "blue", "text_content": "Two Rules",
               "locator": {"type": "html", "start_offset": start, "end_offset": end}}),
    )
    .await;
    let unplaced = highlight(&scenario, &entry, unplaced("has one owner", None, None)).await;
    assert_eq!(
        scenario
            .pending_job_count_by_type(HIGHLIGHT_PLACE_DOCUMENT)
            .await,
        1
    );
    let web = scenario.web_client();
    let before = synced_highlights(&web, &document).await;
    assert!(by_id(&before, &unplaced["id"])["locator"].is_null());

    scenario
        .run_pending_jobs_of_type(HIGHLIGHT_PLACE_DOCUMENT)
        .await;

    let placed = synced_highlights(&web, &document).await;
    let moved = by_id(&placed, &unplaced["id"]);
    assert_eq!(moved["locator"]["type"], "html");
    assert_eq!(slice(&copy, moved), "has one owner");
    assert_eq!(moved["color"], "yellow");
    assert_eq!(updates(&scenario.app, moved).await, 1);
    assert_eq!(
        by_id(&placed, &in_place["id"]),
        by_id(&before, &in_place["id"]),
        "a position that still holds its words is not written again"
    );
    assert_eq!(updates(&scenario.app, &in_place).await, 0);

    place_again(&scenario.app, &document).await;
    assert_eq!(synced_highlights(&web, &document).await, placed);
    assert_eq!(updates(&scenario.app, moved).await, 1);
}

#[tokio::test]
async fn words_found_more_than_once_are_placed_only_where_context_says() {
    let scenario = SaveScenario::new().await;
    let (entry, document, copy) = saved_page(&scenario).await;
    let told_apart = highlight(
        &scenario,
        &entry,
        unplaced("The rule is simple", None, Some(", and it holds")),
    )
    .await;
    let ambiguous = highlight(
        &scenario,
        &entry,
        unplaced("The rule is simple", None, None),
    )
    .await;
    let missing = highlight(&scenario, &entry, unplaced("Values are copied", None, None)).await;
    let web = scenario.web_client();
    let before = synced_highlights(&web, &document).await;

    scenario
        .run_pending_jobs_of_type(HIGHLIGHT_PLACE_DOCUMENT)
        .await;

    let after = synced_highlights(&web, &document).await;
    let placed = by_id(&after, &told_apart["id"]);
    let (second, _) = offsets(&copy, "The rule is simple", 1);
    assert_eq!(placed["locator"]["start_offset"], second);
    assert_eq!(slice(&copy, placed), "The rule is simple");
    for left in [&ambiguous, &missing] {
        assert_eq!(by_id(&after, &left["id"]), by_id(&before, &left["id"]));
        assert_eq!(updates(&scenario.app, left).await, 0);
    }
}

#[tokio::test]
async fn a_quote_gives_its_position_to_the_unplaced_highlight_of_it() {
    let fixture = McpFixture::new().await;
    let saved = fixture.readable_document("Rules", PAGE).await;
    let web = fixture.web_client();
    let extension = fixture
        .app
        .create_extension_session(&fixture.web.user)
        .await;
    let stored = assert_json_response(
        fixture
            .app
            .authed_client(&extension)
            .post_json(
                &format!("/api/v1/extension/entries/{}/highlights", saved.library_id),
                &unplaced("Borrowing ends early.", Some("simple. "), None),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    let key = fixture.key(&["library:read", "library:write"]).await;

    let quoted = fixture
        .app
        .authed_client(&key)
        .mcp_call(
            tool::CREATE_HIGHLIGHT,
            json!({"document": saved.document_id, "quote": "Borrowing ends early."}),
        )
        .await
        .unwrap();

    assert_eq!(quoted["created"], false);
    assert_eq!(quoted["highlight_id"], stored["id"]);
    let highlights = synced_highlights(&web, &saved.document_id).await;
    assert_eq!(highlights.len(), 1);
    assert_eq!(slice(PAGE, &highlights[0]), "Borrowing ends early.");
    assert_eq!(updates(&fixture.app, &stored).await, 1);
}
