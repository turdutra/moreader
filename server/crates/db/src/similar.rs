//! Similar books and recommendations (ADR 0027): the cache of what Hardcover said about books,
//! the queue of lists somebody waits for, and the questions about the library. Everything about
//! the library is asked for one viewer through [`crate::access`].

use std::collections::HashMap;

use sqlx::FromRow;

use crate::access::Access;
use crate::{Db, Result};

/// Ids as the JSON array the queries take apart with `json_each`.
fn json<T: std::fmt::Display>(ids: &[T]) -> String {
    let list: Vec<String> = ids.iter().map(ToString::to_string).collect();
    format!("[{}]", list.join(","))
}

fn texts(list: &[String]) -> String {
    crate::works::string_array_json(list)
}

/// The Hardcover id of the latest applied match of a work, if that was at Hardcover.
pub async fn applied_hardcover_id(db: &Db, work_id: i64) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT CAST(external_id AS INTEGER) FROM metadata_sources
         WHERE work_id = ?1 AND provider = 'hardcover' AND applied_at =
             (SELECT MAX(applied_at) FROM metadata_sources WHERE work_id = ?1)
         ORDER BY id DESC LIMIT 1",
    )
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?)
}

/// What a look-up of a work's Hardcover id gave.
#[derive(Debug, Clone, FromRow)]
pub struct Resolution {
    pub hardcover_id: Option<i64>,
    pub basis: String,
    pub failed: bool,
    pub checked_at: i64,
}

pub async fn resolution(db: &Db, work_id: i64) -> Result<Option<Resolution>> {
    Ok(sqlx::query_as(
        "SELECT hardcover_id, basis, failed, checked_at FROM similar_work_ids WHERE work_id = ?",
    )
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn put_resolution(db: &Db, work_id: i64, r: &Resolution) -> Result<()> {
    sqlx::query(
        "INSERT OR REPLACE INTO similar_work_ids
             (work_id, hardcover_id, basis, failed, checked_at)
         SELECT ?1, ?2, ?3, ?4, ?5 WHERE EXISTS (SELECT 1 FROM works WHERE id = ?1)",
    )
    .bind(work_id)
    .bind(r.hardcover_id)
    .bind(&r.basis)
    .bind(r.failed)
    .bind(r.checked_at)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// How the last fetch of a list went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    Empty,
    Failed,
}

#[derive(Debug, Clone)]
pub struct List {
    pub fetched_at: i64,
    pub outcome: Outcome,
    /// Closest first.
    pub book_ids: Vec<i64>,
}

pub async fn list(db: &Db, hardcover_id: i64) -> Result<Option<List>> {
    let row: Option<(i64, String, String)> = sqlx::query_as(
        "SELECT fetched_at, outcome, book_ids FROM similar_lists WHERE hardcover_id = ?",
    )
    .bind(hardcover_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(row.map(|(fetched_at, outcome, ids)| List {
        fetched_at,
        outcome: match outcome.as_str() {
            "ok" => Outcome::Ok,
            "empty" => Outcome::Empty,
            _ => Outcome::Failed,
        },
        book_ids: serde_json::from_str(&ids).unwrap_or_default(),
    }))
}

/// A book of a list, as Hardcover described it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Book {
    pub hardcover_id: i64,
    pub title: String,
    pub authors: Vec<String>,
    pub published_year: Option<i64>,
    pub description: Option<String>,
    pub slug: String,
    pub image_url: Option<String>,
    pub isbns: Vec<String>,
    pub asins: Vec<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
}

/// Store a fetched list and its books. An empty one is `Empty`.
pub async fn store_list(
    db: &Db,
    hardcover_id: i64,
    book_ids: &[i64],
    books: &[Book],
    now: i64,
) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for b in books {
        sqlx::query(
            "INSERT OR REPLACE INTO similar_books (hardcover_id, title, authors, published_year,
                 description, slug, image_url, isbns, asins, series, series_index)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(b.hardcover_id)
        .bind(&b.title)
        .bind(texts(&b.authors))
        .bind(b.published_year)
        .bind(&b.description)
        .bind(&b.slug)
        .bind(&b.image_url)
        .bind(texts(&b.isbns))
        .bind(texts(&b.asins))
        .bind(&b.series)
        .bind(b.series_index)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT OR REPLACE INTO similar_lists (hardcover_id, fetched_at, outcome, book_ids)
         VALUES (?, ?, ?, ?)",
    )
    .bind(hardcover_id)
    .bind(now)
    .bind(if book_ids.is_empty() { "empty" } else { "ok" })
    .bind(json(book_ids))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

/// A fetch failed: remember when, and keep the ids of the last good list.
pub async fn fail_list(db: &Db, hardcover_id: i64, now: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO similar_lists (hardcover_id, fetched_at, outcome) VALUES (?, ?, 'failed')
         ON CONFLICT (hardcover_id) DO UPDATE SET fetched_at = excluded.fetched_at,
             outcome = 'failed'",
    )
    .bind(hardcover_id)
    .bind(now)
    .execute(db.pool())
    .await?;
    Ok(())
}

#[derive(FromRow)]
struct BookRow {
    hardcover_id: i64,
    title: String,
    authors: String,
    published_year: Option<i64>,
    description: Option<String>,
    slug: String,
    image_url: Option<String>,
    isbns: String,
    asins: String,
    series: Option<String>,
    series_index: Option<f64>,
}

/// The stored books among these ids.
pub async fn books(db: &Db, ids: &[i64]) -> Result<HashMap<i64, Book>> {
    let rows: Vec<BookRow> = sqlx::query_as(
        "SELECT * FROM similar_books WHERE hardcover_id IN (SELECT value FROM json_each(?))",
    )
    .bind(json(ids))
    .fetch_all(db.pool())
    .await?;
    let parse = |t: &str| serde_json::from_str::<Vec<String>>(t).unwrap_or_default();
    Ok(rows
        .into_iter()
        .map(|r| {
            let book = Book {
                hardcover_id: r.hardcover_id,
                title: r.title,
                authors: parse(&r.authors),
                published_year: r.published_year,
                description: r.description,
                slug: r.slug,
                image_url: r.image_url,
                isbns: parse(&r.isbns),
                asins: parse(&r.asins),
                series: r.series,
                series_index: r.series_index,
            };
            (r.hardcover_id, book)
        })
        .collect())
}

/// Ask for the list of a work. Asking twice keeps the more urgent priority.
pub async fn enqueue(db: &Db, work_id: i64, priority: i64, now: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO similar_queue (work_id, priority, requested_at)
         SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM works WHERE id = ?1)
         ON CONFLICT (work_id) DO UPDATE SET priority = MIN(priority, excluded.priority)",
    )
    .bind(work_id)
    .bind(priority)
    .bind(now)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// The work whose list is due next, of those at most this far down the queue.
