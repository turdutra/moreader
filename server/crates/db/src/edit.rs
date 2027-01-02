//! Changing a work after it was created: editing fields (by a person, or from a metadata
//! candidate), locking fields so that matching leaves them alone, merging works and splitting an
//! item off into its own work.
//!
//! A *locked* field is one a person set by hand. [`apply`] writes whatever the [`WorkPatch`] says
//! and records the lock changes it is given; deciding which fields a metadata candidate may
//! change (the unlocked ones) is the caller's job, see `matcher::plan`.
//!
//! The people on a work are matched like [`crate::works::insert`] does: by normalised name, a
//! name shared by several authors creates a new author.

use sqlx::{Sqlite, Transaction};

use crate::genres;
use crate::link;
use crate::matching::{self, MatchState};
use crate::reviews::{self, MoveCounts};
use crate::works::string_array_json;
use crate::{ContributorRole, Db, Result};

/// The fields a person can lock. `series` covers the series and the position in it; `authors`
/// and `narrators` are the credits of that role.
pub const LOCKABLE_FIELDS: [&str; 14] = [
    "title",
    "subtitle",
    "description",
    "series",
    "language",
    "isbn",
    "asin",
    "published_year",
    "authors",
    "narrators",
    "cover",
    "genres",
    "tags",
    "reading_direction",
];

/// True for a name in [`LOCKABLE_FIELDS`].
pub fn is_lockable(field: &str) -> bool {
    LOCKABLE_FIELDS.contains(&field)
}

/// The series of a work and its position in it.
#[derive(Debug, Clone, PartialEq)]
pub struct SeriesPatch {
    pub name: String,
    pub index: Option<f64>,
}

/// What to change on a work. `None` leaves a field alone; for the optional fields,
/// `Some(None)` clears it. `title` cannot be cleared.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WorkPatch {
    pub title: Option<String>,
    pub subtitle: Option<Option<String>>,
    pub description: Option<Option<String>>,
    pub series: Option<Option<SeriesPatch>>,
    pub language: Option<Option<String>>,
    pub isbn: Option<Option<String>>,
    pub asin: Option<Option<String>>,
    pub published_year: Option<Option<i64>>,
    /// The whole list of people credited as author, in order. An empty list removes them all.
    pub authors: Option<Vec<String>>,
    pub narrators: Option<Vec<String>>,
    /// Genre slugs (`domain::genre`).
    pub genres: Option<Vec<String>>,
    pub tags: Option<Vec<String>>,
}

impl WorkPatch {
    /// The lockable names of the fields this patch changes.
    pub fn fields(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        let mut add = |present: bool, name: &'static str| {
            if present {
                out.push(name);
            }
        };
        add(self.title.is_some(), "title");
        add(self.subtitle.is_some(), "subtitle");
        add(self.description.is_some(), "description");
        add(self.series.is_some(), "series");
        add(self.language.is_some(), "language");
        add(self.isbn.is_some(), "isbn");
        add(self.asin.is_some(), "asin");
        add(self.published_year.is_some(), "published_year");
        add(self.authors.is_some(), "authors");
        add(self.narrators.is_some(), "narrators");
        add(self.genres.is_some(), "genres");
        add(self.tags.is_some(), "tags");
        out
    }

    pub fn is_empty(&self) -> bool {
        self.fields().is_empty()
    }

    /// This patch without the fields named in `locked`.
    pub fn without(&self, locked: &[String]) -> WorkPatch {
        let free = |name: &str| !locked.iter().any(|l| l == name);
        let mut out = self.clone();
        if !free("title") {
            out.title = None;
        }
        if !free("subtitle") {
            out.subtitle = None;
        }
        if !free("description") {
            out.description = None;
        }
        if !free("series") {
            out.series = None;
        }
        if !free("language") {
            out.language = None;
        }
        if !free("isbn") {
            out.isbn = None;
        }
        if !free("asin") {
            out.asin = None;
        }
        if !free("published_year") {
            out.published_year = None;
        }
        if !free("authors") {
            out.authors = None;
        }
        if !free("narrators") {
            out.narrators = None;
        }
        if !free("genres") {
            out.genres = None;
        }
        if !free("tags") {
            out.tags = None;
        }
        out
    }
}

