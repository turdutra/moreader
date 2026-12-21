//! The SSRF guard of cover downloads, against local mock servers.
//!
//! `NamesUnchecked` lets the name `localhost` reach a mock server but still refuses IP literals,
//! which is how a redirect from "a public host" to `127.0.0.1` is simulated. `Strict` is what
//! production uses.

use matcher::CoverGuard;
use matcher::cover::{self, MAX_COVER_BYTES};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn jpeg() -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xE0];
    b.resize(3000, 7);
    b
}

fn localhost(server: &MockServer) -> String {
    let port = server.address().port();
    format!("http://localhost:{port}")
}

async fn get(guard: CoverGuard, url: &str) -> Result<cover::Downloaded, String> {
    let client = cover::client(guard).unwrap();
    cover::download(&client, guard, url, MAX_COVER_BYTES).await
}

async fn redirecting_to(target: String) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/cover.jpg"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", target.as_str()))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_redirect_to_a_loopback_address_is_refused() {
    let secret = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .mount(&secret)
        .await;
    let public = redirecting_to(format!("{}/secret.jpg", secret.uri())).await; // http://127.0.0.1:port

    let err = get(
        CoverGuard::NamesUnchecked,
        &format!("{}/cover.jpg", localhost(&public)),
    )
    .await
    .unwrap_err();
    assert!(err.contains("private or local"), "{err}");
    assert_eq!(
        secret.received_requests().await.unwrap().len(),
        0,
        "the internal server was never contacted"
    );
}

#[tokio::test]
async fn redirects_to_other_private_literals_are_refused_too() {
    for target in [
        "http://169.254.169.254/latest/meta-data/",
        "http://192.168.1.1/",
        "http://[::1]/",
        "http://[::ffff:10.0.0.1]/",
        "ftp://example.com/x.jpg",
    ] {
        let public = redirecting_to(target.to_owned()).await;
        let err = get(
            CoverGuard::NamesUnchecked,
            &format!("{}/cover.jpg", localhost(&public)),
        )
        .await
        .unwrap_err();
        assert!(err.contains("cover request failed"), "{target}: {err}");
    }
}

#[tokio::test]
async fn a_harmless_redirect_is_followed() {
    let server = MockServer::start().await;
    let base = localhost(&server);
    Mock::given(method("GET"))
        .and(path("/cover.jpg"))
        .respond_with(
            ResponseTemplate::new(302)
                .insert_header("location", format!("{base}/real.jpg").as_str()),
        )
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/real.jpg"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .mount(&server)
        .await;
    let image = get(CoverGuard::NamesUnchecked, &format!("{base}/cover.jpg"))
        .await
        .unwrap();
    assert_eq!(image.mime, "image/jpeg");
}

#[tokio::test]
async fn at_most_three_redirects_are_followed() {
    let server = MockServer::start().await;
    let base = localhost(&server);
    // /r0 -> /r1 -> /r2 -> /r3 -> /r4 -> image: four hops is one too many.
    for i in 0..4 {
        Mock::given(method("GET"))
            .and(path(format!("/r{i}")))
            .respond_with(
                ResponseTemplate::new(302)
                    .insert_header("location", format!("{base}/r{}", i + 1).as_str()),
            )
            .mount(&server)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/r4"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .mount(&server)
        .await;
    let err = get(CoverGuard::NamesUnchecked, &format!("{base}/r0"))
        .await
        .unwrap_err();
    assert!(err.contains("cover request failed"), "{err}");
    assert!(
        get(CoverGuard::NamesUnchecked, &format!("{base}/r1"))
            .await
            .is_ok(),
        "three hops are fine"
    );
}

#[tokio::test]
async fn the_strict_guard_refuses_loopback_by_address_and_by_name() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .mount(&server)
        .await;
    // By IP literal: refused before any request.
    let err = get(CoverGuard::Strict, &format!("{}/cover.jpg", server.uri()))
        .await
        .unwrap_err();
    assert!(err.contains("private or local"), "{err}");
    // By name: `localhost` resolves to loopback, which the resolver filters out, so there is
    // nothing the client could connect to (no connection to a checked name's other address).
    let err = get(
        CoverGuard::Strict,
        &format!("{}/cover.jpg", localhost(&server)),
    )
    .await
    .unwrap_err();
    assert!(err.contains("cover request failed"), "{err}");
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
}

#[tokio::test]
async fn the_disabled_guard_is_what_tests_use_for_mock_servers() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(jpeg()))
        .mount(&server)
        .await;
    assert!(
        get(CoverGuard::Disabled, &format!("{}/cover.jpg", server.uri()))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn a_cover_over_the_cap_is_refused_with_or_without_a_declared_length() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(vec![0xFF; MAX_COVER_BYTES + 1]))
        .mount(&server)
        .await;
    let err = get(CoverGuard::Disabled, &server.uri()).await.unwrap_err();
    assert!(err.contains("bigger than"), "{err}");

    // Chunked: no length up front, and it never ends.
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut request = [0u8; 1024];
        let _ = socket.read(&mut request).await;
        let _ = socket
            .write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n")
            .await;
        let mut chunk = b"10000\r\n".to_vec();
        chunk.extend(vec![0xFF; 0x10000]);
        chunk.extend(b"\r\n");
        while socket.write_all(&chunk).await.is_ok() {}
    });
    let err = get(CoverGuard::Disabled, &format!("http://{address}/"))
        .await
        .unwrap_err();
    assert!(err.contains("bigger than"), "{err}");
}
