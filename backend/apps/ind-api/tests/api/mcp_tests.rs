use ind_test_support::{TestAppOptions, spawn_app_with_options};
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::common::assert_json_response;
use super::mcp_support::{McpFixture, highlight, issue_key, save_document};

#[tokio::test]
async fn a_key_lists_and_runs_only_the_tools_its_permissions_cover() {
    let fixture = McpFixture::new().await;
    let reader = fixture.key(&["library:read"]).await;
    let feeds_only = fixture.key(&["feeds:read"]).await;

    let listed = fixture
        .app
        .authed_client(&reader)
        .mcp_reply("tools/list", json!({}))
        .await
        .expect("tools/list");
    let tools = listed["tools"].as_array().expect("tools array");
    let names: Vec<&str> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ind_mcp_types::tool::READ);
    for tool in tools {
        let name = &tool["name"];
        assert!(
            tool["description"]
                .as_str()
                .is_some_and(|text| !text.is_empty()),
            "{name}"
        );
        assert_eq!(tool["inputSchema"]["type"], "object", "{name}");
        assert_eq!(tool["outputSchema"]["type"], "object", "{name}");
        assert_eq!(tool["annotations"]["readOnlyHint"], true, "{name}");
    }

    let outsider = fixture.app.authed_client(&feeds_only);
    assert!(outsider.mcp_tool_names().await.is_empty());
    for name in ind_mcp_types::tool::READ {
        let refused = outsider.mcp_call(name, json!({})).await.unwrap_err();
        assert!(refused.contains("library:read"), "{name}: {refused}");
    }
}

#[tokio::test]
async fn read_tools_serve_the_callers_library_and_nobody_elses() {
    let fixture = McpFixture::new().await;
    let saved = fixture
        .saved_document(
            "Borrow checking in practice",
            "ownership and lifetimes in rust",
        )
        .await;
    let web = fixture.web_client();
    assert_json_response(
        web.put_json(
            &format!("/api/v1/library/{}/tags", saved.library_id),
            &json!({"tags": ["Rust"]}),
        )
        .await,
        StatusCode::OK,
    )
    .await;
    let highlight_id = highlight(&web, &saved.document_id, "ownership").await;
    assert_json_response(
        web.put_json(
            &format!("/api/v1/highlights/{highlight_id}/note"),
            &json!({"body": "the core idea"}),
        )
        .await,
        StatusCode::OK,
    )
    .await;

    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);

    let documents = mcp.mcp_call("list_documents", json!({})).await.unwrap();
    let listed = &documents["documents"][0];
    assert_eq!(listed["id"], saved.document_id);
    assert_eq!(listed["library_id"], saved.library_id);
    assert_eq!(listed["title"], "Borrow checking in practice");
    assert_eq!(listed["location"], "inbox");
    let archived = mcp
        .mcp_call("list_documents", json!({"location": "archive"}))
        .await
        .unwrap();
    assert_eq!(archived["documents"], json!([]));

    let tags = mcp.mcp_call("list_tags", json!({})).await.unwrap();
    assert_eq!(tags["tags"][0]["name"], "rust");
    assert_eq!(tags["tags"][0]["document_count"], 1);

    let found = mcp
        .mcp_call("search_documents", json!({"query": "lifetimes"}))
        .await
        .unwrap();
    assert_eq!(found["mode"], "keyword");
    assert_eq!(found["results"][0]["id"], saved.document_id);
    let blank = mcp
        .mcp_call("search_documents", json!({"query": "  "}))
        .await
        .unwrap_err();
    assert_eq!(blank, "query must not be empty");
    let endless = mcp
        .mcp_call("search_documents", json!({"query": "a".repeat(513)}))
        .await
        .unwrap_err();
    assert_eq!(endless, "query must be at most 512 characters");

    for id in [&saved.document_id, &saved.library_id] {
        let highlights = mcp
            .mcp_call("get_document_highlights", json!({"document": id}))
            .await
            .unwrap();
        assert_eq!(highlights["document_id"], saved.document_id);
        assert_eq!(highlights["library_id"], saved.library_id);
        assert_eq!(highlights["highlights"][0]["text"], "ownership");
        assert_eq!(highlights["highlights"][0]["note"], "the core idea");
    }

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Private", "lifetimes").await;
    let not_mine = mcp
        .mcp_call(
            "get_document_highlights",
            json!({"document": theirs.document_id}),
        )
        .await
        .unwrap_err();
    assert!(not_mine.starts_with("no saved document"), "{not_mine}");
    let malformed = mcp
        .mcp_call("get_document_highlights", json!({"document": "nonsense"}))
        .await
        .unwrap_err();
    assert!(malformed.contains("doc_"), "{malformed}");
    let mine_only = mcp
        .mcp_call("search_documents", json!({"query": "lifetimes"}))
        .await
        .unwrap();
    assert_eq!(mine_only["results"].as_array().unwrap().len(), 1);
    let still_mine = mcp.mcp_call("list_documents", json!({})).await.unwrap();
    assert_eq!(still_mine["documents"].as_array().unwrap().len(), 1);
    assert_eq!(still_mine["documents"][0]["id"], saved.document_id);
}

