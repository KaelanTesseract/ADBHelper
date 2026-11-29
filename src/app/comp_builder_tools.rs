//! The Comp Builder tools: the left column (artifacts and tile brushes),
//! the "Arena Presets" and "Customize Player" windows and the row under the
//! board (invert, clear, copy, save, all teams).

use super::comp_builder::{map_name, CompBuilder, LeftTab};
use super::comp_builder_board::{paint_hex, SQRT3};
use super::*;
use crate::afk_journey::progression::hero_db::HeroRecord;
use crate::comp::board::Side;
use crate::comp::data::{artifacts, maps, special_units, ArtifactInfo};
use crate::comp::{Brush, Team, TileKind, UnitId};
use crate::comp_image::{self, Kind, Pictures, UnitPicture, BACKGROUNDS, OUTLINES};
use crate::design_system::RadiusTokens;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// Edge of an artifact button in the left column.
const ARTIFACT_BUTTON: f32 = 70.0;
/// Size of one map preview in the presets window.
const PREVIEW: egui::Vec2 = egui::vec2(150.0, 130.0);
const PREVIEWS_PER_ROW: usize = 6;
const SWATCH: f32 = 30.0;

/// The slot an artifact from the list goes to: the chosen slot when it
/// exists in the team, else the first free own slot, else the first own
/// slot. `None` when the map has no own slot.
pub(super) fn artifact_target(team: &Team, chosen: Option<(Side, usize)>) -> Option<(Side, usize)> {
    let exists = |(side, index): (Side, usize)| {
        let list = match side {
            Side::Player => &team.artifacts[0],
            Side::Enemy => &team.artifacts[1],
        };
        index < list.len()
    };
    if let Some(chosen) = chosen.filter(|&slot| exists(slot)) {
        return Some(chosen);
    }
    let own = &team.artifacts[0];
    let index = own.iter().position(Option::is_none).unwrap_or(0);
    (index < own.len()).then_some((Side::Player, index))
}

/// The artifacts of a sub tab, in list order.
fn artifacts_of(seasonal: bool) -> impl Iterator<Item = &'static ArtifactInfo> {
    artifacts()
        .iter()
        .filter(move |artifact| artifact.seasonal == seasonal)
}

/// `%APPDATA%\ADBHelper\comps\<name>.png`; the folder is not created here.
pub(super) fn picture_file(name: &str) -> std::io::Result<PathBuf> {
    Ok(crate::settings::file("comps")?.join(format!("{name}.png")))
}

/// Name and portrait of a unit for the shared picture, from the same files
/// as the textures of the tab.
fn unit_picture(heroes: &BTreeMap<String, HeroRecord>, unit: &UnitId) -> UnitPicture {
    match unit {
        UnitId::Hero(id) => match heroes.get(id) {
            Some(hero) => UnitPicture {
                name: hero.name.clone(),
                portrait: super::hero_box::portrait_image(hero),
                faction: Some(hero.faction.clone()),
                hex: hex_image(unit),
            },
            None => UnitPicture {
                name: id.clone(),
                portrait: None,
                faction: None,
                hex: hex_image(unit),
            },
        },
        UnitId::Special(key) => UnitPicture {
            name: special_units()
                .iter()
                .find(|special| &special.key == key)
                .map_or_else(|| key.clone(), |special| special.name.clone()),
            portrait: crate::assets::open_found(&format!("comp/units/{key}.png")),
            faction: None,
            hex: hex_image(unit),
        },
    }
}

/// The finished hex picture of a unit from the release pictures
/// (`hexes/heroes/<id>.png`, `hexes/units/<key>.png`), if there is one.
pub(super) fn hex_image(unit: &UnitId) -> Option<image::RgbaImage> {
    crate::assets::open_found(&hex_file(unit))
}

/// Where the hex picture of a unit lies in the picture folder.
pub(super) fn hex_file(unit: &UnitId) -> String {
    match unit {
        UnitId::Hero(id) => format!("hexes/heroes/{id}.png"),
        UnitId::Special(key) => format!("hexes/units/{key}.png"),
    }
}

pub(super) fn artifact_picture(key: &str) -> Option<image::RgbaImage> {
    crate::assets::open_found(&format!("comp/artifacts/{key}.png"))
}

