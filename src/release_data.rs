//! Download locations and checksum validation for optional data files.
//! Only the on-demand asset fetcher uses the fallback version.

use std::collections::HashMap;

/// Release assets are only ever fetched from under this prefix.
pub const DOWNLOAD_PREFIX: &str = "https://github.com/nappsllc/rustshot/releases/download/";
/// Hosts GitHub redirects asset downloads to.
const REDIRECT_HOSTS: &[&str] = &["objects.githubusercontent.com", "release-assets.githubusercontent.com"];
/// Name of the checksum asset the release workflow publishes.
pub const SUMS_NAME: &str = "SHA256SUMS";

/// A release download slower than [`STALL_BYTES`] over [`STALL_SECS`] is
/// given up (a dead connection never hangs it).
pub const STALL_BYTES: u64 = 1024;
pub const STALL_SECS: u64 = 30;

/// A release download's whole-time limit: 60 s plus 4 KB/s of `max`
/// bytes (an unknown size: the most), at most 600 s.
pub fn download_time_limit(max: Option<u64>) -> std::time::Duration {
    const MOST: u64 = 600;
    let s = max.map_or(MOST, |m| (60 + m / 4096).min(MOST));
    std::time::Duration::from_secs(s)
}

/// The User-Agent of every request (`clipit/<version>`).
pub const USER_AGENT: &str = concat!("clipit/", env!("CARGO_PKG_VERSION"));
/// Error text of a download the progress callback cancelled.
pub const CANCELLED: &str = "cancelled";

/// No control characters or whitespace (argv injection, terminal escapes),
/// bounded length.
fn is_clean_url(u: &str) -> bool {
    !u.chars().any(|c| c.is_control() || c.is_whitespace()) && u.len() <= 512
}

/// `u` starts with `prefix` (one of the upstream data repo's), with the owner and repo
/// in any ASCII case: GitHub's are case-insensitive, and its API spells
/// them as the repo is named (`nappsllc/Rustshot` since the rename).
fn has_prefix(u: &str, prefix: &str) -> bool {
    let (site, repo) = ("https://github.com/".len(), "nappsllc/rustshot/".len());
    let (u, p) = (u.as_bytes(), prefix.as_bytes());
    u.len() >= p.len()
        && u[..site] == p[..site]
        && u[site..site + repo].eq_ignore_ascii_case(&p[site..site + repo])
        && u[site + repo..p.len()] == p[site + repo..]
}

/// A release asset URL of the upstream data repo (the prefix in any ASCII case; no
/// traversal, backslashes or percent-escapes after it).
pub fn is_safe_download_url(u: &str) -> bool {
    has_prefix(u, DOWNLOAD_PREFIX)
        && is_clean_url(u)
        && !u.contains('\\')
        && !u[DOWNLOAD_PREFIX.len()..].contains(['%', '@'])
        && !u[DOWNLOAD_PREFIX.len()..]
            .split(['/', '?', '#'])
            .any(|seg| seg == ".." || seg == ".")
}

/// Hosts an asset download may be redirected to.
pub fn is_allowed_redirect_host(host: &str) -> bool {
    REDIRECT_HOSTS.iter().any(|h| host.eq_ignore_ascii_case(h))
}

/// Split an absolute `https://host/path` URL. None for any other scheme, a
/// port, userinfo, or an odd host. Signed asset-host redirect URLs run to
/// about 1 KB, hence the larger bound than `is_clean_url`.
pub fn split_https_url(u: &str) -> Option<(&str, &str)> {
    if u.chars().any(|c| c.is_control() || c.is_whitespace()) || u.len() > 4096 {
        return None;
    }
    let rest = u.strip_prefix("https://")?;
    let (host, path) = match rest.find(['/', '?', '#']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], &rest[i..]),
        Some(_) => return None,
        None => (rest, "/"),
    };
    let host_ok = !host.is_empty() && host.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
    host_ok.then_some((host, path))
}

/// Whether a download may go to (or be redirected to) `url`: an asset URL of
/// the upstream data repo, or https on one of GitHub's asset hosts.
pub fn is_allowed_download_hop(url: &str) -> bool {
    is_safe_download_url(url) || split_https_url(url).is_some_and(|(host, _)| is_allowed_redirect_host(host))
}

