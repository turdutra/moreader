//! Manga metadata (ADR 0029, migration 0022): one match per comic series, or per comic without
//! one, and what it filled in each volume. The `matcher` crate decides; this module stores.

use std::collections::HashSet;

use domain::genre::Source;
use domain::manga::{self, STRIP_RATIO};
use sqlx::{FromRow, Sqlite, Transaction};

use crate::access::Access;
use crate::matching::{self, LOOKUPS_ALLOWED, MatchState};
use crate::works::NewWork;
use crate::{ContributorRole, Db, ReadingDirection, Result, genres};

/// How long an answer is kept before it is asked for again.
pub const KEEP_SECS: i64 = 90 * 86_400;

/// What one match is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Series(i64),
    /// A comic without a series.
    Work(i64),
}

impl Target {
    fn ids(self) -> (Option<i64>, Option<i64>) {
        match self {
            Self::Series(id) => (Some(id), None),
            Self::Work(id) => (None, Some(id)),
        }
    }

    /// SQL: the works `w` of this target.
    fn works(self) -> String {
        match self {
            Self::Series(id) => format!("w.series_id = {id}"),
            Self::Work(id) => format!("w.series_id IS NULL AND w.id = {id}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct ComicMatch {
    pub id: i64,
    pub series_id: Option<i64>,
    pub work_id: Option<i64>,
    pub provider: String,
    #[sqlx(try_from = "String")]
    pub state: MatchState,
    pub external_id: Option<String>,
    pub score: Option<f64>,
    pub candidate_json: Option<String>,
    pub title: String,
    pub fetched_at: Option<i64>,
    pub attempts: i64,
    pub next_attempt_at: Option<i64>,
    pub revision: i64,
    pub refresh_wanted: bool,
}

impl ComicMatch {
    /// An entry was chosen, by the rules or by a person.
    pub fn is_matched(&self) -> bool {
        matches!(self.state, MatchState::AutoMatched | MatchState::Confirmed)
    }

    pub fn target(&self) -> Target {
        match (self.series_id, self.work_id) {
            (Some(id), _) => Target::Series(id),
            (None, id) => Target::Work(id.unwrap_or_default()),
        }
    }
}

/// SQL: the work `w` is a comic, on disk or not.
const IS_COMIC: &str = "EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind = 'comic')
     AND NOT EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind <> 'comic')";

/// SQL: the work `w` is a comic with a file on disk.
const COMIC: &str = "w.gone_at IS NULL
     AND EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind = 'comic'
                 AND i.missing_since IS NULL)
     AND NOT EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind <> 'comic')";

/// SQL: nothing a person decided about the book `w` before there were comic matches stands.
const UNDECIDED: &str = "(EXISTS (SELECT 1 FROM comic_fill d WHERE d.work_id = w.id)
     OR NOT EXISTS (SELECT 1 FROM work_match d WHERE d.work_id = w.id
                    AND d.state IN ('confirmed', 'no_match')))";

/// The join of a work `w` with its match `m`.
const JOIN: &str = "LEFT JOIN comic_match m ON m.series_id = w.series_id
     OR (w.series_id IS NULL AND m.work_id = w.id)";

/// The target of a work, if it is a comic.
pub async fn target_of(db: &Db, work_id: i64) -> Result<Option<Target>> {
    let found: Option<Option<i64>> = sqlx::query_scalar(
        "SELECT w.series_id FROM works w WHERE w.id = ?
           AND EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind = 'comic')
           AND NOT EXISTS (SELECT 1 FROM items i WHERE i.work_id = w.id AND i.kind <> 'comic')",
    )
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?;
    Ok(found.map(|series| series.map_or(Target::Work(work_id), Target::Series)))
}

/// The title a target is looked up by: the series' name, else the work's title.
pub async fn title_of(db: &Db, target: Target) -> Result<Option<String>> {
    let (sql, id) = match target {
        Target::Series(id) => ("SELECT name FROM series WHERE id = ?", id),
        Target::Work(id) => ("SELECT title FROM works WHERE id = ?", id),
    };
    Ok(sqlx::query_scalar(sql)
        .bind(id)
        .fetch_optional(db.pool())
        .await?)
}

