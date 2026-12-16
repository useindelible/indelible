use chrono::{DateTime, Utc};
use feed_rs::model::{Entry, Feed, Link};

pub(super) const MISSING_ENTRY_ID_SENTINEL: &str = "indelible:missing-entry-id";

const NANOS_PER_SECOND: i128 = 1_000_000_000;

/// feed-rs lists an item's `<comments>` and `wfw:commentRss` URLs among its
/// links. They are dropped before ids are generated and before any caller
/// reads `links.first()`, so an entry keeps the id and URL of its article.
pub(super) fn parse_feed(body: &[u8]) -> Result<Feed, String> {
    let parser = feed_rs::parser::Builder::new()
        .id_generator(|links, title, uri| {
            let links: Vec<Link> = links
                .iter()
                .filter(|l| is_article_link(l))
                .cloned()
                .collect();
            if links.is_empty() && title.is_none() {
                MISSING_ENTRY_ID_SENTINEL.to_string()
            } else {
                feed_rs::parser::generate_id(&links, title, uri)
            }
        })
        .build();
    let mut feed = parser
        .parse(body)
        .map_err(|e| format!("invalid feed payload: {e}"))?;
    for entry in &mut feed.entries {
        entry.links.retain(is_article_link);
    }
    Ok(feed)
}

fn is_article_link(link: &Link) -> bool {
    link.target.is_none()
}

pub(super) fn published_at(entry: &Entry) -> Option<DateTime<Utc>> {
    let nanos = entry.published.as_ref()?.timestamp().as_nanosecond();
    let seconds = i64::try_from(nanos.div_euclid(NANOS_PER_SECOND)).ok()?;
    let subsec = u32::try_from(nanos.rem_euclid(NANOS_PER_SECOND)).ok()?;
    DateTime::from_timestamp(seconds, subsec)
}
