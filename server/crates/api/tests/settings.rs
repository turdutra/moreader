//! The account's settings (ADR 0025): `GET/PATCH /api/v1/me/settings` and their place in the
//! changes feed. Each account sees and changes only its own.

mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use serde_json::{Value, json};

async fn get(lib: &Library, token: &str, uri: &str) -> Value {
    let r = lib.app.send(Req::get(uri).bearer(token)).await;
    assert_eq!(r.status, StatusCode::OK, "{uri}: {:?}", r.json);
    r.json
}

fn defaults() -> Value {
    json!({
        "ui_language": null,
        "appearance": null,
        "translation_target": null,
        "dictionaries": [],
        "setup_done": false,
        "library_filter": null,
        "library_sort": null,
        "keep_words": true
    })
}

#[tokio::test]
async fn a_new_account_has_chosen_nothing_and_keeps_what_it_then_chooses() {
    let lib = Library::new().await;
    assert_eq!(
        get(&lib, &lib.user, "/api/v1/me/settings").await,
        defaults()
    );

    let r = lib
        .app
        .send(
            Req::patch("/api/v1/me/settings")
                .bearer(&lib.user)
                .json(json!({
                    "ui_language": "pt-BR",
                    "appearance": "dark",
                    "translation_target": "pt",
                    "dictionaries": ["en", "fr", "en"],
                    "setup_done": true,
                    "keep_words": false
                })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    let chosen = json!({
        "ui_language": "pt-BR",
        "appearance": "dark",
        "translation_target": "pt",
        "dictionaries": ["en", "fr"],
        "setup_done": true,
        "library_filter": null,
        "library_sort": null,
        "keep_words": false
    });
    assert_eq!(r.json, chosen);
    assert_eq!(get(&lib, &lib.user, "/api/v1/me/settings").await, chosen);

    // Only what is sent changes; null forgets the translation language.
    let r = lib
        .app
        .send(
            Req::patch("/api/v1/me/settings")
                .bearer(&lib.user)
                .json(json!({"appearance": "system", "translation_target": null})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{:?}", r.json);
    assert_eq!(r.json["appearance"], "system");
    assert_eq!(r.json["translation_target"], Value::Null);
    assert_eq!(r.json["ui_language"], "pt-BR");
    assert_eq!(r.json["dictionaries"], json!(["en", "fr"]));

    // Another device of the same account learns of it from the changes feed, whatever its cursor.
    let changes = get(&lib, &lib.user, "/api/v1/me/changes?since=9999999999").await;
    assert_eq!(changes["settings"]["appearance"], "system");
    assert_eq!(changes["settings"]["ui_language"], "pt-BR");

    // The admin's account is its own: nothing of the other user's shows or changes.
    assert_eq!(
        get(&lib, &lib.admin, "/api/v1/me/settings").await,
        defaults()
    );
    let changes = get(&lib, &lib.admin, "/api/v1/me/changes").await;
    assert_eq!(changes["settings"], defaults());
}

#[tokio::test]
async fn bad_values_are_refused_and_change_nothing() {
    let lib = Library::new().await;
    let many: Vec<String> = (0..65).map(|_| "en".to_owned()).collect();
    // A value outside a fixed set does not parse (422, as everywhere); a bad code is 400.
    for body in [json!({"ui_language": "de"}), json!({"appearance": "sepia"})] {
        let r = lib
            .app
            .send(
                Req::patch("/api/v1/me/settings")
                    .bearer(&lib.user)
                    .json(body.clone()),
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{body}: {:?}",
            r.json
        );
    }
    for body in [
        json!({"translation_target": "../etc"}),
        json!({"dictionaries": ["en", "../x"]}),
        json!({"dictionaries": many}),
        json!({"appearance": "dark", "translation_target": "P"}),
    ] {
        let r = lib
            .app
            .send(
                Req::patch("/api/v1/me/settings")
                    .bearer(&lib.user)
                    .json(body.clone()),
            )
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{body}: {:?}", r.json);
    }
    assert_eq!(
        get(&lib, &lib.user, "/api/v1/me/settings").await,
        defaults()
    );
}

#[tokio::test]
async fn settings_need_a_session() {
    let lib = Library::new().await;
    let r = lib.app.send(Req::get("/api/v1/me/settings")).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = lib
        .app
        .send(Req::patch("/api/v1/me/settings").json(json!({"setup_done": true})))
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}
