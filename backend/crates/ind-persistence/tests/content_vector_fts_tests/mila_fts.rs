use chrono::Utc;
use ind_application::repos::collection::CollectionRepository;
use ind_application::repos::content_vector::{
    CollectionDocumentFtsQuery, ContentVectorRepository, CrossDocumentFtsQuery,
    SingleDocumentFtsQuery,
};
use ind_application::repos::search::SearchRepository;
use ind_domain::{
    DocumentId, SearchDocument, SearchDocumentId, SearchDocumentKind, SearchDocumentSource, UserId,
};
use ind_persistence::repos::{
    PgCollectionRepository, PgContentVectorRepository, PgSearchRepository,
};
use ind_test_support::{
    CollectionFactory, DocumentFactory, LibraryEntryFactory, TestDb, UserFactory,
};

use super::common::vector;

fn search_document(
    user_id: UserId,
    document_id: DocumentId,
    title: &str,
    body: &str,
    search_config: &str,
) -> SearchDocument {
    SearchDocument {
        id: SearchDocumentId::new(),
        source: SearchDocumentSource::Document { document_id },
        user_id,
        document_kind: SearchDocumentKind::Item,
        section_key: String::new(),
        section_title: None,
        title: title.into(),
        body_text: body.into(),
        highlight_text: String::new(),
        metadata_text: String::new(),
        search_config: search_config.into(),
        saved_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[tokio::test]
async fn mila_fts_targets_exact_chunks_and_falls_back_per_unembedded_document() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let vectors = PgContentVectorRepository::new(pool.clone());
    let search = PgSearchRepository::new(pool.clone());
    let collections = PgCollectionRepository::new(pool.clone());

    let english = DocumentFactory::new(user.id)
        .with_title("English field notes")
        .insert(&pool)
        .await;
    let english_entry = LibraryEntryFactory::new(user.id, english.id)
        .insert(&pool)
        .await;
    let target = vector(
        user.id,
        english.id,
        1,
        "Tappertit documents the running systems in the eastern archive.",
        "english",
    );
    vectors
        .replace_for_document(
            english.id,
            &[
                vector(
                    user.id,
                    english.id,
                    0,
                    "Tappertit appears alone in an unrelated introductory fragment.",
                    "english",
                ),
                target.clone(),
            ],
        )
        .await
        .unwrap();
    search
        .replace_search_documents_for_document(
            english.id,
            &[search_document(
                user.id,
                english.id,
                "English field notes",
                "Tappertit documents the running systems in the eastern archive.",
                "english",
            )],
        )
        .await
        .unwrap();

    let german = DocumentFactory::new(user.id)
        .with_title("Deutsche Feldnotizen")
        .insert(&pool)
        .await;
    LibraryEntryFactory::new(user.id, german.id)
        .insert(&pool)
        .await;
    sqlx::query("UPDATE documents SET language = 'de' WHERE id = $1")
        .bind(german.id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let miggs = vector(
        user.id,
        german.id,
        0,
        "Miggs will morgen das seltene Manuskript lesen.",
        "simple",
    );
    vectors
        .replace_for_document(german.id, std::slice::from_ref(&miggs))
        .await
        .unwrap();

    let fallback = DocumentFactory::new(user.id)
        .with_title("Unembedded field report")
        .insert(&pool)
        .await;
    LibraryEntryFactory::new(user.id, fallback.id)
        .insert(&pool)
        .await;
    search
        .replace_search_documents_for_document(
            fallback.id,
            &[search_document(
                user.id,
                fallback.id,
                "Unembedded field report",
                "Fallback evidence remains available before embeddings exist.",
                "english",
            )],
        )
        .await
        .unwrap();

    let single = vectors
        .fts_single_document(&SingleDocumentFtsQuery {
            user_id: user.id,
            document_id: english.id,
            text_query: "What is Tappertit running?".into(),
            limit: 10,
        })
        .await
        .unwrap();
    assert_eq!(single[0].source_chunk_id, Some(target.id));
    assert_eq!(single[0].snippet, target.content);
    assert!(single.iter().all(|hit| hit.source_chunk_id.is_some()));

    let simple = vectors
        .fts_single_document(&SingleDocumentFtsQuery {
            user_id: user.id,
            document_id: german.id,
            text_query: "Miggs will".into(),
            limit: 10,
        })
        .await
        .unwrap();
    assert_eq!(simple.len(), 1);
    assert_eq!(simple[0].source_chunk_id, Some(miggs.id));

    let fallback_hits = vectors
        .fts_single_document(&SingleDocumentFtsQuery {
            user_id: user.id,
            document_id: fallback.id,
            text_query: "fallback evidence".into(),
            limit: 10,
        })
        .await
        .unwrap();
    assert_eq!(fallback_hits.len(), 1);
    assert_eq!(fallback_hits[0].source_chunk_id, None);
    assert!(
        fallback_hits[0]
            .snippet
            .contains("Fallback evidence remains")
    );

    let cross = vectors
        .fts_cross_document(&CrossDocumentFtsQuery {
            user_id: user.id,
            text_query: "Tappertit running".into(),
            limit: 10,
        })
        .await
        .unwrap();
    assert!(
        cross
            .iter()
            .any(|hit| hit.source_chunk_id == Some(target.id))
    );
    assert!(
        cross
            .iter()
            .filter(|hit| hit.document_id == Some(english.id))
            .all(|hit| hit.source_chunk_id.is_some())
    );

    let collection = CollectionFactory::new(user.id).insert(&pool).await;
    collections
        .add_library_entry_to_collection(user.id, collection.id, english_entry.id)
        .await
        .unwrap();
    let collection_hits = vectors
        .fts_collection_document(&CollectionDocumentFtsQuery {
            user_id: user.id,
            collection_id: collection.id,
            text_query: "Tappertit running".into(),
            limit: 10,
            include_descendants: false,
        })
        .await
        .unwrap();
    assert_eq!(collection_hits[0].source_chunk_id, Some(target.id));
}
