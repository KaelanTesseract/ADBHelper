//! The Daily routine editor with drag-and-drop ordering.

use super::*;
use crate::settings_limits as limits;

impl PlayerApp {
    pub(super) fn show_daily_settings(&mut self, context: &egui::Context) {
        let previous = self.daily_routine.clone();
        let mut close = false;
        let response = egui::Modal::new(egui::Id::unique("daily-routine-editor"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width((context.content_rect().width() - 64.0).clamp(520.0, 760.0));
                ui.heading(tr!("app-daily-editor-daily-routine"));
                ui.label(tr!("app-daily-editor-drag-actions-to-add-or-reorder"));
                ui.small(tr!("app-daily-editor-each-step-uses-the-settings-from"));
                ui.add_space(SpaceTokens::MD);
                if self.busy {
                    ui.small(tr!("app-daily-editor-stop-the-current-run-to-edit"));
                }
                routine_editor(
                    ui,
                    &mut self.daily_routine,
                    &mut self.daily_category,
                    self.busy,
                    false,
                );
                ui.add_space(SpaceTokens::MD);
                ui.separator();
                if let Some(error) = &self.daily_settings_error {
                    ui.colored_label(
                        ColorTokens::CLOSE_HOVER,
                        tr!(
                            "app-daily-editor-daily-settings-could-not-be-saved",
                            error = error
                        ),
                    );
                }
                ui.small(tr!("app-daily-editor-the-routine-is-saved-automatically"));
                close = ui.button(tr!("app-action-settings-close")).clicked();
            });
        if self.daily_routine != previous {
            self.daily_settings_error = self.daily_routine.save().err();
        }
        if close || response.should_close() {
            self.action_settings_dialog = None;
        }
    }

    /// Opens the editor for the custom routine `id`, or for a new one.
    pub(super) fn open_custom_editor(&mut self, id: Option<u32>) {
        let (name, routine) = match id.and_then(|id| self.custom_routines.get(id)) {
            Some(custom) => (custom.name.clone(), custom.routine.clone()),
            None => (
                tr!(
                    "app-custom-routine-default-name",
                    number = self.custom_routines.list().len() + 1
                ),
                Routine {
                    steps: Vec::new(),
                    ..Routine::default()
                },
            ),
        };
        self.update_dialog_open = false;
        self.action_settings_dialog = None;
        let id = id.filter(|id| self.custom_routines.get(*id).is_some());
        self.custom_editor = Some(CustomEditor {
            id,
            stored: id.map(|_| (name.clone(), routine.clone())),
            name,
            routine,
            error: None,
            confirm_delete: false,
        });
    }

