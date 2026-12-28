use std::ops::RangeInclusive;

use ind_application::repos::content_vector::{ContentVectorRepository, SingleDocumentFtsQuery};
use ind_application::repos::search::SearchRepository;
use ind_domain::{ContentVector, ContentVectorId, SearchDocument, SearchSectionKind};
use ind_persistence::repos::{PgContentVectorRepository, PgSearchRepository};
use ind_test_support::{SavedDocumentFactory, TestDb, UserFactory};

use super::common::{query, search_document};

/// Hyphenated pairs of letters that never repeat, the text with the largest vector.
fn pairs(letters: RangeInclusive<char>) -> String {
    let letters: Vec<char> = letters.collect();
    letters
        .chunks_exact(2)
        .map(|pair| format!("{}-{} ", pair[0], pair[1]))
        .collect()
}

#[tokio::test]
async fn the_costliest_text_is_written_and_found_by_its_opening_words() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let search = PgSearchRepository::new(pool.clone());
    let passages = PgContentVectorRepository::new(pool.clone());
    let body = format!("lighthouse {}", pairs('\u{20000}'..='\u{2ebe0}'));
    let highlights = pairs('\u{4e00}'..='\u{9fef}');

    for config in ["english", "simple"] {
        let saved = SavedDocumentFactory::new(user.id).insert(&pool).await;
        let document = SearchDocument {
            highlight_text: highlights.clone(),
            metadata_text: pairs('\u{ac00}'..='\u{d7a3}'),
            ..search_document(user.id, saved.document_id, "Logbook", &body, config)
        };
        search
            .replace_search_documents_for_document(saved.document_id, &[document])
            .await
            .unwrap();
        let hits = search
            .search_fts(&query(user.id, "lighthouse"))
            .await
            .unwrap();
        assert_eq!(hits[0].document_id, Some(saved.document_id));

        let mut embedding = vec![0.0; 768];
        embedding[0] = 1.0;
        let passage = ContentVector {
            id: ContentVectorId::new(),
            document_id: saved.document_id,
            user_id: user.id,
            embedding_model: "test-model".into(),
            embedding_dim: 768,
            section_kind: SearchSectionKind::Item,
            section_key: String::new(),
            chunk_index: 0,
            content: format!("{body}{highlights}"),
            token_count: 1,
            search_config: config.into(),
            embedding,
            created_at: chrono::Utc::now(),
        };
        passages
            .replace_for_document(saved.document_id, &[passage])
            .await
            .unwrap();
        let found = passages
            .fts_single_document(&SingleDocumentFtsQuery {
                user_id: user.id,
                document_id: saved.document_id,
                text_query: "lighthouse".into(),
                limit: 10,
            })
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
    }
}

#[tokio::test]
async fn an_ordinary_book_is_searchable_to_its_last_word() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let search = PgSearchRepository::new(pool.clone());
    let saved = SavedDocumentFactory::new(user.id).insert(&pool).await;
    let words: String = (0..150_000_u64)
        .map(|n| format!("word{} ", n * n % 20_011))
        .collect();
    let body = format!("{words}zanzibar");
    assert!(body.len() > 1_250_000);

    search
        .replace_search_documents_for_document(
            saved.document_id,
            &[search_document(
                user.id,
                saved.document_id,
                "Logbook",
                &body,
                "english",
            )],
        )
        .await
        .unwrap();

    let hits = search
        .search_fts(&query(user.id, "zanzibar"))
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
}

#[tokio::test]
async fn text_that_outgrows_the_limit_in_another_language_does_not_block_the_change() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let search = PgSearchRepository::new(pool.clone());
    let saved = SavedDocumentFactory::new(user.id).insert(&pool).await;
    // English stems each trio to one word; other languages keep all three.
    let letter = |n: u32| char::from(b'a' + (n % 26) as u8);
    let trios: String = (0..45_000_u32)
        .map(|n| {
            let stem: String = [n, n / 26, n / 676, n / 17_576]
                .map(letter)
                .iter()
                .collect();
            format!("ba{stem}ks ba{stem}ked ba{stem}king ")
        })
        .collect();
    search
        .replace_search_documents_for_document(
            saved.document_id,
            &[search_document(
                user.id,
                saved.document_id,
                "Logbook",
                &format!("lighthouse {trios}"),
                "english",
            )],
        )
        .await
        .unwrap();

    sqlx::query("UPDATE documents SET language = 'fr' WHERE id = $1")
        .bind(saved.document_id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();

    let hits = search
        .search_fts(&query(user.id, "lighthouse"))
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
}
