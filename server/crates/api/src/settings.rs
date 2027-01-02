//! The settings of your account, which follow you to every device (ADR 0025):
//! `GET/PATCH /api/v1/me/settings`. They are also in every answer of `GET /api/v1/me/changes`.
//! Only your own: no route takes a user id.

use axum::Json;
use axum::extract::State;
use db::access::Access;
use db::settings::{self, Patch, Settings};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};
use crate::works::ItemKind;

/// The most values one group of the default filter holds.
const MAX_FILTER_VALUES: usize = 100;
/// The longest value of the default filter.
const MAX_FILTER_VALUE_CHARS: usize = 40;
/// The longest tag: as long as a book's tag can be.
const MAX_TAG_CHARS: usize = 60;

/// A reading status of the Library's filter. "Not started" is `unread` and `want`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FilterStatus {
    Unread,
    Want,
    Reading,
    Finished,
    Abandoned,
}

/// The default filter of the Library (ADR 0026). Within a group any value matches, between
/// groups all must. An empty group does not filter. Values that no longer mean anything to you
/// (a genre that is gone, a library you lost) are left out of the answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct LibraryFilter {
    #[serde(default)]
    pub formats: Vec<ItemKind>,
    /// Genre slugs.
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub statuses: Vec<FilterStatus>,
    /// Library ids.
    #[serde(default)]
    pub libraries: Vec<i64>,
    /// Language codes (`en`).
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default)]
    pub show_hidden: bool,
    /// Only for who may identify books; false for everyone else.
    #[serde(default)]
    pub needs_review: bool,
    /// Folder ids (your own or shared normal folders). Always in the answers of a server that has
    /// shelves; a `PATCH` without it keeps what is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub shelves: Option<Vec<i64>>,
    /// As `shelves`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub tags: Option<Vec<String>>,
}

impl LibraryFilter {
    /// Check the sizes and drop repeats.
    fn checked(mut self) -> Result<Self, ApiError> {
        let too_big = self.formats.len() > MAX_FILTER_VALUES
            || self.statuses.len() > MAX_FILTER_VALUES
            || self.libraries.len() > MAX_FILTER_VALUES
            || [&self.genres, &self.languages].iter().any(|list| {
                list.len() > MAX_FILTER_VALUES
                    || list
                        .iter()
                        .any(|v| v.chars().count() > MAX_FILTER_VALUE_CHARS)
            });
        let too_big = too_big
            || self
                .shelves
                .as_ref()
                .is_some_and(|l| l.len() > MAX_FILTER_VALUES)
            || self.tags.as_ref().is_some_and(|l| {
                l.len() > MAX_FILTER_VALUES || l.iter().any(|v| v.chars().count() > MAX_TAG_CHARS)
            });
        if too_big {
            return Err(ApiError::bad_request(
                "invalid_request",
                "The default filter is too large.",
            ));
        }
        for code in &self.languages {
            if code.is_empty()
                || !code
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            {
                return Err(ApiError::bad_request(
                    "invalid_request",
                    "A language is given by its code, such as en or pt.",
                ));
            }
        }
        fn unique<T: PartialEq + Clone>(list: &mut Vec<T>) {
            let mut seen: Vec<T> = Vec::with_capacity(list.len());
            list.retain(|v| {
                let new = !seen.contains(v);
                if new {
                    seen.push(v.clone());
                }
                new
            });
        }
        unique(&mut self.formats);
        unique(&mut self.genres);
        unique(&mut self.statuses);
        unique(&mut self.libraries);
        unique(&mut self.languages);
        self.shelves.iter_mut().for_each(unique);
        self.tags.iter_mut().for_each(unique);
        Ok(self)
    }

    /// What of the stored filter applies to this viewer now.
    fn for_viewer(mut self, access: &Access, existing: &[i64], shelves: Vec<i64>) -> Self {
        self.shelves = Some(shelves);
        self.tags.get_or_insert_default();
        self.genres.retain(|g| domain::genre::is_genre(g));
        self.libraries
            .retain(|id| existing.contains(id) && access.can_use_library(*id));
        self.needs_review &= access.may_identify();
        self
    }
}

/// The most dictionary languages an account can ask for.
const MAX_DICTIONARIES: usize = 64;

/// The language of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub enum UiLanguage {
    /// Follow the browser or the phone.
    #[serde(rename = "system")]
    System,
    #[serde(rename = "en")]
    En,
    #[serde(rename = "pt-BR")]
    PtBr,
}

impl UiLanguage {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::En => "en",
            Self::PtBr => "pt-BR",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [Self::System, Self::En, Self::PtBr]
            .into_iter()
            .find(|v| v.as_str() == value)
    }
}

/// Light or dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    /// Follow the browser or the phone.
    System,
    Light,
    Dark,
}

impl Appearance {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        [Self::System, Self::Light, Self::Dark]
            .into_iter()
            .find(|v| v.as_str() == value)
    }
}

/// Your account's settings. A `null` language, appearance or translation language was never
/// chosen: each device then keeps what it does on its own.
#[derive(Debug, Serialize, ToSchema)]
pub struct AccountSettings {
    pub ui_language: Option<UiLanguage>,
    pub appearance: Option<Appearance>,
    /// The language to translate into, as a language code (`pt`).
    pub translation_target: Option<String>,
    /// The languages whose dictionaries you want on your devices.
    pub dictionaries: Vec<String>,
    /// False until the first-login setup was finished or skipped.
    pub setup_done: bool,
    /// The default filter of the Library; null: none.
    pub library_filter: Option<LibraryFilter>,
    /// The default sort of the Library, as `sort` of `GET /api/v1/works`; null: by title.
    pub library_sort: Option<String>,
    /// Keep the words that are looked up (on by default). Always sent; optional here because
    /// older servers do not have it.
    #[schema(required = false)]
    pub keep_words: bool,
}

