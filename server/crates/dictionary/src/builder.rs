//! `moreader dict build`: stream a wiktextract JSON Lines file (kaikki.org, optionally gzipped)
//! into `<dir>/<lang>.sqlite`. The input is never held in memory: one line at a time, and the
//! database does the rest. The new file is written beside the old one and renamed over it, so a
//! failed build leaves the old dictionary as it was.

use std::fs::{File, TryLockError};
use std::io::{BufRead, BufReader, Read};
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use flate2::read::MultiGzDecoder;
use serde::de::{IgnoredAny, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteJournalMode, SqliteSynchronous};
use sqlx::{ConnectOptions, Connection};

use crate::text::key;
use crate::{ATTRIBUTION, Error, FORMAT_VERSION, LICENSE, Result, SOURCE, file, valid_lang};

/// A longer line is skipped (the biggest real ones are a few MB). A line is parsed as a whole, so
/// this bounds the memory one record can take: the build runs inside the server.
pub const MAX_LINE_BYTES: u64 = 8 * 1024 * 1024;
/// The most that is read from an input, decompressed, before the build gives up (a gzip bomb). The
/// dump of all languages is about 20 GB.
pub const MAX_INPUT_BYTES: u64 = 64 << 30;
// The most elements kept of each list of a record; the rest are skipped while parsing, without
// being stored. Far above what real records have.
const RAW_SENSES: usize = 1_000;
const RAW_GLOSSES: usize = 100;
const RAW_EXAMPLES: usize = 500;
const RAW_LINKS: usize = 100;
const RAW_FORMS: usize = 20_000;
const RAW_TAGS: usize = 100;
const RAW_TRANSLATIONS: usize = 20_000;
const MAX_WORD_CHARS: usize = 100;
const MAX_SENSES: usize = 40;
const MAX_GLOSS_CHARS: usize = 600;
const MAX_EXAMPLES: usize = 2;
const MAX_EXAMPLE_CHARS: usize = 160;
const MAX_TRANSLATIONS: usize = 16;
/// The page cache while building, in KiB.
const CACHE_KIB: u32 = 64 * 1024;
/// How often (in lines) `progress` is called.
pub const PROGRESS_LINES: u64 = 10_000;
/// It is also called after this much input, so that long lines do not starve it.
const PROGRESS_BYTES: u64 = 64 << 20;
/// How often (in lines) a build asks whether it was cancelled.
const CANCEL_LINES: u64 = 1_000;

#[derive(Debug, Clone)]
pub struct BuildOptions {
    /// Only records of this language code are read (`en`).
    pub lang: String,
    /// Keep the translations into these languages (none: keep none).
    pub targets: Vec<String>,
    /// The JSON Lines file, gzipped or not.
    pub input: PathBuf,
    /// The folder of the dictionaries (`<config>/dictionaries`), created if missing.
    pub dir: PathBuf,
    /// Unix seconds, stored in `meta.built_at`.
    pub built_at: i64,
    /// The most that is read from the input, decompressed ([`MAX_INPUT_BYTES`]).
    pub max_input_bytes: u64,
}

/// What a build did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildStats {
    pub lines: u64,
    /// Lines that could not be read (bad JSON, too long).
    pub bad_lines: u64,
    pub entries: u64,
    pub forms: u64,
    pub phrases: u64,
    pub translations: u64,
    /// The size of the file.
    pub bytes: u64,
    /// The input is read; the last (uninterruptible) steps are running.
    pub finishing: bool,
}

/// A list of which only the first `MAX` elements are kept.
fn capped<'de, D, T, const MAX: usize>(deserializer: D) -> std::result::Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Capped<T, const MAX: usize>(PhantomData<T>);

    impl<'de, T: Deserialize<'de>, const MAX: usize> Visitor<'de> for Capped<T, MAX> {
        type Value = Vec<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list")
        }

        fn visit_seq<A: SeqAccess<'de>>(
            self,
            mut list: A,
        ) -> std::result::Result<Vec<T>, A::Error> {
            let mut out = Vec::new();
            while out.len() < MAX {
                match list.next_element()? {
                    Some(element) => out.push(element),
                    None => return Ok(out),
                }
            }
            while list.next_element::<IgnoredAny>()?.is_some() {}
            Ok(out)
        }
    }

    deserializer.deserialize_seq(Capped::<T, MAX>(PhantomData))
}