pub async fn next_queued(db: &Db, max_priority: i64) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT work_id FROM similar_queue WHERE priority <= ?
         ORDER BY priority, requested_at, work_id LIMIT 1",
    )
    .bind(max_priority)
    .fetch_optional(db.pool())
    .await?)
}

pub async fn dequeue(db: &Db, work_id: i64) -> Result<()> {
    sqlx::query("DELETE FROM similar_queue WHERE work_id = ?")
        .bind(work_id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// Remove the lists fetched before `before` that are of no work's book, and the books no list
/// names. Returns how many rows went.
pub async fn purge(db: &Db, before: i64) -> Result<u64> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let lists = sqlx::query(
        "DELETE FROM similar_lists WHERE fetched_at < ?
           AND hardcover_id NOT IN
               (SELECT hardcover_id FROM similar_work_ids WHERE hardcover_id IS NOT NULL)
           AND hardcover_id NOT IN
               (SELECT CAST(external_id AS INTEGER) FROM metadata_sources
                WHERE provider = 'hardcover' AND applied_at IS NOT NULL)",
    )
    .bind(before)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let books = sqlx::query(
        "DELETE FROM similar_books WHERE hardcover_id NOT IN
             (SELECT j.value FROM similar_lists l, json_each(l.book_ids) j)",
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(lists + books)
}

pub async fn requests_on(db: &Db, day: i64) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT requests FROM similar_usage WHERE day = ?")
            .bind(day)
            .fetch_optional(db.pool())
            .await?
            .unwrap_or(0),
    )
}

pub async fn count_request(db: &Db, day: i64) -> Result<()> {
    sqlx::query(
        "INSERT INTO similar_usage (id, day, requests) VALUES (1, ?1, 1)
         ON CONFLICT (id) DO UPDATE SET
             requests = CASE WHEN day = ?1 THEN requests + 1 ELSE 1 END, day = ?1",
    )
    .bind(day)
    .execute(db.pool())
    .await?;
    Ok(())
}

