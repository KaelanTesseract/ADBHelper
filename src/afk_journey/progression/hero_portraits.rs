//! Hero portraits from github.com/arnecls/afjk-characters
//! (`site/assets/portraits/<Name>.png`). The pictures are game art without
//! a license; the maintainer decided to ship them with the installer (an
//! exception, credited in THIRD_PARTY.md, never kept in git). Portraits the
//! installer did not bring are downloaded once to the user's portrait folder.

use super::hero_db::portrait_folder;
use crate::afk_journey::error::ActionError;
use crate::afk_journey::text_match::ascii_key;
use crate::localization::tr;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;

const LISTING: &str =
    "https://api.github.com/repos/arnecls/afjk-characters/contents/site/assets/portraits";
const RAW: &str =
    "https://raw.githubusercontent.com/arnecls/afjk-characters/main/site/assets/portraits/";

/// The faction symbols, in the same collection (`site/assets/icons/factions`).
const FACTION_RAW: &str =
    "https://raw.githubusercontent.com/arnecls/afjk-characters/main/site/assets/icons/factions/";
pub const FACTIONS: [&str; 7] = [
    "Lightbearer",
    "Mauler",
    "Wilder",
    "Graveborn",
    "Celestial",
    "Hypogean",
    "Dimensional",
];

/// The stored symbol of a faction ("Wilder"): from the installer, else
/// downloaded once.
pub fn faction_icon(faction: &str) -> Option<PathBuf> {
    let file = format!("{}.png", ascii_key(faction));
    [
        bundled_folder().map(|folder| folder.join("factions")),
        web_folder().ok().map(|folder| folder.join("factions")),
    ]
    .into_iter()
    .flatten()
    .map(|folder| folder.join(&file))
    .find(|path| path.is_file())
}

/// Downloads the faction symbols the installer did not bring; returns how
/// many were added. A failure is only logged.
fn fetch_faction_icons(log: &mut impl FnMut(String)) -> usize {
    let Ok(folder) = web_folder().map(|folder| folder.join("factions")) else {
        return 0;
    };
    let mut added = 0;
    for faction in FACTIONS {
        if faction_icon(faction).is_some() {
            continue;
        }
        let file = format!("{}.png", ascii_key(faction));
        let saved = std::fs::create_dir_all(&folder)
            .map_err(|error| error.to_string())
            .and_then(|()| download(&format!("{FACTION_RAW}{file}")))
            .and_then(|bytes| {
                image::load_from_memory(&bytes)
                    .map_err(|error| error.to_string())?
                    .save(folder.join(&file))
                    .map_err(|error| error.to_string())
            });
        match saved {
            Ok(()) => added += 1,
            Err(error) => {
                log(tr!("hero-db-portraits-unavailable", error = error));
                break;
            }
        }
    }
    added
}

/// Folder of the downloaded portraits, inside the portrait folder.
pub fn web_folder() -> std::io::Result<PathBuf> {
    portrait_folder().map(|folder| folder.join("web"))
}

/// Portrait files whose names are not the hero's name in the collection.
const OTHER_NAMES: [(&str, &str); 1] = [("twins", "elijahlailah")];

/// `short` can be read out of `long` by dropping letters ("smokeymeerky"
/// in "smokeyandmeerky").
fn is_subsequence(short: &str, long: &str) -> bool {
    let mut rest = long.chars();
    short.chars().all(|c| rest.any(|other| other == c))
}

