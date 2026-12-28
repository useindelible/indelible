use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{DomainError, TagAliasId, TagId, UserId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagSource {
    Manual,
    Ai,
    Import,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tag {
    pub id: TagId,
    pub user_id: UserId,
    pub name: String,
    pub color: Option<String>,
    pub parent_id: Option<TagId>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TagAlias {
    pub id: TagAliasId,
    pub tag_id: TagId,
    pub alias: String,
}

pub const MAX_TAGS_PER_TARGET: usize = 20;

/// The stored form of a set of tag names: trimmed, lowercased, blanks dropped
/// and duplicates removed in first-seen order. The limit applies to what is
/// left, so repeating a name never pushes a request over it.
pub fn normalize_tag_names<I, S>(names: I) -> Result<Vec<String>, DomainError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut normalized: Vec<String> = Vec::new();
    for name in names {
        let name = name.as_ref().trim().to_lowercase();
        if !name.is_empty() && !normalized.contains(&name) {
            normalized.push(name);
        }
    }

    if normalized.len() > MAX_TAGS_PER_TARGET {
        return Err(DomainError::Validation {
            field: "tags".into(),
            message: format!("maximum {MAX_TAGS_PER_TARGET} tags"),
        });
    }

    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_lowercased_and_deduplicated_in_order() {
        let normalized = normalize_tag_names([" Rust ", "", "ai", "RUST", "  "]).unwrap();
        assert_eq!(normalized, ["rust", "ai"]);
    }

    #[test]
    fn the_limit_counts_distinct_names() {
        let distinct = |count: usize| (0..count).map(|n| format!("tag-{n}")).collect::<Vec<_>>();

        let mut repeated = distinct(MAX_TAGS_PER_TARGET);
        repeated.push("TAG-0".into());
        assert_eq!(
            normalize_tag_names(&repeated).unwrap().len(),
            MAX_TAGS_PER_TARGET
        );

        let error = normalize_tag_names(distinct(MAX_TAGS_PER_TARGET + 1)).unwrap_err();
        assert!(matches!(error, DomainError::Validation { field, .. } if field == "tags"));
    }
}
