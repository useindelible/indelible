use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a saved document sits in the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Location {
    Inbox,
    Later,
    Archive,
}

/// What kind of thing a saved document is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DocumentKind {
    Article,
    Book,
    Email,
    Pdf,
    Tweet,
    Video,
    Podcast,
}

/// Every filter that is given must match. Omit them all for the whole library.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct ListDocumentsInput {
    /// Only documents in this location.
    pub location: Option<Location>,
    /// Only documents carrying this tag.
    pub tag: Option<String>,
    /// Only documents of this kind.
    pub kind: Option<DocumentKind>,
    pub favorite: Option<bool>,
    pub shortlisted: Option<bool>,
    /// True for finished documents only, false for the ones not finished yet.
    pub read: Option<bool>,
    /// Only documents changed at or after this time, RFC 3339. A change is an
    /// edit to the document or to its place in the library.
    pub updated_since: Option<String>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
    /// Documents per page, 1 to 100. Defaults to 25.
    pub limit: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocumentSummary {
    /// Document id (`doc_...`).
    pub id: String,
    /// The caller's library entry for the document (`lib_...`). Tools accept
    /// either id.
    pub library_id: String,
    pub kind: DocumentKind,
    pub title: String,
    pub author: Option<String>,
    pub url: Option<String>,
    pub excerpt: Option<String>,
    pub location: Location,
    pub favorite: bool,
    pub shortlisted: bool,
    pub word_count: Option<i32>,
    pub reading_time_minutes: Option<i32>,
    /// How far the reader is, 0 to 100. Absent until the document is opened.
    pub reading_progress: Option<i32>,
    /// When it was saved, RFC 3339.
    pub saved_at: String,
    /// When its library entry last changed, RFC 3339.
    pub updated_at: String,
    /// When it was published, RFC 3339.
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ListDocumentsOutput {
    pub documents: Vec<DocumentSummary>,
    /// Present when more documents follow.
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetDocumentInput {
    /// Document id (`doc_...`) or library id (`lib_...`).
    pub document: String,
    /// Character to start the content from. Defaults to 0; pass `next_offset`
    /// from the previous call to continue.
    pub offset: Option<usize>,
    /// Most characters of content to return, 1 to 200000. Defaults to 50000.
    pub max_chars: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContentFormat {
    Markdown,
    /// Plain text, for documents with no rendered page such as PDFs and EPUBs.
    Text,
}

/// One page of a document's content.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocumentContent {
    pub format: ContentFormat,
    pub text: String,
    /// Where this page starts in the whole content, in characters.
    pub offset: usize,
    /// Length of the whole content, in characters.
    pub total_chars: usize,
    /// Present when more content follows; pass it as `offset`.
    pub next_offset: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GetDocumentOutput {
    pub document: DocumentSummary,
    pub tags: Vec<String>,
    /// Absent while the document is still being prepared or has no readable
    /// text.
    pub content: Option<DocumentContent>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct MoveDocumentsInput {
    /// Document ids (`doc_...`) or library ids (`lib_...`), at most 50.
    pub documents: Vec<String>,
    /// Where to move them.
    pub location: Location,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SearchDocumentsInput {
    /// What to look for in titles and document text: words, a quoted phrase,
    /// or a description of the idea when the key may use AI.
    pub query: String,
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
    /// Results per page, 1 to 50. Defaults to 20.
    pub limit: Option<u32>,
}

/// How the results were matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    /// Matched on the words in the query.
    Keyword,
    /// Matched on meaning as well as words, using the embedding provider set up
    /// for Mila. The whole ranking comes back as one page.
    Hybrid,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SearchResult {
    /// Document id (`doc_...`).
    pub id: String,
    pub title: String,
    /// The passage that matched.
    pub snippet: String,
    pub url: Option<String>,
    pub score: f64,
    /// When it was saved, RFC 3339.
    pub saved_at: String,
    /// The chapter the match is in, for a book that has chapters. A book appears once for
    /// each chapter that matches, each time with the same id, or once with no chapter when
    /// the match is its title, its author or words from several chapters.
    pub section: Option<SearchSection>,
}

/// A chapter of a book.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SearchSection {
    /// Tells the book's chapters apart.
    pub key: String,
    /// The chapter's title, when the book gives one.
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SearchDocumentsOutput {
    pub mode: SearchMode,
    pub results: Vec<SearchResult>,
    /// Present when more results follow.
    pub next_cursor: Option<String>,
}

/// The change to make to one document. Fields left out are untouched.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocumentEdit {
    /// Document id (`doc_...`) or library id (`lib_...`).
    pub document: String,
    /// New title, 1 to 500 characters.
    pub title: Option<String>,
    /// New author, at most 200 characters. An empty string removes the author.
    pub author: Option<String>,
    pub favorite: Option<bool>,
    pub shortlisted: Option<bool>,
    /// True marks the document as read; false marks it unread.
    pub read: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct EditDocumentsInput {
    /// One entry per document to change, at most 50.
    pub documents: Vec<DocumentEdit>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SaveDocumentInput {
    /// The document's address, a full http or https URL. It identifies the
    /// document: saving a URL that is already in the library returns the
    /// existing document.
    pub url: String,
    pub title: Option<String>,
    pub author: Option<String>,
    /// The document's content as HTML. When content is given it is stored as
    /// the readable text and the URL is not fetched.
    pub html: Option<String>,
    /// The document's content as Markdown, in place of `html`.
    pub markdown: Option<String>,
    /// Tags to add to the document, at most 20.
    pub tags: Option<Vec<String>>,
    /// Where to put the document. Left out, a new document lands in the inbox
    /// and one that was already saved stays where it is.
    pub location: Option<Location>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct SaveDocumentOutput {
    /// Document id (`doc_...`).
    pub document_id: String,
    /// The caller's library entry for the document (`lib_...`).
    pub library_id: String,
    /// False when the URL was already in the library.
    pub created: bool,
}