/// The picture of one team, as the "Copy" and "Save" buttons make it.
pub(super) fn team_picture(
    comp: &crate::comp::Comp,
    team: usize,
    heroes: &BTreeMap<String, HeroRecord>,
) -> image::RgbaImage {
    let unit = |unit: &UnitId| unit_picture(heroes, unit);
    let pictures = Pictures {
        unit: &unit,
        artifact: &artifact_picture,
        logo: comp_image::load_logo(),
        faction_icon: Some(&crate::afk_journey::progression::hero_portraits::faction_icon),
        map_name: Some(&map_name),
        boss: Some(&super::comp_builder_bosses::boss_picture),
    };
    let title = comp.teams[team].title(team);
    comp_image::team_picture(
        &comp.teams[team],
        &title,
        &comp.options,
        &comp.style,
        &pictures,
    )
}

/// The ascension picture of one team, as the Ascensions view makes it.
pub(super) fn ascension_team_picture(
    comp: &crate::comp::Comp,
    team: usize,
    heroes: &BTreeMap<String, HeroRecord>,
) -> image::RgbaImage {
    let unit = |unit: &UnitId| unit_picture(heroes, unit);
    let pictures = Pictures {
        unit: &unit,
        artifact: &artifact_picture,
        logo: comp_image::load_logo(),
        faction_icon: Some(&crate::afk_journey::progression::hero_portraits::faction_icon),
        map_name: Some(&map_name),
        boss: None,
    };
    let title = comp.teams[team].title(team);
    comp_image::ascension_picture(
        &comp.teams[team],
        &title,
        comp.options.card_style,
        comp.options.hide_logo,
        &pictures,
    )
}

/// All teams with something in them; `None` when every team is empty.
fn all_teams_picture(
    comp: &crate::comp::Comp,
    heroes: &BTreeMap<String, HeroRecord>,
) -> Option<image::RgbaImage> {
    let unit = |unit: &UnitId| unit_picture(heroes, unit);
    let pictures = Pictures {
        unit: &unit,
        artifact: &artifact_picture,
        logo: comp_image::load_logo(),
        faction_icon: Some(&crate::afk_journey::progression::hero_portraits::faction_icon),
        map_name: Some(&map_name),
        boss: Some(&super::comp_builder_bosses::boss_picture),
    };
    comp_image::all_teams_picture(comp, &pictures)
}

/// Writes the picture to `comps\<name>.png`, creating the folder.
pub(super) fn save_picture(picture: &image::RgbaImage, name: &str) -> Result<PathBuf, String> {
    let file = picture_file(name).map_err(|error| error.to_string())?;
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    picture
        .save(&file)
        .map(|()| file)
        .map_err(|error| error.to_string())
}

fn brush_label(brush: Option<Brush>) -> String {
    match brush {
        None => tr!("comp-brush-hero"),
        Some(Brush::Player) => tr!("comp-brush-player"),
        Some(Brush::Enemy) => tr!("comp-brush-enemy"),
        Some(Brush::Breakable) => tr!("comp-brush-breakable"),
        Some(Brush::Unbreakable) => tr!("comp-brush-unbreakable"),
        Some(Brush::HeroSwap) => tr!("comp-brush-hero-swap"),
    }
    .to_owned()
}

/// The tile kind a brush paints, for its colour swatch.
fn brush_kind(brush: Brush) -> Option<TileKind> {
    match brush {
        Brush::Player => Some(TileKind::Player),
        Brush::Enemy => Some(TileKind::Enemy),
        Brush::Breakable => Some(TileKind::Breakable),
        Brush::Unbreakable => Some(TileKind::Unbreakable),
        Brush::HeroSwap => None,
    }
}

