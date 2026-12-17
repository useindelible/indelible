//! Text from web pages reaches the vault, where Obsidian and its common plugins act on what
//! they find: links and embeds pull in other notes, comments hide text, Dataview runs the
//! queries in code blocks and inline code, and Templater runs `<% … %>` when a file is
//! created. Each rule here breaks one of those while the reader still sees the same text.

use std::ops::Range;

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag};

const ZERO_WIDTH_SPACE: &str = "\u{200B}";

/// `[[note]]`, `![[note]]` and `%%hidden%%`.
pub(super) fn break_links_and_comments(text: &str) -> String {
    text.replace("[[", "[ [")
        .replace("]]", "] ]")
        .replace("%%", "% %")
}

/// Templater reads the raw file, so `<%` is broken wherever it is, code included.
pub(super) fn break_templater(text: &str) -> String {
    text.replace("<%", &format!("<{ZERO_WIDTH_SPACE}%"))
}

/// Dataview treats inline code whose trimmed text starts with `=` or `$=` as a query.
/// The zero-width space survives that trim, so the query never starts.
fn is_inline_query(code: &str) -> bool {
    let code = code.trim_start();
    code.starts_with('=') || code.starts_with("$=")
}

/// For a single-line value placed into a template, where the surrounding Markdown is
/// unknown: every backtick that could open an inline query, and every `<` that could open
/// a tag, gets a zero-width space, which is valid in any context, front matter included.
pub(super) fn neutralize_inline_value(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, ch) in text.char_indices() {
        out.push(ch);
        let rest = &text[index + ch.len_utf8()..];
        let opens_query = ch == '`' && is_inline_query(rest);
        let opens_tag = ch == '<'
            && rest
                .chars()
                .next()
                .is_some_and(|next| next.is_ascii_alphabetic() || matches!(next, '/' | '!' | '?'));
        if opens_query || opens_tag {
            out.push_str(ZERO_WIDTH_SPACE);
        }
    }
    break_templater(&break_links_and_comments(&out))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RawHtml {
    /// The HTML came out of the reader's sanitised HTML, as images with a size,
    /// superscripts and the like do.
    Keep,
    /// The text was never HTML, so anything that reads as HTML is shown as text.
    Escape,
}

/// Parses `markdown` as Obsidian will and breaks what would act on the vault: links and
/// comments outside code, a language on a code block, inline queries, Templater tags and,
/// with `RawHtml::Escape`, HTML. Text without any of these comes back byte for byte.
pub fn neutralize_markdown(markdown: &str, raw_html: RawHtml) -> String {
    let mut code = Vec::new();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for (event, range) in Parser::new_ext(markdown, Options::empty()).into_offset_iter() {
        match event {
            Event::Start(Tag::CodeBlock(kind)) => {
                code.push(range.clone());
                if let CodeBlockKind::Fenced(info) = kind
                    && !info.trim().is_empty()
                {
                    edits.push((code_block_language(markdown, range.start), String::new()));
                }
            }
            Event::Code(text) => {
                code.push(range.clone());
                if is_inline_query(&text) {
                    let delimiter = markdown[range.clone()]
                        .chars()
                        .take_while(|ch| *ch == '`')
                        .count();
                    let start = range.start + delimiter;
                    let content_start = start
                        + (markdown[start..range.end].len()
                            - markdown[start..range.end].trim_start().len());
                    edits.push((content_start..content_start, ZERO_WIDTH_SPACE.to_owned()));
                }
            }
            Event::Html(_) | Event::InlineHtml(_) if raw_html == RawHtml::Escape => {
                for (offset, _) in markdown[range.clone()].match_indices('<') {
                    let at = range.start + offset;
                    edits.push((at..at, "\\".to_owned()));
                }
            }
            _ => {}
        }
    }
    edits.sort_by_key(|(range, _)| (range.start, range.end));

    let mut out = String::with_capacity(markdown.len());
    let mut cursor = 0;
    for (range, replacement) in edits {
        if range.start < cursor {
            continue;
        }
        push_outside_code(&mut out, markdown, cursor..range.start, &code);
        out.push_str(&replacement);
        cursor = range.end;
    }
    push_outside_code(&mut out, markdown, cursor..markdown.len(), &code);
    without_front_matter_opening(break_templater(&out))
}

/// The rest of the fence line: the language and anything after it.
fn code_block_language(markdown: &str, block_start: usize) -> Range<usize> {
    let line = &markdown[block_start..];
    let line_end = block_start + line.find('\n').unwrap_or(line.len());
    let indent = line.len() - line.trim_start_matches(' ').len();
    let fence_char = line[indent..].chars().next().unwrap_or('`');
    let fence = line[indent..]
        .chars()
        .take_while(|ch| *ch == fence_char)
        .count();
    block_start + indent + fence..line_end
}

