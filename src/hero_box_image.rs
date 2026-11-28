//! The Hero Box picture for Discord: a panel per faction with its symbol,
//! and in it every scanned hero sorted by ascension, with portrait,
//! ascension badge, name and EX weapon level.

use crate::text_raster::{draw_sword, draw_text, text_width};
use image::{imageops, Rgba, RgbaImage};
use std::collections::BTreeMap;

pub const COLUMNS: u32 = 15;
pub const TILE: u32 = 128;
/// Portraits are about 1.4 times as tall as wide (180×248).
pub const TILE_HEIGHT: u32 = 176;
/// Name and EX weapon level under each portrait, with room for a second
/// line of a long name.
pub const LABEL: u32 = 40;
pub const GAP: u32 = 10;
pub const MARGIN: u32 = 24;
/// Title line at the top of the picture.
const TITLE: u32 = 64;
/// Inner padding of a faction panel, its header and the space between panels.
const PAD: u32 = 16;
const PANEL_HEADER: u32 = 60;
const PANEL_GAP: u32 = 20;
const ICON: u32 = 44;
const PANEL_RADIUS: f32 = 12.0;
const TILE_RADIUS: f32 = 8.0;
/// Distance between the two label lines.
pub(crate) const LINE: f32 = 17.0;
pub(crate) const BACKGROUND: Rgba<u8> = Rgba([17, 19, 23, 255]);
pub(crate) const PANEL: Rgba<u8> = Rgba([29, 32, 39, 255]);
pub(crate) const PLACEHOLDER: Rgba<u8> = Rgba([58, 62, 70, 255]);
pub const FRAME_COLOR: Rgba<u8> = Rgba([92, 98, 112, 255]);
pub(crate) const BADGE: Rgba<u8> = Rgba([0, 0, 0, 175]);
pub(crate) const GOLD: Rgba<u8> = Rgba([226, 186, 74, 255]);
pub(crate) const LIGHT: Rgba<u8> = Rgba([228, 230, 235, 255]);
pub(crate) const MUTED: Rgba<u8> = Rgba([140, 146, 158, 255]);
pub(crate) const BLADE: Rgba<u8> = Rgba([215, 222, 235, 255]);
pub(crate) const GRIP: Rgba<u8> = Rgba([196, 140, 70, 255]);
pub(crate) const TEXT_SIZE: f32 = 14.0;

/// One hero on the picture.
pub struct BoxHero {
    pub name: String,
    pub portrait: Option<RgbaImage>,
    /// Supreme+ or higher; the ascension badge is gold then.
    pub supreme_plus: bool,
    /// Ascension such as "S+", "P3", "M+".
    pub badge: Option<&'static str>,
    /// EX weapon level ("+25").
    pub ex_level: Option<u32>,
    /// Faction ("Lightbearer"); every faction has its own panel.
    pub faction: String,
}

/// Puts `color` over the pixel with `coverage` (0–1) times its alpha.
pub(crate) fn blend(image: &mut RgbaImage, x: u32, y: u32, color: Rgba<u8>, coverage: f32) {
    if x >= image.width() || y >= image.height() {
        return;
    }
    let alpha = f32::from(color.0[3]) / 255.0 * coverage.clamp(0.0, 1.0);
    if alpha <= 0.0 {
        return;
    }
    let pixel = image.get_pixel_mut(x, y);
    for channel in 0..3 {
        let below = f32::from(pixel.0[channel]);
        pixel.0[channel] = (below + (f32::from(color.0[channel]) - below) * alpha).round() as u8;
    }
    pixel.0[3] = 255;
}

/// How much of the pixel at (`px`, `py`) lies inside the rounded rectangle,
/// with smooth edges.
pub(crate) fn rounded_coverage(
    px: u32,
    py: u32,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    radius: f32,
) -> f32 {
    let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
    let (left, top) = (x as f32, y as f32);
    let (right, bottom) = (left + width as f32, top + height as f32);
    let nearest_x = cx.clamp(left + radius, right - radius);
    let nearest_y = cy.clamp(top + radius, bottom - radius);
    let distance = ((cx - nearest_x).powi(2) + (cy - nearest_y).powi(2)).sqrt() - radius;
    (0.5 - distance).clamp(0.0, 1.0)
}

