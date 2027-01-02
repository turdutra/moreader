//! Finding duplicates (ADR 0039, 12): the groups of works that may be one book, worked out from
//! the database when an admin asks. Which two are alike is [`domain::duplicate`]; this module
//! builds the blocks in which they are compared, so that no library is compared all with all, and
//! keeps what a person said is not one book. Nothing is read from the disk and nothing is changed
//! but by [`set_works_apart`] and [`set_items_apart`].

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

use domain::duplicate::{Candidate, Facts, Pair, Reason, group, identifiers};

use crate::access::Access;
use crate::{Db, ItemKind, Result, link};

/// An ISBN or ASIN on more works than this identifies nothing.
const MAX_SHARED_ID: usize = 20;
/// The most copies of one file that are compared with each other.
const MAX_COPIES: usize = 100;

/// Works that may be one book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub reason: Reason,
    /// One has only an ebook and another only an audiobook.
    pub formats_differ: bool,
    /// Ascending. One work alone has two items that are the same file.
    pub works: Vec<i64>,
}

/// All that was found.
#[derive(Debug, Default)]
pub struct Duplicates {
    /// The surest first.
    pub groups: Vec<Group>,
    /// For each item whose files another item of the library has too: the lowest id of those.
    pub same_file: HashMap<i64, i64>,
}

#[derive(sqlx::FromRow)]
struct WorkRow {
    id: i64,
    title: String,
    subtitle: Option<String>,
    series_id: Option<i64>,
    series_index: Option<f64>,
    volume_number: Option<f64>,
    chapter_number: Option<f64>,
    volume_end: Option<f64>,
    chapter_end: Option<f64>,
    language: Option<String>,
    isbn: Option<String>,
    asin: Option<String>,
}

#[derive(Default)]
struct Held {
    comic: bool,
    ebook: bool,
    audio: bool,
    duration_s: Option<f64>,
}

/// Every pair of `ids`, smaller first.
fn all_pairs(ids: &[i64]) -> impl Iterator<Item = (i64, i64)> {
    ids.iter().enumerate().flat_map(move |(i, &a)| {
        ids[i + 1..]
            .iter()
            .filter(move |&&b| b != a)
            .map(move |&b| (a.min(b), a.max(b)))
    })
}

async fn pairs_of(db: &Db, sql: &'static str) -> Result<HashSet<(i64, i64)>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(sql).fetch_all(db.pool()).await?;
    Ok(rows.into_iter().collect())
}

/// All files of the items that have a file which is there more than once. Of the others no copy can
/// be found, and they are nearly all of a library.
const FILES_IN_COMMON: &str = "SELECT item_id, fingerprint FROM item_files
     WHERE missing_since IS NULL AND fingerprint <> '' AND item_id IN (
         SELECT item_id FROM item_files WHERE missing_since IS NULL AND fingerprint IN (
             SELECT fingerprint FROM item_files
             WHERE missing_since IS NULL AND fingerprint <> ''
             GROUP BY fingerprint HAVING COUNT(*) > 1))
     ORDER BY item_id, fingerprint";

