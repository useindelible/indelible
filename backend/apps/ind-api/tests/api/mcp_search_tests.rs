use ind_mcp_types::tool;
use reqwest::StatusCode;
use serde_json::{Value, json};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::common::assert_json_response;
use super::mcp_support::{Indexed, McpFixture, save_indexed};

const DIMENSIONS: usize = 768;

fn vector() -> Vec<f32> {
    vec![0.1; DIMENSIONS]
}

async fn embedding_calls(provider: &MockServer) -> usize {
    provider.received_requests().await.unwrap().len()
}

async fn enable_mila(fixture: &McpFixture, provider: &MockServer) {
    assert_json_response(
        fixture
            .web_client()
            .post_json(
                "/api/v1/mila/config",
                &json!({
                    "chat_api_base": format!("{}/v1", provider.uri()),
                    "chat_model": "test-chat",
                    "embedding_api_base": format!("{}/v1", provider.uri()),
                    "embedding_model": "test-embedding",
                    "embedding_dim": DIMENSIONS,
                    "model_context_window": 16000,
                    "chat_context_pct": 70,
                    "top_k": 5,
                    "cross_item_top_k": 10,
                    "cross_item_max_per_item": 3,
                    "enabled": true,
                    "byo_enabled": true
                }),
            )
            .await,
        StatusCode::OK,
    )
    .await;
}

/// One embedded passage for the document, the way the embed job leaves it.
async fn embed_passage(fixture: &McpFixture, document_id: &str, passage: &str) {
    let literal = format!("{:?}", vector());
    sqlx::query(
        "INSERT INTO content_vectors \
            (user_id, document_id, chunk_index, content, token_count, created_at, \
             embedding, embedding_model, embedding_dim) \
         VALUES ($1, $2::uuid, 0, $3, 8, now(), $4::text::vector, 'test-embedding', 768)",
    )
    .bind(fixture.web.user.id.into_uuid())
    .bind(document_id.strip_prefix("doc_").unwrap_or(document_id))
    .bind(passage)
    .bind(literal)
    .execute(fixture.app.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn search_uses_meaning_only_for_a_key_that_may_use_ai() {
    let fixture = McpFixture::new().await;
    let saved = fixture
        .saved_document("Borrowing", "ownership and borrowing in practice")
        .await;
    embed_passage(
        &fixture,
        &saved.document_id,
        "ownership and borrowing in practice",
    )
    .await;
    let provider = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "model": "test-embedding",
            "data": [{"embedding": vector()}]
        })))
        .mount(&provider)
        .await;
    let plain_key = fixture.key(&["library:read"]).await;
    let ai_key = fixture.key(&["library:read", "ai:use"]).await;
    let plain = fixture.app.authed_client(&plain_key);
    let with_ai = fixture.app.authed_client(&ai_key);
    let search = json!({"query": "borrowing"});
    let only_the_document = vec![saved.document_id.clone()];
    let ids = |found: &Value| -> Vec<String> {
        found["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|result| result["id"].as_str().unwrap().to_owned())
            .collect()
    };

    let before = with_ai
        .mcp_call(tool::SEARCH_DOCUMENTS, search.clone())
        .await
        .unwrap();
    assert_eq!(
        before["mode"], "keyword",
        "Mila is off until the user turns it on"
    );

    enable_mila(&fixture, &provider).await;
    let keyword = plain
        .mcp_call(tool::SEARCH_DOCUMENTS, search.clone())
        .await
        .unwrap();
    assert_eq!(keyword["mode"], "keyword");
    assert_eq!(ids(&keyword), only_the_document);
    assert_eq!(
        embedding_calls(&provider).await,
        0,
        "the query must not leave the instance without ai:use"
    );

    let hybrid = with_ai
        .mcp_call(tool::SEARCH_DOCUMENTS, search.clone())
        .await
        .unwrap();
    assert_eq!(hybrid["mode"], "hybrid");
    assert_eq!(ids(&hybrid), only_the_document);
    assert_eq!(hybrid["results"][0]["title"], "Borrowing");
    assert_eq!(hybrid["next_cursor"], Value::Null);
    assert_eq!(embedding_calls(&provider).await, 1);

    provider.reset().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&provider)
        .await;
    let degraded = with_ai
        .mcp_call(tool::SEARCH_DOCUMENTS, search)
        .await
        .unwrap();
    assert_eq!(
        degraded["mode"], "keyword",
        "an unreachable provider is not hybrid"
    );
    assert_eq!(ids(&degraded), only_the_document);
}

