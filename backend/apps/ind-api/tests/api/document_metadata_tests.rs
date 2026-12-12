use ind_application::repos::document::{
    DocumentRenderedMetadata, DocumentRepository, DocumentYoutubeEnrichment,
};
use ind_domain::{Document, DocumentId, job_types};
use ind_persistence::repos::PgDocumentRepository;
use reqwest::StatusCode;
use serde_json::json;

use super::common::assert_json_response;
use super::mcp_support::{McpFixture, save_document};

async fn stored(fixture: &McpFixture, document_id: &str) -> Document {
    let id: DocumentId = document_id.parse().unwrap();
    PgDocumentRepository::new(fixture.app.pool().clone())
        .find_by_id(fixture.web.user.id, id)
        .await
        .unwrap()
        .expect("document exists")
}

/// Runs both background enrichment writes with values that differ from what is stored.
async fn enrich(fixture: &McpFixture, document_id: &str) {
    let id: DocumentId = document_id.parse().unwrap();
    let repo = PgDocumentRepository::new(fixture.app.pool().clone());
    repo.apply_youtube_enrichment(
        fixture.web.user.id,
        id,
        DocumentYoutubeEnrichment {
            title: Some("Title from YouTube".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    repo.apply_rendered_metadata(
        fixture.web.user.id,
        id,
        DocumentRenderedMetadata {
            title: Some("Title from the page".into()),
            author: Some("Author from the page".into()),
            excerpt: None,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn an_edited_title_and_author_survive_later_enrichment() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let edited = fixture.saved_document("Original", "body").await;
    let untouched = fixture.saved_document("Untouched", "body").await;
    let path = format!("/api/v1/documents/{}", edited.document_id);

    let updated = assert_json_response(
        web.patch_json(
            &path,
            &json!({"title": "  My title ", "author": "Ada Lovelace"}),
        )
        .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(updated["title"], "My title");
    assert_eq!(updated["author"], "Ada Lovelace");
    let reader = assert_json_response(web.get(&path).await, StatusCode::OK).await;
    assert_eq!(reader["title"], "My title");
    let queued: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job_outbox WHERE job_type = $1 AND dedupe_key = $2",
    )
    .bind(job_types::SEARCH_REINDEX_DOCUMENT)
    .bind(format!(
        "{}:{}",
        job_types::SEARCH_REINDEX_DOCUMENT,
        edited.document_id
    ))
    .fetch_one(fixture.app.pool())
    .await
    .unwrap();
    assert_eq!(queued, 1, "the new title has to reach search");

    enrich(&fixture, &edited.document_id).await;
    let kept = stored(&fixture, &edited.document_id).await;
    assert_eq!(kept.title, "My title");
    assert_eq!(kept.author.as_deref(), Some("Ada Lovelace"));

    enrich(&fixture, &untouched.document_id).await;
    let enriched = stored(&fixture, &untouched.document_id).await;
    assert_eq!(enriched.title, "Title from YouTube");
    assert_eq!(enriched.author.as_deref(), Some("Author from the page"));

    let cleared = assert_json_response(
        web.patch_json(&path, &json!({"author": null})).await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(cleared["title"], "My title");
    assert_eq!(cleared["author"], serde_json::Value::Null);
    enrich(&fixture, &edited.document_id).await;
    assert_eq!(stored(&fixture, &edited.document_id).await.author, None);
}

#[tokio::test]
async fn a_metadata_edit_is_validated_and_scoped_to_the_owner() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let saved = fixture.saved_document("Original", "body").await;
    let path = format!("/api/v1/documents/{}", saved.document_id);

    for refused in [
        json!({}),
        json!({"title": "  "}),
        json!({"title": "t".repeat(501)}),
    ] {
        let response = web.patch_json(&path, &refused).await;
        assert_eq!(
            response.status(),
            StatusCode::UNPROCESSABLE_ENTITY,
            "{refused}"
        );
    }

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let not_mine = web
        .patch_json(
            &format!("/api/v1/documents/{}", theirs.document_id),
            &json!({"title": "Mine now"}),
        )
        .await;
    assert_eq!(not_mine.status(), StatusCode::NOT_FOUND);

    let reader = fixture.key(&["library:read"]).await;
    let read_only = fixture
        .app
        .authed_client(&reader)
        .patch_json(&path, &json!({"title": "Nope"}))
        .await;
    assert_eq!(read_only.status(), StatusCode::FORBIDDEN);
    assert_eq!(stored(&fixture, &saved.document_id).await.title, "Original");
}
