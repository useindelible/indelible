use chrono::Utc;
use ind_application::repos::collection::CollectionRepository;
use ind_application::repos::content_vector::{
    CollectionDocumentFtsQuery, ContentVectorRepository, CrossDocumentFtsQuery,
    SingleDocumentFtsQuery,
};
use ind_application::repos::search::SearchRepository;
use ind_domain::{
    DocumentId, SearchDocument, SearchDocumentId, SearchDocumentKind, SearchDocumentSource,
    SearchHit, UserId,
};
use ind_persistence::repos::{
    PgCollectionRepository, PgContentVectorRepository, PgSearchRepository,
};
use ind_test_support::{
    CollectionFactory, DocumentFactory, LibraryEntryFactory, TestDb, UserFactory,
};

const CHAPTERS: [(&str, &str, &str); 3] = [
    (
        "ch1",
        "The keeper",
        "The keeper climbed the lighthouse stairs.",
    ),
    (
        "ch2",
        "The storm",
        "Waves broke over the lighthouse all night.",
    ),
    ("ch3", "The harbour", "Boats waited in the harbour."),
];

/// The rows the indexer writes for a book: the whole book with its title, then each chapter
/// with its own words only.
fn book_rows(user_id: UserId, document_id: DocumentId) -> Vec<SearchDocument> {
    let row = |kind, key: &str, chapter: Option<&str>, title: &str, body: String| SearchDocument {
        id: SearchDocumentId::new(),
        source: SearchDocumentSource::Document { document_id },
        user_id,
        document_kind: kind,
        section_key: key.into(),
        section_title: chapter.map(Into::into),
        title: title.into(),
        body_text: body,
        highlight_text: String::new(),
        metadata_text: String::new(),
        search_config: "english".into(),
        saved_at: Utc::now(),
        updated_at: Utc::now(),
    };
    let whole = CHAPTERS.map(|(_, _, text)| text).join("\n\n");
    let mut rows = vec![row(
        SearchDocumentKind::Item,
        "",
        None,
        "Sea stories",
        whole,
    )];
    rows.extend(CHAPTERS.map(|(key, title, text)| {
        row(
            SearchDocumentKind::EpubChapter,
            key,
            Some(title),
            "",
            text.into(),
        )
    }));
    rows
}

fn chapters(hits: &[SearchHit]) -> Vec<String> {
    let mut found: Vec<String> = hits
        .iter()
        .map(|hit| {
            hit.section
                .as_ref()
                .map_or("whole".into(), |s| s.key.clone())
        })
        .collect();
    found.sort();
    found
}

#[tokio::test]
async fn a_book_is_matched_by_its_chapters_or_else_once_whole() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let vectors = PgContentVectorRepository::new(pool.clone());
    let book = DocumentFactory::new(user.id)
        .with_title("Sea stories")
        .insert(&pool)
        .await;
    let entry = LibraryEntryFactory::new(user.id, book.id)
        .insert(&pool)
        .await;
    PgSearchRepository::new(pool.clone())
        .replace_search_documents_for_document(book.id, &book_rows(user.id, book.id))
        .await
        .unwrap();
    let collection = CollectionFactory::new(user.id).insert(&pool).await;
    PgCollectionRepository::new(pool.clone())
        .add_library_entry_to_collection(user.id, collection.id, entry.id)
        .await
        .unwrap();

    for (query, expected) in [
        ("lighthouse", vec!["ch1", "ch2"]),
        ("sea stories", vec!["whole"]),
    ] {
        let text_query = query.to_owned();
        let single = vectors
            .fts_single_document(&SingleDocumentFtsQuery {
                user_id: user.id,
                document_id: book.id,
                text_query: text_query.clone(),
                limit: 10,
            })
            .await
            .unwrap();
        let cross = vectors
            .fts_cross_document(&CrossDocumentFtsQuery {
                user_id: user.id,
                text_query: text_query.clone(),
                limit: 10,
            })
            .await
            .unwrap();
        let in_collection = vectors
            .fts_collection_document(&CollectionDocumentFtsQuery {
                user_id: user.id,
                collection_id: collection.id,
                text_query,
                limit: 10,
                include_descendants: false,
            })
            .await
            .unwrap();
        for (search, hits) in [
            ("single", single),
            ("cross", cross),
            ("collection", in_collection),
        ] {
            assert_eq!(chapters(&hits), expected, "{search} search for {query:?}");
        }
    }
}