/// The groups of the works this user sees listed: hidden, gone and trashed ones are left out, and
/// so are works none of whose files is there.
pub async fn find(db: &Db, access: &Access) -> Result<Duplicates> {
    let works: Vec<WorkRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.id, w.title, w.subtitle, w.series_id, w.series_index, w.volume_number,
             w.chapter_number, w.volume_end, w.chapter_end, w.language, w.isbn, w.asin
         FROM works w WHERE {} AND {} ORDER BY w.id",
        access.work_cond("w"),
        access.shown_cond("w"),
    )))
    .fetch_all(db.pool())
    .await?;
    let items: Vec<(i64, i64, String, Option<f64>)> = sqlx::query_as(
        "SELECT id, work_id, kind, duration_s FROM items
         WHERE missing_since IS NULL AND trashed_at IS NULL ORDER BY id",
    )
    .fetch_all(db.pool())
    .await?;
    let files: Vec<(i64, String)> = sqlx::query_as(FILES_IN_COMMON).fetch_all(db.pool()).await?;
    let credits: Vec<(i64, String)> = sqlx::query_as(
        "SELECT wa.work_id, a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.role = 'author'",
    )
    .fetch_all(db.pool())
    .await?;
    let different = pairs_of(db, "SELECT work_id, other_id FROM different_works").await?;
    let split = pairs_of(db, "SELECT work_id, other_id FROM unlinked_works").await?;
    let different_items = pairs_of(db, "SELECT item_id, other_id FROM different_items").await?;

    let listed: HashSet<i64> = works.iter().map(|w| w.id).collect();
    let mut held: HashMap<i64, Held> = HashMap::new();
    let mut work_of: HashMap<i64, i64> = HashMap::new();
    for (id, work, kind, duration) in items {
        if !listed.contains(&work) {
            continue;
        }
        work_of.insert(id, work);
        let held = held.entry(work).or_default();
        match kind.parse::<ItemKind>() {
            Ok(ItemKind::Comic) => held.comic = true,
            Ok(ItemKind::Audio) => {
                held.audio = true;
                held.duration_s = held.duration_s.into_iter().chain(duration).reduce(f64::max);
            }
            _ => held.ebook = true,
        }
    }
    let mut authors: HashMap<i64, Vec<String>> = HashMap::new();
    for (work, name) in credits {
        authors.entry(work).or_default().push(name);
    }
    let works: Vec<&WorkRow> = works.iter().filter(|w| held.contains_key(&w.id)).collect();
    let prepared = |w: &WorkRow| {
        let held = &held[&w.id];
        Candidate::new(&Facts {
            title: &w.title,
            subtitle: w.subtitle.as_deref(),
            authors: authors.get(&w.id).map_or(&[][..], Vec::as_slice),
            series_id: w.series_id,
            series_index: w.series_index,
            volume: w.volume_number,
            chapter: w.chapter_number,
            volume_end: w.volume_end,
            chapter_end: w.chapter_end,
            language: w.language.as_deref(),
            comic: held.comic,
            ebook: held.ebook,
            audio: held.audio,
            duration_s: held.duration_s,
        })
    };
    // Only of the works that are compared with another: most have nothing to be compared with, and
    // the words of a whole library take tens of MB.
    let compared: Vec<OnceLock<Candidate>> = vec![OnceLock::new(); works.len()];
    let candidate = |i: usize| compared[i].get_or_init(|| prepared(works[i]));
    let index: HashMap<i64, usize> = works.iter().enumerate().map(|(i, w)| (w.id, i)).collect();

    // The same file: items whose files are the same, all of them. One track in common (a
    // publisher's jingle) does not make two audiobooks one.
    let mut signatures: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    for (item, fingerprint) in files {
        if work_of.contains_key(&item) {
            signatures.entry(item).or_default().push(fingerprint);
        }
    }
    let mut copies: HashMap<&[String], Vec<i64>> = HashMap::new();
    for (&item, signature) in &signatures {
        copies.entry(signature).or_default().push(item);
    }
    let mut same_file = HashMap::new();
    let mut same_file_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut within: BTreeSet<i64> = BTreeSet::new();
    for items in copies.values().filter(|items| items.len() > 1) {
        for &item in items {
            same_file.insert(item, items[0]);
        }
        for (a, b) in all_pairs(&items[..items.len().min(MAX_COPIES)]) {
            if different_items.contains(&(a, b)) {
                continue;
            }
            let (x, y) = (work_of[&a], work_of[&b]);
            if x == y {
                within.insert(x);
            } else {
                let (x, y) = (index[&x], index[&y]);
                same_file_pairs.insert((x.min(y), x.max(y)));
            }
        }
    }

    let apart_by_hand = |a: usize, b: usize| {
        let (x, y) = (works[a].id, works[b].id);
        different.contains(&(x.min(y), x.max(y)))
    };
    let split_apart = |a: usize, b: usize| {
        let (x, y) = (works[a].id, works[b].id);
        split.contains(&(x.min(y), x.max(y)))
    };
    let may_pair = |a: usize, b: usize| {
        !apart_by_hand(a, b) && !split_apart(a, b) && !candidate(a).certainly_differs(candidate(b))
    };
    let mut pairs: Vec<Pair> = same_file_pairs
        .iter()
        .filter(|&&(a, b)| !apart_by_hand(a, b))
        .map(|&(a, b)| Pair {
            a,
            b,
            reason: Reason::SameFile,
        })
        .collect();

    // One ISBN or ASIN (comics are only compared by series and number).
    let mut by_id: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, work) in works.iter().enumerate() {
        if !held[&work.id].comic {
            for id in identifiers(work.isbn.as_deref(), work.asin.as_deref()) {
                by_id.entry(id).or_default().push(i);
            }
        }
    }
    for block in by_id
        .values()
        .filter(|b| (2..=MAX_SHARED_ID).contains(&b.len()))
    {
        for (i, &a) in block.iter().enumerate() {
            for &b in &block[i + 1..] {
                if may_pair(a, b) {
                    pairs.push(Pair {
                        a,
                        b,
                        reason: Reason::SameId,
                    });
                }
            }
        }
    }

    // Nearly the same title: within one author and first letter.
    let mut blocks: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, work) in works.iter().enumerate() {
        for key in prepared(work).block_keys() {
            blocks.entry(key).or_default().push(i);
        }
    }
    let mut alike: BTreeSet<(usize, usize)> = BTreeSet::new();
    for block in blocks.values() {
        for (i, &a) in block.iter().enumerate() {
            for &b in &block[i + 1..] {
                if candidate(a).nearly_the_same(candidate(b)) && may_pair(a, b) {
                    alike.insert((a.min(b), a.max(b)));
                }
            }
        }
    }
    // An ebook and an audiobook that linking joins by itself ("Merge duplicate books") are not
    // duplicates; those it refused are.
    let across: Vec<(i64, i64)> = alike
        .iter()
        .filter(|&&(a, b)| candidate(a).formats_differ(candidate(b)))
        .map(|&(a, b)| (works[a].id, works[b].id))
        .collect();
    let joined = link::would_join(db, &across).await?;
    pairs.extend(
        alike
            .iter()
            .filter(|&&(a, b)| !joined.contains(&(works[a].id, works[b].id)))
            .map(|&(a, b)| Pair {
                a,
                b,
                reason: Reason::Similar,
            }),
    );

    let apart = |a: usize, b: usize| {
        let sure = same_file_pairs.contains(&(a.min(b), a.max(b)));
        apart_by_hand(a, b)
            || (!sure && (split_apart(a, b) || candidate(a).certainly_differs(candidate(b))))
    };
    let mut groups: Vec<Group> = group(pairs, apart)
        .into_iter()
        .map(|(reason, members)| Group {
            reason,
            formats_differ: members.iter().any(|&a| {
                members
                    .iter()
                    .any(|&b| candidate(a).formats_differ(candidate(b)))
            }),
            works: members.iter().map(|&i| works[i].id).collect(),
        })
        .collect();
    // A work with the same file twice, unless a group says "same file" about it already.
    let shown: HashSet<i64> = groups
        .iter()
        .filter(|g| g.reason == Reason::SameFile)
        .flat_map(|g| g.works.iter().copied())
        .collect();
    groups.extend(
        within
            .into_iter()
            .filter(|work| !shown.contains(work))
            .map(|work| Group {
                reason: Reason::SameFile,
                formats_differ: false,
                works: vec![work],
            }),
    );
    groups.sort_by(|a, b| (a.reason, &a.works).cmp(&(b.reason, &b.works)));
    Ok(Duplicates { groups, same_file })
}

