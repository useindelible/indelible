use ind_application::repos::content_vector::{ContentVectorRepository, SingleDocumentFtsQuery};
use ind_persistence::repos::PgContentVectorRepository;
use ind_test_support::{DocumentFactory, LibraryEntryFactory, TestDb, UserFactory};

use super::common::vector;

#[tokio::test]
async fn relaxed_queries_morphology_sync_and_both_language_branches_use_gin() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let document = DocumentFactory::new(user.id)
        .with_title("Morphology")
        .insert(&pool)
        .await;
    LibraryEntryFactory::new(user.id, document.id)
        .insert(&pool)
        .await;
    let repo = PgContentVectorRepository::new(pool.clone());
    repo.replace_for_document(
        document.id,
        &[vector(
            user.id,
            document.id,
            0,
            "The operators are running resilient systems.",
            "english",
        )],
    )
    .await
    .unwrap();

    let run_hits = repo
        .fts_single_document(&SingleDocumentFtsQuery {
            user_id: user.id,
            document_id: document.id,
            text_query: "run".into(),
            limit: 10,
        })
        .await
        .unwrap();
    assert_eq!(run_hits.len(), 1);

    let normalized: String = sqlx::query_scalar(
        "SELECT fts_relaxed_query('english'::regconfig, 'What is Tappertit running?')::text",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(normalized, "'tappertit' | 'run'");

    let single_character: String =
        sqlx::query_scalar("SELECT fts_relaxed_query('english'::regconfig, 'C')::text")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(single_character, "'c'");

    sqlx::query("UPDATE documents SET language = 'de' WHERE id = $1")
        .bind(document.id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let synced: String = sqlx::query_scalar(
        "SELECT search_config::text FROM content_vectors WHERE document_id = $1",
    )
    .bind(document.id.into_uuid())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(synced, "simple");

    let feed_trigger: String = sqlx::query_scalar(
        "SELECT pg_get_triggerdef(oid) FROM pg_trigger WHERE tgname = 'trg_feed_source_entries_tsv'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(feed_trigger.contains("UPDATE OF title, author, excerpt, content_html, language"));

    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL enable_seqscan = off")
        .execute(&mut *tx)
        .await
        .unwrap();
    for config in ["english", "simple"] {
        let plan: Vec<String> = sqlx::query_scalar(
            "EXPLAIN SELECT id FROM content_vectors \
             WHERE search_config = $1::regconfig \
               AND content_tsv @@ fts_relaxed_query($1::regconfig, $2)",
        )
        .bind(config)
        .bind("running")
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        assert!(
            plan.join("\n")
                .contains("idx_content_vectors_user_content_tsv"),
            "{config}: {}",
            plan.join("\n")
        );
    }
}
