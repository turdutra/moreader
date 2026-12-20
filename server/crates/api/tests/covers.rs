mod common;

use axum::http::StatusCode;
use common::{Library, Req};
use image::{ImageFormat, Rgba, RgbaImage};

/// A PNG of `w` x `h` pixels, solid `color`.
fn png(w: u32, h: u32, color: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(w, h, Rgba(color));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn store(lib: &Library, work: i64, bytes: &[u8], mime: &str) {
    db::covers::store_cover(
        lib.app.db(),
        lib.app.config.path(),
        work,
        bytes,
        mime,
        "test",
        None,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_work_without_a_cover_gets_a_json_404() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    for uri in [
        format!("/api/v1/works/{work}/cover"),
        format!("/api/v1/works/{work}/cover?size=thumb"),
        "/api/v1/works/9999/cover".to_owned(),
    ] {
        let r = lib.get(&uri).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
        assert_eq!(r.error_code(), "no_cover", "{uri}");
    }
    let r = lib
        .get(&format!("/api/v1/works/{work}/cover?size=huge"))
        .await;
    assert_eq!(
        (r.status, r.error_code()),
        (StatusCode::BAD_REQUEST, "invalid_request")
    );
}

#[tokio::test]
async fn the_full_cover_is_served_with_cache_headers() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    let image = png(600, 900, [200, 30, 30, 255]);
    store(&lib, work, &image, "image/png").await;

    let r = lib.get(&format!("/api/v1/works/{work}/cover")).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-type"), "image/png");
    assert_eq!(r.header("cache-control"), "private, max-age=3600");
    assert_eq!(r.header("content-length"), image.len().to_string());
    assert!(r.header("etag").starts_with('"'));
    assert!(!r.header("last-modified").is_empty());
    assert_eq!(r.body, image);

    let r2 = lib
        .get(&format!("/api/v1/works/{work}/cover?size=full"))
        .await;
    assert_eq!(r2.body, image);

    // The list and the detail advertise the URL.
    let detail = lib.get(&format!("/api/v1/works/{work}")).await;
    assert_eq!(
        detail.json["cover_url"],
        format!("/api/v1/works/{work}/cover")
    );
    let list = lib.get("/api/v1/works").await;
    assert_eq!(
        list.json["items"][0]["cover_url"],
        format!("/api/v1/works/{work}/cover")
    );
}

#[tokio::test]
async fn revalidating_with_the_etag_gives_304() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &png(50, 50, [0, 0, 255, 255]), "image/png").await;
    let uri = format!("/api/v1/works/{work}/cover");
    let first = lib.get(&uri).await;
    let etag = first.header("etag").to_owned();

    let r = lib
        .app
        .send(
            Req::get(&uri)
                .bearer(&lib.user)
                .header("if-none-match", &etag),
        )
        .await;
    assert_eq!(r.status, StatusCode::NOT_MODIFIED);
    assert!(r.body.is_empty());
    assert_eq!(r.header("etag"), etag);
    assert_eq!(r.header("cache-control"), "private, max-age=3600");

    let other = lib
        .app
        .send(
            Req::get(&uri)
                .bearer(&lib.user)
                .header("if-none-match", "\"nope\""),
        )
        .await;
    assert_eq!(other.status, StatusCode::OK);

    let since = lib
        .app
        .send(
            Req::get(&uri)
                .bearer(&lib.user)
                .header("if-modified-since", first.header("last-modified")),
        )
        .await;
    assert_eq!(since.status, StatusCode::NOT_MODIFIED);

    // A 304 is never given to someone who is not signed in.
    let anonymous = lib
        .app
        .send(Req::get(&uri).header("if-none-match", &etag))
        .await;
    assert_eq!(anonymous.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn the_thumbnail_is_a_cached_jpeg_300_pixels_wide() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &png(900, 1200, [10, 200, 10, 255]), "image/png").await;
    let uri = format!("/api/v1/works/{work}/cover?size=thumb");
    let thumb_file = db::covers::thumbnail_path(lib.app.config.path(), work);
    assert!(!thumb_file.exists());

    let r = lib.get(&uri).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-type"), "image/jpeg");
    assert_eq!(r.header("cache-control"), "private, max-age=3600");
    let decoded = image::load_from_memory(&r.body).unwrap();
    assert_eq!(
        (decoded.width(), decoded.height()),
        (300, 400),
        "keeps the aspect ratio"
    );
    assert!(r.body.len() < 10_000);
    assert!(thumb_file.exists(), "cached on disk next to the original");
    let on_disk = std::fs::metadata(&thumb_file).unwrap().modified().unwrap();

    // The second request reuses the file (same bytes, same ETag, file not rewritten).
    let again = lib.get(&uri).await;
    assert_eq!(again.body, r.body);
    assert_eq!(again.header("etag"), r.header("etag"));
    assert_eq!(
        std::fs::metadata(&thumb_file).unwrap().modified().unwrap(),
        on_disk
    );
    let revalidated = lib
        .app
        .send(
            Req::get(&uri)
                .bearer(&lib.user)
                .header("if-none-match", r.header("etag")),
        )
        .await;
    assert_eq!(revalidated.status, StatusCode::NOT_MODIFIED);

    // The thumbnail has a different ETag from the full image.
    let full = lib.get(&format!("/api/v1/works/{work}/cover")).await;
    assert_ne!(full.header("etag"), r.header("etag"));
}

