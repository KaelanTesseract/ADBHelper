//! The Comp Builder board: the team's hexes drawn with egui from the same
//! layout as the shared picture (`comp_image::layout`), with placing by
//! click and by drag and drop.

use super::comp_builder::{hex_key, unit_key, CompBuilder, Drag, SkillWindow};
use super::comp_builder_tools::artifact_at;
use super::*;
use crate::comp::board::Side;
use crate::comp::data::artifacts;
use crate::comp::{TileKind, MAX_COMMENT_CHARS, MAX_NAME_CHARS};
use crate::comp_image::{self, Kind};
use crate::design_system::RadiusTokens;

pub(super) const SQRT3: f32 = 1.732_050_8;
/// Small maps do not grow beyond this zoom of the picture's hex size.
const MAX_SCALE: f32 = 1.3;
/// Space between neighbouring hexes, in points.
const HEX_GAP: f32 = 3.0;
/// The team name field keeps at least this width next to the boss picker;
/// below it the picker moves to its own row.
const NAME_MIN_WIDTH: f32 = 160.0;
/// The team name field grows no wider than this.
const NAME_MAX_WIDTH: f32 = 360.0;
const DUPLICATE: egui::Color32 = egui::Color32::from_rgb(224, 48, 58);

fn color(rgba: image::Rgba<u8>) -> egui::Color32 {
    let [r, g, b, a] = rgba.0;
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Corners of a pointy-top hex, starting at the top, clockwise.
fn hex_points(center: egui::Pos2, radius: f32) -> [egui::Pos2; 6] {
    std::array::from_fn(|k| {
        let angle = (60.0 * k as f32 - 90.0).to_radians();
        center + radius * egui::vec2(angle.cos(), angle.sin())
    })
}

/// A pointy-top hex with circumradius `radius`.
pub(super) fn paint_hex(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    fill: Option<egui::Color32>,
    stroke: egui::Stroke,
) {
    painter.add(egui::Shape::convex_polygon(
        hex_points(center, radius).to_vec(),
        fill.unwrap_or(egui::Color32::TRANSPARENT),
        stroke,
    ));
}

/// Where a point of the hex's bounding square lies in a picture of
/// `size` (width, height): the largest square of the picture covers the
/// bounding square, taken from the top of tall portraits (the face) and
/// from the middle of wide pictures, so nothing is stretched.
fn picture_uv(p: egui::Pos2, center: egui::Pos2, radius: f32, size: [usize; 2]) -> egui::Pos2 {
    let (width, height) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let side = width.min(height);
    let (u_span, v_span) = (side / width, side / height);
    let u_start = (1.0 - u_span) / 2.0;
    let v_start = if height > width {
        0.0
    } else {
        (1.0 - v_span) / 2.0
    };
    egui::pos2(
        u_start + ((p.x - center.x) / (2.0 * radius) + 0.5) * u_span,
        v_start + ((p.y - center.y) / (2.0 * radius) + 0.5) * v_span,
    )
}

/// The texture cut to the hex without stretching (see `picture_uv`); the
/// corners outside the hex are left out.
fn paint_picture(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    texture: &egui::TextureHandle,
    tint: egui::Color32,
) {
    let size = texture.size();
    let uv = |p: egui::Pos2| picture_uv(p, center, radius, size);
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for pos in std::iter::once(center).chain(hex_points(center, radius)) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos,
            uv: uv(pos),
            color: tint,
        });
    }
    for k in 0..6 {
        mesh.add_triangle(0, 1 + k, 1 + (k + 1) % 6);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The largest rect inside `bounds` with the aspect of a picture of `size`
/// (width, height), centred; nothing is cut off or stretched.
pub(super) fn fit_rect(bounds: egui::Rect, size: [usize; 2]) -> egui::Rect {
    let (width, height) = (size[0].max(1) as f32, size[1].max(1) as f32);
    let scale = (bounds.width() / width).min(bounds.height() / height);
    egui::Rect::from_center_size(bounds.center(), egui::vec2(width * scale, height * scale))
}

/// A picture that brings its own hex frame, drawn whole: its height equals
/// the full height of the hex with circumradius `radius`.
fn paint_framed(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    texture: &egui::TextureHandle,
    tint: egui::Color32,
) {
    let size = texture.size();
    let height = radius * 2.0;
    let width = height * size[0].max(1) as f32 / size[1].max(1) as f32;
    let rect = egui::Rect::from_center_size(center, egui::vec2(width, height));
    painter.image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        tint,
    );
}

