use crate::localization::tr;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY: &str = "KaelanTesseract/ADBHelper";
pub const REPOSITORY_URL: &str = "https://github.com/KaelanTesseract/ADBHelper";
pub const ASSET_NAME: &str = "ADBHelper-Windows-x64.exe";
/// Installer published next to the EXE; used to move a standalone copy to an installed one.
pub const SETUP_NAME: &str = "ADBHelper-Setup-x64.exe";
/// Public half of the maintainer's minisign key. Updates are only offered and
/// installed when the release carries a matching signature for this version.
pub(crate) const PUBLIC_KEY: &str = include_str!("../minisign.pub");
const MAX_SIGNATURE_SIZE: u64 = 4096;
/// Background checks after the one at startup; Settings also has a manual check.
pub const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);

pub enum CheckEvent {
    Started,
    Finished(Box<Result<Option<Release>, String>>),
}

pub fn watch_updates(requests: std::sync::mpsc::Receiver<()>, report: impl FnMut(CheckEvent)) {
    watch_with(CHECK_INTERVAL, requests, || check(VERSION), report);
}

fn watch_with(
    interval: Duration,
    requests: std::sync::mpsc::Receiver<()>,
    mut fetch: impl FnMut() -> Result<Option<Release>, String>,
    mut report: impl FnMut(CheckEvent),
) {
    loop {
        report(CheckEvent::Started);
        report(CheckEvent::Finished(Box::new(fetch())));
        match requests.recv_timeout(interval) {
            Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}
const MAX_SIZE: u64 = 250 * 1024 * 1024;
const MAX_ARTWORK_SIZE: u64 = 5 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Patch notes from `releases/v<VERSION>.md`; empty when GitHub did not deliver them.
    pub notes: String,
    pub url: String,
    pub artwork: Option<ReleaseArtwork>,
    /// The signed pictures of the release (`ADBHelper-Assets.tar`), if any.
    pub assets: Option<AssetBundle>,
    download: String,
    /// From the published `.sha256` file.
    sha256: String,
    /// Text of the published `.minisig` file.
    signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetBundle {
    download: String,
    sha256: String,
    signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseArtwork {
    pub markdown_url: String,
    download: String,
}

/// Redirects to `/releases/tag/<tag>` of the latest stable release. Unlike the
/// GitHub REST API (60 requests per hour and address) this needs no API quota.
const LATEST_RELEASE_URL: &str = "https://github.com/KaelanTesseract/ADBHelper/releases/latest";
const MAX_CHECKSUM_SIZE: u64 = 1024;
const MAX_NOTES_SIZE: u64 = 256 * 1024;

/// A file of a published release. Downloads are not counted against the API limit.
fn release_file_url(tag: &str, name: &str) -> String {
    format!("{REPOSITORY_URL}/releases/download/{tag}/{name}")
}

fn signature_name(name: &str) -> String {
    format!("{name}{}", crate::release_signature::SUFFIX)
}

fn checksum_name(name: &str) -> String {
    format!("{name}.sha256")
}

/// The patch notes of a release as committed for its tag (also the release text).
fn patch_notes_url(tag: &str) -> String {
    format!("https://raw.githubusercontent.com/{REPOSITORY}/{tag}/releases/{tag}.md")
}

/// Reads the `Location` of `/releases/latest`: the version of
/// `/releases/tag/v<VERSION>`, or `None` for `/releases` (no release yet).
fn parse_latest_location(location: &str) -> Result<Option<Version>, String> {
    let invalid = || tr!("updater-invalid-release-response-e", e = location);
    let path = location
        .strip_prefix("https://github.com")
        .unwrap_or(location)
        .strip_prefix('/')
        .ok_or_else(invalid)?;
    let mut parts = path.split('/');
    let same_repository = REPOSITORY.split('/').all(|expected| {
        parts
            .next()
            .is_some_and(|part| part.eq_ignore_ascii_case(expected))
    });
    if !same_repository || parts.next() != Some("releases") {
        return Err(invalid());
    }
    match (parts.next(), parts.next(), parts.next()) {
        (None | Some(""), None, None) => Ok(None),
        (Some("tag"), Some(tag), None) => {
            let version = tag
                .strip_prefix('v')
                .and_then(|text| Version::parse(text).ok())
                .filter(|version| format!("v{version}") == tag)
                .ok_or_else(invalid)?;
            Ok(Some(version))
        }
        _ => Err(invalid()),
    }
}

/// The hash at the start of a published `.sha256` file (`<hex>  <name>`).
fn parse_sha256_file(text: &str) -> Option<String> {
    let hash = text
        .trim_start_matches('\u{feff}')
        .split_whitespace()
        .next()?;
    (hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| hash.to_ascii_lowercase())
}

/// GitHub answers 403 or 429 when it limits requests from this address.
fn is_rate_limited(error: &ureq::Error) -> bool {
    matches!(error, ureq::Error::StatusCode(403 | 429))
}

fn check_failed(error: ureq::Error) -> String {
    if is_rate_limited(&error) {
        tr!("updater-github-rate-limited").into()
    } else {
        tr!("updater-update-check-failed-e", e = error)
    }
}

fn download_failed(error: ureq::Error) -> String {
    if is_rate_limited(&error) {
        tr!("updater-github-rate-limited").into()
    } else {
        tr!("updater-download-failed-e", e = error)
    }
}

/// The update offered for `latest`, using `fetch` (address, size limit) to read
/// the small release files; `fetch` gives `None` for a missing file.
fn release_for(
    latest: &Version,
    current: &str,
    mut fetch: impl FnMut(&str, u64) -> Result<Option<String>, String>,
) -> Result<Option<Release>, String> {
    if !latest.pre.is_empty()
        || !latest
            .cmp_precedence(&Version::parse(current).map_err(|e| e.to_string())?)
            .is_gt()
    {
        return Ok(None);
    }
    let tag = format!("v{latest}");
    // The maintainer signs a release on their own PC after GitHub publishes it.
    // Until the signature is uploaded, the release is not offered.
    let Some(signature) = fetch(
        &release_file_url(&tag, &signature_name(ASSET_NAME)),
        MAX_SIGNATURE_SIZE,
    )?
    else {
        return Ok(None);
    };
    let checksum = fetch(
        &release_file_url(&tag, &checksum_name(ASSET_NAME)),
        MAX_CHECKSUM_SIZE,
    )?
    .ok_or(tr!("updater-the-release-has-no-sha-256"))?;
    let sha256 = parse_sha256_file(&checksum).ok_or(tr!("updater-invalid-release-checksum"))?;
    // Missing notes only leave the popup without them.
    let notes = fetch(&patch_notes_url(&tag), MAX_NOTES_SIZE)
        .ok()
        .flatten()
        .unwrap_or_default();
    // Pictures are optional: any problem only drops them, never the EXE update.
    let assets = bundle_for(&tag, &mut fetch).ok().flatten();
    Ok(Some(Release {
        version: latest.to_string(),
        artwork: release_artwork(&tag, &notes),
        notes,
        url: format!("{REPOSITORY_URL}/releases/tag/{tag}"),
        assets,
        download: release_file_url(&tag, ASSET_NAME),
        sha256,
        signature,
    }))
}

/// The picture package of the release `tag` with its signature and hash, or
/// `None` when the release has no signed package.
fn bundle_for(
    tag: &str,
    mut fetch: impl FnMut(&str, u64) -> Result<Option<String>, String>,
) -> Result<Option<AssetBundle>, String> {
    let name = crate::assets::BUNDLE_NAME;
    let Some(signature) = fetch(
        &release_file_url(tag, &signature_name(name)),
        MAX_SIGNATURE_SIZE,
    )?
    else {
        return Ok(None);
    };
    let Some(checksum) = fetch(
        &release_file_url(tag, &checksum_name(name)),
        MAX_CHECKSUM_SIZE,
    )?
    else {
        return Ok(None);
    };
    Ok(parse_sha256_file(&checksum).map(|sha256| AssetBundle {
        download: release_file_url(tag, name),
        sha256,
        signature,
    }))
}

/// Downloads the picture package of `release`, checks it and unpacks it into
/// `%APPDATA%\ADBHelper\assets`. Returns how many pictures it has.
pub fn fetch_assets(release: &Release, progress: impl FnMut(u8)) -> Result<usize, String> {
    let bundle = release
        .assets
        .as_ref()
        .ok_or(tr!("updater-the-release-has-no-signed-pictures"))?;
    fetch_bundle(bundle, &release.version, progress)
}

/// Loads the pictures of the release this app belongs to (tag `v{VERSION}`),
/// for a copy that came without them.
pub fn fetch_assets_of_running_version(progress: impl FnMut(u8)) -> Result<usize, String> {
    let bundle = bundle_for(&format!("v{VERSION}"), fetch_text)?
        .ok_or(tr!("updater-the-release-has-no-signed-pictures"))?;
    fetch_bundle(&bundle, VERSION, progress)
}

fn fetch_bundle(
    bundle: &AssetBundle,
    version: &str,
    mut progress: impl FnMut(u8),
) -> Result<usize, String> {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("adbhelper-assets-{}-{nonce}", std::process::id()));
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(crate::assets::BUNDLE_NAME);
    let result = download_to(&bundle.download, &path, &mut progress).and_then(|_| {
        crate::assets::unpack_verified(&path, &bundle.sha256, &bundle.signature, version)
    });
    let _ = fs::remove_dir_all(&folder);
    result
}

pub fn patch_note_image(line: &str) -> Option<(&str, &str)> {
    let (alt, url) = line.trim().strip_prefix("![")?.split_once("](")?;
    Some((alt, url.strip_suffix(')')?))
}

/// The release graphic, if the notes show it from the release or its tag.
/// It is only displayed (size and decoder limits), never run or installed.
fn release_artwork(tag: &str, notes: &str) -> Option<ReleaseArtwork> {
    let name = format!("ADBHelper-{tag}.png");
    let download = release_file_url(tag, &name);
    let source =
        format!("https://raw.githubusercontent.com/{REPOSITORY}/{tag}/releases/media/{name}");
    let (_, markdown_url) = notes
        .lines()
        .filter_map(patch_note_image)
        .find(|(_, url)| *url == source || *url == download)?;
    Some(ReleaseArtwork {
        markdown_url: markdown_url.to_owned(),
        download: markdown_url.to_owned(),
    })
}

impl ReleaseArtwork {
    pub fn load(&self) -> Result<image::RgbaImage, String> {
        let mut response = agent(Duration::from_secs(15))
            .get(&self.download)
            .header("User-Agent", &user_agent())
            .call()
            .map_err(download_failed)?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(MAX_ARTWORK_SIZE)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        self.decode(&bytes)
    }

    fn decode(&self, bytes: &[u8]) -> Result<image::RgbaImage, String> {
        if bytes.len() as u64 > MAX_ARTWORK_SIZE {
            return Err(tr!("updater-the-download-is-larger-than-the").into());
        }
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(4096);
        limits.max_image_height = Some(4096);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        reader
            .decode()
            .map(|image| image.into_rgba8())
            .map_err(|e| e.to_string())
    }
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(timeout))
        .build()
        .into()
}

/// A neutral identification without personal data.
fn user_agent() -> String {
    format!("ADBHelper/{VERSION}")
}

/// A small text file of a release (signature, checksum, notes), or `None`
/// when GitHub has no such file (404).
fn fetch_text(url: &str, limit: u64) -> Result<Option<String>, String> {
    match agent(Duration::from_secs(20))
        .get(url)
        .header("User-Agent", &user_agent())
        .call()
    {
        Ok(mut response) => response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_string()
            .map(Some)
            .map_err(|e| tr!("updater-download-failed-e", e = e)),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(error) => Err(check_failed(error)),
    }
}

/// The version of the latest stable release, read from the redirect of
/// `/releases/latest` (drafts and prereleases are never "latest" on GitHub).
fn latest_version() -> Result<Option<Version>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(20)))
        .max_redirects(0)
        .build()
        .into();
    let response = match agent
        .get(LATEST_RELEASE_URL)
        .header("User-Agent", &user_agent())
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(error) => return Err(check_failed(error)),
    };
    let location = response
        .headers()
        .get("location")
        .and_then(|value| value.to_str().ok());
    match location {
        Some(location) if response.status().is_redirection() => parse_latest_location(location),
        _ => Err(tr!(
            "updater-invalid-release-response-e",
            e = response.status()
        )),
    }
}

