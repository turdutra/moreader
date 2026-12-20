//! Send to e-reader (ADR 0014): mail a book to one of the user's saved e-reader addresses.
//!
//! The mail is sent by `lettre` with rustls (pure Rust, no OpenSSL) through the SMTP server of the
//! administrator, set with environment variables ([`MailSettings::from_env`]). Without them the
//! feature is off: `GET /api/v1/info` says `features.send_to_ereader = false` and the route
//! answers 404.
//!
//! Safety rules, all enforced in [`crate::send`]:
//! - the recipient is only ever an address the *user* saved ([`db::ereaders`]), never one that came
//!   with the request, so the server cannot be used to send mail to anyone else;
//! - the file must be one the user may access ([`db::access`]), and an EPUB, PDF, MOBI or AZW3;
//! - the file may not exceed `MOREADER_SEND_MAX_MB` (default 50);
//! - each user may send at most 20 books an hour ([`SendLimiter`]);
//! - at most two mails are built at the same time (a 50 MB book is about 130 MB while encoded).

use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::{Tls, TlsParameters};
use lettre::transport::stub::AsyncStubTransport;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use tokio::sync::Semaphore;

use crate::password::Redacted;

/// The default size cap of a mailed book, in megabytes.
pub const DEFAULT_MAX_MB: u64 = 50;
/// The default number of books a user may send per window.
pub const DEFAULT_PER_WINDOW: usize = 20;
/// The default window of the rate limit.
pub const DEFAULT_WINDOW: Duration = Duration::from_secs(3600);
/// How many mails may be built and sent at the same time.
const CONCURRENT_SENDS: usize = 2;

/// Something that delivers a finished message. The real one talks SMTP; tests use lettre's stub
/// transport, which keeps the messages in memory.
pub trait Mailer: Send + Sync {
    fn send<'a>(
        &'a self,
        message: Message,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;
}

impl Mailer for AsyncSmtpTransport<Tokio1Executor> {
    fn send<'a>(
        &'a self,
        message: Message,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            AsyncTransport::send(self, message)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }
}

impl Mailer for AsyncStubTransport {
    fn send<'a>(
        &'a self,
        message: Message,
    ) -> Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>> {
        Box::pin(async move {
            AsyncTransport::send(self, message)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }
}

/// How the connection to the SMTP server is secured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    /// Plain text, then upgrade with STARTTLS (port 587; the default). Required: a server that
    /// does not offer it is refused.
    StartTls,
    /// TLS from the first byte (port 465).
    Tls,
    /// No encryption at all. Only for a relay on the same machine or network.
    None,
}

/// The SMTP settings, from the environment.
#[derive(Clone)]
pub struct MailSettings {
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
    pub from: Mailbox,
    pub security: Security,
    /// The most a mailed file may weigh, in bytes.
    pub max_bytes: u64,
}

impl std::fmt::Debug for MailSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MailSettings")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| Redacted))
            .field("from", &self.from.to_string())
            .field("security", &self.security)
            .field("max_bytes", &self.max_bytes)
            .finish()
    }
}

