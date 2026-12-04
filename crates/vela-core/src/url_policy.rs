use std::net::{Ipv4Addr, Ipv6Addr};
use url::Url;

use crate::ipc::{MAX_URL_BYTES, SearchEngine};

const ALLOWED_VELA_HOSTS: &[&str] = &["home", "newtab", "settings"];

const EXPLICIT_BLOCKED_PREFIXES: &[&str] = &[
    "javascript:",
    "vbscript:",
    "data:",
    "blob:",
    "file:",
    "chrome:",
    "chrome-extension:",
    "edge:",
    "moz-extension:",
    "view-source:",
    "about:",
    "vela:",
];

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum UrlPolicyError {
    #[error("URL vazia")]
    Empty,
    #[error("URL excede o limite de {MAX_URL_BYTES} bytes")]
    TooLong,
    #[error("URL contém caracteres de controle inválidos")]
    ControlChars,
    #[error("URL inválida: {0}")]
    InvalidUrl(String),
    #[error("esquema de URL bloqueado: {0}")]
    BlockedScheme(String),
    #[error("rota interna desconhecida ou inválida: {0}")]
    UnknownInternalRoute(String),
    #[error("URL precisa usar esquema http ou https")]
    RequiresHttpOrHttps,
}

/// Validates a raw URL string for navigation in a Vela WebView.
///
/// Rejects control characters (including `\0`), trims leading/trailing spaces,
/// parses with `url::Url::parse`, and permits only:
/// - `https://...` and `http://...` with a valid host
/// - `about:blank`
/// - `vela://home`, `vela://newtab`, `vela://settings`
pub fn is_allowed_navigation_url(raw: &str) -> Result<Url, UrlPolicyError> {
    if raw.chars().any(|c| c.is_control()) {
        return Err(UrlPolicyError::ControlChars);
    }

    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(UrlPolicyError::Empty);
    }
    if trimmed.len() > MAX_URL_BYTES {
        return Err(UrlPolicyError::TooLong);
    }

    let url = Url::parse(trimmed).map_err(|e| UrlPolicyError::InvalidUrl(e.to_string()))?;

    match url.scheme() {
        "https" | "http" => {
            if !url.has_host() || url.host_str().is_none_or(|h| h.is_empty()) {
                return Err(UrlPolicyError::InvalidUrl(
                    "URL http/https sem host válido".to_string(),
                ));
            }
            Ok(url)
        }
        "about" => {
            if !url.has_host()
                && url.path() == "blank"
                && url.query().is_none()
                && url.fragment().is_none()
            {
                Ok(url)
            } else {
                Err(UrlPolicyError::UnknownInternalRoute(url.to_string()))
            }
        }
        "vela" => {
            let host = url.host_str().unwrap_or_default();
            let valid_host = ALLOWED_VELA_HOSTS.contains(&host);
            let valid_path = matches!(url.path(), "" | "/");
            let no_creds_or_port =
                url.username().is_empty() && url.password().is_none() && url.port().is_none();

            if valid_host && valid_path && no_creds_or_port && url.query().is_none() {
                Ok(url)
            } else {
                Err(UrlPolicyError::UnknownInternalRoute(url.to_string()))
            }
        }
        other => Err(UrlPolicyError::BlockedScheme(other.to_string())),
    }
}

/// Validates a URL for external import/history storage (strictly `http` or `https`).
pub fn is_allowed_import_url(raw: &str) -> Result<Url, UrlPolicyError> {
    let url = is_allowed_navigation_url(raw)?;
    if matches!(url.scheme(), "http" | "https") {
        Ok(url)
    } else {
        Err(UrlPolicyError::RequiresHttpOrHttps)
    }
}

