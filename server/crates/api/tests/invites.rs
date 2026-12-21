//! One-time invite links (ADR 0021): the admin's routes, the public check and redeem, and what an
//! account made with an invite may see.

mod common;

use axum::http::StatusCode;
use common::{App, PASSWORD, Req, Res};
use db::{ItemKind, items, libraries, works};
use serde_json::{Value, json};

const DAY: i64 = 24 * 60 * 60;

async fn world() -> (App, String) {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    (app, admin)
}

async fn create(app: &App, admin: &str, body: Value) -> Res {
    app.send(Req::post("/api/v1/invites").bearer(admin).json(body))
        .await
}

/// A fresh invite with no limits: `(id, code)`.
async fn invite(app: &App, admin: &str) -> (i64, String) {
    let r = create(app, admin, json!({"expires_in_days": 7})).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    (
        r.json["id"].as_i64().unwrap(),
        r.json["code"].as_str().unwrap().to_owned(),
    )
}

async fn check(app: &App, code: &str) -> Res {
    app.send(Req::post("/api/v1/invite/check").json(json!({"code": code})))
        .await
}

fn redeem_req(code: &str, username: &str) -> Req {
    Req::post("/api/v1/invite/redeem").json(json!({
        "code": code, "username": username, "password": PASSWORD, "device_name": "phone"
    }))
}

async fn redeem(app: &App, code: &str, username: &str) -> Res {
    app.send(redeem_req(code, username)).await
}

async fn list(app: &App, admin: &str) -> Vec<Value> {
    let r = app.send(Req::get("/api/v1/invites").bearer(admin)).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    r.json.as_array().unwrap().clone()
}

async fn expire(app: &App, id: i64) {
    sqlx::query("UPDATE invites SET expires_at = unixepoch() - 1 WHERE id = ?")
        .bind(id)
        .execute(app.db().pool())
        .await
        .unwrap();
}

async fn user_count(app: &App) -> i64 {
    db::users::count(app.db()).await.unwrap()
}

