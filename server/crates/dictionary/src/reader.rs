//! Reading a dictionary: what is installed, and looking a selection up.
//!
//! **Lookup** (the Android app does the same on its copy, ADR 0020):
//! 1. the whole selection as a phrase: entries whose key it is, then entries it is a form of
//!    (`forms`), then, for two words or more, entries of `phrases` that match it word by word when
//!    each word may also be replaced by its lemma ("kicked the bucket" finds "kick the bucket");
//!    in English a possessive may also stand for "one's"/"someone's" and an object pronoun for
//!    "someone"/"oneself" ("pulled my leg" finds "pull someone's leg");
//! 2. for two words or more, each word on its own (key, then forms).

use std::path::Path;

use serde::Deserialize;
use sqlx::sqlite::{SqliteConnectOptions, SqliteConnection, SqliteRow};
use sqlx::{ConnectOptions, Connection, Row};

use crate::text::Query;
use crate::{Error, FORMAT_VERSION, Result, valid_lang};

/// The most entries shown for the whole selection, and for each of its words.
const MAX_PHRASE_ENTRIES: usize = 8;
const MAX_WORD_ENTRIES: usize = 6;
/// The most senses of an entry that are returned.
const MAX_SENSES: usize = 20;
/// The most lemmas tried for one word of a phrase, and partial phrases kept.
const MAX_LEMMAS: i64 = 8;
const MAX_PARTIALS: usize = 64;

/// What a dictionary file says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Info {
    pub lang: String,
    /// Size of the file in bytes.
    pub size: u64,
    pub entries: u64,
    pub forms: u64,
    pub phrases: u64,
    pub translations: u64,
    /// The languages it has translations into.
    pub targets: Vec<String>,
    /// Unix seconds.
    pub built_at: i64,
    pub source: String,
    pub license: String,
    pub attribution: String,
}

/// A meaning.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Sense {
    #[serde(rename = "g")]
    pub glosses: Vec<String>,
    #[serde(rename = "x", default)]
    pub examples: Vec<String>,
}

/// A headword with one part of speech.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub word: String,
    pub pos: String,
    pub senses: Vec<Sense>,
    /// In the asked language; empty if none was asked or there are none.
    pub translations: Vec<String>,
}

/// The entries of one word of the selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordEntries {
    pub word: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lookup {
    /// Entries of the whole selection (a word or an expression).
    pub phrase: Vec<Entry>,
    /// Entries of each word, for a selection of two or more.
    pub words: Vec<WordEntries>,
}

/// One open dictionary, read only. The file may be replaced (renamed over) at any time: this keeps
/// reading the old one.
#[derive(Debug)]
pub struct Dictionary {
    db: SqliteConnection,
    lang: String,
}

/// An entry row before its translations are added.
struct Found {
    id: i64,
    entry: Entry,
}

fn found(row: &SqliteRow) -> std::result::Result<Found, sqlx::Error> {
    let senses: String = row.try_get("senses")?;
    let mut senses: Vec<Sense> = serde_json::from_str(&senses).unwrap_or_default();
    senses.truncate(MAX_SENSES);
    Ok(Found {
        id: row.try_get("id")?,
        entry: Entry {
            word: row.try_get("word")?,
            pos: row.try_get("pos")?,
            senses,
            translations: Vec::new(),
        },
    })
}

/// Add rows to `into`, without repeating an entry, up to `max`.
fn add(into: &mut Vec<Found>, rows: &[SqliteRow], max: usize) -> Result<()> {
    for row in rows {
        let next = found(row)?;
        if into.len() < max && into.iter().all(|f| f.id != next.id) {
            into.push(next);
        }
    }
    Ok(())
}

/// The placeholders Wiktionary uses in expressions, for an English pronoun.
fn placeholders(word: &str) -> &'static [&'static str] {
    match word {
        "my" | "your" | "his" | "its" | "our" | "their" => &["one's", "someone's"],
        "her" => &["one's", "someone's", "someone"],
        "me" | "you" | "him" | "us" | "them" => &["someone"],
        "myself" | "yourself" | "himself" | "herself" | "itself" | "ourselves" | "yourselves"
        | "themselves" => &["oneself"],
        _ => &[],
    }
}

