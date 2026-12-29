//! The Journal (ADR 0023): the timeline of finished and abandoned reads with the user's review of
//! each book, what is being read now, the "I read this before" entry, and the reading goal.
//!
//! **One review per book** (ADR 0006): it is carried by the book's newest finished or abandoned
//! read. A review of a book that is only being read is carried by that open read; a review of a
//! book with no such read at all is listed apart ([`Timeline::without_read`]).
//!
//! The filtering and paging are done here, in Rust, over all of the user's reads: there are at
//! most a few thousand, and the search has to fold case and accents.

use std::collections::{BTreeSet, HashMap, HashSet};

use domain::link::fold;
use sqlx::FromRow;

use crate::access::Access;
use crate::clippings::{self, Preview};
use crate::reads::{self, DatePrecision, Read, ReadFormat, ReadStatus};
use crate::reviews::{self, NewReview, Review};
use crate::works::Contributor;
use crate::{Db, Error, ItemKind, Result, dates};

/// The book an entry is about.
#[derive(Debug, Clone, PartialEq)]
pub struct JournalWork {
    pub id: i64,
    pub title: String,
    pub has_cover: bool,
    /// Its files were purged: no book page, nothing to open (ADR 0023).
    pub gone: bool,
    /// Genre slugs and language of the book (ADR 0026).
    pub genres: Vec<String>,
    pub language: Option<String>,
    /// All credits, in credit order.
    pub authors: Vec<Contributor>,
    pub series: Option<InSeries>,
    /// The formats, see [`shelves`].
    pub kinds: Vec<ItemKind>,
}

/// Where the user is in a book they are reading: its most recently read item.
#[derive(Debug, Clone, PartialEq)]
pub struct JournalProgress {
    pub item_id: i64,
    pub item_kind: ItemKind,
    /// 0 to 100.
    pub percent: f64,
    pub updated_at: i64,
}

/// One read in the Journal.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub read: Read,
    pub work: JournalWork,
    /// The day it is filed under, `None` for a read of unknown date ("Earlier").
    pub date: Option<String>,
    /// The review of the book, on the one entry that carries it.
    pub review: Option<Review>,
    /// The book has a review (on this entry or on another).
    pub has_review: bool,
    /// How many clippings of the book the user has.
    pub clippings: i64,
    /// The newest of them, newest first.
    pub previews: Vec<Preview>,
    /// With a search: the newest clipping of the book that says it.
    pub matched: Option<Preview>,
    /// Where it is among the matching entries of the timeline, clipped books included (0 is the
    /// newest). 0 in [`Timeline::reading_now`].
    pub position: i64,
    /// Only on the entries of [`Timeline::reading_now`].
    pub progress: Option<JournalProgress>,
}

/// A book with clippings and no read, in the timeline at the day of its newest clipping.
#[derive(Debug, Clone, PartialEq)]
pub struct Clipped {
    pub work: JournalWork,
    pub date: String,
    /// When the newest clipping was made (unix seconds).
    pub clipped_at: i64,
    pub review: Option<Review>,
    pub clippings: i64,
    pub previews: Vec<Preview>,
    pub matched: Option<Preview>,
    /// As [`Entry::position`].
    pub position: i64,
}

/// A review of a book that has no read to carry it.
#[derive(Debug, Clone, PartialEq)]
pub struct Unread {
    pub work: JournalWork,
    pub review: Review,
    pub clippings: i64,
    pub previews: Vec<Preview>,
    pub matched: Option<Preview>,
}

/// Which entries [`timeline`] returns. Empty fields do not filter.
#[derive(Debug, Clone, Copy, Default)]
pub struct JournalFilter<'a> {
    pub year: Option<i32>,
    /// `finished` or `abandoned`.
    pub status: Option<ReadStatus>,
    /// Only entries that carry a review with text.
    pub has_review: bool,
    /// Title, author, review text, or the quote or note of a clipping.
    pub q: Option<&'a str>,
    /// Also put the books that have clippings and no read in the timeline ([`Clipped`]).
    pub include_clipped: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timeline {
    /// How many reads match in all, not only on this page.
    pub total: i64,
    /// Where this page starts.
    pub offset: i64,
    /// Finished and abandoned reads, newest first, unknown dates last.
    pub entries: Vec<Entry>,
    /// The books with clippings and no read on this page (with `include_clipped`).
    pub clipped: Vec<Clipped>,
    /// The open reads with status `reading`, most recently read first. Not filtered.
    pub reading_now: Vec<Entry>,
    /// Reviews of books without a read. Filtered by `has_review` and `q`, and empty when a year
    /// or status is asked for.
    pub without_read: Vec<Unread>,
    /// The years that have entries, newest first.
    pub years: Vec<i32>,
}