impl AccountSettings {
    /// The stored settings as this viewer gets them.
    pub(crate) async fn of(db: &db::Db, s: Settings, access: &Access) -> Result<Self, ApiError> {
        let existing: Vec<i64> = match &s.library_filter {
            Some(_) => db::libraries::list(db)
                .await?
                .into_iter()
                .map(|l| l.id)
                .collect(),
            None => Vec::new(),
        };
        let library_filter = match s
            .library_filter
            .as_deref()
            .and_then(|json| serde_json::from_str::<LibraryFilter>(json).ok())
        {
            Some(f) => {
                let wanted = f.shelves.as_deref().unwrap_or_default();
                let shelves = db::collections::usable(db, access.user_id, wanted).await?;
                Some(f.for_viewer(access, &existing, shelves))
            }
            None => None,
        };
        Ok(Self {
            library_sort: s
                .library_sort
                .filter(|sort| db::works::Sort::parse(sort).is_ok()),
            library_filter,
            ui_language: s.ui_language.as_deref().and_then(UiLanguage::parse),
            appearance: s.appearance.as_deref().and_then(Appearance::parse),
            translation_target: s.translation_target,
            dictionaries: s.dictionaries,
            setup_done: s.setup_done,
            keep_words: s.keep_words,
        })
    }
}

/// What `PATCH /api/v1/me/settings` takes: only the fields that are sent change.
#[derive(Debug, Deserialize, ToSchema)]
pub struct UpdateSettingsRequest {
    #[serde(default)]
    pub ui_language: Option<UiLanguage>,
    #[serde(default)]
    pub appearance: Option<Appearance>,
    /// A language code (`pt`, `zh-yue`); `null` forgets the choice.
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub translation_target: Option<Option<String>>,
    /// The whole list, at most 64 language codes.
    #[serde(default)]
    pub dictionaries: Option<Vec<String>>,
    #[serde(default)]
    pub setup_done: Option<bool>,
    /// The whole default filter of the Library; `null` removes it. `shelves` and `tags` alone
    /// stay as stored when they are left out (clients from before them), and go with `[]`.
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<LibraryFilter>)]
    pub library_filter: Option<Option<LibraryFilter>>,
    /// A works sort (`title`, `author`, `-added`, ...); `null` removes the default.
    #[serde(default, deserialize_with = "crate::reviews::double_option")]
    #[schema(value_type = Option<String>)]
    pub library_sort: Option<Option<String>>,
    /// Keep the words that are looked up.
    #[serde(default)]
    pub keep_words: Option<bool>,
}

fn language_code(code: &str) -> Result<(), ApiError> {
    if dictionary::valid_lang(code) {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "invalid_request",
            "A language is given by its code, such as en or pt.",
        ))
    }
}

/// Your settings.
#[utoipa::path(
    get, path = "/api/v1/me/settings", operation_id = "get_my_settings", tag = "settings",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = AccountSettings),
        (status = 401, description = "Not signed in", body = ErrorBody),
    )
)]
pub(crate) async fn get(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<AccountSettings>, ApiError> {
    let stored = settings::get(&state.db, user.id).await?;
    Ok(Json(
        AccountSettings::of(&state.db, stored, &user.access).await?,
    ))
}

/// Change some of your settings. Answers with all of them.
#[utoipa::path(
    patch, path = "/api/v1/me/settings", operation_id = "update_my_settings", tag = "settings",
    security(("bearer" = []), ("cookie" = [])),
    request_body = UpdateSettingsRequest,
    responses(
        (status = 200, body = AccountSettings),
        (status = 400, description = "A bad language code or too many dictionaries (`invalid_request`)", body = ErrorBody),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "CSRF header missing (`csrf`)", body = ErrorBody),
        (status = 422, description = "Unknown language or appearance (`invalid_request`)", body = ErrorBody),
    )
)]
pub(crate) async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    ApiJson(req): ApiJson<UpdateSettingsRequest>,
) -> Result<Json<AccountSettings>, ApiError> {
    if let Some(Some(code)) = &req.translation_target {
        language_code(code)?;
    }
    let dictionaries = match req.dictionaries {
        None => None,
        Some(codes) => {
            if codes.len() > MAX_DICTIONARIES {
                return Err(ApiError::bad_request(
                    "invalid_request",
                    format!("At most {MAX_DICTIONARIES} dictionaries."),
                ));
            }
            let mut unique: Vec<String> = Vec::with_capacity(codes.len());
            for code in codes {
                language_code(&code)?;
                if !unique.contains(&code) {
                    unique.push(code);
                }
            }
            Some(unique)
        }
    };
    if let Some(Some(sort)) = &req.library_sort {
        db::works::Sort::parse(sort).map_err(|m| ApiError::bad_request("invalid_sort", m))?;
    }
    let patch = Patch {
        ui_language: req.ui_language.map(|v| v.as_str().to_owned()),
        appearance: req.appearance.map(|v| v.as_str().to_owned()),
        translation_target: req.translation_target,
        dictionaries,
        setup_done: req.setup_done,
        library_sort: req.library_sort,
        keep_words: req.keep_words,
        library_filter: match req.library_filter {
            None => None,
            Some(None) => Some(None),
            Some(Some(filter)) => Some(Some(
                serde_json::to_string(&filter.checked()?)
                    .map_err(|e| ApiError::internal(e.to_string()))?,
            )),
        },
    };
    let saved = settings::update(&state.db, user.id, patch, unix_now()).await?;
    Ok(Json(
        AccountSettings::of(&state.db, saved, &user.access).await?,
    ))
}
