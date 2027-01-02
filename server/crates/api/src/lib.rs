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

mod access;
mod alignment;
mod annotations;
mod appauth;
mod auth;
mod bookmarks;
mod bootstrap;
mod clippings;
mod collections;
mod covers;
mod decoding;
mod dictionaries;
mod dictionary_jobs;
mod duplicates;
mod editing;
mod error;
mod export;
mod files;
mod fonts;
mod genres;
mod hidden;
mod imports;
mod in_step;
mod invites;
mod item;
mod journal;
mod koreader;
mod libraries;
mod library;
mod limiter;
mod link;
pub mod mail;
mod matching;
mod me;
mod opds;
mod pages;
mod password;
mod places;
mod progress;
mod repeated;
mod resize;
mod reviews;
mod scan;
mod send;
mod series;
mod serve;
mod session;
mod settings;
mod setup;
mod similar;
mod state;
mod token;
mod translate;
mod trash;
mod users;
mod voice_models;
mod words;
mod works;

use axum::extract::State;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use serde::Serialize;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, Http, HttpAuthScheme, SecurityScheme};
use utoipa::{Modify, OpenApi, ToSchema};

pub use alignment::{
    AlignerConfig, AlignmentState, AlignmentStatus, clean_up_follow_voice_leftovers,
};
pub use annotations::{
    AnnotationColor, AnnotationEntry, AnnotationInfo, AnnotationKind, AnnotationPage,
    CreateAnnotationRequest, UpdateAnnotationRequest,
};
pub use appauth::{AppPasswordInfo, AppPurpose, CreateAppPasswordRequest, CreatedAppPassword};
pub use auth::{
    ChangePasswordRequest, DeviceInfo, LoginRequest, LoginResponse, Role, SetupRequest, UserInfo,
};
pub use bookmarks::{BookmarkInfo, CreateBookmarkRequest, UpdateBookmarkRequest};
pub use bootstrap::{Bootstrap, BootstrapError, bootstrap_admin};
pub use clippings::{
    ClippingEntry, ClippingInfo, ClippingKind, ClippingPage, ClippingRect, CreateClippingRequest,
    UpdateClippingRequest,
};
pub use collections::{
    AddedWorks, CollectionInfo, CollectionKind, CreateCollectionRequest, MoveRequest,
    UpdateCollectionRequest, Visibility, WorkIds,
};
pub use dictionaries::{
    DictionaryChoice, DictionaryEntry, DictionaryInfo, DictionaryLanguage, DictionarySense,
    DictionarySetup, LookupResponse, StartDictionaryJob, WordLookup,
};
pub use dictionary_jobs::{
    DEFAULT_DICTIONARY_SOURCE, DictionaryJob, DictionaryJobSource, DictionaryJobState, DiskSpace,
    clean_up_dictionary_leftovers,
};
pub use editing::{MergeRequest, SeriesEdit, SplitResponse, WorkEdit};
pub use error::{ApiError, ApiJson, ApiPath, ApiQuery, ErrorBody};
pub use files::{Binary, FileInfo};
pub use fonts::FontInfo;
pub use genres::{Facets, FormatCount, GenreCount, GenreList, LanguageCount};
pub use hidden::{HideRequest, HideResponse, MyLibraries, ShowResponse};
pub use invites::{
    CreateInviteRequest, CreatedInvite, InviteCheckResponse, InviteCodeRequest, InviteInfo,
    InviteStatus, RedeemInviteRequest,
};
pub use item::{FingerprintMatch, ItemDetail};
pub use journal::{
    JournalEntry, JournalPage, JournalProgress, JournalSummary, PastReadRequest, PastReadResponse,
    ReadingGoal, ReadingGoalRequest, UnreadReview,
};
pub use koreader::{KoreaderProgress, partial_md5};
pub use libraries::{
    CreateLibraryRequest, LibraryInfo, LibraryKind, LibrarySpec, LibrarySummary, ScanAccepted,
    UpdateLibraryRequest, ensure_libraries, parse_library_specs,
};
pub use library::{LibraryEntry, LibraryPage};
pub use limiter::LimiterConfig;
pub use link::LinkDuplicatesResponse;
pub use matching::{
    ApplyRequest, CandidateInfo, CandidateList, MatchItem, MatchResponse, MatchResult, MatchState,
    WorkMatchInfo,
};
pub use me::{
    AnnotationChange, ChangesInfo, ClippingChange, CollectionChange, CollectionWorkChange,
    HiddenChange, MonthCount, ReadChange, ReadEntry, ReadPage, ReadWork, RestoredInfo,
    ReviewChange, ScopeInfo, StatsInfo, TopAuthor, YearCount,
};
pub use pages::{DEFAULT_CACHE_BYTES, PageInfo, PagesResponse};
pub use progress::{
    ChapterInfo, ContinueEntry, ListeningInfo, ListeningRequest, ProgressConflict, ProgressInfo,
    ProgressSync, PutProgressRequest,
};
pub use repeated::{
    PageChange, PageRef, RepeatedGroup, RepeatedPage, RepeatedPages, fill_page_marks,
};
pub use reviews::{
    CreateReadRequest, DatePrecision, ReadFormat, ReadInfo, ReadStatus, ReviewInfo, ReviewRequest,
    UpdateReadRequest,
};
pub use scan::{
    ChannelScanTrigger, LoggingScanTrigger, QuarantineReason, QuarantinedFile, ScanBoard,
    ScanCounts, ScanState, ScanStatus, ScanTrigger,
};
pub use send::{CreateEreaderRequest, EreaderInfo, SendRequest, SendResponse};
pub use series::{
    ReadingDirection, SeriesDetail, SeriesPage, SeriesSummary, SeriesWork, SeriesWorkIds,
    SeriesWorksRequest,
};
pub use session::{AdminUser, AuthUser, COOKIE_NAME, CSRF_HEADER, IdentifyUser};
pub use settings::{
    AccountSettings, Appearance, FilterStatus, LibraryFilter, UiLanguage, UpdateSettingsRequest,
};
pub use setup::{SETUP_CODE_FILE, SetupCode, prepare_setup_code};
pub use similar::{
    Because, ExternalBook, Recommendations, SimilarBook, SimilarBooks, SimilarSource, SimilarStatus,
};
pub use state::{AppState, AuthConfig};
pub use translate::{TranslateRequest, TranslateResponse, Translator};
pub use users::{
    CreateUserRequest, LibraryAccess, ResetPasswordRequest, SignOutRequest, SignedOut,
    UpdateUserRequest, UserDetail,
};
pub use voice_models::{VoiceFile, VoiceModel, VoiceSpec, voice_catalogue};
pub use words::{CreateWordRequest, UpdateWordRequest, WordInfo, WordPage};
pub use works::{
    CollectionRef, ContributorInfo, ContributorRole, IdList, ItemInfo, ItemKind, SeriesRef,
    ValidateFilterRequest, ValidateFilterResponse, WorkDetail, WorkPage, WorkSummary,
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
    /// What this server can do beyond the basics.
    pub features: Features,
    /// The age ratings an admin can limit a user to (`PATCH /api/v1/users/{id}`), most
    /// permissive first. Ratings with the same rank are equivalent.
    pub age_ratings: Vec<String>,
}

