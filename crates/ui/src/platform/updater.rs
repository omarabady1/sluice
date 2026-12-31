//! Native Windows GitHub Releases update checker, SHA-256 verifier, and
//! in-place installer launcher built on WinHTTP (zero extra HTTP crates).

use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;
use tracing::{debug, info, warn};
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen,
    WinHttpOpenRequest, WinHttpQueryDataAvailable, WinHttpQueryHeaders,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::PCWSTR;

/// Current running Sluice package version.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// GitHub Releases API endpoint for the latest stable Sluice release.
pub const LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/omarabady1/sluice/releases/latest";

/// Human-readable GitHub Releases page.
pub const RELEASES_PAGE_URL: &str =
    "https://github.com/omarabady1/sluice/releases";

const MAX_API_BYTES: usize = 2 * 1024 * 1024;
const MAX_INSTALLER_BYTES: u64 = 256 * 1024 * 1024;

/// Metadata for a newer Sluice release discovered on GitHub Releases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Clean semver string without leading `v` (e.g. `"0.4.0"`).
    pub version: String,
    /// Original Git tag (e.g. `"v0.4.0"`).
    pub tag: String,
    /// Browser URL for the GitHub Release page.
    pub html_url: String,
    /// Safe filename of the Windows x64 installer asset.
    pub installer_name: String,
    /// Direct HTTPS download URL for the installer asset.
    pub installer_url: String,
    /// Optional direct HTTPS URL for `SHA256SUMS.txt`.
    pub checksums_url: Option<String>,
}

/// Asynchronous events emitted by the background updater thread.
#[derive(Debug, Clone)]
pub enum UpdateEvent {
    /// Running version is already the latest available release.
    UpToDate,
    /// A newer stable release was found on GitHub Releases.
    Available(ReleaseInfo),
    /// Byte progress while downloading the installer executable.
    DownloadProgress { downloaded: u64, total: Option<u64> },
    /// Verified installer downloaded to disk and launched.
    Launched { version: String },
    /// Check, download, or verification failed.
    Failed { manual: bool, message: String },
}

/// Spawns a background thread to check GitHub Releases for a newer version.
pub fn check_for_updates(
    manual: bool,
    on_event: impl Fn(UpdateEvent) + Send + 'static,
) {
    let _ = std::thread::Builder::new()
        .name("sluice-update-check".to_string())
        .spawn(move || {
            let headers = "Accept: application/vnd.github+json\r\n\
                           X-GitHub-Api-Version: 2022-11-28\r\n";
            match winhttp_get_bytes(LATEST_RELEASE_URL, Some(headers), MAX_API_BYTES) {
                Ok((200, body)) => match parse_latest_release(&body) {
                    Ok(Some(info)) => {
                        if is_newer_version(CURRENT_VERSION, &info.version) {
                            info!(
                                current = CURRENT_VERSION,
                                latest = %info.version,
                                "newer Sluice release available"
                            );
                            on_event(UpdateEvent::Available(info));
                        } else {
                            debug!(
                                current = CURRENT_VERSION,
                                latest = %info.version,
                                "Sluice is up to date"
                            );
                            on_event(UpdateEvent::UpToDate);
                        }
                    }
                    Ok(None) => on_event(UpdateEvent::UpToDate),
                    Err(msg) => {
                        warn!(error = %msg, "failed to parse GitHub release metadata");
                        on_event(UpdateEvent::Failed { manual, message: msg });
                    }
                },
                Ok((404, _)) => {
                    on_event(UpdateEvent::UpToDate);
                }
                Ok((status, _)) => {
                    let msg = format!("GitHub returned HTTP {status}");
                    warn!(status, "update check failed");
                    on_event(UpdateEvent::Failed { manual, message: msg });
                }
                Err(msg) => {
                    debug!(error = %msg, "update check request failed");
                    on_event(UpdateEvent::Failed { manual, message: msg });
                }
            }
        });
}

