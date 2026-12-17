use chrono::Utc;
use ind_domain::{
    DocumentId, Highlight, HighlightId, HighlightLocator, HighlightSourceLocator, UserId,
};

use super::{placement_effects, query_for};
use crate::passages::QuoteContext;

fn highlight(locator: Option<HighlightLocator>) -> Highlight {
    Highlight {
        id: HighlightId::new(),
        document_id: DocumentId::new(),
        user_id: UserId::new(),
        color: "yellow".into(),
        text_content: "words".into(),
        locator,
        source_locator: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

fn epub(chapter: &str, start_offset: i64) -> HighlightLocator {
    HighlightLocator::Epub {
        chapter: chapter.into(),
        start_offset,
        end_offset: start_offset + 5,
    }
}

fn html(start_offset: i64) -> HighlightLocator {
    HighlightLocator::Html {
        start_offset,
        end_offset: start_offset + 5,
    }
}

#[test]
fn a_move_is_reindexed_only_when_search_files_the_highlight_under_another_chapter() {
    let cases = [
        (None, html(3), false),
        (Some(html(1)), html(9), false),
        (Some(epub("intro", 1)), epub("intro", 9), false),
        (None, epub("intro", 1), true),
        (Some(epub("intro", 1)), epub("spine:4", 1), true),
    ];
    for (from, to, reindexed) in cases {
        let moved = highlight(from.clone());
        let effects = placement_effects(&moved, &to);
        assert_eq!(effects.events.len(), 1, "{from:?} -> {to:?}");
        assert_eq!(effects.events[0].event_type, "highlight.updated");
        assert_eq!(!effects.outbox.is_empty(), reindexed, "{from:?} -> {to:?}");
    }
}

#[test]
fn either_kind_of_source_position_lends_its_context() {
    let mut extension = highlight(Some(html(2)));
    extension.source_locator = Some(HighlightSourceLocator::WebPageDomRange {
        url: "https://example.com".into(),
        location: "/p[1]".into(),
        offset: None,
        text_content: "words".into(),
        prefix: Some("before ".into()),
        suffix: None,
    });
    let mut quoted = highlight(None);
    quoted.source_locator = Some(HighlightSourceLocator::TextQuote {
        prefix: None,
        suffix: Some(" after".into()),
    });
    let bare = highlight(None);

    let query = query_for(&extension);
    assert_eq!(query.placed, Some(html(2)));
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
