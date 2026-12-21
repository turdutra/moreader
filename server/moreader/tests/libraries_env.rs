//! `MOREADER_LIBRARIES` creates libraries at startup, and a bad value stops the server.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn http(port: u16, request: &str) -> String {
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn server(config: &std::path::Path, port: u16, libraries: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_moreader"))
        .env("MOREADER_CONFIG_DIR", config)
        .env("MOREADER_BIND", format!("127.0.0.1:{port}"))
        .env("MOREADER_ADMIN_USER", "arthur")
        .env("MOREADER_ADMIN_PASSWORD", "a long enough password")
        .env("MOREADER_LIBRARIES", libraries)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn wait_until_up(port: u16) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while Instant::now() < deadline {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    panic!("the server did not start");
}

fn list_libraries(port: u16) -> String {
    let body = r#"{"username":"arthur","password":"a long enough password"}"#;
    let login = http(
        port,
        &format!(
            "POST /api/v1/auth/login HTTP/1.0\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    );
    let token = login
        .split("\"token\":\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| panic!("no token in {login}"))
        .to_owned();
    http(
        port,
        &format!(
            "GET /api/v1/libraries HTTP/1.0\r\nHost: x\r\nAuthorization: Bearer {token}\r\n\r\n"
        ),
    )
}

#[test]
fn libraries_from_the_environment_are_created_once() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let (books, audio) = (dir.path().join("books"), dir.path().join("audiobooks"));
    std::fs::create_dir(&books).unwrap();
    std::fs::create_dir(&audio).unwrap();
    let setting = format!(
        "Books={}|ebooks,Audiobooks={}/",
        books.display(),
        audio.display()
    );

    let mut listings = Vec::new();
    for _ in 0..2 {
        let port = free_port();
        let mut child = server(&config, port, &setting);
        wait_until_up(port);
        listings.push(list_libraries(port));
        child.kill().unwrap();
        child.wait().unwrap();
    }
    for listing in &listings {
        assert!(listing.starts_with("HTTP/1.0 200"), "{listing}");
        assert_eq!(listing.matches("\"name\":").count(), 2, "{listing}");
        assert!(
            listing.contains(&format!("\"root\":\"{}\"", books.display())),
            "{listing}"
        );
        assert!(
            listing.contains(&format!("\"root\":\"{}\"", audio.display())),
            "{listing}"
        );
        assert!(listing.contains("\"kind_hint\":\"ebooks\""), "{listing}");
    }
}

#[test]
fn a_missing_library_folder_stops_the_server_with_a_clear_message() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let missing = dir.path().join("not-mounted");
    let out = server(
        &config,
        free_port(),
        &format!("Books={}", missing.display()),
    )
    .wait_with_output()
    .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("MOREADER_LIBRARIES"), "{stderr}");
    assert!(stderr.contains("does not exist"), "{stderr}");
    assert!(stderr.contains("not-mounted"), "{stderr}");
}

#[test]
fn a_malformed_setting_stops_the_server_too() {
    let dir = tempfile::tempdir().unwrap();
    let out = server(&dir.path().join("config"), free_port(), "just-a-path")
        .wait_with_output()
        .unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("MOREADER_LIBRARIES") && stderr.contains("Name=/path"),
        "{stderr}"
    );
}

#[test]
fn a_dictionary_job_left_half_done_is_cleaned_up_at_startup() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let dictionaries = config.join("dictionaries");
    let download = dictionaries.join(".download/en.jsonl.part");
    let work = dictionaries.join(".en.sqlite.build");
    let import = dictionaries.join("import/en.jsonl");
    for file in [&download, &work, &import] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "half").unwrap();
    }
    let port = free_port();
    let mut child = server(&config, port, "");
    wait_until_up(port);
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!download.exists() && !work.exists());
    assert!(import.exists(), "the admin's own file stays");
}
