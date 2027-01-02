use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use zip::ZipArchive;

pub const RELEASE_REPO: &str = "lee-gangjin/stream_viewer";
pub const FEED_URL: &str =
    "https://github.com/lee-gangjin/stream_viewer/releases/download/stream_viewer-feed/latest.json";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const ALLOWED_REDIRECT_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];
const MAX_REDIRECTS: usize = 5;
const MAX_FEED_BYTES: usize = 64 * 1024;
const MAX_PACKAGE_BYTES: u64 = 1024 * 1024 * 1024;
const REQUIRED_WINDOWS_EXE: &str = "stream_viewer.exe";

pub fn current_build_number() -> u64 {
    option_env!("STREAM_VIEWER_BUILD_NUMBER")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0)
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdatePackage {
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateFeed {
    pub version: String,
    #[serde(default)]
    pub build_number: u64,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    #[allow(dead_code)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub packages: HashMap<String, UpdatePackage>,
    #[serde(default)]
    #[allow(dead_code)]
    pub published_at: String,
}

#[derive(Debug, Clone)]
pub struct AvailableUpdate {
    pub version: String,
    pub build_number: u64,
    #[allow(dead_code)]
    pub tag: String,
    pub notes: String,
    pub html_url: String,
    pub package: UpdatePackage,
}

pub enum UpdateInstallEvent {
    Progress { downloaded: u64, total: u64 },
    Status(String),
}

fn current_platform_key() -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        Some("windows")
    } else if cfg!(target_os = "macos") {
        Some("macos")
    } else {
        None
    }
}

fn build_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .build();
    config.into()
}

pub fn validate_release_url(url: &str, repo: &str) -> Result<()> {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace()) {
        bail!("허용되지 않는 URL 형식입니다.");
    }
    let expected_prefix = format!("https://github.com/{repo}/releases/download/");
    if !trimmed.starts_with(&expected_prefix) {
        bail!("허용되지 않는 릴리스 URL입니다 (동일 저장소 releases/download/ HTTPS만 허용).");
    }
    if trimmed.contains("..") {
        bail!("허용되지 않는 경로 탐색 문자가 URL에 포함되어 있습니다.");
    }
    let host_part = &trimmed["https://".len()..];
    let authority = host_part.split('/').next().unwrap_or("");
    if authority.contains('@') || !authority.eq_ignore_ascii_case("github.com") {
        bail!("허용되지 않는 URL 호스트입니다.");
    }
    Ok(())
}

pub fn validate_redirect_url(url: &str) -> Result<String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") || trimmed.chars().any(|c| c.is_whitespace()) {
        bail!("리다이렉트 URL은 HTTPS여야 합니다.");
    }
    let rest = &trimmed["https://".len()..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        bail!("유효하지 않은 리다이렉트 호스트입니다.");
    }
    let host = authority.split(':').next().unwrap_or("").to_ascii_lowercase();
    if let Some(port) = authority.split(':').nth(1)
        && port != "443"
    {
        bail!("허용되지 않는 리다이렉트 포트입니다: {port}");
    }
    if !ALLOWED_REDIRECT_HOSTS.iter().any(|h| *h == host) {
        bail!("차단된 리다이렉트 호스트입니다: {host}");
    }
    Ok(trimmed.to_string())
}

fn fetch_with_safe_redirects(
    agent: &ureq::Agent,
    start_url: &str,
    repo: &str,
    max_bytes: u64,
) -> Result<ureq::http::Response<ureq::Body>> {
    validate_release_url(start_url, repo)?;
    let mut current_url = start_url.to_string();

    for step in 0..=MAX_REDIRECTS {
        let resp = agent
            .get(&current_url)
            .header("User-Agent", "stream_viewer-updater")
            .call()
            .with_context(|| format!("업데이트 서버 요청 실패: {current_url}"))?;

        let status = resp.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            if step == MAX_REDIRECTS {
                bail!("리다이렉트 횟수가 상한({MAX_REDIRECTS}회)을 초과했습니다.");
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| anyhow!("리다이렉트 응답에 Location 헤더가 없습니다."))?;
            current_url = validate_redirect_url(location)?;
            continue;
        }

        if status != 200 {
            bail!("업데이트 서버 응답 오류 (HTTP {status})");
        }

        if let Some(len) = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
            && len > max_bytes
        {
            bail!("응답 크기가 허용 상한을 초과했습니다 ({len} > {max_bytes}).");
        }

        return Ok(resp);
    }

    bail!("리다이렉트 처리 중 예기치 않은 오류가 발생했습니다.")
}

