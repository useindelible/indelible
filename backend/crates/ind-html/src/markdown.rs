//! HTML to Markdown for readers outside the reader view: exports and models.
//!
//! `html2md` copies text and attribute values into the Markdown as they are, so article
//! text could turn into Markdown or HTML of its own: a line of backticks opening a code
//! block, a `<pre>` closing its fence early, a link address ending the link and
//! starting an HTML tag. The document is adjusted before conversion so that what the
//! article says only ever comes out as text.

use std::collections::HashMap;

use html2md::{Handle, NodeData, StructuredPrinter, TagHandler, TagHandlerFactory};
use scraper::{ElementRef, Html, Node, Selector};
use url::Url;

/// Stand-ins for characters `html2md` does not escape in prose, swapped for their Markdown
/// escapes after conversion. Private-use characters never mean anything in a page, so any
/// already there are replaced before conversion.
const PROSE_BACKTICK: char = '\u{E000}';
const PROSE_ENTITY_AMPERSAND: char = '\u{E001}';

/// `base_url` is the page the HTML came from; relative link and image addresses are
/// resolved against it so they still lead somewhere outside the reader.
pub fn html_to_markdown(html: &str, base_url: Option<&str>) -> String {
    let base = base_url
        .and_then(|url| Url::parse(url).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https"));
    let fragment = prepared_body_fragment(html, base.as_ref());
    html2md::parse_html_custom(&fragment, &tag_handlers())
        .trim()
        .replace(PROSE_BACKTICK, "\\`")
        .replace(PROSE_ENTITY_AMPERSAND, "\\&")
}

fn prepared_body_fragment(html: &str, base: Option<&Url>) -> String {
    let mut document = Html::parse_document(html);
    let node_ids = document
        .tree
        .root()
        .descendants()
        .map(|node| node.id())
        .collect::<Vec<_>>();
    for id in node_ids {
        let in_code = document.tree.get(id).is_some_and(|node| {
            node.ancestors()
                .filter_map(ElementRef::wrap)
                .any(|element| matches!(element.value().name(), "pre" | "code"))
        });
        let Some(mut node) = document.tree.get_mut(id) else {
            continue;
        };
        match node.value() {
            Node::Text(text) => {
                let cleaned = without_placeholders(&text.text);
                text.text = if in_code {
                    cleaned.into()
                } else {
                    prose_text(&cleaned).into()
                };
            }
            Node::Element(element) => {
                let name = element.name().to_owned();
                let has_geometry = ["width", "height", "align"]
                    .iter()
                    .any(|attr| element.attr(attr).is_some());
                element.attrs = element
                    .attrs
                    .iter()
                    .map(|(attr, value)| {
                        let value = attribute_value(&name, &attr.local, value, has_geometry, base);
                        (attr.clone(), value.into())
                    })
                    .collect();
            }
            _ => {}
        }
    }

    #[expect(
        clippy::expect_used,
        reason = "\"body\" is a constant, always-valid CSS selector"
    )]
    let body_selector = Selector::parse("body").expect("body selector is valid");
    document
        .select(&body_selector)
        .next()
        .map(|body| body.inner_html())
        .unwrap_or_else(|| document.html())
}

fn without_placeholders(text: &str) -> String {
    text.replace([PROSE_BACKTICK, PROSE_ENTITY_AMPERSAND], "\u{FFFD}")
}

/// A backtick in prose would open inline code or, at the start of a line, a code block;
/// an `&` that reads as an entity would be shown as the character it names.
fn prose_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for (index, ch) in text.char_indices() {
        match ch {
            '`' => out.push(PROSE_BACKTICK),
            '&' if reads_as_entity(&text[index + 1..]) => out.push(PROSE_ENTITY_AMPERSAND),
            _ => out.push(ch),
        }
    }
    out
}

fn reads_as_entity(after_ampersand: &str) -> bool {
    let name = after_ampersand.strip_prefix('#').unwrap_or(after_ampersand);
    let length = name.chars().take_while(char::is_ascii_alphanumeric).count();
    length > 0 && name[length..].starts_with(';')
}

/// `html2md` writes these values into the Markdown unescaped; an image with a size is
/// copied as HTML instead, which escapes its attributes itself.
fn attribute_value(
    element: &str,
    attr: &str,
    value: &str,
    has_geometry: bool,
    base: Option<&Url>,
) -> String {
    let value = without_placeholders(value);
    match (element, attr) {
        ("a", "href") => link_destination(&value, base),
        ("img", "src") => link_destination(&value, base),
        ("img", "alt") if !has_geometry => escape_markdown_chars(&value, "\\[]<>`"),
        ("img", "title") if !has_geometry => escape_markdown_chars(&value, "\\\""),
        ("details" | "summary", _) => escape_html_attribute(&value),
        _ => value,
    }
}

