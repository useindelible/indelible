---
title: Connect an AI assistant (MCP)
sidebar:
  order: 10
---

Indelible speaks the [Model Context Protocol](https://modelcontextprotocol.io), so an
assistant such as Claude can search your library, read what you saved, and tag, move
or highlight it for you. The assistant signs in with an [API token](/docs/how-to/api-tokens/)
and can do only what that token allows.

## Connect

1. In the web app, open **Preferences → Developer**. Under **AI assistants**, choose
   **Read-only token** or **Read and write token** and create it.
2. Point your client at `https://<your-instance>/mcp` with the token in an
   `Authorization: Bearer` header. The page shows the exact command and configuration
   to paste.

For Claude Code:

```bash
claude mcp add --transport http indelible https://read.example.com/mcp \
  --header "Authorization: Bearer ind_..."
```

For clients configured with JSON:

```json
{
  "mcpServers": {
    "indelible": {
      "type": "http",
      "url": "https://read.example.com/mcp",
      "headers": { "Authorization": "Bearer ind_..." }
    }
  }
}
```

The endpoint uses the Streamable HTTP transport and accepts API tokens only. A client
that can only sign in through a browser (OAuth) and cannot send a header will not
connect.

## What the assistant can do

With `library:read`:

| Tool | Does |
| --- | --- |
| `search_documents` | Search titles and text |
| `list_documents` | List documents by location, tag, kind, favorite, read state or last change |
| `get_document` | Read a document as Markdown, in pages |
| `list_tags` | List tags with their counts |
| `get_document_highlights` | Highlights, notes and tags of one document |
| `list_highlights`, `search_highlights` | Highlights across the library |
| `export_documents`, `get_export_status` | Export the library as a ZIP of Markdown files |

With `library:write` as well:

| Tool | Does |
| --- | --- |
| `save_document` | Save a URL, optionally with its HTML or Markdown content |
| `move_documents` | Move documents between inbox, later and archive |
| `edit_documents` | Change title, author, favorite, shortlist and read state |
| `add_tags_to_document`, `remove_tags_from_document` | Tag documents |
| `create_highlight`, `create_highlights` | Highlight a passage by quoting it |
| `update_highlight`, `set_highlight_note`, `delete_highlight` | Change or remove a highlight |
| `add_tags_to_highlight`, `remove_tags_from_highlight` | Tag highlights |

A read-only token is never shown the second list, and a call to one of those tools is
refused.

Some details worth knowing:

- **Search by meaning.** `search_documents` matches on meaning as well as keywords when
  the token also has `ai:use` and you have Mila switched on. Otherwise it searches by
  keyword, and the query never leaves your server. The result says which was used.
  A book can be listed once for each chapter that matches, with the chapter named.
- **Highlights by quote.** The assistant highlights a passage by quoting it. The quote
  has to occur exactly once in the document, and within one chapter of a book or one
  page of a PDF. The highlight is placed where the passage is in the reader, so it
  shows there like one you made; a quote that cannot be placed is refused and nothing
  is stored. Quoting the same passage again returns the existing highlight and leaves
  its note as it is.
- **Bulk changes.** Tools that take several items accept up to 50 and report the
  outcome of each, so one bad id does not undo the rest.
- **Export.** One export runs at a time. Each document becomes a Markdown file with its
  text, your note on it and its highlights. When it is ready the assistant gets a
  download link that works for fifteen minutes without a token. The file is removed
  after 24 hours.
- **Exporting what changed.** With `updated_since`, a document is included when it was
  saved, moved or edited, or gained or changed a highlight or a note, at or after that
  time. Adding or removing a tag alone does not count.

## Turn it off

MCP is served on every instance unless the operator sets `MCP_ENABLED=false`, and it
needs object storage. See the [configuration reference](/docs/reference/configuration/).
