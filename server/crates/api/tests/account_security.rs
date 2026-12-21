//! The setup code of the first-run setup, the admin's password reset and sign-out, and signing
//! out everywhere (ADR 0019).

mod common;

use api::{AppState, SETUP_CODE_FILE};
use axum::http::StatusCode;
use common::{App, PASSWORD, Req, test_config};
use serde_json::{Value, json};

const NEW_PASSWORD: &str = "a brand new passphrase";

fn setup_body(code: &str) -> Value {
    json!({"setup_code": code, "username": "root", "password": PASSWORD})
}

async fn users(app: &App) -> i64 {
    db::users::count(app.db()).await.unwrap()
}

// ---------------------------------------------------------------- the setup code

#[tokio::test]
async fn setup_needs_the_code() {
    let app = App::new().await;
    for body in [
        json!({"username": "root", "password": PASSWORD}),
        json!({"setup_code": null, "username": "root", "password": PASSWORD}),
    ] {
        let r = app.send(Req::post("/api/v1/setup").json(body)).await;
        assert!(r.status.is_client_error(), "{}", r.status);
    }
    for wrong in [
        "",
        "AAAA-AAAA-AAAA",
        &app.setup_code[..app.setup_code.len() - 1],
    ] {
        let r = app
            .send(Req::post("/api/v1/setup").json(setup_body(wrong)))
            .await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::FORBIDDEN, "wrong_setup_code"),
            "{wrong:?}"
        );
        assert!(r.set_cookie().is_none());
    }
    assert_eq!(users(&app).await, 0);

    // Typed in lower case and without dashes is the same code.
    let typed = app.setup_code.to_lowercase().replace('-', " ");
    let r = app
        .send(Req::post("/api/v1/setup").json(setup_body(&typed)))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(users(&app).await, 1);
}

#[tokio::test]
async fn wrong_codes_lock_that_address_only() {
    let app = App::new().await;
    for _ in 0..5 {
        let r = app
            .send(
                Req::post("/api/v1/setup")
                    .ip("10.0.0.9")
                    .json(setup_body("WRONG")),
            )
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
    }
    // Locked now, even with the right code.
    let r = app
        .send(
            Req::post("/api/v1/setup")
                .ip("10.0.0.9")
                .json(setup_body(&app.setup_code)),
        )
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(r.header("retry-after").parse::<u64>().unwrap() > 0);
    assert_eq!(users(&app).await, 0);
    // The owner, from elsewhere, is not locked out.
    let r = app
        .send(
            Req::post("/api/v1/setup")
                .ip("10.0.0.2")
                .json(setup_body(&app.setup_code)),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
}

#[tokio::test]
async fn a_server_without_a_code_refuses_setup() {
    let db = db::Db::open_in_memory().await.unwrap();
    let router = api::router(AppState::with_config(db.clone(), test_config()));
    let mut app = App::new().await;
    app.router = router;
    let r = app
        .send(Req::post("/api/v1/setup").json(setup_body("AAAA-BBBB-CCCC")))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::FORBIDDEN, "setup_unavailable")
    );
    assert_eq!(db::users::count(&db).await.unwrap(), 0);
}

#[tokio::test]
async fn the_code_file_is_deleted_when_setup_succeeds() {
    let db = db::Db::open_in_memory().await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join(SETUP_CODE_FILE);
    let code = api::prepare_setup_code(&db, dir.path())
        .await
        .unwrap()
        .unwrap();
    let written = std::fs::read_to_string(&file).unwrap();
    assert_eq!(written.trim(), code.as_str());
    let state = AppState::with_config(db, test_config()).with_setup_code(code);
    let mut app = App::new().await;
    app.router = api::router(state);

    let r = app
        .send(Req::post("/api/v1/setup").json(setup_body("WRONG")))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // A refused username does not use the code up.
    let r = app
        .send(
            Req::post("/api/v1/setup")
                .json(json!({"setup_code": written, "username": "a b", "password": PASSWORD})),
        )
        .await;
    assert_eq!(r.error_code(), "invalid_username");
    assert!(file.exists());

    let r = app
        .send(Req::post("/api/v1/setup").json(setup_body(&written)))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert!(!file.exists());
    let r = app
        .send(Req::post("/api/v1/setup").json(setup_body(&written)))
        .await;
    assert_eq!(r.error_code(), "setup_complete");
}

// ---------------------------------------------------------------- reset and sign-out

struct World {
    app: App,
    admin: String,
    admin_id: i64,
    /// Two sessions of the user "kid".
    phone: String,
    laptop: String,
    kid_id: i64,
    opds_secret: String,
}

impl World {
    async fn new() -> Self {
        let app = App::new().await;
        let admin = app.setup_admin().await;
        let me = app.send(Req::get("/api/v1/auth/me").bearer(&admin)).await;
        let admin_id = me.json["id"].as_i64().unwrap();
        let kid_id = app.create_user(&admin, "kid", "user").await;
        let phone = app.token("kid", "phone").await;
        let laptop = app.token("kid", "laptop").await;
        let (_, opds_secret) = app.app_password(&phone, "kobo", "opds").await;
        Self {
            app,
            admin,
            admin_id,
            phone,
            laptop,
            kid_id,
            opds_secret,
        }
    }

    async fn opds(&self) -> StatusCode {
        self.app
            .send(Req::get("/opds").basic("kid", &self.opds_secret))
            .await
            .status
    }

    async fn status(&self, token: &str) -> StatusCode {
        self.app.me_status(token).await
    }

    async fn post(&self, token: &str, uri: &str, body: Value) -> common::Res {
        self.app.send(Req::post(uri).bearer(token).json(body)).await
    }
}

