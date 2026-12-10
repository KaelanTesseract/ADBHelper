//! The boss of a team: the list from the picture package
//! (`data/bosses.json`, from gacha.gg), the picker next to the team name
//! and the boss pictures for the share picture.

use super::comp_builder::{show_skill, texture, CompBuilder};
use super::*;
use crate::afk_journey::progression::hero_db::{Skill, SkillLevel};
use crate::comp::bosses::{Boss, BossFile, BossSkill, FILE, GACHA, PASSIVE, ULTIMATE};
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
        // Right-click on the picker: the skills of the chosen boss.
        if response.response.secondary_clicked() {
            if let Some(key) = &team.boss {
                self.boss_window = Some(key.clone());
            }
        }
        response.response.on_hover_text(tr!("comp-boss-hint"));
    }

    /// The skills of the boss whose window is open, like a hero's skill
    /// window: centred, 560 wide, the boss name as title.
    pub(super) fn boss_skill_window(&mut self, context: &egui::Context) {
        let Some(key) = &self.boss_window else {
            return;
        };
        let boss = self
            .bosses
            .as_deref()
            .and_then(|bosses| bosses.iter().find(|boss| &boss.key == key));
        let title = boss.map_or_else(|| key.clone(), |boss| boss.name.clone());
        let skills: Vec<Skill> = boss.map_or_else(Vec::new, |boss| {
            boss.skills.iter().map(shown_skill).collect()
        });
        let credit = boss.and_then(|boss| credit_key(&boss.skills));
        let mut open = true;
        egui::Window::new(title)
            .id(egui::Id::unique("comp-boss-skill-window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(context, |ui| {
                if skills.is_empty() {
                    ui.label(tr!("comp-boss-skills-none"));
                }
                egui::ScrollArea::vertical()
                    .max_height(600.0)
                    .show(ui, |ui| {
                        for skill in &skills {
                            show_skill(ui, skill, None);
                        }
                        if let Some(credit) = credit {
                            ui.label(
                                egui::RichText::new(credit)
                                    .small()
                                    .color(ColorTokens::TEXT_SECONDARY),
                            );
                        }
                    });
            });
        if !open {
            self.boss_window = None;
        }
    }
}

/// A boss skill in the shape of the hero skill window: the ultimate wears
/// the ULT badge, the others "Active" or "Passive".
fn shown_skill(skill: &BossSkill) -> Skill {
    let slot = match skill.kind.as_str() {
        ULTIMATE => "ult",
        PASSIVE => "passive",
        _ => "active",
    };
    Skill {
        slot: slot.into(),
        name: skill.name.clone(),
        cooldown_s: skill.cooldown_s,
        initial_cooldown_s: skill.initial_cooldown_s,
        text: skill.text.clone(),
        levels: skill
            .levels
            .iter()
            .map(|level| SkillLevel {
                level: level.level,
                text: level.text.clone(),
                ..SkillLevel::default()
            })
            .collect(),
        source: skill.source.clone(),
        ..Skill::default()
    }
}

/// The credit line for the source of the skills, if any are shown.
fn credit_key(skills: &[BossSkill]) -> Option<String> {
    let first = skills.first()?;
    Some(if first.source == GACHA {
        tr!("comp-boss-skills-credit-gacha").to_string()
    } else {
        tr!("comp-boss-skills-credit-yaphalla").to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::bosses::{BossSkillLevel, ACTIVE, YAPHALLA_SOURCE};

    fn skill(kind: &str, source: &str) -> BossSkill {
        BossSkill {
            name: "Water Bomb".into(),
            kind: kind.into(),
            cooldown_s: Some(12.0),
            text: "Hits.".into(),
            levels: vec![BossSkillLevel {
                level: 2,
                text: "Hits more.".into(),
            }],
            source: source.into(),
            ..BossSkill::default()
        }
    }

    #[test]
    fn boss_skills_wear_the_badge_of_their_kind() {
        assert_eq!(shown_skill(&skill(ULTIMATE, GACHA)).slot, "ult");
        assert_eq!(shown_skill(&skill(PASSIVE, GACHA)).slot, "passive");
        let shown = shown_skill(&skill(ACTIVE, GACHA));
        assert_eq!(shown.slot, "active");
        assert_eq!(shown.cooldown_s, Some(12.0));
        assert_eq!(shown.levels[0].level, 2);
        assert_eq!(shown.levels[0].text, "Hits more.");
    }

    #[test]
    fn the_credit_names_the_source_or_is_absent() {
        assert_eq!(credit_key(&[]), None);
        assert_eq!(
            credit_key(&[skill(ACTIVE, GACHA)]).as_deref(),
            Some("Skills: gacha.gg")
        );
        assert_eq!(
            credit_key(&[skill(ACTIVE, YAPHALLA_SOURCE)]).as_deref(),
            Some("Skills: Yaphalla")
        );
    }
}
