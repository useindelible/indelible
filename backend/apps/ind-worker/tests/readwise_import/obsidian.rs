#[tokio::test]
async fn obsidian_export_emits_pdf_and_epub_companions_without_counting_unreadable_pdf_as_exported()
{
    let s = ReadwiseScenario::new().await;
    let article = SavedDocumentFactory::new(s.user_id)
        .with_title("Ready article")
        .insert(s.db.pool())
        .await;
    seed_readable(
        &s,
        article.document_id,
        "<article>Obsidian article companion</article>",
    )
    .await;
    let epub = SavedDocumentFactory::new(s.user_id)
        .with_title("Ready EPUB")
        .with_document_type(DocumentType::Book)
        .insert(s.db.pool())
        .await;
    seed_epub_text(&s, epub.document_id, "Obsidian EPUB companion").await;
    let pdf = SavedDocumentFactory::new(s.user_id)
        .with_title("Ready PDF")
        .with_document_type(DocumentType::Pdf)
        .insert(s.db.pool())
        .await;
    seed_pdf(&s, pdf.document_id, Some("Obsidian PDF companion")).await;
    let unreadable_pdf = SavedDocumentFactory::new(s.user_id)
        .with_title("Graphics-only PDF")
        .with_document_type(DocumentType::Pdf)
        .insert(s.db.pool())
        .await;
    seed_pdf(&s, unreadable_pdf.document_id, None).await;

    let connection_id = IntegrationConnectionId::new();
    sqlx::query(
        "INSERT INTO integration_connections \
         (id, user_id, provider, config, status, created_at, updated_at) \
         VALUES ($1, $2, 'obsidian', $3, 'active', now(), now())",
    )
    .bind(connection_id.into_uuid())
    .bind(s.user_id.into_uuid())
    .bind(serde_json::json!({
        "obsidian_export": { "export_all_reader_documents": true }
    }))
    .execute(s.db.pool())
    .await
    .unwrap();
    let run_id = uuid::Uuid::now_v7();
    let forced: Vec<uuid::Uuid> = Vec::new();
    sqlx::query(
        "INSERT INTO obsidian_export_runs \
         (id, connection_id, user_id, status, requested_by_user, auto, parent_folder_deleted, force_item_ids, created_at, updated_at) \
         VALUES ($1, $2, $3, 'pending', true, false, false, $4, now(), now())",
    )
    .bind(run_id)
    .bind(connection_id.into_uuid())
    .bind(s.user_id.into_uuid())
    .bind(&forced)
    .execute(s.db.pool())
    .await
    .unwrap();
    integrations::dispatch_envelope(
        &s.ctx,
        GenericJobEnvelope {
            outbox_id: JobOutboxId::new(),
            job_type: "integration.obsidian.sync_connection".into(),
            payload: serde_json::json!({
                "connection_id": connection_id.to_string(),
                "user_id": s.user_id.to_string(),
                "requested_by_user": true,
                "run_id": run_id,
            }),
            dedupe_key: None,
        },
    )
    .await
    .unwrap();

    let (status, total_documents, documents_exported): (String, i32, i32) = sqlx::query_as(
        "SELECT status, total_documents, documents_exported \
         FROM obsidian_export_runs WHERE id = $1",
    )
    .bind(run_id)
    .fetch_one(s.db.pool())
    .await
    .unwrap();
    assert_eq!(
        (status.as_str(), total_documents, documents_exported),
        ("artifact_ready", 4, 0),
        "all four candidates stay visible until the client reports delivery"
    );

    let bytes: Vec<u8> = sqlx::query_scalar(
        "SELECT bytes FROM obsidian_export_artifacts WHERE run_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(run_id)
    .fetch_one(s.db.pool())
    .await
    .unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("artifact.json").unwrap()).unwrap();
    let entries = manifest["entries"].as_array().unwrap();
    assert_eq!(
        entries.len(),
        3,
        "article, EPUB, and PDF should emit; graphics-only PDF should not"
    );

    let companion = |id: LibraryEntryId| {
        entries
            .iter()
            .find(|entry| entry["subject_id"] == id.to_string())
            .and_then(|entry| entry["full_document_text"].as_str())
    };
    assert!(
        companion(article.library_entry_id)
            .unwrap()
            .contains("Obsidian article companion")
    );
    assert!(
        companion(epub.library_entry_id)
            .unwrap()
            .contains("Obsidian EPUB companion")
    );
    assert!(
        companion(pdf.library_entry_id)
            .unwrap()
            .contains("Obsidian PDF companion")
    );
    assert!(companion(unreadable_pdf.library_entry_id).is_none());
}

