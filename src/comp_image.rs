//! The Comp Builder pictures: one team on its hex board, all teams side by
//! side, and the ascension row. Drawn with the same raster routines as the
//! Hero Box picture; hexes have soft edges.

use crate::afk_journey::progression::hero_db::{is_supreme_plus, tier_badge};
use crate::comp::data::{artifacts, grid};
use crate::comp::{Comp, PlayerStyle, Team, Tile, TileKind, UnitId, ViewOptions};
use crate::hero_box_image::{
    blend, draw_hero, draw_label, known_faction_color, name_lines, rounded_rect, BoxHero,
    BACKGROUND, BADGE, FRAME_COLOR, GOLD, LIGHT, MUTED, PANEL, PLACEHOLDER, TEXT_SIZE, TILE,
    TILE_HEIGHT,
};
use crate::localization::tr;
use crate::text_raster::{draw_text, text_width};
use image::{imageops, Rgba, RgbaImage};
use std::collections::BTreeMap;

/// Fills of the own hexes ("Customize Player").
pub const BACKGROUNDS: [Rgba<u8>; 10] = [
    Rgba([29, 32, 39, 255]),
    Rgba([22, 44, 74, 255]),
    Rgba([20, 62, 52, 255]),
    Rgba([64, 40, 78, 255]),
    Rgba([78, 38, 44, 255]),
    Rgba([74, 58, 24, 255]),
    Rgba([18, 60, 70, 255]),
    Rgba([56, 62, 70, 255]),
    Rgba([40, 40, 92, 255]),
    Rgba([12, 12, 14, 255]),
];

/// Frame colours of the own hexes ("Customize Player").
pub const OUTLINES: [Rgba<u8>; 10] = [
    Rgba([92, 98, 112, 255]),
    Rgba([86, 156, 230, 255]),
    Rgba([80, 200, 150, 255]),
    Rgba([190, 120, 230, 255]),
    Rgba([230, 100, 110, 255]),
    Rgba([226, 186, 74, 255]),
    Rgba([70, 205, 215, 255]),
    Rgba([228, 230, 235, 255]),
    Rgba([130, 130, 240, 255]),
    Rgba([255, 140, 60, 255]),
];

const ENEMY_FILL: Rgba<u8> = Rgba([66, 28, 32, 255]);
const ENEMY_OUTLINE: Rgba<u8> = Rgba([196, 72, 72, 255]);
const BREAKABLE_FILL: Rgba<u8> = Rgba([56, 44, 36, 255]);
const BREAKABLE_OUTLINE: Rgba<u8> = Rgba([128, 100, 72, 255]);
const STONE_FILL: Rgba<u8> = Rgba([74, 76, 82, 255]);
const STONE_OUTLINE: Rgba<u8> = Rgba([112, 116, 124, 255]);
const GRID_LINE: Rgba<u8> = Rgba([52, 56, 66, 255]);

const SQRT3: f32 = 1.732_050_8;
/// Circumradius of a board hex and of an artifact hex.
const HEX: f32 = 52.0;
const ART_HEX: f32 = 34.0;
/// Space between neighbouring hexes.
const HEX_GAP: f32 = 4.0;
const RING: f32 = 3.0;
const MARGIN: f32 = 24.0;
const TITLE_HEIGHT: f32 = 56.0;
const TITLE_SIZE: f32 = 30.0;
const FOOTER: f32 = 56.0;
const LOGO_HEIGHT: u32 = 40;
/// Ascension view: hero cells per row and circumradius of a hex portrait.
const ROW_LIMIT: usize = 10;
const ASC_HEX: f32 = 56.0;
const TEAMS_PER_ROW: usize = 5;
/// The team comment under the title: text size, line distance, the space
/// it keeps from the board and the width it gets at least.
const COMMENT_SIZE: f32 = 17.0;
const COMMENT_LINE: f32 = 23.0;
const COMMENT_GAP: f32 = 10.0;
const MIN_COMMENT_WIDTH: f32 = 320.0;

/// What the pictures need to know about a unit.
pub struct UnitPicture {
    pub name: String,
    pub portrait: Option<RgbaImage>,
    /// Faction ("Wilder"); sets the colour behind the portrait. `None` or an
    /// unknown faction keeps the neutral fill.
    pub faction: Option<String>,
    /// A finished hex picture with its own frame and background; drawn whole
    /// instead of the portrait.
    pub hex: Option<RgbaImage>,
}

/// How far the faction colour is darkened towards the panel colour behind a
/// portrait, so the (transparent) portrait stays readable.
const FACTION_DARKEN: f32 = 0.6;

/// The fill behind a portrait: the faction colour of the Hero Box picture,
/// `FACTION_DARKEN` of the way towards the panel colour. No colour without a
/// known faction (`None`).
pub fn faction_backdrop(faction: Option<&str>) -> Option<Rgba<u8>> {
    let color = faction.and_then(known_faction_color)?;
    let mix = |index: usize| {
        let (from, to) = (f32::from(color.0[index]), f32::from(PANEL.0[index]));
        (from + (to - from) * FACTION_DARKEN).round() as u8
    };
    Some(Rgba([mix(0), mix(1), mix(2), 255]))
}

/// Looks up the symbol of a faction.
pub type FactionIcon<'a> = dyn Fn(&str) -> Option<RgbaImage> + 'a;

/// Where the pictures of a boss come from; the credit line names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BossArt {
    /// gacha.gg: a portrait head (drawn round) and maybe a banner.
    GachaGg,
    /// Yaphalla: a framed hex picture as head, drawn whole.
    Yaphalla,
}

/// What the share picture needs of a boss.
pub struct BossPicture {
    pub name: String,
    /// The wide cut-out picture, drawn faintly over the board.
    pub banner: Option<RgbaImage>,
    /// The head in the header: a portrait drawn round, or (Yaphalla) a hex
    /// picture with its own frame, drawn whole.
    pub head: Option<RgbaImage>,
    pub art: BossArt,
}

impl BossPicture {
    fn has_art(&self) -> bool {
        self.banner.is_some() || self.head.is_some()
    }
}

/// The credit line for the boss pictures shown: none without any,
/// otherwise the source(s) by name.
fn boss_credit(arts: impl IntoIterator<Item = BossArt>) -> Option<&'static str> {
    let (mut gacha, mut yaphalla) = (false, false);
    for art in arts {
        match art {
            BossArt::GachaGg => gacha = true,
            BossArt::Yaphalla => yaphalla = true,
        }
    }
    match (gacha, yaphalla) {
        (false, false) => None,
        (true, false) => Some(tr!("comp-picture-boss-credit")),
        (false, true) => Some(tr!("comp-picture-boss-credit-yaphalla")),
        (true, true) => Some(tr!("comp-picture-boss-credit-both")),
    }
}

/// Looks up a boss by its key.
pub type BossLookup<'a> = dyn Fn(&str) -> Option<BossPicture> + 'a;

/// Where the pictures come from; the caller loads them.
pub struct Pictures<'a> {
    pub unit: &'a dyn Fn(&UnitId) -> UnitPicture,
    pub artifact: &'a dyn Fn(&str) -> Option<RgbaImage>,
    pub logo: Option<RgbaImage>,
    /// The symbol of a faction ("Wilder"); without it the faction strip
    /// shows coloured hexes.
    pub faction_icon: Option<&'a FactionIcon<'a>>,
    /// Display name of a map from its key, for the footer of the team
    /// picture; without it the footer names no map.
    pub map_name: Option<&'a dyn Fn(&str) -> String>,
    /// The boss of a team from its key; without it no boss is drawn.
    pub boss: Option<&'a BossLookup<'a>>,
}

/// The ADBHelper logo, scaled down to what the pictures need.
pub fn load_logo() -> Option<RgbaImage> {
    let logo = image::load_from_memory(include_bytes!("../assets/adbhelper-logo-v2.png")).ok()?;
    let height = LOGO_HEIGHT * 2;
    let width = (logo.width() * height / logo.height().max(1)).max(1);
    Some(imageops::resize(
        &logo.to_rgba8(),
        width,
        height,
        imageops::FilterType::Triangle,
    ))
}

// ---------------------------------------------------------------- shapes

/// Distance from the hex centre in the pointy-top hexagon metric; equal to
/// the apothem on the edge.
fn hex_metric(dx: f32, dy: f32) -> f32 {
    let slanted = dx * 0.5;
    let height = dy * SQRT3 / 2.0;
    dx.abs()
        .max((slanted + height).abs())
        .max((slanted - height).abs())
}

fn hex_coverage(px: u32, py: u32, (cx, cy): (f32, f32), apothem: f32) -> f32 {
    let distance = hex_metric(px as f32 + 0.5 - cx, py as f32 + 0.5 - cy) - apothem;
    (0.5 - distance).clamp(0.0, 1.0)
}

fn hex_pixels((cx, cy): (f32, f32), apothem: f32) -> impl Iterator<Item = (u32, u32)> {
    let reach = apothem * 2.0 / SQRT3 + 2.0;
    let (x0, x1) = (
        (cx - reach).floor().max(0.0) as u32,
        (cx + reach).ceil() as u32,
    );
    let (y0, y1) = (
        (cy - reach).floor().max(0.0) as u32,
        (cy + reach).ceil() as u32,
    );
    (y0..=y1).flat_map(move |y| (x0..=x1).map(move |x| (x, y)))
}

fn hex_fill(image: &mut RgbaImage, center: (f32, f32), apothem: f32, color: Rgba<u8>) {
    for (x, y) in hex_pixels(center, apothem) {
        blend(image, x, y, color, hex_coverage(x, y, center, apothem));
    }
}

/// The frame of a hex, `width` thick, inside `apothem`.
fn hex_ring(image: &mut RgbaImage, center: (f32, f32), apothem: f32, width: f32, color: Rgba<u8>) {
    for (x, y) in hex_pixels(center, apothem) {
        let outer = hex_coverage(x, y, center, apothem);
        let inner = hex_coverage(x, y, center, apothem - width);
        blend(image, x, y, color, outer * (1.0 - inner));
    }
}

/// `picture` cropped to the hex's proportions and drawn into it. Portraits
/// show their upper part (the face); other pictures are cropped centrally.
fn hex_picture(
    image: &mut RgbaImage,
    picture: &RgbaImage,
    center: (f32, f32),
    apothem: f32,
    from_top: bool,
) {
    let width = (apothem * 2.0).round().max(1.0) as u32;
    let height = (apothem * 4.0 / SQRT3).round().max(1.0) as u32;
    let crop_height = (picture.width() * height / width).clamp(1, picture.height().max(1));
    let top = if from_top {
        0
    } else {
        picture.height().saturating_sub(crop_height) / 2
    };
    let cropped = imageops::crop_imm(picture, 0, top, picture.width(), crop_height).to_image();
    let scaled = imageops::resize(&cropped, width, height, imageops::FilterType::Triangle);
    let left = center.0 - width as f32 / 2.0;
    let upper = center.1 - height as f32 / 2.0;
    for (dx, dy, pixel) in scaled.enumerate_pixels() {
        let (x, y) = ((left + dx as f32) as u32, (upper + dy as f32) as u32);
        blend(image, x, y, *pixel, hex_coverage(x, y, center, apothem));
    }
}

/// `picture` whole, scaled so its height equals the full height of the hex
/// with circumradius `radius`, aspect kept, centred on the hex centre. For
/// pictures that bring their own hex frame and transparent corners.
fn framed_picture(image: &mut RgbaImage, picture: &RgbaImage, center: (f32, f32), radius: f32) {
    let height = (radius * 2.0).round().max(1.0) as u32;
    let width = ((picture.width() as f32 * height as f32 / picture.height().max(1) as f32).round())
        .max(1.0) as u32;
    let scaled = imageops::resize(picture, width, height, imageops::FilterType::Triangle);
    let left = (center.0 - width as f32 / 2.0).round();
    let upper = (center.1 - height as f32 / 2.0).round();
    for (dx, dy, pixel) in scaled.enumerate_pixels() {
        let (x, y) = (left + dx as f32, upper + dy as f32);
        if x >= 0.0 && y >= 0.0 {
            blend(image, x as u32, y as u32, *pixel, 1.0);
        }
    }
}

