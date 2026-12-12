use ind_test_support::{TestApp, TestAuthSession, spawn_app};
use reqwest::StatusCode;
use serde_json::json;

use super::common::assert_json_response as json_response;

async fn issue(app: &TestApp, session: &TestAuthSession, name: &str) -> String {
    let created = json_response(
        app.authed_client(session)
            .post_json(
                "/api/v1/tokens",
                &json!({"name": name, "permissions": ["library:read"]}),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    created["id"].as_str().expect("created token id").to_owned()
}

#[tokio::test]
async fn revoking_a_token_that_is_not_yours_or_does_not_exist_is_not_found() {
    let app = spawn_app().await;
    let owner = app.create_web_session().await;
    let stranger = app.create_web_session().await;
    let token_id = issue(&app, &owner, "owned").await;

    let by_stranger = app
        .authed_client(&stranger)
        .delete(&format!("/api/v1/tokens/{token_id}"))
        .await;
    assert_eq!(by_stranger.status(), StatusCode::NOT_FOUND);

    let by_owner = app
        .authed_client(&owner)
        .delete(&format!("/api/v1/tokens/{token_id}"))
        .await;
    assert_eq!(by_owner.status(), StatusCode::NO_CONTENT);

    let again = app
        .authed_client(&owner)
        .delete(&format!("/api/v1/tokens/{token_id}"))
        .await;
    assert_eq!(again.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn token_names_are_limited_by_characters_not_bytes() {
    let app = spawn_app().await;
    let session = app.create_web_session().await;

    issue(&app, &session, &"é".repeat(100)).await;

    let too_long = app
        .authed_client(&session)
        .post_json(
            "/api/v1/tokens",
            &json!({"name": "é".repeat(101), "permissions": ["library:read"]}),
        )
        .await;
    assert_eq!(too_long.status(), StatusCode::UNPROCESSABLE_ENTITY);
}