/// SQL: `shown` is true when the viewer may be offered the work `w`: in their catalogue and not
/// hidden by them.
fn shown_sql(access: &Access) -> String {
    format!("({} AND {})", access.work_cond("w"), access.shown_cond("w"))
}

/// The works the viewer knows that are one of these Hardcover books: (book id, work id, may be
/// offered).
pub async fn works_by_hardcover_id(
    db: &Db,
    access: &Access,
    ids: &[i64],
) -> Result<Vec<(i64, i64, bool)>> {
    let sql = format!(
        "WITH hc (work_id, book_id) AS (
             SELECT m.work_id, CAST(m.external_id AS INTEGER) FROM metadata_sources m
             WHERE m.provider = 'hardcover'
               AND m.external_id IN (SELECT CAST(value AS TEXT) FROM json_each(?1))
               AND m.applied_at =
                   (SELECT MAX(applied_at) FROM metadata_sources x WHERE x.work_id = m.work_id)
             UNION
             SELECT s.work_id, s.hardcover_id FROM similar_work_ids s
             WHERE s.hardcover_id IN (SELECT value FROM json_each(?1))
         )
         SELECT hc.book_id, w.id, {shown} FROM hc JOIN works w ON w.id = hc.work_id
         WHERE {known} ORDER BY w.id",
        shown = shown_sql(access),
        known = access.own_work_cond("w"),
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(json(ids))
        .fetch_all(db.pool())
        .await?)
}

/// A work that may be one of the suggested books, to be compared by title or identifier.
#[derive(Debug, Clone, FromRow)]
pub struct Known {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    /// May be offered to the viewer (else it is only left out).
    pub shown: bool,
    #[sqlx(skip)]
    pub authors: Vec<String>,
}

/// The works the viewer knows with one of these title keys, ISBNs or ASINs.
pub async fn works_matching(
    db: &Db,
    access: &Access,
    title_keys: &[String],
    isbns: &[String],
    asins: &[String],
) -> Result<Vec<Known>> {
    let sql = format!(
        "SELECT w.id, w.title, w.subtitle, w.isbn, w.asin, {shown} AS shown FROM works w
         WHERE w.id IN (
                 SELECT id FROM works WHERE title_key IN (SELECT value FROM json_each(?1))
                 UNION SELECT id FROM works WHERE isbn IN (SELECT value FROM json_each(?2))
                 UNION SELECT id FROM works WHERE asin IN (SELECT value FROM json_each(?3)))
           AND {known} ORDER BY w.id",
        shown = shown_sql(access),
        known = access.own_work_cond("w"),
    );
    let mut works: Vec<Known> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(texts(title_keys))
        .bind(texts(isbns))
        .bind(texts(asins))
        .fetch_all(db.pool())
        .await?;
    let ids: Vec<i64> = works.iter().map(|w| w.id).collect();
    let credits: Vec<(i64, String)> = sqlx::query_as(
        "SELECT wa.work_id, a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.role = 'author' AND wa.work_id IN (SELECT value FROM json_each(?))
         ORDER BY wa.work_id, wa.position",
    )
    .bind(json(&ids))
    .fetch_all(db.pool())
    .await?;
    let mut by_work: HashMap<i64, Vec<String>> = HashMap::new();
    for (work, name) in credits {
        by_work.entry(work).or_default().push(name);
    }
    for work in &mut works {
        work.authors = by_work.remove(&work.id).unwrap_or_default();
    }
    Ok(works)
}

/// A work of the viewer's library as suggestions see it.
#[derive(Debug, Clone)]
pub struct Shelf {
    pub id: i64,
    pub title: String,
    pub series_id: Option<i64>,
    pub series_name: Option<String>,
    pub series_index: Option<f64>,
    pub genres: Vec<String>,
    pub tags: Vec<String>,
    pub authors: Vec<i64>,
}

