//! Pictures that come with each ADBHelper release: hero portraits, faction
//! and class symbols, Comp Builder pictures. The installer puts them next to
//! the EXE (`assets`); the updater unpacks the signed `ADBHelper-Assets.tar`
//! of a release into `%APPDATA%\ADBHelper\assets`. Nothing is loaded from the
//! picture sources while the app runs.
//!
//! Paths are relative and `/`-separated, as in `assets.json`
//! (`portraits/aliceth.png`, `factions/wilder.png`, `classes/mage.png`).

use crate::localization::tr;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Release file with all pictures.
pub const BUNDLE_NAME: &str = "ADBHelper-Assets.tar";
/// Version and SHA-256 of every picture, inside the package.
const MANIFEST: &str = "assets.json";
const FOLDER: &str = "assets";

/// Held for a whole verified unpack: the start-up download and the Hero Box
/// button must not stage and swap the picture folder at the same time.
static UNPACK: Mutex<()> = Mutex::new(());

/// The picture folders (`exe`, `data`) in lookup order, read once from their
/// `assets.json`; cleared after a successful unpack.
static FOLDER_ORDER: Mutex<Option<Vec<PathBuf>>> = Mutex::new(None);

/// Counts the verified unpacks of this run. Pages and caches that read from the
/// picture package remember the number they read at and read again when it
/// changed, so an unpack right after the start is not missed.
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The number of picture packages unpacked so far in this run.
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Acquire)
}

fn bump_generation() {
    GENERATION.fetch_add(1, Ordering::AcqRel);
}

/// Whether pictures were unpacked since `seen`, the number a page read at.
pub fn changed_since(seen: u64) -> bool {
    generation() != seen
}

#[derive(Deserialize)]
struct Manifest {
    version: String,
    files: BTreeMap<String, String>,
}

/// The stored picture for `relative`, searched in this order: of `assets`
/// next to the EXE and `%APPDATA%\ADBHelper\assets` first the one whose
/// `assets.json` is newer (a folder without one counts as oldest; the EXE
/// folder on a tie), then the other, then the `portraits` folder of older
/// installers, then the old download folder `heroes\portraits\web`.
pub fn find(relative: &str) -> Option<PathBuf> {
    let (exe, data) = (exe_dir(), data_dir());
    candidates_with(relative, &cached_order(), exe.as_deref(), data.as_deref())
        .into_iter()
        .find(|path| path.is_file())
}

/// Names of the files in the folder `relative` ("portraits") of every
/// picture folder, in lookup order, each name once.
pub fn list(relative: &str) -> Vec<String> {
    let (exe, data) = (exe_dir(), data_dir());
    names_in(candidates_with(
        relative,
        &cached_order(),
        exe.as_deref(),
        data.as_deref(),
    ))
}

/// The first stored copy of `relative` that opens as a picture, in lookup
/// order: a broken file falls through to the next folder.
pub fn open_found(relative: &str) -> Option<image::RgbaImage> {
    let (exe, data) = (exe_dir(), data_dir());
    candidates_with(relative, &cached_order(), exe.as_deref(), data.as_deref())
        .into_iter()
        .filter(|path| path.is_file())
        .find_map(|path| open_image(&path).ok())
        .map(|image| image.to_rgba8())
}

/// Opens a picture file by its content, not its extension: the release
/// portraits are WebP even where they are named `.png`.
pub fn open_image(path: &Path) -> Result<image::DynamicImage, String> {
    image::ImageReader::open(path)
        .map_err(|e| e.to_string())?
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .decode()
        .map_err(|e| e.to_string())
}

/// The picture folders in lookup order, computed once per unpack.
fn cached_order() -> Vec<PathBuf> {
    let mut order = FOLDER_ORDER.lock().unwrap_or_else(|e| e.into_inner());
    order
        .get_or_insert_with(|| folder_order(exe_dir().as_deref(), data_dir().as_deref()))
        .clone()
}

/// The newest picture version installed (from `assets.json`).
pub fn installed_version() -> Option<String> {
    installed_version_in(exe_dir().as_deref(), data_dir().as_deref())
}

