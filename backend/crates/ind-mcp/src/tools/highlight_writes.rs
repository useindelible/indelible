use ind_application::ports::{CreateHighlightRequest, QuotePresence};
use ind_application::{AppError, TagChange, comparable_text};
use ind_domain::{
    DocumentId, DomainError, HighlightId, HighlightSourceLocator, UserId, normalize_tag_names,
};
use ind_mcp_types::{
    CreateHighlightOutput, CreateHighlightsInput, CreateHighlightsOutput, CreatedHighlight,
    HighlightColor, HighlightDraft, ItemStatus, UpdateHighlightInput, UpdateHighlightOutput,
};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::check_bulk_size;
use super::highlights::highlight_id;
use crate::access::WriteAccess;
use crate::errors::{ToolError, item_result};
use crate::server::McpServer;

const MAX_QUOTE_CHARS: usize = 10_000;
const BOOKMARK_COLOR: &str = "bookmark";

fn color_name(color: HighlightColor) -> &'static str {
    match color {
        HighlightColor::Yellow => "yellow",
        HighlightColor::Blue => "blue",
        HighlightColor::Green => "green",
        HighlightColor::Pink => "pink",
        HighlightColor::Purple => "purple",
    }
}

fn invalid(field: &str, message: impl Into<String>) -> AppError {
    AppError::Domain(DomainError::Validation {
        field: field.into(),
        message: message.into(),
    })
}

struct Passage {
    text: String,
    prefix: String,
    suffix: String,
}

struct Highlighted {
    highlight_id: HighlightId,
    document_id: DocumentId,
    created: bool,
}

