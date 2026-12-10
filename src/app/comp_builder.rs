//! The Comp Builder tab: the arena teams (one tab each, "+" adds one) on
//! their hex boards, the unit list on the right and the tools on the left
//! (`comp_builder_tools`).

use super::*;
use crate::afk_journey::progression::hero_db::{HeroDatabase, HeroRecord, Skill};
use crate::afk_journey::progression::hero_portraits;
use crate::comp::board::Side;
use crate::comp::data::{maps, special_units};
use crate::comp::{store, Brush, Comp, PlaceError, UnitId, MAX_HEROES_PER_SIDE, MAX_TEAMS};
use crate::design_system::RadiusTokens;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Width of the left tool column at 1920×1080.
const LEFT_WIDTH: f32 = 260.0;
/// The left column shrinks to this before anything overflows.
const LEFT_MIN: f32 = 220.0;
/// Share of the width that the unit list on the right takes.
const RIGHT_SHARE: f32 = 0.38;
/// The unit list never gets narrower (while the page is wide enough).
const RIGHT_MIN: f32 = 300.0;
/// The board column never gets narrower (while the page is wide enough).
const MIDDLE_MIN: f32 = 300.0;
/// Space between the columns.
const COLUMN_GAP: f32 = SpaceTokens::LG;
/// Circumradius of a hex in the unit list.
const LIST_HEX: f32 = 34.0;
/// Pictures are shrunk to this edge length; the hexes never draw larger.
const TEXTURE_EDGE: u32 = 160;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum LeftTab {
    #[default]
    Artifacts,
    Tiles,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum UnitTab {
    #[default]
    Units,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum View {
    #[default]
    Formations,
    Ascensions,
}

/// One unit of the list on the right.
pub(super) struct UnitEntry {
    pub(super) id: UnitId,
    pub(super) name: String,
    pub(super) faction: String,
    pub(super) class: String,
}

/// The skill window of a unit; `on_board` is (team index, tile) when it was
/// opened on the board.
pub(super) struct SkillWindow {
    pub(super) unit: UnitId,
    pub(super) on_board: Option<(usize, u8)>,
}

impl SkillWindow {
    /// The team and tile "Remove" acts on: only while that tile of that team
    /// still holds the unit the window was opened for.
    fn removable(&self, comp: &Comp) -> Option<(usize, u8)> {
        let (team, tile) = self.on_board?;
        let placed = comp.teams.get(team)?.units.get(&tile)?;
        (placed.unit == self.unit).then_some((team, tile))
    }
}

/// What is being dragged: a unit from the list or the unit on a board tile.
#[derive(Clone)]
pub(super) enum Drag {
    Unit(UnitId),
    Tile(u8),
}

#[derive(Default)]
pub(super) struct CompBuilder {
    pub(super) comp: Comp,
    /// Index of the shown team in `comp.teams`.
    pub(super) team: usize,
    pub(super) selected_unit: Option<UnitId>,
    pub(super) selected_tile: Option<u8>,
    /// Paint tool of the Tiles tab; `None` places units.
    pub(super) brush: Option<Brush>,
    pub(super) left_tab: LeftTab,
    pub(super) unit_tab: UnitTab,
    pub(super) faction: Option<String>,
    pub(super) class: Option<String>,
    pub(super) search: String,
    /// Pictures by `unit_key`, `faction:<name>`, `class:<name>` and
    /// `skill:<path>`. Filled
    /// when the tab opens, never per frame.
    pub(super) textures: HashMap<String, egui::TextureHandle>,
    pub(super) message: Option<String>,
    pub(super) view: View,
    /// `comps.json` has been read.
    loaded: bool,
    /// The hero list is current; cleared when the tab is entered again.
    units_loaded: bool,
    /// Hero records by id, for names and the skill window.
    pub(super) heroes: BTreeMap<String, HeroRecord>,
    pub(super) units: Vec<UnitEntry>,
    pub(super) others: Vec<UnitEntry>,
    /// The comp as last written, so it is saved only after a change.
    saved: Option<Comp>,
    /// The comp whose write failed; tried again only after the next change.
    failed_save: Option<Comp>,
    /// `comps.json` exists but could not be read: nothing is written this
    /// session, so the real teams are not overwritten.
    save_off: bool,
    confirm_clear_all: bool,
    pub(super) skill_window: Option<SkillWindow>,
    /// Key of the boss whose skill window is open (right-click on the boss).
    pub(super) boss_window: Option<String>,
    /// Artifact slot chosen on the board for the next artifact of the list.
    pub(super) selected_artifact: Option<(Side, usize)>,
    /// The Artifacts tab shows the pre-season ones instead of the season's.
    pub(super) pre_season_artifacts: bool,
    pub(super) presets_open: bool,
    pub(super) customize_open: bool,
    pub(super) confirm_clear_team: bool,
    /// Team waiting for "Remove team" to be confirmed (it has units or
    /// artifacts).
    confirm_remove_team: Option<usize>,
    /// Folder of the last saved picture, for "Open folder".
    pub(super) saved_folder: Option<std::path::PathBuf>,
    /// The bosses of the picture package; read once, `None` until then.
    pub(super) bosses: Option<Vec<crate::comp::bosses::Boss>>,
    /// The saved teams; read once (`library_loaded`).
    pub(super) library: crate::comp::saved::Library,
    pub(super) library_loaded: bool,
    /// `saved-teams.json` exists but could not be used: it is not written.
    pub(super) library_save_off: bool,
    pub(super) library_search: String,
    /// The shown team has the name of a saved team and waits for "Yes".
    pub(super) confirm_overwrite: bool,
    /// Saved team waiting for its deletion to be confirmed.
    pub(super) confirm_delete_saved: Option<usize>,
}

/// Whether a unit fits the search text: name, faction or class contain it,
/// ignoring case. An empty search fits every unit.
fn unit_matches(search: &str, name: &str, faction: &str, class: &str) -> bool {
    let search = search.trim().to_lowercase();
    search.is_empty()
        || [name, faction, class]
            .iter()
            .any(|field| field.to_lowercase().contains(&search))
}

/// Position of a faction in the game's order; other factions come last.
fn faction_rank(faction: &str) -> usize {
    hero_portraits::FACTIONS
        .iter()
        .position(|known| known.eq_ignore_ascii_case(faction))
        .unwrap_or(hero_portraits::FACTIONS.len())
}

/// Sorted by faction in game order, then by name.
fn sort_units(units: &mut [UnitEntry]) {
    units.sort_by_key(|unit| (faction_rank(&unit.faction), unit.name.to_lowercase()));
}

/// Cache key of a unit's picture.
pub(super) fn unit_key(unit: &UnitId) -> String {
    match unit {
        UnitId::Hero(id) => format!("hero:{id}"),
        UnitId::Special(key) => format!("unit:{key}"),
    }
}

/// Cache key of a unit's finished hex picture.
pub(super) fn hex_key(unit: &UnitId) -> String {
    format!("hex:{}", unit_key(unit))
}

/// Display name of a map, from its key.
pub(super) fn map_name(key: &str) -> String {
    let text = match key {
        "arena1" => tr!("comp-map-arena1"),
        "arena2" => tr!("comp-map-arena2"),
        "arena3" => tr!("comp-map-arena3"),
        "arena4" => tr!("comp-map-arena4"),
        "arena5" => tr!("comp-map-arena5"),
        "preset-as1" => tr!("comp-map-preset-as1"),
        "preset-as2" => tr!("comp-map-preset-as2"),
        "preset-as3" => tr!("comp-map-preset-as3"),
        "preset-as4" => tr!("comp-map-preset-as4"),
        "preset-sr1" => tr!("comp-map-preset-sr1"),
        "preset-sr2" => tr!("comp-map-preset-sr2"),
        "preset-sr3" => tr!("comp-map-preset-sr3"),
        "preset-sr4" => tr!("comp-map-preset-sr4"),
        "preset-sr5" => tr!("comp-map-preset-sr5"),
        "preset-sr6" => tr!("comp-map-preset-sr6"),
        "preset-sr7" => tr!("comp-map-preset-sr7"),
        "preset-sr8" => tr!("comp-map-preset-sr8"),
        "preset-sr9" => tr!("comp-map-preset-sr9"),
        "preset-sr10" => tr!("comp-map-preset-sr10"),
        "preset-sr11" => tr!("comp-map-preset-sr11"),
        "preset-sr12" => tr!("comp-map-preset-sr12"),
        "preset-sr13" => tr!("comp-map-preset-sr13"),
        "custom" => tr!("comp-map-custom"),
        "double-artifacts" => tr!("comp-map-double-artifacts"),
        _ => {
            return maps()
                .iter()
                .find(|map| map.key == key)
                .map_or_else(|| key.to_owned(), |map| map.label.clone())
        }
    };
    text.to_owned()
}

fn place_error_text(error: PlaceError) -> String {
    match error {
        PlaceError::NotASideTile => tr!("comp-error-not-a-side-tile").to_owned(),
        PlaceError::SideFull => tr!("comp-error-side-full", max = MAX_HEROES_PER_SIDE),
        PlaceError::AlreadyInTeam => tr!("comp-error-already-in-team").to_owned(),
    }
}

pub(super) fn texture(
    context: &egui::Context,
    key: &str,
    image: image::RgbaImage,
) -> egui::TextureHandle {
    let image = if image.width().max(image.height()) > TEXTURE_EDGE {
        image::imageops::thumbnail(&image, TEXTURE_EDGE, TEXTURE_EDGE)
    } else {
        image
    };
    let size = [image.width() as usize, image.height() as usize];
    context.load_texture(
        format!("comp-{key}"),
        egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw()),
        egui::TextureOptions::LINEAR,
    )
}

impl CompBuilder {
    /// Reads the hero list again the next time the tab is shown.
    pub(super) fn reload_units(&mut self) {
        self.units_loaded = false;
    }

    /// Reads units and pictures again after new pictures were unpacked.
    pub(super) fn reload_pictures(&mut self) {
        self.textures.clear();
        self.units_loaded = false;
        self.bosses = None;
    }

    fn ensure_loaded(&mut self, context: &egui::Context) {
        if !self.loaded {
            let loaded = store::load();
            self.comp = loaded.comp;
            self.saved = Some(self.comp.clone());
            self.save_off = !loaded.can_save;
            self.message = loaded.warning.map(|warning| {
                if loaded.can_save {
                    tr!("comp-load-warning", warning = warning)
                } else {
                    tr!("comp-save-off", warning = warning)
                }
            });
            self.loaded = true;
        }
        self.ensure_library();
        self.team = self.team.min(self.comp.teams.len().saturating_sub(1));
        if !self.units_loaded {
            self.load_units(context);
            self.units_loaded = true;
        }
    }

    fn load_units(&mut self, context: &egui::Context) {
        let mut db = HeroDatabase::load_quietly();
        db.merge_bundled_skills();
        self.units = db
            .heroes
            .iter()
            .map(|(id, hero)| UnitEntry {
                id: UnitId::Hero(id.clone()),
                name: hero.name.clone(),
                faction: hero.faction.clone(),
                class: hero.class.clone(),
            })
            .collect();
        sort_units(&mut self.units);
        self.others = special_units()
            .iter()
            .map(|unit| UnitEntry {
                id: UnitId::Special(unit.key.clone()),
                name: unit.name.clone(),
                faction: unit.faction.clone(),
                class: unit.class.clone(),
            })
            .collect();
        sort_units(&mut self.others);
        for path in db
            .heroes
            .values()
            .flat_map(|h| h.skills.iter().filter_map(|s| s.icon.as_deref()))
        {
            let key = skill_icon_key(path);
            if self.textures.contains_key(&key) {
                continue;
            }
            if let Some(image) = crate::assets::open_found(path) {
                self.textures
                    .insert(key.clone(), texture(context, &key, hex_icon(&image)));
            }
        }
        for (id, hero) in &db.heroes {
            let key = unit_key(&UnitId::Hero(id.clone()));
            if self.textures.contains_key(&key) {
                continue;
            }
            if let Some(image) = super::hero_box::portrait_image(hero) {
                self.textures
                    .insert(key.clone(), texture(context, &key, image));
            }
        }
        let units = db.heroes.keys().map(|id| UnitId::Hero(id.clone())).chain(
            special_units()
                .iter()
                .map(|u| UnitId::Special(u.key.clone())),
        );
        for unit in units {
            let key = hex_key(&unit);
            if self.textures.contains_key(&key) {
                continue;
            }
            if let Some(image) = super::comp_builder_tools::hex_image(&unit) {
                self.textures
                    .insert(key.clone(), texture(context, &key, image));
            }
        }
        for unit in special_units() {
            let key = unit_key(&UnitId::Special(unit.key.clone()));
            if self.textures.contains_key(&key) {
                continue;
            }
            let file = format!("comp/units/{}.png", unit.key);
            if let Some(image) = crate::assets::open_found(&file) {
                self.textures
                    .insert(key.clone(), texture(context, &key, image));
            }
        }
        let classes: BTreeSet<&str> = self
            .units
            .iter()
            .chain(&self.others)
            .map(|unit| unit.class.as_str())
            .collect();
        let icons = hero_portraits::FACTIONS
            .iter()
            .map(|faction| {
                (
                    format!("faction:{faction}"),
                    hero_portraits::faction_icon(faction),
                )
            })
            .chain(
                classes
                    .into_iter()
                    .map(|class| (format!("class:{class}"), hero_portraits::class_icon(class))),
            );
        for (key, icon) in icons {
            if self.textures.contains_key(&key) {
                continue;
            }
            if let Some(image) = icon {
                self.textures
                    .insert(key.clone(), texture(context, &key, image));
            }
        }
        self.load_artifact_textures(context);
        self.heroes = db.heroes;
    }

    /// Writes `comps.json` when the comp changed since the last write.
    fn save_if_changed(&mut self) {
        if !self.loaded || self.saved.as_ref() == Some(&self.comp) {
            return;
        }
        if self.save_off || self.failed_save.as_ref() == Some(&self.comp) {
            return;
        }
        match store::save(&self.comp) {
            Ok(()) => {
                self.saved = Some(self.comp.clone());
                self.failed_save = None;
            }
            Err(error) => {
                self.message = Some(tr!("comp-save-failed", error = error));
                self.failed_save = Some(self.comp.clone());
            }
        }
    }

    /// Faction of a hero from the loaded list; special units have none.
    pub(super) fn unit_faction(&self, unit: &UnitId) -> Option<&str> {
        match unit {
            UnitId::Hero(id) => self.heroes.get(id).map(|hero| hero.faction.as_str()),
            UnitId::Special(_) => None,
        }
    }

    pub(super) fn unit_name(&self, unit: &UnitId) -> String {
        match unit {
            UnitId::Hero(id) => self
                .heroes
                .get(id)
                .map_or_else(|| id.clone(), |hero| hero.name.clone()),
            UnitId::Special(key) => special_units()
                .iter()
                .find(|special| &special.key == key)
                .map_or_else(|| key.clone(), |special| special.name.clone()),
        }
    }

    /// Shows a rule break as a message, clears it after a success.
    pub(super) fn report(&mut self, result: Result<(), PlaceError>) {
        self.message = result.err().map(place_error_text);
    }

    /// Places the unit; true when it worked.
    pub(super) fn place(&mut self, tile: u8, unit: UnitId) -> bool {
        let result = self.comp.teams[self.team].place(tile, unit);
        let placed = result.is_ok();
        self.report(result);
        placed
    }

    /// A unit in the list was clicked: placed on the chosen tile, else
    /// chosen. A failed placement keeps the chosen tile.
    fn click_unit(&mut self, unit: UnitId) {
        if let Some(tile) = self.selected_tile {
            if self.place(tile, unit) {
                self.selected_tile = None;
                self.selected_unit = None;
            }
        } else if self.selected_unit.as_ref() == Some(&unit) {
            self.selected_unit = None;
        } else {
            self.selected_unit = Some(unit);
        }
    }

    /// A board tile was clicked: painted with the tool, given the chosen
    /// unit, or chosen for the next unit.
    pub(super) fn click_tile(&mut self, tile: u8) {
        if let Some(brush) = self.brush {
            self.comp.teams[self.team].paint(tile, brush);
            return;
        }
        if let Some(unit) = self.selected_unit.clone() {
            // A failed placement keeps the chosen unit.
            if self.place(tile, unit) {
                self.selected_unit = None;
            }
        } else if self.selected_tile == Some(tile) {
            self.selected_tile = None;
        } else if self.comp.teams[self.team].board.side(tile).is_some() {
            self.selected_tile = Some(tile);
        } else {
            self.selected_tile = None;
        }
    }

    /// Some team has units, so the Ascensions view can be chosen.
    fn any_units(&self) -> bool {
        self.comp.teams.iter().any(|team| !team.units.is_empty())
    }

    /// Back to Formations once no team has units any more.
    fn keep_view_valid(&mut self) {
        if !self.any_units() {
            self.view = View::Formations;
        }
    }

    /// Shows another team; selections of the old one end.
    fn switch_team(&mut self, index: usize) {
        if self.team != index {
            self.team = index;
            self.selected_tile = None;
            self.selected_artifact = None;
            self.skill_window = None;
        }
    }

    /// "+": a new team with the next default name, shown at once.
    pub(super) fn add_team(&mut self) {
        if let Some(index) = self.comp.add_team() {
            self.switch_team(index);
        }
    }

    /// "×" on a tab: teams with something in them ask first.
    fn ask_remove_team(&mut self, index: usize) {
        match self.comp.teams.get(index) {
            Some(team) if !team.is_empty() => self.confirm_remove_team = Some(index),
            Some(_) => self.remove_team(index),
            None => {}
        }
    }

    /// Removes a team (never the last one). The shown team stays the same
    /// team where it can; the skill window follows its team or closes.
    pub(super) fn remove_team(&mut self, index: usize) {
        if !self.comp.remove_team(index) {
            return;
        }
        let last = self.comp.teams.len() - 1;
        if self.team == index {
            self.team = index.min(last);
            self.selected_tile = None;
            self.selected_artifact = None;
        } else if self.team > index {
            self.team -= 1;
        }
        let on_board = self.skill_window.as_mut().and_then(|w| w.on_board.as_mut());
        let close = match on_board {
            Some((team, _)) if *team == index => true,
            Some((team, _)) => {
                if *team > index {
                    *team -= 1;
                }
                false
            }
            None => false,
        };
        if close {
            self.skill_window = None;
        }
    }

    fn header(&mut self, ui: &mut egui::Ui) {
        self.keep_view_valid();
        let any_units = self.any_units();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(egui::Button::selectable(
                    self.view == View::Formations,
                    tr!("comp-view-formations"),
                ))
                .clicked()
            {
                self.view = View::Formations;
            }
            if ui
                .add_enabled(
                    any_units,
                    egui::Button::selectable(
                        self.view == View::Ascensions,
                        tr!("comp-view-ascensions"),
                    ),
                )
                .on_disabled_hover_text(tr!("comp-view-ascensions-hint"))
                .clicked()
            {
                self.view = View::Ascensions;
            }
            ui.separator();
            ui.checkbox(
                &mut self.comp.options.check_all_duplicates,
                tr!("comp-check-duplicates"),
            );
            if ui.button(tr!("comp-clear-all-units")).clicked() {
                self.confirm_clear_all = true;
            }
            if let Some(message) = &self.message {
                ui.separator();
                ui.label(egui::RichText::new(message.as_str()).color(ColorTokens::SELECTION));
            }
        });
        ui.add_space(SpaceTokens::XS);
        let (mut open, mut remove, mut add) = (None, None, false);
        let removable = self.comp.teams.len() > 1;
        ui.horizontal_wrapped(|ui| {
            for (index, team) in self.comp.teams.iter().enumerate() {
                let filled = !team.units.is_empty();
                let mut text = egui::RichText::new(team.title(index));
                if filled {
                    text = text.color(ColorTokens::GLOW).strong();
                }
                let response = ui.add(
                    egui::Button::selectable(self.team == index, text)
                        .min_size(egui::vec2(52.0, SizeTokens::ROW)),
                );
                if filled {
                    let dot = response.rect.right_top() + egui::vec2(-6.0, 6.0);
                    ui.painter().circle_filled(dot, 2.5, ColorTokens::GLOW);
                }
                if response.clicked() {
                    open = Some(index);
                }
                if self.team == index {
                    let close = ui
                        .add_enabled(
                            removable,
                            egui::Button::new("×")
                                .small()
                                .min_size(egui::vec2(SizeTokens::ROW * 0.8, SizeTokens::ROW)),
                        )
                        .on_hover_text(tr!("comp-remove-team"))
                        .on_disabled_hover_text(tr!("comp-remove-team-last"));
                    if close.clicked() {
                        remove = Some(index);
                    }
                }
            }
            let can_add = self.comp.teams.len() < MAX_TEAMS;
            add = ui
                .add_enabled(
                    can_add,
                    egui::Button::new("+").min_size(egui::vec2(SizeTokens::ROW, SizeTokens::ROW)),
                )
                .on_hover_text(tr!("comp-add-team"))
                .on_disabled_hover_text(tr!("comp-add-team-limit", max = MAX_TEAMS))
                .clicked();
        });
        if let Some(index) = open {
            self.switch_team(index);
        }
        if let Some(index) = remove {
            self.ask_remove_team(index);
        }
        if add {
            self.add_team();
        }
    }

    /// Asks before a team with units or artifacts goes.
    fn confirm_remove_team(&mut self, context: &egui::Context) {
        let Some(index) = self.confirm_remove_team else {
            return;
        };
        let Some(team) = self.comp.teams.get(index) else {
            self.confirm_remove_team = None;
            return;
        };
        let name = team.title(index);
        let (mut yes, mut cancel) = (false, false);
        let response = egui::Modal::new(egui::Id::unique("comp-remove-team"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.label(tr!("comp-remove-team-question", name = name));
                ui.add_space(SpaceTokens::MD);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    yes = ui.button(tr!("comp-remove-team-yes")).clicked();
                    cancel = ui.button(tr!("comp-cancel")).clicked();
                });
            });
        if yes {
            self.remove_team(index);
        }
        if yes || cancel || response.should_close() {
            self.confirm_remove_team = None;
        }
    }

    fn confirm_clear_all(&mut self, context: &egui::Context) {
        if !self.confirm_clear_all {
            return;
        }
        let (mut clear, mut cancel) = (false, false);
        let response = egui::Modal::new(egui::Id::unique("comp-clear-all-units"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.label(tr!("comp-clear-all-units-question"));
                ui.add_space(SpaceTokens::MD);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clear = ui.button(tr!("comp-clear-all-units-yes")).clicked();
                    cancel = ui.button(tr!("comp-cancel")).clicked();
                });
            });
        if clear {
            self.comp.clear_all_units();
            self.selected_tile = None;
        }
        if clear || cancel || response.should_close() {
            self.confirm_clear_all = false;
        }
    }

    /// A clickable faction or class symbol; the name stands in for a
    /// missing picture.
    fn symbol(&self, ui: &mut egui::Ui, key: &str, label: &str, selected: bool) -> bool {
        let size = egui::vec2(30.0, 30.0);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let painter = ui.painter();
        let (fill, stroke) = if selected {
            (ColorTokens::BG_ACTIVE, ColorTokens::GLOW)
        } else if response.hovered() {
            (ColorTokens::BG_CONTROL_HOVER, ColorTokens::BORDER_CONTROL)
        } else {
            (ColorTokens::BG_CONTROL, ColorTokens::BORDER)
        };
        painter.rect(
            rect,
            RadiusTokens::SM,
            fill,
            egui::Stroke::new(1.0, stroke),
            egui::StrokeKind::Inside,
        );
        match self.textures.get(key) {
            Some(icon) => {
                let tint = if selected || response.hovered() {
                    egui::Color32::WHITE
                } else {
                    egui::Color32::from_gray(170)
                };
                painter.image(
                    icon.id(),
                    rect.shrink(4.0),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    tint,
                );
            }
            None => {
                let short: String = label.chars().take(2).collect();
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    short,
                    egui::FontId::proportional(TypeTokens::VALUE),
                    ColorTokens::TEXT_PRIMARY,
                );
            }
        }
        response.on_hover_text(label).clicked()
    }

    fn unit_column(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, label) in [
                (UnitTab::Units, tr!("comp-units")),
                (UnitTab::Other, tr!("comp-other")),
            ] {
                if ui
                    .add(egui::Button::selectable(self.unit_tab == tab, label))
                    .clicked()
                {
                    self.unit_tab = tab;
                }
            }
            ui.add_space(SpaceTokens::MD);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(tr!("comp-search-hint"))
                    .desired_width(ui.available_width()),
            );
        });
        let list = match self.unit_tab {
            UnitTab::Units => &self.units,
            UnitTab::Other => &self.others,
        };
        let classes: BTreeSet<String> = list.iter().map(|unit| unit.class.clone()).collect();
        let mut faction_click = None;
        let mut class_click = None;
        ui.horizontal_wrapped(|ui| {
            for faction in hero_portraits::FACTIONS {
                let selected = self.faction.as_deref() == Some(faction);
                if self.symbol(ui, &format!("faction:{faction}"), faction, selected) {
                    faction_click = Some(faction.to_owned());
                }
            }
            ui.add_space(SpaceTokens::MD);
            for class in classes.iter().filter(|class| !class.is_empty()) {
                let selected = self.class.as_ref() == Some(class);
                if self.symbol(ui, &format!("class:{class}"), class, selected) {
                    class_click = Some(class.clone());
                }
            }
        });
        if let Some(faction) = faction_click {
            self.faction = (self.faction.as_ref() != Some(&faction)).then_some(faction);
        }
        if let Some(class) = class_click {
            self.class = (self.class.as_ref() != Some(&class)).then_some(class);
        }
        ui.add_space(SpaceTokens::SM);
        let mut clicked = None;
        let mut info = None;
        egui::ScrollArea::vertical()
            .id_salt("comp-unit-list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                (clicked, info) = self.unit_grid(ui);
            });
        if let Some(unit) = clicked {
            self.click_unit(unit);
        }
        if let Some(unit) = info {
            self.skill_window = Some(SkillWindow {
                unit,
                on_board: None,
            });
        }
    }

    /// The honeycomb of units; returns the unit clicked and the unit whose
    /// skills were asked for.
    fn unit_grid(&self, ui: &mut egui::Ui) -> (Option<UnitId>, Option<UnitId>) {
        let list = match self.unit_tab {
            UnitTab::Units => &self.units,
            UnitTab::Other => &self.others,
        };
        let shown: Vec<&UnitEntry> = list
            .iter()
            .filter(|unit| self.faction.as_ref().is_none_or(|f| &unit.faction == f))
            .filter(|unit| self.class.as_ref().is_none_or(|c| &unit.class == c))
            .filter(|unit| unit_matches(&self.search, &unit.name, &unit.faction, &unit.class))
            .collect();
        if shown.is_empty() {
            ui.label(tr!("comp-no-units"));
            return (None, None);
        }
        let gap = 4.0;
        let width = LIST_HEX * super::comp_builder_board::SQRT3 + gap;
        let row_step = LIST_HEX * 1.5 + gap;
        let columns = (((ui.available_width() - width / 2.0) / width).floor() as usize).max(1);
        let rows = shown.len().div_ceil(columns);
        let height = (rows.saturating_sub(1)) as f32 * row_step + LIST_HEX * 2.0 + gap;
        let (area, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), height),
            egui::Sense::hover(),
        );
        let team = &self.comp.teams[self.team];
        let (mut clicked, mut info) = (None, None);
        for (index, unit) in shown.into_iter().enumerate() {
            let (row, column) = (index / columns, index % columns);
            let shift = if row % 2 == 1 { width / 2.0 } else { 0.0 };
            let center = area.min
                + egui::vec2(
                    width / 2.0 + column as f32 * width + shift,
                    LIST_HEX + row as f32 * row_step,
                );
            let hit = egui::Rect::from_center_size(center, egui::vec2(width - gap, LIST_HEX * 1.5));
            let key = unit_key(&unit.id);
            let response =
                ui.interact(hit, ui.scope_id().with(&key), egui::Sense::click_and_drag());
            let dimmed = matches!(unit.id, UnitId::Hero(_))
                && team.units.values().any(|placed| placed.unit == unit.id);
            let ring = if self.selected_unit.as_ref() == Some(&unit.id) {
                Some(ColorTokens::SELECTION)
            } else if response.hovered() {
                Some(ColorTokens::GLOW)
            } else {
                None
            };
            super::comp_builder_board::paint_unit(
                ui.painter(),
                center,
                LIST_HEX - gap / 2.0,
                (
                    self.textures.get(&key),
                    self.textures.get(&hex_key(&unit.id)),
                ),
                &unit.name,
                match unit.id {
                    UnitId::Hero(_) => Some(unit.faction.as_str()),
                    UnitId::Special(_) => None,
                },
                dimmed,
            );
            if let Some(color) = ring {
                super::comp_builder_board::paint_hex(
                    ui.painter(),
                    center,
                    LIST_HEX - gap / 2.0,
                    None,
                    egui::Stroke::new(2.0, color),
                );
            }
            response.dnd_set_drag_payload(Drag::Unit(unit.id.clone()));
            let response =
                response.on_hover_text(format!("{}\n{} / {}", unit.name, unit.faction, unit.class));
            if response.clicked() {
                clicked = Some(unit.id.clone());
            }
            if response.secondary_clicked() {
                info = Some(unit.id.clone());
            }
        }
        (clicked, info)
    }

    /// Skills of a unit from the hero database; on the board also "Remove".
    fn skill_window(&mut self, context: &egui::Context) {
        let Some(window) = &self.skill_window else {
            return;
        };
        let unit = window.unit.clone();
        let removable = window.removable(&self.comp);
        let mut open = true;
        let mut remove = false;
        egui::Window::new(self.unit_name(&unit))
            .id(egui::Id::unique("comp-skill-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(context, |ui| {
                match &unit {
                    UnitId::Hero(id) => {
                        let skills = self.heroes.get(id).map_or(&[][..], |h| &h.skills[..]);
                        if skills.is_empty() {
                            ui.label(tr!("comp-skills-none"));
                        }
                        egui::ScrollArea::vertical()
                            .max_height(600.0)
                            .show(ui, |ui| {
                                for skill in skills {
                                    let icon = skill
                                        .icon
                                        .as_deref()
                                        .and_then(|path| self.textures.get(&skill_icon_key(path)));
                                    show_skill(ui, skill, icon);
                                }
                                if skills.iter().any(|s| s.source == "gacha.gg") {
                                    ui.label(
                                        egui::RichText::new(tr!("comp-skills-credit"))
                                            .small()
                                            .color(ColorTokens::TEXT_SECONDARY),
                                    );
                                }
                            });
                    }
                    UnitId::Special(_) => {
                        ui.label(tr!("comp-skills-special"));
                    }
                }
                if removable.is_some() {
                    ui.separator();
                    remove = ui.button(tr!("comp-remove")).clicked();
                }
            });
        if let (true, Some((team, tile))) = (remove, removable) {
            self.comp.teams[team].remove(tile);
            open = false;
        }
        if !open {
            self.skill_window = None;
        }
    }
}