/// A line with soft edges.
fn segment(
    image: &mut RgbaImage,
    (x0, y0): (f32, f32),
    (x1, y1): (f32, f32),
    width: f32,
    color: Rgba<u8>,
) {
    let (left, right) = (x0.min(x1) - width - 1.0, x0.max(x1) + width + 1.0);
    let (top, bottom) = (y0.min(y1) - width - 1.0, y0.max(y1) + width + 1.0);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let length_sq = (dx * dx + dy * dy).max(f32::EPSILON);
    for y in top.floor().max(0.0) as u32..=bottom.ceil() as u32 {
        for x in left.floor().max(0.0) as u32..=right.ceil() as u32 {
            let (px, py) = (x as f32 + 0.5 - x0, y as f32 + 0.5 - y0);
            let along = ((px * dx + py * dy) / length_sq).clamp(0.0, 1.0);
            let distance = ((px - along * dx).powi(2) + (py - along * dy).powi(2)).sqrt();
            let coverage = (width / 2.0 + 0.5 - distance).clamp(0.0, 1.0);
            blend(image, x, y, color, coverage);
        }
    }
}

/// An arrow from `from` to `to` with a small head.
fn arrow(image: &mut RgbaImage, from: (f32, f32), to: (f32, f32), color: Rgba<u8>) {
    segment(image, from, to, 2.0, color);
    let sign = if to.0 > from.0 { -1.0 } else { 1.0 };
    segment(image, to, (to.0 + sign * 4.0, to.1 - 3.5), 2.0, color);
    segment(image, to, (to.0 + sign * 4.0, to.1 + 3.5), 2.0, color);
}

/// The hero-swap marker: two arrows in opposite directions on a dark disc.
fn swap_symbol(image: &mut RgbaImage, (x, y): (f32, f32)) {
    for (px, py) in hex_pixels((x, y), 11.0) {
        let distance = ((px as f32 + 0.5 - x).powi(2) + (py as f32 + 0.5 - y).powi(2)).sqrt();
        blend(image, px, py, BADGE, (12.0 - distance).clamp(0.0, 1.0));
    }
    arrow(image, (x - 6.0, y - 3.5), (x + 6.0, y - 3.5), GOLD);
    arrow(image, (x + 6.0, y + 3.5), (x - 6.0, y + 3.5), GOLD);
}

fn centered_text(
    image: &mut RgbaImage,
    cx: f32,
    baseline: f32,
    size: f32,
    text: &str,
    color: Rgba<u8>,
) {
    let x = cx - text_width(text, size) / 2.0;
    draw_text(image, x, baseline, size, text, color);
}

/// A unit or artifact name in a hex without picture, on up to two lines.
fn name_in_hex(image: &mut RgbaImage, center: (f32, f32), apothem: f32, name: &str, size: f32) {
    let room = apothem * 1.7;
    let (first, second) = name_lines(name, room, room, |text| text_width(text, size));
    let line = size + 1.0;
    let top = if second.is_some() {
        center.1 - line * 0.1
    } else {
        center.1 + size * 0.35
    };
    centered_text(image, center.0, top, size, &first, LIGHT);
    if let Some(second) = second {
        centered_text(image, center.0, top + line, size, &second, LIGHT);
    }
}

// ---------------------------------------------------------------- team

pub(crate) enum Kind {
    Tile {
        id: u8,
        tile: Tile,
    },
    /// `side` 0 is own, 1 the enemy; `index` the slot on that side.
    Artifact {
        side: usize,
        index: usize,
        slot: Option<String>,
    },
}

pub(crate) struct Item {
    pub(crate) kind: Kind,
    pub(crate) center: (f32, f32),
    /// Circumradius.
    pub(crate) radius: f32,
}

struct Scene {
    items: Vec<Item>,
    width: u32,
    height: u32,
}

/// Which tiles are drawn. With the enemy side shown every non-empty tile is.
/// Without it only the own rows count: the row of the topmost own (Player)
/// tile and every row below it, and never an enemy tile; blocked and
/// breakable tiles in those rows stay. Empty tiles (as faint outlines)
/// additionally need `options.grid` and follow the same row rule.
fn visible(team: &Team, options: &ViewOptions) -> Vec<(u8, Tile, (i32, i32))> {
    let first_row = if options.enemy {
        0
    } else {
        grid()
            .iter()
            .filter(|(id, _)| team.board.tile(*id).kind == TileKind::Player)
            .map(|(_, pos)| pos.r)
            .min()
            .unwrap_or(0)
    };
    grid()
        .iter()
        .filter_map(|(id, pos)| {
            let tile = team.board.tile(*id);
            let shown = match tile.kind {
                TileKind::Empty => options.grid,
                TileKind::Enemy => options.enemy,
                _ => true,
            };
            (shown && pos.r >= first_row).then_some((*id, tile, (pos.q, pos.r)))
        })
        .collect()
}

/// Extent of the items as (left, top, right, bottom); all zero without items.
pub(crate) fn extent(items: &[Item]) -> (f32, f32, f32, f32) {
    extent_of(items.iter())
}

/// `extent` of some of the items.
fn extent_of<'a>(items: impl Iterator<Item = &'a Item> + Clone) -> (f32, f32, f32, f32) {
    if items.clone().next().is_none() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let fold = |f: &dyn Fn(&Item) -> f32, pick: fn(f32, f32) -> f32, start: f32| {
        items.clone().map(f).fold(start, pick)
    };
    (
        fold(&|i| i.center.0 - i.radius * SQRT3 / 2.0, f32::min, f32::MAX),
        fold(&|i| i.center.1 - i.radius, f32::min, f32::MAX),
        fold(&|i| i.center.0 + i.radius * SQRT3 / 2.0, f32::max, f32::MIN),
        fold(&|i| i.center.1 + i.radius, f32::max, f32::MIN),
    )
}

/// Positions everything around the origin, one hex having the circumradius
/// `HEX`. Artifacts stand beside the board: own at the bottom left, enemy at
/// the top right; `inverted` turns it all by 180°. The Comp Builder board
/// draws from this too, so tab and picture show the same layout.
pub(crate) fn layout(team: &Team, options: &ViewOptions) -> Vec<Item> {
    let mut items: Vec<Item> = visible(team, options)
        .into_iter()
        .map(|(id, tile, (q, r))| {
            let (q, r) = (q as f32, r as f32);
            Item {
                kind: Kind::Tile { id, tile },
                center: (HEX * SQRT3 * (q + r / 2.0), HEX * 1.5 * r),
                radius: HEX,
            }
        })
        .collect();
    let (left, top, right, bottom) = extent(&items);
    let art_apothem = ART_HEX * SQRT3 / 2.0;
    let step = ART_HEX * 2.0 + 6.0;
    // (slot index, content) of the slots shown; hidden empty slots leave no gap.
    let slots = |side: usize| -> Vec<(usize, Option<String>)> {
        team.artifacts[side]
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.is_some() || options.empty_artifacts)
            .map(|(index, slot)| (index, slot.clone()))
            .collect()
    };
    for (row, (index, slot)) in slots(0).into_iter().enumerate() {
        items.push(Item {
            kind: Kind::Artifact {
                side: 0,
                index,
                slot,
            },
            center: (
                left - 16.0 - art_apothem,
                bottom - ART_HEX - row as f32 * step,
            ),
            radius: ART_HEX,
        });
    }
    if options.enemy {
        for (row, (index, slot)) in slots(1).into_iter().enumerate() {
            items.push(Item {
                kind: Kind::Artifact {
                    side: 1,
                    index,
                    slot,
                },
                center: (
                    right + 16.0 + art_apothem,
                    top + ART_HEX + row as f32 * step,
                ),
                radius: ART_HEX,
            });
        }
    }
    if options.inverted {
        for item in &mut items {
            item.center = (-item.center.0, -item.center.1);
        }
    }
    items
}

/// The circumradius of the artifact hexes in the share picture.
const ART_PIC: f32 = 44.0;
/// Room under an artifact hex for its name.
const ART_LABEL: f32 = 26.0;
const ART_SIDE_GAP: f32 = 22.0;

/// Moves the artifacts of the layout into their own column beside the board
/// (own on the left, enemy on the right, turned by `inverted`), centred
/// vertically on the board, larger than on the Comp Builder board.
fn place_artifacts(items: &mut [Item], options: &ViewOptions) {
    let tiles = extent_of(items.iter().filter(|i| matches!(i.kind, Kind::Tile { .. })));
    let (left, top, right, bottom) = tiles;
    let middle = (top + bottom) / 2.0;
    let apothem = ART_PIC * SQRT3 / 2.0;
    let cell = ART_PIC * 2.0 + ART_LABEL;
    for side in 0..2 {
        let column: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i.kind, Kind::Artifact { side: s, .. } if s == side))
            .map(|(index, _)| index)
            .collect();
        if column.is_empty() {
            continue;
        }
        let on_left = (side == 0) != options.inverted;
        let x = if on_left {
            left - ART_SIDE_GAP - apothem
        } else {
            right + ART_SIDE_GAP + apothem
        };
        let first = middle - (column.len() as f32 * cell - ART_LABEL + 6.0) / 2.0 + ART_PIC;
        for (row, index) in column.into_iter().enumerate() {
            items[index].center = (x, first + row as f32 * cell);
            items[index].radius = ART_PIC;
        }
    }
}

/// The layout moved into a picture with margin, header and optional footer.
fn scene(team: &Team, options: &ViewOptions, footer: bool) -> Scene {
    let mut items = layout(team, options);
    place_artifacts(&mut items, options);
    let (min_x, min_y, max_x, mut max_y) = extent(&items);
    for item in items
        .iter()
        .filter(|i| matches!(i.kind, Kind::Artifact { .. }))
    {
        max_y = max_y.max(item.center.1 + item.radius + ART_LABEL);
    }
    for item in &mut items {
        item.center = (
            item.center.0 + CARD_MARGIN - min_x,
            item.center.1 + CARD_MARGIN + CARD_HEADER - min_y,
        );
    }
    let footer = if footer { FOOTER } else { 0.0 };
    Scene {
        items,
        width: (max_x - min_x + 2.0 * CARD_MARGIN).ceil() as u32,
        height: (max_y - min_y + 2.0 * CARD_MARGIN + CARD_HEADER + footer).ceil() as u32,
    }
}

/// Fill (none for an empty tile) and frame of a tile.
pub(crate) fn tile_style(tile: Tile, own: &PlayerStyle) -> (Option<Rgba<u8>>, Rgba<u8>) {
    match tile.kind {
        TileKind::Player => (
            Some(BACKGROUNDS[own.background % BACKGROUNDS.len()]),
            OUTLINES[own.outline % OUTLINES.len()],
        ),
        TileKind::Enemy => (Some(ENEMY_FILL), ENEMY_OUTLINE),
        TileKind::Breakable => (Some(BREAKABLE_FILL), BREAKABLE_OUTLINE),
        TileKind::Unbreakable => (Some(STONE_FILL), STONE_OUTLINE),
        TileKind::Empty => (None, GRID_LINE),
    }
}

fn draw_logo(image: &mut RgbaImage, logo: &Option<RgbaImage>) {
    let Some(logo) = logo else {
        return;
    };
    let width = (logo.width() * LOGO_HEIGHT / logo.height().max(1)).max(1);
    let scaled = imageops::resize(logo, width, LOGO_HEIGHT, imageops::FilterType::Triangle);
    let x = i64::from(image.width()) - i64::from(width) - MARGIN as i64;
    let y = i64::from(image.height())
        - i64::from(LOGO_HEIGHT)
        - (FOOTER as i64 - i64::from(LOGO_HEIGHT)) / 2;
    imageops::overlay(image, &scaled, x.max(0), y.max(0));
}

fn draw_title(image: &mut RgbaImage, title: &str) {
    draw_text(image, MARGIN, MARGIN + TITLE_SIZE, TITLE_SIZE, title, LIGHT);
}