/// A work of a group, with what one needs to decide.
#[derive(Debug, sqlx::FromRow)]
pub struct Details {
    pub id: i64,
    pub title: String,
    pub subtitle: Option<String>,
    pub series_id: Option<i64>,
    pub series_name: Option<String>,
    pub series_index: Option<f64>,
    pub volume_number: Option<f64>,
    pub chapter_number: Option<f64>,
    pub volume_end: Option<f64>,
    pub chapter_end: Option<f64>,
    pub published_year: Option<i64>,
    pub language: Option<String>,
    pub isbn: Option<String>,
    pub asin: Option<String>,
    pub has_cover: bool,
}

/// One of its items.
#[derive(Debug, sqlx::FromRow)]
pub struct Copy {
    pub id: i64,
    pub work_id: i64,
    pub library_id: i64,
    pub library_name: String,
    pub kind: String,
    /// Relative to the library folder.
    pub root_path: String,
    pub duration_s: Option<f64>,
    pub pages: Option<i64>,
    pub missing: bool,
    /// Bytes, all files together.
    pub size: i64,
    /// Its library allows deleting.
    pub allow_delete: bool,
}

/// The works `ids`, their authors and their items (not those in the trash). Only for an admin, who
/// sees every library.
pub async fn details(
    db: &Db,
    ids: &[i64],
) -> Result<(Vec<Details>, HashMap<i64, Vec<String>>, Vec<Copy>)> {
    let ids = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
    let works = sqlx::query_as(
        "SELECT w.id, w.title, w.subtitle, w.series_id, s.name AS series_name, w.series_index,
             w.volume_number, w.chapter_number, w.volume_end, w.chapter_end, w.published_year, w.language, w.isbn, w.asin,
             EXISTS (SELECT 1 FROM covers c WHERE c.work_id = w.id) AS has_cover
         FROM works w LEFT JOIN series s ON s.id = w.series_id
         WHERE w.id IN (SELECT value FROM json_each(?))",
    )
    .bind(&ids)
    .fetch_all(db.pool())
    .await?;
    let credits: Vec<(i64, String)> = sqlx::query_as(
        "SELECT wa.work_id, a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
         WHERE wa.role = 'author' AND wa.work_id IN (SELECT value FROM json_each(?))
         ORDER BY wa.work_id, wa.position",
    )
    .bind(&ids)
    .fetch_all(db.pool())
    .await?;
    let mut authors: HashMap<i64, Vec<String>> = HashMap::new();
    for (work, name) in credits {
        authors.entry(work).or_default().push(name);
    }
    let copies = sqlx::query_as(
        "SELECT i.id, i.work_id, i.library_id, l.name AS library_name, i.kind, i.root_path,
             i.duration_s, i.pages, i.missing_since IS NOT NULL AS missing,
             COALESCE((SELECT SUM(f.size) FROM item_files f WHERE f.item_id = i.id), 0) AS size,
             l.allow_delete
         FROM items i JOIN libraries l ON l.id = i.library_id
         WHERE i.trashed_at IS NULL AND i.work_id IN (SELECT value FROM json_each(?))
         ORDER BY i.work_id, i.id",
    )
    .bind(&ids)
    .fetch_all(db.pool())
    .await?;
    Ok((works, authors, copies))
}

