//! Bosses from the gacha.gg Dream Realm page
//! (`https://www.gacha.gg/afk-journey/bosses`), used with written permission
//! of gacha.gg (2026-11-28), and the bosses gacha.gg lacks from the Yaphalla
//! boss list (`https://www.yaphalla.com/bosses`, the maintainer's explicit
//! exception, see THIRD_PARTY.md). Only the release build reads the pages
//! (`examples/fetch-bosses.rs`); the app reads the result,
//! `data/bosses.json`, and the pictures in `comp/bosses/` from its picture
//! package.
//!
//! Self-contained (serde only) so the example can include this file.

use serde::{Deserialize, Serialize};

/// The file the release build writes and the app reads.
pub const FILE: &str = "data/bosses.json";
/// `Boss::source` of the bosses from gacha.gg.
#[cfg_attr(not(test), allow(dead_code))]
pub const GACHA: &str = "gacha.gg";
/// `Boss::source` of the bosses from Yaphalla.
pub const YAPHALLA_SOURCE: &str = "yaphalla";
/// The group of the bosses only Yaphalla lists.
pub const OTHER_GROUP: &str = "Other bosses";
/// Where Yaphalla keeps its hex pictures; `f_webp/q_auto…` in front of
/// `assets/` asks for a smaller copy.
const YAPHALLA_PICTURES: &str = "https://res.cloudinary.com/vvib7uec/image/upload/";

/// `data/bosses.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BossFile {
    pub source: String,
    pub bosses: Vec<Boss>,
}

/// One boss as the app knows it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Boss {
    /// Stable key from the name ("king-croaker"); saved in the team.
    pub key: String,
    /// Display name as gacha.gg writes it ("King Croaker").
    pub name: String,
    /// The heading the boss is listed under on the page, e.g. the current
    /// season ("Veil of Memories bosses"), "Permanent bosses" or a past
    /// season ("Crown of Ashes (Season 6)").
    pub group: String,
    /// `comp/bosses/<key>-banner.png`: the wide cut-out picture.
    pub banner: Option<String>,
    /// `comp/bosses/<key>.png`: the portrait head (gacha.gg) or the framed
    /// hex picture (Yaphalla).
    pub head: Option<String>,
    /// Where the boss and its pictures come from: [`GACHA`] (also when
    /// empty, as in older files) or [`YAPHALLA_SOURCE`].
    pub source: String,
}

impl Boss {
    /// Whether the boss comes from Yaphalla: its head is a whole hex
    /// picture with its own frame.
    #[allow(dead_code)] // The release fetch does not need it.
    pub fn is_yaphalla(&self) -> bool {
        self.source == YAPHALLA_SOURCE
    }
}

/// A boss of the Yaphalla list with the address of its hex picture in
/// full quality.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YaphallaBoss {
    pub name: String,
    pub hex_url: String,
}

/// Every boss card of the Yaphalla boss list (`<a href="/bosses/…">` with
/// a hex picture and the name in an `<h2>`), in page order.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_yaphalla_bosses(html: &str) -> Result<Vec<YaphallaBoss>, String> {
    let mut bosses: Vec<YaphallaBoss> = Vec::new();
    for (_, card) in blocks(html, "href=\"/bosses/", "</a>") {
        let Some(name) = between(card, "<h2", "</h2>").map(|h2| clean_text(after_tag(h2))) else {
            continue;
        };
        let hex = blocks(card, "<img", ">")
            .into_iter()
            .filter_map(|(_, tag)| attribute(tag, "src"))
            .find(|src| src.contains("/assets/images/hexes/"));
        let Some(hex) = hex else {
            continue;
        };
        let Some(path) = hex.find("assets/images/hexes/").map(|i| &hex[i..]) else {
            continue;
        };
        if name.is_empty() || bosses.iter().any(|boss| same_boss(&boss.name, &name)) {
            continue;
        }
        bosses.push(YaphallaBoss {
            name,
            hex_url: format!("{YAPHALLA_PICTURES}{path}"),
        });
    }
    if bosses.is_empty() {
        return Err("no bosses on the Yaphalla page".into());
    }
    Ok(bosses)
}

/// Whether two names mean the same boss: same letters and digits, case
/// and punctuation ignored ("Azkarion'Sol" = "azkarion sol").
#[cfg_attr(not(test), allow(dead_code))]
pub fn same_boss(a: &str, b: &str) -> bool {
    let plain = |name: &str| slug(name).replace('-', "");
    plain(a) == plain(b)
}