#[tokio::test]
async fn obsidian_worker_smoke_preserves_summary_precedence_and_disambiguates_paths() {
    let s = ReadwiseScenario::new().await;
    let mut subjects = Vec::new();
    for (index, excerpt) in [
        (0, Some("fallback")),
        (1, Some("excerpt summary")),
        (2, None),
    ] {
        let mut factory = SavedDocumentFactory::new(s.user_id)
            .with_title("Same title")
            .with_url(format!("https://source-{index}.example/item"));
        if let Some(excerpt) = excerpt {
            factory = factory.with_excerpt(excerpt);
        }
        let saved = factory.insert(s.db.pool()).await;
        seed_readable(&s, saved.document_id, &format!("<p>body {index}</p>")).await;
        subjects.push(saved);
    }
    sqlx::query(
        "INSERT INTO ai_outputs (id, document_id, output_type, content, created_at) \
         VALUES ($1, $2, 'summary', $3, now())",
    )
    .bind(uuid::Uuid::now_v7())
    .bind(subjects[0].document_id.into_uuid())
    .bind(serde_json::Value::String("stored summary".into()))
    .execute(s.db.pool())
    .await
    .unwrap();
    let connection_id = IntegrationConnectionId::new();
    sqlx::query(
        "INSERT INTO integration_connections (id, user_id, provider, config, status, created_at, updated_at) \
         VALUES ($1, $2, 'obsidian', '{}', 'active', now(), now())",
    )
    .bind(connection_id.into_uuid())
    .bind(s.user_id.into_uuid())
    .execute(s.db.pool())
    .await
    .unwrap();
    let run_id = uuid::Uuid::now_v7();
    let forced = subjects
        .iter()
        .map(|item| item.library_entry_id.into_uuid())
        .collect::<Vec<_>>();
    sqlx::query(
        "INSERT INTO obsidian_export_runs \
         (id, connection_id, user_id, status, requested_by_user, auto, parent_folder_deleted, force_item_ids, created_at, updated_at) \
         VALUES ($1, $2, $3, 'pending', true, false, false, $4, now(), now())",
    )
    .bind(run_id)
    .bind(connection_id.into_uuid())
    .bind(s.user_id.into_uuid())
    .bind(&forced)
    .execute(s.db.pool())
    .await
    .unwrap();
    integrations::dispatch_envelope(
        &s.ctx,
        GenericJobEnvelope {
            outbox_id: JobOutboxId::new(),
            job_type: "integration.obsidian.sync_connection".into(),
            payload: serde_json::json!({
                "connection_id": connection_id.to_string(),
                "user_id": s.user_id.to_string(),
                "requested_by_user": true,
                "run_id": run_id,
            }),
            dedupe_key: None,
        },
    )
    .await
    .unwrap();
    let bytes: Vec<u8> = sqlx::query_scalar(
        "SELECT bytes FROM obsidian_export_artifacts WHERE run_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind(run_id)
    .fetch_one(s.db.pool())
    .await
    .unwrap();
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("artifact.json").unwrap()).unwrap();
    let entries = manifest["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 3);
    let paths = entries
        .iter()
        .map(|entry| entry["file_path"].as_str().unwrap())
        .collect::<HashSet<_>>();
    assert_eq!(paths.len(), 3);
    let content = |id: LibraryEntryId| {
        entries
            .iter()
            .find(|entry| entry["subject_id"] == id.to_string())
            .unwrap()["full_content"]
            .as_str()
            .unwrap()
    };
    assert!(content(subjects[0].library_entry_id).contains("stored summary"));
    assert!(!content(subjects[0].library_entry_id).contains("fallback"));
    assert!(content(subjects[1].library_entry_id).contains("excerpt summary"));
    assert!(!content(subjects[2].library_entry_id).contains("- Summary:"));
}