/// Text centred in a hex, wrapped to its width.
fn hex_text(painter: &egui::Painter, center: egui::Pos2, radius: f32, text: &str, size: f32) {
    let galley = painter.layout(
        text.to_owned(),
        egui::FontId::proportional(size),
        ColorTokens::TEXT_PRIMARY,
        radius * 1.5,
    );
    painter.galley(
        center - galley.size() / 2.0,
        galley,
        ColorTokens::TEXT_PRIMARY,
    );
}

/// A unit in a hex: its finished hex picture (the second texture), else its
/// portrait (the first), or its name without one. `dimmed` shows a
/// hero already placed in the team.
pub(super) fn paint_unit(
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    (texture, hex): (Option<&egui::TextureHandle>, Option<&egui::TextureHandle>),
    name: &str,
    faction: Option<&str>,
    dimmed: bool,
) {
    if let Some(hex) = hex {
        let tint = if dimmed {
            egui::Color32::from_gray(70)
        } else {
            egui::Color32::WHITE
        };
        paint_framed(painter, center, radius, hex, tint);
        return;
    }
    paint_hex(
        painter,
        center,
        radius,
        Some(comp_image::faction_backdrop(faction).map_or(ColorTokens::BG_FIELD, color)),
        egui::Stroke::NONE,
    );
    match texture {
        Some(texture) => {
            let tint = if dimmed {
                egui::Color32::from_gray(70)
            } else {
                egui::Color32::WHITE
            };
            paint_picture(painter, center, radius, texture, tint);
        }
        None => hex_text(
            painter,
            center,
            radius,
            name,
            (radius * 0.3).clamp(9.0, 13.0),
        ),
    }
    if dimmed && texture.is_none() {
        paint_hex(
            painter,
            center,
            radius,
            Some(egui::Color32::from_black_alpha(150)),
            egui::Stroke::NONE,
        );
    }
}

/// Two opposite arrows on a dark disc, as in the game's hero-swap tiles.
fn swap_mark(painter: &egui::Painter, center: egui::Pos2, size: f32) {
    painter.circle_filled(center, size, egui::Color32::from_black_alpha(200));
    let stroke = egui::Stroke::new((size * 0.16).max(1.2), ColorTokens::SELECTION);
    let half = size * 0.55;
    let lift = size * 0.3;
    painter.arrow(
        center + egui::vec2(-half, -lift),
        egui::vec2(2.0 * half, 0.0),
        stroke,
    );
    painter.arrow(
        center + egui::vec2(half, lift),
        egui::vec2(-2.0 * half, 0.0),
        stroke,
    );
}

/// What the board asks for after drawing; applied once the team is no
/// longer borrowed.
enum Action {
    Click(u8),
    Deselect,
    Info(u8),
    Remove(u8),
    Drop(Drag, u8),
    ChooseArtifact(Side, usize),
    ClearArtifact(Side, usize),
}

