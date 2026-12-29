//! A write that is not in a transaction is committed when its statement ends, and that can fail (a
//! full disk). Whoever wrote must hear of it, or a phone takes its position for saved and forgets it.

use db::progress::{self, NewProgress};
use db::reads::{self, NewRead, ReadStatus};
use db::reviews::{self, NewReview};
use db::{Db, UserRole, devices, users};

/// Statements succeed and their commit fails: with foreign keys checked at the commit, a row that
/// points at nothing does that.
async fn commits_fail(db: &Db) {
    sqlx::query("PRAGMA defer_foreign_keys = 1")
        .execute(db.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn a_write_whose_commit_fails_is_an_error() {
    let db = Db::open_in_memory().await.unwrap();
    let user = users::create(&db, "ann", "h", UserRole::User)
        .await
        .unwrap()
        .id;
    let position = NewProgress {
        locator_json: "{}".into(),
        percent: 1.0,
        position_s: None,
        updated_at: 1,
        device_id: None,
    };
    commits_fail(&db).await;
    assert!(progress::put(&db, user, 99, &position, 1).await.is_err());
    commits_fail(&db).await;
    assert!(devices::create(&db, 99, "phone", "t").await.is_err());
    commits_fail(&db).await;
    let read = NewRead {
        status: ReadStatus::Reading,
        started_on: None,
        finished_on: None,
        format_hint: None,
    };
    assert!(reads::insert(&db, user, 99, &read, 1).await.is_err());
    commits_fail(&db).await;
    let review = NewReview {
        rating_half_stars: Some(8),
        body: String::new(),
    };
    assert!(reviews::upsert(&db, user, 99, &review, 1).await.is_err());

    for table in ["progress", "devices", "reads", "reviews"] {
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(rows, 0, "{table}");
    }
}

/// sqlx's `fetch_one` and `fetch_optional` stop at the first row and keep quiet about the commit after
/// it. In a transaction that is fine: its own commit says it.
#[test]
fn a_returning_statement_outside_of_a_transaction_is_fetched_to_its_end() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut statements = 0;
    for entry in std::fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for statement in text.split("sqlx::query").skip(1) {
            let statement = statement.split(".await").next().unwrap();
            if !statement.contains("RETURNING") {
                continue;
            }
            statements += 1;
            let first_row_only =
                statement.contains(".fetch_one(") || statement.contains(".fetch_optional(");
            assert!(
                !first_row_only || statement.contains("tx)"),
                "{}: use fetch_all: {statement}",
                path.display()
            );
        }
    }
    assert!(statements > 20, "the statements are found: {statements}");
}
