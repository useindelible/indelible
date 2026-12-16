use ind_application::passages::{
    Found, Located, PassageQuery, QuoteLookup, QuotePlacement, QuoteSearch, ReadableText,
};
use ind_domain::HighlightLocator;
use ind_html::{ReaderText, markdown_to_html, reader_text};

/// Characters of context kept on each side of a passage.
const CONTEXT_CHARS: usize = 32;

/// How a quote is read before it is searched for.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum QuoteForm {
    Plain,
    /// The document is offered to models as Markdown, so a quote may carry its markup
    /// (`has *one* owner`, `[the docs](https://…)`). A quote not found as written is
    /// searched for again as the text that Markdown renders to.
    MaybeMarkdown,
}

pub(super) fn locate(text: &ReadableText, query: &PassageQuery, form: QuoteForm) -> Located {
    let as_written = ReaderText {
        text: query.quote.clone(),
        breaks: Vec::new(),
    };
    let located = text.find(&as_written, query.context.as_ref());
    if form == QuoteForm::Plain || located != Located::Missing {
        return located;
    }
    text.find(
        &reader_text(&markdown_to_html(&query.quote)),
        query.context.as_ref(),
    )
}

/// Searches documents whose reader positions are text offsets: an article's body as one
/// section, or a book's chapters. `locator` turns an occurrence into the reader's
/// position for it.
pub(super) fn search_sections(
    sections: &[ReaderText],
    queries: &[PassageQuery],
    form: QuoteForm,
    locator: impl Fn(&Found) -> HighlightLocator,
) -> QuoteSearch {
    let text = ReadableText::new(sections);
    if text.is_empty() {
        return QuoteSearch::NoText;
    }
    let lookups = queries
        .iter()
        .map(|query| match locate(&text, query, form) {
            Located::Once(found) => match sections.get(found.section) {
                Some(section) => QuoteLookup::Placed(placement(
                    &section.text,
                    &found,
                    locator(&found),
                    Some(reach(&section.text, &found)),
                )),
                None => QuoteLookup::Missing,
            },
            other => lookup(other),
        })
        .collect();
    QuoteSearch::Searched(lookups)
}

/// The outcome of a search that did not find the quote exactly once.
pub(super) fn lookup(located: Located) -> QuoteLookup {
    match located {
        Located::Missing | Located::Once(_) => QuoteLookup::Missing,
        Located::Repeated(count) => QuoteLookup::Repeated(count),
        Located::Straddles => QuoteLookup::Straddles,
    }
}

/// The passage at `locator`, with the text around it.
pub(super) fn placement(
    section: &str,
    found: &Found,
    locator: HighlightLocator,
    reach: Option<(i64, i64)>,
) -> QuotePlacement {
    let before = &section[..found.start];
    let prefix_from = before
        .char_indices()
        .rev()
        .nth(CONTEXT_CHARS - 1)
        .map_or(0, |(at, _)| at);
    QuotePlacement {
        text: section[found.start..found.end].to_owned(),
        prefix: before[prefix_from..].to_owned(),
        suffix: section[found.end..].chars().take(CONTEXT_CHARS).collect(),
        locator,
        reach,
    }
}

/// The passage's UTF-16 bounds widened over the whitespace on either side of it.
fn reach(section: &str, found: &Found) -> (i64, i64) {
    let spaces = |chars: &mut dyn Iterator<Item = char>| -> usize {
        chars
            .take_while(|ch| ch.is_whitespace())
            .map(char::len_utf16)
            .sum()
    };
    let before = spaces(&mut section[..found.start].chars().rev());
    let after = spaces(&mut section[found.end..].chars());
    (
        (found.start_utf16 - before) as i64,
        (found.end_utf16 + after) as i64,
    )
}
