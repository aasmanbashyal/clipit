//! Release-asset download via `curl`, shared by the Linux and macOS
//! backends (both already shell out to curl for HTTP).

use crate::release_data::{CANCELLED, is_allowed_download_hop, is_safe_download_url};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

/// HTTPS GET via `curl`; a non-2xx status fails (`-f`).
#[cfg(not(test))]
pub fn http_get(host: &str, path: &str, headers: &[(&str, &str)]) -> Result<String, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-fsS", "--max-time", "15"]);
    for (k, v) in headers {
        cmd.arg("-H").arg(format!("{k}: {v}"));
    }
    cmd.arg(format!("https://{host}{path}"));
    let out = cmd.output().map_err(|e| format!("spawn curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("curl: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Download a release asset to `dest`. Only a `release_data::is_safe_download_url`
/// start is accepted; curl follows up to 5 https-only redirects and the final
/// URL must pass `release_data::is_allowed_download_hop`. Progress is the growing
/// size of `dest`, polled while curl runs (total unknown); `progress`
/// returning false kills curl (error `release_data::CANCELLED`). A partial file is
/// deleted on any failure. `max`: at most this many bytes (curl stops
/// itself past it, and the size is checked at every poll and at the end).
/// A stalled download (under `release_data::STALL_BYTES` in `STALL_SECS`) or
/// one past `release_data::download_time_limit` fails.
pub fn download_to(
    url: &str,
    dest: &Path,
    max: Option<u64>,
    progress: &dyn Fn(u64, Option<u64>) -> bool,
) -> Result<(), String> {
    use crate::release_data::{STALL_BYTES, STALL_SECS, USER_AGENT, download_time_limit};
    if !is_safe_download_url(url) {
        return Err("refusing to download from an unexpected URL".into());
    }
    let (speed, stall, limit) = (STALL_BYTES.to_string(), STALL_SECS.to_string(), download_time_limit(max).as_secs().to_string());
    let mut https = vec![
        "-fsSL", "--proto", "=https", "--proto-redir", "=https", "--max-redirs", "5", "-A", USER_AGENT, "--speed-limit", &speed, "--speed-time", &stall, "--max-time", &limit,
    ];
    let cap = max.map(|m| m.to_string());
    if let Some(c) = &cap {
        https.extend(["--max-filesize", c.as_str()]);
    }
    let capped = |got: u64, t: Option<u64>| max.is_none_or(|m| got <= m) && progress(got, t);
    let r = run_curl(url, dest, &https, &capped, &is_allowed_download_hop);
    let r = match r {
        Err(e) if e == CANCELLED && max.is_some_and(|m| std::fs::metadata(dest).map_or(0, |d| d.len()) > m) => Err("download is larger than expected".into()),
        r => r,
    };
    if r.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    r
}

/// Download exactly `url` (plain HTTP, no redirects, at most `max` bytes)
/// to `dest`: for Cisco's OpenH264 binaries, which Cisco serves over HTTP
/// only. The caller checks the URL is pinned and verifies the file's
/// SHA-256 before using it. A partial file is deleted on any failure.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))] // the Linux encoder without ffmpeg
pub fn download_http_exact(
    url: &str,
    dest: &Path,
    max: u64,
    progress: &dyn Fn(u64, Option<u64>) -> bool,
) -> Result<(), String> {
    if !url.starts_with("http://") || url.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err("refusing to download from an unexpected URL".into());
    }
    let max = max.to_string();
    // A stalled download (under 1 KB/s for 30 s) or one past 5 minutes
    // is given up.
    let args = [
        "-fsS", "--proto", "=http", "--max-redirs", "0", "--max-filesize", &max, "--speed-limit", "1024", "--speed-time", "30", "--max-time", "300",
    ];
    let r = run_curl(url, dest, &args, progress, &|eff| eff == url);
    if r.is_err() {
        let _ = std::fs::remove_file(dest);
    }
    r
}

fn run_curl(
    url: &str,
    dest: &Path,
    args: &[&str],
    progress: &dyn Fn(u64, Option<u64>) -> bool,
    allowed_end: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    // A stale file must not be reused (curl would truncate it in place).
    let _ = std::fs::remove_file(dest);
    let mut child = Command::new("curl")
        .arg("-q") // first argument: ignore ~/.curlrc
        .args(args)
        .args(["--connect-timeout", "15", "-w", "%{url_effective}", "-o"])
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn curl: {e}"))?;
    let size = || std::fs::metadata(dest).map_or(0, |m| m.len());
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("curl: {e}"));
            }
        }
        if !progress(size(), None) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(CANCELLED.into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // stdout/stderr are tiny (-s, -w), so reading after exit cannot deadlock.
    let out = child.wait_with_output().map_err(|e| format!("curl: {e}"))?;
    if !out.status.success() {
        return Err(format!("curl: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let effective = String::from_utf8_lossy(&out.stdout);
    if !allowed_end(effective.trim()) {
        return Err("refusing a download redirected to an unexpected host".into());
    }
    let got = size();
    if !progress(got, Some(got)) {
        return Err(CANCELLED.into());
    }
    Ok(())
}
