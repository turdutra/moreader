mod common;

use axum::http::StatusCode;
use common::{App, Req};

#[tokio::test]
async fn healthz_says_ok() {
    let app = App::new().await;
    let r = app.send(Req::get("/healthz")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["status"], "ok");
}

#[tokio::test]
async fn info_reports_name_and_version() {
    let app = App::new().await;
    let r = app.send(Req::get("/api/v1/info")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["name"], "moreader");
    assert_eq!(r.json["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn openapi_lists_every_route() {
    let doc: serde_json::Value = serde_json::from_str(&api::openapi_json()).unwrap();
    for path in [
        "/healthz",
        "/api/v1/info",
        "/api/v1/setup",
        "/api/v1/auth/login",
        "/api/v1/auth/logout",
        "/api/v1/auth/me",
        "/api/v1/auth/devices",
        "/api/v1/auth/devices/{id}",
        "/api/v1/auth/password",
        "/api/v1/users",
        "/api/v1/users/{id}",
    ] {
        assert!(doc["paths"][path].is_object(), "{path} is not documented");
    }
    let schemes = &doc["components"]["securitySchemes"];
    assert_eq!(schemes["bearer"]["type"], "http");
    assert_eq!(schemes["bearer"]["scheme"], "bearer");
    assert_eq!(schemes["cookie"]["type"], "apiKey");
    assert_eq!(schemes["cookie"]["in"], "cookie");
    assert_eq!(schemes["cookie"]["name"], "moreader_session");
    assert!(doc["components"]["schemas"]["ErrorBody"].is_object());
    // Library routes of later slices rely on this: authenticated routes name both schemes.
    let security = &doc["paths"]["/api/v1/auth/me"]["get"]["security"];
    assert_eq!(security.as_array().unwrap().len(), 2, "{security}");
}
