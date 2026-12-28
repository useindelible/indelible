use ind_application::repos::document_asset::DocumentAssetRepository;
use ind_application::repos::event::MutationSideEffects;
use ind_application::repos::highlight::HighlightRepository;
use ind_domain::job_types::{DOCUMENT_REPROCESS, HIGHLIGHT_PLACE_DOCUMENT};
use ind_domain::{
    ArchiveAssetKind, ArchiveAssetStatus, HighlightId, HighlightSourceLocator, NewDocumentAsset,
    NewHighlight,
};
use ind_persistence::repos::{PgDocumentAssetRepository, PgHighlightRepository};
use ind_test_support::{DocumentFactory, build_epub};
use ind_worker::jobs::highlight_placement::run_highlight_placement_backfill;
use reqwest::StatusCode;
use reqwest::multipart::{Form, Part};
use serde_json::json;

use super::common::{
    SaveScenario, assert_json_response, build_worker_context, dispatch_pending_jobs,
};
use super::highlight_placement_tests::{highlight, saved_page};
use super::mcp_support::McpFixture;
use super::placement_support::{by_id, place_again, slice, synced_highlights, unplaced, updates};

#[tokio::test]
async fn a_book_made_again_leaves_a_highlight_with_a_position_as_it_is() {
    let scenario = SaveScenario::new().await;
    let web = scenario.web_client();
    let book = build_epub("Rules", &[("One", "Ownership has one rule.")]);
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
    let elsewhere = json!({"color": "yellow", "text_content": "has one rule",
        "locator": {"type": "epub", "chapter": "gone", "start_offset": 0, "end_offset": 12}});
    let stored = assert_json_response(
        web.post_json(
            &format!("/api/v1/documents/{document}/highlights"),
            &elsewhere,
        )
        .await,
        StatusCode::CREATED,
    )
    .await;
    let before = synced_highlights(&web, document).await;

    let reprocess = web
        .post_json(
            &format!("/api/v1/documents/{document}/reprocess"),
            &json!({}),
        )
        .await;
    assert_json_response(reprocess, StatusCode::OK).await;
    assert_eq!(
        scenario.run_pending_jobs_of_type(DOCUMENT_REPROCESS).await,
        1
    );
    assert_eq!(
        scenario
            .total_job_count_by_type(HIGHLIGHT_PLACE_DOCUMENT)
            .await,
        0
    );
    place_again(&scenario.app, document).await;

    assert_eq!(synced_highlights(&web, document).await, before);
    assert_eq!(updates(&scenario.app, &stored).await, 0);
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
    assert_eq!((stats.documents, stats.placed, stats.failed), (1, 1, 0));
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
async fn a_highlight_stored_before_the_copy_is_placed_once_the_copy_is_written() {
    const COPY: &str = "<p>Every value has one owner.</p>";
    let fixture = McpFixture::new().await;
    let (app, user) = (&fixture.app, fixture.web.user.id);
    let web = fixture.web_client();
    let document = DocumentFactory::new(user).insert(app.pool()).await.id;
    PgHighlightRepository::new(app.pool().clone())
        .create_for_document(
            &NewHighlight {
                id: HighlightId::new(),
                document_id: document,
                user_id: user,
                color: "yellow".into(),
                text_content: "has one owner".into(),
                locator: None,
                source_locator: Some(HighlightSourceLocator::TextQuote {
                    prefix: Some("Every value ".into()),
                    suffix: None,
                }),
            },
            MutationSideEffects::none(),
        )
        .await
        .unwrap();
    let document_id = document.to_string();
    let key = format!("tests/placement/{document}");
    let assets = PgDocumentAssetRepository::new(app.pool().clone());
    let write = |kind, status| {
        assets.upsert_document_asset(NewDocumentAsset {
            document_id: document,
            asset_kind: kind,
            s3_key: key.clone(),
            s3_bucket: "test-bucket".into(),
            content_type: "text/html".into(),
            size_bytes: 64,
            status,
            failed_reason: None,
        })
    };

    place_again(app, &document_id).await;
    assert!(synced_highlights(&web, &document_id).await[0]["locator"].is_null());

    for (kind, status) in [
        (ArchiveAssetKind::Thumbnail, ArchiveAssetStatus::Completed),
        (ArchiveAssetKind::ReadableHtml, ArchiveAssetStatus::Failed),
    ] {
        write(kind, status).await.unwrap();
        assert_eq!(
            dispatch_pending_jobs(app, HIGHLIGHT_PLACE_DOCUMENT).await,
            0
        );
    }

    let storage = app.storage().await;
    storage
        .upload(
            &key,
            "text/html",
            bytes::Bytes::from_static(COPY.as_bytes()),
        )
        .await
        .unwrap();
    for jobs in [1, 0] {
        write(
            ArchiveAssetKind::ReadableHtml,
            ArchiveAssetStatus::Completed,
        )
        .await
        .unwrap();
        assert_eq!(
            dispatch_pending_jobs(app, HIGHLIGHT_PLACE_DOCUMENT).await,
            jobs
        );
        let placed = synced_highlights(&web, &document_id).await;
        assert_eq!(slice(COPY, &placed[0]), "has one owner");
        assert_eq!(updates(app, &placed[0]).await, 1);
    }
}
