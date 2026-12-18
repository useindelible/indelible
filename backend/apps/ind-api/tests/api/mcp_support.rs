use chrono::Utc;
use ind_application::repos::document_asset::DocumentAssetRepository;
use ind_application::repos::search::SearchRepository;
use ind_domain::{
    ArchiveAssetKind, ArchiveAssetStatus, DocumentType, NewDocumentAsset, SearchDocument,
    SearchDocumentId, SearchDocumentKind, SearchDocumentSource, UserId,
};
use ind_mcp_types::tool;
use ind_persistence::repos::{PgDocumentAssetRepository, PgSearchRepository};
use ind_test_support::{
    AuthedClient, DocumentFactory, LibraryEntryFactory, TestApp, TestAuthSession,
    TestPersonalAccessToken, spawn_app,
};
use reqwest::StatusCode;
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};

use super::common::assert_json_response;

pub struct SavedDocument {
    pub document_id: String,
    pub library_id: String,
}

/// One account with a web session to set things up and API keys to call MCP.
pub struct McpFixture {
    pub app: TestApp,
    pub web: TestAuthSession,
}

impl McpFixture {
    pub async fn new() -> Self {
        let app = spawn_app().await;
        let web = app.create_web_session().await;
        Self { app, web }
    }

    pub fn web_client(&self) -> AuthedClient<'_> {
        self.app.authed_client(&self.web)
    }

    pub async fn key(&self, permissions: &[&str]) -> TestPersonalAccessToken {
        issue_key(&self.app, &self.web, permissions).await
    }

    pub async fn saved_document(&self, title: &str, body: &str) -> SavedDocument {
        save_document(&self.app, self.web.user.id, title, body).await
    }

    /// A saved document whose readable HTML really is in object storage, for tools that
    /// read the text.
    pub async fn readable_document(&self, title: &str, html: &'static str) -> SavedDocument {
        let saved = self.saved_document(title, "body").await;
        self.app
            .storage()
            .await
            .upload(
                &format!("tests/mcp/{}", saved.document_id),
                "text/html",
                bytes::Bytes::from_static(html.as_bytes()),
            )
            .await
            .expect("upload readable html");
        saved
    }
}

/// Highlights `text` on a document through the web API and returns its id.
pub async fn highlight(client: &AuthedClient<'_>, document_id: &str, text: &str) -> String {
    highlight_at(client, document_id, text, (0, text.len())).await
}

