//! One saved document as a Markdown file: YAML front matter, the document's text, the
//! reader's note on it, then its highlights. Plain Markdown, so the file reads the same in
//! any editor.

use std::fmt::Write;

use chrono::{DateTime, SecondsFormat, Utc};
use ind_domain::{Document, LibraryEntry};

pub struct ExportedDocument<'a> {
    pub document: &'a Document,
    pub entry: &'a LibraryEntry,
    pub tags: Vec<String>,
    /// The document's text, as Markdown where the document has it and as plain text
    /// otherwise; `None` for a document that has none to offer.
    pub body: Option<String>,
    /// The reader's own note on the document.
    pub note: Option<String>,
    pub highlights: Vec<ExportedHighlight>,
}

pub struct ExportedHighlight {
    pub text: String,
    pub note: Option<String>,
    pub color: String,
    pub tags: Vec<String>,
    pub created_at: DateTime<Utc>,
}

/// JSON strings and arrays are valid YAML, and unlike a bare YAML scalar they need no
/// knowledge of which characters a title happens to contain.
fn quoted<T: serde::Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
}

fn timestamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(SecondsFormat::Secs, true)
}

pub fn render(exported: &ExportedDocument<'_>) -> String {
    let document = exported.document;
    let entry = exported.entry;
    let mut out = String::from("---\n");

    // Writing to a String cannot fail.
    let _ = writeln!(out, "id: {}", quoted(&document.id.to_string()));
    let _ = writeln!(out, "title: {}", quoted(&document.title));
    for (key, value) in [
        ("author", document.author.as_deref()),
        ("url", document.canonical_url.as_deref()),
    ] {
        if let Some(value) = value {
            let _ = writeln!(out, "{key}: {}", quoted(value));
        }
    }
    let _ = writeln!(out, "kind: {}", document.document_type);
    let _ = writeln!(out, "location: {}", entry.triage_state);
    let _ = writeln!(out, "favorite: {}", entry.is_favorite);
    let _ = writeln!(out, "shortlisted: {}", entry.is_shortlisted);
    let _ = writeln!(out, "saved_at: {}", timestamp(entry.saved_at));
    if let Some(published_at) = document.published_at {
        let _ = writeln!(out, "published_at: {}", timestamp(published_at));
    }
    let _ = writeln!(out, "tags: {}", quoted(&exported.tags));
    out.push_str("---\n\n");

    let heading = format!("# {}", document.title.trim());
    let body = exported.body.as_deref().map(str::trim).unwrap_or_default();
    // Readable text often opens with the title as its own heading; one is enough.
    if body.lines().next().map(str::trim) != Some(heading.as_str()) {
        out.push_str(&heading);
        out.push_str("\n\n");
    }
    if !body.is_empty() {
        out.push_str(body);
        out.push_str("\n\n");
    }

    if let Some(note) = exported.note.as_deref().map(str::trim)
        && !note.is_empty()
    {
        out.push_str("## Note\n\n");
        out.push_str(note);
        out.push_str("\n\n");
    }

    if !exported.highlights.is_empty() {
        out.push_str("## Highlights\n\n");
        for highlight in &exported.highlights {
            for line in highlight.text.trim().lines() {
                let _ = writeln!(out, "> {line}");
            }
            out.push('\n');
            if let Some(note) = highlight.note.as_deref().map(str::trim)
                && !note.is_empty()
            {
                let _ = writeln!(out, "Note: {note}\n");
            }
            let mut details = vec![highlight.color.clone(), timestamp(highlight.created_at)];
            if !highlight.tags.is_empty() {
                details.push(format!("tags: {}", highlight.tags.join(", ")));
            }
            let _ = writeln!(out, "*{}*\n", details.join(" · "));
        }
    }

    let trimmed = out.trim_end().len();
    out.truncate(trimmed);
    out.push('\n');
    out
}

