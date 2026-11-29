//! Release build only: reads the Dream Realm bosses (names, groups and
//! pictures) from gacha.gg, then adds every boss of the Yaphalla boss list
//! that gacha.gg lacks (group "Other bosses", its hex picture as head), and
//! writes `<out>/data/bosses.json` and the pictures to `<out>/comp/bosses/`
//! for the picture package. gacha.gg: written permission (2026-11-28);
//! Yaphalla: the maintainer's explicit exception (THIRD_PARTY.md). The app
//! never downloads this itself.
//!
//! ```powershell
//! cargo run --release --locked --example fetch-bosses -- target/assets
//! ```
//!
//! The picture bytes stay as downloaded (WebP under a `.png` name, the
//! Yaphalla hexes as PNG in full quality); the app opens pictures by their
//! content.

#[path = "../src/comp/bosses.rs"]
mod bosses;

use bosses::{
    attach_skills, merge_yaphalla, parse_bosses_page, parse_gacha_skills, parse_yaphalla_bosses,
    parse_yaphalla_skills, url_name, Boss, BossFile, GACHA,
};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

const SITE: &str = "https://www.gacha.gg";
const PAGE: &str = "https://www.gacha.gg/afk-journey/bosses";
const YAPHALLA_PAGE: &str = "https://www.yaphalla.com/bosses";
/// Only Yaphalla's own picture store is downloaded from.
const YAPHALLA_PICTURES: &str = "https://res.cloudinary.com/vvib7uec/";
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
    let read_page = |page: &str| -> Result<String, String> {
        agent
            .get(page)
            .call()
            .map_err(|e| format!("{page}: {e}"))?
            .body_mut()
            .with_config()
            .limit(16 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("{page}: {e}"))
    };
    let gacha_html = read_page(PAGE)?;
    let page = parse_bosses_page(&gacha_html)?;
    let gacha_skills = parse_gacha_skills(&gacha_html);
    let yaphalla = parse_yaphalla_bosses(&read_page(YAPHALLA_PAGE)?)?;

    let folder = out.join("comp/bosses");
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let download = |url: &str, file: &str| -> Option<String> {
        std::thread::sleep(DELAY);
        let url = if url.starts_with("https://") {
            url.to_owned()
        } else {
            format!("{SITE}{url}")
        };
        if !url.starts_with(SITE) && !url.starts_with(YAPHALLA_PICTURES) {
            eprintln!("{url}: neither gacha.gg nor Yaphalla, skipped");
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
        source: "gacha.gg, yaphalla".into(),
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
            source: GACHA.into(),
            skills: Vec::new(),
        });
    }
    let gacha_count = file.bosses.len();
    file.bosses = merge_yaphalla(std::mem::take(&mut file.bosses), &yaphalla);
    for boss in &mut file.bosses[gacha_count..] {
        let url = yaphalla
            .iter()
            .find(|entry| bosses::same_boss(&entry.name, &boss.name))
            .map(|entry| entry.hex_url.as_str());
        boss.head = url.and_then(|url| download(url, &format!("{}.png", boss.key)));
        println!(
            "{} ({}, Yaphalla): {}",
            boss.name,
            boss.group,
            if boss.head.is_some() { "hex" } else { "-" }
        );
    }
    // Skills: gacha.gg (Hell) where it lists them, else the Yaphalla boss
    // page. A page that fails costs only that boss its skills.
    let mut yaphalla_skills = Vec::new();
    for entry in &yaphalla {
        let has_gacha = gacha_skills
            .iter()
            .any(|(name, skills)| bosses::same_boss(name, &entry.name) && !skills.is_empty());
        if has_gacha {
            continue;
        }
        std::thread::sleep(DELAY);
        let address = format!("{YAPHALLA_PAGE}/{}", url_name(&entry.name));
        match read_page(&address).and_then(|html| parse_yaphalla_skills(&html)) {
            Ok(skills) => yaphalla_skills.push((entry.name.clone(), skills)),
            Err(error) => eprintln!("{}: no skills ({error})", entry.name),
        }
    }
    attach_skills(&mut file.bosses, &gacha_skills, &yaphalla_skills);
    for boss in &file.bosses {
        let source = boss
            .skills
            .first()
            .map_or("-", |skill| skill.source.as_str());
        println!("{}: {} skills ({source})", boss.name, boss.skills.len());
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
