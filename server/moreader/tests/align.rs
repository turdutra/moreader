//! `moreader align --progress` as the server runs it (ADR 0040): a failure is a line on stdout.

use std::process::Command;

#[test]
fn a_failure_is_said_in_one_line() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("nothing");
    let out = Command::new(env!("CARGO_BIN_EXE_moreader"))
        .arg("align")
        .args(["--language", "en", "--progress", "--model"])
        .arg(&missing)
        .arg("--epub")
        .arg(&missing)
        .arg("--out")
        .arg(dir.path().join("out.json"))
        .arg("--audio")
        .arg(&missing)
        .output()
        .unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.starts_with("error cannot open "), "{said}");
    assert_eq!(said.lines().count(), 1, "{said}");
}