/// Splits `text` into lines no wider than `width`: at the user's line
/// breaks, between words, and inside a word that alone is too wide. Blank
/// lines at the start and end are dropped.
pub(crate) fn wrap_lines(text: &str, width: f32, measure: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.lines() {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let joined = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if measure(&joined) <= width {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                lines.push(std::mem::take(&mut line));
            }
            for c in word.chars() {
                line.push(c);
                if measure(&line) > width && line.chars().count() > 1 {
                    line.pop();
                    lines.push(std::mem::replace(&mut line, c.to_string()));
                }
            }
        }
        lines.push(line);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let start = lines.iter().take_while(|line| line.is_empty()).count();
    lines.split_off(start)
}

// ------------------------------------------------------------ card look

const CARD_MARGIN: f32 = 28.0;
const CARD_TITLE_SIZE: f32 = 34.0;
const CARD_HEADER: f32 = 66.0;
/// Space the comment panel keeps left of its text (accent bar and quote).
const COMMENT_INSET: f32 = 32.0;
const NAME_SIZE: f32 = 11.0;
const NAME_PILL_WIDTH: f32 = 88.0;
const SWATCH_TOP: Rgba<u8> = Rgba([17, 20, 28, 255]);
const SWATCH_BOTTOM: Rgba<u8> = Rgba([8, 9, 13, 255]);
const FALLBACK_TINT: Rgba<u8> = Rgba([64, 170, 168, 255]);
const WHITE: Rgba<u8> = Rgba([255, 255, 255, 255]);
const BLACK: Rgba<u8> = Rgba([0, 0, 0, 255]);

fn mix(from: Rgba<u8>, to: Rgba<u8>, amount: f32) -> Rgba<u8> {
    let channel = |i: usize| {
        let (a, b) = (f32::from(from.0[i]), f32::from(to.0[i]));
        (a + (b - a) * amount).round().clamp(0.0, 255.0) as u8
    };
    Rgba([channel(0), channel(1), channel(2), 255])
}

/// Lighter for a positive `amount`, darker for a negative one.
fn shade(color: Rgba<u8>, amount: f32) -> Rgba<u8> {
    if amount >= 0.0 {
        mix(color, WHITE, amount)
    } else {
        mix(color, BLACK, -amount)
    }
}

fn with_alpha(color: Rgba<u8>, alpha: f32) -> Rgba<u8> {
    Rgba([color.0[0], color.0[1], color.0[2], (alpha * 255.0) as u8])
}

/// The card background: a deep gradient, a glow in the team's tint behind
/// the board (and a red one behind the enemy side) and a diagonal streak
/// of light.
fn draw_backdrop(
    image: &mut RgbaImage,
    tint: Rgba<u8>,
    focus: (f32, f32),
    enemy_focus: Option<(f32, f32)>,
) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let radius = (width.max(height) * 0.7).max(1.0);
    let streak = width * 0.8 + height * 0.1;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let glow = |center: (f32, f32), reach: f32| {
            let distance = ((fx - center.0).powi(2) + (fy - center.1).powi(2)).sqrt() / reach;
            (1.0 - distance).clamp(0.0, 1.0).powi(2)
        };
        let near = glow(focus, radius);
        let mut color = mix(SWATCH_TOP, SWATCH_BOTTOM, fy / height);
        color = mix(color, tint, 0.5 * near);
        if let Some(enemy) = enemy_focus {
            color = mix(color, ENEMY_OUTLINE, 0.18 * glow(enemy, radius * 0.5));
        }
        let across = (fx + fy * 0.9 - streak) / 90.0;
        color = mix(color, WHITE, 0.035 * (-across * across).exp());
        *pixel = color;
    }
}

/// A soft glow around a hex: full `strength` at the edge, fading to nothing
/// `spread` further out.
fn hex_halo(
    image: &mut RgbaImage,
    center: (f32, f32),
    apothem: f32,
    spread: f32,
    color: Rgba<u8>,
    strength: f32,
) {
    for (x, y) in hex_pixels(center, apothem + spread) {
        let distance = hex_metric(x as f32 + 0.5 - center.0, y as f32 + 0.5 - center.1) - apothem;
        if distance >= spread {
            continue;
        }
        let fade = (1.0 - distance.max(0.0) / spread).clamp(0.0, 1.0);
        blend(image, x, y, color, strength * fade * fade);
    }
}

/// Glow just inside the edge of a hex.
fn hex_inner_glow(
    image: &mut RgbaImage,
    center: (f32, f32),
    apothem: f32,
    width: f32,
    color: Rgba<u8>,
    strength: f32,
) {
    for (x, y) in hex_pixels(center, apothem) {
        let depth = apothem - hex_metric(x as f32 + 0.5 - center.0, y as f32 + 0.5 - center.1);
        if !(0.0..width).contains(&depth) {
            continue;
        }
        let fade = 1.0 - depth / width;
        blend(image, x, y, color, strength * fade * fade);
    }
}

/// A hex filled with a gradient: `depth` lighter at the top, darker at the
/// bottom.
fn hex_fill_shaded(
    image: &mut RgbaImage,
    center: (f32, f32),
    apothem: f32,
    color: Rgba<u8>,
    depth: f32,
) {
    let reach = apothem * 2.0 / SQRT3;
    for (x, y) in hex_pixels(center, apothem) {
        let coverage = hex_coverage(x, y, center, apothem);
        if coverage > 0.0 {
            let side = ((y as f32 + 0.5 - center.1) / reach).clamp(-1.0, 1.0);
            blend(image, x, y, shade(color, -side * depth), coverage);
        }
    }
}

/// The frame of a hex with a lighter top edge and a darker bottom edge.
fn hex_ring_shaded(
    image: &mut RgbaImage,
    center: (f32, f32),
    apothem: f32,
    width: f32,
    color: Rgba<u8>,
) {
    let reach = apothem * 2.0 / SQRT3;
    for (x, y) in hex_pixels(center, apothem) {
        let outer = hex_coverage(x, y, center, apothem);
        let inner = hex_coverage(x, y, center, apothem - width);
        let coverage = outer * (1.0 - inner);
        if coverage > 0.0 {
            let side = ((y as f32 + 0.5 - center.1) / reach).clamp(-1.0, 1.0);
            let mut shaded = shade(color, -side * 0.3);
            shaded.0[3] = color.0[3];
            blend(image, x, y, shaded, coverage);
        }
    }
}

fn disc(image: &mut RgbaImage, (cx, cy): (f32, f32), radius: f32, color: Rgba<u8>) {
    for (x, y) in hex_pixels((cx, cy), radius) {
        let distance = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
        blend(image, x, y, color, radius + 0.5 - distance);
    }
}

/// `text` shortened until it fits `room`: the whole text, else its first
/// word, else that word with "…".
fn short_name(text: &str, room: f32, size: f32) -> String {
    let fits = |t: &str| text_width(t, size) <= room;
    if fits(text) {
        return text.to_owned();
    }
    let first = text.split_whitespace().next().unwrap_or(text);
    if fits(first) {
        return first.to_owned();
    }
    let mut cut = first.to_owned();
    while cut.pop().is_some() {
        let candidate = format!("{}…", cut.trim_end());
        if fits(&candidate) {
            return candidate;
        }
    }
    String::new()
}

/// A dark translucent label with light text, `top` being its upper edge.
fn name_pill(image: &mut RgbaImage, cx: f32, top: f32, text: &str, size: f32, room: f32) {
    let text = short_name(text, room, size);
    if text.is_empty() {
        return;
    }
    let width = text_width(&text, size) + 14.0;
    let height = size + 6.0;
    let rect = (
        (cx - width / 2.0).max(0.0) as u32,
        top.max(0.0) as u32,
        width as u32,
        height as u32,
    );
    rounded_rect(image, rect, height / 2.0, Rgba([5, 7, 11, 205]));
    centered_text(image, cx, top + size + 1.0, size, &text, LIGHT);
}

/// A line from `x0` to `x1` that fades out towards the right.
fn fading_line(image: &mut RgbaImage, (x0, x1): (f32, f32), y: f32, color: Rgba<u8>) {
    let length = (x1 - x0).max(1.0);
    for x in x0 as u32..x1 as u32 {
        let fade = 1.0 - (x as f32 - x0) / length;
        for row in 0..2 {
            blend(
                image,
                x,
                y as u32 + row,
                color,
                0.95 * fade.powf(1.4) + 0.05,
            );
        }
    }
}

/// The faction composition shown at the right of the header.
struct Strip {
    factions: Vec<(String, usize, Option<RgbaImage>)>,
    heroes: String,
}

const STRIP_ICON: u32 = 26;
/// Space between the faction strip and the boss badge.
const BOSS_GAP: f32 = 20.0;
const STRIP_GAP: f32 = 16.0;

impl Strip {
    fn count_width(count: usize) -> f32 {
        text_width(&count.to_string(), 17.0)
    }

    fn pill_width(&self) -> f32 {
        text_width(&self.heroes, 14.0) + 24.0
    }

    fn width(&self) -> f32 {
        let groups: f32 = self
            .factions
            .iter()
            .map(|(_, count, _)| STRIP_ICON as f32 + 6.0 + Self::count_width(*count) + STRIP_GAP)
            .sum();
        groups + self.pill_width()
    }

    fn draw(&self, image: &mut RgbaImage, right: f32, middle: f32) {
        let mut x = right - self.width();
        for (faction, count, icon) in &self.factions {
            let color = known_faction_color(faction).unwrap_or(LIGHT);
            let icon_center = (x + STRIP_ICON as f32 / 2.0, middle);
            match icon {
                Some(icon) => {
                    let scaled = imageops::resize(
                        icon,
                        STRIP_ICON,
                        STRIP_ICON,
                        imageops::FilterType::Triangle,
                    );
                    imageops::overlay(
                        image,
                        &scaled,
                        x as i64,
                        (middle - STRIP_ICON as f32 / 2.0) as i64,
                    );
                }
                None => hex_fill(image, icon_center, 11.0, color),
            }
            x += STRIP_ICON as f32 + 6.0;
            draw_text(image, x, middle + 6.0, 17.0, &count.to_string(), color);
            x += Self::count_width(*count) + STRIP_GAP;
        }
        let width = self.pill_width();
        rounded_rect(
            image,
            (x as u32, (middle - 13.0) as u32, width as u32, 26),
            13.0,
            Rgba([255, 255, 255, 26]),
        );
        draw_text(image, x + 12.0, middle + 5.0, 14.0, &self.heroes, LIGHT);
    }
}

/// Faction names with their number of heroes, the most heroes first.
fn faction_counts(factions: &[&str]) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for faction in factions {
        match counts.iter_mut().find(|(name, _)| name == faction) {
            Some((_, count)) => *count += 1,
            None => counts.push(((*faction).to_owned(), 1)),
        }
    }
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    counts
}

/// The boss of a team, if it has one and the lookup knows it.
fn boss_of(team: &Team, pictures: &Pictures) -> Option<BossPicture> {
    let key = team.boss.as_deref()?;
    (pictures.boss?)(key)
}

/// How opaque the boss banner is at its middle.
const BANNER_OPACITY: f32 = 0.45;
/// Share of the banner's width (each side) and height (top and bottom)
/// over which it fades out.
const BANNER_FADE_X: f32 = 0.2;
const BANNER_FADE_Y: f32 = 0.28;
/// Radius of the round boss head in the header.
const BOSS_HEAD: f32 = 23.0;
const BOSS_NAME_SIZE: f32 = 15.0;
const BOSS_NAME_ROOM: f32 = 220.0;

