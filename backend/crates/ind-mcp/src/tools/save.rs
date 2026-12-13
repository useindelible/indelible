use ind_application::TagChange;
use ind_application::handlers::extension_save::ReaderSaveInput;
use ind_application::ports::SaveUrlRequest;
use ind_application::repos::document::DocumentMetadataEdit;
use ind_domain::{
    CanonicalizationConfig, ContentSource, DocumentId, LibraryEntryId, UserId, canonicalize_url,
    normalize_tag_names,
};
use ind_mcp_types::{SaveDocumentInput, SaveDocumentOutput};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::documents::triage_state;
use crate::access::WriteAccess;
use crate::errors::ToolError;
use crate::server::McpServer;

const MAX_CONTENT_BYTES: usize = 2 * 1024 * 1024;

/// Which document a save produced, and whether the save added it to the library.
struct Saved {
    document_id: DocumentId,
    entry_id: LibraryEntryId,
    created: bool,
}

fn checked_url(url: &str) -> Result<String, ToolError> {
    let url = url.trim();
    let web_address = url.starts_with("http://") || url.starts_with("https://");
    if !web_address || canonicalize_url(url, &CanonicalizationConfig::default()).is_err() {
        return Err(ToolError::new("url must be a full http or https address"));
    }
    Ok(url.to_owned())
}

/// The content to store, as HTML. It is sanitized where it is stored, so Markdown that
/// carries raw HTML gets no special treatment here.
fn provided_html(
    html: Option<String>,
    markdown: Option<String>,
) -> Result<Option<String>, ToolError> {
    let html = match (html, markdown) {
        (Some(_), Some(_)) => return Err(ToolError::new("give html or markdown, not both")),
        (Some(html), None) => html,
        (None, Some(markdown)) => ind_html::markdown_to_html(&markdown),
        (None, None) => return Ok(None),
    };
    if html.trim().is_empty() {
        return Err(ToolError::new("the content is empty"));
    }
    if html.len() > MAX_CONTENT_BYTES {
        return Err(ToolError::new("the content is larger than 2 MiB"));
    }
    Ok(Some(html))
}

impl McpServer {
    async fn save_with_content(
        &self,
        user_id: UserId,
        url: String,
        title: Option<String>,
        author: Option<String>,
        html: String,
    ) -> Result<Saved, ToolError> {
        let saved = self
            .ports
            .provided_saves
            .reader_save(
                user_id,
                ReaderSaveInput {
                    // Without a title of its own the document is listed by its address, as
                    // a plain URL save is.
                    title: Some(title.unwrap_or_else(|| url.clone())),
                    url,
                    canonical_url: None,
                    author,
                    excerpt: None,
                    reader_html: html,
                    language: None,
                    lead_image_url: None,
                    item_type: None,
                    source: ContentSource::Api,
                },
            )
            .await?;
        Ok(Saved {
            document_id: saved.document_id,
            entry_id: saved.library_entry_id,
            created: !saved.already_saved,
        })
    }

    async fn save_url(
        &self,
        user_id: UserId,
        url: String,
        title: Option<String>,
        author: Option<String>,
    ) -> Result<Saved, ToolError> {
        // Checked before the save, so a refused author never leaves a document behind that
        // a retry would then find already saved and leave without one.
        let author_edit = author
            .map(|author| {
                DocumentMetadataEdit {
                    title: None,
                    author: Some(Some(author)),
                }
                .normalized()
            })
            .transpose()?;
        let outcome = self
            .ports
            .library
            .save_url(
                user_id,
                SaveUrlRequest {
                    url,
                    title,
                    item_type: None,
                },
            )
            .await?;
        // A URL save carries no author, and the caller's word should outlast whatever the
        // page later claims, which is exactly what an author edit records.
        if let Some(edit) = author_edit.filter(|_| !outcome.already_active) {
            self.ports
                .reader
                .edit_metadata(user_id, outcome.document.id, edit)
                .await?;
        }
        Ok(Saved {
            document_id: outcome.document.id,
            entry_id: outcome.entry.id,
            created: !outcome.already_active,
        })
    }
}

#[tool_router(router = save_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Save a document to the library by URL. Give html or markdown to store that content as the readable text; without content Indelible fetches and renders the URL itself. Saving a URL that is already in the library returns the existing document with created false. Tags and location are applied either way.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true,
            open_world_hint = true
        )
    )]
    async fn save_document(
        &self,
        WriteAccess(user_id): WriteAccess,
        Parameters(input): Parameters<SaveDocumentInput>,
    ) -> Result<Json<SaveDocumentOutput>, ToolError> {
        let url = checked_url(&input.url)?;
        let html = provided_html(input.html, input.markdown)?;
        let tags = input.tags.map(normalize_tag_names).transpose()?;

        let saved = match html {
            Some(html) => {
                self.save_with_content(user_id, url, input.title, input.author, html)
                    .await?
            }
            None => {
                self.save_url(user_id, url, input.title, input.author)
                    .await?
            }
        };

        if let Some(tags) = tags.filter(|tags| !tags.is_empty()) {
            self.ports
                .tags
                .change_library_entry_tags(user_id, saved.entry_id, tags, TagChange::Add)
                .await?;
        }
        if let Some(location) = input.location {
            self.ports
                .library
                .set_triage(user_id, saved.entry_id, triage_state(location))
                .await?;
        }

        Ok(Json(SaveDocumentOutput {
            document_id: saved.document_id.to_string(),
            library_id: saved.entry_id.to_string(),
            created: saved.created,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_full_web_addresses_are_accepted() {
        assert_eq!(
            checked_url(" https://example.com/a ").unwrap(),
            "https://example.com/a"
        );
        for refused in [
            "example.com/a",
            "ftp://example.com/a",
            "javascript:alert(1)",
            "",
        ] {
            assert!(checked_url(refused).is_err(), "{refused}");
        }
    }

    #[test]
    fn content_is_one_of_html_or_markdown() {
        assert_eq!(provided_html(None, None).unwrap(), None);
        assert_eq!(
            provided_html(Some("<p>hi</p>".into()), None)
                .unwrap()
                .as_deref(),
            Some("<p>hi</p>")
        );
        let rendered = provided_html(None, Some("# Title".into()))
            .unwrap()
            .unwrap();
        assert_eq!(rendered.trim(), "<h1>Title</h1>");
        assert!(provided_html(Some("a".into()), Some("b".into())).is_err());
        assert!(provided_html(Some("  ".into()), None).is_err());
        assert!(provided_html(Some("x".repeat(MAX_CONTENT_BYTES + 1)), None).is_err());
    }
}
