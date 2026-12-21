//! Accounts and sessions over HTTP: setup, login, bearer and cookie auth, CSRF, rate limiting,
//! password change, devices, and the admin routes.

mod common;

use api::{AuthConfig, Bootstrap, LimiterConfig};
use axum::http::StatusCode;
use common::{App, PASSWORD, Req, test_config};
use serde_json::json;

// ---------------------------------------------------------------- first-run setup

#[tokio::test]
async fn setup_works_once_and_then_never_again() {
    let app = App::new().await;
    assert_eq!(
        app.send(Req::get("/api/v1/info")).await.json["setup_required"],
        true
    );

    let r = app
        .send(Req::post("/api/v1/setup").json(
            json!({"setup_code": app.setup_code, "username": " root ", "password": PASSWORD,
                       "device_name": "Laptop"}),
        ))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["user"]["username"], "root", "the name is trimmed");
    assert_eq!(r.json["user"]["role"], "admin");
    let token = r.json["token"].as_str().unwrap().to_owned();
    assert_eq!(token.len(), 43);
    assert_eq!(r.cookie_token(), token, "the cookie carries the same token");
    assert_eq!(app.me_status(&token).await, StatusCode::OK);

    assert_eq!(
        app.send(Req::get("/api/v1/info")).await.json["setup_required"],
        false
    );
    // Closed for good, with or without credentials.
    let again = app
        .send(
            Req::post("/api/v1/setup").json(
                json!({"setup_code": app.setup_code, "username": "evil", "password": PASSWORD}),
            ),
        )
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.error_code(), "setup_complete");
    let again =
        app.send(Req::post("/api/v1/setup").bearer(&token).json(
            json!({"setup_code": app.setup_code, "username": "evil2", "password": PASSWORD}),
        ))
        .await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    let users = app.send(Req::get("/api/v1/users").bearer(&token)).await;
    assert_eq!(users.json.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn setup_rejects_bad_input_and_creates_nobody() {
    let app = App::new().await;
    for (body, code) in [
        (
            json!({"username": "", "password": PASSWORD}),
            "invalid_username",
        ),
        (
            json!({"username": "a b", "password": PASSWORD}),
            "invalid_username",
        ),
        (
            json!({"username": "root", "password": "short"}),
            "password_too_short",
        ),
    ] {
        let mut body = body;
        body["setup_code"] = json!(app.setup_code);
        let r = app.send(Req::post("/api/v1/setup").json(body)).await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
        assert_eq!(r.error_code(), code);
    }
    assert_eq!(db::users::count(&app.state.db).await.unwrap(), 0);
}

#[tokio::test]
async fn concurrent_setups_create_only_one_admin() {
    let app = App::new().await;
    let request = |name: &str| {
        Req::post("/api/v1/setup")
            .json(json!({"setup_code": app.setup_code, "username": name, "password": PASSWORD}))
    };
    let (one, two) = (request("one"), request("two"));
    let (a, b) = tokio::join!(app.send(one), app.send(two));
    let mut statuses = [a.status, b.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(db::users::count(&app.state.db).await.unwrap(), 1);
}

#[tokio::test]
async fn the_environment_bootstrap_creates_an_admin_only_when_empty() {
    let app = App::new().await;
    let db = &app.state.db;
    assert_eq!(
        api::bootstrap_admin(db, None, None).await.unwrap(),
        Bootstrap::NotConfigured
    );
    assert!(api::bootstrap_admin(db, Some("root"), None).await.is_err());
    assert!(
        api::bootstrap_admin(db, Some("root"), Some("short"))
            .await
            .is_err()
    );
    assert_eq!(db::users::count(db).await.unwrap(), 0);

    assert_eq!(
        api::bootstrap_admin(db, Some("root"), Some(PASSWORD))
            .await
            .unwrap(),
        Bootstrap::Created
    );
    // From now on the variables are ignored, even with a different name or password.
    assert_eq!(
        api::bootstrap_admin(db, Some("other"), Some("another password"))
            .await
            .unwrap(),
        Bootstrap::UsersExist
    );
    assert_eq!(db::users::count(db).await.unwrap(), 1);

    let r = app.login("root", PASSWORD, "x").await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["user"]["role"], "admin");
    // And /setup is closed.
    let setup = app
        .send(
            Req::post("/api/v1/setup")
                .json(json!({"setup_code": app.setup_code, "username": "x", "password": PASSWORD})),
        )
        .await;
    assert_eq!(setup.status, StatusCode::CONFLICT);
}

// ---------------------------------------------------------------- login

#[tokio::test]
async fn login_returns_a_token_a_cookie_and_the_user() {
    let app = App::new().await;
    app.setup_admin().await;
    let r = app.login("ADMIN", PASSWORD, "Pixel 8").await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["user"]["username"], "admin");
    assert_eq!(r.json["user"]["role"], "admin");
    assert!(r.json["user"]["id"].as_i64().is_some());
    assert!(
        r.json["user"].get("password_hash").is_none(),
        "no hash in responses"
    );

    let cookie = r.set_cookie().unwrap();
    assert!(cookie.starts_with("moreader_session="), "{cookie}");
    assert!(cookie.contains("HttpOnly"), "{cookie}");
    assert!(cookie.contains("SameSite=Lax"), "{cookie}");
    assert!(cookie.contains("Path=/"), "{cookie}");
    assert!(!cookie.contains("Secure"), "plain HTTP: {cookie}");

    let https = app
        .send(
            Req::post("/api/v1/auth/login")
                .header("x-forwarded-proto", "https")
                .json(json!({"username": "admin", "password": PASSWORD})),
        )
        .await;
    assert!(https.set_cookie().unwrap().contains("; Secure"));
}