/// Highlights `text` as a reader does, at its UTF-16 offsets in the reader's text.
pub async fn highlight_at(
    client: &AuthedClient<'_>,
    document_id: &str,
    text: &str,
    (start, end): (usize, usize),
) -> String {
    let created = assert_json_response(
        client
            .post_json(
                &format!("/api/v1/documents/{document_id}/highlights"),
                &json!({
                    "color": "yellow",
                    "text_content": text,
                    "locator": {"type": "html", "start_offset": start, "end_offset": end}
                }),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    created["id"].as_str().expect("highlight id").to_owned()
}

/// The reader's text of `html` between two UTF-16 offsets, as a browser slices it.
pub fn reader_slice(html: &str, start: &Value, end: &Value) -> String {
    let units: Vec<u16> = ind_html::reader_text(html).text.encode_utf16().collect();
    let (start, end) = (
        start.as_u64().unwrap() as usize,
        end.as_u64().unwrap() as usize,
    );
    String::from_utf16(&units[start..end]).unwrap()
}

pub async fn issue_key(
    app: &TestApp,
    session: &TestAuthSession,
    permissions: &[&str],
) -> TestPersonalAccessToken {
    let created = assert_json_response(
        app.authed_client(session)
            .post_json(
                "/api/v1/tokens",
                &json!({"name": "mcp", "permissions": permissions}),
            )
            .await,
        StatusCode::CREATED,
    )
    .await;
    TestPersonalAccessToken::new(created["raw_token"].as_str().expect("raw token"))
}

/// What the search index holds for one part of a document: the whole of it, or one
/// chapter of a book, given as its key and title.
pub struct Indexed<'a> {
    pub chapter: Option<(&'a str, &'a str)>,
    pub highlights: &'a str,
    pub body: &'a str,
}

/// A readable, searchable article in the user's library.
pub async fn save_document(
    app: &TestApp,
    user_id: UserId,
    title: &str,
    body: &str,
) -> SavedDocument {
    let whole = Indexed {
        chapter: None,
        highlights: "",
        body,
    };
    save_indexed(app, user_id, title, &[whole]).await
}

/// A readable article in the user's library whose search index holds `parts`.
pub async fn save_indexed(
    app: &TestApp,
    user_id: UserId,
    title: &str,
    parts: &[Indexed<'_>],
) -> SavedDocument {
    let document = DocumentFactory::new(user_id)
        .with_document_type(DocumentType::Article)
        .with_title(title)
        .insert(app.pool())
        .await;
    PgDocumentAssetRepository::new(app.pool().clone())
        .upsert_document_asset(NewDocumentAsset {
            document_id: document.id,
            asset_kind: ArchiveAssetKind::ReadableHtml,
            s3_key: format!("tests/mcp/{}", document.id),
            s3_bucket: "test-bucket".into(),
            content_type: "text/html".into(),
            size_bytes: 64,
            status: ArchiveAssetStatus::Completed,
            failed_reason: None,
        })
        .await
        .unwrap();
    let entry = LibraryEntryFactory::new(user_id, document.id)
        .insert(app.pool())
        .await;
    let now = Utc::now();
    for part in parts {
        let (document_kind, section_key, section_title) = match part.chapter {
            Some((key, title)) => (SearchDocumentKind::EpubChapter, key, Some(title.into())),
            None => (SearchDocumentKind::Item, "", None),
        };
        PgSearchRepository::new(app.pool().clone())
            .upsert_search_document(&SearchDocument {
                id: SearchDocumentId::new(),
                source: SearchDocumentSource::Document {
                    document_id: document.id,
                },
                user_id,
                document_kind,
                section_key: section_key.into(),
                section_title,
                title: title.into(),
                body_text: part.body.into(),
                highlight_text: part.highlights.into(),
                metadata_text: String::new(),
                search_config: "simple".into(),
                saved_at: now,
                updated_at: now,
            })
            .await
            .unwrap();
    }

    SavedDocument {
        document_id: document.id.to_string(),
        library_id: entry.id.to_string(),
    }
}

pub async fn upload(client: &AuthedClient<'_>, bytes: Vec<u8>, name: &str, mime: &str) -> String {
    let form = Form::new().part(
        "file",
        Part::bytes(bytes)
            .file_name(name.to_owned())
            .mime_str(mime)
            .unwrap(),
    );
    let uploaded = assert_json_response(
        client.post_multipart("/api/v1/library/uploads", form).await,
        StatusCode::OK,
    )
    .await;
    uploaded["document_id"].as_str().unwrap().to_owned()
}

/// Highlights each quote on the document, then lists what the document holds as the
/// reader receives it; every refusal must say `reason`.
pub async fn quote(
    (mcp, web): (&AuthedClient<'_>, &AuthedClient<'_>),
    document: &str,
    quotes: &[(&str, &str)],
) -> Vec<Value> {
    for (quote, reason) in quotes {
        let outcome = mcp
            .mcp_call(
                tool::CREATE_HIGHLIGHT,
                json!({"document": document, "quote": quote}),
            )
            .await;
        match outcome {
            Ok(created) if reason.is_empty() => assert_eq!(created["document_id"], *document),
            Ok(created) => panic!("{quote:?} was highlighted: {created}"),
            Err(error) => assert!(
                !reason.is_empty() && error.contains(reason),
                "{quote:?}: {error}"
            ),
        }
    }
    let listed = assert_json_response(
        web.get(&format!("/api/v1/documents/{document}/highlights"))
            .await,
        StatusCode::OK,
    )
    .await;
    listed["highlights"].as_array().unwrap().clone()
}

pub fn close(actual: &Value, expected: f64, what: &str) {
    let actual = actual.as_f64().unwrap();
    assert!(
        (actual - expected).abs() < 0.002,
        "{what}: {actual} is not {expected}"
    );
}

pub fn close_box(actual: &Value, expected: [f64; 4], what: &str) {
    for (field, value) in ["x", "y", "width", "height"].into_iter().zip(expected) {
        close(&actual[field], value, &format!("{what}, {field}"));
    }
}