fn smoothstep(edge: f32, x: f32) -> f32 {
    let t = (x / edge).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The boss banner, faint and fading out at its edges, from `left` to
/// `right` and centred on `middle_y`. Pixels on and around the occupied
/// hexes (`occupied` centres with `apothem`) are left out, so it never
/// covers a unit.
fn draw_banner(
    image: &mut RgbaImage,
    banner: &RgbaImage,
    (left, right): (f32, f32),
    middle_y: f32,
    occupied: &[(f32, f32)],
    apothem: f32,
) {
    let width = (right - left).max(1.0);
    let height = width * banner.height() as f32 / banner.width().max(1) as f32;
    let (w, h) = (
        width.round().max(1.0) as u32,
        height.round().max(1.0) as u32,
    );
    let scaled = imageops::resize(banner, w, h, imageops::FilterType::CatmullRom);
    let top = middle_y - height / 2.0;
    for (bx, by, pixel) in scaled.enumerate_pixels() {
        let (fx, fy) = (left + bx as f32, top + by as f32);
        if fx < 0.0 || fy < 0.0 || pixel.0[3] == 0 {
            continue;
        }
        let (x, y) = (fx as u32, fy as u32);
        if x >= image.width() || y >= image.height() {
            continue;
        }
        let (u, v) = ((bx as f32 + 0.5) / w as f32, (by as f32 + 0.5) / h as f32);
        let fade = smoothstep(BANNER_FADE_X, u)
            * smoothstep(BANNER_FADE_X, 1.0 - u)
            * smoothstep(BANNER_FADE_Y, v)
            * smoothstep(BANNER_FADE_Y, 1.0 - v);
        let free = occupied
            .iter()
            .map(|&center| 1.0 - hex_coverage(x, y, center, apothem + 6.0))
            .fold(1.0, f32::min);
        let strength = BANNER_OPACITY * fade * free;
        if strength > 0.0 {
            blend(image, x, y, *pixel, strength);
        }
    }
}

/// Width of the boss badge in the header (name pill and round head).
fn boss_badge_width(name: &str) -> f32 {
    let name = short_name(name, BOSS_NAME_ROOM, BOSS_NAME_SIZE);
    13.0 + text_width(&name, BOSS_NAME_SIZE) + 12.0 + 2.0 * BOSS_HEAD
}

/// The boss at the right of the header: its name in a pill, the head (or a
/// crop of the banner) round on its right end. `right` is the badge's right
/// edge, `middle` its vertical centre.
fn draw_boss_badge(image: &mut RgbaImage, boss: &BossPicture, right: f32, middle: f32) {
    let name = short_name(&boss.name, BOSS_NAME_ROOM, BOSS_NAME_SIZE);
    let center = (right - BOSS_HEAD, middle);
    let pill_height = 28.0;
    let pill_left = right - boss_badge_width(&boss.name);
    let pill_width = right - BOSS_HEAD - pill_left;
    rounded_rect(
        image,
        (
            pill_left as u32,
            (middle - pill_height / 2.0) as u32,
            pill_width as u32,
            pill_height as u32,
        ),
        pill_height / 2.0,
        Rgba([150, 44, 48, 120]),
    );
    draw_text(
        image,
        pill_left + 13.0,
        middle + 5.5,
        BOSS_NAME_SIZE,
        &name,
        LIGHT,
    );
    if let (BossArt::Yaphalla, Some(head)) = (boss.art, &boss.head) {
        // Brings its own hex frame: whole, like the unit hexes.
        framed_picture(image, head, center, BOSS_HEAD + 2.5);
        return;
    }
    disc(
        image,
        (center.0, center.1 + 3.0),
        BOSS_HEAD + 3.0,
        Rgba([0, 0, 0, 120]),
    );
    disc(image, center, BOSS_HEAD + 2.5, ENEMY_OUTLINE);
    disc(image, center, BOSS_HEAD, Rgba([36, 18, 22, 255]));
    let face = match (&boss.head, &boss.banner) {
        (Some(head), _) => Some((head, false)),
        (None, Some(banner)) => Some((banner, true)),
        (None, None) => None,
    };
    if let Some((picture, from_middle)) = face {
        round_picture(image, picture, center, BOSS_HEAD, from_middle);
    }
}

/// `picture` cropped to a circle of `radius` at `center`: a square from its
/// middle (`from_middle`) or from its upper part (portraits).
fn round_picture(
    image: &mut RgbaImage,
    picture: &RgbaImage,
    center: (f32, f32),
    radius: f32,
    from_middle: bool,
) {
    let side = picture.width().min(picture.height());
    if side == 0 {
        return;
    }
    let x = (picture.width() - side) / 2;
    let y = if from_middle {
        (picture.height() - side) / 2
    } else {
        (picture.height() - side) / 4
    };
    let crop = imageops::crop_imm(picture, x, y, side, side).to_image();
    let edge = (radius * 2.0).round().max(1.0) as u32;
    let scaled = imageops::resize(&crop, edge, edge, imageops::FilterType::CatmullRom);
    let (left, top) = (center.0 - radius, center.1 - radius);
    for (px, py, pixel) in scaled.enumerate_pixels() {
        let (fx, fy) = (left + px as f32 + 0.5, top + py as f32 + 0.5);
        let distance = ((fx - center.0).powi(2) + (fy - center.1).powi(2)).sqrt();
        let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
        if coverage > 0.0 && fx >= 0.0 && fy >= 0.0 {
            blend(image, fx as u32, fy as u32, *pixel, coverage);
        }
    }
}

fn draw_card_title(image: &mut RgbaImage, title: &str, tint: Rgba<u8>) {
    let baseline = CARD_MARGIN + 30.0;
    draw_text(
        image,
        CARD_MARGIN + 2.0,
        baseline + 2.0,
        CARD_TITLE_SIZE,
        title,
        Rgba([0, 0, 0, 150]),
    );
    // Twice, a little apart: a bolder stroke.
    draw_text(
        image,
        CARD_MARGIN + 0.8,
        baseline,
        CARD_TITLE_SIZE,
        title,
        LIGHT,
    );
    draw_text(image, CARD_MARGIN, baseline, CARD_TITLE_SIZE, title, LIGHT);
    fading_line(
        image,
        (CARD_MARGIN, image.width() as f32 - CARD_MARGIN),
        CARD_MARGIN + 44.0,
        shade(tint, 0.1),
    );
}

/// Lets the scene grow to `width`, keeping the board centred.
fn widen(scene: &mut Scene, width: u32) {
    if width <= scene.width {
        return;
    }
    let shift = (width - scene.width) as f32 / 2.0;
    for item in &mut scene.items {
        item.center.0 += shift;
    }
    scene.width = width;
}

/// Makes room for the team comment between title and board and returns its
/// lines; nothing for an empty comment.
fn make_room_for_comment(scene: &mut Scene, comment: &str) -> Vec<String> {
    if comment.trim().is_empty() {
        return Vec::new();
    }
    let width = (scene.width as f32 - 2.0 * CARD_MARGIN).max(MIN_COMMENT_WIDTH);
    let lines = wrap_lines(comment, width - COMMENT_INSET - 16.0, |text| {
        text_width(text, COMMENT_SIZE)
    });
    if lines.is_empty() {
        return lines;
    }
    let extra = comment_height(&lines) + COMMENT_GAP;
    for item in &mut scene.items {
        item.center.1 += extra;
    }
    widen(scene, (width + 2.0 * CARD_MARGIN).ceil() as u32);
    scene.height += extra.ceil() as u32;
    lines
}

fn comment_height(lines: &[String]) -> f32 {
    lines.len() as f32 * COMMENT_LINE + 12.0
}

/// The comment in a rounded note panel with an accent bar and a quote mark.
fn draw_comment(image: &mut RgbaImage, lines: &[String], tint: Rgba<u8>) {
    if lines.is_empty() {
        return;
    }
    let top = CARD_MARGIN + CARD_HEADER - COMMENT_GAP;
    let widest = lines
        .iter()
        .map(|line| text_width(line, COMMENT_SIZE))
        .fold(0.0, f32::max);
    let width = (widest + COMMENT_INSET + 18.0).ceil() as u32;
    let height = comment_height(lines).ceil() as u32;
    let (x, y) = (CARD_MARGIN as u32, top as u32);
    rounded_rect(image, (x, y, width, height), 9.0, Rgba([255, 255, 255, 20]));
    rounded_rect(image, (x, y, 4, height), 2.0, tint);
    draw_text(
        image,
        CARD_MARGIN + 10.0,
        top + 36.0,
        40.0,
        "\u{201C}",
        with_alpha(tint, 0.85),
    );
    for (index, line) in lines.iter().enumerate() {
        let baseline = top + 6.0 + COMMENT_SIZE + index as f32 * COMMENT_LINE;
        let color = shade(MUTED, 0.2);
        draw_text(
            image,
            CARD_MARGIN + COMMENT_INSET,
            baseline,
            COMMENT_SIZE,
            line,
            color,
        );
    }
}

/// The map on the left (then the credit for the boss art, if any), the
/// logo and "ADBHelper" on the right.
fn draw_footer(
    image: &mut RgbaImage,
    map: Option<&str>,
    credit: Option<&str>,
    tint: Rgba<u8>,
    logo: Option<&RgbaImage>,
    hide_logo: bool,
) {
    let (width, height) = (image.width() as f32, image.height() as f32);
    let top = height - FOOTER;
    for x in CARD_MARGIN as u32..(width - CARD_MARGIN) as u32 {
        blend(image, x, top as u32, WHITE, 0.07);
    }
    let middle = top + FOOTER / 2.0 + 1.0;
    let mut left = CARD_MARGIN;
    if let Some(map) = map.filter(|map| !map.is_empty()) {
        hex_fill(image, (CARD_MARGIN + 8.0, middle), 7.0, tint);
        draw_text(image, CARD_MARGIN + 24.0, middle + 5.5, 16.0, map, MUTED);
        left += 24.0 + text_width(map, 16.0) + 18.0;
    }
    if let Some(credit) = credit {
        let color = with_alpha(MUTED, 0.75);
        draw_text(image, left, middle + 4.5, 12.0, credit, color);
    }
    if hide_logo {
        return;
    }
    let label = "ADBHelper";
    let label_width = text_width(label, 16.0);
    let mut right = width - CARD_MARGIN - label_width;
    draw_text(image, right, middle + 5.5, 16.0, label, MUTED);
    if let Some(logo) = logo {
        let logo_height = 30;
        let logo_width = (logo.width() * logo_height / logo.height().max(1)).max(1);
        let scaled = imageops::resize(
            logo,
            logo_width,
            logo_height,
            imageops::FilterType::Triangle,
        );
        right -= logo_width as f32 + 8.0;
        imageops::overlay(image, &scaled, right as i64, (middle - 15.0) as i64);
    }
}

fn render_team(
    team: &Team,
    title: &str,
    options: &ViewOptions,
    style: &PlayerStyle,
    pictures: &Pictures,
    footer: bool,
    fit: Option<(u32, u32)>,
) -> RgbaImage {
    let mut scene = scene(team, options, footer);
    // Every placed unit on a shown tile, asked for once.
    let units: BTreeMap<u8, UnitPicture> = scene
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            Kind::Tile { id, .. } => team
                .units
                .get(id)
                .map(|placed| (*id, (pictures.unit)(&placed.unit))),
            Kind::Artifact { .. } => None,
        })
        .collect();
    // Heroes on the own tiles: their factions give the tint and the strip.
    let mut heroes = 0;
    let mut factions: Vec<&str> = Vec::new();
    for item in &scene.items {
        let Kind::Tile { id, tile } = &item.kind else {
            continue;
        };
        let (Some(unit), Some(placed)) = (units.get(id), team.units.get(id)) else {
            continue;
        };
        if tile.kind == TileKind::Player && matches!(placed.unit, UnitId::Hero(_)) {
            heroes += 1;
            let known = unit
                .faction
                .as_deref()
                .filter(|faction| known_faction_color(faction).is_some());
            factions.extend(known);
        }
    }
    let counts = faction_counts(&factions);
    let tint = counts
        .first()
        .and_then(|(faction, _)| known_faction_color(faction))
        .unwrap_or(FALLBACK_TINT);
    let strip = (heroes > 0).then(|| Strip {
        factions: counts
            .iter()
            .map(|(faction, count)| {
                let icon = pictures.faction_icon.and_then(|icon| icon(faction));
                (faction.clone(), *count, icon)
            })
            .collect(),
        heroes: tr!("comp-picture-heroes", count = heroes),
    });
    let boss = boss_of(team, pictures);
    let badge = boss
        .as_ref()
        .map_or(0.0, |boss| boss_badge_width(&boss.name) + BOSS_GAP);
    let title_width = text_width(title, CARD_TITLE_SIZE);
    let strip_width = strip.as_ref().map_or(0.0, Strip::width);
    if strip.is_some() || boss.is_some() {
        let needed = 2.0 * CARD_MARGIN + title_width + 32.0 + strip_width + badge;
        widen(&mut scene, needed.ceil() as u32);
    }
    let comment = make_room_for_comment(&mut scene, &team.comment);
    if let Some((width, height)) = fit {
        widen(&mut scene, width);
        if height > scene.height {
            // Spare room goes half above, half below the board.
            let shift = (height - scene.height) as f32 / 2.0;
            for item in &mut scene.items {
                item.center.1 += shift;
            }
            scene.height = height;
        }
    }
    let board = extent_of(
        scene
            .items
            .iter()
            .filter(|i| matches!(i.kind, Kind::Tile { .. })),
    );
    let enemy: Vec<(f32, f32)> = scene
        .items
        .iter()
        .filter(|i| matches!(i.kind, Kind::Tile { tile, .. } if tile.kind == TileKind::Enemy))
        .map(|i| i.center)
        .collect();
    let enemy_area = (!enemy.is_empty()).then(|| {
        let top = enemy.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
        let bottom = enemy.iter().map(|c| c.1).fold(f32::NEG_INFINITY, f32::max);
        (top, bottom)
    });
    let enemy_focus = (!enemy.is_empty()).then(|| {
        let n = enemy.len() as f32;
        (
            enemy.iter().map(|c| c.0).sum::<f32>() / n,
            enemy.iter().map(|c| c.1).sum::<f32>() / n,
        )
    });
    let mut image = RgbaImage::from_pixel(scene.width.max(1), scene.height.max(1), BACKGROUND);
    draw_backdrop(
        &mut image,
        tint,
        ((board.0 + board.2) / 2.0, (board.1 + board.3) / 2.0),
        enemy_focus,
    );
    draw_card_title(&mut image, title, tint);
    let header_right = scene.width as f32 - CARD_MARGIN;
    if let Some(boss) = &boss {
        draw_boss_badge(&mut image, boss, header_right, CARD_MARGIN + 17.0);
    }
    if let Some(strip) = &strip {
        strip.draw(&mut image, header_right - badge, CARD_MARGIN + 17.0);
    }
    draw_comment(&mut image, &comment, tint);

    let numbers = team.board.numbers();
    let apothem = HEX * SQRT3 / 2.0 - HEX_GAP / 2.0;
    let unit_color = |id: &u8, outline: Rgba<u8>| {
        units
            .get(id)
            .and_then(|unit| unit.faction.as_deref())
            .and_then(known_faction_color)
            .unwrap_or(outline)
    };
    // Shadows and glows first, so no hex is covered by a neighbour's.
    for item in &scene.items {
        let Kind::Tile { id, tile } = &item.kind else {
            continue;
        };
        if units.contains_key(id) {
            let (_, outline) = tile_style(*tile, style);
            let (x, y) = item.center;
            hex_halo(&mut image, (x, y + 6.0), apothem, 10.0, BLACK, 0.6);
            let glow = unit_color(id, outline);
            hex_halo(&mut image, item.center, apothem, 13.0, glow, 0.5);
        }
    }
    for item in &scene.items {
        let center = item.center;
        let Kind::Tile { id, tile } = &item.kind else {
            continue;
        };
        let (fill, outline) = tile_style(*tile, style);
        let placed = units.get(id);
        if let Some(fill) = fill {
            let free_own = placed.is_none() && tile.kind == TileKind::Player;
            let fill = if free_own {
                mix(fill, BLACK, 0.45)
            } else {
                fill
            };
            hex_fill_shaded(&mut image, center, apothem, fill, 0.16);
            if placed.is_none() {
                let strength = if free_own { 0.34 } else { 0.14 };
                hex_inner_glow(&mut image, center, apothem - 1.0, 12.0, outline, strength);
            }
            let ring = if free_own {
                with_alpha(outline, 0.7)
            } else {
                outline
            };
            hex_ring_shaded(&mut image, center, apothem, RING, ring);
        } else {
            hex_ring(&mut image, center, apothem, 2.0, outline);
        }
        if let Some(unit) = placed {
            if let Some(hex) = &unit.hex {
                framed_picture(&mut image, hex, center, apothem * 2.0 / SQRT3);
            } else {
                hex_fill(
                    &mut image,
                    center,
                    apothem - RING,
                    faction_backdrop(unit.faction.as_deref()).unwrap_or(PLACEHOLDER),
                );
                match &unit.portrait {
                    Some(portrait) => {
                        hex_picture(&mut image, portrait, center, apothem - RING, true);
                    }
                    None => name_in_hex(&mut image, center, apothem - RING, &unit.name, 13.0),
                }
                hex_ring_shaded(&mut image, center, apothem, RING, outline);
            }
        }
    }
    if let Some(banner) = boss.as_ref().and_then(|boss| boss.banner.as_ref()) {
        let occupied: Vec<(f32, f32)> = scene
            .items
            .iter()
            .filter(|item| matches!(&item.kind, Kind::Tile { id, .. } if units.contains_key(id)))
            .map(|item| item.center)
            .collect();
        // As wide as the card; the edges fade out anyway.
        let (left, right) = (0.0, image.width() as f32);
        let middle = match enemy_area {
            // Over the enemy side.
            Some((top, bottom)) => (top + bottom) / 2.0,
            // Over the upper part of the board.
            None => {
                let height = (right - left) * banner.height() as f32 / banner.width().max(1) as f32;
                board.1 - HEX + height * 0.42
            }
        };
        draw_banner(
            &mut image,
            banner,
            (left, right),
            middle,
            &occupied,
            apothem,
        );
        // The frames of the empty tiles again on top: the boss stands in
        // the field instead of covering it.
        for item in &scene.items {
            let Kind::Tile { id, tile } = &item.kind else {
                continue;
            };
            let (fill, outline) = tile_style(*tile, style);
            if fill.is_some() && !units.contains_key(id) {
                let ring = if tile.kind == TileKind::Player {
                    with_alpha(outline, 0.7)
                } else {
                    outline
                };
                hex_ring_shaded(&mut image, item.center, apothem, RING, ring);
            }
        }
    }
    // Labels and markers last, so no later hex can cut into them.
    for item in &scene.items {
        let center = item.center;
        let Kind::Tile { id, tile } = &item.kind else {
            continue;
        };
        let placed = units.get(id);
        if let Some(unit) = placed {
            name_pill(
                &mut image,
                center.0,
                center.1 + HEX * 0.52,
                &unit.name,
                NAME_SIZE,
                NAME_PILL_WIDTH - 14.0,
            );
        }
        if let Some(number) = numbers.get(id).filter(|_| options.numbers) {
            let text = number.to_string();
            if placed.is_some() {
                let badge = (center.0 - 28.0, center.1 - 26.0);
                disc(&mut image, badge, 9.5, Rgba([5, 7, 11, 215]));
                centered_text(&mut image, badge.0, badge.1 + 4.0, 11.0, &text, LIGHT);
            } else {
                let baseline = center.1 + HEX * 0.55;
                let color = with_alpha(MUTED, 0.8);
                centered_text(&mut image, center.0, baseline, 14.0, &text, color);
            }
        }
        if tile.hero_swap && matches!(tile.kind, TileKind::Player | TileKind::Enemy) {
            swap_symbol(&mut image, (center.0 + 14.0, center.1 - 26.0));
        }
    }
    draw_artifacts(&mut image, &scene, pictures, tint);
    if footer {
        let map = pictures.map_name.map(|name| name(&team.map));
        let credit = boss_credit(
            boss.as_ref()
                .filter(|boss| boss.has_art())
                .map(|boss| boss.art),
        );
        draw_footer(
            &mut image,
            map.as_deref(),
            credit,
            tint,
            pictures.logo.as_ref(),
            options.hide_logo,
        );
    }
    image
}