/// Resolves a relative address and percent-encodes what would end a Markdown link
/// destination early, so the rest of the address cannot be read as text or HTML.
/// Parentheses are left alone when they pair up, as in many encyclopedia addresses.
fn link_destination(raw: &str, base: Option<&Url>) -> String {
    let resolved = match base {
        Some(base) if !raw.is_empty() && !raw.starts_with('#') && Url::parse(raw).is_err() => base
            .join(raw)
            .map(String::from)
            .unwrap_or_else(|_| raw.to_owned()),
        _ => raw.to_owned(),
    };
    let encode_parentheses = !parentheses_pair_up(&resolved);
    let mut out = String::with_capacity(resolved.len());
    for ch in resolved.chars() {
        let breaks_destination = ch.is_whitespace()
            || ch.is_control()
            || matches!(ch, '<' | '>' | '"' | '`' | '\\')
            || (encode_parentheses && matches!(ch, '(' | ')'));
        if breaks_destination {
            let mut bytes = [0; 4];
            for byte in ch.encode_utf8(&mut bytes).bytes() {
                out.push_str(&format!("%{byte:02X}"));
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parentheses_pair_up(text: &str) -> bool {
    let mut depth = 0usize;
    for ch in text.chars() {
        match ch {
            '(' => depth += 1,
            ')' => match depth.checked_sub(1) {
                Some(next) => depth = next,
                None => return false,
            },
            _ => {}
        }
    }
    depth == 0
}

fn escape_markdown_chars(text: &str, escaped: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == '\n' || ch == '\r' {
            out.push(' ');
            continue;
        }
        if escaped.contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn escape_html_attribute(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct HandlerFactory(fn() -> Box<dyn TagHandler>);

impl TagHandlerFactory for HandlerFactory {
    fn instantiate(&self) -> Box<dyn TagHandler> {
        (self.0)()
    }
}

fn tag_handlers() -> HashMap<String, Box<dyn TagHandlerFactory>> {
    let mut handlers: HashMap<String, Box<dyn TagHandlerFactory>> = HashMap::new();
    handlers.insert(
        "pre".into(),
        Box::new(HandlerFactory(|| Box::<PreHandler>::default())),
    );
    handlers.insert(
        "code".into(),
        Box::new(HandlerFactory(|| Box::<InlineCodeHandler>::default())),
    );
    handlers.insert(
        "hr".into(),
        Box::new(HandlerFactory(|| Box::<RuleHandler>::default())),
    );
    handlers
}

fn node_text(node: &Handle) -> String {
    let mut text = String::new();
    if let NodeData::Text { contents } = &node.data {
        text.push_str(&contents.borrow());
    }
    for child in node.children.borrow().iter() {
        text.push_str(&node_text(child));
    }
    text
}

fn longest_backtick_run(text: &str) -> usize {
    text.split(|ch| ch != '`').map(str::len).max().unwrap_or(0)
}

/// A code block fenced with more backticks than any run in its text, so a fence inside
/// the code cannot close the block and let the rest out as Markdown.
#[derive(Default)]
struct PreHandler {
    fence: String,
}

impl TagHandler for PreHandler {
    fn handle(&mut self, tag: &Handle, printer: &mut StructuredPrinter) {
        self.fence = "`".repeat(longest_backtick_run(&node_text(tag)).max(2) + 1);
        printer.insert_newline();
        printer.append_str(&format!("\n{}\n", self.fence));
    }

    fn after_handle(&mut self, printer: &mut StructuredPrinter) {
        printer.append_str(&format!("\n{}\n", self.fence));
        printer.insert_newline();
    }
}

/// Inline code delimited by more backticks than any run in it, padded when it starts or
/// ends with one. Inside `<pre>` the block's fence already holds it.
#[derive(Default)]
struct InlineCodeHandler {
    open: String,
    close: String,
}

impl TagHandler for InlineCodeHandler {
    fn handle(&mut self, tag: &Handle, printer: &mut StructuredPrinter) {
        if printer
            .parent_chain
            .last()
            .is_some_and(|parent| parent == "pre")
        {
            return;
        }
        let text = node_text(tag);
        let delimiter = "`".repeat(longest_backtick_run(&text) + 1);
        let pad = if text.starts_with('`') || text.ends_with('`') {
            " "
        } else {
            ""
        };
        self.open = format!("{delimiter}{pad}");
        self.close = format!("{pad}{delimiter}");
        printer.append_str(&self.open);
    }

    fn after_handle(&mut self, printer: &mut StructuredPrinter) {
        printer.append_str(&self.close);
    }
}

/// A rule set off by blank lines: right after a line of text, `---` would turn that
/// text into a heading instead.
#[derive(Default)]
struct RuleHandler;

impl TagHandler for RuleHandler {
    fn handle(&mut self, _tag: &Handle, _printer: &mut StructuredPrinter) {}

    fn after_handle(&mut self, printer: &mut StructuredPrinter) {
        printer.append_str("\n\n---\n\n");
    }
}
