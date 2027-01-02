//! Who may see what (ADR 0014, "Access control"): the **one** place that decides it.
//!
//! An admin sets, per user, which libraries they may use (`users.library_access` and
//! `user_libraries`) and an age-rating limit (`users.max_age_rating`, `users.allow_unrated`).
//! Every query that returns works, items, files, covers, pages, progress, reviews, stats, feeds
//! or folder contents is built with the fragments of [`Access`], never with its own idea of
//! visibility, and every route that takes an id of a work, item, file or series asks
//! [`Access::can_access_work`] (and friends) first and answers 404 when it is `false`: an id the
//! user may not see looks exactly like an id that does not exist.
//!
//! # The rules
//! - **Admins** see everything.
//! - **Libraries**: with `library_access = 'some'` a user sees an *item* only if it is in one of
//!   their libraries, and a *work* only if at least one of its items is. A work with items in
//!   several libraries shows only the items of the libraries the user may use. A work without
//!   items is invisible to such a user.
//! - **Age rating**: `works.age_rating` holds a name of [`AGE_SCALE`], written by
//!   [`domain::age::for_storage`] (scan, ingest and the startup backfill map `R18 +`, `18+`,
//!   `Mature (17+)`, `M`, ... onto it). With a limit set, a work is visible if its rating is on the
//!   scale at or below the limit, or if it is **unrated** (`NULL`, blank or `Unknown`-like) and
//!   `allow_unrated` is on. Any other text (a spelling the normaliser cannot read) is *restricted*:
//!   it never passes a limit, whatever `allow_unrated` says. An item inherits the rating of its
//!   work. When an admin first sets a limit, `allow_unrated` defaults to off.
//!
//! # Gone works (ADR 0023)
//! A work whose last file was purged, but that somebody has a read, review or clipping of, stays
//! (`works.gone_at`). It is in **no catalogue**, for admins neither: [`Access::work_cond`] leaves
//! it out. Only who keeps something on it sees it, and only through queries about their own
//! reads, reviews and clippings, which use [`Access::own_work_cond`] (or `kept_row_cond`, when
//! the row at hand is what they keep). The library and age rules still apply,
//! the former to the libraries its files were in.
//!
//! A work that an import made (`works.imported_by`, ADR 0039) never had a file: it is a gone work
//! that only its importer sees, under the age rule alone.
//!
//! # The trash (ADR 0030)
//! A deleted item (`items.trashed_at`) is in no catalogue either, for admins neither:
//! [`Access::item_cond`] and [`Access::work_cond`] leave it out, and a work whose items are all in
//! the trash with it. The trash itself is an admin's page (`db::trash`). To the people who keep
//! something on such a work it looks like a gone work. Queries about what a user did with an item
//! (positions, clippings, statistics), not about the book, use [`Access::kept_item_cond`], which
//! still counts it.
//!
//! # The SQL fragments
//! [`Access::work_cond`], [`Access::item_cond`], [`Access::not_hidden_cond`] and
//! [`Access::shown_cond`] return a boolean
//! SQL expression over a table alias the caller gives (`w` for a `works` row, `i` for an `items`
//! row). They never contain anything a user typed: the library ids are integers read from the
//! database and the rating names are constants of this file, so they are written into the SQL
//! text (which is what lets the same fragment serve queries built with `QueryBuilder` and with
//! `format!`). Unrestricted users get `1`, so the query planner pays nothing. A fragment is meant
//! to be `AND`ed into a `WHERE`; it is never negated.

use crate::users::User;
use crate::{Db, Result};

pub use domain::age::AGE_SCALE;

/// The rank of an age rating text (case, punctuation and many spellings are ignored, see
/// [`domain::age`]), or `None` if it is unrated or cannot be read.
pub fn age_rank(text: &str) -> Option<u8> {
    domain::age::rank(text)
}

/// The name on [`AGE_SCALE`] for a user-supplied limit (`mature 17+` gives `Mature 17+`), or
/// `None` if it is not a rating we know.
pub fn canonical_age_rating(text: &str) -> Option<&'static str> {
    domain::age::canonical(text)
}