/// A rounded rectangle in `color`, blended over what is there.
pub(crate) fn rounded_rect(
    image: &mut RgbaImage,
    (x, y, width, height): (u32, u32, u32, u32),
    radius: f32,
    color: Rgba<u8>,
) {
    for py in y..(y + height).min(image.height()) {
        for px in x..(x + width).min(image.width()) {
            let coverage = rounded_coverage(px, py, x, y, width, height, radius);
            blend(image, px, py, color, coverage);
        }
    }
}

/// `picture` scaled into the rectangle with rounded corners.
pub(crate) fn rounded_picture(
    image: &mut RgbaImage,
    picture: &RgbaImage,
    (x, y, width, height): (u32, u32, u32, u32),
    radius: f32,
) {
    let scaled = imageops::resize(picture, width, height, imageops::FilterType::Triangle);
    for (dx, dy, pixel) in scaled.enumerate_pixels() {
        let coverage = rounded_coverage(x + dx, y + dy, x, y, width, height, radius);
        blend(image, x + dx, y + dy, *pixel, coverage);
    }
}

/// `text` shortened with "…" until `width` of it fits `room`.
fn shortened(text: &str, room: f32, width: &impl Fn(&str) -> f32) -> String {
    if width(text) <= room {
        return text.to_owned();
    }
    let mut text: String = text.to_owned();
    while !text.is_empty() {
        text.pop();
        let candidate = format!("{}…", text.trim_end());
        if width(&candidate) <= room {
            return candidate;
        }
    }
    String::new()
}

/// A hero's name on one line between ascension and EX level, or, when it is
/// too long, its first words there and the rest on a second line below
/// ("Natsu" / "Dragneel"). Only a single word too long for its line is
/// shortened with "…".
pub fn name_lines(
    name: &str,
    first_room: f32,
    second_room: f32,
    width: impl Fn(&str) -> f32,
) -> (String, Option<String>) {
    if width(name) <= first_room {
        return (name.to_owned(), None);
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    let split = (1..words.len())
        .rev()
        .find(|&count| width(&words[..count].join(" ")) <= first_room)
        .unwrap_or(1);
    if words.len() < 2 {
        return (shortened(name, first_room, &width), None);
    }
    (
        shortened(&words[..split].join(" "), first_room, &width),
        Some(shortened(&words[split..].join(" "), second_room, &width)),
    )
}

/// Ascensions from the highest down, as (badge, how it is written).
const ASCENSIONS: [&str; 12] = [
    "P4", "P3", "P2", "P1", "S+", "S", "M+", "M", "L+", "L", "E+", "E",
];

/// Place of an ascension in `ASCENSIONS`; unknown ones come last.
fn ascension_rank(badge: Option<&str>) -> usize {
    badge
        .and_then(|badge| ASCENSIONS.iter().position(|known| *known == badge))
        .unwrap_or(ASCENSIONS.len())
}

/// Factions in the game's order; others follow by name.
const FACTIONS: [&str; 7] = [
    "Lightbearer",
    "Mauler",
    "Wilder",
    "Graveborn",
    "Celestial",
    "Hypogean",
    "Dimensional",
];

/// Colour of a faction, `None` for an unknown faction.
pub(crate) fn known_faction_color(faction: &str) -> Option<Rgba<u8>> {
    Some(match faction {
        "Lightbearer" => Rgba([236, 200, 96, 255]),
        "Mauler" => Rgba([232, 128, 80, 255]),
        "Wilder" => Rgba([126, 206, 108, 255]),
        "Graveborn" => Rgba([176, 196, 110, 255]),
        "Celestial" => Rgba([150, 210, 245, 255]),
        "Hypogean" => Rgba([196, 120, 230, 255]),
        "Dimensional" => Rgba([120, 150, 240, 255]),
        _ => return None,
    })
}

/// Colour of a faction's name.
pub(crate) fn faction_color(faction: &str) -> Rgba<u8> {
    known_faction_color(faction).unwrap_or(MUTED)
}

/// The heroes by faction in the game's order, each faction sorted by
/// ascension, highest first, and then in the given order.
fn by_faction(heroes: &[BoxHero]) -> Vec<(String, Vec<&BoxHero>)> {
    let rank = |faction: &str| {
        FACTIONS
            .iter()
            .position(|known| *known == faction)
            .unwrap_or(FACTIONS.len())
    };
    let mut factions: Vec<&str> = heroes.iter().map(|hero| hero.faction.as_str()).collect();
    factions.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| a.cmp(b)));
    factions.dedup();
    factions
        .into_iter()
        .map(|faction| {
            let mut members: Vec<&BoxHero> = heroes
                .iter()
                .filter(|hero| hero.faction == faction)
                .collect();
            members.sort_by_key(|hero| ascension_rank(hero.badge));
            let name = if faction.is_empty() { "Other" } else { faction };
            (name.to_owned(), members)
        })
        .collect()
}

