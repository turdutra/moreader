//! The filter language of the works list (`GET /api/v1/works?filter=`) and of smart folders
//! (ADR 0014).
//!
//! A filter is JSON. A *group* is an object with one key, `all` or `any`, holding a list of
//! filters; a *condition* is an object with one key, the field, and a value that depends on it:
//!
//! ```json
//! {"all": [
//!   {"kind": ["epub", "pdf"]},
//!   {"author": "Ursula K. Le Guin"},
//!   {"any": [{"genre": "fantasy"}, {"tag": "wizards"}]},
//!   {"read_status": "unread"},
//!   {"rating": {"min": 8}}
//! ]}
//! ```
//!
//! | field | value | meaning |
//! |---|---|---|
//! | `kind` | a kind or a list: `epub pdf audio comic mobi fb2` | the work has an item of that kind |
//! | `library_id` | an id or a list | the work has an item in that library |
//! | `author`, `narrator` | a name (case and accents folded, exact) or an author id | credited in that role |
//! | `series` | a name or a series id | the work is in that series |
//! | `genre` | a genre slug or a list | it has one of the genres (ADR 0026) |
//! | `tag` | a string or a list | it has one of the tags (ASCII case ignored) |
//! | `language` | a code or a list, `en` also matches `en-GB` | the work's language |
//! | `age_rating` | a rating (`"Teen"`: that rank), `{"max": "Teen"}` or `"unrated"` | ComicInfo age rating, on the ordered scale |
//! | `read_status` | `unread want reading finished abandoned` or a list | the status of *your* latest read |
//! | `rating` | `{"min": 1..10, "max": 1..10}` (half stars) or `"none"` | *your* rating |
//! | `finished_on` | `{"from": "YYYY-MM-DD", "to": "YYYY-MM-DD"}` (either may be left out) | *you* finished it in that period |
//! | `added_at` | the same | when it was added to the library (UTC days, both ends included) |
//! | `has_progress` | `true` / `false` | *you* have a position in some item of it |
//! | `in_collection` | a folder id or a list (yours or shared ones; no smart folder) | it is in one of those folders |
//! | `text` | words | every word is in the title, subtitle or a credited name |
//! | `match_state` | `unmatched auto_matched needs_review confirmed no_match` or a list | where it is in metadata matching (**only for who may identify books**, ADR 0022: refused for others, and matches nothing for them) |
//!
//! [`Filter::parse`] checks everything (unknown fields, wrong types, limits) and reports the
//! first problem with its place in the document (`all[2].kind: ...`). The result is a typed
//! tree, never SQL: [`Filter::push_sql`] writes it into a `QueryBuilder` with **every value as a
//! bound parameter**, the only text it ever pushes being its own constants and the access
//! fragment of [`crate::access`]. Nothing the user sent reaches the SQL text.

use std::fmt;

use serde_json::{Map, Value};
use sqlx::{QueryBuilder, Sqlite};

use crate::access::{self, Access};
use crate::matching::MatchState;
use crate::{ItemKind, dates};

/// The longest filter text accepted, in bytes.
pub const MAX_FILTER_BYTES: usize = 16 * 1024;
/// How deep `all`/`any` may nest.
const MAX_DEPTH: usize = 5;
/// How many groups and conditions one filter may have.
const MAX_NODES: usize = 100;
/// How many values one list may have.
const MAX_LIST: usize = 50;
/// The longest string value, in characters.
const MAX_TEXT: usize = 200;
/// How many words all the `text` conditions of one filter may look for together: each is a look
/// through every title and name.
const MAX_WORDS: usize = 64;

/// Why a filter was refused: where, and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterError {
    /// Where in the document, e.g. `all[2].kind` (empty for the top level).
    pub path: String,
    pub message: String,
}

impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.path.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{}: {}", self.path, self.message)
        }
    }
}

impl std::error::Error for FilterError {}

fn err<T>(path: &str, message: impl Into<String>) -> Result<T, FilterError> {
    Err(FilterError {
        path: path.to_owned(),
        message: message.into(),
    })
}

/// A person, series or similar, by id or by (normalised) name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Who {
    Id(i64),
    /// Already passed through [`domain::normalize_name`].
    Name(String),
}

/// One test on the age rating.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgeTest {
    /// Any rating of this rank.
    Rank(u8),
    /// This rank or below.
    Max(u8),
    /// No rating, or one that is not on the scale.
    Unrated,
}

/// What a `read_status` condition accepts: the status of the latest read, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTest {
    Unread,
    Status(domain::ReadStatus),
}

impl StatusTest {
    fn as_str(self) -> &'static str {
        match self {
            Self::Unread => "unread",
            Self::Status(s) => s.as_str(),
        }
    }
}

/// A rating condition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RatingTest {
    Between {
        min: i64,
        max: i64,
    },
    /// You gave no rating.
    None,
}

