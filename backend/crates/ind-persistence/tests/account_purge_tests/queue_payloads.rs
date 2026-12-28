use ind_application::repos::account_purge::AccountPurgeRepository;
use ind_persistence::repos::PgAccountPurgeRepository;
use ind_test_support::TestDb;
use ind_test_support::factories::UserFactory;

#[tokio::test]
async fn purge_removes_user_scoped_queue_payloads_but_keeps_the_cleanup_job() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let victim = UserFactory::new().insert(&pool).await;
    let bystander = UserFactory::new().insert(&pool).await;

    for (user, marker) in [(&victim, "victim"), (&bystander, "bystander")] {
        let payload = serde_json::json!({
            "user_id": user.id.to_string(),
            "raw_payload": [104, 105],
            "marker": marker,
        });
        sqlx::query(
            "INSERT INTO job_outbox (id, job_type, payload, dedupe_key, available_at, created_at) \
             VALUES (gen_random_uuid(), 'email.ingest', $1, $2, now(), now())",
        )
        .bind(&payload)
        .bind(format!("seed-outbox-{marker}"))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO background_job_recoveries \
             (id, recovery_key, job_type, payload, status, failure_class, failure_reason_code, \
              error_message, first_failed_at, last_failed_at, created_at, updated_at) \
             VALUES (gen_random_uuid(), $2, 'email.ingest', $1, 'terminal', 'terminal', \
                     'external_service_error', 'seeded', now(), now(), now(), now())",
        )
        .bind(&payload)
        .bind(format!("seed-recovery-{marker}"))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO dead_letter_jobs \
             (id, original_job_type, original_payload, error_message, attempts, failed_at) \
             VALUES (gen_random_uuid(), 'email.ingest', $1, 'seeded', 3, now())",
        )
        .bind(&payload)
        .execute(&pool)
        .await
        .unwrap();
    }

    PgAccountPurgeRepository::new(pool.clone())
        .purge_account(victim.id)
        .await
        .unwrap();

    let victim_marker = victim.id.to_string();
    for (table, column, exclusion) in [
        // The storage-cleanup job is the one deliberate survivor.
        (
            "job_outbox",
            "payload",
            " AND job_type != 'account.storage_purge'",
        ),
        ("background_job_recoveries", "payload", ""),
        ("dead_letter_jobs", "original_payload", ""),
    ] {
        let leaked: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {table} WHERE {column}->>'user_id' = $1{exclusion}"
        ))
        .bind(&victim_marker)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(leaked, 0, "{table} still holds the purged user's payloads");

        let bystander_rows: i64 = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM {table} WHERE {column}->>'user_id' = $1{exclusion}"
        ))
        .bind(bystander.id.to_string())
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            bystander_rows, 1,
            "{table}: bystander payloads must survive"
        );
    }

    // The one deliberate survivor: the storage-cleanup job for this purge.
    let cleanup_jobs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM job_outbox WHERE job_type = 'account.storage_purge' \
         AND dedupe_key = $1",
    )
    .bind(format!("account-storage-purge:{}", victim.id))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(cleanup_jobs, 1);
}
