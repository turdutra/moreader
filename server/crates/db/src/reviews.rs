//! Reviews: one row per user and work holding a star rating, some text, or both (ADR 0006: they
//! belong to the work, so the ebook and the audiobook share them).
//!
//! Visibility: a review is shown to the other users of the server ([`list_public`]) unless its
//! author marked it `private`. Deleting a review keeps a tombstone (`deleted_at`) for the changes
//! feed; every function here except [`changed_since`] ignores tombstones.
//!
//! [`move_reviews_and_reads`] (or its `_tx` form) is what a merge of two works must call; see
//! `edit::merge_works`.

use sqlx::{FromRow, Sqlite, Transaction};

use crate::{Db, Error, Result};

/// The longest review text, in characters.
pub const MAX_BODY_CHARS: usize = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Review {
    pub user_id: i64,
    pub work_id: i64,
    /// 1 to 10 (0.5 to 5 stars); `None` for a review that is only text.
    pub rating_half_stars: Option<i64>,
    pub body: String,
    pub private: bool,
    pub created_at: i64,
    pub updated_at: i64,
    /// Set on a tombstone (only [`changed_since`] returns those).
    pub deleted_at: Option<i64>,
}

/// What [`upsert`] stores. It replaces the whole review.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewReview {
    pub rating_half_stars: Option<i64>,
    pub body: String,
    pub private: bool,
}

/// Check and clean a review: the rating is 1 to 10, line endings become `\n`, the text is
/// trimmed and at most [`MAX_BODY_CHARS`] long, and there is a rating or some text.
pub fn normalize(new: &NewReview) -> Result<NewReview> {
    if let Some(r) = new.rating_half_stars
        && !(1..=10).contains(&r)
    {
        return Err(Error::Invalid(
            "rating_half_stars must be from 1 (half a star) to 10 (five stars).".into(),
        ));
    }
    let body = new.body.replace("\r\n", "\n").replace('\r', "\n");
    let body = body.trim().to_owned();
    if body.chars().count() > MAX_BODY_CHARS {
        return Err(Error::Invalid(format!(
            "The review can have at most {MAX_BODY_CHARS} characters."
        )));
    }
    if new.rating_half_stars.is_none() && body.is_empty() {
        return Err(Error::Invalid(
            "A review needs a rating or some text. Delete it to remove it.".into(),
        ));
    }
    Ok(NewReview {
        rating_half_stars: new.rating_half_stars,
        body,
        private: new.private,
    })
}

/// The user's own review of a work.
pub async fn get(db: &Db, user_id: i64, work_id: i64) -> Result<Option<Review>> {
    let review = sqlx::query_as(
        "SELECT * FROM reviews WHERE user_id = ? AND work_id = ? AND deleted_at IS NULL",
    )
    .bind(user_id)
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(review)
}

/// Create or replace the user's review of a work ([`normalize`] decides what is accepted; a bad
/// one gives [`Error::Invalid`]). Writing over a deleted review starts a new one. An unknown work
/// is a foreign key failure ([`Error::Sqlx`]): check [`crate::reads::work_exists`] first.
pub async fn upsert(
    db: &Db,
    user_id: i64,
    work_id: i64,
    new: &NewReview,
    now: i64,
) -> Result<Review> {
    let new = normalize(new)?;
    let review = sqlx::query_as(
        "INSERT INTO reviews (user_id, work_id, rating_half_stars, body, private,
                              created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT (user_id, work_id) DO UPDATE SET
             rating_half_stars = excluded.rating_half_stars,
             body = excluded.body,
             private = excluded.private,
             created_at = CASE WHEN reviews.deleted_at IS NULL
                               THEN reviews.created_at ELSE excluded.created_at END,
             updated_at = excluded.updated_at,
             deleted_at = NULL
         RETURNING *",
    )
    .bind(user_id)
    .bind(work_id)
    .bind(new.rating_half_stars)
    .bind(&new.body)
    .bind(new.private)
    .bind(now)
    .fetch_one(db.pool())
    .await?;
    Ok(review)
}

/// Delete the user's review of a work (it stays as an empty tombstone for sync). False if there
/// is none.
pub async fn delete(db: &Db, user_id: i64, work_id: i64, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE reviews
         SET deleted_at = ?1, updated_at = ?1, rating_half_stars = NULL, body = '', private = 0
         WHERE user_id = ?2 AND work_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(user_id)
    .bind(work_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

/// A review as the other users of the server see it.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct PublicReview {
    pub username: String,
    pub rating_half_stars: Option<i64>,
    pub body: String,
    pub created_at: i64,
    pub updated_at: i64,
}

/// The reviews of a work by everyone except `except_user_id`, leaving out private ones and
/// deleted ones. Most recently changed first.
pub async fn list_public(db: &Db, work_id: i64, except_user_id: i64) -> Result<Vec<PublicReview>> {
    let reviews = sqlx::query_as(
        "SELECT u.username, r.rating_half_stars, r.body, r.created_at, r.updated_at
         FROM reviews r JOIN users u ON u.id = r.user_id
         WHERE r.work_id = ? AND r.user_id <> ? AND r.private = 0 AND r.deleted_at IS NULL
         ORDER BY r.updated_at DESC, u.username COLLATE NOCASE",
    )
    .bind(work_id)
    .bind(except_user_id)
    .fetch_all(db.pool())
    .await?;
    Ok(reviews)
}

/// Every review of the user that changed at or after `since` (unix seconds), tombstones included
/// (`deleted_at` set), oldest change first. For the sync feed.
pub async fn changed_since(
    db: &Db,
    access: &crate::access::Access,
    since: i64,
) -> Result<Vec<Review>> {
    let reviews = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.* FROM reviews r JOIN works w ON w.id = r.work_id
         WHERE r.user_id = ? AND r.updated_at >= ? AND {}
         ORDER BY r.updated_at, r.work_id",
        access.work_cond("w")
    )))
    .bind(access.user_id)
    .bind(since)
    .fetch_all(db.pool())
    .await?;
    Ok(reviews)
}