/// Widths of the left, middle and right column for a page `total` wide;
/// with the two gaps they never take more than `total`. When the page
/// gets narrow, the left column shrinks to [`LEFT_MIN`] and the right one
/// to [`RIGHT_MIN`] so the board keeps [`MIDDLE_MIN`]; below all minimums
/// the three shrink together.
pub(super) fn column_widths(total: f32) -> (f32, f32, f32) {
    let room = (total - 2.0 * COLUMN_GAP).max(0.0);
    let minimum = LEFT_MIN + MIDDLE_MIN + RIGHT_MIN;
    if room < minimum {
        let scale = room / minimum;
        return (
            (LEFT_MIN * scale).floor(),
            (MIDDLE_MIN * scale).floor(),
            (RIGHT_MIN * scale).floor(),
        );
    }
    let mut left = LEFT_WIDTH;
    let mut right = (room * RIGHT_SHARE).floor().max(RIGHT_MIN);
    let mut lacking = MIDDLE_MIN - (room - left - right);
    if lacking > 0.0 {
        let take = lacking.min(left - LEFT_MIN);
        left -= take;
        lacking -= take;
    }
    if lacking > 0.0 {
        right -= lacking.min(right - RIGHT_MIN);
    }
    (left, (room - left - right).floor(), right)
}

