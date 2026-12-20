use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn get_json(uri: &str) -> (StatusCode, serde_json::Value) {
    let response = api::router()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap())
}

#[tokio::test]
async fn healthz_says_ok() {
    let (status, body) = get_json("/healthz").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[tokio::test]
async fn info_reports_name_and_version() {
    let (status, body) = get_json("/api/v1/info").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["name"], "moreader");
    assert_eq!(body["version"], env!("CARGO_PKG_VERSION"));
}

#[test]
fn openapi_lists_every_route() {
    let doc: serde_json::Value = serde_json::from_str(&api::openapi_json()).unwrap();
    assert!(doc["paths"]["/healthz"].is_object());
    assert!(doc["paths"]["/api/v1/info"].is_object());
}
