//! Release build only: reads the Dream Realm bosses (names, groups and
//! pictures) from gacha.gg and writes `<out>/data/bosses.json` and the
//! pictures to `<out>/comp/bosses/` for the picture package. Used with
//! written permission from gacha.gg (2026-11-28); the app never downloads
//! this itself.
//!
//! ```powershell
//! cargo run --release --locked --example fetch-bosses -- target/assets
//! ```
//!
//! The picture bytes stay as downloaded (WebP under a `.png` name); the app
//! opens pictures by their content.

#[path = "../src/comp/bosses.rs"]
mod bosses;

use bosses::{parse_bosses_page, Boss, BossFile};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const SITE: &str = "https://www.gacha.gg";
const PAGE: &str = "https://www.gacha.gg/afk-journey/bosses";
const USER_AGENT: &str = "ADBHelper-release-build";
/// Pause between two requests.
const DELAY: Duration = Duration::from_millis(300);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fetch-bosses: {error}");
            ExitCode::FAILURE
        }
    }
}

fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

fn run() -> Result<(), String> {
    let out = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: fetch-bosses <asset folder>")?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let html = agent
        .get(PAGE)
        .call()
        .map_err(|e| format!("{PAGE}: {e}"))?
        .body_mut()
        .with_config()
        .limit(16 * 1024 * 1024)
        .read_to_string()
        .map_err(|e| format!("{PAGE}: {e}"))?;
    let page = parse_bosses_page(&html)?;

    let folder = out.join("comp/bosses");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let download = |url: &str, file: &str| -> Option<String> {
        std::thread::sleep(DELAY);
        let url = if url.starts_with("https://") {
            url.to_owned()
        } else {
            format!("{SITE}{url}")
        };
        if !url.starts_with(SITE) {
            eprintln!("{url}: not on gacha.gg, skipped");
            return None;
        }
        let bytes = agent
            .get(&url)
            .call()
            .map_err(|e| e.to_string())
            .and_then(|mut response| {
                response
                    .body_mut()
                    .with_config()
                    .limit(8 * 1024 * 1024)
                    .read_to_vec()
                    .map_err(|e| e.to_string())
            });
        match bytes {
            Ok(bytes) if is_image(&bytes) => {
                let relative = format!("comp/bosses/{file}");
                write(&out.join(&relative), &bytes).ok()?;
                Some(relative)
            }
            Ok(_) => {
                eprintln!("{url}: not a picture");
                None
            }
            Err(error) => {
                eprintln!("{url}: {error}");
                None
            }
        }
    };

    let mut file = BossFile {
        source: "gacha.gg".into(),
        bosses: Vec::new(),
    };
    for boss in page {
        let banner = boss
            .banner_url
            .as_deref()
            .and_then(|url| download(url, &format!("{}-banner.png", boss.key)));
        let head = boss
            .head_url
            .as_deref()
            .and_then(|url| download(url, &format!("{}.png", boss.key)));
        println!(
            "{} ({}): {}{}",
            boss.name,
            boss.group,
            if banner.is_some() { "banner " } else { "" },
            if head.is_some() { "head" } else { "" }
        );
        file.bosses.push(Boss {
            key: boss.key,
            name: boss.name,
            group: boss.group,
            banner,
            head,
        });
    }
    let target = out.join(bosses::FILE);
    let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    write(&target, &json)?;
    println!("{} bosses -> {}", file.bosses.len(), target.display());
    Ok(())
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, bytes).map_err(|e| format!("{}: {e}", path.display()))
}
