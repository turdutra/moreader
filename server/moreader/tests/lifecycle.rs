//! Starting and stopping the real server when something is in the way.

mod common;

use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn server(config: &Path, port: u16, libraries: &str) -> Child {
    Command::new(env!("CARGO_BIN_EXE_moreader"))
        .env("MOREADER_CONFIG_DIR", config)
        .env("MOREADER_BIND", format!("127.0.0.1:{port}"))
        .env("MOREADER_LIBRARIES", libraries)
        .env("MOREADER_AUTO_MATCH", "0")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// True when it answers, false when it ended instead.
fn comes_up(child: &mut Child, port: u16) -> bool {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        if common::answers(port) {
            return true;
        }
        if child.try_wait().unwrap().is_some() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    child.kill().unwrap();
    panic!("the server neither starts nor stops");
}

fn kill(mut child: Child) {
    child.kill().unwrap();
    child.wait().unwrap();
}

/// One dataset that is not mounted must not take the other libraries and the accounts away.
#[test]
fn a_known_library_whose_folder_is_gone_does_not_stop_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let (config, books) = (dir.path().join("config"), dir.path().join("books"));
    std::fs::create_dir(&books).unwrap();
    // As people write it, with a slash at the end.
    let setting = format!("Books={}/", books.display());
    for there in [true, false] {
        if !there {
            std::fs::remove_dir(&books).unwrap();
        }
        let port = free_port();
        let mut child = server(&config, port, &setting);
        assert!(comes_up(&mut child, port), "the folder is there: {there}");
        kill(child);
    }
}

/// `docker stop` kills after 10 seconds: a client that never finishes must not make it come to that.
#[test]
fn a_stop_does_not_wait_for_a_client_that_does_not_finish() {
    let dir = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut child = server(&dir.path().join("config"), port, "");
    assert!(comes_up(&mut child, port));

    let mut half = TcpStream::connect(("127.0.0.1", port)).unwrap();
    half.write_all(
        b"POST /api/v1/auth/login HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n\
          Content-Length: 1000\r\n\r\n{",
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let asked = Instant::now();
    let sent = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if asked.elapsed() > Duration::from_secs(9) {
            kill(child);
            panic!("still running after 9 seconds");
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status}");
    drop(half);
}
