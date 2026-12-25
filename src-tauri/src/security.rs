//! Security primitives that the rest of the backend must use:
//! * [`resolve_within`] — every filesystem path must resolve inside a user-approved root.
//! * [`check_url`] — SSRF guard for anything NovaMind fetches from the internet.
//! * [`html_to_text`] — turns untrusted HTML into plain text (never rendered as HTML).
//! * [`redact`] — removes secrets before they reach logs, audit entries or cloud prompts.

use crate::error::{AppError, AppResult};
use regex::Regex;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::{Component, Path, PathBuf};

/// Canonicalise an approved root once, at the point the user grants it.
pub fn canonical_root(root: &Path) -> AppResult<PathBuf> {
    root.canonicalize().map_err(|e| {
        AppError::permission(format!("Folder is not available: {} ({e})", root.display()))
    })
}

/// Resolve `requested` to a real path and prove it lives inside one of `roots`.
///
/// Rejects `..` components outright, then canonicalises so symlinks and 8.3 names
/// cannot be used to escape a root. For paths that do not exist yet, the closest
/// existing ancestor is canonicalised and the remainder is re-appended.
pub fn resolve_within(roots: &[PathBuf], requested: &str, must_exist: bool) -> AppResult<PathBuf> {
    let trimmed = requested.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("A path is required."));
    }
    if trimmed.contains('\0') {
        return Err(AppError::validation("Path contains an invalid character."));
    }
    let path = Path::new(trimmed);
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(AppError::permission("Paths may not contain '..'."));
    }
    if !path.is_absolute() {
        return Err(AppError::permission(
            "Please choose a file or folder using the file picker.",
        ));
    }

    let canonical_roots: Vec<PathBuf> =
        roots.iter().filter_map(|r| r.canonicalize().ok()).collect();
    if canonical_roots.is_empty() {
        return Err(AppError::permission(
            "No folders have been approved yet. Add a folder in Settings → Permissions.",
        ));
    }

    let resolved = if path.exists() {
        path.canonicalize()?
    } else {
        if must_exist {
            return Err(AppError::not_found(format!(
                "Not found: {}",
                path.display()
            )));
        }
        let mut existing = path.to_path_buf();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        while !existing.exists() {
            match existing.file_name().map(|n| n.to_os_string()) {
                Some(name) => {
                    tail.push(name);
                    existing = existing.parent().map(|p| p.to_path_buf()).ok_or_else(|| {
                        AppError::validation("Path has no existing parent folder.")
                    })?;
                }
                None => return Err(AppError::validation("Invalid path.")),
            }
        }
        let mut base = existing.canonicalize()?;
        for name in tail.iter().rev() {
            base.push(name);
        }
        base
    };

    let inside = canonical_roots
        .iter()
        .any(|root| resolved.starts_with(root));
    if !inside {
        return Err(AppError::permission(format!(
            "{} is outside the folders you have approved.",
            path.display()
        )));
    }
    Ok(resolved)
}

pub fn is_private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_private_v4(v4),
        IpAddr::V6(v6) => {
            if v6.is_loopback() || v6.is_unspecified() {
                return true;
            }
            let seg = v6.segments();
            // unique-local fc00::/7, link-local fe80::/10, IPv4-mapped ::ffff:0:0/96
            (seg[0] & 0xfe00) == 0xfc00
                || (seg[0] & 0xffc0) == 0xfe80
                || (seg[0] == 0
                    && seg[1] == 0
                    && seg[2] == 0
                    && seg[3] == 0
                    && seg[4] == 0
                    && seg[5] == 0xffff)
                || matches!(v6, Ipv6Addr::LOCALHOST)
        }
    }
}

fn is_private_v4(ip: Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.octets()[0] == 0
        || ip.octets()[0] >= 224 // multicast and reserved
        || Ipv4Addr::new(169, 254, 169, 254) == ip
        || Ipv4Addr::new(100, 64, 100, 200) == ip // Alibaba metadata
}

pub struct SafeUrl {
    pub url: url::Url,
    /// Resolved public address, pinned for this request so DNS rebinding cannot
    /// swap in a private address after the check.
    pub pinned: Option<std::net::SocketAddr>,
}

