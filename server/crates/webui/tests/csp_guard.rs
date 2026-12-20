//! A guard against loosening `script-src` (ADR 0009).
//!
//! The reader shows each chapter in an iframe whose sandbox (`allow-same-origin allow-scripts` on
//! a same-origin `blob:` URL) is **not** a security boundary. The CSP is: it is inherited by the
//! chapter, and `script-src` is what stops a script inside a book. So `script-src` must stay
//! `'self'` plus `sha256-` hashes of our own inline bootstrap, never `'unsafe-inline'`,
//! `'unsafe-eval'`, `blob:`, `data:`, a host or `*`. These tests check the policy the server
//! sends ([`webui::DEFAULT_CSP`]) and the one in the real built `index.html`; a vitest does the
//! same for `web/vite.config.ts`.

use webui::{Assets, DEFAULT_CSP, EmbeddedAssets};

/// The directives that can run script: all must be `'self'` and hashes only.
const SCRIPT_DIRECTIVES: [&str; 4] = [
    "script-src",
    "script-src-elem",
    "script-src-attr",
    "worker-src",
];

fn directive<'a>(policy: &'a str, name: &str) -> Option<Vec<&'a str>> {
    policy.split(';').find_map(|d| {
        let mut words = d.split_whitespace();
        (words.next() == Some(name)).then(|| words.collect())
    })
}

fn is_hash(token: &str) -> bool {
    ["'sha256-", "'sha384-", "'sha512-"]
        .iter()
        .any(|p| token.starts_with(p))
        && token.ends_with('\'')
}

fn assert_scripts_are_locked_down(policy: &str, what: &str) {
    let script_src = directive(policy, "script-src")
        .unwrap_or_else(|| panic!("{what}: no script-src in {policy}"));
    assert_eq!(
        script_src.iter().filter(|t| **t == "'self'").count(),
        1,
        "{what}: script-src must contain 'self' exactly once: {script_src:?}"
    );
    for name in SCRIPT_DIRECTIVES {
        for token in directive(policy, name).unwrap_or_default() {
            assert!(
                token == "'self'" || is_hash(token),
                "{what}: {name} may only have 'self' and sha256 hashes, found {token}"
            );
        }
    }
    // Also spelled out, so that the failure names the culprit.
    for bad in [
        "'unsafe-inline'",
        "'unsafe-eval'",
        "'unsafe-hashes'",
        "'wasm-unsafe-eval'",
        "'strict-dynamic'",
        "blob:",
        "data:",
        "*",
        "https:",
        "http:",
    ] {
        assert!(
            !script_src.contains(&bad),
            "{what}: script-src must not allow {bad}"
        );
    }
    // Scripts fall back to default-src when script-src is missing; keep it clean as well.
    for token in directive(policy, "default-src").unwrap_or_default() {
        assert!(
            !token.starts_with("'unsafe-") && token != "*" && token != "blob:" && token != "data:",
            "{what}: default-src must not allow {token}"
        );
    }
}

/// The `content` of the page's `<meta http-equiv="content-security-policy">`.
fn meta_policy(html: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let at = lower
        .find("http-equiv=\"content-security-policy\"")
        .expect("index.html has a CSP <meta> tag (kit.csp in web/vite.config.ts)");
    let rest = &html[at..];
    let start = rest.find("content=\"").expect("the <meta> has content") + "content=\"".len();
    let end = rest[start..].find('"').expect("the content is closed");
    rest[start..start + end].to_owned()
}

#[test]
fn the_policy_the_server_sends_keeps_script_src_strict() {
    assert_scripts_are_locked_down(DEFAULT_CSP, "DEFAULT_CSP");
    assert_eq!(
        directive(DEFAULT_CSP, "script-src"),
        Some(vec!["'self'"]),
        "the server's own policy has no inline script, so no hashes either"
    );
}

#[test]
fn the_policy_in_the_built_index_html_keeps_script_src_strict() {
    let index = EmbeddedAssets
        .get("index.html")
        .expect("the web client is built and embedded (`just web-build`)");
    let html = String::from_utf8(index.data.into_owned()).unwrap();
    let policy = meta_policy(&html);
    assert_scripts_are_locked_down(&policy, "index.html <meta> CSP");
    let hashes = directive(&policy, "script-src")
        .unwrap()
        .into_iter()
        .filter(|t| is_hash(t))
        .count();
    assert!(
        hashes >= 1,
        "the bootstrap script is allowed by hash: {policy}"
    );
}

#[test]
fn the_checker_itself_catches_loosened_policies() {
    for bad in [
        "script-src 'self' 'unsafe-inline'",
        "script-src 'self' 'unsafe-eval'",
        "script-src 'self' blob:",
        "script-src 'self' data:",
        "script-src 'self' *",
        "script-src 'self' https://cdn.example",
        "script-src 'self'; worker-src blob:",
        "script-src 'self'; script-src-elem 'unsafe-inline'",
        "default-src 'self' 'unsafe-inline'; script-src 'self'",
        "script-src 'sha256-abc='",
        "img-src 'self'",
    ] {
        let result = std::panic::catch_unwind(|| assert_scripts_are_locked_down(bad, "bad"));
        assert!(result.is_err(), "{bad} should be refused");
    }
    assert_scripts_are_locked_down(
        "default-src 'self'; script-src 'self' 'sha256-AbC+/=='; style-src 'self' 'unsafe-inline'",
        "ok",
    );
}
