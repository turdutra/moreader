//! The guard for outbound requests whose URL came from a provider's answer (cover images).
//!
//! A provider response (or someone sitting between us and it) could point a cover URL at a
//! service inside the user's network: `http://192.168.1.1/...`, the cloud metadata address
//! `169.254.169.254`, `localhost`, or a name whose DNS record says so. The server then fetches
//! it and, if the answer looks like an image, stores and shows it. The guard stops that:
//!
//! 1. A URL whose host is an IP literal is checked by [`check_url`].
//! 2. A URL with a host *name* is resolved by [`GuardedResolver`], which drops every forbidden
//!    address, and the HTTP client connects to the addresses it returns and to no others, so
//!    DNS cannot give one answer to the check and another to the connection (rebinding).
//! 3. Every redirect hop goes through the same two checks ([`redirect_policy`]; at most
//!    [`MAX_REDIRECTS`] hops).
//! 4. System proxy settings are ignored (a proxy would resolve the name itself).
//!
//! [`is_forbidden_ip`] is the one rule. Production uses [`CoverGuard::Strict`]; the weaker modes
//! exist so that tests can talk to a mock server on `127.0.0.1`.
//!
//! The one other kind of outbound request with a choosable address is to a service the
//! administrator configured, which may well be on the LAN: [`ConfiguredEndpoint`].

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::redirect;

/// How many redirects a cover download follows.
pub const MAX_REDIRECTS: usize = 3;

/// How strictly outbound cover requests are checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverGuard {
    /// The real thing: IP literals and every address a name resolves to must be public.
    #[default]
    Strict,
    /// **Tests only.** Names resolve without a check (so `localhost` reaches a mock server);
    /// IP literals, in the URL and in redirects, are still checked.
    NamesUnchecked,
    /// **Tests only.** No checks at all (mock servers are `http://127.0.0.1:<port>`).
    Disabled,
}

/// True for an address a cover download must never connect to: anything that is not a normal
/// public unicast address. Covers loopback, private (10/8, 172.16/12, 192.168/16), link-local
/// (169.254/16, fe80::/10), CGNAT (100.64/10), unique local (fc00::/7), unspecified, multicast,
/// broadcast, reserved and documentation ranges, and IPv6 forms that embed an IPv4 address
/// (`::ffff:a.b.c.d`, `::a.b.c.d`, NAT64 `64:ff9b::/96`, 6to4 `2002::/16`), which are judged by
/// the address they embed.
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => forbidden_v4(v4),
        IpAddr::V6(v6) => forbidden_v6(v6),
    }
}

fn forbidden_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_multicast()
        || a == 0 // 0.0.0.0/8: "this network"
        || (a == 100 && (b & 0b1100_0000) == 64) // 100.64.0.0/10: CGNAT
        || (a == 192 && b == 0 && c == 0) // 192.0.0.0/24: IETF protocol assignments
        || (a == 192 && b == 0 && c == 2) // 192.0.2.0/24: documentation
        || (a == 198 && (b == 18 || b == 19)) // 198.18.0.0/15: benchmarking
        || (a == 198 && b == 51 && c == 100) // 198.51.100.0/24: documentation
        || (a == 203 && b == 0 && c == 113) // 203.0.113.0/24: documentation
        || a >= 240 // 240.0.0.0/4: reserved (and broadcast)
}

fn forbidden_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = embedded_v4(ip) {
        return forbidden_v4(v4);
    }
    let s = ip.segments();
    ip.is_unspecified()
        || ip.is_loopback()
        || ip.is_multicast()
        || (s[0] & 0xfe00) == 0xfc00 // fc00::/7: unique local
        || (s[0] & 0xffc0) == 0xfe80 // fe80::/10: link-local
        || (s[0] & 0xffc0) == 0xfec0 // fec0::/10: site-local (deprecated)
        || (s[0] == 0x2001 && s[1] == 0x0db8) // 2001:db8::/32: documentation
        || (s[0] == 0x2001 && s[1] == 0) // 2001::/32: Teredo
        || (s[0] == 0x0100 && s[1] == 0 && s[2] == 0 && s[3] == 0) // 100::/64: discard
        || (s[0] == 0x0064 && s[1] == 0xff9b) // 64:ff9b:1::/48: NAT64 of a local network
}

