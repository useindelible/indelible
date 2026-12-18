use ind_application::repos::account_purge::AccountPurgeRepository;
use ind_persistence::repos::PgAccountPurgeRepository;
use ind_test_support::TestDb;
use ind_test_support::factories::UserFactory;

use super::common::discover_user_owned_columns;

/// Tables deliberately not seeded by `seed_user_owned_rows`, with the reason.
/// The FK cascade for every one of these is proven by
/// `every_user_owned_column_cascades_from_users`; a direct seed adds runtime
/// proof and should migrate rows out of this ledger over time.
const UNSEEDED_ACKNOWLEDGED: &[(&str, &str)] = &[
    ("ai_prompt_presets", "user_id"),
    ("ai_runs", "user_id"),
    ("authorization_codes", "user_id"),
    ("billing_account_members", "user_id"),
    ("billing_accounts", "owner_user_id"),
    ("billing_usage_events", "user_id"),
    ("collection_entries", "user_id"),
    ("content_vectors", "user_id"),
    ("document_origins", "user_id"),
    ("document_playback_states", "user_id"),
    ("email_aliases", "user_id"),
    ("email_ingest_log", "user_id"),
    ("email_senders", "user_id"),
    ("email_verification_tokens", "user_id"),
    ("entities", "user_id"),
    ("entitlement_snapshots", "user_id"),
    ("entity_aliases", "user_id"),
    ("feed_deliveries", "user_id"),
    ("import_jobs", "user_id"),
    ("integration_connections", "user_id"),
    ("library_exports", "user_id"),
    ("integration_oauth_tokens", "user_id"),
    ("library_entry_tags", "user_id"),
    ("lifecycle_actions", "user_id"),
    ("mila_sessions", "user_id"),
    ("notification_preferences", "user_id"),
    ("oauth_identities", "user_id"),
    ("obsidian_export_artifacts", "user_id"),
    ("obsidian_export_runs", "user_id"),
    ("password_reset_tokens", "user_id"),
    ("push_tokens", "user_id"),
    ("referral_credits", "user_id"),
    ("refresh_tokens", "user_id"),
    ("review_cards", "user_id"),
    ("search_documents", "user_id"),
    ("storage_add_ons", "user_id"),
    ("tts_audio_assets", "user_id"),
    ("tts_chunks", "user_id"),
    ("tts_sessions", "user_id"),
    ("tts_voice_personas", "user_id"),
    ("user_document_state", "user_id"),
];

