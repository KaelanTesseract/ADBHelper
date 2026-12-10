//! Hero skills and base stats from gacha.gg hero pages
//! (`https://www.gacha.gg/afk-journey/characters/<slug>`), used with written
//! permission of gacha.gg. Only the release build reads the pages
//! (`examples/fetch-hero-skills.rs`); the app reads the result,
//! `data/hero-skills.json`, from its picture package.
//!
//! Self-contained (serde only) so the example can include this file.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file the release build writes and the app reads.
pub const FILE: &str = "data/hero-skills.json";

/// `data/hero-skills.json`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSkills {
    pub source: String,
    pub fetched: String,
    /// By our hero id (`assets/comp/yaphalla-hexes.json`).
    pub heroes: BTreeMap<String, WebHero>,
    /// Our hero ids without a gacha.gg page or without skills there.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebHero {
    pub skills: Vec<WebSkill>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_stats: Option<BaseStats>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSkill {
    /// "ult", "s1", "s2", "season", "focus", "enhance", "ex".
    pub slot: String,
    pub name: String,
    pub cooldown_s: Option<f64>,
    pub initial_cooldown_s: Option<f64>,
    pub energy: Option<u32>,
    /// "Unlocks at Level 11".
    pub unlock: Option<String>,
    pub text: String,
    pub levels: Vec<WebSkillLevel>,
    /// The icon: its gacha.gg address while the page is read, then its path
    /// in the picture package (`comp/skills/<name>.png`); `None` without one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// Where the picture package keeps the icon of page address `src`: its file
/// name without the hash, as `.png` (the bytes stay WebP; the app opens
/// pictures by their content). `None` for an odd address.
#[cfg_attr(not(test), allow(dead_code))]
pub fn icon_file(src: &str) -> Option<String> {
    let name = src.rsplit('/').next()?;
    let stem = name.split('.').next()?;
    let plain = !stem.is_empty()
        && stem
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    plain.then(|| format!("comp/skills/{stem}.png"))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WebSkillLevel {
    pub level: u32,
    /// "Unlocks at Level 51", "Season Level 101", "Hero Focus 2", "EX +5".
    pub unlock: Option<String>,
    pub text: String,
}

/// Base stats per ascension tier, before gear, charms and the EX weapon.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseStats {
    /// The hero level the stats are for (240).
    pub level: Option<u32>,
    pub tiers: Vec<TierStats>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TierStats {
    /// "Epic", "Legendary+", "Mythic", ...
    pub tier: String,
    /// "HP", "ATK", "Phys DEF", ... as the page names them.
    pub stats: BTreeMap<String, f64>,
}

/// Skills and base stats of one hero page.
#[cfg_attr(not(test), allow(dead_code))]
pub fn parse_hero_page(html: &str) -> Result<WebHero, String> {
    let root = parse_html(html);
    let mut skills: Vec<WebSkill> = Vec::new();
    root.walk(&mut |node| {
        if node.has_class("afk-j-skill") {
            if let Some(skill) = skill_of(node) {
                if !skills.iter().any(|s| s.slot == skill.slot) {
                    skills.push(skill);
                }
            }
        }
    });
    if let Some(ex) = exclusive_skill(&root) {
        skills.push(ex);
    }
    if skills.is_empty() {
        return Err("no skills on the page".into());
    }
    Ok(WebHero {
        skills,
        base_stats: base_stats(&root),
    })
}

/// The hero slugs linked from the character list page, sorted, each once.
#[cfg_attr(not(test), allow(dead_code))]
pub fn list_slugs(html: &str) -> Vec<String> {
    const PREFIX: &str = "href=\"/afk-journey/characters/";
    let mut slugs: Vec<String> = html
        .match_indices(PREFIX)
        .filter_map(|(at, _)| {
            let rest = &html[at + PREFIX.len()..];
            let slug = &rest[..rest.find('"')?];
            let plain = !slug.is_empty()
                && slug
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            plain.then(|| slug.to_owned())
        })
        .collect();
    slugs.sort();
    slugs.dedup();
    slugs
}

/// The gacha.gg slug of our hero id ("elijah-&-lailah" -> "elijah-lailah",
/// "smokey-and-meerky" -> "smokey-meerky", "natsu-dragneel" -> "natsu"),
/// when it is among `slugs`.
#[cfg_attr(not(test), allow(dead_code))]
pub fn gacha_slug(id: &str, slugs: &[String]) -> Option<String> {
    let words: Vec<String> = id
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(str::to_ascii_lowercase)
        .filter(|word| !word.is_empty() && word != "and")
        .collect();
    let joined = words.join("-");
    let known = |slug: &str| slugs.iter().any(|s| s == slug);
    if known(&joined) {
        return Some(joined);
    }
    // gacha.gg uses the first name only for some crossover heroes.
    if words.len() > 1 && known(&words[0]) {
        return Some(words[0].clone());
    }
    let compact: String = words.concat();
    slugs
        .iter()
        .find(|slug| slug.replace('-', "") == compact)
        .cloned()
}

fn slot_of(tag: &str) -> String {
    match tag.trim().to_ascii_lowercase().as_str() {
        "ultimate" => "ult".into(),
        "skill i" => "s1".into(),
        "skill ii" => "s2".into(),
        "skill iii" => "s3".into(),
        "season skill" => "season".into(),
        "hero focus" => "focus".into(),
        "enhance force" => "enhance".into(),
        "ex skill" | "exclusive skill" => "ex".into(),
        other => other.replace(' ', "-"),
    }
}

fn skill_of(node: &Node) -> Option<WebSkill> {
    let tag = node.find(&|n| n.has_class("afk-j-chip-tag"))?.text();
    let name_node = node.find(&|n| n.has_class("afk-j-skill-name"))?;
    let mut skill = WebSkill {
        slot: slot_of(&tag),
        name: name_node.text_without(&|n| n.has_class("afk-j-skill-lv")),
        text: node
            .find(&|n| n.has_class("afk-j-skill-text"))
            .map(Node::text)
            .unwrap_or_default(),
        icon: node
            .find(&|n| n.has_class("afk-j-skill-head"))
            .and_then(|head| head.find(&|n| n.tag == "img"))
            .and_then(|img| img.attr("src"))
            .filter(|src| !src.trim().is_empty())
            .map(str::to_owned),
        ..WebSkill::default()
    };
    let mut chips = Vec::new();
    node.walk(&mut |n| {
        if n.has_class("afk-j-chip") && !n.has_class("afk-j-chip-tag") {
            chips.push(n.text());
        }
    });
    for chip in chips {
        let lower = chip.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("initial cooldown") {
            skill.initial_cooldown_s = seconds(rest);
        } else if let Some(rest) = lower.strip_prefix("cooldown") {
            skill.cooldown_s = seconds(rest);
        } else if let Some(rest) = lower.strip_suffix("energy") {
            skill.energy = rest.trim().replace(',', "").parse().ok();
        } else if lower.starts_with("level ") {
            skill.unlock = Some(format!("Unlocks at {chip}"));
        } else if lower.starts_with("unlocks at") {
            skill.unlock = Some(chip);
        }
    }
    if let Some(levels) = node.find(&|n| n.has_class("afk-j-skill-levels")) {
        for p in levels.children.iter().filter(|n| n.tag == "p") {
            if let Some(level) = level_of(p) {
                skill.levels.push(level);
            }
        }
    }
    Some(skill)
}

/// "Level 2: text (Unlocks at Level 51)".
fn level_of(p: &Node) -> Option<WebSkillLevel> {
    let unlock = p
        .find(&|n| n.has_class("afk-j-skill-unlock"))
        .map(|n| {
            n.text()
                .trim_start_matches('(')
                .trim_end_matches(')')
                .trim()
                .to_owned()
        })
        .filter(|u| !u.is_empty());
    let all = p.text_without(&|n| n.has_class("afk-j-skill-unlock"));
    let rest = all.strip_prefix("Level")?.trim_start();
    let (number, text) = rest.split_once(':')?;
    Some(WebSkillLevel {
        level: number.trim().parse().ok()?,
        unlock,
        text: text.trim().to_owned(),
    })
}

/// "12s", " 4.5 s" -> seconds.
fn seconds(text: &str) -> Option<f64> {
    text.trim().trim_end_matches('s').trim().parse().ok()
}

/// The skill of the Exclusive weapon section: its name from "…, skill
/// <name>, up to EX +29", its text, and one level per "EX +N" row.
fn exclusive_skill(root: &Node) -> Option<WebSkill> {
    let sheet = root.sibling_after(&|n| n.tag == "h2" && n.attr("id") == Some("exclusive"))?;
    let card = sheet.find(&|n| n.has_class("card"))?;
    // The smallest element that says ", skill <name>" is the subtitle line.
    let mut subtitle: Option<String> = None;
    card.walk(&mut |n| {
        if n.tag == "div" {
            let text = n.text();
            if text.contains(", skill ") && subtitle.as_ref().is_none_or(|s| text.len() < s.len()) {
                subtitle = Some(text);
            }
        }
    });
    let subtitle = subtitle?;
    let (_, after) = subtitle.split_once(", skill ")?;
    let name = after
        .split(", up to")
        .next()
        .unwrap_or(after)
        .trim()
        .to_owned();
    if name.is_empty() {
        return None;
    }
    let text = card
        .find(&|n| n.tag == "p")
        .map(Node::text)
        .unwrap_or_default();
    let mut levels = Vec::new();
    if let Some(list) = card.find(&|n| n.tag == "ul") {
        for li in list.children.iter().filter(|n| n.tag == "li") {
            let spans: Vec<&Node> = li.children.iter().filter(|n| n.tag == "span").collect();
            let [label, line, ..] = spans[..] else {
                continue;
            };
            let label = label.text();
            let Some(level) = label
                .strip_prefix("EX +")
                .and_then(|n| n.trim().parse().ok())
            else {
                continue;
            };
            levels.push(WebSkillLevel {
                level,
                unlock: Some(label),
                text: line.text(),
            });
        }
    }
    Some(WebSkill {
        slot: "ex".into(),
        name,
        text,
        levels,
        ..WebSkill::default()
    })
}

/// The "Stats by ascension" table, when the page has one.
fn base_stats(root: &Node) -> Option<BaseStats> {
    let heading = root.find(&|n| n.tag == "h3" && n.text() == "Stats by ascension")?;
    let section = root.parent_of(heading)?;
    let level = section
        .find(&|n| n.tag == "p")
        .map(Node::text)
        .and_then(|text| {
            let (_, after) = text.split_once("at level ")?;
            after
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        });
    let list = section.find(&|n| n.tag == "ul")?;
    let header = section.find(&|n| {
        n.tag == "div"
            && n.children.iter().filter(|c| c.tag == "span").count() > 1
            && n.children.iter().all(|c| c.tag == "span")
    })?;
    let names: Vec<String> = header.children.iter().map(Node::text).collect();
    let mut tiers = Vec::new();
    for li in list.children.iter().filter(|n| n.tag == "li") {
        let cells: Vec<&Node> = li.children.iter().filter(|n| n.tag == "span").collect();
        let Some((first, rest)) = cells.split_first() else {
            continue;
        };
        let mut stats = BTreeMap::new();
        for (name, cell) in names.iter().skip(1).zip(rest) {
            let value = cell.text_without(&|n| n.tag == "span" && n.has_class("text-muted"));
            if let Ok(number) = value.replace(',', "").trim_end_matches('%').parse::<f64>() {
                stats.insert(name.clone(), number);
            }
        }
        tiers.push(TierStats {
            tier: first.text(),
            stats,
        });
    }
    (!tiers.is_empty()).then_some(BaseStats { level, tiers })
}

// ---- A small HTML tree, enough for server-rendered pages ----

#[derive(Debug, Default)]
struct Node {
    /// Lower-case tag name; empty for text and for the root.
    tag: String,
    attrs: Vec<(String, String)>,
    /// Decoded text of a text node.
    content: String,
    children: Vec<Node>,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn has_class(&self, class: &str) -> bool {
        self.attr("class")
            .is_some_and(|classes| classes.split_whitespace().any(|c| c == class))
    }

    fn walk<'a>(&'a self, visit: &mut impl FnMut(&'a Node)) {
        visit(self);
        for child in &self.children {
            child.walk(visit);
        }
    }

    /// The first node, depth first, that matches.
    fn find(&self, matches: &dyn Fn(&Node) -> bool) -> Option<&Node> {
        if matches(self) {
            return Some(self);
        }
        self.children.iter().find_map(|child| child.find(matches))
    }

    fn parent_of(&self, target: &Node) -> Option<&Node> {
        if self.children.iter().any(|c| std::ptr::eq(c, target)) {
            return Some(self);
        }
        self.children.iter().find_map(|c| c.parent_of(target))
    }

    /// The element right after the first element that matches, among its
    /// siblings.
    fn sibling_after(&self, matches: &dyn Fn(&Node) -> bool) -> Option<&Node> {
        let elements: Vec<&Node> = self.children.iter().filter(|c| !c.tag.is_empty()).collect();
        if let Some(at) = elements.iter().position(|c| matches(c)) {
            return elements.get(at + 1).copied();
        }
        self.children.iter().find_map(|c| c.sibling_after(matches))
    }

    /// The text with whitespace collapsed.
    fn text(&self) -> String {
        self.text_without(&|_| false)
    }

    fn text_without(&self, skip: &dyn Fn(&Node) -> bool) -> String {
        let mut out = String::new();
        self.collect_text(skip, &mut out);
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn collect_text(&self, skip: &dyn Fn(&Node) -> bool, out: &mut String) {
        if skip(self) {
            return;
        }
        out.push_str(&self.content);
        for child in &self.children {
            child.collect_text(skip, out);
        }
    }
}

const VOID: [&str; 14] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

fn parse_html(html: &str) -> Node {
    let mut stack: Vec<Node> = vec![Node::default()];
    let mut rest = html;
    while !rest.is_empty() {
        let Some(at) = rest.find('<') else {
            push_text(&mut stack, rest);
            break;
        };
        push_text(&mut stack, &rest[..at]);
        rest = &rest[at..];
        if let Some(after) = rest.strip_prefix("<!--") {
            rest = after.find("-->").map_or("", |end| &after[end + 3..]);
        } else if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
        } else if let Some(after) = rest.strip_prefix("</") {
            let end = after.find('>').unwrap_or(after.len());
            let name = after[..end].trim().to_ascii_lowercase();
            rest = after.get(end + 1..).unwrap_or("");
            close(&mut stack, &name);
        } else {
            let Some((node, self_closing, after)) = open_tag(&rest[1..]) else {
                push_text(&mut stack, "<");
                rest = &rest[1..];
                continue;
            };
            rest = after;
            let raw = matches!(node.tag.as_str(), "script" | "style");
            if raw {
                // Their content is not markup; skip it whole.
                let closing = format!("</{}", node.tag);
                let end = find_ignore_case(rest, &closing).unwrap_or(rest.len());
                rest = &rest[end..];
                rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
                append(&mut stack, node);
            } else if self_closing || VOID.contains(&node.tag.as_str()) {
                append(&mut stack, node);
            } else {
                stack.push(node);
            }
        }
    }
    while stack.len() > 1 {
        let node = stack.pop().expect("more than one");
        append(&mut stack, node);
    }
    stack.pop().unwrap_or_default()
}

fn find_ignore_case(haystack: &str, needle: &str) -> Option<usize> {
    haystack
        .to_ascii_lowercase()
        .find(&needle.to_ascii_lowercase())
}

fn append(stack: &mut [Node], node: Node) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    }
}