/// Every work that may be offered to the viewer.
pub async fn shelves(db: &Db, access: &Access) -> Result<Vec<Shelf>> {
    // One text for all of them: a row for each of tens of thousands of works costs more to hand
    // over than to find.
    let sql = format!(
        "SELECT json_group_array(json_array(
             w.id, w.title, w.series_id, s.name,
             CASE WHEN abs(w.series_index) < 1e15 THEN w.series_index END,
             json(w.genres), json(w.tags),
             json((SELECT json_group_array(wa.author_id) FROM work_authors wa
                   WHERE wa.work_id = w.id AND wa.role = 'author'))))
         FROM works w INDEXED BY works_shelf LEFT JOIN series s ON s.id = w.series_id WHERE {}",
        shown_sql(access)
    );
    let text: String = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_one(db.pool())
        .await?;
    type Row = (
        i64,
        String,
        Option<i64>,
        Option<String>,
        Option<f64>,
        Vec<String>,
        Vec<String>,
        Vec<i64>,
    );
    let rows: Vec<Row> = match serde_json::from_str(&text) {
        Ok(rows) => rows,
        // One odd row must not take the suggestions of everybody away: leave out those rows.
        Err(error) => {
            let all: Vec<serde_json::Value> =
                serde_json::from_str(&text).map_err(|e| sqlx::Error::Decode(Box::new(e)))?;
            let found = all.len();
            let good: Vec<Row> = all
                .into_iter()
                .filter_map(|row| serde_json::from_value(row).ok())
                .collect();
            tracing::warn!(
                %error,
                left_out = found - good.len(),
                "works with unreadable genres or tags are left out of the suggestions"
            );
            good
        }
    };
    Ok(rows
        .into_iter()
        .map(
            |(id, title, series_id, series_name, series_index, genres, tags, authors)| Shelf {
                id,
                title,
                series_id,
                series_name,
                series_index,
                genres,
                tags,
                authors,
            },
        )
        .collect())
}

/// A liked book the suggestions start from.
#[derive(Debug, Clone, FromRow)]
pub struct Liked {
    pub work_id: i64,
    pub title: String,
    pub rating: i64,
}

/// The best and latest books the viewer rated 4 stars or more, among those that may be offered.
pub async fn liked(db: &Db, access: &Access, limit: i64) -> Result<Vec<Liked>> {
    let sql = format!(
        "SELECT w.id AS work_id, w.title, r.rating_half_stars AS rating
         FROM reviews r JOIN works w ON w.id = r.work_id
         WHERE r.user_id = {user} AND r.deleted_at IS NULL AND r.rating_half_stars >= 8
           AND {shown}
         ORDER BY r.rating_half_stars DESC, r.updated_at DESC, w.id LIMIT ?",
        user = access.user_id,
        shown = shown_sql(access),
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(limit)
        .fetch_all(db.pool())
        .await?)
}

/// A work the viewer read (any read but "want") or liked: never recommended again.
#[derive(Debug, Clone, FromRow)]
pub struct Done {
    pub work_id: i64,
    pub series_name: Option<String>,
    pub series_index: Option<f64>,
}

/// The viewer's own reads and liked books (ids and places in series only).
pub async fn done(db: &Db, user_id: i64) -> Result<Vec<Done>> {
    Ok(sqlx::query_as(
        "SELECT w.id AS work_id, s.name AS series_name, w.series_index
         FROM works w LEFT JOIN series s ON s.id = w.series_id
         WHERE w.id IN (
             SELECT work_id FROM reads
             WHERE user_id = ?1 AND deleted_at IS NULL AND status <> 'want'
             UNION SELECT work_id FROM reviews
             WHERE user_id = ?1 AND deleted_at IS NULL AND rating_half_stars >= 8)",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::works::{NewWork, insert};

    /// The whole library is read as one JSON text: what one book says must not break it.
    #[tokio::test]
    async fn one_odd_book_does_not_take_the_suggestions_away() {
        let db = Db::open_in_memory().await.unwrap();
        let mut ids = Vec::new();
        for title in ["Good", "Far too far", "Odd list"] {
            let new = NewWork {
                title: title.into(),
                series_index: (title == "Far too far").then_some(f64::INFINITY),
                ..NewWork::default()
            };
            ids.push(insert(&db, &new).await.unwrap());
        }
        let found = async || {
            let mut found = shelves(&db, &Access::unrestricted(1)).await.unwrap();
            found.sort_by_key(|s| s.id);
            found
                .into_iter()
                .map(|s| (s.id, s.series_index))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            found().await,
            [(ids[0], None), (ids[1], None), (ids[2], None)]
        );
        sqlx::query("UPDATE works SET tags = '[1, null]' WHERE id = ?")
            .bind(ids[2])
            .execute(db.pool())
            .await
            .unwrap();
        assert_eq!(found().await, [(ids[0], None), (ids[1], None)]);
    }
}