/// The gacha.gg bosses, then every Yaphalla boss they lack, in Yaphalla's
/// order, in [`OTHER_GROUP`] with its hex as head at
/// `comp/bosses/<key>.png` (the release build downloads it there).
#[cfg_attr(not(test), allow(dead_code))]
pub fn merge_yaphalla(mut bosses: Vec<Boss>, yaphalla: &[YaphallaBoss]) -> Vec<Boss> {
    for boss in yaphalla {
        if bosses
            .iter()
            .any(|known| same_boss(&known.name, &boss.name))
        {
            continue;
        }
        let key = slug(&boss.name);
        bosses.push(Boss {
            head: Some(format!("comp/bosses/{key}.png")),
            key,
            name: boss.name.clone(),
            group: OTHER_GROUP.into(),
            banner: None,
            source: YAPHALLA_SOURCE.into(),
        });
    }
    bosses
}

/// A boss as the page lists it, with the picture addresses (relative to
/// the site, as the page writes them).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageBoss {
    pub key: String,
    pub name: String,
    pub group: String,
    pub banner_url: Option<String>,
    pub head_url: Option<String>,
}

/// Every boss of the page, once each, in page order: first the bosses of
/// the current season (with their wide picture), then the other Dream Realm
/// bosses by their group. A boss listed again later only adds a picture it
/// did not have yet.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_bosses_page(html: &str) -> Result<Vec<PageBoss>, String> {
    let mut bosses: Vec<PageBoss> = Vec::new();
    let mut add = |boss: PageBoss| {
        if boss.key.is_empty() {
            return;
        }
        match bosses.iter_mut().find(|known| known.key == boss.key) {
            Some(known) => {
                known.banner_url = known.banner_url.take().or(boss.banner_url);
                known.head_url = known.head_url.take().or(boss.head_url);
            }
            None => bosses.push(boss),
        }
    };
    // The page data (Next.js) has the head of each current boss by its
    // section key; inside a script string, so quotes are escaped.
    let data = html.replace("\\\"", "\"");

    if let Some(start) = html.find("id=\"bosses\"") {
        let rest = &html[start..];
        let group = between(rest, "<h2", "</h2>")
            .map(|heading| clean_text(after_tag(heading)))
            .unwrap_or_default();
        // The current bosses run from their heading to the next one.
        let from = rest.find("</h2>").map_or(0, |i| i + 5);
        let end = rest[from..]
            .find("class=\"section-head")
            .map_or(rest.len(), |i| i + from);
        let current = &rest[..end];
        for (_, section) in blocks(current, "<section", "</section>") {
            let Some(id) = attribute(section, "id") else {
                continue;
            };
            let Some(name) = between(section, "<h3", "</h3>").map(|h| clean_text(after_tag(h)))
            else {
                continue;
            };
            let banner = between(section, "<img", ">").and_then(|tag| attribute(tag, "src"));
            add(PageBoss {
                key: slug(&name),
                name,
                group: group.clone(),
                banner_url: banner,
                head_url: icon_of(&data, &id),
            });
        }
    }

    if let Some(start) = html.find("id=\"past\"") {
        for (_, details) in blocks(&html[start..], "<details", "</details>") {
            let group = between(details, "<summary", "</summary>")
                .map(|summary| clean_text(after_tag(summary)))
                .unwrap_or_default();
            for (_, item) in blocks(details, "<li", "</li>") {
                let head = between(item, "<img", ">").and_then(|tag| attribute(tag, "src"));
                let Some(name) = between(item, "font-bold", "</div>")
                    .map(|text| clean_text(after_tag(text)))
                    .filter(|name| !name.is_empty())
                else {
                    continue;
                };
                add(PageBoss {
                    key: slug(&name),
                    name,
                    group: group.clone(),
                    banner_url: None,
                    head_url: head,
                });
            }
        }
    }

    if bosses.is_empty() {
        return Err("no bosses on the page".into());
    }
    Ok(bosses)
}

/// `"King Croaker"` → `"king-croaker"`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// The `"icon"` of the page data entry with `"key":"<key>"`.
fn icon_of(data: &str, key: &str) -> Option<String> {
    let entry = format!("\"key\":\"{key}\"");
    data.match_indices(&entry).find_map(|(start, _)| {
        let rest = &data[start + entry.len()..];
        let end = rest.find("\"key\":").unwrap_or(rest.len());
        let value = between(&rest[..end], "\"icon\":\"", "\"")?;
        (!value.is_empty()).then(|| value.to_owned())
    })
}

/// The text after `open` up to the next `close`.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let start = text.find(open)? + open.len();
    let end = text[start..].find(close)?;
    Some(&text[start..start + end])
}

/// Every `open … close` block, with its start.
fn blocks<'a>(text: &'a str, open: &'a str, close: &'a str) -> Vec<(usize, &'a str)> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find(open).map(|i| i + from) {
        let Some(end) = text[start..].find(close).map(|i| i + start) else {
            break;
        };
        found.push((start, &text[start..end]));
        from = end + close.len();
    }
    found
}

