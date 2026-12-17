use ind_test_support::TestDb;

use super::common::discover_user_owned_columns;

/// Columns covered by COMPOSITE foreign keys to their owning table
/// (collections / library_entries / tags) rather than a direct FK to users.
/// They are deleted transitively when their parent cascades.
const COMPOSITE_CASCADE: &[(&str, &str)] = &[
    ("collection_entries", "user_id"),
    ("library_entry_tags", "user_id"),
];
/// Every user-owned column must ride the cascade. A new table with a user_id
/// column and no ON DELETE CASCADE FK to users(id) means account deletion
/// silently leaves that table's rows behind — this test fails before that ships.
#[tokio::test]
async fn every_user_owned_column_cascades_from_users() {
    let db = TestDb::new().await;
    let rows = discover_user_owned_columns(db.pool()).await;

    // Anti-vacuity: if the catalog query breaks, fail loudly rather than pass empty.
    assert!(
        rows.len() >= 50,
        "only {} user-owned columns discovered; the catalog query is broken",
        rows.len()
    );

    let mut problems = Vec::new();
    for (table, column, constraint, action) in &rows {
        let pair = (table.as_str(), column.as_str());
        // 'c' = CASCADE in pg_constraint.confdeltype
        let ok = match action.as_deref() {
            Some("c") => true,
            None => COMPOSITE_CASCADE.contains(&pair),
            Some(_) => false,
        };
        if !ok {
            problems.push(format!(
                "{table}.{column}: constraint {constraint:?} action {action:?} — must be \
                 ON DELETE CASCADE (or covered by a composite cascade and listed in \
                 COMPOSITE_CASCADE)"
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "account purge coverage broken:\n  {}",
        problems.join("\n  ")
    );

    for pair in COMPOSITE_CASCADE {
        assert!(
            rows.iter()
                .any(|(t, c, _, _)| (t.as_str(), c.as_str()) == *pair),
            "{}.{} listed in COMPOSITE_CASCADE but missing from schema",
            pair.0,
            pair.1
        );
    }
}