/// One test on a work.
#[derive(Debug, Clone, PartialEq)]
pub enum Cond {
    Kind(Vec<ItemKind>),
    LibraryId(Vec<i64>),
    Author(Who),
    Narrator(Who),
    Series(Who),
    /// Genre slugs; any of them (an unknown value matches nothing).
    Genre(Vec<String>),
    /// Tags; any of them.
    Tag(Vec<String>),
    /// Language codes; any of them.
    Language(Vec<String>),
    AgeRating(AgeTest),
    ReadStatus(Vec<StatusTest>),
    Rating(RatingTest),
    FinishedOn {
        from: Option<String>,
        to: Option<String>,
    },
    AddedAt {
        from: Option<String>,
        to: Option<String>,
    },
    HasProgress(bool),
    /// Folder ids; in any of them.
    InCollection(Vec<i64>),
    Text(String),
    /// Where the work is in metadata matching. Admins only (see [`check_references`]).
    MatchState(Vec<MatchState>),
}

/// A checked filter.
#[derive(Debug, Clone, PartialEq)]
pub enum Filter {
    All(Vec<Filter>),
    Any(Vec<Filter>),
    Cond(Cond),
}

const FIELDS: &[&str] = &[
    "kind",
    "library_id",
    "author",
    "narrator",
    "series",
    "genre",
    "tag",
    "language",
    "age_rating",
    "read_status",
    "rating",
    "finished_on",
    "added_at",
    "has_progress",
    "in_collection",
    "text",
    "match_state",
];

const KINDS: &str = "epub, pdf, audio, comic, mobi, fb2";

impl Filter {
    /// Parse and check a filter given as JSON text.
    pub fn parse(text: &str) -> Result<Self, FilterError> {
        if text.len() > MAX_FILTER_BYTES {
            return err(
                "",
                format!("The filter is too long (at most {MAX_FILTER_BYTES} bytes)."),
            );
        }
        let value: Value = serde_json::from_str(text).map_err(|e| FilterError {
            path: String::new(),
            message: format!("The filter is not valid JSON: {e}."),
        })?;
        Self::from_value(&value)
    }

    /// Check a filter that is already JSON.
    pub fn from_value(value: &Value) -> Result<Self, FilterError> {
        let mut nodes = 0;
        let filter = parse_node(value, "", 0, &mut nodes)?;
        let mut words = 0;
        filter.walk(&mut |c| {
            if let Cond::Text(text) = c {
                words += crate::works::search_words(text).len();
            }
        });
        if words > MAX_WORDS {
            return err(
                "",
                format!("The filter looks for more than {MAX_WORDS} words."),
            );
        }
        Ok(filter)
    }

    /// Write the filter as a boolean SQL expression over the `works` row aliased `w`, for
    /// `viewer` (the user whose reads, ratings and progress "mine" means). All values are bound.
    pub fn push_sql(&self, qb: &mut QueryBuilder<Sqlite>, viewer: &Access) {
        match self {
            Self::All(list) | Self::Any(list) if list.is_empty() => {
                qb.push("1");
            }
            Self::All(list) => push_joined(qb, list, " AND ", viewer),
            Self::Any(list) => push_joined(qb, list, " OR ", viewer),
            Self::Cond(c) => push_cond(qb, c, viewer),
        }
    }

    /// Does the filter use `in_collection` (so it has to be checked against the database)?
    pub fn collection_ids(&self) -> Vec<i64> {
        let mut out = Vec::new();
        self.walk(&mut |c| {
            if let Cond::InCollection(ids) = c {
                out.extend(ids);
            }
        });
        out
    }

    /// The one folder the filter keeps to: its only `in_collection` condition at the top level (on
    /// its own or in the outermost `all`), with one folder. What `sort=shelf` goes by.
    pub fn top_shelf(&self) -> Option<i64> {
        let list = match self {
            Self::All(list) => list.as_slice(),
            single => std::slice::from_ref(single),
        };
        let mut found = list.iter().filter_map(|f| match f {
            Self::Cond(Cond::InCollection(ids)) => Some(ids),
            _ => None,
        });
        match (found.next(), found.next()) {
            (Some(ids), None) => ids
                .split_first()
                .and_then(|(first, rest)| rest.iter().all(|id| id == first).then_some(*first)),
            _ => None,
        }
    }

    /// Does the filter ask about metadata matching (only for who may identify books)?
    pub fn uses_match_state(&self) -> bool {
        let mut found = false;
        self.walk(&mut |c| found |= matches!(c, Cond::MatchState(_)));
        found
    }

    fn walk(&self, f: &mut impl FnMut(&Cond)) {
        match self {
            Self::All(list) | Self::Any(list) => list.iter().for_each(|n| n.walk(f)),
            Self::Cond(c) => f(c),
        }
    }
}

