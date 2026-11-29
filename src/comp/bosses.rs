//! Bosses from the gacha.gg Dream Realm page
//! (`https://www.gacha.gg/afk-journey/bosses`), used with written permission
//! of gacha.gg (2026-11-28), and the bosses gacha.gg lacks from the Yaphalla
//! boss list (`https://www.yaphalla.com/bosses`, the maintainer's explicit
//! exception, see THIRD_PARTY.md). Only the release build reads the pages
//! (`examples/fetch-bosses.rs`); the app reads the result,
//! `data/bosses.json`, and the pictures in `comp/bosses/` from its picture
//! package.
//!
//! Boss skills: gacha.gg lists them on the same page ("Skills on Hell",
//! used with written permission) and Yaphalla on each boss page (the
//! maintainer's explicit exception for its texts); gacha.gg wins where it
//! has skills.
//!
//! Self-contained (serde and serde_json only) so the example can include
//! this file.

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
    /// The boss's skills (Hell difficulty); empty where no source has any.
    /// Older app versions ignore the field.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<BossSkill>,
}

/// One skill of a boss.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BossSkill {
    /// "Ultimate", "Skill 2", ... (Yaphalla); empty for gacha.gg.
    pub slot: String,
    pub name: String,
    /// [`ACTIVE`], [`PASSIVE`] or [`ULTIMATE`].
    pub kind: String,
    pub cooldown_s: Option<f64>,
    pub initial_cooldown_s: Option<f64>,
    /// The full text; empty where the source has none.
    pub text: String,
    pub levels: Vec<BossSkillLevel>,
    /// "gacha.gg" or "yaphalla".
    pub source: String,
}

/// What a higher level of a boss skill reads like.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BossSkillLevel {
    pub level: u32,
    pub text: String,
}

pub const ACTIVE: &str = "active";
pub const PASSIVE: &str = "passive";
pub const ULTIMATE: &str = "ultimate";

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
            skills: Vec::new(),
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

/// The Hell skills of every current-season boss section of the gacha.gg
/// page, as (boss name, skills); a section without the list is left out.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_gacha_skills(html: &str) -> Vec<(String, Vec<BossSkill>)> {
    let mut found = Vec::new();
    for (_, section) in blocks(html, "<section", "</section>") {
        let Some(name) = between(section, "<h3", "</h3>").map(|h| clean_text(after_tag(h))) else {
            continue;
        };
        let Some(start) = section.find("Skills on Hell") else {
            continue;
        };
        let list = &section[start..];
        let list = &list[..list.find("</ul>").unwrap_or(list.len())];
        let mut skills = Vec::new();
        for (_, item) in blocks(list, "<li", "</li>") {
            let Some(head) = between(item, "font-bold", "</div>") else {
                continue;
            };
            let head = after_tag(head);
            let skill_name = clean_text(&head[..head.find("<span").unwrap_or(head.len())]);
            let meta = between(head, "<span", "</span>")
                .map(|span| clean_text(after_tag(span)))
                .unwrap_or_default();
            let text = between(item, "<p", "</p>")
                .map(|p| clean_text(after_tag(p)))
                .unwrap_or_default();
            if skill_name.is_empty() || has_cjk(&skill_name) {
                continue;
            }
            let cooldown_s = meta
                .split(',')
                .find(|part| part.contains("cooldown"))
                .and_then(|part| part.trim().split('s').next()?.trim().parse::<f64>().ok());
            let kind = if meta.starts_with("passive") {
                PASSIVE
            } else {
                ACTIVE
            };
            skills.push(BossSkill {
                slot: String::new(),
                name: skill_name,
                kind: kind.into(),
                cooldown_s,
                initial_cooldown_s: None,
                text: if has_cjk(&text) { String::new() } else { text },
                levels: Vec::new(),
                source: GACHA.into(),
            });
        }
        if !skills.is_empty() {
            found.push((name, skills));
        }
    }
    found
}

