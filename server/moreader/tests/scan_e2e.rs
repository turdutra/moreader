//! The whole server, as a process: libraries are scanned (at startup, or when an admin asks), the
//! books show up in the API with covers, and their files can be downloaded with Range requests.
//! The library is a temporary copy of `fixtures/library` (run `just fixtures` first).

use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

const PASSWORD: &str = "a long enough password";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// The fixtures copied to `dest`, made to look an hour old (the scanner skips files that were
/// modified in the last minute, because they may still be being copied).
fn copy_fixtures(dest: &Path) {
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), &target).unwrap();
                fs::File::options()
                    .write(true)
                    .open(&target)
                    .unwrap()
                    .set_modified(SystemTime::now() - Duration::from_secs(3600))
                    .unwrap();
            }
        }
    }
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/library");
    assert!(
        source.is_dir(),
        "fixtures/library/ is missing: run `just fixtures` first (CI does this before `just test`)"
    );
    copy(&source, dest);
}

/// A running server that is killed when this goes out of scope.
struct Server {
    child: Child,
    port: u16,
    log: PathBuf,
}

impl Server {
    fn start(config: &Path, env: &[(&str, &str)]) -> Self {
        let port = free_port();
        let log = config.with_extension("log");
        let mut command = Command::new(env!("CARGO_BIN_EXE_moreader"));
        command
            .env("MOREADER_CONFIG_DIR", config)
            .env("MOREADER_BIND", format!("127.0.0.1:{port}"))
            .env("MOREADER_ADMIN_USER", "arthur")
            .env("MOREADER_ADMIN_PASSWORD", PASSWORD)
            // No periodic rescan: the tests ask for the scans they want.
            .env("MOREADER_RESCAN_MINUTES", "0")
            .stdout(Stdio::null())
            .stderr(fs::File::create(&log).unwrap());
        for (key, value) in env {
            command.env(key, value);
        }
        let server = Self {
            child: command.spawn().unwrap(),
            port,
            log,
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        while TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < deadline, "the server did not start");
            std::thread::sleep(Duration::from_millis(100));
        }
        server
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if std::thread::panicking() {
            let log = fs::read_to_string(&self.log).unwrap_or_default();
            eprintln!("--- server log ---\n{log}");
        }
    }
}

struct Response {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Response {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|e| panic!("not JSON ({e}): {}", String::from_utf8_lossy(&self.body)))
    }
}