/// The lower-case canonical names whose rank is `max_rank` or below (what a stored rating is
/// compared with: it is always canonical or `NULL`, or unreadable text that matches nothing).
pub fn allowed_spellings(max_rank: u8) -> Vec<String> {
    domain::age::allowed_names(max_rank)
}

/// The lower-case canonical names of exactly this rank.
pub fn spellings_of_rank(rank: u8) -> Vec<String> {
    domain::age::names_of_rank(rank)
}

/// Every lower-case name the scale knows.
pub fn known_spellings() -> Vec<String> {
    domain::age::known_names()
}

/// The lower-case texts that mean "unrated" besides `NULL` and the empty string.
pub fn unrated_spellings() -> Vec<String> {
    domain::age::unrated_spellings()
}

/// `'a','b','c'` for a SQL `IN (...)`. The spellings are constants of this file (no quote in
/// them; the test `spellings_are_safe_in_sql` checks it).
fn sql_list(items: &[String]) -> String {
    items
        .iter()
        .map(|s| format!("'{s}'"))
        .collect::<Vec<_>>()
        .join(",")
}

/// A SQL boolean: is the rating column `col` unrated (`NULL`, blank, or an explicit "unknown")?
/// Text that is anything else and not on the scale is *not* unrated.
pub(crate) fn unrated_sql(col: &str) -> String {
    format!(
        "({col} IS NULL OR trim({col}) = '' OR lower(trim({col})) IN ({}))",
        sql_list(&unrated_spellings())
    )
}

/// A SQL boolean: every item of the work `w` is in the trash (ADR 0030; false for a work without
/// items). The subquery does not depend on `w`: SQLite runs it once, over the few trashed items.
pub(crate) fn all_trashed_sql(w: &str) -> String {
    format!("{w}.id IN ({ALL_TRASHED})")
}

const ALL_TRASHED: &str = "SELECT ti.work_id FROM items ti WHERE ti.trashed_at IS NOT NULL \
     AND NOT EXISTS (SELECT 1 FROM items tl WHERE tl.work_id = ti.work_id AND tl.trashed_at IS NULL)";

/// A SQL boolean: the item `i` counts as a format of its book. One in the trash does only while the
/// whole book is there: then it says what the book was.
pub(crate) fn format_sql(i: &str) -> String {
    format!("({i}.trashed_at IS NULL OR {i}.work_id IN ({ALL_TRASHED}))")
}

/// A SQL boolean: to whoever keeps something on the work `w`, its files are gone, for good or in
/// the trash.
pub(crate) fn gone_sql(w: &str) -> String {
    format!("({w}.gone_at IS NOT NULL OR {})", all_trashed_sql(w))
}

/// What one user may see. Load it with [`for_user`] (or [`load`]) once per request and pass it to
/// every query and check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Access {
    /// Whose access this is (hidden works and "mine" in filters use it too).
    pub user_id: i64,
    /// Admins see everything.
    pub admin: bool,
    /// `None`: every library. `Some(ids)`: only these (possibly none).
    pub libraries: Option<Vec<i64>>,
    /// The rank of the age limit, `None` for no limit.
    pub max_age_rank: Option<u8>,
    /// Are works with no usable age rating visible while a limit is set?
    pub allow_unrated: bool,
    /// When an admin last changed what this user may see (unix seconds), if ever.
    pub access_changed_at: Option<i64>,
    /// May this user identify books (ADR 0022)? Ask [`Access::may_identify`], which counts admins.
    pub can_identify: bool,
}

impl Access {
    /// No restriction at all (an ordinary user without limits, or tests).
    pub fn unrestricted(user_id: i64) -> Self {
        Self {
            user_id,
            admin: false,
            libraries: None,
            max_age_rank: None,
            allow_unrated: true,
            access_changed_at: None,
            can_identify: true,
        }
    }