/// A column exactly `width` wide that fills at least `height` with a
/// panel. Content never pushes it wider: whatever does not fit is cut off
/// at its edges, so the next column always starts in its place.
fn column(ui: &mut egui::Ui, salt: &str, width: f32, height: f32, add: impl FnOnce(&mut egui::Ui)) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, height));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(salt)
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    let clip = ui.clip_rect();
    child.set_clip_rect(egui::Rect::from_x_y_ranges(
        rect.left().max(clip.left())..=rect.right().min(clip.right()),
        clip.y_range(),
    ));
    child.set_width(width);
    design_system::panel_frame().show(&mut child, |ui| {
        ui.set_min_size(ui.available_size());
        ui.set_max_width(ui.available_width());
        add(ui);
    });
    let used = child.min_rect().height().max(height);
    ui.advance_cursor_after_rect(egui::Rect::from_min_size(rect.min, egui::vec2(width, used)));
}

impl PlayerApp {
    pub(super) fn show_comp_builder(&mut self, ui: &mut egui::Ui) {
        let builder = &mut self.comp_builder;
        builder.ensure_loaded(ui.ctx());
        builder.header(ui);
        ui.add_space(SpaceTokens::SM);
        let height = ui.available_height().max(200.0);
        let (left, middle, right) = column_widths(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = COLUMN_GAP;
            column(ui, "comp-left", left, height, |ui| builder.left_column(ui));
            column(ui, "comp-middle", middle, height, |ui| match builder.view {
                View::Formations => builder.show_board(ui),
                View::Ascensions => builder.show_ascensions(ui),
            });
            column(ui, "comp-right", right, height, |ui| {
                builder.unit_column(ui)
            });
        });
        builder.skill_window(ui.ctx());
        builder.boss_skill_window(ui.ctx());
        builder.confirm_clear_all(ui.ctx());
        builder.confirm_clear_team(ui.ctx());
        builder.confirm_remove_team(ui.ctx());
        builder.confirm_overwrite(ui.ctx());
        builder.confirm_delete_saved(ui.ctx());
        builder.presets_window(ui.ctx());
        builder.customize_window(ui.ctx());
        builder.paint_drag(ui.ctx());
        // Units can go in this frame (Clear all, a preset, the board).
        builder.keep_view_valid();
        builder.save_if_changed();
    }
}