impl Server {
    /// One HTTP/1.0 request (the server closes the connection after the answer).
    fn request(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        extra_headers: &[(&str, &str)],
        body: Option<&Value>,
    ) -> Response {
        let body = body.map(Value::to_string).unwrap_or_default();
        let mut request = format!("{method} {path} HTTP/1.0\r\nHost: localhost\r\n");
        if let Some(token) = token {
            request += &format!("Authorization: Bearer {token}\r\n");
        }
        for (name, value) in extra_headers {
            request += &format!("{name}: {value}\r\n");
        }
        if !body.is_empty() {
            request += &format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            );
        }
        request += "\r\n";
        request += &body;

        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(30)))
            .unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).unwrap();

        let split = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .unwrap_or_else(|| panic!("no header end in {} bytes", raw.len()));
        let head = String::from_utf8_lossy(&raw[..split]).into_owned();
        let mut lines = head.lines();
        let status = lines
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| panic!("bad status line in {head}"));
        let headers = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
            .collect();
        Response {
            status,
            headers,
            body: raw[split + 4..].to_vec(),
        }
    }

    fn login(&self) -> String {
        let r = self.request(
            "POST",
            "/api/v1/auth/login",
            None,
            &[],
            Some(&json!({"username": "arthur", "password": PASSWORD})),
        );
        assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
        r.json()["token"].as_str().unwrap().to_owned()
    }

    fn get(&self, path: &str, token: &str) -> Response {
        self.request("GET", path, Some(token), &[], None)
    }

    /// Wait until the library has finished a scan whose summary satisfies `done`.
    fn wait_for_scan(&self, token: &str, library: i64, done: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let r = self.get(&format!("/api/v1/libraries/{library}/scan"), token);
            assert_eq!(r.status, 200, "{}", String::from_utf8_lossy(&r.body));
            let status = r.json();
            if status["state"] == "idle" && !status["last_finished"].is_null() && done(&status) {
                return status;
            }
            assert!(
                Instant::now() < deadline,
                "the scan did not finish: {status}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// The five fixture works are listed, one has a cover, and a file can be fetched in parts.
    fn check_the_library_is_browsable(&self, token: &str) {
        let page = self.get("/api/v1/works?limit=50", token);
        assert_eq!(page.status, 200);
        let page = page.json();
        assert_eq!(page["total"], 5, "{page}");
        let works = page["items"].as_array().unwrap();
        assert_eq!(works.len(), 5);

        // A cover is an image, in full and as a thumbnail.
        let with_cover = works
            .iter()
            .find(|w| !w["cover_url"].is_null())
            .unwrap_or_else(|| panic!("no work has a cover: {page}"));
        let url = with_cover["cover_url"].as_str().unwrap();
        let cover = self.get(url, token);
        assert_eq!(cover.status, 200);
        assert!(
            cover.header("content-type").unwrap().starts_with("image/"),
            "{:?}",
            cover.header("content-type")
        );
        let jpeg_or_png = cover.body.starts_with(&[0xff, 0xd8, 0xff])
            || cover.body.starts_with(&[0x89, b'P', b'N', b'G']);
        assert!(jpeg_or_png, "{} bytes", cover.body.len());
        let thumb = self.get(&format!("{url}?size=thumb"), token);
        assert_eq!(thumb.status, 200);
        assert_eq!(thumb.header("content-type"), Some("image/jpeg"));

        // A file: the first 100 bytes with a Range request.
        let work = self
            .get(&format!("/api/v1/works/{}", with_cover["id"]), token)
            .json();
        let item = work["items"][0]["id"].as_i64().unwrap();
        let files = self
            .get(&format!("/api/v1/items/{item}/files"), token)
            .json();
        let file = &files.as_array().unwrap()[0];
        let size = file["size"].as_i64().unwrap();
        assert!(size > 100, "{file}");
        let part = self.request(
            "GET",
            file["content_url"].as_str().unwrap(),
            Some(token),
            &[("Range", "bytes=0-99")],
            None,
        );
        assert_eq!(part.status, 206);
        assert_eq!(part.body.len(), 100);
        assert_eq!(
            part.header("content-range"),
            Some(format!("bytes 0-99/{size}").as_str())
        );
        let whole = self.get(file["content_url"].as_str().unwrap(), token);
        assert_eq!(whole.status, 200);
        assert_eq!(whole.body.len() as i64, size);
        assert_eq!(
            whole.body[..100],
            part.body[..],
            "the part is the start of the file"
        );
    }
}

#[test]
fn an_admin_scans_a_library_and_the_books_can_be_browsed_and_downloaded() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("library");
    copy_fixtures(&library);
    let server = Server::start(&dir.path().join("config"), &[]);
    let token = server.login();

    // A library added through the API is not scanned by itself.
    let created = server.request(
        "POST",
        "/api/v1/libraries",
        Some(&token),
        &[],
        Some(&json!({"name": "Fixtures", "root": library.to_str().unwrap()})),
    );
    assert_eq!(
        created.status,
        201,
        "{}",
        String::from_utf8_lossy(&created.body)
    );
    let id = created.json()["id"].as_i64().unwrap();
    let status = server
        .get(&format!("/api/v1/libraries/{id}/scan"), &token)
        .json();
    assert_eq!(status["state"], "idle");
    assert!(status["last_finished"].is_null(), "{status}");
    assert_eq!(server.get("/api/v1/works", &token).json()["total"], 0);

    let accepted = server.request(
        "POST",
        &format!("/api/v1/libraries/{id}/scan"),
        Some(&token),
        &[],
        None,
    );
    assert_eq!(accepted.status, 202);
    let status = server.wait_for_scan(&token, id, |_| true);
    assert_eq!(status["last_error"], Value::Null, "{status}");
    let summary = &status["last_summary"];
    assert_eq!(
        (
            summary["new_works"].as_i64(),
            summary["new_files"].as_i64(),
            summary["errors"].as_i64()
        ),
        (Some(5), Some(6), Some(0)),
        "{status}"
    );
    server.check_the_library_is_browsable(&token);

    // Scanning again finds everything as it was.
    server.request(
        "POST",
        &format!("/api/v1/libraries/{id}/scan"),
        Some(&token),
        &[],
        None,
    );
    let status = server.wait_for_scan(&token, id, |s| s["last_summary"]["new_works"] == 0);
    assert_eq!(status["last_summary"]["unchanged"], 6, "{status}");
    assert_eq!(server.get("/api/v1/works", &token).json()["total"], 5);
}