/// The artifacts in slots of their own: a glow, the picture, the name under
/// it. Empty slots (when shown) are faint outlines.
fn draw_artifacts(image: &mut RgbaImage, scene: &Scene, pictures: &Pictures, tint: Rgba<u8>) {
    for item in &scene.items {
        let Kind::Artifact { slot, side, .. } = &item.kind else {
            continue;
        };
        let center = item.center;
        let apothem = item.radius * SQRT3 / 2.0 - HEX_GAP / 2.0;
        let color = if *side == 0 { tint } else { ENEMY_OUTLINE };
        let Some(key) = slot else {
            hex_fill_shaded(image, center, apothem, Rgba([14, 16, 22, 255]), 0.1);
            hex_inner_glow(image, center, apothem, 10.0, GRID_LINE, 0.5);
            hex_ring(image, center, apothem, 2.0, GRID_LINE);
            continue;
        };
        hex_halo(image, (center.0, center.1 + 5.0), apothem, 9.0, BLACK, 0.6);
        hex_halo(image, center, apothem, 14.0, color, 0.45);
        let name = artifacts()
            .iter()
            .find(|a| &a.key == key)
            .map_or(key.as_str(), |a| a.name.as_str());
        if let Some(picture) = (pictures.artifact)(key) {
            // The picture carries its own frame.
            hex_fill(image, center, apothem, PANEL);
            framed_picture(image, &picture, center, apothem * 2.0 / SQRT3);
        } else {
            hex_fill_shaded(image, center, apothem, PANEL, 0.16);
            name_in_hex(image, center, apothem, name, 11.0);
            hex_ring_shaded(image, center, apothem, 2.0, FRAME_COLOR);
        }
        name_pill(
            image,
            center.0,
            center.1 + item.radius + 4.0,
            name,
            12.0,
            item.radius * SQRT3 + 20.0,
        );
    }
}

/// One team on its board. `title` is written on top, the team's comment
/// under it. Ascension and EX level never show here.
pub fn team_picture(
    team: &Team,
    title: &str,
    options: &ViewOptions,
    style: &PlayerStyle,
    pictures: &Pictures,
) -> RgbaImage {
    render_team(team, title, options, style, pictures, true, None)
}

/// Every team that has something in it, up to five per row, each as its own
/// card (name, comment, board) in the order of the tabs. `None` when all
/// teams are empty. Options and style are those saved in `comp`.
pub fn all_teams_picture(comp: &Comp, pictures: &Pictures) -> Option<RgbaImage> {
    let teams: Vec<(String, &Team)> = comp
        .teams
        .iter()
        .enumerate()
        .filter(|(_, team)| !team.is_empty())
        .map(|(index, team)| (team.title(index), team))
        .collect();
    let draw = |fit: Option<(u32, u32)>| -> Vec<RgbaImage> {
        teams
            .iter()
            .map(|(title, team)| {
                let (options, style) = (&comp.options, &comp.style);
                render_team(team, title, options, style, pictures, false, fit)
            })
            .collect()
    };
    let mut cells = draw(None);
    let cell_width = cells.iter().map(RgbaImage::width).max()?;
    let cell_height = cells.iter().map(RgbaImage::height).max()?;
    // Every card as large as the largest, so the backgrounds line up.
    if cells
        .iter()
        .any(|cell| cell.width() != cell_width || cell.height() != cell_height)
    {
        cells = draw(Some((cell_width, cell_height)));
    }
    let columns = cells.len().min(TEAMS_PER_ROW) as u32;
    let rows = cells.len().div_ceil(TEAMS_PER_ROW) as u32;
    let credit = boss_credit(teams.iter().filter_map(|(_, team)| {
        boss_of(team, pictures)
            .filter(BossPicture::has_art)
            .map(|boss| boss.art)
    }));
    let boss_art = credit.is_some();
    let footer = if comp.options.hide_logo && !boss_art {
        0
    } else {
        FOOTER as u32
    };
    let mut image = RgbaImage::from_pixel(
        columns * cell_width,
        rows * cell_height + footer,
        SWATCH_BOTTOM,
    );
    for (index, cell) in cells.iter().enumerate() {
        let column = (index % TEAMS_PER_ROW) as u32;
        let row = (index / TEAMS_PER_ROW) as u32;
        let (x, y) = (column * cell_width, row * cell_height);
        imageops::replace(&mut image, cell, i64::from(x), i64::from(y));
        // A fine line between the cards.
        if column > 0 {
            for line in y..y + cell_height {
                blend(&mut image, x, line, WHITE, 0.08);
            }
        }
    }
    if footer > 0 {
        draw_footer(
            &mut image,
            None,
            credit,
            FALLBACK_TINT,
            pictures.logo.as_ref(),
            comp.options.hide_logo,
        );
    }
    Some(image)
}