#[tokio::test]
async fn a_key_stops_working_when_it_expires_or_its_account_may_not_use_it() {
    let fixture = McpFixture::new().await;
    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);
    let user = fixture.web.user.id.into_uuid();
    assert_eq!(
        mcp.mcp("tools/list", json!({})).await.status(),
        StatusCode::OK
    );

    for (change, undo, refused) in [
        (
            "UPDATE users SET email_verified = false WHERE id = $1",
            "UPDATE users SET email_verified = true WHERE id = $1",
            StatusCode::FORBIDDEN,
        ),
        (
            "UPDATE users SET status = 'deactivated' WHERE id = $1",
            "UPDATE users SET status = 'active' WHERE id = $1",
            StatusCode::UNAUTHORIZED,
        ),
        (
            "UPDATE api_tokens SET expires_at = now() - interval '1 minute' WHERE user_id = $1",
            "UPDATE api_tokens SET expires_at = NULL WHERE user_id = $1",
            StatusCode::UNAUTHORIZED,
        ),
    ] {
        for (statement, expected) in [(change, refused), (undo, StatusCode::OK)] {
            sqlx::query(statement)
                .bind(user)
                .execute(fixture.app.pool())
                .await
                .unwrap();
            assert_eq!(
                mcp.mcp("tools/list", json!({})).await.status(),
                expected,
                "{statement}"
            );
        }
    }
}

#[tokio::test]
async fn only_a_live_api_key_reaches_the_endpoint() {
    let fixture = McpFixture::new().await;
    let list = json!({});

    let anonymous = fixture.app.post_json_anon("/mcp", &list).await;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let elsewhere = fixture.app.get("/no-such-path").await;
    assert_eq!(elsewhere.status(), StatusCode::NOT_FOUND);

    let session = fixture.web_client().mcp("tools/list", list.clone()).await;
    assert_eq!(session.status(), StatusCode::FORBIDDEN);

    let created = assert_json_response(
        fixture
            .web_client()
            .post_json(
                "/api/v1/tokens",
                &json!({"name": "short lived", "permissions": ["library:read"]}),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    let key =
        ind_test_support::TestPersonalAccessToken::new(created["raw_token"].as_str().unwrap());
    let mcp = fixture.app.authed_client(&key);
    assert_eq!(
        mcp.mcp("tools/list", list.clone()).await.status(),
        StatusCode::OK
    );

    let revoke = fixture
        .web_client()
        .delete(&format!(
            "/api/v1/tokens/{}",
            created["id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(revoke.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        mcp.mcp("tools/list", list).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn browsers_may_call_only_from_the_instances_own_origins() {
    let fixture = McpFixture::new().await;
    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);

    let foreign = mcp
        .mcp_from_origin("https://evil.example", "tools/list", json!({}))
        .await;
    assert_eq!(foreign.status(), StatusCode::FORBIDDEN);

    let own = mcp
        .mcp_from_origin(&fixture.app.address, "tools/list", json!({}))
        .await;
    assert_eq!(own.status(), StatusCode::OK);
}

#[tokio::test]
async fn the_endpoint_is_absent_until_switched_on() {
    let app = spawn_app_with_options(TestAppOptions {
        mcp_enabled: false,
        ..TestAppOptions::default()
    })
    .await;
    let session = app.create_web_session().await;
    let key = issue_key(&app, &session, &["library:read"]).await;

    let response = app.authed_client(&key).mcp("tools/list", json!({})).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let body: Option<Value> = response.json().await.ok();
    assert_eq!(body, None);
}
