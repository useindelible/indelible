use super::*;

pub trait HighlightOperations: Send + Sync {
    fn update_highlight_color(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
        color: String,
    ) -> BoxFuture<'_, Result<Highlight, AppError>>;

    fn delete_highlight(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
    ) -> BoxFuture<'_, Result<(), AppError>>;

    fn upsert_note(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
        body: String,
    ) -> BoxFuture<'_, Result<HighlightNote, AppError>>;

    fn delete_note(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
    ) -> BoxFuture<'_, Result<(), AppError>>;

    fn list_recent_highlights(
        &self,
        user_id: UserId,
        limit: i64,
    ) -> BoxFuture<'_, Result<Vec<HighlightWithNote>, AppError>>;

    /// Highlights across the saved library, newest first, narrowed by `filter`.
    fn list_library_highlights(
        &self,
        user_id: UserId,
        filter: HighlightFilter,
        cursor: Option<String>,
        limit: u32,
    ) -> BoxFuture<'_, Result<Page<LibraryHighlightItem>, AppError>>;

    fn list_highlight_tags(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
    ) -> BoxFuture<'_, Result<Vec<Tag>, AppError>>;

    fn set_highlight_tags(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
        tag_names: Vec<String>,
    ) -> BoxFuture<'_, Result<Vec<Tag>, AppError>>;

    /// Adds or removes the named tags and returns the tags the highlight ends up with.
    fn change_highlight_tags(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
        tag_names: Vec<String>,
        change: TagChange,
    ) -> BoxFuture<'_, Result<Vec<Tag>, AppError>>;

    /// Gives a highlight stored without a position the one its words were found at. A
    /// highlight that has a position by now keeps it.
    fn place_unplaced_highlight(
        &self,
        user_id: UserId,
        highlight_id: HighlightId,
        locator: HighlightLocator,
    ) -> BoxFuture<'_, Result<(), AppError>>;
}