// ----------------------------------------------------------- ascension

/// The units of a team in their numbering order: title, then a row of
/// portraits (in hexes, or on cards when `card`; ten per row at most) with
/// name, ascension badge and EX level. No board.
pub fn ascension_picture(
    team: &Team,
    title: &str,
    card: bool,
    hide_logo: bool,
    pictures: &Pictures,
) -> RgbaImage {
    let numbers = team.board.numbers();
    let mut ids: Vec<u8> = team.units.keys().copied().collect();
    ids.sort_by_key(|id| numbers.get(id).copied().unwrap_or(u32::MAX));
    let cell_width = TILE as f32 + 12.0;
    let picture_height = if card {
        TILE_HEIGHT as f32
    } else {
        ASC_HEX * 2.0
    };
    let cell_height = picture_height + 56.0;
    let columns = ids.len().clamp(1, ROW_LIMIT);
    let rows = ids.len().div_ceil(ROW_LIMIT).max(1);
    let title_room = text_width(title, TITLE_SIZE) + 2.0 * MARGIN;
    let width = (columns as f32 * cell_width + 2.0 * MARGIN)
        .max(title_room)
        .ceil() as u32;
    let height = (rows as f32 * cell_height + 2.0 * MARGIN + TITLE_HEIGHT + FOOTER).ceil() as u32;
    let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
    draw_title(&mut image, title);
    let row_start = (width as f32 - columns as f32 * cell_width) / 2.0;
    for (index, id) in ids.iter().enumerate() {
        let Some(placed) = team.units.get(id) else {
            continue;
        };
        let unit = (pictures.unit)(&placed.unit);
        let ascension = placed.ascension.as_deref();
        let badge = ascension.and_then(tier_badge);
        let gold = ascension.is_some_and(is_supreme_plus);
        let x =
            row_start + (index % ROW_LIMIT) as f32 * cell_width + (cell_width - TILE as f32) / 2.0;
        let y = MARGIN + TITLE_HEIGHT + (index / ROW_LIMIT) as f32 * cell_height;
        if card {
            let hero = BoxHero {
                name: unit.name,
                portrait: unit.portrait,
                supreme_plus: gold,
                badge,
                ex_level: placed.ex_level,
                faction: unit.faction.clone().unwrap_or_default(),
            };
            draw_hero(&mut image, &hero, x as u32, y as u32);
            continue;
        }
        let apothem = ASC_HEX * SQRT3 / 2.0;
        let center = (x + TILE as f32 / 2.0, y + ASC_HEX);
        if let Some(hex) = &unit.hex {
            framed_picture(&mut image, hex, center, ASC_HEX);
            if gold {
                hex_ring(&mut image, center, apothem + 2.0, 2.0, GOLD);
            }
        } else {
            hex_fill(
                &mut image,
                center,
                apothem,
                faction_backdrop(unit.faction.as_deref()).unwrap_or(PLACEHOLDER),
            );
            match &unit.portrait {
                Some(portrait) => hex_picture(&mut image, portrait, center, apothem - RING, true),
                None => name_in_hex(&mut image, center, apothem - RING, &unit.name, 13.0),
            }
            let ring = if gold { GOLD } else { FRAME_COLOR };
            hex_ring(&mut image, center, apothem, RING, ring);
        }
        if let Some(badge) = badge {
            let width = text_width(badge, TEXT_SIZE).ceil() as u32 + 14;
            rounded_rect(
                &mut image,
                (x as u32 + 4, y as u32 + 2, width, 22),
                11.0,
                BADGE,
            );
            let color = if gold { GOLD } else { LIGHT };
            draw_text(&mut image, x + 11.0, y + 18.0, TEXT_SIZE, badge, color);
        }
        let baseline = y + ASC_HEX * 2.0 + 24.0;
        draw_label(
            &mut image,
            &unit.name,
            placed.ex_level,
            (x, TILE as f32),
            baseline,
        );
    }
    if !hide_logo {
        draw_logo(&mut image, &pictures.logo);
    }
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::team::Placed;

    fn pictures<'a>(
        unit: &'a dyn Fn(&UnitId) -> UnitPicture,
        artifact: &'a dyn Fn(&str) -> Option<RgbaImage>,
    ) -> Pictures<'a> {
        Pictures {
            unit,
            artifact,
            logo: None,
            faction_icon: None,
            map_name: None,
            boss: None,
        }
    }

    fn named(id: &UnitId) -> UnitPicture {
        let (UnitId::Hero(name) | UnitId::Special(name)) = id;
        UnitPicture {
            name: name.clone(),
            portrait: None,
            faction: None,
            hex: None,
        }
    }

    fn no_artifact(_: &str) -> Option<RgbaImage> {
        None
    }

    fn placed(unit: &str, ascension: Option<&str>) -> Placed {
        Placed {
            unit: UnitId::Hero(unit.into()),
            ascension: ascension.map(str::to_owned),
            ex_level: ascension.map(|_| 10),
        }
    }

    fn team_with_unit(ascension: Option<&str>) -> Team {
        let mut team = Team::new();
        team.units.insert(1, placed("Natsu Dragneel", ascension));
        team
    }

    fn plain() -> ViewOptions {
        ViewOptions {
            enemy: true,
            ..ViewOptions::default()
        }
    }

    #[test]
    fn only_the_player_side_is_drawn_without_enemy() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let team = Team::new();
        let style = PlayerStyle::default();
        let with = team_picture(&team, "Team A1", &plain(), &style, &pictures);
        let without = team_picture(
            &team,
            "Team A1",
            &ViewOptions {
                enemy: false,
                ..plain()
            },
            &style,
            &pictures,
        );
        assert!(without.height() < with.height());
    }

    #[test]
    fn a_unit_without_portrait_shows_its_name() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let options = plain();
        let team = team_with_unit(None);
        let image = team_picture(&team, "T", &options, &PlayerStyle::default(), &pictures);
        let scene = scene(&team, &options, true);
        let center = scene
            .items
            .iter()
            .find_map(|item| match item.kind {
                Kind::Tile { id: 1, .. } => Some(item.center),
                _ => None,
            })
            .expect("tile 1");
        let mut light = 0;
        for y in (center.1 as u32 - 20)..(center.1 as u32 + 20) {
            for x in (center.0 as u32 - 40)..(center.0 as u32 + 40) {
                let pixel = image.get_pixel(x, y).0;
                assert_ne!(pixel, BACKGROUND.0);
                if pixel[0] > 150 && pixel[1] > 150 && pixel[2] > 150 {
                    light += 1;
                }
            }
        }
        assert!(light > 20, "name text expected, found {light} light pixels");
    }

    #[test]
    fn the_share_picture_never_shows_ascension() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let style = PlayerStyle::default();
        let plain_team = team_picture(&team_with_unit(None), "T", &plain(), &style, &pictures);
        let ascended = team_picture(
            &team_with_unit(Some("Paragon 4")),
            "T",
            &plain(),
            &style,
            &pictures,
        );
        assert_eq!(plain_team.as_raw(), ascended.as_raw());
        let card = ascension_picture(
            &team_with_unit(Some("Paragon 4")),
            "T",
            true,
            false,
            &pictures,
        );
        let card_plain = ascension_picture(&team_with_unit(None), "T", true, false, &pictures);
        assert_ne!(card.as_raw(), card_plain.as_raw());
    }

    #[test]
    fn the_ascension_picture_can_leave_out_the_logo() {
        let hexes = std::env::var("ADBHELPER_SAMPLE_HEXES").unwrap_or_default();
        let unit = |id: &UnitId| {
            let hex = match id {
                UnitId::Hero(id) => format!("{hexes}/heroes/{id}.png"),
                UnitId::Special(key) => format!("{hexes}/units/{key}.png"),
            };
            UnitPicture {
                hex: image::open(hex).ok().map(|image| image.to_rgba8()),
                ..named(id)
            }
        };
        let artifact = no_artifact;
        let mut pictures = pictures(&unit, &artifact);
        pictures.logo = load_logo();
        let team = team_with_unit(Some("Elite"));
        let with = ascension_picture(&team, "T", true, false, &pictures);
        let without = ascension_picture(&team, "T", true, true, &pictures);
        assert_eq!(with.dimensions(), without.dimensions());
        assert_ne!(with.as_raw(), without.as_raw());
    }

    fn comp_with(teams: usize) -> Comp {
        let mut comp = Comp::new();
        while comp.teams.len() < teams {
            comp.add_team();
        }
        for team in comp.teams.iter_mut().take(teams) {
            team.units.insert(1, placed("Natsu", None));
        }
        comp
    }

    #[test]
    fn all_teams_wrap_after_five() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let five = all_teams_picture(&comp_with(5), &pictures).unwrap();
        let fifteen = all_teams_picture(&comp_with(15), &pictures).unwrap();
        let single = team_picture(
            &Team::new(),
            "Team A1",
            &ViewOptions::default(),
            &PlayerStyle::default(),
            &pictures,
        );
        assert_eq!(fifteen.width(), five.width());
        assert_eq!(five.width() % 5, 0);
        assert!(five.width() >= 5 * single.width() - 5 * 40);
        let row = (five.height() - FOOTER as u32) as f32;
        let three_rows = (fifteen.height() - FOOTER as u32) as f32;
        assert!((three_rows - 3.0 * row).abs() < 1.0);
    }

    #[test]
    fn the_comment_is_drawn_under_the_title() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let style = PlayerStyle::default();
        let mut team = team_with_unit(None);
        let without = team_picture(&team, "Push", &plain(), &style, &pictures);
        team.comment = "Burst the backline first\nthen the healer".into();
        let with = team_picture(&team, "Push", &plain(), &style, &pictures);
        assert_eq!(with.width(), without.width());
        assert!(with.height() >= without.height() + 2 * COMMENT_LINE as u32);
        // Right under the title: the board starts there without a comment,
        // the comment's first line with one.
        let band = |image: &RgbaImage, rows: u32| -> Vec<Rgba<u8>> {
            let top = (CARD_MARGIN + CARD_HEADER - COMMENT_GAP) as u32;
            (top..top + rows)
                .flat_map(|y| (0..image.width()).map(move |x| (x, y)))
                .map(|(x, y)| *image.get_pixel(x, y))
                .collect()
        };
        let line = COMMENT_LINE as u32;
        assert_ne!(band(&with, 2 * line), band(&without, 2 * line));
        let light = |image: &RgbaImage| {
            band(image, line)
                .iter()
                .filter(|p| p.0[..3].iter().all(|c| *c > 120))
                .count()
        };
        assert!(light(&with) > light(&without) + 20, "comment text expected");
        // Blank comments draw nothing.
        team.comment = " \n ".into();
        let blank = team_picture(&team, "Push", &plain(), &style, &pictures);
        assert_eq!(blank.as_raw(), without.as_raw());
    }

    #[test]
    fn all_teams_show_names_and_comments() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let plain_comp = comp_with(2);
        let mut commented = plain_comp.clone();
        commented.teams[1].comment = "Second team note".into();
        let a = all_teams_picture(&plain_comp, &pictures).unwrap();
        let b = all_teams_picture(&commented, &pictures).unwrap();
        assert!(b.height() > a.height());
        commented.teams[0].name = "Push".into();
        let c = all_teams_picture(&commented, &pictures).unwrap();
        assert_ne!(b.as_raw(), c.as_raw());
    }

    #[test]
    fn comments_wrap_at_words_and_inside_long_words() {
        let measure = |text: &str| text.chars().count() as f32;
        assert_eq!(
            wrap_lines("one two three\n\nfour", 7.0, measure),
            ["one two", "three", "", "four"]
        );
        assert_eq!(
            wrap_lines("abcdefghij", 4.0, measure),
            ["abcd", "efgh", "ij"]
        );
        assert_eq!(wrap_lines("\n  \nx\n\n", 4.0, measure), ["x"]);
        assert!(wrap_lines("   ", 4.0, measure).is_empty());
    }

    #[test]
    fn an_empty_comp_has_no_all_teams_picture() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        assert!(all_teams_picture(&Comp::new(), &pictures).is_none());
    }

    #[test]
    fn a_hero_swap_tile_shows_its_symbol() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let style = PlayerStyle::default();
        let mut team = Team::new();
        let plain_image = team_picture(&team, "T", &plain(), &style, &pictures);
        team.board.paint(4, crate::comp::Brush::HeroSwap);
        let marked = team_picture(&team, "T", &plain(), &style, &pictures);
        let differing = plain_image
            .pixels()
            .zip(marked.pixels())
            .filter(|(a, b)| a != b)
            .count();
        assert!(differing > 30, "symbol expected, {differing} pixels differ");
    }

    #[test]
    fn inverting_keeps_the_size() {
        let (unit, artifact) = (named, no_artifact);
        let pictures = pictures(&unit, &artifact);
        let style = PlayerStyle::default();
        let team = team_with_unit(None);
        let normal = team_picture(&team, "T", &plain(), &style, &pictures);
        let turned = team_picture(
            &team,
            "T",
            &ViewOptions {
                inverted: true,
                ..plain()
            },
            &style,
            &pictures,
        );
        assert_eq!(normal.dimensions(), turned.dimensions());
        assert_ne!(normal.as_raw(), turned.as_raw());
    }

    fn test_boss(key: &str) -> Option<BossPicture> {
        (key == "novik").then(|| BossPicture {
            name: "Novik".into(),
            banner: Some(RgbaImage::from_pixel(728, 228, Rgba([40, 255, 40, 255]))),
            head: Some(RgbaImage::from_pixel(44, 60, Rgba([40, 40, 255, 255]))),
            art: BossArt::GachaGg,
        })
    }

    #[test]
    fn the_credit_names_the_source_of_the_boss_art() {
        assert_eq!(boss_credit([]), None);
        assert_eq!(
            boss_credit([BossArt::GachaGg, BossArt::GachaGg]),
            Some(tr!("comp-picture-boss-credit"))
        );
        assert_eq!(
            boss_credit([BossArt::Yaphalla]),
            Some(tr!("comp-picture-boss-credit-yaphalla"))
        );
        assert_eq!(
            boss_credit([BossArt::Yaphalla, BossArt::GachaGg]),
            Some(tr!("comp-picture-boss-credit-both"))
        );
    }

    #[test]
    fn a_yaphalla_head_is_drawn_whole_not_round() {
        let draw = |art: BossArt| {
            let mut image = RgbaImage::from_pixel(200, 80, Rgba([0, 0, 0, 255]));
            let boss = BossPicture {
                name: "Glyphshade".into(),
                banner: None,
                head: Some(RgbaImage::from_pixel(36, 40, Rgba([40, 40, 255, 255]))),
                art,
            };
            draw_boss_badge(&mut image, &boss, 190.0, 40.0);
            image
        };
        // The corner of the head's square: outside the round crop, inside
        // the whole picture.
        let corner = (190.0 - 2.0 * BOSS_HEAD + 2.0, 40.0 - BOSS_HEAD + 1.0);
        let blue = |image: &RgbaImage| {
            let pixel = image.get_pixel(corner.0 as u32, corner.1 as u32);
            pixel.0[2] > 200 && pixel.0[0] < 100
        };
        assert!(blue(&draw(BossArt::Yaphalla)));
        assert!(!blue(&draw(BossArt::GachaGg)));
    }

    fn greenish(pixel: &Rgba<u8>) -> bool {
        let [r, g, b, _] = pixel.0.map(i32::from);
        g > r + 40 && g > b + 40
    }

    #[test]
    fn a_boss_shows_over_the_enemy_side_and_in_the_header_but_never_on_units() {
        let (unit, artifact) = (named, no_artifact);
        let mut with_lookup = pictures(&unit, &artifact);
        with_lookup.boss = Some(&test_boss);
        let style = PlayerStyle::default();
        let plain_team = team_with_unit(None);
        let mut boss_team = plain_team.clone();
        boss_team.boss = Some("novik".into());
        let without = team_picture(&plain_team, "A", &plain(), &style, &with_lookup);
        let with = team_picture(&boss_team, "A", &plain(), &style, &with_lookup);
        assert_eq!(with.dimensions(), without.dimensions());
        let (unit_x, unit_y) = tile_center(&plain_team, 1);
        let board_top = (CARD_MARGIN + CARD_HEADER) as u32;
        let middle = with.height() / 2;
        assert!((unit_y as u32) > middle, "the unit stands on the own side");
        // The banner shows on the enemy side (upper part of the board).
        let green = (board_top..middle)
            .flat_map(|y| (0..with.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| greenish(with.get_pixel(x, y)))
            .count();
        assert!(green > 500, "{green} banner pixels");
        assert!(!(0..without.height())
            .flat_map(|y| (0..without.width()).map(move |x| (x, y)))
            .any(|(x, y)| greenish(without.get_pixel(x, y))));
        // The unit is not covered.
        for dy in -20..=20 {
            for dx in -20..=20 {
                let (x, y) = ((unit_x as i32 + dx) as u32, (unit_y as i32 + dy) as u32);
                assert_eq!(with.get_pixel(x, y), without.get_pixel(x, y));
            }
        }
        // The head in the header, at the right.
        let header = (CARD_MARGIN as u32..board_top)
            .flat_map(|y| (with.width() / 2..with.width()).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let [r, g, b, _] = with.get_pixel(x, y).0;
                b > 200 && r < 90 && g < 90
            })
            .count();
        assert!(header > 300, "{header} head pixels");
        // The credit in the footer.
        let footer = (with.height() - FOOTER as u32..with.height())
            .flat_map(|y| (0..with.width()).map(move |x| (x, y)))
            .any(|(x, y)| with.get_pixel(x, y) != without.get_pixel(x, y));
        assert!(footer, "the footer credits the boss art");
    }

    #[test]
    fn without_a_boss_the_picture_stays_as_it_was() {
        let (unit, artifact) = (named, no_artifact);
        let no_lookup = pictures(&unit, &artifact);
        let mut with_lookup = pictures(&unit, &artifact);
        with_lookup.boss = Some(&test_boss);
        let style = PlayerStyle::default();
        let team = team_with_unit(None);
        let before = team_picture(&team, "A", &plain(), &style, &no_lookup);
        assert_eq!(
            team_picture(&team, "A", &plain(), &style, &with_lookup),
            before
        );
        // A boss the list does not know draws nothing either.
        let mut unknown = team.clone();
        unknown.boss = Some("gone".into());
        assert_eq!(
            team_picture(&unknown, "A", &plain(), &style, &with_lookup),
            before
        );
        let mut comp = Comp::new();
        comp.teams = vec![team.clone(), team];
        assert_eq!(
            all_teams_picture(&comp, &with_lookup),
            all_teams_picture(&comp, &no_lookup)
        );
    }

    #[test]
    fn all_teams_credit_the_boss_art_even_without_logo() {
        let (unit, artifact) = (named, no_artifact);
        let mut with_lookup = pictures(&unit, &artifact);
        with_lookup.boss = Some(&test_boss);
        let mut comp = Comp::new();
        comp.options.hide_logo = true;
        let mut team = team_with_unit(None);
        comp.teams = vec![team.clone()];
        let plain_height = all_teams_picture(&comp, &with_lookup).unwrap().height();
        team.boss = Some("novik".into());
        comp.teams = vec![team];
        let with = all_teams_picture(&comp, &with_lookup).unwrap();
        assert_eq!(with.height(), plain_height + FOOTER as u32);
    }

    fn tile_center(team: &Team, id: u8) -> (f32, f32) {
        scene(team, &plain(), true)
            .items
            .iter()
            .find_map(|item| match &item.kind {
                Kind::Tile { id: tile, .. } if *tile == id => Some(item.center),
                _ => None,
            })
            .expect("tile")
    }

    #[test]
    fn a_hero_with_a_faction_gets_its_colour_behind_the_portrait() {
        let plain_hero = |id: &UnitId| UnitPicture {
            faction: None,
            ..named(id)
        };
        let wilder = |id: &UnitId| UnitPicture {
            faction: Some("Wilder".into()),
            ..named(id)
        };
        let unknown = |id: &UnitId| UnitPicture {
            faction: Some("Nowhere".into()),
            ..named(id)
        };
        let artifact = no_artifact;
        let team = team_with_unit(None);
        let draw = |unit: &dyn Fn(&UnitId) -> UnitPicture| {
            let pictures = pictures(unit, &artifact);
            team_picture(&team, "T", &plain(), &PlayerStyle::default(), &pictures)
        };
        let (neutral, green, other) = (draw(&plain_hero), draw(&wilder), draw(&unknown));
        let (cx, cy) = tile_center(&team, 1);
        // Inside the hex, away from the name text in the middle.
        let (x, y) = ((cx - HEX * 0.6) as u32, (cy - HEX * 0.1) as u32);
        assert_ne!(neutral.get_pixel(x, y), green.get_pixel(x, y));
        assert_eq!(neutral.get_pixel(x, y), other.get_pixel(x, y));
        assert_eq!(
            Some(*green.get_pixel(x, y)),
            faction_backdrop(Some("Wilder"))
        );
    }

    #[test]
    fn a_framed_artifact_picture_is_drawn_whole_with_its_aspect() {
        let red = Rgba([200, 20, 20, 255]);
        let tall = |_: &str| Some(RgbaImage::from_pixel(180, 200, red));
        let unit = named;
        let mut team = Team::new();
        team.artifacts[0][0] = Some("blazing".into());
        let pictures = pictures(&unit, &tall);
        let image = team_picture(&team, "T", &plain(), &PlayerStyle::default(), &pictures);
        let (cx, cy) = scene(&team, &plain(), true)
            .items
            .iter()
            .find_map(|item| match &item.kind {
                Kind::Artifact { slot: Some(_), .. } => Some(item.center),
                _ => None,
            })
            .expect("artifact slot");
        let height = (ART_PIC * SQRT3 / 2.0 - HEX_GAP / 2.0) * 4.0 / SQRT3;
        let half_width = height * 0.9 / 2.0;
        assert_eq!(*image.get_pixel(cx as u32, cy as u32), red);
        // Whole picture, no hex clipping: the corner of its box is filled.
        let corner = (
            (cx + half_width - 3.0) as u32,
            (cy - height / 2.0 + 3.0) as u32,
        );
        assert_eq!(*image.get_pixel(corner.0, corner.1), red);
        // Aspect kept, no stretching: just outside the width is not the picture.
        let outside = ((cx + half_width + 3.0) as u32, cy as u32);
        assert_ne!(*image.get_pixel(outside.0, outside.1), red);
    }

    #[test]
    fn a_unit_with_a_hex_picture_is_drawn_from_it() {
        let blue = Rgba([20, 60, 200, 255]);
        let with_hex = |id: &UnitId| UnitPicture {
            hex: Some(RgbaImage::from_pixel(180, 199, blue)),
            ..named(id)
        };
        let artifact = no_artifact;
        let team = team_with_unit(None);
        let pictures = pictures(&with_hex, &artifact);
        let image = team_picture(&team, "T", &plain(), &PlayerStyle::default(), &pictures);
        let (cx, cy) = tile_center(&team, 1);
        assert_eq!(*image.get_pixel(cx as u32, cy as u32), blue);
        // No ring over the picture: a point near the hex edge keeps its colour.
        let near_edge = (cx as u32, (cy - HEX * 0.8) as u32);
        assert_eq!(*image.get_pixel(near_edge.0, near_edge.1), blue);
    }

    /// Writes a sample picture to `ADBHELPER_SAMPLE_PICTURE` for a look.
    #[test]
    #[ignore = "writes a file for a visual check"]
    fn sample_comp_picture() {
        let path = std::env::var("ADBHELPER_SAMPLE_PICTURE").expect("ADBHELPER_SAMPLE_PICTURE");
        let hexes = std::env::var("ADBHELPER_SAMPLE_HEXES").unwrap_or_default();
        let unit = |id: &UnitId| {
            let hex = match id {
                UnitId::Hero(id) => format!("{hexes}/heroes/{id}.png"),
                UnitId::Special(key) => format!("{hexes}/units/{key}.png"),
            };
            UnitPicture {
                hex: image::open(hex).ok().map(|image| image.to_rgba8()),
                ..named(id)
            }
        };
        let artifact = no_artifact;
        let mut pictures = pictures(&unit, &artifact);
        pictures.logo = load_logo();
        let mut team = Team::new();
        let names = [
            "natsu-dragneel",
            "lucy-heartfilia",
            "lily-may",
            "lucca",
            "galahad",
        ];
        for (index, name) in names.iter().enumerate() {
            team.units
                .insert(index as u8 * 2 + 1, placed(name, Some("Paragon 4")));
        }
        team.units.insert(
            44,
            Placed {
                unit: UnitId::Special("zanie-turret".into()),
                ascension: None,
                ex_level: None,
            },
        );
        team.board.paint(2, crate::comp::Brush::HeroSwap);
        team.board.paint(21, crate::comp::Brush::HeroSwap);
        team.artifacts[0][0] = Some("blazing".into());
        let options = ViewOptions {
            enemy: true,
            grid: true,
            ..ViewOptions::default()
        };
        let style = PlayerStyle {
            background: 1,
            outline: 5,
        };
        let board = team_picture(&team, "Team A1", &options, &style, &pictures);
        let row = ascension_picture(&team, "Team A1", false, false, &pictures);
        let mut sheet = RgbaImage::from_pixel(
            board.width().max(row.width()),
            board.height() + row.height(),
            BACKGROUND,
        );
        imageops::replace(&mut sheet, &board, 0, 0);
        imageops::replace(&mut sheet, &row, 0, i64::from(board.height()));
        sheet.save(path).expect("save");
    }

    #[test]
    #[ignore = "writes files for a visual check"]
    fn sample_design_pictures() {
        let assets = std::env::var("ADBHELPER_SAMPLE_ASSETS").expect("ADBHELPER_SAMPLE_ASSETS");
        let out = std::env::var("ADBHELPER_SAMPLE_DIR").expect("ADBHELPER_SAMPLE_DIR");
        let heroes = [
            ("aliceth", "Wilder"),
            ("alna", "Wilder"),
            ("alsa", "Graveborn"),
            ("aneva", "Lightbearer"),
            ("antandra", "Wilder"),
            ("arden", "Mauler"),
            ("aster", "Celestial"),
        ];
        let unit = |id: &UnitId| {
            let UnitId::Hero(key) = id else {
                return named(id);
            };
            let faction = heroes
                .iter()
                .find(|(h, _)| h == key)
                .map(|(_, f)| (*f).to_owned());
            let mut name = key.clone();
            name[..1].make_ascii_uppercase();
            UnitPicture {
                name,
                faction,
                hex: image::open(format!("{assets}/hexes/heroes/{key}.png"))
                    .ok()
                    .map(|image| image.to_rgba8()),
                ..named(id)
            }
        };
        let artifact = |key: &str| {
            image::open(format!("{assets}/comp/artifacts/{key}.png"))
                .ok()
                .map(|image| image.to_rgba8())
        };
        let icon = |faction: &str| {
            image::open(format!("{assets}/factions/{}.png", faction.to_lowercase()))
                .ok()
                .map(|image| image.to_rgba8())
        };
        let map = |key: &str| format!("Map: {key}");
        let mut pictures = pictures(&unit, &artifact);
        pictures.logo = load_logo();
        pictures.faction_icon = Some(&icon);
        pictures.map_name = Some(&map);
        let own: Vec<u8> = grid()
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| Team::new().board.tile(*id).kind == TileKind::Player)
            .collect();
        let enemy: Vec<u8> = grid()
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| Team::new().board.tile(*id).kind == TileKind::Enemy)
            .collect();
        let team = |name: &str, comment: &str, take: usize, shift: usize| {
            let mut team = Team::new();
            team.name = name.into();
            team.comment = comment.into();
            for (index, id) in own.iter().take(take).enumerate() {
                let hero = heroes[(index + shift) % heroes.len()].0;
                team.units.insert(*id, placed(hero, None));
            }
            team.artifacts[0][0] = Some("bladestorm".into());
            team
        };
        let style = PlayerStyle::default();
        let mut one = team("Dream Realm", "Boss <50%", 5, 0);
        let a = team_picture(
            &one,
            "Dream Realm",
            &ViewOptions::default(),
            &style,
            &pictures,
        );
        a.save(format!("{out}/design-a.png")).expect("save a");
        for (index, id) in enemy.iter().take(3).enumerate() {
            one.units.insert(*id, placed(heroes[index + 3].0, None));
        }
        let options = ViewOptions {
            enemy: true,
            grid: true,
            ..ViewOptions::default()
        };
        let b = team_picture(&one, "Dream Realm", &options, &style, &pictures);
        b.save(format!("{out}/design-b.png")).expect("save b");
        let mut comp = Comp::new();
        comp.teams = vec![
            team("Dream Realm", "Boss <50%", 5, 0),
            team(
                "Arena Rush",
                "Fast burst, swap the tank when the boss enrages.",
                4,
                2,
            ),
            team("Backup", "", 3, 4),
        ];
        let c = all_teams_picture(&comp, &pictures).expect("teams");
        c.save(format!("{out}/design-c.png")).expect("save c");
    }

    #[test]
    #[ignore = "writes files for a visual check"]
    fn sample_boss_pictures() {
        let assets = std::env::var("ADBHELPER_SAMPLE_ASSETS").expect("ADBHELPER_SAMPLE_ASSETS");
        let out = std::env::var("ADBHELPER_SAMPLE_DIR").expect("ADBHELPER_SAMPLE_DIR");
        let boss_key = std::env::var("ADBHELPER_SAMPLE_BOSS").unwrap_or_else(|_| "novik".into());
        let heroes = [
            ("aliceth", "Wilder"),
            ("alna", "Wilder"),
            ("alsa", "Graveborn"),
            ("aneva", "Lightbearer"),
            ("antandra", "Wilder"),
        ];
        // By content: many release pictures are WebP named `.png`.
        let open = |file: String| {
            let bytes = std::fs::read(file).ok()?;
            image::load_from_memory(&bytes)
                .ok()
                .map(|image| image.to_rgba8())
        };
        let unit = |id: &UnitId| {
            let UnitId::Hero(key) = id else {
                return named(id);
            };
            let mut name = key.clone();
            name[..1].make_ascii_uppercase();
            UnitPicture {
                name,
                faction: heroes
                    .iter()
                    .find(|(h, _)| h == key)
                    .map(|(_, f)| (*f).to_owned()),
                hex: open(format!("{assets}/hexes/heroes/{key}.png")),
                ..named(id)
            }
        };
        let artifact = |key: &str| open(format!("{assets}/comp/artifacts/{key}.png"));
        let icon =
            |faction: &str| open(format!("{assets}/factions/{}.png", faction.to_lowercase()));
        let map = |_: &str| "Arena".to_owned();
        let list: crate::comp::bosses::BossFile = serde_json::from_slice(
            &std::fs::read(format!("{assets}/data/bosses.json")).expect("bosses.json"),
        )
        .expect("boss list");
        let boss = |key: &str| {
            let boss = list.bosses.iter().find(|boss| boss.key == key)?;
            let picture = |file: &Option<String>| {
                file.as_ref()
                    .and_then(|file| open(format!("{assets}/{file}")))
            };
            Some(BossPicture {
                name: boss.name.clone(),
                banner: picture(&boss.banner),
                head: picture(&boss.head),
                art: if boss.is_yaphalla() {
                    BossArt::Yaphalla
                } else {
                    BossArt::GachaGg
                },
            })
        };
        let mut pictures = pictures(&unit, &artifact);
        pictures.logo = load_logo();
        pictures.faction_icon = Some(&icon);
        pictures.map_name = Some(&map);
        pictures.boss = Some(&boss);
        let own: Vec<u8> = grid()
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| Team::new().board.tile(*id).kind == TileKind::Player)
            .collect();
        let mut team = Team::new();
        team.name = "Dream Realm".into();
        team.comment = "Boss <50%".into();
        team.boss = Some(boss_key);
        for (index, id) in own.iter().take(5).enumerate() {
            team.units.insert(*id, placed(heroes[index].0, None));
        }
        team.artifacts[0][0] = Some("bladestorm".into());
        let style = PlayerStyle::default();
        let a = team_picture(
            &team,
            "Dream Realm",
            &ViewOptions::default(),
            &style,
            &pictures,
        );
        a.save(format!("{out}/boss-a.png")).expect("save a");
        let options = ViewOptions {
            enemy: true,
            ..ViewOptions::default()
        };
        let b = team_picture(&team, "Dream Realm", &options, &style, &pictures);
        b.save(format!("{out}/boss-b.png")).expect("save b");
        let mut comp = Comp::new();
        let mut second = team.clone();
        second.name = "Backup".into();
        second.boss = Some("king-croaker".into());
        comp.teams = vec![team, second];
        let c = all_teams_picture(&comp, &pictures).expect("teams");
        c.save(format!("{out}/boss-c.png")).expect("save c");
    }

    #[test]
    fn a_placed_unit_gets_a_name_label_under_it() {
        let artifact = no_artifact;
        let team = team_with_unit(None);
        let draw = |name: &'static str| {
            let unit = move |id: &UnitId| UnitPicture {
                name: name.into(),
                ..named(id)
            };
            let pictures = pictures(&unit, &artifact);
            let image = team_picture(&team, "T", &plain(), &PlayerStyle::default(), &pictures);
            let (cx, cy) = tile_center(&team, 1);
            let (x0, y0) = ((cx - 40.0) as u32, (cy + HEX * 0.52) as u32);
            (0..16)
                .flat_map(|dy| (0..80).map(move |dx| (x0 + dx, y0 + dy)))
                .map(|(x, y)| *image.get_pixel(x, y))
                .collect::<Vec<_>>()
        };
        assert_ne!(draw("Lucy"), draw("Natsu"));
        assert!(draw("Lucy")
            .iter()
            .any(|p| p.0[..3].iter().all(|c| *c > 150)));
    }

    #[test]
    fn the_tint_follows_the_dominant_faction() {
        let artifact = no_artifact;
        let mut team = Team::new();
        let own = grid()
            .iter()
            .map(|(id, _)| *id)
            .find(|id| team.board.tile(*id).kind == TileKind::Player)
            .expect("an own tile");
        team.units.insert(own, placed("Natsu Dragneel", None));
        let draw = |faction: &'static str| {
            let unit = move |id: &UnitId| UnitPicture {
                faction: Some(faction.into()),
                ..named(id)
            };
            let pictures = pictures(&unit, &artifact);
            team_picture(
                &team,
                "T",
                &ViewOptions::default(),
                &PlayerStyle::default(),
                &pictures,
            )
        };
        let (wilder, graveborn) = (draw("Wilder"), draw("Graveborn"));
        // In the top margin above the board centre, where only the glow shows.
        let at = (wilder.width() / 2, 2);
        let (a, b) = (
            wilder.get_pixel(at.0, at.1),
            graveborn.get_pixel(at.0, at.1),
        );
        assert_ne!(a, b);
        assert!(i32::from(b.0[0]) > i32::from(a.0[0]));
    }
}