/// Parse `x.y.z` with an optional leading `v`; anything else is not comparable.
pub fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let s = s.strip_prefix('v').unwrap_or(s);
    let mut it = s.split('.');
    let mut next = || {
        let part = it.next()?;
        if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse::<u32>().ok()
    };
    let v = (next()?, next()?, next()?);
    if it.next().is_some() {
        return None;
    }
    Some(v)
}

// --- Integrity --------------------------------------------------------------

/// Parse `sha256sum` output: `<hex>  <name>` or `<hex> *<name>` per line.
/// Malformed lines are skipped. A name listed twice with different digests is
/// poisoned: it is absent from the result, so a lookup finds nothing. Identical
/// duplicates are fine.
#[cfg(test)] // production code uses parse_sums_checked
pub fn parse_sums(text: &str) -> HashMap<String, [u8; 32]> {
    parse_sums_checked(text).0
}

/// Like `parse_sums`, also returning the names that conflict.
pub(crate) fn parse_sums_checked(text: &str) -> (HashMap<String, [u8; 32]>, Vec<String>) {
    let mut out: HashMap<String, [u8; 32]> = HashMap::new();
    let mut poisoned: Vec<String> = Vec::new();
    for line in text.lines() {
        let Some((hex, rest)) = line.trim().split_once(' ') else {
            continue;
        };
        let Some(digest) = crate::sha256::parse_hex(hex) else {
            continue;
        };
        let name = rest.trim_start_matches(' ');
        let name = name.strip_prefix('*').unwrap_or(name);
        let name = name.strip_prefix("./").unwrap_or(name);
        if !name.is_empty() {
            match out.get(name) {
                Some(d) if *d != digest => poisoned.push(name.to_string()),
                Some(_) => {}
                None => {
                    out.insert(name.to_string(), digest);
                }
            }
        }
    }
    for n in &poisoned {
        out.remove(n);
    }
    (out, poisoned)
}

/// Largest `SHA256SUMS` we accept (a few hundred bytes in practice).
pub(crate) const SUMS_MAX: u64 = 64 * 1024;

fn data_version(body: &str) -> Option<String> {
    use crate::objects::json::{self, V};
    let V::Obj(fields) = json::parse(body).ok()? else {
        return None;
    };
    if fields
        .iter()
        .any(|(k, v)| matches!(k.as_str(), "draft" | "prerelease") && matches!(v, V::Bool(true)))
    {
        return None;
    }
    let (_, V::Str(tag)) = fields.iter().find(|(k, _)| k == "tag_name")? else {
        return None;
    };
    let (a, b, c) = parse_version(tag)?;
    Some(format!("{a}.{b}.{c}"))
}