async fn keyword_search(fixture: &McpFixture, query: &str) -> Vec<Value> {
    let key = fixture.key(&["library:read"]).await;
    let found = fixture
        .app
        .authed_client(&key)
        .mcp_call(tool::SEARCH_DOCUMENTS, json!({"query": query}))
        .await
        .unwrap();
    assert_eq!(found["mode"], "keyword");
    found["results"].as_array().unwrap().clone()
}

fn whole(highlights: &'static str, body: &'static str) -> Indexed<'static> {
    Indexed {
        chapter: None,
        highlights,
        body,
    }
}

#[tokio::test]
async fn the_excerpt_comes_from_the_part_that_matched() {
    let fixture = McpFixture::new().await;
    let harbour = whole(
        "The boats rest on the mud until the tide returns",
        "My grandfather fished these waters for fifty years and never minded the tide.",
    );
    save_indexed(&fixture.app, fixture.web.user.id, "Harbour", &[harbour]).await;
    let opening = "The keepers kept a log of every ship that passed the point, \
        noting its flag, its cargo and the hour, and the log runs without a gap from the \
        first winter to the night the light was switched off for good, two hundred and \
        twelve years later, when the last keeper rowed ashore.";
    let lighthouses = whole("", opening);
    let user = fixture.web.user.id;
    save_indexed(&fixture.app, user, "Notes on lighthouses", &[lighthouses]).await;
    let snippet = |results: Vec<Value>| results[0]["snippet"].as_str().unwrap().to_owned();

    let in_body = snippet(keyword_search(&fixture, "fifty years").await);
    assert!(in_body.contains("<mark>fifty</mark>"), "{in_body}");
    assert!(in_body.contains("fished these waters"), "{in_body}");
    let in_both = snippet(keyword_search(&fixture, "tide").await);
    assert!(
        in_both.contains("boats rest"),
        "highlights come first: {in_both}"
    );
    let title_only = snippet(keyword_search(&fixture, "lighthouses").await);
    assert_eq!(title_only, opening.chars().take(240).collect::<String>());
}

#[tokio::test]
async fn a_book_is_found_once_per_matching_chapter_and_says_which() {
    let fixture = McpFixture::new().await;
    let chapter = |key, title, body| Indexed {
        chapter: Some((key, title)),
        highlights: "",
        body,
    };
    let parts = [
        whole("", "Stories of the coast."),
        chapter(
            "ch01",
            "The keeper",
            "The keeper climbed the lighthouse stairs.",
        ),
        chapter(
            "ch02",
            "The storm",
            "Waves broke over the lighthouse all night.",
        ),
        chapter("ch03", "The harbour", "Boats waited in the harbour."),
    ];
    let book = save_indexed(&fixture.app, fixture.web.user.id, "Sea stories", &parts).await;

    let found = keyword_search(&fixture, "lighthouse").await;
    let mut chapters: Vec<(String, Value)> = found
        .iter()
        .map(|hit| {
            (
                hit["id"].as_str().unwrap().to_owned(),
                hit["section"].clone(),
            )
        })
        .collect();
    chapters.sort_by_key(|(_, section)| section.to_string());
    assert_eq!(
        chapters,
        [
            (
                book.document_id.clone(),
                json!({"key": "ch01", "title": "The keeper"})
            ),
            (
                book.document_id.clone(),
                json!({"key": "ch02", "title": "The storm"})
            ),
        ]
    );
}
