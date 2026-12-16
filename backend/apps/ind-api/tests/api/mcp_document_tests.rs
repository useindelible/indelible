use bytes::Bytes;
use futures::TryStreamExt;
use ind_application::repos::document_asset::DocumentAssetRepository;
use ind_domain::{
    ArchiveAssetKind, ArchiveAssetStatus, DocumentId, DocumentType, NewDocumentAsset,
};
use ind_mcp_types::tool;
use ind_persistence::repos::PgDocumentAssetRepository;
use ind_test_support::{DocumentFactory, LibraryEntryFactory, build_epub};
use reqwest::StatusCode;
use reqwest::multipart::{Form, Part};
use serde_json::{Value, json};

use super::common::assert_json_response;
use super::mcp_support::{McpFixture, issue_key, save_document};

#[tokio::test]
async fn a_document_is_read_as_markdown_in_pages() {
    let fixture = McpFixture::new().await;
    let saved = fixture.saved_document("Ownership in Rust", "body").await;
    fixture
        .app
        .storage()
        .await
        .upload(
            &format!("tests/mcp/{}", saved.document_id),
            "text/html",
            Bytes::from_static(
                b"<html><body><h1>Ownership</h1><p>Each value has <em>one</em> owner.</p></body></html>",
            ),
        )
        .await
        .unwrap();
    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    mcp.mcp_call(
        tool::ADD_TAGS_TO_DOCUMENT,
        json!({"document": saved.document_id, "tags": ["rust"]}),
    )
    .await
    .unwrap();

    let whole = mcp
        .mcp_call(tool::GET_DOCUMENT, json!({"document": saved.library_id}))
        .await
        .unwrap();
    assert_eq!(whole["document"]["id"], saved.document_id);
    assert_eq!(whole["document"]["title"], "Ownership in Rust");
    assert_eq!(whole["tags"], json!(["rust"]));
    assert_eq!(whole["content"]["format"], "markdown");
    let text = whole["content"]["text"].as_str().unwrap();
    assert!(text.contains("Ownership"), "{text}");
    assert!(text.contains("Each value has *one* owner."), "{text}");
    assert!(!text.contains('<'), "{text}");
    assert_eq!(whole["content"]["next_offset"], Value::Null);

    let mut pieces = String::new();
    let mut offset = json!(0);
    while !offset.is_null() {
        let page = mcp
            .mcp_call(
                tool::GET_DOCUMENT,
                json!({"document": saved.document_id, "offset": offset, "max_chars": 10}),
            )
            .await
            .unwrap();
        let content = &page["content"];
        assert_eq!(content["total_chars"], whole["content"]["total_chars"]);
        pieces.push_str(content["text"].as_str().unwrap());
        offset = content["next_offset"].clone();
    }
    assert_eq!(pieces, text);

    let past_the_end = mcp
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": saved.document_id, "offset": 100_000}),
        )
        .await
        .unwrap_err();
    assert!(past_the_end.contains("past the end"), "{past_the_end}");
}

#[tokio::test]
async fn a_document_without_readable_content_or_owned_by_someone_else() {
    let fixture = McpFixture::new().await;
    let unprepared = DocumentFactory::new(fixture.web.user.id)
        .with_document_type(DocumentType::Article)
        .with_title("Still rendering")
        .insert(fixture.app.pool())
        .await;
    LibraryEntryFactory::new(fixture.web.user.id, unprepared.id)
        .insert(fixture.app.pool())
        .await;
    let key = fixture.key(&["library:read"]).await;
    let mcp = fixture.app.authed_client(&key);

    let pending = mcp
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": unprepared.id.to_string()}),
        )
        .await
        .unwrap();
    assert_eq!(pending["document"]["title"], "Still rendering");
    assert_eq!(pending["content"], Value::Null);

    let stranger = fixture.app.create_web_session().await;
    let theirs = save_document(&fixture.app, stranger.user.id, "Theirs", "body").await;
    let not_mine = mcp
        .mcp_call(tool::GET_DOCUMENT, json!({"document": theirs.document_id}))
        .await
        .unwrap_err();
    assert!(not_mine.contains("no saved document"), "{not_mine}");
    let their_key = issue_key(&fixture.app, &stranger, &["library:read"]).await;
    let unknown = fixture
        .app
        .authed_client(&their_key)
        .mcp_call(
            tool::GET_DOCUMENT,
            json!({"document": unprepared.id.to_string()}),
        )
        .await
        .unwrap_err();
    assert!(unknown.contains("no saved document"), "{unknown}");
}

