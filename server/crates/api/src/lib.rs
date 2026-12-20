//! HTTP API of moreader. Every route is listed in [`ApiDoc`], which produces `openapi.json`
//! (the contract the web and Android clients are generated from).
//!
//! # Accounts, for the next slices
//! Every library route must take [`AuthUser`] (any signed-in user) or [`AdminUser`] as an
//! argument; that alone makes it require a session, by bearer token or cookie (see [`session`]
//! for the CSRF rule). The third-party protocols (`/opds`, `/koreader`) sign in with app passwords
//! instead, see [`appauth`], [`opds`] and [`koreader`]. Handlers get the shared [`AppState`] with
//! `State<AppState>`. New route
//! groups are added in [`routes`] with `.merge(..)`, and their handlers go into [`ApiDoc`].

mod appauth;
mod auth;
mod bootstrap;
mod covers;
mod error;
mod files;
mod koreader;
mod libraries;
mod limiter;
mod opds;
mod password;
mod scan;
mod serve;
mod session;
mod state;
mod token;
mod users;
mod works;

use axum::extract::State;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde::Serialize;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme};
use utoipa::{Modify, OpenApi, ToSchema};

pub use appauth::{AppPasswordInfo, AppPurpose, CreateAppPasswordRequest, CreatedAppPassword};
pub use auth::{
    ChangePasswordRequest, DeviceInfo, LoginRequest, LoginResponse, Role, SetupRequest, UserInfo,
};
pub use bootstrap::{Bootstrap, BootstrapError, bootstrap_admin};
pub use error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
pub use files::{Binary, FileInfo};
pub use koreader::{KoreaderProgress, partial_md5};
pub use libraries::{
    CreateLibraryRequest, LibraryInfo, LibraryKind, LibrarySpec, ScanAccepted,
    UpdateLibraryRequest, ensure_libraries, parse_library_specs,
};
pub use limiter::LimiterConfig;
pub use scan::{
    ChannelScanTrigger, LoggingScanTrigger, ScanBoard, ScanCounts, ScanState, ScanStatus,
    ScanTrigger,
};
pub use session::{AdminUser, AuthUser, COOKIE_NAME, CSRF_HEADER};
pub use state::{AppState, AuthConfig};
pub use users::{CreateUserRequest, UserDetail};
pub use works::{
    ContributorInfo, ContributorRole, ItemInfo, ItemKind, SeriesRef, WorkDetail, WorkPage,
    WorkSummary,
};

/// Liveness check, used by Docker/TrueNAS.
#[derive(Serialize, ToSchema)]
pub struct Health {
    pub status: String,
}

/// Basic facts about the running server.
#[derive(Serialize, ToSchema)]
pub struct ServerInfo {
    pub name: String,
    pub version: String,
    /// True while there are no users: clients should offer the first-run setup
    /// (`POST /api/v1/setup`) instead of the login form.
    pub setup_required: bool,
}

#[utoipa::path(get, path = "/healthz", responses((status = 200, body = Health)))]
async fn healthz() -> Json<Health> {
    Json(Health {
        status: "ok".into(),
    })
}

#[utoipa::path(
    get, path = "/api/v1/info",
    responses((status = 200, body = ServerInfo), (status = 500, body = ErrorBody))
)]
async fn info(State(state): State<AppState>) -> Result<Json<ServerInfo>, ApiError> {
    Ok(Json(ServerInfo {
        name: "moreader".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        setup_required: db::users::count(&state.db).await? == 0,
    }))
}

/// Declares the two ways to authenticate (see [`session`]).
struct SecurityAddon;

impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
        components.add_security_scheme(
            "cookie",
            SecurityScheme::ApiKey(ApiKey::Cookie(ApiKeyValue::with_description(
                COOKIE_NAME,
                "Set by login for browsers. Non-GET requests authenticated this way must also \
                 send an `X-Requested-With` header (any non-empty value), or they get 403 `csrf`.",
            ))),
        );
    }
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "moreader",
        description = "Self-hosted ebook and audiobook server"
    ),
    paths(
        healthz,
        info,
        auth::setup,
        auth::login,
        auth::logout,
        auth::me,
        auth::list_devices,
        auth::delete_device,
        auth::change_password,
        appauth::list,
        appauth::create,
        appauth::delete,
        koreader::list_progress,
        users::list,
        users::create,
        users::delete,
        libraries::list,
        libraries::create,
        libraries::update,
        libraries::delete,
        libraries::scan,
        libraries::scan_status,
        works::list,
        works::get,
        covers::get,
        files::list,
        files::content,
    ),
    components(schemas(
        Health, ServerInfo, ErrorBody, Role, UserInfo, UserDetail, LoginRequest, LoginResponse,
        SetupRequest, DeviceInfo, ChangePasswordRequest, CreateUserRequest, LibraryKind,
        LibraryInfo, CreateLibraryRequest, UpdateLibraryRequest, ScanAccepted, ScanStatus, ScanState,
        ScanCounts, ContributorRole,
        ItemKind, ContributorInfo, SeriesRef, WorkSummary, WorkPage, ItemInfo, WorkDetail,
        FileInfo, covers::CoverSize, AppPurpose, AppPasswordInfo, CreateAppPasswordRequest,
        CreatedAppPassword, KoreaderProgress
    )),
    modifiers(&SecurityAddon),
    tags(
        (name = "auth", description = "First-run setup, sign-in and sessions"),
        (name = "users", description = "User management (admin only)"),
        (name = "libraries", description = "Library folders and scan requests (admin only)"),
        (name = "works", description = "Browse books and their covers"),
        (name = "items", description = "The files of a book and their content")
    )
)]
pub struct ApiDoc;

/// All routes of the server, still waiting for their [`AppState`]. Later slices `.merge(..)`
/// their own `Router<AppState>` here.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/info", get(info))
        .route("/api/v1/setup", post(auth::setup))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route("/api/v1/auth/devices", get(auth::list_devices))
        .route("/api/v1/auth/devices/{id}", delete(auth::delete_device))
        .route("/api/v1/auth/password", put(auth::change_password))
        .route(
            "/api/v1/auth/app-passwords",
            get(appauth::list).post(appauth::create),
        )
        .route("/api/v1/auth/app-passwords/{id}", delete(appauth::delete))
        .route("/api/v1/koreader/progress", get(koreader::list_progress))
        .route("/api/v1/users", get(users::list).post(users::create))
        .route("/api/v1/users/{id}", delete(users::delete))
        .route(
            "/api/v1/libraries",
            get(libraries::list).post(libraries::create),
        )
        .route(
            "/api/v1/libraries/{id}",
            patch(libraries::update).delete(libraries::delete),
        )
        .route(
            "/api/v1/libraries/{id}/scan",
            get(libraries::scan_status).post(libraries::scan),
        )
        .route("/api/v1/works", get(works::list))
        .route("/api/v1/works/{id}", get(works::get))
        .route("/api/v1/works/{id}/cover", get(covers::get))
        .route("/api/v1/items/{id}/files", get(files::list))
        .route("/api/v1/files/{id}/content", get(files::content))
        .merge(protocol_routes())
}

/// The routes of the third-party protocols, which use app passwords instead of sessions and are
/// not part of the OpenAPI document: the OPDS catalogue ([`opds`]) and KOReader sync
/// ([`koreader`]).
fn protocol_routes() -> Router<AppState> {
    Router::new()
        .route("/opds", get(opds::root))
        .route("/opds/", get(opds::root))
        .route("/opds/new", get(opds::new))
        .route("/opds/all", get(opds::all))
        .route("/opds/authors", get(opds::authors))
        .route("/opds/authors/{id}", get(opds::author))
        .route("/opds/series", get(opds::series_list))
        .route("/opds/series/{id}", get(opds::series))
        .route("/opds/search", get(opds::search))
        .route("/opds/opensearch.xml", get(opds::opensearch))
        .route("/opds/works/{id}/cover", get(opds::cover))
        .route("/opds/files/{id}/content", get(opds::content))
        .route("/koreader/healthcheck", get(koreader::healthcheck))
        .route(
            "/koreader/users/create",
            post(koreader::create_user).put(koreader::create_user),
        )
        .route("/koreader/users/auth", get(koreader::auth))
        .route("/koreader/syncs/progress", put(koreader::put_progress))
        .route(
            "/koreader/syncs/progress/{document}",
            get(koreader::get_progress),
        )
}

/// The server, ready to serve. To see client addresses (rate limiting), serve it with
/// `into_make_service_with_connect_info::<SocketAddr>()`.
pub fn router(state: AppState) -> Router {
    routes().with_state(state)
}

/// The OpenAPI document as pretty JSON, with a trailing newline (as committed in the repo).
pub fn openapi_json() -> String {
    let mut json = ApiDoc::openapi()
        .to_pretty_json()
        .expect("the OpenAPI document always serialises");
    json.push('\n');
    json
}