/// A person said these works are not one book: every pair of them. Neither "Find duplicates",
/// "Merge duplicate books" nor a scan puts them together any more (the files of one never join
/// another, as after a split); a merge by hand still can.
pub async fn set_works_apart(db: &Db, works: &[i64]) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for (a, b) in all_pairs(works) {
        sqlx::query("INSERT OR IGNORE INTO different_works VALUES (?, ?)")
            .bind(a)
            .bind(b)
            .execute(&mut *tx)
            .await?;
        for (from, not) in [(a, b), (b, a)] {
            sqlx::query(
                "INSERT OR IGNORE INTO unlinked_files
                 SELECT f.fingerprint, ?2 FROM item_files f JOIN items i ON i.id = f.item_id
                 WHERE i.work_id = ?1 AND f.fingerprint NOT IN
                     (SELECT g.fingerprint FROM item_files g JOIN items j ON j.id = g.item_id
                      WHERE j.work_id = ?2)",
            )
            .bind(from)
            .bind(not)
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// A person said these items are not the same book, although their files are the same.
pub async fn set_items_apart(db: &Db, items: &[i64]) -> Result<()> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    for (a, b) in all_pairs(items) {
        sqlx::query("INSERT OR IGNORE INTO different_items VALUES (?, ?)")
            .bind(a)
            .bind(b)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Of a library of 20,000 books this is a handful of rows and not all its files.
    #[tokio::test]
    async fn only_the_files_of_items_with_a_file_in_common_are_loaded() {
        let db = Db::open_in_memory().await.unwrap();
        for sql in [
            "INSERT INTO libraries (id, name, root) VALUES (1, 'a', '/a')",
            "INSERT INTO works (id, title, title_key, sort_title) VALUES (1, 'a', 'a', 'a')",
            "INSERT INTO items (id, library_id, work_id, kind, root_path)
             VALUES (1, 1, 1, 'audio', 'a'), (2, 1, 1, 'audio', 'b'), (3, 1, 1, 'epub', 'c'),
                    (4, 1, 1, 'epub', 'd')",
            // 1 and 2 share a track; the copy of 3 is gone from the disk.
            "INSERT INTO item_files (item_id, library_id, path, fingerprint, size, missing_since)
             VALUES (1, 1, 'a/1', 'one', 1, NULL), (1, 1, 'a/2', 'two', 1, NULL),
                    (2, 1, 'b/1', 'one', 1, NULL), (3, 1, 'c', 'three', 1, NULL),
                    (4, 1, 'd', 'three', 1, 5)",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        let rows: Vec<(i64, String)> = sqlx::query_as(FILES_IN_COMMON)
            .fetch_all(db.pool())
            .await
            .unwrap();
        let rows: Vec<(i64, &str)> = rows.iter().map(|(id, f)| (*id, f.as_str())).collect();
        assert_eq!(rows, [(1, "one"), (1, "two"), (2, "one")]);
    }
}