/// Checks the downloaded EXE against the release signature and its version.
fn verify_signature(
    file: &Path,
    signature: &str,
    version: &str,
    public_key: &str,
) -> Result<(), String> {
    verify_signature_of(file, ASSET_NAME, signature, version, public_key)
}

pub(crate) fn verify_signature_of(
    file: &Path,
    file_name: &str,
    signature: &str,
    version: &str,
    public_key: &str,
) -> Result<(), String> {
    let invalid = || tr!("updater-the-update-signature-is-not-valid").to_owned();
    let key = minisign_verify::PublicKey::decode(public_key).map_err(|_| invalid())?;
    let signature = minisign_verify::Signature::decode(signature).map_err(|_| invalid())?;
    if signature.trusted_comment() != crate::release_signature::trusted_comment(file_name, version)
    {
        return Err(invalid());
    }
    let mut verifier = key.verify_stream(&signature).map_err(|_| invalid())?;
    let mut reader = fs::File::open(file).map_err(|e| e.to_string())?;
    let mut buffer = [0_u8; 65536];
    loop {
        let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        verifier.update(&buffer[..count]);
    }
    verifier.finalize().map_err(|_| invalid())
}

pub fn check(current: &str) -> Result<Option<Release>, String> {
    match latest_version()? {
        Some(latest) => release_for(&latest, current, fetch_text),
        None => Ok(None),
    }
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = [0_u8; 65536];
    loop {
        let count = file.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn verify_executable(path: &Path, size: u64, hash: &str) -> Result<(), String> {
    if fs::metadata(path).map_err(|e| e.to_string())?.len() != size {
        return Err(tr!("updater-the-download-is-incomplete").into());
    }
    if sha256_file(path)? != hash.to_ascii_lowercase() {
        return Err(tr!("updater-the-downloaded-file-s-checksum-does").into());
    }
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut dos = [0_u8; 64];
    file.read_exact(&mut dos).map_err(|e| e.to_string())?;
    let pe = u32::from_le_bytes(dos[60..64].try_into().unwrap()) as u64;
    if &dos[..2] != b"MZ" || pe > size.saturating_sub(94) {
        return Err(tr!("updater-invalid-windows-executable").into());
    }
    file.seek(SeekFrom::Start(pe)).map_err(|e| e.to_string())?;
    let mut header = [0_u8; 94];
    file.read_exact(&mut header).map_err(|e| e.to_string())?;
    if &header[..4] != b"PE\0\0"
        || u16::from_le_bytes([header[4], header[5]]) != 0x8664
        || u16::from_le_bytes([header[24], header[25]]) != 0x20b
        || u16::from_le_bytes([header[92], header[93]]) != 2
    {
        return Err(tr!("updater-the-update-is-not-a-windows").into());
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
struct Job {
    target: PathBuf,
    staging: PathBuf,
    parent_pid: u32,
    size: u64,
    sha256: String,
    original_sha256: String,
    version: String,
}

struct StagingGuard {
    path: PathBuf,
    handed_off: bool,
}
impl Drop for StagingGuard {
    fn drop(&mut self) {
        if !self.handed_off {
            for name in ["new.exe", "updater.exe", "job.json", "ready", "status.json"] {
                let _ = fs::remove_file(self.path.join(name));
            }
            let _ = fs::remove_dir(&self.path);
        }
    }
}

#[derive(Serialize, Deserialize)]
struct InstallStatus {
    success: bool,
    message: String,
}

fn update_success(version: &str) -> String {
    tr!(
        "updater-adbhelper-was-updated-to-version-version",
        version = version
    )
}

fn hidden_command(path: &Path) -> Command {
    let mut command = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

/// Streams a release file to `path`, reporting whole percentages when GitHub
/// sends the length. Returns the number of bytes written.
fn download_to(url: &str, path: &Path, progress: &mut impl FnMut(u8)) -> Result<u64, String> {
    let mut output = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut response = agent(Duration::from_secs(600))
        .get(url)
        .header("User-Agent", &user_agent())
        .call()
        .map_err(download_failed)?;
    let headers = response.headers();
    let expected = if headers.contains_key("content-encoding") {
        None
    } else {
        headers
            .get("content-length")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok())
    };
    if expected.is_some_and(|length| length > MAX_SIZE) {
        return Err(tr!("updater-the-download-is-larger-than-the").into());
    }
    let mut reader = response.body_mut().as_reader();
    let mut buffer = [0_u8; 65536];
    let mut total = 0_u64;
    let mut last = 101;
    loop {
        let count = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if count == 0 {
            break;
        }
        total += count as u64;
        if total > MAX_SIZE || expected.is_some_and(|length| total > length) {
            return Err(tr!("updater-the-download-is-larger-than-the").into());
        }
        output
            .write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        if let Some(length) = expected {
            let percent = (total * 100 / length.max(1)) as u8;
            if percent != last {
                progress(percent);
                last = percent;
            }
        }
    }
    if total == 0 || expected.is_some_and(|length| total != length) {
        return Err(tr!("updater-the-download-is-incomplete").into());
    }
    output.sync_all().map_err(|e| e.to_string())?;
    Ok(total)
}

/// The signed installer of the latest release.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InstallerAsset {
    version: String,
    download: String,
    sha256: String,
    signature: String,
}

fn installer_for(
    latest: &Version,
    mut fetch: impl FnMut(&str, u64) -> Result<Option<String>, String>,
) -> Result<InstallerAsset, String> {
    if !latest.pre.is_empty() {
        return Err(tr!("updater-invalid-release-file").into());
    }
    let tag = format!("v{latest}");
    let missing = tr!("updater-the-latest-release-has-no-signed-installer");
    let signature = fetch(
        &release_file_url(&tag, &signature_name(SETUP_NAME)),
        MAX_SIGNATURE_SIZE,
    )?
    .ok_or(missing)?;
    let checksum = fetch(
        &release_file_url(&tag, &checksum_name(SETUP_NAME)),
        MAX_CHECKSUM_SIZE,
    )?
    .ok_or(missing)?;
    let sha256 = parse_sha256_file(&checksum).ok_or(tr!("updater-invalid-release-checksum"))?;
    Ok(InstallerAsset {
        version: latest.to_string(),
        download: release_file_url(&tag, SETUP_NAME),
        sha256,
        signature,
    })
}

/// Downloads the latest installer to a new temporary folder and checks its
/// SHA-256 and signature like an update. Runs off the UI thread.
pub fn download_installer(mut progress: impl FnMut(u8)) -> Result<PathBuf, String> {
    let latest =
        latest_version()?.ok_or(tr!("updater-the-latest-release-has-no-signed-installer"))?;
    let installer = installer_for(&latest, fetch_text)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("adbhelper-setup-{}-{nonce}", std::process::id()));
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(SETUP_NAME);
    let checked = download_to(&installer.download, &path, &mut progress).and_then(|_| {
        if sha256_file(&path)? != installer.sha256 {
            return Err(tr!("updater-the-download-does-not-match").into());
        }
        verify_signature_of(
            &path,
            SETUP_NAME,
            &installer.signature,
            &installer.version,
            PUBLIC_KEY,
        )
    });
    if let Err(error) = checked {
        let _ = fs::remove_dir_all(&folder);
        return Err(error);
    }
    Ok(path)
}

/// Starts the verified installer with its normal wizard.
pub fn launch_installer(path: &Path) -> Result<(), String> {
    Command::new(path)
        .spawn()
        .map(|_| ())
        .map_err(|e| tr!("updater-could-not-start-the-installer", e = e))
}

/// Runs off the UI thread. The original app stays open until the helper is ready.
/// The pictures of the new release are unpacked before the EXE is replaced;
/// if that fails, `log` gets the reason and the EXE update goes on.
pub fn download_and_handoff(
    release: &Release,
    mut progress: impl FnMut(u8),
    mut log: impl FnMut(String),
) -> Result<(), String> {
    let target = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| e.to_string())?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let staging = target
        .parent()
        .ok_or(tr!("updater-application-folder-unavailable"))?
        .join(format!(".adbhelper-update-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging)
        .map_err(|e| tr!("updater-could-not-write-to-the-application", e = e))?;
    let mut guard = StagingGuard {
        path: staging.clone(),
        handed_off: false,
    };
    let download = staging.join("new.exe");
    let size = download_to(&release.download, &download, &mut progress)?;
    verify_executable(&download, size, &release.sha256)?;
    verify_signature(&download, &release.signature, &release.version, PUBLIC_KEY)?;
    if release.assets.is_some()
        && crate::assets::installed_version().as_deref() != Some(release.version.as_str())
    {
        if let Err(error) = fetch_assets(release, |_| {}) {
            log(tr!("assets-pictures-not-loaded", error = error));
        }
    }
    let job = Job {
        target: target.clone(),
        staging: staging.clone(),
        parent_pid: std::process::id(),
        size,
        sha256: release.sha256.clone(),
        original_sha256: sha256_file(&target)?,
        version: release.version.clone(),
    };
    let job_path = staging.join("job.json");
    fs::write(
        &job_path,
        serde_json::to_vec(&job).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let helper = staging.join("updater.exe");
    fs::copy(&target, &helper).map_err(|e| e.to_string())?;
    let mut child = hidden_command(&helper)
        .arg("--apply-update")
        .arg(&job_path)
        .spawn()
        .map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        if staging.join("ready").is_file() {
            guard.handed_off = true;
            return Ok(());
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            return Err(tr!(
                "updater-could-not-start-the-update-helper",
                status = status
            ));
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    Err(tr!("updater-the-update-helper-did-not-respond").into())
}

fn read_job(path: &Path) -> Result<Job, String> {
    let job: Job = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| e.to_string())?;
    let dir = fs::canonicalize(path.parent().ok_or(tr!("updater-invalid-update-job"))?)
        .map_err(|e| e.to_string())?;
    if path.file_name().and_then(|s| s.to_str()) != Some("job.json")
        || fs::canonicalize(&job.staging).map_err(|e| e.to_string())? != dir
        || !dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .starts_with(".adbhelper-update-")
        || job.target.parent().and_then(|p| fs::canonicalize(p).ok())
            != dir.parent().map(Path::to_path_buf)
        || job.target.extension().and_then(|s| s.to_str()) != Some("exe")
    {
        return Err(tr!("updater-invalid-update-job-2").into());
    }
    Ok(job)
}

#[cfg(windows)]
fn wait_for_parent(pid: u32, ready: &Path) -> Result<(), String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, ERROR_INVALID_PARAMETER, WAIT_OBJECT_0},
        System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    };
    if pid == std::process::id() {
        return Err(tr!("updater-invalid-parent-process").into());
    }
    // The handle prevents PID reuse while waiting for the original process to exit.
    unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            if GetLastError() == ERROR_INVALID_PARAMETER {
                fs::write(ready, b"ready").map_err(|e| e.to_string())?;
                return Ok(());
            }
            return Err(tr!("updater-could-not-monitor-the-current-process").into());
        }
        let signal = fs::write(ready, b"ready");
        if signal.is_err() {
            CloseHandle(handle);
            return Err(tr!("updater-could-not-save-the-update-readiness").into());
        }
        let result = WaitForSingleObject(handle, 120_000);
        CloseHandle(handle);
        if result != WAIT_OBJECT_0 {
            return Err(tr!("updater-the-current-app-did-not-close").into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
fn wait_for_parent(_: u32, _: &Path) -> Result<(), String> {
    Err(tr!("updater-automatic-installation-is-available-on-windows").into())
}

pub(crate) fn rename_with_retry(source: &Path, destination: &Path) -> std::io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match fs::rename(source, destination) {
            Ok(()) => return Ok(()),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::WouldBlock
                ) && Instant::now() < deadline =>
            {
                thread::sleep(Duration::from_millis(100))
            }
            Err(error) => return Err(error),
        }
    }
}