/// What [`apply_unlocked`] did.
#[derive(Debug, Clone, PartialEq)]
pub enum PatchOutcome {
    /// The work exists; these are the fields that were written: those of the patch that were not
    /// locked at that moment (possibly none, then nothing was written).
    Written(Vec<&'static str>),
    /// The work does not exist (any more: it may have been merged into another one). Nothing was
    /// written.
    WorkGone,
}

/// The locked fields of a work (sorted), or `None` if there is no such work.
pub async fn locked_fields(db: &Db, work_id: i64) -> Result<Option<Vec<String>>> {
    let json: Option<String> = sqlx::query_scalar("SELECT locked_fields FROM works WHERE id = ?")
        .bind(work_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(json.map(|j| parse_locked(&j)))
}

/// The field names in a `locked_fields` JSON array (what `works.locked_fields` stores), sorted.
/// Anything that is not an array of strings gives an empty list.
pub fn parse_locked(json: &str) -> Vec<String> {
    let mut v: Vec<String> = serde_json::from_str(json).unwrap_or_default();
    v.sort();
    v.dedup();
    v
}

fn encode_locked(fields: &[String]) -> String {
    serde_json::to_string(fields).expect("a list of strings always serialises")
}

/// Change a work in one transaction: write `patch`, then add `lock` to and remove `unlock` from
/// its locked fields (names that are not in [`LOCKABLE_FIELDS`] are ignored; `unlock` wins when
/// a name is in both). `updated_at` becomes `now`. Returns false if there is no such work.
pub async fn apply(
    db: &Db,
    work_id: i64,
    patch: &WorkPatch,
    lock: &[&str],
    unlock: &[&str],
    now: i64,
) -> Result<bool> {
    Ok(apply_in_tx(db, work_id, patch, lock, unlock, now, false)
        .await?
        .is_some())
}

/// Write the fields of `patch` that are not locked, deciding *inside* the write transaction.
///
/// For callers that computed `patch` from an earlier snapshot of the work (the matcher does, and
/// then talks to providers for seconds): a person may have edited and locked a field since, and
/// the snapshot's lock list is stale. The lock list is read again under the write lock and the
/// locked fields are dropped from the patch. A work that vanished meanwhile (merged into another
/// one) is reported as [`PatchOutcome::WorkGone`] and the caller must write nothing about it.
pub async fn apply_unlocked(
    db: &Db,
    work_id: i64,
    patch: &WorkPatch,
    now: i64,
) -> Result<PatchOutcome> {
    Ok(
        match apply_in_tx(db, work_id, patch, &[], &[], now, true).await? {
            Some(written) => PatchOutcome::Written(written.fields()),
            None => PatchOutcome::WorkGone,
        },
    )
}

/// The body of [`apply`] and [`apply_unlocked`]; `None` if there is no such work, else the patch
/// that was written.
async fn apply_in_tx(
    db: &Db,
    work_id: i64,
    patch: &WorkPatch,
    lock: &[&str],
    unlock: &[&str],
    now: i64,
    skip_locked: bool,
) -> Result<Option<WorkPatch>> {
    // IMMEDIATE: nobody else writes between our reads and writes (new authors, lock list).
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let written = write_patch(&mut tx, work_id, patch, lock, unlock, now, skip_locked).await?;
    tx.commit().await?;
    Ok(written)
}

/// What is recorded with a metadata candidate that is applied: the provider's record, the new
/// match state and, when a person chose it, who.
#[derive(Debug, Clone)]
pub struct AppliedCandidate {
    pub provider: String,
    pub external_id: String,
    /// The whole candidate as JSON.
    pub raw_json: String,
    pub state: MatchState,
    pub score: f64,
    /// The user who picked it (ADR 0022); `None` when no person did (the automatic match and
    /// "match again").
    pub identified_by: Option<i64>,
    /// The genres, subjects and tags of this record, and of other providers' records of the
    /// same book (ADR 0026), by provider name.
    pub terms: Vec<(String, Vec<String>)>,
}

/// [`apply_unlocked`] for a metadata candidate, **together with its record**: the provider's
/// record, the match state, the end of the stored candidates and who chose it are written in the
/// same transaction, so the work is never changed without saying so.
pub async fn apply_candidate(
    db: &Db,
    work_id: i64,
    patch: &WorkPatch,
    applied: &AppliedCandidate,
    now: i64,
) -> Result<PatchOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let Some(written) = write_patch(&mut tx, work_id, patch, &[], &[], now, true).await? else {
        return Ok(PatchOutcome::WorkGone);
    };
    matching::upsert_source_conn(
        &mut tx,
        work_id,
        &applied.provider,
        &applied.external_id,
        &applied.raw_json,
        true,
        now,
    )
    .await?;
    matching::clear_candidates_conn(&mut tx, work_id).await?;
    genres::clear_providers(&mut tx, work_id).await?;
    for (provider, terms) in &applied.terms {
        if let Some(source) = domain::genre::Source::parse(provider) {
            genres::set_source(&mut tx, work_id, source, terms).await?;
        }
    }
    genres::recompute(&mut tx, work_id, now).await?;
    genres::filled(&mut tx, work_id).await?;
    matching::set_match_conn(&mut tx, work_id, applied.state, Some(applied.score), now).await?;
    if let Some(user_id) = applied.identified_by {
        // `updated_at` moves too: clients cache by it, and a candidate may change only the cover.
        sqlx::query(
            "UPDATE works SET last_identified_by = ?1, last_identified_at = ?2, updated_at = ?2
             WHERE id = ?3",
        )
        .bind(user_id)
        .bind(now)
        .bind(work_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(PatchOutcome::Written(written.fields()))
}

/// Write `patch` and the lock changes on `tx`; `None` if there is no such work, else the patch
/// that was written. With `skip_locked` the fields locked right now are left out of it, and an
/// empty result writes nothing at all.
async fn write_patch(
    tx: &mut Transaction<'_, Sqlite>,
    work_id: i64,
    patch: &WorkPatch,
    lock: &[&str],
    unlock: &[&str],
    now: i64,
    skip_locked: bool,
) -> Result<Option<WorkPatch>> {
    let Some(current): Option<String> =
        sqlx::query_scalar("SELECT locked_fields FROM works WHERE id = ?")
            .bind(work_id)
            .fetch_optional(&mut **tx)
            .await?
    else {
        return Ok(None);
    };
    let filtered;
    let patch = if skip_locked {
        filtered = patch.without(&parse_locked(&current));
        if filtered.is_empty() {
            return Ok(Some(filtered));
        }
        &filtered
    } else {
        patch
    };

    let series_id = match &patch.series {
        Some(Some(s)) => Some(series_get_or_create_tx(tx, &s.name).await?),
        _ => None,
    };

    let mut qb = sqlx::QueryBuilder::<Sqlite>::new("UPDATE works SET updated_at = ");
    qb.push_bind(now);
    if let Some(v) = &patch.title {
        qb.push(", title = ").push_bind(v.clone());
        qb.push(", title_key = ")
            .push_bind(domain::link::title_key(v));
        qb.push(", sort_title = ").push_bind(crate::sort_key(v));
    }
    if let Some(v) = &patch.subtitle {
        qb.push(", subtitle = ").push_bind(v.clone());
    }
    if let Some(v) = &patch.description {
        qb.push(", description = ").push_bind(v.clone());
    }
    match &patch.series {
        Some(Some(s)) => {
            qb.push(", series_id = ").push_bind(series_id);
            qb.push(", series_index = ").push_bind(s.index);
        }
        Some(None) => {
            qb.push(", series_id = NULL, series_index = NULL");
        }
        None => {}
    }
    if let Some(v) = &patch.language {
        qb.push(", language = ").push_bind(v.clone());
    }
    if let Some(v) = &patch.isbn {
        qb.push(", isbn = ").push_bind(v.clone());
    }
    if let Some(v) = &patch.asin {
        qb.push(", asin = ").push_bind(v.clone());
    }
    if let Some(v) = &patch.published_year {
        qb.push(", published_year = ").push_bind(*v);
    }
    if let Some(v) = &patch.genres {
        qb.push(", genres = ").push_bind(string_array_json(v));
    }
    if let Some(v) = &patch.tags {
        qb.push(", tags = ").push_bind(string_array_json(v));
    }

    let mut locked = parse_locked(&current);
    for field in lock {
        if is_lockable(field) && !locked.iter().any(|l| l == field) {
            locked.push((*field).to_owned());
        }
    }
    // Handed back to the file and the match: the chosen direction goes, and both say it again.
    let direction_back =
        unlock.contains(&"reading_direction") && locked.iter().any(|l| l == "reading_direction");
    locked.retain(|l| is_lockable(l) && !unlock.contains(&l.as_str()));
    locked.sort();
    qb.push(", locked_fields = ")
        .push_bind(encode_locked(&locked));
    qb.push(" WHERE id = ").push_bind(work_id);
    qb.build().execute(&mut **tx).await?;
    if direction_back {
        crate::comics::direction_back_tx(tx, work_id).await?;
    }

    if let Some(names) = &patch.authors {
        replace_credits_tx(tx, work_id, ContributorRole::Author, names).await?;
    }
    if let Some(names) = &patch.narrators {
        replace_credits_tx(tx, work_id, ContributorRole::Narrator, names).await?;
    }
    // Handed back: the sources fill the list again.
    // The mapping also depends on the language.
    let remap = patch.language.is_some() && patch.genres.is_none() && patch.tags.is_none();
    if remap || unlock.iter().any(|f| matches!(*f, "genres" | "tags")) {
        genres::recompute(tx, work_id, now).await?;
    }
    Ok(Some(patch.clone()))
}

pub(crate) async fn series_get_or_create_tx(
    tx: &mut Transaction<'_, Sqlite>,
    name: &str,
) -> Result<i64> {
    let key = domain::normalize_name(name);
    let existing: Option<i64> =
        sqlx::query_scalar("SELECT id FROM series WHERE name_key = ? ORDER BY id LIMIT 1")
            .bind(&key)
            .fetch_optional(&mut **tx)
            .await?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = sqlx::query_scalar(
        "INSERT INTO series (name, name_key, sort_name) VALUES (?, ?, ?) RETURNING id",
    )
    .bind(name)
    .bind(&key)
    .bind(crate::sort_key(name))
    .fetch_one(&mut **tx)
    .await?;
    Ok(id)
}

/// Replace the people credited in `role` with `names` (in order; blank names and repeats are
/// dropped). Authors left without any credit are deleted.
pub(crate) async fn replace_credits_tx(
    tx: &mut Transaction<'_, Sqlite>,
    work_id: i64,
    role: ContributorRole,
    names: &[String],
) -> Result<()> {
    let before: Vec<i64> =
        sqlx::query_scalar("SELECT author_id FROM work_authors WHERE work_id = ? AND role = ?")
            .bind(work_id)
            .bind(role.as_str())
            .fetch_all(&mut **tx)
            .await?;
    sqlx::query("DELETE FROM work_authors WHERE work_id = ? AND role = ?")
        .bind(work_id)
        .bind(role.as_str())
        .execute(&mut **tx)
        .await?;

    let mut position: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(position) + 1, 0) FROM work_authors WHERE work_id = ?",
    )
    .bind(work_id)
    .fetch_one(&mut **tx)
    .await?;
    let mut seen = Vec::new();
    for name in names {
        let name = name.trim();
        let key = domain::normalize_name(name);
        if key.is_empty() || seen.contains(&key) {
            continue;
        }
        let existing: Vec<i64> =
            sqlx::query_scalar("SELECT id FROM authors WHERE name_key = ? LIMIT 2")
                .bind(&key)
                .fetch_all(&mut **tx)
                .await?;
        let author_id = match existing.as_slice() {
            [id] => *id,
            _ => crate::authors::insert(tx, name, &key, None).await?,
        };
        sqlx::query(
            "INSERT INTO work_authors (work_id, author_id, role, position) VALUES (?, ?, ?, ?)",
        )
        .bind(work_id)
        .bind(author_id)
        .bind(role.as_str())
        .bind(position)
        .execute(&mut **tx)
        .await?;
        position += 1;
        seen.push(key);
    }
    for author_id in before {
        sqlx::query(
            "DELETE FROM authors WHERE id = ?
             AND NOT EXISTS (SELECT 1 FROM work_authors WHERE author_id = authors.id)",
        )
        .bind(author_id)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/// What [`merge_works`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergeOutcome {
    /// How many items moved to the target work.
    pub moved_items: u64,
    /// The works that were deleted (the ones that existed and were not the target).
    pub deleted: Vec<i64>,
    /// What happened to the reviews and reads of the deleted works, summed over them.
    pub user_data: MoveCounts,
}

/// Merge the works `from` into `into`, in one transaction: their items move to `into` and the
/// emptied works are deleted (their credits, cover row, match state, candidates and metadata
/// sources go with them). `into` keeps its own metadata. Works in `from` that do not exist, and
/// `into` itself, are skipped. A target that does not exist is an error
/// ([`crate::Error::Sqlx`], foreign key) when there is something to move.
///
/// Reviews (ratings) and reads of the merged works move to `into` in the same transaction, with
/// the conflict rules of [`crate::reviews::move_reviews_and_reads`] (the newer live review wins, the
/// stronger open read wins, finished reads are all kept); the moved rows get `updated_at = now`,
/// so they show in the changes feed. `outcome.reviews` and `outcome.reads` add up what that did.
///
/// **Extending it:** any other user data that belongs to a work must be re-pointed to `into` in
/// [`repoint_work_data`] before the old work is deleted, or it would be deleted with it.
pub async fn merge_works(db: &Db, into: i64, from: &[i64], now: i64) -> Result<MergeOutcome> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let outcome = merge_works_tx(&mut tx, into, from, now).await?;
    tx.commit().await?;
    Ok(outcome)
}

/// [`merge_works`] inside a transaction the caller owns.
pub(crate) async fn merge_works_tx(
    tx: &mut Transaction<'_, Sqlite>,
    into: i64,
    from: &[i64],
    now: i64,
) -> Result<MergeOutcome> {
    let mut outcome = MergeOutcome {
        moved_items: 0,
        deleted: Vec::new(),
        user_data: MoveCounts::default(),
    };
    for &old in from {
        if old == into || outcome.deleted.contains(&old) {
            continue;
        }
        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM works WHERE id = ?)")
            .bind(old)
            .fetch_one(&mut **tx)
            .await?;
        if !exists {
            continue;
        }
        let moved = sqlx::query("UPDATE items SET work_id = ?, updated_at = ? WHERE work_id = ?")
            .bind(into)
            .bind(now)
            .bind(old)
            .execute(&mut **tx)
            .await?
            .rows_affected();
        let counts = repoint_work_data(tx, old, into, now).await?;
        outcome.user_data.reviews_moved += counts.reviews_moved;
        outcome.user_data.reviews_dropped += counts.reviews_dropped;
        outcome.user_data.reads_moved += counts.reads_moved;
        outcome.user_data.reads_dropped += counts.reads_dropped;
        // What a match filled was that work's: `into` has its own match, or none.
        sqlx::query("DELETE FROM work_genre_sources WHERE work_id = ? AND source = 'anilist'")
            .bind(old)
            .execute(&mut **tx)
            .await?;
        genres::move_sources(tx, old, into).await?;
        genres::recompute(tx, into, now).await?;
        sqlx::query("DELETE FROM works WHERE id = ?")
            .bind(old)
            .execute(&mut **tx)
            .await?;
        outcome.moved_items += moved;
        outcome.deleted.push(old);
    }
    if !outcome.deleted.is_empty() {
        sqlx::query("UPDATE works SET updated_at = ? WHERE id = ?")
            .bind(now)
            .bind(into)
            .execute(&mut **tx)
            .await?;
    }
    Ok(outcome)
}

