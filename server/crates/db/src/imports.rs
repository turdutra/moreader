//! Import of a reading history (ADR 0039, slice 6; who sees what: ADR 0014, "Imported books").
//!
//! [`preview`] and [`run`] share one plan, so that what is shown is what happens. A line of the
//! file is matched by ISBN, then by title and author (`domain::link`), **only among the works the
//! user may see**; two candidates are none. A book found nowhere becomes a gone work of that user
//! alone (`works.imported_by`), and [`join_arrived`] moves what is on it to the library's book once
//! one arrives that they may see. Nothing that is there is overwritten.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use domain::import::{Book, Date, ImportRead, MAX_READS, ReadState, Source};
use domain::link::{BookKey, isbn13, lookup_keys};
use sqlx::{FromRow, QueryBuilder, Sqlite, SqliteConnection};

use crate::access::{self, Access};
use crate::collections::{MAX_PER_USER, MAX_WORKS_PER_FOLDER};
use crate::{Db, Result, users};

/// How long an import can be taken back.
pub const UNDO_SECS: i64 = 30 * 24 * 60 * 60;
/// A title that more books than this have is not looked through for its author: a file of 20,000
/// lines with one title would be compared line by line with itself.
const MAX_SAME_TITLE: usize = 200;

/// What of the file to take over, besides dates and status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    /// Stars and review texts.
    pub reviews: bool,
    /// Shelves or tags, as folders of the books that are in the library.
    pub shelves: bool,
    /// The want-to-read list.
    pub to_read: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            reviews: true,
            shelves: true,
            to_read: true,
        }
    }
}

/// How a line of the file was matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    /// A book of the library, and something is added to it.
    Library,
    /// A book that is not in the library, and something is added for it.
    New,
    /// Everything it says is there already.
    AlreadyThere,
    /// Not in the library and nothing of it is kept: no status, date or rating (or not asked for).
    Nothing,
    /// Not in the library, and the user's age limit hides books of unknown age.
    AgeLimit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub line: u64,
    pub title: String,
    pub author: Option<String>,
    pub state: State,
    /// The book of the library, if it is one.
    pub work: Option<(i64, String)>,
}

/// What [`preview`] found, and what [`run`] added.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plan {
    pub lines: Vec<Line>,
    /// Books that would get (or got) something.
    pub books: i64,
    pub reads: i64,
    pub reviews: i64,
    /// Books put on shelves (counted once per shelf).
    pub shelved: i64,
    /// The folders that would be (or were) used.
    pub shelves: Vec<String>,
    /// Books with shelves that are not in the library, so are on none.
    pub shelves_left_out: i64,
}

/// A read the user has, or is about to have.
#[derive(Debug, Clone)]
struct Held {
    open: bool,
    status: ReadState,
    ended: Date,
}

/// Whether `new` is a read that is there: "a read with the same finish date is the same read".
fn there(held: &[Held], new: &ImportRead) -> bool {
    let ended = |h: &&Held| matches!(h.status, ReadState::Finished | ReadState::Abandoned);
    match new.state {
        ReadState::Want => !held.is_empty(),
        ReadState::Reading => held.iter().any(|h| h.open),
        ReadState::Finished | ReadState::Abandoned => match &new.ended {
            // With no date it cannot be told from one of the same kind.
            Date::Unknown => held.iter().any(|h| h.status == new.state),
            date => held.iter().filter(ended).any(|h| same_day(&h.ended, date)),
        },
    }
}

/// The same day; or the same month, when one of the two knows no more than that.
fn same_day(a: &Date, b: &Date) -> bool {
    match (a, b) {
        (Date::Day(a), Date::Day(b)) => a == b,
        (Date::Unknown, _) | (_, Date::Unknown) => false,
        (a, b) => a.day().and_then(|d| d.get(..7)) == b.day().and_then(|d| d.get(..7)),
    }
}

fn held(read: &ImportRead) -> Held {
    Held {
        open: matches!(read.state, ReadState::Want | ReadState::Reading),
        status: read.state,
        ended: read.ended.clone(),
    }
}

fn status_name(state: ReadState) -> &'static str {
    match state {
        ReadState::Want => "want",
        ReadState::Reading => "reading",
        ReadState::Finished => "finished",
        ReadState::Abandoned => "abandoned",
    }
}

/// The user's live reads of these works.
async fn reads_of(
    conn: &mut SqliteConnection,
    user_id: i64,
    ids: &str,
) -> Result<HashMap<i64, Vec<Held>>> {
    let rows: Vec<(i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT work_id, status, finished_on, date_precision FROM reads
         WHERE user_id = ? AND deleted_at IS NULL
           AND work_id IN (SELECT value FROM json_each(?))",
    )
    .bind(user_id)
    .bind(ids)
    .fetch_all(conn)
    .await?;
    let mut map: HashMap<i64, Vec<Held>> = HashMap::new();
    for (work, status, finished_on, precision) in rows {
        let status = match status.as_str() {
            "want" => ReadState::Want,
            "reading" => ReadState::Reading,
            "abandoned" => ReadState::Abandoned,
            _ => ReadState::Finished,
        };
        let ended = match (finished_on, precision.as_str()) {
            (Some(day), "month") => Date::Month(day),
            (Some(day), _) => Date::Day(day),
            (None, _) => Date::Unknown,
        };
        map.entry(work).or_default().push(Held {
            open: matches!(status, ReadState::Want | ReadState::Reading),
            status,
            ended,
        });
    }
    Ok(map)
}

/// A work a line may be.
struct Candidate {
    key: BookKey,
    title: String,
    comic: bool,
    imported: bool,
}

/// Works to look lines up in.
#[derive(Default)]
struct Index {
    by_isbn: HashMap<String, Vec<i64>>,
    by_title: HashMap<String, Vec<i64>>,
    books: HashMap<i64, Candidate>,
}

enum Found {
    One(i64),
    Several(Vec<i64>),
    None,
}

