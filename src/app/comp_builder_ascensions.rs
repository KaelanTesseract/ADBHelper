//! The "Ascensions" view of the Comp Builder: every team with units, one
//! row per hero with its ascension and EX level, and a picture per team.

use super::comp_builder::CompBuilder;
use super::comp_builder_tools::{ascension_team_picture, save_picture};
use super::*;
use crate::afk_journey::progression::hero_db::HeroDatabase;
use crate::comp::{Comp, UnitId};

/// The ascensions as the game names them and the scanner stores them.
const ASCENSIONS: [&str; 12] = [
    "Elite",
    "Elite+",
    "Legendary",
    "Legendary+",
    "Mythic",
    "Mythic+",
    "Supreme",
    "Supreme+",
    "Paragon 1",
    "Paragon 2",
    "Paragon 3",
    "Paragon 4",
];
/// Highest EX weapon level.
const MAX_EX: u32 = 30;
const NONE: &str = "\u{2014}";

/// Ascension and EX level of a hero as the hero database holds them; both
/// `None` for a special unit, an unknown hero or one without a scan.
pub(super) fn own_values(db: &HeroDatabase, unit: &UnitId) -> (Option<String>, Option<u32>) {
    let UnitId::Hero(id) = unit else {
        return (None, None);
    };
    db.heroes
        .get(id)
        .and_then(|record| record.progress.as_ref())
        .map_or((None, None), |progress| {
            (progress.ascension.clone(), progress.ex_weapon)
        })
}

/// "Use my values": every hero of every team takes what the database has;
/// heroes that are not in it or were never scanned keep their values.
pub(super) fn apply_own_values(comp: &mut Comp, db: &HeroDatabase) {
    for team in &mut comp.teams {
        for placed in team.units.values_mut() {
            let UnitId::Hero(id) = &placed.unit else {
                continue;
            };
            if db.heroes.get(id).is_some_and(|r| r.progress.is_some()) {
                (placed.ascension, placed.ex_level) = own_values(db, &placed.unit);
            }
        }
    }
}

impl CompBuilder {
    pub(super) fn show_ascensions(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.heading(tr!("comp-view-ascensions"));
            ui.separator();
            let card = &mut self.comp.options.card_style;
            ui.selectable_value(card, false, tr!("comp-asc-hex"));
            ui.selectable_value(card, true, tr!("comp-asc-card"));
            ui.separator();
            if ui.button(tr!("comp-asc-use-mine")).clicked() {
                let db = HeroDatabase::load_quietly();
                apply_own_values(&mut self.comp, &db);
            }
            if let Some(folder) = &self.saved_folder {
                if ui.button(tr!("comp-open-folder")).clicked() {
                    if let Err(error) = crate::logfile::open_directory(folder) {
                        self.message = Some(tr!("comp-open-folder-failed", error = error));
                    }
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for team in 0..self.comp.teams.len() {
                    if !self.comp.teams[team].units.is_empty() {
                        self.team_rows(ui, team);
                        ui.add_space(SpaceTokens::MD);
                    }
                }
            });
    }

    fn team_rows(&mut self, ui: &mut egui::Ui, team: usize) {
        ui.horizontal(|ui| {
            ui.strong(self.comp.teams[team].title(team));
            if ui.button(tr!("comp-copy-picture")).clicked() {
                let picture = ascension_team_picture(&self.comp, team, &self.heroes);
                self.message = Some(match crate::hero_box_image::copy_to_clipboard(&picture) {
                    Ok(()) => tr!("comp-picture-copied").to_owned(),
                    Err(error) => tr!("comp-picture-copy-failed", error = error),
                });
            }
            if ui.button(tr!("comp-save-picture")).clicked() {
                let picture = ascension_team_picture(&self.comp, team, &self.heroes);
                let name = format!("{}-ascensions", self.comp.teams[team].file_stem(team));
                self.report_saved(save_picture(&picture, &name));
            }
        });
        let numbers = self.comp.teams[team].board.numbers();
        let mut ids: Vec<u8> = self.comp.teams[team].units.keys().copied().collect();
        ids.sort_by_key(|id| numbers.get(id).copied().unwrap_or(u32::MAX));
        egui::Grid::new(("ascension-team", team))
            .num_columns(3)
            .striped(true)
            .show(ui, |ui| {
                for id in ids {
                    let unit = self.comp.teams[team].units[&id].unit.clone();
                    ui.label(self.unit_name(&unit));
                    if matches!(unit, UnitId::Hero(_)) {
                        let placed = self.comp.teams[team].units.get_mut(&id);
                        if let Some(placed) = placed {
                            ascension_box(ui, (team, id), &mut placed.ascension);
                            ex_box(ui, (team, id), &mut placed.ex_level);
                        }
                    }
                    ui.end_row();
                }
            });
    }
}

fn ascension_box(ui: &mut egui::Ui, id: (usize, u8), value: &mut Option<String>) {
    egui::ComboBox::from_id_salt(("ascension", id))
        .selected_text(value.as_deref().unwrap_or(NONE))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, NONE);
            for name in ASCENSIONS {
                ui.selectable_value(value, Some(name.to_owned()), name);
            }
        });
}

fn ex_box(ui: &mut egui::Ui, id: (usize, u8), value: &mut Option<u32>) {
    egui::ComboBox::from_id_salt(("ex", id))
        .selected_text(value.map_or_else(|| NONE.to_owned(), |level| format!("+{level}")))
        .show_ui(ui, |ui| {
            ui.selectable_value(value, None, NONE);
            for level in 0..=MAX_EX {
                ui.selectable_value(value, Some(level), format!("+{level}"));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::afk_journey::progression::hero_db::{HeroRecord, Progress};
    use crate::comp::team::Placed;

    fn database() -> HeroDatabase {
        let mut db = HeroDatabase::default();
        db.heroes.insert(
            "natsu".into(),
            HeroRecord {
                progress: Some(Progress {
                    ascension: Some("Paragon 2".into()),
                    ex_weapon: Some(12),
                    ..Progress::default()
                }),
                ..HeroRecord::default()
            },
        );
        db.heroes.insert("lucy".into(), HeroRecord::default());
        db
    }

    #[test]
    fn own_values_come_from_the_hero_database() {
        let db = database();
        assert_eq!(
            own_values(&db, &UnitId::Hero("natsu".into())),
            (Some("Paragon 2".to_owned()), Some(12))
        );
        assert_eq!(own_values(&db, &UnitId::Hero("lucy".into())), (None, None));
        assert_eq!(
            own_values(&db, &UnitId::Hero("nobody".into())),
            (None, None)
        );
        assert_eq!(own_values(&db, &UnitId::Special("x".into())), (None, None));
    }

    #[test]
    fn use_my_values_keeps_heroes_without_progress() {
        let db = database();
        let mut comp = Comp::new();
        comp.add_team();
        let placed = |id: &str| Placed {
            unit: UnitId::Hero(id.into()),
            ascension: Some("Elite".into()),
            ex_level: Some(1),
        };
        comp.teams[0].units.insert(1, placed("natsu"));
        comp.teams[1].units.insert(2, placed("lucy"));
        comp.teams[1].units.insert(3, placed("nobody"));
        apply_own_values(&mut comp, &db);
        assert_eq!(
            comp.teams[0].units[&1].ascension.as_deref(),
            Some("Paragon 2")
        );
        assert_eq!(comp.teams[0].units[&1].ex_level, Some(12));
        assert_eq!(comp.teams[1].units[&2].ascension.as_deref(), Some("Elite"));
        assert_eq!(comp.teams[1].units[&3].ex_level, Some(1));
    }
}