/// Checks SHA-256 and signature of a downloaded picture package, unpacks it
/// and replaces `%APPDATA%\ADBHelper\assets` with it. On any error the old
/// pictures stay. Returns how many pictures the package has.
pub fn unpack_verified(
    tar: &Path,
    sha256: &str,
    signature: &str,
    version: &str,
) -> Result<usize, String> {
    let folder = crate::settings::file(FOLDER).map_err(|e| e.to_string())?;
    let count = unpack_verified_into(
        &folder,
        tar,
        sha256,
        signature,
        version,
        crate::updater::PUBLIC_KEY,
    )?;
    *FOLDER_ORDER.lock().unwrap_or_else(|e| e.into_inner()) = None;
    bump_generation();
    Ok(count)
}

fn exe_dir() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.to_path_buf())
}

/// `%APPDATA%\ADBHelper`.
fn data_dir() -> Option<PathBuf> {
    Some(crate::settings::file(FOLDER).ok()?.parent()?.to_path_buf())
}

/// The parts of a relative `/` path, after a leading `./`; `None` when a part
/// is empty, `.` or `..`, or could name a drive, a root or another folder.
fn safe_parts(relative: &str) -> Option<Vec<&str>> {
    let relative = relative.strip_prefix("./").unwrap_or(relative);
    let relative = relative.strip_suffix('/').unwrap_or(relative);
    let parts: Vec<&str> = relative.split('/').collect();
    parts
        .iter()
        .all(|part| {
            !part.is_empty() && *part != "." && *part != ".." && !part.contains(['\\', ':', '\0'])
        })
        .then_some(parts)
}

fn joined(base: PathBuf, parts: &[&str]) -> PathBuf {
    parts.iter().fold(base, |path, part| path.join(part))
}

/// The picture folders next to the EXE and in APPDATA, the newer first: an
/// in-app update refreshes only APPDATA, a new installer only the EXE folder.
fn folder_order(exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = [exe_dir, data_dir]
        .into_iter()
        .flatten()
        .map(Path::to_path_buf)
        .collect();
    if let [exe, data] = folders.as_slice() {
        if folder_version(data) > folder_version(exe) {
            folders.reverse();
        }
    }
    folders
}