/// The series a book is in.
#[derive(Debug, Clone, PartialEq)]
pub struct InSeries {
    pub id: i64,
    pub name: String,
    pub index: Option<f64>,
}

/// Where a book stands: its series and the formats it has.
#[derive(Debug, Clone, Default)]
pub(crate) struct Shelf {
    pub series: Option<InSeries>,
    pub kinds: Vec<ItemKind>,
}

/// The [`Shelf`] of each of these works, by two queries. The formats are those of the items the
/// viewer may see; a gone book has the ones its files were (none recorded for books gone before
/// migration 0018). Only ask for works the viewer may see: the series name is theirs to see then.
pub(crate) async fn shelves(db: &Db, access: &Access, ids: &[i64]) -> Result<HashMap<i64, Shelf>> {
    let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
    let mut map: HashMap<i64, Shelf> = HashMap::new();
    let series: Vec<(i64, i64, String, Option<f64>)> = sqlx::query_as(
        "SELECT w.id, s.id, s.name, w.series_index FROM works w JOIN series s ON s.id = w.series_id
         WHERE w.id IN (SELECT value FROM json_each(?))",
    )
    .bind(&json)
    .fetch_all(db.pool())
    .await?;
    for (work, id, name, index) in series {
        map.entry(work).or_default().series = Some(InSeries { id, name, index });
    }
    let kinds: Vec<(i64, String)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.work_id AS work_id, i.kind AS kind FROM items i
         WHERE i.work_id IN (SELECT value FROM json_each(?1)) AND {} AND {}
         UNION
         SELECT g.work_id, g.kind FROM gone_work_kinds g
         JOIN works w ON w.id = g.work_id AND (w.gone_at IS NOT NULL
             OR ({} AND w.id IN (SELECT work_id FROM gone_work_libraries)))
         WHERE g.work_id IN (SELECT value FROM json_each(?1))
         ORDER BY work_id, kind",
        access.kept_item_cond("i"),
        crate::access::format_sql("i"),
        crate::access::all_trashed_sql("w")
    )))
    .bind(&json)
    .fetch_all(db.pool())
    .await?;
    for (work, kind) in kinds {
        if let Ok(kind) = kind.parse() {
            map.entry(work).or_default().kinds.push(kind);
        }
    }
    Ok(map)
}

/// The books of these ids that the viewer may see in their Journal, with their credits.
pub async fn works(db: &Db, access: &Access, ids: &[i64]) -> Result<HashMap<i64, JournalWork>> {
    let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
    let rows: Vec<(i64, String, bool, bool, String, Option<String>)> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT w.id, w.title, EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id),
                {}, w.genres, w.language
         FROM works w WHERE w.id IN (SELECT value FROM json_each(?)) AND {}",
            crate::access::gone_sql("w"),
            access.own_work_cond("w")
        )))
        .bind(&json)
        .fetch_all(db.pool())
        .await?;
    #[derive(FromRow)]
    struct Credit {
        work_id: i64,
        #[sqlx(flatten)]
        contributor: Contributor,
    }
    let credits = sqlx::query_as::<_, Credit>(
        "SELECT wa.work_id, a.id AS author_id, a.name, wa.role, wa.position
         FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id IN (SELECT value FROM json_each(?))
         ORDER BY wa.work_id, wa.position",
    )
    .bind(&json)
    .fetch_all(db.pool())
    .await?;
    let mut map: HashMap<i64, JournalWork> = rows
        .into_iter()
        .map(|(id, title, has_cover, gone, genres, language)| {
            let work = JournalWork {
                id,
                title,
                has_cover,
                gone,
                genres: crate::works::parse_string_array(&genres),
                language,
                authors: Vec::new(),
                series: None,
                kinds: Vec::new(),
            };
            (id, work)
        })
        .collect();
    for credit in credits {
        if let Some(work) = map.get_mut(&credit.work_id) {
            work.authors.push(credit.contributor);
        }
    }
    // Only of the works found above: those the viewer may see.
    let seen: Vec<i64> = map.keys().copied().collect();
    for (id, shelf) in shelves(db, access, &seen).await? {
        if let Some(work) = map.get_mut(&id) {
            work.series = shelf.series;
            work.kinds = shelf.kinds;
        }
    }
    Ok(map)
}