/// Texture key of a skill icon by its package path.
fn skill_icon_key(path: &str) -> String {
    format!("skill:{path}")
}

/// Height of a skill icon left of the skill name; its hex is a bit narrower.
const SKILL_ICON: f32 = 36.0;

/// Size of the hex a skill icon is drawn into, and its border.
const HEX_ICON_WIDTH: u32 = 60;
const HEX_ICON_HEIGHT: u32 = 66;
const HEX_ICON_BORDER: u32 = 3;
/// Border colour of the hex, as gacha.gg frames skill icons.
const HEX_ICON_RIM: image::Rgba<u8> = image::Rgba([126, 104, 82, 255]);

/// Whether (`x`, `y`) lies in the pointy-top hexagon filling `width` x
/// `height` (corners at the middle of the top and bottom edges).
fn in_hex(x: f32, y: f32, width: f32, height: f32) -> bool {
    if !(0.0..=width).contains(&x) || !(0.0..=height).contains(&y) {
        return false;
    }
    let off_middle = (x / width - 0.5).abs();
    let v = y / height;
    v >= 0.5 * off_middle && v <= 1.0 - 0.5 * off_middle
}

/// The skill icon `image` (a grey square from the game) cut into a hexagon
/// with a warm rim, like the skill icons in the game and on gacha.gg.
fn hex_icon(image: &image::RgbaImage) -> image::RgbaImage {
    let (w, h, b) = (HEX_ICON_WIDTH, HEX_ICON_HEIGHT, HEX_ICON_BORDER);
    let inner = image::DynamicImage::ImageRgba8(image.clone())
        .resize_to_fill(w - 2 * b, h - 2 * b, image::imageops::FilterType::Triangle)
        .to_rgba8();
    let mut out = image::RgbaImage::new(w, h);
    for (x, y, pixel) in out.enumerate_pixels_mut() {
        let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
        let (iw, ih) = ((w - 2 * b) as f32, (h - 2 * b) as f32);
        if in_hex(cx - b as f32, cy - b as f32, iw, ih) {
            let mut icon = *inner.get_pixel(x - b, y - b);
            icon[3] = 255;
            *pixel = icon;
        } else if in_hex(cx, cy, w as f32, h as f32) {
            *pixel = HEX_ICON_RIM;
        }
    }
    out
}