    /// The Daily editor in custom mode: a name, no battles, and Delete.
    /// Every change is saved at once, like the Daily.
    pub(super) fn show_custom_editor(&mut self, context: &egui::Context) {
        self.sync_custom_editor();
        let Some(mut editor) = self.custom_editor.take() else {
            return;
        };
        let previous = (editor.name.clone(), editor.routine.clone());
        let mut close = false;
        let mut delete = false;
        let busy = self.busy;
        let response = egui::Modal::new(egui::Id::unique("custom-routine-editor"))
            .frame(design_system::panel_frame())
            .show(context, |ui| {
                ui.set_width((context.content_rect().width() - 64.0).clamp(520.0, 760.0));
                ui.heading(tr!("app-custom-routine-editor-title"));
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr!("app-custom-routine-name"));
                        ui.add(
                            egui::TextEdit::singleline(&mut editor.name)
                                .char_limit(custom_routine::MAX_NAME_CHARS)
                                .desired_width(SizeTokens::FIELD * 8.0),
                        );
                    });
                });
                ui.label(tr!("app-daily-editor-drag-actions-to-add-or-reorder"));
                ui.small(tr!("app-custom-routine-no-battles"));
                ui.add_space(SpaceTokens::MD);
                if busy {
                    ui.small(tr!("app-daily-editor-stop-the-current-run-to-edit"));
                }
                routine_editor(
                    ui,
                    &mut editor.routine,
                    &mut self.daily_category,
                    busy,
                    true,
                );
                ui.add_space(SpaceTokens::MD);
                ui.separator();
                for error in [&editor.error, &self.custom_routines_error]
                    .into_iter()
                    .flatten()
                {
                    ui.colored_label(
                        ColorTokens::CLOSE_HOVER,
                        tr!("app-custom-routine-could-not-be-saved", error = error),
                    );
                }
                ui.small(tr!("app-daily-editor-the-routine-is-saved-automatically"));
                ui.horizontal(|ui| {
                    close = ui.button(tr!("app-action-settings-close")).clicked();
                    ui.add_enabled_ui(!busy, |ui| {
                        if editor.confirm_delete {
                            ui.label(tr!("app-custom-routine-delete-confirm"));
                            if ui
                                .add(design_system::stop_button(tr!("app-custom-routine-delete")))
                                .clicked()
                            {
                                delete = true;
                            }
                            if ui.button(tr!("app-custom-routine-keep")).clicked() {
                                editor.confirm_delete = false;
                            }
                        } else if ui
                            .button(tr!("app-custom-routine-delete-routine"))
                            .clicked()
                        {
                            editor.confirm_delete = true;
                        }
                    });
                });
            });
        if delete && !busy {
            if let Some(id) = editor.id {
                self.delete_custom_routine(id);
            }
            return;
        }
        if !busy && (editor.name.clone(), editor.routine.clone()) != previous {
            self.save_custom_editor(&mut editor);
        }
        if !((close || response.should_close()) && editor.may_close(busy)) {
            self.custom_editor = Some(editor);
        }
    }

    /// Keeps the open editor in step with the stored routine, which the
    /// phone may have changed: a deleted routine closes the dialog, and a
    /// changed one is copied in so the next PC edit does not revert it.
    /// "Changed" means the store moved away from what the editor last saved
    /// or copied, not that it differs from the typed text: the store keeps
    /// the cleaned name, the field keeps what was typed (a trailing space
    /// while typing "Morning run"). An invalid name the dialog is holding
    /// back stays as typed.
    pub(super) fn sync_custom_editor(&mut self) {
        let Some(editor) = self.custom_editor.as_mut() else {
            return;
        };
        let Some(id) = editor.id else {
            return;
        };
        let Some(stored) = self.custom_routines.get(id) else {
            self.custom_editor = None;
            return;
        };
        let unchanged = editor
            .stored
            .as_ref()
            .is_some_and(|(name, routine)| *name == stored.name && *routine == stored.routine);
        if !unchanged && editor.error.is_none() {
            editor.name = stored.name.clone();
            editor.routine = stored.routine.clone();
            editor.stored = Some((stored.name.clone(), stored.routine.clone()));
        }
    }

    /// Deletes the routine `id` and its row error. A failed delete is shown
    /// on the card: the dialog has nothing left to edit.
    fn delete_custom_routine(&mut self, id: u32) {
        let removed = self.custom_routines.remove(id);
        if removed.is_ok() {
            self.custom_error = self.custom_error.take().filter(|(failed, _)| *failed != id);
        }
        self.custom_routines_error = removed.and_then(|()| self.custom_routines.save()).err();
    }

    /// Creates or replaces the edited routine and writes the file. A rejected
    /// name or step stays in the dialog and shows its error.
    fn save_custom_editor(&mut self, editor: &mut CustomEditor) {
        let routine = editor.routine.clone();
        let result = match editor.id {
            Some(id) => self.custom_routines.replace(id, &editor.name, routine),
            None => self
                .custom_routines
                .create(&editor.name, routine)
                .map(|id| editor.id = Some(id)),
        }
        .and_then(|()| self.custom_routines.save());
        if result.is_ok() {
            self.custom_routines_error = None;
        }
        editor.error = result.err();
        // What the store now holds (cleaned name), so a sync only follows
        // changes made elsewhere.
        if let Some(stored) = editor.id.and_then(|id| self.custom_routines.get(id)) {
            editor.stored = Some((stored.name.clone(), stored.routine.clone()));
        }
    }
}