pub async fn get(db: &Db, target: Target) -> Result<Option<ComicMatch>> {
    let (series, work) = target.ids();
    Ok(
        sqlx::query_as("SELECT * FROM comic_match WHERE series_id IS ?1 AND work_id IS ?2")
            .bind(series)
            .bind(work)
            .fetch_optional(db.pool())
            .await?,
    )
}

/// The targets to be looked up now, oldest first: never asked, a failed try that is due, an
/// unsure answer older than [`KEEP_SECS`], or a title that changed. Only what the library has on
/// disk, in a library with online lookups.
pub async fn due(db: &Db, now: i64, limit: i64) -> Result<Vec<Target>> {
    let rows: Vec<(Option<i64>, i64)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.series_id, MIN(w.id) FROM works w INDEXED BY works_shelf
         LEFT JOIN series s ON s.id = w.series_id {JOIN}
         WHERE {COMIC} AND {UNDECIDED} AND {LOOKUPS_ALLOWED}
           AND (m.id IS NULL
                OR (m.state = 'unmatched'
                    AND (m.next_attempt_at IS NULL OR m.next_attempt_at <= ?1))
                OR (m.state = 'needs_review' AND m.fetched_at <= ?1 - {KEEP_SECS})
                OR (m.state IN ('needs_review', 'auto_matched')
                    AND m.title <> COALESCE(s.name, w.title)))
         GROUP BY w.series_id, CASE WHEN w.series_id IS NULL THEN w.id END
         ORDER BY MIN(w.id) LIMIT ?2"
    )))
    .bind(now)
    .bind(limit)
    .fetch_all(db.pool())
    .await?;
    Ok(rows
        .into_iter()
        .map(|(series, work)| series.map_or(Target::Work(work), Target::Series))
        .collect())
}

/// When the next failed try becomes due.
pub async fn next_retry_at(db: &Db) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT MIN(m.next_attempt_at) FROM works w {JOIN}
         WHERE m.state = 'unmatched' AND m.next_attempt_at IS NOT NULL
           AND {COMIC} AND {UNDECIDED} AND {LOOKUPS_ALLOWED}"
    )))
    .fetch_one(db.pool())
    .await?)
}

/// Whether anything about this target may be sent to AniList.
pub async fn lookups_allowed(db: &Db, target: Target) -> Result<bool> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM works w WHERE {} AND {LOOKUPS_ALLOWED})",
        target.works()
    )))
    .fetch_one(db.pool())
    .await?)
}

/// What the files say about a target.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Files {
    /// Authors no match filled in.
    pub authors: Vec<String>,
    pub max_volume: Option<f64>,
    pub max_chapter: Option<f64>,
}

pub async fn files(db: &Db, target: Target) -> Result<Files> {
    // A light novel may share the series: only its comics count.
    let works = format!(
        "SELECT w.id FROM works w WHERE {} AND {IS_COMIC}",
        target.works()
    );
    let (max_volume, max_chapter): (Option<f64>, Option<f64>) =
        sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT MAX(volume_number), MAX(chapter_number) FROM works
             WHERE id IN ({works})"
        )))
        .fetch_one(db.pool())
        .await?;
    let authors = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.role = 'author' AND wa.work_id IN ({works})
           AND NOT EXISTS (SELECT 1 FROM comic_fill f, json_each(f.authors) j
                           WHERE f.work_id = wa.work_id AND j.value = a.name)
         ORDER BY a.name"
    )))
    .fetch_all(db.pool())
    .await?;
    Ok(Files {
        authors,
        max_volume,
        max_chapter,
    })
}

/// An entry a person can choose.
#[derive(Debug, Clone, PartialEq, FromRow)]
pub struct Candidate {
    pub provider: String,
    pub external_id: String,
    pub score: f64,
    pub candidate_json: String,
}

/// The outcome of a lookup, or what a person decided.
#[derive(Debug, Clone)]
pub struct Decision {
    pub state: MatchState,
    pub external_id: Option<String>,
    pub score: Option<f64>,
    pub candidate_json: Option<String>,
    pub title: String,
}

