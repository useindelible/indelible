use ind_application::repos::email_sender::EmailSenderRepository;
use ind_application::repos::search::SearchRepository;
use ind_domain::{
    CanonicalAddress, SearchDocument, SearchDocumentId, SearchDocumentKind, SearchDocumentSource,
};
use ind_persistence::repos::{PgEmailSenderRepository, PgSearchRepository};
use ind_test_support::{DocumentFactory, LibraryEntryFactory, TestDb, UserFactory};

use super::common::query;

#[tokio::test]
async fn cursor_pagination_does_not_repeat_boundary_when_scores_decay() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let repo = PgSearchRepository::new(pool.clone());
    let user = UserFactory::default().insert(&pool).await;
    let document = DocumentFactory::new(user.id)
        .with_title("Boundary search result")
        .insert(&pool)
        .await;
    LibraryEntryFactory::new(user.id, document.id)
        .insert(&pool)
        .await;
    repo.replace_search_documents_for_document(
        document.id,
        &[SearchDocument {
            id: SearchDocumentId::new(),
            user_id: user.id,
            source: SearchDocumentSource::Document {
                document_id: document.id,
            },
            document_kind: SearchDocumentKind::Item,
            section_key: String::new(),
            section_title: None,
            title: "Boundary search result".into(),
            body_text: "boundarytoken searchable body".into(),
            highlight_text: String::new(),
            metadata_text: String::new(),
            search_config: "simple".into(),
            saved_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }],
    )
    .await
    .unwrap();

    let first_query = query(user.id, "boundarytoken");
    let score_reference_at = first_query.score_reference_at;
    let first = repo.search_fts(&first_query).await.unwrap();
    assert_eq!(first.len(), 1);

    tokio::time::sleep(std::time::Duration::from_secs(1)).await;

    let mut second_query = query(user.id, "boundarytoken");
    second_query.score_reference_at = score_reference_at;
    second_query.cursor_score = Some(first[0].score);
    second_query.cursor_saved_at = Some(first[0].saved_at);
    second_query.cursor_result_id = Some(document.id.into_uuid());
    second_query.cursor_section_key = Some(String::new());
    assert!(repo.search_fts(&second_query).await.unwrap().is_empty());

    let sender = PgEmailSenderRepository::new(pool.clone())
        .upsert_for_user(
            user.id,
            &CanonicalAddress::new("newsletter@acme.com"),
            None,
            Some("Acme Newsletter"),
        )
        .await
        .unwrap();
    sqlx::query("UPDATE documents SET sender_id = $1 WHERE id = $2")
        .bind(sender.id.into_uuid())
        .bind(document.id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let mut sender_query = query(user.id, "boundarytoken");
    sender_query.sender_values = vec!["  NEWSLETTER@ACME.COM ".into()];
    let matches = repo.search_fts(&sender_query).await.unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].document_id, Some(document.id));
}
