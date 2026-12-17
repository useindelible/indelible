use sqlx::Row;

pub(super) async fn discover_user_owned_columns(
    pool: &sqlx::PgPool,
) -> Vec<(String, String, Option<String>, Option<String>)> {
    sqlx::query(
        r#"
        SELECT c.relname             AS table_name,
               a.attname             AS column_name,
               con.conname           AS constraint_name,
               con.confdeltype::text AS delete_action
        FROM pg_class c
        JOIN pg_namespace n ON n.oid = c.relnamespace AND n.nspname = 'public'
        JOIN pg_attribute a ON a.attrelid = c.oid
                           AND a.attname IN ('user_id', 'owner_user_id')
                           AND a.attnum > 0 AND NOT a.attisdropped
        LEFT JOIN pg_constraint con
               ON con.conrelid = c.oid AND con.contype = 'f'
              AND con.confrelid = 'public.users'::regclass
              AND a.attnum = ANY (con.conkey)
        WHERE c.relkind = 'r'
        ORDER BY 1, 2
        "#,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| {
        (
            row.get::<String, _>("table_name"),
            row.get::<String, _>("column_name"),
            row.get::<Option<String>, _>("constraint_name"),
            row.get::<Option<String>, _>("delete_action"),
        )
    })
    .collect()
}