impl Dictionary {
    /// Open a dictionary file of the format this version reads.
    pub async fn open(path: &Path) -> Result<Self> {
        let mut db = SqliteConnectOptions::new()
            .filename(path)
            .read_only(true)
            // The file never changes in place (a build renames a new one over it).
            .immutable(true)
            .pragma("cache_size", "-1000")
            .connect()
            .await?;
        let format = meta(&mut db, "format_version").await?;
        if format != FORMAT_VERSION {
            return Err(Error::Invalid(format!(
                "dictionary format \"{format}\" (this server reads {FORMAT_VERSION}): build it again"
            )));
        }
        let lang = meta(&mut db, "lang").await?;
        Ok(Self { db, lang })
    }

    pub async fn close(self) -> Result<()> {
        self.db.close().await?;
        Ok(())
    }

    /// The facts in the file's `meta` table; `size` is left 0.
    async fn info(&mut self) -> Result<Info> {
        let number = |text: String| text.parse().unwrap_or_default();
        let db = &mut self.db;
        Ok(Info {
            lang: self.lang.clone(),
            size: 0,
            entries: number(meta(db, "entries").await?),
            forms: number(meta(db, "forms").await?),
            phrases: number(meta(db, "phrases").await?),
            translations: number(meta(db, "translations").await?),
            targets: serde_json::from_str(&meta(db, "targets").await?).unwrap_or_default(),
            built_at: meta(db, "built_at").await?.parse().unwrap_or_default(),
            source: meta(db, "source").await?,
            license: meta(db, "license").await?,
            attribution: meta(db, "attribution").await?,
        })
    }

    /// Entries of a key: the headword itself (the one spelt as selected first), then the entries
    /// it is a form of.
    async fn entries_of(
        &mut self,
        key: &str,
        shown: &str,
        into: &mut Vec<Found>,
        max: usize,
    ) -> Result<()> {
        let limit = i64::try_from(max).unwrap_or(i64::MAX);
        let rows = sqlx::query(
            "SELECT id, word, pos, senses FROM entries WHERE key = ? ORDER BY word <> ?, id LIMIT ?",
        )
        .bind(key)
        .bind(shown)
        .bind(limit)
        .fetch_all(&mut self.db)
        .await?;
        add(into, &rows, max)?;
        let rows = sqlx::query(
            "SELECT e.id, e.word, e.pos, e.senses FROM forms f JOIN entries e ON e.id = f.entry_id
             WHERE f.form = ? ORDER BY e.id LIMIT ?",
        )
        .bind(key)
        .bind(limit)
        .fetch_all(&mut self.db)
        .await?;
        add(into, &rows, max)
    }

