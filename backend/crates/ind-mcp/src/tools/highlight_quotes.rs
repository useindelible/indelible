use ind_application::passages::{QuoteLookup, QuotePlacement, QuoteSearch, comparable};
use ind_application::ports::CreateHighlightRequest;
use ind_application::{AppError, HighlightWithNote, TagChange};
use ind_domain::{
    DocumentId, DocumentType, DomainError, HighlightId, HighlightLocator, HighlightSourceLocator,
    UserId, normalize_tag_names,
};
use ind_mcp_types::{HighlightColor, HighlightDraft};

use super::highlight_writes::color_name;
use crate::server::McpServer;

const MAX_QUOTE_CHARS: usize = 10_000;
const BOOKMARK_COLOR: &str = "bookmark";

fn invalid(field: &str, message: impl Into<String>) -> AppError {
    AppError::Domain(DomainError::Validation {
        field: field.into(),
        message: message.into(),
    })
}

pub(super) struct Highlighted {
    pub(super) highlight_id: HighlightId,
    pub(super) document_id: DocumentId,
    pub(super) created: bool,
}

struct Checked {
    index: usize,
    quote: String,
    color: HighlightColor,
    note: Option<String>,
    tags: Option<Vec<String>>,
}

struct DocumentDrafts {
    document_id: DocumentId,
    document_type: DocumentType,
    drafts: Vec<Checked>,
}

impl McpServer {
    /// Outcomes are in the drafts' order. A highlight that already exists keeps the note it
    /// has, and tags are only ever added.
    pub(super) async fn highlight_quotes(
        &self,
        user_id: UserId,
        drafts: Vec<HighlightDraft>,
    ) -> Vec<Result<Highlighted, AppError>> {
        let mut outcomes: Vec<Option<Result<Highlighted, AppError>>> =
            drafts.iter().map(|_| None).collect();
        let mut documents: Vec<DocumentDrafts> = Vec::new();
        for (index, draft) in drafts.into_iter().enumerate() {
            match self.check(user_id, index, draft).await {
                Ok((document_id, document_type, checked)) => {
                    match documents
                        .iter_mut()
                        .find(|group| group.document_id == document_id)
                    {
                        Some(group) => group.drafts.push(checked),
                        None => documents.push(DocumentDrafts {
                            document_id,
                            document_type,
                            drafts: vec![checked],
                        }),
                    }
                }
                Err(error) => outcomes[index] = Some(Err(error)),
            }
        }
        for group in documents {
            for (index, outcome) in self.highlight_in_document(user_id, group).await {
                outcomes[index] = Some(outcome);
            }
        }
        outcomes
            .into_iter()
            .map(|outcome| {
                outcome.unwrap_or_else(|| {
                    Err(AppError::Domain(DomainError::InvariantViolation {
                        message: "a highlight draft was left without an outcome".into(),
                    }))
                })
            })
            .collect()
    }

    async fn check(
        &self,
        user_id: UserId,
        index: usize,
        draft: HighlightDraft,
    ) -> Result<(DocumentId, DocumentType, Checked), AppError> {
        let quote = draft.quote.trim();
        if quote.is_empty() {
            return Err(invalid("quote", "must not be blank"));
        }
        if quote.chars().count() > MAX_QUOTE_CHARS {
            return Err(invalid(
                "quote",
                format!("at most {MAX_QUOTE_CHARS} characters"),
            ));
        }
        let tags = draft.tags.map(normalize_tag_names).transpose()?;
        let document = self.bulk_item(user_id, &draft.document).await?.document;
        Ok((
            document.id,
            document.document_type,
            Checked {
                index,
                quote: quote.to_owned(),
                color: draft.color.unwrap_or(HighlightColor::Yellow),
                note: draft.note,
                tags,
            },
        ))
    }

    async fn highlight_in_document(
        &self,
        user_id: UserId,
        group: DocumentDrafts,
    ) -> Vec<(usize, Result<Highlighted, AppError>)> {
        let (lookups, existing) = match self.read_document(user_id, &group).await {
            Ok(read) => read,
            Err(error) => {
                return group
                    .drafts
                    .into_iter()
                    .map(|draft| (draft.index, Err(copy_of(&error))))
                    .collect();
            }
        };

        let mut outcomes = Vec::with_capacity(group.drafts.len());
        for (draft, lookup) in group.drafts.into_iter().zip(lookups) {
            let index = draft.index;
            let outcome = match placed(lookup, group.document_type) {
                Ok(placement) => {
                    self.highlight_placement(
                        user_id,
                        group.document_id,
                        draft,
                        placement,
                        &existing,
                    )
                    .await
                }
                Err(error) => Err(error),
            };
            outcomes.push((index, outcome));
        }
        outcomes
    }

    async fn read_document(
        &self,
        user_id: UserId,
        group: &DocumentDrafts,
    ) -> Result<(Vec<QuoteLookup>, Vec<HighlightWithNote>), AppError> {
        let quotes = group
            .drafts
            .iter()
            .map(|draft| draft.quote.clone())
            .collect();
        let lookups = match self
            .ports
            .content
            .find_quotes(user_id, group.document_id, quotes)
            .await?
        {
            QuoteSearch::Searched(lookups) => lookups,
            unreadable => return Err(unreadable_document(&unreadable)),
        };
        // A bookmark marks a place, whatever text it holds.
        let existing = self
            .ports
            .reader
            .list_highlights(user_id, group.document_id)
            .await?
            .into_iter()
            .filter(|item| item.highlight.color != BOOKMARK_COLOR)
            .collect();
        Ok((lookups, existing))
    }

