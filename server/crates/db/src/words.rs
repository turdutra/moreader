//! The words a user looked up (ADR 0039 slice 7). Every function takes the `user_id` and only
//! touches that user's rows. Whether a word still leads to its book is decided by [`Access`]: the
//! ids are shown only for a work and an item the user may see now.

use sqlx::{AssertSqlSafe, FromRow};

use crate::access::Access;
use crate::{Db, Result};

/// The most words one user keeps.
pub const MAX_WORDS: i64 = 20_000;

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Word {
    pub id: String,
    pub word: String,
    pub language: String,
    pub sentence: Option<String>,
    pub known: bool,
    pub count: i64,
    /// The book, when the user may see it now; `work_title` stays without it.
    pub work_id: Option<i64>,
    pub work_title: Option<String>,
    pub item_id: Option<i64>,
    pub locator_json: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// What was looked up.
#[derive(Debug, Clone)]
pub struct NewWord<'a> {
    /// The id the client made, or the one made for it.
    pub id: &'a str,
    pub word: &'a str,
    pub word_key: &'a str,
    pub language: &'a str,
    pub lang_key: &'a str,
    pub sentence: Option<&'a str>,
    /// An item the caller may see, with the place in it.
    pub item_id: Option<i64>,
    pub locator_json: Option<&'a str>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saved {
    Created(Box<Word>),
    /// The user had it: counted again, or (the same id sent twice) left as it was.
    Existing(Box<Word>),
    /// [`MAX_WORDS`] are kept.
    Full,
}

/// The columns of a [`Word`] over `user_words u`, its item `i` and work `w`.
fn select(access: &Access) -> String {
    // A missing row must not pass: `NULL NOT IN (an empty set)` is true in SQL.
    let work = format!("(w.id IS NOT NULL AND {})", access.work_cond("w"));
    let item = format!("(i.id IS NOT NULL AND {})", access.item_cond("i"));
    // A word with an item belongs to the item's work now (merges and splits move items).
    format!(
        "SELECT u.id, u.word, u.language, u.sentence, u.known, u.count,
            CASE WHEN {work} THEN w.id END AS work_id,
            CASE WHEN {work} THEN w.title ELSE u.work_title END AS work_title,
            CASE WHEN {work} AND {item} THEN i.id END AS item_id,
            CASE WHEN {work} AND {item} THEN u.locator_json END AS locator_json,
            u.created_at, u.updated_at
         FROM user_words u
         LEFT JOIN items i ON i.id = u.item_id
         LEFT JOIN works w ON w.id = COALESCE(i.work_id, u.work_id)"
    )
}

pub async fn get(db: &Db, access: &Access, id: &str) -> Result<Option<Word>> {
    let sql = format!("{} WHERE u.user_id = ?1 AND u.id = ?2", select(access));
    Ok(sqlx::query_as(AssertSqlSafe(sql))
        .bind(access.user_id)
        .bind(id)
        .fetch_optional(db.pool())
        .await?)
}

/// A page of the user's words, the latest look-up first, and how many there are. `search` is folded
/// as `search` is stored ([`search_key`]).
pub async fn list(
    db: &Db,
    access: &Access,
    search: Option<&str>,
    known: Option<bool>,
    limit: i64,
    offset: i64,
) -> Result<(i64, Vec<Word>)> {
    let pattern = search.map(search_key).filter(|s| !s.is_empty()).map(|s| {
        let escaped = s
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        format!("%{escaped}%")
    });
    let filter = "u.user_id = ?1 AND (?2 IS NULL OR u.search LIKE ?2 ESCAPE '\\')
         AND (?3 IS NULL OR u.known = ?3)";
    let mut tx = db.pool().begin().await?;
    let total: i64 = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT COUNT(*) FROM user_words u WHERE {filter}"
    )))
    .bind(access.user_id)
    .bind(&pattern)
    .bind(known)
    .fetch_one(&mut *tx)
    .await?;
    let sql = format!(
        "{} WHERE {filter} ORDER BY u.looked_at DESC, u.id LIMIT ?4 OFFSET ?5",
        select(access)
    );
    let rows = sqlx::query_as(AssertSqlSafe(sql))
        .bind(access.user_id)
        .bind(&pattern)
        .bind(known)
        .bind(limit)
        .bind(offset)
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((total, rows))
}

/// What the search box matches against, and how its text is folded.
pub fn search_key(text: &str) -> String {
    domain::words::word_key(text)
}

