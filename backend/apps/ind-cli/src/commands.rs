use std::io::IsTerminal;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use ind_mcp_types::{
    BulkResult, CreateHighlightOutput, DocumentTagsInput, DocumentTagsOutput, ExportDocumentsInput,
    ExportDocumentsOutput, ExportState, ExportStatus, GetDocumentInput, GetDocumentOutput,
    GetExportStatusInput, HighlightDraft, ListDocumentsInput, ListDocumentsOutput,
    ListHighlightsInput, ListHighlightsOutput, MoveDocumentsInput, SaveDocumentInput,
    SaveDocumentOutput, SearchDocumentsInput, SearchDocumentsOutput, SearchHighlightsInput, tool,
};
use serde::Serialize;

use crate::cli::{Cli, Command, GetArgs, HighlightsCommand, ListArgs, SaveArgs, TagCommand};
use crate::config::{self, Target};
use crate::output::{self, emit};
use crate::session::Session;

/// How often a running export is asked about, and for how long before giving up. The
/// server itself fails an export that has not finished in half an hour.
const EXPORT_POLL: Duration = Duration::from_secs(2);
const EXPORT_PATIENCE: Duration = Duration::from_secs(35 * 60);

#[derive(Serialize)]
struct Status {
    url: String,
    can_read: bool,
    can_write: bool,
    tools: Vec<String>,
}

pub async fn run(cli: Cli) -> Result<()> {
    let json = cli.json;
    match cli.command {
        Command::Login { url } => login(&url, json).await,
        Command::Logout => logout(json),
        command => {
            let target = config::resolve()?;
            let session = Session::connect(&target).await?;
            let outcome = run_tool(&session, &target, command, json).await;
            session.close().await;
            outcome
        }
    }
}

async fn status(session: &Session, url: &str) -> Result<Status> {
    let tools = session.tool_names().await?;
    let has = |name: &str| tools.iter().any(|tool| tool == name);
    Ok(Status {
        url: url.to_owned(),
        can_read: has(tool::LIST_DOCUMENTS),
        can_write: has(tool::SAVE_DOCUMENT),
        tools,
    })
}

fn status_text(status: &Status) -> String {
    let allowed = match (status.can_read, status.can_write) {
        (true, true) => "read and change the library",
        (true, false) => "read the library",
        (false, true) => "change the library",
        (false, false) => "do nothing here; it needs library:read or library:write",
    };
    format!(
        "{}\nThis key can {allowed} ({} tools).",
        status.url,
        status.tools.len()
    )
}

fn read_key() -> Result<String> {
    if let Some(key) = config::key_from_environment() {
        return Ok(key);
    }
    let key = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("API key: ").context("could not read the API key")?
    } else {
        let mut line = String::new();
        std::io::stdin()
            .read_line(&mut line)
            .context("could not read the API key from standard input")?;
        line
    };
    let key = key.trim().to_owned();
    if key.is_empty() {
        bail!("no API key given");
    }
    Ok(key)
}

async fn login(url: &str, json: bool) -> Result<()> {
    let url = config::normalize_url(url)?;
    if config::sends_key_in_the_clear(&url) {
        eprintln!(
            "ind: warning: {url} is plain http, so the API key crosses the network \
             unencrypted; use https if the instance offers it"
        );
    }
    let target = Target {
        url,
        key: read_key()?,
    };
    let session = Session::connect(&target).await?;
    let checked = status(&session, &target.url).await;
    session.close().await;
    let checked = checked?;
    config::remember(&target)?;
    emit(json, &checked, |status| {
        format!("Signed in to {}", status_text(status))
    })
}

fn logout(json: bool) -> Result<()> {
    let forgotten = config::forget()?;
    emit(json, &forgotten, |forgotten| match forgotten {
        Some(url) => format!("Forgot {url} and its API key."),
        None => "Nothing was remembered.".to_owned(),
    })
}

/// A bulk call succeeds as a call even when items in it fail; a script still needs the
/// exit status to say so.
fn require_all(result: &BulkResult) -> Result<()> {
    if result.failed > 0 {
        bail!(
            "{} of {} did not succeed",
            result.failed,
            result.results.len()
        );
    }
    Ok(())
}