/// The custom routine being edited; `id` is `None` until it is first saved.
pub(super) struct CustomEditor {
    pub(super) id: Option<u32>,
    /// The stored name and routine as the editor last saved or copied them.
    pub(super) stored: Option<(String, Routine)>,
    pub(super) name: String,
    pub(super) routine: Routine,
    pub(super) error: Option<String>,
    pub(super) confirm_delete: bool,
}

impl CustomEditor {
    /// Close keeps the dialog open while an invalid name holds back the
    /// edits; the error line says why. While busy the name cannot be fixed,
    /// so the dialog closes rather than block Stop behind it.
    pub(super) fn may_close(&self, busy: bool) -> bool {
        busy || self.error.is_none() || custom_routine::clean_name(&self.name).is_ok()
    }
}

/// The two columns of the routine editor: available actions and the steps
/// in order, with drag and drop and the per-step settings. `custom` hides
/// the battles, which a custom routine cannot contain.
fn routine_editor(
    ui: &mut egui::Ui,
    routine: &mut Routine,
    selected_category: &mut DailyCategory,
    busy: bool,
    custom: bool,
) {
    let context = ui.ctx().clone();
    let mut diamond_settings = routine.diamond_hourglasses;
    let mut emporium_settings = routine.emporium;
    let mut homestead_settings = routine.homestead;
    let mut placement = None;
    let mut remove = None;
    let reveal_id = egui::Id::unique(if custom {
        "custom-reveal-last-step"
    } else {
        "daily-reveal-last-step"
    });
    let reveal_last = context.data_mut(|data| data.remove_temp::<bool>(reveal_id)) == Some(true);
    // A custom routine has no Battles tab; it shows Rewards instead.
    let shown = |category: DailyCategory| {
        if custom && category == DailyCategory::Battles {
            DailyCategory::Rewards
        } else {
            category
        }
    };
    let list_height = (context.content_rect().height() - 320.0).clamp(110.0, 462.0);
    let count = routine.steps.len();
    ui.columns(2, |columns| {
        let available = &mut columns[0];
        available.strong(tr!("app-daily-editor-available-actions"));
        available.add_space(SpaceTokens::SM);
        let tabs = available.horizontal_wrapped(|ui| {
            for category in DailyCategory::ALL.into_iter().filter(|category| !custom || *category != DailyCategory::Battles) {
                let selected = shown(*selected_category) == category;
                let tab = ui.add(egui::Button::selectable(selected, category.label())
                    .min_size(egui::vec2(0.0, SizeTokens::FIELD)));
                if selected {
                    let underline = tab.rect.shrink2(egui::vec2(SpaceTokens::XS, 1.0));
                    ui.painter().line_segment(
                        [underline.left_bottom(), underline.right_bottom()],
                        egui::Stroke::new(1.0, ColorTokens::GLOW),
                    );
                }
                if tab.clicked() {
                    *selected_category = category;
                    ui.ctx().request_repaint();
                }
            }
        });
        available.add_space(SpaceTokens::SM);
        let category = shown(*selected_category);
        // While a run is going the lists stay scrollable; only their
        // contents are locked.
        egui::ScrollArea::vertical()
            .id_salt((if custom { "custom-available-actions" } else { "daily-available-actions" }, category))
            .max_height((list_height - tabs.response.rect.height() - SpaceTokens::SM).max(SizeTokens::ROW))
            .show(available, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    let mut actions = category.actions().iter().copied()
                        .filter(|action| !routine.steps.contains(action))
                        .peekable();
                    if actions.peek().is_none() {
                        ui.label(tr!("app-daily-editor-all-actions-in-this-category-are"));
                    }
                    for action in actions {
                        design_system::panel_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.dnd_drag_source(egui::Id::unique(("daily-source", action.index())), action, |ui| {
                                    daily_drag_label(ui, action.label());
                                });
                                if ui.small_button("+").on_hover_text(tr!("app-daily-editor-add-to-end")).clicked() {
                                    placement = Some((action, count));
                                }
                            });
                        });
                        ui.add_space(SpaceTokens::SM);
                    }
                });
            });
        columns[1].scope(|steps_ui| {
            steps_ui.strong(tr!("app-daily-editor-run-in-this-order"));
            steps_ui.add_space(SpaceTokens::SM);
            egui::ScrollArea::vertical()
                .id_salt(if custom { "custom-routine-steps" } else { "daily-routine-steps" })
                .max_height(list_height)
                .auto_shrink([false, false])
                .animated(false)
                .show_viewport(steps_ui, |ui, viewport| {
                    ui.add_enabled_ui(!busy, |ui| {
                        if count == 0 {
                            ui.label(tr!("app-daily-editor-your-routine-is-empty"));
                        }
                        for (index, action) in routine.steps.iter().copied().enumerate() {
                            let row = design_system::panel_frame().show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.dnd_drag_source(egui::Id::unique(("daily-step", action.index())), action, |ui| {
                                    daily_drag_label(ui, &format!("{}  {}", index + 1, action.label()));
                                });
                                if action == StageAction::DiamondHourglasses {
                                    ui.horizontal(|ui| {
                                        ui.label(tr!("app-daily-editor-daily-purchases"));
                                        ui.add(egui::DragValue::new(&mut diamond_settings.purchases).range(limits::DIAMOND_PURCHASES));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(tr!("app-daily-editor-daily-diamond-budget"));
                                        ui.add(egui::DragValue::new(&mut diamond_settings.budget).range(limits::DIAMOND_BUDGET).speed(10));
                                    });
                                    ui.small(tr!("app-daily-editor-earlier-purchases-today-count-toward-both"));
                                }
                                if action == StageAction::Emporium {
                                    for (label, budget) in [
                                        (tr!("app-daily-editor-invite-letter-diamond-budget"), &mut emporium_settings.diamonds),
                                        (tr!("app-daily-editor-pal-coins-affinity"), &mut emporium_settings.pal_coins),
                                        (tr!("app-daily-editor-dream-fragments-essences"), &mut emporium_settings.dream_fragments),
                                    ] {
                                        ui.horizontal(|ui| {
                                            ui.label(label);
                                            ui.add(egui::DragValue::new(budget).range(limits::EMPORIUM_BUDGET));
                                        });
                                    }
                                    ui.checkbox(&mut emporium_settings.full_price_affinity, tr!("app-daily-editor-include-full-price-affinity-items"));
                                    ui.small(tr!("app-daily-editor-enter-the-maximum-amount-of-each"));
                                }
                                if action == StageAction::HomesteadRequests {
                                    show_homestead_settings(ui, &mut homestead_settings);
                                }
                                if action == StageAction::EssenceSwap {
                                    ui.small(tr!("app-daily-editor-place-after-emporium-to-exchange-essences"));
                                }
                                ui.horizontal_wrapped(|ui| {
                                    if ui.add_enabled(index > 0, egui::Button::new(tr!("app-daily-editor-up")).small()).clicked() {
                                        placement = Some((action, index - 1));
                                    }
                                    if ui.add_enabled(index + 1 < count, egui::Button::new(tr!("app-daily-editor-down")).small()).clicked() {
                                        placement = Some((action, index + 2));
                                    }
                                    if ui.add_enabled(index + 1 < count, egui::Button::new(tr!("app-daily-editor-to-end")).small()).clicked() {
                                        placement = Some((action, count));
                                    }
                                    if ui.small_button(tr!("app-daily-editor-remove")).clicked() { remove = Some(index); }
                                });
                            }).response;
                            if reveal_last && index + 1 == count {
                                row.scroll_to_me(Some(egui::Align::BOTTOM));
                            }
                            if ui.is_enabled() && row.dnd_hover_payload::<StageAction>().is_some() {
                                let before = context.pointer_latest_pos().is_none_or(|p| p.y < row.rect.center().y);
                                let y = if before { row.rect.top() } else { row.rect.bottom() };
                                ui.painter().line_segment(
                                    [egui::pos2(row.rect.left(), y), egui::pos2(row.rect.right(), y)],
                                    egui::Stroke::new(2.0, ColorTokens::GLOW),
                                );
                                if let Some(action) = row.dnd_release_payload::<StageAction>() {
                                    placement = Some((*action, index + usize::from(!before)));
                                }
                            }
                            ui.add_space(SpaceTokens::SM);
                        }
                        scroll_daily_drag(ui, viewport);
                    });
                });
            steps_ui.add_space(SpaceTokens::SM);
            let mut drop_area = design_system::panel_frame()
                .fill(ColorTokens::BG_SECTION)
                .inner_margin(egui::Margin::symmetric(12, 6))
                .begin(steps_ui);
            let ui = &mut drop_area.content_ui;
            if busy {
                ui.disable();
            }
            ui.add_sized(
                [ui.available_width(), 30.0],
                egui::Label::new(tr!("app-daily-editor-drop-here-to-place-last"))
                    .halign(egui::Align::Center),
            );
            let target = drop_area.allocate_space(steps_ui);
            if !busy && target.dnd_hover_payload::<StageAction>().is_some() {
                drop_area.frame.fill = ColorTokens::BG_ACTIVE;
                drop_area.frame.stroke = egui::Stroke::new(1.0, ColorTokens::GLOW);
                if let Some(action) = target.dnd_release_payload::<StageAction>() {
                    placement = Some((*action, count));
                }
            }
            drop_area.paint(steps_ui);
        });
    });
    if let Some(index) = remove {
        routine.steps.remove(index);
    }
    routine.diamond_hourglasses = diamond_settings;
    routine.emporium = emporium_settings;
    routine.homestead = homestead_settings;
    if let Some((action, index)) = placement {
        if custom && !crate::routine::custom_routine_allows(action) {
            return;
        }
        routine.place(action, index);
        if routine.steps.last() == Some(&action) {
            context.data_mut(|data| data.insert_temp(reveal_id, true));
            context.request_repaint();
        }
    }
}