impl MailSettings {
    /// Read the settings through `get` (the environment in production, a map in tests).
    /// `Ok(None)`: `MOREADER_SMTP_HOST` is not set, so the feature is off. `Err`: a setting is
    /// wrong (the server should not start with a half-working mail setup).
    ///
    /// - `MOREADER_SMTP_HOST`, `MOREADER_SMTP_PORT` (default 587, or 465 with `tls`),
    ///   `MOREADER_SMTP_USER`, `MOREADER_SMTP_PASSWORD` (both or neither),
    ///   `MOREADER_SMTP_FROM` (an address, or `Name <address>`; required),
    /// - `MOREADER_SMTP_SECURITY`: `starttls` (default unless the port is 465), `tls` or `none`,
    /// - `MOREADER_SEND_MAX_MB` (default 50).
    pub fn from_env(get: impl Fn(&str) -> Option<String>) -> Result<Option<Self>, String> {
        let non_empty = |name: &str| {
            get(name)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let Some(host) = non_empty("MOREADER_SMTP_HOST") else {
            return Ok(None);
        };
        let from = non_empty("MOREADER_SMTP_FROM")
            .ok_or("MOREADER_SMTP_FROM is required when MOREADER_SMTP_HOST is set (the sender, e.g. books@example.org).")?
            .parse::<Mailbox>()
            .map_err(|e| format!("MOREADER_SMTP_FROM is not a mail address: {e}"))?;
        let security = match non_empty("MOREADER_SMTP_SECURITY")
            .map(|s| s.to_ascii_lowercase())
            .as_deref()
        {
            None => None,
            Some("starttls") => Some(Security::StartTls),
            Some("tls" | "ssl") => Some(Security::Tls),
            Some("none") => Some(Security::None),
            Some(other) => {
                return Err(format!(
                    "MOREADER_SMTP_SECURITY must be starttls, tls or none, not {other:?}."
                ));
            }
        };
        let port = match non_empty("MOREADER_SMTP_PORT") {
            Some(p) => p
                .parse::<u16>()
                .map_err(|_| format!("MOREADER_SMTP_PORT must be a port number, not {p:?}."))?,
            None if security == Some(Security::Tls) => 465,
            None => 587,
        };
        let security = security.unwrap_or(if port == 465 {
            Security::Tls
        } else {
            Security::StartTls
        });
        let username = non_empty("MOREADER_SMTP_USER");
        let password = get("MOREADER_SMTP_PASSWORD").filter(|p| !p.is_empty());
        if username.is_some() != password.is_some() {
            return Err(
                "MOREADER_SMTP_USER and MOREADER_SMTP_PASSWORD go together: set both or neither."
                    .into(),
            );
        }
        let max_mb = match non_empty("MOREADER_SEND_MAX_MB") {
            Some(m) => m
                .parse::<u64>()
                .ok()
                .filter(|m| (1..=1024).contains(m))
                .ok_or_else(|| {
                    format!("MOREADER_SEND_MAX_MB must be a whole number of megabytes from 1 to 1024, not {m:?}.")
                })?,
            None => DEFAULT_MAX_MB,
        };
        Ok(Some(Self {
            host,
            port,
            username,
            password,
            from,
            security,
            max_bytes: max_mb * 1024 * 1024,
        }))
    }

    /// The SMTP transport for these settings. It connects when it sends, not now.
    pub fn transport(&self) -> Result<AsyncSmtpTransport<Tokio1Executor>, String> {
        let tls_params = || {
            TlsParameters::new(self.host.clone())
                .map_err(|e| format!("cannot set up TLS for {}: {e}", self.host))
        };
        let builder = AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&self.host)
            .port(self.port)
            .timeout(Some(Duration::from_secs(60)));
        let builder = match self.security {
            Security::StartTls => builder.tls(Tls::Required(tls_params()?)),
            Security::Tls => builder.tls(Tls::Wrapper(tls_params()?)),
            Security::None => builder.tls(Tls::None),
        };
        let builder = match (&self.username, &self.password) {
            (Some(u), Some(p)) => builder.credentials(Credentials::new(u.clone(), p.clone())),
            _ => builder,
        };
        Ok(builder.build())
    }
}

/// At most `limit` sends per user in any `window`. In memory: a restart forgets it, which is
/// fine for a limit that protects the SMTP account from a runaway client.
pub struct SendLimiter {
    limit: usize,
    window: Duration,
    sends: Mutex<HashMap<i64, VecDeque<Instant>>>,
}

impl SendLimiter {
    pub fn new(limit: usize, window: Duration) -> Self {
        Self {
            limit,
            window,
            sends: Mutex::new(HashMap::new()),
        }
    }

    /// Count a send for `user_id`. `Err(seconds)`: the limit is reached, try again in that many
    /// seconds.
    pub fn take(&self, user_id: i64) -> Result<(), u64> {
        let now = Instant::now();
        let mut all = self.sends.lock().unwrap_or_else(|e| e.into_inner());
        // Forget users with nothing recent, so the map stays small.
        all.retain(|_, times| {
            times
                .back()
                .is_some_and(|t| now.duration_since(*t) < self.window)
        });
        let times = all.entry(user_id).or_default();
        while times
            .front()
            .is_some_and(|t| now.duration_since(*t) >= self.window)
        {
            times.pop_front();
        }
        if times.len() >= self.limit {
            let wait = times.front().map_or(self.window, |t| {
                self.window.saturating_sub(now.duration_since(*t))
            });
            return Err(wait.as_secs().max(1));
        }
        times.push_back(now);
        Ok(())
    }
}