#[tokio::test]
async fn bad_logins_are_all_the_same_401() {
    let app = App::new().await;
    app.setup_admin().await;
    let wrong_password = app.login("admin", "not the password", "x").await;
    let unknown_user = app.login("nobody", PASSWORD, "x").await;
    assert_eq!(wrong_password.status, StatusCode::UNAUTHORIZED);
    assert_eq!(unknown_user.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_password.error_code(), "invalid_credentials");
    assert_eq!(
        wrong_password.json, unknown_user.json,
        "no hint about which usernames exist"
    );
    assert!(wrong_password.set_cookie().is_none());
}

#[tokio::test]
async fn malformed_requests_get_the_standard_json_error() {
    let app = App::new().await;
    let r = app
        .send(Req::post("/api/v1/auth/login").raw_body("application/json", "{not json"))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");
    assert!(r.json["message"].as_str().is_some());

    let r = app
        .send(Req::post("/api/v1/auth/login").json(json!({"username": "x"})))
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(r.error_code(), "invalid_request");

    let r = app
        .send(Req::post("/api/v1/auth/login").raw_body("text/plain", "hello"))
        .await;
    assert_eq!(r.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(r.error_code(), "invalid_request");
}

// ---------------------------------------------------------------- bearer and cookie

#[tokio::test]
async fn protected_routes_need_a_valid_session() {
    let app = App::new().await;
    let token = app.setup_admin().await;

    let none = app.send(Req::get("/api/v1/auth/me")).await;
    assert_eq!(none.status, StatusCode::UNAUTHORIZED);
    assert_eq!(none.error_code(), "unauthorized");
    assert!(none.headers.contains_key("www-authenticate"));

    for bad in ["nope", &"a".repeat(43)] {
        assert_eq!(app.me_status(bad).await, StatusCode::UNAUTHORIZED);
    }
    let basic = app
        .send(Req::get("/api/v1/auth/me").header("authorization", "Basic abc"))
        .await;
    assert_eq!(basic.status, StatusCode::UNAUTHORIZED);

    let ok = app.send(Req::get("/api/v1/auth/me").bearer(&token)).await;
    assert_eq!(ok.status, StatusCode::OK);
    assert_eq!(ok.json["username"], "admin");

    // The public routes stay public.
    assert_eq!(app.send(Req::get("/healthz")).await.status, StatusCode::OK);
    assert_eq!(
        app.send(Req::get("/api/v1/info")).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn the_cookie_authenticates_like_a_bearer_token() {
    let app = App::new().await;
    let token = app.setup_admin().await;
    // A GET needs no extra header.
    let r = app.send(Req::get("/api/v1/auth/me").cookie(&token)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["username"], "admin");
    // A cookie that is not a session is refused.
    let r = app.send(Req::get("/api/v1/auth/me").cookie("bogus")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn cookie_requests_that_change_state_need_the_csrf_header() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let new_user = json!({"username": "bob", "password": PASSWORD});

    // What a forged cross-site form post looks like: the browser adds the cookie, nothing else.
    for req in [
        Req::post("/api/v1/users")
            .cookie(&admin)
            .json(new_user.clone()),
        Req::post("/api/v1/auth/logout").cookie(&admin),
        Req::put("/api/v1/auth/password")
            .cookie(&admin)
            .json(json!({"current": PASSWORD, "new": "another password"})),
        Req::delete("/api/v1/auth/devices/1").cookie(&admin),
        Req::delete("/api/v1/users/99").cookie(&admin),
    ] {
        let r = app.send(req).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{:?}", r.json);
        assert_eq!(r.error_code(), "csrf");
    }
    assert_eq!(
        app.me_status(&admin).await,
        StatusCode::OK,
        "still signed in"
    );
    assert_eq!(db::users::count(&app.state.db).await.unwrap(), 1);

    // With the header the same request goes through.
    let r = app
        .send(
            Req::post("/api/v1/users")
                .cookie(&admin)
                .csrf()
                .json(new_user),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);

    // An empty header value does not count.
    let r = app
        .send(
            Req::post("/api/v1/auth/logout")
                .cookie(&admin)
                .header("x-requested-with", ""),
        )
        .await;
    assert_eq!(r.error_code(), "csrf");

    // Bearer requests need none: no browser sends that header on its own.
    let r = app
        .send(
            Req::post("/api/v1/users")
                .bearer(&admin)
                .json(json!({"username": "carol", "password": PASSWORD})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
}

#[tokio::test]
async fn a_bearer_header_takes_precedence_over_the_cookie() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    app.create_user(&admin, "bob", "user").await;
    let bob = app.token("bob", "phone").await;
    let r = app
        .send(Req::get("/api/v1/auth/me").bearer(&bob).cookie(&admin))
        .await;
    assert_eq!(r.json["username"], "bob");
    // A bad bearer is not rescued by a good cookie.
    let r = app
        .send(Req::get("/api/v1/auth/me").bearer("bad").cookie(&admin))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn logout_invalidates_the_token_and_clears_the_cookie() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let phone = app.token("admin", "phone").await;
    assert_eq!(app.me_status(&phone).await, StatusCode::OK);

    let r = app
        .send(Req::post("/api/v1/auth/logout").bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.set_cookie().unwrap().contains("Max-Age=0"));
    assert_eq!(app.me_status(&phone).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        app.me_status(&admin).await,
        StatusCode::OK,
        "other sessions stay"
    );

    // Logging out twice is a plain 401.
    let r = app
        .send(Req::post("/api/v1/auth/logout").bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Same through the cookie.
    let web = app.login("admin", PASSWORD, "Firefox").await.cookie_token();
    let r = app
        .send(Req::post("/api/v1/auth/logout").cookie(&web).csrf())
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        app.send(Req::get("/api/v1/auth/me").cookie(&web))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn the_database_holds_only_a_hash_of_the_token() {
    let app = App::new().await;
    let token = app.setup_admin().await;
    let devices = db::devices::list_for_user(&app.state.db, 1).await.unwrap();
    assert_eq!(devices.len(), 1);
    assert_ne!(devices[0].token_hash, token);
    assert_eq!(devices[0].token_hash.len(), 64, "hex SHA-256");
}

#[tokio::test]
async fn sessions_expire_when_idle_and_last_seen_is_refreshed() {
    let app = App::new().await;
    let token = app.setup_admin().await;
    let db = &app.state.db;
    let device_id = db::devices::list_for_user(db, 1).await.unwrap()[0].id;

    // Seen two minutes ago: a request refreshes last_seen.
    let now = now();
    db::devices::touch(db, device_id, now - 120).await.unwrap();
    assert_eq!(app.me_status(&token).await, StatusCode::OK);
    let seen = db::devices::list_for_user(db, 1).await.unwrap()[0].last_seen;
    assert!(seen >= now - 2, "last_seen was refreshed: {seen} vs {now}");

    // Idle for 91 days: the session is dead and its row is gone.
    db::devices::touch(db, device_id, now - 91 * 24 * 3600)
        .await
        .unwrap();
    assert_eq!(app.me_status(&token).await, StatusCode::UNAUTHORIZED);
    assert!(db::devices::list_for_user(db, 1).await.unwrap().is_empty());
}

fn now() -> i64 {
    i64::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap()
}

// ---------------------------------------------------------------- rate limiting

#[tokio::test]
async fn too_many_failed_logins_give_429_even_for_the_right_password() {
    let app = App::new().await;
    app.setup_admin().await;
    let attempt = |password: &'static str, name: &'static str, ip: &'static str| {
        app.send(
            Req::post("/api/v1/auth/login")
                .ip(ip)
                .json(json!({"username": name, "password": password})),
        )
    };
    for i in 0..5 {
        let r = attempt("wrong", "admin", "10.0.0.1").await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "attempt {i}");
    }
    let r = attempt("wrong", "admin", "10.0.0.1").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.error_code(), "too_many_attempts");
    let retry: u64 = r.headers["retry-after"].to_str().unwrap().parse().unwrap();
    assert!((1..=30).contains(&retry), "Retry-After {retry}");

    let r = attempt(PASSWORD, "admin", "10.0.0.1").await;
    assert_eq!(
        r.status,
        StatusCode::TOO_MANY_REQUESTS,
        "a lock that the right password opens would not slow guessing down"
    );
    // The username is matched ignoring case.
    let r = attempt(PASSWORD, "ADMIN", "10.0.0.1").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);

    // Other addresses and other usernames are not locked.
    assert_eq!(
        attempt(PASSWORD, "admin", "10.0.0.2").await.status,
        StatusCode::OK
    );
    assert_eq!(
        attempt("wrong", "someone-else", "10.0.0.1").await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn unknown_usernames_are_limited_too() {
    let app = App::new().await;
    for _ in 0..5 {
        app.login("ghost", "x", "x").await;
    }
    let r = app.login("ghost", "x", "x").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_successful_login_resets_the_failure_count() {
    let app = App::new().await;
    app.setup_admin().await;
    for _ in 0..4 {
        assert_eq!(
            app.login("admin", "wrong", "x").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        app.login("admin", PASSWORD, "x").await.status,
        StatusCode::OK
    );
    for _ in 0..4 {
        assert_eq!(
            app.login("admin", "wrong", "x").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
}

#[tokio::test]
async fn the_forwarded_address_is_ignored_unless_the_proxy_is_trusted() {
    let app = App::with_config(AuthConfig {
        trust_proxy: false,
        limiter: LimiterConfig::default(),
        ..test_config()
    })
    .await;
    // Every attempt claims a new address, but they all count against the same key.
    for i in 0..5 {
        let r = app
            .send(
                Req::post("/api/v1/auth/login")
                    .ip(&format!("10.0.0.{i}"))
                    .json(json!({"username": "ghost", "password": "x"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = app
        .send(
            Req::post("/api/v1/auth/login")
                .ip("10.9.9.9")
                .json(json!({"username": "ghost", "password": "x"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
}

/// Send `n` requests at once (each built by `make(i)`) and return their statuses.
async fn burst(
    app: &std::sync::Arc<App>,
    n: usize,
    make: impl Fn(usize) -> Req,
) -> Vec<StatusCode> {
    let tasks: Vec<_> = (0..n)
        .map(|i| {
            let app = app.clone();
            let req = make(i);
            tokio::spawn(async move { app.send(req).await.status })
        })
        .collect();
    let mut statuses = Vec::new();
    for task in tasks {
        statuses.push(task.await.unwrap());
    }
    statuses
}

fn count(statuses: &[StatusCode], wanted: StatusCode) -> usize {
    statuses.iter().filter(|s| **s == wanted).count()
}

#[tokio::test]
async fn a_burst_of_parallel_wrong_logins_verifies_at_most_max_failures() {
    // Before the check and the reservation were one step, all 40 passed the check and were
    // verified (40 times 401) before the first failure was recorded.
    let app = std::sync::Arc::new(
        App::with_config(AuthConfig {
            // Lift the per-address cap so that only the per-account limit is under test.
            limiter: LimiterConfig {
                max_in_flight_per_ip: 100,
                ..LimiterConfig::default()
            },
            ..test_config()
        })
        .await,
    );
    app.setup_admin().await;
    let statuses = burst(&app, 40, |_| {
        Req::post("/api/v1/auth/login")
            .ip("10.0.0.1")
            .json(json!({"username": "admin", "password": "wrong"}))
    })
    .await;
    let verified = count(&statuses, StatusCode::UNAUTHORIZED);
    let refused = count(&statuses, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        verified, 5,
        "exactly max_failures were verified: {statuses:?}"
    );
    assert_eq!(verified + refused, 40, "{statuses:?}");
    // And the key really is locked afterwards, even for the right password.
    let r = app
        .send(
            Req::post("/api/v1/auth/login")
                .ip("10.0.0.1")
                .json(json!({"username": "admin", "password": PASSWORD})),
        )
        .await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn a_burst_of_parallel_wrong_password_changes_verifies_at_most_max_failures() {
    let app = std::sync::Arc::new(App::new().await);
    let token = app.setup_admin().await;
    let statuses = burst(&app, 40, |_| {
        Req::put("/api/v1/auth/password")
            .bearer(&token)
            .ip("10.0.0.1")
            .json(json!({"current": "wrong", "new": "brand new password"}))
    })
    .await;
    let verified = count(&statuses, StatusCode::FORBIDDEN);
    assert!((1..=5).contains(&verified), "{statuses:?}");
    assert_eq!(
        verified + count(&statuses, StatusCode::TOO_MANY_REQUESTS),
        40,
        "{statuses:?}"
    );
}

#[tokio::test]
async fn parallel_logins_from_one_address_are_capped_even_for_different_usernames() {
    let app = std::sync::Arc::new(
        App::with_config(AuthConfig {
            limiter: LimiterConfig {
                max_in_flight_per_ip: 2,
                ..LimiterConfig::default()
            },
            ..test_config()
        })
        .await,
    );
    let statuses = burst(&app, 20, |i| {
        Req::post("/api/v1/auth/login")
            .ip("10.0.0.1")
            .json(json!({"username": format!("ghost{i}"), "password": "x"}))
    })
    .await;
    let verified = count(&statuses, StatusCode::UNAUTHORIZED);
    assert!((1..=2).contains(&verified), "{statuses:?}");
    assert_eq!(
        verified + count(&statuses, StatusCode::TOO_MANY_REQUESTS),
        20,
        "{statuses:?}"
    );
}

#[tokio::test]
async fn spraying_usernames_from_one_address_locks_the_address() {
    let app = App::with_config(AuthConfig {
        limiter: LimiterConfig {
            ip_max_failures: 3,
            ..LimiterConfig::default()
        },
        ..test_config()
    })
    .await;
    app.setup_admin().await;
    let attempt = |name: &str, password: &str, ip: &str| {
        app.send(
            Req::post("/api/v1/auth/login")
                .ip(ip)
                .json(json!({"username": name, "password": password})),
        )
    };
    // Three different usernames, one failure each: no single username is near its limit.
    for name in ["ghost1", "ghost2", "ghost3"] {
        assert_eq!(
            attempt(name, "x", "10.0.0.1").await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    let r = attempt("ghost4", "x", "10.0.0.1").await;
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(r.error_code(), "too_many_attempts");
    assert!(r.headers.contains_key("retry-after"));
    // The address is locked for everybody, even a right password for another account ...
    assert_eq!(
        attempt("admin", PASSWORD, "10.0.0.1").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    // ... and nobody else is affected.
    assert_eq!(
        attempt("admin", PASSWORD, "10.0.0.2").await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn a_busy_hashing_pool_answers_503_with_retry_after_and_counts_no_failure() {
    let app = App::with_config(AuthConfig {
        hash_slots: 0,
        hash_wait: std::time::Duration::from_millis(10),
        ..test_config()
    })
    .await;
    // Ten attempts, more than the limit allows: none of them is a failed password.
    for _ in 0..10 {
        let r = app.login("admin", PASSWORD, "x").await;
        assert_eq!(r.status, StatusCode::SERVICE_UNAVAILABLE, "{:?}", r.json);
        assert_eq!(r.error_code(), "server_busy");
        assert!(r.headers.contains_key("retry-after"));
    }
}

#[tokio::test]
async fn wrong_password_changes_do_not_lock_the_login_of_the_owner() {
    let app = App::new().await;
    let token = app.setup_admin().await;
    for _ in 0..5 {
        let r = app
            .send(
                Req::put("/api/v1/auth/password")
                    .bearer(&token)
                    .json(json!({"current": "wrong", "new": "brand new password"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN);
    }
    let r = app
        .send(
            Req::put("/api/v1/auth/password")
                .bearer(&token)
                .json(json!({"current": "wrong", "new": "brand new password"})),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::TOO_MANY_REQUESTS,
        "the change is locked"
    );
    assert_eq!(
        app.login("admin", PASSWORD, "x").await.status,
        StatusCode::OK,
        "but signing in is not (same name and address, different counters)"
    );
}

#[tokio::test]
async fn failed_logins_do_not_lock_the_password_change() {
    let app = App::new().await;
    let token = app.setup_admin().await;
    for _ in 0..5 {
        app.login("admin", "wrong", "x").await;
    }
    assert_eq!(
        app.login("admin", PASSWORD, "x").await.status,
        StatusCode::TOO_MANY_REQUESTS
    );
    let r = app
        .send(
            Req::put("/api/v1/auth/password")
                .bearer(&token)
                .json(json!({"current": PASSWORD, "new": "brand new password"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{:?}", r.json);
}

// ---------------------------------------------------------------- password change

#[tokio::test]
async fn changing_the_password() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let phone = app.token("admin", "phone").await;
    let change = |current: &str, new: &str| {
        Req::put("/api/v1/auth/password")
            .bearer(&phone)
            .json(json!({"current": current, "new": new}))
    };

    let r = app
        .send(change("wrong password", "brand new password"))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.error_code(), "wrong_password");
    let r = app.send(change(PASSWORD, "short")).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "password_too_short");
    assert_eq!(
        app.login("admin", PASSWORD, "x").await.status,
        StatusCode::OK,
        "nothing changed so far"
    );

    let r = app.send(change(PASSWORD, "brand new password")).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        app.login("admin", PASSWORD, "x").await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        app.login("admin", "brand new password", "x").await.status,
        StatusCode::OK
    );
    assert_eq!(
        app.me_status(&phone).await,
        StatusCode::OK,
        "this session stays"
    );
    assert_eq!(
        app.me_status(&admin).await,
        StatusCode::UNAUTHORIZED,
        "other sessions are signed out"
    );
}

#[tokio::test]
async fn wrong_current_passwords_count_towards_the_rate_limit() {
    let app = App::new().await;
    let token = app.setup_admin().await;
    let attempt = || {
        app.send(
            Req::put("/api/v1/auth/password")
                .bearer(&token)
                .json(json!({"current": "wrong", "new": "brand new password"})),
        )
    };
    for _ in 0..5 {
        assert_eq!(attempt().await.status, StatusCode::FORBIDDEN);
    }
    assert_eq!(attempt().await.status, StatusCode::TOO_MANY_REQUESTS);
}

// ---------------------------------------------------------------- devices

#[tokio::test]
async fn devices_lists_own_sessions_and_signs_them_out() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    app.create_user(&admin, "bob", "user").await;
    let phone = app.token("bob", "Pixel 8").await;
    let web = app
        .send(
            Req::post("/api/v1/auth/login")
                .header(
                    "user-agent",
                    "Mozilla/5.0 (X11; Linux x86_64; rv:130.0) Gecko/20100101 Firefox/130.0",
                )
                .json(json!({"username": "bob", "password": PASSWORD})),
        )
        .await;
    let web_cookie = web.cookie_token();
    app.token("admin", "admin laptop").await;

    let r = app
        .send(Req::get("/api/v1/auth/devices").bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let list = r.json.as_array().unwrap();
    assert_eq!(
        list.len(),
        2,
        "only bob's devices, not the admin's: {list:?}"
    );
    let by_name = |name: &str| list.iter().find(|d| d["name"] == name).unwrap().clone();
    let pixel = by_name("Pixel 8");
    let firefox = by_name("Firefox on Linux");
    assert_eq!(pixel["current"], true);
    assert_eq!(firefox["current"], false);
    assert!(pixel["last_seen"].as_i64().unwrap() > 0);
    assert!(pixel["created_at"].as_i64().unwrap() > 0);
    assert!(pixel.get("token_hash").is_none());

    // Seen from the web session, the flags swap.
    let r = app
        .send(Req::get("/api/v1/auth/devices").cookie(&web_cookie))
        .await;
    let seen: Vec<_> = r
        .json
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["current"] == true)
        .collect();
    assert_eq!(seen[0]["name"], "Firefox on Linux");

    // Sign the web session out from the phone.
    let id = firefox["id"].as_i64().unwrap();
    let r = app
        .send(Req::delete(&format!("/api/v1/auth/devices/{id}")).bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.set_cookie().is_none(), "not the current session");
    assert_eq!(
        app.send(Req::get("/api/v1/auth/me").cookie(&web_cookie))
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let r = app
        .send(Req::delete(&format!("/api/v1/auth/devices/{id}")).bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);

    // Someone else's device looks like it does not exist.
    let admin_device = db::devices::list_for_user(&app.state.db, 1).await.unwrap()[0].id;
    let r = app
        .send(Req::delete(&format!("/api/v1/auth/devices/{admin_device}")).bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    assert_eq!(app.me_status(&admin).await, StatusCode::OK);

    // Deleting the current device is a logout.
    let current = app
        .send(Req::get("/api/v1/auth/devices").bearer(&phone))
        .await
        .json[0]["id"]
        .as_i64()
        .unwrap();
    let r = app
        .send(Req::delete(&format!("/api/v1/auth/devices/{current}")).bearer(&phone))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.set_cookie().unwrap().contains("Max-Age=0"));
    assert_eq!(app.me_status(&phone).await, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_non_numeric_id_is_a_json_400() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let r = app
        .send(Req::delete("/api/v1/auth/devices/abc").bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert_eq!(r.error_code(), "invalid_request");
}

// ---------------------------------------------------------------- admin routes

#[tokio::test]
async fn admin_routes_are_forbidden_to_plain_users() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let bob_id = app.create_user(&admin, "bob", "user").await;
    let bob = app.token("bob", "phone").await;

    let r = app.send(Req::get("/api/v1/users").bearer(&bob)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    assert_eq!(r.error_code(), "admin_required");
    let r = app
        .send(
            Req::post("/api/v1/users")
                .bearer(&bob)
                .json(json!({"username": "mallory", "password": PASSWORD, "role": "admin"})),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = app.send(Req::delete("/api/v1/users/1").bearer(&bob)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{bob_id}")).bearer(&bob))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "not even themselves");

    // Not signed in at all: 401, not 403.
    assert_eq!(
        app.send(Req::get("/api/v1/users")).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(db::users::count(&app.state.db).await.unwrap(), 2);
}

#[tokio::test]
async fn an_admin_creates_lists_and_deletes_users() {
    let app = App::new().await;
    let admin = app.setup_admin().await;

    let r = app
        .send(
            Req::post("/api/v1/users")
                .bearer(&admin)
                .json(json!({"username": "Bob", "password": PASSWORD})),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(r.json["role"], "user", "the default role");
    assert!(r.json.get("password_hash").is_none() && r.json.get("password").is_none());
    let bob_id = r.json["id"].as_i64().unwrap();

    let dup = app
        .send(
            Req::post("/api/v1/users")
                .bearer(&admin)
                .json(json!({"username": "bOB", "password": PASSWORD})),
        )
        .await;
    assert_eq!(dup.status, StatusCode::CONFLICT);
    assert_eq!(dup.error_code(), "username_taken");

    for (body, code) in [
        (
            json!({"username": "x y", "password": PASSWORD}),
            "invalid_username",
        ),
        (
            json!({"username": "ok", "password": "short"}),
            "password_too_short",
        ),
    ] {
        let r = app
            .send(Req::post("/api/v1/users").bearer(&admin).json(body))
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
        assert_eq!(r.error_code(), code);
    }

    let list = app.send(Req::get("/api/v1/users").bearer(&admin)).await;
    let names: Vec<_> = list
        .json
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["username"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["admin", "Bob"]);

    // Bob can sign in, and loses his sessions the moment he is deleted.
    let bob = app.token("bob", "phone").await;
    assert_eq!(app.me_status(&bob).await, StatusCode::OK);
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{bob_id}")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(app.me_status(&bob).await, StatusCode::UNAUTHORIZED);
    assert_eq!(
        app.login("bob", PASSWORD, "x").await.status,
        StatusCode::UNAUTHORIZED
    );
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{bob_id}")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_admin_can_create_another_admin() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    app.create_user(&admin, "second", "admin").await;
    let second = app.token("second", "x").await;
    let r = app.send(Req::get("/api/v1/users").bearer(&second)).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn nobody_can_delete_themselves_or_the_last_admin() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let r = app.send(Req::get("/api/v1/auth/me").bearer(&admin)).await;
    let admin_id = r.json["id"].as_i64().unwrap();

    let r = app
        .send(Req::delete(&format!("/api/v1/users/{admin_id}")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.error_code(), "cannot_delete_self");

    // With a second admin, the first can delete the second but never ends up alone-and-deleted.
    let second_id = app.create_user(&admin, "second", "admin").await;
    let second = app.token("second", "x").await;
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{admin_id}")).bearer(&second))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "two admins: one may go");
    // `second` is now the last admin and cannot remove themselves either.
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{second_id}")).bearer(&second))
        .await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(
        db::users::count_admins(&app.state.db).await.unwrap(),
        1,
        "there is always an admin left"
    );
}