/// Optional features, switched on by the server's configuration.
#[derive(Serialize, ToSchema)]
pub struct Features {
    /// Books can be mailed to a saved e-reader (`POST /api/v1/files/{id}/send`): the admin set
    /// the SMTP environment variables.
    pub send_to_ereader: bool,
    /// `POST /api/v1/translate` works: the admin set `MOREADER_LIBRETRANSLATE_URL`. Always
    /// sent; optional here because older servers do not have it (absent means false).
    #[schema(required = false)]
    pub translate: bool,
    /// `GET /api/v1/library` and `GET /api/v1/library/ids` exist: the books and series in one
    /// list (ADR 0034). Always sent; optional here because older servers do not have it (absent
    /// means false).
    #[schema(required = false)]
    pub library_entries: bool,
    /// Shelves (ADR 0036): `tags` and `shelves` in the facets and in the default filter, lists in
    /// `tag` and `in_collection`, `sort=shelf`, and correcting genres and tags without being an
    /// admin. Always sent; optional here because older servers do not have it.
    #[schema(required = false)]
    pub shelves: bool,
    /// `/api/v1/me/words`: the words that are looked up are kept (ADR 0039 slice 7). Always sent;
    /// optional here because older servers do not have it.
    #[schema(required = false)]
    pub words: bool,
    /// `/api/v1/me/fonts`: fonts of one's own for the reader. Always sent; optional here because
    /// older servers do not have it.
    #[schema(required = false)]
    pub fonts: bool,
    /// `/api/v1/me/imports` exists: a reading history from Goodreads or StoryGraph (ADR 0039).
    /// Always sent; optional here because older servers do not have it.
    #[schema(required = false)]
    pub import: bool,
    /// `GET /api/v1/works/{id}/in-step` exists (ADR 0040). Always sent; optional here because
    /// older servers do not have it (absent means false).
    #[schema(required = false)]
    pub in_step: bool,
    /// Sentences in step: `GET /api/v1/works/{id}/in-step/sentences`, the alignment of a book and
    /// the voice models (ADR 0040, level 2). Always sent; optional here because older servers do
    /// not have it (absent means false).
    #[schema(required = false)]
    pub follow_voice: bool,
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
        features: Features {
            send_to_ereader: state.mail().is_some(),
            translate: state.translator().is_some(),
            library_entries: true,
            shelves: true,
            words: true,
            fonts: true,
            import: true,
            in_step: true,
            follow_voice: true,
        },
        age_ratings: db::access::AGE_SCALE
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect(),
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
        auth::sign_out_everywhere,
        auth::change_password,
        appauth::list,
        appauth::create,
        appauth::delete,
        koreader::list_progress,
        users::list,
        users::create,
        users::delete,
        users::update,
        users::reset_password,
        users::sign_out,
        invites::create,
        invites::list,
        invites::revoke,
        invites::check,
        invites::redeem,
        libraries::list,
        libraries::summary,
        libraries::create,
        libraries::update,
        libraries::delete,
        libraries::scan,
        libraries::scan_status,
        libraries::retry_quarantined,
        libraries::list_quarantined,
        works::list,
        works::get,
        library::list,
        library::ids,
        works::validate_filter,
        genres::list,
        genres::facets,
        in_step::get,
        in_step::sentences,
        alignment::get,
        alignment::start,
        alignment::accept,
        alignment::remove,
        voice_models::list,
        voice_models::install,
        voice_models::remove,
        similar::similar,
        similar::similar_to_series,
        similar::recommendations,
        similar::cover,
        hidden::list,
        hidden::hide,
        hidden::unhide_many,
        hidden::unhide,
        hidden::my_libraries,
        hidden::set_my_libraries,
        collections::list,
        collections::create,
        collections::get,
        collections::update,
        collections::delete,
        collections::works,
        collections::add_works,
        collections::remove_work,
        collections::set_order,
        collections::move_to,
        bookmarks::list,
        bookmarks::create,
        bookmarks::update,
        bookmarks::delete,
        annotations::list,
        annotations::create,
        annotations::update,
        annotations::delete,
        annotations::mine,
        export::export,
        clippings::create,
        clippings::of_work,
        clippings::of_series,
        clippings::mine,
        clippings::get,
        clippings::update,
        clippings::delete,
        journal::timeline,
        journal::summary,
        journal::past_read,
        journal::get_goal,
        journal::put_goal,
        journal::export,
        imports::preview,
        imports::create,
        imports::list,
        imports::undo,
        dictionaries::list,
        dictionaries::file,
        dictionaries::lookup,
        dictionaries::setup,
        dictionaries::start_job,
        dictionaries::cancel_job,
        dictionaries::remove,
        translate::translate,
        send::list,
        send::create,
        send::delete,
        send::send,
        covers::get,
        matching::work_match,
        matching::match_work,
        matching::candidates,
        matching::apply,
        matching::no_match,
        matching::candidate_cover,
        editing::edit_work,
        editing::upload_cover,
        editing::merge,
        editing::split,
        link::link_duplicates,
        duplicates::list,
        duplicates::different,
        trash::list,
        trash::delete_items,
        trash::restore,
        trash::delete_forever,
        trash::empty,
        files::list,
        files::content,
        reviews::get_review,
        reviews::put_review,
        reviews::delete_review,
        reviews::list_reads,
        reviews::create_read,
        reviews::update_read,
        reviews::delete_read,
        me::history,
        me::my_stats,
        me::my_activity,
        me::changes,
        settings::get,
        settings::update,
        words::list,
        words::save,
        words::update,
        words::delete,
        words::export,
        fonts::list,
        fonts::upload,
        fonts::delete,
        fonts::file,
        item::get,
        item::by_fingerprint,
        item::deleted,
        pages::list,
        pages::page,
        repeated::list,
        repeated::hide,
        repeated::show,
        works::ids,
        series::list,
        series::ids,
        series::works,
        series::get,
        progress::get,
        progress::put,
        progress::list,
        progress::add_listening,
        progress::add_reading,
        progress::continue_list,
        progress::chapters,
    ),
    components(schemas(
        IdList, LibraryEntry, LibraryPage, SeriesWorksRequest, SeriesWorkIds, ShowResponse,
        Health, ServerInfo, ErrorBody, Role, UserInfo, UserDetail, LoginRequest, LoginResponse,
        SetupRequest, DeviceInfo, ChangePasswordRequest, CreateUserRequest, LibraryKind,
        LibraryInfo, LibrarySummary, CreateLibraryRequest, UpdateLibraryRequest, ScanAccepted, ScanStatus, ScanState,
        ScanCounts, QuarantinedFile, QuarantineReason, ContributorRole,
        ItemKind, ContributorInfo, SeriesRef, WorkSummary, WorkPage, ItemInfo, WorkDetail,
        FileInfo, covers::CoverSize, ReadStatus, ReadFormat, ReviewInfo, ReviewRequest,
        ReadInfo, CreateReadRequest, UpdateReadRequest, ReadWork, ReadEntry,
        ReadPage, MonthCount, YearCount, TopAuthor, ScopeInfo, StatsInfo, ReviewChange,
        ReadChange, ChangesInfo,
        FileInfo, covers::CoverSize, ProgressInfo, PutProgressRequest, ProgressConflict,
        ProgressSync, ListeningRequest, ListeningInfo, ContinueEntry, ChapterInfo,
        ItemDetail, FingerprintMatch,
        FileInfo, covers::CoverSize, MatchState, CandidateInfo, MatchItem, WorkMatchInfo,
        MatchResult, MatchResponse, CandidateList, ApplyRequest, SeriesEdit, WorkEdit,
        editing::CoverUpload, MergeRequest, SplitResponse,
        duplicates::DuplicatePage, duplicates::DuplicateGroup, duplicates::DuplicateWork,
        duplicates::DuplicateItem, duplicates::DuplicateReason, duplicates::DifferentRequest,
        FileInfo, covers::CoverSize, AppPurpose, AppPasswordInfo, CreateAppPasswordRequest,
        CreatedAppPassword, KoreaderProgress,
        PagesResponse, PageInfo, ReadingDirection, SeriesPage, SeriesSummary, SeriesDetail, SeriesWork,
        Features, CollectionRef, ValidateFilterRequest, ValidateFilterResponse, HideRequest,
        HideResponse, MyLibraries, CollectionKind, Visibility, CollectionInfo, CreateCollectionRequest,
        UpdateCollectionRequest, WorkIds, AddedWorks, MoveRequest, BookmarkInfo,
        CreateBookmarkRequest, UpdateBookmarkRequest, EreaderInfo, CreateEreaderRequest,
        SendRequest, SendResponse, LibraryAccess, UpdateUserRequest, CollectionChange,
        CollectionWorkChange, HiddenChange, AnnotationChange, ResetPasswordRequest,
        SignOutRequest, SignedOut, AnnotationKind, AnnotationColor, AnnotationInfo,
        AnnotationEntry, AnnotationPage, CreateAnnotationRequest, UpdateAnnotationRequest,
        DictionaryInfo, DictionarySense, DictionaryEntry, WordLookup, LookupResponse,
        DictionaryLanguage, DictionaryChoice, DictionarySetup, StartDictionaryJob,
        DictionaryJob, DictionaryJobSource, DictionaryJobState,
        TranslateRequest, TranslateResponse,
        CreateInviteRequest, CreatedInvite, InviteInfo,
        InviteStatus, InviteCodeRequest, InviteCheckResponse, RedeemInviteRequest,
        AccountSettings, UpdateSettingsRequest, UiLanguage, Appearance,
        ClippingKind, ClippingRect, ClippingInfo, ClippingEntry, ClippingPage,
        CreateClippingRequest, UpdateClippingRequest, ClippingChange, DatePrecision,
        JournalEntry, JournalPage, JournalProgress, JournalSummary, UnreadReview,
        PastReadRequest, PastReadResponse, ReadingGoal, ReadingGoalRequest,
        GenreCount, GenreList, FormatCount, LanguageCount, Facets, LibraryFilter, FilterStatus,
        WordInfo, WordPage, CreateWordRequest, UpdateWordRequest, FontInfo, fonts::FontUpload,
        imports::ImportSource, imports::ImportState, imports::ImportProblem, imports::ImportLine,
        imports::ImportCounts, imports::ImportPreview, imports::ImportResult, imports::ImportInfo,
        imports::ImportUndone,
        me::GenreBooks, journal::ClippingPreview, journal::ClippedBook, clippings::ClippingOrder
    )),
    modifiers(&SecurityAddon),
    tags(
        (name = "auth", description = "First-run setup, sign-in and sessions"),
        (name = "users", description = "User management (admin only)"),
        (name = "invites", description = "One-time links to create an account (ADR 0021)"),
        (name = "libraries", description = "Library folders and scan requests (admin only), and the folder-less summary for everyone"),
        (name = "trash", description = "Deleting books, and the trash they stay in for 30 days (admin only, ADR 0030)"),
        (name = "words", description = "The words you looked up (ADR 0039). Private"),
        (name = "fonts", description = "Fonts of your own for the reader (ADR 0039)"),
        (name = "works", description = "Browse books and their covers"),
        (name = "items", description = "The files of a book and their content"),
        (name = "reviews", description = "Your ratings, reviews, reads and statistics"),
        (name = "settings", description = "Your account's settings: language, appearance, translation language, dictionaries (ADR 0025)"),
        (name = "progress", description = "Reading and listening position, sync and the Continue row"),
        (name = "collections", description = "Your folders: virtual folders, reading lists and smart folders (ADR 0014)"),
        (name = "annotations", description = "Your highlights and bookmarks, and their Markdown export (ADR 0020)"),
        (name = "clippings", description = "Quotes, page regions, pages and audiobook moments you keep (ADR 0023)"),
        (name = "journal", description = "Your timeline of reads with reviews, the reading goal and the journal export (ADR 0023)"),
        (name = "dictionaries", description = "Offline dictionaries, lookups and translation (ADR 0020)"),
        (name = "follow-the-voice", description = "Sentences in step: the alignment of a book and the voice models (ADR 0040)"),
        (name = "ereaders", description = "Your e-reader addresses and sending books to them by e-mail"),
        (name = "metadata", description = "Metadata matching and editing works (admin only)")
    )
)]
pub struct ApiDoc;

