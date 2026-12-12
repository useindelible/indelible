use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// The most items one bulk call may name.
pub const MAX_BULK_ITEMS: usize = 50;

/// What happened to one item of a bulk call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ItemStatus {
    Ok,
    /// Nothing the caller owns has this id.
    NotFound,
    /// The item itself was malformed or not allowed.
    Invalid,
    /// The server could not apply it; retrying the item is safe.
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ItemResult {
    /// The id as the caller gave it.
    pub id: String,
    pub status: ItemStatus,
    /// Why the item did not succeed.
    pub message: Option<String>,
}

/// The outcome of a bulk call. Items are applied one by one, so some can
/// succeed while others fail; repeating the call is safe.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct BulkResult {
    /// One entry per item, in the order given.
    pub results: Vec<ItemResult>,
    pub succeeded: usize,
    pub failed: usize,
}

impl BulkResult {
    pub fn new(results: Vec<ItemResult>) -> Self {
        let succeeded = results
            .iter()
            .filter(|result| result.status == ItemStatus::Ok)
            .count();
        Self {
            failed: results.len() - succeeded,
            succeeded,
            results,
        }
    }
}