impl McpServer {
    /// Highlights the quoted passage, or finds the highlight the document already has of
    /// it, so that repeating a call never stacks a second highlight on the same words.
    ///
    /// A highlight that already exists keeps the note it has: the caller asked to
    /// highlight a passage, not to rewrite what someone wrote about it. Tags are only
    /// ever added.
    async fn highlight_quote(
        &self,
        user_id: UserId,
        draft: HighlightDraft,
    ) -> Result<Highlighted, AppError> {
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
        let document_id = self.bulk_item(user_id, &draft.document).await?.document.id;

        let wanted = comparable_text(quote);
        let existing = self
            .ports
            .reader
            .list_highlights(user_id, document_id)
            .await?
            .into_iter()
            // A bookmark is stored as a highlight of a whole page. It marks a place and is
            // never the highlight of a quoted passage, whatever text it holds.
            .find(|item| {
                item.highlight.color != BOOKMARK_COLOR
                    && comparable_text(&item.highlight.text_content) == wanted
            });
        let (highlight_id, created, has_note) = match existing {
            Some(found) => (found.highlight.id, false, found.note.is_some()),
            None => {
                let passage = self.quote_context(user_id, document_id, quote).await?;
                // The passage and the words around it are the anchor: the reader finds it
                // by its text when it renders the document, the way it re-places any
                // highlight whose offsets have gone stale. The stored text is the
                // document's own, since that is what the reader will be looking for.
                let highlight_id = HighlightId::for_passage(user_id, document_id, &wanted);
                let request = CreateHighlightRequest {
                    requested_id: Some(highlight_id),
                    color: color_name(draft.color.unwrap_or(HighlightColor::Yellow)).to_owned(),
                    text_content: passage.text,
                    locator: None,
                    source_locator: Some(HighlightSourceLocator::TextQuote {
                        prefix: Some(passage.prefix),
                        suffix: Some(passage.suffix),
                    }),
                };
                match self
                    .ports
                    .reader
                    .create_highlight(user_id, document_id, request)
                    .await
                {
                    Ok(creation) => (creation.highlight.id, creation.created, false),
                    // The id is derived from the passage, so it being taken with other
                    // content means a request for the same passage got there first with
                    // a different colour. That highlight is the one this call is about;
                    // whether it has a note is unknown, so none is written.
                    Err(AppError::Domain(DomainError::Conflict { .. })) => {
                        (highlight_id, false, true)
                    }
                    Err(error) => return Err(error),
                }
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
        if let Some(tags) = tags.filter(|tags| !tags.is_empty()) {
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

    /// The passage as the document has it, with the text just before and after it, once
    /// the quote is known to occur exactly once.
    async fn quote_context(
        &self,
        user_id: UserId,
        document_id: DocumentId,
        quote: &str,
    ) -> Result<Passage, AppError> {
        let presence = self
            .ports
            .content
            .find_quote(user_id, document_id, quote.to_owned())
            .await?;
        match presence {
            Some(QuotePresence::Unique {
                text,
                prefix,
                suffix,
            }) => Ok(Passage {
                text,
                prefix,
                suffix,
            }),
            Some(QuotePresence::Missing) => Err(invalid(
                "quote",
                "the quote is not in the document; quote the passage as it reads there",
            )),
            Some(QuotePresence::Repeated(count)) => Err(invalid(
                "quote",
                format!(
                    "the quote occurs {count} times in the document; quote more of the passage so it is unique"
                ),
            )),
            None => Err(invalid(
                "document",
                "the document has no readable text: either it is still being prepared, or no text could be extracted from it",
            )),
        }
    }
}

#[tool_router(router = highlight_write_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Highlight a passage of a saved document by quoting it, optionally with a note and tags. The quote must occur exactly once in the document. Highlighting a passage that is already highlighted returns that highlight with created false; its note is kept as it is, and any tags are added. On a PDF or an EPUB the highlight is stored and listed, but the reader does not draw it on the page.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn create_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(draft): Parameters<HighlightDraft>,
    ) -> Result<Json<CreateHighlightOutput>, ToolError> {
        let highlighted = self.highlight_quote(user_id, draft).await?;
        Ok(Json(CreateHighlightOutput {
            highlight_id: highlighted.highlight_id.to_string(),
            document_id: highlighted.document_id.to_string(),
            created: highlighted.created,
        }))
    }

    #[tool(
        description = "Highlight several passages in one call, on one or more saved documents. Each passage is handled on its own and reported in results, so some can succeed while others fail; repeating the call is safe. A passage that is already highlighted keeps its note.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    async fn create_highlights(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<CreateHighlightsInput>,
    ) -> Result<Json<CreateHighlightsOutput>, ToolError> {
        check_bulk_size(input.highlights.len())?;

        let mut results = Vec::with_capacity(input.highlights.len());
        for (index, draft) in input.highlights.into_iter().enumerate() {
            let outcome = self.highlight_quote(user_id, draft).await;
            let (highlight_id, created) = match &outcome {
                Ok(highlighted) => (
                    Some(highlighted.highlight_id.to_string()),
                    Some(highlighted.created),
                ),
                Err(_) => (None, None),
            };
            let reported = item_result(index.to_string(), outcome.map(|_| ()));
            results.push(CreatedHighlight {
                index,
                status: reported.status,
                message: reported.message,
                highlight_id,
                created,
            });
        }
        let succeeded = results
            .iter()
            .filter(|result| result.status == ItemStatus::Ok)
            .count();
        Ok(Json(CreateHighlightsOutput {
            failed: results.len() - succeeded,
            succeeded,
            results,
        }))
    }

    #[tool(
        description = "Change a highlight's note, color or both. An empty note removes the note. The highlighted passage itself cannot be changed.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    async fn update_highlight(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<UpdateHighlightInput>,
    ) -> Result<Json<UpdateHighlightOutput>, ToolError> {
        let id = highlight_id(&input.highlight)?;
        if input.note.is_none() && input.color.is_none() {
            return Err(ToolError::new("give a note or a color to change"));
        }

        if let Some(color) = input.color {
            self.ports
                .highlights
                .update_highlight_color(user_id, id, color_name(color).to_owned())
                .await?;
        }
        let note = match input.note {
            Some(note) if note.trim().is_empty() => {
                self.ports.highlights.delete_note(user_id, id).await?;
                None
            }
            Some(note) => Some(
                self.ports
                    .highlights
                    .upsert_note(user_id, id, note)
                    .await?
                    .body,
            ),
            None => None,
        };

        Ok(Json(UpdateHighlightOutput {
            highlight_id: id.to_string(),
            note,
            color: input.color,
        }))
    }
}
