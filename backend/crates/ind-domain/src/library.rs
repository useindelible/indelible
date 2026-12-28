//! Library entry entities for the document/feed/library architecture.
//!
//! Source of truth: docs/document-feed-library-architecture.md (library_entries).
//! A `LibraryEntry` is one user's saved relationship to a `Document`.

use std::str::FromStr;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{
    ContentSource, Document, DocumentId, DomainError, FeedDeliveryId, LibraryEntryId, TriageState,
    UserId,
};

/// How a caller names a saved document: by the document itself or by their
/// library entry for it. Both ids appear in API responses, so callers hold
/// either one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DocumentRef {
    Document(DocumentId),
    Entry(LibraryEntryId),
}

impl FromStr for DocumentRef {
    type Err = DomainError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if let Ok(id) = value.parse::<DocumentId>() {
            return Ok(Self::Document(id));
        }
        if let Ok(id) = value.parse::<LibraryEntryId>() {
            return Ok(Self::Entry(id));
        }
        Err(DomainError::Validation {
            field: "document".into(),
            message: "expected a document id (doc_...) or a library id (lib_...)".into(),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntry {
    pub id: LibraryEntryId,
    pub user_id: UserId,
    pub document_id: DocumentId,
    pub saved_at: DateTime<Utc>,
    pub triage_state: TriageState,
    pub is_favorite: bool,
    pub is_shortlisted: bool,
    pub deleted_at: Option<DateTime<Utc>>,
    pub source: ContentSource,
    pub source_delivery_id: Option<FeedDeliveryId>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Library reads always join `documents` (AC #4): a saved entry always references a
/// live document, so the document is non-optional here.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryEntryWithDocument {
    pub entry: LibraryEntry,
    pub document: Document,
    /// Why readable-content ingestion terminally failed for this document;
    /// `None` for healthy, still-processing, or binary-upload documents.
    #[serde(default)]
    pub ingest_failure_reason: Option<String>,
    /// Reader progress for the owning user; every field is `None` until the document is opened.
    #[serde(default)]
    pub progress_percent: Option<i32>,
    #[serde(default)]
    pub max_progress_percent: Option<i32>,
    #[serde(default)]
    pub last_read_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub finished_at: Option<DateTime<Utc>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_ref_accepts_either_id_and_nothing_else() {
        let document = DocumentId::new();
        let entry = LibraryEntryId::new();

        assert_eq!(
            document.to_string().parse::<DocumentRef>().unwrap(),
            DocumentRef::Document(document)
        );
        assert_eq!(
            entry.to_string().parse::<DocumentRef>().unwrap(),
            DocumentRef::Entry(entry)
        );
        for invalid in [
            "",
            "doc_",
            "tag_0190b6c5-7c8d-7d5e-8f3a-1b2c3d4e5f60",
            "nonsense",
        ] {
            assert!(invalid.parse::<DocumentRef>().is_err(), "{invalid}");
        }
    }
}