/// What [`move_reviews_and_reads`] did, in rows (tombstones count).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MoveCounts {
    pub reviews_moved: u64,
    /// Reviews of `from_work` thrown away because the same user had one on `to_work` that wins.
    pub reviews_dropped: u64,
    pub reads_moved: u64,
    /// Reads of either work deleted because they would have been a second open read.
    pub reads_dropped: u64,
}

/// Move every review and read of `from_work` to `to_work` (for merging two works: call it before
/// deleting `from_work`, whose rows would cascade away). In one transaction. Rows get the new
/// `updated_at = now`, so the changes feed shows them.
///
/// Conflicts, per user:
/// - **reviews** (one per user and work): a live review beats a deleted one; between two live
///   reviews the newer (`updated_at`) wins, and `to_work`'s on a tie. The loser is dropped.
/// - **open reads** (one `want` or `reading` per user and work): `reading` beats `want`, and
///   `to_work`'s wins on a tie. The loser is deleted (it stays as a tombstone).
///
/// Finished and abandoned reads never conflict: a re-read is just another row. Moving a work onto
/// itself does nothing. A missing `to_work` is a foreign key failure ([`Error::Sqlx`]).
pub async fn move_reviews_and_reads(
    db: &Db,
    from_work: i64,
    to_work: i64,
    now: i64,
) -> Result<MoveCounts> {
    if from_work == to_work {
        return Ok(MoveCounts::default());
    }
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let counts = move_reviews_and_reads_tx(&mut tx, from_work, to_work, now).await?;
    tx.commit().await?;
    Ok(counts)
}

/// [`move_reviews_and_reads`] inside a transaction the caller owns (so a merge moves the items,
/// the reviews and the reads, and deletes the old work, all or nothing). The caller commits.
pub async fn move_reviews_and_reads_tx(
    tx: &mut Transaction<'_, Sqlite>,
    from_work: i64,
    to_work: i64,
    now: i64,
) -> Result<MoveCounts> {
    let mut counts = MoveCounts::default();
    if from_work == to_work {
        return Ok(counts);
    }

    let from_reviews: Vec<Review> = sqlx::query_as("SELECT * FROM reviews WHERE work_id = ?")
        .bind(from_work)
        .fetch_all(&mut **tx)
        .await?;
    for from in from_reviews {
        let to: Option<Review> =
            sqlx::query_as("SELECT * FROM reviews WHERE user_id = ? AND work_id = ?")
                .bind(from.user_id)
                .bind(to_work)
                .fetch_optional(&mut **tx)
                .await?;
        let from_wins = match &to {
            None => true,
            Some(to) => match (from.deleted_at.is_none(), to.deleted_at.is_none()) {
                (true, true) => from.updated_at > to.updated_at,
                (from_live, _) => from_live,
            },
        };
        if from_wins {
            if to.is_some() {
                sqlx::query("DELETE FROM reviews WHERE user_id = ? AND work_id = ?")
                    .bind(from.user_id)
                    .bind(to_work)
                    .execute(&mut **tx)
                    .await?;
                counts.reviews_dropped += 1;
            }
            sqlx::query(
                "UPDATE reviews SET work_id = ?, updated_at = ? WHERE user_id = ? AND work_id = ?",
            )
            .bind(to_work)
            .bind(now)
            .bind(from.user_id)
            .bind(from_work)
            .execute(&mut **tx)
            .await?;
            counts.reviews_moved += 1;
        } else {
            sqlx::query("DELETE FROM reviews WHERE user_id = ? AND work_id = ?")
                .bind(from.user_id)
                .bind(from_work)
                .execute(&mut **tx)
                .await?;
            counts.reviews_dropped += 1;
        }
    }

    // Users with an open read on both works: delete the weaker one before the move, so the
    // "one open read" index holds.
    let both: Vec<(i64, i64, String, String)> = sqlx::query_as(
        "SELECT f.id, t.id, f.status, t.status
         FROM reads f JOIN reads t ON t.user_id = f.user_id
         WHERE f.work_id = ?1 AND t.work_id = ?2
           AND f.status IN ('want', 'reading') AND t.status IN ('want', 'reading')
           AND f.deleted_at IS NULL AND t.deleted_at IS NULL",
    )
    .bind(from_work)
    .bind(to_work)
    .fetch_all(&mut **tx)
    .await?;
    for (from_id, to_id, from_status, to_status) in both {
        let loser = if from_status == "reading" && to_status == "want" {
            to_id
        } else {
            from_id
        };
        sqlx::query("UPDATE reads SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2")
            .bind(now)
            .bind(loser)
            .execute(&mut **tx)
            .await?;
        counts.reads_dropped += 1;
    }
    let moved = sqlx::query("UPDATE reads SET work_id = ?, updated_at = ? WHERE work_id = ?")
        .bind(to_work)
        .bind(now)
        .bind(from_work)
        .execute(&mut **tx)
        .await?;
    counts.reads_moved = moved.rows_affected();

    Ok(counts)
}