#[derive(FromRow)]
struct CandidateRow {
    id: i64,
    title: String,
    subtitle: Option<String>,
    series_index: Option<f64>,
    volume_number: Option<f64>,
    chapter_number: Option<f64>,
    isbn: Option<String>,
    imported: bool,
}

/// What is looked up of one book of the file.
struct Wanted {
    isbns: Vec<String>,
    keys: Vec<String>,
    key: BookKey,
}

impl Wanted {
    fn new(title: &str, authors: &[String], isbns: &[String], series_index: Option<f64>) -> Self {
        Self {
            isbns: isbns.to_vec(),
            keys: lookup_keys(title, None),
            key: BookKey::new(title, None, authors.iter().map(String::as_str)).numbered(
                series_index,
                None,
                None,
            ),
        }
    }

    fn of(book: &Book) -> Self {
        let index = book.series_index.as_deref().and_then(|i| i.parse().ok());
        Self::new(&book.title, &book.authors, &book.isbns, index)
    }
}

impl Index {
    /// The works among `cond` (over `works w`) that may be one of `wanted`.
    async fn load(
        conn: &mut SqliteConnection,
        access: &Access,
        cond: &str,
        wanted: &[&Wanted],
    ) -> Result<Self> {
        let keys: BTreeSet<&str> = wanted
            .iter()
            .flat_map(|w| w.keys.iter().map(String::as_str))
            .collect();
        let rows: Vec<CandidateRow> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "SELECT w.id, w.title, w.subtitle, w.series_index, w.volume_number, w.chapter_number,
                    w.isbn, w.imported_by IS NOT NULL AS imported
             FROM works w
             WHERE (w.isbn IS NOT NULL OR w.title_key IN (SELECT value FROM json_each(?)))
               AND {cond}
             ORDER BY w.id"
        )))
        .bind(json(&keys.into_iter().collect::<Vec<_>>()))
        .fetch_all(&mut *conn)
        .await?;
        let ids = json(&rows.iter().map(|r| r.id).collect::<Vec<_>>());
        let authors: Vec<(i64, String)> = sqlx::query_as(
            "SELECT wa.work_id, a.name FROM work_authors wa JOIN authors a ON a.id = wa.author_id
             WHERE wa.role = 'author' AND wa.work_id IN (SELECT value FROM json_each(?))
             ORDER BY wa.work_id, wa.position",
        )
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
        let mut authors_of: HashMap<i64, Vec<String>> = HashMap::new();
        for (work, name) in authors {
            authors_of.entry(work).or_default().push(name);
        }
        // Comics are matched by ISBN only, as linking leaves them alone.
        let comics: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT i.work_id FROM items i WHERE i.kind = 'comic'
               AND i.work_id IN (SELECT value FROM json_each(?1)) AND {}
             UNION SELECT work_id FROM gone_work_kinds
                   WHERE kind = 'comic' AND work_id IN (SELECT value FROM json_each(?1))",
            access.item_cond("i")
        )))
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await?;
        let comics: HashSet<i64> = comics.into_iter().collect();
        let mut index = Self::default();
        for row in rows {
            let authors = authors_of.get(&row.id).map_or(&[][..], Vec::as_slice);
            let key = BookKey::new(
                &row.title,
                row.subtitle.as_deref(),
                authors.iter().map(String::as_str),
            )
            .numbered(row.series_index, row.volume_number, row.chapter_number);
            let isbn = row.isbn.as_deref().map(isbn13).filter(|i| !i.is_empty());
            let keys = lookup_keys(&row.title, row.subtitle.as_deref());
            let candidate = Candidate {
                key,
                comic: comics.contains(&row.id),
                imported: row.imported,
                title: row.title,
            };
            index.add(row.id, isbn.as_slice(), &keys, candidate);
        }
        Ok(index)
    }

    fn add(&mut self, id: i64, isbns: &[String], keys: &[String], candidate: Candidate) {
        for isbn in isbns {
            self.by_isbn.entry(isbn.clone()).or_default().push(id);
        }
        for key in keys {
            self.by_title.entry(key.clone()).or_default().push(id);
        }
        self.books.insert(id, candidate);
    }

    /// By ISBN, and only if no work has it by title and author.
    fn find(&self, wanted: &Wanted) -> Found {
        let mut ids: BTreeSet<i64> = wanted
            .isbns
            .iter()
            .filter_map(|i| self.by_isbn.get(i))
            .flatten()
            .copied()
            .collect();
        if ids.is_empty() {
            ids = wanted
                .keys
                .iter()
                .filter_map(|k| self.by_title.get(k))
                .filter(|books| books.len() <= MAX_SAME_TITLE)
                .flatten()
                .copied()
                .filter(|id| {
                    let found = &self.books[id];
                    !found.comic && wanted.key.same_book(&found.key)
                })
                .collect();
        }
        match ids.len() {
            0 => Found::None,
            1 => Found::One(ids.into_iter().next().unwrap_or_default()),
            _ => Found::Several(ids.into_iter().collect()),
        }
    }
}

fn json<T: Into<serde_json::Value> + Clone>(items: &[T]) -> String {
    serde_json::Value::Array(items.iter().cloned().map(Into::into).collect()).to_string()
}

/// The works the user sees in the catalogue.
fn catalogue(access: &Access) -> String {
    access.work_cond("w")
}

/// The gone books of the user: the ones they keep something on, and those an import of theirs
/// made (also once it was taken back, so that the next import uses them again).
fn own_gone(access: &Access) -> String {
    let age = access
        .age_cond("w.age_rating")
        .unwrap_or_else(|| "1".to_owned());
    format!(
        "((w.imported_by = {user} AND {age}) OR ({gone} AND {own}))",
        user = access.user_id,
        gone = access::gone_sql("w"),
        own = access.own_work_cond("w"),
    )
}

#[derive(Clone, Copy)]
enum Target {
    Library(i64),
    /// A gone work of the user.
    Own(i64),
    /// The n-th book this import makes.
    New(usize),
}