/// If this exact build has no assets, try a published data bundle.
/// The caller still verifies the file against its compiled-in digest.
#[cfg(not(test))]
pub fn latest_version() -> Result<String, String> {
    const RELEASES_HOST: &str = "api.github.com";
    const RELEASES_PATH: &str = "/repos/nappsllc/rustshot/releases/latest";
    let body = crate::export::http_get(
        RELEASES_HOST,
        RELEASES_PATH,
        &[("User-Agent", USER_AGENT), ("Accept", "application/vnd.github+json")],
    )?;
    data_version(&body).ok_or_else(|| "no published data files".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_bundle_uses_only_a_stable_version() {
        assert_eq!(data_version(r#"{"tag_name":"v0.6.7"}"#).as_deref(), Some("0.6.7"));
        for bad in [
            r#"{"tag_name":"../x"}"#,
            r#"{"tag_name":"1.2.3","draft":true}"#,
            r#"{"tag_name":"1.2.3","prerelease":true}"#,
            r#"{"nested":{"tag_name":"v1.2.3"}}"#,
        ] {
            assert_eq!(data_version(bad), None);
        }
    }

    #[test]
    fn version_parsing() {
        assert_eq!(parse_version("v0.2.0"), Some((0, 2, 0)));
        assert_eq!(parse_version("0.10.3"), Some((0, 10, 3)));
        assert_eq!(parse_version("1.2"), None);
        assert_eq!(parse_version("1.2.3-beta"), None);
        assert_eq!(parse_version("x.y.z"), None);
    }

    #[test]
    fn download_url_guard() {
        let ok = "https://github.com/nappsllc/rustshot/releases/download/v0.1.2/SHA256SUMS";
        assert!(is_safe_download_url(ok));
        assert!(is_allowed_download_hop(ok));
        for bad in [
            "https://github.com/nappsllc/rustshot/releases/tag/v0.1.2",
            "http://github.com/nappsllc/rustshot/releases/download/v0.1.2/x",
            "https://github.com/nappsllc/rustshot/releases/download/../../other/x",
            "https://github.com/nappsllc/rustshot/releases/download/v1/x\\y",
            "https://github.com/nappsllc/rustshot/releases/download/v1/x y",
            "https://github.com.evil.example/nappsllc/rustshot/releases/download/v1/x",
            "https://github.com/nappsllc/rustshot/releases/download/%2e%2e/%2e%2e/other/x",
            "https://github.com/nappsllc/rustshot/releases/download/v1%2Fx",
            "https://github.com/nappsllc/rustshot/releases/download/v1/x%5cy",
            "HTTPS://GITHUB.COM/nappsllc/rustshot/releases/download/v1/x",
            "https://GITHUB.COM/nappsllc/rustshot/releases/download/v1/x",
            "https://user@github.com/nappsllc/rustshot/releases/download/v1/x",
            "https://github.com@evil.example/nappsllc/rustshot/releases/download/v1/x",
            "https://github.com/nappsllc/rustshot/releases/download/v1/x@evil.example",
        ] {
            assert!(!is_safe_download_url(bad), "accepted {bad}");
        }
    }

    #[test]
    fn redirect_host_guard() {
        assert!(is_allowed_redirect_host("objects.githubusercontent.com"));
        assert!(is_allowed_redirect_host("release-assets.githubusercontent.com"));
        assert!(is_allowed_redirect_host("Objects.GitHubUserContent.com"));
        assert!(!is_allowed_redirect_host("githubusercontent.com"));
        assert!(!is_allowed_redirect_host("evil.objects.githubusercontent.com"));
        assert!(!is_allowed_redirect_host("objects.githubusercontent.com.evil.example"));
        let hop = "https://release-assets.githubusercontent.com/github-production-release-asset/1?sig=a%2Fb&x=1";
        assert!(is_allowed_download_hop(hop));
        let signed = format!("https://release-assets.githubusercontent.com/a?jwt={}", "x".repeat(900));
        assert!(is_allowed_download_hop(&signed));
        assert!(!is_allowed_download_hop(&format!("{signed}{}", "x".repeat(4096))));
        assert_eq!(
            split_https_url(hop),
            Some((
                "release-assets.githubusercontent.com",
                "/github-production-release-asset/1?sig=a%2Fb&x=1"
            ))
        );
        for bad in [
            "http://objects.githubusercontent.com/x",
            "https://objects.githubusercontent.com:8443/x",
            "https://user@objects.githubusercontent.com/x",
            "https://evil.example/objects.githubusercontent.com",
            "https://evil.example?objects.githubusercontent.com",
            "/relative/path",
            "file:///etc/passwd",
        ] {
            assert!(!is_allowed_download_hop(bad), "accepted {bad}");
        }
        assert_eq!(split_https_url("https://example.com"), Some(("example.com", "/")));
    }

    #[test]
    fn sums() {
        let a = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let e = "E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855";
        let text = format!(
            "{a}  rustshot-0.1.2-setup.exe\n{e} *rustshot-0.1.2-x86_64.AppImage\r\n\
             garbage line\n{a}  ./SHA256SUMS\n\n{e}  rustshot-0.1.2-setup.exe\nnothex  x\n"
        );
        let m = parse_sums(&text);
        // setup.exe is listed twice with different digests: poisoned, absent.
        assert_eq!(m.len(), 2);
        assert!(!m.contains_key("rustshot-0.1.2-setup.exe"));
        assert_eq!(m["rustshot-0.1.2-x86_64.AppImage"], crate::sha256::digest(b""));
        assert!(m.contains_key("SHA256SUMS"));
    }

    #[test]
    fn sums_duplicates() {
        let a = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let e = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
        // Conflicting digests poison the name; identical ones are fine.
        let m = parse_sums(&format!("{a}  x.exe\n{e}  x.exe\n{a}  y.exe\n{a}  y.exe\n"));
        assert!(!m.contains_key("x.exe"));
        assert_eq!(m["y.exe"], crate::sha256::digest(b"abc"));
        let (_, poisoned) = parse_sums_checked(&format!("{a}  x.exe\n{e}  x.exe\n"));
        assert_eq!(poisoned, ["x.exe"]);
    }
}