fn parse_semver(v: &str) -> Option<(u64, u64, u64)> {
    let clean = v.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(
    current_ver: &str,
    current_build: u64,
    remote_ver: &str,
    remote_build: u64,
) -> bool {
    match (parse_semver(current_ver), parse_semver(remote_ver)) {
        (Some(cur), Some(rem)) if rem != cur => rem > cur,
        _ => remote_build > current_build,
    }
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

pub fn check_for_update() -> Result<Option<AvailableUpdate>> {
    let platform_key = current_platform_key()
        .ok_or_else(|| anyhow!("현재 플랫폼에서는 인앱 자동 업데이트를 지원하지 않습니다."))?;

    let agent = build_agent();
    let mut resp = fetch_with_safe_redirects(&agent, FEED_URL, RELEASE_REPO, MAX_FEED_BYTES as u64)?;
    let mut buf = Vec::with_capacity(4096);
    resp.body_mut()
        .as_reader()
        .take((MAX_FEED_BYTES as u64) + 1)
        .read_to_end(&mut buf)
        .context("업데이트 피드(latest.json) 읽기 실패")?;
    if buf.len() > MAX_FEED_BYTES {
        bail!("업데이트 피드 크기가 64KB 상한을 초과했습니다.");
    }

    let feed: UpdateFeed =
        serde_json::from_slice(&buf).context("업데이트 피드(latest.json) JSON 파싱 실패")?;

    let Some(pkg) = feed.packages.get(platform_key).cloned() else {
        return Ok(None);
    };

    if pkg.size == 0 || pkg.size > MAX_PACKAGE_BYTES {
        bail!("유효하지 않은 패키지 크기입니다: {}", pkg.size);
    }
    if !is_valid_sha256_hex(&pkg.sha256) {
        bail!("유효하지 않은 SHA-256 해시 형식입니다.");
    }
    validate_release_url(&pkg.url, RELEASE_REPO)?;

    if !is_newer_version(
        CURRENT_VERSION,
        current_build_number(),
        &feed.version,
        feed.build_number,
    ) {
        return Ok(None);
    }

    Ok(Some(AvailableUpdate {
        version: feed.version,
        build_number: feed.build_number,
        tag: feed.tag,
        notes: feed.notes,
        html_url: feed.html_url,
        package: pkg,
    }))
}

fn choose_work_dir(install_dir: &Path) -> Result<PathBuf> {
    let beside = install_dir.join(".update_staging");
    if try_prepare_dir(&beside).is_ok() {
        return Ok(beside);
    }
    let fallback = std::env::temp_dir().join("stream_viewer_update");
    try_prepare_dir(&fallback)
        .with_context(|| format!("업데이트 작업 디렉터리 생성 실패: {}", fallback.display()))?;
    Ok(fallback)
}

fn try_prepare_dir(dir: &Path) -> Result<()> {
    if dir.exists() {
        let _ = fs::remove_dir_all(dir);
    }
    fs::create_dir_all(dir)?;
    let probe = dir.join(".write_test");
    fs::write(&probe, b"ok")?;
    let _ = fs::remove_file(&probe);
    Ok(())
}

fn is_safe_archive_path(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

pub fn verify_and_extract_zip(
    zip_path: &Path,
    expected_size: u64,
    expected_sha256: &str,
    extract_dir: &Path,
    required_entry: &str,
) -> Result<()> {
    if expected_size == 0 || expected_size > MAX_PACKAGE_BYTES {
        bail!("유효하지 않은 패키지 크기입니다: {expected_size}");
    }
    if !is_valid_sha256_hex(expected_sha256) {
        bail!("유효하지 않은 SHA-256 형식입니다.");
    }

    let mut file = File::open(zip_path).context("다운로드된 패키지 파일 열기 실패")?;
    let mut hasher = Sha256::new();
    let mut total: u64 = 0;
    let mut chunk = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut chunk)?;
        if n == 0 {
            break;
        }
        total = total.saturating_add(n as u64);
        if total > MAX_PACKAGE_BYTES || total > expected_size {
            bail!("다운로드 파일 크기가 예상 크기를 초과했습니다.");
        }
        hasher.update(&chunk[..n]);
    }
    if total != expected_size {
        bail!("다운로드 크기 불일치 (기대: {expected_size}, 실제: {total})");
    }
    let actual_hex = bytes_to_lower_hex(&hasher.finalize());
    if !actual_hex.eq_ignore_ascii_case(expected_sha256) {
        bail!("SHA-256 해시 검증 실패 (파일이 손상되었거나 변조되었습니다).");
    }

    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file).context("ZIP 압축 파일 열기 실패")?;
    let mut found_required = false;
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        let Some(rel) = entry.enclosed_name() else {
            bail!("압축 파일에 안전하지 않은 경로가 포함되어 있습니다.");
        };
        if !is_safe_archive_path(&rel) {
            bail!("압축 파일에 허용되지 않는 경로가 포함되어 있습니다.");
        }
        if !entry.is_dir()
            && rel
                .to_string_lossy()
                .replace('\\', "/")
                .eq_ignore_ascii_case(required_entry)
        {
            found_required = true;
        }
    }
    if !found_required {
        bail!("패키지에 필수 실행 파일({required_entry})이 없습니다.");
    }

    if extract_dir.exists() {
        let _ = fs::remove_dir_all(extract_dir);
    }
    fs::create_dir_all(extract_dir)?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let Some(rel) = entry.enclosed_name() else {
            bail!("압축 해제 중 안전하지 않은 경로가 감지되었습니다.");
        };
        let out_path = extract_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let mut out = File::create(&out_path)?;
            io::copy(&mut entry, &mut out)?;
        }
    }
    Ok(())
}