/// The IPv4 address an IPv6 address stands for, if it is one of the embedding forms.
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    let v4 = |hi: u16, lo: u16| {
        let [a, b] = hi.to_be_bytes();
        let [c, d] = lo.to_be_bytes();
        Ipv4Addr::new(a, b, c, d)
    };
    if s[..5] == [0; 5] && s[5] == 0xffff {
        // ::ffff:a.b.c.d (IPv4-mapped)
        Some(v4(s[6], s[7]))
    } else if s[..6] == [0; 6] && (s[6] != 0 || s[7] > 1) {
        // ::a.b.c.d (IPv4-compatible, deprecated); :: and ::1 are plain IPv6 addresses
        Some(v4(s[6], s[7]))
    } else if s[0] == 0x0064 && s[1] == 0xff9b && s[2..6] == [0; 4] {
        // 64:ff9b::/96 (NAT64)
        Some(v4(s[6], s[7]))
    } else if s[0] == 0x2002 {
        // 2002:a.b.c.d::/48 (6to4)
        Some(v4(s[1], s[2]))
    } else {
        None
    }
}

/// Is `url` one we may even try? http(s) only, and a host that is an IP literal must be public
/// (host names are checked when they are resolved).
pub fn check_url(url: &reqwest::Url, guard: CoverGuard) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("cover URL is not http(s): {}", url.scheme()));
    }
    if guard == CoverGuard::Disabled {
        return Ok(());
    }
    // The URL parser has already turned `2130706433`, `0x7f.1` and the like into dotted form.
    let Some(host) = url.host_str() else {
        return Err("cover URL has no host".to_owned());
    };
    match host
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
    {
        Ok(ip) => literal_ok(ip),
        Err(_) => Ok(()),
    }
}

fn literal_ok(ip: IpAddr) -> Result<(), String> {
    if is_forbidden_ip(ip) {
        Err("cover URL points at a private or local address".to_owned())
    } else {
        Ok(())
    }
}

/// The redirect policy: follow at most [`MAX_REDIRECTS`] hops, each of which passes
/// [`check_url`].
pub fn redirect_policy(guard: CoverGuard) -> redirect::Policy {
    redirect::Policy::custom(move |attempt| {
        // `previous` holds the URLs visited so far, the first request included.
        if attempt.previous().len() > MAX_REDIRECTS {
            return attempt.error("too many redirects");
        }
        match check_url(attempt.url(), guard) {
            Ok(()) => attempt.follow(),
            Err(e) => attempt.error(e),
        }
    })
}

/// A DNS resolver that never returns a forbidden address. The client connects to what it
/// returns, so the addresses that were checked are the addresses that are used.
#[derive(Debug, Default)]
pub struct GuardedResolver;

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let host = name.as_str().to_owned();
        Box::pin(async move {
            let found = tokio::net::lookup_host((host.as_str(), 0)).await?;
            let allowed: Vec<SocketAddr> = found.filter(|a| !is_forbidden_ip(a.ip())).collect();
            if allowed.is_empty() {
                return Err(format!("{host} does not resolve to a public address").into());
            }
            Ok(Box::new(allowed.into_iter()) as Addrs)
        })
    }
}

/// Apply the guard to a client builder: redirect policy, resolver and no proxy.
pub(crate) fn harden(builder: reqwest::ClientBuilder, guard: CoverGuard) -> reqwest::ClientBuilder {
    let builder = builder.redirect(redirect_policy(guard));
    match guard {
        CoverGuard::Strict => builder.no_proxy().dns_resolver(Arc::new(GuardedResolver)),
        CoverGuard::NamesUnchecked | CoverGuard::Disabled => builder,
    }
}

// -------------------------------------------------------------------------------------------------
// The opposite case: an address the administrator configured
// -------------------------------------------------------------------------------------------------

/// Why a request to a [`ConfiguredEndpoint`] got no answer.
#[derive(Debug, thiserror::Error)]
pub enum EndpointError {
    #[error("the service did not answer in time")]
    Timeout,
    #[error("cannot reach the service: {0}")]
    Unreachable(String),
    #[error("the service's answer is too large")]
    TooLarge,
}

/// One URL the administrator set in the server's configuration (a LibreTranslate on the NAS or the
/// LAN), to which private and local addresses **are** allowed. This is the only opt-out of the
/// guard above, and it is narrow: the URL is fixed when this is made (nothing from a request can
/// change where it goes), redirects are not followed, system proxies are not used and the answer
/// is read up to a limit. Never build one from a URL that a user or a provider sent.
pub struct ConfiguredEndpoint {
    client: reqwest::Client,
    url: reqwest::Url,
    max_bytes: usize,
    bearer: Option<String>,
}