#[tokio::test]
async fn the_admin_creates_lists_and_revokes() {
    let (app, admin) = world().await;
    for (days, ok) in [(1, true), (7, true), (30, true), (0, false), (2, false)] {
        let r = create(&app, &admin, json!({"expires_in_days": days})).await;
        if ok {
            assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
            let code = r.json["code"].as_str().unwrap();
            // 256 bits, URL-safe.
            assert_eq!(code.len(), 43);
            assert!(
                code.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            );
            assert_eq!(r.json["path"], format!("/invite/{code}"));
            let left = r.json["expires_at"].as_i64().unwrap()
                - i64::try_from(
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                )
                .unwrap();
            assert!((left - i64::from(days) * DAY).abs() < 60, "{left}");
        } else {
            assert_eq!(
                (r.status, r.error_code()),
                (StatusCode::BAD_REQUEST, "invalid_request")
            );
        }
    }

    let listed = list(&app, &admin).await;
    assert_eq!(listed.len(), 3);
    let first = &listed[0];
    assert_eq!(first["status"], "open");
    assert_eq!(first["created_by"], "admin");
    assert_eq!(first["library_access"], "all");
    // Neither the code nor its hash comes back.
    for key in ["code", "path", "token_hash"] {
        assert!(first.get(key).is_none(), "{key}");
    }

    let id = first["id"].as_i64().unwrap();
    let uri = format!("/api/v1/invites/{id}");
    let r = app.send(Req::delete(&uri).bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = app.send(Req::delete(&uri).bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(list(&app, &admin).await.len(), 2);
}

#[tokio::test]
async fn only_the_hash_of_a_code_is_stored() {
    let (app, admin) = world().await;
    let (_, code) = invite(&app, &admin).await;
    let stored: String = sqlx::query_scalar("SELECT token_hash FROM invites")
        .fetch_one(app.db().pool())
        .await
        .unwrap();
    assert_eq!(stored.len(), 64);
    assert_ne!(stored, code);
    assert!(!stored.contains(&code));
}

#[tokio::test]
async fn others_get_404_and_signed_out_visitors_401() {
    let (app, admin) = world().await;
    app.create_user(&admin, "kid", "user").await;
    let kid = app.token("kid", "t").await;
    let (id, _) = invite(&app, &admin).await;
    let uri = format!("/api/v1/invites/{id}");
    for req in [
        Req::get("/api/v1/invites").bearer(&kid),
        Req::post("/api/v1/invites")
            .bearer(&kid)
            .json(json!({"expires_in_days": 1})),
        Req::delete(&uri).bearer(&kid),
    ] {
        let r = app.send(req).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::NOT_FOUND, "not_found")
        );
    }
    let r = app.send(Req::get("/api/v1/invites")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    // A cookie session needs the CSRF header like everywhere else.
    let r = app
        .send(
            Req::post("/api/v1/invites")
                .cookie(&admin)
                .json(json!({"expires_in_days": 1})),
        )
        .await;
    assert_eq!((r.status, r.error_code()), (StatusCode::FORBIDDEN, "csrf"));
    assert_eq!(list(&app, &admin).await.len(), 1);
}

#[tokio::test]
async fn redeeming_creates_a_user_and_signs_it_in() {
    let (app, admin) = world().await;
    let (_, code) = invite(&app, &admin).await;
    let r = check(&app, &code).await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert!(r.json["expires_at"].as_i64().unwrap() > 0);

    let r = redeem(&app, &code, "  newbie ").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["user"]["username"], "newbie");
    assert_eq!(r.json["user"]["role"], "user");
    let token = r.json["token"].as_str().unwrap().to_owned();
    assert_eq!(r.cookie_token(), token);
    let cookie = r.set_cookie().unwrap();
    assert!(cookie.contains("HttpOnly") && cookie.contains("SameSite=Lax"));
    assert_eq!(app.me_status(&token).await, StatusCode::OK);
    let devices = app
        .send(Req::get("/api/v1/auth/devices").bearer(&token))
        .await;
    assert_eq!(devices.json[0]["name"], "phone");
    // And the password works.
    assert_eq!(
        app.login("newbie", PASSWORD, "again").await.status,
        StatusCode::OK
    );

    let listed = list(&app, &admin).await;
    assert_eq!(listed[0]["status"], "used");
    assert_eq!(listed[0]["used_by"], "newbie");
    assert!(listed[0]["used_at"].as_i64().is_some());
    // A used invite cannot be revoked: the account exists.
    let uri = format!("/api/v1/invites/{}", listed[0]["id"]);
    let r = app.send(Req::delete(&uri).bearer(&admin)).await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "invite_used")
    );
}

