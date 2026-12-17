use ind_domain::{GenericJobEnvelope, JobOutboxId, job_types};
use ind_test_support::{AuthedClient, TestApp};
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::common::{assert_json_response, build_worker_context};

/// A document's highlights as the mobile app syncs them: the list the reader is given.
pub async fn synced_highlights(client: &AuthedClient<'_>, document_id: &str) -> Vec<Value> {
    let listed = assert_json_response(
        client
            .get(&format!("/api/v1/documents/{document_id}/highlights"))
            .await,
        StatusCode::OK,
    )
    .await;
    listed["highlights"].as_array().expect("highlights").clone()
}

pub fn by_id<'a>(highlights: &'a [Value], id: &Value) -> &'a Value {
    highlights
        .iter()
        .find(|highlight| highlight["id"] == *id)
        .unwrap_or_else(|| panic!("no highlight {id} in {highlights:?}"))
}

/// How many `highlight.updated` events the highlight has had.
pub async fn updates(app: &TestApp, highlight: &Value) -> i64 {
    let id = highlight["id"].as_str().expect("highlight id");
    let uuid = uuid::Uuid::parse_str(id.trim_start_matches("hlt_")).expect("highlight uuid");
    sqlx::query_scalar(
        "SELECT count(*) FROM domain_events \
         WHERE event_type = 'highlight.updated' AND aggregate_id = $1",
    )
    .bind(uuid)
    .fetch_one(app.pool())
    .await
    .expect("count highlight updates")
}

/// Runs the placement job for a document again, whatever the queue holds.
pub async fn place_again(app: &TestApp, document_id: &str) {
    ind_worker::jobs::render::dispatch_generic_job(
        &build_worker_context(app),
        GenericJobEnvelope {
            outbox_id: JobOutboxId::new(),
            job_type: job_types::HIGHLIGHT_PLACE_DOCUMENT.into(),
            payload: json!({"document_id": document_id}),
            dedupe_key: None,
        },
    )
    .await
    .expect("place highlights");
}

/// The UTF-16 bounds of the `nth` occurrence of `text` in the reader's text of `html`.
pub fn offsets(html: &str, text: &str, nth: usize) -> (usize, usize) {
    let reader = ind_html::reader_text(html).text;
    let (at, _) = reader
        .match_indices(text)
        .nth(nth)
        .unwrap_or_else(|| panic!("{text:?} is not in {reader:?}"));
    let start = reader[..at].encode_utf16().count();
    (start, start + text.encode_utf16().count())
}

/// The reader's text of `html` between a highlight's stored offsets.
pub fn slice(html: &str, highlight: &Value) -> String {
    let locator = &highlight["locator"];
    super::mcp_support::reader_slice(html, &locator["start_offset"], &locator["end_offset"])
}

/// A highlight as the extension sends one it could not place: its words and where they
/// were on the live page, but no position in the saved copy.
pub fn unplaced(text: &str, prefix: Option<&str>, suffix: Option<&str>) -> Value {
    json!({
        "color": "yellow",
        "text_content": text,
        "source_locator": {
            "type": "web_page_dom_range",
            "url": "https://example.com/rules",
            "location": "/html/body/article/p[2]",
            "offset": 0,
            "text_content": text,
            "prefix": prefix,
            "suffix": suffix
        }
    })
}
