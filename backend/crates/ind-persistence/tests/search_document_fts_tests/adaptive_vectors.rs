use ind_application::repos::content_vector::{ContentVectorRepository, SingleDocumentFtsQuery};
use ind_application::repos::document::DocumentRepository;
use ind_application::repos::search::SearchRepository;
use ind_persistence::repos::{PgContentVectorRepository, PgDocumentRepository, PgSearchRepository};
use ind_test_support::{DocumentFactory, LibraryEntryFactory, TestDb, UserFactory};

use super::common::{query, search_document};

#[tokio::test]
async fn adaptive_vectors_support_english_morphology_simple_tokens_mila_and_gin() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let search_repo = PgSearchRepository::new(pool.clone());
    let document_repo = PgDocumentRepository::new(pool.clone());
    let mila_repo = PgContentVectorRepository::new(pool.clone());
    let user = UserFactory::default().insert(&pool).await;

    let english = DocumentFactory::new(user.id)
        .with_title("Running research systems")
        .insert(&pool)
        .await;
    LibraryEntryFactory::new(user.id, english.id)
        .insert(&pool)
        .await;
    search_repo
        .replace_search_documents_for_document(
            english.id,
            &[search_document(
                user.id,
                english.id,
                "Running research systems",
                "The researchers are running controlled experiments across several systems.",
                "english",
            )],
        )
        .await
        .unwrap();

    let english_hits = search_repo
        .search_fts(&query(user.id, "run"))
        .await
        .unwrap();
    assert_eq!(english_hits.len(), 1);
    assert_eq!(english_hits[0].document_id, Some(english.id));
    assert!(
        english_hits[0]
            .snippet
            .to_lowercase()
            .contains("<mark>running</mark>")
    );

    let mila_hits = mila_repo
        .fts_single_document(&SingleDocumentFtsQuery {
            user_id: user.id,
            document_id: english.id,
            text_query: "run".into(),
            limit: 10,
        })
        .await
        .unwrap();
    assert_eq!(mila_hits.len(), 1);
    assert_eq!(mila_hits[0].document_id, Some(english.id));

    let non_english = DocumentFactory::new(user.id)
        .with_title("Crónica española")
        .insert(&pool)
        .await;
    LibraryEntryFactory::new(user.id, non_english.id)
        .insert(&pool)
        .await;
    search_repo
        .replace_search_documents_for_document(
            non_english.id,
            &[search_document(
                user.id,
                non_english.id,
                "Crónica española",
                "Los atletas siguen corriendo durante toda la mañana.",
                "simple",
            )],
        )
        .await
        .unwrap();
    let simple_hits = search_repo
        .search_fts(&query(user.id, "corriendo"))
        .await
        .unwrap();
    assert_eq!(simple_hits.len(), 1);
    assert_eq!(simple_hits[0].document_id, Some(non_english.id));

    assert!(
        document_repo
            .set_language_if_missing(user.id, english.id, "ENG_us")
            .await
            .unwrap()
    );
    assert!(
        !document_repo
            .set_language_if_missing(user.id, english.id, "fr")
            .await
            .unwrap()
    );
    let language: Option<String> =
        sqlx::query_scalar("SELECT language FROM documents WHERE id = $1")
            .bind(english.id.into_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(language.as_deref(), Some("en-us"));

    sqlx::query("UPDATE documents SET language = 'de-DE' WHERE id = $1")
        .bind(english.id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let synced_config: String = sqlx::query_scalar(
        "SELECT search_config::text FROM search_documents WHERE document_id = $1",
    )
    .bind(english.id.into_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(synced_config, "simple");

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    let document_plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM search_documents \
         WHERE user_id = $1 AND document_tsv @@ ( \
             websearch_to_tsquery('english'::regconfig, $2) \
             || websearch_to_tsquery('simple'::regconfig, $2) \
         )",
    )
    .bind(user.id.into_uuid())
    .bind("run")
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert!(
        document_plan
            .join("\n")
            .contains("idx_search_documents_user_tsv"),
        "{}",
        document_plan.join("\n")
    );

    let feed_plan: Vec<String> = sqlx::query_scalar(
        "EXPLAIN SELECT id FROM feed_source_entries \
         WHERE search_tsv @@ ( \
             websearch_to_tsquery('english'::regconfig, $1) \
             || websearch_to_tsquery('simple'::regconfig, $1) \
         )",
    )
    .bind("run")
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert!(
        feed_plan
            .join("\n")
            .contains("idx_feed_source_entries_search_tsv"),
        "{}",
        feed_plan.join("\n")
    );
}