    async fn highlight_placement(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        draft: Checked,
        placement: QuotePlacement,
        existing: &[HighlightWithNote],
    ) -> Result<Highlighted, AppError> {
        let (highlight_id, created, has_note) = match existing
            .iter()
            .find(|item| marks_same_passage(&item.highlight.text_content, &draft.quote, &placement))
        {
            Some(item) => {
                if item.highlight.locator.is_none() {
                    self.ports
                        .highlights
                        .place_unplaced_highlight(user_id, item.highlight.id, placement.locator)
                        .await?;
                }
                (item.highlight.id, false, item.note.is_some())
            }
            None => {
                self.highlight_passage(user_id, document_id, placement, draft.color)
                    .await?
            }
        };

        if let Some(note) = draft
            .note
            .filter(|note| !has_note && !note.trim().is_empty())
        {
            self.ports
                .highlights
                .upsert_note(user_id, highlight_id, note)
                .await?;
        }
        if let Some(tags) = draft.tags.filter(|tags| !tags.is_empty()) {
            self.ports
                .highlights
                .change_highlight_tags(user_id, highlight_id, tags, TagChange::Add)
                .await?;
        }
        Ok(Highlighted {
            highlight_id,
            document_id,
            created,
        })
    }

    /// The highlight's id, whether this call created it and whether it may have a note.
    async fn highlight_passage(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        placement: QuotePlacement,
        color: HighlightColor,
    ) -> Result<(HighlightId, bool, bool), AppError> {
        let highlight_id =
            HighlightId::for_passage(user_id, document_id, &comparable(&placement.text));
        let has_context =
            !(placement.prefix.trim().is_empty() && placement.suffix.trim().is_empty());
        let request = CreateHighlightRequest {
            requested_id: Some(highlight_id),
            color: color_name(color).to_owned(),
            text_content: placement.text,
            locator: Some(placement.locator),
            source_locator: has_context.then_some(HighlightSourceLocator::TextQuote {
                prefix: Some(placement.prefix),
                suffix: Some(placement.suffix),
            }),
        };
        match self
            .ports
            .reader
            .create_highlight(user_id, document_id, request)
            .await
        {
            Ok(creation) => Ok((creation.highlight.id, creation.created, false)),
            // A request for the same passage in another colour got there first. Whether it
            // has a note is unknown, so none is written.
            Err(AppError::Domain(DomainError::Conflict { .. })) => Ok((highlight_id, false, true)),
            Err(error) => Err(error),
        }
    }
}

/// The passage occurs once in the document, so a highlight of the same words marks it.
fn marks_same_passage(held: &str, quote: &str, placement: &QuotePlacement) -> bool {
    // The document's text runs two blocks together where a quote or a selection parts them.
    let passage = [comparable(quote), comparable(&placement.text)];
    // A PDF's text joins a word hyphenated across lines, and a selection does not.
    let in_pdf = matches!(placement.locator, HighlightLocator::Pdf { .. });
    passage.contains(&comparable(held))
        || (in_pdf && passage.contains(&comparable(&held.replace("-\n", ""))))
}

fn placed(lookup: QuoteLookup, document_type: DocumentType) -> Result<QuotePlacement, AppError> {
    let (section, within) = match document_type {
        DocumentType::Book => ("chapter", "in"),
        DocumentType::Pdf => ("page", "on"),
        _ => ("section", "in"),
    };
    match lookup {
        QuoteLookup::Placed(placement) => Ok(placement),
        QuoteLookup::Missing => Err(invalid(
            "quote",
            "the quote is not in the document; quote the passage word for word as get_document shows it",
        )),
        QuoteLookup::Repeated(count) => Err(invalid(
            "quote",
            format!(
                "the quote occurs {count} times in the document; quote more of the passage so it is unique"
            ),
        )),
        QuoteLookup::Straddles => Err(invalid(
            "quote",
            format!(
                "the quote runs from one {section} into the next, and a highlight has to lie {within} one {section}; quote the part {within} one {section}, and the rest as a second quote"
            ),
        )),
        QuoteLookup::Unplaceable => Err(invalid(
            "quote",
            format!(
                "the quote was found, but where it lies on the {section} could not be worked out; quote a shorter passage from it"
            ),
        )),
    }
}

fn copy_of(error: &AppError) -> AppError {
    match error {
        AppError::Domain(DomainError::Validation { field, message }) => {
            invalid(field, message.clone())
        }
        AppError::Domain(DomainError::NotFound { entity, id }) => {
            AppError::Domain(DomainError::NotFound {
                entity,
                id: id.clone(),
            })
        }
        other => AppError::ExternalService {
            service: "document reader".into(),
            message: other.to_string(),
        },
    }
}

fn unreadable_document(search: &QuoteSearch) -> AppError {
    let message = match search {
        QuoteSearch::Preparing => "the document is still being prepared; try again in a minute",
        QuoteSearch::TooSlow => "the document took too long to read; try again in a minute",
        QuoteSearch::NoText | QuoteSearch::Searched(_) => {
            "the document has no readable text, as with a scanned PDF, so nothing in it can be highlighted by quote"
        }
    };
    invalid("document", message)
}