// The parts of a wiktextract record that are read; everything else is skipped by the parser.
#[derive(Deserialize)]
struct Record {
    word: Option<String>,
    lang_code: Option<String>,
    pos: Option<String>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_SENSES>")]
    senses: Vec<RawSense>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_FORMS>")]
    forms: Vec<RawForm>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_TRANSLATIONS>")]
    translations: Vec<RawTranslation>,
}

#[derive(Deserialize)]
struct RawSense {
    #[serde(default, deserialize_with = "capped::<_, _, RAW_GLOSSES>")]
    glosses: Vec<String>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_EXAMPLES>")]
    examples: Vec<RawExample>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_LINKS>")]
    form_of: Vec<Link>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_LINKS>")]
    alt_of: Vec<Link>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_TRANSLATIONS>")]
    translations: Vec<RawTranslation>,
}

#[derive(Deserialize)]
struct RawExample {
    text: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct RawForm {
    form: Option<String>,
    #[serde(default, deserialize_with = "capped::<_, _, RAW_TAGS>")]
    tags: Vec<String>,
}

#[derive(Deserialize)]
struct RawTranslation {
    lang_code: Option<String>,
    code: Option<String>,
    word: Option<String>,
}

#[derive(Deserialize)]
struct Link {
    word: Option<String>,
}

/// A sense as stored.
#[derive(Serialize)]
struct StoredSense {
    g: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    x: Vec<String>,
}

fn io(what: &'static str, path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    move |source| Error::Io {
        what,
        path: path.to_owned(),
        source,
    }
}

/// Does a file that starts with these bytes hold gzip?
pub fn is_gzip(start: &[u8]) -> bool {
    start.starts_with(&[0x1f, 0x8b])
}

/// A reader that stops when the build is cancelled, or after `left` bytes. It is asked on every
/// read, so also in the middle of a line that does not end.
struct Guard<'a, R> {
    inner: R,
    left: u64,
    limit: u64,
    cancelled: &'a dyn Fn() -> bool,
}

impl<'a, R> Guard<'a, R> {
    fn new(inner: R, limit: u64, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            inner,
            left: limit,
            limit,
            cancelled,
        }
    }
}

impl<R: Read> Read for Guard<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        // Not `Interrupted`: the callers would try again.
        if (self.cancelled)() {
            return Err(std::io::Error::other("cancelled"));
        }
        let read = self.inner.read(buf)?;
        self.left = self.left.checked_sub(read as u64).ok_or_else(|| {
            std::io::Error::other(format!(
                "more than {} bytes uncompressed: not a dictionary file",
                self.limit
            ))
        })?;
        Ok(read)
    }
}

/// The input, decompressed if it starts like a gzip file, at most `limit` bytes of it.
fn open<'a>(
    path: &Path,
    limit: u64,
    cancelled: &'a dyn Fn() -> bool,
) -> Result<Box<dyn BufRead + 'a>> {
    let file = File::open(path).map_err(io("cannot open", path))?;
    // Guarded below the decompression too: it can read a lot without giving anything.
    let mut file = BufReader::with_capacity(1 << 20, Guard::new(file, u64::MAX, cancelled));
    let gzip = is_gzip(file.fill_buf().map_err(io("cannot read", path))?);
    Ok(if gzip {
        let plain = Guard::new(MultiGzDecoder::new(file), limit, cancelled);
        Box::new(BufReader::with_capacity(1 << 20, plain))
    } else {
        Box::new(BufReader::with_capacity(
            1 << 20,
            Guard::new(file, limit, cancelled),
        ))
    })
}

/// The next line into `line`. `Ok(None)` at the end, `Ok(Some(false))` for a line that was too
/// long (skipped).
fn next_line(reader: &mut dyn BufRead, line: &mut Vec<u8>) -> std::io::Result<Option<bool>> {
    line.clear();
    let read = (&mut *reader)
        .take(MAX_LINE_BYTES)
        .read_until(b'\n', line)?;
    if read == 0 {
        return Ok(None);
    }
    if read as u64 == MAX_LINE_BYTES && line.last() != Some(&b'\n') {
        reader.skip_until(b'\n')?;
        return Ok(Some(false));
    }
    Ok(Some(true))
}

fn clip(text: &str, max: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(max) {
        Some((at, _)) => format!("{}\u{2026}", &text[..at]),
        None => text.to_owned(),
    }
}