struct Change<'a> {
    book: &'a Book,
    target: Target,
    reads: Vec<&'a ImportRead>,
    review: bool,
    shelves: &'a [String],
}

struct Planned<'a> {
    plan: Plan,
    changes: Vec<Change<'a>>,
}

async fn plan<'a>(
    conn: &mut SqliteConnection,
    access: &Access,
    books: &'a [Book],
    options: Options,
) -> Result<Planned<'a>> {
    let user = access.user_id;
    let wanted: Vec<Wanted> = books.iter().map(Wanted::of).collect();
    let all: Vec<&Wanted> = wanted.iter().collect();
    let library = Index::load(conn, access, &catalogue(access), &all).await?;
    let mut own = Index::load(conn, access, &own_gone(access), &all).await?;

    let known: Vec<i64> = library
        .books
        .keys()
        .chain(own.books.keys())
        .copied()
        .collect();
    let known = json(&known);
    let mut reads = reads_of(conn, user, &known).await?;
    let reviewed: Vec<i64> = sqlx::query_scalar(
        "SELECT work_id FROM reviews WHERE user_id = ? AND deleted_at IS NULL
           AND work_id IN (SELECT value FROM json_each(?))",
    )
    .bind(user)
    .bind(&known)
    .fetch_all(&mut *conn)
    .await?;
    let mut reviewed: HashSet<i64> = reviewed.into_iter().collect();
    // What is on the user's folders, by folder name in lower case. Only their private ones: an
    // import shows nothing to others.
    let folders: Vec<(String, i64)> = sqlx::query_as(
        "SELECT c.name, cw.work_id FROM collections c
         JOIN collection_works cw ON cw.collection_id = c.id AND cw.deleted_at IS NULL
         WHERE c.user_id = ? AND c.parent_id IS NULL AND c.kind = 'folder'
           AND c.visibility = 'private' AND c.deleted_at IS NULL",
    )
    .bind(user)
    .fetch_all(&mut *conn)
    .await?;
    let mut shelved: HashSet<(String, i64)> = folders
        .into_iter()
        .map(|(name, work)| (name.to_lowercase(), work))
        .collect();

    // A user who may not see books of unknown age cannot see an imported one.
    let may_see_new = access.admin || !access.has_age_limit() || access.allow_unrated;
    let mut new_works = 0_usize;
    let mut out = Plan::default();
    let mut changes = Vec::new();
    let mut touched: HashSet<i64> = HashSet::new();
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for (book, wanted) in books.iter().zip(&wanted) {
        let mut wanted_reads: Vec<&ImportRead> = book
            .reads
            .iter()
            .filter(|r| options.to_read || r.state != ReadState::Want)
            .collect();
        let has_review = options.reviews && (book.half_stars.is_some() || !book.review.is_empty());
        let shelves: &[String] = if options.shelves { &book.shelves } else { &[] };
        let found = match library.find(wanted) {
            Found::One(id) => Some(Target::Library(id)),
            // Two books of the library: neither, and no guess.
            _ => match own.find(wanted) {
                Found::One(id) => Some(Target::Own(id)),
                Found::Several(ids) => ids
                    .into_iter()
                    .find(|id| own.books[id].imported)
                    .map(Target::Own),
                Found::None => None,
            },
        };
        let work = match found {
            Some(Target::Library(id)) => Some((id, library.books[&id].title.clone())),
            _ => None,
        };
        let mut line = Line {
            line: book.line,
            title: book.title.clone(),
            author: book.authors.first().cloned(),
            state: State::AlreadyThere,
            work,
        };
        if line.work.is_none() && !shelves.is_empty() {
            out.shelves_left_out += 1;
        }
        // A book of the file that an earlier line makes has a negative id.
        let (id, target) = match found {
            Some(Target::Library(id)) => (id, Target::Library(id)),
            Some(Target::Own(id)) if id < 0 => {
                (id, Target::New(usize::try_from(-id - 1).unwrap_or(0)))
            }
            Some(target @ Target::Own(id)) => (id, target),
            _ => {
                if !may_see_new {
                    line.state = State::AgeLimit;
                    out.lines.push(line);
                    continue;
                }
                if wanted_reads.is_empty() && !has_review {
                    line.state = State::Nothing;
                    out.lines.push(line);
                    continue;
                }
                let n = new_works;
                new_works += 1;
                let id = -i64::try_from(n).unwrap_or(0) - 1;
                let candidate = Candidate {
                    key: wanted.key.clone(),
                    title: book.title.clone(),
                    comic: false,
                    imported: true,
                };
                own.add(id, &wanted.isbns, &wanted.keys, candidate);
                (id, Target::New(n))
            }
        };

        let held_now = reads.entry(id).or_default();
        // A read in progress or wanted comes after the finished ones, which it must not hide.
        wanted_reads.sort_by_key(|r| matches!(r.state, ReadState::Want | ReadState::Reading));
        wanted_reads.retain(|read| {
            let add = held_now.len() < MAX_READS && !there(held_now, read);
            if add {
                held_now.push(held(read));
            }
            add
        });
        let review = has_review && reviewed.insert(id);
        let shelf_names: Vec<&String> = match target {
            Target::Library(_) => shelves
                .iter()
                .filter(|name| shelved.insert((name.to_lowercase(), id)))
                .collect(),
            _ => Vec::new(),
        };
        let adds = !wanted_reads.is_empty() || review || !shelf_names.is_empty();
        if adds {
            line.state = match target {
                Target::Library(_) => State::Library,
                _ => State::New,
            };
            touched.insert(id);
            out.reads += count(wanted_reads.len());
            out.reviews += i64::from(review);
            out.shelved += count(shelf_names.len());
            for name in &shelf_names {
                names
                    .entry(name.to_lowercase())
                    .or_insert_with(|| (*name).clone());
            }
            let all_shelves = matches!(target, Target::Library(_));
            changes.push(Change {
                book,
                target,
                reads: wanted_reads,
                review,
                shelves: if all_shelves && !shelf_names.is_empty() {
                    shelves
                } else {
                    &[]
                },
            });
        }
        out.lines.push(line);
    }
    out.books = count(touched.len());
    out.shelves = names.into_values().collect();
    Ok(Planned { plan: out, changes })
}

