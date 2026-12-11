//! The automations page: action cards, Daily card, and progress statistics.

use super::*;
use crate::activity::activity_view;

impl PlayerApp {
    pub(super) fn show_dashboard(&mut self, ui: &mut egui::Ui, dashboard_height: f32) {
        let full_width = ui.available_width();
        let usable_width = (full_width - SpaceTokens::MD * 2.0).max(1.0);
        let left_width = usable_width * 0.34;
        let center_width = usable_width * 0.30;
        let activity_width = usable_width - left_width - center_width;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.allocate_ui_with_layout(
                // Use the dashboard viewport height measured before the outer scroll area.
                // The horizontal row can report too little height before its children are laid out.
                egui::vec2(left_width, dashboard_height.max(0.0)),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = SpaceTokens::SM;
                    ui.heading(egui::RichText::new(tr!("app-dashboard-actions")).color(ColorTokens::TEXT_PRIMARY));
                    ui.add_space(SpaceTokens::SM);
                    egui::ScrollArea::vertical()
                        .id_salt("dashboard-actions")
                        .max_height(ui.available_height())
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            self.show_daily_card(ui);
                            ui.add_space(SpaceTokens::MD);
                            self.show_custom_routines_card(ui);
                            ui.add_space(SpaceTokens::MD);
                            let active = self.active_action == Some(StageAction::AfkStages)
                                && self.stage_cancel.is_some();
                            design_system::state_card(ui, active, |ui| {
                                self.show_action_header(ui, StageAction::AfkStages, active);
                                ui.label(tr!("app-dashboard-push-selected-stages"));
                                ui.add_space(SpaceTokens::SM);
                                ui.add_enabled_ui(!self.busy, |ui| {
                                    ui.spacing_mut().interact_size.y = 20.0;
                                    ui.horizontal(|ui| {
                                        design_system::active_checkbox(
                                            ui,
                                            &mut self.stage_selection.season,
                                            tr!("app-action-settings-season-stages"),
                                        );
                                        design_system::active_checkbox(
                                            ui,
                                            &mut self.stage_selection.normal,
                                            tr!("app-action-settings-normal-stages"),
                                        );
                                    });
                                });
                                if self.stage_selection.season && self.stage_selection.normal {
                                    ui.small(tr!("app-dashboard-season-stages-first"));
                                }
                                ui.add_space(SpaceTokens::SM);
                                ui.separator();
                                ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !self.busy
                                        && (self.stage_selection.season
                                            || self.stage_selection.normal),
                                    primary_button(tr!("app-dashboard-start")),
                                )
                                .clicked()
                            {
                                let _ = self.start_action(StageAction::AfkStages);
                            }
                            if let Some(cancel) = self.stage_cancel.as_ref().filter(|_| active) {
                                let cancel = cancel.clone();
                                if ui.add(design_system::stop_button("Stop")).clicked() {
                                    cancel.store(true, Ordering::Relaxed);
                                    self.log(tr!("app-dashboard-stop-requested-for-the-afk-stages"));
                                }
                            }
                        });
                                if let Some((StageAction::AfkStages, error)) =
                                    self.action_error.as_ref()
                                {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(error)
                                                .color(ColorTokens::DANGER_HOVER),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                            ui.add_space(SpaceTokens::MD);
                            let legend_active = self.active_action
                                == Some(StageAction::SeasonLegendTrial)
                                && self.stage_cancel.is_some();
                            design_system::state_card(ui, legend_active, |ui| {
                                self.show_action_header(
                                    ui,
                                    StageAction::SeasonLegendTrial,
                                    legend_active,
                                );
                                ui.label(tr!("app-dashboard-push-available-faction-towers"));
                                ui.small(tr!("app-dashboard-selected-towers-selected", selected = self.tower_selection.selected().len()));
                                ui.add_space(SpaceTokens::SM);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(
                                            !self.busy
                                                && !self.tower_selection.selected().is_empty(),
                                            primary_button(tr!("app-dashboard-start")),
                                        )
                                        .clicked()
                                    {
                                        let _ = self.start_action(StageAction::SeasonLegendTrial);
                                    }
                                    if legend_active {
                                        if let Some(cancel) = self.stage_cancel.clone() {
                                            if ui.add(design_system::stop_button("Stop")).clicked()
                                            {
                                                cancel.store(true, Ordering::Relaxed);
                                                self.log(
                                            tr!("app-dashboard-stop-requested-for-the-legend-trial"),
                                        );
                                            }
                                        }
                                    }
                                });
                                if let Some((StageAction::SeasonLegendTrial, error)) =
                                    self.action_error.as_ref()
                                {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(error)
                                                .color(ColorTokens::DANGER_HOVER),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                            ui.add_space(SpaceTokens::MD);
                            let union_active = self.active_action
                                == Some(StageAction::UnionCampaign)
                                && self.stage_cancel.is_some();
                            design_system::state_card(ui, union_active, |ui| {
                                self.show_action_header(
                                    ui,
                                    StageAction::UnionCampaign,
                                    union_active,
                                );
                                ui.label(tr!("app-dashboard-push-guild-floors"));
                                ui.add_space(SpaceTokens::SM);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(!self.busy, primary_button(tr!("app-dashboard-start")))
                                        .clicked()
                                    {
                                        let _ = self.start_action(StageAction::UnionCampaign);
                                    }
                                    if union_active {
                                        if let Some(cancel) = self.stage_cancel.clone() {
                                            if ui.add(design_system::stop_button("Stop")).clicked()
                                            {
                                                cancel.store(true, Ordering::Relaxed);
                                                self.log(
                                                    tr!("app-dashboard-stop-requested-for-union-campaign"),
                                                );
                                            }
                                        }
                                    }
                                });
                                if let Some((StageAction::UnionCampaign, error)) =
                                    self.action_error.as_ref()
                                {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(error)
                                                .color(ColorTokens::DANGER_HOVER),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                            ui.add_space(SpaceTokens::MD);
                            let dura_active = self.active_action == Some(StageAction::DurasTrials)
                                && self.stage_cancel.is_some();
                            design_system::state_card(ui, dura_active, |ui| {
                                self.show_action_header(ui, StageAction::DurasTrials, dura_active);
                                ui.label(tr!("app-dashboard-push-stages-sweep-when-available"));
                                ui.add_space(SpaceTokens::SM);
                                ui.horizontal(|ui| {
                                    if ui
                                        .add_enabled(!self.busy, primary_button(tr!("app-dashboard-start")))
                                        .clicked()
                                    {
                                        let _ = self.start_action(StageAction::DurasTrials);
                                    }
                                    if dura_active {
                                        if let Some(cancel) = self.stage_cancel.clone() {
                                            if ui.add(design_system::stop_button("Stop")).clicked()
                                            {
                                                cancel.store(true, Ordering::Relaxed);
                                                self.log(tr!("app-dashboard-stop-requested-for-dura-s-trials"));
                                            }
                                        }
                                    }
                                });
                                if let Some((StageAction::DurasTrials, error)) =
                                    self.action_error.as_ref()
                                {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(error)
                                                .color(ColorTokens::DANGER_HOVER),
                                        )
                                        .wrap(),
                                    );
                                }
                            });
                            ui.add_space(SpaceTokens::MD);
                            let dream_description = if self.dream_battle_limit == 1 {
                                tr!("app-dashboard-up-to-one-battle-per-run").to_owned()
                            } else {
                                tr!("app-dashboard-up-to-dream-battle-limit-battles", dream_battle_limit = self.dream_battle_limit)
                            };
                            self.show_battle_card(ui, StageAction::DreamRealm, &dream_description);
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::Arena, tr!("app-dashboard-play-daily-arena-battles"));
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::SupremeArena, tr!("app-dashboard-play-daily-supreme-arena-battles"));
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::ForgeEquipment, tr!("app-dashboard-forge-and-recycle-equipment"));
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::HomesteadRequests, tr!("app-dashboard-deliver-homestead-requests"));
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::HeroScan, tr!("app-dashboard-export-your-hero-roster-for-afkj"));
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::GuildScan, tr!("app-dashboard-export-guild-activity-and-rankings"));
                            ui.add_space(SpaceTokens::MD);
                            self.show_battle_card(ui, StageAction::Fishing, tr!("app-dashboard-walk-to-fishing-spots-and-fish"));
                        });
                },
            );

            ui.add_space(SpaceTokens::MD);
            ui.allocate_ui_with_layout(
                egui::vec2(center_width, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    crate::charts::statistics(ui, &self.activity, dashboard_height);
                },
            );

            ui.add_space(SpaceTokens::MD);
            ui.allocate_ui_with_layout(
                egui::vec2(activity_width, ui.available_height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.spacing_mut().item_spacing.x = SpaceTokens::SM;
                    ui.heading(egui::RichText::new(tr!("app-dashboard-activity")).color(ColorTokens::TEXT_PRIMARY));
                    ui.add_space(SpaceTokens::SM);
                    let view = activity_view(&self.activity);
                    card(ui, |ui| {
                        ui.small(&view.header);
                        if view.mode_is_label {
                            ui.label(
                                egui::RichText::new(&view.mode)
                                    .size(14.0)
                                    .color(ColorTokens::GLOW),
                            );
                        } else {
                            ui.label(&view.mode);
                        }
                        if let Some(sub) = &view.sub {
                            ui.small(sub);
                        }
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("activity-mode-counters")
                        .max_height(ui.available_height())
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                    for mode_card in &view.cards {
                        ui.add_space(SpaceTokens::MD);
                        let active = mode_card.active;
                        design_system::state_card(ui, active, |ui| {
                            ui.label(egui::RichText::new(&mode_card.label).color(if active {
                                ColorTokens::GLOW
                            } else {
                                ColorTokens::TEXT_PRIMARY
                            }));
                            ui.add_space(SpaceTokens::SM);
                            ui.separator();
                            ui.horizontal(|ui| {
                                for (i, item) in mode_card.metrics.iter().enumerate() {
                                    // Wider gap after the first counter, as before.
                                    match i {
                                        0 => {}
                                        1 => ui.add_space(SpaceTokens::MD),
                                        _ => ui.add_space(SpaceTokens::SM),
                                    }
                                    progress_metric(ui, &item.label, &item.value);
                                }
                            });
                            if let Some(note) = &mode_card.note {
                                ui.label(note);
                            }
                        });
                    }
                        });
                },
            );
        });
    }

    pub(super) fn show_battle_card(
        &mut self,
        ui: &mut egui::Ui,
        action: StageAction,
        description: &str,
    ) {
        let active = self.active_action == Some(action) && self.stage_cancel.is_some();
        design_system::state_card(ui, active, |ui| {
            self.show_action_header(ui, action, active);
            ui.label(description);
            ui.add_space(SpaceTokens::SM);
            if action == StageAction::HomesteadRequests {
                let changed = ui
                    .add_enabled_ui(!self.busy, |ui| {
                        super::daily_editor::show_homestead_settings(
                            ui,
                            &mut self.daily_routine.homestead,
                        )
                    })
                    .inner;
                if changed {
                    self.daily_settings_error = self.daily_routine.save().err();
                }
                ui.add_space(SpaceTokens::SM);
            }
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!self.busy, primary_button(tr!("app-dashboard-start")))
                    .clicked()
                {
                    let _ = self.start_action(action);
                }
                if active && ui.add(design_system::stop_button("Stop")).clicked() {
                    let _ = self.request_stop(remote_bridge::StopSource::Pc);
                }
            });
            for (_, path) in self
                .scan_exports
                .iter()
                .filter(|(owner, _)| *owner == action)
            {
                if ui
                    .small_button(tr!("app-dashboard-copy-export-path"))
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    let _ = crate::clipboard::copy_text(&path.display().to_string());
                }
                if let Some(name) = path.file_name() {
                    ui.small(name.to_string_lossy());
                }
            }
            if let Some((failed, error)) = self
                .action_error
                .as_ref()
                .filter(|(failed, _)| *failed == action)
            {
                let _ = failed;
                ui.add(
                    egui::Label::new(egui::RichText::new(error).color(ColorTokens::DANGER_HOVER))
                        .wrap(),
                );
            }
        });
    }

    pub(super) fn show_daily_card(&mut self, ui: &mut egui::Ui) {
        let active = self.active_action == Some(StageAction::Daily)
            && self.running_routine.is_none()
            && self.stage_cancel.is_some();
        design_system::state_card(ui, active, |ui| {
            self.show_action_header(ui, StageAction::Daily, active);
            if let Some(index) = self.daily_step.filter(|_| active) {
                if let Some(step) = self.daily_routine.steps.get(index) {
                    ui.label(tr!(
                        "app-dashboard-step-index-steps-label",
                        index = index + 1,
                        steps = self.daily_routine.steps.len(),
                        label = step.label()
                    ));
                }
            } else {
                ui.label(tr!(
                    "app-dashboard-steps-steps-your-daily-routine",
                    steps = self.daily_routine.steps.len()
                ));
            }
            ui.add_space(SpaceTokens::SM);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.busy && !self.daily_routine.steps.is_empty(),
                        primary_button(tr!("app-dashboard-start")),
                    )
                    .clicked()
                {
                    let _ = self.start_action(StageAction::Daily);
                }
                if active && ui.add(design_system::stop_button("Stop")).clicked() {
                    if let Some(cancelled) = &self.stage_cancel {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                }
            });
            if let Some((StageAction::Daily, error)) = &self.action_error {
                ui.colored_label(ColorTokens::CLOSE_HOVER, error);
            }
            if let Some(notice) = &self.daily_notice {
                ui.colored_label(ColorTokens::TEXT_SECONDARY, notice);
            }
        });
    }

    /// "My routines": each custom routine with Start and a gear, plus New.
    pub(super) fn show_custom_routines_card(&mut self, ui: &mut egui::Ui) {
        let running = self.running_routine.is_some() && self.stage_cancel.is_some();
        design_system::state_card(ui, running, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(tr!("app-dashboard-my-routines"))
                        .size(14.0)
                        .color(ColorTokens::TEXT_PRIMARY),
                );
                if running {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        status_badge(
                            ui,
                            if self.recovery_notice.is_some() {
                                tr!("app-dashboard-recovering")
                            } else {
                                tr!("app-dashboard-running")
                            },
                            true,
                        );
                    });
                }
            });
            if let Some(error) = &self.custom_routines_error {
                ui.colored_label(
                    ColorTokens::CLOSE_HOVER,
                    tr!("app-custom-routine-could-not-be-saved", error = error),
                );
            }
            if self.custom_routines.list().is_empty() {
                ui.label(tr!("app-dashboard-no-custom-routines"));
            }
            let mut start = None;
            let mut edit = None;
            let mut stop = false;
            for custom in self.custom_routines.list() {
                ui.add_space(SpaceTokens::SM);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.busy && !custom.routine.steps.is_empty(),
                            primary_button(tr!("app-dashboard-start")),
                        )
                        .clicked()
                    {
                        start = Some(custom.id);
                    }
                    if self.running_routine == Some(custom.id)
                        && self.stage_cancel.is_some()
                        && ui.add(design_system::stop_button("Stop")).clicked()
                    {
                        stop = true;
                    }
                    ui.label(egui::RichText::new(&custom.name).color(ColorTokens::TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let open = self
                            .custom_editor
                            .as_ref()
                            .is_some_and(|editor| editor.id == Some(custom.id));
                        if settings_gear(ui, &custom.name, open).clicked() {
                            edit = Some(Some(custom.id));
                        }
                    });
                });
                match self.routine_progress(custom.id) {
                    Some(progress) => ui.label(progress),
                    None => ui.small(tr!(
                        "app-dashboard-custom-routine-steps",
                        steps = custom.routine.steps.len()
                    )),
                };
                if let Some((_, error)) = self
                    .custom_error
                    .as_ref()
                    .filter(|(failed, _)| *failed == custom.id)
                {
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(error).color(ColorTokens::DANGER_HOVER),
                        )
                        .wrap(),
                    );
                }
            }
            ui.add_space(SpaceTokens::SM);
            let room = self.custom_routines.list().len() < custom_routine::MAX_ROUTINES;
            let new = ui.add_enabled(
                !self.busy && room,
                egui::Button::new(tr!("app-dashboard-new-routine")),
            );
            let new = if room {
                new
            } else {
                new.on_disabled_hover_text(tr!(
                    "custom-routine-too-many",
                    max = custom_routine::MAX_ROUTINES
                ))
            };
            if new.clicked() {
                edit = Some(None);
            }
            if stop {
                let _ = self.request_stop(remote_bridge::StopSource::Pc);
            }
            if let Some(id) = start {
                let _ = self.start_custom_routine(id);
            }
            if let Some(id) = edit {
                self.open_custom_editor(id);
            }
        });
    }

    /// "<name> · step i/n" while the routine `id` runs.
    pub(super) fn routine_progress(&self, id: u32) -> Option<String> {
        if self.running_routine != Some(id) {
            return None;
        }
        let custom = self.custom_routines.get(id)?;
        let index = self.daily_step?;
        Some(tr!(
            "app-dashboard-routine-step",
            name = custom.name.as_str(),
            index = index + 1,
            steps = custom.routine.steps.len()
        ))
    }

    /// The steps of the running routine: the custom routine's when one runs,
    /// otherwise the Daily's.
    pub(super) fn running_steps(&self) -> &[StageAction] {
        self.running_routine
            .and_then(|id| self.custom_routines.get(id))
            .map_or(&self.daily_routine.steps, |custom| &custom.routine.steps)
    }

    pub(super) fn show_action_header(
        &mut self,
        ui: &mut egui::Ui,
        action: StageAction,
        active: bool,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(action.label())
                    .size(14.0)
                    .color(ColorTokens::TEXT_PRIMARY),
            );
            if is_beta(action) {
                status_badge(ui, tr!("app-dashboard-beta"), false);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if settings_gear(
                    ui,
                    action.label(),
                    self.action_settings_dialog == Some(action),
                )
                .clicked()
                {
                    self.update_dialog_open = false;
                    self.custom_editor = None;
                    self.action_settings_dialog = Some(action);
                }
                if active {
                    status_badge(
                        ui,
                        if self.recovery_notice.is_some() {
                            tr!("app-dashboard-recovering")
                        } else {
                            tr!("app-dashboard-running")
                        },
                        true,
                    );
                }
            });
        });
    }
}