fn color(rgba: image::Rgba<u8>) -> egui::Color32 {
    let [r, g, b, a] = rgba.0;
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// The tiles and artifact slots of a team, small and without units, fitted
/// into `rect`.
fn paint_preview(
    painter: &egui::Painter,
    rect: egui::Rect,
    team: &Team,
    style: &crate::comp::PlayerStyle,
) {
    let options = crate::comp::ViewOptions {
        enemy: true,
        empty_artifacts: true,
        ..Default::default()
    };
    let items = comp_image::layout(team, &options);
    if items.is_empty() {
        return;
    }
    let (left, top, right, bottom) = comp_image::extent(&items);
    let scale = (rect.width() / (right - left)).min(rect.height() / (bottom - top));
    let middle = egui::pos2((left + right) / 2.0, (top + bottom) / 2.0);
    for item in &items {
        let (x, y) = item.center;
        let center = rect.center() + egui::vec2((x - middle.x) * scale, (y - middle.y) * scale);
        let radius = item.radius * scale - 1.0;
        match &item.kind {
            Kind::Tile { tile, .. } => {
                let (fill, outline) = comp_image::tile_style(*tile, style);
                paint_hex(
                    painter,
                    center,
                    radius,
                    fill.map(color),
                    egui::Stroke::new(1.0, color(outline)),
                );
            }
            Kind::Artifact { .. } => paint_hex(
                painter,
                center,
                radius,
                None,
                egui::Stroke::new(1.0, ColorTokens::BORDER_CONTROL),
            ),
        }
    }
}

impl CompBuilder {
    /// The left tool column.
    pub(super) fn left_column(&mut self, ui: &mut egui::Ui) {
        let full = egui::vec2(ui.available_width(), SizeTokens::CONTROL);
        if ui
            .add(egui::Button::new(tr!("comp-arena-presets")).min_size(full))
            .clicked()
        {
            self.presets_open = true;
        }
        if ui
            .add(egui::Button::new(tr!("comp-customize-player")).min_size(full))
            .clicked()
        {
            self.customize_open = true;
        }
        ui.add_space(SpaceTokens::SM);
        self.saved_teams_section(ui);
        ui.add_space(SpaceTokens::SM);
        ui.horizontal_wrapped(|ui| {
            for (tab, label) in [
                (LeftTab::Artifacts, tr!("comp-left-artifacts")),
                (LeftTab::Tiles, tr!("comp-left-tiles")),
            ] {
                if ui
                    .add(egui::Button::selectable(self.left_tab == tab, label))
                    .clicked()
                {
                    self.left_tab = tab;
                }
            }
        });
        ui.separator();
        match self.left_tab {
            LeftTab::Artifacts => self.artifact_list(ui),
            LeftTab::Tiles => self.tile_tools(ui),
        }
    }

    fn artifact_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            for (seasonal, label) in [
                (true, tr!("comp-artifacts-seasonal")),
                (false, tr!("comp-artifacts-pre-season")),
            ] {
                if ui
                    .add(egui::Button::selectable(
                        self.pre_season_artifacts != seasonal,
                        label,
                    ))
                    .clicked()
                {
                    self.pre_season_artifacts = !seasonal;
                }
            }
        });
        ui.add_space(SpaceTokens::XS);
        ui.label(
            egui::RichText::new(tr!("comp-artifacts-hint"))
                .small()
                .color(ColorTokens::TEXT_SECONDARY),
        );
        ui.add_space(SpaceTokens::XS);
        let team = &self.comp.teams[self.team];
        let used: Vec<&str> = team
            .artifacts
            .iter()
            .flatten()
            .flatten()
            .map(String::as_str)
            .collect();
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("comp-artifacts")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(SpaceTokens::XS, SpaceTokens::XS);
                    for artifact in artifacts_of(!self.pre_season_artifacts) {
                        let in_team = used.contains(&artifact.key.as_str());
                        if self.artifact_button(ui, artifact, in_team) {
                            clicked = Some(artifact.key.clone());
                        }
                    }
                });
            });
        if let Some(key) = clicked {
            self.click_artifact(key);
        }
    }

    /// A square button with the artifact's picture, or its name without one.
    fn artifact_button(&self, ui: &mut egui::Ui, artifact: &ArtifactInfo, in_team: bool) -> bool {
        let size = egui::vec2(ARTIFACT_BUTTON, ARTIFACT_BUTTON);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        let painter = ui.painter();
        let (fill, stroke) = if in_team {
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
        let key = format!("artifact:{}", artifact.key);
        match self.textures.get(&key) {
            Some(picture) => {
                painter.image(
                    picture.id(),
                    super::comp_builder_board::fit_rect(rect.shrink(2.0), picture.size()),
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            None => {
                let galley = painter.layout(
                    artifact.name.clone(),
                    egui::FontId::proportional(TypeTokens::BODY - 1.0),
                    ColorTokens::TEXT_PRIMARY,
                    rect.width() - 8.0,
                );
                painter.galley(
                    rect.center() - galley.size() / 2.0,
                    galley,
                    ColorTokens::TEXT_PRIMARY,
                );
            }
        }
        response.on_hover_text(&artifact.name).clicked()
    }

    /// An artifact in the list was clicked: it goes to the chosen slot, else
    /// to the first free own slot.
    fn click_artifact(&mut self, key: String) {
        let team = &mut self.comp.teams[self.team];
        match artifact_target(team, self.selected_artifact) {
            Some((side, index)) => {
                team.set_artifact(side, index, Some(key));
                self.selected_artifact = None;
                self.message = None;
            }
            None => self.message = Some(tr!("comp-artifacts-no-slot").to_owned()),
        }
    }

    fn tile_tools(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(tr!("comp-tiles-hint"))
                .small()
                .color(ColorTokens::TEXT_SECONDARY),
        );
        ui.add_space(SpaceTokens::XS);
        let width = ui.available_width();
        for brush in [
            None,
            Some(Brush::Player),
            Some(Brush::Enemy),
            Some(Brush::Breakable),
            Some(Brush::Unbreakable),
            Some(Brush::HeroSwap),
        ] {
            let response = ui.add(
                egui::Button::selectable(self.brush == brush, brush_label(brush))
                    .min_size(egui::vec2(width, SizeTokens::CONTROL)),
            );
            let swatch = brush.and_then(brush_kind).map(|kind| {
                comp_image::tile_style(
                    crate::comp::Tile {
                        kind,
                        hero_swap: false,
                    },
                    &self.comp.style,
                )
            });
            if let Some((fill, outline)) = swatch {
                let center = response.rect.right_center() - egui::vec2(18.0, 0.0);
                paint_hex(
                    ui.painter(),
                    center,
                    10.0,
                    fill.map(color),
                    egui::Stroke::new(1.5, color(outline)),
                );
            }
            if response.clicked() {
                self.brush = brush;
                self.selected_tile = None;
                self.selected_unit = None;
                self.selected_artifact = None;
            }
        }
    }

    /// "Arena Presets": every map as a small preview; a click sets it for
    /// the current team.
    pub(super) fn presets_window(&mut self, context: &egui::Context) {
        if !self.presets_open {
            return;
        }
        let mut open = true;
        let mut chosen = None;
        let current = self.comp.teams[self.team].map.clone();
        egui::Window::new(tr!("comp-arena-presets"))
            .id(egui::Id::unique("comp-arena-presets"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                egui::Grid::new("comp-preset-grid")
                    .spacing(egui::vec2(SpaceTokens::SM, SpaceTokens::SM))
                    .show(ui, |ui| {
                        for (index, map) in maps().iter().enumerate() {
                            let mut team = Team::new();
                            team.set_map(&map.key);
                            let size = PREVIEW + egui::vec2(0.0, SizeTokens::ROW);
                            let (rect, response) =
                                ui.allocate_exact_size(size, egui::Sense::click());
                            let selected = map.key == current;
                            let painter = ui.painter_at(rect);
                            painter.rect(
                                rect,
                                RadiusTokens::SM,
                                if response.hovered() {
                                    ColorTokens::BG_CONTROL_HOVER
                                } else {
                                    ColorTokens::BG_FIELD
                                },
                                egui::Stroke::new(
                                    if selected { 2.0 } else { 1.0 },
                                    if selected {
                                        ColorTokens::SELECTION
                                    } else {
                                        ColorTokens::BORDER
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            let picture = egui::Rect::from_min_size(rect.min, PREVIEW).shrink(8.0);
                            paint_preview(&painter, picture, &team, &self.comp.style);
                            painter.text(
                                egui::pos2(rect.center().x, rect.bottom() - SizeTokens::ROW / 2.0),
                                egui::Align2::CENTER_CENTER,
                                map_name(&map.key),
                                egui::FontId::proportional(TypeTokens::BODY),
                                ColorTokens::TEXT_PRIMARY,
                            );
                            if response.clicked() {
                                chosen = Some(map.key.clone());
                            }
                            if (index + 1) % PREVIEWS_PER_ROW == 0 {
                                ui.end_row();
                            }
                        }
                    });
            });
        if let Some(key) = chosen {
            self.comp.teams[self.team].set_map(&key);
            self.selected_tile = None;
            self.selected_artifact = None;
            open = false;
        }
        if !open {
            self.presets_open = false;
        }
    }

    /// "Customize Player": fill and frame of the own hexes, with a preview.
    pub(super) fn customize_window(&mut self, context: &egui::Context) {
        if !self.customize_open {
            return;
        }
        let mut open = true;
        let style = &mut self.comp.style;
        egui::Window::new(tr!("comp-customize-player"))
            .id(egui::Id::unique("comp-customize-player"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.strong(tr!("comp-player-background"));
                        swatches(ui, &BACKGROUNDS, &mut style.background);
                        ui.add_space(SpaceTokens::MD);
                        ui.strong(tr!("comp-player-outline"));
                        swatches(ui, &OUTLINES, &mut style.outline);
                    });
                    ui.add_space(SpaceTokens::LG);
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(120.0, 130.0), egui::Sense::hover());
                    let (fill, outline) = comp_image::tile_style(
                        crate::comp::Tile {
                            kind: TileKind::Player,
                            hero_swap: false,
                        },
                        style,
                    );
                    let painter = ui.painter_at(rect);
                    paint_hex(
                        &painter,
                        rect.center(),
                        rect.width() / SQRT3 - 2.0,
                        fill.map(color),
                        egui::Stroke::new(3.0, color(outline)),
                    );
                });
            });
        if !open {
            self.customize_open = false;
        }
    }

    /// The row under the board.
    pub(super) fn board_tools(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(egui::Button::selectable(
                    self.comp.options.inverted,
                    tr!("comp-invert-tiles"),
                ))
                .clicked()
            {
                self.comp.options.inverted = !self.comp.options.inverted;
            }
            if ui.button(tr!("comp-clear-units")).clicked() {
                self.comp.teams[self.team].clear_units();
                self.selected_tile = None;
            }
            if ui.button(tr!("comp-clear-team")).clicked() {
                self.confirm_clear_team = true;
            }
            ui.separator();
            if ui.button(tr!("comp-copy-picture")).clicked() {
                let picture = team_picture(&self.comp, self.team, &self.heroes);
                self.message = Some(match crate::hero_box_image::copy_to_clipboard(&picture) {
                    Ok(()) => tr!("comp-picture-copied").to_owned(),
                    Err(error) => tr!("comp-picture-copy-failed", error = error),
                });
            }
            if ui.button(tr!("comp-save-picture")).clicked() {
                let picture = team_picture(&self.comp, self.team, &self.heroes);
                let name = self.comp.teams[self.team].file_stem(self.team);
                self.report_saved(save_picture(&picture, &name));
            }
            if ui.button(tr!("comp-all-teams")).clicked() {
                self.all_teams();
            }
            if let Some(folder) = &self.saved_folder {
                if ui.button(tr!("comp-open-folder")).clicked() {
                    if let Err(error) = crate::logfile::open_directory(folder) {
                        self.message = Some(tr!("comp-open-folder-failed", error = error));
                    }
                }
            }
        });
    }

    pub(super) fn report_saved(&mut self, result: Result<PathBuf, String>) {
        self.message = Some(match result {
            Ok(file) => {
                self.saved_folder = file.parent().map(PathBuf::from);
                tr!("comp-picture-saved", path = file.display().to_string())
            }
            Err(error) => tr!("comp-picture-save-failed", error = error),
        });
    }

    /// "All Teams": copied to the clipboard and saved as `all-teams.png`.
    fn all_teams(&mut self) {
        let Some(picture) = all_teams_picture(&self.comp, &self.heroes) else {
            self.message = Some(tr!("comp-all-teams-empty").to_owned());
            return;
        };
        let copied = crate::hero_box_image::copy_to_clipboard(&picture);
        let saved = save_picture(&picture, "all-teams");
        self.message = Some(match (saved, copied) {
            (Ok(file), copied) => {
                self.saved_folder = file.parent().map(PathBuf::from);
                let path = file.display().to_string();
                if copied.is_ok() {
                    tr!("comp-all-teams-done", path = path)
                } else {
                    tr!("comp-picture-saved", path = path)
                }
            }
            (Err(_), Ok(())) => tr!("comp-picture-copied").to_owned(),
            (Err(error), Err(_)) => tr!("comp-picture-save-failed", error = error),
        });
    }

    /// "Clear All" of the current team: units, artifacts and map.
    pub(super) fn confirm_clear_team(&mut self, context: &egui::Context) {
        if !self.confirm_clear_team {
            return;
        }
        let (mut clear, mut cancel) = (false, false);
        let response = egui::Modal::new(egui::Id::unique("comp-clear-team"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.label(tr!(
                    "comp-clear-team-question",
                    name = self.comp.teams[self.team].title(self.team)
                ));
                ui.add_space(SpaceTokens::MD);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clear = ui.button(tr!("comp-clear-team-yes")).clicked();
                    cancel = ui.button(tr!("comp-cancel")).clicked();
                });
            });
        if clear {
            self.comp.teams[self.team].clear_all();
            self.selected_tile = None;
            self.selected_artifact = None;
        }
        if clear || cancel || response.should_close() {
            self.confirm_clear_team = false;
        }
    }

    /// Artifact pictures for the list and the board; missing ones show the
    /// name.
    pub(super) fn load_artifact_textures(&mut self, context: &egui::Context) {
        for artifact in artifacts() {
            let key = format!("artifact:{}", artifact.key);
            if self.textures.contains_key(&key) {
                continue;
            }
            if let Some(image) = artifact_picture(&artifact.key) {
                self.textures.insert(
                    key.clone(),
                    super::comp_builder::texture(context, &key, image),
                );
            }
        }
    }
}