fn count(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// What [`run`] would do. Nothing is written.
pub async fn preview(db: &Db, access: &Access, books: &[Book], options: Options) -> Result<Plan> {
    let mut tx = db.pool().begin().await?;
    let planned = plan(&mut tx, access, books, options).await?;
    tx.commit().await?;
    Ok(planned.plan)
}

/// Import the books in one transaction. The id is `None` when there was nothing to add.
pub async fn run(
    db: &Db,
    access: &Access,
    source: Source,
    books: &[Book],
    options: Options,
    now: i64,
) -> Result<(Option<i64>, Plan)> {
    let user = access.user_id;
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let Planned { plan, changes } = plan(&mut tx, access, books, options).await?;
    if changes.is_empty() {
        return Ok((None, plan));
    }
    let import: i64 = sqlx::query_scalar(
        "INSERT INTO imports (user_id, source, created_at, books, reads, reviews, shelved)
         VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(user)
    .bind(source.as_str())
    .bind(now)
    .bind(plan.books)
    .bind(plan.reads)
    .bind(plan.reviews)
    .bind(plan.shelved)
    .fetch_one(&mut *tx)
    .await?;

    // New books take the next ids: nobody else makes any while this holds the lock.
    let mut next: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(id), 0) + 1 FROM works")
        .fetch_one(&mut *tx)
        .await?;
    let mut made: HashMap<usize, i64> = HashMap::new();
    let mut authors = Authors::default();
    let mut rows = Rows::default();
    let mut works = Vec::with_capacity(changes.len());
    for change in &changes {
        let work = match change.target {
            Target::Library(id) | Target::Own(id) => id,
            Target::New(n) => match made.get(&n) {
                Some(&id) => id,
                None => {
                    let id = next;
                    next += 1;
                    made.insert(n, id);
                    rows.works.push((id, change.book));
                    for (position, name) in (0_i64..).zip(&change.book.authors) {
                        let author = authors.id(&mut tx, access, name).await?;
                        rows.credits.push((id, author, position));
                    }
                    id
                }
            },
        };
        works.push(work);
        let added = change
            .book
            .added
            .as_deref()
            .map_or(now, crate::stats::unix_of_date);
        for read in &change.reads {
            rows.reads.push((work, read, change.book, added));
        }
        if change.review {
            rows.reviews.push((work, change.book, added));
        }
    }
    rows.write(&mut tx, user, import, now).await?;
    let mut folders = Folders::load(&mut tx, user).await?;
    for (change, work) in changes.iter().zip(works) {
        for name in change.shelves {
            folders.put(&mut tx, user, import, name, work, now).await?;
        }
    }
    tx.commit().await?;
    Ok((Some(import), plan))
}

/// The authors of imported books, each looked up once.
#[derive(Default)]
struct Authors(HashMap<String, i64>);

impl Authors {
    /// An author the user can see already, else one of their own: never a row that a scan would
    /// take over, nor one that only others can see.
    async fn id(
        &mut self,
        conn: &mut SqliteConnection,
        access: &Access,
        name: &str,
    ) -> Result<i64> {
        let key = domain::normalize_name(name);
        if let Some(&id) = self.0.get(&key) {
            return Ok(id);
        }
        let seen: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT a.id FROM authors a WHERE a.name_key = ? AND EXISTS
                 (SELECT 1 FROM work_authors wa JOIN works w ON w.id = wa.work_id
                  WHERE wa.author_id = a.id AND {}) LIMIT 2",
            access.work_cond("w")
        )))
        .bind(&key)
        .fetch_all(&mut *conn)
        .await?;
        let id = if let [id] = seen.as_slice() {
            *id
        } else {
            let private = format!("\u{1}{}:{key}", access.user_id);
            let mine: Option<i64> =
                sqlx::query_scalar("SELECT id FROM authors WHERE name_key = ? LIMIT 1")
                    .bind(&private)
                    .fetch_optional(&mut *conn)
                    .await?;
            match mine {
                Some(id) => id,
                None => crate::authors::insert(conn, name, &private, None).await?,
            }
        };
        self.0.insert(key, id);
        Ok(id)
    }
}

/// How many rows one statement writes. Everybody who writes waits for the import, at most 5 s (the
/// busy timeout): 19,000 books took 18 s with a statement for each row.
const ROWS: usize = 200;