#[test]
fn libraries_from_the_environment_are_scanned_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("library");
    copy_fixtures(&library);
    let setting = format!("Fixtures={}", library.display());
    let server = Server::start(
        &dir.path().join("config"),
        &[("MOREADER_LIBRARIES", &setting)],
    );
    let token = server.login();

    let libraries = server.get("/api/v1/libraries", &token).json();
    let id = libraries[0]["id"].as_i64().unwrap();
    let status = server.wait_for_scan(&token, id, |_| true);
    assert_eq!(status["last_summary"]["new_works"], 5, "{status}");
    server.check_the_library_is_browsable(&token);
}

#[test]
fn a_library_folder_that_vanishes_is_reported_not_emptied() {
    let dir = tempfile::tempdir().unwrap();
    let library = dir.path().join("library");
    copy_fixtures(&library);
    let setting = format!("Fixtures={}", library.display());
    let server = Server::start(
        &dir.path().join("config"),
        &[("MOREADER_LIBRARIES", &setting)],
    );
    let token = server.login();
    let id = server.get("/api/v1/libraries", &token).json()[0]["id"]
        .as_i64()
        .unwrap();
    server.wait_for_scan(&token, id, |_| true);

    // The share is unmounted: the next scan fails and nothing becomes missing.
    let moved = dir.path().join("library-away");
    fs::rename(&library, &moved).unwrap();
    server.request(
        "POST",
        &format!("/api/v1/libraries/{id}/scan"),
        Some(&token),
        &[],
        None,
    );
    let status = server.wait_for_scan(&token, id, |s| !s["last_error"].is_null());
    assert!(
        status["last_error"]
            .as_str()
            .unwrap()
            .contains("cannot be scanned"),
        "{status}"
    );
    assert_eq!(
        status["last_summary"]["new_works"], 5,
        "the last good summary stays"
    );
    let works = server.get("/api/v1/works", &token).json();
    assert_eq!(works["total"], 5);
    assert!(
        works["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w["missing"] == false),
        "{works}"
    );

    // And it recovers when the folder is back.
    fs::rename(&moved, &library).unwrap();
    server.request(
        "POST",
        &format!("/api/v1/libraries/{id}/scan"),
        Some(&token),
        &[],
        None,
    );
    let status = server.wait_for_scan(&token, id, |s| s["last_error"].is_null());
    assert_eq!(status["last_summary"]["unchanged"], 6, "{status}");
}

#[test]
fn a_bad_rescan_interval_stops_the_server_with_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_moreader"))
        .env("MOREADER_CONFIG_DIR", dir.path().join("config"))
        .env("MOREADER_BIND", "127.0.0.1:0")
        .env("MOREADER_RESCAN_MINUTES", "often")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("MOREADER_RESCAN_MINUTES"), "{stderr}");
}
