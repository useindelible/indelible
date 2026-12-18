use std::io::{Cursor, Read};

use chrono::Utc;
use ind_application::repos::library_export::LibraryExportRepository;
use ind_domain::job_types;
use ind_persistence::repos::PgLibraryExportRepository;
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::common::{assert_json_response, dispatch_pending_jobs};
use super::mcp_support::{McpFixture, highlight};

const PAGE: &str = "<html><body><h1>Ownership: a/b</h1><p>Each value has <em>one</em> owner.</p>\
    <p>Values move.</p></body></html>";

/// The path and query of a download link, which is issued as an absolute URL.
fn link_path(url: &str) -> &str {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    &after_scheme[after_scheme.find('/').expect("link has a path")..]
}

fn files(zip_bytes: &[u8]) -> Vec<(String, String)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes)).expect("a ZIP");
    (0..archive.len())
        .map(|index| {
            let mut file = archive.by_index(index).unwrap();
            let mut text = String::new();
            file.read_to_string(&mut text).unwrap();
            (file.name().unwrap().into_owned(), text)
        })
        .collect()
}

async fn start(fixture: &McpFixture, body: Value, expected: StatusCode) -> Value {
    assert_json_response(
        fixture
            .web_client()
            .post_json("/api/v1/export/markdown", &body)
            .await,
        expected,
    )
    .await
}

async fn status(fixture: &McpFixture, export_id: &str) -> Value {
    assert_json_response(
        fixture
            .web_client()
            .get(&format!("/api/v1/export/markdown/{export_id}"))
            .await,
        StatusCode::OK,
    )
    .await
}