/// Spawns a background thread to download the installer, verify its SHA-256
/// against `SHA256SUMS.txt` when present, and launch the installer.
pub fn download_and_launch(
    release: ReleaseInfo,
    on_event: impl Fn(UpdateEvent) + Send + 'static,
) {
    let _ = std::thread::Builder::new()
        .name("sluice-update-download".to_string())
        .spawn(move || {
            match download_verify_and_launch(&release, &on_event) {
                Ok(installer_path) => {
                    info!(
                        version = %release.version,
                        path = %installer_path.display(),
                        "launched verified Sluice update installer"
                    );
                    on_event(UpdateEvent::Launched {
                        version: release.version,
                    });
                }
                Err(message) => {
                    warn!(error = %message, "Sluice update download/install failed");
                    on_event(UpdateEvent::Failed {
                        manual: true,
                        message,
                    });
                }
            }
        });
}

/// Opens an HTTPS URL (e.g. GitHub Releases page) in the user's default browser.
pub fn open_url(url: &str) -> Result<(), String> {
    if !is_allowed_github_url(url) {
        return Err("Refusing to open untrusted update URL".to_string());
    }
    shell_open(url)
}

fn download_verify_and_launch(
    release: &ReleaseInfo,
    on_event: &impl Fn(UpdateEvent),
) -> Result<PathBuf, String> {
    if !is_allowed_github_url(&release.installer_url) {
        return Err("Installer URL is not on github.com".to_string());
    }
    let expected_sha256 = if let Some(sum_url) = &release.checksums_url {
        if !is_allowed_github_url(sum_url) {
            return Err("Checksum URL is not on github.com".to_string());
        }
        let (status, body) = winhttp_get_bytes(sum_url, None, 256 * 1024)?;
        if status != 200 {
            return Err(format!(
                "Failed to download SHA256SUMS.txt (HTTP {status})"
            ));
        }
        let text = String::from_utf8(body)
            .map_err(|_| "SHA256SUMS.txt is not valid UTF-8".to_string())?;
        let hash = parse_sha256_for_asset(&text, &release.installer_name)
            .ok_or_else(|| {
                format!(
                    "SHA256SUMS.txt does not contain an entry for {}",
                    release.installer_name
                )
            })?;
        Some(hash)
    } else {
        None
    };

    let update_dir = std::env::temp_dir().join("Sluice-Update");
    fs::create_dir_all(&update_dir)
        .map_err(|e| format!("Failed to create temp update folder: {e}"))?;
    let safe_name = sanitize_filename(&release.installer_name)
        .ok_or_else(|| "Invalid installer asset filename".to_string())?;
    let part_path = update_dir.join(format!("{safe_name}.part"));
    let final_path = update_dir.join(&safe_name);

    let actual_sha256 = winhttp_download_file(
        &release.installer_url,
        &part_path,
        |downloaded, total| {
            on_event(UpdateEvent::DownloadProgress { downloaded, total });
        },
    )?;

    if let Some(expected) = expected_sha256
        && !actual_sha256.eq_ignore_ascii_case(&expected)
    {
        let _ = fs::remove_file(&part_path);
        return Err(
            "Installer SHA-256 verification failed; download discarded."
                .to_string(),
        );
    }

    if final_path.exists() {
        let _ = fs::remove_file(&final_path);
    }
    fs::rename(&part_path, &final_path)
        .map_err(|e| format!("Failed to finalize installer file: {e}"))?;

    shell_open(&final_path.to_string_lossy())?;
    Ok(final_path)
}

fn shell_open(target: &str) -> Result<(), String> {
    let verb = to_wide_nul("open");
    let file = to_wide_nul(target);
    let res = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res.0 as isize) <= 32 {
        return Err(format!("ShellExecuteW failed (code {})", res.0 as isize));
    }
    Ok(())
}