/// One skill: its icon (when there is one), slot and name, cooldowns and
/// unlock, its text, then every level with its unlock.
pub(super) fn show_skill(ui: &mut egui::Ui, skill: &Skill, icon: Option<&egui::TextureHandle>) {
    let slot = slot_label(&skill.slot);
    egui::Frame::new()
        .fill(ColorTokens::BG_FIELD)
        .stroke(egui::Stroke::new(1.0, ColorTokens::BORDER))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(icon) = icon {
                    ui.add(egui::Image::new(icon).fit_to_exact_size(egui::vec2(
                        SKILL_ICON * HEX_ICON_WIDTH as f32 / HEX_ICON_HEIGHT as f32,
                        SKILL_ICON,
                    )));
                }
                badge(ui, &slot, slot_color(&skill.slot), true);
                if !skill.name.trim().is_empty() {
                    ui.label(
                        egui::RichText::new(skill.name.trim())
                            .strong()
                            .size(15.0)
                            .color(ColorTokens::TEXT_PRIMARY),
                    );
                }
            });
            let mut facts: Vec<String> = Vec::new();
            if let Some(seconds) = skill.cooldown_s {
                facts.push(tr!("comp-skill-cooldown", seconds = seconds).to_string());
            }
            if let Some(seconds) = skill.initial_cooldown_s {
                facts.push(tr!("comp-skill-initial-cooldown", seconds = seconds).to_string());
            }
            if let Some(energy) = skill.energy {
                facts.push(tr!("comp-skill-energy", energy = energy).to_string());
            }
            if let Some(unlock) = &skill.unlock {
                facts.push(unlock_label(unlock).to_string());
            }
            if !facts.is_empty() {
                ui.add_space(SpaceTokens::XS);
                ui.horizontal_wrapped(|ui| {
                    for fact in &facts {
                        badge(ui, fact, ColorTokens::BORDER_CONTROL, false);
                    }
                });
            }
            if !skill.text.is_empty() {
                ui.add_space(SpaceTokens::SM);
                ui.label(highlighted(&skill.text, ColorTokens::TEXT_PRIMARY));
            }
            let levels: Vec<_> = skill
                .levels
                .iter()
                .filter(|level| !level.text.is_empty())
                .collect();
            if !levels.is_empty() {
                ui.add_space(SpaceTokens::SM);
                ui.separator();
                for level in levels {
                    ui.add_space(SpaceTokens::XS);
                    ui.horizontal_top(|ui| {
                        badge(
                            ui,
                            &tr!("comp-skill-level-short", level = level.level).to_string(),
                            slot_color(&skill.slot).gamma_multiply(0.6),
                            false,
                        );
                        ui.vertical(|ui| {
                            if let Some(unlock) = &level.unlock {
                                ui.label(
                                    egui::RichText::new(unlock_label(unlock).to_string())
                                        .small()
                                        .color(ColorTokens::TEXT_SECONDARY),
                                );
                            }
                            ui.label(highlighted(&level.text, ColorTokens::TEXT_SECONDARY));
                        });
                    });
                }
            }
        });
    ui.add_space(SpaceTokens::SM);
}