/// The skills on a Yaphalla boss page (`/bosses/<name>`). The page is a
/// Next.js page; the skills sit in its data as JSON (`"Skills":[…]`) with
/// the texts as templates (`{SArg0}`, `<ATK>{PlusRatio%}`), which are filled
/// in here from the skill's `Args`. The text is the full one (not the
/// short "Lite" one); a skill's levels use their own `Args`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_yaphalla_skills(html: &str) -> Result<Vec<BossSkill>, String> {
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "PascalCase")]
    struct Raw {
        display_slot: u32,
        display_name: String,
        description: Option<String>,
        args: std::collections::HashMap<String, f64>,
        #[serde(rename = "CD")]
        cd: f64,
        #[serde(rename = "InitCD")]
        init_cd: f64,
        levels: Vec<RawLevel>,
    }
    #[derive(Deserialize, Default)]
    #[serde(default, rename_all = "PascalCase")]
    struct RawLevel {
        description: Option<String>,
        args: Option<std::collections::HashMap<String, f64>>,
        display_level: u32,
    }

    let data = next_data(html);
    for (at, _) in data.match_indices("\"Skills\":[") {
        let mut de = serde_json::Deserializer::from_str(&data[at + 9..]);
        let Ok(raw) = <Vec<Option<Raw>>>::deserialize(&mut de) else {
            continue;
        };
        let mut skills = Vec::new();
        for raw in raw.into_iter().flatten() {
            let name = raw.display_name.trim().to_owned();
            if name.is_empty() || has_cjk(&name) {
                continue;
            }
            let base = raw.description.clone().unwrap_or_default();
            let text = render_template(&base, &raw.args);
            let levels = raw
                .levels
                .iter()
                .filter(|level| level.display_level > 0)
                .filter_map(|level| {
                    let mut args = raw.args.clone();
                    args.extend(level.args.clone().unwrap_or_default());
                    let template = level.description.as_deref().unwrap_or(&base);
                    let text = render_template(template, &args);
                    (!text.is_empty()).then_some(BossSkillLevel {
                        level: level.display_level,
                        text,
                    })
                })
                .collect();
            let ultimate = raw.display_slot == 1;
            let kind = if ultimate {
                ULTIMATE
            } else if raw.cd > 0.0 || raw.init_cd > 0.0 {
                ACTIVE
            } else {
                PASSIVE
            };
            skills.push(BossSkill {
                slot: if ultimate {
                    "Ultimate".into()
                } else {
                    format!("Skill {}", raw.display_slot)
                },
                name,
                kind: kind.into(),
                cooldown_s: (raw.cd > 0.0).then_some(raw.cd),
                initial_cooldown_s: (raw.init_cd > 0.0).then_some(raw.init_cd),
                text,
                levels,
                source: YAPHALLA_SOURCE.into(),
            });
        }
        if !skills.is_empty() {
            return Ok(skills);
        }
    }
    Err("no skills on the Yaphalla boss page".into())
}

/// The page data of a Next.js page: every `self.__next_f.push([1,"…"])`
/// string, decoded and joined.
fn next_data(html: &str) -> String {
    const OPEN: &str = "self.__next_f.push([1,\"";
    let bytes = html.as_bytes();
    let mut data = String::new();
    let mut from = 0;
    while let Some(at) = html[from..].find(OPEN).map(|i| i + from) {
        // The string literal starts at its opening quote.
        let start = at + OPEN.len() - 1;
        let mut end = start + 1;
        while end < bytes.len() && bytes[end] != b'"' {
            end += if bytes[end] == b'\\' { 2 } else { 1 };
        }
        if let Some(literal) = html.get(start..(end + 1).min(html.len())) {
            if let Ok(piece) = serde_json::from_str::<String>(literal) {
                data.push_str(&piece);
            }
        }
        from = end + 1;
    }
    data
}

