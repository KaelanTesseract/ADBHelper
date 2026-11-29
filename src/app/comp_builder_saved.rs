//! The library of saved teams: the "Save team" button at the team name,
//! the "Saved teams" section of the left column and their questions.

use super::comp_builder::{map_name, CompBuilder};
use super::*;
use crate::comp::saved::{self, Library};
use crate::comp::{Team, MAX_NAME_CHARS};

/// Edge of a boss head in a library entry.
const HEAD: f32 = 24.0;
/// The list of saved teams scrolls beyond this height.
const LIST_HEIGHT: f32 = 300.0;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// What the "Save team" button needs next to the name field.
pub(super) fn save_button_width(ui: &egui::Ui) -> f32 {
    let text = egui::WidgetText::from(tr!("comp-saved-save")).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Button,
    );
    text.size().x + 2.0 * ui.spacing().button_padding.x
}

impl CompBuilder {
    /// Reads `saved-teams.json` once; a problem is shown as the message.
    pub(super) fn ensure_library(&mut self) {
        if self.library_loaded {
            return;
        }
        let loaded = saved::load();
        self.library = loaded.library;
        self.library_save_off = !loaded.can_save;
        if let Some(warning) = loaded.warning {
            self.message = Some(if loaded.can_save {
                tr!("comp-saved-load-warning", warning = warning)
            } else {
                tr!("comp-saved-save-off", warning = warning)
            });
        }
        self.library_loaded = true;
    }

    /// The shown team under the name it is shown by.
    fn team_to_save(&self) -> Team {
        let mut team = self.comp.teams[self.team].clone();
        team.name = team.title(self.team).chars().take(MAX_NAME_CHARS).collect();
        team
    }

    /// "Save team" next to the name: an empty team cannot be saved.
    pub(super) fn save_team_button(&mut self, ui: &mut egui::Ui) {
        let empty = self.comp.teams[self.team].is_empty();
        let response = ui
            .add_enabled(!empty, egui::Button::new(tr!("comp-saved-save")))
            .on_hover_text(tr!("comp-saved-save-hint"))
            .on_disabled_hover_text(tr!("comp-saved-save-empty"));
        if response.clicked() {
            self.ask_save_team();
        }
    }

    /// Saves the shown team; a saved team of the same name asks first.
    pub(super) fn ask_save_team(&mut self) {
        if self.comp.teams[self.team].is_empty() {
            return;
        }
        if self.library.find(&self.team_to_save().name).is_some() {
            self.confirm_overwrite = true;
        } else {
            self.save_team();
        }
    }

    /// Puts the shown team into the library and writes the file.
    pub(super) fn save_team(&mut self) {
        if self.library_save_off {
            self.message = Some(tr!("comp-saved-save-off-short").to_owned());
            return;
        }
        let team = self.team_to_save();
        let name = team.name.clone();
        self.library.put(team, now());
        self.message = Some(match saved::save(&self.library) {
            Ok(()) => tr!("comp-saved-saved", name = name),
            Err(error) => tr!("comp-saved-save-failed", error = error),
        });
    }

    /// Adds saved team `index` as a new team and shows it; an empty shown
    /// team is replaced instead.
    pub(super) fn load_saved(&mut self, index: usize) {
        let Some(entry) = self.library.teams.get(index) else {
            return;
        };
        let team = entry.team.clone();
        let name = team.title(self.comp.teams.len());
        let other_map = team.map != self.comp.teams[self.team].map;
        let map = map_name(&team.map);
        self.message = Some(match self.comp.load_team(self.team, team) {
            Some(shown) => {
                self.team = shown;
                self.selected_tile = None;
                self.selected_artifact = None;
                self.skill_window = None;
                if other_map {
                    tr!("comp-saved-loaded-map", name = name, map = map)
                } else {
                    tr!("comp-saved-loaded", name = name)
                }
            }
            None => tr!("comp-saved-max", max = crate::comp::MAX_TEAMS),
        });
    }

    fn boss_name(&self, key: &str) -> String {
        self.bosses
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find(|boss| boss.key == key)
            .map_or_else(|| key.to_owned(), |boss| boss.name.clone())
    }