/// A small rounded label in `fill`.
fn badge(ui: &mut egui::Ui, text: &str, fill: egui::Color32, strong: bool) {
    let mut label = egui::RichText::new(text)
        .size(12.0)
        .color(egui::Color32::WHITE);
    if strong {
        label = label.strong();
    }
    egui::Frame::new()
        .fill(fill)
        .corner_radius(egui::CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(label));
}

/// Colour of a skill slot's badge.
fn slot_color(slot: &str) -> egui::Color32 {
    match slot {
        "ult" => egui::Color32::from_rgb(196, 150, 40),
        "s1" | "s2" | "s3" | "active" => egui::Color32::from_rgb(60, 110, 190),
        "focus" => egui::Color32::from_rgb(40, 140, 125),
        "ex" => egui::Color32::from_rgb(135, 80, 190),
        "enhance" => egui::Color32::from_rgb(200, 105, 45),
        "season" => egui::Color32::from_rgb(80, 150, 70),
        _ => egui::Color32::from_rgb(90, 95, 110),
    }
}

/// True where a number starts: a digit not glued to a word ("Lv2").
fn number_starts(chars: &[char], i: usize) -> bool {
    chars[i].is_ascii_digit() && (i == 0 || !chars[i - 1].is_alphanumeric())
}

/// Splits a skill text into plain parts and numbers ("280%", "2s", "1.5"),
/// so numbers can stand out.
fn number_parts(text: &str) -> Vec<(String, bool)> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts: Vec<(String, bool)> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let mut j = i;
        if number_starts(&chars, i) {
            while j < chars.len()
                && (chars[j].is_ascii_digit()
                    || (chars[j] == '.' && j + 1 < chars.len() && chars[j + 1].is_ascii_digit()))
            {
                j += 1;
            }
            let unit_follows = j < chars.len()
                && (chars[j] == '%'
                    || (chars[j] == 's'
                        && (j + 1 == chars.len() || !chars[j + 1].is_alphanumeric())));
            if unit_follows {
                j += 1;
            }
            parts.push((chars[i..j].iter().collect(), true));
        } else {
            while j < chars.len() && !number_starts(&chars, j) {
                j += 1;
            }
            parts.push((chars[i..j].iter().collect(), false));
        }
        i = j;
    }
    parts
}

