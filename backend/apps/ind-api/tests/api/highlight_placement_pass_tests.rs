use ind_application::repos::document_asset::DocumentAssetRepository;
use ind_domain::job_types::{DOCUMENT_REPROCESS, HIGHLIGHT_PLACE_DOCUMENT};
use ind_domain::{ArchiveAssetKind, ArchiveAssetStatus, DocumentId, NewDocumentAsset};
use ind_persistence::repos::PgDocumentAssetRepository;
use ind_test_support::{AuthedClient, build_epub};
use ind_worker::jobs::highlight_placement::run_highlight_placement_backfill;
use reqwest::StatusCode;
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};

use super::common::{SaveScenario, assert_json_response, build_worker_context};
use super::highlight_placement_tests::{highlight, saved_page};
use super::mcp_support::{McpFixture, highlight_at};
use super::placement_support::{by_id, offsets, slice, synced_highlights, unplaced, updates};

async fn chapter(web: &AuthedClient<'_>, document: &str, spine: usize) -> String {
    web.get(&format!(
        "/api/v1/documents/{document}/epub/chapters/{spine}"
    ))
    .await
    .text()
    .await
    .unwrap()
}

async fn chapter_key(web: &AuthedClient<'_>, document: &str, spine: usize) -> Value {
    let contents = assert_json_response(
        web.get(&format!("/api/v1/documents/{document}/epub/toc"))
            .await,
        StatusCode::OK,
    )
    .await;
    contents["toc"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["spine_index"] == spine)
        .unwrap()["id"]
        .clone()
}

async fn highlight_in_book(web: &AuthedClient<'_>, document: &str, body: Value) -> Value {
    assert_json_response(
        web.post_json(&format!("/api/v1/documents/{document}/highlights"), &body)
            .await,
        StatusCode::CREATED,
    )
    .await
}

#[tokio::test]
async fn a_book_made_again_moves_a_highlight_to_the_same_words() {
    let scenario = SaveScenario::new().await;
    let (app, web) = (&scenario.app, scenario.web_client());
    let book = build_epub(
        "Rules",
        &[
            ("One", "Ownership has one rule."),
            ("Two", "Borrowing &mdash; it ends here."),
        ],
    );
    let form = Form::new().part(
        "file",
        Part::bytes(book)
            .file_name("rules.epub")
            .mime_str("application/epub+zip")
            .unwrap(),
    );
    let uploaded = assert_json_response(
        web.post_multipart("/api/v1/library/uploads", form).await,
        StatusCode::OK,
    )
    .await;
    let document = uploaded["document_id"].as_str().unwrap();

    // The chapter as it was stored before the dash was kept: later words sat one place
    // earlier, and a highlight made in the reader then holds those offsets.
    let current = chapter(&web, document, 1).await;
    let earlier = current.replacen('\u{2014}', "", 1);
    assert_ne!(earlier, current);
    let toc_key: String = sqlx::query_scalar(
        "SELECT a.s3_key FROM archive_assets a \
         WHERE a.asset_kind = 'epub' AND a.document_id = $1",
    )
    .bind(uuid::Uuid::parse_str(document.trim_start_matches("doc_")).unwrap())
    .fetch_one(app.pool())
    .await
    .unwrap();
    app.storage()
        .await
        .upload(
            &toc_key.replace("epub_toc.json", "epub_ch_1.html"),
            "text/html",
            earlier.clone().into(),
        )
        .await
        .unwrap();
    let (start, end) = offsets(&earlier, "it ends here", 0);
    let shifted = highlight_in_book(&web, document, json!({"color": "yellow",
        "text_content": "it ends here", "locator": {"type": "epub",
        "chapter": chapter_key(&web, document, 1).await, "start_offset": start, "end_offset": end}}))
    .await;
    let first = chapter(&web, document, 0).await;
    let (start, end) = offsets(&first, "Ownership has", 0);
    let steady = highlight_in_book(&web, document, json!({"color": "blue",
        "text_content": "Ownership has", "locator": {"type": "epub",
        "chapter": chapter_key(&web, document, 0).await, "start_offset": start, "end_offset": end}}))
    .await;
    let before = synced_highlights(&web, document).await;

    let reprocess = web
        .post_json(
            &format!("/api/v1/documents/{document}/reprocess"),
            &json!({}),
        )
        .await;
    assert_json_response(reprocess, StatusCode::OK).await;
    scenario.run_pending_jobs_of_type(DOCUMENT_REPROCESS).await;
    assert_eq!(
        scenario
            .pending_job_count_by_type(HIGHLIGHT_PLACE_DOCUMENT)
            .await,
        1
    );
    scenario
        .run_pending_jobs_of_type(HIGHLIGHT_PLACE_DOCUMENT)
        .await;

    let after = synced_highlights(&web, document).await;
    let moved = by_id(&after, &shifted["id"]);
    assert_eq!(
        slice(&chapter(&web, document, 1).await, moved),
        "it ends here"
    );
    assert_eq!(
        moved["locator"]["start_offset"],
        start_of(&before, &shifted) + 1
    );
    assert_eq!(updates(app, moved).await, 1);
    assert_eq!(by_id(&after, &steady["id"]), by_id(&before, &steady["id"]));
    assert_eq!(updates(app, &steady).await, 0);
}