/// Re-point the data that belongs to work `old` to work `into`, so deleting `old` loses nothing:
/// the items are moved by the caller; reviews and reads move here (ADR 0006), with the conflict
/// rules of [`crate::reviews::move_reviews_and_reads`]. Progress hangs off the item, so it moves
/// with it. Folders and hidden works move too (and the split records). Add any new per-work user
/// data here, in this transaction.
async fn repoint_work_data(
    tx: &mut Transaction<'_, Sqlite>,
    old: i64,
    into: i64,
    now: i64,
) -> Result<MoveCounts> {
    repoint_organisation(tx, old, into, now).await?;
    // The clippings of the items went with them (a trigger of migration 0016); these are the ones
    // whose file is gone.
    sqlx::query("UPDATE clippings SET work_id = ?, updated_at = ? WHERE work_id = ?")
        .bind(into)
        .bind(now)
        .bind(old)
        .execute(&mut **tx)
        .await?;
    // Words with an item follow it by themselves; these are the ones whose file is gone.
    sqlx::query("UPDATE user_words SET work_id = ? WHERE work_id = ?")
        .bind(into)
        .bind(old)
        .execute(&mut **tx)
        .await?;
    link::repoint_splits_tx(tx, old, into).await?;
    // Pages hidden in a book without a series (ADR 0039 slice 13).
    sqlx::query("UPDATE OR IGNORE hidden_pages SET work_id = ? WHERE work_id = ?")
        .bind(into)
        .bind(old)
        .execute(&mut **tx)
        .await?;
    // And those of its series, when the book it becomes is in another one or in none. (A book that
    // changes its series keeps them by a trigger of migration 0036.)
    let followed = sqlx::query(
        "INSERT OR IGNORE INTO hidden_pages (series_id, work_id, crc32, size, sample_item_id,
                                             sample_index, hidden_by, hidden_at)
         SELECT i.series_id, CASE WHEN i.series_id IS NULL THEN i.id END, h.crc32, h.size,
                h.sample_item_id, h.sample_index, h.hidden_by, h.hidden_at
         FROM works o JOIN works i ON i.id = ?2 JOIN hidden_pages h ON h.series_id = o.series_id
         WHERE o.id = ?1 AND i.series_id IS NOT o.series_id",
    )
    .bind(old)
    .bind(into)
    .execute(&mut **tx)
    .await?;
    if followed.rows_affected() > 0 {
        sqlx::query("UPDATE hidden_pages_revision SET revision = revision + 1 WHERE id = 1")
            .execute(&mut **tx)
            .await?;
    }
    reviews::move_reviews_and_reads_tx(tx, old, into, now).await
}

