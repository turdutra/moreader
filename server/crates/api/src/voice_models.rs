//! The voice models of "Follow the voice" (ADR 0040, level 2), installed by an admin.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use serde::Serialize;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::session::AdminUser;
use crate::state::AppState;

/// A voice model of the catalogue.
#[derive(Debug, Serialize, ToSchema)]
pub struct VoiceModel {
    /// The language it hears (`en`, `pt`).
    pub language: String,
    pub name: String,
    pub licence: String,
    pub licence_url: String,
    /// Where it comes from; the model card names its authors.
    pub source_url: String,
    /// Bytes of the download.
    pub size: u64,
    pub installed: bool,
    pub installing: bool,
    /// 0 to 1 while installing.
    #[schema(required = true)]
    pub progress: Option<f64>,
    /// Why the last install failed.
    #[schema(required = true)]
    pub error: Option<String>,
}

/// The voice models, installed or not.
#[utoipa::path(
    get, path = "/api/v1/voice-models", operation_id = "list_voice_models", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<VoiceModel>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(_state): State<AppState>,
    _user: AdminUser,
) -> Result<Json<Vec<VoiceModel>>, ApiError> {
    Ok(Json(Vec::new()))
}

/// Download and install the model of a language.
#[utoipa::path(
    post, path = "/api/v1/voice-models/{language}", operation_id = "install_voice_model", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("language" = String, Path, description = "Language code of a model in the list")),
    responses(
        (status = 202, description = "Being installed"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such model", body = ErrorBody),
        (status = 409, description = "Another install is running (`install_running`)", body = ErrorBody),
    )
)]
pub(crate) async fn install(
    State(_state): State<AppState>,
    _user: AdminUser,
    ApiPath(_language): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_found("No voice model for this language."))
}

/// Remove an installed model, or stop its install.
#[utoipa::path(
    delete, path = "/api/v1/voice-models/{language}", operation_id = "remove_voice_model", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("language" = String, Path, description = "Language code of a model in the list")),
    responses(
        (status = 204, description = "Removed, or the install stopped"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 404, description = "Not an admin, or no such model", body = ErrorBody),
    )
)]
pub(crate) async fn remove(
    State(_state): State<AppState>,
    _user: AdminUser,
    ApiPath(_language): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    Err(ApiError::not_found("No voice model for this language."))
}