/// The most recently read item of each work, among those the viewer may see.
async fn progress_by_work(db: &Db, access: &Access) -> Result<HashMap<i64, JournalProgress>> {
    #[derive(FromRow)]
    struct Row {
        work_id: i64,
        item_id: i64,
        #[sqlx(try_from = "String")]
        kind: ItemKind,
        percent: f64,
        updated_at: i64,
    }
    let rows: Vec<Row> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT i.work_id, p.item_id, i.kind, p.percent, p.updated_at
         FROM progress p JOIN items i ON i.id = p.item_id
         WHERE p.user_id = ? AND {}
         ORDER BY p.updated_at, p.item_id",
        access.item_cond("i")
    )))
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    // Ascending, so the latest one of a work is the one that stays.
    Ok(rows
        .into_iter()
        .map(|r| {
            let progress = JournalProgress {
                item_id: r.item_id,
                item_kind: r.kind,
                percent: r.percent,
                updated_at: r.updated_at,
            };
            (r.work_id, progress)
        })
        .collect())
}

fn year_of(date: &str) -> Option<i32> {
    date.get(..4)?.parse().ok()
}

/// The day a read is filed under (`None`: unknown).
fn date_of(read: &Read) -> Option<String> {
    if read.date_precision == DatePrecision::Unknown {
        return None;
    }
    Some(
        read.finished_on
            .clone()
            .or_else(|| read.started_on.clone())
            .unwrap_or_else(|| dates::date_of_unix(read.created_at)),
    )
}