/// Everything the send route needs, held by [`crate::AppState`].
pub struct Mail {
    pub(crate) mailer: Arc<dyn Mailer>,
    pub(crate) from: Mailbox,
    pub(crate) max_bytes: u64,
    pub(crate) limiter: SendLimiter,
    pub(crate) gate: Semaphore,
}

impl Mail {
    /// Mail through `mailer`, as `from`, with the default limits.
    pub fn new(mailer: Arc<dyn Mailer>, from: Mailbox, max_bytes: u64) -> Self {
        Self {
            mailer,
            from,
            max_bytes,
            limiter: SendLimiter::new(DEFAULT_PER_WINDOW, DEFAULT_WINDOW),
            gate: Semaphore::new(CONCURRENT_SENDS),
        }
    }

    /// Mail through the SMTP server of `settings`.
    pub fn smtp(settings: &MailSettings) -> Result<Self, String> {
        Ok(Self::new(
            Arc::new(settings.transport()?),
            settings.from.clone(),
            settings.max_bytes,
        ))
    }

    /// Replace the rate limit (tests use a short window).
    #[must_use]
    pub fn with_rate(mut self, limit: usize, window: Duration) -> Self {
        self.limiter = SendLimiter::new(limit, window);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k| map.get(k).cloned()
    }

    #[test]
    fn no_host_means_off() {
        assert!(MailSettings::from_env(env(&[])).unwrap().is_none());
        assert!(
            MailSettings::from_env(env(&[("MOREADER_SMTP_HOST", "  ")]))
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn settings_are_read_and_checked() {
        let s = MailSettings::from_env(env(&[
            ("MOREADER_SMTP_HOST", "smtp.example.org"),
            ("MOREADER_SMTP_FROM", "Books <books@example.org>"),
            ("MOREADER_SMTP_USER", "u"),
            ("MOREADER_SMTP_PASSWORD", "p"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!((s.port, s.security), (587, Security::StartTls));
        assert_eq!(s.max_bytes, 50 * 1024 * 1024);
        assert!(format!("{s:?}").contains("<redacted>") || !format!("{s:?}").contains("\"p\""));

        let tls = MailSettings::from_env(env(&[
            ("MOREADER_SMTP_HOST", "h"),
            ("MOREADER_SMTP_FROM", "a@b.c"),
            ("MOREADER_SMTP_PORT", "465"),
            ("MOREADER_SEND_MAX_MB", "10"),
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(tls.security, Security::Tls);
        assert_eq!(tls.max_bytes, 10 * 1024 * 1024);

        for bad in [
            &[("MOREADER_SMTP_HOST", "h")][..],
            &[("MOREADER_SMTP_HOST", "h"), ("MOREADER_SMTP_FROM", "nope")][..],
            &[
                ("MOREADER_SMTP_HOST", "h"),
                ("MOREADER_SMTP_FROM", "a@b.c"),
                ("MOREADER_SMTP_USER", "u"),
            ][..],
            &[
                ("MOREADER_SMTP_HOST", "h"),
                ("MOREADER_SMTP_FROM", "a@b.c"),
                ("MOREADER_SMTP_PORT", "x"),
            ][..],
            &[
                ("MOREADER_SMTP_HOST", "h"),
                ("MOREADER_SMTP_FROM", "a@b.c"),
                ("MOREADER_SMTP_SECURITY", "x"),
            ][..],
            &[
                ("MOREADER_SMTP_HOST", "h"),
                ("MOREADER_SMTP_FROM", "a@b.c"),
                ("MOREADER_SEND_MAX_MB", "0"),
            ][..],
        ] {
            assert!(MailSettings::from_env(env(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn the_limiter_counts_per_user_and_forgets() {
        let limiter = SendLimiter::new(2, Duration::from_millis(80));
        assert!(limiter.take(1).is_ok());
        assert!(limiter.take(1).is_ok());
        assert!(limiter.take(1).is_err(), "the third is refused");
        assert!(limiter.take(2).is_ok(), "another user is unaffected");
        std::thread::sleep(Duration::from_millis(100));
        assert!(limiter.take(1).is_ok(), "the window passed");
    }
}