#[tokio::test]
async fn used_expired_revoked_and_unknown_codes_all_fail_the_same_way() {
    let (app, admin) = world().await;
    let (_, used) = invite(&app, &admin).await;
    assert_eq!(redeem(&app, &used, "one").await.status, StatusCode::CREATED);
    let (expired_id, expired) = invite(&app, &admin).await;
    expire(&app, expired_id).await;
    let (revoked_id, revoked) = invite(&app, &admin).await;
    let uri = format!("/api/v1/invites/{revoked_id}");
    app.send(Req::delete(&uri).bearer(&admin)).await;
    let unknown = "a".repeat(43);
    let oversized = "a".repeat(5000);

    let mut answers = Vec::new();
    for code in [
        &used,
        &expired,
        &revoked,
        &unknown,
        &oversized,
        &String::new(),
    ] {
        let c = check(&app, code).await;
        // Also with a bad name and password: the code is judged first.
        let r = app
            .send(
                Req::post("/api/v1/invite/redeem")
                    .json(json!({"code": code, "username": "a b", "password": "x"})),
            )
            .await;
        for res in [c, r] {
            assert_eq!(res.status, StatusCode::NOT_FOUND, "{:?}", res.json);
            assert!(res.set_cookie().is_none());
            answers.push(res.json.clone());
        }
    }
    assert!(answers.windows(2).all(|w| w[0] == w[1]), "{answers:?}");
    assert_eq!(user_count(&app).await, 2);
    let statuses: Vec<_> = list(&app, &admin)
        .await
        .iter()
        .map(|i| i["status"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(statuses, ["expired", "used"]);
}

#[tokio::test]
async fn a_refused_name_or_password_leaves_the_invite_unused() {
    let (app, admin) = world().await;
    let (_, code) = invite(&app, &admin).await;
    let r = redeem(&app, &code, "ADMIN").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::CONFLICT, "username_taken")
    );
    assert!(r.set_cookie().is_none());
    let r = redeem(&app, &code, "not a name").await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_username")
    );
    let r = app
        .send(
            Req::post("/api/v1/invite/redeem")
                .json(json!({"code": code, "username": "new", "password": "short"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(user_count(&app).await, 1);
    assert_eq!(list(&app, &admin).await[0]["status"], "open");
    assert_eq!(redeem(&app, &code, "new").await.status, StatusCode::CREATED);
}

#[tokio::test]
async fn of_two_redeems_at_once_exactly_one_wins() {
    let (app, admin) = world().await;
    for round in 0..5 {
        let (_, code) = invite(&app, &admin).await;
        let (first, second) = (format!("a{round}"), format!("b{round}"));
        let (a, b) = tokio::join!(redeem(&app, &code, &first), redeem(&app, &code, &second));
        let mut statuses = [a.status.as_u16(), b.status.as_u16()];
        statuses.sort_unstable();
        assert_eq!(statuses, [201, 404], "{:?} {:?}", a.json, b.json);
    }
    assert_eq!(user_count(&app).await, 6);
}

#[tokio::test]
async fn the_new_account_gets_exactly_the_invites_limits() {
    let (app, admin) = world().await;
    let db = app.db().clone();
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let mut libs = Vec::new();
    for (n, dir) in dirs.iter().enumerate() {
        let lib = libraries::create(&db, &format!("Lib {n}"), dir.path().to_str().unwrap(), None)
            .await
            .unwrap();
        libs.push(lib.id);
    }
    // (title, library, age rating)
    for (title, library, age) in [
        ("Shown", 0, Some("Teen")),
        ("Too adult", 0, Some("Mature 17+")),
        ("Unrated", 0, None),
        ("Other library", 1, Some("Everyone")),
    ] {
        let work = works::insert(
            &db,
            &works::NewWork {
                title: title.to_owned(),
                age_rating: age.map(str::to_owned),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        items::insert(
            &db,
            &items::NewItem {
                library_id: libs[library],
                work_id: work,
                kind: ItemKind::Epub,
                root_path: format!("{title}.epub"),
                duration_s: None,
                pages: None,
                files: Vec::new(),
            },
        )
        .await
        .unwrap();
    }

    let r = create(
        &app,
        &admin,
        json!({
            "expires_in_days": 1, "library_access": "some", "library_ids": [libs[0], libs[0]],
            "max_age_rating": "teen"
        }),
    )
    .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["library_ids"], json!([libs[0]]));
    assert_eq!(r.json["max_age_rating"], "Teen");
    // Like setting a user's first limit.
    assert_eq!(r.json["allow_unrated"], false);
    let code = r.json["code"].as_str().unwrap().to_owned();
    let listed = list(&app, &admin).await;
    assert_eq!(listed[0]["library_ids"], json!([libs[0]]));
    assert_eq!(listed[0]["max_age_rating"], "Teen");

    let r = redeem(&app, &code, "kid").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    let kid = r.json["token"].as_str().unwrap().to_owned();
    let works = app.send(Req::get("/api/v1/works").bearer(&kid)).await;
    let titles: Vec<&str> = works.json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, ["Shown"]);
    let users = app.send(Req::get("/api/v1/users").bearer(&admin)).await;
    let user = users
        .json
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "kid")
        .unwrap();
    assert_eq!(user["role"], "user");
    assert_eq!(user["library_access"], "some");
    assert_eq!(user["library_ids"], json!([libs[0]]));
    assert_eq!(user["max_age_rating"], "Teen");
    assert_eq!(user["allow_unrated"], false);
}

#[tokio::test]
async fn limits_that_cannot_be_meant_are_refused() {
    let (app, admin) = world().await;
    for body in [
        json!({"expires_in_days": 1, "library_ids": [1]}),
        json!({"expires_in_days": 1, "library_access": "all", "library_ids": [1]}),
        json!({"expires_in_days": 1, "library_access": "some", "library_ids": [999]}),
        json!({"expires_in_days": 1, "max_age_rating": "nonsense"}),
    ] {
        let r = create(&app, &admin, body.clone()).await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::BAD_REQUEST, "invalid_request"),
            "{body}"
        );
    }
    assert!(list(&app, &admin).await.is_empty());
}

