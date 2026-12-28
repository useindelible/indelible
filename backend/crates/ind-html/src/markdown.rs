use htmd::HtmlToMarkdown;
use htmd::element_handler::{Context, Element, HandlerResult, Handlers};
use htmd::node::Node;
use htmd::options::Options;
use lol_html::html_content::ContentType;
use lol_html::{RewriteStrSettings, doc_text, element, rewrite_str};
use url::Url;

use crate::reader_allowlist::YOUTUBE_EMBED_PREFIXES;

const INLINE_CONTAINERS: [&str; 17] = [
    "h1", "h2", "h3", "h4", "h5", "h6", "td", "th", "a", "b", "strong", "i", "em", "s", "del",
    "sub", "sup",
];

/// Relative link and image addresses are resolved against `base_url`, the page's address.
pub fn html_to_markdown(html: &str, base_url: Option<&str>) -> String {
    let base = base_url
        .and_then(|url| Url::parse(url).ok())
        .filter(|url| matches!(url.scheme(), "http" | "https"));
    HtmlToMarkdown::builder()
        .options(Options {
            ul_bullet_spacing: 1,
            ol_number_spacing: 1,
            ..Options::default()
        })
        .skip_tags(vec!["head"])
        .add_handler(vec!["pre"], code_block)
        .add_handler(vec!["code"], inline_code)
        .add_handler(vec!["span"], transparent)
        .add_handler(vec!["sub", "sup", "s", "del"], inline_html)
        .add_handler(vec!["iframe"], video_link)
        .add_handler(vec!["table"], table)
        .build()
        .convert(prepared(html, base.as_ref()))
        .unwrap_or_default()
}

fn prepared(html: &str, base: Option<&Url>) -> String {
    let settings = RewriteStrSettings::new()
        .append_element_content_handler(element!("a, img", |el| {
            let name = if el.tag_name() == "a" { "href" } else { "src" };
            if let Some(base) = base
                && let Some(raw) = el.get_attribute(name)
                && !raw.is_empty()
                && !raw.starts_with('#')
                && Url::parse(&raw).is_err()
                && let Ok(resolved) = base.join(&raw)
            {
                el.set_attribute(name, resolved.as_str())?;
            }
            Ok(())
        }))
        // `htmd` escapes a line marker only at the start of a text node, and `<` only by what
        // follows it in the same node. Empty comments split the text so that both always apply.
        .append_document_content_handler(doc_text!(|text| {
            let trimmed = text.as_str().trim_start();
            let spaces = &text.as_str()[..text.as_str().len() - trimmed.len()];
            let split = format!("{spaces}<!---->{}", trimmed.replace("&lt;", "&lt;<!---->"));
            text.replace(&split, ContentType::Html);
            Ok(())
        }));
    rewrite_str(html, settings).unwrap_or_else(|_| html.to_owned())
}

fn node_text(node: &Node<'_>) -> String {
    match node.text() {
        Some(text) => text.to_string(),
        None => node
            .children()
            .iter()
            .map(|child| node_text(&child))
            .collect(),
    }
}

fn is_inside(node: &Node<'_>, tags: &[&str]) -> bool {
    node.parent().is_some_and(|parent| {
        parent.tag_name().is_some_and(|tag| tags.contains(&tag)) || is_inside(&parent, tags)
    })
}

/// A fence opens no block inside a heading, a table cell or emphasis, and would leave the
/// code live there, so the code is escaped as text instead.
fn code_block(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    if is_inside(element.node, &INLINE_CONTAINERS) {
        return Some(handlers.walk_children(element.node, Context::INLINE));
    }
    let text = node_text(element.node);
    let longest_run = text.split(|ch| ch != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest_run.max(2) + 1);
    let code = text.trim_matches('\n');
    Some(format!("\n\n{fence}\n{code}\n{fence}\n\n").into())
}

/// Code holding a backtick needs longer delimiters, which merge with those of a code span
/// right beside it and let the code out, so it is escaped as text instead.
fn inline_code(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let text = node_text(element.node).replace(['\r', '\n'], " ");
    if text.contains('`') || text.contains("\\|") {
        return Some(handlers.walk_children(element.node, Context::INLINE));
    }
    let code = text.trim();
    (!code.is_empty()).then(|| format!("`{code}`").into())
}

/// `htmd` trims the line breaks around a block inside a `<span>`, joining a fence to the text.
fn transparent(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    Some(handlers.walk_children(element.node, element.context))
}

/// Kept on one line: a tag alone on its line opens an HTML block, where escapes do nothing.
fn inline_html(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let tag = element.tag;
    let content = handlers.walk_children_content(element.node, element.context);
    Some(format!("<{tag}>{}</{tag}>", content.replace('\n', " ")).into())
}

fn video_link(_: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let src = element.node.attr("src")?;
    let id = YOUTUBE_EMBED_PREFIXES
        .iter()
        .find_map(|prefix| src.strip_prefix(prefix))?
        .split(|ch: char| !ch.is_ascii_alphanumeric() && !matches!(ch, '-' | '_'))
        .next()?;
    let image = format!("![Embedded YouTube video](https://img.youtube.com/vi/{id}/0.jpg)");
    Some(format!("[{image}](https://www.youtube.com/watch?v={id})").into())
}

fn collect_rows(handlers: &dyn Handlers, node: &Node<'_>, rows: &mut Vec<Vec<String>>) {
    for child in node.children().iter() {
        match (child.tag_name(), rows.last_mut()) {
            (Some("td" | "th"), Some(row)) => {
                let cell = handlers.walk_children_content(&child, Context::INLINE);
                row.push(cell.trim().replace("  \n", " ").replace('|', "\\|"));
            }
            (Some("tr"), _) => {
                rows.push(Vec::new());
                collect_rows(handlers, &child, rows);
            }
            (Some("thead" | "tbody" | "tfoot"), _) => collect_rows(handlers, &child, rows),
            _ => {}
        }
    }
}

/// `htmd` flattens a table without header cells and drops the row labels of one that has them.
/// Here the first row is the header, and only a table that lays out a page is flattened.
fn table(handlers: &dyn Handlers, element: &Element) -> Option<HandlerResult> {
    let mut rows = Vec::new();
    if !is_inside(element.node, &["td", "th"]) {
        collect_rows(handlers, element.node, &mut rows);
    }
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let has_header = element
        .node
        .find(|node| node.tag_name() == Some("th") && !is_inside(node, &["td", "th"]))
        .is_some();
    let is_data =
        rows.len() > 1 && columns > 1 && !rows.iter().flatten().any(|cell| cell.contains('\n'));
    if columns == 0 || !has_header && !is_data {
        return handlers.fallback(element);
    }
    let mut table = String::from("\n\n");
    for child in element
        .node
        .children()
        .iter()
        .filter(|child| child.tag_name() == Some("caption"))
    {
        table += &format!(
            "{}\n\n",
            handlers
                .walk_children_content(&child, Context::INLINE)
                .trim()
        );
    }
    for (index, mut row) in rows.into_iter().enumerate() {
        row.resize(columns, String::new());
        table += &format!("| {} |\n", row.join(" | ").replace('\n', " "));
        if index == 0 {
            table += &format!("|{}\n", " --- |".repeat(columns));
        }
    }
    Some(table.into())
}
