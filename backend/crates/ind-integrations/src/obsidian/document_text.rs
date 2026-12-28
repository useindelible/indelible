use ind_application::ports::{DocumentContent, DocumentContentFormat};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

use super::neutralize::{RawHtml, neutralize_markdown};

pub fn format_full_document_text(title: &str, content: &DocumentContent) -> Option<String> {
    if title.trim().is_empty() {
        return None;
    }
    let raw_html = match content.format {
        DocumentContentFormat::PlainText => RawHtml::Escape,
        DocumentContentFormat::Markdown => RawHtml::Keep,
    };
    document_text_without_title(title, content).map(|body| neutralize_markdown(&body, raw_html))
}

/// `None` when the document holds nothing but its title.
pub fn document_text_without_title(title: &str, content: &DocumentContent) -> Option<String> {
    let title = title.trim();
    let body = content.text.trim();
    let body = match content.format {
        DocumentContentFormat::PlainText => strip_leading_title_boilerplate(title, body),
        DocumentContentFormat::Markdown => strip_markdown_title(title, body),
    };
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_owned())
}

/// An image is never the title, even when its alternative text is.
fn strip_markdown_title<'a>(title: &str, markdown: &'a str) -> &'a str {
    let mut events = Parser::new(markdown).into_offset_iter();
    let Some((Event::Start(Tag::Heading { .. } | Tag::Paragraph), first_block)) = events.next()
    else {
        return markdown;
    };
    let mut text = String::new();
    for (event, _) in events {
        match event {
            Event::Text(part) | Event::Code(part) => text.push_str(&part),
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            Event::Start(Tag::Image { .. }) => return markdown,
            Event::End(TagEnd::Heading(_) | TagEnd::Paragraph) => break,
            _ => {}
        }
    }
    let tokens = normalized_title_tokens(&text);
    if !tokens.is_empty() && tokens == normalized_title_tokens(title) {
        &markdown[first_block.end..]
    } else {
        markdown
    }
}

fn strip_leading_title_boilerplate<'a>(title: &str, body: &'a str) -> &'a str {
    let mut remaining = body.trim_start();
    let mut stripped_count = 0;

    while let Some(next) = strip_leading_title_once(title, remaining) {
        stripped_count += 1;
        remaining = next.trim_start();
    }

    if stripped_count == 0 {
        return body;
    }
    if stripped_count > 1 || should_strip_single_leading_title(title, remaining) {
        return remaining;
    }
    body
}

fn should_strip_single_leading_title(title: &str, remaining_after_title: &str) -> bool {
    if title.split_whitespace().count() >= 3 || title.chars().count() >= 20 {
        return true;
    }
    if title.chars().filter(|ch| ch.is_alphanumeric()).count() > 5 {
        return true;
    }

    let remaining = remaining_after_title.trim_start();
    remaining.is_empty()
        || remaining
            .chars()
            .next()
            .is_some_and(|ch| ch.is_uppercase() || ch.is_numeric())
}

fn strip_leading_title_once<'a>(title: &str, body: &'a str) -> Option<&'a str> {
    let body = body.trim_start();
    let title_tokens = normalized_title_tokens(title);
    if title_tokens.is_empty() {
        return None;
    }

    let mut cursor = 0;
    let mut last_token_end = 0;
    for expected in &title_tokens {
        let (actual, _, token_end) = next_normalized_token(body, cursor)?;
        if &actual != expected {
            return None;
        }
        cursor = token_end;
        last_token_end = token_end;
    }

    if let Some((_, next_token_start, _)) = next_normalized_token(body, cursor)
        && next_token_start == cursor
    {
        return None;
    }

    Some(
        body[last_token_end..]
            .trim_start_matches(is_title_boundary)
            .trim_start(),
    )
}

fn is_title_boundary(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '.' | ','
                | ':'
                | ';'
                | '!'
                | '?'
                | '-'
                | '—'
                | '–'
                | '/'
                | '\\'
                | '|'
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '"'
                | '\''
                | '“'
                | '”'
                | '‘'
                | '’'
                | '<'
                | '>'
        )
}

fn normalized_title_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cursor = 0;
    while let Some((token, _, token_end)) = next_normalized_token(text, cursor) {
        tokens.push(token);
        cursor = token_end;
    }
    tokens
}

