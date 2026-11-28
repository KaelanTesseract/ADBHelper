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

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    pub notes: String,
    pub url: String,
    pub artwork: Option<ReleaseArtwork>,
    /// The signed pictures of the release (`ADBHelper-Assets.tar`), if any.
    pub assets: Option<AssetBundle>,
    download: String,
    size: u64,
    sha256: String,
    signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetBundle {
    download: String,
    size: u64,
    sha256: String,
    signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseArtwork {
    pub markdown_url: String,
    download: String,
    size: u64,
    sha256: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<GithubAsset>,
}

#[derive(Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

fn parse_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let release: GithubRelease =
        serde_json::from_str(json).map_err(|e| tr!("updater-invalid-release-response-e", e = e))?;
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .map_err(|e| e.to_string())?;
    if release.draft
        || release.prerelease
        || !version.pre.is_empty()
        || !version
            .cmp_precedence(&Version::parse(current).map_err(|e| e.to_string())?)
            .is_gt()
    {
        return Ok(None);
    }
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == ASSET_NAME)
        .ok_or(tr!("updater-the-release-has-no-windows-x64"))?;
    let prefix = format!("{REPOSITORY_URL}/releases/download/");
    if !asset.browser_download_url.starts_with(&prefix) || !(4096..=MAX_SIZE).contains(&asset.size)
    {
        return Err(tr!("updater-invalid-release-file").into());
    }
    let sha256 = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .ok_or(tr!("updater-the-release-has-no-sha-256"))?;
    if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(tr!("updater-invalid-release-checksum").into());
    }
    let notes = release
        .body
        .filter(|s| !s.trim().is_empty())
        .ok_or(tr!("updater-the-release-has-no-patch-notes"))?;
    // The maintainer signs a release on their own PC after GitHub publishes it.
    // Until the signature is uploaded, the release is not offered.
    let signature_name = format!("{ASSET_NAME}{}", crate::release_signature::SUFFIX);
    let Some(signature) = release.assets.iter().find(|a| a.name == signature_name) else {
        return Ok(None);
    };
    if !signature.browser_download_url.starts_with(&prefix)
        || !(1..=MAX_SIGNATURE_SIZE).contains(&signature.size)
    {
        return Err(tr!("updater-invalid-release-file").into());
    }
    let artwork = release_artwork(&release.tag_name, &notes, &release.assets);
    Ok(Some(Release {
        version: version.to_string(),
        notes,
        url: format!("{REPOSITORY_URL}/releases/tag/{}", release.tag_name),
        artwork,
        assets: asset_bundle(&release.assets),
        download: asset.browser_download_url.clone(),
        size: asset.size,
        sha256: sha256.to_owned(),
        signature: signature.browser_download_url.clone(),
    }))
}

/// The picture package of a release with its signature. Without a valid
/// package and signature the release simply brings no pictures.
fn asset_bundle(assets: &[GithubAsset]) -> Option<AssetBundle> {
    let prefix = format!("{REPOSITORY_URL}/releases/download/");
    let name = crate::assets::BUNDLE_NAME;
    let signature_name = format!("{name}{}", crate::release_signature::SUFFIX);
    let bundle = assets.iter().find(|a| a.name == name)?;
    let signature = assets.iter().find(|a| a.name == signature_name)?;
    let sha256 = bundle
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
    (bundle.browser_download_url.starts_with(&prefix)
        && signature.browser_download_url.starts_with(&prefix)
        && (1..=MAX_SIZE).contains(&bundle.size)
        && (1..=MAX_SIGNATURE_SIZE).contains(&signature.size))
    .then(|| AssetBundle {
        download: bundle.browser_download_url.clone(),
        size: bundle.size,
        sha256: sha256.to_ascii_lowercase(),
        signature: signature.browser_download_url.clone(),
    })
}