/// Normalizes omnibox input into a validated navigation or search URL.
pub fn normalize_input_to_url(input: &str, engine: SearchEngine) -> Result<String, UrlPolicyError> {
    if input.chars().any(|c| c.is_control()) {
        return Err(UrlPolicyError::ControlChars);
    }

    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(UrlPolicyError::Empty);
    }
    if trimmed.len() > MAX_URL_BYTES {
        return Err(UrlPolicyError::TooLong);
    }

    // Even if there are spaces (e.g. "javascript:alert(1) // foo"), reject explicit
    // dangerous or internal prefixes immediately.
    let lower = trimmed.to_ascii_lowercase();
    for prefix in EXPLICIT_BLOCKED_PREFIXES {
        if lower.starts_with(prefix) {
            return is_allowed_navigation_url(trimmed).map(|u| u.to_string());
        }
    }

    if !trimmed.contains(char::is_whitespace) {
        if let Some(scheme_prefix) = classify_host_like(trimmed) {
            let candidate = format!("{scheme_prefix}{trimmed}");
            let validated = is_allowed_navigation_url(&candidate)?;
            return Ok(validated.to_string());
        }

        // If `trimmed` parses as an explicit URL (e.g. `https://...`, `ftp://...`,
        // `mailto:...`, `custom-scheme:foo`), enforce the navigation URL policy.
        if trimmed.contains("://") || Url::parse(trimmed).is_ok() {
            let validated = is_allowed_navigation_url(trimmed)?;
            return Ok(validated.to_string());
        }
    }

    build_search_url(trimmed, engine)
}

/// Builds an HTTPS search URL for the given query and search engine.
pub fn build_search_url(query: &str, engine: SearchEngine) -> Result<String, UrlPolicyError> {
    let base = match engine {
        SearchEngine::DuckDuckGo => "https://duckduckgo.com/",
        SearchEngine::Google => "https://www.google.com/search",
        SearchEngine::Brave => "https://search.brave.com/search",
        SearchEngine::Startpage => "https://www.startpage.com/do/search",
    };

    let mut url = Url::parse(base).map_err(|e| UrlPolicyError::InvalidUrl(e.to_string()))?;
    url.query_pairs_mut().append_pair("q", query);
    let out = url.to_string();
    if out.len() > MAX_URL_BYTES {
        return Err(UrlPolicyError::TooLong);
    }
    Ok(out)
}

/// Returns `Some("http://")` for loopback/local hosts or `Some("https://")` for
/// domain/public IP inputs without an explicit scheme; returns `None` otherwise.
fn classify_host_like(input: &str) -> Option<&'static str> {
    if input.contains("://") {
        return None;
    }

    // Extract the authority segment before any path, query, or fragment.
    let authority_end = input.find(['/', '?', '#']).unwrap_or(input.len());
    let authority = &input[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return None;
    }

    let (host, port_opt) = split_host_and_port(authority)?;
    if let Some(port_str) = port_opt {
        if port_str.is_empty() || port_str.parse::<u16>().ok().filter(|&p| p > 0).is_none() {
            return None;
        }
    }

    let lower_host = host.to_ascii_lowercase();
    if lower_host == "localhost" {
        return Some("http://");
    }

    if let Ok(ipv4) = host.parse::<Ipv4Addr>() {
        return Some(if ipv4.is_loopback() {
            "http://"
        } else {
            "https://"
        });
    }

    if host.starts_with('[') && host.ends_with(']') {
        let inner = &host[1..host.len() - 1];
        if let Ok(ipv6) = inner.parse::<Ipv6Addr>() {
            return Some(if ipv6.is_loopback() {
                "http://"
            } else {
                "https://"
            });
        }
        return None;
    }

    if is_plausible_domain(&lower_host) {
        return Some("https://");
    }

    None
}

fn split_host_and_port(authority: &str) -> Option<(&str, Option<&str>)> {
    if authority.starts_with('[') {
        let close = authority.find(']')?;
        let host = &authority[..=close];
        let rest = &authority[close + 1..];
        if rest.is_empty() {
            Some((host, None))
        } else if let Some(port) = rest.strip_prefix(':') {
            Some((host, Some(port)))
        } else {
            None
        }
    } else if let Some((host, port)) = authority.split_once(':') {
        if host.is_empty() || port.contains(':') {
            return None;
        }
        Some((host, Some(port)))
    } else {
        Some((authority, None))
    }
}

