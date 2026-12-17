mod content;
mod documents;
mod edits;
mod exports;
mod highlight_lists;
mod highlight_quotes;
mod highlight_writes;
mod highlights;
mod save;
mod tags;

use chrono::{DateTime, Utc};
use ind_domain::UserId;
use ind_mcp_types::MAX_BULK_ITEMS;

use crate::errors::ToolError;
use crate::server::McpServer;

/// A bulk call is refused whole only when the request itself is malformed.
/// Anything wrong with one item is reported against that item.
fn check_bulk_size(count: usize) -> Result<(), ToolError> {
    match count {
        0 => Err(ToolError::new("name at least one item")),
        count if count > MAX_BULK_ITEMS => Err(ToolError::new(format!(
            "at most {MAX_BULK_ITEMS} items per call, got {count}"
        ))),
        _ => Ok(()),
    }
}

fn page_size(requested: Option<u32>, default: u32, max: u32) -> u32 {
    requested.unwrap_or(default).clamp(1, max)
}

fn timestamp(field: &str, value: &str) -> Result<DateTime<Utc>, ToolError> {
    value.trim().parse().map_err(|_| {
        ToolError::new(format!(
            "{field} must be an RFC 3339 time such as 2026-01-31T09:00:00Z"
        ))
    })
}

impl McpServer {
    /// Every search a key makes, of documents or of highlights, draws on the one
    /// per-user budget that the search route also spends.
    async fn spend_search_budget(&self, user_id: UserId) -> Result<(), ToolError> {
        let quota = self.ports.search.consume_search_limit(user_id).await?;
        if quota.allowed {
            return Ok(());
        }
        Err(ToolError::new(format!(
            "search rate limit reached; retry in {} seconds",
            quota.retry_after_secs.unwrap_or(60)
        )))
    }
}