    /// Must a sync feed that was last read with `since` tell the client to start over? True when
    /// an admin changed this user's access at or after `since`: what the feed filtered out since
    /// then (entries that became forbidden) can no longer be told as deletions, so the client has
    /// to drop what it holds and take the full answer. `since = 0` is already a full read.
    pub fn resync_needed(&self, since: i64) -> bool {
        since > 0 && self.access_changed_at.is_some_and(|t| t >= since)
    }

    /// An admin.
    pub fn admin(user_id: i64) -> Self {
        Self {
            admin: true,
            ..Self::unrestricted(user_id)
        }
    }

    /// May the user identify books (ADR 0022): search the providers, apply a candidate and settle
    /// the ones that need review? This is about what they may *change*; which works they may do
    /// it to is decided like everything else (`work_cond` / `can_access_work`).
    pub fn may_identify(&self) -> bool {
        self.admin || self.can_identify
    }

    /// Is an age limit in force? Such a user is offered no book from outside the library (ADR
    /// 0027): nobody says for what age it is.
    pub fn has_age_limit(&self) -> bool {
        !self.admin && self.max_age_rank.is_some()
    }

    /// Does the user see everything (no condition is needed)?
    pub fn is_unrestricted(&self) -> bool {
        self.admin || (self.libraries.is_none() && self.max_age_rank.is_none())
    }

