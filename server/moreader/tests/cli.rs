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