/// Parses a GitHub `releases/latest` JSON payload into [`ReleaseInfo`].
///
/// Returns `Ok(None)` for draft or pre-release entries.
pub fn parse_latest_release(
    body: &[u8],
) -> Result<Option<ReleaseInfo>, String> {
    let root: Value = serde_json::from_slice(body)
        .map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    if root.get("draft").and_then(Value::as_bool).unwrap_or(false)
        || root
            .get("prerelease")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return Ok(None);
    }

    let tag = root
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| "Release payload missing tag_name".to_string())?
        .trim()
        .to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if parse_semver(&version).is_none() {
        return Err(format!("Unrecognized release version tag '{tag}'"));
    }

    let html_url = root
        .get("html_url")
        .and_then(Value::as_str)
        .filter(|u| is_allowed_github_url(u))
        .unwrap_or(RELEASES_PAGE_URL)
        .to_string();

    let assets = root
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "Release payload missing assets list".to_string())?;

    let mut installer: Option<(String, String)> = None;
    let mut checksums_url: Option<String> = None;

    for asset in assets {
        let Some(name) = asset.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(url) =
            asset.get("browser_download_url").and_then(Value::as_str)
        else {
            continue;
        };
        if !is_allowed_github_url(url) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if lower == "sha256sums.txt" {
            checksums_url = Some(url.to_string());
        } else if lower.starts_with("sluice-setup-")
            && lower.ends_with("-x64.exe")
            && sanitize_filename(name).is_some()
        {
            installer = Some((name.to_string(), url.to_string()));
        }
    }

    let (installer_name, installer_url) = installer.ok_or_else(|| {
        format!("Release {tag} does not include a Windows x64 installer asset")
    })?;

    Ok(Some(ReleaseInfo {
        version,
        tag,
        html_url,
        installer_name,
        installer_url,
        checksums_url,
    }))
}

/// Returns `true` when `candidate` is strictly newer than `current` under SemVer.
pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    let (Some(cur), Some(cand)) =
        (parse_semver(current), parse_semver(candidate))
    else {
        return false;
    };
    cand > cur
}

/// Parses `vX.Y.Z` (with optional `-prerelease`) into a sortable tuple where
/// stable releases sort higher than pre-releases of the same `X.Y.Z`.
fn parse_semver(raw: &str) -> Option<(u64, u64, u64, bool)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match trimmed.split_once('-') {
        Some((c, p)) => (c, Some(p)),
        None => (trimmed, None),
    };
    let core = core.split_once('+').map_or(core, |(c, _)| c);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch, pre.is_none()))
}

/// Extracts the 64-character hex SHA-256 hash matching `filename` from a
/// standard `SHA256SUMS.txt` file.
pub fn parse_sha256_for_asset(text: &str, filename: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim().trim_start_matches('*');
        let asset = rest.rsplit(['/', '\\']).next().unwrap_or(rest);
        if asset.eq_ignore_ascii_case(filename)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sanitize_filename(name: &str) -> Option<String> {
    if name.is_empty()
        || name.contains(['/', '\\', ':'])
        || name == "."
        || name == ".."
        || name.contains("..")
    {
        return None;
    }
    Some(name.to_string())
}

fn is_allowed_github_url(url: &str) -> bool {
    let Ok((host, _, _)) = split_https_url(url) else {
        return false;
    };
    let lower = host.to_ascii_lowercase();
    lower == "github.com"
        || lower == "api.github.com"
        || lower.ends_with(".githubusercontent.com")
}

fn split_https_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Only HTTPS URLs are supported".to_string())?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty()
        || authority.contains('@')
        || authority.bytes().any(|b| b.is_ascii_control() || b == b' ')
    {
        return Err("Invalid URL authority".to_string());
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) if !h.is_empty() => {
            let port_num = p
                .parse::<u16>()
                .map_err(|_| "Invalid URL port".to_string())?;
            (h, port_num)
        }
        _ => (authority, 443),
    };
    Ok((host.to_string(), port, path.to_string()))
}

struct WinHttpHandle(*mut c_void);

impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

fn open_request(
    url: &str,
    extra_headers: Option<&str>,
) -> Result<
    (
        WinHttpHandle,
        WinHttpHandle,
        WinHttpHandle,
        u32,
        Option<u64>,
    ),
    String,