/// A skill text with its template filled in: `{SArg0}` is the number,
/// `{SArg0%}` the number times 100 with `%`, `<ATK>` before it adds
/// " ATK", and `[tag]…[/]` markup is dropped. Text with Chinese characters
/// (translator notes in the source) becomes empty.
fn render_template(template: &str, args: &std::collections::HashMap<String, f64>) -> String {
    let mut out = String::new();
    let mut rest = template;
    let mut atk = false;
    while let Some(c) = rest.chars().next() {
        if let Some(tail) = rest.strip_prefix("<ATK>") {
            atk = true;
            rest = tail;
        } else if c == '{' && rest.contains('}') {
            let end = rest.find('}').unwrap_or(rest.len() - 1);
            let inner = &rest[1..end];
            let (key, percent) = inner
                .strip_suffix('%')
                .map_or((inner, false), |key| (key, true));
            if let Some(value) = args.get(key) {
                out.push_str(&number(if percent { value * 100.0 } else { *value }));
                if percent {
                    out.push('%');
                    if atk {
                        out.push_str(" ATK");
                    }
                }
            }
            atk = false;
            rest = &rest[end + 1..];
        } else if c == '[' {
            let markup = rest.find(']').filter(|end| {
                let tag = &rest[1..*end];
                let tag = tag.strip_prefix('/').unwrap_or(tag);
                tag.chars().all(|t| t.is_ascii_alphanumeric())
            });
            if let Some(end) = markup {
                rest = &rest[end + 1..];
            } else {
                out.push(c);
                rest = &rest[1..];
            }
        } else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    let text = out.trim().to_owned();
    if has_cjk(&text) {
        String::new()
    } else {
        text
    }
}

/// 150 → "150", 3.5 → "3.5" (at most two decimals).
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn has_cjk(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3000}'..='\u{9FFF}' | '\u{FF00}'..='\u{FFEF}'))
}

/// Gives every boss the skills of gacha.gg, or else Yaphalla's: `gacha` by
/// boss name, `yaphalla` by Yaphalla's name. Empty lists change nothing.
#[cfg_attr(not(test), allow(dead_code))]
pub fn attach_skills(
    bosses: &mut [Boss],
    gacha: &[(String, Vec<BossSkill>)],
    yaphalla: &[(String, Vec<BossSkill>)],
) {
    for boss in bosses {
        let find = |list: &[(String, Vec<BossSkill>)]| {
            list.iter()
                .find(|(name, skills)| same_boss(name, &boss.name) && !skills.is_empty())
                .map(|(_, skills)| skills.clone())
        };
        if let Some(skills) = find(gacha).or_else(|| find(yaphalla)) {
            boss.skills = skills;
        }
    }
}