/// Never the whole URL in logs: it could carry a password or a token.
impl std::fmt::Debug for ConfiguredEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfiguredEndpoint")
            .field("host", &self.url.host_str())
            .finish_non_exhaustive()
    }
}

impl ConfiguredEndpoint {
    /// `path` under the configured `base` (`http://translate:5000` or `https://nas/lt/`).
    /// `base` must be an http(s) URL without user name, query or fragment.
    pub fn new(
        base: &str,
        path: &str,
        timeout: Duration,
        max_bytes: usize,
    ) -> Result<Self, String> {
        let joined = format!("{}/{path}", base.trim().trim_end_matches('/'));
        let url = reqwest::Url::parse(&joined).map_err(|e| format!("not a URL: {e}"))?;
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err("the URL must start with http:// or https://".to_owned());
        }
        if !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err("the URL must not have a user name, a query or a fragment".to_owned());
        }
        let client = reqwest::Client::builder()
            .redirect(redirect::Policy::none())
            .no_proxy()
            .connect_timeout(Duration::from_secs(5))
            .timeout(timeout)
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            url,
            max_bytes,
            bearer: None,
        })
    }

    /// Send `Authorization: Bearer <key>` with every request.
    #[must_use]
    pub fn with_bearer(mut self, key: Option<String>) -> Self {
        self.bearer = key;
        self
    }

    fn request(&self, method: reqwest::Method) -> reqwest::RequestBuilder {
        let request = self.client.request(method, self.url.clone());
        match &self.bearer {
            Some(key) => request.bearer_auth(key),
            None => request,
        }
    }

    fn failed(e: reqwest::Error) -> EndpointError {
        if e.is_timeout() {
            EndpointError::Timeout
        } else {
            EndpointError::Unreachable(e.without_url().to_string())
        }
    }

    /// GET a document; the status and the body of the answer.
    pub async fn get(&self) -> Result<(u16, Vec<u8>), EndpointError> {
        let response = self
            .request(reqwest::Method::GET)
            .header("accept", "application/json")
            .send()
            .await
            .map_err(Self::failed)?;
        self.read(response).await
    }

    /// POST a JSON document and hand back the answer before its body is read, to pass it on. The
    /// timeout still covers the whole body; the **size** is the caller's to cap.
    pub async fn post_json_stream(&self, body: String) -> Result<reqwest::Response, EndpointError> {
        self.request(reqwest::Method::POST)
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .map_err(Self::failed)
    }

    async fn read(&self, mut response: reqwest::Response) -> Result<(u16, Vec<u8>), EndpointError> {
        let status = response.status().as_u16();
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(Self::failed)? {
            if bytes.len() + chunk.len() > self.max_bytes {
                return Err(EndpointError::TooLarge);
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok((status, bytes))
    }

    /// POST a JSON document; the status and the body of the answer.
    pub async fn post_json(&self, body: String) -> Result<(u16, Vec<u8>), EndpointError> {
        let response = self
            .request(reqwest::Method::POST)
            .header("content-type", "application/json")
            .header("accept", "application/json")
            .body(body)
            .send()
            .await
            .map_err(Self::failed)?;
        self.read(response).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn forbidden(s: &str) -> bool {
        is_forbidden_ip(s.parse().unwrap())
    }

    #[test]
    fn private_and_local_ipv4_are_forbidden() {
        for ip in [
            "127.0.0.1",
            "127.255.255.254",
            "0.0.0.0",
            "0.1.2.3",
            "10.0.0.1",
            "10.255.255.255",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.0.1",
            "192.168.255.255",
            "169.254.169.254",
            "169.254.0.1",
            "100.64.0.1",
            "100.127.255.254",
            "224.0.0.1",
            "239.255.255.255",
            "255.255.255.255",
            "240.0.0.1",
            "192.0.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "198.51.100.1",
            "203.0.113.1",
        ] {
            assert!(forbidden(ip), "{ip} must be forbidden");
        }
    }

    #[test]
    fn public_ipv4_is_allowed_and_range_edges_are_exact() {
        for ip in [
            "1.1.1.1",
            "8.8.8.8",
            "93.184.216.34",
            "172.15.255.255", // just below 172.16/12
            "172.32.0.1",     // just above
            "100.63.255.255", // just below CGNAT
            "100.128.0.1",    // just above
            "169.253.1.1",
            "169.255.1.1",
            "192.167.1.1",
            "192.169.1.1",
            "198.17.255.255",
            "198.20.0.1",
            "223.255.255.255",
        ] {
            assert!(!forbidden(ip), "{ip} must be allowed");
        }
    }

    #[test]
    fn private_and_local_ipv6_are_forbidden() {
        for ip in [
            "::",
            "::1",
            "fe80::1",
            "febf::1",
            "fc00::1",
            "fd12:3456::1",
            "fdff::1",
            "ff02::1",
            "ff00::",
            "fec0::1",
            "2001:db8::1",
            "2001:0:4136:e378:8000:63bf:3fff:fdd2", // Teredo
        ] {
            assert!(forbidden(ip), "{ip} must be forbidden");
        }
    }

    #[test]
    fn public_ipv6_is_allowed() {
        for ip in [
            "2606:4700:4700::1111",
            "2a00:1450:4001:81b::200e",
            "fbff::1", // just below fc00::/7
            "fe7f::1", // not fe80::/10
        ] {
            assert!(!forbidden(ip), "{ip} must be allowed");
        }
    }

    #[test]
    fn ipv4_mapped_and_embedded_forms_are_judged_by_the_ipv4_address() {
        for ip in [
            "::ffff:127.0.0.1",
            "::ffff:7f00:1",
            "::ffff:10.0.0.1",
            "::ffff:192.168.1.1",
            "::ffff:169.254.169.254",
            "::ffff:100.64.0.1",
            "::ffff:0.0.0.0",
            "::ffff:255.255.255.255",
            "::127.0.0.1",
            "::10.1.2.3",
            "64:ff9b::7f00:1",
            "64:ff9b::a9fe:a9fe", // NAT64 of 169.254.169.254
            "64:ff9b:1::1",       // NAT64 of a local network
            "2002:7f00:1::1",     // 6to4 of 127.0.0.1
            "2002:c0a8:101::1",   // 6to4 of 192.168.1.1
        ] {
            assert!(forbidden(ip), "{ip} must be forbidden");
        }
        for ip in [
            "::ffff:8.8.8.8",
            "::ffff:93.184.216.34",
            "64:ff9b::808:808",
            "2002:808:808::1",
        ] {
            assert!(!forbidden(ip), "{ip} must be allowed");
        }
    }

    #[test]
    fn urls_are_checked_before_any_request() {
        let ok = |u: &str| check_url(&u.parse().unwrap(), CoverGuard::Strict);
        assert!(ok("https://covers.openlibrary.org/b/id/1-L.jpg").is_ok());
        assert!(ok("http://books.google.com/x").is_ok());
        assert!(ok("https://8.8.8.8/x.jpg").is_ok());
        assert!(ok("ftp://example.com/x").is_err());
        assert!(ok("file:///etc/passwd").is_err());
        assert!(ok("http://127.0.0.1:8080/x").is_err());
        assert!(ok("http://[::1]/x").is_err());
        assert!(ok("http://[::ffff:127.0.0.1]/x").is_err());
        assert!(ok("http://169.254.169.254/latest/meta-data/").is_err());
        assert!(ok("http://192.168.1.1/").is_err());
        assert!(ok("http://2130706433/").is_err(), "decimal 127.0.0.1");
        assert!(ok("http://0x7f.1/").is_err(), "hex 127.0.0.1");
        assert!(ok("http://017700000001/").is_err(), "octal 127.0.0.1");
        // A name is checked when it is resolved, not here.
        assert!(ok("http://localhost/x").is_ok());
        // The weaker modes, for tests.
        let unchecked = |u: &str| check_url(&u.parse().unwrap(), CoverGuard::NamesUnchecked);
        assert!(unchecked("http://localhost/x").is_ok());
        assert!(unchecked("http://127.0.0.1/x").is_err());
        let off = |u: &str| check_url(&u.parse().unwrap(), CoverGuard::Disabled);
        assert!(off("http://127.0.0.1/x").is_ok());
        assert!(off("ftp://127.0.0.1/x").is_err());
    }

    #[tokio::test]
    async fn the_resolver_refuses_names_that_point_inside() {
        let r = GuardedResolver;
        let name = |s: &str| s.parse::<Name>().unwrap();
        // `localhost` resolves to loopback only.
        assert!(r.resolve(name("localhost")).await.is_err());
        // An unresolvable name is an error too, not an empty list.
        assert!(r.resolve(name("nonexistent.invalid")).await.is_err());
    }
}