/// Every place `relative` can be, in lookup order.
#[cfg(test)]
fn candidates(relative: &str, exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Vec<PathBuf> {
    candidates_with(
        relative,
        &folder_order(exe_dir, data_dir),
        exe_dir,
        data_dir,
    )
}

/// Every place `relative` can be, with the picture `folders` already ordered.
fn candidates_with(
    relative: &str,
    folders: &[PathBuf],
    exe_dir: Option<&Path>,
    data_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let Some(parts) = safe_parts(relative) else {
        return Vec::new();
    };
    // Older installers and downloads kept portraits flat and the faction
    // symbols below them.
    let legacy: Option<Vec<&str>> = match parts.as_slice() {
        ["portraits"] => Some(Vec::new()),
        ["portraits", file] => Some(vec![*file]),
        ["factions"] => Some(vec!["factions"]),
        ["factions", file] => Some(vec!["factions", *file]),
        _ => None,
    };
    let mut paths: Vec<PathBuf> = folders
        .iter()
        .map(|dir| joined(dir.join(FOLDER), &parts))
        .collect();
    if let Some(legacy) = &legacy {
        if let Some(exe) = exe_dir {
            paths.push(joined(exe.join("portraits"), legacy));
        }
        if let Some(data) = data_dir {
            let web = data.join("heroes").join("portraits").join("web");
            paths.push(joined(web, legacy));
        }
    }
    paths
}

/// Version of the pictures in `<dir>/assets`; `None` (oldest) without a
/// readable `assets.json`.
fn folder_version(dir: &Path) -> Option<semver::Version> {
    let bytes = fs::read(dir.join(FOLDER).join(MANIFEST)).ok()?;
    let manifest: Manifest = serde_json::from_slice(&bytes).ok()?;
    semver::Version::parse(manifest.version.trim_start_matches('v')).ok()
}

#[cfg(test)]
fn find_in(relative: &str, exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Option<PathBuf> {
    candidates(relative, exe_dir, data_dir)
        .into_iter()
        .find(|path| path.is_file())
}

#[cfg(test)]
fn list_in(relative: &str, exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Vec<String> {
    names_in(candidates(relative, exe_dir, data_dir))
}

/// The file names in `folders`, in order, each name once.
fn names_in(folders: Vec<PathBuf>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    for folder in folders {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if !entry.file_type().is_ok_and(|kind| kind.is_file()) {
                continue;
            }
            if let Ok(name) = entry.file_name().into_string() {
                if seen.insert(name.clone()) {
                    names.push(name);
                }
            }
        }
    }
    names
}

fn installed_version_in(exe_dir: Option<&Path>, data_dir: Option<&Path>) -> Option<String> {
    [exe_dir, data_dir]
        .into_iter()
        .flatten()
        .filter_map(folder_version)
        .max()
        .map(|version| version.to_string())
}

fn unpack_verified_into(
    folder: &Path,
    tar: &Path,
    sha256: &str,
    signature: &str,
    version: &str,
    public_key: &str,
) -> Result<usize, String> {
    let _unpacking = UNPACK.lock().unwrap_or_else(|e| e.into_inner());
    if crate::updater::sha256_file(tar)? != sha256.to_ascii_lowercase() {
        return Err(tr!("assets-package-checksum").into());
    }
    crate::updater::verify_signature_of(tar, BUNDLE_NAME, signature, version, public_key)
        .map_err(|_| tr!("assets-package-signature").to_owned())?;
    let parent = folder
        .parent()
        .ok_or(tr!("assets-package-no-folder"))?
        .to_path_buf();
    let name = folder
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(tr!("assets-package-no-folder"))?;
    fs::create_dir_all(&parent).map_err(|e| e.to_string())?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    sweep_leftovers(&parent, name);
    let staging = parent.join(format!("{name}.new-{}-{nonce}", std::process::id()));
    fs::create_dir(&staging).map_err(|e| e.to_string())?;
    let result = unpack_checked(tar, &staging, version).and_then(|count| {
        let old = parent.join(format!("{name}.old-{}-{nonce}", std::process::id()));
        replace_folder(&staging, folder, &old).map(|()| count)
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

/// Removes the `<name>.new-*` and `<name>.old-*` folders an interrupted
/// unpack left in `parent`.
fn sweep_leftovers(parent: &Path, name: &str) {
    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    let (new, old) = (format!("{name}.new-"), format!("{name}.old-"));
    for entry in entries.flatten() {
        let Ok(file) = entry.file_name().into_string() else {
            continue;
        };
        if file.starts_with(&new) || file.starts_with(&old) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Puts `new` in place of `folder`; the old folder comes back if that fails.
fn replace_folder(new: &Path, folder: &Path, old: &Path) -> Result<(), String> {
    let had_old = folder.exists();
    if had_old {
        crate::updater::rename_with_retry(folder, old).map_err(|e| e.to_string())?;
    }
    if let Err(error) = crate::updater::rename_with_retry(new, folder) {
        if had_old {
            let _ = crate::updater::rename_with_retry(old, folder);
        }
        return Err(error.to_string());
    }
    if had_old {
        let _ = fs::remove_dir_all(old);
    }
    Ok(())
}

/// Unpacks the tar into the empty folder `destination` and checks every file
/// against `assets.json`. Only folders and regular files with safe relative
/// paths are accepted; anything else refuses the whole package.
fn unpack_checked(tar: &Path, destination: &Path, version: &str) -> Result<usize, String> {
    let invalid = |e: std::io::Error| tr!("assets-package-unreadable", error = e);
    let unsafe_entry = |entry: &str| tr!("assets-package-unsafe-entry", entry = entry);
    let mut archive = tar::Archive::new(fs::File::open(tar).map_err(|e| e.to_string())?);
    let mut hashes: BTreeMap<String, String> = BTreeMap::new();
    for entry in archive.entries().map_err(invalid)? {
        let mut entry = entry.map_err(invalid)?;
        let raw = String::from_utf8_lossy(&entry.path_bytes()).into_owned();
        let kind = entry.header().entry_type();
        let parts = safe_parts(&raw);
        if kind.is_dir() {
            if parts.is_some() || raw == "." || raw == "./" {
                continue;
            }
            return Err(unsafe_entry(&raw));
        }
        let (true, Some(parts)) = (kind.is_file(), parts) else {
            return Err(unsafe_entry(&raw));
        };
        let key = parts.join("/");
        if hashes.contains_key(&key) {
            return Err(unsafe_entry(&raw));
        }
        let path = joined(destination.to_path_buf(), &parts);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut output = fs::File::create_new(&path).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut buffer = [0_u8; 65536];
        loop {
            let count = entry.read(&mut buffer).map_err(invalid)?;
            if count == 0 {
                break;
            }
            hash.update(&buffer[..count]);
            output
                .write_all(&buffer[..count])
                .map_err(|e| e.to_string())?;
        }
        hashes.insert(key, format!("{:x}", hash.finalize()));
    }
    // The list does not name itself.
    if hashes.remove(MANIFEST).is_none() {
        return Err(tr!("assets-package-no-list").into());
    }
    let manifest: Manifest = fs::read(destination.join(MANIFEST))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or(tr!("assets-package-no-list"))?;
    if manifest.version.trim_start_matches('v') != version.trim_start_matches('v') {
        return Err(tr!("assets-package-no-list").into());
    }
    let mismatch = |file: &str| tr!("assets-package-file-mismatch", file = file);
    for (file, expected) in &manifest.files {
        if hashes.get(file) != Some(&expected.to_ascii_lowercase()) {
            return Err(mismatch(file));
        }
    }
    if let Some(extra) = hashes
        .keys()
        .find(|file| !manifest.files.contains_key(*file))
    {
        return Err(mismatch(extra));
    }
    Ok(manifest.files.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            // Tests run in parallel; the counter keeps their folders apart
            // where the clock alone could repeat.
            static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "adbhelper-assets-test-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
            path
        }
        /// Names in the folder that holds `assets`, to see leftovers.
        fn names(&self) -> BTreeSet<String> {
            fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect()
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn hex(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }

    fn manifest(version: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
        let files: BTreeMap<&str, String> = files
            .iter()
            .map(|(name, bytes)| (*name, hex(bytes)))
            .collect();
        serde_json::to_vec(&serde_json::json!({ "version": version, "files": files })).unwrap()
    }

    /// A tar like `tar -cf x -C folder .`; names are written as given, also
    /// unsafe ones the tar crate would refuse to write.
    fn tar_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        let mut root = tar::Header::new_ustar();
        root.as_old_mut().name[..2].copy_from_slice(b"./");
        root.set_entry_type(tar::EntryType::Directory);
        root.set_size(0);
        root.set_mode(0o755);
        root.set_cksum();
        builder.append(&root, std::io::empty()).unwrap();
        for (name, bytes) in entries {
            let mut header = tar::Header::new_ustar();
            header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
            header.set_entry_type(tar::EntryType::Regular);
            header.set_size(bytes.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            builder.append(&header, *bytes).unwrap();
        }
        builder.into_inner().unwrap()
    }

    /// Writes the tar and signs it like Sign-Release; returns path, SHA-256,
    /// signature and public key.
    fn signed_tar(dir: &TempDir, bytes: &[u8], version: &str) -> (PathBuf, String, String, String) {
        let path = dir.write("download/ADBHelper-Assets.tar", bytes);
        let pair = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let comment = crate::release_signature::trusted_comment(BUNDLE_NAME, version);
        let signature = minisign::sign(
            Some(&pair.pk),
            &pair.sk,
            std::io::Cursor::new(bytes),
            Some(&comment),
            None,
        )
        .unwrap();
        (
            path,
            hex(bytes),
            signature.to_string(),
            pair.pk.to_box().unwrap().to_string(),
        )
    }

    const ALICETH: &[u8] = b"\x89PNG aliceth";
    const WILDER: &[u8] = b"\x89PNG wilder";

    fn good_package() -> Vec<u8> {
        let list = manifest(
            "0.7.0",
            &[
                ("portraits/aliceth.png", ALICETH),
                ("factions/wilder.png", WILDER),
            ],
        );
        tar_bytes(&[
            ("./assets.json", &list),
            ("./portraits/aliceth.png", ALICETH),
            ("./factions/wilder.png", WILDER),
        ])
    }

    #[test]
    fn an_unpack_is_noticed_by_pages_that_read_earlier() {
        let seen = generation();
        assert!(!changed_since(seen) || generation() != seen);
        bump_generation();
        assert!(changed_since(seen));
        assert!(!changed_since(generation()));
    }

    #[test]
    fn a_new_unpack_removes_the_leftovers_of_an_interrupted_one() {
        let dir = TempDir::new();
        let folder = dir.0.join("assets");
        dir.write("assets.new-1-2/portraits/half.png", b"half");
        dir.write("assets.old-1-2/portraits/old.png", b"old");
        dir.write("assets.newer/keep.txt", b"keep");
        let (tar, sha, signature, key) = signed_tar(&dir, &good_package(), "0.7.0");
        assert_eq!(
            unpack_verified_into(&folder, &tar, &sha, &signature, "0.7.0", &key),
            Ok(2)
        );
        assert_eq!(
            dir.names(),
            ["assets", "assets.newer", "download"]
                .map(String::from)
                .into()
        );
    }

    #[test]
    fn a_webp_picture_named_png_opens() {
        let dir = TempDir::new();
        let mut bytes = Vec::new();
        image::DynamicImage::new_rgba8(3, 2)
            .write_to(
                &mut std::io::Cursor::new(&mut bytes),
                image::ImageFormat::WebP,
            )
            .unwrap();
        assert_eq!(&bytes[8..12], b"WEBP");
        let file = dir.write("portraits/aliceth.png", &bytes);
        let image = open_image(&file).unwrap();
        assert_eq!((image.width(), image.height()), (3, 2));
        let broken = dir.write("portraits/broken.png", b"not a picture");
        assert!(open_image(&broken).is_err());
    }

    #[test]
    fn a_signed_package_replaces_the_pictures() {
        let dir = TempDir::new();
        let folder = dir.0.join("assets");
        dir.write("assets/portraits/old.png", b"old");
        let (tar, sha, signature, key) = signed_tar(&dir, &good_package(), "0.7.0");
        assert_eq!(
            unpack_verified_into(&folder, &tar, &sha, &signature, "0.7.0", &key),
            Ok(2)
        );
        assert_eq!(
            fs::read(folder.join("portraits/aliceth.png")).unwrap(),
            ALICETH
        );
        assert_eq!(
            fs::read(folder.join("factions/wilder.png")).unwrap(),
            WILDER
        );
        assert!(!folder.join("portraits/old.png").exists());
        assert_eq!(
            installed_version_in(None, Some(&dir.0)).as_deref(),
            Some("0.7.0")
        );
        // Only the new folder is left; no staging or old copy.
        assert_eq!(dir.names(), ["assets", "download"].map(String::from).into());
    }

    #[test]
    fn a_tar_with_a_wrong_hash_is_refused() {
        let dir = TempDir::new();
        let folder = dir.0.join("assets");
        let (tar, _, signature, key) = signed_tar(&dir, &good_package(), "0.7.0");
        let wrong = "0".repeat(64);
        assert_eq!(
            unpack_verified_into(&folder, &tar, &wrong, &signature, "0.7.0", &key),
            Err(tr!("assets-package-checksum").to_owned())
        );
        // A signature for another version or from another key is refused too.
        let bad_signature = Err(tr!("assets-package-signature").to_owned());
        let (tar, sha, signature, key) = signed_tar(&dir, &good_package(), "0.7.0");
        assert_eq!(
            unpack_verified_into(&folder, &tar, &sha, &signature, "0.8.0", &key),
            bad_signature
        );
        let (_, _, _, other_key) = signed_tar(&TempDir::new(), b"other", "0.7.0");
        assert_eq!(
            unpack_verified_into(&folder, &tar, &sha, &signature, "0.7.0", &other_key),
            bad_signature
        );
        assert!(!folder.exists());
    }

    #[test]
    fn paths_leaving_the_folder_are_refused() {
        for bad in [
            "../x.png",
            "./../x.png",
            "/x.png",
            "C:/x.png",
            "portraits//x.png",
            "a\\..\\x.png",
        ] {
            let dir = TempDir::new();
            let folder = dir.0.join("assets");
            let list = manifest("0.7.0", &[(bad.trim_start_matches("./"), ALICETH)]);
            let bytes = tar_bytes(&[("./assets.json", &list), (bad, ALICETH)]);
            let (tar, sha, signature, key) = signed_tar(&dir, &bytes, "0.7.0");
            assert_eq!(
                unpack_verified_into(&folder, &tar, &sha, &signature, "0.7.0", &key),
                Err(tr!("assets-package-unsafe-entry", entry = bad)),
                "{bad}"
            );
            assert!(!dir.0.join("x.png").exists());
            assert_eq!(dir.names(), ["download"].map(String::from).into(), "{bad}");
        }
    }

    #[test]
    fn links_in_the_package_are_refused() {
        let dir = TempDir::new();
        let folder = dir.0.join("assets");
        let mut builder = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_ustar();
        header.set_entry_type(tar::EntryType::Symlink);
        header.set_size(0);
        builder
            .append_link(&mut header, "portraits/aliceth.png", "../../x.png")
            .unwrap();
        let bytes = builder.into_inner().unwrap();
        let (tar, sha, signature, key) = signed_tar(&dir, &bytes, "0.7.0");
        assert_eq!(
            unpack_verified_into(&folder, &tar, &sha, &signature, "0.7.0", &key),
            Err(tr!(
                "assets-package-unsafe-entry",
                entry = "portraits/aliceth.png"
            ))
        );
    }

    #[test]
    fn a_failed_unpack_keeps_the_old_pictures() {
        let dir = TempDir::new();
        let folder = dir.0.join("assets");
        dir.write("assets/portraits/aliceth.png", b"old aliceth");
        // A picture that does not match the list.
        let list = manifest("0.7.0", &[("portraits/aliceth.png", ALICETH)]);
        let changed = tar_bytes(&[
            ("./assets.json", &list),
            ("./portraits/aliceth.png", b"changed"),
        ]);
        // A listed picture that is missing, and one that is not listed.
        let missing = tar_bytes(&[("./assets.json", &list)]);
        let extra = tar_bytes(&[
            ("./assets.json", &list),
            ("./portraits/aliceth.png", ALICETH),
            ("./portraits/extra.png", ALICETH),
        ]);
        let no_list = tar_bytes(&[("./portraits/aliceth.png", ALICETH)]);
        let other_version = tar_bytes(&[
            (
                "./assets.json",
                &manifest("0.6.0", &[("portraits/aliceth.png", ALICETH)]),
            ),
            ("./portraits/aliceth.png", ALICETH),
        ]);
        let mismatch = |file: &str| -> Result<usize, String> {
            Err(tr!("assets-package-file-mismatch", file = file))
        };
        let no_valid_list: Result<usize, String> = Err(tr!("assets-package-no-list").to_owned());
        for (bytes, expected) in [
            (changed, mismatch("portraits/aliceth.png")),
            (missing, mismatch("portraits/aliceth.png")),
            (extra, mismatch("portraits/extra.png")),
            (no_list, no_valid_list.clone()),
            (other_version, no_valid_list.clone()),
        ] {
            let (tar, sha, signature, key) = signed_tar(&dir, &bytes, "0.7.0");
            assert_eq!(
                unpack_verified_into(&folder, &tar, &sha, &signature, "0.7.0", &key),
                expected
            );
            assert_eq!(
                fs::read(folder.join("portraits/aliceth.png")).unwrap(),
                b"old aliceth"
            );
            assert_eq!(dir.names(), ["assets", "download"].map(String::from).into());
        }
    }

    #[test]
    fn pictures_are_found_in_the_old_download_folder_too() {
        let exe = TempDir::new();
        let data = TempDir::new();
        let web = |file: &str| format!("heroes/portraits/web/{file}");
        let web_portrait = data.write(&web("aliceth.png"), ALICETH);
        let web_faction = data.write(&web("factions/wilder.png"), WILDER);
        let find = |relative: &str| find_in(relative, Some(&exe.0), Some(&data.0));
        assert_eq!(find("portraits/aliceth.png"), Some(web_portrait));
        assert_eq!(find("factions/wilder.png"), Some(web_faction));
        // New pictures exist only in the new folders.
        data.write(&web("classes/mage.png"), b"mage");
        assert_eq!(find("classes/mage.png"), None);
        // Lookup order: both new folders (next to the EXE first when neither
        // is newer), then the old installer folder, then the old downloads.
        let data_new = data.write("assets/portraits/aliceth.png", ALICETH);
        assert_eq!(find("portraits/aliceth.png"), Some(data_new.clone()));
        exe.write("portraits/aliceth.png", ALICETH);
        let exe_old_faction = exe.write("portraits/factions/wilder.png", WILDER);
        assert_eq!(find("portraits/aliceth.png"), Some(data_new));
        assert_eq!(find("factions/wilder.png"), Some(exe_old_faction));
        let exe_new = exe.write("assets/portraits/aliceth.png", ALICETH);
        assert_eq!(find("portraits/aliceth.png"), Some(exe_new));
        assert_eq!(find("../portraits/aliceth.png"), None);
        // Portrait names from every folder, each once, in lookup order;
        // folders are not names.
        data.write(&web("thoran.png"), b"thoran");
        assert_eq!(
            list_in("portraits", Some(&exe.0), Some(&data.0)),
            ["aliceth.png", "thoran.png"]
        );
    }

    #[test]
    fn the_newer_picture_folder_comes_first() {
        let exe = TempDir::new();
        let data = TempDir::new();
        let installer = exe.write("assets/portraits/x.png", b"A");
        let update = data.write("assets/portraits/x.png", b"B");
        exe.write("portraits/x.png", b"legacy");
        let find = || find_in("portraits/x.png", Some(&exe.0), Some(&data.0));
        // The in-app update is newer than the installer.
        exe.write("assets/assets.json", br#"{"version":"0.6.0","files":{}}"#);
        data.write("assets/assets.json", br#"{"version":"0.6.1","files":{}}"#);
        assert_eq!(find(), Some(update.clone()));
        // The portrait names for web_portrait follow the same order.
        data.write("assets/portraits/y.png", b"B");
        assert_eq!(
            list_in("portraits", Some(&exe.0), Some(&data.0)),
            ["x.png", "y.png"]
        );
        // A newer installer wins over an older update.
        exe.write("assets/assets.json", br#"{"version":"0.7.0","files":{}}"#);
        assert_eq!(find(), Some(installer.clone()));
        // A folder without a list counts as oldest.
        fs::remove_file(exe.0.join("assets/assets.json")).unwrap();
        assert_eq!(find(), Some(update));
        fs::remove_file(data.0.join("assets/assets.json")).unwrap();
        exe.write("assets/assets.json", br#"{"version":"0.1.0","files":{}}"#);
        assert_eq!(find(), Some(installer));
    }

    #[test]
    fn the_newest_installed_version_counts() {
        let exe = TempDir::new();
        let data = TempDir::new();
        assert_eq!(installed_version_in(Some(&exe.0), Some(&data.0)), None);
        exe.write("assets/assets.json", br#"{"version":"0.6.0","files":{}}"#);
        data.write("assets/assets.json", br#"{"version":"0.10.0","files":{}}"#);
        assert_eq!(
            installed_version_in(Some(&exe.0), Some(&data.0)).as_deref(),
            Some("0.10.0")
        );
    }

    #[test]
    #[ignore = "reads dist/ADBHelper-Assets.tar from a local release build"]
    fn the_release_package_unpacks() {
        let dir = TempDir::new();
        let destination = dir.0.join("assets");
        fs::create_dir(&destination).unwrap();
        let bytes = fs::read("dist/ADBHelper-Assets.tar").unwrap();
        let tar = dir.write("ADBHelper-Assets.tar", &bytes);
        let mut archive = tar::Archive::new(bytes.as_slice());
        let mut list = archive
            .entries()
            .unwrap()
            .map(Result::unwrap)
            .find(|entry| entry.path_bytes().as_ref() == b"./assets.json")
            .unwrap();
        let mut json = Vec::new();
        list.read_to_end(&mut json).unwrap();
        let list: Manifest = serde_json::from_slice(&json).unwrap();
        let count = unpack_checked(&tar, &destination, &list.version).unwrap();
        println!("{count} pictures");
        assert!(count > 100);
        // Every picture must open in the app, whatever its extension says.
        let mut folders = vec![destination];
        let mut decoded = 0;
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).unwrap().map(Result::unwrap) {
                let path = entry.path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.file_name().is_some_and(|name| name != MANIFEST) {
                    open_image(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
                    decoded += 1;
                }
            }
        }
        println!("{decoded} pictures decoded");
        assert_eq!(decoded, count);
    }
}