/// Copies `range`, breaking links and comments in the parts that are not code.
fn push_outside_code(out: &mut String, markdown: &str, range: Range<usize>, code: &[Range<usize>]) {
    let mut cursor = range.start;
    for span in code
        .iter()
        .filter(|span| span.end > range.start && span.start < range.end)
    {
        let start = span.start.max(cursor);
        out.push_str(&break_links_and_comments(&markdown[cursor..start]));
        let end = span.end.min(range.end);
        out.push_str(&markdown[start..end]);
        cursor = end;
    }
    out.push_str(&break_links_and_comments(&markdown[cursor..range.end]));
}

/// A file whose first line is `---` is read as front matter up to the next `---`, hiding
/// the text in between.
fn without_front_matter_opening(text: String) -> String {
    let first_line = text.lines().next().unwrap_or_default();
    if first_line.trim_end() == "---" {
        format!("\\{text}")
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORDINARY_ARTICLE: &str = "Each value has *one* owner, as [the book](https://doc.rust-lang.org/book/) \
explains.\n\n![Diagram](https://example.com/diagram.png)\n\nRules\n----------\n\n* One owner\n\
* Dropped at **scope end**\n\n```\nfn main() {\n    let v: Vec<String> = vec![];\n}\n```\n\n\
Call `drop(s)` to free it early.\n\n---\n\n| Type |Moves|\n|------|-----|\n|String| yes |\n\n\
Water is H<sub>2</sub>O.\n\n> Memory is managed through ownership.";

    #[test]
    fn neutralizing_breaks_what_obsidian_would_act_on_and_nothing_else() {
        let cases = [
            (ORDINARY_ARTICLE, RawHtml::Keep, ORDINARY_ARTICLE),
            (
                "See [[secret]], ![[secret]] and %%hidden%%.",
                RawHtml::Keep,
                "See [ [secret] ], ![ [secret] ] and % %hidden% %.",
            ),
            (
                "Run `[[ -f x ]]`:\n\n```\nif [[ -f x ]]; then echo %%; fi\n```",
                RawHtml::Keep,
                "Run `[[ -f x ]]`:\n\n```\nif [[ -f x ]]; then echo %%; fi\n```",
            ),
            (
                "```dataviewjs\ndv.paragraph(1)\n```\n\n~~~ tasks\nnot done\n~~~",
                RawHtml::Keep,
                "```\ndv.paragraph(1)\n```\n\n~~~\nnot done\n~~~",
            ),
            (
                "Name `= this.file.name`, `$= dv.current()` and `` = x ``.",
                RawHtml::Keep,
                "Name `\u{200B}= this.file.name`, `\u{200B}$= dv.current()` and `` \u{200B}= x ``.",
            ),
            (
                "\\<% tp.system.prompt() %\\>\n\n```\n<%* await tp.file.move(\"x\") %>\n```",
                RawHtml::Keep,
                "\\<\u{200B}% tp.system.prompt() %\\>\n\n```\n<\u{200B}%* await tp.file.move(\"x\") %>\n```",
            ),
            (
                "Water is H<sub>2</sub>O.",
                RawHtml::Keep,
                "Water is H<sub>2</sub>O.",
            ),
            (
                "<iframe src=\"https://evil\"></iframe>\n\nSo a < b <img src=x onerror=y>.",
                RawHtml::Escape,
                "\\<iframe src=\"https://evil\">\\</iframe>\n\nSo a < b \\<img src=x onerror=y>.",
            ),
            ("---\nBody.\n---", RawHtml::Escape, "\\---\nBody.\n---"),
        ];

        for (markdown, raw_html, expected) in cases {
            assert_eq!(
                neutralize_markdown(markdown, raw_html),
                expected,
                "{markdown:?}"
            );
        }
    }

    #[test]
    fn an_inline_value_is_neutralized_without_knowing_its_surroundings() {
        for (value, expected) in [
            ("A plain title", "A plain title"),
            ("a < b and 3 <5", "a < b and 3 <5"),
            (
                "`= this.file.name` <iframe src=x> <% tp.date.now() %> [[note]]",
                "`\u{200B}= this.file.name` <\u{200B}iframe src=x> <\u{200B}% tp.date.now() %> [ [note] ]",
            ),
        ] {
            assert_eq!(neutralize_inline_value(value), expected, "{value:?}");
        }
    }
}