    /// The collapsible "Saved teams" section of the left column.
    pub(super) fn saved_teams_section(&mut self, ui: &mut egui::Ui) {
        self.ensure_bosses(ui.ctx());
        let title = format!("{} ({})", tr!("comp-saved-title"), self.library.teams.len());
        egui::CollapsingHeader::new(title)
            .id_salt("comp-saved-teams")
            .default_open(false)
            .show(ui, |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.library_search)
                        .id_salt("comp-saved-search")
                        .hint_text(tr!("comp-saved-search"))
                        .desired_width(f32::INFINITY),
                );
                let shown = self
                    .library
                    .matching(&self.library_search, |key| self.boss_name(key));
                if shown.is_empty() {
                    let text = if self.library.teams.is_empty() {
                        tr!("comp-saved-none")
                    } else {
                        tr!("comp-saved-no-match")
                    };
                    ui.label(egui::RichText::new(text).color(ColorTokens::TEXT_SECONDARY));
                }
                let (mut load, mut delete) = (None, None);
                egui::ScrollArea::vertical()
                    .id_salt("comp-saved-list")
                    .max_height(LIST_HEIGHT)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for index in shown {
                            let (wants_load, wants_delete) = self.saved_entry(ui, index);
                            if wants_load {
                                load = Some(index);
                            }
                            if wants_delete {
                                delete = Some(index);
                            }
                        }
                    });
                if let Some(index) = load {
                    self.load_saved(index);
                }
                if delete.is_some() {
                    self.confirm_delete_saved = delete;
                }
            });
    }

    /// One saved team: head, name, boss and hero count, and the buttons.
    fn saved_entry(&self, ui: &mut egui::Ui, index: usize) -> (bool, bool) {
        let entry = &self.library.teams[index];
        let team = &entry.team;
        let boss = team
            .boss
            .as_deref()
            .and_then(|key| self.bosses.as_deref()?.iter().find(|boss| boss.key == key));
        let boss_text = match (&team.boss, boss) {
            (_, Some(boss)) => boss.name.clone(),
            (Some(key), None) => key.clone(),
            (None, None) => tr!("comp-boss-none").to_owned(),
        };
        let (mut load, mut delete) = (false, false);
        let tip = if team.comment.trim().is_empty() {
            map_name(&team.map)
        } else {
            team.comment.clone()
        };
        ui.scope(|ui| {
            let frame = egui::Frame::group(ui.style());
            frame
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let texture = boss.and_then(|boss| {
                            self.textures
                                .get(&format!("boss:{}", boss.key))
                                .map(|texture| (boss, texture))
                        });
                        if let Some((boss, texture)) = texture {
                            let image =
                                egui::Image::new(texture).fit_to_exact_size(egui::vec2(HEAD, HEAD));
                            ui.add(if boss.is_yaphalla() {
                                image
                            } else {
                                image.corner_radius(HEAD / 2.0)
                            });
                        }
                        ui.add(
                            egui::Label::new(egui::RichText::new(team.title(index)).strong())
                                .truncate(),
                        );
                    });
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(tr!(
                                "comp-saved-info",
                                boss = boss_text,
                                count = entry.hero_count()
                            ))
                            .small()
                            .color(ColorTokens::TEXT_SECONDARY),
                        )
                        .truncate(),
                    );
                    ui.horizontal(|ui| {
                        load = ui.button(tr!("comp-saved-load")).clicked();
                        delete = ui.button(tr!("comp-saved-delete")).clicked();
                    });
                })
                .response
                .on_hover_text(tip);
        });
        (load, delete)
    }

    /// "A team of that name is saved. Overwrite?"
    pub(super) fn confirm_overwrite(&mut self, context: &egui::Context) {
        if !self.confirm_overwrite {
            return;
        }
        let name = self.team_to_save().name;
        let (mut yes, mut no) = (false, false);
        let response = egui::Modal::new(egui::Id::unique("comp-saved-overwrite"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.label(tr!("comp-saved-overwrite-question", name = name));
                ui.add_space(SpaceTokens::MD);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    yes = ui.button(tr!("comp-yes")).clicked();
                    no = ui.button(tr!("comp-no")).clicked();
                });
            });
        if yes {
            self.save_team();
        }
        if yes || no || response.should_close() {
            self.confirm_overwrite = false;
        }
    }

    /// "Delete this saved team?"
    pub(super) fn confirm_delete_saved(&mut self, context: &egui::Context) {
        let Some(index) = self.confirm_delete_saved else {
            return;
        };
        let Some(entry) = self.library.teams.get(index) else {
            self.confirm_delete_saved = None;
            return;
        };
        let name = entry.team.title(index);
        let (mut yes, mut no) = (false, false);
        let response = egui::Modal::new(egui::Id::unique("comp-saved-delete"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width(420.0);
                ui.label(tr!("comp-saved-delete-question", name = name));
                ui.add_space(SpaceTokens::MD);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    yes = ui.button(tr!("comp-yes")).clicked();
                    no = ui.button(tr!("comp-no")).clicked();
                });
            });
        if yes {
            self.delete_saved(index);
        }
        if yes || no || response.should_close() {
            self.confirm_delete_saved = None;
        }
    }

    pub(super) fn delete_saved(&mut self, index: usize) {
        if self.library_save_off {
            self.message = Some(tr!("comp-saved-save-off-short").to_owned());
            return;
        }
        let mut library: Library = self.library.clone();
        library.remove(index);
        match saved::save(&library) {
            Ok(()) => self.library = library,
            Err(error) => self.message = Some(tr!("comp-saved-save-failed", error = error)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comp::board::Side;
    use crate::comp::{UnitId, MAX_TEAMS};

    fn builder_with_saved(names: &[&str]) -> CompBuilder {
        let mut builder = CompBuilder::default();
        for (i, name) in names.iter().enumerate() {
            let mut team = Team::new();
            team.name = (*name).into();
            let tile = (1..=45)
                .find(|&t| team.board.side(t) == Some(Side::Player))
                .unwrap();
            team.place(tile, UnitId::Hero("a".into())).unwrap();
            builder.library.put(team, i as u64);
        }
        builder
    }

    #[test]
    fn loading_into_an_empty_team_replaces_it() {
        let mut builder = builder_with_saved(&["Push"]);
        builder.load_saved(0);
        assert_eq!((builder.comp.teams.len(), builder.team), (1, 0));
        assert_eq!(builder.comp.teams[0].name, "Push");
    }

    #[test]
    fn loading_into_a_used_team_adds_and_shows_a_new_one() {
        let mut builder = builder_with_saved(&["Push"]);
        builder.comp.teams[0].boss = Some("novik".into());
        builder.selected_tile = Some(3);
        builder.load_saved(0);
        assert_eq!((builder.comp.teams.len(), builder.team), (2, 1));
        assert_eq!(builder.comp.teams[1].name, "Push");
        assert_eq!(builder.selected_tile, None);
    }

    #[test]
    fn a_saved_map_is_named_in_the_hint() {
        let mut builder = builder_with_saved(&["Push"]);
        builder.library.teams[0].team.set_map("double-artifacts");
        builder.load_saved(0);
        assert_eq!(builder.comp.teams[0].map, "double-artifacts");
        let message = builder.message.unwrap();
        assert!(message.contains(&map_name("double-artifacts")), "{message}");
    }

    #[test]
    fn loading_at_the_limit_does_nothing_but_say_so() {
        let mut builder = builder_with_saved(&["Push"]);
        builder.comp.teams[0].boss = Some("novik".into());
        while builder.comp.add_team().is_some() {}
        for team in &mut builder.comp.teams {
            team.boss = Some("novik".into());
        }
        builder.team = 4;
        let before = builder.comp.clone();
        builder.load_saved(0);
        assert_eq!(builder.comp, before);
        assert_eq!(builder.comp.teams.len(), MAX_TEAMS);
        assert_eq!(builder.team, 4);
        assert!(builder.message.is_some());
    }

    #[test]
    fn the_overwrite_question_asks_only_for_a_known_name() {
        let mut builder = builder_with_saved(&["Push"]);
        builder.library_save_off = true;
        builder.comp.teams[0] = builder.library.teams[0].team.clone();
        builder.comp.teams[0].name = "PUSH".into();
        builder.ask_save_team();
        assert!(builder.confirm_overwrite);
        builder.confirm_overwrite = false;
        builder.comp.teams[0].name = "Other".into();
        builder.ask_save_team();
        assert!(!builder.confirm_overwrite);
        // Saving is off here, so nothing was written and the library stays.
        assert_eq!(builder.library.teams.len(), 1);
    }

    #[test]
    fn an_empty_team_is_not_saved() {
        let mut builder = CompBuilder::default();
        builder.ask_save_team();
        assert!(!builder.confirm_overwrite && builder.message.is_none());
        assert!(builder.library.teams.is_empty());
    }
}
