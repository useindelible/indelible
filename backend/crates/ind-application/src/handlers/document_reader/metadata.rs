use chrono::Utc;
use ind_domain::{Document, DocumentId, DomainError, UserId};

use super::DocumentReaderService;
use crate::error::AppError;
use crate::repos::document::DocumentMetadataEdit;
use crate::repos::event::MutationSideEffects;
use crate::repos::lifecycle_outbox::search_reindex_document_outbox;

const MAX_TITLE_CHARS: usize = 500;
const MAX_AUTHOR_CHARS: usize = 200;

impl DocumentReaderService {
    pub async fn edit_metadata(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        edit: DocumentMetadataEdit,
    ) -> Result<Document, AppError> {
        let edit = edit.normalized()?;
        // Title and author are both indexed, so the change has to reach search.
        let effects = MutationSideEffects::with_outbox(search_reindex_document_outbox(
            document_id,
            Utc::now(),
        ));
        self.document_repo
            .edit_metadata(user_id, document_id, edit, effects)
            .await
    }
}

impl DocumentMetadataEdit {
    /// Trims both fields. A blank title is refused; a blank author clears the author.
    ///
    /// Public so that a caller with other writes to make first can refuse a bad edit
    /// before any of them is committed.
    pub fn normalized(self) -> Result<Self, AppError> {
        let edit = self;
        if edit.title.is_none() && edit.author.is_none() {
            return Err(invalid("document", "give a title or an author to change"));
        }
        let title = edit
            .title
            .map(|title| {
                let title = title.trim().to_owned();
                match title.chars().count() {
                    0 => Err(invalid("title", "must not be blank")),
                    count if count > MAX_TITLE_CHARS => Err(invalid(
                        "title",
                        &format!("at most {MAX_TITLE_CHARS} characters"),
                    )),
                    _ => Ok(title),
                }
            })
            .transpose()?;
        let author = edit
            .author
            .map(|author| {
                let author = author.unwrap_or_default().trim().to_owned();
                match author.chars().count() {
                    0 => Ok(None),
                    count if count > MAX_AUTHOR_CHARS => Err(invalid(
                        "author",
                        &format!("at most {MAX_AUTHOR_CHARS} characters"),
                    )),
                    _ => Ok(Some(author)),
                }
            })
            .transpose()?;
        Ok(DocumentMetadataEdit { title, author })
    }
}

fn invalid(field: &str, message: &str) -> AppError {
    AppError::Domain(DomainError::Validation {
        field: field.into(),
        message: message.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(title: Option<&str>, author: Option<Option<&str>>) -> DocumentMetadataEdit {
        DocumentMetadataEdit {
            title: title.map(str::to_owned),
            author: author.map(|author| author.map(str::to_owned)),
        }
    }

    #[test]
    fn edits_are_trimmed_and_a_blank_author_clears_it() {
        assert_eq!(
            edit(Some("  A title "), Some(Some(" Ada ")))
                .normalized()
                .unwrap(),
            edit(Some("A title"), Some(Some("Ada")))
        );
        for blank in [Some(" "), None] {
            assert_eq!(
                edit(None, Some(blank)).normalized().unwrap(),
                edit(None, Some(None))
            );
        }
    }

    #[test]
    fn empty_blank_and_oversized_edits_are_refused() {
        let long_title = "t".repeat(MAX_TITLE_CHARS + 1);
        let long_author = "a".repeat(MAX_AUTHOR_CHARS + 1);
        for refused in [
            edit(None, None),
            edit(Some("  "), None),
            edit(Some(&long_title), None),
            edit(None, Some(Some(&long_author))),
        ] {
            assert!(refused.normalized().is_err());
        }
        let longest = "t".repeat(MAX_TITLE_CHARS);
        assert!(edit(Some(&longest), None).normalized().is_ok());
    }
}
