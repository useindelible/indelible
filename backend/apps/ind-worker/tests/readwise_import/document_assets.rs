use ind_application::repos::prepared_content::PreparedContentProvider;
use ind_ingest::AssetBackedPreparedContentProvider;

async fn seed_readable(s: &ReadwiseScenario, document_id: DocumentId, html: &str) {
    seed_asset(
        s,
        document_id,
        "readable_html",
        "readable.html",
        "text/html",
        html.as_bytes(),
    )
    .await;
}

async fn seed_asset(
    s: &ReadwiseScenario,
    document_id: DocumentId,
    asset_kind: &str,
    filename: &str,
    content_type: &str,
    bytes: &[u8],
) -> String {
    let key = format!("documents/{}/{document_id}/{filename}", s.user_id);
    s.ctx
        .object_storage
        .as_ref()
        .unwrap()
        .upload(&key, content_type, bytes::Bytes::copy_from_slice(bytes))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO archive_assets \
         (id, document_id, asset_kind, s3_key, s3_bucket, content_type, size_bytes, created_at, status) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, now(), 'completed')",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(document_id.into_uuid())
    .bind(asset_kind)
    .bind(&key)
    .bind(s.db.bucket())
    .bind(content_type)
    .bind(bytes.len() as i64)
    .execute(s.db.pool())
    .await
    .unwrap();
    key
}

fn prepared_content_provider(s: &ReadwiseScenario) -> AssetBackedPreparedContentProvider {
    AssetBackedPreparedContentProvider::new(
        s.ctx.document_repo.clone(),
        s.ctx.document_asset_repo.clone(),
        s.ctx.mila_config_repo.clone(),
        s.ctx.object_storage.clone(),
    )
}

fn graphics_only_pdf() -> Vec<u8> {
    let content = "q 0 0 100 100 re f Q";
    let mut pdf = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /Contents 4 0 R >>".to_string(),
        format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ),
    ]
    .into_iter()
    .enumerate()
    {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", index + 1).as_bytes());
    }
    let xref = pdf.len();
    pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n").as_bytes(),
    );
    pdf
}

async fn seed_epub_text(s: &ReadwiseScenario, document_id: DocumentId, text: &str) {
    let toc = br#"{"metadata":{"title":"Test EPUB","author":null,"publisher":null,"language":null,"isbn":null,"total_chapters":0,"total_words":0,"estimated_pages":0},"toc":[]}"#;
    seed_asset(
        s,
        document_id,
        "epub",
        "epub_toc.json",
        "application/json",
        toc,
    )
    .await;
    seed_asset(
        s,
        document_id,
        "extracted_text",
        "extracted.txt",
        "text/plain",
        text.as_bytes(),
    )
    .await;
}

async fn seed_pdf(s: &ReadwiseScenario, document_id: DocumentId, text: Option<&str>) {
    let pdf = graphics_only_pdf();
    let pdf_key = seed_asset(s, document_id, "pdf", "reader.pdf", "application/pdf", &pdf).await;
    sqlx::query(
        "INSERT INTO archive_assets \
         (id, document_id, asset_kind, s3_key, s3_bucket, content_type, size_bytes, created_at, status) \
         VALUES ($1, $2, 'original_upload', $3, $4, 'application/pdf', $5, now(), 'completed')",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(document_id.into_uuid())
    .bind(pdf_key)
    .bind(s.db.bucket())
    .bind(pdf.len() as i64)
    .execute(s.db.pool())
    .await
    .unwrap();
    if let Some(text) = text {
        seed_asset(
            s,
            document_id,
            "extracted_text",
            "extracted.txt",
            "text/plain",
            text.as_bytes(),
        )
        .await;
    }
}

#[tokio::test]
async fn stored_text_is_read_for_supported_assets_and_not_for_unreadable_ones() {
    let s = ReadwiseScenario::new().await;
    let article = SavedDocumentFactory::new(s.user_id)
        .with_title("Article")
        .insert(s.db.pool())
        .await;
    seed_readable(
        &s,
        article.document_id,
        "<article>Canonical article text</article>",
    )
    .await;
    let epub = SavedDocumentFactory::new(s.user_id)
        .with_title("EPUB")
        .with_document_type(DocumentType::Book)
        .insert(s.db.pool())
        .await;
    seed_epub_text(&s, epub.document_id, "Canonical EPUB text").await;
    let pdf = SavedDocumentFactory::new(s.user_id)
        .with_title("PDF")
        .with_document_type(DocumentType::Pdf)
        .insert(s.db.pool())
        .await;
    seed_pdf(&s, pdf.document_id, Some("Canonical PDF text")).await;
    let empty = SavedDocumentFactory::new(s.user_id)
        .with_title("Empty")
        .insert(s.db.pool())
        .await;
    seed_readable(
        &s,
        empty.document_id,
        "<article><img src=\"cover.png\"></article>",
    )
    .await;
    let failed = SavedDocumentFactory::new(s.user_id)
        .with_title("Failed")
        .insert(s.db.pool())
        .await;
    seed_asset(
        &s,
        failed.document_id,
        "readable_html",
        "readable.html",
        "text/html",
        b"<article>must not escape failed state</article>",
    )
    .await;
    sqlx::query(
        "UPDATE archive_assets SET status = 'failed' \
         WHERE document_id = $1 AND asset_kind = 'readable_html'",
    )
    .bind(failed.document_id.into_uuid())
    .execute(s.db.pool())
    .await
    .unwrap();
    let graphics_only = SavedDocumentFactory::new(s.user_id)
        .with_title("Graphics-only PDF")
        .with_document_type(DocumentType::Pdf)
        .insert(s.db.pool())
        .await;
    seed_pdf(&s, graphics_only.document_id, None).await;

    let provider = prepared_content_provider(&s);
    for (document_id, expected) in [
        (article.document_id, Some("Canonical article text")),
        (epub.document_id, Some("Canonical EPUB text")),
        (pdf.document_id, Some("Canonical PDF text")),
        (empty.document_id, None),
        (failed.document_id, None),
        (graphics_only.document_id, None),
    ] {
        assert_eq!(
            provider
                .load_stored_text_for_document(document_id)
                .await
                .unwrap()
                .as_deref(),
            expected,
            "unexpected stored text for {document_id}"
        );
    }
}
