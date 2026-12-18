//! The text a reader shows for stored HTML, as the web and mobile readers index it to
//! place highlights: every text node under the article body joined as it is, with nothing
//! trimmed and nothing put between elements.

use scraper::{Html, Node};

/// Text nodes in document order, joined raw. `breaks` holds the byte offsets in `text`
/// where a reader sees words part although no character says so: the edges of a block
/// such as a paragraph or table cell, and line breaks. `cells` holds those of them that
/// only part two cells of one table row, which a browser's selection parts with a tab
/// where it parts the others with a line break.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReaderText {
    pub text: String,
    pub breaks: Vec<usize>,
    pub cells: Vec<usize>,
}

/// The reader text of HTML that is inserted into the reader's body element.
///
/// The HTML is parsed as a fragment, the way `innerHTML` parses it, so whitespace before
/// the first element is kept as the browser keeps it. Script and `noscript` content is
/// left out because the web reader's sanitiser removes those elements with their
/// content; template content is left out because it is never part of the rendered tree.
pub fn reader_text(html: &str) -> ReaderText {
    let fragment = Html::parse_fragment(html);
    let mut out = ReaderText::default();
    // Walked with an explicit stack: stored HTML comes from arbitrary pages, and nesting
    // deep enough to overflow a recursive walk is cheap to write. A step is a node to
    // read, or the end of a block with whether that block is a table cell.
    let mut stack: Vec<_> = fragment.root_element().children().rev().map(Ok).collect();
    while let Some(step) = stack.pop() {
        let node = match step {
            Ok(node) => node,
            Err(cell) => {
                out.mark_break(cell);
                continue;
            }
        };
        match node.value() {
            Node::Text(text) => out.text.push_str(text),
            Node::Element(element) => {
                let name = element.name();
                if matches!(name, "script" | "noscript" | "template") {
                    continue;
                }
                if name == "br" {
                    out.mark_break(false);
                } else if is_block(name) {
                    let cell = matches!(name, "td" | "th");
                    out.mark_break(cell);
                    stack.push(Err(cell));
                }
                stack.extend(node.children().rev().map(Ok));
            }
            _ => {}
        }
    }
    out
}

impl ReaderText {
    /// The text from byte `from` to byte `to` as a browser's selection of it reads: with a
    /// line break where the reader parts the text and no whitespace shows it, or a tab
    /// between two cells of one table row.
    pub fn selected(&self, from: usize, to: usize) -> String {
        let text = self.text.as_str();
        let mut out = String::with_capacity(to.saturating_sub(from) + 8);
        let mut copied = from;
        let first = self.breaks.partition_point(|&at| at <= from);
        for &at in self.breaks[first..].iter().take_while(|&&at| at < to) {
            let parted = |side: Option<char>| side.is_none_or(char::is_whitespace);
            if parted(text[..at].chars().next_back()) || parted(text[at..].chars().next()) {
                continue;
            }
            out.push_str(&text[copied..at]);
            out.push(if self.cells.binary_search(&at).is_ok() {
                '\t'
            } else {
                '\n'
            });
            copied = at;
        }
        out.push_str(&text[copied..to]);
        out
    }

    /// Marks a block edge here. It parts cells only while every edge here is a cell's: a
    /// row's or the table's edge at the same place makes it a line break.
    fn mark_break(&mut self, cell: bool) {
        let at = self.text.len();
        if self.breaks.last() != Some(&at) {
            self.breaks.push(at);
            if cell {
                self.cells.push(at);
            }
        } else if !cell && self.cells.last() == Some(&at) {
            self.cells.pop();
        }
    }
}

/// Elements whose edges part words. The web reader reads the same list from
/// `shared/block-elements.json`, which a test holds equal to this one.
const BLOCK_ELEMENTS: [&str; 40] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "caption",
    "dd",
    "details",
    "dialog",
    "div",
    "dl",
    "dt",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "li",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul",
];

fn is_block(name: &str) -> bool {
    BLOCK_ELEMENTS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::BLOCK_ELEMENTS;

    #[test]
    fn the_web_reader_parts_words_at_the_same_elements() {
        let shared: Vec<String> =
            serde_json::from_str(include_str!("../../../../shared/block-elements.json")).unwrap();
        assert_eq!(shared, BLOCK_ELEMENTS);
    }
}
