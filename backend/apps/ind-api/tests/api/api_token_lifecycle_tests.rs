use chrono::{DateTime, Utc};
use ind_test_support::{TestApp, TestAuthSession, TestPersonalAccessToken, spawn_app};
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

async fn last_used_at(app: &TestApp, session: &TestAuthSession) -> Option<DateTime<Utc>> {
    let listed = json_response(
        app.authed_client(session).get("/api/v1/tokens").await,
        StatusCode::OK,
    )
    .await;
    listed["data"][0]["last_used_at"]
        .as_str()
        .map(|value| value.parse().expect("last_used_at is a timestamp"))
}

#[tokio::test]
async fn last_use_is_recorded_at_most_once_per_staleness_window() {
    let app = spawn_app().await;
    let session = app.create_web_session().await;
    let created = json_response(
        app.authed_client(&session)
            .post_json(
                "/api/v1/tokens",
                &json!({"name": "tracked", "permissions": ["library:read"]}),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    let token = TestPersonalAccessToken::new(created["raw_token"].as_str().unwrap());
    assert_eq!(last_used_at(&app, &session).await, None);

    let use_token = || async {
        let response = app.authed_client(&token).get("/api/v1/tags").await;
        assert_eq!(response.status(), StatusCode::OK);
    };

    use_token().await;
    let first = last_used_at(&app, &session)
        .await
        .expect("first use is recorded");
    use_token().await;
    assert_eq!(last_used_at(&app, &session).await, Some(first));

    sqlx::query("UPDATE api_tokens SET last_used_at = last_used_at - interval '10 minutes'")
        .execute(app.pool())
        .await
        .unwrap();
    use_token().await;
    let refreshed = last_used_at(&app, &session)
        .await
        .expect("a stale timestamp is refreshed");
    assert!(refreshed >= first, "{refreshed} should not precede {first}");
}

#[tokio::test]
async fn any_api_token_can_inspect_itself_and_nothing_else_can() {
    let app = spawn_app().await;
    let session = app.create_web_session().await;
    let created = json_response(
        app.authed_client(&session)
            .post_json(
                "/api/v1/tokens",
                &json!({"name": "feeds only", "permissions": ["feeds:read"]}),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    let token = TestPersonalAccessToken::new(created["raw_token"].as_str().unwrap());

    let current = json_response(
        app.authed_client(&token)
            .get("/api/v1/tokens/current")
            .await,
        StatusCode::OK,
    )
    .await;
    assert_eq!(current["id"], created["id"]);
    assert_eq!(current["name"], "feeds only");
    assert_eq!(current["permissions"], json!(["feeds:read"]));
    assert!(current.get("raw_token").is_none());

    let with_session = app
        .authed_client(&session)
        .get("/api/v1/tokens/current")
        .await;
    assert_eq!(with_session.status(), StatusCode::FORBIDDEN);

    let revoke = app
        .authed_client(&session)
        .delete(&format!(
            "/api/v1/tokens/{}",
            created["id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(revoke.status(), StatusCode::NO_CONTENT);
    let after_revoke = app
        .authed_client(&token)
        .get("/api/v1/tokens/current")
        .await;
    assert_eq!(after_revoke.status(), StatusCode::UNAUTHORIZED);
}