/// What an import adds, gathered to be written many rows at a time.
#[derive(Default)]
struct Rows<'a> {
    /// Gone works of the user, for books that are not in the library.
    works: Vec<(i64, &'a Book)>,
    /// Work, author, position.
    credits: Vec<(i64, i64, i64)>,
    /// Work, read, book, and when the book was added to the site.
    reads: Vec<(i64, &'a ImportRead, &'a Book, i64)>,
    reviews: Vec<(i64, &'a Book, i64)>,
}

impl Rows<'_> {
    async fn write(
        &self,
        conn: &mut SqliteConnection,
        user: i64,
        import: i64,
        now: i64,
    ) -> Result<()> {
        for some in self.works.chunks(ROWS) {
            let mut sql = QueryBuilder::new(
                "INSERT INTO works (id, title, series_index, isbn, genres, tags, title_key,
                                    sort_title, gone_at, imported_by) ",
            );
            sql.push_values(some, |mut row, (id, book)| {
                let index = book.series_index.as_deref();
                row.push_bind(*id)
                    .push_bind(&book.title)
                    .push_bind(index.and_then(|i| i.parse::<f64>().ok()))
                    .push_bind(book.isbns.first())
                    .push("'[]'")
                    .push("'[]'")
                    .push_bind(domain::link::title_key(&book.title))
                    .push_bind(crate::sort_key(&book.title))
                    .push_bind(now)
                    .push_bind(user);
            });
            execute(conn, sql).await?;
        }
        for some in self.credits.chunks(ROWS) {
            let mut sql = QueryBuilder::new(
                "INSERT OR IGNORE INTO work_authors (work_id, author_id, role, position) ",
            );
            sql.push_values(some, |mut row, (work, author, position)| {
                row.push_bind(*work)
                    .push_bind(*author)
                    .push("'author'")
                    .push_bind(*position);
            });
            execute(conn, sql).await?;
        }
        for some in self.reads.chunks(ROWS) {
            let mut sql = QueryBuilder::new(
                "INSERT INTO reads (user_id, work_id, status, started_on, finished_on,
                                    date_precision, format_hint, created_at, updated_at, import_id) ",
            );
            sql.push_values(some, |mut row, (work, read, book, added)| {
                let precision = match (&read.ended, read.state) {
                    (Date::Month(_), _) => "month",
                    (Date::Unknown, ReadState::Finished) => "unknown",
                    _ => "day",
                };
                // A read of unknown date has no start either.
                let started = read.started.as_deref().filter(|_| precision != "unknown");
                let format = book
                    .audio
                    .map(|audio| if audio { "audiobook" } else { "ebook" });
                // A row without a date sorts by the day it was made: the day the book was added to
                // the site.
                row.push_bind(user)
                    .push_bind(*work)
                    .push_bind(status_name(read.state))
                    .push_bind(started)
                    .push_bind(read.ended.day())
                    .push_bind(precision)
                    .push_bind(format)
                    .push_bind(*added)
                    .push_bind(now)
                    .push_bind(import);
            });
            execute(conn, sql).await?;
        }
        for some in self.reviews.chunks(ROWS) {
            let mut sql = QueryBuilder::new(
                "INSERT INTO reviews (user_id, work_id, rating_half_stars, body, private,
                                      created_at, updated_at, import_id) ",
            );
            sql.push_values(some, |mut row, (work, book, added)| {
                row.push_bind(user)
                    .push_bind(*work)
                    .push_bind(book.half_stars.map(i64::from))
                    .push_bind(&book.review)
                    .push("1")
                    .push_bind(*added)
                    .push_bind(now)
                    .push_bind(import);
            });
            // A deleted review is not there: writing over it starts a new one.
            sql.push(
                " ON CONFLICT (user_id, work_id) DO UPDATE SET
                      rating_half_stars = excluded.rating_half_stars, body = excluded.body,
                      private = 1, created_at = excluded.created_at,
                      updated_at = excluded.updated_at, deleted_at = NULL,
                      import_id = excluded.import_id
                  WHERE reviews.deleted_at IS NOT NULL",
            );
            execute(conn, sql).await?;
        }
        Ok(())
    }
}

/// Runs a statement made for so many rows. It is not kept prepared: its text is long.
async fn execute(conn: &mut SqliteConnection, mut sql: QueryBuilder<Sqlite>) -> Result<()> {
    sql.build().persistent(false).execute(conn).await?;
    Ok(())
}

/// The user's private folders at the top level, by name in lower case.
struct Folders {
    ids: HashMap<String, Folder>,
    live: i64,
}

struct Folder {
    id: i64,
    /// The position after its last book, and how many it has: asked once, not for every book.
    end: Option<(i64, i64)>,
}

impl Folders {
    async fn load(conn: &mut SqliteConnection, user: i64) -> Result<Self> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT id, name FROM collections
             WHERE user_id = ? AND parent_id IS NULL AND kind = 'folder'
               AND visibility = 'private' AND deleted_at IS NULL ORDER BY id DESC",
        )
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
        let live = sqlx::query_scalar(
            "SELECT COUNT(*) FROM collections WHERE user_id = ? AND deleted_at IS NULL",
        )
        .bind(user)
        .fetch_one(conn)
        .await?;
        Ok(Self {
            ids: rows
                .into_iter()
                .map(|(id, name)| (name.to_lowercase(), Folder { id, end: None }))
                .collect(),
            live,
        })
    }

    async fn put(
        &mut self,
        conn: &mut SqliteConnection,
        user: i64,
        import: i64,
        name: &str,
        work: i64,
        now: i64,
    ) -> Result<()> {
        let key = name.to_lowercase();
        if !self.ids.contains_key(&key) {
            if self.live >= MAX_PER_USER {
                return Ok(());
            }
            let id: i64 = sqlx::query_scalar(
                "INSERT INTO collections (user_id, depth, name, kind, ordered, visibility,
                                          position, created_at, updated_at)
                 SELECT ?1, 1, ?2, 'folder', 0, 'private', COALESCE(MAX(position) + 1, 0), ?3, ?3
                 FROM collections WHERE user_id = ?1 AND parent_id IS NULL AND deleted_at IS NULL
                 RETURNING id",
            )
            .bind(user)
            .bind(name)
            .bind(now)
            .fetch_all(&mut *conn)
            .await?
            .pop()
            .ok_or(sqlx::Error::RowNotFound)?;
            sqlx::query("INSERT INTO import_folders VALUES (?, ?, ?)")
                .bind(import)
                .bind(id)
                .bind(now)
                .execute(&mut *conn)
                .await?;
            self.ids.insert(key.clone(), Folder { id, end: None });
            self.live += 1;
        }
        let Some(Folder { id: folder, end }) = self.ids.get_mut(&key) else {
            return Ok(());
        };
        let folder = *folder;
        let (position, books) = match *end {
            Some(end) => end,
            None => {
                sqlx::query_as(
                    "SELECT COALESCE(MAX(position) + 1, 0),
                            COUNT(*) FILTER (WHERE deleted_at IS NULL)
                     FROM collection_works WHERE collection_id = ?",
                )
                .bind(folder)
                .fetch_one(&mut *conn)
                .await?
            }
        };
        *end = Some((position, books));
        // A full folder takes no more; a work already in it stays as it is.
        if books >= MAX_WORKS_PER_FOLDER {
            return Ok(());
        }
        let added = sqlx::query(
            "INSERT INTO collection_works (collection_id, work_id, position, added_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?4)
             ON CONFLICT (collection_id, work_id)
             DO UPDATE SET deleted_at = NULL, position = excluded.position,
                           added_at = excluded.added_at, updated_at = excluded.updated_at
                WHERE collection_works.deleted_at IS NOT NULL",
        )
        .bind(folder)
        .bind(work)
        .bind(position)
        .bind(now)
        .execute(&mut *conn)
        .await?;
        if added.rows_affected() > 0 {
            *end = Some((position + 1, books + 1));
            sqlx::query("INSERT OR IGNORE INTO import_shelved VALUES (?, ?, ?, ?)")
                .bind(import)
                .bind(folder)
                .bind(work)
                .bind(now)
                .execute(&mut *conn)
                .await?;
            // A folder the import made keeps its time, which says that nobody else changed it.
            sqlx::query("UPDATE collections SET updated_at = ? WHERE id = ?")
                .bind(now)
                .bind(folder)
                .execute(&mut *conn)
                .await?;
        }
        Ok(())
    }
}