/// Store a decision about a target and the candidates that go with it (the old ones go).
pub async fn decide(
    db: &Db,
    target: Target,
    d: &Decision,
    candidates: &[Candidate],
    now: i64,
) -> Result<()> {
    let (series, work) = target.ids();
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM comic_match WHERE series_id IS ?1 AND work_id IS ?2")
            .bind(series)
            .bind(work)
            .fetch_optional(&mut *tx)
            .await?;
    let id = match id {
        Some(id) => id,
        // The series or work may be gone meanwhile: then the insert fails on its key.
        None => {
            sqlx::query_scalar(
                "INSERT INTO comic_match (series_id, work_id, state, title, revision)
                 VALUES (?, ?, 'unmatched', '', 0) RETURNING id",
            )
            .bind(series)
            .bind(work)
            .fetch_one(&mut *tx)
            .await?
        }
    };
    sqlx::query(
        "UPDATE comic_match SET state = ?, external_id = ?, score = ?, candidate_json = ?,
             title = ?, fetched_at = ?, attempts = 0, next_attempt_at = NULL,
             revision = revision + 1, refresh_wanted = 0
         WHERE id = ?",
    )
    .bind(d.state.as_str())
    .bind(&d.external_id)
    .bind(d.score)
    .bind(&d.candidate_json)
    .bind(&d.title)
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM comic_candidates WHERE match_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for c in candidates {
        sqlx::query(
            "INSERT OR IGNORE INTO comic_candidates
                 (match_id, provider, external_id, score, candidate_json) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&c.provider)
        .bind(&c.external_id)
        .bind(c.score)
        .bind(&c.candidate_json)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// Replace the candidates of a target and leave its decision, and what that filled, alone.
pub async fn replace_candidates(db: &Db, target: Target, candidates: &[Candidate]) -> Result<()> {
    let (series, work) = target.ids();
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM comic_match WHERE series_id IS ?1 AND work_id IS ?2")
            .bind(series)
            .bind(work)
            .fetch_optional(&mut *tx)
            .await?;
    let Some(id) = id else {
        return Ok(());
    };
    sqlx::query("DELETE FROM comic_candidates WHERE match_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for c in candidates {
        sqlx::query(
            "INSERT OR IGNORE INTO comic_candidates
                 (match_id, provider, external_id, score, candidate_json) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(&c.provider)
        .bind(&c.external_id)
        .bind(c.score)
        .bind(&c.candidate_json)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(())
}

/// A lookup failed: try again at `next_attempt_at`. `counted`: AniList was asked.
pub async fn postpone(
    db: &Db,
    target: Target,
    title: &str,
    next_attempt_at: i64,
    counted: bool,
) -> Result<i64> {
    let (series, work) = target.ids();
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let id: Option<i64> =
        sqlx::query_scalar("SELECT id FROM comic_match WHERE series_id IS ?1 AND work_id IS ?2")
            .bind(series)
            .bind(work)
            .fetch_optional(&mut *tx)
            .await?;
    let attempts = match id {
        Some(id) => {
            sqlx::query_scalar(
                "UPDATE comic_match SET state = 'unmatched', attempts = attempts + ?1,
                     next_attempt_at = ?2 WHERE id = ?3 RETURNING attempts",
            )
            .bind(i64::from(counted))
            .bind(next_attempt_at)
            .bind(id)
            .fetch_one(&mut *tx)
            .await?
        }
        None => {
            sqlx::query_scalar(
                "INSERT INTO comic_match (series_id, work_id, state, title, attempts,
                     next_attempt_at) VALUES (?, ?, 'unmatched', ?, ?, ?) RETURNING attempts",
            )
            .bind(series)
            .bind(work)
            .bind(title)
            .bind(i64::from(counted))
            .bind(next_attempt_at)
            .fetch_one(&mut *tx)
            .await?
        }
    };
    tx.commit().await?;
    Ok(attempts)
}

pub async fn candidates(db: &Db, target: Target) -> Result<Vec<Candidate>> {
    let (series, work) = target.ids();
    Ok(sqlx::query_as(
        "SELECT c.provider, c.external_id, c.score, c.candidate_json
         FROM comic_candidates c JOIN comic_match m ON m.id = c.match_id
         WHERE m.series_id IS ?1 AND m.work_id IS ?2 ORDER BY c.score DESC, c.rowid",
    )
    .bind(series)
    .bind(work)
    .fetch_all(db.pool())
    .await?)
}

/// Ask for the answer of a match again (it is old and somebody looks at it).
pub async fn want_refresh(db: &Db, match_id: i64) -> Result<()> {
    sqlx::query("UPDATE comic_match SET refresh_wanted = 1 WHERE id = ?")
        .bind(match_id)
        .execute(db.pool())
        .await?;
    Ok(())
}

/// The next match whose answer is to be asked for again, in a library with online lookups.
pub async fn next_refresh(db: &Db) -> Result<Option<ComicMatch>> {
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT m.* FROM comic_match m WHERE m.refresh_wanted = 1 AND EXISTS (
             SELECT 1 FROM works w WHERE (w.series_id = m.series_id
                 OR (w.series_id IS NULL AND w.id = m.work_id))
             AND {LOOKUPS_ALLOWED}) ORDER BY m.id LIMIT 1"
    )))
    .fetch_optional(db.pool())
    .await?)
}