/// "P4 8 · P3 6 · S+ 9": how many heroes of a faction have each ascension.
fn ascension_summary(members: &[&BoxHero]) -> String {
    let mut parts: Vec<String> = ASCENSIONS
        .iter()
        .filter_map(|badge| {
            let count = members
                .iter()
                .filter(|hero| hero.badge == Some(*badge))
                .count();
            (count > 0).then(|| format!("{badge} {count}"))
        })
        .collect();
    let other = members
        .iter()
        .filter(|hero| ascension_rank(hero.badge) == ASCENSIONS.len())
        .count();
    if other > 0 {
        parts.push(format!("? {other}"));
    }
    parts.join("  ·  ")
}

/// Height of the rows of `count` heroes.
fn rows_height(count: usize) -> u32 {
    let rows = (count as u32).div_ceil(COLUMNS).max(1);
    rows * (TILE_HEIGHT + LABEL) + (rows - 1) * GAP
}

/// Height of a faction panel with `count` heroes.
fn panel_height(count: usize) -> u32 {
    PAD + PANEL_HEADER + rows_height(count) + PAD
}

/// One hero: portrait (or a grey tile) with rounded corners in a uniform
/// frame, the ascension badge in its corner, and name and EX weapon level
/// below, with the rest of a long name on a second line.
pub(crate) fn draw_hero(image: &mut RgbaImage, hero: &BoxHero, x: u32, y: u32) {
    rounded_rect(image, (x, y, TILE, TILE_HEIGHT), TILE_RADIUS, FRAME_COLOR);
    let inner = (x + 2, y + 2, TILE - 4, TILE_HEIGHT - 4);
    match &hero.portrait {
        Some(portrait) => {
            rounded_rect(image, inner, TILE_RADIUS - 2.0, PLACEHOLDER);
            rounded_picture(image, portrait, inner, TILE_RADIUS - 2.0);
        }
        None => rounded_rect(image, inner, TILE_RADIUS - 2.0, PLACEHOLDER),
    }
    if let Some(badge) = hero.badge {
        let width = text_width(badge, TEXT_SIZE).ceil() as u32 + 14;
        rounded_rect(image, (x + 6, y + 6, width, 22), 11.0, BADGE);
        let color = if hero.supreme_plus { GOLD } else { LIGHT };
        draw_text(
            image,
            (x + 13) as f32,
            (y + 22) as f32,
            TEXT_SIZE,
            badge,
            color,
        );
    }
    draw_label(
        image,
        &hero.name,
        hero.ex_level,
        (x as f32, TILE as f32),
        (y + TILE_HEIGHT + 18) as f32,
    );
}

/// Name and EX weapon level on one line under a picture that starts at
/// `left` and is `width` wide, with the rest of a long name below.
pub(crate) fn draw_label(
    image: &mut RgbaImage,
    name: &str,
    ex_level: Option<u32>,
    (left, width): (f32, f32),
    baseline: f32,
) {
    let mut right = left + width;
    if let Some(level) = ex_level.filter(|&level| level > 0) {
        let text = format!("+{level}");
        right -= text_width(&text, TEXT_SIZE);
        draw_text(image, right, baseline, TEXT_SIZE, &text, LIGHT);
        right -= 14.0;
        draw_sword(image, right, baseline + 1.0, 13.0, BLADE, GRIP);
        right -= 3.0;
    }
    let (first, second) = name_lines(name, (right - left).max(0.0), width, |text| {
        text_width(text, TEXT_SIZE)
    });
    let name_x = left + ((right - left) - text_width(&first, TEXT_SIZE)).max(0.0) / 2.0;
    draw_text(image, name_x, baseline, TEXT_SIZE, &first, LIGHT);
    if let Some(second) = second {
        let second_x = left + (width - text_width(&second, TEXT_SIZE)).max(0.0) / 2.0;
        draw_text(image, second_x, baseline + LINE, TEXT_SIZE, &second, LIGHT);
    }
}