/// The rest of an element after its opening tag (`… class="x">Name` →
/// `Name`).
fn after_tag(text: &str) -> &str {
    text.find('>').map_or(text, |i| &text[i + 1..])
}

/// The value of `name="…"` in a tag.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let mut from = 0;
    let pattern = format!("{name}=\"");
    while let Some(i) = tag[from..].find(&pattern).map(|i| i + from) {
        // A whole attribute name, not the end of another ("data-src").
        let whole = i == 0 || tag[..i].ends_with([' ', '\n', '\t', '<']);
        let start = i + pattern.len();
        if whole {
            let end = tag[start..].find('"')?;
            return Some(decode_entities(&tag[start..start + end]));
        }
        from = start;
    }
    None
}

/// Text without tags and comments, entities decoded, spaces collapsed.
fn clean_text(html: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    decode_entities(&text)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn decode_entities(text: &str) -> String {
    text.replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cut-down copy of the page's structure, written by hand.
    const PAGE: &str = r#"<html><body>
<div id="bosses" class="section-head"><h2 class="x">Veil of Memories<!-- --> bosses</h2><span>2</span></div>
<section id="frogboss" class="card"><div class="relative"><img src="/img/afk-journey/dm/dream-realm/spui_icon_monster_frogmage.aa.webp" alt="" class="absolute"/><div class="relative p-5"><h3 class="text-3xl">King Croaker</h3></div></div><ul><li><img src="/img/skills/x.webp"/><div class="text-lg font-bold text-text">Bubble</div></li></ul></section>
<section id="fogbishop" class="card"><div class="relative"><img src="/img/afk-journey/dm/dream-realm/spui_icon_monster_fogbishop.bb.webp" alt=""/><h3 class="text-3xl">Novik</h3></div></section>
<div id="damage-rewards" class="section-head"><h2>Damage rewards</h2></div>
<div id="past" class="section-head"><h2>Other Dream Realm bosses</h2></div>
<details class="card"><summary class="cursor-pointer">Permanent bosses</summary><ul>
<li class="flex"><img src="/img/afk-journey/dm/bosses/spui_herohead_3002.cc.webp" width="44"/><div class="min-w-0"><div class="text-lg font-bold text-text">Skyclops</div><div>AoE Damage</div></div></li>
<li class="flex"><img src="/img/afk-journey/dm/bosses/spui_herohead_3003.dd.webp"/><div class="min-w-0"><div class="text-lg font-bold text-text">King Croaker</div></div></li>
</ul></details>
<details class="card"><summary class="cursor-pointer">Crown of Ashes (Season 6)</summary><ul>
<li class="flex"><img src="/img/afk-journey/dm/bosses/spui_herohead_3017.ee.webp"/><div class="min-w-0"><div class="text-lg font-bold text-text">Illucia the Unveiler &amp; Co&#x27;s</div></div></li>
</ul></details>
<script>self.__next_f.push([1,"{\"bosses\":[{\"key\":\"frogboss\",\"name\":\"King Croaker\",\"icon\":\"/img/afk-journey/dm/bosses/spui_herohead_3003.dd.webp\"},{\"key\":\"fogbishop\",\"name\":\"Novik\",\"icon\":\"/img/afk-journey/dm/bosses/spui_herohead_3016.ff.webp\"}]}"])</script>
</body></html>"#;

    #[test]
    fn the_bosses_page_gives_names_groups_and_pictures() {
        let bosses = parse_bosses_page(PAGE).unwrap();
        let keys: Vec<&str> = bosses.iter().map(|b| b.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "king-croaker",
                "novik",
                "skyclops",
                "illucia-the-unveiler-co-s"
            ]
        );
        assert_eq!(
            bosses[1],
            PageBoss {
                key: "novik".into(),
                name: "Novik".into(),
                group: "Veil of Memories bosses".into(),
                banner_url: Some(
                    "/img/afk-journey/dm/dream-realm/spui_icon_monster_fogbishop.bb.webp".into()
                ),
                head_url: Some("/img/afk-journey/dm/bosses/spui_herohead_3016.ff.webp".into()),
            }
        );
        // Listed again under "Permanent bosses": stays in the current group.
        assert_eq!(bosses[0].group, "Veil of Memories bosses");
        assert_eq!(
            bosses[0].head_url.as_deref(),
            Some("/img/afk-journey/dm/bosses/spui_herohead_3003.dd.webp")
        );
        assert_eq!(bosses[2].group, "Permanent bosses");
        assert_eq!(bosses[2].banner_url, None);
        assert_eq!(bosses[3].name, "Illucia the Unveiler & Co's");
        assert_eq!(bosses[3].group, "Crown of Ashes (Season 6)");
    }

    #[test]
    fn a_page_without_bosses_is_an_error() {
        assert!(parse_bosses_page("<html><h2>Nothing</h2></html>").is_err());
    }

    /// Two cards of the Yaphalla boss list, cut down by hand.
    const YAPHALLA: &str = r#"<div><a class="flex" href="/bosses/King%20Croaker"><div class="hex-icon"><img alt="" src="https://res.cloudinary.com/vvib7uec/image/upload/f_webp/q_auto:low/assets/images/hexes/boss/King_Croaker.png"/></div><h2 class="w-full">King Croaker</h2><img src="https://res.cloudinary.com/vvib7uec/image/upload/f_webp/q_auto:low/assets/images/damage/physical.png"/></a></div>
<div><a class="flex" href="/bosses/Glyphshade"><div class="hex-icon"><img alt="" src="https://res.cloudinary.com/vvib7uec/image/upload/f_webp/q_auto:low/assets/images/hexes/boss/Glyphshade.png"/></div><h2 class="w-full">Glyphshade</h2></a></div>
<div><a class="flex" href="/bosses/Azkarion&#x27;Sol"><div class="hex-icon"><img src="https://res.cloudinary.com/vvib7uec/image/upload/f_webp/q_auto:low/assets/images/hexes/boss/Azkarion_Sol.png"/></div><h2>Azkarion&#x27;Sol</h2></a></div>
<div><a class="flex" href="/bosses/Gervan"><div class="hex-icon"><img src="https://res.cloudinary.com/vvib7uec/image/upload/f_webp/q_auto:low/assets/images/hexes/unit/phantimal/Gervan.png"/></div><h2>Gervan</h2></a></div>"#;

    #[test]
    fn the_yaphalla_list_gives_names_and_full_quality_hexes() {
        let bosses = parse_yaphalla_bosses(YAPHALLA).unwrap();
        let names: Vec<&str> = bosses.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(
            names,
            ["King Croaker", "Glyphshade", "Azkarion'Sol", "Gervan"]
        );
        assert_eq!(
            bosses[1].hex_url,
            "https://res.cloudinary.com/vvib7uec/image/upload/assets/images/hexes/boss/Glyphshade.png"
        );
        assert_eq!(
            bosses[3].hex_url,
            "https://res.cloudinary.com/vvib7uec/image/upload/assets/images/hexes/unit/phantimal/Gervan.png"
        );
        assert!(parse_yaphalla_bosses("<html></html>").is_err());
    }

    #[test]
    fn yaphalla_adds_only_the_bosses_gacha_gg_lacks() {
        let gacha = vec![
            Boss {
                key: "king-croaker".into(),
                name: "King Croaker".into(),
                group: "Permanent bosses".into(),
                head: Some("comp/bosses/king-croaker.png".into()),
                source: GACHA.into(),
                ..Boss::default()
            },
            Boss {
                key: "azkarion-sol".into(),
                name: "Azkarion Sol".into(),
                group: "Permanent bosses".into(),
                ..Boss::default()
            },
        ];
        let yaphalla = parse_yaphalla_bosses(YAPHALLA).unwrap();
        let merged = merge_yaphalla(gacha.clone(), &yaphalla);
        let names: Vec<&str> = merged.iter().map(|b| b.name.as_str()).collect();
        // King Croaker and Azkarion'Sol (other punctuation) are known.
        assert_eq!(
            names,
            ["King Croaker", "Azkarion Sol", "Glyphshade", "Gervan"]
        );
        assert_eq!(merged[..2], gacha[..]);
        assert_eq!(
            merged[2],
            Boss {
                key: "glyphshade".into(),
                name: "Glyphshade".into(),
                group: OTHER_GROUP.into(),
                banner: None,
                head: Some("comp/bosses/glyphshade.png".into()),
                source: YAPHALLA_SOURCE.into(),
            }
        );
        // Merging again changes nothing.
        assert_eq!(merge_yaphalla(merged.clone(), &yaphalla), merged);
    }

    #[test]
    fn bosses_without_a_source_are_from_gacha_gg() {
        let boss: Boss = serde_json::from_str(r#"{"key":"novik","name":"Novik"}"#).unwrap();
        assert!(!boss.is_yaphalla());
        let boss = Boss {
            source: YAPHALLA_SOURCE.into(),
            ..boss
        };
        assert!(boss.is_yaphalla());
    }

    #[test]
    fn slugs_are_lowercase_words_joined_by_dashes() {
        assert_eq!(slug("King Croaker"), "king-croaker");
        assert_eq!(slug("  Smokey & Meerky "), "smokey-meerky");
    }
}