fn start_of(highlights: &[Value], highlight: &Value) -> i64 {
    by_id(highlights, &highlight["id"])["locator"]["start_offset"]
        .as_i64()
        .unwrap()
}

#[tokio::test]
async fn the_one_pass_places_a_highlight_stored_before_positions_were_filled_in() {
    let scenario = SaveScenario::new().await;
    let (entry, document, copy) = saved_page(&scenario).await;
    let old = highlight(&scenario, &entry, unplaced("has one owner", None, None)).await;
    sqlx::query("DELETE FROM job_outbox WHERE job_type = $1")
        .bind(HIGHLIGHT_PLACE_DOCUMENT)
        .execute(scenario.app.pool())
        .await
        .unwrap();
    let ctx = build_worker_context(&scenario.app);
    let pass = || {
        run_highlight_placement_backfill(
            ctx.highlight_placement.clone().unwrap(),
            ctx.highlight_repo.clone().unwrap(),
            ctx.maintenance_task_repo.clone(),
            "test-worker",
        )
    };

    let stats = pass().await.unwrap().expect("the pass runs once");
    assert_eq!((stats.documents, stats.moved, stats.failed), (1, 1, 0));
    let web = scenario.web_client();
    let placed = synced_highlights(&web, &document).await;
    assert_eq!(slice(&copy, by_id(&placed, &old["id"])), "has one owner");

    assert_eq!(
        pass().await.unwrap(),
        None,
        "a finished pass does not run again"
    );
    assert_eq!(synced_highlights(&web, &document).await, placed);
    assert_eq!(updates(&scenario.app, &old).await, 1);
}

#[tokio::test]
async fn writing_reader_content_asks_for_placement_only_where_passages_are_highlighted() {
    let fixture = McpFixture::new().await;
    let saved = fixture
        .readable_document("Rules", "<p>Every value has one owner.</p>")
        .await;
    let document: DocumentId = saved.document_id.parse().unwrap();
    let assets = PgDocumentAssetRepository::new(fixture.app.pool().clone());
    let rewrite = |kind, status| {
        assets.upsert_document_asset(NewDocumentAsset {
            document_id: document,
            asset_kind: kind,
            s3_key: format!("tests/mcp/{document}"),
            s3_bucket: "test-bucket".into(),
            content_type: "text/html".into(),
            size_bytes: 64,
            status,
            failed_reason: None,
        })
    };
    let requested = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM job_outbox WHERE job_type = $1 AND dispatched_at IS NULL",
        )
        .bind(HIGHLIGHT_PLACE_DOCUMENT)
        .fetch_one(fixture.app.pool())
        .await
        .unwrap()
    };
    assert_eq!(
        requested().await,
        0,
        "the first write found nothing to place"
    );
    highlight_at(
        &fixture.web_client(),
        &saved.document_id,
        "has one owner",
        (12, 25),
    )
    .await;
    assert_eq!(
        requested().await,
        0,
        "a highlight with a position asks for nothing"
    );

    rewrite(ArchiveAssetKind::Thumbnail, ArchiveAssetStatus::Completed)
        .await
        .unwrap();
    rewrite(ArchiveAssetKind::ReadableHtml, ArchiveAssetStatus::Failed)
        .await
        .unwrap();
    assert_eq!(
        requested().await,
        0,
        "neither write changes what the reader shows"
    );
    rewrite(
        ArchiveAssetKind::ReadableHtml,
        ArchiveAssetStatus::Completed,
    )
    .await
    .unwrap();
    assert_eq!(requested().await, 1);
}