/// A file name for the document that every common file system accepts. Uniqueness within
/// an export is the caller's concern.
pub fn file_stem(title: &str) -> String {
    const MAX_CHARS: usize = 80;
    let cleaned: String = title
        .chars()
        .map(|ch| match ch {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            ch if ch.is_control() => ' ',
            ch => ch,
        })
        .collect();
    let stem: String = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(MAX_CHARS)
        .collect();
    // A leading dot hides the file, a trailing one is dropped by Windows.
    let stem = stem.trim_matches(|ch: char| ch == '.' || ch.is_whitespace());
    if stem.is_empty() {
        "Untitled".to_owned()
    } else {
        stem.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use ind_domain::{
        ContentSource, DocumentId, DocumentType, LibraryEntryId, TriageState, UserId,
    };

    use super::*;

    fn at(hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 3, 4, hour, 0, 0).unwrap()
    }

    fn document(title: &str) -> (Document, LibraryEntry) {
        let user_id = UserId::new();
        let document = Document {
            id: DocumentId::new(),
            user_id,
            document_type: DocumentType::Article,
            canonical_url: Some("https://example.com/a?b=1".into()),
            original_url: None,
            content_hash: None,
            title: title.into(),
            author: Some("Ada \"the first\" Lovelace".into()),
            excerpt: None,
            published_at: None,
            language: None,
            domain: None,
            lead_image_url: None,
            thumbnail_url: None,
            word_count: None,
            reading_time_minutes: None,
            created_at: at(1),
            updated_at: at(1),
        };
        let entry = LibraryEntry {
            id: LibraryEntryId::new(),
            user_id,
            document_id: document.id,
            saved_at: at(2),
            triage_state: TriageState::Later,
            is_favorite: true,
            is_shortlisted: false,
            deleted_at: None,
            source: ContentSource::Api,
            source_delivery_id: None,
            created_at: at(2),
            updated_at: at(2),
        };
        (document, entry)
    }

    #[test]
    fn a_document_is_front_matter_then_text_then_highlights() {
        let (document, entry) = document("Notes: on \"engines\"");
        let rendered = render(&ExportedDocument {
            document: &document,
            entry: &entry,
            tags: vec!["history".into(), "a: b".into()],
            body: Some("First paragraph.\n\nSecond.".into()),
            note: Some("Read this twice.".into()),
            highlights: vec![ExportedHighlight {
                text: "line one\nline two".into(),
                note: Some("worth keeping".into()),
                color: "yellow".into(),
                tags: vec!["quote".into()],
                created_at: at(3),
            }],
        });

        let expected = format!(
            "---\n\
             id: \"{id}\"\n\
             title: \"Notes: on \\\"engines\\\"\"\n\
             author: \"Ada \\\"the first\\\" Lovelace\"\n\
             url: \"https://example.com/a?b=1\"\n\
             kind: article\n\
             location: later\n\
             favorite: true\n\
             shortlisted: false\n\
             saved_at: 2026-03-04T02:00:00Z\n\
             tags: [\"history\",\"a: b\"]\n\
             ---\n\n\
             # Notes: on \"engines\"\n\n\
             First paragraph.\n\nSecond.\n\n\
             ## Note\n\n\
             Read this twice.\n\n\
             ## Highlights\n\n\
             > line one\n> line two\n\n\
             Note: worth keeping\n\n\
             *yellow · 2026-03-04T03:00:00Z · tags: quote*\n",
            id = document.id
        );
        assert_eq!(rendered, expected);
    }

    #[test]
    fn a_document_without_text_or_highlights_is_still_a_file() {
        let (document, entry) = document("Bare");
        let rendered = render(&ExportedDocument {
            document: &document,
            entry: &entry,
            tags: Vec::new(),
            body: None,
            note: None,
            highlights: Vec::new(),
        });
        assert!(
            rendered.ends_with("tags: []\n---\n\n# Bare\n"),
            "{rendered}"
        );

        let titled = render(&ExportedDocument {
            document: &document,
            entry: &entry,
            tags: Vec::new(),
            body: Some("# Bare\n\nText.".into()),
            note: None,
            highlights: Vec::new(),
        });
        assert_eq!(titled.matches("# Bare").count(), 1, "{titled}");
    }

    #[test]
    fn file_names_survive_every_common_file_system() {
        for (title, stem) in [
            ("A/B: what? \"yes\" <no>|*", "A B what yes no"),
            ("  spaced\tout\n title ", "spaced out title"),
            ("...hidden.", "hidden"),
            ("", "Untitled"),
            ("///", "Untitled"),
        ] {
            assert_eq!(file_stem(title), stem, "{title:?}");
        }
        assert_eq!(file_stem(&"é".repeat(200)).chars().count(), 80);
    }
}
