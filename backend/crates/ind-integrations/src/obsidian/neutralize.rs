const ZERO_WIDTH_SPACE: &str = "\u{200B}";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RawHtml {
    Keep,
    Escape,
}

/// Breaks what Obsidian, Dataview or Templater would act on. It looks at characters and never
/// parses, code included, so no disagreement with Obsidian's own parser can let a marker through.
pub fn neutralize_markdown(markdown: &str, raw_html: RawHtml) -> String {
    let text = break_markers(markdown, raw_html);
    let opens_front_matter = text
        .lines()
        .next()
        .is_some_and(|line| line.trim_end() == "---");
    if opens_front_matter {
        format!("\\{text}")
    } else {
        text
    }
}

/// For a value inside a template, where a backslash would be invalid in quoted front matter.
pub(super) fn neutralize_inline_value(text: &str) -> String {
    break_markers(text, RawHtml::Escape)
}

/// The zero-width space is not whitespace to Markdown. A real space would end a link address
/// early and let the link's title out as HTML.
fn break_markers(text: &str, raw_html: RawHtml) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, ch) in text.char_indices() {
        let (before, after) = text.split_at(index);
        if opens_link_or_comment(before, after)
            || opens_tag(before, after, raw_html)
            || opens_inline_query(before, after)
            || opens_code_language(before, after)
        {
            out.push_str(ZERO_WIDTH_SPACE);
        }
        out.push(ch);
    }
    out
}

fn opens_link_or_comment(before: &str, after: &str) -> bool {
    ["[", "]", "%"]
        .iter()
        .any(|marker| before.ends_with(marker) && after.starts_with(marker))
}

fn opens_tag(before: &str, after: &str, raw_html: RawHtml) -> bool {
    before.ends_with('<')
        && after.starts_with(|ch: char| {
            ch == '%'
                || raw_html == RawHtml::Escape
                    && (ch.is_ascii_alphabetic() || matches!(ch, '/' | '!' | '?'))
        })
}

/// Dataview trims the code with JavaScript's `trim`, which also removes U+FEFF.
fn opens_inline_query(before: &str, after: &str) -> bool {
    (after.starts_with('=') || after.starts_with("$="))
        && before
            .trim_end_matches(|ch: char| ch.is_whitespace() || matches!(ch, '>' | '\u{FEFF}'))
            .ends_with('`')
}

/// The language stays, behind the invisible character: without it, such a line inside a code
/// block would become the fence that closes the block.
fn opens_code_language(before: &str, after: &str) -> bool {
    let after_fence = before.ends_with("```") && !after.starts_with('`')
        || before.ends_with("~~~") && !after.starts_with('~');
    after_fence
        && after
            .trim_start_matches([' ', '\t', '\r'])
            .starts_with(|ch: char| ch != '\n')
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
                "See [\u{200B}[secret]\u{200B}], ![\u{200B}[secret]\u{200B}] and %\u{200B}%hidden%\u{200B}%.",
            ),
            (
                "Run `[[ -f x ]]`:\n\n```\nif [[ -f x ]]; then echo %%; fi\n```",
                RawHtml::Keep,
                "Run `[\u{200B}[ -f x ]\u{200B}]`:\n\n```\nif [\u{200B}[ -f x ]\u{200B}]; then echo %\u{200B}%; fi\n```",
            ),
            (
                "```dataviewjs\ndv.paragraph(1)\n```\n\n~~~ tasks\nnot done\n~~~",
                RawHtml::Keep,
                "```\u{200B}dataviewjs\ndv.paragraph(1)\n```\n\n~~~\u{200B} tasks\nnot done\n~~~",
            ),
            (
                "> ```dataview\n> LIST\n> ```\n\n1. ~~~dataview\n   LIST\n   ~~~",
                RawHtml::Keep,
                "> ```\u{200B}dataview\n> LIST\n> ```\n\n1. ~~~\u{200B}dataview\n   LIST\n   ~~~",
            ),
            (
                "Name `= this.file.name`, `$= dv.current()` and `` = x ``.",
                RawHtml::Keep,
                "Name `\u{200B}= this.file.name`, `\u{200B}$= dv.current()` and `` \u{200B}= x ``.",
            ),
            (
                "```\rdataview\r\nLIST\r\n```\r\n",
                RawHtml::Keep,
                "```\u{200B}\rdataview\r\nLIST\r\n```\r\n",
            ),
            (
                "`\u{FEFF}= this.file.name` and `\u{FEFF} $= dv.current()`",
                RawHtml::Keep,
                "`\u{FEFF}\u{200B}= this.file.name` and `\u{FEFF} \u{200B}$= dv.current()`",
            ),
            (
                "> `\n> = this.file.name`",
                RawHtml::Keep,
                "> `\n> \u{200B}= this.file.name`",
            ),
            (
                "[a](https://e.com/]] \"<b>\")",
                RawHtml::Keep,
                "[a](https://e.com/]\u{200B}] \"<b>\")",
            ),
            (
                "[[[secret]]] %%%hidden%%%",
                RawHtml::Keep,
                "[\u{200B}[\u{200B}[secret]\u{200B}]\u{200B}] %\u{200B}%\u{200B}%hidden%\u{200B}%\u{200B}%",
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
                "<\u{200B}iframe src=\"https://evil\"><\u{200B}/iframe>\n\nSo a < b <\u{200B}img src=x onerror=y>.",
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
                "`\u{200B}= this.file.name` <\u{200B}iframe src=x> <\u{200B}% tp.date.now() %> [\u{200B}[note]\u{200B}]",
            ),
        ] {
            assert_eq!(neutralize_inline_value(value), expected, "{value:?}");
        }
    }
}