    fn library_list(&self) -> Option<String> {
        if self.admin {
            return None;
        }
        self.libraries
            .as_ref()
            .map(|ids| ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","))
    }

    /// May the user use this library at all?
    pub fn can_use_library(&self, library_id: i64) -> bool {
        self.admin
            || self
                .libraries
                .as_ref()
                .is_none_or(|ids| ids.contains(&library_id))
    }

    /// The age part of the condition, over the text column `col` (e.g. `w.age_rating`), or `None`
    /// without a limit.
    pub(crate) fn age_cond(&self, col: &str) -> Option<String> {
        if self.admin {
            return None;
        }
        let max = self.max_age_rank?;
        let allowed = sql_list(&allowed_spellings(max));
        let mut cond = format!("lower(trim({col})) IN ({allowed})");
        if self.allow_unrated {
            // Only NULL, blank and explicit "unknown" texts. A rating that is not on the scale and
            // not one of those (a spelling nobody anticipated) is restricted, never unrated.
            cond.push_str(&format!(" OR {}", unrated_sql(col)));
        }
        Some(format!("({cond})"))
    }

    /// A boolean SQL expression: is the `works` row aliased `w` in this user's catalogue (they
    /// may see it, and it is not a gone one or in the trash)?
    pub fn work_cond(&self, w: &str) -> String {
        let mut parts = vec![format!(
            "{w}.gone_at IS NULL AND {w}.id NOT IN ({ALL_TRASHED})"
        )];
        if let Some(list) = self.library_list() {
            parts.push(if list.is_empty() {
                "0".to_owned()
            } else {
                format!(
                    "EXISTS (SELECT 1 FROM items ai WHERE ai.work_id = {w}.id \
                     AND ai.trashed_at IS NULL AND ai.library_id IN ({list}))"
                )
            });
        }
        if let Some(age) = self.age_cond(&format!("{w}.age_rating")) {
            parts.push(age);
        }
        format!("({})", parts.join(" AND "))
    }

    /// The user keeps something on the work `w`.
    fn keeps_sql(&self, w: &str) -> String {
        let user = self.user_id;
        let keeps = ["reads", "reviews", "clippings"]
            .map(|table| {
                format!(
                    "EXISTS (SELECT 1 FROM {table} k WHERE k.user_id = {user} \
                     AND k.work_id = {w}.id AND k.deleted_at IS NULL)"
                )
            })
            .join(" OR ");
        format!("({keeps})")
    }

    /// The gone works (`w`), or those in the trash, that satisfy `keeps` and that this user may see.
    fn gone_cond(&self, w: &str, keeps: String) -> String {
        let user = self.user_id;
        // An imported book is its importer's alone, for admins too.
        let mine = format!("({w}.imported_by IS NULL OR {w}.imported_by = {user})");
        let mut parts = vec![gone_sql(w), keeps, mine];
        if let Some(list) = self.library_list() {
            // It never had a file, so no library restriction applies to it: it shows only what
            // its importer uploaded.
            let libraries = if list.is_empty() {
                "0".to_owned()
            } else {
                format!(
                    "EXISTS (SELECT 1 FROM gone_work_libraries gl WHERE gl.work_id = {w}.id \
                     AND gl.library_id IN ({list})) \
                     OR EXISTS (SELECT 1 FROM items gi WHERE gi.work_id = {w}.id \
                     AND gi.library_id IN ({list}))"
                )
            };
            parts.push(format!("({w}.imported_by IS {user} OR {libraries})"));
        }
        if let Some(age) = self.age_cond(&format!("{w}.age_rating")) {
            parts.push(age);
        }
        format!("({})", parts.join(" AND "))
    }

    /// For queries about the user's **own** reads, reviews and clippings, never for a
    /// catalogue: the works of [`Self::work_cond`], and the gone ones they keep something on.
    pub fn own_work_cond(&self, w: &str) -> String {
        let gone = self.gone_cond(w, self.keeps_sql(w));
        format!("({} OR {gone})", self.work_cond(w))
    }

    /// Of the reads, reviews or clippings of this user (the rows aliased `k`), those whose work
    /// they may see: [`Self::own_work_cond`] where that they keep something on it is settled, by the
    /// row itself. For a user without limits so is the rest: the work is in the catalogue, gone, or
    /// in the trash, and `works` is not looked at.
    ///
    /// In the changes feed the rows may be deleted ones: they count, so that the deletion reaches
    /// offline devices.
    pub(crate) fn kept_row_cond(&self, k: &str) -> String {
        if self.is_unrestricted() {
            return "1".to_owned();
        }
        let gone = self.gone_cond("kw", "1".to_owned());
        format!(
            "EXISTS (SELECT 1 FROM works kw WHERE kw.id = {k}.work_id AND ({} OR {gone}))",
            self.work_cond("kw")
        )
    }

    /// A boolean SQL expression: may the user use the library whose id is in the column `col`?
    /// For rows that remember the library of a file that is gone.
    pub(crate) fn library_cond(&self, col: &str) -> String {
        match self.library_list() {
            None => "1".to_owned(),
            Some(list) if list.is_empty() => "0".to_owned(),
            Some(list) => format!("{col} IN ({list})"),
        }
    }

    /// A boolean SQL expression: is the `items` row aliased `i` visible (it is not in the trash,
    /// its library is allowed and its work's age rating passes)?
    pub fn item_cond(&self, i: &str) -> String {
        let live = format!("{i}.trashed_at IS NULL");
        match self.kept_item_cond(i).as_str() {
            "1" => live,
            cond => format!("({live} AND {cond})"),
        }
    }

    /// [`Self::item_cond`] for the items of a work that the same query holds to
    /// [`Self::work_cond`]: the age rating is the work's, so it is not looked up again.
    pub(crate) fn item_of_visible_work_cond(&self, i: &str) -> String {
        format!(
            "({i}.trashed_at IS NULL AND {})",
            self.library_cond(&format!("{i}.library_id"))
        )
    }

    /// [`Self::item_cond`] for what the user did with an item (positions, clippings, listening):
    /// one in the trash counts, since that is still theirs. Never for a catalogue, nor to open
    /// the item.
    pub(crate) fn kept_item_cond(&self, i: &str) -> String {
        let mut parts = Vec::new();
        if let Some(list) = self.library_list() {
            parts.push(if list.is_empty() {
                "0".to_owned()
            } else {
                format!("{i}.library_id IN ({list})")
            });
        }
        if let Some(age) = self.age_cond("aw.age_rating") {
            parts.push(format!(
                "EXISTS (SELECT 1 FROM works aw WHERE aw.id = {i}.work_id AND {age})"
            ));
        }
        if parts.is_empty() {
            "1".to_owned()
        } else {
            format!("({})", parts.join(" AND "))
        }
    }

    /// A boolean SQL expression: the work aliased `w` is not hidden by this user (ADR 0014:
    /// hiding is a convenience, not a security boundary).
    pub fn not_hidden_cond(&self, w: &str) -> String {
        // A list that does not depend on `w`: SQLite makes it once, not once per work.
        format!(
            "({w}.id NOT IN (SELECT hw.work_id FROM hidden_works hw WHERE hw.user_id = {} \
             AND hw.deleted_at IS NULL))",
            self.user_id
        )
    }

    /// The opposite of [`Self::not_hidden_cond`]: the user hid the work aliased `w`.
    pub(crate) fn hidden_cond(&self, w: &str) -> String {
        format!(
            "{w}.id IN (SELECT hw.work_id FROM hidden_works hw WHERE hw.user_id = {} \
             AND hw.deleted_at IS NULL)",
            self.user_id
        )
    }

    /// A boolean SQL expression: the work aliased `w` is not only in libraries the user chose to
    /// leave out of their view (Settings, "Libraries"). A work with an item they may use in a
    /// library they did not untick stays. Like hiding, this is a convenience and **not** a
    /// security boundary: the work still opens by id.
    pub fn not_in_hidden_library_cond(&self, w: &str) -> String {
        let user = self.user_id;
        // Most users untick nothing, which SQLite finds out once; the rest is asked per work.
        format!(
            "(NOT EXISTS (SELECT 1 FROM user_hidden_libraries WHERE user_id = {user}) OR \
             NOT (EXISTS (SELECT 1 FROM items hi JOIN user_hidden_libraries hl \
             ON hl.library_id = hi.library_id AND hl.user_id = {user} WHERE hi.work_id = {w}.id) \
             AND NOT EXISTS (SELECT 1 FROM items vi WHERE vi.work_id = {w}.id AND {visible} \
             AND vi.library_id NOT IN (SELECT library_id FROM user_hidden_libraries \
             WHERE user_id = {user}))))",
            visible = self.item_cond("vi"),
        )
    }

    /// What lists show by default: neither a hidden work ([`Self::not_hidden_cond`]) nor one that
    /// is only in libraries the user unticked ([`Self::not_in_hidden_library_cond`]).
    pub fn shown_cond(&self, w: &str) -> String {
        format!(
            "({} AND {})",
            self.not_hidden_cond(w),
            self.not_in_hidden_library_cond(w)
        )
    }

    /// Does the work exist and may the user see it?
    pub async fn can_access_work(&self, db: &Db, work_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM works w WHERE w.id = ? AND {})",
            self.work_cond("w")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(work_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// [`Self::can_access_work`] for the routes about the user's own reads, reviews and
    /// clippings ([`Self::own_work_cond`]): a gone work they keep something on counts.
    pub async fn can_access_own_work(&self, db: &Db, work_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM works w WHERE w.id = ? AND {})",
            self.own_work_cond("w")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(work_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// Does the item exist and may the user see it?
    pub async fn can_access_item(&self, db: &Db, item_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM items i WHERE i.id = ? AND {})",
            self.item_cond("i")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(item_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// Does the file exist and may the user see its item?
    pub async fn can_access_file(&self, db: &Db, file_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM item_files f JOIN items i ON i.id = f.item_id
                            WHERE f.id = ? AND {})",
            self.item_cond("i")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(file_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// The file and the folder of its library, if the file exists and the user may see its item
    /// ([`Self::can_access_file`]): one question instead of three, because a book is read in many
    /// small pieces, each with a request of its own.
    pub async fn located_file(&self, db: &Db, file_id: i64) -> Result<Option<LocatedFile>> {
        let sql = format!(
            "SELECT f.*, l.root AS library_root FROM item_files f
             JOIN items i ON i.id = f.item_id JOIN libraries l ON l.id = f.library_id
             WHERE f.id = ? AND {}",
            self.item_cond("i")
        );
        // At most one row: the id is the key.
        let mut found = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(file_id)
            .fetch_all(db.pool())
            .await?;
        Ok(found.pop())
    }

    /// Does the series exist and does it have at least one work the user may see? (Hidden works
    /// count: hiding is not a security boundary.)
    pub async fn can_access_series(&self, db: &Db, series_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM works w WHERE w.series_id = ? AND {})",
            self.work_cond("w")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(series_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// [`Self::can_access_series`] for what the user keeps: also true for a series whose only
    /// visible works are gone books they read, reviewed or clipped.
    pub async fn can_access_own_series(&self, db: &Db, series_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM works w WHERE w.series_id = ? AND {})",
            self.own_work_cond("w")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(series_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// Does the author have at least one visible work?
    pub async fn can_access_author(&self, db: &Db, author_id: i64) -> Result<bool> {
        let sql = format!(
            "SELECT EXISTS (SELECT 1 FROM work_authors wa JOIN works w ON w.id = wa.work_id
                            WHERE wa.author_id = ? AND {})",
            self.work_cond("w")
        );
        let found: bool = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(author_id)
            .fetch_one(db.pool())
            .await?;
        Ok(found)
    }

    /// Of these work ids, the ones that exist and are visible (in the order given, without
    /// repeats).
    pub async fn visible_work_ids(&self, db: &Db, ids: &[i64]) -> Result<Vec<i64>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let json = serde_json::to_string(ids).unwrap_or_else(|_| "[]".to_owned());
        let sql = format!(
            "SELECT w.id FROM works w WHERE w.id IN (SELECT value FROM json_each(?)) AND {}",
            self.work_cond("w")
        );
        let visible: Vec<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
            .bind(json)
            .fetch_all(db.pool())
            .await?;
        let visible: std::collections::HashSet<i64> = visible.into_iter().collect();
        let mut seen = std::collections::HashSet::new();
        Ok(ids
            .iter()
            .copied()
            .filter(|id| visible.contains(id) && seen.insert(*id))
            .collect())
    }
}

/// The libraries an `all`-less user may use.
pub async fn user_library_ids(db: &Db, user_id: i64) -> Result<Vec<i64>> {
    let ids =
        sqlx::query_scalar("SELECT library_id FROM user_libraries WHERE user_id = ? ORDER BY 1")
            .bind(user_id)
            .fetch_all(db.pool())
            .await?;
    Ok(ids)
}

/// Every user's allowed libraries, by user id (for the admin screen).
pub async fn all_user_library_ids(db: &Db) -> Result<std::collections::HashMap<i64, Vec<i64>>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT user_id, library_id FROM user_libraries ORDER BY user_id, library_id",
    )
    .fetch_all(db.pool())
    .await?;
    let mut map: std::collections::HashMap<i64, Vec<i64>> = std::collections::HashMap::new();
    for (user_id, library_id) in rows {
        map.entry(user_id).or_default().push(library_id);
    }
    Ok(map)
}

/// The access of an already loaded user (one more query when they are limited to some libraries).
pub async fn for_user(db: &Db, user: &User) -> Result<Access> {
    let admin = user.role == crate::UserRole::Admin;
    let libraries = if user.library_access == "some" && !admin {
        Some(user_library_ids(db, user.id).await?)
    } else {
        None
    };
    Ok(Access {
        user_id: user.id,
        admin,
        libraries,
        // A limit that cannot be read (only possible if somebody edited the database by hand) is
        // the strictest one, never "no limit".
        max_age_rank: user
            .max_age_rating
            .as_deref()
            .map(|text| age_rank(text).unwrap_or(0)),
        allow_unrated: user.allow_unrated,
        access_changed_at: user.access_changed_at,
        can_identify: user.can_identify,
    })
}

/// A file and where it is, see [`Access::located_file`].
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct LocatedFile {
    #[sqlx(flatten)]
    pub file: crate::items::ItemFile,
    /// The folder of its library.
    pub library_root: String,
}

/// The access of the user with this id, or `None` if there is no such user.
pub async fn load(db: &Db, user_id: i64) -> Result<Option<Access>> {
    match crate::users::find_by_id(db, user_id).await? {
        Some(user) => Ok(Some(for_user(db, &user).await?)),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_scale_is_ordered_and_names_resolve() {
        let ranks: Vec<u8> = AGE_SCALE.iter().map(|(_, r)| *r).collect();
        assert!(ranks.windows(2).all(|w| w[0] <= w[1]), "{ranks:?}");
        assert_eq!(age_rank("teen"), Some(4));
        assert_eq!(age_rank("  MATURE 17+ "), Some(6));
        assert_eq!(age_rank("Everyone 10+"), Some(3));
        assert_eq!(age_rank("Everyone10+"), Some(3));
        assert_eq!(age_rank("Unknown"), None);
        assert_eq!(age_rank("Rating Pending"), None);
        assert_eq!(age_rank(""), None);
        assert_eq!(canonical_age_rating("mature 17+"), Some("Mature 17+"));
        assert_eq!(canonical_age_rating("ma 15+"), Some("MA15+"));
        assert_eq!(canonical_age_rating("g"), Some("G"));
        assert_eq!(canonical_age_rating("nonsense"), None);
    }

    #[test]
    fn spellings_are_safe_in_sql() {
        for s in known_spellings() {
            assert!(
                !s.contains('\'') && !s.contains('"') && !s.contains('\\'),
                "{s}"
            );
        }
    }

    #[test]
    fn unrestricted_users_get_no_condition() {
        // Nothing but "not a gone work" (ADR 0023) and "not in the trash" (ADR 0030), which are in
        // nobody's catalogue.
        let none = format!("(w.gone_at IS NULL AND w.id NOT IN ({ALL_TRASHED}))");
        assert_eq!(Access::unrestricted(1).work_cond("w"), none);
        assert_eq!(
            Access::unrestricted(1).item_cond("i"),
            "i.trashed_at IS NULL"
        );
        assert_eq!(Access::unrestricted(1).kept_item_cond("i"), "1");
        assert_eq!(Access::admin(1).work_cond("w"), none);
        let mut limited_admin = Access::admin(1);
        limited_admin.libraries = Some(vec![]);
        limited_admin.max_age_rank = Some(0);
        assert_eq!(limited_admin.work_cond("w"), none, "admins see everything");
    }

    #[test]
    fn conditions_name_the_given_alias() {
        let a = Access {
            libraries: Some(vec![3, 5]),
            max_age_rank: Some(4),
            allow_unrated: false,
            ..Access::unrestricted(7)
        };
        let w = a.work_cond("x");
        assert!(
            w.contains("ai.work_id = x.id") && w.contains("IN (3,5)"),
            "{w}"
        );
        assert!(w.contains("lower(trim(x.age_rating)) IN ('"), "{w}");
        assert!(
            !w.contains("age_rating IS NULL"),
            "no unrated when not allowed: {w}"
        );
        let i = a.item_cond("it");
        assert!(
            i.contains("it.library_id IN (3,5)") && i.contains("it.work_id"),
            "{i}"
        );
        assert!(
            Access {
                libraries: Some(vec![]),
                ..Access::unrestricted(1)
            }
            .work_cond("w")
                == format!("(w.gone_at IS NULL AND w.id NOT IN ({ALL_TRASHED}) AND 0)")
        );
        assert!(a.not_hidden_cond("x").contains("hw.user_id = 7"));
    }

    /// `kept_row_cond` is a shorter `own_work_cond` for rows that are what the user keeps, and
    /// `item_of_visible_work_cond` a shorter `item_cond` for the items of visible works: over works
    /// in every state and users with every kind of limit they must pick the same rows.
    #[tokio::test]
    async fn the_short_conditions_agree_with_the_full_ones() {
        let db = Db::open_in_memory().await.unwrap();
        for sql in [
            "INSERT INTO users (id, username, password_hash, role) VALUES (1, 'me', '', 'user'), (2, 'other', '', 'user')",
            "INSERT INTO libraries (id, name, root) VALUES (1, 'A', '/a'), (2, 'B', '/b')",
            // Works 1 to 96: every mix of rating (4), state (4) and library (3), twice.
            "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 96)
             INSERT INTO works (id, title, age_rating, gone_at)
             SELECT i, 'w', CASE i % 4 WHEN 0 THEN 'Teen' WHEN 1 THEN 'Adults Only 18+' WHEN 2 THEN 'odd' END,
                 CASE WHEN i / 4 % 4 = 0 THEN 1 END FROM works RIGHT JOIN n",
            // States: 0 gone, 1 there, 2 in the trash, 3 one format in the trash.
            "INSERT INTO items (id, library_id, work_id, kind, root_path, trashed_at)
             SELECT id, 1 + (id / 16 % 3 = 1), id, 'epub', 'e' || id, CASE WHEN id / 4 % 4 = 2 THEN 1 END
             FROM works WHERE gone_at IS NULL
             UNION ALL SELECT id + 100, 1 + (id / 16 % 3 <> 2), id, 'pdf', 'p' || id, 1
             FROM works WHERE id / 4 % 4 = 3",
            "INSERT INTO gone_work_libraries SELECT id, 1 + (id / 16 % 3 = 1) FROM works WHERE id / 4 % 4 = 0",
            "UPDATE works SET gone_at = 1 WHERE id / 4 % 4 = 0",
            "INSERT INTO reads (user_id, work_id, status, deleted_at)
             SELECT 1, id, 'reading', CASE WHEN id % 5 = 0 THEN 1 END FROM works WHERE id % 3 > 0
             UNION ALL SELECT 2, id, 'reading', NULL FROM works",
            "INSERT INTO reviews (user_id, work_id, rating_half_stars, deleted_at)
             SELECT 1, id, 8, CASE WHEN id % 7 = 0 THEN 1 END FROM works WHERE id % 2 = 0",
        ] {
            sqlx::query(sql).execute(db.pool()).await.unwrap();
        }
        let open = Access::unrestricted(1);
        let mut limits = vec![open.clone(), Access::admin(1)];
        for libraries in [None, Some(vec![]), Some(vec![1]), Some(vec![1, 2])] {
            for (max_age_rank, allow_unrated) in [(None, true), (Some(4), true), (Some(4), false)] {
                limits.push(Access {
                    libraries: libraries.clone(),
                    max_age_rank,
                    allow_unrated,
                    ..open.clone()
                });
            }
        }
        let ids = async |sql: String| -> Vec<i64> {
            sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
                .fetch_all(db.pool())
                .await
                .unwrap()
        };
        let mut sizes = std::collections::BTreeSet::new();
        for access in limits {
            for table in ["reads", "reviews"] {
                let kept = async |cond: String| {
                    ids(format!(
                        "SELECT r.work_id FROM {table} r JOIN works w ON w.id = r.work_id
                         WHERE r.user_id = 1 AND r.deleted_at IS NULL AND {cond} ORDER BY 1"
                    ))
                    .await
                };
                let full = kept(access.own_work_cond("w")).await;
                assert_eq!(kept(access.kept_row_cond("r")).await, full, "{access:?}");
                sizes.insert(full.len());
            }
            let items = async |cond: String| {
                ids(format!(
                    "SELECT i.id FROM works w JOIN items i ON i.work_id = w.id
                     WHERE {} AND {cond} ORDER BY 1",
                    access.work_cond("w")
                ))
                .await
            };
            assert_eq!(
                items(access.item_of_visible_work_cond("i")).await,
                items(access.item_cond("i")).await,
                "{access:?}"
            );
        }
        assert!(sizes.len() > 6, "the limits make a difference: {sizes:?}");
    }
}