    /// What a word of a phrase may stand for: itself, the headwords it is a form of, and the
    /// placeholders of English pronouns.
    async fn alternatives(&mut self, key: &str) -> Result<Vec<String>> {
        let lemmas: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT e.key FROM forms f JOIN entries e ON e.id = f.entry_id
             WHERE f.form = ? AND instr(e.key, ' ') = 0 LIMIT ?",
        )
        .bind(key)
        .bind(MAX_LEMMAS)
        .fetch_all(&mut self.db)
        .await?;
        let mut all = vec![key.to_owned()];
        all.extend(lemmas.into_iter().filter(|l| l != key));
        if self.lang == "en" {
            all.extend(placeholders(key).iter().map(|p| (*p).to_owned()));
        }
        Ok(all)
    }

    /// The phrases that match the words, each word possibly replaced by an alternative. Grown word
    /// by word, keeping only beginnings that some phrase has, so it stays small.
    async fn phrase_keys(&mut self, query: &Query) -> Result<Vec<String>> {
        let mut partials = vec![String::new()];
        for (i, word) in query.words.iter().enumerate() {
            let last = i + 1 == query.words.len();
            let alternatives = self.alternatives(&word.key).await?;
            let mut next = Vec::new();
            for partial in &partials {
                for alternative in &alternatives {
                    if next.len() >= MAX_PARTIALS {
                        break;
                    }
                    let longer = if partial.is_empty() {
                        alternative.clone()
                    } else {
                        format!("{partial} {alternative}")
                    };
                    // "a b " <= tokens < "a b!": the phrases that begin with these words.
                    let sql = if last {
                        "SELECT EXISTS (SELECT 1 FROM phrases WHERE tokens = ?1)"
                    } else {
                        "SELECT EXISTS (SELECT 1 FROM phrases
                                        WHERE tokens >= ?1 || ' ' AND tokens < ?1 || '!')"
                    };
                    let known: bool = sqlx::query_scalar(sql)
                        .bind(&longer)
                        .fetch_one(&mut self.db)
                        .await?;
                    if known {
                        next.push(longer);
                    }
                }
            }
            partials = next;
            if partials.is_empty() {
                break;
            }
        }
        Ok(partials)
    }

    async fn translated(&mut self, found: Vec<Found>, target: Option<&str>) -> Result<Vec<Entry>> {
        let mut entries = Vec::with_capacity(found.len());
        for Found { id, mut entry } in found {
            if let Some(target) = target {
                let words: Option<String> = sqlx::query_scalar(
                    "SELECT words FROM translations WHERE entry_id = ? AND lang = ?",
                )
                .bind(id)
                .bind(target)
                .fetch_optional(&mut self.db)
                .await?;
                entry.translations = words
                    .and_then(|w| serde_json::from_str(&w).ok())
                    .unwrap_or_default();
            }
            entries.push(entry);
        }
        Ok(entries)
    }

    /// Look a selection up, with translations into `target` if given.
    pub async fn lookup(&mut self, query: &Query, target: Option<&str>) -> Result<Lookup> {
        let mut phrase = Vec::new();
        self.entries_of(
            &query.key(),
            &query.shown(),
            &mut phrase,
            MAX_PHRASE_ENTRIES,
        )
        .await?;
        if query.words.len() > 1 {
            for tokens in self.phrase_keys(query).await? {
                let rows = sqlx::query(
                    "SELECT e.id, e.word, e.pos, e.senses FROM phrases p
                     JOIN entries e ON e.id = p.entry_id WHERE p.tokens = ? ORDER BY e.id",
                )
                .bind(tokens)
                .fetch_all(&mut self.db)
                .await?;
                add(&mut phrase, &rows, MAX_PHRASE_ENTRIES)?;
            }
        }
        let mut lookup = Lookup {
            phrase: self.translated(phrase, target).await?,
            words: Vec::new(),
        };
        if query.words.len() > 1 {
            for word in &query.words {
                let mut entries = Vec::new();
                self.entries_of(&word.key, &word.shown, &mut entries, MAX_WORD_ENTRIES)
                    .await?;
                lookup.words.push(WordEntries {
                    word: word.shown.clone(),
                    entries: self.translated(entries, target).await?,
                });
            }
        }
        Ok(lookup)
    }
}

async fn meta(db: &mut SqliteConnection, name: &str) -> Result<String> {
    sqlx::query_scalar("SELECT value FROM meta WHERE key = ?")
        .bind(name)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| Error::Invalid(format!("not a dictionary file: no {name}")))
}

async fn read_info(path: &Path, lang: &str) -> Result<Info> {
    let size = std::fs::metadata(path)
        .map_err(|source| Error::Io {
            what: "cannot read",
            path: path.to_owned(),
            source,
        })?
        .len();
    let mut dictionary = Dictionary::open(path).await?;
    let info = dictionary.info().await?;
    dictionary.close().await?;
    if info.lang != lang {
        return Err(Error::Invalid(format!(
            "the file says it is \"{}\", its name says \"{lang}\"",
            info.lang
        )));
    }
    Ok(Info { size, ..info })
}

/// The dictionaries in the folder `dir`, by language. A file that cannot be read is logged and
/// left out; a missing folder has none.
pub async fn installed(dir: &Path) -> Result<Vec<Info>> {
    let listing = match std::fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Io {
                what: "cannot read",
                path: dir.to_owned(),
                source,
            });
        }
    };
    let mut all = Vec::new();
    for entry in listing.flatten() {
        let path = entry.path();
        let lang = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".sqlite"))
            .filter(|l| valid_lang(l));
        let Some(lang) = lang else { continue };
        match read_info(&path, lang).await {
            Ok(info) => all.push(info),
            Err(error) => tracing::warn!(path = %path.display(), %error, "unusable dictionary"),
        }
    }
    all.sort_by(|a, b| a.lang.cmp(&b.lang));
    Ok(all)
}