/// Validate a URL for outbound retrieval: http(s) only, no credentials, no
/// fragments, standard ports, and every resolved address must be public.
pub fn check_url(raw: &str) -> AppResult<SafeUrl> {
    let url = url::Url::parse(raw.trim())
        .map_err(|_| AppError::validation("That is not a valid URL."))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::permission(
            "Only http and https links can be opened.",
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::permission(
            "Links containing credentials are not allowed.",
        ));
    }
    let host = url
        .host_str()
        .ok_or_else(|| AppError::validation("The URL has no host."))?
        .to_string();
    if host.eq_ignore_ascii_case("localhost")
        || host.ends_with(".localhost")
        || host.ends_with(".local")
    {
        return Err(AppError::permission(
            "Local network addresses cannot be fetched.",
        ));
    }
    let port = url
        .port_or_known_default()
        .ok_or_else(|| AppError::validation("Unsupported port."))?;
    if !(port == 80 || port == 443) {
        return Err(AppError::permission(
            "Only standard web ports (80 and 443) can be fetched.",
        ));
    }

    // If the host is already an IP literal, check it directly.
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_private_ip(ip) {
            return Err(AppError::permission(
                "Private network addresses cannot be fetched.",
            ));
        }
        return Ok(SafeUrl { url, pinned: None });
    }

    let addrs: Vec<std::net::SocketAddr> = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| AppError::network(format!("Could not resolve {host}.")))?
        .collect();
    if addrs.is_empty() {
        return Err(AppError::network(format!("Could not resolve {host}.")));
    }
    for addr in &addrs {
        if is_private_ip(addr.ip()) {
            return Err(AppError::permission(
                "That host resolves to a private address and was blocked.",
            ));
        }
    }
    Ok(SafeUrl {
        url,
        pinned: addrs.first().copied(),
    })
}