/// The new answer of a match (`None`: none came; the old one is kept a while longer). With
/// `refill` the works are filled again from it.
pub async fn refreshed(
    db: &Db,
    match_id: i64,
    json: Option<&str>,
    at: i64,
    refill: bool,
) -> Result<()> {
    sqlx::query(
        "UPDATE comic_match SET candidate_json = COALESCE(?1, candidate_json), fetched_at = ?2,
             refresh_wanted = 0, revision = revision + ?4 WHERE id = ?3",
    )
    .bind(json)
    .bind(at)
    .bind(match_id)
    .bind(i64::from(refill))
    .execute(db.pool())
    .await?;
    Ok(())
}

/// The comic works that do not have what the match of their series (or their own) says: a new
/// volume, a new decision, or a volume that moved to another series.
pub async fn stale(db: &Db) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT w.id FROM works w {JOIN} LEFT JOIN comic_fill f ON f.work_id = w.id
         WHERE {COMIC} AND (
             (f.work_id IS NOT NULL AND (m.id IS NULL OR f.match_id IS NOT m.id
                  OR (m.state <> 'unmatched' AND f.revision <> m.revision)))
             OR (f.work_id IS NULL AND m.state IN ('auto_matched', 'confirmed', 'no_match')
                 AND {UNDECIDED} AND {LOOKUPS_ALLOWED}))
         ORDER BY w.id"
    )))
    .fetch_all(db.pool())
    .await?)
}

/// What a match says about each volume.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fill {
    pub description: Option<String>,
    pub authors: Vec<String>,
    /// Genres and tags as the provider writes them.
    pub terms: Vec<String>,
    pub adult: bool,
    /// Where it was made (`JP`, `KR`...), which says how it is read (ADR 0039).
    pub country: Option<String>,
}

/// The age rating of an adult title that has none.
pub const ADULT_RATING: &str = "Adults Only 18+";

/// Bring a work in line with its match: fill what a matched entry says (`fill`) into fields that
/// are empty or that an earlier match filled, and take back what that one filled and this one
/// does not say. Locked fields stay. `by`: the person who chose (ADR 0022).
pub async fn apply(
    db: &Db,
    work_id: i64,
    found: Option<&ComicMatch>,
    fill: &Fill,
    by: Option<i64>,
    now: i64,
) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    apply_tx(&mut tx, work_id, found, fill, by, now).await?;
    tx.commit().await?;
    Ok(())
}

