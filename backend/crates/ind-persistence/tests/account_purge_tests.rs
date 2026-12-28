#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod account_purge_tests {
    mod cascade;
    mod common;
    mod purge_account;
    mod queue_payloads;
    mod seeded_purge;
}
