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
async fn a_position_is_written_only_over_the_one_that_was_read() {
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
    let place = |expected: Option<HighlightLocator>, locator| {
        let repo = &repo;
        let effects =
            MutationSideEffects::with_event(highlight_updated(user.id, document.id, highlight.id));
        async move {
            repo.set_locator(highlight.id, user.id, expected.as_ref(), &locator, effects)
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

    let passages = repo.list_passages_on_document(document.id).await.unwrap();
    assert_eq!(passages.len(), 2, "a bookmark marks no passage");
    let unplaced = repo
        .documents_with_unplaced_highlights(None, 10)
        .await
        .unwrap();
    assert_eq!(unplaced, vec![document.id]);

    let placed = place(None, at(0)).await.expect("placed");
    assert_eq!(placed.locator, Some(at(0)));
    assert_eq!(events().await, 1);
    assert!(
        repo.documents_with_unplaced_highlights(None, 10)
            .await
            .unwrap()
            .is_empty()
    );

    assert!(place(None, at(8)).await.is_none(), "a stale read loses");
    let kept = repo
        .get_by_id(highlight.id, user.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (kept.locator, kept.updated_at),
        (Some(at(0)), placed.updated_at)
    );
    assert_eq!(events().await, 1, "a write that lost commits nothing");

    let moved = place(Some(at(0)), at(8)).await.expect("moved");
    assert_eq!(moved.locator, Some(at(8)));
    assert_eq!(events().await, 2);
}