/// Percent-encodes a boss name for a Yaphalla page address.
#[cfg_attr(not(test), allow(dead_code))]
pub fn url_name(name: &str) -> String {
    let mut out = String::new();
    for byte in name.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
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
                skills: Vec::new(),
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

    const GACHA_SKILLS: &str = include_str!("../../tests/fixtures/gacha-boss-skills.html");
    const YAPHALLA_PAGE: &str = include_str!("../../tests/fixtures/yaphalla-boss-page.html");

    #[test]
    fn gacha_gg_gives_the_hell_skills_of_a_boss() {
        let found = parse_gacha_skills(GACHA_SKILLS);
        // Snow Stomper has no list: left out.
        assert_eq!(found.len(), 1);
        let (name, skills) = &found[0];
        assert_eq!(name, "King Croaker");
        assert_eq!(skills.len(), 2);
        assert_eq!(skills[0].name, "Magic Bubble");
        assert_eq!(skills[0].kind, PASSIVE);
        assert_eq!(skills[0].cooldown_s, None);
        assert_eq!(skills[1].name, "Water Bomb");
        assert_eq!(skills[1].kind, ACTIVE);
        assert_eq!(skills[1].cooldown_s, Some(12.0));
        assert_eq!(
            skills[1].text,
            "Deals 220% ATK damage to King Croaker's foes."
        );
        assert_eq!(skills[1].source, GACHA);
    }

    #[test]
    fn yaphalla_pages_give_filled_in_skills() {
        let skills = parse_yaphalla_skills(YAPHALLA_PAGE).unwrap();
        let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
        // The skill with a Chinese name is dropped.
        assert_eq!(
            names,
            [
                "Fury Storm",
                "Thalassa's Dance",
                "Colossal Dread",
                "Energy Barrier"
            ]
        );
        assert_eq!(skills[0].slot, "Ultimate");
        assert_eq!(skills[0].kind, ULTIMATE);
        assert_eq!(
            skills[0].text,
            "Deals 150% ATK damage and stuns for 2s, shielded."
        );
        assert_eq!(skills[1].slot, "Skill 2");
        assert_eq!(skills[1].kind, PASSIVE);
        assert_eq!(skills[1].text, "After 90s she returns.");
        assert_eq!(
            skills[1].levels,
            [BossSkillLevel {
                level: 2,
                text: "After 25s she returns.".into()
            }]
        );
        assert_eq!(skills[2].kind, ACTIVE);
        assert_eq!(skills[2].cooldown_s, Some(12.0));
        assert_eq!(skills[2].initial_cooldown_s, Some(4.0));
        assert_eq!(skills[2].source, YAPHALLA_SOURCE);
        // A Chinese note: the name stays, the text is empty.
        assert_eq!(skills[3].text, "");
        assert!(parse_yaphalla_skills("<html></html>").is_err());
    }

    #[test]
    fn gacha_gg_skills_win_over_yaphalla() {
        let gacha = parse_gacha_skills(GACHA_SKILLS);
        let yaphalla = vec![
            (
                "King Croaker".to_owned(),
                parse_yaphalla_skills(YAPHALLA_PAGE).unwrap(),
            ),
            (
                "Thalassa".to_owned(),
                parse_yaphalla_skills(YAPHALLA_PAGE).unwrap(),
            ),
        ];
        let mut bosses = vec![
            Boss {
                name: "King Croaker".into(),
                ..Boss::default()
            },
            Boss {
                name: "Thalassa".into(),
                ..Boss::default()
            },
            Boss {
                name: "Skyclops".into(),
                ..Boss::default()
            },
        ];
        attach_skills(&mut bosses, &gacha, &yaphalla);
        assert_eq!(bosses[0].skills[0].source, GACHA);
        assert_eq!(bosses[1].skills[0].source, YAPHALLA_SOURCE);
        assert!(bosses[2].skills.is_empty());
    }

    #[test]
    fn old_files_without_skills_still_read_and_new_ones_stay_readable() {
        let boss: Boss = serde_json::from_str(r#"{"key":"novik","name":"Novik"}"#).unwrap();
        assert!(boss.skills.is_empty());
        // No empty list is written, so old readers see the old shape.
        assert!(!serde_json::to_string(&boss).unwrap().contains("skills"));
        let boss = Boss {
            skills: parse_gacha_skills(GACHA_SKILLS).remove(0).1,
            ..boss
        };
        let back: Boss = serde_json::from_str(&serde_json::to_string(&boss).unwrap()).unwrap();
        assert_eq!(back, boss);
    }

    #[test]
    fn boss_names_are_percent_encoded_for_addresses() {
        assert_eq!(url_name("King Croaker"), "King%20Croaker");
        assert_eq!(url_name("Azkarion'Sol"), "Azkarion%27Sol");
    }

    #[test]
    fn numbers_lose_trailing_zeros() {
        assert_eq!(number(150.0), "150");
        assert_eq!(number(3.5), "3.5");
        assert_eq!(number(1.15 * 100.0), "115");
    }
}