async fn apply_tx(
    tx: &mut Transaction<'_, Sqlite>,
    work_id: i64,
    found: Option<&ComicMatch>,
    fill: &Fill,
    by: Option<i64>,
    now: i64,
) -> Result<()> {
    type Row = (String, Option<String>, Option<String>);
    let Some((locked, description, age_rating)): Option<Row> =
        sqlx::query_as("SELECT locked_fields, description, age_rating FROM works WHERE id = ?")
            .bind(work_id)
            .fetch_optional(&mut **tx)
            .await?
    else {
        return Ok(());
    };
    let locked = crate::edit::parse_locked(&locked);
    let free = |field: &str| !locked.iter().any(|l| l == field);
    type Filled = (Option<String>, String, Option<String>, Option<String>);
    let before: Option<Filled> = sqlx::query_as(
        "SELECT description, authors, age_rating, reading_direction FROM comic_fill
         WHERE work_id = ?",
    )
    .bind(work_id)
    .fetch_optional(&mut **tx)
    .await?;
    let (was_description, was_authors, was_rating, was_direction) =
        before.clone().unwrap_or_default();
    let was_authors: Vec<String> = serde_json::from_str(&was_authors).unwrap_or_default();

    let mut changed = false;
    let mut filled_description = None;
    // Locked as it was filled: it is still AniList's text, and credited as such.
    if !free("description") && description == was_description && description == fill.description {
        filled_description = description.clone();
    }
    if free("description") && (description.is_none() || description == was_description) {
        filled_description = fill.description.clone();
        if description != filled_description {
            sqlx::query("UPDATE works SET description = ? WHERE id = ?")
                .bind(&filled_description)
                .bind(work_id)
                .execute(&mut **tx)
                .await?;
            changed = true;
        }
    }
    let authors: Vec<String> = sqlx::query_scalar(
        "SELECT a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.work_id = ? AND wa.role = 'author' ORDER BY wa.position",
    )
    .bind(work_id)
    .fetch_all(&mut **tx)
    .await?;
    let mut filled_authors: Vec<String> = Vec::new();
    let same = |a: &[String], b: &[String]| {
        a.len() == b.len()
            && a.iter()
                .zip(b)
                .all(|(a, b)| domain::normalize_name(a) == domain::normalize_name(b))
    };
    if free("authors") && (authors.is_empty() || same(&authors, &was_authors)) {
        if !same(&authors, &fill.authors) {
            crate::edit::replace_credits_tx(tx, work_id, ContributorRole::Author, &fill.authors)
                .await?;
            changed = true;
        }
        // As they are now stored: an author already known keeps their spelling.
        filled_authors = sqlx::query_scalar(
            "SELECT a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
             WHERE wa.work_id = ? AND wa.role = 'author' ORDER BY wa.position",
        )
        .bind(work_id)
        .fetch_all(&mut **tx)
        .await?;
    }
    // Locked authors that a match filled are still not the files' (see [`files`]).
    if !free("authors") && same(&authors, &was_authors) {
        filled_authors = authors.clone();
    }
    let mut filled_rating = None;
    if age_rating.is_none() || age_rating == was_rating {
        filled_rating = fill.adult.then(|| ADULT_RATING.to_owned());
        if age_rating != filled_rating {
            sqlx::query("UPDATE works SET age_rating = ? WHERE id = ?")
                .bind(&filled_rating)
                .bind(work_id)
                .execute(&mut **tx)
                .await?;
            changed = true;
        }
    }
    // How it is read: a person's choice (locked) before the file's before the match's. A value
    // that is not what a match filled earlier is the file's, and stays.
    let direction: Option<String> =
        sqlx::query_scalar("SELECT reading_direction FROM works WHERE id = ?")
            .bind(work_id)
            .fetch_one(&mut **tx)
            .await?;
    let mut filled_direction = None;
    if free("reading_direction") && (direction.is_none() || direction == was_direction) {
        let wanted = match &fill.country {
            Some(country) => manga::direction(country, long_strips(tx, work_id).await?),
            None => None,
        };
        filled_direction = wanted.map(ReadingDirection::as_str).map(str::to_owned);
        if direction != filled_direction {
            sqlx::query("UPDATE works SET reading_direction = ? WHERE id = ?")
                .bind(&filled_direction)
                .bind(work_id)
                .execute(&mut **tx)
                .await?;
            changed = true;
        }
    }
    genres::set_source(tx, work_id, Source::Anilist, &fill.terms).await?;
    genres::recompute(tx, work_id, now).await?;
    genres::filled(tx, work_id).await?;

    let kept = found.filter(|m| m.is_matched() || m.state == MatchState::NoMatch);
    match kept {
        Some(m) => {
            matching::set_match_conn(tx, work_id, m.state, m.score, now).await?;
            sqlx::query(
                "INSERT OR REPLACE INTO comic_fill
                     (work_id, match_id, revision, description, authors, age_rating,
                      reading_direction)
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(work_id)
            .bind(m.id)
            .bind(m.revision)
            .bind(&filled_description)
            .bind(crate::works::string_array_json(&filled_authors))
            .bind(&filled_rating)
            .bind(&filled_direction)
            .execute(&mut **tx)
            .await?;
        }
        None => {
            if before.is_some() {
                sqlx::query("DELETE FROM work_match WHERE work_id = ?")
                    .bind(work_id)
                    .execute(&mut **tx)
                    .await?;
                sqlx::query("DELETE FROM comic_fill WHERE work_id = ?")
                    .bind(work_id)
                    .execute(&mut **tx)
                    .await?;
            }
        }
    }
    matching::clear_candidates_conn(tx, work_id).await?;
    if let Some(user) = by {
        sqlx::query(
            "UPDATE works SET last_identified_by = ?1, last_identified_at = ?2 WHERE id = ?3",
        )
        .bind(user)
        .bind(now)
        .bind(work_id)
        .execute(&mut **tx)
        .await?;
        changed = true;
    }
    if changed {
        sqlx::query("UPDATE works SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(work_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// Are the pages of this comic (and of the others of its series) long strips?
///
/// The server keeps no page sizes. What it knows without opening a file is the size of the covers
/// it took from the files (`covers.width` and `height`, source `embedded` or `companion`): a
/// comic's cover is its first page. Most of the series' covers decide.
async fn long_strips(tx: &mut Transaction<'_, Sqlite>, work_id: i64) -> Result<bool> {
    let (tall, known): (i64, i64) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT COUNT(*) FILTER (WHERE c.height >= c.width * {STRIP_RATIO}), COUNT(*)
         FROM covers c JOIN works w ON w.id = c.work_id
         WHERE c.work_id IN (
                 SELECT ?1 UNION SELECT s.id FROM works s WHERE s.series_id =
                     (SELECT series_id FROM works WHERE id = ?1))
           AND c.source IN ('embedded', 'companion') AND c.width > 0 AND c.height > 0
           AND {IS_COMIC}"
    )))
    .bind(work_id)
    .fetch_one(&mut **tx)
    .await?;
    Ok(tall * 2 > known)
}

/// A person handed the reading direction back: theirs goes, the match is filled again and the file
/// is read again at the next scan.
pub(crate) async fn direction_back_tx(
    tx: &mut Transaction<'_, Sqlite>,
    work_id: i64,
) -> Result<()> {
    for sql in [
        "UPDATE works SET reading_direction = NULL WHERE id = ?",
        "UPDATE comic_fill SET reading_direction = NULL, revision = -1 WHERE work_id = ?",
        "INSERT OR IGNORE INTO comic_reread (item_id)
         SELECT id FROM items WHERE work_id = ? AND kind = 'comic'",
        "UPDATE item_files SET mtime_ns = NULL WHERE item_id IN
             (SELECT id FROM items WHERE work_id = ? AND kind = 'comic')",
    ] {
        sqlx::query(sql).bind(work_id).execute(&mut **tx).await?;
    }
    Ok(())
}

/// The comic items of a library whose file is to be read again for what it says (migration 0026).
pub async fn to_reread(db: &Db, library_id: i64) -> Result<HashSet<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT r.item_id FROM comic_reread r JOIN items i ON i.id = r.item_id
         WHERE i.library_id = ?",
    )
    .bind(library_id)
    .fetch_all(db.pool())
    .await?;
    Ok(ids.into_iter().collect())
}