pub(super) fn daily_drag_label(ui: &mut egui::Ui, label: &str) {
    ui.horizontal(|ui| {
        let (grip, _) = ui.allocate_exact_size(egui::vec2(12.0, 16.0), egui::Sense::hover());
        for x in [-2.0, 2.0] {
            for y in [-4.0, 0.0, 4.0] {
                ui.painter()
                    .circle_filled(grip.center() + egui::vec2(x, y), 1.15, MUTED);
            }
        }
        ui.label(label);
    });
}

pub(super) fn scroll_daily_drag(ui: &egui::Ui, viewport: egui::Rect) {
    let context = ui.ctx();
    if !ui.is_enabled() || !egui::DragAndDrop::has_payload_of_type::<StageAction>(context) {
        return;
    }
    let area = viewport.translate(ui.max_rect().min.to_vec2());
    let Some(pointer) = context
        .pointer_latest_pos()
        .filter(|_| ui.rect_contains_pointer(area))
    else {
        return;
    };
    let edge = (area.height() * 0.25).min(44.0);
    let from_top = pointer.y - area.top();
    let from_bottom = area.bottom() - pointer.y;
    let content_height = ui.min_rect().bottom() - ui.max_rect().top();
    let amount = if from_top < edge && viewport.top() > 0.5 {
        1.0 - from_top / edge
    } else if from_bottom < edge && viewport.bottom() < content_height - 0.5 {
        from_bottom / edge - 1.0
    } else {
        return;
    };
    let dt = ui.input(|input| {
        if input.pointer.primary_down() {
            input.stable_dt.min(1.0 / 30.0)
        } else {
            0.0
        }
    });
    if dt == 0.0 {
        return;
    }
    ui.scroll_with_delta_animation(
        egui::vec2(0.0, 500.0 * amount * dt),
        egui::style::ScrollAnimation::none(),
    );
    context.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::protocol::RemoteCommand;

    fn draft(name: &str) -> CustomEditor {
        CustomEditor {
            id: None,
            stored: None,
            name: name.into(),
            routine: Routine {
                steps: vec![StageAction::MailRewards],
                ..Routine::default()
            },
            error: None,
            confirm_delete: false,
        }
    }

    #[test]
    fn an_empty_name_is_not_saved_and_keeps_the_dialog_open() {
        let mut app = PlayerApp::for_tests();
        let mut editor = draft("  ");
        app.save_custom_editor(&mut editor);
        assert!(app.custom_routines.list().is_empty());
        assert_eq!(editor.id, None);
        assert!(editor.error.is_some());
        assert!(!editor.may_close(false), "unsaved edits would be lost");
        // A running action blocks the name field, so the dialog may close.
        assert!(editor.may_close(true));

        editor.name = "Morning".into();
        app.save_custom_editor(&mut editor);
        assert_eq!(editor.error, None);
        let id = editor.id.expect("saved");
        assert_eq!(app.custom_routines.get(id).unwrap().name, "Morning");
        assert!(editor.may_close(false));
    }

    #[test]
    fn deleting_a_routine_clears_its_row_error() {
        let mut app = PlayerApp::for_tests();
        let mut editor = draft("Evening");
        app.save_custom_editor(&mut editor);
        let id = editor.id.unwrap();
        app.custom_error = Some((id, "no mail".into()));
        app.delete_custom_routine(id);
        assert!(app.custom_routines.get(id).is_none());
        assert_eq!(app.custom_error, None);
    }

    fn phone_routine(steps: &[&str]) -> crate::remote::settings_msg::RoutineDto {
        use crate::remote::settings_msg::{DiamondDto, EmporiumDto, RoutineDto};
        let defaults = Routine::default();
        RoutineDto {
            steps: steps.iter().map(|step| (*step).to_string()).collect(),
            emporium: EmporiumDto::from(&defaults.emporium),
            diamond: DiamondDto::from(&defaults.diamond_hourglasses),
        }
    }

    #[test]
    fn the_open_editor_follows_a_phone_edit_of_its_routine() {
        let mut app = PlayerApp::for_tests();
        let mut editor = draft("Noon");
        app.save_custom_editor(&mut editor);
        let id = editor.id.unwrap();
        app.open_custom_editor(Some(id));

        app.apply_remote_settings(
            "7F3A",
            RemoteCommand::SetRoutine {
                id: Some(id),
                name: "Noon phone".into(),
                routine: phone_routine(&["afk_rewards"]),
            },
        )
        .unwrap();
        app.sync_custom_editor();

        let editor = app.custom_editor.as_ref().expect("still open");
        assert_eq!(editor.name, "Noon phone");
        assert_eq!(editor.routine.steps, vec![StageAction::AfkRewards]);
        assert_eq!(app.custom_routines.get(id).unwrap().name, "Noon phone");
    }

    #[test]
    fn the_open_editor_closes_when_the_phone_deletes_its_routine() {
        let mut app = PlayerApp::for_tests();
        let mut editor = draft("Dusk");
        app.save_custom_editor(&mut editor);
        let id = editor.id.unwrap();
        app.open_custom_editor(Some(id));

        app.apply_remote_settings("7F3A", RemoteCommand::DeleteRoutine(id))
            .unwrap();
        app.sync_custom_editor();

        assert!(app.custom_editor.is_none());
    }

    #[test]
    fn a_typed_trailing_space_survives_the_sync() {
        let mut app = PlayerApp::for_tests();
        let mut editor = draft("Morning");
        app.save_custom_editor(&mut editor);
        let id = editor.id.unwrap();
        app.open_custom_editor(Some(id));

        let mut editor = app.custom_editor.take().unwrap();
        editor.name = "Morning ".into();
        app.save_custom_editor(&mut editor);
        assert_eq!(app.custom_routines.get(id).unwrap().name, "Morning");
        app.custom_editor = Some(editor);
        app.sync_custom_editor();

        assert_eq!(app.custom_editor.as_ref().unwrap().name, "Morning ");
    }

    #[test]
    fn a_held_back_invalid_name_is_not_overwritten_by_the_sync() {
        let mut app = PlayerApp::for_tests();
        let mut editor = draft("Dawn");
        app.save_custom_editor(&mut editor);
        let id = editor.id.unwrap();
        editor.name = "  ".into();
        app.save_custom_editor(&mut editor);
        assert!(editor.error.is_some());
        app.custom_editor = Some(editor);

        app.sync_custom_editor();

        assert_eq!(app.custom_editor.as_ref().unwrap().name, "  ");
        assert_eq!(app.custom_routines.get(id).unwrap().name, "Dawn");
    }
}