/// Keep a word. The item, when given, must be one the caller checked.
pub async fn save(db: &Db, access: &Access, new: &NewWord<'_>, now: i64) -> Result<Saved> {
    let user_id = access.user_id;
    // IMMEDIATE: the same word from two devices at once is one row, counted twice.
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let book: Option<(i64, String)> =
        match new.item_id {
            Some(item) => sqlx::query_as(
                "SELECT w.id, w.title FROM items i JOIN works w ON w.id = i.work_id WHERE i.id = ?",
            )
            .bind(item)
            .fetch_optional(&mut *tx)
            .await?,
            None => None,
        };
    // The same id again is a repeated upload: nothing changes.
    let repeated: Option<String> =
        sqlx::query_scalar("SELECT id FROM user_words WHERE user_id = ? AND id = ?")
            .bind(user_id)
            .bind(new.id)
            .fetch_optional(&mut *tx)
            .await?;
    let same: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT id, sentence, work_title FROM user_words
         WHERE user_id = ? AND lang_key = ? AND word_key = ?",
    )
    .bind(user_id)
    .bind(new.lang_key)
    .bind(new.word_key)
    .fetch_optional(&mut *tx)
    .await?;
    let (id, created) = match (repeated, same) {
        (Some(id), _) => (id, false),
        (None, Some((id, sentence, title))) => {
            let sentence = new.sentence.map(str::to_owned).or(sentence);
            let title = book.as_ref().map(|(_, t)| t.clone()).or(title);
            let search = search_key(&search_text(
                new.word,
                sentence.as_deref(),
                title.as_deref(),
            ));
            // The newest sentence and place; without a new one the old stays.
            sqlx::query(
                "UPDATE user_words SET count = count + 1, sentence = ?3, work_title = ?4,
                     search = ?5, updated_at = ?6, looked_at = ?6,
                     work_id = CASE WHEN ?7 IS NULL THEN work_id ELSE ?8 END,
                     item_id = CASE WHEN ?7 IS NULL THEN item_id ELSE ?7 END,
                     locator_json = CASE WHEN ?7 IS NULL THEN locator_json ELSE ?9 END
                 WHERE user_id = ?1 AND id = ?2",
            )
            .bind(user_id)
            .bind(&id)
            .bind(&sentence)
            .bind(&title)
            .bind(search)
            .bind(now)
            .bind(new.item_id)
            .bind(book.as_ref().map(|(w, _)| *w))
            .bind(new.locator_json)
            .execute(&mut *tx)
            .await?;
            (id, false)
        }
        (None, None) => {
            let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM user_words WHERE user_id = ?")
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await?;
            if kept >= MAX_WORDS {
                return Ok(Saved::Full);
            }
            let title = book.as_ref().map(|(_, t)| t.as_str());
            sqlx::query(
                "INSERT INTO user_words (user_id, id, word, language, word_key, lang_key, sentence,
                     work_id, item_id, work_title, locator_json, search, created_at, updated_at,
                     looked_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13, ?13)",
            )
            .bind(user_id)
            .bind(new.id)
            .bind(new.word)
            .bind(new.language)
            .bind(new.word_key)
            .bind(new.lang_key)
            .bind(new.sentence)
            .bind(book.as_ref().map(|(w, _)| *w))
            .bind(new.item_id)
            .bind(title)
            .bind(new.locator_json)
            .bind(search_key(&search_text(new.word, new.sentence, title)))
            .bind(now)
            .execute(&mut *tx)
            .await?;
            (new.id.to_owned(), true)
        }
    };
    tx.commit().await?;
    let word = get(db, access, &id)
        .await?
        .ok_or(sqlx::Error::RowNotFound)?;
    Ok(if created {
        Saved::Created(Box::new(word))
    } else {
        Saved::Existing(Box::new(word))
    })
}

fn search_text(word: &str, sentence: Option<&str>, title: Option<&str>) -> String {
    format!(
        "{word} {} {}",
        sentence.unwrap_or_default(),
        title.unwrap_or_default()
    )
}

/// Mark a word as known or not. `false`: the user has no such word.
pub async fn set_known(db: &Db, user_id: i64, id: &str, known: bool, now: i64) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE user_words SET known = ?3, updated_at = ?4 WHERE user_id = ?1 AND id = ?2",
    )
    .bind(user_id)
    .bind(id)
    .bind(known)
    .bind(now)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}

pub async fn delete(db: &Db, user_id: i64, id: &str) -> Result<bool> {
    let done = sqlx::query("DELETE FROM user_words WHERE user_id = ? AND id = ?")
        .bind(user_id)
        .bind(id)
        .execute(db.pool())
        .await?;
    Ok(done.rows_affected() > 0)
}