/// An import as listed.
#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
pub struct Import {
    pub id: i64,
    pub source: String,
    pub created_at: i64,
    pub undone_at: Option<i64>,
    pub books: i64,
    pub reads: i64,
    pub reviews: i64,
    pub shelved: i64,
}

/// The user's imports, newest first.
pub async fn list(db: &Db, user_id: i64) -> Result<Vec<Import>> {
    let rows = sqlx::query_as(
        "SELECT id, source, created_at, undone_at, books, reads, reviews, shelved FROM imports
         WHERE user_id = ? ORDER BY id DESC LIMIT 100",
    )
    .bind(user_id)
    .fetch_all(db.pool())
    .await?;
    Ok(rows)
}

/// What [`undo`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Undone {
    /// Taken back; so many reads, reviews and shelf entries went.
    Done {
        reads: i64,
        reviews: i64,
        shelved: i64,
    },
    NotFound,
    /// Older than [`UNDO_SECS`].
    TooLate,
}

/// Take an import back: what it added goes, except rows changed since. Rows are deleted the way a
/// person deletes them, so that phones hear of it.
pub async fn undo(db: &Db, user_id: i64, id: i64, now: i64) -> Result<Undone> {
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let created: Option<i64> = sqlx::query_scalar(
        "SELECT created_at FROM imports WHERE id = ? AND user_id = ? AND undone_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(created) = created else {
        return Ok(Undone::NotFound);
    };
    if now - created > UNDO_SECS {
        return Ok(Undone::TooLate);
    }
    let reads = sqlx::query(
        "UPDATE reads SET deleted_at = ?1, updated_at = ?1
         WHERE import_id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    let reviews = sqlx::query(
        "UPDATE reviews SET deleted_at = ?1, updated_at = ?1, rating_half_stars = NULL, body = ''
         WHERE import_id = ?2 AND user_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(id)
    .bind(user_id)
    .execute(&mut *tx)
    .await?
    .rows_affected();

    // The folders it made that nobody has touched, noted before their entries go.
    let folders: Vec<i64> = sqlx::query_scalar(
        "SELECT c.id FROM import_folders f JOIN collections c ON c.id = f.collection_id
         WHERE f.import_id = ? AND c.user_id = ? AND c.updated_at = f.updated_at
           AND c.deleted_at IS NULL",
    )
    .bind(id)
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;
    const ENTRIES: &str = "deleted_at IS NULL AND EXISTS
        (SELECT 1 FROM import_shelved s WHERE s.import_id = ?2
         AND s.collection_id = collection_works.collection_id
         AND s.work_id = collection_works.work_id
         AND s.updated_at = collection_works.updated_at)";
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE collections SET updated_at = ?1 WHERE id IN
             (SELECT collection_id FROM collection_works WHERE {ENTRIES})"
    )))
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    let shelved = sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE collection_works SET deleted_at = ?1, updated_at = ?1 WHERE {ENTRIES}"
    )))
    .bind(now)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    for folder in folders {
        sqlx::query(
            "UPDATE collections SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2
             AND NOT EXISTS (SELECT 1 FROM collection_works
                             WHERE collection_id = ?2 AND deleted_at IS NULL)
             AND NOT EXISTS (SELECT 1 FROM collections k
                             WHERE k.parent_id = ?2 AND k.deleted_at IS NULL)",
        )
        .bind(now)
        .bind(folder)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("UPDATE imports SET undone_at = ? WHERE id = ?")
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Undone::Done {
        reads: i64::try_from(reads).unwrap_or(i64::MAX),
        reviews: i64::try_from(reviews).unwrap_or(i64::MAX),
        shelved: i64::try_from(shelved).unwrap_or(i64::MAX),
    })
}

#[derive(FromRow)]
struct Waiting {
    id: i64,
    title: String,
    series_index: Option<f64>,
    isbn: Option<String>,
}

/// SQL: the importer of the book `w` still keeps something on it.
const LIVE: &str = "(EXISTS (SELECT 1 FROM reads r WHERE r.work_id = w.id
                             AND r.user_id = w.imported_by AND r.deleted_at IS NULL)
    OR EXISTS (SELECT 1 FROM reviews v WHERE v.work_id = w.id
               AND v.user_id = w.imported_by AND v.deleted_at IS NULL))";