/// The picture: a title line, then a panel per faction (in the game's
/// order) with its symbol from `icons` (faction name → picture), its name
/// and how many heroes have each ascension, and the heroes sorted by
/// ascension in rows of up to `COLUMNS`. A `player` name stands at the top.
pub fn compose(heroes: &[BoxHero], icons: &BTreeMap<String, RgbaImage>, player: &str) -> RgbaImage {
    let player = player.trim();
    let (title, count) = if player.is_empty() {
        ("Hero Box", format!("{} heroes", heroes.len()))
    } else {
        (player, format!("Hero Box  ·  {} heroes", heroes.len()))
    };
    let panels = by_faction(heroes);
    let columns = panels
        .iter()
        .map(|(_, members)| members.len() as u32)
        .max()
        .unwrap_or(1)
        .clamp(1, COLUMNS);
    // Wide enough for the title line, also with only a few heroes.
    let title_width = (text_width(title, 32.0) + 30.0 + text_width(&count, 18.0)).ceil() as u32;
    let panel_width = (PAD * 2 + columns * TILE + (columns - 1) * GAP).max(title_width);
    let width = MARGIN * 2 + panel_width;
    let height = MARGIN * 2
        + TITLE
        + panels
            .iter()
            .map(|(_, members)| panel_height(members.len()))
            .sum::<u32>()
        + panels.len().saturating_sub(1) as u32 * PANEL_GAP;
    let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
    draw_text(
        &mut image,
        MARGIN as f32,
        (MARGIN + 34) as f32,
        32.0,
        title,
        LIGHT,
    );
    let count_x = (width - MARGIN) as f32 - text_width(&count, 18.0);
    draw_text(
        &mut image,
        count_x,
        (MARGIN + 32) as f32,
        18.0,
        &count,
        MUTED,
    );
    let mut top = MARGIN + TITLE;
    for (faction, members) in &panels {
        let panel_h = panel_height(members.len());
        rounded_rect(
            &mut image,
            (MARGIN, top, panel_width, panel_h),
            PANEL_RADIUS,
            PANEL,
        );
        let color = faction_color(faction);
        // A thin line in the faction's colour along the top of the panel.
        rounded_rect(
            &mut image,
            (MARGIN + 14, top, panel_width - 28, 3),
            1.5,
            color,
        );
        let header_x = MARGIN + PAD;
        let icon_y = top + PAD + (PANEL_HEADER - ICON) / 2 - 6;
        let mut text_x = header_x as f32;
        if let Some(icon) = icons.get(faction) {
            let icon = imageops::resize(icon, ICON, ICON, imageops::FilterType::Triangle);
            imageops::overlay(&mut image, &icon, i64::from(header_x), i64::from(icon_y));
            text_x += (ICON + 12) as f32;
        }
        let baseline = (icon_y + ICON / 2 + 9) as f32;
        draw_text(&mut image, text_x, baseline, 26.0, faction, color);
        let after_name = text_x + text_width(faction, 26.0) + 14.0;
        let heroes_text = format!("{} heroes", members.len());
        draw_text(&mut image, after_name, baseline, 17.0, &heroes_text, MUTED);
        let summary = ascension_summary(members);
        let summary_x = (MARGIN + panel_width - PAD) as f32 - text_width(&summary, 17.0);
        draw_text(&mut image, summary_x, baseline, 17.0, &summary, MUTED);
        let rows_top = top + PAD + PANEL_HEADER;
        for (position, hero) in members.iter().enumerate() {
            let position = position as u32;
            let x = MARGIN + PAD + (position % COLUMNS) * (TILE + GAP);
            let y = rows_top + (position / COLUMNS) * (TILE_HEIGHT + LABEL + GAP);
            draw_hero(&mut image, hero, x, y);
        }
        top += panel_h + PANEL_GAP;
    }
    image
}