pub fn download_verify_and_launch_helper(
    update: &AvailableUpdate,
    mut on_event: impl FnMut(UpdateInstallEvent),
) -> Result<()> {
    let exe_path = std::env::current_exe().context("현재 실행 파일 경로 확인 실패")?;
    let install_dir = exe_path
        .parent()
        .ok_or_else(|| anyhow!("설치 폴더를 확인할 수 없습니다."))?;
    let work_dir = choose_work_dir(install_dir)?;
    let zip_path = work_dir.join("update.zip");
    let extract_dir = work_dir.join("extracted");

    on_event(UpdateInstallEvent::Status("업데이트 패키지 다운로드 중...".into()));

    let agent = build_agent();
    let mut resp =
        fetch_with_safe_redirects(&agent, &update.package.url, RELEASE_REPO, update.package.size)?;
    let mut reader = resp.body_mut().as_reader();
    let mut out = File::create(&zip_path).context("임시 패키지 파일 생성 실패")?;
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        downloaded = downloaded.saturating_add(n as u64);
        if downloaded > update.package.size || downloaded > MAX_PACKAGE_BYTES {
            bail!("다운로드 크기가 예상 크기를 초과해 중단했습니다.");
        }
        out.write_all(&buf[..n])?;
        on_event(UpdateInstallEvent::Progress {
            downloaded,
            total: update.package.size,
        });
    }
    out.flush()?;
    drop(out);

    on_event(UpdateInstallEvent::Status("무결성(SHA-256) 및 필수 파일 검증 중...".into()));
    verify_and_extract_zip(
        &zip_path,
        update.package.size,
        &update.package.sha256,
        &extract_dir,
        REQUIRED_WINDOWS_EXE,
    )?;

    on_event(UpdateInstallEvent::Status("업데이트 헬퍼 실행 및 핸드셰이크 대기 중...".into()));
    spawn_update_helper(&work_dir, &extract_dir, install_dir, &exe_path)?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn spawn_update_helper(
    work_dir: &Path,
    extract_dir: &Path,
    install_dir: &Path,
    exe_path: &Path,
) -> Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Stdio;
    // CREATE_NO_WINDOW (not DETACHED_PROCESS): powershell.exe exits silently with code 0
    // without running the script when spawned with DETACHED_PROCESS from a GUI subsystem app.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

    let ready_file = work_dir.join("helper-ready");
    let _ = fs::remove_file(&ready_file);
    let script_path = work_dir.join("apply_update.ps1");
    let script = r#"param(
    [Parameter(Mandatory=$true)][int]$ParentPid,
    [Parameter(Mandatory=$true)][string]$SourceDir,
    [Parameter(Mandatory=$true)][string]$InstallDir,
    [Parameter(Mandatory=$true)][string]$ExePath,
    [Parameter(Mandatory=$true)][string]$ReadyFile,
    [Parameter(Mandatory=$true)][string]$WorkDir
)
$ErrorActionPreference = "Stop"
Set-Content -LiteralPath $ReadyFile -Value "ready" -Encoding UTF8 -Force
for ($i = 0; $i -lt 120; $i++) {
    if (-not (Get-Process -Id $ParentPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 250
}
for ($attempt = 0; $attempt -lt 20; $attempt++) {
    try {
        Get-ChildItem -LiteralPath $SourceDir -Force | ForEach-Object {
            Copy-Item -LiteralPath $_.FullName -Destination $InstallDir -Recurse -Force -ErrorAction Stop
        }
        break
    } catch {
        Start-Sleep -Milliseconds 300
        if ($attempt -eq 19) { throw }
    }
}
Start-Process -FilePath $ExePath -WorkingDirectory $InstallDir
Start-Sleep -Milliseconds 800
Remove-Item -LiteralPath $WorkDir -Recurse -Force -ErrorAction SilentlyContinue
"#;
    fs::write(&script_path, script).context("업데이트 헬퍼 스크립트 생성 실패")?;

    let parent_pid = std::process::id().to_string();
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ])
        .arg(&script_path)
        .args(["-ParentPid", &parent_pid, "-SourceDir"])
        .arg(extract_dir)
        .arg("-InstallDir")
        .arg(install_dir)
        .arg("-ExePath")
        .arg(exe_path)
        .arg("-ReadyFile")
        .arg(&ready_file)
        .arg("-WorkDir")
        .arg(work_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .context("업데이트 헬퍼 실행 실패")?;

    wait_for_helper_ready(&mut child, &ready_file, Duration::from_secs(10))
}

