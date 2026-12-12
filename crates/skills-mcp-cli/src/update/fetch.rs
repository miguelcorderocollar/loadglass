//! The one network request Loadglass makes: GET the release manifest.
//!
//! HTTPS only (plain HTTP only to a loopback test server), a 5 second
//! budget for the whole request, a size cap, and a `loadglass/<version>`
//! User-Agent with nothing else about the machine. No cookies, no query
//! string, no retries.

use inventory_core::update::MAX_MANIFEST_BYTES;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FetchError {
    /// DNS, connect, TLS, or a broken connection.
    Network(String),
    Timeout,
    /// Any non-2xx answer, including 404 before the first manifest exists.
    Http(u16),
    TooLarge,
    /// A URL Loadglass will not contact.
    Refused(String),
}

impl FetchError {
    /// Stable codes surfaces may branch on.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Network(_) => "network",
            Self::Timeout => "timeout",
            Self::Http(_) => "http",
            Self::TooLarge => "tooLarge",
            Self::Refused(_) => "unsupported",
        }
    }

    pub(crate) fn message(&self) -> String {
        match self {
            Self::Network(detail) => format!("could not reach GitHub ({detail})"),
            Self::Timeout => format!("GitHub did not answer within {}s", TIMEOUT.as_secs()),
            Self::Http(status) => format!("GitHub answered HTTP {status}"),
            Self::TooLarge => format!(
                "the release manifest is larger than {} KiB",
                MAX_MANIFEST_BYTES / 1024
            ),
            Self::Refused(why) => why.clone(),
        }
    }
}

/// `true` for `http://127.0.0.1…`, `http://localhost…`, `http://[::1]…`.
fn is_loopback_http(url: &str) -> bool {
    ["http://127.0.0.1", "http://localhost", "http://[::1]"]
        .iter()
        .any(|prefix| {
            url.strip_prefix(prefix)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/']))
        })
}

pub(crate) fn fetch(url: &str) -> Result<Vec<u8>, FetchError> {
    let loopback = is_loopback_http(url);
    if !url.starts_with("https://") && !loopback {
        return Err(FetchError::Refused(format!(
            "refusing to fetch {url}: only https:// URLs are used"
        )));
    }
    // ring, not aws-lc-rs: no C/cmake build and a smaller binary. rustls
    // marks it deprecated only for lacking post-quantum key exchange, which
    // a public, unsigned-by-design manifest fetch does not need.
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::Rustls)
        .root_certs(ureq::tls::RootCerts::WebPki)
        .unversioned_rustls_crypto_provider(crypto)
        .build();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .user_agent(format!("loadglass/{}", env!("CARGO_PKG_VERSION")))
        .accept("application/json")
        .https_only(!loopback)
        .http_status_as_error(false)
        // github.com redirects `latest/download` to its asset host.
        .max_redirects(5)
        .tls_config(tls)
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(map_error)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(FetchError::Http(status));
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_MANIFEST_BYTES)
        .read_to_vec()
        .map_err(map_error)
}

fn map_error(error: ureq::Error) -> FetchError {
    match error {
        ureq::Error::Timeout(_) => FetchError::Timeout,
        ureq::Error::BodyExceedsLimit(_) => FetchError::TooLarge,
        ureq::Error::StatusCode(status) => FetchError::Http(status),
        ureq::Error::Io(e) if e.kind() == std::io::ErrorKind::TimedOut => FetchError::Timeout,
        other => {
            // One short line; never the whole error chain.
            let text: String = other.to_string().chars().take(160).collect();
            FetchError::Network(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    /// A one-shot HTTP server on loopback: answers the first request with
    /// `response` and returns the request it read.
    fn serve(response: Vec<u8>, delay: Duration) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let url = format!(
            "http://{}/loadglass-latest.json",
            listener.local_addr().unwrap()
        );
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut request = Vec::new();
            let mut buf = [0u8; 1024];
            while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                request.extend_from_slice(&buf[..n]);
            }
            thread::sleep(delay);
            let _ = stream.write_all(&response);
            String::from_utf8_lossy(&request).into_owned()
        });
        (url, handle)
    }

    fn ok(body: &[u8]) -> Vec<u8> {
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        response
    }

    #[test]
    fn sends_only_a_loadglass_user_agent() {
        let (url, server) = serve(ok(b"{\"version\":\"0.3.0\"}"), Duration::ZERO);
        let body = fetch(&url).expect("fetched");
        assert_eq!(body, b"{\"version\":\"0.3.0\"}");
        let request = server.join().unwrap().to_ascii_lowercase();
        assert!(request.starts_with("get /loadglass-latest.json http/1.1"));
        assert!(request.contains(&format!(
            "user-agent: loadglass/{}\r\n",
            env!("CARGO_PKG_VERSION")
        )));
        assert!(!request.contains("cookie"));
        assert!(!request.contains("authorization"));
    }

    #[test]
    fn caps_the_body_and_reports_http_errors() {
        let big = vec![b' '; MAX_MANIFEST_BYTES as usize + 10];
        let (url, server) = serve(ok(&big), Duration::ZERO);
        assert_eq!(fetch(&url), Err(FetchError::TooLarge));
        server.join().unwrap();
        let (url, server) = serve(
            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
            Duration::ZERO,
        );
        assert_eq!(fetch(&url), Err(FetchError::Http(404)));
        server.join().unwrap();
    }

    #[test]
    fn refuses_plain_http_off_loopback_and_reports_refused_connections() {
        assert_eq!(
            fetch("http://example.com/x").unwrap_err().code(),
            "unsupported"
        );
        assert_eq!(
            fetch("file:///etc/passwd").unwrap_err().code(),
            "unsupported"
        );
        assert!(is_loopback_http("http://localhost:8080/x"));
        assert!(!is_loopback_http("http://localhost.evil.example/x"));
        // Nothing listens on this port once the listener is dropped.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let error = fetch(&format!("http://127.0.0.1:{port}/x")).unwrap_err();
        assert_eq!(error.code(), "network", "{error:?}");
    }
}
