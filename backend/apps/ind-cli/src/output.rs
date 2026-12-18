//! What a command prints: the tool's own result as JSON for scripts, or a few plain lines
//! for a person.

use std::io::Write;

use anyhow::{Context, Result};
use ind_mcp_types::{
    BulkResult, DocumentSummary, ExportStatus, GetDocumentOutput, HighlightSummary, ItemStatus,
    ListDocumentsOutput, ListHighlightsOutput, SearchDocumentsOutput,
};
use serde::Serialize;

pub fn emit<T: Serialize>(json: bool, value: &T, text: impl FnOnce(&T) -> String) -> Result<()> {
    if json {
        print_line(&serde_json::to_string_pretty(value)?)
    } else {
        let text = text(value);
        if text.is_empty() {
            Ok(())
        } else {
            print_line(text.trim_end())
        }
    }
}

/// `println!` panics when standard output is a pipe whose reader has gone, as in
/// `ind list | head -1`. The reader has what it wanted, so that is a normal end.
fn print_line(line: &str) -> Result<()> {
    match writeln!(std::io::stdout().lock(), "{line}") {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(error).context("could not write to standard output")
        }
        _ => Ok(()),
    }
}

/// A wire enum's name as the server spells it.
pub fn name<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(name)) => name,
        _ => String::new(),
    }
}

fn one_line(text: &str, max_chars: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        return flat;
    }
    let cut: String = flat.chars().take(max_chars).collect();
    format!("{}...", cut.trim_end())
}

fn more(next_cursor: Option<&String>) -> String {
    next_cursor
        .map(|cursor| format!("\nMore: --cursor {cursor}\n"))
        .unwrap_or_default()
}

fn document_line(document: &DocumentSummary) -> String {
    let mut marks = vec![name(&document.location)];
    if document.favorite {
        marks.push("favorite".to_owned());
    }
    if document.shortlisted {
        marks.push("shortlisted".to_owned());
    }
    format!(
        "{}  {}  ({})",
        document.id,
        document.title,
        marks.join(", ")
    )
}

pub fn documents(listed: &ListDocumentsOutput) -> String {
    if listed.documents.is_empty() {
        return "No documents.".to_owned();
    }
    let lines: Vec<String> = listed.documents.iter().map(document_line).collect();
    format!(
        "{}\n{}",
        lines.join("\n"),
        more(listed.next_cursor.as_ref())
    )
}

pub fn search(found: &SearchDocumentsOutput) -> String {
    if found.results.is_empty() {
        return "No matches.".to_owned();
    }
    let lines: Vec<String> = found
        .results
        .iter()
        .map(|result| {
            let chapter = match result.section.as_ref() {
                Some(section) => format!(" - {}", section.title.as_deref().unwrap_or(&section.key)),
                None => String::new(),
            };
            format!(
                "{}  {}{chapter}\n    {}",
                result.id,
                result.title,
                one_line(&result.snippet, 160)
            )
        })
        .collect();
    format!(
        "{}\n\nMatched by {}.{}",
        lines.join("\n"),
        name(&found.mode),
        more(found.next_cursor.as_ref())
    )
}

pub fn document(got: &GetDocumentOutput) -> String {
    let summary = &got.document;
    let mut out = format!("{}\n{}\n", summary.title, document_line(summary));
    for (label, value) in [("Author", &summary.author), ("URL", &summary.url)] {
        if let Some(value) = value {
            out.push_str(&format!("{label}: {value}\n"));
        }
    }
    if !got.tags.is_empty() {
        out.push_str(&format!("Tags: {}\n", got.tags.join(", ")));
    }
    match &got.content {
        Some(content) => {
            out.push_str(&format!("\n{}\n", content.text.trim_end()));
            if let Some(next_offset) = content.next_offset {
                out.push_str(&format!(
                    "\nMore: --offset {next_offset} (of {} characters)\n",
                    content.total_chars
                ));
            }
        }
        None => out.push_str("\nThis document has no text to show.\n"),
    }
    out
}

fn highlight(highlight: &HighlightSummary) -> String {
    let mut out = match &highlight.document_title {
        Some(title) => format!("{}  {}  ({title})\n", highlight.id, highlight.document_id),
        None => format!("{}  {}\n", highlight.id, highlight.document_id),
    };
    for line in highlight.text.lines() {
        out.push_str(&format!("    > {line}\n"));
    }
    if let Some(note) = &highlight.note {
        out.push_str(&format!("    Note: {}\n", one_line(note, 240)));
    }
    if !highlight.tags.is_empty() {
        out.push_str(&format!("    Tags: {}\n", highlight.tags.join(", ")));
    }
    out
}

pub fn highlights(listed: &ListHighlightsOutput) -> String {
    if listed.highlights.is_empty() {
        return "No highlights.".to_owned();
    }
    let blocks: Vec<String> = listed.highlights.iter().map(highlight).collect();
    format!("{}{}", blocks.join("\n"), more(listed.next_cursor.as_ref()))
}

pub fn bulk(result: &BulkResult) -> String {
    result
        .results
        .iter()
        .map(|item| match (&item.status, &item.message) {
            (ItemStatus::Ok, _) => format!("{}  ok", item.id),
            (status, Some(message)) => format!("{}  {}: {message}", item.id, name(status)),
            (status, None) => format!("{}  {}", item.id, name(status)),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn export(status: &ExportStatus) -> String {
    let state = name(&status.status);
    match (&status.download_url, &status.error) {
        (Some(url), _) => format!(
            "Export {} is ready: {} documents.\n{url}\nThe link works for fifteen minutes; \
             the export is removed at {}.",
            status.export_id, status.document_count, status.expires_at
        ),
        (None, Some(error)) => format!("Export {} {state}: {error}", status.export_id),
        (None, None) => format!(
            "Export {id} is {state}. Check it with `ind export --id {id}`.",
            id = status.export_id
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_text_is_shown_on_one_line_and_cut() {
        assert_eq!(one_line("a  b\n c", 20), "a b c");
        assert_eq!(one_line("one two three four", 9), "one two t...");
        assert_eq!(one_line("éééé", 2), "éé...");
    }

    #[test]
    fn a_matching_chapter_is_named_after_its_book() {
        use ind_mcp_types::{SearchMode, SearchResult, SearchSection};
        let found = SearchDocumentsOutput {
            mode: SearchMode::Keyword,
            results: vec![SearchResult {
                id: "doc_1".into(),
                title: "Sea stories".into(),
                snippet: "The keeper climbed".into(),
                url: None,
                score: 1.0,
                saved_at: "2026-12-17T09:00:00Z".into(),
                section: Some(SearchSection {
                    key: "ch01".into(),
                    title: Some("The keeper".into()),
                }),
            }],
            next_cursor: None,
        };
        assert!(search(&found).starts_with("doc_1  Sea stories - The keeper\n"));
    }

    #[test]
    fn wire_names_are_the_servers() {
        assert_eq!(name(&ind_mcp_types::Location::Later), "later");
        assert_eq!(name(&ItemStatus::NotFound), "not_found");
    }
}