/// Extract readable text from untrusted HTML. Scripts, styles and markup never
/// reach the UI — only plain text.
pub fn html_to_text(html: &str) -> (Option<String>, Option<String>, Option<String>, String) {
    let title = first_capture(html, r"(?is)<title[^>]*>(.*?)</title>")
        .or_else(|| meta_content(html, "og:title"));

    let published = meta_content(html, "article:published_time")
        .or_else(|| meta_content(html, "date"))
        .or_else(|| meta_content(html, "pubdate"))
        .or_else(|| meta_content(html, "og:updated_time"))
        .or_else(|| first_capture(html, r#"(?is)<time[^>]*datetime=["']([^"']+)["']"#));

    let description =
        meta_content(html, "description").or_else(|| meta_content(html, "og:description"));

    let body = {
        let mut s = html.to_string();
        for pattern in [
            r"(?is)<script[^>]*>.*?</script>",
            r"(?is)<style[^>]*>.*?</style>",
            r"(?is)<noscript[^>]*>.*?</noscript>",
            r"(?is)<svg[^>]*>.*?</svg>",
            r"(?is)<iframe[^>]*>.*?</iframe>",
            r"(?is)<!--.*?-->",
            r"(?is)<head[^>]*>.*?</head>",
        ] {
            if let Ok(re) = Regex::new(pattern) {
                s = re.replace_all(&s, " ").into_owned();
            }
        }
        if let Ok(re) = Regex::new(r"(?i)<(br|/p|/div|/li|/h[1-6]|/tr|/section|/article)\s*/?>") {
            s = re.replace_all(&s, "\n").into_owned();
        }
        let s = Regex::new(r"(?s)<[^>]+>")
            .map(|re| re.replace_all(&s, " ").into_owned())
            .unwrap_or(s);
        decode_entities(&s)
    };

    (title, description, published, tidy_text(&body))
}

fn first_capture(text: &str, pattern: &str) -> Option<String> {
    let re = Regex::new(pattern).ok()?;
    let caps = re.captures(text)?;
    let value = caps.get(1)?.as_str().trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(decode_entities(&value).trim().to_string())
    }
}

fn meta_content(html: &str, key: &str) -> Option<String> {
    let pattern = format!(
        r#"(?is)<meta[^>]+(?:name|property)=["']{}["'][^>]*content=["']([^"']*)["']"#,
        regex::escape(key)
    );
    let pattern_alt = format!(
        r#"(?is)<meta[^>]+content=["']([^"']*)["'][^>]*(?:name|property)=["']{}["']"#,
        regex::escape(key)
    );
    first_capture(html, &pattern).or_else(|| first_capture(html, &pattern_alt))
}

pub fn tidy_text(text: &str) -> String {
    let collapsed: String = text
        .replace(['\u{a0}', '\t'], " ")
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    let mut out = String::with_capacity(collapsed.len());
    let mut blank = 0;
    for line in collapsed.lines() {
        if line.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim().to_string()
}

pub fn decode_entities(input: &str) -> String {
    let mut out = input
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
        .replace("&hellip;", "…")
        .replace("&rsquo;", "’")
        .replace("&lsquo;", "‘")
        .replace("&ldquo;", "“")
        .replace("&rdquo;", "”");
    if let Ok(re) = Regex::new(r"&#(x?[0-9A-Fa-f]{1,6});") {
        out = re
            .replace_all(&out, |caps: &regex::Captures| {
                let raw = &caps[1];
                let code =
                    if let Some(hex) = raw.strip_prefix('x').or_else(|| raw.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        raw.parse::<u32>().ok()
                    };
                code.and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_default()
            })
            .into_owned();
    }
    out
}

/// Remove common secret shapes plus any explicitly supplied secret values.
pub fn redact(text: &str, extra_secrets: &[String]) -> String {
    let mut out = text.to_string();
    for secret in extra_secrets {
        if secret.len() >= 8 {
            out = out.replace(secret.as_str(), "[redacted]");
        }
    }
    for pattern in [
        r"sk-[A-Za-z0-9_\-]{16,}",
        r"ghp_[A-Za-z0-9]{20,}",
        r"AIza[0-9A-Za-z\-_]{20,}",
        r"(?i)bearer\s+[A-Za-z0-9._\-]{12,}",
        r#"(?i)(api[_-]?key|token|password)\s*[:=]\s*[^\s,;"']{8,}"#,
    ] {
        if let Ok(re) = Regex::new(pattern) {
            out = re.replace_all(&out, "[redacted]").into_owned();
        }
    }
    out
}

/// Detect binary content so the reader never dumps megabytes of noise into chat.
pub fn looks_binary(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(4096)];
    sample.iter().filter(|b| **b == 0).count() > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_dotdot_and_relative_paths() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        assert!(resolve_within(std::slice::from_ref(&root), "../secret.txt", true).is_err());
        assert!(resolve_within(&[root], "relative.txt", true).is_err());
    }

    #[test]
    fn allows_paths_inside_root() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let inside = root.join("novamind-guard-test.txt");
        let resolved =
            resolve_within(std::slice::from_ref(&root), inside.to_str().unwrap(), false).unwrap();
        assert!(resolved.starts_with(&root));
    }

    #[test]
    fn blocks_outside_root() {
        let root = std::env::temp_dir().canonicalize().unwrap();
        let outside = if cfg!(windows) {
            "C:\\Windows\\win.ini"
        } else {
            "/etc/hosts"
        };
        assert!(resolve_within(&[root], outside, true).is_err());
    }

    #[test]
    fn private_addresses_are_recognised() {
        for ip in [
            "127.0.0.1",
            "10.0.0.5",
            "192.168.1.1",
            "169.254.169.254",
            "::1",
            "fd00::1",
        ] {
            assert!(is_private_ip(ip.parse().unwrap()), "{ip} should be private");
        }
        assert!(!is_private_ip("93.184.216.34".parse().unwrap()));
    }

    #[test]
    fn rejects_local_and_odd_schemes() {
        assert!(check_url("file:///C:/Windows/win.ini").is_err());
        assert!(check_url("http://localhost:1234/").is_err());
        assert!(check_url("http://127.0.0.1/").is_err());
        assert!(check_url("http://user:pass@example.com/").is_err());
        assert!(check_url("http://example.com:8080/").is_err());
    }

    #[test]
    fn extracts_title_and_text_without_scripts() {
        let html = r#"<html><head><title> Hello &amp; World </title>
            <meta name="description" content="A test page"></head>
            <body><script>alert('x')</script><h1>Heading</h1><p>Body text</p></body></html>"#;
        let (title, description, _date, text) = html_to_text(html);
        assert_eq!(title.as_deref(), Some("Hello & World"));
        assert_eq!(description.as_deref(), Some("A test page"));
        assert!(text.contains("Heading"));
        assert!(!text.contains("alert"));
        assert!(!text.contains('<'));
    }

    #[test]
    fn redacts_obvious_secrets() {
        let text =
            "key sk-abcdefghijklmnopqrstuvwxyz and Bearer abcdefghijklmnop and my own SECRETVALUE";
        let redacted = redact(text, &["SECRETVALUE".to_string()]);
        assert!(!redacted.contains("sk-abcdefghijklmnopqrstuvwxyz"));
        assert!(!redacted.contains("SECRETVALUE"));
        assert!(redacted.contains("[redacted]"));
    }
}