/// Every asset row of the documents, each with the bytes its object holds.
async fn stored_assets(fixture: &McpFixture, documents: &[DocumentId]) -> Vec<String> {
    let assets = PgDocumentAssetRepository::new(fixture.app.pool().clone());
    let storage = fixture.app.storage().await;
    let mut stored = Vec::new();
    for document in documents {
        for asset in assets.find_by_document(*document).await.unwrap() {
            let bytes: Vec<Bytes> = match asset.s3_key.as_str() {
                "" => Vec::new(),
                key => storage
                    .get_object(key)
                    .await
                    .unwrap()
                    .body
                    .try_collect()
                    .await
                    .unwrap(),
            };
            stored.push(format!("{asset:?} {:?}", bytes.concat()));
        }
    }
    stored
}

#[tokio::test]
async fn reading_a_book_or_an_unextractable_pdf_writes_nothing() {
    let fixture = McpFixture::new().await;
    let storage = fixture.app.storage().await;
    let assets = PgDocumentAssetRepository::new(fixture.app.pool().clone());

    let epub = build_epub("Stored", &[("One", "Chapter text.")]);
    let form = Form::new().part(
        "file",
        Part::bytes(epub)
            .file_name("book.epub")
            .mime_str("application/epub+zip")
            .unwrap(),
    );
    let uploaded = assert_json_response(
        fixture
            .web_client()
            .post_multipart("/api/v1/library/uploads", form)
            .await,
        StatusCode::OK,
    )
    .await;
    let book: DocumentId = uploaded["document_id"].as_str().unwrap().parse().unwrap();
    // A partial extraction holding text the chapters do not contain, so a read that
    // re-extracts them shows, and a degraded extraction still counts as text.
    let extracted = assets
        .find_by_document_and_kind(book, ArchiveAssetKind::ExtractedText)
        .await
        .unwrap()
        .unwrap();
    let stored = storage
        .upload(
            &extracted.s3_key,
            "text/plain",
            Bytes::from_static(b"Stored book text."),
        )
        .await
        .unwrap();
    assets
        .upsert_document_asset(NewDocumentAsset {
            document_id: book,
            asset_kind: ArchiveAssetKind::ExtractedText,
            s3_key: stored.key,
            s3_bucket: stored.bucket,
            content_type: "text/plain".into(),
            size_bytes: stored.size_bytes,
            status: ArchiveAssetStatus::Degraded,
            failed_reason: Some("1 of 2 chapters loaded".into()),
        })
        .await
        .unwrap();

    let pdf = DocumentFactory::new(fixture.web.user.id)
        .with_document_type(DocumentType::Pdf)
        .insert(fixture.app.pool())
        .await;
    LibraryEntryFactory::new(fixture.web.user.id, pdf.id)
        .insert(fixture.app.pool())
        .await;
    let original_key = format!("tests/mcp/{}/original.pdf", pdf.id);
    storage
        .upload(
            &original_key,
            "application/pdf",
            Bytes::from_static(b"%PDF-1.4 torn"),
        )
        .await
        .unwrap();
    for (asset_kind, s3_key, content_type, status) in [
        (
            ArchiveAssetKind::OriginalUpload,
            original_key,
            "application/pdf",
            ArchiveAssetStatus::Completed,
        ),
        (
            ArchiveAssetKind::ExtractedText,
            String::new(),
            "text/plain",
            ArchiveAssetStatus::Failed,
        ),
    ] {
        assets
            .upsert_document_asset(NewDocumentAsset {
                document_id: pdf.id,
                asset_kind,
                s3_key,
                s3_bucket: "test-bucket".into(),
                content_type: content_type.into(),
                size_bytes: 0,
                status,
                failed_reason: None,
            })
            .await
            .unwrap();
    }

    let key = fixture.key(&["library:read", "library:write"]).await;
    let mcp = fixture.app.authed_client(&key);
    let before = stored_assets(&fixture, &[book, pdf.id]).await;
    for _ in 0..2 {
        let read = mcp
            .mcp_call(tool::GET_DOCUMENT, json!({"document": book.to_string()}))
            .await
            .unwrap();
        assert_eq!(read["content"]["text"], "Stored book text.");
        let unreadable = mcp
            .mcp_call(tool::GET_DOCUMENT, json!({"document": pdf.id.to_string()}))
            .await
            .unwrap();
        assert_eq!(unreadable["content"], Value::Null);
    }
    let quoted = mcp
        .mcp_call(
            tool::CREATE_HIGHLIGHT,
            json!({"document": pdf.id.to_string(), "quote": "anything"}),
        )
        .await
        .unwrap_err();
    assert!(quoted.contains("no text could be extracted"), "{quoted}");
    assert_eq!(stored_assets(&fixture, &[book, pdf.id]).await, before);
}
