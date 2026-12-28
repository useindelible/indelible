use std::io::Cursor;

use ind_domain::job_types;
use ind_mcp_types::tool;
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::common::dispatch_pending_jobs;
use super::mcp_support::McpFixture;

#[tokio::test]
async fn a_read_only_key_exports_the_library_and_downloads_it() {
    let fixture = McpFixture::new().await;
    fixture.saved_document("Ownership", "body").await;
    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);

    let started = mcp
        .mcp_call(tool::EXPORT_DOCUMENTS, json!({}))
        .await
        .unwrap();
    assert_eq!(started["created"], true);
    assert_eq!(started["export"]["status"], "pending");
    assert_eq!(started["export"]["download_url"], Value::Null);
    let export_id = started["export"]["export_id"].clone();

    let joined = mcp
        .mcp_call(tool::EXPORT_DOCUMENTS, json!({}))
        .await
        .unwrap();
    assert_eq!(joined["created"], false);
    assert_eq!(joined["export"]["export_id"], export_id);
    for (arguments, reason) in [
        (json!({"updated_since": "yesterday"}), "RFC 3339"),
        (
            json!({"updated_since": "2020-01-01T00:00:00Z"}),
            "still being built",
        ),
    ] {
        let refused = mcp
            .mcp_call(tool::EXPORT_DOCUMENTS, arguments)
            .await
            .unwrap_err();
        assert!(refused.contains(reason), "{refused}");
    }

    dispatch_pending_jobs(&fixture.app, job_types::LIBRARY_EXPORT_MARKDOWN).await;
    let done = mcp
        .mcp_call(tool::GET_EXPORT_STATUS, json!({"export_id": export_id}))
        .await
        .unwrap();
    assert_eq!(done["status"], "completed", "{done}");
    assert_eq!(done["document_count"], 1);
    let url = done["download_url"].as_str().unwrap();
    let path = &url[url.find("/api/v1/assets/exports/").expect("an export link")..];

    let download = fixture.app.get(path).await;
    assert_eq!(download.status(), StatusCode::OK);
    let bytes = download.bytes().await.unwrap();
    let archive = zip::ZipArchive::new(Cursor::new(bytes.as_ref())).unwrap();
    let names: Vec<_> = archive.file_names().map(Result::unwrap).collect();
    assert_eq!(names, ["Ownership.md"]);

    let stranger_session = fixture.app.create_web_session().await;
    let stranger_key =
        super::mcp_support::issue_key(&fixture.app, &stranger_session, &["library:read"]).await;
    let stranger = fixture.app.authed_client(&stranger_key);
    for (arguments, reason) in [
        (json!({"export_id": export_id}), "not found"),
        (json!({"export_id": "doc_123"}), "exp_"),
    ] {
        let refused = stranger
            .mcp_call(tool::GET_EXPORT_STATUS, arguments)
            .await
            .unwrap_err();
        assert!(refused.contains(reason), "{refused}");
    }
}
