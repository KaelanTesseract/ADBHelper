//! The boss of a team: the list from the picture package
//! (`data/bosses.json`, from gacha.gg), the picker next to the team name
//! and the boss pictures for the share picture.

use super::comp_builder::{texture, CompBuilder};
use super::*;
use crate::comp::bosses::{Boss, BossFile, FILE};
use crate::comp_image::{BossArt, BossPicture};

/// Edge of a boss head in the picker.
const HEAD: f32 = 26.0;
/// Width of the closed boss picker when the column has room for it.
pub(super) const PICKER_WIDTH: f32 = 240.0;
const PICKER_HEIGHT: f32 = 520.0;
/// A Yaphalla hex is shrunk to this edge, aspect kept.
const HEX_EDGE: u32 = 160;

/// The bosses of the picture package; none without the file.
pub(super) fn load_bosses() -> Vec<Boss> {
    crate::assets::find(FILE)
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<BossFile>(&bytes).ok())
        .map(|file| file.bosses)
        .unwrap_or_default()
}

/// Name and pictures of the boss `key` for the share picture.
pub(super) fn boss_picture(key: &str) -> Option<BossPicture> {
    let boss = load_bosses().into_iter().find(|boss| boss.key == key)?;
    let open = |file: &Option<String>| file.as_deref().and_then(crate::assets::open_found);
    Some(BossPicture {
        banner: open(&boss.banner),
        head: open(&boss.head),
        art: if boss.is_yaphalla() {
            BossArt::Yaphalla
        } else {
            BossArt::GachaGg
        },
        name: boss.name,
    })
}

/// A square from the upper middle of a portrait (the face), from the
/// middle of a wide picture.
fn square(image: &image::RgbaImage) -> image::RgbaImage {
    let side = image.width().min(image.height());
    let x = (image.width() - side) / 2;
    let y = (image.height() - side) / 4;
    image::imageops::crop_imm(image, x, y, side, side).to_image()
}

/// Width of the "Boss" label in front of the picker.
pub(super) fn boss_label_width(ui: &egui::Ui) -> f32 {
    egui::WidgetText::from(tr!("comp-boss"))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Body,
        )
        .size()
        .x
}

fn texture_key(boss: &Boss) -> String {
    format!("boss:{}", boss.key)
}

impl CompBuilder {
    /// Reads the boss list and its heads once (again after new pictures).
    pub(super) fn ensure_bosses(&mut self, context: &egui::Context) {
        if self.bosses.is_some() {
            return;
        }
        let bosses = load_bosses();
        for boss in &bosses {
            let picture = boss.head.as_ref().or(boss.banner.as_ref());
            if let Some(image) = picture.and_then(|file| crate::assets::open_found(file)) {
                let key = texture_key(boss);
                // A Yaphalla hex brings its frame and stays whole.
                let image = if boss.is_yaphalla() {
                    image::DynamicImage::ImageRgba8(image)
                        .resize(HEX_EDGE, HEX_EDGE, image::imageops::FilterType::Triangle)
                        .to_rgba8()
                } else {
                    square(&image)
                };
                let handle = texture(context, &key, image);
                self.textures.insert(key, handle);
            }
        }
        self.bosses = Some(bosses);
    }

    /// The boss picker of the shown team, `width` wide when closed: "No
    /// boss" and every boss by its group, each with its head.
    pub(super) fn boss_picker(&mut self, ui: &mut egui::Ui, width: f32) {
        self.ensure_bosses(ui.ctx());
        let bosses = self.bosses.as_deref().unwrap_or_default();
        let textures = &self.textures;
        let team = &mut self.comp.teams[self.team];
        let head = |boss: &Boss| {
            textures.get(&texture_key(boss)).map(|texture| {
                let image = egui::Image::new(texture).fit_to_exact_size(egui::vec2(HEAD, HEAD));
                if boss.is_yaphalla() {
                    image
                } else {
                    image.corner_radius(HEAD / 2.0)
                }
            })
        };
        let chosen = team
            .boss
            .as_deref()
            .and_then(|key| bosses.iter().find(|boss| boss.key == key));
        let none = tr!("comp-boss-none").to_string();
        let combo = egui::ComboBox::from_id_salt("comp-team-boss")
            .width(width)
            .height(PICKER_HEIGHT)
            // A long name is cut short instead of widening the column.
            .truncate();
        let combo = match (chosen, chosen.and_then(head)) {
            (Some(boss), Some(image)) => combo.selected_text((image, boss.name.clone())),
            (Some(boss), None) => combo.selected_text(boss.name.clone()),
            // A boss the list does not know (any more) keeps its key.
            (None, _) => combo.selected_text(team.boss.clone().unwrap_or_else(|| none.clone())),
        };
        ui.label(egui::RichText::new(tr!("comp-boss")).color(ColorTokens::TEXT_SECONDARY));
        let response = combo.show_ui(ui, |ui| {
            if bosses.is_empty() {
                ui.label(
                    egui::RichText::new(tr!("comp-boss-missing"))
                        .color(ColorTokens::TEXT_SECONDARY),
                );
            }
            if ui
                .add(egui::Button::selectable(team.boss.is_none(), none.clone()))
                .clicked()
            {
                team.boss = None;
            }
            let mut group: Option<&str> = None;
            for boss in bosses {
                if group != Some(boss.group.as_str()) {
                    group = Some(boss.group.as_str());
                    ui.add_space(SpaceTokens::SM);
                    ui.label(
                        egui::RichText::new(&boss.group)
                            .small()
                            .strong()
                            .color(ColorTokens::TEXT_SECONDARY),
                    );
                }
                let selected = team.boss.as_deref() == Some(boss.key.as_str());
                let button = match head(boss) {
                    Some(image) => egui::Button::selectable(selected, (image, boss.name.as_str())),
                    None => egui::Button::selectable(selected, boss.name.as_str()),
                };
                if ui
                    .add(button.min_size(egui::vec2(PICKER_WIDTH - 16.0, HEAD + 4.0)))
                    .clicked()
                {
                    team.boss = Some(boss.key.clone());
                }
            }
        });
        response.response.on_hover_text(tr!("comp-boss-hint"));
    }
}
