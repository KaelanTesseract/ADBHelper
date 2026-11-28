//! Hero portraits and faction and class symbols from
//! github.com/arnecls/afjk-characters. The pictures are game art without a
//! license; the maintainer decided to ship them with each release (an
//! exception, credited in THIRD_PARTY.md, never kept in git). They are only
//! looked up in the installed folders (`crate::assets`), never downloaded
//! here; new heroes come with the next release.

use crate::afk_journey::text_match::ascii_key;
use std::path::PathBuf;

pub const FACTIONS: [&str; 7] = [
    "Lightbearer",
    "Mauler",
    "Wilder",
    "Graveborn",
    "Celestial",
    "Hypogean",
    "Dimensional",
];

/// The stored symbol of a faction ("Wilder").
pub fn faction_icon(faction: &str) -> Option<image::RgbaImage> {
    crate::assets::open_found(&format!("factions/{}.png", ascii_key(faction)))
}

/// The stored symbol of a class ("Mage").
pub fn class_icon(class: &str) -> Option<image::RgbaImage> {
    crate::assets::open_found(&format!("classes/{}.png", ascii_key(class)))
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

/// The stored portrait of a hero, if there is one. The name is matched
/// against the portraits of all picture folders together.
pub fn web_portrait(hero_name: &str) -> Option<PathBuf> {
    let file = portrait_file_for(hero_name, &crate::assets::list("portraits"))?;
    crate::assets::find(&format!("portraits/{file}"))
}

/// The stored portrait of a hero as a picture; `None` when no stored copy
/// opens.
pub fn web_portrait_image(hero_name: &str) -> Option<image::RgbaImage> {
    let file = portrait_file_for(hero_name, &crate::assets::list("portraits"))?;
    crate::assets::open_found(&format!("portraits/{file}"))
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