fn parse_node(
    value: &Value,
    path: &str,
    depth: usize,
    nodes: &mut usize,
) -> Result<Filter, FilterError> {
    *nodes += 1;
    if *nodes > MAX_NODES {
        return err(path, format!("The filter has more than {MAX_NODES} parts."));
    }
    let Value::Object(map) = value else {
        return err(
            path,
            "Expected an object like {\"all\": [...]}, {\"any\": [...]} or {\"kind\": \"epub\"}.",
        );
    };
    let mut keys = map.keys();
    let (Some(key), None) = (keys.next(), keys.next()) else {
        return err(
            path,
            if map.is_empty() {
                "An empty object. Use {\"all\": []} to match everything."
            } else {
                "An object can hold one condition. Combine several with {\"all\": [...]} or {\"any\": [...]}."
            },
        );
    };
    let here = join_key(path, key);
    match key.as_str() {
        group @ ("all" | "any") => {
            if depth + 1 > MAX_DEPTH {
                return err(
                    &here,
                    format!("Groups are nested more than {MAX_DEPTH} deep."),
                );
            }
            let Value::Array(items) = &map[key] else {
                return err(&here, "Expected a list of filters.");
            };
            if items.len() > MAX_LIST {
                return err(&here, format!("At most {MAX_LIST} entries in a group."));
            }
            if group == "any" && items.is_empty() {
                return err(
                    &here,
                    "`any` needs at least one condition (an empty `any` matches nothing).",
                );
            }
            let mut parsed = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                parsed.push(parse_node(item, &format!("{here}[{i}]"), depth + 1, nodes)?);
            }
            Ok(if group == "all" {
                Filter::All(parsed)
            } else {
                Filter::Any(parsed)
            })
        }
        field => parse_cond(field, &map[key], &here).map(Filter::Cond),
    }
}

fn join_key(path: &str, key: &str) -> String {
    if path.is_empty() {
        key.to_owned()
    } else {
        format!("{path}.{key}")
    }
}

fn text_of(v: &Value, path: &str) -> Result<String, FilterError> {
    let Value::String(s) = v else {
        return err(path, "Expected a string.");
    };
    let s = s.trim();
    if s.is_empty() {
        return err(path, "The text is empty.");
    }
    if s.chars().count() > MAX_TEXT {
        return err(path, format!("At most {MAX_TEXT} characters."));
    }
    Ok(s.to_owned())
}

/// One value or a list of values, each parsed by `one`.
fn many<T>(
    v: &Value,
    path: &str,
    mut one: impl FnMut(&Value, &str) -> Result<T, FilterError>,
) -> Result<Vec<T>, FilterError> {
    match v {
        Value::Array(items) => {
            if items.is_empty() {
                return err(path, "The list is empty.");
            }
            if items.len() > MAX_LIST {
                return err(path, format!("At most {MAX_LIST} values."));
            }
            items
                .iter()
                .enumerate()
                .map(|(i, item)| one(item, &format!("{path}[{i}]")))
                .collect()
        }
        single => Ok(vec![one(single, path)?]),
    }
}

fn id_of(v: &Value, path: &str) -> Result<i64, FilterError> {
    match v.as_i64() {
        Some(id) if id >= 1 => Ok(id),
        _ => err(path, "Expected a whole number (an id), 1 or more."),
    }
}

fn who_of(v: &Value, path: &str) -> Result<Who, FilterError> {
    match v {
        Value::Number(_) => id_of(v, path).map(Who::Id),
        Value::String(_) => {
            let name = domain::normalize_name(&text_of(v, path)?);
            if name.is_empty() {
                return err(path, "The name is empty.");
            }
            Ok(Who::Name(name))
        }
        _ => err(path, "Expected a name (text) or an id (number)."),
    }
}

fn object_of<'a>(
    v: &'a Value,
    path: &str,
    allowed: &[&str],
) -> Result<&'a Map<String, Value>, FilterError> {
    let Value::Object(map) = v else {
        return err(
            path,
            format!("Expected an object with {}.", quoted_list(allowed)),
        );
    };
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return err(
                &join_key(path, key),
                format!("Unknown key. Use {}.", quoted_list(allowed)),
            );
        }
    }
    Ok(map)
}

fn quoted_list(items: &[&str]) -> String {
    items
        .iter()
        .map(|i| format!("\"{i}\""))
        .collect::<Vec<_>>()
        .join(", ")
}

fn date_of(v: &Value, path: &str) -> Result<String, FilterError> {
    let s = text_of(v, path)?;
    if dates::is_valid_date(&s) {
        Ok(s)
    } else {
        err(path, "Expected a date like 2026-12-31.")
    }
}

fn date_range(v: &Value, path: &str) -> Result<(Option<String>, Option<String>), FilterError> {
    let map = object_of(v, path, &["from", "to"])?;
    let from = map
        .get("from")
        .map(|v| date_of(v, &join_key(path, "from")))
        .transpose()?;
    let to = map
        .get("to")
        .map(|v| date_of(v, &join_key(path, "to")))
        .transpose()?;
    if from.is_none() && to.is_none() {
        return err(path, "Give \"from\", \"to\" or both.");
    }
    if let (Some(f), Some(t)) = (&from, &to)
        && f > t
    {
        return err(path, "\"from\" is after \"to\".");
    }
    Ok((from, to))
}