/// The portrait file of a hero among `files`: its own name, a known other
/// name ("twins"), a short form ("lucy" for Lucy Heartfilia) or a spelling
/// with letters left out ("smokeymeerky" for Smokey and Meerky).
fn portrait_file_for(hero_name: &str, files: &[String]) -> Option<String> {
    let key = ascii_key(hero_name);
    let stem = |file: &String| file.trim_end_matches(".png").to_owned();
    if let Some(file) = files.iter().find(|file| stem(file) == key) {
        return Some(file.clone());
    }
    if let Some((other, _)) = OTHER_NAMES.iter().find(|(_, hero)| *hero == key) {
        if let Some(file) = files.iter().find(|file| stem(file) == *other) {
            return Some(file.clone());
        }
    }
    // The first part of a longer name ("natsu" for Natsu Dragneel); it wins
    // over spellings with letters left out ("nara" also fits there).
    let starts: Vec<&String> = files
        .iter()
        .filter(|file| {
            let stem = stem(file);
            stem.len() >= 4 && stem != key && key.starts_with(stem.as_str())
        })
        .collect();
    if let [only] = starts.as_slice() {
        return Some((*only).clone());
    }
    // A short form or a spelling with letters left out; a different hero
    // with a similar name ("temesia" for Tephesia) is never taken.
    let close: Vec<&String> = files
        .iter()
        .filter(|file| {
            let stem = stem(file);
            stem.len() >= 4 && stem != key && is_subsequence(&stem, &key)
        })
        .collect();
    match close.as_slice() {
        [only] => Some((*only).clone()),
        _ => None,
    }
}

/// The downloaded portrait of a hero, if there is one.
pub fn web_portrait(hero_name: &str) -> Option<PathBuf> {
    [bundled_folder(), web_folder().ok()]
        .into_iter()
        .flatten()
        .find_map(|folder| {
            let files = file_names(&folder);
            portrait_file_for(hero_name, &files).map(|file| folder.join(file))
        })
}

/// Portraits the installer put next to ADBHelper.exe (`portraits`).
fn bundled_folder() -> Option<PathBuf> {
    let folder = std::env::current_exe().ok()?.parent()?.join("portraits");
    folder.is_dir().then_some(folder)
}