/// Seeds one row per covered user-owned table and returns the set of seeded
/// table names.
async fn seed_user_owned_rows(
    pool: &sqlx::PgPool,
    user: &ind_domain::User,
) -> std::collections::HashSet<&'static str> {
    use ind_test_support::factories::{
        CollectionFactory, FeedSubscriptionFactory, SavedDocumentFactory,
    };

    let saved = SavedDocumentFactory::new(user.id).insert(pool).await;
    CollectionFactory::new(user.id).insert(pool).await;
    FeedSubscriptionFactory::new(user.id).insert(pool).await;

    let uid = user.id.into_uuid();
    let doc = saved.document_id.into_uuid();
    for sql in [
        "INSERT INTO highlights (id, user_id, document_id, text_content, locator, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'seeded highlight', '{}'::jsonb, now(), now())",
        "INSERT INTO item_notes (id, user_id, document_id, body, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, 'seeded note', now(), now())",
        "INSERT INTO tags (id, user_id, name, created_at) VALUES (gen_random_uuid(), $1, 'seeded-tag', now())",
        "INSERT INTO api_tokens (id, user_id, name, token_hash, prefix, created_at) \
         VALUES (gen_random_uuid(), $1, 'seeded', 'hash-' || $1::text, 'ind_seed', now())",
        "INSERT INTO webhook_endpoints (id, user_id, url, secret_hash, events, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, 'https://example.test/hook', 'hash-' || $1::text, ARRAY['library_entry.saved'], now(), now())",
        "INSERT INTO notifications (id, user_id, notification_type, title, created_at) \
         VALUES (gen_random_uuid(), $1, 'system', 'seeded', now())",
        "INSERT INTO usage_counters (id, user_id, quota_name, period_start, period_end, limit_value) \
         VALUES (gen_random_uuid(), $1, 'seeded_quota', now(), now() + interval '1 day', 10)",
        "INSERT INTO domain_events (id, event_type, aggregate_type, aggregate_id, user_id, payload, created_at) \
         VALUES (gen_random_uuid(), 'seed.event', 'document', $2, $1, '{}'::jsonb, now())",
        "INSERT INTO recent_searches (id, user_id, raw_query, normalized_query, last_searched_at, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, 'Seed Query', 'seed query', now(), now(), now())",
        "INSERT INTO smart_lists (id, user_id, name, filter_expression, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, 'seeded view', '{}'::jsonb, now(), now())",
        "INSERT INTO user_preferences (user_id) VALUES ($1) ON CONFLICT (user_id) DO NOTHING",
        "INSERT INTO mila_config (user_id, chat_model, embedding_model, embedding_dim, model_context_window, created_at, updated_at) \
         VALUES ($1, 'seed-chat', 'seed-embed', 768, 16000, now(), now())",
        "INSERT INTO reading_events (id, user_id, document_id, origin, origin_seq, event_kind, progress_basis_points, active_ms, recorded_at, effective_at) \
         VALUES (gen_random_uuid(), $1, $2, 'surface:web', 0, 'progress', 4200, 1000, now(), now())",
    ] {
        sqlx::query(sql)
            .bind(uid)
            .bind(doc)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("seed failed: {sql}: {e}"));
    }

    [
        "users",
        "documents",
        "library_entries",
        "collections",
        "feed_subscriptions",
        "highlights",
        "item_notes",
        "tags",
        "api_tokens",
        "webhook_endpoints",
        "notifications",
        "usage_counters",
        "domain_events",
        "recent_searches",
        "smart_lists",
        "user_preferences",
        "mila_config",
        "reading_events",
    ]
    .into_iter()
    .collect()
}

#[tokio::test]
async fn purge_removes_every_seeded_user_row_and_spares_the_bystander() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let victim = UserFactory::new().insert(&pool).await;
    let bystander = UserFactory::new().insert(&pool).await;

    let seeded = seed_user_owned_rows(&pool, &victim).await;
    seed_user_owned_rows(&pool, &bystander).await;

    let discovered = discover_user_owned_columns(&pool).await;
    for (table, column, _, _) in &discovered {
        let pair = (table.as_str(), column.as_str());
        assert!(
            seeded.contains(table.as_str()) || UNSEEDED_ACKNOWLEDGED.contains(&pair),
            "{table}.{column} is user-owned but neither seeded by seed_user_owned_rows \
             nor listed in UNSEEDED_ACKNOWLEDGED — extend the seeder or acknowledge it"
        );
    }

    PgAccountPurgeRepository::new(pool.clone())
        .purge_account(victim.id)
        .await
        .unwrap();

    for (table, column, _, _) in &discovered {
        // Identifiers come from pg_catalog, but keep the interpolation guarded.
        assert!(
            table.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
            "unexpected table name {table:?}"
        );
        let sql = format!("SELECT count(*) FROM public.{table} WHERE {column} = $1");
        let remaining: i64 = sqlx::query_scalar(&sql)
            .bind(victim.id.into_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(
            remaining, 0,
            "{table}.{column} still has {remaining} rows for the purged user"
        );

        if seeded.contains(table.as_str()) && *table != "users" {
            let survivors: i64 = sqlx::query_scalar(&sql)
                .bind(bystander.id.into_uuid())
                .fetch_one(&pool)
                .await
                .unwrap();
            assert!(
                survivors > 0,
                "{table}.{column}: purging one user destroyed another's rows"
            );
        }
    }

    let bystander_row: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
        .bind(bystander.id.into_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bystander_row, 1);
}
