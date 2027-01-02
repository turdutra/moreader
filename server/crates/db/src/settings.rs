//! The settings of an account (ADR 0025): language, appearance, translation language, wanted
//! dictionaries and whether the first-login setup is done. A user without a row has the defaults
//! (nothing chosen, setup not done). The values are checked by the caller (`api`); the table only
//! refuses values outside its fixed sets.

use sqlx::FromRow;

use crate::{Db, Result};

/// The settings of one account. `None` means "never chosen".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub ui_language: Option<String>,
    pub appearance: Option<String>,
    pub translation_target: Option<String>,
    /// Dictionary language codes, in the order they were given.
    pub dictionaries: Vec<String>,
    pub setup_done: bool,
    /// The Library's default filter as JSON (ADR 0026), checked by the caller.
    pub library_filter: Option<String>,
    /// The Library's default sort, as `GET /api/v1/works` takes it.
    pub library_sort: Option<String>,
    /// Keep the words that are looked up (ADR 0039 slice 7).
    pub keep_words: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            ui_language: None,
            appearance: None,
            translation_target: None,
            dictionaries: Vec::new(),
            setup_done: false,
            library_filter: None,
            library_sort: None,
            keep_words: true,
        }
    }
}

/// What to change: `None` leaves a value as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Patch {
    pub ui_language: Option<String>,
    pub appearance: Option<String>,
    /// `Some(None)` forgets the choice.
    pub translation_target: Option<Option<String>>,
    pub dictionaries: Option<Vec<String>>,
    pub setup_done: Option<bool>,
    /// `Some(None)` removes the default.
    pub library_filter: Option<Option<String>>,
    /// `Some(None)` removes the default.
    pub library_sort: Option<Option<String>>,
    pub keep_words: Option<bool>,
}

#[derive(FromRow)]
struct Row {
    ui_language: Option<String>,
    appearance: Option<String>,
    translation_target: Option<String>,
    dictionaries: String,
    setup_done: bool,
    library_filter: Option<String>,
    library_sort: Option<String>,
    keep_words: bool,
}

impl From<Row> for Settings {
    fn from(r: Row) -> Self {
        Self {
            ui_language: r.ui_language,
            appearance: r.appearance,
            translation_target: r.translation_target,
            // Only this module writes the column; an unreadable value counts as an empty list.
            dictionaries: serde_json::from_str(&r.dictionaries).unwrap_or_default(),
            setup_done: r.setup_done,
            library_filter: r.library_filter,
            library_sort: r.library_sort,
            keep_words: r.keep_words,
        }
    }
}

/// The groups of the default filter that clients from before ADR 0036 do not send.
const NEWER_GROUPS: [&str; 2] = ["shelves", "tags"];

/// `new` with the [`NEWER_GROUPS`] it does not mention taken from the stored filter, so that saving
/// from an old client does not drop them. An empty list says to drop one.
fn keep_newer_groups(stored: Option<&str>, new: String) -> String {
    use serde_json::{Map, Value};
    let object = |text: &str| serde_json::from_str::<Map<String, Value>>(text).ok();
    let (Some(stored), Some(mut filter)) = (stored.and_then(object), object(&new)) else {
        return new;
    };
    for group in NEWER_GROUPS {
        if let Some(value) = stored.get(group)
            && !filter.contains_key(group)
        {
            filter.insert(group.to_owned(), value.clone());
        }
    }
    Value::Object(filter).to_string()
}

const SELECT: &str = "SELECT ui_language, appearance, translation_target, dictionaries, setup_done,
     library_filter, library_sort, keep_words FROM user_settings WHERE user_id = ?";

/// The settings of a user.
pub async fn get(db: &Db, user_id: i64) -> Result<Settings> {
    let row: Option<Row> = sqlx::query_as(SELECT)
        .bind(user_id)
        .fetch_optional(db.pool())
        .await?;
    Ok(row.map(Settings::from).unwrap_or_default())
}

/// Change some settings of a user and return all of them.
pub async fn update(db: &Db, user_id: i64, patch: Patch, now: i64) -> Result<Settings> {
    // IMMEDIATE: two devices saving different values at once must not overwrite each other.
    let mut tx = db.pool().begin_with("BEGIN IMMEDIATE").await?;
    let row: Option<Row> = sqlx::query_as(SELECT)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await?;
    let mut s = row.map(Settings::from).unwrap_or_default();
    if let Some(v) = patch.ui_language {
        s.ui_language = Some(v);
    }
    if let Some(v) = patch.appearance {
        s.appearance = Some(v);
    }
    if let Some(v) = patch.translation_target {
        s.translation_target = v;
    }
    if let Some(v) = patch.dictionaries {
        s.dictionaries = v;
    }
    if let Some(v) = patch.setup_done {
        s.setup_done = v;
    }
    if let Some(v) = patch.library_filter {
        s.library_filter = v.map(|new| keep_newer_groups(s.library_filter.as_deref(), new));
    }
    if let Some(v) = patch.library_sort {
        s.library_sort = v;
    }
    if let Some(v) = patch.keep_words {
        s.keep_words = v;
    }
    let dictionaries = serde_json::to_string(&s.dictionaries).unwrap_or_else(|_| "[]".to_owned());
    sqlx::query(
        "INSERT INTO user_settings (user_id, ui_language, appearance, translation_target,
             dictionaries, setup_done, updated_at, library_filter,
             library_sort, keep_words)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET
             ui_language = excluded.ui_language,
             appearance = excluded.appearance,
             translation_target = excluded.translation_target,
             dictionaries = excluded.dictionaries,
             setup_done = excluded.setup_done,
             updated_at = excluded.updated_at,
             library_filter = excluded.library_filter,
             library_sort = excluded.library_sort,
             keep_words = excluded.keep_words",
    )
    .bind(user_id)
    .bind(&s.ui_language)
    .bind(&s.appearance)
    .bind(&s.translation_target)
    .bind(dictionaries)
    .bind(s.setup_done)
    .bind(now)
    .bind(&s.library_filter)
    .bind(&s.library_sort)
    .bind(s.keep_words)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(s)
}