impl CompBuilder {
    pub(super) fn show_board(&mut self, ui: &mut egui::Ui) {
        self.team_text(ui);
        let options = &mut self.comp.options;
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut options.grid, tr!("comp-grid"));
            ui.checkbox(&mut options.enemy, tr!("comp-enemy"));
            ui.checkbox(&mut options.numbers, tr!("comp-numbers"));
            ui.checkbox(&mut options.empty_artifacts, tr!("comp-empty-artifacts"));
            ui.checkbox(&mut options.hide_logo, tr!("comp-hide-logo"));
        });
        ui.add_space(SpaceTokens::SM);
        // The tool row wraps in a narrow column: the board leaves room for
        // as many rows as it had in the last frame.
        let tools_id = egui::Id::unique("comp-board-tools-height");
        let tools_height = ui
            .data(|data| data.get_temp::<f32>(tools_id))
            .unwrap_or(SizeTokens::CONTROL);
        let tools = tools_height + 2.0 * SpaceTokens::SM;
        let size = ui.available_size() - egui::vec2(0.0, tools);
        self.board(ui, size.max(egui::vec2(100.0, 100.0)));
        ui.add_space(SpaceTokens::SM);
        let used = ui.scope(|ui| self.board_tools(ui)).response.rect.height();
        ui.data_mut(|data| data.insert_temp(tools_id, used));
    }

    /// Name and comment of the shown team, above its board.
    ///
    /// Everything takes its width from the column: the name field gets
    /// what the map name and the boss picker leave, and the boss picker
    /// moves to a second row when the column is too narrow for one.
    fn team_text(&mut self, ui: &mut egui::Ui) {
        let width = ui.available_width();
        let spacing = ui.spacing().item_spacing.x;
        let map = egui::WidgetText::from(
            egui::RichText::new(super::comp_builder::map_name(
                &self.comp.teams[self.team].map,
            ))
            .color(ColorTokens::TEXT_SECONDARY),
        )
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        );
        let map_width = map.size().x;
        let boss_label = super::comp_builder_bosses::boss_label_width(ui);
        let picker = super::comp_builder_bosses::PICKER_WIDTH;
        let save = super::comp_builder_saved::save_button_width(ui);
        let boss_row = boss_label + spacing + picker;
        let one_row =
            width >= NAME_MIN_WIDTH + map_width + SpaceTokens::LG + boss_row + save + 4.0 * spacing;
        let name_width = if one_row {
            width - map_width - SpaceTokens::LG - boss_row - save - 4.0 * spacing
        } else {
            width - map_width - spacing
        };
        ui.horizontal(|ui| {
            let team = &mut self.comp.teams[self.team];
            ui.add(
                egui::TextEdit::singleline(&mut team.name)
                    .id_salt("comp-team-name")
                    .char_limit(MAX_NAME_CHARS)
                    .hint_text(tr!("comp-team-name-hint"))
                    .font(egui::TextStyle::Heading)
                    .desired_width(name_width.clamp(40.0, NAME_MAX_WIDTH)),
            );
            ui.label(map);
            if one_row {
                ui.add_space(SpaceTokens::LG);
                self.boss_picker(ui, picker);
                self.save_team_button(ui);
            }
        });
        if !one_row {
            ui.horizontal(|ui| {
                let left = ui.available_width() - boss_label - save - 2.0 * spacing;
                self.boss_picker(ui, left.clamp(80.0, picker));
                self.save_team_button(ui);
            });
        }
        let team = &mut self.comp.teams[self.team];
        let line = ui.text_style_height(&egui::TextStyle::Body);
        egui::ScrollArea::vertical()
            .id_salt("comp-team-comment")
            .max_height(4.0 * line + 2.0 * SpaceTokens::SM)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut team.comment)
                        .id_salt("comp-team-comment-text")
                        .char_limit(MAX_COMMENT_CHARS)
                        .hint_text(tr!("comp-team-comment-hint"))
                        .desired_rows(2)
                        .desired_width(f32::INFINITY),
                );
            });
    }

    /// The hexes of the current team in `size`, with clicks and dragging.
    fn board(&mut self, ui: &mut egui::Ui, size: egui::Vec2) {
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click_and_drag());
        let team = &self.comp.teams[self.team];
        let options = &self.comp.options;
        let items = comp_image::layout(team, options);
        if items.is_empty() {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr!("comp-board-empty"),
                egui::FontId::proportional(TypeTokens::BODY),
                ColorTokens::TEXT_SECONDARY,
            );
            return;
        }
        let (left, top, right, bottom) = comp_image::extent(&items);
        let scale = (rect.width() / (right - left))
            .min(rect.height() / (bottom - top))
            .min(MAX_SCALE)
            * 0.97;
        let middle = egui::pos2((left + right) / 2.0, (top + bottom) / 2.0);
        let to_screen = |(x, y): (f32, f32)| {
            rect.center() + egui::vec2((x - middle.x) * scale, (y - middle.y) * scale)
        };
        // Hit test on the inner circle: close enough to the hex for a click.
        let tile_at = |pos: egui::Pos2| {
            items.iter().find_map(|item| match item.kind {
                Kind::Tile { id, .. } => {
                    let reach = item.radius * scale * SQRT3 / 2.0;
                    (to_screen(item.center).distance(pos) <= reach).then_some(id)
                }
                Kind::Artifact { .. } => None,
            })
        };
        let artifact_at = |pos: egui::Pos2| artifact_at(&items, to_screen, scale, pos);
        let context = ui.ctx().clone();
        let pointer = context
            .pointer_latest_pos()
            .filter(|pos| rect.contains(*pos));
        let dragging = egui::DragAndDrop::has_payload_of_type::<Drag>(&context);
        let hovered = pointer.and_then(tile_at);
        let duplicates = if options.check_all_duplicates {
            self.comp.duplicates()
        } else {
            Default::default()
        };
        let numbers = team.board.numbers();
        let painter = ui.painter_at(rect);
        for item in &items {
            let center = to_screen(item.center);
            let radius = item.radius * scale - HEX_GAP;
            match &item.kind {
                Kind::Tile { id, tile } => {
                    let (fill, outline) = comp_image::tile_style(*tile, &self.comp.style);
                    let width = if fill.is_some() { 2.5 } else { 1.0 };
                    paint_hex(
                        &painter,
                        center,
                        radius,
                        fill.map(color),
                        egui::Stroke::new(width, color(outline)),
                    );
                    let placed = team.units.get(id);
                    if let Some(placed) = placed {
                        let duplicate = matches!(&placed.unit,
                            crate::comp::UnitId::Hero(hero) if duplicates.contains(hero));
                        let hex = self.textures.get(&hex_key(&placed.unit));
                        paint_unit(
                            &painter,
                            center,
                            if hex.is_some() { radius } else { radius - 3.0 },
                            (self.textures.get(&unit_key(&placed.unit)), hex),
                            &self.unit_name(&placed.unit),
                            self.unit_faction(&placed.unit),
                            false,
                        );
                        if duplicate {
                            paint_hex(
                                &painter,
                                center,
                                radius + 1.0,
                                None,
                                egui::Stroke::new(3.5, DUPLICATE),
                            );
                        } else if hex.is_none() {
                            paint_hex(
                                &painter,
                                center,
                                radius,
                                None,
                                egui::Stroke::new(2.5, color(outline)),
                            );
                        }
                    }
                    if self.selected_tile == Some(*id) {
                        paint_hex(
                            &painter,
                            center,
                            radius + 1.0,
                            None,
                            egui::Stroke::new(2.5, ColorTokens::SELECTION),
                        );
                    } else if hovered == Some(*id) && (dragging || tile.kind != TileKind::Empty) {
                        paint_hex(
                            &painter,
                            center,
                            radius + 1.0,
                            None,
                            egui::Stroke::new(1.5, ColorTokens::GLOW),
                        );
                    }
                    if let Some(number) = numbers.get(id).filter(|_| options.numbers) {
                        let text = number.to_string();
                        if placed.is_some() {
                            let font = egui::FontId::proportional((radius * 0.22).max(10.0));
                            let galley =
                                painter.layout_no_wrap(text, font, ColorTokens::TEXT_PRIMARY);
                            let spot = center + egui::vec2(0.0, radius * 0.62);
                            let pill = egui::Rect::from_center_size(
                                spot,
                                galley.size() + egui::vec2(10.0, 2.0),
                            );
                            painter.rect_filled(
                                pill,
                                RadiusTokens::PILL,
                                egui::Color32::from_black_alpha(200),
                            );
                            painter.galley(
                                spot - galley.size() / 2.0,
                                galley,
                                ColorTokens::TEXT_PRIMARY,
                            );
                        } else {
                            painter.text(
                                center,
                                egui::Align2::CENTER_CENTER,
                                text,
                                egui::FontId::proportional((radius * 0.3).max(11.0)),
                                ColorTokens::TEXT_SECONDARY,
                            );
                        }
                    }
                }
                Kind::Artifact { side, index, slot } => {
                    match slot {
                        Some(key) => match self.textures.get(&format!("artifact:{key}")) {
                            Some(picture) => paint_framed(
                                &painter,
                                center,
                                radius,
                                picture,
                                egui::Color32::WHITE,
                            ),
                            None => {
                                paint_hex(
                                    &painter,
                                    center,
                                    radius,
                                    Some(ColorTokens::BG_SECTION),
                                    egui::Stroke::new(2.0, ColorTokens::BORDER_CONTROL),
                                );
                                let name = artifacts()
                                    .iter()
                                    .find(|artifact| &artifact.key == key)
                                    .map_or(key.as_str(), |artifact| artifact.name.as_str());
                                hex_text(&painter, center, radius, name, 10.0);
                            }
                        },
                        None => paint_hex(
                            &painter,
                            center,
                            radius,
                            None,
                            egui::Stroke::new(1.0, ColorTokens::BORDER_CONTROL),
                        ),
                    }
                    let side = if *side == 0 {
                        Side::Player
                    } else {
                        Side::Enemy
                    };
                    let this = (side, *index);
                    if self.selected_artifact == Some(this) {
                        paint_hex(
                            &painter,
                            center,
                            radius + 1.0,
                            None,
                            egui::Stroke::new(2.5, ColorTokens::SELECTION),
                        );
                    } else if pointer.and_then(artifact_at) == Some(this) {
                        paint_hex(
                            &painter,
                            center,
                            radius + 1.0,
                            None,
                            egui::Stroke::new(1.5, ColorTokens::GLOW),
                        );
                    }
                }
            }
        }
        // Swap marks last, so no later hex covers one.
        for item in &items {
            if let Kind::Tile { tile, .. } = &item.kind {
                if tile.hero_swap && matches!(tile.kind, TileKind::Player | TileKind::Enemy) {
                    let r = item.radius * scale;
                    let spot = to_screen(item.center) + egui::vec2(r * 0.3, -r * 0.55);
                    swap_mark(&painter, spot, (r * 0.2).max(6.0));
                }
            }
        }
        let press = context.input(|input| input.pointer.press_origin());
        let mut action = None;
        let at = response.interact_pointer_pos();
        // A double click on a placed unit takes it off the board.
        let double_clicked_unit = at
            .and_then(tile_at)
            .filter(|id| team.units.contains_key(id))
            .filter(|_| response.double_clicked() && self.brush.is_none());
        if let Some(id) = double_clicked_unit {
            action = Some(Action::Remove(id));
        } else if response.clicked() {
            action = Some(if let Some((side, index)) = at.and_then(artifact_at) {
                Action::ChooseArtifact(side, index)
            } else {
                at.and_then(tile_at).map_or(Action::Deselect, Action::Click)
            });
        } else if response.secondary_clicked() {
            action = if let Some((side, index)) = at.and_then(artifact_at) {
                Some(Action::ClearArtifact(side, index))
            } else {
                at.and_then(tile_at)
                    .filter(|id| team.units.contains_key(id))
                    .map(Action::Info)
            };
        }
        if response.drag_started() && self.brush.is_none() {
            if let Some(id) = press
                .and_then(tile_at)
                .filter(|id| team.units.contains_key(id))
            {
                egui::DragAndDrop::set_payload(&context, Drag::Tile(id));
            }
        }
        if let Some(payload) = response.dnd_release_payload::<Drag>() {
            // A paint tool is active: units are not placed.
            if let Some(target) = pointer.and_then(tile_at).filter(|_| self.brush.is_none()) {
                action = Some(Action::Drop((*payload).clone(), target));
            }
        }
        match action {
            Some(Action::Click(id)) => self.click_tile(id),
            Some(Action::Deselect) => {
                self.selected_tile = None;
                self.selected_artifact = None;
            }
            Some(Action::ChooseArtifact(side, index)) => {
                let slot = Some((side, index));
                self.selected_artifact = if self.selected_artifact == slot {
                    None
                } else {
                    slot
                };
                self.selected_tile = None;
            }
            Some(Action::ClearArtifact(side, index)) => {
                self.comp.teams[self.team].set_artifact(side, index, None);
            }
            Some(Action::Remove(id)) => {
                self.comp.teams[self.team].remove(id);
                self.selected_tile = None;
            }
            Some(Action::Info(id)) => {
                if let Some(placed) = self.comp.teams[self.team].units.get(&id) {
                    self.skill_window = Some(SkillWindow {
                        unit: placed.unit.clone(),
                        on_board: Some((self.team, id)),
                    });
                }
            }
            Some(Action::Drop(Drag::Unit(unit), target)) => {
                if self.place(target, unit) {
                    self.selected_unit = None;
                }
            }
            Some(Action::Drop(Drag::Tile(from), target)) => {
                let result = self.comp.teams[self.team].move_unit(from, target);
                self.report(result);
                self.selected_tile = None;
            }
            None => {}
        }
    }

    /// The dragged unit follows the pointer.
    pub(super) fn paint_drag(&self, context: &egui::Context) {
        let Some(drag) = egui::DragAndDrop::payload::<Drag>(context) else {
            return;
        };
        let Some(pos) = context.pointer_latest_pos() else {
            return;
        };
        let unit = match drag.as_ref() {
            Drag::Unit(unit) => unit.clone(),
            Drag::Tile(id) => match self.comp.teams[self.team].units.get(id) {
                Some(placed) => placed.unit.clone(),
                None => return,
            },
        };
        let painter = context.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("comp-drag"),
        ));
        paint_unit(
            &painter,
            pos,
            30.0,
            (
                self.textures.get(&unit_key(&unit)),
                self.textures.get(&hex_key(&unit)),
            ),
            &self.unit_name(&unit),
            self.unit_faction(&unit),
            false,
        );
        paint_hex(
            &painter,
            pos,
            30.0,
            None,
            egui::Stroke::new(2.0, ColorTokens::GLOW),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tall_portraits_show_their_top_square_unstretched() {
        let center = egui::pos2(100.0, 100.0);
        // A 180×248 portrait: the bounding square maps to the top 180×180.
        let top_left = picture_uv(egui::pos2(80.0, 80.0), center, 20.0, [180, 248]);
        let bottom_right = picture_uv(egui::pos2(120.0, 120.0), center, 20.0, [180, 248]);
        assert_eq!(top_left, egui::pos2(0.0, 0.0));
        assert!((bottom_right.x - 1.0).abs() < 1e-6);
        assert!((bottom_right.y - 180.0 / 248.0).abs() < 1e-6);
        // Square pictures (artifacts) use the whole picture.
        let corner = picture_uv(egui::pos2(120.0, 120.0), center, 20.0, [64, 64]);
        assert_eq!(corner, egui::pos2(1.0, 1.0));
    }
}
