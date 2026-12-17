use chrono::Utc;
use ind_mcp_types::tool;
use ind_test_support::AuthedClient;
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::mcp_support::{McpFixture, highlight, issue_key};

async fn texts(mcp: &AuthedClient<'_>, name: &str, arguments: Value) -> Vec<String> {
    let page = mcp.mcp_call(name, arguments).await.unwrap();
    page["highlights"]
        .as_array()
        .unwrap()
        .iter()
        .map(|highlight| highlight["text"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn highlights_are_listed_and_searched_across_the_library() {
    let fixture = McpFixture::new().await;
    let web = fixture.web_client();
    let alpha = fixture.saved_document("Alpha", "body").await;
    let beta = fixture.saved_document("Beta", "body").await;
    let first = highlight(&web, &alpha.document_id, "ownership moves values").await;
    highlight(&web, &alpha.document_id, "lifetimes outlive scopes").await;
    highlight(&web, &beta.document_id, "ownership again").await;
    let bookmark = web
        .post_json(
            &format!("/api/v1/documents/{}/highlights", alpha.document_id),
            &json!({
                "color": "bookmark",
                "text_content": "ownership of a whole page",
                "locator": {"type": "html", "start_offset": 0, "end_offset": 25}
            }),
        )
        .await;
    assert_eq!(bookmark.status(), StatusCode::CREATED);
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    mcp.mcp_call(
        tool::SET_HIGHLIGHT_NOTE,
        json!({"highlight": first, "note": "the borrow checker enforces this"}),
    )
    .await
    .unwrap();
    mcp.mcp_call(
        tool::ADD_TAGS_TO_HIGHLIGHT,
        json!({"highlight": first, "tags": ["Core"]}),
    )
    .await
    .unwrap();

    let everything = mcp
        .mcp_call(tool::LIST_HIGHLIGHTS, json!({}))
        .await
        .unwrap();
    let listed = everything["highlights"].as_array().unwrap();
    let summary: Vec<(&str, &str)> = listed
        .iter()
        .map(|item| {
            (
                item["text"].as_str().unwrap(),
                item["document_title"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("ownership again", "Beta"),
            ("lifetimes outlive scopes", "Alpha"),
            ("ownership moves values", "Alpha"),
        ]
    );
    assert_eq!(listed[2]["note"], "the borrow checker enforces this");
    assert_eq!(listed[2]["tags"], json!(["core"]));
    assert_eq!(everything["next_cursor"], Value::Null);

    let first_page = mcp
        .mcp_call(tool::LIST_HIGHLIGHTS, json!({"limit": 2}))
        .await
        .unwrap();
    assert_eq!(first_page["highlights"].as_array().unwrap().len(), 2);
    let rest = texts(
        &mcp,
        tool::LIST_HIGHLIGHTS,
        json!({"limit": 2, "cursor": first_page["next_cursor"]}),
    )
    .await;
    assert_eq!(rest, ["ownership moves values"]);

    let list = |filter: Value| texts(&mcp, tool::LIST_HIGHLIGHTS, filter);
    assert_eq!(list(json!({"document": alpha.library_id})).await.len(), 2);
    assert_eq!(
        list(json!({"tag": " core "})).await,
        ["ownership moves values"]
    );
    assert_eq!(
        list(json!({"updated_since": "2020-01-01T00:00:00Z"}))
            .await
            .len(),
        3
    );
    assert!(
        list(json!({"updated_since": "2999-01-01T00:00:00Z"}))
            .await
            .is_empty()
    );

    let search = |query: &str| texts(&mcp, tool::SEARCH_HIGHLIGHTS, json!({"query": query}));
    assert_eq!(
        search("ownership").await,
        ["ownership again", "ownership moves values"]
    );
    assert_eq!(search("borrow").await, ["ownership moves values"]);
    assert_eq!(
        search("ownership borrow").await,
        ["ownership moves values"],
        "a query can match across a highlight and its note"
    );
    assert_eq!(search("\"moves values\"").await, ["ownership moves values"]);
    assert!(search("\"values moves\"").await.is_empty());
    assert!(search("own").await.is_empty(), "words are matched whole");

    for (name, arguments, reason) in [
        (tool::SEARCH_HIGHLIGHTS, json!({"query": "  "}), "blank"),
        (
            tool::LIST_HIGHLIGHTS,
            json!({"updated_since": "yesterday"}),
            "RFC 3339",
        ),
        (
            tool::LIST_HIGHLIGHTS,
            json!({"document": "nonsense"}),
            "document id",
        ),
    ] {
        let error = mcp.mcp_call(name, arguments).await.unwrap_err();
        assert!(error.contains(reason), "{name}: {error}");
    }

    let trashed = web
        .delete(&format!("/api/v1/library/{}", beta.library_id))
        .await;
    assert_eq!(trashed.status(), StatusCode::NO_CONTENT);
    assert_eq!(list(json!({})).await.len(), 2);
    assert_eq!(search("ownership").await, ["ownership moves values"]);

    let stranger = fixture.app.create_web_session().await;
    let their_key = issue_key(&fixture.app, &stranger, &["library:read"]).await;
    let theirs = fixture.app.authed_client(&their_key);
    assert!(
        texts(&theirs, tool::LIST_HIGHLIGHTS, json!({}))
            .await
            .is_empty()
    );
    assert!(
        texts(
            &theirs,
            tool::SEARCH_HIGHLIGHTS,
            json!({"query": "ownership"})
        )
        .await
        .is_empty()
    );
}

const SEARCH_QUOTA: &str = "search_requests_per_minute";

/// Searches counted against the account, summed over every minute window so the count
/// does not depend on when the minute turns.
async fn searches_counted(fixture: &McpFixture) -> i64 {
    sqlx::query_scalar(
        "SELECT COALESCE(SUM(current_value), 0)::bigint FROM usage_counters \
         WHERE user_id = $1 AND quota_name = $2",
    )
    .bind(fixture.web.user.id.into_uuid())
    .bind(SEARCH_QUOTA)
    .fetch_one(fixture.app.pool())
    .await
    .unwrap()
}

/// Spends the account's search budget for this minute and the next few.
async fn exhaust_search_budget(fixture: &McpFixture) {
    sqlx::query(
        "INSERT INTO usage_counters \
            (user_id, quota_name, period_start, period_end, current_value, limit_value) \
         SELECT $1, $2, date_trunc('minute', $3::timestamptz) + make_interval(mins => m), \
                date_trunc('minute', $3::timestamptz) + make_interval(mins => m + 1), \
                1000000, 60 \
         FROM generate_series(-1, 3) AS m \
         ON CONFLICT (user_id, quota_name, period_start) \
         DO UPDATE SET current_value = EXCLUDED.current_value",
    )
    .bind(fixture.web.user.id.into_uuid())
    .bind(SEARCH_QUOTA)
    .bind(Utc::now())
    .execute(fixture.app.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn searching_highlights_spends_the_search_budget_and_listing_them_does_not() {
    let fixture = McpFixture::new().await;
    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);
    let query = json!({"query": "ownership"});

    mcp.mcp_call(tool::SEARCH_HIGHLIGHTS, query.clone())
        .await
        .unwrap();
    mcp.mcp_call(tool::SEARCH_DOCUMENTS, query.clone())
        .await
        .unwrap();
    mcp.mcp_call(tool::LIST_HIGHLIGHTS, json!({}))
        .await
        .unwrap();
    assert_eq!(searches_counted(&fixture).await, 2);

    exhaust_search_budget(&fixture).await;
    for name in [tool::SEARCH_HIGHLIGHTS, tool::SEARCH_DOCUMENTS] {
        let refused = mcp.mcp_call(name, query.clone()).await.unwrap_err();
        assert!(
            refused.starts_with("search rate limit reached; retry in "),
            "{name}: {refused}"
        );
    }
    mcp.mcp_call(tool::LIST_HIGHLIGHTS, json!({}))
        .await
        .unwrap();
}
