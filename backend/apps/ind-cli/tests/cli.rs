#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::process::Output;

use ind_test_support::{DocumentFactory, LibraryEntryFactory, TestApp, TestAuthSession, spawn_app};
use serde_json::{Value, json};

/// A fresh API key for the session's account.
async fn key(app: &TestApp, session: &TestAuthSession, permissions: &[&str]) -> String {
    let created = app
        .authed_client(session)
        .post_json(
            "/api/v1/tokens",
            &json!({"name": "ind", "permissions": permissions}),
        )
        .await;
    assert_eq!(created.status(), reqwest::StatusCode::CREATED);
    let created: Value = created.json().await.unwrap();
    created["raw_token"].as_str().unwrap().to_owned()
}

async fn ind(app: &TestApp, key: &str, args: &[&str]) -> Output {
    tokio::process::Command::new(env!("CARGO_BIN_EXE_ind"))
        .args(args)
        .env("IND_URL", &app.address)
        .env("IND_API_KEY", key)
        .output()
        .await
        .expect("ind runs")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn json_output(output: &Output) -> Value {
    assert!(output.status.success(), "{}", text(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("JSON on standard output")
}

#[tokio::test]
async fn the_cli_does_what_its_key_allows_and_says_so_when_it_may_not() {
    let app = spawn_app().await;
    let session = app.create_web_session().await;
    let document = DocumentFactory::new(session.user.id)
        .with_title("Ownership in Rust")
        .insert(app.pool())
        .await;
    LibraryEntryFactory::new(session.user.id, document.id)
        .insert(app.pool())
        .await;
    let document_id = document.id.to_string();
    let reader = key(&app, &session, &["library:read"]).await;
    let writer = key(&app, &session, &["library:read", "library:write"]).await;

    let status = json_output(&ind(&app, &reader, &["status", "--json"]).await);
    assert_eq!(status["url"], app.address);
    assert_eq!(status["can_read"], true);
    assert_eq!(status["can_write"], false);

    let listed = json_output(&ind(&app, &reader, &["list", "--json"]).await);
    assert_eq!(listed["documents"][0]["id"], document_id);
    let plain = ind(&app, &reader, &["list"]).await;
    assert!(plain.status.success());
    assert!(
        text(&plain.stdout).starts_with(&format!("{document_id}  Ownership in Rust  (")),
        "{}",
        text(&plain.stdout)
    );

    let refused = ind(&app, &reader, &["move", &document_id, "--to", "archive"]).await;
    assert!(!refused.status.success());
    assert!(
        text(&refused.stderr).contains("library:write"),
        "{}",
        text(&refused.stderr)
    );

    let moved = json_output(
        &ind(
            &app,
            &writer,
            &["move", &document_id, "--to", "archive", "--json"],
        )
        .await,
    );
    assert_eq!(moved["succeeded"], 1);
    let archived = json_output(&ind(&app, &writer, &["list", "--in", "archive", "--json"]).await);
    assert_eq!(archived["documents"][0]["id"], document_id);

    let partly = ind(
        &app,
        &writer,
        &[
            "move",
            &document_id,
            "doc_00000000-0000-7000-8000-000000000000",
            "--to",
            "later",
        ],
    )
    .await;
    assert!(!partly.status.success(), "a failed item fails the command");
    assert!(
        text(&partly.stdout).contains("not_found"),
        "{}",
        text(&partly.stdout)
    );

    let tagged = json_output(
        &ind(
            &app,
            &writer,
            &["tag", "add", &document_id, "Rust", "--json"],
        )
        .await,
    );
    assert_eq!(tagged["tags"], json!(["rust"]));

    let rejected = ind(&app, "ind_not_a_key", &["status"]).await;
    assert!(!rejected.status.success());
    assert!(
        text(&rejected.stderr).contains("could not connect"),
        "{}",
        text(&rejected.stderr)
    );
}