#[tokio::test]
async fn an_admin_resets_a_password_and_the_sessions_end() {
    let w = World::new().await;
    let uri = format!("/api/v1/users/{}/password", w.kid_id);
    let r = w
        .post(&w.admin, &uri, json!({"password": NEW_PASSWORD}))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json, json!({"sessions": 2, "app_passwords": 0}));
    for token in [&w.phone, &w.laptop] {
        assert_eq!(w.status(token).await, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(w.status(&w.admin).await, StatusCode::OK);
    assert_eq!(
        w.app.login("kid", PASSWORD, "d").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        w.app.login("kid", NEW_PASSWORD, "d").await.status,
        StatusCode::OK
    );
    assert_eq!(w.opds().await, StatusCode::OK, "app passwords stay");

    let r = w
        .post(
            &w.admin,
            &uri,
            json!({"password": PASSWORD, "revoke_app_passwords": true}),
        )
        .await;
    assert_eq!(r.json, json!({"sessions": 1, "app_passwords": 1}));
    assert_eq!(w.opds().await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn refused_resets_change_nothing() {
    let w = World::new().await;
    let kid = format!("/api/v1/users/{}/password", w.kid_id);
    let own = format!("/api/v1/users/{}/password", w.admin_id);
    let good = json!({"password": NEW_PASSWORD, "revoke_app_passwords": true});
    for (token, uri, body, status, code) in [
        (&w.phone, &own, good.clone(), 403, "admin_required"),
        (&w.admin, &own, good.clone(), 409, "cannot_reset_self"),
        (
            &w.admin,
            &kid,
            json!({"password": "short"}),
            400,
            "password_too_short",
        ),
        (
            &w.admin,
            &"/api/v1/users/999/password".to_owned(),
            good.clone(),
            404,
            "not_found",
        ),
    ] {
        let r = w.post(token, uri, body).await;
        assert_eq!(
            (r.status.as_u16(), r.error_code()),
            (status, code),
            "{uri}: {:?}",
            r.json
        );
    }
    // By cookie the CSRF header is needed.
    let r = w
        .app
        .send(Req::post(&kid).cookie(&w.admin).json(good))
        .await;
    assert_eq!((r.status.as_u16(), r.error_code()), (403, "csrf"));

    for token in [&w.admin, &w.phone, &w.laptop] {
        assert_eq!(w.status(token).await, StatusCode::OK);
    }
    assert_eq!(
        w.app.login("kid", PASSWORD, "d").await.status,
        StatusCode::OK
    );
    assert_eq!(w.opds().await, StatusCode::OK);
}

#[tokio::test]
async fn an_admin_signs_a_user_out_of_all_devices() {
    let w = World::new().await;
    let uri = format!("/api/v1/users/{}/sign-out", w.kid_id);
    let r = w.post(&w.admin, &uri, json!({})).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json, json!({"sessions": 2, "app_passwords": 0}));
    assert_eq!(w.status(&w.phone).await, StatusCode::UNAUTHORIZED);
    assert_eq!(w.opds().await, StatusCode::OK);
    // The password is unchanged.
    let again = w.app.token("kid", "phone").await;

    let r = w
        .post(&w.admin, &uri, json!({"revoke_app_passwords": true}))
        .await;
    assert_eq!(r.json, json!({"sessions": 1, "app_passwords": 1}));
    assert_eq!(w.status(&again).await, StatusCode::UNAUTHORIZED);
    assert_eq!(w.opds().await, StatusCode::UNAUTHORIZED);
    assert_eq!(w.status(&w.admin).await, StatusCode::OK);

    let own = format!("/api/v1/users/{}/sign-out", w.admin_id);
    let r = w.post(&w.admin, &own, json!({})).await;
    assert_eq!(
        (r.status.as_u16(), r.error_code()),
        (409, "cannot_sign_out_self")
    );
    let r = w
        .post(&w.admin, "/api/v1/users/999/sign-out", json!({}))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let kid = w.app.token("kid", "phone").await;
    let r = w.post(&kid, &own, json!({})).await;
    assert_eq!((r.status.as_u16(), r.error_code()), (403, "admin_required"));
    assert_eq!(w.status(&w.admin).await, StatusCode::OK);
}

#[tokio::test]
async fn signing_out_everywhere_can_keep_this_device() {
    let w = World::new().await;
    // By cookie the CSRF header is needed.
    let r = w
        .app
        .send(Req::delete("/api/v1/auth/devices").cookie(&w.phone))
        .await;
    assert_eq!(r.error_code(), "csrf");
    assert_eq!(w.status(&w.laptop).await, StatusCode::OK);

    let r = w
        .app
        .send(
            Req::delete("/api/v1/auth/devices?keep_current=true")
                .cookie(&w.phone)
                .csrf(),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.set_cookie().is_none(), "still signed in here");
    assert_eq!(w.status(&w.phone).await, StatusCode::OK);
    assert_eq!(w.status(&w.laptop).await, StatusCode::UNAUTHORIZED);

    let laptop = w.app.token("kid", "laptop").await;
    let r = w
        .app
        .send(Req::delete("/api/v1/auth/devices").cookie(&w.phone).csrf())
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.set_cookie().unwrap().contains("Max-Age=0"));
    for token in [&w.phone, &laptop] {
        assert_eq!(w.status(token).await, StatusCode::UNAUTHORIZED);
    }
    // Only the caller's own sessions, and app passwords are not sessions.
    assert_eq!(w.status(&w.admin).await, StatusCode::OK);
    assert_eq!(w.opds().await, StatusCode::OK);
    let r = w
        .app
        .send(Req::delete("/api/v1/auth/devices?keep_current=maybe").bearer(&w.admin))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}