#[tokio::test]
async fn a_library_is_exported_as_markdown_and_downloaded_through_its_link() {
    let fixture = McpFixture::new().await;
    let readable = fixture.readable_document("Ownership: a/b", PAGE).await;
    fixture.saved_document("Ownership: a/b", "body").await;
    let client = fixture.web_client();
    let highlight_id = highlight(&client, &readable.document_id, "one owner").await;
    assert_json_response(
        client
            .put_json(
                &format!("/api/v1/highlights/{highlight_id}/note"),
                &json!({"body": "the rule"}),
            )
            .await,
        StatusCode::OK,
    )
    .await;

    assert_json_response(
        client
            .put_json(
                &format!("/api/v1/documents/{}/note", readable.document_id),
                &json!({"body": "my own summary"}),
            )
            .await,
        StatusCode::OK,
    )
    .await;
    let bookmark = client
        .post_json(
            &format!("/api/v1/documents/{}/highlights", readable.document_id),
            &json!({
                "color": "bookmark",
                "text_content": "a bookmarked page",
                "locator": {"type": "html", "start_offset": 0, "end_offset": 17}
            }),
        )
        .await;
    assert_eq!(bookmark.status(), StatusCode::CREATED);

    let started = start(&fixture, json!({}), StatusCode::ACCEPTED).await;
    let export_id = started["id"].as_str().unwrap().to_owned();
    assert_eq!(started["status"], "pending");
    assert_eq!(started["download_url"], Value::Null);

    let joined = start(&fixture, json!({}), StatusCode::OK).await;
    assert_eq!(
        joined["id"], started["id"],
        "the same request joins the export"
    );
    start(
        &fixture,
        json!({"updated_since": "2020-01-01T00:00:00Z"}),
        StatusCode::CONFLICT,
    )
    .await;

    assert_eq!(
        dispatch_pending_jobs(&fixture.app, job_types::LIBRARY_EXPORT_MARKDOWN).await,
        1
    );
    let done = status(&fixture, &export_id).await;
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["document_count"], 2);
    assert!(done["size_bytes"].as_i64().unwrap() > 0);
    let link = link_path(done["download_url"].as_str().unwrap()).to_owned();

    let download = fixture.app.get(&link).await;
    assert_eq!(download.status(), StatusCode::OK);
    assert_eq!(download.headers()["content-type"], "application/zip");
    assert!(
        download.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .starts_with("attachment; filename=\"indelible-export-")
    );
    let mut exported = files(&download.bytes().await.unwrap());
    exported.sort();
    let names: Vec<&str> = exported.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Ownership a b (2).md", "Ownership a b.md"]);
    let with_text = exported
        .iter()
        .map(|(_, text)| text)
        .find(|text| text.contains("Values move."))
        .expect("one file carries the document text");
    assert!(
        with_text.contains("title: \"Ownership: a/b\""),
        "{with_text}"
    );
    assert!(
        with_text.contains("\n# Ownership: a/b\n\nEach value has *one* owner."),
        "the title is written once: {with_text}"
    );
    assert!(
        with_text.contains(
            "## Note\n\nmy own summary\n\n## Highlights\n\n> one owner\n\nNote: the rule\n"
        ),
        "{with_text}"
    );
    assert!(
        !with_text.contains("a bookmarked page"),
        "a bookmark is not a highlight: {with_text}"
    );

    let forged = format!("{}0", link);
    assert_eq!(
        fixture.app.get(&forged).await.status(),
        StatusCode::FORBIDDEN
    );
    let stranger = fixture.app.create_web_session().await;
    let hidden = fixture
        .app
        .authed_client(&stranger)
        .get(&format!("/api/v1/export/markdown/{export_id}"))
        .await;
    assert_eq!(hidden.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_export_covers_only_what_changed_and_does_not_outlive_its_retention() {
    let fixture = McpFixture::new().await;
    let old = fixture.saved_document("Old", "body").await;
    fixture.saved_document("New", "body").await;
    for table in ["library_entries", "documents"] {
        let column = if table == "documents" {
            "id"
        } else {
            "document_id"
        };
        sqlx::query(&format!(
            "UPDATE {table} SET updated_at = now() - interval '10 days' WHERE {column} = $1::uuid"
        ))
        .bind(old.document_id.trim_start_matches("doc_"))
        .execute(fixture.app.pool())
        .await
        .unwrap();
    }
    let since = (Utc::now() - chrono::Duration::days(1)).to_rfc3339();

    let started = start(
        &fixture,
        json!({"updated_since": since}),
        StatusCode::ACCEPTED,
    )
    .await;
    let export_id = started["id"].as_str().unwrap().to_owned();
    dispatch_pending_jobs(&fixture.app, job_types::LIBRARY_EXPORT_MARKDOWN).await;
    let done = status(&fixture, &export_id).await;
    assert_eq!(done["document_count"], 1, "{done}");
    let link = link_path(done["download_url"].as_str().unwrap()).to_owned();
    let exported = files(&fixture.app.get(&link).await.bytes().await.unwrap());
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0].0, "New.md");

    // Highlighting an old document is a change to it, though its own row is untouched.
    highlight(&fixture.web_client(), &old.document_id, "body").await;
    let again = start(
        &fixture,
        json!({"updated_since": since}),
        StatusCode::ACCEPTED,
    )
    .await;
    dispatch_pending_jobs(&fixture.app, job_types::LIBRARY_EXPORT_MARKDOWN).await;
    let again = status(&fixture, again["id"].as_str().unwrap()).await;
    assert_eq!(again["document_count"], 2, "{again}");

    // An export nothing finished is settled as failed by whoever asks after the deadline,
    // and no longer blocks the next one.
    let stalled = start(&fixture, json!({}), StatusCode::ACCEPTED).await;
    let stalled_id = stalled["id"].as_str().unwrap().to_owned();
    sqlx::query("UPDATE library_exports SET created_at = now() - interval '31 minutes' WHERE status = 'pending'")
        .execute(fixture.app.pool())
        .await
        .unwrap();
    let failed = status(&fixture, &stalled_id).await;
    assert_eq!(failed["status"], "failed");
    assert!(
        failed["error"].as_str().unwrap().contains("start it again"),
        "{failed}"
    );
    assert_eq!(
        dispatch_pending_jobs(&fixture.app, job_types::LIBRARY_EXPORT_MARKDOWN).await,
        1,
        "the job of a failed export has nothing to build"
    );
    assert_eq!(status(&fixture, &stalled_id).await["status"], "failed");

    // The deadline runs from when a worker picked the export up, so time spent queued does
    // not count against the build. A ZIP that finishes after its export was failed is not
    // recorded, which is the worker's cue to delete it.
    let slow = start(&fixture, json!({}), StatusCode::ACCEPTED).await;
    let slow_id = slow["id"].as_str().unwrap().to_owned();
    sqlx::query(
        "UPDATE library_exports SET status = 'running', \
         created_at = now() - interval '31 minutes', started_at = now() - interval '1 minute' \
         WHERE status = 'pending'",
    )
    .execute(fixture.app.pool())
    .await
    .unwrap();
    assert_eq!(status(&fixture, &slow_id).await["status"], "running");
    let exports = PgLibraryExportRepository::new(fixture.app.pool().clone());
    let slow_export = slow_id.parse().unwrap();
    exports
        .mark_failed(slow_export, "stalled", Utc::now())
        .await
        .unwrap();
    let recorded = exports
        .mark_completed(slow_export, "late.zip", 1, 1, Utc::now())
        .await
        .unwrap();
    assert!(!recorded);

    sqlx::query("UPDATE library_exports SET expires_at = now() - interval '1 minute'")
        .execute(fixture.app.pool())
        .await
        .unwrap();
    assert_eq!(
        fixture.app.get(&link).await.status(),
        StatusCode::NOT_FOUND,
        "an expired export is not served even through a live link"
    );
    let storage = fixture.app.storage().await;
    let object_key = exports
        .find(export_id.parse().unwrap())
        .await
        .unwrap()
        .and_then(|export| export.object_key)
        .expect("completed export has an object");
    assert!(storage.exists(&object_key).await.unwrap());
    let removed = ind_worker::jobs::library_export::remove_expired_exports(
        &exports,
        storage.as_ref(),
        Utc::now(),
    )
    .await
    .unwrap();
    assert_eq!(removed, 4);
    assert!(!storage.exists(&object_key).await.unwrap());
    let gone = fixture
        .web_client()
        .get(&format!("/api/v1/export/markdown/{export_id}"))
        .await;
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
}