/// A row of colour swatches; a click chooses one.
fn swatches(ui: &mut egui::Ui, colors: &[image::Rgba<u8>], chosen: &mut usize) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(SpaceTokens::XS, SpaceTokens::XS);
        for (index, rgba) in colors.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(SWATCH, SWATCH), egui::Sense::click());
            let selected = *chosen % colors.len() == index;
            ui.painter().rect(
                rect,
                RadiusTokens::SM,
                color(*rgba),
                egui::Stroke::new(
                    if selected { 2.5 } else { 1.0 },
                    if selected {
                        ColorTokens::SELECTION
                    } else {
                        ColorTokens::BORDER_CONTROL
                    },
                ),
                egui::StrokeKind::Outside,
            );
            if response.clicked() {
                *chosen = index;
            }
        }
    });
}

/// The artifact slot under `pos` among the board items, as (side, index).
pub(super) fn artifact_at(
    items: &[comp_image::Item],
    to_screen: impl Fn((f32, f32)) -> egui::Pos2,
    scale: f32,
    pos: egui::Pos2,
) -> Option<(Side, usize)> {
    items.iter().find_map(|item| match item.kind {
        Kind::Artifact { side, index, .. } => {
            let reach = item.radius * scale * SQRT3 / 2.0;
            let side = if side == 0 { Side::Player } else { Side::Enemy };
            (to_screen(item.center).distance(pos) <= reach).then_some((side, index))
        }
        Kind::Tile { .. } => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn team_with_slots(map: &str) -> Team {
        let mut team = Team::new();
        team.set_map(map);
        team
    }

    #[test]
    fn an_artifact_goes_to_the_chosen_slot() {
        let team = team_with_slots("double-artifacts");
        assert_eq!(
            artifact_target(&team, Some((Side::Enemy, 1))),
            Some((Side::Enemy, 1))
        );
    }

    #[test]
    fn without_a_choice_an_artifact_goes_to_the_first_free_own_slot() {
        let mut team = team_with_slots("double-artifacts");
        assert_eq!(artifact_target(&team, None), Some((Side::Player, 0)));
        team.set_artifact(Side::Player, 0, Some("blazing".into()));
        assert_eq!(artifact_target(&team, None), Some((Side::Player, 1)));
        team.set_artifact(Side::Player, 1, Some("blazing".into()));
        // Both taken: the first own slot is replaced.
        assert_eq!(artifact_target(&team, None), Some((Side::Player, 0)));
    }

    #[test]
    fn a_chosen_slot_the_map_no_longer_has_is_ignored() {
        let team = team_with_slots("arena1");
        assert_eq!(
            artifact_target(&team, Some((Side::Enemy, 1))),
            Some((Side::Player, 0))
        );
    }

    #[test]
    fn pictures_are_saved_in_the_comps_folder() {
        let file = picture_file("A1").unwrap();
        assert!(file.ends_with(
            std::path::Path::new("ADBHelper")
                .join("comps")
                .join("A1.png")
        ));
    }

    /// Writes the picture of the "Save to PNG" button for a team with the
    /// first heroes of the local hero database to `ADBHELPER_SAMPLE_PICTURE`.
    #[test]
    #[ignore = "writes a file for a visual check"]
    fn sample_team_picture() {
        let path = std::env::var("ADBHELPER_SAMPLE_PICTURE").expect("ADBHELPER_SAMPLE_PICTURE");
        let db = crate::afk_journey::progression::hero_db::HeroDatabase::load_quietly();
        let mut comp = crate::comp::Comp::new();
        let team = &mut comp.teams[0];
        team.name = "Push Comp".into();
        team.comment =
            "Burst the enemy backline first, then swap Thoran in.\nKeep the healer behind the tank."
                .into();
        let tiles: Vec<u8> = (1..=45)
            .filter(|&id| team.board.side(id) == Some(Side::Player))
            .collect();
        for (tile, id) in tiles.iter().step_by(2).zip(db.heroes.keys()).take(5) {
            team.place(*tile, UnitId::Hero(id.clone())).unwrap();
        }
        team.place(tiles[1], UnitId::Special("zanie-turret".into()))
            .unwrap();
        team.set_artifact(Side::Player, 0, Some(artifacts()[0].key.clone()));
        comp.options.enemy = true;
        comp.style.background = 2;
        comp.style.outline = 5;
        team_picture(&comp, 0, &db.heroes).save(path).expect("save");
    }

    #[test]
    fn both_artifact_tabs_have_entries() {
        assert!(artifacts_of(true).count() > 0);
        assert!(artifacts_of(false).count() > 0);
    }

    /// Writes the ascension picture of the first team that has units to
    /// `ADBHELPER_SAMPLE_PICTURE`, through the path of the buttons.
    #[test]
    #[ignore = "writes a file for a visual check"]
    fn sample_ascension_picture() {
        let path = std::env::var("ADBHELPER_SAMPLE_PICTURE").expect("ADBHELPER_SAMPLE_PICTURE");
        let db = crate::afk_journey::progression::hero_db::HeroDatabase::load_quietly();
        let mut comp = crate::comp::Comp::new();
        for (index, id) in db.heroes.keys().take(7).enumerate() {
            comp.teams[0].units.insert(
                index as u8 + 1,
                crate::comp::team::Placed {
                    unit: UnitId::Hero(id.clone()),
                    ascension: None,
                    ex_level: None,
                },
            );
        }
        comp.teams[0].units.insert(
            40,
            crate::comp::team::Placed {
                unit: UnitId::Special("zanie-turret".into()),
                ascension: None,
                ex_level: None,
            },
        );
        super::super::comp_builder_ascensions::apply_own_values(&mut comp, &db);
        for (index, placed) in comp.teams[0].units.values_mut().enumerate() {
            if matches!(placed.unit, UnitId::Hero(_)) {
                placed.ascension =
                    Some(["Elite", "Mythic+", "Supreme+", "Paragon 4"][index % 4].into());
                placed.ex_level = Some(index as u32 * 5);
            }
        }
        comp.options.card_style = std::env::var("ADBHELPER_CARD").is_ok();
        ascension_team_picture(&comp, 0, &db.heroes)
            .save(path)
            .expect("save");
    }
}