/// The viewer's Journal: the entries matching `filter`, `limit` of them from `offset`. With
/// `around` (the id of a read) the page is the one that read is on (with pages of `limit`); if
/// the filter leaves the read out, `offset` is used. `None` if `around` is not a read of the
/// viewer that they may see.
pub async fn timeline(
    db: &Db,
    access: &Access,
    filter: &JournalFilter<'_>,
    limit: i64,
    offset: i64,
    around: Option<i64>,
) -> Result<Option<Timeline>> {
    // Newest first; the reads of unknown date sort as '' and so come last.
    let all: Vec<Read> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.* FROM reads r
         WHERE r.user_id = ? AND r.deleted_at IS NULL AND r.status <> 'want' AND {}
         ORDER BY {} DESC, r.id DESC",
        access.kept_row_cond("r"),
        reads::sort_date_of("r")
    )))
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    if let Some(id) = around
        && !all.iter().any(|r| r.id == id)
        && !is_wanted(db, access, id).await?
    {
        return Ok(None);
    }

    let reviews: Vec<Review> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT r.* FROM reviews r
         WHERE r.user_id = ? AND r.deleted_at IS NULL AND {}
         ORDER BY r.created_at DESC, r.work_id DESC",
        access.kept_row_cond("r")
    )))
    .bind(access.user_id)
    .fetch_all(db.pool())
    .await?;
    let q = filter.q.filter(|q| !q.trim().is_empty()).map(fold);
    let kept = clippings::counts_by_work(db, access).await?;
    let mut matched = match q.as_deref().filter(|q| !q.is_empty()) {
        Some(q) => clippings::matching_by_work(db, access, q).await?,
        None => HashMap::new(),
    };
    let read_works: HashSet<i64> = all.iter().map(|r| r.work_id).collect();
    let review_order: Vec<i64> = reviews.iter().map(|r| r.work_id).collect();
    let mut reviews: HashMap<i64, Review> = reviews.into_iter().map(|r| (r.work_id, r)).collect();

    // A search looks at the title and the authors of every book. Without one only the books that
    // are shown are loaded, at the end.
    let mut books: HashMap<i64, JournalWork> = if q.is_some() {
        let ids: BTreeSet<i64> = read_works
            .iter()
            .chain(&review_order)
            .chain(kept.keys().filter(|_| filter.include_clipped))
            .copied()
            .collect();
        works(db, access, &ids.into_iter().collect::<Vec<_>>()).await?
    } else {
        HashMap::new()
    };
    let named = |id: i64, q: &str| {
        books.get(&id).is_some_and(|book| {
            fold(&book.title).contains(q) || book.authors.iter().any(|a| fold(&a.name).contains(q))
        })
    };
    // The review or a clipping says it.
    let says = |id: i64, q: &str| {
        reviews.get(&id).is_some_and(|r| fold(&r.body).contains(q)) || matched.contains_key(&id)
    };
    let has_text = |id: i64| reviews.get(&id).is_some_and(|r| !r.body.is_empty());

    // The read that carries each book's review: the newest finished or abandoned one, else the
    // open one.
    let mut carrier: HashMap<i64, i64> = HashMap::new();
    for read in all.iter().filter(|r| r.status != ReadStatus::Reading) {
        carrier.entry(read.work_id).or_insert(read.id);
    }
    for read in &all {
        carrier.entry(read.work_id).or_insert(read.id);
    }
    let carries = |read: &Read| carrier.get(&read.work_id) == Some(&read.id);

    // A search of punctuation alone folds to nothing and finds nothing.
    let nothing = q.as_deref() == Some("");
    let closed = all.iter().filter(|r| r.status != ReadStatus::Reading);
    let mut years = BTreeSet::new();
    let mut matching: Vec<&Read> = Vec::new();
    for read in closed {
        let date = date_of(read);
        let year = date.as_deref().and_then(year_of);
        years.extend(year);
        let work = read.work_id;
        let keep = !nothing
            && filter.year.is_none_or(|y| year == Some(y))
            && filter.status.is_none_or(|s| read.status == s)
            && (!filter.has_review || (carries(read) && has_text(work)))
            && q.as_deref()
                .is_none_or(|q| named(work, q) || (carries(read) && says(work, q)));
        if keep {
            matching.push(read);
        }
    }

    // One timeline of the reads and of the books with clippings and no read.
    enum Line<'a> {
        Read(&'a Read),
        Clipped { work: i64, date: String, at: i64 },
    }
    let mut clipped: Vec<(String, i64, i64)> = Vec::new();
    if filter.include_clipped {
        let mut unread_books: Vec<(i64, i64)> = kept
            .iter()
            .filter(|(work, _)| !read_works.contains(work))
            .map(|(&work, &(_, newest))| (newest, work))
            .collect();
        // Newest clipping first.
        unread_books.sort_unstable_by(|a, b| b.cmp(a));
        for (clipped_at, work) in unread_books {
            let date = dates::date_of_unix(clipped_at);
            let year = year_of(&date);
            years.extend(year);
            let keep = !nothing
                && filter.status.is_none()
                && filter.year.is_none_or(|y| year == Some(y))
                && (!filter.has_review || has_text(work))
                && q.as_deref().is_none_or(|q| named(work, q) || says(work, q));
            if keep {
                clipped.push((date, clipped_at, work));
            }
        }
    }

    // Newest first; on the same day the clipped book comes first.
    let total = matching.len() + clipped.len();
    let mut lines: Vec<Line<'_>> = Vec::with_capacity(total);
    let line = |(date, at, work)| Line::Clipped { work, date, at };
    let mut clipped = clipped.into_iter().peekable();
    for read in matching {
        let date = date_of(read).unwrap_or_default();
        while let Some(c) = clipped.next_if(|(day, _, _)| *day >= date) {
            lines.push(line(c));
        }
        lines.push(Line::Read(read));
    }
    lines.extend(clipped.map(line));

    let size = usize::try_from(limit).unwrap_or(usize::MAX).max(1);
    let mut start = usize::try_from(offset).unwrap_or(0);
    if let Some(id) = around
        && let Some(at) = lines
            .iter()
            .position(|l| matches!(l, Line::Read(r) if r.id == id))
    {
        start = at / size * size;
    }
    let page: Vec<(i64, Line<'_>)> = (0_i64..).zip(lines).skip(start).take(size).collect();
    let open: Vec<&Read> = all
        .iter()
        .filter(|r| r.status == ReadStatus::Reading)
        .collect();
    let without_read: Vec<i64> = if filter.year.is_some() || filter.status.is_some() || nothing {
        Vec::new()
    } else {
        review_order
            .into_iter()
            .filter(|id| !read_works.contains(id))
            // With `include_clipped`, a book with clippings is in the timeline instead.
            .filter(|id| !filter.include_clipped || !kept.contains_key(id))
            .filter(|&id| !filter.has_review || has_text(id))
            .filter(|&id| q.as_deref().is_none_or(|q| named(id, q) || says(id, q)))
            .collect()
    };

    // What is shown is known: load the books it is about.
    let shown: BTreeSet<i64> = page
        .iter()
        .map(|(_, line)| match line {
            Line::Read(read) => read.work_id,
            Line::Clipped { work, .. } => *work,
        })
        .chain(open.iter().map(|r| r.work_id))
        .chain(without_read.iter().copied())
        .collect();
    let shown: Vec<i64> = shown.into_iter().collect();
    if q.is_none() {
        books = works(db, access, &shown).await?;
    }
    let previews = clippings::previews(db, access, &shown).await?;
    let clippings_of = |id: i64| kept.get(&id).map_or(0, |(count, _)| *count);
    let previews_of = |id: i64| previews.get(&id).cloned().unwrap_or_default();

    let entry = |read: &Read, position: i64| -> Option<Entry> {
        let work = read.work_id;
        let review = reviews.get(&work);
        Some(Entry {
            read: read.clone(),
            work: books.get(&work)?.clone(),
            date: date_of(read),
            review: review.filter(|_| carries(read)).cloned(),
            has_review: review.is_some(),
            clippings: clippings_of(work),
            previews: previews_of(work),
            matched: matched.get(&work).cloned(),
            position,
            progress: None,
        })
    };
    let mut entries = Vec::new();
    let mut clipped = Vec::new();
    for (position, line) in page {
        match line {
            Line::Read(read) => entries.extend(entry(read, position)),
            Line::Clipped { work, date, at } => {
                clipped.extend(books.get(&work).map(|book| Clipped {
                    work: book.clone(),
                    date,
                    clipped_at: at,
                    review: reviews.get(&work).cloned(),
                    clippings: clippings_of(work),
                    previews: previews_of(work),
                    matched: matched.get(&work).cloned(),
                    position,
                }))
            }
        }
    }

    let progress = progress_by_work(db, access).await?;
    let mut reading_now: Vec<Entry> = open
        .into_iter()
        .filter_map(|read| entry(read, 0))
        .map(|mut e| {
            e.progress = progress.get(&e.work.id).cloned();
            e
        })
        .collect();
    // Most recently read first; a book without a position counts from when it was added.
    reading_now.sort_by_key(|e| {
        let last = e
            .progress
            .as_ref()
            .map_or(e.read.created_at, |p| p.updated_at);
        std::cmp::Reverse((last, e.read.id))
    });

    let without_read = without_read
        .into_iter()
        .filter_map(|id| {
            Some(Unread {
                work: books.get(&id)?.clone(),
                review: reviews.remove(&id)?,
                clippings: clippings_of(id),
                previews: previews_of(id),
                matched: matched.remove(&id),
            })
        })
        .collect();

    Ok(Some(Timeline {
        total: i64::try_from(total).unwrap_or(i64::MAX),
        offset: i64::try_from(start).unwrap_or(i64::MAX),
        entries,
        clipped,
        reading_now,
        without_read,
        years: years.into_iter().rev().collect(),
    }))
}