/// A comic that is in the library already was read again: take what its file and names say now.
/// `said` and `series` are what a new work would be made of.
///
/// Numbers are the file's alone. Title, subtitle, series and position follow them only when the
/// numbers changed, and never over what a person locked. A work that also has other items was put
/// together by somebody and is left as it is.
pub async fn reread(
    db: &Db,
    item_id: i64,
    said: &NewWork,
    series: Option<&str>,
    now: i64,
) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let work_id: Option<i64> = sqlx::query_scalar(
        "SELECT work_id FROM items i WHERE i.id = ?
           AND (SELECT COUNT(*) FROM items o WHERE o.work_id = i.work_id) = 1",
    )
    .bind(item_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(work_id) = work_id {
        reread_tx(&mut tx, work_id, said, series, now).await?;
    }
    sqlx::query("DELETE FROM comic_reread WHERE item_id = ?")
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

async fn reread_tx(
    tx: &mut Transaction<'_, Sqlite>,
    work_id: i64,
    said: &NewWork,
    series: Option<&str>,
    now: i64,
) -> Result<()> {
    #[derive(FromRow)]
    struct Stored {
        locked_fields: String,
        volume_number: Option<f64>,
        volume_end: Option<f64>,
        chapter_number: Option<f64>,
        chapter_end: Option<f64>,
        series_count: Option<i64>,
        reading_direction: Option<String>,
        series_id: Option<i64>,
        filled_direction: Option<String>,
        /// A provider's record was applied, or a person chose a match for this comic alone.
        described: bool,
        own_match: bool,
    }
    let stored: Stored = sqlx::query_as(
        "SELECT w.locked_fields, w.volume_number, w.volume_end, w.chapter_number, w.chapter_end,
                w.series_count, w.reading_direction, w.series_id,
                (SELECT reading_direction FROM comic_fill f WHERE f.work_id = w.id)
                    AS filled_direction,
                EXISTS (SELECT 1 FROM metadata_sources m
                        WHERE m.work_id = w.id AND m.applied_at IS NOT NULL) AS described,
                EXISTS (SELECT 1 FROM comic_match m
                        WHERE m.work_id = w.id AND m.state IN ('confirmed', 'no_match'))
                    AS own_match
         FROM works w WHERE w.id = ?",
    )
    .bind(work_id)
    .fetch_one(&mut **tx)
    .await?;
    let locked = crate::edit::parse_locked(&stored.locked_fields);
    let free = |field: &str| !locked.iter().any(|l| l == field);
    let renumbered = (
        stored.volume_number,
        stored.volume_end,
        stored.chapter_number,
        stored.chapter_end,
    ) != (
        said.volume_number,
        said.volume_end,
        said.chapter_number,
        said.chapter_end,
    );
    let mut changed = renumbered;
    if renumbered || stored.series_count != said.series_count {
        sqlx::query(
            "UPDATE works SET volume_number = ?, volume_end = ?, chapter_number = ?,
                 chapter_end = ?, series_count = ? WHERE id = ?",
        )
        .bind(said.volume_number)
        .bind(said.volume_end)
        .bind(said.chapter_number)
        .bind(said.chapter_end)
        .bind(said.series_count)
        .bind(work_id)
        .execute(&mut **tx)
        .await?;
        changed = true;
    }
    if renumbered && !stored.described {
        if free("title") {
            sqlx::query("UPDATE works SET title = ?, title_key = ?, sort_title = ? WHERE id = ?")
                .bind(&said.title)
                .bind(domain::link::title_key(&said.title))
                .bind(crate::sort_key(&said.title))
                .bind(work_id)
                .execute(&mut **tx)
                .await?;
        }
        if free("subtitle") {
            sqlx::query("UPDATE works SET subtitle = ? WHERE id = ?")
                .bind(&said.subtitle)
                .bind(work_id)
                .execute(&mut **tx)
                .await?;
        }
    }
    if renumbered
        && free("series")
        && !(stored.series_id.is_none() && stored.own_match)
        && let Some(name) = series
    {
        let id = crate::edit::series_get_or_create_tx(tx, name).await?;
        sqlx::query("UPDATE works SET series_id = ?, series_index = ? WHERE id = ?")
            .bind(id)
            .bind(said.series_index)
            .bind(work_id)
            .execute(&mut **tx)
            .await?;
    }
    if free("reading_direction") {
        match said.reading_direction.map(ReadingDirection::as_str) {
            Some(direction) => {
                if stored.reading_direction.as_deref() != Some(direction) {
                    changed = true;
                }
                sqlx::query("UPDATE works SET reading_direction = ? WHERE id = ?")
                    .bind(direction)
                    .bind(work_id)
                    .execute(&mut **tx)
                    .await?;
                sqlx::query("UPDATE comic_fill SET reading_direction = NULL WHERE work_id = ?")
                    .bind(work_id)
                    .execute(&mut **tx)
                    .await?;
            }
            // The file says nothing and no match did: an `rtl` from before was somebody's.
            None if stored.reading_direction.is_some()
                && stored.reading_direction != stored.filled_direction =>
            {
                sqlx::query(
                    "UPDATE works SET locked_fields =
                         json_insert(locked_fields, '$[#]', 'reading_direction') WHERE id = ?",
                )
                .bind(work_id)
                .execute(&mut **tx)
                .await?;
            }
            None => {}
        }
    }
    if changed {
        sqlx::query("UPDATE works SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(work_id)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// The present comic works of a target.
pub async fn works(db: &Db, target: Target) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT w.id FROM works w WHERE {} AND {COMIC} AND {LOOKUPS_ALLOWED} ORDER BY w.id",
        target.works()
    )))
    .fetch_all(db.pool())
    .await?)
}

