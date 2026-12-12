use ind_test_support::{TestAppOptions, spawn_app, spawn_app_with_options};
use reqwest::StatusCode;
use serde_json::json;

use super::common::assert_json_response;

#[tokio::test]
async fn capabilities_are_public_and_list_the_optional_routes() {
    let app = spawn_app().await;

    let body =
        assert_json_response(app.get("/api/v1/server/capabilities").await, StatusCode::OK).await;

    assert_eq!(
        body,
        json!({ "capabilities": ["epub_chapter_list", "note_precondition", "api_docs", "mcp"] })
    );
}

#[tokio::test]
async fn capabilities_leave_out_what_the_operator_switched_off() {
    let app = spawn_app_with_options(TestAppOptions {
        api_docs_enabled: false,
        mcp_enabled: false,
        ..TestAppOptions::default()
    })
    .await;

    let body =
        assert_json_response(app.get("/api/v1/server/capabilities").await, StatusCode::OK).await;

    assert_eq!(
        body,
        json!({ "capabilities": ["epub_chapter_list", "note_precondition"] })
    );
}