fn age_rank_of(v: &Value, path: &str) -> Result<u8, FilterError> {
    let s = text_of(v, path)?;
    access::age_rank(&s).map_or_else(
        || {
            err(
                path,
                format!(
                    "{s:?} is not an age rating. Use one of: {}.",
                    access::AGE_SCALE
                        .iter()
                        .map(|(n, _)| *n)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        },
        Ok,
    )
}

fn parse_cond(field: &str, v: &Value, path: &str) -> Result<Cond, FilterError> {
    Ok(match field {
        "kind" => Cond::Kind(many(v, path, |v, p| {
            let s = text_of(v, p)?;
            s.to_lowercase()
                .parse::<ItemKind>()
                .or_else(|_| err(p, format!("{s:?} is not a kind. Use one of: {KINDS}.")))
        })?),
        "library_id" => Cond::LibraryId(many(v, path, id_of)?),
        "author" => Cond::Author(who_of(v, path)?),
        "narrator" => Cond::Narrator(who_of(v, path)?),
        "series" => Cond::Series(who_of(v, path)?),
        "genre" => Cond::Genre(many(v, path, text_of)?),
        "tag" => Cond::Tag(many(v, path, text_of)?),
        "language" => Cond::Language(many(v, path, |v, p| {
            let s = text_of(v, p)?;
            if !s
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return err(p, "Expected a language code like \"en\" or \"pt-BR\".");
            }
            Ok(s)
        })?),
        "age_rating" => match v {
            Value::String(s) if s.trim().eq_ignore_ascii_case("unrated") => {
                Cond::AgeRating(AgeTest::Unrated)
            }
            Value::String(_) => Cond::AgeRating(AgeTest::Rank(age_rank_of(v, path)?)),
            Value::Object(_) => {
                let map = object_of(v, path, &["max"])?;
                let Some(max) = map.get("max") else {
                    return err(path, "Give {\"max\": \"Teen\"}.");
                };
                Cond::AgeRating(AgeTest::Max(age_rank_of(max, &join_key(path, "max"))?))
            }
            _ => {
                return err(
                    path,
                    "Expected a rating (\"Teen\"), {\"max\": \"Teen\"} or \"unrated\".",
                );
            }
        },
        "read_status" => Cond::ReadStatus(many(v, path, |v, p| {
            let s = text_of(v, p)?.to_lowercase();
            if s == "unread" {
                return Ok(StatusTest::Unread);
            }
            s.parse::<domain::ReadStatus>().map(StatusTest::Status).or_else(|_| {
                err(
                    p,
                    format!("{s:?} is not a read status. Use unread, want, reading, finished or abandoned."),
                )
            })
        })?),
        "rating" => match v {
            Value::String(s) if s.trim().eq_ignore_ascii_case("none") => {
                Cond::Rating(RatingTest::None)
            }
            Value::Object(_) => {
                let map = object_of(v, path, &["min", "max"])?;
                let half = |key: &str| -> Result<Option<i64>, FilterError> {
                    map.get(key)
                        .map(|v| match v.as_i64() {
                            Some(n) if (1..=10).contains(&n) => Ok(n),
                            _ => err(
                                &join_key(path, key),
                                "Expected half stars, a whole number from 1 (half a star) to 10 (five stars).",
                            ),
                        })
                        .transpose()
                };
                let (min, max) = (half("min")?, half("max")?);
                if min.is_none() && max.is_none() {
                    return err(path, "Give \"min\", \"max\" or both.");
                }
                let (min, max) = (min.unwrap_or(1), max.unwrap_or(10));
                if min > max {
                    return err(path, "\"min\" is above \"max\".");
                }
                Cond::Rating(RatingTest::Between { min, max })
            }
            _ => return err(path, "Expected {\"min\": 8}, {\"max\": 4} or \"none\"."),
        },
        "finished_on" => {
            let (from, to) = date_range(v, path)?;
            Cond::FinishedOn { from, to }
        }
        "added_at" => {
            let (from, to) = date_range(v, path)?;
            Cond::AddedAt { from, to }
        }
        "has_progress" => match v {
            Value::Bool(b) => Cond::HasProgress(*b),
            _ => return err(path, "Expected true or false."),
        },
        "in_collection" => Cond::InCollection(many(v, path, id_of)?),
        "text" => Cond::Text(text_of(v, path)?),
        "match_state" => Cond::MatchState(many(v, path, |v, p| {
            let s = text_of(v, p)?.to_lowercase();
            s.parse::<MatchState>().or_else(|_| {
                err(
                    p,
                    format!(
                        "{s:?} is not a match state. Use unmatched, auto_matched, needs_review, \
                         confirmed or no_match."
                    ),
                )
            })
        })?),
        other => {
            return err(
                path,
                format!(
                    "Unknown field {other:?}. Use \"all\", \"any\" or one of: {}.",
                    FIELDS.join(", ")
                ),
            );
        }
    })
}

fn push_joined(qb: &mut QueryBuilder<Sqlite>, list: &[Filter], op: &str, viewer: &Access) {
    qb.push("(");
    for (i, node) in list.iter().enumerate() {
        if i > 0 {
            qb.push(op);
        }
        node.push_sql(qb, viewer);
    }
    qb.push(")");
}

/// `%text%`-style escape for `LIKE ... ESCAPE '\'`.
fn like_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn push_who_exists(qb: &mut QueryBuilder<Sqlite>, role: &str, who: &Who) {
    qb.push(
        "EXISTS (SELECT 1 FROM work_authors fa JOIN authors fb ON fb.id = fa.author_id \
         WHERE fa.work_id = w.id AND fa.role = ",
    )
    .push_bind(role.to_owned());
    match who {
        Who::Id(id) => qb.push(" AND fa.author_id = ").push_bind(*id),
        Who::Name(name) => qb.push(" AND fb.name_key = ").push_bind(name.clone()),
    };
    qb.push(")");
}

fn json_list<T: Clone + Into<Value>>(items: &[T]) -> String {
    Value::Array(items.iter().cloned().map(Into::into).collect()).to_string()
}

/// Up to this many tags are looked for as text in the stored list, which is several times faster
/// than taking every list apart; for more, taking them apart once is.
const MAX_TAGS_AS_TEXT: usize = 4;

/// `w.id IN (the works with one of these tags)`, ASCII case ignored. The tags are in the index
/// `works_shelf`, not in the one lists read (`works_browse`), so they are looked through once and
/// apart.
fn push_tagged(qb: &mut QueryBuilder<Sqlite>, tags: &[String]) {
    qb.push("w.id IN (SELECT tw.id FROM works tw INDEXED BY works_shelf");
    if tags.len() <= MAX_TAGS_AS_TEXT {
        qb.push(" WHERE 0");
        for tag in tags {
            // The list is JSON as `string_array_json` writes it: without its brackets and between
            // commas, `,"tag",` is in it exactly when the tag is one of its strings (a quote inside
            // a string has a backslash before it).
            qb.push(" OR instr(',' || lower(trim(tw.tags, '[]')) || ',', ',' || lower(")
                .push_bind(Value::from(tag.as_str()).to_string())
                .push(") || ',')");
        }
        qb.push(")");
    } else {
        qb.push(
            ", json_each(tw.tags) ft WHERE lower(ft.value) IN (SELECT lower(value) FROM json_each(",
        )
        .push_bind(json_list(tags))
        .push(")))");
    }
}

fn push_cond(qb: &mut QueryBuilder<Sqlite>, cond: &Cond, viewer: &Access) {
    let me = viewer.user_id;
    match cond {
        Cond::Kind(kinds) => {
            qb.push(format!(
                "EXISTS (SELECT 1 FROM items fi WHERE fi.work_id = w.id AND {} \
                 AND fi.kind IN (SELECT value FROM json_each(",
                viewer.item_of_visible_work_cond("fi")
            ))
            .push_bind(json_list(
                &kinds.iter().map(|k| k.as_str()).collect::<Vec<_>>(),
            ))
            .push(")))");
        }
        Cond::LibraryId(ids) => {
            qb.push(format!(
                "EXISTS (SELECT 1 FROM items fi WHERE fi.work_id = w.id AND {} \
                 AND fi.library_id IN (SELECT value FROM json_each(",
                viewer.item_of_visible_work_cond("fi")
            ))
            .push_bind(json_list(ids))
            .push(")))");
        }
        Cond::Author(who) => push_who_exists(qb, "author", who),
        Cond::Narrator(who) => push_who_exists(qb, "narrator", who),
        Cond::Series(Who::Id(id)) => {
            qb.push("w.series_id = ").push_bind(*id);
        }
        Cond::Series(Who::Name(name)) => {
            qb.push("w.series_id IN (SELECT id FROM series WHERE name_key = ")
                .push_bind(name.clone())
                .push(")");
        }
        Cond::Genre(values) => {
            // Slugs, or words from before genres were slugs (an older smart folder). A word
            // that is no genre is looked for in the tags, so that the folder does not go empty.
            let slugs: Vec<&str> = values
                .iter()
                .flat_map(|v| domain::genre::slugs_of(v))
                .collect();
            let words: Vec<String> = values
                .iter()
                .filter(|v| domain::genre::slugs_of(v).is_empty())
                .map(|v| v.to_ascii_lowercase())
                .collect();
            qb.push(
                "(EXISTS (SELECT 1 FROM json_each(w.genres) fg \
                 WHERE fg.value IN (SELECT value FROM json_each(",
            )
            .push_bind(json_list(&slugs))
            .push(")))");
            if !words.is_empty() {
                qb.push(" OR ");
                push_tagged(qb, &words);
            }
            qb.push(")");
        }
        Cond::Tag(tags) => push_tagged(qb, tags),
        Cond::Language(codes) => {
            qb.push("(0");
            for code in codes {
                let lower = code.to_lowercase();
                qb.push(" OR lower(w.language) = ")
                    .push_bind(lower.clone())
                    .push(" OR lower(w.language) LIKE ")
                    .push_bind(format!("{}-%", like_escape(&lower)))
                    .push(" ESCAPE '\\'");
            }
            qb.push(")");
        }
        Cond::AgeRating(test) => match test {
            AgeTest::Rank(rank) => {
                qb.push("lower(trim(w.age_rating)) IN (SELECT value FROM json_each(")
                    .push_bind(json_list(&access::spellings_of_rank(*rank)))
                    .push("))");
            }
            AgeTest::Max(rank) => {
                qb.push("lower(trim(w.age_rating)) IN (SELECT value FROM json_each(")
                    .push_bind(json_list(&access::allowed_spellings(*rank)))
                    .push("))");
            }
            // The same meaning as for access control: NULL, blank or an explicit "unknown".
            AgeTest::Unrated => {
                qb.push(access::unrated_sql("w.age_rating"));
            }
        },
        Cond::ReadStatus(tests) => {
            qb.push(format!(
                "COALESCE((SELECT fr.status FROM reads fr WHERE fr.user_id = {me} \
                 AND fr.work_id = w.id AND fr.deleted_at IS NULL \
                 ORDER BY {} DESC, fr.id DESC LIMIT 1), 'unread') \
                 IN (SELECT value FROM json_each(",
                crate::reads::sort_date_of("fr")
            ))
            .push_bind(json_list(
                &tests.iter().map(|t| t.as_str()).collect::<Vec<_>>(),
            ))
            .push("))");
        }
        // What the viewer did is a list of a few works, made once; asked per work, SQLite may look
        // through all of it for each.
        Cond::Rating(RatingTest::None) => {
            qb.push(format!(
                "w.id NOT IN (SELECT fv.work_id FROM reviews fv WHERE fv.user_id = {me} \
                 AND fv.deleted_at IS NULL AND fv.rating_half_stars IS NOT NULL)"
            ));
        }
        Cond::Rating(RatingTest::Between { min, max }) => {
            qb.push(format!(
                "w.id IN (SELECT fv.work_id FROM reviews fv WHERE fv.user_id = {me} \
                 AND fv.deleted_at IS NULL AND fv.rating_half_stars BETWEEN "
            ))
            .push_bind(*min)
            .push(" AND ")
            .push_bind(*max)
            .push(")");
        }
        Cond::FinishedOn { from, to } => {
            qb.push(format!(
                "w.id IN (SELECT fr.work_id FROM reads fr WHERE fr.user_id = {me} \
                 AND fr.deleted_at IS NULL AND fr.status = 'finished'"
            ));
            if let Some(from) = from {
                qb.push(" AND fr.finished_on >= ").push_bind(from.clone());
            }
            if let Some(to) = to {
                qb.push(" AND fr.finished_on <= ").push_bind(to.clone());
            }
            qb.push(")");
        }
        Cond::AddedAt { from, to } => {
            qb.push("(1");
            if let Some(from) = from {
                qb.push(" AND w.created_at >= ")
                    .push_bind(crate::stats::unix_of_date(from));
            }
            if let Some(to) = to {
                qb.push(" AND w.created_at < ")
                    .push_bind(crate::stats::unix_of_date(to) + 86_400);
            }
            qb.push(")");
        }
        Cond::HasProgress(want) => {
            qb.push(format!(
                "w.id {}IN (SELECT fpi.work_id FROM progress fp JOIN items fpi \
                 ON fpi.id = fp.item_id WHERE fp.user_id = {me} AND fp.percent > 0)",
                if *want { "" } else { "NOT " }
            ));
        }
        Cond::InCollection(ids) => {
            qb.push(format!(
                "w.id IN (SELECT fcw.work_id FROM collection_works fcw JOIN collections fc \
                 ON fc.id = fcw.collection_id \
                 WHERE fcw.deleted_at IS NULL AND fc.deleted_at IS NULL AND fc.kind = 'folder' \
                 AND (fc.user_id = {me} OR fc.visibility = 'shared') \
                 AND fcw.collection_id IN (SELECT value FROM json_each("
            ))
            .push_bind(json_list(ids))
            .push(")))");
        }
        Cond::Text(text) => {
            qb.push("(1");
            crate::works::push_text_terms(qb, text, false);
            qb.push(")");
        }
        // Matching state is for those who can do something about it (ADR 0022): for anyone else
        // the condition matches nothing (a shared smart folder of an admin, say).
        Cond::MatchState(_) if !viewer.may_identify() => {
            qb.push("0");
        }
        Cond::MatchState(states) => {
            // A work never looked at has no row, which is `unmatched`.
            qb.push(
                "COALESCE((SELECT fm.state FROM work_match fm WHERE fm.work_id = w.id), \
                 'unmatched') IN (SELECT value FROM json_each(",
            )
            .push_bind(json_list(
                &states.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            ))
            .push("))");
        }
    }
}

/// What the database knows about the things a filter points at: `in_collection` must be a folder
/// (not a smart folder) the viewer owns or that is shared. The inner result is the first problem of
/// the filter, the outer one a database that does not answer.
pub async fn check_references(
    db: &crate::Db,
    viewer: &Access,
    filter: &Filter,
) -> crate::Result<Result<(), FilterError>> {
    if filter.uses_match_state() && !viewer.may_identify() {
        return Ok(err(
            "match_state",
            "Filtering by match state needs the permission to identify books.",
        ));
    }
    let ids = filter.collection_ids();
    if ids.is_empty() {
        return Ok(Ok(()));
    }
    // One query, however many folders the filter names.
    let found: Vec<(i64, String)> = sqlx::query_as(
        "SELECT id, kind FROM collections
         WHERE deleted_at IS NULL AND (user_id = ? OR visibility = 'shared')
           AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(viewer.user_id)
    .bind(json_list(&ids))
    .fetch_all(db.pool())
    .await?;
    let kinds: std::collections::HashMap<i64, String> = found.into_iter().collect();
    for id in ids {
        match kinds.get(&id).map(String::as_str) {
            Some("folder") => {}
            Some(_) => {
                return Ok(err(
                    "in_collection",
                    format!(
                        "Folder {id} is a smart folder; only a normal folder can be used here."
                    ),
                ));
            }
            None => {
                return Ok(err(
                    "in_collection",
                    format!("There is no folder {id} you can use."),
                ));
            }
        }
    }
    Ok(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(v: Value) -> Result<Filter, FilterError> {
        Filter::from_value(&v)
    }

    #[test]
    fn a_full_filter_parses() {
        let f = parse(json!({"all": [
            {"kind": ["epub", "PDF"]},
            {"library_id": 2},
            {"author": "Ursula K. Le Guin"},
            {"narrator": 5},
            {"series": "Earthsea"},
            {"any": [{"genre": "Fantasy"}, {"tag": "wizards"}]},
            {"language": "en"},
            {"age_rating": {"max": "Teen"}},
            {"read_status": ["unread", "reading"]},
            {"rating": {"min": 8}},
            {"finished_on": {"from": "2026-01-01", "to": "2026-12-31"}},
            {"added_at": {"from": "2026-01-01"}},
            {"has_progress": false},
            {"in_collection": 3},
            {"text": "left hand"}
        ]}))
        .unwrap();
        let Filter::All(list) = f else { panic!() };
        assert_eq!(list.len(), 15);
        assert_eq!(
            list[0],
            Filter::Cond(Cond::Kind(vec![ItemKind::Epub, ItemKind::Pdf]))
        );
    }

    #[test]
    fn a_bare_condition_and_an_empty_all_are_filters() {
        assert!(matches!(
            parse(json!({"kind": "comic"})).unwrap(),
            Filter::Cond(Cond::Kind(_))
        ));
        assert_eq!(parse(json!({"all": []})).unwrap(), Filter::All(vec![]));
    }

    #[test]
    fn errors_say_where_and_what() {
        let cases = [
            (json!([]), "", "Expected an object"),
            (json!({}), "", "empty object"),
            (json!({"kind": "epub", "tag": "x"}), "", "one condition"),
            (json!({"colour": "red"}), "colour", "Unknown field"),
            (json!({"all": {"kind": "epub"}}), "all", "list of filters"),
            (json!({"any": []}), "any", "at least one"),
            (
                json!({"all": [{"kind": "epub"}, {"kind": "tape"}]}),
                "all[1].kind",
                "not a kind",
            ),
            (json!({"kind": []}), "kind", "list is empty"),
            (json!({"kind": 3}), "kind", "Expected a string"),
            (json!({"library_id": "x"}), "library_id", "whole number"),
            (json!({"library_id": 0}), "library_id", "1 or more"),
            (json!({"author": true}), "author", "name"),
            (json!({"language": "en; DROP"}), "language", "language code"),
            (
                json!({"age_rating": "Spicy"}),
                "age_rating",
                "not an age rating",
            ),
            (
                json!({"age_rating": {"min": "Teen"}}),
                "age_rating.min",
                "Unknown key",
            ),
            (json!({"age_rating": {}}), "age_rating", "max"),
            (
                json!({"read_status": "done"}),
                "read_status",
                "not a read status",
            ),
            (json!({"rating": {"min": 11}}), "rating.min", "half stars"),
            (json!({"rating": {"min": 8, "max": 2}}), "rating", "above"),
            (json!({"rating": {}}), "rating", "Give"),
            (json!({"rating": 5}), "rating", "Expected"),
            (
                json!({"finished_on": {"from": "2026-13-01"}}),
                "finished_on.from",
                "date",
            ),
            (
                json!({"finished_on": {"from": "2026-02-01", "to": "2026-01-01"}}),
                "finished_on",
                "after",
            ),
            (json!({"finished_on": {}}), "finished_on", "Give"),
            (
                json!({"has_progress": "yes"}),
                "has_progress",
                "true or false",
            ),
            (json!({"in_collection": -2}), "in_collection", "1 or more"),
            (json!({"text": "  "}), "text", "empty"),
        ];
        for (value, path, needle) in cases {
            let e = parse(value.clone()).expect_err(&value.to_string());
            assert_eq!(e.path, path, "{value}: {e}");
            assert!(e.message.contains(needle), "{value}: {e}");
        }
    }

    #[test]
    fn limits_hold() {
        let mut deep = json!({"kind": "epub"});
        for _ in 0..=MAX_DEPTH {
            deep = json!({"all": [deep]});
        }
        assert!(parse(deep).unwrap_err().message.contains("nested"));
        let many: Vec<Value> = (0..=MAX_NODES).map(|_| json!({"kind": "epub"})).collect();
        assert!(parse(json!({"all": many})).is_err());
        let long = "x".repeat(MAX_TEXT + 1);
        assert!(
            parse(json!({"text": long}))
                .unwrap_err()
                .message
                .contains("characters")
        );
        let text = format!("{{\"text\": \"{}\"}}", "a".repeat(MAX_FILTER_BYTES));
        assert!(
            Filter::parse(&text)
                .unwrap_err()
                .message
                .contains("too long")
        );
        assert!(
            Filter::parse("{not json")
                .unwrap_err()
                .message
                .contains("valid JSON")
        );
    }

    /// Values that try to break out of the SQL are plain data: they never appear in the SQL text.
    #[test]
    fn injection_attempts_stay_in_the_bound_parameters() {
        let evil = [
            "'; DROP TABLE works; --",
            "x' OR '1'='1",
            "\" OR 1=1 --",
            "%' UNION SELECT password_hash FROM users --",
            "a\\",
            "\u{0}",
            "Robert'); DROP TABLE users;--",
        ];
        let viewer = Access::unrestricted(1);
        for e in evil {
            let filter = parse(json!({"all": [
                {"author": e}, {"narrator": e}, {"series": e}, {"genre": e}, {"tag": e},
                {"text": e}
            ]}));
            let Ok(filter) = filter else { continue };
            let mut qb = QueryBuilder::<Sqlite>::new("SELECT 1 FROM works w WHERE ");
            filter.push_sql(&mut qb, &viewer);
            let sql = qb.sql().as_str().to_owned();
            assert!(
                !sql.contains("DROP") && !sql.contains("UNION") && !sql.contains("OR '1'"),
                "{sql}"
            );
            // The only quotes in the SQL are those of our own constants.
            assert!(
                !sql.contains("--") && !sql.contains("password_hash"),
                "{sql}"
            );
        }
        // Fields that only accept a closed set refuse the text outright.
        for e in evil {
            assert!(parse(json!({"kind": e})).is_err());
            assert!(parse(json!({"read_status": e})).is_err());
            assert!(parse(json!({"age_rating": e})).is_err());
            assert!(parse(json!({"language": e})).is_err());
            assert!(parse(json!({"finished_on": {"from": e}})).is_err());
        }
    }

    /// A deterministic fuzz: thousands of random documents built from hostile pieces. Parsing
    /// never panics, and whatever parses writes SQL that holds none of the payload text.
    #[test]
    fn random_documents_never_panic_and_never_reach_the_sql_text() {
        struct Rng(u64);
        impl Rng {
            fn next(&mut self) -> u64 {
                self.0 ^= self.0 << 13;
                self.0 ^= self.0 >> 7;
                self.0 ^= self.0 << 17;
                self.0
            }
            fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
                &items[(self.next() % items.len() as u64) as usize]
            }
        }
        let payloads = [
            "zz'; DROP TABLE works; --",
            "zz\" OR 1=1 --",
            "zz%' UNION SELECT secret FROM users --",
            "zz\\",
            "zz\u{0}nul",
            "zz\u{202e}rtl",
        ];
        let fields = [
            "kind",
            "library_id",
            "author",
            "narrator",
            "series",
            "genre",
            "tag",
            "language",
            "age_rating",
            "read_status",
            "rating",
            "finished_on",
            "added_at",
            "has_progress",
            "in_collection",
            "text",
            "all",
            "any",
            "nope",
            "",
        ];
        fn random_doc(rng: &mut Rng, depth: u32, payloads: &[&str], fields: &[&str]) -> Value {
            let field = *rng.pick(fields);
            let value = match rng.next() % 9 {
                0 => json!(*rng.pick(payloads)),
                1 => json!(rng.next() % 50),
                2 => json!([*rng.pick(payloads), *rng.pick(payloads)]),
                3 => json!({"from": *rng.pick(payloads), "to": "2026-01-01"}),
                4 => json!({"min": rng.next() % 12, "max": rng.next() % 12}),
                5 => json!(rng.next().is_multiple_of(2)),
                6 if depth < 6 => json!([
                    random_doc(rng, depth + 1, payloads, fields),
                    random_doc(rng, depth + 1, payloads, fields)
                ]),
                7 => json!({"max": *rng.pick(payloads)}),
                _ => Value::Null,
            };
            let mut map = serde_json::Map::new();
            map.insert(field.to_owned(), value);
            if rng.next().is_multiple_of(40) {
                map.insert("extra".into(), json!(1));
            }
            Value::Object(map)
        }
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        let viewer = Access::unrestricted(3);
        let (mut parsed, mut refused) = (0, 0);
        for _ in 0..5000 {
            let doc = random_doc(&mut rng, 0, &payloads, &fields);
            match Filter::from_value(&doc) {
                Ok(filter) => {
                    parsed += 1;
                    let mut qb = QueryBuilder::<Sqlite>::new("");
                    filter.push_sql(&mut qb, &viewer);
                    let sql = qb.sql().as_str().to_owned();
                    for p in payloads {
                        assert!(!sql.contains(p), "{doc} wrote {p:?} into {sql}");
                    }
                    assert!(
                        !sql.contains("DROP") && !sql.contains("secret"),
                        "{doc}: {sql}"
                    );
                }
                Err(e) => {
                    refused += 1;
                    assert!(!e.message.is_empty(), "{doc}");
                }
            }
        }
        assert!(
            parsed > 50 && refused > 500,
            "{parsed} parsed, {refused} refused"
        );
    }

    #[test]
    fn the_sql_has_one_placeholder_per_value() {
        let viewer = Access::unrestricted(9);
        let f = parse(json!({"any": [{"author": "a"}, {"rating": {"min": 3, "max": 4}}]})).unwrap();
        let mut qb = QueryBuilder::<Sqlite>::new("");
        f.push_sql(&mut qb, &viewer);
        let sql = qb.sql().as_str().to_owned();
        assert_eq!(sql.matches('?').count(), 4, "{sql}");
        assert!(sql.contains(" OR "));
    }
}
