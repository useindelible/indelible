use ind_application::repos::feed::FeedRepository;
use ind_application::repos::search::SearchRepository;
use ind_domain::{FeedSourceEntry, FeedSourceEntryId, ItemType};
use ind_persistence::repos::{PgFeedRepository, PgSearchRepository};
use ind_test_support::{
    FeedDeliveryFactory, FeedSourceFactory, FeedSubscriptionFactory, TestDb, UserFactory,
};

use super::common::query;

#[tokio::test]
async fn podcast_feed_previews_search_as_articles() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let source = FeedSourceFactory.insert(&pool).await;
    sqlx::query("UPDATE feed_sources SET feed_type = 'podcast' WHERE id = $1")
        .bind(source.id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let subscription = FeedSubscriptionFactory::new(user.id)
        .with_source(source.clone())
        .insert(&pool)
        .await;
    let entry = PgFeedRepository::new(pool.clone())
        .create_source_entry(FeedSourceEntry {
            id: FeedSourceEntryId::new(),
            source_id: source.id,
            guid: "podcast-preview-guid".into(),
            title: "Podcast preview sentinel".into(),
            url: Some("https://example.com/episode".into()),
            canonical_url: Some("https://example.com/episode".into()),
            author: None,
            excerpt: Some("Ordinary show notes".into()),
            content_html: None,
            language: None,
            lead_image_url: None,
            published_at: None,
            discovered_at: chrono::Utc::now(),
        })
        .await
        .unwrap();
    FeedDeliveryFactory::new(user.id, subscription.id, source.id, entry.id)
        .insert(&pool)
        .await;
    let repo = PgSearchRepository::new(pool);

    let hits = repo.search_fts(&query(user.id, "sentinel")).await.unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].content_type, ItemType::Article);

    let mut article_query = query(user.id, "sentinel");
    article_query.type_values = vec!["article".into()];
    assert_eq!(repo.search_fts(&article_query).await.unwrap().len(), 1);

    let mut podcast_query = query(user.id, "sentinel");
    podcast_query.type_values = vec!["podcast".into()];
    assert!(repo.search_fts(&podcast_query).await.unwrap().is_empty());

    let mut negated_article_query = query(user.id, "sentinel");
    negated_article_query.negated_type_values = vec!["article".into()];
    assert!(
        repo.search_fts(&negated_article_query)
            .await
            .unwrap()
            .is_empty()
    );
}
