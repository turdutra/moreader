//! The settings of your account, which follow you to every device (ADR 0025):
//! `GET/PATCH /api/v1/me/settings`. They are also in every answer of `GET /api/v1/me/changes`.
//! Only your own: no route takes a user id.

use axum::Json;
use axum::extract::State;
use db::settings::{self, Patch, Settings};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::session::AuthUser;
use crate::state::{AppState, unix_now};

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
}

impl From<Settings> for AccountSettings {
    fn from(s: Settings) -> Self {
        Self {
            ui_language: s.ui_language.as_deref().and_then(UiLanguage::parse),
            appearance: s.appearance.as_deref().and_then(Appearance::parse),
            translation_target: s.translation_target,
            dictionaries: s.dictionaries,
            setup_done: s.setup_done,
        }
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
    Ok(Json(settings::get(&state.db, user.id).await?.into()))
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
    let patch = Patch {
        ui_language: req.ui_language.map(|v| v.as_str().to_owned()),
        appearance: req.appearance.map(|v| v.as_str().to_owned()),
        translation_target: req.translation_target,
        dictionaries,
        setup_done: req.setup_done,
    };
    Ok(Json(
        settings::update(&state.db, user.id, patch, unix_now())
            .await?
            .into(),
    ))
}
