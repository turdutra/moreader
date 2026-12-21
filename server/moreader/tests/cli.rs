//! Runs the real binary: the server creates its database, the helper subcommands do not.

use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

fn moreader(config_dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_moreader"));
    cmd.env("MOREADER_CONFIG_DIR", config_dir)
        .env("MOREADER_BIND", "127.0.0.1:1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

#[test]
fn openapi_and_healthcheck_do_not_open_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");

    let out = moreader(&config).arg("openapi").output().unwrap();
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("\"openapi\""));

    // Nothing listens on port 1, so this fails, but it must not create anything either.
    let out = moreader(&config).arg("healthcheck").output().unwrap();
    assert!(!out.status.success());

    assert!(!config.exists(), "no config folder, no database");
}

#[test]
fn the_server_creates_the_config_folder_and_the_database() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("a").join("config");
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();

    let mut child = moreader(&config)
        .env("MOREADER_BIND", format!("127.0.0.1:{port}"))
        .spawn()
        .unwrap();
    let db_file = config.join("moreader.db");
    let deadline = Instant::now() + Duration::from_secs(20);
    while !db_file.exists() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    let created = db_file.exists();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(created, "{} was not created", db_file.display());
}

/// One HTTP/1.0 request over a raw socket; returns the whole response text.
fn http(port: u16, request: &str) -> String {
    use std::io::{Read, Write};
    let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn post_json(port: u16, path: &str, body: &str) -> String {
    http(
        port,
        &format!(
            "POST {path} HTTP/1.0\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}

#[test]
fn the_admin_from_the_environment_can_log_in_and_setup_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();

    let mut child = moreader(&config)
        .env("MOREADER_BIND", format!("127.0.0.1:{port}"))
        .env("MOREADER_ADMIN_USER", "arthur")
        .env("MOREADER_ADMIN_PASSWORD", "a long enough password")
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut health = String::new();
    while !health.starts_with("HTTP/1.0 200") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            health = http(port, "GET /healthz HTTP/1.0\r\nHost: localhost\r\n\r\n");
        }
    }

    let login = post_json(
        port,
        "/api/v1/auth/login",
        r#"{"username":"arthur","password":"a long enough password"}"#,
    );
    let setup = post_json(
        port,
        "/api/v1/setup",
        r#"{"setup_code":"AAAA-AAAA-AAAA","username":"evil","password":"another long password"}"#,
    );
    assert!(!config.join("setup-code.txt").exists());
    child.kill().unwrap();
    child.wait().unwrap();

    assert!(health.starts_with("HTTP/1.0 200"), "{health}");
    assert!(login.starts_with("HTTP/1.0 200"), "{login}");
    assert!(login.contains("\"role\":\"admin\""), "{login}");
    assert!(login.contains("set-cookie: moreader_session="), "{login}");
    assert!(setup.starts_with("HTTP/1.0 409"), "{setup}");
}

/// Start the server on a free port and wait until it answers.
fn serve(config: &Path) -> (std::process::Child, u16) {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let child = moreader(config)
        .env("MOREADER_BIND", format!("127.0.0.1:{port}"))
        .env_remove("RUST_LOG")
        .env_remove("MOREADER_ADMIN_USER")
        .env_remove("MOREADER_ADMIN_PASSWORD")
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
        assert!(Instant::now() < deadline, "the server did not start");
        std::thread::sleep(Duration::from_millis(100));
    }
    (child, port)
}

#[test]
fn a_fresh_server_logs_a_setup_code_once_and_asks_for_it() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config");
    let (mut child, port) = serve(&config);
    let file = config.join("setup-code.txt");
    let code = std::fs::read_to_string(&file).unwrap().trim().to_owned();
    let mode = std::fs::metadata(&file).unwrap().permissions().mode();

    let setup = |code: &str| {
        post_json(
            port,
            "/api/v1/setup",
            &format!(
                r#"{{"setup_code":"{code}","username":"arthur","password":"a long enough password"}}"#
            ),
        )
    };
    let wrong = setup("AAAA-AAAA-AAAA");
    let right = setup(&code);
    let file_left = file.exists();
    child.kill().unwrap();
    let out = child.wait_with_output().unwrap();
    let log = String::from_utf8_lossy(&out.stdout);

    assert_eq!(code.len(), 14, "{code}");
    assert_eq!(mode & 0o777, 0o600);
    assert!(wrong.starts_with("HTTP/1.0 403"), "{wrong}");
    assert!(wrong.contains("wrong_setup_code"), "{wrong}");
    assert!(right.starts_with("HTTP/1.0 201"), "{right}");
    assert!(!file_left, "the used code is deleted");
    assert_eq!(log.matches(&code).count(), 1, "{log}");

    // With users, the next start makes no code.
    let (mut child, _) = serve(&config);
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(!file.exists());
}