fn replace_and_launch(
    target: &Path,
    source: &Path,
    backup: &Path,
    launch: impl FnOnce(&Path) -> std::io::Result<()>,
) -> Result<(), String> {
    rename_with_retry(target, backup)
        .map_err(|e| tr!("updater-could-not-release-the-previous-executable", e = e))?;
    if let Err(error) = rename_with_retry(source, target) {
        rename_with_retry(backup, target).map_err(|restore| {
            tr!(
                "updater-installation-failed-error-restore-failed-restore",
                error = error,
                restore = restore,
                backup = backup.display()
            )
        })?;
        return Err(tr!(
            "updater-installation-failed-and-the-previous-version",
            error = error
        ));
    }
    if let Err(error) = launch(target) {
        rename_with_retry(target, source)
            .and_then(|_| rename_with_retry(backup, target))
            .map_err(|restore| {
                tr!(
                    "updater-launch-failed-error-restore-failed-restore",
                    error = error,
                    restore = restore,
                    backup = backup.display()
                )
            })?;
        return Err(tr!(
            "updater-launch-failed-and-the-previous-version",
            error = error
        ));
    }
    Ok(())
}

pub fn apply_update(path: &Path) -> Result<(), String> {
    let job = read_job(path)?;
    if std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|e| e.to_string())?
        != job.staging.join("updater.exe")
    {
        return Err(tr!("updater-the-update-must-run-through-the").into());
    }
    let source = job.staging.join("new.exe");
    verify_executable(&source, job.size, &job.sha256)?;
    wait_for_parent(job.parent_pid, &job.staging.join("ready"))?;
    let result_path = job.staging.join("status.json");
    let status = InstallStatus {
        success: true,
        message: update_success(&job.version),
    };
    let result = (|| {
        if sha256_file(&job.target)? != job.original_sha256 {
            return Err(tr!("updater-the-update-was-cancelled-because-the").into());
        }
        fs::write(
            &result_path,
            serde_json::to_vec(&status).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        replace_and_launch(
            &job.target,
            &source,
            &job.staging.join("previous.exe"),
            |target| {
                hidden_command(target)
                    .arg("--update-result")
                    .arg(path)
                    .current_dir(target.parent().unwrap())
                    .spawn()
                    .map(|_| ())
            },
        )
    })();
    if let Err(error) = &result {
        let status = InstallStatus {
            success: false,
            message: error.clone(),
        };
        let _ = fs::write(
            &result_path,
            serde_json::to_vec(&status).unwrap_or_default(),
        );
        if job.target.is_file() {
            let _ = hidden_command(&job.target)
                .arg("--update-result")
                .arg(path)
                .spawn();
        }
    }
    result
}