#[tokio::test]
async fn small_and_transparent_covers_are_not_enlarged_and_get_a_white_background() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &png(100, 150, [0, 0, 0, 0]), "image/png").await;
    let r = lib
        .get(&format!("/api/v1/works/{work}/cover?size=thumb"))
        .await;
    let decoded = image::load_from_memory(&r.body).unwrap().to_rgb8();
    assert_eq!((decoded.width(), decoded.height()), (100, 150));
    let p = decoded.get_pixel(50, 75);
    assert!(
        p.0.iter().all(|c| *c > 240),
        "fully transparent becomes white, got {p:?}"
    );
}

#[tokio::test]
async fn replacing_the_cover_replaces_the_thumbnail() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &png(600, 600, [255, 0, 0, 255]), "image/png").await;
    let uri = format!("/api/v1/works/{work}/cover?size=thumb");
    let red = lib.get(&uri).await;

    let mut jpeg = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(400, 400, image::Rgb([0, 0, 255]))
        .write_to(&mut jpeg, ImageFormat::Jpeg)
        .unwrap();
    store(&lib, work, &jpeg.into_inner(), "image/jpeg").await;

    let full = lib.get(&format!("/api/v1/works/{work}/cover")).await;
    assert_eq!(
        full.header("content-type"),
        "image/jpeg",
        "the new format is served"
    );
    let blue = lib.get(&uri).await;
    assert_ne!(blue.body, red.body);
    let px = image::load_from_memory(&blue.body)
        .unwrap()
        .to_rgb8()
        .get_pixel(10, 10)
        .0;
    assert!(px[2] > 200 && px[0] < 60, "{px:?}");
}

#[tokio::test]
async fn an_undecodable_cover_falls_back_to_the_original_for_thumbnails() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, b"this is not an image", "image/jpeg").await;
    let r = lib
        .get(&format!("/api/v1/works/{work}/cover?size=thumb"))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.body, b"this is not an image");
    assert_eq!(r.header("content-type"), "image/jpeg");
}

#[tokio::test]
async fn a_cover_row_whose_file_is_gone_is_a_404() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &png(10, 10, [1, 2, 3, 255]), "image/png").await;
    std::fs::remove_file(lib.app.config.path().join(format!("covers/{work}.png"))).unwrap();
    for size in ["full", "thumb"] {
        let r = lib
            .get(&format!("/api/v1/works/{work}/cover?size={size}"))
            .await;
        assert_eq!(
            (r.status, r.error_code()),
            (StatusCode::NOT_FOUND, "no_cover")
        );
    }
}

#[tokio::test]
async fn a_cover_row_that_points_outside_the_config_folder_is_refused() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    for path in ["../secret.png", "/etc/passwd"] {
        let row = db::covers::Cover {
            work_id: work,
            path: path.into(),
            source: "test".into(),
            width: None,
            height: None,
        };
        db::covers::set(lib.app.db(), &row).await.unwrap();
        let r = lib.get(&format!("/api/v1/works/{work}/cover")).await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{path}");
        assert_eq!(r.error_code(), "path_outside_library");
    }
}

#[tokio::test]
async fn covers_work_as_image_sources_with_the_session_cookie() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &png(20, 20, [9, 9, 9, 255]), "image/png").await;
    let login = lib.app.login("reader", common::PASSWORD, "browser").await;
    let cookie = login.cookie_token();
    // What `<img src>` sends: the cookie, no Authorization and no X-Requested-With.
    let r = lib
        .app
        .send(Req::get(&format!("/api/v1/works/{work}/cover")).cookie(&cookie))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.header("content-type"), "image/png");
}

#[tokio::test]
async fn a_cover_that_is_a_symlink_out_of_the_config_folder_is_refused() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside.path().join("secret.png"),
        png(10, 10, [1, 2, 3, 255]),
    )
    .unwrap();
    std::fs::create_dir_all(lib.app.config.path().join("covers")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("secret.png"),
        lib.app.config.path().join(format!("covers/{work}.png")),
    )
    .unwrap();
    let row = db::covers::Cover {
        work_id: work,
        path: format!("covers/{work}.png"),
        source: "test".into(),
        width: None,
        height: None,
    };
    db::covers::set(lib.app.db(), &row).await.unwrap();
    for size in ["full", "thumb"] {
        let r = lib
            .get(&format!("/api/v1/works/{work}/cover?size={size}"))
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{size}");
        assert_eq!(r.error_code(), "path_outside_library", "{size}");
    }
    // A normal cover in the same folder is fine.
    store(&lib, work, &png(10, 10, [1, 2, 3, 255]), "image/png").await;
    let r = lib.get(&format!("/api/v1/works/{work}/cover")).await;
    assert_eq!(r.status, StatusCode::OK);
}

#[tokio::test]
async fn a_broken_cover_leaves_a_marker_and_is_served_as_is() {
    let lib = Library::new().await;
    let work = lib.work("W", "A").await;
    store(&lib, work, &[b'x'; 500], "image/jpeg").await;
    let uri = format!("/api/v1/works/{work}/cover?size=thumb");
    let marker = db::covers::thumbnail_failed_path(lib.app.config.path(), work);
    assert!(!marker.exists());
    for _ in 0..2 {
        let r = lib.get(&uri).await;
        assert_eq!(r.status, StatusCode::OK);
        assert_eq!(r.body, [b'x'; 500]);
    }
    assert!(marker.exists(), "the failure is remembered on disk");
    assert!(!db::covers::thumbnail_path(lib.app.config.path(), work).exists());

    // A new cover clears the marker and gets its thumbnail.
    store(&lib, work, &png(600, 600, [5, 5, 5, 255]), "image/png").await;
    assert!(!marker.exists());
    let r = lib.get(&uri).await;
    assert_eq!(r.header("content-type"), "image/jpeg");
    assert_eq!(image::load_from_memory(&r.body).unwrap().width(), 300);
}