/// The imported books of a user that are in the library now, and which book each is there.
async fn arrived(conn: &mut SqliteConnection, access: &Access) -> Result<Vec<(i64, i64)>> {
    let waiting: Vec<Waiting> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT w.id, w.title, w.series_index, w.isbn FROM works w
         WHERE w.imported_by = ? AND {LIVE}"
    )))
    .bind(access.user_id)
    .fetch_all(&mut *conn)
    .await?;
    let credits: Vec<(i64, String)> = sqlx::query_as(
        "SELECT wa.work_id, a.name FROM works w JOIN work_authors wa ON wa.work_id = w.id
         JOIN authors a ON a.id = wa.author_id
         WHERE w.imported_by = ? ORDER BY wa.work_id, wa.position",
    )
    .bind(access.user_id)
    .fetch_all(&mut *conn)
    .await?;
    let mut authors: HashMap<i64, Vec<String>> = HashMap::new();
    for (work, name) in credits {
        authors.entry(work).or_default().push(name);
    }
    let wanted: Vec<Wanted> = waiting
        .iter()
        .map(|work| {
            let authors = authors.get(&work.id).map_or(&[][..], Vec::as_slice);
            Wanted::new(
                &work.title,
                authors,
                work.isbn.as_slice(),
                work.series_index,
            )
        })
        .collect();
    let all: Vec<&Wanted> = wanted.iter().collect();
    let library = Index::load(conn, access, &catalogue(access), &all).await?;
    Ok(waiting
        .iter()
        .zip(&wanted)
        .filter_map(|(work, wanted)| match library.find(wanted) {
            Found::One(into) => Some((work.id, into)),
            _ => None,
        })
        .collect())
}

/// Move what users keep on imported books to the books of the library that are them, where exactly
/// one that the user may see is. Run after a scan. Returns how many books were joined.
pub async fn join_arrived(db: &Db, now: i64) -> Result<u64> {
    let waiting_users: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT w.imported_by FROM works w WHERE w.imported_by IS NOT NULL AND {LIVE}"
    )))
    .fetch_all(db.pool())
    .await?;
    let mut joined = 0;
    for user_id in waiting_users {
        let Some(user) = users::find_by_id(db, user_id).await? else {
            continue;
        };
        let access = access::for_user(db, &user).await?;
        // Most scans bring none of these books: that is found out without the write lock, which
        // would hold up everybody's places for as long as the library is compared.
        let mut tx = db.pool().begin().await?;
        let none = arrived(&mut tx, &access).await?.is_empty();
        tx.commit().await?;
        if none {
            continue;
        }
        let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
        for (from, into) in arrived(&mut tx, &access).await? {
            move_rows(&mut tx, user_id, from, into, now).await?;
            joined += 1;
        }
        tx.commit().await?;
    }
    Ok(joined)
}