fn is_plausible_domain(host: &str) -> bool {
    if !host.contains('.') || host.starts_with('.') || host.ends_with('.') {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    let valid_labels = labels.iter().all(|label| {
        !label.is_empty()
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
    });
    if !valid_labels {
        return false;
    }

    let tld = labels.last().copied().unwrap_or_default();
    tld.len() >= 2 && (tld.chars().all(|c| c.is_ascii_alphabetic()) || tld.starts_with("xn--"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_valid_navigation_urls() {
        assert_eq!(
            is_allowed_navigation_url("https://rust-lang.org").unwrap().as_str(),
            "https://rust-lang.org/"
        );
        assert_eq!(
            is_allowed_navigation_url("  http://localhost:3000/api  ")
                .unwrap()
                .as_str(),
            "http://localhost:3000/api"
        );
        assert_eq!(
            is_allowed_navigation_url("about:blank").unwrap().as_str(),
            "about:blank"
        );
        assert_eq!(
            is_allowed_navigation_url("vela://home").unwrap().as_str(),
            "vela://home"
        );
        assert_eq!(
            is_allowed_navigation_url("vela://newtab").unwrap().as_str(),
            "vela://newtab"
        );
        assert_eq!(
            is_allowed_navigation_url("vela://settings").unwrap().as_str(),
            "vela://settings"
        );
    }

    #[test]
    fn blocks_dangerous_and_unknown_schemes() {
        let blocked = [
            "javascript:alert(1)",
            "  JaVaScRiPt:alert(1)",
            "vbscript:msgbox(1)",
            "data:text/html,<script>alert(1)</script>",
            "blob:https://example.com/123",
            "file:///etc/passwd",
            "chrome://settings",
            "edge://settings",
            "moz-extension://abc/index.html",
            "about:config",
            "vela://desconhecido",
            "vela://user@home",
            "ftp://example.com/file",
        ];

        for raw in blocked {
            assert!(
                is_allowed_navigation_url(raw).is_err(),
                "expected `{raw}` to be blocked"
            );
            assert!(
                normalize_input_to_url(raw, SearchEngine::DuckDuckGo).is_err(),
                "expected omnibox input `{raw}` to be blocked"
            );
        }
    }

    #[test]
    fn rejects_control_chars_and_nul() {
        assert_eq!(
            is_allowed_navigation_url("https://example.com/\0"),
            Err(UrlPolicyError::ControlChars)
        );
        assert_eq!(
            is_allowed_navigation_url("java\nscript:alert(1)"),
            Err(UrlPolicyError::ControlChars)
        );
        assert_eq!(
            normalize_input_to_url("hello\r\nworld", SearchEngine::Google),
            Err(UrlPolicyError::ControlChars)
        );
    }

    #[test]
    fn normalizes_domains_localhost_ips_and_search_queries() {
        assert_eq!(
            normalize_input_to_url("rust-lang.org", SearchEngine::DuckDuckGo).unwrap(),
            "https://rust-lang.org/"
        );
        assert_eq!(
            normalize_input_to_url("localhost:3000", SearchEngine::DuckDuckGo).unwrap(),
            "http://localhost:3000/"
        );
        assert_eq!(
            normalize_input_to_url("127.0.0.1:8080/health", SearchEngine::DuckDuckGo).unwrap(),
            "http://127.0.0.1:8080/health"
        );
        assert_eq!(
            normalize_input_to_url("rust async traits", SearchEngine::DuckDuckGo).unwrap(),
            "https://duckduckgo.com/?q=rust+async+traits"
        );
        assert_eq!(
            normalize_input_to_url("c++ & rust?", SearchEngine::Brave).unwrap(),
            "https://search.brave.com/search?q=c%2B%2B+%26+rust%3F"
        );
        assert_eq!(
            normalize_input_to_url("rust: the book", SearchEngine::Google).unwrap(),
            "https://www.google.com/search?q=rust%3A+the+book"
        );
    }

    #[test]
    fn import_url_requires_http_or_https() {
        assert!(is_allowed_import_url("https://example.com").is_ok());
        assert!(is_allowed_import_url("http://example.com").is_ok());
        assert!(is_allowed_import_url("about:blank").is_err());
        assert!(is_allowed_import_url("vela://home").is_err());
        assert!(is_allowed_import_url("javascript:alert(1)").is_err());
    }
}
