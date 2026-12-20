//! HTTP API of moreader. Every route is listed in [`ApiDoc`], which produces `openapi.json`
//! (the contract the web and Android clients are generated from).

use axum::{Json, Router, routing::get};
use serde::Serialize;
use utoipa::{OpenApi, ToSchema};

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
}

#[utoipa::path(get, path = "/healthz", responses((status = 200, body = Health)))]
async fn healthz() -> Json<Health> {
    Json(Health {
        status: "ok".into(),
    })
}

#[utoipa::path(get, path = "/api/v1/info", responses((status = 200, body = ServerInfo)))]
async fn info() -> Json<ServerInfo> {
    Json(ServerInfo {
        name: "moreader".into(),
        version: env!("CARGO_PKG_VERSION").into(),
    })
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "moreader",
        description = "Self-hosted ebook and audiobook server"
    ),
    paths(healthz, info),
    components(schemas(Health, ServerInfo))
)]
pub struct ApiDoc;

/// All routes of the server.
pub fn router() -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .route("/api/v1/info", get(info))
}

/// The OpenAPI document as pretty JSON, with a trailing newline (as committed in the repo).
pub fn openapi_json() -> String {
    let mut json = ApiDoc::openapi()
        .to_pretty_json()
        .expect("the OpenAPI document always serialises");
    json.push('\n');
    json
}