/// The text with its numbers in gold.
fn highlighted(text: &str, color: egui::Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    for (part, number) in number_parts(text) {
        let format = egui::TextFormat {
            font_id: egui::FontId::proportional(13.0),
            color: if number {
                egui::Color32::from_rgb(232, 196, 96)
            } else {
                color
            },
            ..Default::default()
        };
        job.append(&part, 0.0, format);
    }
    job
}

/// The translated slot name ("ULT", "S1", "Focus"); an unknown slot as
/// stored, in capitals.
fn slot_label(slot: &str) -> String {
    match slot {
        "ult" => tr!("comp-skill-slot-ult").to_owned(),
        "active" => tr!("comp-skill-slot-active").to_owned(),
        "passive" => tr!("comp-skill-slot-passive").to_owned(),
        "s1" => tr!("comp-skill-slot-s1").to_owned(),
        "s2" => tr!("comp-skill-slot-s2").to_owned(),
        "s3" => tr!("comp-skill-slot-s3").to_owned(),
        "season" => tr!("comp-skill-slot-season").to_owned(),
        "focus" => tr!("comp-skill-slot-focus").to_owned(),
        "ex" => tr!("comp-skill-slot-ex").to_owned(),
        "enhance" => tr!("comp-skill-slot-enhance").to_owned(),
        other => other.to_uppercase(),
    }
}

/// "Unlocks at Level 11" from a stored "Unlocks at Level 11" or "Level 11".
fn unlock_label(unlock: &str) -> String {
    tr!("comp-skill-unlock", unlock = unlock_condition(unlock))
}

/// The stored unlock text without its leading "Unlocks at" ("Unlocks at
/// Level 11" -> "Level 11"), so the label does not say it twice.
fn unlock_condition(unlock: &str) -> &str {
    let trimmed = unlock.trim();
    trimmed
        .strip_prefix("Unlocks at")
        .map_or(trimmed, str::trim_start)
}

#[cfg(test)]
mod skill_icon_tests {
    use super::*;

    #[test]
    fn a_skill_icon_becomes_a_framed_hexagon() {
        let grey = image::RgbaImage::from_pixel(332, 352, image::Rgba([90, 90, 90, 255]));
        let hex = hex_icon(&grey);
        assert_eq!(hex.dimensions(), (HEX_ICON_WIDTH, HEX_ICON_HEIGHT));
        // Corners stay clear, the middle shows the icon, the edge the rim.
        assert_eq!(hex.get_pixel(0, 0)[3], 0);
        assert_eq!(hex.get_pixel(HEX_ICON_WIDTH - 1, HEX_ICON_HEIGHT - 1)[3], 0);
        assert_eq!(*hex.get_pixel(30, 33), image::Rgba([90, 90, 90, 255]));
        assert_eq!(*hex.get_pixel(30, 1), HEX_ICON_RIM);
        assert_eq!(*hex.get_pixel(0, 33), HEX_ICON_RIM);
    }