/// Up to two short examples, made-up usage examples before quotations from books.
fn examples(raw: &[RawExample]) -> Vec<String> {
    let mut out = Vec::new();
    for quotation in [false, true] {
        for e in raw {
            let is_quotation = matches!(e.kind.as_deref(), Some("quotation" | "quote"));
            let Some(text) = e.text.as_deref().map(str::trim) else {
                continue;
            };
            if is_quotation == quotation
                && out.len() < MAX_EXAMPLES
                && !text.is_empty()
                && text.chars().count() <= MAX_EXAMPLE_CHARS
            {
                out.push(text.to_owned());
            }
        }
    }
    out
}

/// Is this an entry of the `forms` list that is a word of the language (not a table header, a
/// template name or a transliteration)?
fn usable_form(f: &RawForm) -> Option<&str> {
    let form = f.form.as_deref()?.trim();
    let junk = f.tags.iter().any(|t| {
        matches!(
            t.as_str(),
            "table-tags" | "inflection-template" | "class" | "romanization"
        )
    });
    (!junk
        && !form.is_empty()
        && form != "-"
        && form != "no-table-tags"
        && !form.contains('{')
        && form.chars().count() <= MAX_WORD_CHARS)
        .then_some(form)
}

fn links(links: &[Link]) -> impl Iterator<Item = &str> {
    links.iter().filter_map(|l| l.word.as_deref())
}

const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
CREATE TABLE entries (id INTEGER PRIMARY KEY, word TEXT NOT NULL, key TEXT NOT NULL,
                      pos TEXT NOT NULL, senses TEXT NOT NULL);
CREATE INDEX entries_key ON entries (key);
CREATE TABLE forms (form TEXT NOT NULL, entry_id INTEGER NOT NULL,
                    PRIMARY KEY (form, entry_id)) WITHOUT ROWID;
CREATE TABLE phrases (tokens TEXT NOT NULL, entry_id INTEGER NOT NULL,
                      PRIMARY KEY (tokens, entry_id)) WITHOUT ROWID;
CREATE TABLE translations (entry_id INTEGER NOT NULL, lang TEXT NOT NULL, words TEXT NOT NULL,
                           PRIMARY KEY (entry_id, lang)) WITHOUT ROWID;
-- Only while building: 'kicked' is a form of 'kick', whose entry may come later in the file.
CREATE TABLE raw_forms (form TEXT NOT NULL, lemma TEXT NOT NULL, pos TEXT NOT NULL);
";

/// Store one record of the wanted language.
async fn store(db: &mut SqliteConnection, record: &Record, targets: &[String]) -> Result<()> {
    let Some(word) = record.word.as_deref().map(str::trim) else {
        return Ok(());
    };
    if word.is_empty() || word.chars().count() > MAX_WORD_CHARS {
        return Ok(());
    }
    let pos = record.pos.as_deref().unwrap_or_default();
    let word_key = key(word);

    // "kicked": the simple past of "kick" is not an entry of its own, but leads to "kick". So does
    // "colour" (nothing but a spelling of "color"), which also stays an entry.
    let only_references = !record.senses.is_empty()
        && record
            .senses
            .iter()
            .all(|s| !s.form_of.is_empty() || !s.alt_of.is_empty());
    let mut lemmas: Vec<String> = Vec::new();
    for sense in &record.senses {
        lemmas.extend(links(&sense.form_of).map(key));
        if only_references {
            lemmas.extend(links(&sense.alt_of).map(key));
        }
    }
    lemmas.sort_unstable();
    lemmas.dedup();
    for lemma in lemmas.iter().filter(|l| !l.is_empty() && **l != word_key) {
        sqlx::query("INSERT INTO raw_forms (form, lemma, pos) VALUES (?, ?, ?)")
            .bind(&word_key)
            .bind(lemma)
            .bind(pos)
            .execute(&mut *db)
            .await?;
    }

    let senses: Vec<StoredSense> = record
        .senses
        .iter()
        .filter(|s| s.form_of.is_empty())
        .filter_map(|s| {
            let g: Vec<String> = s
                .glosses
                .iter()
                .map(|g| clip(g, MAX_GLOSS_CHARS))
                .filter(|g| !g.is_empty())
                .collect();
            (!g.is_empty()).then(|| StoredSense {
                g,
                x: examples(&s.examples),
            })
        })
        .take(MAX_SENSES)
        .collect();
    if senses.is_empty() {
        return Ok(());
    }
    let senses = serde_json::to_string(&senses)
        .map_err(|e| Error::Invalid(format!("cannot write the senses of {word}: {e}")))?;
    let id = sqlx::query("INSERT INTO entries (word, key, pos, senses) VALUES (?, ?, ?, ?)")
        .bind(word)
        .bind(&word_key)
        .bind(pos)
        .bind(senses)
        .execute(&mut *db)
        .await?
        .last_insert_rowid();

    if word_key.contains(' ') {
        sqlx::query("INSERT OR IGNORE INTO phrases (tokens, entry_id) VALUES (?, ?)")
            .bind(&word_key)
            .bind(id)
            .execute(&mut *db)
            .await?;
    }
    let mut forms: Vec<String> = record
        .forms
        .iter()
        .filter_map(usable_form)
        .map(key)
        .collect();
    forms.sort_unstable();
    forms.dedup();
    for form in forms.iter().filter(|f| !f.is_empty() && **f != word_key) {
        sqlx::query("INSERT OR IGNORE INTO forms (form, entry_id) VALUES (?, ?)")
            .bind(form)
            .bind(id)
            .execute(&mut *db)
            .await?;
    }
    for target in targets {
        let all = record
            .translations
            .iter()
            .chain(record.senses.iter().flat_map(|s| &s.translations));
        let mut found: Vec<&str> = Vec::new();
        for t in all {
            let code = t.lang_code.as_deref().or(t.code.as_deref());
            let Some(text) = t.word.as_deref().map(str::trim) else {
                continue;
            };
            if code == Some(target)
                && !text.is_empty()
                && text != "-"
                && text.chars().count() <= MAX_WORD_CHARS
                && !found.contains(&text)
                && found.len() < MAX_TRANSLATIONS
            {
                found.push(text);
            }
        }
        if !found.is_empty() {
            let words = serde_json::to_string(&found)
                .map_err(|e| Error::Invalid(format!("cannot write translations: {e}")))?;
            sqlx::query("INSERT INTO translations (entry_id, lang, words) VALUES (?, ?, ?)")
                .bind(id)
                .bind(target)
                .bind(words)
                .execute(&mut *db)
                .await?;
        }
    }
    Ok(())
}