> {
    let (host, port, path) = split_https_url(url)?;
    let agent = to_wide_nul(&format!("Sluice/{CURRENT_VERSION}"));
    let session = unsafe {
        WinHttpOpen(
            PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session.is_null() {
        return Err("WinHttpOpen failed".to_string());
    }
    let session = WinHttpHandle(session);
    let _ = unsafe {
        WinHttpSetTimeouts(session.0, 10_000, 15_000, 15_000, 30_000)
    };

    let host_w = to_wide_nul(&host);
    let connect =
        unsafe { WinHttpConnect(session.0, PCWSTR(host_w.as_ptr()), port, 0) };
    if connect.is_null() {
        return Err(format!("WinHttpConnect failed for {host}"));
    }
    let connect = WinHttpHandle(connect);

    let verb_w = to_wide_nul("GET");
    let path_w = to_wide_nul(&path);
    let request = unsafe {
        WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if request.is_null() {
        return Err("WinHttpOpenRequest failed".to_string());
    }
    let request = WinHttpHandle(request);

    let headers_w: Option<Vec<u16>> =
        extra_headers.map(|h| h.encode_utf16().collect::<Vec<u16>>());
    unsafe {
        WinHttpSendRequest(request.0, headers_w.as_deref(), None, 0, 0, 0)
    }
    .map_err(|e| format!("Network request failed: {e}"))?;

    unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) }
        .map_err(|e| format!("Failed to read HTTP response: {e}"))?;

    let mut status_code = 0u32;
    let mut status_size = std::mem::size_of::<u32>() as u32;
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status_code as *mut u32).cast::<c_void>()),
            &mut status_size,
            std::ptr::null_mut(),
        )
    }
    .map_err(|e| format!("Failed to read HTTP status code: {e}"))?;

    let total_len = query_content_length(request.0);
    Ok((session, connect, request, status_code, total_len))
}

fn query_content_length(request: *mut c_void) -> Option<u64> {
    let mut buf = [0u16; 32];
    let mut byte_len = std::mem::size_of_val(&buf) as u32;
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH,
            PCWSTR::null(),
            Some(buf.as_mut_ptr().cast::<c_void>()),
            &mut byte_len,
            std::ptr::null_mut(),
        )
    };
    if ok.is_err() {
        return None;
    }
    let units = (byte_len as usize) / 2;
    let s = String::from_utf16_lossy(&buf[..units]);
    s.trim().parse::<u64>().ok()
}

fn winhttp_get_bytes(
    url: &str,
    extra_headers: Option<&str>,
    max_bytes: usize,
) -> Result<(u32, Vec<u8>), String> {
    let (_s, _c, req, status, _) = open_request(url, extra_headers)?;
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];

    loop {
        let mut avail = 0u32;
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }
            .map_err(|e| format!("WinHttpQueryDataAvailable failed: {e}"))?;
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(chunk.len()) as u32;
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read,
                &mut read,
            )
        }
        .map_err(|e| format!("WinHttpReadData failed: {e}"))?;
        if read == 0 {
            break;
        }
        if out.len() + (read as usize) > max_bytes {
            return Err("Update response exceeded maximum size".to_string());
        }
        out.extend_from_slice(&chunk[..read as usize]);
    }
    Ok((status, out))
}

fn winhttp_download_file(
    url: &str,
    dest: &Path,
    on_progress: impl Fn(u64, Option<u64>),
) -> Result<String, String> {
    let (_s, _c, req, status, total) = open_request(url, None)?;
    if status != 200 {
        return Err(format!("Installer download returned HTTP {status}"));
    }
    if let Some(t) = total
        && t > MAX_INSTALLER_BYTES
    {
        return Err("Installer file exceeds safety size limit".to_string());
    }

    let mut file = File::create(dest)
        .map_err(|e| format!("Failed to create installer temp file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;
    on_progress(0, total);

    loop {
        let mut avail = 0u32;
        unsafe { WinHttpQueryDataAvailable(req.0, &mut avail) }
            .map_err(|e| format!("Download interrupted: {e}"))?;
        if avail == 0 {
            break;
        }
        let to_read = (avail as usize).min(chunk.len()) as u32;
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                req.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read,
                &mut read,
            )
        }
        .map_err(|e| format!("Download read failed: {e}"))?;
        if read == 0 {
            break;
        }
        let slice = &chunk[..read as usize];
        downloaded = downloaded.saturating_add(read as u64);
        if downloaded > MAX_INSTALLER_BYTES {
            let _ = fs::remove_file(dest);
            return Err("Installer exceeded maximum size limit".to_string());
        }
        file.write_all(slice)
            .map_err(|e| format!("Failed writing installer to disk: {e}"))?;
        hasher.update(slice);

        if downloaded.saturating_sub(last_reported) >= 128 * 1024 {
            last_reported = downloaded;
            on_progress(downloaded, total);
        }
    }
    file.flush()
        .map_err(|e| format!("Failed flushing installer file: {e}"))?;
    on_progress(downloaded, total);
    Ok(hasher.finalize_hex())
}