async fn run_tool(session: &Session, target: &Target, command: Command, json: bool) -> Result<()> {
    match command {
        Command::Login { .. } | Command::Logout => Ok(()),
        Command::Status => {
            let status = status(session, &target.url).await?;
            emit(json, &status, status_text)
        }
        Command::Save(args) => save(session, args, json).await,
        Command::Search { query, page } => {
            let input = SearchDocumentsInput {
                query,
                cursor: page.cursor,
                limit: page.limit,
            };
            let found: SearchDocumentsOutput = session.call(tool::SEARCH_DOCUMENTS, &input).await?;
            emit(json, &found, output::search)
        }
        Command::List(args) => {
            let listed: ListDocumentsOutput = session
                .call(tool::LIST_DOCUMENTS, &list_input(args))
                .await?;
            emit(json, &listed, output::documents)
        }
        Command::Get(GetArgs {
            document,
            offset,
            max_chars,
        }) => {
            let input = GetDocumentInput {
                document,
                offset,
                max_chars,
            };
            let got: GetDocumentOutput = session.call(tool::GET_DOCUMENT, &input).await?;
            emit(json, &got, output::document)
        }
        Command::Move { documents, to } => {
            let input = MoveDocumentsInput {
                documents,
                location: to.into(),
            };
            let moved: BulkResult = session.call(tool::MOVE_DOCUMENTS, &input).await?;
            emit(json, &moved, output::bulk)?;
            require_all(&moved)
        }
        Command::Tag(command) => {
            let (tool, document, tags) = match command {
                TagCommand::Add { document, tags } => (tool::ADD_TAGS_TO_DOCUMENT, document, tags),
                TagCommand::Remove { document, tags } => {
                    (tool::REMOVE_TAGS_FROM_DOCUMENT, document, tags)
                }
            };
            let tagged: DocumentTagsOutput = session
                .call(tool, &DocumentTagsInput { document, tags })
                .await?;
            emit(json, &tagged, |tagged| {
                format!("{}  tags: {}", tagged.document_id, tagged.tags.join(", "))
            })
        }
        Command::Highlights(command) => highlights(session, command, json).await,
        Command::Export { since, id, no_wait } => export(session, since, id, no_wait, json).await,
    }
}

fn list_input(args: ListArgs) -> ListDocumentsInput {
    ListDocumentsInput {
        location: args.location.map(Into::into),
        tag: args.tag,
        kind: args.kind.map(Into::into),
        favorite: args.favorite.then_some(true),
        shortlisted: args.shortlisted.then_some(true),
        read: match (args.read, args.unread) {
            (true, _) => Some(true),
            (_, true) => Some(false),
            _ => None,
        },
        updated_since: args.since,
        cursor: args.page.cursor,
        limit: args.page.limit,
    }
}

fn read_file(path: Option<std::path::PathBuf>) -> Result<Option<String>> {
    path.map(|path| {
        std::fs::read_to_string(&path).with_context(|| format!("could not read {}", path.display()))
    })
    .transpose()
}

async fn save(session: &Session, args: SaveArgs, json: bool) -> Result<()> {
    let input = SaveDocumentInput {
        url: args.url,
        title: args.title,
        author: args.author,
        html: read_file(args.html_file)?,
        markdown: read_file(args.markdown_file)?,
        tags: (!args.tags.is_empty()).then_some(args.tags),
        location: args.to.map(Into::into),
    };
    let saved: SaveDocumentOutput = session.call(tool::SAVE_DOCUMENT, &input).await?;
    emit(json, &saved, |saved| {
        let verb = if saved.created {
            "Saved"
        } else {
            "Already saved"
        };
        format!("{verb} {} ({})", saved.document_id, saved.library_id)
    })
}

