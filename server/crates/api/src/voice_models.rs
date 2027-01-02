//! The voice models of "Follow the voice" (ADR 0040, level 2): a fixed catalogue, installed by an
//! admin into `<config>/voice-models/<language>/`, as dictionaries are (ADR 0020). The addresses,
//! sizes and checksums are part of the program; nothing of them comes from a request. A download
//! is written to `.download/` and moved into place when every file of it is the one expected, so
//! that a model is either whole or not there.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use reqwest::{header, redirect};
use serde::Serialize;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use utoipa::ToSchema;

use crate::error::{ApiError, ApiPath, ErrorBody};
use crate::session::AdminUser;
use crate::state::AppState;

/// The folder, in the config folder, of the models.
const DIR: &str = "voice-models";
const DOWNLOAD_DIR: &str = ".download";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest wait for the answer, and then for each piece of it. There is no total timeout.
const STALL_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_REDIRECTS: usize = 5;
/// Left free in the config folder beside the model.
const RESERVE_BYTES: u64 = 512 << 20;

/// One file of a model.
#[derive(Debug, Clone)]
pub struct VoiceFile {
    pub name: &'static str,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

/// A model of the catalogue.
#[derive(Debug, Clone)]
pub struct VoiceSpec {
    pub language: &'static str,
    pub name: &'static str,
    pub licence: &'static str,
    pub licence_url: &'static str,
    pub source_url: String,
    pub files: Vec<VoiceFile>,
}

impl VoiceSpec {
    fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

/// A repository of Hugging Face at a commit, with the size and SHA-256 of its two files
/// (ADR 0040, "Models").
fn pinned(
    language: &'static str,
    name: &'static str,
    repository: &str,
    commit: &str,
    model: (u64, &str),
    vocab: (u64, &str),
) -> VoiceSpec {
    let base = format!("https://huggingface.co/OpenVoiceOS-Model-Exports/{repository}");
    let file = |name: &'static str, (size, sha256): (u64, &str)| VoiceFile {
        name,
        url: format!("{base}/resolve/{commit}/{name}"),
        size,
        sha256: sha256.to_owned(),
    };
    VoiceSpec {
        language,
        name,
        licence: "CC-BY-4.0",
        licence_url: "https://creativecommons.org/licenses/by/4.0/",
        source_url: format!("{base}/tree/{commit}"),
        files: vec![file("model.onnx", model), file("vocab.txt", vocab)],
    }
}

/// The catalogue. **The one list of the models.**
pub fn voice_catalogue() -> Vec<VoiceSpec> {
    vec![
        pinned(
            "en",
            "QuartzNet 15x5, English (weights by NVIDIA)",
            "stt_en_quartznet15x5_onnx",
            "7a983936e91e5b23d0cf08ddedfad1ab0cbcf5cb",
            (
                75_611_329,
                "a8e0a53087cb5deacc90653f186e774906bdee7c54d58f6e0656816f3e571d12",
            ),
            (
                141,
                "030853bf8c7ccc1e0673cd8359ccc7c91ea507d2adab6be7c7789e24013a86aa",
            ),
        ),
        pinned(
            "pt",
            "QuartzNet 15x5, Portuguese of Brazil (weights by dominguesm)",
            "dominguesm-stt_pt_quartznet15x5_ctc_small_onnx",
            "f05e27624aa963455755dcecd0e134ab88b450ce",
            (
                75_607_229,
                "fdfa875c79770d7b552cb60a30942848f6ffbcef6ea4586cf9c49ab160e68639",
            ),
            (
                136,
                "8c5904087fc3543269405843f0c7a16084b7e1148f177f0374e14a4bd08f631d",
            ),
        ),
    ]
}

/// The language a model is of, from a book's language code (`en-GB`, `por`).
pub(crate) fn model_language(code: &str) -> Option<&'static str> {
    match code.split(['-', '_']).next()?.to_ascii_lowercase().as_str() {
        "en" | "eng" => Some("en"),
        "pt" | "por" => Some("pt"),
        _ => None,
    }
}