/// The craft stop limit of Homestead Requests; true when a value changed.
pub(super) fn show_homestead_settings(
    ui: &mut egui::Ui,
    settings: &mut crate::routine::HomesteadSettings,
) -> bool {
    use crate::routine::CraftStop;
    let before = *settings;
    ui.strong(tr!("app-homestead-craft-stop"));
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut settings.stop,
            CraftStop::ItemCount,
            tr!("app-homestead-item-count"),
        );
        ui.add_enabled(
            settings.stop == CraftStop::ItemCount,
            egui::DragValue::new(&mut settings.item_limit).range(limits::HOMESTEAD_ITEMS),
        );
    });
    ui.horizontal(|ui| {
        ui.radio_value(
            &mut settings.stop,
            CraftStop::Stamina,
            tr!("app-homestead-stamina-down-to"),
        );
        ui.add_enabled(
            settings.stop == CraftStop::Stamina,
            egui::DragValue::new(&mut settings.stamina_target)
                .range(limits::HOMESTEAD_STAMINA)
                .speed(10),
        );
    });
    ui.small(tr!("app-homestead-craft-stop-help"));
    *settings != before
}

#[cfg(test)]
mod scroll_tests {
    use super::*;

    /// Top of the text shape that shows `needle`, in a frame's output.
    fn text_top(output: &egui::FullOutput, needle: &str) -> Option<f32> {
        output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) if text.galley.text().contains(needle) => Some(text.pos.y),
                _ => None,
            })
    }

    #[test]
    fn the_steps_scroll_while_a_run_is_going() {
        let context = egui::Context::default();
        let mut routine = Routine {
            steps: DailyCategory::ALL
                .iter()
                .flat_map(|category| category.actions().iter().copied())
                .collect(),
            ..Routine::default()
        };
        assert!(routine.steps.len() > 8, "needs a list longer than the view");
        let first = routine.steps[0].label();
        let mut category = DailyCategory::Rewards;
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1280.0, 800.0));
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..egui::RawInput::default()
            };
            let mut output = context.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    routine_editor(ui, &mut routine, &mut category, true, false);
                });
            });
            output.textures_delta.clear();
            output
        };
        // The pointer rests over the step list (right column).
        let over_steps = egui::pos2(960.0, 300.0);
        frame(vec![egui::Event::PointerMoved(over_steps)]);
        let before = text_top(&frame(Vec::new()), first).expect("first step shown");
        frame(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -300.0),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        }]);
        let after = (0..5)
            .map(|_| frame(Vec::new()))
            .last()
            .and_then(|output| text_top(&output, first));
        assert!(
            after.is_none_or(|after| after < before - 50.0),
            "the list did not scroll: {before} -> {after:?}"
        );
    }
}
