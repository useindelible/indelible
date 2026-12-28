use chrono::Utc;
use ind_domain::{
    DocumentId, Highlight, HighlightId, HighlightLocator, HighlightSourceLocator, UserId,
};

use super::{placement_effects, query_for};
use crate::passages::QuoteContext;

fn highlight() -> Highlight {
    Highlight {
        id: HighlightId::new(),
        document_id: DocumentId::new(),
        user_id: UserId::new(),
        color: "yellow".into(),
        text_content: "words".into(),
        locator: None,
        source_locator: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[test]
fn placing_a_highlight_is_reindexed_only_in_a_book() {
    let book = HighlightLocator::Epub {
        chapter: "intro".into(),
        start_offset: 1,
        end_offset: 6,
    };
    let article = HighlightLocator::Html {
        start_offset: 1,
        end_offset: 6,
    };
    for (locator, reindexed) in [(book, true), (article, false)] {
        let effects = placement_effects(&highlight(), &locator);
        assert_eq!(effects.events.len(), 1, "{locator:?}");
        assert_eq!(effects.events[0].event_type, "highlight.updated");
        assert_eq!(!effects.outbox.is_empty(), reindexed, "{locator:?}");
    }
}

#[test]
fn either_kind_of_source_position_lends_its_context() {
    let mut extension = highlight();
    extension.source_locator = Some(HighlightSourceLocator::WebPageDomRange {
        url: "https://example.com".into(),
        location: "/p[1]".into(),
        offset: None,
        text_content: "words".into(),
        prefix: Some("before ".into()),
        suffix: None,
    });
    let mut quoted = highlight();
    quoted.source_locator = Some(HighlightSourceLocator::TextQuote {
        prefix: None,
        suffix: Some(" after".into()),
    });
    let bare = highlight();

    let query = query_for(&extension);
    assert_eq!(
        query.context,
        Some(QuoteContext {
            prefix: Some("before ".into()),
            suffix: None
        })
    );
    assert_eq!(
        query_for(&quoted)
            .context
            .and_then(|context| context.suffix),
        Some(" after".into())
    );
    assert_eq!(query_for(&bare).context, None);
}