#[cfg(not(target_os = "windows"))]
fn spawn_update_helper(
    work_dir: &Path,
    extract_dir: &Path,
    install_dir: &Path,
    exe_path: &Path,
) -> Result<()> {
    let ready_file = work_dir.join("helper-ready");
    let _ = fs::remove_file(&ready_file);
    let script_path = work_dir.join("apply_update.sh");
    let script = r#"#!/bin/sh
PARENT_PID="$1"
SRC="$2"
DST="$3"
EXE="$4"
READY="$5"
WORKDIR="$6"
echo "ready" > "$READY"
for i in $(seq 1 120); do
    kill -0 "$PARENT_PID" 2>/dev/null || break
    sleep 0.25
done
cp -Rf "$SRC"/. "$DST"/
nohup "$EXE" >/dev/null 2>&1 &
sleep 1
rm -rf "$WORKDIR"
"#;
    fs::write(&script_path, script)?;
    let mut child = Command::new("sh")
        .arg(&script_path)
        .arg(std::process::id().to_string())
        .arg(extract_dir)
        .arg(install_dir)
        .arg(exe_path)
        .arg(&ready_file)
        .arg(work_dir)
        .spawn()
        .context("업데이트 헬퍼 실행 실패")?;

    wait_for_helper_ready(&mut child, &ready_file, Duration::from_secs(10))
}

fn wait_for_helper_ready(
    child: &mut std::process::Child,
    ready_file: &Path,
    timeout: Duration,
) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if ready_file.exists() {
            return Ok(());
        }
        if let Some(status) = child.try_wait()? {
            if ready_file.exists() {
                return Ok(());
            }
            bail!("업데이트 헬퍼가 준비 신호 없이 종료되었습니다 (코드: {status}).");
        }
        thread::sleep(Duration::from_millis(100));
    }
    bail!("업데이트 헬퍼 준비 신호(helper-ready) 대기 시간이 초과되었습니다.");
}

fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_release_and_redirect_urls() {
        let repo = RELEASE_REPO;
        assert!(validate_release_url(FEED_URL, repo).is_ok());
        assert!(
            validate_release_url(
                "http://github.com/lee-gangjin/stream_viewer/releases/download/v1.0.0/app.zip",
                repo
            )
            .is_err()
        );
        assert!(
            validate_release_url(
                "https://github.com/other/repo/releases/download/v1.0.0/app.zip",
                repo
            )
            .is_err()
        );
        assert!(
            validate_release_url(
                "https://github.com/lee-gangjin/stream_viewer/releases/download/v1.0.0/../evil.zip",
                repo
            )
            .is_err()
        );

        assert!(validate_redirect_url("https://objects.githubusercontent.com/a/b").is_ok());
        assert!(validate_redirect_url("https://release-assets.githubusercontent.com/a").is_ok());
        assert!(validate_redirect_url("https://evil.example.com/a").is_err());
        assert!(validate_redirect_url("http://github.com/a").is_err());
        assert!(validate_redirect_url("https://user@github.com/a").is_err());
    }

    #[test]
    fn compares_semver_and_build_numbers() {
        assert!(is_newer_version("0.1.0", 21, "0.2.0", 1));
        assert!(is_newer_version("0.1.0", 21, "0.1.0", 22));
        assert!(!is_newer_version("0.2.0", 5, "0.1.9", 99));
        assert!(!is_newer_version("0.1.0", 21, "0.1.0", 21));
    }

    #[test]
    fn rejects_invalid_hash_and_missing_exe() {
        let dir = std::env::temp_dir().join("sv_updater_unit_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("test.zip");

        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("README.txt", opts).unwrap();
            zw.write_all(b"hello").unwrap();
            zw.finish().unwrap();
        }
        let bytes = fs::read(&zip_path).unwrap();
        let mut h = Sha256::new();
        h.update(&bytes);
        let digest = bytes_to_lower_hex(&h.finalize());

        let extract = dir.join("out");
        assert!(
            verify_and_extract_zip(
                &zip_path,
                bytes.len() as u64,
                &digest,
                &extract,
                REQUIRED_WINDOWS_EXE
            )
            .is_err()
        );
        assert!(
            verify_and_extract_zip(&zip_path, bytes.len() as u64, &"0".repeat(64), &extract, "README.txt")
                .is_err()
        );
        assert!(
            verify_and_extract_zip(&zip_path, bytes.len() as u64, &digest, &extract, "README.txt")
                .is_ok()
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