/// The picture as a Windows device-independent bitmap (CF_DIB): a 40-byte
/// BITMAPINFOHEADER followed by BGRA rows from the bottom up.
pub fn dib(image: &RgbaImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let mut bytes = Vec::with_capacity(40 + (width * height * 4) as usize);
    bytes.extend(40u32.to_le_bytes());
    bytes.extend((width as i32).to_le_bytes());
    bytes.extend((height as i32).to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(32u16.to_le_bytes());
    bytes.extend(0u32.to_le_bytes()); // BI_RGB
    bytes.extend((width * height * 4).to_le_bytes());
    bytes.extend([0u8; 16]);
    for y in (0..height).rev() {
        for x in 0..width {
            let [r, g, b, a] = image.get_pixel(x, y).0;
            bytes.extend([b, g, r, a]);
        }
    }
    bytes
}

/// Puts the picture on the clipboard so it can be pasted into Discord.
#[cfg(windows)]
pub fn copy_to_clipboard(image: &RgbaImage) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    use windows_sys::Win32::System::Ole::CF_DIB;
    let bytes = dib(image);
    // SAFETY: plain Win32 clipboard calls; the global memory is handed to
    // the clipboard on success and freed here on failure.
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if memory.is_null() {
            return Err("GlobalAlloc failed".into());
        }
        let target = GlobalLock(memory).cast::<u8>();
        if target.is_null() {
            GlobalFree(memory);
            return Err("GlobalLock failed".into());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
        GlobalUnlock(memory);
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            GlobalFree(memory);
            return Err("the clipboard is in use".into());
        }
        EmptyClipboard();
        let placed = !SetClipboardData(u32::from(CF_DIB), memory).is_null();
        CloseClipboard();
        if !placed {
            GlobalFree(memory);
            return Err("SetClipboardData failed".into());
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn copy_to_clipboard(_: &RgbaImage) -> Result<(), String> {
    Err("unsupported".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hero(name: &str, badge: Option<&'static str>, ex_level: Option<u32>) -> BoxHero {
        BoxHero {
            name: name.into(),
            portrait: Some(RgbaImage::from_pixel(180, 248, Rgba([10, 120, 200, 255]))),
            supreme_plus: badge.is_some_and(|badge| badge.starts_with('P') || badge == "S+"),
            badge,
            ex_level,
            faction: "Wilder".into(),
        }
    }

    fn of(faction: &str, hero: BoxHero) -> BoxHero {
        BoxHero {
            faction: faction.into(),
            ..hero
        }
    }

    fn no_icons() -> BTreeMap<String, RgbaImage> {
        BTreeMap::new()
    }

    /// Left edge and top of the first hero tile.
    const FIRST: u32 = MARGIN + PAD;
    const FIRST_TOP: u32 = MARGIN + TITLE + PAD + PANEL_HEADER;

    fn label_area(image: &RgbaImage) -> Vec<Rgba<u8>> {
        let top = FIRST_TOP + TILE_HEIGHT;
        (FIRST..FIRST + TILE)
            .flat_map(|x| (top..top + LABEL).map(move |y| (x, y)))
            .map(|(x, y)| *image.get_pixel(x, y))
            .collect()
    }

    #[test]
    fn a_full_faction_fills_rows_of_fifteen() {
        let heroes: Vec<BoxHero> = (0..16).map(|_| hero("Lyca", Some("S+"), None)).collect();
        let image = compose(&heroes, &no_icons(), "");
        assert_eq!(
            image.width(),
            MARGIN * 2 + PAD * 2 + COLUMNS * TILE + (COLUMNS - 1) * GAP
        );
        assert_eq!(
            image.height(),
            MARGIN * 2 + TITLE + PAD * 2 + PANEL_HEADER + 2 * (TILE_HEIGHT + LABEL) + GAP
        );
    }

    #[test]
    fn factions_come_first_then_ascension() {
        let heroes = [
            of("Graveborn", hero("Thoran", Some("P4"), None)),
            of("Lightbearer", hero("Lucius", Some("S+"), None)),
            of("", hero("Nobody", None, None)),
            of("Lightbearer", hero("Vala", Some("P3"), None)),
            of("Lightbearer", hero("Cyran", Some("P4"), None)),
        ];
        let panels: Vec<(String, Vec<&str>)> = by_faction(&heroes)
            .into_iter()
            .map(|(faction, members)| {
                (
                    faction,
                    members.iter().map(|hero| hero.name.as_str()).collect(),
                )
            })
            .collect();
        assert_eq!(
            panels,
            [
                ("Lightbearer".to_owned(), vec!["Cyran", "Vala", "Lucius"]),
                ("Graveborn".to_owned(), vec!["Thoran"]),
                ("Other".to_owned(), vec!["Nobody"]),
            ]
        );
        assert_eq!(
            compose(&heroes, &no_icons(), "").height(),
            MARGIN * 2 + TITLE + 3 * panel_height(1) + 2 * PANEL_GAP
        );
    }

    #[test]
    fn the_panel_header_counts_each_ascension() {
        let heroes = [
            hero("Lyca", Some("P4"), None),
            hero("Odie", Some("P4"), None),
            hero("Rhys", Some("S+"), None),
            hero("Nobody", None, None),
        ];
        let members: Vec<&BoxHero> = heroes.iter().collect();
        assert_eq!(ascension_summary(&members), "P4 2  ·  S+ 1  ·  ? 1");
    }

    #[test]
    fn a_short_row_is_only_as_wide_as_its_heroes() {
        let heroes: Vec<BoxHero> = (0..3).map(|_| hero("Lyca", None, None)).collect();
        assert_eq!(
            compose(&heroes, &no_icons(), "").width(),
            MARGIN * 2 + PAD * 2 + 3 * TILE + 2 * GAP
        );
    }

    #[test]
    fn every_hero_has_the_same_frame() {
        let image = compose(
            &[
                hero("Lyca", Some("P4"), None),
                hero("Odie", Some("M+"), None),
            ],
            &no_icons(),
            "",
        );
        for x in [FIRST, FIRST + TILE + GAP] {
            assert_eq!(
                *image.get_pixel(x, FIRST_TOP + TILE_HEIGHT / 2),
                FRAME_COLOR
            );
        }
    }

    #[test]
    fn the_players_name_stands_at_the_top() {
        let heroes = [hero("Lyca", Some("P4"), None)];
        let title = |image: &RgbaImage| -> Vec<Rgba<u8>> {
            (MARGIN..MARGIN + 200)
                .flat_map(|x| (MARGIN..MARGIN + 40).map(move |y| (x, y)))
                .map(|(x, y)| *image.get_pixel(x, y))
                .collect()
        };
        let named = compose(&heroes, &no_icons(), "Kaelan");
        let plain = compose(&heroes, &no_icons(), "  ");
        assert_ne!(title(&named), title(&plain));
        assert_eq!(title(&plain), title(&compose(&heroes, &no_icons(), "")));
    }

    #[test]
    fn the_faction_symbol_is_drawn() {
        let heroes = [hero("Lyca", Some("P4"), None)];
        let icons = BTreeMap::from([(
            "Wilder".to_owned(),
            RgbaImage::from_pixel(64, 64, Rgba([0, 255, 0, 255])),
        )]);
        let with = compose(&heroes, &icons, "");
        let without = compose(&heroes, &no_icons(), "");
        let point = (
            FIRST + ICON / 2,
            MARGIN + TITLE + PAD + PANEL_HEADER / 2 - 6,
        );
        assert_eq!(*with.get_pixel(point.0, point.1), Rgba([0, 255, 0, 255]));
        assert_ne!(*without.get_pixel(point.0, point.1), Rgba([0, 255, 0, 255]));
    }

    #[test]
    fn the_label_shows_name_and_ex_level() {
        let compose = |hero: BoxHero| compose(&[hero], &no_icons(), "");
        let plain = label_area(&compose(hero("Lyca", None, None)));
        let with_level = label_area(&compose(hero("Lyca", None, Some(25))));
        let other_level = label_area(&compose(hero("Lyca", None, Some(10))));
        let other_name = label_area(&compose(hero("Odie", None, None)));
        assert_ne!(plain, with_level);
        assert_ne!(with_level, other_level);
        assert_ne!(plain, other_name);
        assert!(
            plain.iter().any(|pixel| *pixel != PANEL),
            "the name is drawn"
        );
    }

    #[test]
    fn long_names_go_on_a_second_line() {
        let width = |text: &str| text_width(text, TEXT_SIZE);
        assert_eq!(
            name_lines("Lyca", 60.0, 128.0, width),
            ("Lyca".into(), None)
        );
        assert_eq!(
            name_lines("Natsu Dragneel", 60.0, 128.0, width),
            ("Natsu".into(), Some("Dragneel".into()))
        );
        let (first, second) = name_lines("Smokey and Meerky", 70.0, 128.0, width);
        assert_eq!(format!("{first} {}", second.unwrap()), "Smokey and Meerky");
        // Only a single word that does not fit is shortened.
        let (long, none) = name_lines("Smokeyandmeerkyandfriends", 60.0, 128.0, width);
        assert!(long.ends_with('…') && width(&long) <= 60.0);
        assert_eq!(none, None);
    }
}
