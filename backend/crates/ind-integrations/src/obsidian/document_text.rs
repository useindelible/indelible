use std::ops::Range;

use ind_application::ports::{DocumentContent, DocumentContentFormat};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

use super::neutralize::{RawHtml, neutralize_markdown};

/// The body of the companion file: the document's text without the title repeated at its
/// top, since the note that links to it already carries the title, and with nothing in it
/// that Obsidian or its plugins would act on.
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

/// The document's text as it is, without the title repeated at its top, for a file that
/// already opens with the title; `None` when nothing else is left.
pub fn document_text_without_title(title: &str, content: &DocumentContent) -> Option<String> {
    let title = title.trim();
    let body = content.text.trim();
    let body = match content.format {
        DocumentContentFormat::PlainText => strip_leading_title_boilerplate(title, body).to_owned(),
        DocumentContentFormat::Markdown => strip_markdown_title(title, body),
    };
    let body = body.trim();
    (!body.is_empty()).then(|| body.to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LeadingBlock {
    Title,
    ImageOnly,
    Rule,
    Content,
}

/// Markdown marks the title as a block of its own, so only a whole heading or paragraph
/// whose words are exactly the title's is removed; the word matching that plain text needs
/// would leave heading underlines and emphasis markers behind, or eat a longer heading
/// that merely begins with the title. A lead image above the title stays.
fn strip_markdown_title(title: &str, markdown: &str) -> String {
    let title_tokens = normalized_title_tokens(title);
    let mut images = Vec::new();
    let mut body_start = None;
    for (block, range) in leading_blocks(markdown, &title_tokens) {
        match block {
            LeadingBlock::Title => body_start = Some(range.end),
            LeadingBlock::ImageOnly => images.push(range),
            LeadingBlock::Rule | LeadingBlock::Content => {}
        }
    }
    let Some(body_start) = body_start else {
        return without_leading_rules(markdown).to_string();
    };

    let parts = images
        .into_iter()
        .filter(|image| image.start < body_start)
        .map(|image| markdown[image].trim())
        .chain(std::iter::once(markdown[body_start..].trim()))
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    without_leading_rules(&parts).to_string()
}

/// A file that opens with `---` is read by Obsidian as front matter up to the next `---`,
/// which would hide the text in between, so a horizontal rule cannot be the first line.
fn without_leading_rules(markdown: &str) -> &str {
    let rules_end = leading_blocks(markdown, &[])
        .into_iter()
        .take_while(|(block, _)| *block == LeadingBlock::Rule)
        .last()
        .map_or(0, |(_, range)| range.end);
    markdown[rules_end..].trim_start()
}

/// The top-level blocks at the start of `markdown`, up to and including the first one that
/// is content rather than the title, an image, or a horizontal rule.
fn leading_blocks(markdown: &str, title_tokens: &[String]) -> Vec<(LeadingBlock, Range<usize>)> {
    let mut blocks = Vec::new();
    let mut events = Parser::new_ext(markdown, Options::empty()).into_offset_iter();
    while let Some((event, range)) = events.next() {
        let block = match event {
            Event::Rule => LeadingBlock::Rule,
            Event::Start(Tag::Heading { .. } | Tag::Paragraph) => {
                let mut text = String::new();
                let mut has_image = false;
                let mut image_depth = 0usize;
                for (event, _) in events.by_ref() {
                    match event {
                        Event::End(TagEnd::Heading(_) | TagEnd::Paragraph) => break,
                        Event::Start(Tag::Image { .. }) => {
                            has_image = true;
                            image_depth += 1;
                        }
                        Event::End(TagEnd::Image) => image_depth = image_depth.saturating_sub(1),
                        Event::Text(part) | Event::Code(part) if image_depth == 0 => {
                            text.push_str(&part);
                        }
                        Event::SoftBreak | Event::HardBreak if image_depth == 0 => text.push(' '),
                        _ => {}
                    }
                }
                let tokens = normalized_title_tokens(&text);
                if !tokens.is_empty() && tokens == title_tokens {
                    LeadingBlock::Title
                } else if tokens.is_empty() && has_image {
                    LeadingBlock::ImageOnly
                } else {
                    LeadingBlock::Content
                }
            }
            _ => LeadingBlock::Content,
        };
        blocks.push((block, range));
        if block == LeadingBlock::Content {
            break;
        }
    }
    blocks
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
    fn markdown_drops_only_a_whole_title_block_and_never_opens_with_a_rule() {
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
            ("Title", "# Title\n\nTitle\n\nBody.", Some("Body.")),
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
                "![Lead](https://example.com/lead.png)\n\n# Title\n\nBody.",
                Some("![Lead](https://example.com/lead.png)\n\nBody."),
            ),
            (
                "Title",
                "[Back to blog](https://example.com/blog)\n\n# Title\n\nBody.",
                Some("[Back to blog](https://example.com/blog)\n\n# Title\n\nBody."),
            ),
            ("Title", "# Title\n\n---\n\nBody.", Some("Body.")),
            (
                "Title",
                "---\n\nBody.\n\n---\n\nMore.",
                Some("Body.\n\n---\n\nMore."),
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
