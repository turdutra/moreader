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
        "/api/v1/libraries",
        "/api/v1/libraries/summary",
        "/api/v1/libraries/{id}",
        "/api/v1/libraries/{id}/scan",
        "/api/v1/works",
        "/api/v1/works/{id}",
        "/api/v1/works/{id}/cover",
        "/api/v1/items/{id}/files",
        "/api/v1/files/{id}/content",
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

/// The library routes must declare both ways to sign in (so generated clients send credentials),
/// document 401, and use the shared error body for every 4xx.
#[test]
fn openapi_marks_every_library_route_as_authenticated() {
    let doc: serde_json::Value = serde_json::from_str(&api::openapi_json()).unwrap();
    let prefixes = [
        "/api/v1/libraries",
        "/api/v1/works",
        "/api/v1/items",
        "/api/v1/files",
        "/api/v1/progress",
        "/api/v1/continue",
        "/api/v1/quarantine",
        "/api/v1/me",
        "/api/v1/candidates",
    ];
    let mut checked = 0;
    for (path, item) in doc["paths"].as_object().unwrap() {
        if !prefixes.iter().any(|p| path.starts_with(p)) {
            continue;
        }
        for (method, op) in item.as_object().unwrap() {
            checked += 1;
            let security = op["security"]
                .as_array()
                .unwrap_or_else(|| panic!("{method} {path} has no security requirement"));
            assert_eq!(security.len(), 2, "{method} {path}: bearer and cookie");
            assert!(
                op["responses"]["401"].is_object(),
                "{method} {path} documents 401"
            );
            for (status, response) in op["responses"].as_object().unwrap() {
                if status.starts_with('4') {
                    let schema = &response["content"]["application/json"]["schema"]["$ref"];
                    // The one answer with more than an error: the stored position of a stale PUT.
                    let expected = if status == "409" && path.ends_with("/progress") {
                        "#/components/schemas/ProgressConflict"
                    } else {
                        "#/components/schemas/ErrorBody"
                    };
                    assert_eq!(schema, expected, "{method} {path} {status} uses {expected}");
                }
            }
        }
    }
    assert!(checked >= 21, "only {checked} operations were checked");
}