/// Version and picture package of the release of the running version.
fn parse_own_release(json: &str, current: &str) -> Result<(String, AssetBundle), String> {
    let release: GithubRelease =
        serde_json::from_str(json).map_err(|e| tr!("updater-invalid-release-response-e", e = e))?;
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .map_err(|e| e.to_string())?;
    if version != Version::parse(current).map_err(|e| e.to_string())? {
        return Err(tr!("updater-invalid-release-file").into());
    }
    let bundle =
        asset_bundle(&release.assets).ok_or(tr!("updater-the-release-has-no-signed-pictures"))?;
    Ok((version.to_string(), bundle))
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
    let json = release_json(&format!("tags/v{VERSION}"))?
        .ok_or_else(|| tr!("updater-no-release-for-version", version = VERSION))?;
    let (version, bundle) = parse_own_release(&json, VERSION)?;
    fetch_bundle(&bundle, &version, progress)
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
    let result = download_to(&bundle.download, bundle.size, &path, &mut progress).and_then(|()| {
        if fs::metadata(&path).map_err(|e| e.to_string())?.len() != bundle.size {
            return Err(tr!("updater-the-download-is-incomplete").into());
        }
        let signature = fetch_signature(&bundle.signature)?;
        crate::assets::unpack_verified(&path, &bundle.sha256, &signature, version)
    });
    let _ = fs::remove_dir_all(&folder);
    result
}

pub fn patch_note_image(line: &str) -> Option<(&str, &str)> {
    let (alt, url) = line.trim().strip_prefix("![")?.split_once("](")?;
    Some((alt, url.strip_suffix(')')?))
}

fn release_artwork(tag: &str, notes: &str, assets: &[GithubAsset]) -> Option<ReleaseArtwork> {
    let name = format!("ADBHelper-{tag}.png");
    let download = format!("{REPOSITORY_URL}/releases/download/{tag}/{name}");
    let source =
        format!("https://raw.githubusercontent.com/{REPOSITORY}/{tag}/releases/media/{name}");
    let (_, markdown_url) = notes
        .lines()
        .filter_map(patch_note_image)
        .find(|(_, url)| *url == source || *url == download)?;
    let asset = assets.iter().find(|asset| {
        asset.name == name
            && asset.browser_download_url == download
            && (1..=MAX_ARTWORK_SIZE).contains(&asset.size)
    })?;
    let sha256 = asset.digest.as_deref()?.strip_prefix("sha256:")?;
    (sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit())).then(|| ReleaseArtwork {
        markdown_url: markdown_url.to_owned(),
        download,
        size: asset.size,
        sha256: sha256.to_ascii_lowercase(),
    })
}

impl ReleaseArtwork {
    pub fn load(&self) -> Result<image::RgbaImage, String> {
        let mut response = agent(Duration::from_secs(15))
            .get(&self.download)
            .header("User-Agent", &format!("ADBHelper/{VERSION}"))
            .call()
            .map_err(|e| e.to_string())?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(self.size + 1)
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        self.decode(&bytes)
    }

    fn decode(&self, bytes: &[u8]) -> Result<image::RgbaImage, String> {
        if bytes.len() as u64 != self.size || format!("{:x}", Sha256::digest(bytes)) != self.sha256
        {
            return Err("Release artwork does not match the published file.".into());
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

fn fetch_signature(url: &str) -> Result<String, String> {
    let mut response = agent(Duration::from_secs(20))
        .get(url)
        .header("User-Agent", &format!("ADBHelper/{VERSION}"))
        .call()
        .map_err(|e| tr!("updater-download-failed-e", e = e))?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_SIGNATURE_SIZE)
        .read_to_string()
        .map_err(|e| tr!("updater-download-failed-e", e = e))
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
    match release_json("latest")? {
        Some(json) => parse_release(&json, current),
        None => Ok(None),
    }
}

/// A public release from the GitHub API (`latest` or `tags/v1.2.3`), or
/// `None` when there is none.
fn release_json(which: &str) -> Result<Option<String>, String> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases/{which}");
    let mut response = match agent(Duration::from_secs(20))
        .get(&url)
        .header("User-Agent", &format!("ADBHelper/{VERSION}"))
        .header("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(404)) => return Ok(None),
        Err(e) => return Err(tr!("updater-update-check-failed-e", e = e)),
    };
    let json = response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|e| e.to_string())?;
    Ok(Some(json))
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

/// Streams a release file to `path`, reporting whole percentages.
fn download_to(
    url: &str,
    size: u64,
    path: &Path,
    progress: &mut impl FnMut(u8),
) -> Result<(), String> {
    let mut output = fs::File::create(path).map_err(|e| e.to_string())?;
    let mut response = agent(Duration::from_secs(600))
        .get(url)
        .header("User-Agent", &format!("ADBHelper/{VERSION}"))
        .call()
        .map_err(|e| tr!("updater-download-failed-e", e = e))?;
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
        if total > size || total > MAX_SIZE {
            return Err(tr!("updater-the-download-is-larger-than-the").into());
        }
        output
            .write_all(&buffer[..count])
            .map_err(|e| e.to_string())?;
        let percent = (total * 100 / size) as u8;
        if percent != last {
            progress(percent);
            last = percent;
        }
    }
    output.sync_all().map_err(|e| e.to_string())
}

