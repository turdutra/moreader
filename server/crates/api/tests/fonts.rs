//! Fonts of one's own (ADR 0039, slice 7): `/api/v1/me/fonts`.

mod common;

use axum::http::StatusCode;
use common::{App, Req, Res};

/// The smallest file that passes as a TTF: a `head` table and a `name` table saying `family`.
fn font(family: &str) -> Vec<u8> {
    let text: Vec<u8> = family.encode_utf16().flat_map(u16::to_be_bytes).collect();
    let mut name = vec![0, 0, 0, 1, 0, 18];
    for v in [3u16, 1, 0x409, 1, text.len() as u16, 0] {
        name.extend(v.to_be_bytes());
    }
    name.extend(text);
    let mut out = vec![0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
    for (tag, offset, length) in [(b"head", 44, 4), (b"name", 48, name.len())] {
        out.extend(tag);
        out.extend([0; 4]);
        out.extend((offset as u32).to_be_bytes());
        out.extend((length as u32).to_be_bytes());
    }
    out.extend([0; 4]);
    out.extend(name);
    out
}

async fn upload(app: &App, token: &str, file_name: &str, bytes: &[u8]) -> Res {
    let mut body = format!(
        "--XX\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{file_name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
    )
    .into_bytes();
    body.extend(bytes);
    body.extend(b"\r\n--XX--\r\n");
    let req = Req::post("/api/v1/me/fonts")
        .bearer(token)
        .bytes_body("multipart/form-data; boundary=XX", body);
    app.send(req).await
}

#[tokio::test]
async fn a_font_is_kept_named_and_served_to_its_owner_only() {
    let app = App::new().await;
    let admin = app.setup_admin().await;
    let id = app.create_user(&admin, "ana", "user").await;
    let ana = app.token("ana", "test").await;

    let bytes = font("Literata");
    let r = upload(&app, &ana, "x.ttf", &bytes).await;
    assert_eq!(r.status, StatusCode::CREATED, "{:?}", r.json);
    assert_eq!(r.json["name"], "Literata");
    assert_eq!(r.json["format"], "ttf");
    assert_eq!(r.json["size"], bytes.len());
    let font_id = r.json["id"].as_i64().unwrap();
    let r = upload(&app, &ana, "x.ttf", &bytes).await;
    assert_eq!(r.json["name"], "Literata (2)");

    let uri = format!("/api/v1/me/fonts/{font_id}/file");
    let r = app.send(Req::get(&uri).bearer(&ana)).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, bytes);
    assert_eq!(r.header("content-type"), "font/ttf");
    assert_eq!(
        r.header("cache-control"),
        "private, max-age=31536000, immutable"
    );
    assert_eq!(r.header("x-content-type-options"), "nosniff");
    let etag = r.header("etag").to_owned();
    let r = app
        .send(Req::get(&uri).bearer(&ana).header("if-none-match", &etag))
        .await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);

    // Nobody else, admins included.
    let r = app.send(Req::get(&uri).bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let one = format!("/api/v1/me/fonts/{font_id}");
    let r = app.send(Req::delete(&one).bearer(&admin)).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = app.send(Req::get("/api/v1/me/fonts").bearer(&admin)).await;
    assert_eq!(r.json.as_array().unwrap().len(), 0);

    let stored = app.config.path().join(format!("fonts/{id}/{font_id}.ttf"));
    assert!(stored.is_file());
    let r = app.send(Req::delete(&one).bearer(&ana)).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(!stored.exists());

    // The folder goes with the account.
    let r = app
        .send(Req::delete(&format!("/api/v1/users/{id}")).bearer(&admin))
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(!app.config.path().join(format!("fonts/{id}")).exists());
}

#[tokio::test]
async fn bad_files_and_too_many_are_refused() {
    let app = App::new().await;
    let admin = app.setup_admin().await;

    let r = upload(&app, &admin, "a.ttf", b"<svg></svg>").await;
    assert_eq!(r.status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(r.error_code(), "unsupported_font");
    let mut big = font("Big");
    big.resize(5 * 1024 * 1024 + 1, 0);
    let r = upload(&app, &admin, "big.ttf", &big).await;
    assert_eq!(r.status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(r.error_code(), "font_too_large");

    // A nameless font takes the file's name, without its folders.
    let r = upload(&app, &admin, "../../My Font.otf", &font("")).await;
    assert_eq!(r.json["name"], "My Font", "{:?}", r.json);
    for _ in 1..10 {
        let r = upload(&app, &admin, "x.ttf", &font("F")).await;
        assert_eq!(r.status, StatusCode::CREATED);
    }
    let r = upload(&app, &admin, "x.ttf", &font("F")).await;
    assert_eq!(r.status, StatusCode::CONFLICT);
    assert_eq!(r.error_code(), "too_many_fonts");
}