fn file_names(folder: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

/// File names of the PNG portraits in the GitHub folder listing.
fn portrait_names(listing: &Value) -> Vec<String> {
    listing
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .filter(|entry| entry.get("type").and_then(Value::as_str) == Some("file"))
                .filter_map(|entry| entry.get("name")?.as_str())
                .filter(|name| name.ends_with(".png"))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// "Elijah & Lailah.png" is stored as "elijahlailah.png", the hero key.
fn local_name(remote: &str) -> String {
    format!("{}.png", ascii_key(remote.trim_end_matches(".png")))
}

/// The remote portraits that are not stored yet.
fn missing(names: &[String], have: &BTreeSet<String>) -> Vec<String> {
    names
        .iter()
        .filter(|name| !have.contains(&local_name(name)))
        .cloned()
        .collect()
}

fn raw_url(name: &str) -> String {
    let escaped: String = name
        .chars()
        .map(|c| match c {
            ' ' => "%20".to_owned(),
            '&' => "%26".to_owned(),
            '\'' => "%27".to_owned(),
            _ => c.to_string(),
        })
        .collect();
    format!("{RAW}{escaped}")
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    super::scanner::client()
        .get(url)
        .call()
        .and_then(|mut response| {
            response
                .body_mut()
                .with_config()
                .limit(4 * 1024 * 1024)
                .read_to_vec()
        })
        .map_err(|error| error.to_string())
}

/// Downloads every portrait that is not stored yet; returns how many were
/// added. Failures are logged once; stored portraits stay in use.
/// File in the portrait folder whose time says when the list was last asked.
const LISTED: &str = ".listed";
/// GitHub allows few requests without sign-in, so the list is asked weekly.
const LISTING_EVERY: std::time::Duration = std::time::Duration::from_secs(7 * 86_400);

/// True when the folder listing should be asked again, given how long ago it
/// was last asked.
fn listing_due(since_last: Option<std::time::Duration>) -> bool {
    since_last.is_none_or(|age| age >= LISTING_EVERY)
}

pub fn fetch_missing(
    log: &mut impl FnMut(String),
    cancelled: &AtomicBool,
) -> Result<usize, ActionError> {
    let icons = fetch_faction_icons(log);
    let folder = web_folder().map_err(|error| error.to_string())?;
    let since_last = std::fs::metadata(folder.join(LISTED))
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.elapsed().ok());
    if !listing_due(since_last) {
        return Ok(icons);
    }
    let listing = match download(LISTING).and_then(|bytes| {
        serde_json::from_slice::<Value>(&bytes).map_err(|error| error.to_string())
    }) {
        Ok(listing) => listing,
        Err(error) => {
            log(tr!("hero-db-portraits-unavailable", error = error));
            return Ok(0);
        }
    };
    // Portraits that came with the installer are not downloaded again.
    let have: BTreeSet<String> = file_names(&folder)
        .into_iter()
        .chain(
            bundled_folder()
                .map(|bundled| file_names(&bundled))
                .unwrap_or_default(),
        )
        .collect();
    let wanted = missing(&portrait_names(&listing), &have);
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let _ = std::fs::write(folder.join(LISTED), b"");
    if wanted.is_empty() {
        return Ok(0);
    }
    std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let mut added = 0;
    let mut failed = 0;
    for name in &wanted {
        crate::afk_journey::vision::ensure_not_cancelled(cancelled)?;
        let saved = download(&raw_url(name)).and_then(|bytes| {
            image::load_from_memory(&bytes)
                .map_err(|error| error.to_string())?
                .save(folder.join(local_name(name)))
                .map_err(|error| error.to_string())
        });
        match saved {
            Ok(()) => added += 1,
            Err(_) => failed += 1,
        }
    }
    if failed > 0 {
        log(tr!(
            "hero-db-portraits-unavailable",
            error = format!("{failed}/{}", wanted.len())
        ));
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_listing_gives_png_names_only() {
        let listing = json!([
            {"name": ".DS_Store", "type": "file"},
            {"name": "Aliceth.png", "type": "file"},
            {"name": "Elijah & Lailah.png", "type": "file"},
            {"name": "notes", "type": "dir"}
        ]);
        assert_eq!(
            portrait_names(&listing),
            ["Aliceth.png", "Elijah & Lailah.png"]
        );
    }

    #[test]
    fn local_files_are_named_by_the_hero_key() {
        assert_eq!(local_name("Elijah & Lailah.png"), "elijahlailah.png");
        assert_eq!(local_name("Aliceth.png"), "aliceth.png");
    }

    #[test]
    fn only_missing_portraits_are_downloaded() {
        let have = ["aliceth.png".to_owned()].into();
        let names = vec!["Aliceth.png".to_owned(), "Thoran.png".to_owned()];
        assert_eq!(missing(&names, &have), ["Thoran.png"]);
    }

    #[test]
    #[ignore = "downloads the portraits once into the user's portrait folder"]
    fn portraits_download() {
        let added = fetch_missing(&mut |line| println!("{line}"), &AtomicBool::new(false)).unwrap();
        let stored = std::fs::read_dir(web_folder().unwrap()).unwrap().count();
        println!("added {added}, stored {stored}");
        assert!(stored >= 130);
    }

    #[test]
    fn portrait_files_with_short_names_find_their_hero() {
        let files: Vec<String> = [
            "lucy",
            "natsu",
            "nara",
            "smokeymeerky",
            "twins",
            "lyca",
            "chippy",
        ]
        .iter()
        .map(|stem| format!("{stem}.png"))
        .collect();
        let find = |hero: &str| portrait_file_for(hero, &files);
        assert_eq!(find("Lucy Heartfilia").as_deref(), Some("lucy.png"));
        assert_eq!(find("Natsu Dragneel").as_deref(), Some("natsu.png"));
        assert_eq!(
            find("Smokey and Meerky").as_deref(),
            Some("smokeymeerky.png")
        );
        assert_eq!(find("Elijah & Lailah").as_deref(), Some("twins.png"));
        assert_eq!(find("Lyca").as_deref(), Some("lyca.png"));
        assert_eq!(find("Tephesia"), None);
        // A near name of another hero is not a match.
        let others = vec!["temesia.png".to_owned()];
        assert_eq!(portrait_file_for("Tephesia", &others), None);
    }

    #[test]
    fn the_listing_is_asked_at_most_once_a_week() {
        let day = std::time::Duration::from_secs(86_400);
        assert!(listing_due(None));
        assert!(!listing_due(Some(day * 3)));
        assert!(listing_due(Some(day * 8)));
    }

    #[test]
    fn names_with_spaces_are_escaped_in_the_address() {
        assert_eq!(
            raw_url("Elijah & Lailah.png"),
            format!("{RAW}Elijah%20%26%20Lailah.png")
        );
    }
}