/// The signed installer of the latest release.
#[derive(Clone, Debug, PartialEq, Eq)]
struct InstallerAsset {
    version: String,
    download: String,
    size: u64,
    sha256: String,
    signature: String,
}

fn parse_installer(json: &str) -> Result<InstallerAsset, String> {
    let release: GithubRelease =
        serde_json::from_str(json).map_err(|e| tr!("updater-invalid-release-response-e", e = e))?;
    let version = Version::parse(
        release
            .tag_name
            .strip_prefix('v')
            .unwrap_or(&release.tag_name),
    )
    .map_err(|e| e.to_string())?;
    let prefix = format!("{REPOSITORY_URL}/releases/download/");
    let signature_name = format!("{SETUP_NAME}{}", crate::release_signature::SUFFIX);
    let setup = release.assets.iter().find(|a| a.name == SETUP_NAME);
    let signature = release.assets.iter().find(|a| a.name == signature_name);
    let (Some(setup), Some(signature)) = (setup, signature) else {
        return Err(tr!("updater-the-latest-release-has-no-signed-installer").into());
    };
    let sha256 = setup
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or(tr!("updater-invalid-release-checksum"))?;
    if release.draft
        || release.prerelease
        || !version.pre.is_empty()
        || !setup.browser_download_url.starts_with(&prefix)
        || !signature.browser_download_url.starts_with(&prefix)
        || !(4096..=MAX_SIZE).contains(&setup.size)
        || !(1..=MAX_SIGNATURE_SIZE).contains(&signature.size)
    {
        return Err(tr!("updater-invalid-release-file").into());
    }
    Ok(InstallerAsset {
        version: version.to_string(),
        download: setup.browser_download_url.clone(),
        size: setup.size,
        sha256: sha256.to_ascii_lowercase(),
        signature: signature.browser_download_url.clone(),
    })
}

