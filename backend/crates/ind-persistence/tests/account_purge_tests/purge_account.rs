use ind_test_support::TestDb;

use ind_application::repos::account_purge::AccountPurgeRepository;
use ind_persistence::repos::PgAccountPurgeRepository;
use ind_test_support::factories::{DocumentFactory, UserFactory};

#[tokio::test]
async fn purge_account_deletes_user_content_and_enqueues_storage_purge() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let user = UserFactory::new().insert(&pool).await;
    let doc = DocumentFactory::new(user.id).insert(&pool).await;

    sqlx::query(
        "INSERT INTO archive_assets \
         (id, document_id, asset_kind, s3_bucket, s3_key, content_type, size_bytes, status, created_at) \
         VALUES (gen_random_uuid(), $1, 'readable_html', 'bucket', 'legacy/one/readable.html', \
                 'text/html', 10, 'completed', now())",
    )
    .bind(doc.id.into_uuid())
    .execute(&pool)
    .await
    .unwrap();

    let outcome = PgAccountPurgeRepository::new(pool.clone())
        .purge_account(user.id)
        .await
        .unwrap();
    assert_eq!(outcome.documents_deleted, 1);

    let users: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
        .bind(user.id.into_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(users, 0, "the account row must be gone");
    let docs: i64 = sqlx::query_scalar("SELECT count(*) FROM documents WHERE user_id = $1")
        .bind(user.id.into_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(docs, 0, "owned documents must be gone");

    // The cleanup job row must survive the user delete inside the same transaction.
    let payload: serde_json::Value = sqlx::query_scalar(
        "SELECT payload FROM job_outbox WHERE job_type = 'account.storage_purge' AND dedupe_key = $1",
    )
    .bind(format!("account-storage-purge:{}", user.id))
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(payload["prefixes"].as_array().unwrap().len(), 9);
    assert!(
        payload["residual_keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "legacy/one/readable.html"),
        "harvested legacy key must be carried by the cleanup job"
    );
}

#[tokio::test]
async fn purge_account_returns_not_found_for_unknown_user() {
    let db = TestDb::new().await;
    let missing: ind_domain::UserId = "usr_01890000-0000-7000-8000-00000000dead".parse().unwrap();
    let err = PgAccountPurgeRepository::new(db.pool().clone())
        .purge_account(missing)
        .await
        .unwrap_err();
    assert!(
        matches!(
            err,
            ind_application::error::AppError::Domain(ind_domain::DomainError::NotFound { .. })
        ),
        "expected NotFound, got {err:?}"
    );
}

#[tokio::test]
async fn purge_account_leaves_other_tenants_untouched() {
    let db = TestDb::new().await;
    let pool = db.pool().clone();
    let victim = UserFactory::new().insert(&pool).await;
    let bystander = UserFactory::new().insert(&pool).await;
    DocumentFactory::new(victim.id).insert(&pool).await;
    DocumentFactory::new(bystander.id).insert(&pool).await;

    PgAccountPurgeRepository::new(pool.clone())
        .purge_account(victim.id)
        .await
        .unwrap();

    let bystander_users: i64 = sqlx::query_scalar("SELECT count(*) FROM users WHERE id = $1")
        .bind(bystander.id.into_uuid())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(bystander_users, 1);
    let bystander_docs: i64 =
        sqlx::query_scalar("SELECT count(*) FROM documents WHERE user_id = $1")
            .bind(bystander.id.into_uuid())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(bystander_docs, 1);
}
