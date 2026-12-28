use ind_application::passages::{
    Found, Located, PassageQuery, QuoteLookup, QuotePlacement, QuoteSearch, ReadableText,
};
use ind_domain::HighlightLocator;
use ind_html::{ReaderText, markdown_to_html, reader_text};

const CONTEXT_CHARS: usize = 32;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum QuoteForm {
    Plain,
    /// The document is offered as Markdown, so a quote may carry its markup.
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
                Some(section) => {
                    QuoteLookup::Placed(placement(&section.text, &found, locator(&found)))
                }
                None => QuoteLookup::Missing,
            },
            other => lookup(other),
        })
        .collect();
    QuoteSearch::Searched(lookups)
}

pub(super) fn lookup(located: Located) -> QuoteLookup {
    match located {
        Located::Missing | Located::Once(_) => QuoteLookup::Missing,
        Located::Repeated(count) => QuoteLookup::Repeated(count),
        Located::Straddles => QuoteLookup::Straddles,
    }
}

pub(super) fn placement(section: &str, found: &Found, locator: HighlightLocator) -> QuotePlacement {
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
    }
}
