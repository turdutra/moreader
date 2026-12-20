mod common;

use axum::http::StatusCode;
use common::{App, PASSWORD, Req};
use serde_json::json;

async fn app_with_user() -> (App, String) {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    app.create_user(&admin, "reader", "user").await;
    let token = app.token("reader", "test").await;
    (app, token)
}

#[tokio::test]
async fn app_passwords_can_be_created_listed_and_revoked() {
    let (app, token) = app_with_user().await;

    let created = app
        .send(
            Req::post("/api/v1/auth/app-passwords")
                .bearer(&token)
                .json(json!({"name": "  Kobo ", "purpose": "any"})),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{:?}", created.json);
    let secret = created.json["secret"].as_str().unwrap().to_owned();
    assert_eq!(secret.len(), 20);
    assert_eq!(created.json["name"], "Kobo");
    assert_eq!(created.json["purpose"], "any");
    assert_eq!(created.json["username"], "reader");
    assert_eq!(created.json["last_used"], json!(null));
    let id = created.json["id"].as_i64().unwrap();

    // The secret is shown once: the list has no trace of it, and the database holds hashes only.
    let list = app
        .send(Req::get("/api/v1/auth/app-passwords").bearer(&token))
        .await;
    assert_eq!(list.status, StatusCode::OK);
    assert_eq!(list.json.as_array().unwrap().len(), 1);
    assert_eq!(list.json[0]["id"], id);
    assert!(list.json[0].get("secret").is_none());
    assert!(!String::from_utf8_lossy(&list.body).contains(&secret));
    let stored = db::app_passwords::list_for_user(app.db(), 2).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert!(!stored[0].secret_hash.contains(&secret));
    assert!(!format!("{:?}", stored[0]).contains(&stored[0].secret_hash));

    // Using it records `last_used`.
    let r = app.send(Req::get("/opds").basic("reader", &secret)).await;
    assert_eq!(r.status, StatusCode::OK);
    let list = app
        .send(Req::get("/api/v1/auth/app-passwords").bearer(&token))
        .await;
    assert!(list.json[0]["last_used"].as_i64().unwrap() > 0);

    // Revoking ends it at once.
    let gone = app
        .send(Req::delete(&format!("/api/v1/auth/app-passwords/{id}")).bearer(&token))
        .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT);
    let r = app.send(Req::get("/opds").basic("reader", &secret)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let again = app
        .send(Req::delete(&format!("/api/v1/auth/app-passwords/{id}")).bearer(&token))
        .await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn app_passwords_belong_to_their_user_and_need_a_session() {
    let (app, token) = app_with_user().await;
    let admin = app.token("admin", "x").await;
    let (id, secret) = app.app_password(&token, "Kobo", "opds").await;

    // Another user neither sees nor revokes it, and it is not theirs to use.
    let other = app
        .send(Req::get("/api/v1/auth/app-passwords").bearer(&admin))
        .await;
    assert_eq!(other.json, json!([]));
    let r = app
        .send(Req::delete(&format!("/api/v1/auth/app-passwords/{id}")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = app.send(Req::get("/opds").basic("admin", &secret)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // The routes need a session; an app password is no session.
    let r = app.send(Req::get("/api/v1/auth/app-passwords")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = app.send(Req::get("/api/v1/auth/me").bearer(&secret)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = app
        .send(Req::get("/api/v1/auth/me").basic("reader", &secret))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Cookie sessions need the CSRF header to create one.
    let r = app
        .send(
            Req::post("/api/v1/auth/app-passwords")
                .cookie(&token)
                .json(json!({"name": "x", "purpose": "any"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.error_code(), "csrf");
}

#[tokio::test]
async fn names_purposes_and_the_number_of_app_passwords_are_checked() {
    let (app, token) = app_with_user().await;
    for body in [
        json!({"name": "   ", "purpose": "any"}),
        json!({"name": "x".repeat(101), "purpose": "any"}),
        json!({"name": "bad\nname", "purpose": "any"}),
    ] {
        let r = app
            .send(
                Req::post("/api/v1/auth/app-passwords")
                    .bearer(&token)
                    .json(body),
            )
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
        assert_eq!(r.error_code(), "invalid_name");
    }
    let r = app
        .send(
            Req::post("/api/v1/auth/app-passwords")
                .bearer(&token)
                .json(json!({"name": "x", "purpose": "everything"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.error_code(), "invalid_request");

    for i in 0..25 {
        app.app_password(&token, &format!("app {i}"), "any").await;
    }
    let r = app
        .send(
            Req::post("/api/v1/auth/app-passwords")
                .bearer(&token)
                .json(json!({"name": "one too many", "purpose": "any"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "too_many_app_passwords");
}

#[tokio::test]
async fn basic_auth_takes_app_passwords_never_the_account_password() {
    let (app, token) = app_with_user().await;
    let (_, secret) = app.app_password(&token, "Reader", "opds").await;

    // No credentials: a Basic challenge.
    let r = app.send(Req::get("/opds")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(r.header("www-authenticate").starts_with("Basic realm="));

    // The account password is refused, as are a session token, a wrong user and a wrong secret.
    for (user, pass) in [
        ("reader", PASSWORD),
        ("reader", token.as_str()),
        ("admin", secret.as_str()),
        ("reader", "wrong"),
        ("nobody", secret.as_str()),
    ] {
        let r = app.send(Req::get("/opds").basic(user, pass)).await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{user}:{pass}");
    }
    // The session cookie does not open the catalogue either.
    let r = app.send(Req::get("/opds").cookie(&token)).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // The right pair works, and the user name is not case sensitive (as at login).
    for user in ["reader", "Reader"] {
        let r = app.send(Req::get("/opds").basic(user, &secret)).await;
        assert_eq!(r.status, StatusCode::OK, "{user}");
    }
}

#[tokio::test]
async fn the_purpose_limits_where_an_app_password_works() {
    let (app, token) = app_with_user().await;
    let (_, opds) = app.app_password(&token, "OPDS only", "opds").await;
    let (_, sync) = app.app_password(&token, "Sync only", "kosync").await;
    let (_, any) = app.app_password(&token, "Both", "any").await;

    let opds_ok = |secret: &str| {
        let secret = secret.to_owned();
        let app = &app;
        async move {
            app.send(Req::get("/opds").basic("reader", &secret))
                .await
                .status
        }
    };
    let sync_ok = |secret: &str| {
        let secret = secret.to_owned();
        let app = &app;
        async move {
            app.send(Req::get("/koreader/users/auth").kosync("reader", &secret))
                .await
                .status
        }
    };
    assert_eq!(opds_ok(&opds).await, StatusCode::OK);
    assert_eq!(opds_ok(&sync).await, StatusCode::UNAUTHORIZED);
    assert_eq!(opds_ok(&any).await, StatusCode::OK);
    assert_eq!(sync_ok(&opds).await, StatusCode::UNAUTHORIZED);
    assert_eq!(sync_ok(&sync).await, StatusCode::OK);
    assert_eq!(sync_ok(&any).await, StatusCode::OK);
}

#[tokio::test]
async fn wrong_app_passwords_are_rate_limited_apart_from_the_web_login() {
    let (app, token) = app_with_user().await;
    let (_, secret) = app.app_password(&token, "Reader", "any").await;
    let ip = "203.0.113.7";

    for _ in 0..5 {
        let r = app
            .send(Req::get("/opds").basic("reader", "wrong").ip(ip))
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    // Locked: even the right secret waits (and says for how long)...
    let r = app
        .send(Req::get("/opds").basic("reader", &secret).ip(ip))
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.error_code(), "too_many_attempts");
    assert!(r.header("retry-after").parse::<u64>().unwrap() > 0);
    // ...for KOReader sync too (same account and address)...
    let r = app
        .send(
            Req::get("/koreader/users/auth")
                .kosync("reader", &secret)
                .ip(ip),
        )
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    // ...but not from another address, and not the web login.
    let r = app
        .send(Req::get("/opds").basic("reader", &secret).ip("203.0.113.8"))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = app
        .send(
            Req::post("/api/v1/auth/login")
                .ip(ip)
                .json(json!({"username": "reader", "password": PASSWORD})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn a_success_clears_the_failures_of_the_account() {
    let (app, token) = app_with_user().await;
    let (_, secret) = app.app_password(&token, "Reader", "opds").await;
    for round in 0..3 {
        for _ in 0..4 {
            let r = app
                .send(
                    Req::get("/opds")
                        .basic("reader", "wrong")
                        .ip("198.51.100.1"),
                )
                .await;
            assert_eq!(r.status, StatusCode::UNAUTHORIZED, "round {round}");
        }
        let r = app
            .send(
                Req::get("/opds")
                    .basic("reader", &secret)
                    .ip("198.51.100.1"),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "round {round}");
    }
}