#[tokio::test]
async fn an_admin_who_is_demoted_or_deleted_leaves_no_open_invites() {
    let (app, admin) = world().await;
    let other = app.create_user(&admin, "second", "admin").await;
    let third = app.create_user(&admin, "third", "admin").await;
    let second = app.token("second", "t").await;
    let third_token = app.token("third", "t").await;
    let (_, demoted) = invite(&app, &second).await;
    let (_, deleted) = invite(&app, &third_token).await;
    let (_, mine) = invite(&app, &admin).await;
    let r = app
        .send(
            Req::patch(&format!("/api/v1/users/{other}"))
                .bearer(&admin)
                .json(json!({"role": "user"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{third}")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    for code in [&demoted, &deleted] {
        assert_eq!(check(&app, code).await.status, StatusCode::NOT_FOUND);
    }
    assert_eq!(check(&app, &mine).await.status, StatusCode::OK);
    assert_eq!(list(&app, &admin).await.len(), 1);
}

#[tokio::test]
async fn failures_are_rate_limited_by_address() {
    let (app, admin) = world().await;
    let (_, code) = invite(&app, &admin).await;
    let guess = "g".repeat(43);
    let from = |ip: &str, code: &str| {
        Req::post("/api/v1/invite/check")
            .ip(ip)
            .json(json!({"code": code}))
    };
    // 20 failures (checks, redeems and taken names count alike); a good code in between does not
    // start the count again.
    for _ in 0..10 {
        let r = app.send(from("10.0.0.9", &guess)).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    let r = app.send(from("10.0.0.9", &code)).await;
    assert_eq!(r.status, StatusCode::OK);
    for _ in 0..5 {
        let r = app.send(redeem_req(&guess, "x").ip("10.0.0.9")).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND);
    }
    for _ in 0..5 {
        let r = app.send(redeem_req(&code, "admin").ip("10.0.0.9")).await;
        assert_eq!(r.status, StatusCode::CONFLICT);
    }
    for req in [
        from("10.0.0.9", &code),
        redeem_req(&code, "locked").ip("10.0.0.9"),
    ] {
        let r = app.send(req).await;
        assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(r.header("retry-after").parse::<u64>().unwrap() > 0);
    }
    // Others are not affected, nor is that address's login.
    let r = app.send(from("10.0.0.2", &code)).await;
    assert_eq!(r.status, StatusCode::OK);
    let r = app
        .send(
            Req::post("/api/v1/auth/login")
                .ip("10.0.0.9")
                .json(json!({"username": "admin", "password": PASSWORD})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn unknown_fields_are_refused_when_creating_and_redeeming() {
    let (app, admin) = world().await;
    // A misspelled limit is an error, not an unrestricted invite.
    let r = create(
        &app,
        &admin,
        json!({"expires_in_days": 7, "max_age": "Teen"}),
    )
    .await;
    assert!(r.status.is_client_error(), "{:?}", r.status);
    assert!(list(&app, &admin).await.is_empty());

    // A visitor cannot ask for more than the invite gives.
    let (_, code) = invite(&app, &admin).await;
    let users_before = user_count(&app).await;
    let r = app
        .send(Req::post("/api/v1/invite/redeem").json(json!({
            "code": code, "username": "mallory", "password": PASSWORD, "device_name": "phone",
            "role": "admin", "library_access": "all", "max_age_rating": null
        })))
        .await;
    assert!(r.status.is_client_error(), "{:?}", r.status);
    assert_eq!(user_count(&app).await, users_before);
    // The invite is still usable, and what it makes is a plain user.
    let r = redeem(&app, &code, "mallory").await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["user"]["role"], "user");
}
