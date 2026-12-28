#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ind_application::event_intents::highlight_updated;
use ind_application::repos::event::MutationSideEffects;
use ind_application::repos::highlight::{HighlightRepository, HighlightWrite};
use ind_domain::{Highlight, HighlightId, HighlightLocator, HighlightSourceLocator, NewHighlight};
use ind_persistence::repos::PgHighlightRepository;
use ind_test_support::{DocumentFactory, TestDb, UserFactory};

fn at(start_offset: i64) -> HighlightLocator {
    HighlightLocator::Html {
        start_offset,
        end_offset: start_offset + 4,
    }
}

async fn stored(repo: &PgHighlightRepository, highlight: NewHighlight) -> Highlight {
    match repo
        .create_for_document(&highlight, MutationSideEffects::none())
        .await
        .unwrap()
    {
        HighlightWrite::Inserted(highlight) => *highlight,
        HighlightWrite::IdTaken => panic!("highlight id taken"),
    }
}

#[tokio::test]
async fn a_position_is_written_only_where_there_is_none() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let document = DocumentFactory::new(user.id).insert(&pool).await;
    let repo = PgHighlightRepository::new(pool.clone());
    let new = |color: &str, locator| NewHighlight {
        id: HighlightId::new(),
        document_id: document.id,
        user_id: user.id,
        color: color.into(),
        text_content: "word".into(),
        locator,
        source_locator: Some(HighlightSourceLocator::TextQuote {
            prefix: Some("a ".into()),
            suffix: None,
        }),
    };
    let highlight = stored(&repo, new("yellow", None)).await;
    stored(&repo, new("bookmark", None)).await;
    stored(&repo, new("blue", Some(at(20)))).await;
    let place = |locator| {
        let repo = &repo;
        let effects =
            MutationSideEffects::with_event(highlight_updated(user.id, document.id, highlight.id));
        async move {
            repo.set_locator(highlight.id, user.id, &locator, effects)
                .await
                .unwrap()
        }
    };
    let events = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM domain_events WHERE aggregate_id = $1")
            .bind(highlight.id.into_uuid())
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    let read = || async {
        let stored = repo.get_by_id(highlight.id, user.id).await.unwrap();
        let stored = stored.unwrap();
        (stored.locator, stored.updated_at)
    };

    let unplaced = repo.list_unplaced_on_document(document.id).await.unwrap();
    assert_eq!(
        unplaced.iter().map(|item| item.id).collect::<Vec<_>>(),
        [highlight.id]
    );
    let documents = || repo.documents_with_unplaced_highlights(None, 10);
    assert_eq!(documents().await.unwrap(), [document.id]);

    assert!(place(at(0)).await);
    let placed = read().await;
    assert_eq!(placed.0, Some(at(0)));
    assert_eq!(events().await, 1);
    assert!(documents().await.unwrap().is_empty());

    assert!(!place(at(8)).await);
    assert_eq!(read().await, placed);
    assert_eq!(events().await, 1, "a refused write commits nothing");
}
