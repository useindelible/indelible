use clap::{Args, Parser, Subcommand, ValueEnum};
use ind_mcp_types::{DocumentKind, HighlightColor, Location};

#[derive(Debug, Parser)]
#[command(
    name = "ind",
    version,
    about = "Work with an Indelible library from the command line",
    after_help = "Sign in once with `ind login <url>`, or set IND_URL and IND_API_KEY."
)]
pub struct Cli {
    /// Print the result as JSON instead of text.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Remember an instance and an API key for it.
    Login {
        /// Address of the instance, such as https://read.example.com.
        url: String,
    },
    /// Forget the remembered instance and its API key.
    Logout,
    /// Show which instance is in use and what the key may do there.
    Status,
    /// Save a URL to the library.
    Save(SaveArgs),
    /// Search the titles and text of saved documents.
    Search {
        /// Words or a quoted phrase to look for.
        query: String,
        #[command(flatten)]
        page: PageArgs,
    },
    /// List saved documents, newest first.
    List(ListArgs),
    /// Print a document's details and text.
    Get(GetArgs),
    /// Move documents to the inbox, later or the archive.
    Move {
        /// Document ids (doc_... or lib_...).
        #[arg(required = true)]
        documents: Vec<String>,
        /// Where to move them.
        #[arg(long, value_enum)]
        to: LocationArg,
    },
    /// Add or remove tags on a document.
    #[command(subcommand)]
    Tag(TagCommand),
    /// List, search and add highlights.
    #[command(subcommand)]
    Highlights(HighlightsCommand),
    /// Export the library as a ZIP of Markdown files and print its download link.
    Export {
        /// Export only documents changed at or after this RFC 3339 time.
        #[arg(long)]
        since: Option<String>,
        /// Report on an export started earlier, by the id it printed, instead of starting one.
        #[arg(long, value_name = "EXPORT_ID", conflicts_with = "since")]
        id: Option<String>,
        /// Return as soon as the export has started instead of waiting for it.
        #[arg(long)]
        no_wait: bool,
    },
}

#[derive(Debug, Args)]
pub struct PageArgs {
    /// How many results to return.
    #[arg(long)]
    pub limit: Option<u32>,
    /// Continue from the cursor a previous page ended with.
    #[arg(long)]
    pub cursor: Option<String>,
}

#[derive(Debug, Args)]
pub struct SaveArgs {
    /// Address of the page to save.
    pub url: String,
    /// Title to use instead of the page's own.
    #[arg(long)]
    pub title: Option<String>,
    /// Author to record for the document.
    #[arg(long)]
    pub author: Option<String>,
    /// Tag to add; repeat for several.
    #[arg(long = "tag")]
    pub tags: Vec<String>,
    /// Where to file it. The server's default applies when omitted.
    #[arg(long, value_enum)]
    pub to: Option<LocationArg>,
    /// Save this Markdown file as the document's content instead of fetching the URL.
    #[arg(long, conflicts_with = "html_file")]
    pub markdown_file: Option<std::path::PathBuf>,
    /// Save this HTML file as the document's content instead of fetching the URL.
    #[arg(long)]
    pub html_file: Option<std::path::PathBuf>,
}

#[derive(Debug, Args)]
pub struct ListArgs {
    /// Only documents in this location.
    #[arg(long = "in", value_enum)]
    pub location: Option<LocationArg>,
    /// Only documents carrying this tag.
    #[arg(long)]
    pub tag: Option<String>,
    /// Only documents of this kind.
    #[arg(long, value_enum)]
    pub kind: Option<KindArg>,
    /// Only favorites.
    #[arg(long)]
    pub favorite: bool,
    /// Only shortlisted documents.
    #[arg(long)]
    pub shortlisted: bool,
    /// Only documents that have been read.
    #[arg(long, conflicts_with = "unread")]
    pub read: bool,
    /// Only documents that have not been read.
    #[arg(long)]
    pub unread: bool,
    /// Only documents changed at or after this RFC 3339 time.
    #[arg(long)]
    pub since: Option<String>,
    #[command(flatten)]
    pub page: PageArgs,
}

#[derive(Debug, Args)]
pub struct GetArgs {
    /// Document id (doc_... or lib_...).
    pub document: String,
    /// Character to start the text from, for reading a long document in pages.
    #[arg(long)]
    pub offset: Option<usize>,
    /// Most characters of text to return.
    #[arg(long)]
    pub max_chars: Option<usize>,
}

#[derive(Debug, Subcommand)]
pub enum TagCommand {
    /// Add tags to a document.
    Add {
        /// Document id (doc_... or lib_...).
        document: String,
        /// Tags to add.
        #[arg(required = true)]
        tags: Vec<String>,
    },
    /// Remove tags from a document.
    Remove {
        /// Document id (doc_... or lib_...).
        document: String,
        /// Tags to remove.
        #[arg(required = true)]
        tags: Vec<String>,
    },
}

#[derive(Debug, Subcommand)]
pub enum HighlightsCommand {
    /// List highlights across the library, newest first.
    List {
        /// Only highlights on this document.
        #[arg(long)]
        document: Option<String>,
        /// Only highlights carrying this tag.
        #[arg(long)]
        tag: Option<String>,
        /// Only highlights changed at or after this RFC 3339 time.
        #[arg(long)]
        since: Option<String>,
        #[command(flatten)]
        page: PageArgs,
    },
    /// Search the text and notes of highlights.
    Search {
        /// Words or a quoted phrase to look for.
        query: String,
        #[command(flatten)]
        page: PageArgs,
    },
    /// Highlight a passage by quoting it exactly as it appears in the document.
    Add {
        /// Document id (doc_... or lib_...).
        document: String,
        /// The passage, which must occur exactly once in the document and lie within one
        /// chapter of a book or one page of a PDF.
        quote: String,
        /// A note to attach to the highlight.
        #[arg(long)]
        note: Option<String>,
        /// Highlight colour; yellow when omitted.
        #[arg(long, value_enum)]
        color: Option<ColorArg>,
        /// Tag to add; repeat for several.
        #[arg(long = "tag")]
        tags: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum LocationArg {
    Inbox,
    Later,
    Archive,
}

impl From<LocationArg> for Location {
    fn from(location: LocationArg) -> Self {
        match location {
            LocationArg::Inbox => Self::Inbox,
            LocationArg::Later => Self::Later,
            LocationArg::Archive => Self::Archive,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum KindArg {
    Article,
    Book,
    Email,
    Pdf,
    Tweet,
    Video,
    Podcast,
}

impl From<KindArg> for DocumentKind {
    fn from(kind: KindArg) -> Self {
        match kind {
            KindArg::Article => Self::Article,
            KindArg::Book => Self::Book,
            KindArg::Email => Self::Email,
            KindArg::Pdf => Self::Pdf,
            KindArg::Tweet => Self::Tweet,
            KindArg::Video => Self::Video,
            KindArg::Podcast => Self::Podcast,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ColorArg {
    Yellow,
    Blue,
    Green,
    Pink,
    Purple,
}

impl From<ColorArg> for HighlightColor {
    fn from(color: ColorArg) -> Self {
        match color {
            ColorArg::Yellow => Self::Yellow,
            ColorArg::Blue => Self::Blue,
            ColorArg::Green => Self::Green,
            ColorArg::Pink => Self::Pink,
            ColorArg::Purple => Self::Purple,
        }
    }
}