/// All routes of the server, still waiting for their [`AppState`]. Later slices `.merge(..)`
/// their own `Router<AppState>` here.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/info", get(info))
        .route("/api/v1/genres", get(genres::list))
        .route("/api/v1/facets", get(genres::facets))
        .route("/api/v1/setup", post(auth::setup))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route("/api/v1/auth/me", get(auth::me))
        .route(
            "/api/v1/auth/devices",
            get(auth::list_devices).delete(auth::sign_out_everywhere),
        )
        .route("/api/v1/auth/devices/{id}", delete(auth::delete_device))
        .route("/api/v1/auth/password", put(auth::change_password))
        .route(
            "/api/v1/auth/app-passwords",
            get(appauth::list).post(appauth::create),
        )
        .route("/api/v1/auth/app-passwords/{id}", delete(appauth::delete))
        .route("/api/v1/koreader/progress", get(koreader::list_progress))
        .route("/api/v1/users", get(users::list).post(users::create))
        .route(
            "/api/v1/users/{id}",
            patch(users::update).delete(users::delete),
        )
        .route("/api/v1/users/{id}/password", post(users::reset_password))
        .route("/api/v1/users/{id}/sign-out", post(users::sign_out))
        .route("/api/v1/invites", get(invites::list).post(invites::create))
        .route("/api/v1/invites/{id}", delete(invites::revoke))
        .route("/api/v1/invite/check", post(invites::check))
        .route("/api/v1/invite/redeem", post(invites::redeem))
        .route(
            "/api/v1/libraries",
            get(libraries::list).post(libraries::create),
        )
        .route("/api/v1/libraries/summary", get(libraries::summary))
        .route(
            "/api/v1/libraries/{id}",
            patch(libraries::update).delete(libraries::delete),
        )
        .route(
            "/api/v1/libraries/{id}/scan",
            get(libraries::scan_status).post(libraries::scan),
        )
        .route(
            "/api/v1/quarantine/{id}/retry",
            post(libraries::retry_quarantined),
        )
        .route("/api/v1/works", get(works::list))
        .route("/api/v1/works/ids", get(works::ids))
        .route("/api/v1/library", get(library::list))
        .route("/api/v1/library/ids", get(library::ids))
        .route("/api/v1/filters/validate", post(works::validate_filter))
        .route("/api/v1/me/hidden", get(hidden::list).post(hidden::hide))
        .route("/api/v1/me/hidden/remove", post(hidden::unhide_many))
        .route(
            "/api/v1/me/libraries",
            get(hidden::my_libraries).put(hidden::set_my_libraries),
        )
        .route("/api/v1/me/hidden/{work_id}", delete(hidden::unhide))
        .route(
            "/api/v1/collections",
            get(collections::list).post(collections::create),
        )
        .route(
            "/api/v1/collections/{id}",
            get(collections::get)
                .patch(collections::update)
                .delete(collections::delete),
        )
        .route(
            "/api/v1/collections/{id}/works",
            get(collections::works).post(collections::add_works),
        )
        .route(
            "/api/v1/collections/{id}/works/{work_id}",
            delete(collections::remove_work),
        )
        .route(
            "/api/v1/collections/{id}/order",
            put(collections::set_order),
        )
        .route("/api/v1/collections/{id}/move", post(collections::move_to))
        .route(
            "/api/v1/items/{id}/bookmarks",
            get(bookmarks::list).post(bookmarks::create),
        )
        .route(
            "/api/v1/bookmarks/{id}",
            patch(bookmarks::update).delete(bookmarks::delete),
        )
        .route(
            "/api/v1/items/{id}/annotations",
            get(annotations::list).post(annotations::create),
        )
        .route(
            "/api/v1/annotations/{id}",
            patch(annotations::update).delete(annotations::delete),
        )
        .route("/api/v1/me/annotations", get(annotations::mine))
        .route(
            "/api/v1/works/{id}/annotations/export.md",
            get(export::export),
        )
        .route("/api/v1/items/{id}/clippings", post(clippings::create))
        .route("/api/v1/works/{id}/clippings", get(clippings::of_work))
        .route("/api/v1/me/clippings", get(clippings::mine))
        .route(
            "/api/v1/clippings/{id}",
            get(clippings::get)
                .patch(clippings::update)
                .delete(clippings::delete),
        )
        .route("/api/v1/works/{id}/in-step", get(in_step::get))
        .route(
            "/api/v1/works/{id}/in-step/sentences",
            get(in_step::sentences),
        )
        .route(
            "/api/v1/works/{id}/alignment",
            get(alignment::get)
                .post(alignment::start)
                .delete(alignment::remove),
        )
        .route(
            "/api/v1/works/{id}/alignment/accept",
            post(alignment::accept),
        )
        .route("/api/v1/voice-models", get(voice_models::list))
        .route(
            "/api/v1/voice-models/{language}",
            post(voice_models::install).delete(voice_models::remove),
        )
        .route("/api/v1/works/{id}/similar", get(similar::similar))
        .route(
            "/api/v1/series/{id}/similar",
            get(similar::similar_to_series),
        )
        .route(
            "/api/v1/works/{id}/similar/{book_id}/cover",
            get(similar::cover),
        )
        .route("/api/v1/me/recommendations", get(similar::recommendations))
        .route("/api/v1/me/imports/preview", post(imports::preview))
        .route(
            "/api/v1/me/imports",
            get(imports::list).post(imports::create),
        )
        .route("/api/v1/me/imports/{id}", delete(imports::undo))
        .route("/api/v1/me/journal", get(journal::timeline))
        .route("/api/v1/me/journal/summary", get(journal::summary))
        .route("/api/v1/me/journal/export.md", get(journal::export))
        .route(
            "/api/v1/works/{id}/journal-review",
            post(journal::past_read),
        )
        .route(
            "/api/v1/me/reading-goals/{year}",
            get(journal::get_goal).put(journal::put_goal),
        )
        .route("/api/v1/dictionaries", get(dictionaries::list))
        .route("/api/v1/dictionaries/{lang}", delete(dictionaries::remove))
        .route("/api/v1/dictionaries/{lang}/file", get(dictionaries::file))
        .route(
            "/api/v1/dictionaries/{lang}/lookup",
            get(dictionaries::lookup),
        )
        .route(
            "/api/v1/dictionary-jobs",
            get(dictionaries::setup)
                .post(dictionaries::start_job)
                .delete(dictionaries::cancel_job),
        )
        .route(
            "/api/v1/translate",
            post(translate::translate).layer(translate::body_limit()),
        )
        .route("/api/v1/me/ereaders", get(send::list).post(send::create))
        .route("/api/v1/me/ereaders/{id}", delete(send::delete))
        .route("/api/v1/files/{id}/send", post(send::send))
        .route("/api/v1/items/{id}", get(item::get))
        .route(
            "/api/v1/items/by-fingerprint/{fingerprint}",
            get(item::by_fingerprint),
        )
        .route("/api/v1/items/deleted", post(item::deleted))
        .route("/api/v1/works/merge", post(editing::merge))
        .route("/api/v1/works/link-duplicates", post(link::link_duplicates))
        .route("/api/v1/works/duplicates", get(duplicates::list))
        .route(
            "/api/v1/works/duplicates/different",
            post(duplicates::different),
        )
        .route(
            "/api/v1/trash",
            get(trash::list)
                .post(trash::delete_items)
                .delete(trash::empty),
        )
        .route("/api/v1/trash/{id}", delete(trash::delete_forever))
        .route("/api/v1/trash/{id}/restore", post(trash::restore))
        .route(
            "/api/v1/works/{id}",
            get(works::get).patch(editing::edit_work),
        )
        .route(
            "/api/v1/works/{id}/cover",
            get(covers::get)
                .post(editing::upload_cover)
                .layer(editing::cover_upload_limit()),
        )
        .route("/api/v1/quarantine", get(libraries::list_quarantined))
        .route(
            "/api/v1/works/{id}/match",
            get(matching::work_match).post(matching::match_work),
        )
        .route("/api/v1/works/{id}/candidates", get(matching::candidates))
        .route("/api/v1/works/{id}/apply", post(matching::apply))
        .route("/api/v1/works/{id}/no-match", post(matching::no_match))
        .route("/api/v1/candidates/cover", get(matching::candidate_cover))
        .route("/api/v1/items/{id}/split", post(editing::split))
        .route("/api/v1/items/{id}/files", get(files::list))
        .route("/api/v1/files/{id}/content", get(files::content))
        .route(
            "/api/v1/works/{id}/review",
            get(reviews::get_review)
                .put(reviews::put_review)
                .delete(reviews::delete_review),
        )
        .route(
            "/api/v1/works/{id}/reads",
            get(reviews::list_reads).post(reviews::create_read),
        )
        .route(
            "/api/v1/reads/{id}",
            patch(reviews::update_read).delete(reviews::delete_read),
        )
        .route("/api/v1/me/reads", get(me::history))
        .route("/api/v1/me/stats", get(me::my_stats))
        .route("/api/v1/me/activity", get(me::my_activity))
        .route("/api/v1/me/changes", get(me::changes))
        .route("/api/v1/me/words", get(words::list).post(words::save))
        .route("/api/v1/me/words/export", get(words::export))
        .route(
            "/api/v1/me/words/{id}",
            patch(words::update).delete(words::delete),
        )
        .route(
            "/api/v1/me/fonts",
            get(fonts::list)
                .post(fonts::upload)
                .layer(fonts::upload_limit()),
        )
        .route("/api/v1/me/fonts/{id}", delete(fonts::delete))
        .route("/api/v1/me/fonts/{id}/file", get(fonts::file))
        .route(
            "/api/v1/me/settings",
            get(settings::get).patch(settings::update),
        )
        .route(
            "/api/v1/items/{id}/progress",
            get(progress::get).put(progress::put),
        )
        .route(
            "/api/v1/items/{id}/listening",
            post(progress::add_listening),
        )
        .route("/api/v1/items/{id}/reading", post(progress::add_reading))
        .route("/api/v1/items/{id}/chapters", get(progress::chapters))
        .route("/api/v1/items/{id}/pages", get(pages::list))
        .route("/api/v1/items/{id}/pages/{index}", get(pages::page))
        .route(
            "/api/v1/items/{id}/pages/{index}/hide",
            post(repeated::hide),
        )
        .route(
            "/api/v1/items/{id}/pages/{index}/show",
            post(repeated::show),
        )
        .route("/api/v1/series/{id}/repeated-pages", get(repeated::list))
        .route("/api/v1/series", get(series::list))
        .route("/api/v1/series/ids", get(series::ids))
        .route("/api/v1/series/works", post(series::works))
        .route("/api/v1/series/{id}", get(series::get))
        .route("/api/v1/series/{id}/clippings", get(clippings::of_series))
        .route("/api/v1/progress", get(progress::list))
        .route("/api/v1/continue", get(progress::continue_list))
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
        .route("/opds/files/{id}/pages/{page}", get(opds::page))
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
    routes()
        .layer(axum::middleware::from_fn(error::catch_panics))
        .with_state(state)
}

/// The OpenAPI document as pretty JSON, with a trailing newline (as committed in the repo).
pub fn openapi_json() -> String {
    let mut json = ApiDoc::openapi()
        .to_pretty_json()
        .expect("the OpenAPI document always serialises");
    json.push('\n');
    json
}