fn to_wide_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Minimal, dependency-free RFC 6234 SHA-256 hasher for installer verification.
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

impl Sha256 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
        0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];

    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f,
                0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self
            .total_bits
            .wrapping_add((data.len() as u64).wrapping_mul(8));
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take]
                .copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: [u8; 64] = data[..64].try_into().unwrap();
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bits = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write;
            let _ = write!(&mut hex, "{word:08x}");
        }
        hex
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7)
                ^ w[i - 15].rotate_right(18)
                ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17)
                ^ w[i - 2].rotate_right(19)
                ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] =
            self.state;
        for (&k, &word) in Self::K.iter().zip(&w) {
            let s1 =
                e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k)
                .wrapping_add(word);
            let s0 =
                a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        for (slot, delta) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h])
        {
            *slot = slot.wrapping_add(delta);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions_accurately() {
        assert!(is_newer_version("0.3.0", "0.3.1"));
        assert!(is_newer_version("0.3.0", "v0.4.0"));
        assert!(is_newer_version("0.3.0", "1.0.0"));
        assert!(is_newer_version("0.3.0-rc.1", "0.3.0"));
        assert!(!is_newer_version("0.3.0", "0.3.0"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
        assert!(!is_newer_version("0.3.0", "0.3.0-rc.1"));
    }

    #[test]
    fn parses_github_release_payload_and_assets() {
        let json = br#"{
            "tag_name": "v0.4.0",
            "html_url": "https://github.com/omarabady1/sluice/releases/tag/v0.4.0",
            "draft": false,
            "prerelease": false,
            "assets": [
                {
                    "name": "Sluice-Setup-0.4.0-x64.exe",
                    "browser_download_url": "https://github.com/omarabady1/sluice/releases/download/v0.4.0/Sluice-Setup-0.4.0-x64.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/omarabady1/sluice/releases/download/v0.4.0/SHA256SUMS.txt"
                }
            ]
        }"#;

        let rel = parse_latest_release(json)
            .expect("parse")
            .expect("stable release");
        assert_eq!(rel.version, "0.4.0");
        assert_eq!(rel.installer_name, "Sluice-Setup-0.4.0-x64.exe");
        assert!(rel.checksums_url.is_some());
    }

    #[test]
    fn ignores_prerelease_and_rejects_untrusted_hosts() {
        let pre = br#"{"tag_name":"v0.5.0-rc.1","draft":false,"prerelease":true,"assets":[]}"#;
        assert!(parse_latest_release(pre).expect("parse").is_none());

        assert!(is_allowed_github_url(
            "https://github.com/omarabady1/sluice/releases"
        ));
        assert!(is_allowed_github_url(
            "https://objects.githubusercontent.com/file"
        ));
        assert!(!is_allowed_github_url(
            "http://github.com/omarabady1/sluice"
        ));
        assert!(!is_allowed_github_url(
            "https://evil.example.com/Sluice-Setup-0.4.0-x64.exe"
        ));
    }

    #[test]
    fn sha256_matches_nist_vectors_and_parses_sums() {
        let mut empty = Sha256::new();
        empty.update(b"");
        assert_eq!(
            empty.finalize_hex(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );

        let mut abc = Sha256::new();
        abc.update(b"abc");
        assert_eq!(
            abc.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let sums = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  Sluice-Setup-0.4.0-x64.exe\n";
        assert_eq!(
            parse_sha256_for_asset(sums, "Sluice-Setup-0.4.0-x64.exe")
                .as_deref(),
            Some(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
            )
        );
    }
}