/// Is `id` a want-to-read entry of the viewer that they may see? (Not in the Journal, but a
/// read that exists.)
async fn is_wanted(db: &Db, access: &Access, id: i64) -> Result<bool> {
    let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM reads r
                        WHERE r.id = ? AND r.user_id = ? AND r.deleted_at IS NULL AND {})",
        access.kept_row_cond("r")
    )))
    .bind(id)
    .bind(access.user_id)
    .fetch_one(db.pool())
    .await?;
    Ok(found)
}

/// Write "I read this before": a finished read of the month `when` (`(year, month)`), or of
/// unknown date, together with the review, in one transaction. [`Error::Conflict`] if the book
/// already has a finished or abandoned read (then only the review needs writing); an open read
/// (a re-read in progress, a want) does not count. A month in the future is [`Error::Invalid`].
pub async fn add_past_read(
    db: &Db,
    user_id: i64,
    work_id: i64,
    when: Option<(i32, u32)>,
    format_hint: Option<ReadFormat>,
    review: &NewReview,
    now: i64,
) -> Result<(Read, Review)> {
    let finished_on = match when {
        None => None,
        Some((year, month)) => {
            let date = format!("{year:04}-{month:02}-01");
            // A day of grace: the reader's clock may be up to a day ahead of the server's.
            if !dates::is_valid_date(&date) || date > dates::date_of_unix(now + 86_400) {
                return Err(Error::Invalid(
                    "Give a month that has already begun.".to_owned(),
                ));
            }
            Some(date)
        }
    };
    let precision = if finished_on.is_some() {
        DatePrecision::Month
    } else {
        DatePrecision::Unknown
    };
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let read_before: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM reads WHERE user_id = ? AND work_id = ?
             AND status IN ('finished', 'abandoned') AND deleted_at IS NULL)",
    )
    .bind(user_id)
    .bind(work_id)
    .fetch_one(&mut *tx)
    .await?;
    if read_before {
        return Err(Error::Conflict);
    }
    let read: Read = sqlx::query_as(
        "INSERT INTO reads (user_id, work_id, status, finished_on, date_precision, format_hint,
                            created_at, updated_at)
         VALUES (?1, ?2, 'finished', ?3, ?4, ?5, ?6, ?6) RETURNING *",
    )
    .bind(user_id)
    .bind(work_id)
    .bind(finished_on)
    .bind(precision.as_str())
    .bind(format_hint.map(ReadFormat::as_str))
    .bind(now)
    .fetch_one(&mut *tx)
    .await?;
    let review = reviews::upsert_on(&mut tx, user_id, work_id, review, now).await?;
    tx.commit().await?;
    Ok((read, review))
}