/// Folders, reading lists, folder covers and hidden works that name `old` now name `into`
/// (deleting `old` would otherwise drop them). A merged work stays hidden only for those who had
/// hidden both: nobody loses sight of a book by a merge.
async fn repoint_organisation(
    tx: &mut Transaction<'_, Sqlite>,
    old: i64,
    into: i64,
    now: i64,
) -> Result<()> {
    for sql in [
        // What an import put there is still the import's, and goes when it is taken back.
        "INSERT OR REPLACE INTO import_shelved (import_id, collection_id, work_id, updated_at)
         SELECT s.import_id, s.collection_id, ?2, ?3 FROM import_shelved s
         JOIN collection_works o ON o.collection_id = s.collection_id AND o.work_id = s.work_id
              AND o.updated_at = s.updated_at AND o.deleted_at IS NULL
         WHERE s.work_id = ?1 AND NOT EXISTS
             (SELECT 1 FROM collection_works t WHERE t.collection_id = s.collection_id
              AND t.work_id = ?2 AND t.deleted_at IS NULL)",
        // A folder that had `into` removed and `old` in it gets it back.
        "UPDATE collection_works SET deleted_at = NULL, updated_at = ?3,
             position = (SELECT o.position FROM collection_works o
                         WHERE o.collection_id = collection_works.collection_id AND o.work_id = ?1)
         WHERE work_id = ?2 AND deleted_at IS NOT NULL AND collection_id IN
             (SELECT collection_id FROM collection_works WHERE work_id = ?1 AND deleted_at IS NULL)",
        "INSERT OR IGNORE INTO collection_works
             (collection_id, work_id, position, added_at, updated_at)
         SELECT collection_id, ?2, position, added_at, ?3 FROM collection_works
         WHERE work_id = ?1 AND deleted_at IS NULL",
        "UPDATE collections SET cover_work_id = ?2, updated_at = ?3 WHERE cover_work_id = ?1",
        "UPDATE hidden_works SET deleted_at = ?3, updated_at = ?3
         WHERE work_id = ?2 AND deleted_at IS NULL AND user_id NOT IN
             (SELECT user_id FROM hidden_works WHERE work_id = ?1 AND deleted_at IS NULL)",
    ] {
        sqlx::query(sql)
            .bind(old)
            .bind(into)
            .bind(now)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

/// What [`split_item`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitOutcome {
    pub old_work_id: i64,
    pub new_work_id: i64,
}

/// Move an item to a new work that copies the metadata of its current work (fields, locks,
/// credits, the match state and the stored provider records; the cover file is the caller's to
/// copy). Reviews, ratings and reads stay on the **original** work: they are about the book as a
/// person knew it (ADR 0006), the split cannot tell which of the two books the person meant, and
/// copying them would double-count stats; progress follows the item. A person who meant the new
/// work re-rates it, and nothing is lost. The split is recorded ([`crate::link`]) so that linking
/// by title or identifier does not join the two again. Returns `None` if there is no such item. Both works get
/// `updated_at = now`.
pub async fn split_item(db: &Db, item_id: i64, now: i64) -> Result<Option<SplitOutcome>> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let Some(old): Option<i64> = sqlx::query_scalar("SELECT work_id FROM items WHERE id = ?")
        .bind(item_id)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(None);
    };
    let new: i64 = sqlx::query_scalar(
        "INSERT INTO works (title, subtitle, description, series_id, series_index, language,
                            isbn, asin, published_year, locked_fields, volume_number,
                            chapter_number, reading_direction, age_rating, genres, tags, title_key,
                            sort_title, volume_end, chapter_end, series_count, created_at,
                            updated_at)
         SELECT title, subtitle, description, series_id, series_index, language, isbn, asin,
                published_year, locked_fields, volume_number, chapter_number, reading_direction,
                age_rating, genres, tags, title_key, sort_title, volume_end, chapter_end,
                series_count, ?1, ?1 FROM works WHERE id = ?2
         RETURNING id",
    )
    .bind(now)
    .bind(old)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO work_authors (work_id, author_id, role, position)
         SELECT ?, author_id, role, position FROM work_authors WHERE work_id = ?",
    )
    .bind(new)
    .bind(old)
    .execute(&mut *tx)
    .await?;
    // A work that is still waiting for a match is matched again on its own; one a person or the
    // matcher settled keeps its state.
    sqlx::query(
        "INSERT INTO work_match (work_id, state, score, attempts, updated_at)
         SELECT ?, state, score, 0, ? FROM work_match
         WHERE work_id = ? AND state IN ('auto_matched', 'confirmed', 'no_match')",
    )
    .bind(new)
    .bind(now)
    .bind(old)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO metadata_sources (work_id, provider, external_id, raw_json, fetched_at,
                                       applied_at)
         SELECT ?, provider, external_id, raw_json, fetched_at, applied_at
         FROM metadata_sources WHERE work_id = ?",
    )
    .bind(new)
    .bind(old)
    .execute(&mut *tx)
    .await?;
    genres::move_sources(&mut tx, old, new).await?;
    // The pages hidden in a book without a series are hidden in both halves (ADR 0039 slice 13).
    sqlx::query(
        "INSERT INTO hidden_pages (work_id, crc32, size, sample_item_id, sample_index, hidden_by,
                                   hidden_at)
         SELECT ?, crc32, size, sample_item_id, sample_index, hidden_by, hidden_at
         FROM hidden_pages WHERE work_id = ?",
    )
    .bind(new)
    .bind(old)
    .execute(&mut *tx)
    .await?;
    // Of a comic without a series the match is its own: the copy needs one too.
    sqlx::query(
        "INSERT INTO comic_match (work_id, provider, state, external_id, score, candidate_json,
             title, fetched_at, attempts, next_attempt_at, revision)
         SELECT ?, provider, state, external_id, score, candidate_json, title, fetched_at,
             attempts, next_attempt_at, revision
         FROM comic_match WHERE work_id = ?",
    )
    .bind(new)
    .bind(old)
    .execute(&mut *tx)
    .await?;
    // So that what a match filled is not taken for the files' own in the copy.
    sqlx::query(
        "INSERT INTO comic_fill (work_id, match_id, revision, description, authors, age_rating,
             reading_direction)
         SELECT ?1, COALESCE((SELECT id FROM comic_match WHERE work_id = ?1), match_id), revision,
             description, authors, age_rating, reading_direction
         FROM comic_fill WHERE work_id = ?2",
    )
    .bind(new)
    .bind(old)
    .execute(&mut *tx)
    .await?;
    sqlx::query("UPDATE items SET work_id = ?, updated_at = ? WHERE id = ?")
        .bind(new)
        .bind(now)
        .bind(item_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE works SET updated_at = ? WHERE id = ?")
        .bind(now)
        .bind(old)
        .execute(&mut *tx)
        .await?;
    // Remembered, so that neither a scan nor the linking pass puts them together again.
    link::record_split_tx(&mut tx, item_id, old, new).await?;
    tx.commit().await?;
    Ok(Some(SplitOutcome {
        old_work_id: old,
        new_work_id: new,
    }))
}

/// Set (or clear, with `None`) how a comic is read. A person's choice is locked: neither the file
/// nor a match replaces it. `updated_at` becomes `now`. Returns false if
/// there is no such work.
pub async fn set_reading_direction(
    db: &Db,
    work_id: i64,
    direction: Option<crate::ReadingDirection>,
    now: i64,
) -> Result<bool> {
    let done = sqlx::query(
        "UPDATE works SET reading_direction = ?1, updated_at = ?2,
             locked_fields = CASE
                 WHEN ?1 IS NULL OR EXISTS (SELECT 1 FROM json_each(works.locked_fields)
                     WHERE value = 'reading_direction') THEN locked_fields
                 ELSE json_insert(locked_fields, '$[#]', 'reading_direction') END
         WHERE id = ?3",
    )
    .bind(direction.map(crate::ReadingDirection::as_str))
    .bind(now)
    .bind(work_id)
    .execute(db.pool())
    .await?;
    Ok(done.rows_affected() > 0)
}