/// Scanners that are not yet tested end to end carry a "Beta" badge on their card.
fn is_beta(action: StageAction) -> bool {
    matches!(action, StageAction::HeroScan | StageAction::GuildScan)
}

pub(super) fn progress_metric(ui: &mut egui::Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(label)
                .size(TypeTokens::KBD)
                .color(MUTED),
        );
        ui.label(
            egui::RichText::new(value)
                .size(18.0)
                .color(ColorTokens::GLOW),
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_untested_scanners_are_marked_beta() {
        assert!(is_beta(StageAction::HeroScan));
        assert!(is_beta(StageAction::GuildScan));
        assert!(!is_beta(StageAction::Arena));
        assert!(!is_beta(StageAction::Fishing));
    }

    #[test]
    fn a_running_routine_shows_its_name_and_step() {
        let mut app = PlayerApp::for_tests();
        let id = app
            .custom_routines
            .create(
                "Morning",
                Routine {
                    steps: vec![StageAction::MailRewards, StageAction::FriendRewards],
                    ..Routine::default()
                },
            )
            .unwrap();
        assert_eq!(app.routine_progress(id), None);
        app.running_routine = Some(id);
        app.daily_step = Some(1);
        assert_eq!(
            app.routine_progress(id),
            Some(tr!(
                "app-dashboard-routine-step",
                name = "Morning",
                index = 2,
                steps = 2
            ))
        );
        // Another routine's row shows nothing.
        assert_eq!(app.routine_progress(id + 1), None);
    }
}