/// Does an age limit hide a comic of this target from the viewer?
pub async fn hidden_by_age(db: &Db, access: &Access, target: Target) -> Result<bool> {
    let Some(allowed) = access.age_cond("w.age_rating") else {
        return Ok(false);
    };
    Ok(sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT EXISTS (SELECT 1 FROM works w WHERE {} AND {IS_COMIC} AND NOT ({allowed}))",
        target.works()
    )))
    .fetch_one(db.pool())
    .await?)
}

/// The works whose description is that of an adult entry: not for those with an age limit, also
/// where the files' own rating lets them see the work.
pub async fn adult_descriptions(db: &Db) -> Result<std::collections::HashSet<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT w.id FROM comic_fill f JOIN comic_match m ON m.id = f.match_id
         JOIN works w ON w.id = f.work_id
         WHERE w.description = f.description AND json_extract(m.candidate_json, '$.raw.isAdult')",
    )
    .fetch_all(db.pool())
    .await?;
    Ok(ids.into_iter().collect())
}

/// The match that filled the description a work shows, if one did.
pub async fn description_source(db: &Db, work_id: i64) -> Result<Option<ComicMatch>> {
    Ok(sqlx::query_as(
        "SELECT m.* FROM comic_match m JOIN comic_fill f ON f.match_id = m.id
         JOIN works w ON w.id = f.work_id
         WHERE w.id = ? AND w.description IS NOT NULL AND w.description = f.description",
    )
    .bind(work_id)
    .fetch_optional(db.pool())
    .await?)
}

