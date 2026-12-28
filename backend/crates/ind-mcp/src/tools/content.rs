use ind_application::ports::DocumentContentFormat;
use ind_mcp_types::{ContentFormat, DocumentContent, GetDocumentInput, GetDocumentOutput};
use rmcp::handler::server::wrapper::{Json, Parameters};
use rmcp::{tool, tool_router};

use super::documents::summary;
use crate::access::ReadAccess;
use crate::errors::ToolError;
use crate::server::McpServer;

const DEFAULT_PAGE_CHARS: usize = 50_000;
const MAX_PAGE_CHARS: usize = 200_000;

/// Pages count characters, not bytes, so a page never ends inside a character
/// and the offsets mean the same thing to every client.
fn page(
    format: ContentFormat,
    text: &str,
    offset: usize,
    max_chars: usize,
) -> Result<DocumentContent, ToolError> {
    let total_chars = text.chars().count();
    if offset > total_chars {
        return Err(ToolError::new(format!(
            "offset {offset} is past the end of the content ({total_chars} characters)"
        )));
    }
    let text: String = text.chars().skip(offset).take(max_chars).collect();
    let end = offset + text.chars().count();
    Ok(DocumentContent {
        format,
        text,
        offset,
        total_chars,
        next_offset: (end < total_chars).then_some(end),
    })
}

#[tool_router(router = content_tools, vis = "pub(crate)")]
impl McpServer {
    #[tool(
        description = "Get one saved document: its metadata, tags and readable content as Markdown (plain text for PDFs and EPUBs). Long content is paged: pass next_offset as offset to read on.",
        annotations(read_only_hint = true)
    )]
    async fn get_document(
        &self,
        ReadAccess(user_id): ReadAccess,
        Parameters(input): Parameters<GetDocumentInput>,
    ) -> Result<Json<GetDocumentOutput>, ToolError> {
        let saved = self.saved_document(user_id, &input.document).await?;
        let tags = self
            .ports
            .tags
            .list_library_entry_tags(user_id, saved.entry.id)
            .await?;
        let content = self
            .ports
            .content
            .get_content(user_id, saved.document.id)
            .await?
            .map(|content| {
                let format = match content.format {
                    DocumentContentFormat::Markdown => ContentFormat::Markdown,
                    DocumentContentFormat::PlainText => ContentFormat::Text,
                };
                page(
                    format,
                    &content.text,
                    input.offset.unwrap_or(0),
                    input
                        .max_chars
                        .unwrap_or(DEFAULT_PAGE_CHARS)
                        .clamp(1, MAX_PAGE_CHARS),
                )
            })
            .transpose()?;

        Ok(Json(GetDocumentOutput {
            document: summary(saved),
            tags: tags.into_iter().map(|tag| tag.name).collect(),
            content,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_split_on_characters_and_chain_by_next_offset() {
        let text = "h\u{e9}llo w\u{f6}rld";
        let first = page(ContentFormat::Text, text, 0, 4).unwrap();
        assert_eq!(first.text, "h\u{e9}ll");
        assert_eq!((first.total_chars, first.next_offset), (11, Some(4)));

        let rest = page(ContentFormat::Text, text, 4, 50).unwrap();
        assert_eq!(rest.text, "o w\u{f6}rld");
        assert_eq!(rest.next_offset, None);

        let at_end = page(ContentFormat::Text, text, 11, 5).unwrap();
        assert_eq!((at_end.text.as_str(), at_end.next_offset), ("", None));
        assert!(page(ContentFormat::Text, text, 12, 5).is_err());
    }
}