pub fn startup_notice() -> Option<String> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.to_str()? != "--update-result" {
        return None;
    }
    let path = PathBuf::from(args.next()?);
    let job = read_job(&path).ok()?;
    if std::env::current_exe().and_then(fs::canonicalize).ok()? != job.target {
        return None;
    }
    let status: InstallStatus =
        serde_json::from_slice(&fs::read(job.staging.join("status.json")).ok()?).ok()?;
    // Keep the old executable until the new GUI has successfully initialized.
    if status.success && verify_executable(&job.target, job.size, &job.sha256).is_ok() {
        let notice = update_success(&job.version);
        thread::spawn(move || {
            for _ in 0..30 {
                for name in ["previous.exe", "new.exe", "updater.exe"] {
                    let _ = fs::remove_file(job.staging.join(name));
                }
                if !job.staging.join("updater.exe").exists() {
                    for name in ["ready", "status.json", "job.json"] {
                        let _ = fs::remove_file(job.staging.join(name));
                    }
                    let _ = fs::remove_dir(&job.staging);
                    break;
                }
                thread::sleep(Duration::from_millis(200));
            }
        });
        return Some(notice);
    }
    Some(status.message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_continue_without_ui_events_and_stop_after_sender_is_dropped() {
        let (request_tx, request_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            watch_with(
                Duration::from_millis(20),
                request_rx,
                || Ok(None),
                |event| {
                    if let CheckEvent::Finished(result) = event {
                        result_tx.send(result.is_ok()).unwrap();
                    }
                },
            )
        });
        assert!(result_rx.recv_timeout(Duration::from_secs(2)).unwrap());
        assert!(result_rx.recv_timeout(Duration::from_secs(2)).unwrap());
        drop(request_tx);
        worker.join().unwrap();
    }

    #[test]
    fn manual_check_wakes_the_same_worker_after_a_network_error() {
        let (request_tx, request_rx) = std::sync::mpsc::channel();
        let (result_tx, result_rx) = std::sync::mpsc::channel();
        let worker = thread::spawn(move || {
            let mut count = 0;
            watch_with(
                Duration::from_secs(60),
                request_rx,
                || {
                    count += 1;
                    if count == 1 {
                        Err("offline".into())
                    } else {
                        Ok(None)
                    }
                },
                |event| {
                    if let CheckEvent::Finished(result) = event {
                        result_tx.send(result.is_ok()).unwrap();
                    }
                },
            );
        });
        assert!(!result_rx.recv_timeout(Duration::from_secs(2)).unwrap());
        request_tx.send(()).unwrap();
        assert!(result_rx.recv_timeout(Duration::from_secs(2)).unwrap());
        drop(request_tx);
        worker.join().unwrap();
    }

    #[test]
    fn each_check_reports_started_before_result() {
        let (request_tx, request_rx) = std::sync::mpsc::channel();
        drop(request_tx);
        let mut events = Vec::new();
        watch_with(
            Duration::from_secs(60),
            request_rx,
            || Ok(None),
            |event| events.push(matches!(event, CheckEvent::Started)),
        );
        assert_eq!(events, vec![true, false]);
    }
    struct TestDir(PathBuf);
    impl TestDir {
        fn new() -> Self {
            let root = std::env::current_dir()
                .unwrap()
                .join("target")
                .join("update-tests");
            fs::create_dir_all(&root).unwrap();
            let path = root.join(format!(
                "adbhelper-test-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }
    impl Drop for TestDir {
        fn drop(&mut self) {
            for name in ["target.exe", "new.exe", "previous.exe"] {
                let _ = fs::remove_file(self.file(name));
            }
            let _ = fs::remove_dir(&self.0);
        }
    }
    type Files = Vec<(String, String)>;

    /// A fake github.com: answers the listed addresses, everything else is a 404.
    fn github(files: Files) -> impl FnMut(&str, u64) -> Result<Option<String>, String> {
        move |url, limit| match files.iter().find(|(address, _)| address == url) {
            Some((_, body)) if body.len() as u64 > limit => Err("too large".into()),
            Some((_, body)) if body == "403" => Err(check_failed(ureq::Error::StatusCode(403))),
            Some((_, body)) => Ok(Some(body.clone())),
            None => Ok(None),
        }
    }

    /// The files of a signed release with patch notes, like the release workflow
    /// and `Sign-Release.ps1` publish them.
    fn published(tag: &str) -> Files {
        vec![
            (
                release_file_url(tag, &signature_name(ASSET_NAME)),
                "untrusted comment: exe signature".into(),
            ),
            (
                release_file_url(tag, &checksum_name(ASSET_NAME)),
                format!("{}  {ASSET_NAME}\r\n", "A".repeat(64)),
            ),
            (
                patch_notes_url(tag),
                "## Changes\n- Update function improved.".into(),
            ),
        ]
    }

    fn with_file(mut files: Files, url: String, body: &str) -> Files {
        files.retain(|(address, _)| *address != url);
        files.push((url, body.into()));
        files
    }

    fn without(mut files: Files, url: &str) -> Files {
        files.retain(|(address, _)| address != url);
        files
    }

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn offered(tag: &str, current: &str, files: Files) -> Result<Option<Release>, String> {
        let latest = version(tag.strip_prefix('v').unwrap());
        release_for(&latest, current, github(files))
    }

    #[test]
    fn the_latest_redirect_gives_the_tag_or_no_release() {
        let base = format!("{REPOSITORY_URL}/releases");
        assert_eq!(
            parse_latest_location(&format!("{base}/tag/v0.7.3")),
            Ok(Some(version("0.7.3")))
        );
        assert_eq!(
            parse_latest_location(&format!("/{REPOSITORY}/releases/tag/v1.2.3")),
            Ok(Some(version("1.2.3")))
        );
        // GitHub may write the owner in another case.
        assert_eq!(
            parse_latest_location(
                "https://github.com/kaelantesseract/adbhelper/releases/tag/v1.0.0"
            ),
            Ok(Some(version("1.0.0")))
        );
        // A prerelease tag is read, but never offered (see release_for).
        assert_eq!(
            parse_latest_location(&format!("{base}/tag/v0.8.0-rc.1")),
            Ok(Some(version("0.8.0-rc.1")))
        );
        // Without any release GitHub sends the visitor to the release list.
        assert_eq!(parse_latest_location(&base), Ok(None));
        assert_eq!(parse_latest_location(&format!("{base}/")), Ok(None));
        for junk in [
            String::new(),
            "not a url".into(),
            format!("{base}/tag/latest"),
            format!("{base}/tag/0.7.3"),
            format!("{base}/tag/v0.7"),
            format!("{base}/tag/v0.7.3/extra"),
            format!("{base}/tag/v07.3"),
            format!("{base}/download/v0.7.3/{ASSET_NAME}"),
            "https://example.com/KaelanTesseract/ADBHelper/releases/tag/v1.0.0".into(),
            "https://github.com/Other/ADBHelper/releases/tag/v1.0.0".into(),
            "http://github.com/KaelanTesseract/ADBHelper/releases/tag/v1.0.0".into(),
            "https://github.com/login?return_to=%2Freleases".into(),
        ] {
            assert!(parse_latest_location(&junk).is_err(), "{junk}");
        }
    }

    #[test]
    fn checksum_files_give_the_hash_at_the_start() {
        let hash = "0123456789abcdefABCDEF".repeat(3)[..64].to_owned();
        let lower = hash.to_ascii_lowercase();
        assert_eq!(
            parse_sha256_file(&format!("{hash}  {ASSET_NAME}\r\n")),
            Some(lower.clone())
        );
        assert_eq!(parse_sha256_file(&format!("{hash}\n")), Some(lower.clone()));
        assert_eq!(
            parse_sha256_file(&format!("\u{feff}{hash} *x")),
            Some(lower)
        );
        for broken in [
            String::new(),
            "a".repeat(63),
            "a".repeat(65),
            format!("{}g", "a".repeat(63)),
            format!("sha256:{}", "a".repeat(64)),
            format!("<html>{}", "a".repeat(64)),
        ] {
            assert_eq!(parse_sha256_file(&broken), None, "{broken}");
        }
    }

    #[test]
    fn release_files_have_fixed_addresses_outside_the_api() {
        assert_eq!(
            LATEST_RELEASE_URL,
            "https://github.com/KaelanTesseract/ADBHelper/releases/latest"
        );
        assert_eq!(
            release_file_url("v0.7.3", ASSET_NAME),
            "https://github.com/KaelanTesseract/ADBHelper/releases/download/v0.7.3/ADBHelper-Windows-x64.exe"
        );
        assert_eq!(
            release_file_url("v0.7.3", &signature_name(SETUP_NAME)),
            "https://github.com/KaelanTesseract/ADBHelper/releases/download/v0.7.3/ADBHelper-Setup-x64.exe.minisig"
        );
        assert_eq!(
            release_file_url("v0.7.3", &checksum_name(crate::assets::BUNDLE_NAME)),
            "https://github.com/KaelanTesseract/ADBHelper/releases/download/v0.7.3/ADBHelper-Assets.tar.sha256"
        );
        assert_eq!(
            patch_notes_url("v0.7.3"),
            "https://raw.githubusercontent.com/KaelanTesseract/ADBHelper/v0.7.3/releases/v0.7.3.md"
        );
    }

    #[test]
    fn version_order_uses_semver_not_text_or_build_metadata() {
        assert!(offered("v0.10.0", "0.9.0", published("v0.10.0"))
            .unwrap()
            .is_some());
        assert!(offered("v0.2.0", "0.2.0", published("v0.2.0"))
            .unwrap()
            .is_none());
        assert!(
            offered("v0.2.0+build2", "0.2.0+build1", published("v0.2.0+build2"))
                .unwrap()
                .is_none()
        );
        assert!(offered("v0.2.0-rc.1", "0.1.0", published("v0.2.0-rc.1"))
            .unwrap()
            .is_none());
    }

    #[test]
    fn a_signed_release_is_offered_with_its_files_and_notes() {
        let found = offered("v0.5.0", "0.4.0", published("v0.5.0"))
            .unwrap()
            .unwrap();
        assert_eq!(found.version, "0.5.0");
        assert_eq!(found.url, format!("{REPOSITORY_URL}/releases/tag/v0.5.0"));
        assert_eq!(found.notes, "## Changes\n- Update function improved.");
        assert_eq!(found.download, release_file_url("v0.5.0", ASSET_NAME));
        assert_eq!(found.sha256, "a".repeat(64));
        assert_eq!(found.signature, "untrusted comment: exe signature");
        assert_eq!(found.assets, None);
        assert_eq!(found.artwork, None);
    }

    #[test]
    fn unsigned_releases_are_not_offered_yet() {
        // The maintainer signs after GitHub publishes; until then: no update, no error.
        let signature = release_file_url("v0.5.0", &signature_name(ASSET_NAME));
        let unsigned = without(published("v0.5.0"), &signature);
        assert_eq!(offered("v0.5.0", "0.4.0", unsigned).unwrap(), None);
        // A blocked request is an error, never a silent "no update".
        let blocked = with_file(published("v0.5.0"), signature.clone(), "403");
        assert_eq!(
            offered("v0.5.0", "0.4.0", blocked).unwrap_err(),
            tr!("updater-github-rate-limited")
        );
        let huge = "x".repeat(MAX_SIGNATURE_SIZE as usize + 1);
        let oversized = with_file(published("v0.5.0"), signature, &huge);
        assert!(offered("v0.5.0", "0.4.0", oversized).is_err());
    }

    #[test]
    fn a_release_needs_a_valid_checksum_file() {
        let checksum = release_file_url("v0.3.0", &checksum_name(ASSET_NAME));
        assert!(offered("v0.3.0", "0.2.0", without(published("v0.3.0"), &checksum)).is_err());
        let junk = with_file(published("v0.3.0"), checksum, "<html>Not Found</html>");
        assert!(offered("v0.3.0", "0.2.0", junk).is_err());
    }

    #[test]
    fn missing_patch_notes_only_hide_the_notes() {
        let notes = patch_notes_url("v0.3.0");
        let found = offered("v0.3.0", "0.2.0", without(published("v0.3.0"), &notes))
            .unwrap()
            .unwrap();
        assert_eq!(found.notes, "");
        let blocked = with_file(published("v0.3.0"), notes, "403");
        assert!(offered("v0.3.0", "0.2.0", blocked).unwrap().is_some());
    }

    fn with_assets(tag: &str, files: Files) -> Files {
        let name = crate::assets::BUNDLE_NAME;
        let files = with_file(
            files,
            release_file_url(tag, &signature_name(name)),
            "untrusted comment: tar signature",
        );
        with_file(
            files,
            release_file_url(tag, &checksum_name(name)),
            &format!("{}  {name}", "B".repeat(64)),
        )
    }

    #[test]
    fn the_assets_tar_is_read_when_present() {
        let files = with_assets("v0.7.0", published("v0.7.0"));
        let found = offered("v0.7.0", "0.6.0", files.clone()).unwrap().unwrap();
        let bundle = AssetBundle {
            download: release_file_url("v0.7.0", crate::assets::BUNDLE_NAME),
            sha256: "b".repeat(64),
            signature: "untrusted comment: tar signature".into(),
        };
        assert_eq!(found.assets, Some(bundle.clone()));
        // The running version takes the pictures of its own release.
        assert_eq!(bundle_for("v0.7.0", github(files)), Ok(Some(bundle)));
        assert_eq!(bundle_for("v0.7.0", github(published("v0.7.0"))), Ok(None));
    }

    #[test]
    fn a_release_without_assets_still_updates() {
        // An unsigned tar, a missing or bad hash or a blocked request only
        // drops the pictures, never the EXE update.
        let name = crate::assets::BUNDLE_NAME;
        let signature = release_file_url("v0.7.0", &signature_name(name));
        let checksum = release_file_url("v0.7.0", &checksum_name(name));
        let complete = with_assets("v0.7.0", published("v0.7.0"));
        for (broken, files) in [
            ("unsigned", without(complete.clone(), &signature)),
            ("no hash", without(complete.clone(), &checksum)),
            ("bad hash", with_file(complete.clone(), checksum, "xyz")),
            ("blocked", with_file(complete, signature, "403")),
        ] {
            let found = offered("v0.7.0", "0.6.0", files).unwrap();
            assert_eq!(found.unwrap().assets, None, "{broken}");
        }
    }

    fn installer_files(tag: &str) -> Files {
        vec![
            (
                release_file_url(tag, &signature_name(SETUP_NAME)),
                "untrusted comment: setup signature".into(),
            ),
            (
                release_file_url(tag, &checksum_name(SETUP_NAME)),
                format!("{}  {SETUP_NAME}", "B".repeat(64)),
            ),
        ]
    }

    #[test]
    fn the_installer_needs_its_own_signature_and_checksum() {
        let installer =
            installer_for(&version("0.4.11"), github(installer_files("v0.4.11"))).unwrap();
        assert_eq!(installer.version, "0.4.11");
        assert_eq!(installer.download, release_file_url("v0.4.11", SETUP_NAME));
        assert_eq!(installer.sha256, "b".repeat(64));
        assert_eq!(installer.signature, "untrusted comment: setup signature");
        // Older releases without an installer, or without its signature, are refused.
        assert!(installer_for(&version("0.4.10"), github(published("v0.4.10"))).is_err());
        for (name, _) in installer_files("v0.4.11") {
            let incomplete = without(installer_files("v0.4.11"), &name);
            assert!(installer_for(&version("0.4.11"), github(incomplete)).is_err());
        }
        assert!(installer_for(
            &version("0.4.11-rc.1"),
            github(installer_files("v0.4.11-rc.1"))
        )
        .is_err());
    }

    #[test]
    fn rate_limits_get_a_clear_message() {
        let limited = tr!("updater-github-rate-limited");
        for status in [403, 429] {
            assert_eq!(check_failed(ureq::Error::StatusCode(status)), limited);
            assert_eq!(download_failed(ureq::Error::StatusCode(status)), limited);
        }
        let other = check_failed(ureq::Error::StatusCode(500));
        assert_ne!(other, limited);
        assert!(other.contains("500"), "{other}");
        assert!(download_failed(ureq::Error::StatusCode(502)).contains("502"));
    }

    #[test]
    fn patch_notes_show_the_release_png_without_requiring_one_for_updates() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 1, image::Rgba([12, 34, 56, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let tag = "v0.4.6";
        let name = "ADBHelper-v0.4.6.png";
        let source =
            format!("https://raw.githubusercontent.com/{REPOSITORY}/{tag}/releases/media/{name}");
        let download = release_file_url(tag, name);
        for url in [&source, &download] {
            let notes = format!("# ADBHelper\n\n![Highlights]({url})\n\nPatch notes");
            let files = with_file(published(tag), patch_notes_url(tag), &notes);
            let artwork = offered(tag, "0.4.5", files)
                .unwrap()
                .unwrap()
                .artwork
                .unwrap();
            assert_eq!(&artwork.markdown_url, url);
            assert_eq!(&artwork.download, url);
            assert_eq!(artwork.decode(&png).unwrap().dimensions(), (2, 1));
            let mut corrupt = png.clone();
            corrupt[0] ^= 1;
            assert!(artwork.decode(&corrupt).is_err());
        }
        let unrelated = "![Tracking pixel](https://example.com/image.png)";
        let files = with_file(published(tag), patch_notes_url(tag), unrelated);
        assert!(offered(tag, "0.4.5", files)
            .unwrap()
            .unwrap()
            .artwork
            .is_none());
    }

    fn signed(bytes: &[u8], comment: &str) -> (String, String) {
        let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let signature = minisign::sign(
            Some(&pair.pk),
            &pair.sk,
            std::io::Cursor::new(bytes),
            Some(comment),
            None,
        )
        .unwrap();
        (pair.pk.to_box().unwrap().to_string(), signature.to_string())
    }

    #[test]
    fn signatures_must_match_the_file_the_version_and_the_key() {
        let dir = TestDir::new();
        let file = dir.file("ADBHelper-Windows-x64.exe");
        fs::write(&file, b"genuine release bytes").unwrap();
        let comment = crate::release_signature::trusted_comment(ASSET_NAME, "0.5.0");
        let (key, signature) = signed(b"genuine release bytes", &comment);
        assert_eq!(verify_signature(&file, &signature, "0.5.0", &key), Ok(()));
        assert_eq!(verify_signature(&file, &signature, "v0.5.0", &key), Ok(()));
        // Replayed older signature, tampered file, foreign key, broken text.
        assert!(verify_signature(&file, &signature, "0.6.0", &key).is_err());
        fs::write(&file, b"tampered release bytes").unwrap();
        assert!(verify_signature(&file, &signature, "0.5.0", &key).is_err());
        fs::write(&file, b"genuine release bytes").unwrap();
        let (other_key, _) = signed(b"x", &comment);
        assert!(verify_signature(&file, &signature, "0.5.0", &other_key).is_err());
        assert!(verify_signature(&file, "not a signature", "0.5.0", &key).is_err());
        let (_, other_file) = signed(b"other", &comment);
        assert!(verify_signature(&file, &other_file, "0.5.0", &key).is_err());
    }

    #[test]
    fn an_exe_signature_does_not_cover_the_installer() {
        let dir = TestDir::new();
        let file = dir.file("ADBHelper-Setup-x64.exe");
        fs::write(&file, b"installer bytes").unwrap();
        let comment = crate::release_signature::trusted_comment(ASSET_NAME, "0.5.0");
        let (key, signature) = signed(b"installer bytes", &comment);
        assert!(verify_signature_of(&file, SETUP_NAME, &signature, "0.5.0", &key).is_err());
        let comment = crate::release_signature::trusted_comment(SETUP_NAME, "0.5.0");
        let (key, signature) = signed(b"installer bytes", &comment);
        assert_eq!(
            verify_signature_of(&file, SETUP_NAME, &signature, "0.5.0", &key),
            Ok(())
        );
    }

    #[test]
    fn the_embedded_public_key_is_valid() {
        assert!(minisign_verify::PublicKey::decode(PUBLIC_KEY).is_ok());
    }

    #[test]
    #[ignore = "downloads and verifies the published patch notes graphic from GitHub"]
    fn published_patch_notes_graphic_loads() {
        let current = std::env::var("ADBHELPER_TEST_CURRENT_VERSION").expect("installed version");
        let release = check(&current).unwrap().expect("newer published release");
        let artwork = release.artwork.expect("published patch notes graphic");
        let image = artwork.load().unwrap();
        assert!(image.width() > 0 && image.height() > 0);
        println!(
            "Loaded v{} graphic at {} × {}",
            release.version,
            image.width(),
            image.height()
        );
    }

    #[test]
    fn verifies_download_integrity_and_windows_architecture_before_install() {
        let dir = TestDir::new();
        let mut bytes = vec![0_u8; 4096];
        bytes[..2].copy_from_slice(b"MZ");
        bytes[60..64].copy_from_slice(&128_u32.to_le_bytes());
        bytes[128..132].copy_from_slice(b"PE\0\0");
        bytes[132..134].copy_from_slice(&0x8664_u16.to_le_bytes());
        bytes[152..154].copy_from_slice(&0x20b_u16.to_le_bytes());
        bytes[220..222].copy_from_slice(&2_u16.to_le_bytes());
        let path = dir.file("new.exe");
        fs::write(&path, &bytes).unwrap();
        let hash = sha256_file(&path).unwrap();
        verify_executable(&path, 4096, &hash).unwrap();
        assert!(verify_executable(&path, 4095, &hash).is_err());
        assert!(verify_executable(&path, 4096, &"0".repeat(64)).is_err());
        bytes[132..134].copy_from_slice(&0x14c_u16.to_le_bytes());
        fs::write(&path, &bytes).unwrap();
        assert!(verify_executable(&path, 4096, &sha256_file(&path).unwrap()).is_err());
    }
    #[test]
    fn successful_install_replaces_the_original_path_and_retains_backup_until_gui_start() {
        let dir = TestDir::new();
        let target = dir.file("target.exe");
        let source = dir.file("new.exe");
        let backup = dir.file("previous.exe");
        fs::write(&target, b"old").unwrap();
        fs::write(&source, b"new").unwrap();
        replace_and_launch(&target, &source, &backup, |path| {
            assert_eq!(fs::read(path).unwrap(), b"new");
            Ok(())
        })
        .unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert_eq!(fs::read(&backup).unwrap(), b"old");
    }
    #[test]
    fn failed_start_restores_old_executable_and_keeps_download() {
        let dir = TestDir::new();
        let target = dir.file("target.exe");
        let source = dir.file("new.exe");
        let backup = dir.file("previous.exe");
        fs::write(&target, b"old").unwrap();
        fs::write(&source, b"new").unwrap();
        let error = replace_and_launch(&target, &source, &backup, |_| {
            Err(std::io::Error::other("cannot launch"))
        })
        .unwrap_err();
        assert!(error.contains("Launch failed"), "{error}");
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&source).unwrap(), b"new");
        assert!(!backup.exists());
    }
    #[test]
    fn failed_move_restores_original_without_launching() {
        let dir = TestDir::new();
        let target = dir.file("target.exe");
        let source = dir.file("new.exe");
        let backup = dir.file("previous.exe");
        fs::write(&target, b"old").unwrap();
        let error = replace_and_launch(&target, &source, &backup, |_| panic!("must not launch"))
            .unwrap_err();
        assert!(error.contains("Installation failed"), "{error}");
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert!(!backup.exists());
    }
}
