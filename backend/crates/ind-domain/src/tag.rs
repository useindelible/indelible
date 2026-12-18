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
///
/// The limit is enforced as names arrive, which bounds the duplicate scan: a
/// request carrying far more names than the limit is refused after the first
/// name past it instead of being deduplicated in full first.
pub fn normalize_tag_names<I, S>(names: I) -> Result<Vec<String>, DomainError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut normalized: Vec<String> = Vec::new();
    for name in names {
        let name = name.as_ref().trim().to_lowercase();
        if name.is_empty() || normalized.contains(&name) {
            continue;
        }
        if normalized.len() == MAX_TAGS_PER_TARGET {
            return Err(too_many_tags());
        }
        normalized.push(name);
    }

    Ok(normalized)
}

pub fn too_many_tags() -> DomainError {
    DomainError::Validation {
        field: "tags".into(),
        message: format!("maximum {MAX_TAGS_PER_TARGET} tags"),
    }
}

/// Whether adding `adding` to a target that carries `existing` would leave it
/// over the limit. Names the target already has are free: repeating an add is
/// allowed even on a target that an import left above the limit.
pub fn tags_would_exceed_limit<'a>(
    existing: impl IntoIterator<Item = &'a str>,
    adding: &[String],
) -> bool {
    let existing: Vec<&str> = existing.into_iter().collect();
    let new = adding
        .iter()
        .filter(|name| !existing.contains(&name.as_str()))
        .count();
    new > 0 && existing.len() + new > MAX_TAGS_PER_TARGET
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

    #[test]
    fn an_oversized_request_is_refused_without_reading_all_of_it() {
        let mut read = 0;
        let names = (0..1_000_000).map(|n| {
            read += 1;
            format!("tag-{n}")
        });

        assert!(normalize_tag_names(names).is_err());
        assert_eq!(read, MAX_TAGS_PER_TARGET + 1);
    }

    #[test]
    fn only_new_names_count_against_a_full_target() {
        let over: Vec<String> = (0..MAX_TAGS_PER_TARGET + 5)
            .map(|n| format!("tag-{n}"))
            .collect();
        let existing = || over.iter().map(String::as_str);

        assert!(!tags_would_exceed_limit(existing(), &["tag-0".into()]));
        assert!(tags_would_exceed_limit(existing(), &["fresh".into()]));
        assert!(!tags_would_exceed_limit(
            existing().take(MAX_TAGS_PER_TARGET - 1),
            &["fresh".into()]
        ));
    }
}