/// Downloads the latest installer to a new temporary folder and checks its
/// SHA-256 and signature like an update. Runs off the UI thread.
pub fn download_installer(mut progress: impl FnMut(u8)) -> Result<PathBuf, String> {
    let json =
        release_json("latest")?.ok_or(tr!("updater-the-latest-release-has-no-signed-installer"))?;
    let installer = parse_installer(&json)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let folder =
        std::env::temp_dir().join(format!("adbhelper-setup-{}-{nonce}", std::process::id()));
    fs::create_dir(&folder).map_err(|e| e.to_string())?;
    let path = folder.join(SETUP_NAME);
    let checked =
        download_to(&installer.download, installer.size, &path, &mut progress).and_then(|()| {
            let size = fs::metadata(&path).map_err(|e| e.to_string())?.len();
            if size != installer.size || sha256_file(&path)? != installer.sha256 {
                return Err(tr!("updater-the-download-does-not-match").into());
            }
            let signature = fetch_signature(&installer.signature)?;
            verify_signature_of(
                &path,
                SETUP_NAME,
                &signature,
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
    download_to(&release.download, release.size, &download, &mut progress)?;
    verify_executable(&download, release.size, &release.sha256)?;
    let signature = fetch_signature(&release.signature)?;
    verify_signature(&download, &signature, &release.version, PUBLIC_KEY)?;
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
        size: release.size,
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
    fn release(version: &str) -> serde_json::Value {
        serde_json::json!({"tag_name":version,"body":"## Änderungen\n- Update-Funktion verbessert.","assets":[{"name":ASSET_NAME,"browser_download_url":format!("{REPOSITORY_URL}/releases/download/{version}/{ASSET_NAME}"),"size":8192,"digest":format!("sha256:{}", "a".repeat(64))},{"name":format!("{ASSET_NAME}.minisig"),"browser_download_url":format!("{REPOSITORY_URL}/releases/download/{version}/{ASSET_NAME}.minisig"),"size":320}]})
    }
    #[test]
    fn version_order_uses_semver_not_text_or_build_metadata() {
        assert!(parse_release(&release("v0.10.0").to_string(), "0.9.0")
            .unwrap()
            .is_some());
        assert!(parse_release(&release("v0.2.0").to_string(), "0.2.0")
            .unwrap()
            .is_none());
        assert!(
            parse_release(&release("v0.2.0+build2").to_string(), "0.2.0+build1")
                .unwrap()
                .is_none()
        );
        assert!(parse_release(&release("v0.2.0-rc.1").to_string(), "0.1.0")
            .unwrap()
            .is_none());
    }
    #[test]
    fn unsigned_releases_are_not_offered_and_foreign_signature_urls_fail() {
        let mut unsigned = release("v0.5.0");
        unsigned["assets"].as_array_mut().unwrap().pop();
        assert!(parse_release(&unsigned.to_string(), "0.4.0")
            .unwrap()
            .is_none());
        let mut foreign = release("v0.5.0");
        foreign["assets"][1]["browser_download_url"] =
            serde_json::json!("https://example.com/ADBHelper-Windows-x64.exe.minisig");
        assert!(parse_release(&foreign.to_string(), "0.4.0").is_err());
        let mut huge = release("v0.5.0");
        huge["assets"][1]["size"] = serde_json::json!(MAX_SIGNATURE_SIZE + 1);
        assert!(parse_release(&huge.to_string(), "0.4.0").is_err());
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

    fn installer_release(version: &str) -> serde_json::Value {
        let mut json = release(version);
        let assets = json["assets"].as_array_mut().unwrap();
        assets.push(serde_json::json!({"name":SETUP_NAME,"browser_download_url":format!("{REPOSITORY_URL}/releases/download/{version}/{SETUP_NAME}"),"size":9000,"digest":format!("sha256:{}", "B".repeat(64))}));
        assets.push(serde_json::json!({"name":format!("{SETUP_NAME}.minisig"),"browser_download_url":format!("{REPOSITORY_URL}/releases/download/{version}/{SETUP_NAME}.minisig"),"size":320}));
        json
    }

    #[test]
    fn the_installer_needs_its_own_signature_from_the_repository() {
        let installer = parse_installer(&installer_release("v0.4.11").to_string()).unwrap();
        assert_eq!(installer.version, "0.4.11");
        assert_eq!(installer.size, 9000);
        assert_eq!(installer.sha256, "b".repeat(64));
        // Older releases without an installer, or without its signature, are refused.
        assert!(parse_installer(&release("v0.4.10").to_string()).is_err());
        let mut unsigned = installer_release("v0.4.11");
        unsigned["assets"].as_array_mut().unwrap().pop();
        assert!(parse_installer(&unsigned.to_string()).is_err());
        let mut foreign = installer_release("v0.4.11");
        foreign["assets"][2]["browser_download_url"] =
            serde_json::json!("https://example.com/setup.exe");
        assert!(parse_installer(&foreign.to_string()).is_err());
        let mut prerelease = installer_release("v0.4.11");
        prerelease["prerelease"] = true.into();
        assert!(parse_installer(&prerelease.to_string()).is_err());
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
    fn release_requires_notes_hash_and_the_expected_repository_asset() {
        for changed in ["notes", "digest", "url", "name", "size"] {
            let mut json = release("v0.3.0");
            match changed {
                "notes" => json["body"] = serde_json::json!("  "),
                "digest" => json["assets"][0]["digest"] = serde_json::Value::Null,
                "url" => {
                    json["assets"][0]["browser_download_url"] =
                        serde_json::json!("https://example.com/evil.exe")
                }
                "name" => json["assets"][0]["name"] = serde_json::json!("other.exe"),
                _ => json["assets"][0]["size"] = serde_json::json!(MAX_SIZE + 1),
            }
            assert!(
                parse_release(&json.to_string(), "0.2.0").is_err(),
                "{changed}"
            );
        }
        let mut draft = release("v0.3.0");
        draft["draft"] = true.into();
        assert!(parse_release(&draft.to_string(), "0.2.0")
            .unwrap()
            .is_none());
    }

    fn with_assets(mut json: serde_json::Value) -> serde_json::Value {
        let tag = json["tag_name"].as_str().unwrap().to_owned();
        let name = crate::assets::BUNDLE_NAME;
        let base = format!("{REPOSITORY_URL}/releases/download/{tag}");
        let assets = json["assets"].as_array_mut().unwrap();
        assets.push(serde_json::json!({"name":name,"browser_download_url":format!("{base}/{name}"),"size":5_000_000,"digest":format!("sha256:{}", "B".repeat(64))}));
        assets.push(serde_json::json!({"name":format!("{name}.minisig"),"browser_download_url":format!("{base}/{name}.minisig"),"size":330}));
        json
    }

    #[test]
    fn the_assets_tar_is_read_when_present() {
        let json = with_assets(release("v0.7.0"));
        let found = parse_release(&json.to_string(), "0.6.0").unwrap().unwrap();
        let base = format!("{REPOSITORY_URL}/releases/download/v0.7.0");
        assert_eq!(
            found.assets,
            Some(AssetBundle {
                download: format!("{base}/ADBHelper-Assets.tar"),
                size: 5_000_000,
                sha256: "b".repeat(64),
                signature: format!("{base}/ADBHelper-Assets.tar.minisig"),
            })
        );
        // The running version takes the pictures of its own release.
        let (version, bundle) = parse_own_release(&json.to_string(), "0.7.0").unwrap();
        assert_eq!((version.as_str(), Some(bundle)), ("0.7.0", found.assets));
        assert!(parse_own_release(&json.to_string(), "0.6.0").is_err());
        assert!(parse_own_release(&release("v0.7.0").to_string(), "0.7.0").is_err());
    }

    #[test]
    fn a_release_without_assets_still_updates() {
        let plain = parse_release(&release("v0.7.0").to_string(), "0.6.0").unwrap();
        assert_eq!(plain.unwrap().assets, None);
        // An unsigned tar, a foreign address or a bad hash only drops the
        // pictures, never the EXE update.
        for broken in ["unsigned", "url", "digest", "size"] {
            let mut json = with_assets(release("v0.7.0"));
            match broken {
                "unsigned" => {
                    json["assets"].as_array_mut().unwrap().pop();
                }
                "url" => {
                    json["assets"][2]["browser_download_url"] =
                        serde_json::json!("https://example.com/ADBHelper-Assets.tar")
                }
                "digest" => json["assets"][2]["digest"] = serde_json::json!("sha256:xyz"),
                _ => json["assets"][2]["size"] = serde_json::json!(0),
            }
            let found = parse_release(&json.to_string(), "0.6.0").unwrap();
            assert_eq!(found.unwrap().assets, None, "{broken}");
        }
    }

    #[test]
    fn patch_notes_use_the_verified_release_png_without_requiring_one_for_updates() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 1, image::Rgba([12, 34, 56, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let png = png.into_inner();
        let tag = "v0.4.6";
        let name = "ADBHelper-v0.4.6.png";
        let source =
            format!("https://raw.githubusercontent.com/{REPOSITORY}/{tag}/releases/media/{name}");
        let download = format!("{REPOSITORY_URL}/releases/download/{tag}/{name}");
        let mut json = release(tag);
        json["body"] = format!("# ADBHelper\n\n![Highlights]({source})\n\nPatch notes").into();
        json["assets"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({
                "name": name, "browser_download_url": download, "size": png.len(),
                "digest": format!("sha256:{:x}", Sha256::digest(&png))
            }));
        let parse =
            |json: &serde_json::Value| parse_release(&json.to_string(), "0.4.5").unwrap().unwrap();
        let artwork = parse(&json).artwork.unwrap();
        assert_eq!(artwork.markdown_url, source);
        assert_eq!(artwork.decode(&png).unwrap().dimensions(), (2, 1));
        let mut corrupt = png;
        corrupt[0] ^= 1;
        assert!(artwork.decode(&corrupt).is_err());

        let mut unrelated = json.clone();
        unrelated["body"] = "![Tracking pixel](https://example.com/image.png)".into();
        assert!(parse(&unrelated).artwork.is_none());
        json["assets"][2]["digest"] = serde_json::Value::Null;
        assert!(parse(&json).artwork.is_none());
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