/// The comic works the viewer knows whose match is one of these entries: (entry id, work id, may
/// be offered).
pub async fn works_by_entry(
    db: &Db,
    access: &Access,
    ids: &[i64],
) -> Result<Vec<(i64, i64, bool)>> {
    let list: Vec<String> = ids.iter().map(ToString::to_string).collect();
    let sql = format!(
        "SELECT CAST(m.external_id AS INTEGER), w.id, ({work} AND {shown})
         FROM comic_match m JOIN works w ON w.series_id = m.series_id
             OR (w.series_id IS NULL AND w.id = m.work_id)
         WHERE m.provider = 'anilist' AND m.state IN ('auto_matched', 'confirmed')
           AND m.external_id IN (SELECT CAST(value AS TEXT) FROM json_each(?1))
           AND {known} ORDER BY w.id",
        work = access.work_cond("w"),
        shown = access.shown_cond("w"),
        known = access.own_work_cond("w"),
    );
    Ok(sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(format!("[{}]", list.join(",")))
        .fetch_all(db.pool())
        .await?)
}

/// The works that are comics.
pub async fn comic_ids(db: &Db) -> Result<std::collections::HashSet<i64>> {
    let ids: Vec<i64> = sqlx::query_scalar(
        "SELECT work_id FROM items GROUP BY work_id HAVING SUM(kind <> 'comic') = 0",
    )
    .fetch_all(db.pool())
    .await?;
    Ok(ids.into_iter().collect())
}