fn push_text(stack: &mut [Node], raw: &str) {
    if !raw.is_empty() {
        append(
            stack,
            Node {
                content: decode_entities(raw),
                ..Node::default()
            },
        );
    }
}

/// Closes the open element `name` and every element opened inside it; a
/// closing tag without an open element is ignored.
fn close(stack: &mut Vec<Node>, name: &str) {
    let Some(at) = stack.iter().rposition(|n| n.tag == name) else {
        return;
    };
    if at == 0 {
        return;
    }
    while stack.len() > at {
        let node = stack.pop().expect("open element");
        append(stack, node);
    }
}

/// Parses `name attr="value" ...>` after a `<`; returns the element, whether
/// it closed itself, and the text after the tag.
fn open_tag(text: &str) -> Option<(Node, bool, &str)> {
    let name_end = text
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(text.len());
    let tag = text[..name_end].to_ascii_lowercase();
    if tag.is_empty() || !tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return None;
    }
    let mut node = Node {
        tag,
        ..Node::default()
    };
    let mut rest = &text[name_end..];
    loop {
        rest = rest.trim_start();
        if let Some(after) = rest.strip_prefix("/>") {
            return Some((node, true, after));
        }
        if let Some(after) = rest.strip_prefix('>') {
            return Some((node, false, after));
        }
        if let Some(after) = rest.strip_prefix('/') {
            rest = after;
            continue;
        }
        if rest.is_empty() {
            return Some((node, false, rest));
        }
        let key_end = rest
            .find(|c: char| c.is_whitespace() || c == '=' || c == '>' || c == '/')
            .unwrap_or(rest.len());
        let key = rest[..key_end].to_ascii_lowercase();
        rest = rest[key_end..].trim_start();
        let mut value = String::new();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| *c == '"' || *c == '\'');
            if let Some(quote) = quote {
                let inner = &after[1..];
                let end = inner.find(quote).unwrap_or(inner.len());
                value = decode_entities(&inner[..end]);
                rest = inner.get(end + 1..).unwrap_or("");
            } else {
                let end = after
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(after.len());
                value = decode_entities(&after[..end]);
                rest = &after[end..];
            }
        }
        if key.is_empty() {
            // Not an attribute; skip one character to make progress.
            rest = rest.get(1..).unwrap_or("");
        } else {
            node.attrs.push((key, value));
        }
    }
}

fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|end| *end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => name
                    .strip_prefix("#x")
                    .or_else(|| name.strip_prefix("#X"))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                    .and_then(char::from_u32),
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, len)) => {
                out.push(c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = include_str!("../../../tests/fixtures/gacha-hero-page.html");

    fn skill<'a>(hero: &'a WebHero, slot: &str) -> &'a WebSkill {
        hero.skills
            .iter()
            .find(|s| s.slot == slot)
            .unwrap_or_else(|| panic!("no {slot} in {:?}", hero.skills))
    }

    #[test]
    fn a_hero_page_gives_every_skill_with_its_levels() {
        let hero = parse_hero_page(PAGE).unwrap();
        let slots: Vec<&str> = hero.skills.iter().map(|s| s.slot.as_str()).collect();
        assert_eq!(slots, ["ult", "s1", "season", "focus", "enhance", "ex"]);

        let ult = skill(&hero, "ult");
        assert_eq!(ult.name, "Star Lance");
        assert_eq!(ult.energy, Some(1000));
        assert_eq!(ult.cooldown_s, None);
        assert_eq!(
            ult.text,
            "Throws a lance, dealing 200% ATK damage to the target's row."
        );
        assert_eq!(ult.levels.len(), 2);
        assert_eq!(ult.levels[0].level, 2);
        assert_eq!(ult.levels[0].unlock.as_deref(), Some("Unlocks at Level 51"));
        assert_eq!(ult.levels[0].text, "Increases damage to 220% ATK.");
        assert_eq!(ult.levels[1].text, "Also stuns for 1s & more.");

        let s1 = skill(&hero, "s1");
        assert_eq!(s1.name, "Quick Step");
        assert_eq!(s1.cooldown_s, Some(12.0));
        assert_eq!(s1.initial_cooldown_s, Some(4.5));
        assert_eq!(s1.unlock.as_deref(), Some("Unlocks at Level 11"));
        assert_eq!(s1.levels[0].unlock.as_deref(), Some("Unlocks at Level 71"));

        let season = skill(&hero, "season");
        assert_eq!(season.levels[0].unlock.as_deref(), Some("Season Level 101"));
        assert_eq!(skill(&hero, "focus").levels[0].text, "Gains 15 Haste.");
        assert!(skill(&hero, "enhance").levels.is_empty());

        let ex = skill(&hero, "ex");
        assert_eq!(ex.name, "Steady Aim");
        assert_eq!(ex.text, "Quick Step hits one more enemy.");
        assert_eq!(ex.levels.len(), 2);
        assert_eq!(ex.levels[1].level, 10);
        assert_eq!(ex.levels[1].unlock.as_deref(), Some("EX +10"));
        assert_eq!(ex.levels[1].text, "Hits three more enemies.");
    }

    #[test]
    fn base_stats_come_per_ascension_tier() {
        let stats = parse_hero_page(PAGE).unwrap().base_stats.unwrap();
        assert_eq!(stats.level, Some(240));
        assert_eq!(stats.tiers.len(), 2);
        assert_eq!(stats.tiers[1].tier, "Mythic+");
        assert_eq!(stats.tiers[1].stats["HP"], 900_100.0);
        assert_eq!(stats.tiers[0].stats["ATK"], 45_783.0);
    }

    #[test]
    fn a_page_without_skills_is_an_error() {
        assert!(parse_hero_page("<html><body><p>Not found</p></body></html>").is_err());
    }

    #[test]
    fn special_names_find_their_gacha_slug() {
        let list = r#"<a href="/afk-journey/characters/lily-may">x</a>
            <a href="/afk-journey/characters/smokey-meerky">x</a>
            <a href="/afk-journey/characters/elijah-lailah">x</a>
            <a href="/afk-journey/characters/natsu">x</a>
            <a href="/afk-journey/characters/taichi-agumon">x</a>
            <a href="/afk-journey/characters/granny-dahnie">x</a>
            <a href="/afk-journey/characters/sherlock-holmes">x</a>
            <a href="/afk-journey/characters/lucy">x</a>
            <a href="/afk-journey/characters/atalanta">x</a>
            <a href="/afk-journey/characters/atalanta">again</a>
            <a href="/afk-journey/characters">all</a>"#;
        let slugs = list_slugs(list);
        assert_eq!(slugs.len(), 9);
        for (id, slug) in [
            ("lily-may", "lily-may"),
            ("smokey-and-meerky", "smokey-meerky"),
            ("elijah-&-lailah", "elijah-lailah"),
            ("natsu-dragneel", "natsu"),
            ("taichi-&-agumon", "taichi-agumon"),
            ("granny-dahnie", "granny-dahnie"),
            ("sherlock-holmes", "sherlock-holmes"),
            ("lucy-heartfilia", "lucy"),
            ("atalanta", "atalanta"),
        ] {
            assert_eq!(gacha_slug(id, &slugs).as_deref(), Some(slug), "{id}");
        }
        assert_eq!(gacha_slug("nobody", &slugs), None);
    }

    #[test]
    fn a_skill_brings_its_icon_address() {
        let hero = parse_hero_page(PAGE).unwrap();
        assert_eq!(
            skill(&hero, "ult").icon.as_deref(),
            Some("/img/afk-journey/dm/skills/icon_skill_hero_vampire.89c02897.webp")
        );
        assert_eq!(skill(&hero, "s1").icon, None);
    }

    #[test]
    fn an_icon_is_stored_by_its_name_without_the_hash() {
        assert_eq!(
            icon_file("/img/afk-journey/dm/skills/icon_skill_hero_vampire.89c02897.webp")
                .as_deref(),
            Some("comp/skills/icon_skill_hero_vampire.png")
        );
        assert_eq!(
            icon_file("/img/skills/icon_skill_common_cleanse.webp").as_deref(),
            Some("comp/skills/icon_skill_common_cleanse.png")
        );
        assert_eq!(icon_file("/img/skills/.webp"), None);
        assert_eq!(icon_file("/img/skills/a b.webp"), None);
        assert_eq!(icon_file(""), None);
    }

    #[test]
    fn the_skill_file_round_trips() {
        let mut file = WebSkills {
            source: "gacha.gg".into(),
            fetched: "2026-11-28".into(),
            ..WebSkills::default()
        };
        file.heroes
            .insert("testa".into(), parse_hero_page(PAGE).unwrap());
        let json = serde_json::to_string(&file).unwrap();
        let back: WebSkills = serde_json::from_str(&json).unwrap();
        assert_eq!(back, file);
    }
}