async fn count(db: &mut SqliteConnection, sql: &'static str) -> Result<u64> {
    let n: i64 = sqlx::query_scalar(sql).fetch_one(db).await?;
    Ok(u64::try_from(n).unwrap_or_default())
}

/// Read the input into the work database.
async fn fill(
    db: &mut SqliteConnection,
    options: &BuildOptions,
    progress: &mut dyn FnMut(&BuildStats),
    cancelled: &dyn Fn() -> bool,
) -> Result<BuildStats> {
    // A read that the guard stopped because of a cancel is not an error of the file.
    let read_error = |e: std::io::Error| {
        if cancelled() {
            Error::Cancelled
        } else {
            io("cannot read", &options.input)(e)
        }
    };
    // Opening reads the first bytes.
    let mut reader = open(&options.input, options.max_input_bytes, cancelled)
        .map_err(|e| if cancelled() { Error::Cancelled } else { e })?;
    let mut stats = BuildStats::default();
    let mut unreported: u64 = 0;
    let mut line = Vec::new();
    sqlx::raw_sql(SCHEMA).execute(&mut *db).await?;
    let mut tx = db.begin().await?;
    while let Some(fits) = next_line(&mut *reader, &mut line).map_err(read_error)? {
        stats.lines += 1;
        unreported += line.len() as u64;
        if stats.lines % CANCEL_LINES == 0 && cancelled() {
            return Err(Error::Cancelled);
        }
        if stats.lines % PROGRESS_LINES == 0 || unreported >= PROGRESS_BYTES {
            unreported = 0;
            stats.entries = count(&mut tx, "SELECT COALESCE(MAX(id), 0) FROM entries").await?;
            progress(&stats);
        }
        if !fits {
            stats.bad_lines += 1;
            continue;
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        match serde_json::from_slice::<Record>(&line) {
            Ok(record) if record.lang_code.as_deref() == Some(options.lang.as_str()) => {
                store(&mut tx, &record, &options.targets).await?;
            }
            Ok(_) => {}
            Err(_) => stats.bad_lines += 1,
        }
    }
    if cancelled() {
        return Err(Error::Cancelled);
    }
    stats.entries = count(&mut tx, "SELECT COALESCE(MAX(id), 0) FROM entries").await?;
    stats.finishing = true;
    progress(&stats);
    // The last chance: the steps below cannot be interrupted.
    if cancelled() {
        return Err(Error::Cancelled);
    }
    // Lemmas of the same part of speech; failing that, any entry of the lemma. `CROSS JOIN` keeps
    // SQLite reading `raw_forms` in order and searching the index of `entries`.
    sqlx::raw_sql(
        "INSERT OR IGNORE INTO forms (form, entry_id)
           SELECT r.form, e.id FROM raw_forms r CROSS JOIN entries e
           ON e.key = r.lemma AND e.pos = r.pos;
         INSERT OR IGNORE INTO forms (form, entry_id)
           SELECT r.form, e.id FROM raw_forms r CROSS JOIN entries e ON e.key = r.lemma
           WHERE NOT EXISTS (SELECT 1 FROM entries p WHERE p.key = r.lemma AND p.pos = r.pos);
         DROP TABLE raw_forms;",
    )
    .execute(&mut *tx)
    .await?;
    stats.entries = count(&mut tx, "SELECT COUNT(*) FROM entries").await?;
    if stats.entries == 0 {
        return Err(Error::Invalid(format!(
            "no entries of the language \"{}\" in {} ({} lines, {} unreadable): \
             is --lang right for this file?",
            options.lang,
            options.input.display(),
            stats.lines,
            stats.bad_lines
        )));
    }
    stats.forms = count(&mut tx, "SELECT COUNT(*) FROM forms").await?;
    stats.phrases = count(&mut tx, "SELECT COUNT(*) FROM phrases").await?;
    stats.translations = count(&mut tx, "SELECT COUNT(*) FROM translations").await?;
    let targets = serde_json::to_string(&options.targets).unwrap_or_else(|_| "[]".to_owned());
    for (name, value) in [
        ("format_version", FORMAT_VERSION.to_owned()),
        ("lang", options.lang.clone()),
        ("targets", targets),
        ("built_at", options.built_at.to_string()),
        ("source", SOURCE.to_owned()),
        ("license", LICENSE.to_owned()),
        ("attribution", ATTRIBUTION.to_owned()),
        ("entries", stats.entries.to_string()),
        ("forms", stats.forms.to_string()),
        ("phrases", stats.phrases.to_string()),
        ("translations", stats.translations.to_string()),
    ] {
        sqlx::query("INSERT INTO meta (key, value) VALUES (?, ?)")
            .bind(name)
            .bind(value)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(stats)
}

/// Files that are removed when the build ends, however it ends.
struct Temporary([PathBuf; 2]);

impl Temporary {
    fn remove(&self) {
        for path in &self.0 {
            // Missing is the normal case.
            std::fs::remove_file(path).ok();
        }
    }
}

impl Drop for Temporary {
    fn drop(&mut self) {
        self.remove();
    }
}

/// The lock of the builds of `lang`, held until the file is dropped; `None` if another process (or
/// another build in this one) holds it. The lock file stays: deleting it would let two builds lock
/// two different files.
fn lock(dir: &Path, lang: &str) -> std::io::Result<Option<File>> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!(".{lang}.lock")))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Delete what builds that were killed left in the folder of the dictionaries. The files of a build
/// that is running (a `moreader dict build` beside the server) stay.
pub fn remove_leftovers(dir: &Path) -> std::io::Result<()> {
    let listing = match std::fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in listing {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str().and_then(|n| n.strip_prefix('.')) else {
            continue;
        };
        let lang = [".sqlite.build", ".sqlite.new"]
            .iter()
            .find_map(|end| name.strip_suffix(end).filter(|l| valid_lang(l)));
        if let Some(lang) = lang
            && let Some(_lock) = lock(dir, lang)?
        {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

/// Build the dictionary of `options.lang` and put it in place of the old one. `progress` is called
/// every [`PROGRESS_LINES`] lines (or 64 MiB), and once with `finishing` set after the last line.
/// One build per language at a time: a second one is refused.
pub async fn build(
    options: &BuildOptions,
    progress: &mut dyn FnMut(&BuildStats),
) -> Result<BuildStats> {
    build_cancellable(options, progress, &|| false).await
}

/// [`build`], given up with [`Error::Cancelled`] soon after `cancelled` turns true; the old
/// dictionary stays. The file is read with blocking calls: run this off the async workers.
pub async fn build_cancellable(
    options: &BuildOptions,
    progress: &mut dyn FnMut(&BuildStats),
    cancelled: &dyn Fn() -> bool,
) -> Result<BuildStats> {
    if let Some(bad) = options
        .targets
        .iter()
        .chain([&options.lang])
        .find(|l| !valid_lang(l))
    {
        return Err(Error::Invalid(format!("\"{bad}\" is not a language code")));
    }
    let dir = &options.dir;
    std::fs::create_dir_all(dir).map_err(io("cannot create", dir))?;
    let out =
        file(dir, &options.lang).ok_or_else(|| Error::Invalid("not a language code".to_owned()))?;
    // Before the temporary files are touched: they may be another build's.
    let _lock = lock(dir, &options.lang)
        .map_err(io("cannot lock", dir))?
        .ok_or_else(|| {
            Error::Invalid(format!(
                "another build of the \"{}\" dictionary is running",
                options.lang
            ))
        })?;
    let temporary = Temporary([
        dir.join(format!(".{}.sqlite.build", options.lang)),
        dir.join(format!(".{}.sqlite.new", options.lang)),
    ]);
    let [work, new] = &temporary.0;
    temporary.remove(); // what a killed build left

    // The work file needs no journal: if anything fails it is thrown away.
    let mut db = SqliteConnectOptions::new()
        .filename(work)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Off)
        .synchronous(SqliteSynchronous::Off)
        .pragma("cache_size", format!("-{CACHE_KIB}"))
        .connect()
        .await?;
    let mut stats = fill(&mut db, options, progress, cancelled).await?;
    // A compact copy, written beside the dictionary (not through /tmp, which may be small).
    let target = new
        .to_str()
        .ok_or_else(|| Error::Invalid("the folder's path is not UTF-8".to_owned()))?;
    sqlx::query("VACUUM INTO ?")
        .bind(target)
        .execute(&mut db)
        .await?;
    db.close().await?;

    if cancelled() {
        return Err(Error::Cancelled);
    }
    let written = File::open(new).map_err(io("cannot open", new))?;
    written.sync_all().map_err(io("cannot write", new))?;
    stats.bytes = written.metadata().map_err(io("cannot read", new))?.len();
    std::fs::rename(new, &out).map_err(io("cannot replace", &out))?;
    File::open(dir)
        .and_then(|d| d.sync_all())
        .map_err(io("cannot write", dir))?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(element: &str, n: usize) -> String {
        format!("[{}]", vec![element; n].join(","))
    }

    #[test]
    fn long_lists_of_a_record_are_cut_while_parsing() {
        let sense = format!(
            r#"{{"glosses":{},"examples":{},"form_of":{},"alt_of":{},"translations":{}}}"#,
            list("\"g\"", RAW_GLOSSES + 5),
            list("{}", RAW_EXAMPLES + 5),
            list("{}", RAW_LINKS + 5),
            list("{}", RAW_LINKS + 5),
            list("{}", RAW_TRANSLATIONS + 5),
        );
        let mut senses = vec!["{}".to_owned(); RAW_SENSES + 5];
        senses[0] = sense;
        let line = format!(
            r#"{{"senses":[{}],"forms":{},"translations":{}}}"#,
            senses.join(","),
            list(&format!(r#"{{"tags":{}}}"#, list("\"t\"", RAW_TAGS + 5)), 2),
            list("{}", RAW_TRANSLATIONS + 5),
        );
        let record: Record = serde_json::from_str(&line).unwrap();
        assert_eq!(record.senses.len(), RAW_SENSES);
        assert_eq!(record.forms.len(), 2);
        assert_eq!(record.forms[0].tags.len(), RAW_TAGS);
        assert_eq!(record.translations.len(), RAW_TRANSLATIONS);
        let first = &record.senses[0];
        assert_eq!(first.glosses.len(), RAW_GLOSSES);
        assert_eq!(first.examples.len(), RAW_EXAMPLES);
        assert_eq!(first.form_of.len(), RAW_LINKS);
        assert_eq!(first.alt_of.len(), RAW_LINKS);
        assert_eq!(first.translations.len(), RAW_TRANSLATIONS);

        let forms = format!(r#"{{"forms":{}}}"#, list("{}", RAW_FORMS + 5));
        let record: Record = serde_json::from_str(&forms).unwrap();
        assert_eq!(record.forms.len(), RAW_FORMS);
        // Still a list, and still checked to the end.
        assert!(serde_json::from_str::<Record>(r#"{"senses":1}"#).is_err());
        let broken = format!(r#"{{"forms":{}"#, list("{}", RAW_FORMS + 5));
        assert!(serde_json::from_str::<Record>(&broken).is_err());
    }
}