/// Delete the half downloaded models of an install that a restart stopped. Call it at startup.
pub(crate) fn clean_up(config_dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(config_dir.join(DIR).join(DOWNLOAD_DIR)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[derive(Default)]
struct Install {
    /// `None`: not running.
    cancel: Option<CancellationToken>,
    received: u64,
    error: Option<String>,
}

/// The installs. Cheap to clone.
#[derive(Clone)]
pub(crate) struct VoiceModels {
    catalogue: Arc<Vec<VoiceSpec>>,
    installs: Arc<Mutex<HashMap<&'static str, Install>>>,
}

impl VoiceModels {
    pub fn new(catalogue: Vec<VoiceSpec>) -> Self {
        Self {
            catalogue: Arc::new(catalogue),
            installs: Arc::default(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<&'static str, Install>> {
        self.installs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn spec(&self, language: &str) -> Option<&VoiceSpec> {
        self.catalogue.iter().find(|s| s.language == language)
    }

    /// The folder of an installed model.
    pub fn installed(&self, config_dir: &Path, language: &str) -> Option<PathBuf> {
        let spec = self.spec(language)?;
        let dir = config_dir.join(DIR).join(spec.language);
        let whole = spec.files.iter().all(|f| {
            std::fs::metadata(dir.join(f.name)).is_ok_and(|m| m.is_file() && m.len() == f.size)
        });
        (whole && dir.join("voice.json").is_file()).then_some(dir)
    }

    fn list(&self, config_dir: &Path) -> Vec<VoiceModel> {
        let installs = self.lock();
        self.catalogue
            .iter()
            .map(|spec| {
                let install = installs.get(spec.language);
                let installing = install.is_some_and(|i| i.cancel.is_some());
                VoiceModel {
                    language: spec.language.to_owned(),
                    name: spec.name.to_owned(),
                    licence: spec.licence.to_owned(),
                    licence_url: spec.licence_url.to_owned(),
                    source_url: spec.source_url.clone(),
                    size: spec.size(),
                    installed: self.installed(config_dir, spec.language).is_some(),
                    installing,
                    progress: install
                        .filter(|_| installing)
                        .map(|i| i.received as f64 / spec.size().max(1) as f64),
                    error: install.and_then(|i| i.error.clone()),
                }
            })
            .collect()
    }

    /// Start an install. `Err(false)`: no such model; `Err(true)`: another one is running.
    fn install(&self, config_dir: &Path, language: &str, space: Option<u64>) -> Result<(), bool> {
        let spec = self.spec(language).ok_or(false)?.clone();
        let mut installs = self.lock();
        if let Some((running, _)) = installs.iter().find(|(_, i)| i.cancel.is_some()) {
            return if *running == spec.language {
                Ok(())
            } else {
                Err(true)
            };
        }
        if self.installed(config_dir, spec.language).is_some() {
            return Ok(());
        }
        let cancel = CancellationToken::new();
        installs.insert(
            spec.language,
            Install {
                cancel: Some(cancel.clone()),
                ..Install::default()
            },
        );
        drop(installs);

        let models = self.clone();
        let config_dir = config_dir.to_owned();
        tokio::spawn(async move {
            let language = spec.language;
            let needed = spec.size().saturating_add(RESERVE_BYTES);
            // A task of its own, so that a panic ends the install instead of leaving it running.
            let work = tokio::spawn({
                let (models, config_dir, cancel) =
                    (models.clone(), config_dir.clone(), cancel.clone());
                async move {
                    if space.is_some_and(|free| free < needed) {
                        return Err("not enough room in the config folder".to_owned());
                    }
                    models.fetch(&config_dir, &spec, &cancel).await
                }
            });
            let result = work
                .await
                .unwrap_or_else(|e| Err(format!("the install stopped unexpectedly: {e}")));
            let download = config_dir.join(DIR).join(DOWNLOAD_DIR).join(language);
            tokio::fs::remove_dir_all(download).await.ok();
            // Stopped: the entry went with the request that stopped it.
            if cancel.is_cancelled() {
                return;
            }
            if let Some(install) = models.lock().get_mut(language) {
                install.cancel = None;
                install.error = result.err();
                if let Some(error) = &install.error {
                    tracing::warn!(language, %error, "installing a voice model failed");
                }
            }
        });
        Ok(())
    }

    /// Stop an install and delete what is there. `false`: no such model.
    fn remove(&self, config_dir: &Path, language: &str) -> std::io::Result<bool> {
        let Some(spec) = self.spec(language) else {
            return Ok(false);
        };
        // Held over the removal: an install that is being stopped cannot move its files in.
        let mut installs = self.lock();
        if let Some(cancel) = installs.remove(spec.language).and_then(|i| i.cancel) {
            cancel.cancel();
        }
        match std::fs::remove_dir_all(config_dir.join(DIR).join(spec.language)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(true),
        }
    }

    async fn fetch(
        &self,
        config_dir: &Path,
        spec: &VoiceSpec,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let folder = config_dir.join(DIR);
        let download = folder.join(DOWNLOAD_DIR).join(spec.language);
        let write_failed = |e: std::io::Error| format!("cannot write the model: {e}");
        tokio::fs::remove_dir_all(&download).await.ok();
        tokio::fs::create_dir_all(&download)
            .await
            .map_err(write_failed)?;
        for file in &spec.files {
            self.download(spec.language, file, &download.join(file.name), cancel)
                .await?;
        }
        let description = serde_json::json!({ "language": spec.language }).to_string();
        tokio::fs::write(download.join("voice.json"), description)
            .await
            .map_err(write_failed)?;
        let _installs = self.lock();
        if cancel.is_cancelled() {
            return Err("stopped".to_owned());
        }
        let target = folder.join(spec.language);
        match std::fs::remove_dir_all(&target) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(write_failed(e)),
            _ => {}
        }
        std::fs::rename(&download, &target).map_err(write_failed)
    }

    async fn download(
        &self,
        language: &str,
        file: &VoiceFile,
        target: &Path,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let failed = |e: reqwest::Error| format!("the download failed: {}", e.without_url());
        let stalled = || "the download stalled".to_owned();
        let stopped = || "stopped".to_owned();
        let client = reqwest::Client::builder()
            .user_agent(metadata::USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(STALL_TIMEOUT)
            .redirect(redirects())
            .build()
            .map_err(failed)?;
        let request = client
            .get(&file.url)
            .header(header::ACCEPT_ENCODING, "identity");
        let mut response = cancel
            .run_until_cancelled(tokio::time::timeout(STALL_TIMEOUT, request.send()))
            .await
            .ok_or_else(stopped)?
            .map_err(|_| stalled())?
            .map_err(failed)?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(format!(
                "the download was refused (HTTP {})",
                response.status().as_u16()
            ));
        }
        let write_failed = |e: std::io::Error| format!("cannot write the model: {e}");
        let mut out = tokio::fs::File::create(target)
            .await
            .map_err(write_failed)?;
        let mut hash = Sha256::new();
        let mut received = 0u64;
        let wrong = || format!("{} is not the file that was expected", file.name);
        while let Some(piece) = cancel
            .run_until_cancelled(response.chunk())
            .await
            .ok_or_else(stopped)?
            .map_err(failed)?
        {
            received += piece.len() as u64;
            if received > file.size {
                return Err(wrong());
            }
            hash.update(&piece);
            out.write_all(&piece).await.map_err(write_failed)?;
            if let Some(install) = self.lock().get_mut(language) {
                install.received += piece.len() as u64;
            }
        }
        out.flush().await.map_err(write_failed)?;
        let sum: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if received != file.size || sum != file.sha256 {
            return Err(wrong());
        }
        Ok(())
    }
}

/// Hugging Face sends a download on to its own file servers; no other host, and nothing but
/// HTTPS, except back to the host that was asked. What arrives is checked by its checksum.
fn redirects() -> redirect::Policy {
    redirect::Policy::custom(|attempt| {
        let next = attempt.url();
        let same = attempt
            .previous()
            .first()
            .is_some_and(|first| first.origin() == next.origin());
        let theirs = next.scheme() == "https"
            && next
                .host_str()
                .is_some_and(|h| h.ends_with(".hf.co") || h.ends_with(".huggingface.co"));
        if attempt.previous().len() <= MAX_REDIRECTS && (same || theirs) {
            attempt.follow()
        } else {
            attempt.error("redirected to somewhere else")
        }
    })
}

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

fn no_such() -> ApiError {
    ApiError::not_found("No voice model for this language.")
}

/// The voice models, installed or not.
#[utoipa::path(
    get, path = "/api/v1/voice-models", operation_id = "list_voice_models", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    responses(
        (status = 200, body = Vec<VoiceModel>),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
    )
)]
pub(crate) async fn list(
    State(state): State<AppState>,
    _user: AdminUser,
) -> Result<Json<Vec<VoiceModel>>, ApiError> {
    Ok(Json(state.voice_models().list(state.config_dir())))
}

/// Download and install the model of a language.
#[utoipa::path(
    post, path = "/api/v1/voice-models/{language}", operation_id = "install_voice_model", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("language" = String, Path, description = "Language code of a model in the list")),
    responses(
        (status = 202, description = "Being installed (or it is there already)"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such model", body = ErrorBody),
        (status = 409, description = "Another install is running (`install_running`)", body = ErrorBody),
    )
)]
pub(crate) async fn install(
    State(state): State<AppState>,
    _user: AdminUser,
    ApiPath(language): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    let free = state.free_space(state.config_dir());
    match state
        .voice_models()
        .install(state.config_dir(), &language, free)
    {
        Ok(()) => Ok(StatusCode::ACCEPTED),
        Err(false) => Err(no_such()),
        Err(true) => Err(ApiError::new(
            StatusCode::CONFLICT,
            "install_running",
            "Another voice model is being installed.",
        )),
    }
}

/// Remove an installed model, or stop its install.
#[utoipa::path(
    delete, path = "/api/v1/voice-models/{language}", operation_id = "remove_voice_model", tag = "follow-the-voice",
    security(("bearer" = []), ("cookie" = [])),
    params(("language" = String, Path, description = "Language code of a model in the list")),
    responses(
        (status = 204, description = "Removed, or the install stopped"),
        (status = 401, description = "Not signed in", body = ErrorBody),
        (status = 403, description = "Not an admin (`admin_required`)", body = ErrorBody),
        (status = 404, description = "No such model", body = ErrorBody),
    )
)]
pub(crate) async fn remove(
    State(state): State<AppState>,
    _user: AdminUser,
    ApiPath(language): ApiPath<String>,
) -> Result<StatusCode, ApiError> {
    if state
        .voice_models()
        .remove(state.config_dir(), &language)
        .map_err(ApiError::internal)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(no_such())
    }
}