/// The user's reads and review of `from`, an imported work, go to `into`. What is on `into` wins.
/// `from` stays, with nothing live on it: its id is not given out again while a phone knows it.
async fn move_rows(
    conn: &mut SqliteConnection,
    user: i64,
    from: i64,
    into: i64,
    now: i64,
) -> Result<()> {
    let mut held_there = reads_of(conn, user, &json(&[into]))
        .await?
        .remove(&into)
        .unwrap_or_default();
    let rows: Vec<(i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT id, status, finished_on, date_precision FROM reads
         WHERE user_id = ? AND work_id = ? AND deleted_at IS NULL
         ORDER BY status IN ('want', 'reading'), id",
    )
    .bind(user)
    .bind(from)
    .fetch_all(&mut *conn)
    .await?;
    for (id, status, finished_on, precision) in rows {
        let state = match status.as_str() {
            "want" => ReadState::Want,
            "reading" => ReadState::Reading,
            "abandoned" => ReadState::Abandoned,
            _ => ReadState::Finished,
        };
        let ended = match (finished_on, precision.as_str()) {
            (Some(day), "month") => Date::Month(day),
            (Some(day), _) => Date::Day(day),
            (None, _) => Date::Unknown,
        };
        let read = ImportRead {
            state,
            started: None,
            ended,
        };
        if there(&held_there, &read) {
            sqlx::query("UPDATE reads SET deleted_at = ?1, updated_at = ?1 WHERE id = ?2")
                .bind(now)
                .bind(id)
                .execute(&mut *conn)
                .await?;
        } else {
            held_there.push(held(&read));
        }
    }
    sqlx::query("UPDATE reads SET work_id = ?, updated_at = ? WHERE user_id = ? AND work_id = ?")
        .bind(into)
        .bind(now)
        .bind(user)
        .bind(from)
        .execute(&mut *conn)
        .await?;
    // A review is found by its work, so it is written there and deleted here, which phones hear.
    sqlx::query(
        "INSERT INTO reviews (user_id, work_id, rating_half_stars, body, private, created_at,
                              updated_at, import_id)
         SELECT user_id, ?3, rating_half_stars, body, 1, created_at, ?4, import_id FROM reviews
         WHERE user_id = ?1 AND work_id = ?2 AND deleted_at IS NULL
         ON CONFLICT (user_id, work_id) DO UPDATE SET
             rating_half_stars = excluded.rating_half_stars, body = excluded.body,
             created_at = excluded.created_at, updated_at = excluded.updated_at,
             deleted_at = NULL, import_id = excluded.import_id
         WHERE reviews.deleted_at IS NOT NULL",
    )
    .bind(user)
    .bind(from)
    .bind(into)
    .bind(now)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "UPDATE reviews SET deleted_at = ?1, updated_at = ?1, rating_half_stars = NULL, body = ''
         WHERE user_id = ?2 AND work_id = ?3 AND deleted_at IS NULL",
    )
    .bind(now)
    .bind(user)
    .bind(from)
    .execute(conn)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shelf keeps the order of the file, behind what is on it already, and takes no book twice.
    #[tokio::test]
    async fn a_shelf_is_filled_in_order() {
        let db = Db::open_in_memory().await.unwrap();
        for sql in [
            "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'x', 'user')",
            "INSERT INTO works (id, title) VALUES (1, 'a'), (2, 'b'), (3, 'c'), (4, 'd')",
            "INSERT INTO collections (id, user_id, name) VALUES (5, 1, 'Sea')",
            "INSERT INTO collection_works (collection_id, work_id, position, deleted_at)
             VALUES (5, 1, 7, NULL), (5, 2, 9, 1)",
            "INSERT INTO imports (id, user_id, source, created_at) VALUES (1, 1, 'goodreads', 1)",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        let mut tx = db.pool().begin().await.unwrap();
        let mut folders = Folders::load(&mut tx, 1).await.unwrap();
        for (shelf, work) in [("sea", 3), ("sea", 1), ("SEA", 2), ("sea", 3), ("new", 4)] {
            folders.put(&mut tx, 1, 1, shelf, work, 50).await.unwrap();
        }
        tx.commit().await.unwrap();
        let rows: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT c.name, w.work_id, w.position FROM collection_works w
             JOIN collections c ON c.id = w.collection_id
             WHERE w.deleted_at IS NULL ORDER BY c.name, w.position",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        let on = |shelf: &str, work, position| (shelf.to_owned(), work, position);
        assert_eq!(
            rows,
            [
                on("Sea", 1, 7),
                on("Sea", 3, 10),
                on("Sea", 2, 11),
                on("new", 4, 0)
            ]
        );
        let imported: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM import_shelved")
            .fetch_one(db.pool())
            .await
            .unwrap();
        assert_eq!(imported, 3);
    }

    /// After a scan that brought none of the imported books, which is nearly every scan, nobody had
    /// to wait for the comparison.
    #[tokio::test]
    async fn a_scan_that_brings_no_imported_book_takes_no_write_lock() {
        let dir = tempfile::tempdir().unwrap();
        let db = Db::open(&dir.path().join("moreader.db")).await.unwrap();
        for sql in [
            "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'x', 'user')",
            "INSERT INTO works (id, title, title_key, sort_title, gone_at, imported_by)
             VALUES (7, 'Dune', 'dune', 'dune', 1, 1)",
            "INSERT INTO reads (user_id, work_id, status, finished_on, created_at, updated_at)
             VALUES (1, 7, 'finished', '2024-02-03', 1, 1)",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        // Somebody writes.
        let writing = db.pool().begin_with("BEGIN IMMEDIATE").await.unwrap();
        assert_eq!(join_arrived(&db, 10).await.unwrap(), 0);
        writing.commit().await.unwrap();
    }

    async fn with_user() -> (Db, Access) {
        let db = Db::open_in_memory().await.unwrap();
        sqlx::query(
            "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'a', 'x', 'user')",
        )
        .execute(db.pool())
        .await
        .unwrap();
        (db, Access::unrestricted(1))
    }

    fn books(csv: &str) -> Vec<Book> {
        let (_, rows) = domain::import::parse(csv.as_bytes()).unwrap();
        rows.into_iter()
            .filter_map(|row| match row {
                domain::import::Row::Book(book) => Some(*book),
                domain::import::Row::Unreadable { .. } => None,
            })
            .collect()
    }

    /// The plan is made while nobody else can write: a file in which every line is compared with
    /// every other one stopped the server for minutes.
    #[tokio::test]
    async fn a_file_made_to_be_slow_is_not() {
        let (db, access) = with_user().await;
        let started = std::time::Instant::now();

        let mut one_title = "Title,Author,Exclusive Shelf,Book Id\n".to_owned();
        for i in 0..10_000 {
            one_title.push_str(&format!("Poems,Author Number{i},read,{i}\n"));
        }
        let plan = preview(&db, &access, &books(&one_title), Options::default())
            .await
            .unwrap();
        assert_eq!(plan.books, 10_000);

        let mut one_book = "Title,Authors,Read Status,Dates Read\n".to_owned();
        for year in 1500..1900 {
            let days: Vec<String> = (0..MAX_READS)
                .map(|d| format!("{year}/{:02}/{:02}", d / 28 + 1, d % 28 + 1))
                .collect();
            one_book.push_str(&format!("Dune,Frank Herbert,read,\"{}\"\n", days.join(",")));
        }
        let plan = preview(&db, &access, &books(&one_book), Options::default())
            .await
            .unwrap();
        assert_eq!((plan.books, plan.reads), (1, count(MAX_READS)));

        let taken = started.elapsed();
        assert!(taken < std::time::Duration::from_secs(30), "{taken:?}");
    }

    #[tokio::test]
    async fn shelved_books_come_after_those_in_the_folder() {
        let (db, access) = with_user().await;
        for sql in [
            "INSERT INTO libraries (id, name, root) VALUES (1, 'l', '/l')",
            "INSERT INTO works (id, title, title_key, sort_title)
             VALUES (1, 'One', 'one', 'one'), (2, 'Two', 'two', 'two'),
                    (3, 'Three', 'three', 'three'), (4, 'Four', 'four', 'four')",
            "INSERT INTO authors (id, name, name_key) VALUES (1, 'Ann Author', 'ann author')",
            "INSERT INTO work_authors (work_id, author_id, role, position)
             SELECT id, 1, 'author', 0 FROM works",
            "INSERT INTO collections (id, user_id, depth, name, kind, ordered, visibility, position,
                                      created_at, updated_at)
             VALUES (7, 1, 1, 'Shelf', 'folder', 0, 'private', 0, 1, 1)",
            // The second was taken out.
            "INSERT INTO collection_works (collection_id, work_id, position, deleted_at)
             VALUES (7, 1, 4, NULL), (7, 2, 5, 9)",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        let csv = "Title,Author,Exclusive Shelf,Bookshelves,Book Id\n\
                   One,Ann Author,read,shelf,1\nThree,Ann Author,read,shelf,2\n\
                   Two,Ann Author,read,shelf,3\nFour,Ann Author,read,shelf,4\n";
        let (_, plan) = run(
            &db,
            &access,
            Source::Goodreads,
            &books(csv),
            Options::default(),
            100,
        )
        .await
        .unwrap();
        assert_eq!(plan.shelved, 3);
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT work_id, position FROM collection_works
             WHERE collection_id = 7 AND deleted_at IS NULL ORDER BY position",
        )
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(rows, [(1, 4), (3, 6), (2, 7), (4, 8)]);
    }
}