async fn highlights(session: &Session, command: HighlightsCommand, json: bool) -> Result<()> {
    match command {
        HighlightsCommand::List {
            document,
            tag,
            since,
            page,
        } => {
            let input = ListHighlightsInput {
                document,
                tag,
                updated_since: since,
                cursor: page.cursor,
                limit: page.limit,
            };
            let listed: ListHighlightsOutput = session.call(tool::LIST_HIGHLIGHTS, &input).await?;
            emit(json, &listed, output::highlights)
        }
        HighlightsCommand::Search { query, page } => {
            let input = SearchHighlightsInput {
                query,
                cursor: page.cursor,
                limit: page.limit,
            };
            let found: ListHighlightsOutput = session.call(tool::SEARCH_HIGHLIGHTS, &input).await?;
            emit(json, &found, output::highlights)
        }
        HighlightsCommand::Add {
            document,
            quote,
            note,
            color,
            tags,
        } => {
            let input = HighlightDraft {
                document,
                quote,
                note,
                color: color.map(Into::into),
                tags: (!tags.is_empty()).then_some(tags),
            };
            let created: CreateHighlightOutput =
                session.call(tool::CREATE_HIGHLIGHT, &input).await?;
            emit(json, &created, |created| {
                let verb = if created.created {
                    "Highlighted"
                } else {
                    "Already highlighted"
                };
                format!("{verb} {} on {}", created.highlight_id, created.document_id)
            })
        }
    }
}

async fn export_status(session: &Session, export_id: String) -> Result<ExportStatus> {
    session
        .call(tool::GET_EXPORT_STATUS, &GetExportStatusInput { export_id })
        .await
}

async fn export(
    session: &Session,
    since: Option<String>,
    id: Option<String>,
    no_wait: bool,
    json: bool,
) -> Result<()> {
    let mut current = match id {
        Some(export_id) => export_status(session, export_id).await?,
        None => {
            let input = ExportDocumentsInput {
                updated_since: since,
            };
            let started: ExportDocumentsOutput =
                session.call(tool::EXPORT_DOCUMENTS, &input).await?;
            started.export
        }
    };

    let deadline = tokio::time::Instant::now() + EXPORT_PATIENCE;
    while !no_wait && matches!(current.status, ExportState::Pending | ExportState::Running) {
        if tokio::time::Instant::now() >= deadline {
            bail!(
                "export {id} is still running; check it with `ind export --id {id}`",
                id = current.export_id
            );
        }
        tokio::time::sleep(EXPORT_POLL).await;
        current = export_status(session, current.export_id.clone()).await?;
    }

    emit(json, &current, output::export)?;
    if current.status == ExportState::Failed {
        return Err(anyhow!("the export failed"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use ind_mcp_types::{DocumentKind, Location};

    use super::*;

    fn list_args(line: &[&str]) -> ListDocumentsInput {
        let cli = Cli::try_parse_from(line).unwrap_or_else(|error| panic!("{error}"));
        match cli.command {
            Command::List(args) => list_input(args),
            other => panic!("expected list, got {other:?}"),
        }
    }

    #[test]
    fn list_flags_become_the_filters_the_server_knows() {
        let bare = list_args(&["ind", "list"]);
        assert_eq!(
            (bare.location, bare.favorite, bare.shortlisted, bare.read),
            (None, None, None, None)
        );

        let narrowed = list_args(&[
            "ind",
            "list",
            "--in",
            "later",
            "--kind",
            "pdf",
            "--tag",
            "rust",
            "--favorite",
            "--unread",
            "--since",
            "2026-01-01T00:00:00Z",
            "--limit",
            "5",
        ]);
        assert_eq!(narrowed.location, Some(Location::Later));
        assert_eq!(narrowed.kind, Some(DocumentKind::Pdf));
        assert_eq!(narrowed.tag.as_deref(), Some("rust"));
        assert_eq!(narrowed.favorite, Some(true));
        assert_eq!(narrowed.read, Some(false));
        assert_eq!(
            narrowed.updated_since.as_deref(),
            Some("2026-01-01T00:00:00Z")
        );
        assert_eq!(narrowed.limit, Some(5));

        assert_eq!(list_args(&["ind", "list", "--read"]).read, Some(true));
    }

    #[test]
    fn commands_refuse_what_cannot_be_meant() {
        for line in [
            &["ind", "list", "--read", "--unread"][..],
            &["ind", "move", "--to", "archive"],
            &["ind", "move", "doc_1", "--to", "trash"],
            &["ind", "tag", "add", "doc_1"],
            &[
                "ind",
                "save",
                "https://example.com",
                "--html-file",
                "a",
                "--markdown-file",
                "b",
            ],
        ] {
            assert!(Cli::try_parse_from(line).is_err(), "{line:?}");
        }
        assert!(Cli::try_parse_from(["ind", "search", "rust", "--json"]).is_ok());
    }
}
