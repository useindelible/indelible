#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ind_application::event_intents::highlight_updated;
use ind_application::repos::event::MutationSideEffects;
use ind_application::repos::highlight::{HighlightFilter, HighlightRepository, HighlightWrite};
use ind_domain::{
    DocumentId, Highlight, HighlightId, HighlightLocator, HighlightSourceLocator, NewHighlight,
    UserId,
};
use ind_persistence::repos::PgHighlightRepository;
use ind_test_support::{DocumentFactory, SavedDocumentFactory, TestDb, UserFactory};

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

fn passage(user_id: UserId, document_id: DocumentId, text: &str) -> NewHighlight {
    NewHighlight {
        id: HighlightId::new(),
        document_id,
        user_id,
        color: "yellow".into(),
        text_content: text.into(),
        locator: Some(at(0)),
        source_locator: None,
    }
}

async fn found(repo: &PgHighlightRepository, user_id: UserId, query: &str) -> Vec<String> {
    let filter = HighlightFilter {
        query: Some(query.into()),
        ..HighlightFilter::default()
    };
    let page = repo
        .list_library_page(user_id, &filter, None, 50)
        .await
        .unwrap();
    page.items
        .into_iter()
        .map(|item| item.highlight.text_content)
        .collect()
}

#[tokio::test]
async fn a_highlight_is_searched_together_with_its_note_as_it_now_is() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let stranger = UserFactory::default().insert(&pool).await;
    let saved = SavedDocumentFactory::new(user.id).insert(&pool).await;
    let trashed = SavedDocumentFactory::new(user.id).insert(&pool).await;
    let theirs = SavedDocumentFactory::new(stranger.id).insert(&pool).await;
    let repo = PgHighlightRepository::new(pool.clone());
    let quote = stored(
        &repo,
        passage(user.id, saved.document_id, "ownership moves values"),
    )
    .await;
    stored(
        &repo,
        passage(user.id, saved.document_id, "ownership again"),
    )
    .await;
    stored(
        &repo,
        passage(user.id, trashed.document_id, "ownership binned"),
    )
    .await;
    stored(
        &repo,
        passage(stranger.id, theirs.document_id, "ownership too"),
    )
    .await;
    sqlx::query("UPDATE library_entries SET deleted_at = now() WHERE id = $1")
        .bind(trashed.library_entry_id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    let search = |query: &'static str| found(&repo, user.id, query);
    let note = |body: &'static str| {
        let repo = &repo;
        async move {
            repo.upsert_note(quote.id, user.id, body, MutationSideEffects::none())
                .await
                .unwrap();
        }
    };
    let both = ["ownership again", "ownership moves values"];

    assert_eq!(search("ownership").await, both);
    assert!(search("borrow").await.is_empty());

    note("the borrow checker").await;
    assert_eq!(search("ownership borrow").await, ["ownership moves values"]);
    assert_eq!(search("ownership -borrow").await, ["ownership again"]);
    assert_eq!(search("\"moves values\"").await, ["ownership moves values"]);
    assert_eq!(
        search("\"values the borrow\"").await,
        ["ownership moves values"],
        "a phrase runs on from the quote into its note"
    );
    assert!(search("\"values moves\"").await.is_empty());

    note("lifetimes").await;
    assert!(search("borrow").await.is_empty());
    assert_eq!(search("lifetimes").await, ["ownership moves values"]);

    repo.delete_note(quote.id, user.id, MutationSideEffects::none())
        .await
        .unwrap();
    assert!(search("lifetimes").await.is_empty());
    assert_eq!(search("ownership -borrow").await, both);

    note("gone with the account").await;
    sqlx::query("DELETE FROM users WHERE id = $1")
        .bind(user.id.into_uuid())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        found(&repo, stranger.id, "ownership").await,
        ["ownership too"]
    );
}

/// Over 2 MB of words that never repeat, far more than a text-search vector can hold.
fn oversized(first_word: &str) -> String {
    let words = (0..200_000).map(|n| format!("{first_word}{n:x}"));
    std::iter::once(first_word.to_owned())
        .chain(words)
        .collect::<Vec<_>>()
        .join(" ")
}

#[tokio::test]
async fn an_oversized_highlight_or_note_is_kept_and_found_by_its_opening_words() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::default().insert(&pool).await;
    let saved = SavedDocumentFactory::new(user.id).insert(&pool).await;
    let repo = PgHighlightRepository::new(pool.clone());
    let long_quote = stored(
        &repo,
        passage(user.id, saved.document_id, &oversized("quoted")),
    )
    .await;
    let short_quote = stored(&repo, passage(user.id, saved.document_id, "plain quoted")).await;
    for (highlight, opening) in [(&long_quote, "noted"), (&short_quote, "remarked")] {
        repo.upsert_note(
            highlight.id,
            user.id,
            &oversized(opening),
            MutationSideEffects::none(),
        )
        .await
        .unwrap();
    }
    let opening_words = |query: &'static str| {
        let repo = &repo;
        async move {
            found(repo, user.id, query)
                .await
                .into_iter()
                .map(|text| text.split(' ').next().unwrap_or_default().to_owned())
                .collect::<Vec<_>>()
        }
    };

    assert_eq!(opening_words("quoted").await, ["plain", "quoted"]);
    assert_eq!(opening_words("quoted noted").await, ["quoted"]);
    assert_eq!(opening_words("remarked").await, ["plain"]);
    assert!(opening_words("elsewhere").await.is_empty());
}