/// The most books a reading goal can ask for.
pub const MAX_GOAL: i64 = 10_000;

/// The user's reading goal of a year: how many books to finish.
pub async fn goal(db: &Db, user_id: i64, year: i32) -> Result<Option<i64>> {
    let books =
        sqlx::query_scalar("SELECT books FROM reading_goals WHERE user_id = ? AND year = ?")
            .bind(user_id)
            .bind(year)
            .fetch_optional(db.pool())
            .await?;
    Ok(books)
}

/// Set (or, with `None`, clear) the reading goal of a year.
pub async fn set_goal(
    db: &Db,
    user_id: i64,
    year: i32,
    books: Option<i64>,
    now: i64,
) -> Result<()> {
    match books {
        None => {
            sqlx::query("DELETE FROM reading_goals WHERE user_id = ? AND year = ?")
                .bind(user_id)
                .bind(year)
                .execute(db.pool())
                .await?;
        }
        Some(books) => {
            if !(1..=MAX_GOAL).contains(&books) {
                return Err(Error::Invalid(format!(
                    "A reading goal is from 1 to {MAX_GOAL} books."
                )));
            }
            sqlx::query(
                "INSERT INTO reading_goals (user_id, year, books, updated_at)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT (user_id, year) DO UPDATE SET
                     books = excluded.books, updated_at = excluded.updated_at",
            )
            .bind(user_id)
            .bind(year)
            .bind(books)
            .bind(now)
            .execute(db.pool())
            .await?;
        }
    }
    Ok(())
}
