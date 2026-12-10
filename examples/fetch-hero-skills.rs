//! Release build only: reads every hero's skills (and base stats) from
//! gacha.gg and writes `<out>/data/hero-skills.json` for the picture
//! package, and every skill icon once to `<out>/comp/skills/`. Used with
//! written permission from gacha.gg (2026-11-28); the app never downloads
//! this itself.
//!
//! ```powershell
//! cargo run --release --locked --example fetch-hero-skills -- target/assets
//! ```

#[path = "../src/afk_journey/progression/hero_skills_web.rs"]
mod hero_skills_web;

use hero_skills_web::{gacha_slug, icon_file, list_slugs, parse_hero_page, WebSkills};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

const BASE: &str = "https://www.gacha.gg/afk-journey/characters";
/// Skill icons are only downloaded from here.
const SITE: &str = "https://www.gacha.gg";
const USER_AGENT: &str = "ADBHelper-release-build";
/// Pause between two page requests.
const DELAY: Duration = Duration::from_millis(300);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fetch-hero-skills: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let out = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: fetch-hero-skills <asset folder>")?;
    let hexes = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/comp/yaphalla-hexes.json"),
    )
    .map_err(|e| format!("yaphalla-hexes.json: {e}"))?;
    let hexes: serde_json::Value = serde_json::from_str(&hexes).map_err(|e| e.to_string())?;
    let ids: Vec<String> = hexes["heroes"]
        .as_object()
        .ok_or("yaphalla-hexes.json has no heroes")?
        .keys()
        .cloned()
        .collect();

    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_global(Some(Duration::from_secs(30)))
        .user_agent(USER_AGENT)
        .build()
        .into();
    let get = |url: &str| -> Result<String, String> {
        agent
            .get(url)
            .call()
            .map_err(|e| format!("{url}: {e}"))?
            .body_mut()
            .with_config()
            .limit(16 * 1024 * 1024)
            .read_to_string()
            .map_err(|e| format!("{url}: {e}"))
    };

    let slugs = list_slugs(&get(BASE)?);
    if slugs.is_empty() {
        return Err("the character list has no hero links".into());
    }
    let mut file = WebSkills {
        source: "gacha.gg".into(),
        fetched: today(),
        ..WebSkills::default()
    };
    // Page address -> package path; heroes share many icons.
    let mut icons: HashMap<String, Option<String>> = HashMap::new();
    let fetch_icon = |src: &str| -> Option<String> {
        let relative = icon_file(src)?;
        let url = if src.starts_with("https://") {
            src.to_owned()
        } else {
            format!("{SITE}{src}")
        };
        if !url.starts_with(&format!("{SITE}/")) {
            eprintln!("{url}: not gacha.gg, skipped");
            return None;
        }
        std::thread::sleep(DELAY);
        let bytes = agent
            .get(&url)
            .call()
            .map_err(|e| e.to_string())
            .and_then(|mut response| {
                response
                    .body_mut()
                    .with_config()
                    .limit(2 * 1024 * 1024)
                    .read_to_vec()
                    .map_err(|e| e.to_string())
            });
        match bytes {
            Ok(bytes) if is_image(&bytes) => {
                let target = out.join(&relative);
                std::fs::create_dir_all(target.parent()?).ok()?;
                std::fs::write(&target, &bytes)
                    .map_err(|e| eprintln!("{}: {e}", target.display()))
                    .ok()?;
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
    for id in ids {
        let Some(slug) = gacha_slug(&id, &slugs) else {
            eprintln!("{id}: no gacha.gg page");
            file.missing.push(id);
            continue;
        };
        std::thread::sleep(DELAY);
        let parsed = get(&format!("{BASE}/{slug}")).and_then(|html| parse_hero_page(&html));
        match parsed {
            Ok(mut hero) => {
                for skill in &mut hero.skills {
                    skill.icon = skill.icon.take().and_then(|src| {
                        icons
                            .entry(src.clone())
                            .or_insert_with(|| fetch_icon(&src))
                            .clone()
                    });
                }
                println!("{id} <- {slug}: {} skills", hero.skills.len());
                file.heroes.insert(id, hero);
            }
            Err(error) => {
                eprintln!("{id} ({slug}): {error}");
                file.missing.push(id);
            }
        }
    }
    let target = out.join(hero_skills_web::FILE);
    std::fs::create_dir_all(target.parent().expect("data folder")).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec_pretty(&file).map_err(|e| e.to_string())?;
    std::fs::write(&target, json).map_err(|e| format!("{}: {e}", target.display()))?;
    println!(
        "{} heroes with skills, {} missing, {} skill icons -> {}",
        file.heroes.len(),
        file.missing.len(),
        icons.values().flatten().count(),
        target.display()
    );
    Ok(())
}

fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Today in UTC as "YYYY-MM-DD".
fn today() -> String {
    let days = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400) as i64;
    // Civil date from days since 1970-01-01 (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}