fn next_normalized_token(text: &str, cursor: usize) -> Option<(String, usize, usize)> {
    let mut token = String::new();
    let mut token_start = None;
    let mut token_end = cursor.min(text.len());

    for (offset, ch) in text[cursor.min(text.len())..].char_indices() {
        let idx = cursor + offset;
        if ch.is_alphanumeric() {
            token_start.get_or_insert(idx);
            token.extend(ch.to_lowercase());
            token_end = idx + ch.len_utf8();
            continue;
        }

        if token_start.is_some() {
            break;
        }
    }

    token_start.map(|start| (token, start, token_end))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn format(title: &str, format: DocumentContentFormat, text: &str) -> Option<String> {
        format_full_document_text(
            title,
            &DocumentContent {
                format,
                text: text.to_owned(),
            },
        )
    }

    #[test]
    fn plain_text_drops_extractor_title_boilerplate_without_eating_real_prose() {
        let cases = [
            ("", "body", None),
            ("Title", "", None),
            ("Only Title", "Only Title", None),
            (
                "This even smaller credit card-sized e-reader has one tragic flaw",
                "This even smaller credit card-sized e-reader has one tragic flaw Andrew Liszewski There is a new reader.",
                Some("Andrew Liszewski There is a new reader."),
            ),
            (
                "Google Home latest update",
                "Google Home latest update Google Home latest update Emma Roth Google shipped it.",
                Some("Emma Roth Google shipped it."),
            ),
            (
                "Audit System - NewStarT (Custom OWL)",
                "Audit System - NewStarT (Custom OWL) Daniēls Zeps NewStarT Audit is open source.",
                Some("Daniēls Zeps NewStarT Audit is open source."),
            ),
            (
                "404: Page Not Found",
                "404 / page not found Looks like this page is unpublished.",
                Some("Looks like this page is unpublished."),
            ),
            (
                "AI",
                "AI is changing how developers write software.",
                Some("AI is changing how developers write software."),
            ),
            (
                "Flux language",
                "I have been working on Flux language and wanted to explain it.",
                Some("I have been working on Flux language and wanted to explain it."),
            ),
            ("Title", "---\nBody.", Some("\\---\nBody.")),
            ("Title", "Title\n=====\nBody.", Some("Title\n=====\nBody.")),
        ];

        for (title, body, expected) in cases {
            assert_eq!(
                format(title, DocumentContentFormat::PlainText, body).as_deref(),
                expected,
                "{body:?}"
            );
        }
    }

    #[test]
    fn markdown_drops_only_a_first_block_that_is_the_title() {
        let cases = [
            ("Title", "# Title\n\nBody.", Some("Body.")),
            ("Title", "## Title\n\nBody.", Some("Body.")),
            ("Title", "Title\n=====\n\nBody.", Some("Body.")),
            (
                "Title",
                "# [Title](https://example.com)\n\nBody.",
                Some("Body."),
            ),
            (
                "Rust in Practice",
                "**Rust in Practice**\n\nBody.",
                Some("Body."),
            ),
            (
                "Rust in Practice",
                "# **Rust in Practice**\n\nBody.",
                Some("Body."),
            ),
            ("Title", "# Title\n\nTitle\n\nBody.", Some("Title\n\nBody.")),
            ("Title", "# Title", None),
            (
                "Rust in Practice",
                "# Rust in Practice: a field guide\n\nBody.",
                Some("# Rust in Practice: a field guide\n\nBody."),
            ),
            (
                "Rust in Practice",
                "Rust in Practice is what this sentence opens with.",
                Some("Rust in Practice is what this sentence opens with."),
            ),
            (
                "AI",
                "AI is changing how developers write software.",
                Some("AI is changing how developers write software."),
            ),
            (
                "Why *nix wins",
                "Why \\*nix wins\n==========\n\nBody.",
                Some("Body."),
            ),
            (
                "snake_case names",
                "# snake\\_case names\n\nBody.",
                Some("Body."),
            ),
            ("[Draft] Plan", "# \\[Draft\\] Plan\n\nBody.", Some("Body.")),
            (
                "Title",
                "![Title](https://example.com/lead.png)\n\n# Title\n\nBody.",
                Some("![Title](https://example.com/lead.png)\n\n# Title\n\nBody."),
            ),
            (
                "Title",
                "[Back to blog](https://example.com/blog)\n\n# Title\n\nBody.",
                Some("[Back to blog](https://example.com/blog)\n\n# Title\n\nBody."),
            ),
            ("Title", "# Title\n\n---\n\nBody.", Some("\\---\n\nBody.")),
            (
                "Title",
                "---\n\nBody.\n\n---\n\nMore.",
                Some("\\---\n\nBody.\n\n---\n\nMore."),
            ),
            (
                "Title",
                "# Title\n\n## Part\n\n- [one](https://example.com)\n- two\n\n```\n# Title\n```",
                Some("## Part\n\n- [one](https://example.com)\n- two\n\n```\n# Title\n```"),
            ),
        ];

        for (title, body, expected) in cases {
            assert_eq!(
                format(title, DocumentContentFormat::Markdown, body).as_deref(),
                expected,
                "{body:?}"
            );
        }
    }
}