    #[test]
    fn the_hex_has_its_corners_at_top_and_bottom() {
        assert!(in_hex(50.0, 1.0, 100.0, 100.0));
        assert!(!in_hex(5.0, 5.0, 100.0, 100.0));
        assert!(in_hex(1.0, 50.0, 100.0, 100.0));
        assert!(!in_hex(101.0, 50.0, 100.0, 100.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_pictures_reload_the_lists_but_keep_the_comp() {
        let mut builder = CompBuilder {
            units_loaded: true,
            bosses: Some(Vec::new()),
            ..CompBuilder::default()
        };
        builder.comp.teams[0].name = "Mine".into();
        builder.reload_pictures();
        assert!(!builder.units_loaded);
        assert!(builder.bosses.is_none());
        assert!(builder.textures.is_empty());
        assert_eq!(builder.comp.teams[0].name, "Mine");
    }

    #[test]
    fn three_columns_always_fit_with_their_minimums() {
        // Widths of the page at the smallest window up to large screens.
        for total in [860.0, 900.0, 1110.0, 1920.0, 2560.0] {
            let (left, middle, right) = column_widths(total);
            assert!(
                left + middle + right + 2.0 * COLUMN_GAP <= total,
                "{total}: {left} + {middle} + {right}"
            );
            assert!(left >= LEFT_MIN, "{total}: left {left}");
            assert!(middle >= MIDDLE_MIN, "{total}: middle {middle}");
            assert!(right >= RIGHT_MIN, "{total}: right {right}");
        }
        // At 1920×1080 the left column keeps its full width.
        assert_eq!(column_widths(1880.0).0, LEFT_WIDTH);
        // Below every minimum the columns still fit.
        let (left, middle, right) = column_widths(500.0);
        assert!(left + middle + right + 2.0 * COLUMN_GAP <= 500.0);
    }

    #[test]
    fn numbers_stand_out_in_skill_texts() {
        let parts = number_parts("dealing 280% ATK damage for 2s, 3 times, Lv2");
        let numbers: Vec<&str> = parts
            .iter()
            .filter(|(_, number)| *number)
            .map(|(text, _)| text.as_str())
            .collect();
        assert_eq!(numbers, ["280%", "2s", "3"]);
        let whole: String = parts.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(whole, "dealing 280% ATK damage for 2s, 3 times, Lv2");
    }

    #[test]
    fn skill_texts_say_things_once() {
        assert_eq!(slot_label("game3"), "GAME3");
        assert_eq!(unlock_condition("Unlocks at Level 11"), "Level 11");
        assert_eq!(unlock_condition("Legendary+"), "Legendary+");
    }

    #[test]
    fn the_ascensions_view_ends_when_no_team_has_units() {
        let mut builder = CompBuilder {
            view: View::Ascensions,
            ..CompBuilder::default()
        };
        let tile = (0..=u8::MAX)
            .find(|tile| builder.comp.teams[0].board.side(*tile).is_some())
            .unwrap();
        builder.comp.teams[0]
            .place(tile, UnitId::Hero("thoran".into()))
            .unwrap();
        builder.keep_view_valid();
        assert!(builder.view == View::Ascensions);
        builder.comp.teams[0].units.clear();
        builder.keep_view_valid();
        assert!(builder.view == View::Formations);
    }

    #[test]
    fn adding_a_team_shows_it_and_stops_at_the_limit() {
        let mut builder = CompBuilder {
            selected_tile: Some(3),
            ..CompBuilder::default()
        };
        builder.add_team();
        assert_eq!((builder.comp.teams.len(), builder.team), (2, 1));
        assert_eq!(builder.comp.teams[1].name, "Team 2");
        assert_eq!(builder.selected_tile, None);
        while builder.comp.teams.len() < MAX_TEAMS {
            builder.add_team();
        }
        builder.team = 0;
        builder.add_team();
        assert_eq!((builder.comp.teams.len(), builder.team), (MAX_TEAMS, 0));
    }

    #[test]
    fn removing_a_team_keeps_the_shown_team_and_the_skill_window_in_step() {
        let mut builder = CompBuilder::default();
        for _ in 0..3 {
            builder.add_team();
        }
        // Showing team 3 (Team 4), skill window on team 2.
        builder.team = 3;
        builder.skill_window = Some(SkillWindow {
            unit: UnitId::Hero("a".into()),
            on_board: Some((2, 5)),
        });
        builder.remove_team(0);
        assert_eq!(builder.team, 2);
        assert_eq!(builder.comp.teams[builder.team].name, "Team 4");
        assert_eq!(
            builder.skill_window.as_ref().unwrap().on_board,
            Some((1, 5))
        );
        // The window's own team goes: it closes.
        builder.remove_team(1);
        assert!(builder.skill_window.is_none());
        assert_eq!(builder.comp.teams[builder.team].name, "Team 4");
        // The shown last team goes: the one before it is shown.
        builder.selected_tile = Some(7);
        builder.remove_team(builder.team);
        assert_eq!(builder.team, 0);
        assert_eq!(builder.selected_tile, None);
        // The last team stays.
        builder.remove_team(0);
        assert_eq!(builder.comp.teams.len(), 1);
    }

    #[test]
    fn a_team_with_units_asks_before_it_goes() {
        let mut builder = CompBuilder::default();
        builder.add_team();
        let tile = (1..=45)
            .find(|&id| builder.comp.teams[1].board.side(id).is_some())
            .unwrap();
        builder.comp.teams[1]
            .place(tile, UnitId::Hero("a".into()))
            .unwrap();
        builder.ask_remove_team(1);
        assert_eq!(builder.confirm_remove_team, Some(1));
        assert_eq!(builder.comp.teams.len(), 2);
        builder.confirm_remove_team = None;
        builder.ask_remove_team(0);
        assert_eq!(builder.confirm_remove_team, None);
        assert_eq!(builder.comp.teams.len(), 1);
        assert_eq!(builder.team, 0);
    }

    #[test]
    fn search_finds_name_faction_and_class() {
        assert!(unit_matches("", "Thoran", "Graveborn", "Tank"));
        assert!(unit_matches("  ", "Thoran", "Graveborn", "Tank"));
        assert!(unit_matches("thor", "Thoran", "Graveborn", "Tank"));
        assert!(unit_matches("GRAVE", "Thoran", "Graveborn", "Tank"));
        assert!(unit_matches(" tank ", "Thoran", "Graveborn", "Tank"));
        assert!(!unit_matches("mage", "Thoran", "Graveborn", "Tank"));
        assert!(!unit_matches("lightbearer", "Thoran", "Graveborn", "Tank"));
    }

    #[test]
    fn remove_applies_only_to_the_unit_the_window_was_opened_for() {
        let mut comp = Comp::new();
        comp.add_team();
        let tile = (1..=45)
            .find(|&id| comp.teams[0].board.side(id).is_some())
            .unwrap();
        let hero = |id: &str| UnitId::Hero(id.to_owned());
        comp.teams[0].place(tile, hero("a")).unwrap();
        comp.teams[1].place(tile, hero("b")).unwrap();
        let window = SkillWindow {
            unit: hero("a"),
            on_board: Some((0, tile)),
        };
        assert_eq!(window.removable(&comp), Some((0, tile)));
        let other_team = SkillWindow {
            unit: hero("a"),
            on_board: Some((1, tile)),
        };
        assert_eq!(other_team.removable(&comp), None);
        comp.teams[0].place(tile, hero("c")).unwrap();
        assert_eq!(window.removable(&comp), None);
        let from_list = SkillWindow {
            unit: hero("c"),
            on_board: None,
        };
        assert_eq!(from_list.removable(&comp), None);
    }

    #[test]
    fn units_sort_by_faction_in_game_order_then_name() {
        let unit = |name: &str, faction: &str| UnitEntry {
            id: UnitId::Hero(name.to_lowercase()),
            name: name.to_owned(),
            faction: faction.to_owned(),
            class: String::new(),
        };
        let mut units = vec![
            unit("Zanie", "Unknown"),
            unit("thoran", "Graveborn"),
            unit("Vala", "Lightbearer"),
            unit("Antandra", "Mauler"),
            unit("Lucius", "Lightbearer"),
            unit("Reinier", "Dimensional"),
        ];
        sort_units(&mut units);
        let names: Vec<&str> = units.iter().map(|u| u.name.as_str()).collect();
        assert_eq!(
            names,
            ["Lucius", "Vala", "Antandra", "thoran", "Reinier", "Zanie"]
        );
    }

    #[test]
    fn every_map_has_a_translated_name() {
        for map in maps() {
            assert_ne!(map_name(&map.key), map.key, "{}", map.key);
            assert!(!map_name(&map.key).starts_with("comp-map"), "{}", map.key);
        }
    }
}
