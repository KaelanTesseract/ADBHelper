//! Desktop window: shared state, events, and the main frame.
//! Pages and dialogs live in the submodules.

mod action_settings;
mod comp_builder;
mod comp_builder_ascensions;
mod comp_builder_board;
mod comp_builder_bosses;
mod comp_builder_saved;
mod comp_builder_tools;
mod daily_editor;
mod dashboard;
mod fishing_warning;
mod hero_box;
mod install_migration;
mod remote_bridge;
mod remote_settings;
mod run;
mod saved_settings;
mod settings_page;
mod updates;
mod widgets;

use action_settings::*;
use updates::*;
use widgets::*;

use crate::activity::{ActivityEvent, GameMode, LegendTower, RunActivity};
use crate::adb::{self, Device};
use crate::afk_journey::afk_stages::StageSelection;
use crate::afk_journey::arena::{
    ArenaSettings, OpponentPosition, Settings as PvpSettings, SupremeSettings,
};
use crate::afk_journey::dream_realm;
use crate::afk_journey::legend_trial::TowerSelection;
use crate::afk_journey::menu_rewards;
use crate::afk_journey::progression;
use crate::afk_journey::progression::scanner;
use crate::custom_routine::{self, CustomRoutines};
use crate::design_system::{
    self, card, primary_button, status_badge, ColorTokens, GeometryTokens, SizeTokens, SpaceTokens,
    TypeTokens,
};
use crate::localization::{tr, Language};
use crate::remote::protocol::{LastDailyMessage, StateMessage};
use crate::remote::settings_msg::SettingsMessage;
use crate::remote::worker::{RemoteHandle, RemoteStatus};
use crate::routine::{Action as StageAction, DailyCategory, Routine};
use crate::updater;
use eframe::egui;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

enum Event {
    Devices(Result<adb::Scan, String>),
    /// A log line with the time it was sent. The window can drain the queue
    /// much later, for example while it is minimized during a long Daily.
    Log(crate::logfile::Stamp, String),
    Busy(bool),
    Activity(ActivityEvent),
    RecoveryStatus(String),
    StagesFinished(StageAction, Option<String>),
    DailyStep(usize),
    ScanExport(StageAction, std::path::PathBuf),
    UpdateChecked(Result<Option<updater::Release>, String>),
    UpdateArtworkLoaded(updater::ReleaseArtwork, Option<egui::ColorImage>),
    UpdateCheckStarted,
    UpdateProgress(u8),
    UpdateReady(Result<(), String>),
    InstallerProgress(u8),
    InstallerReady(Result<std::path::PathBuf, String>),
    /// The release pictures were loaded at start (or not); the message says how it went.
    PicturesLoaded(String),
    /// A Daily ended; its step results go to the phone as "Last Daily".
    DailyFinished(remote_bridge::DailyRun),
}

impl Event {
    /// A log line stamped now, on the sending thread.
    fn log(message: impl Into<String>) -> Self {
        Self::log_at(crate::logfile::Stamp::now(), message)
    }

    fn log_at(stamp: crate::logfile::Stamp, message: impl Into<String>) -> Self {
        Self::Log(stamp, message.into())
    }
}

/// Writes one line to the log file with its own stamp and keeps the newest
/// lines for the window.
fn record_log(
    file: &mut crate::logfile::LogFile,
    lines: &mut VecDeque<String>,
    stamp: &crate::logfile::Stamp,
    message: String,
) {
    file.write_at(stamp, &message);
    if lines.len() >= 300 {
        lines.pop_front();
    }
    lines.push_back(message);
}

enum ArtworkState {
    Loading,
    Ready(egui::TextureHandle),
    Unavailable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Automations,
    HeroBox,
    CompBuilder,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActionBattleOptions {
    suggested_formations: bool,
    current_team_first: bool,
    skip_manual_formations: bool,
    max_formations: u32,
    attempts_per_formation: u32,
}

impl Default for ActionBattleOptions {
    fn default() -> Self {
        Self {
            suggested_formations: true,
            current_team_first: true,
            skip_manual_formations: false,
            max_formations: 10,
            attempts_per_formation: 5,
        }
    }
}

impl ActionBattleOptions {
    fn battle_settings(self, mode: GameMode) -> crate::afk_journey::afk_stages::BattleSettings {
        crate::afk_journey::afk_stages::BattleSettings {
            mode,
            use_suggested_formations: self.suggested_formations,
            current_team_first: self.current_team_first,
            skip_manual_formations: self.skip_manual_formations,
            max_formations: self.max_formations.clamp(1, 10),
            attempts_per_formation: self.attempts_per_formation.clamp(1, 10),
        }
    }
}

#[derive(Clone)]
struct RunSettings {
    selection: StageSelection,
    towers: TowerSelection,
    dura_sweep: bool,
    dream_spend_gold: bool,
    dream_battle_limit: u32,
    battle: [ActionBattleOptions; 6],
    arena: ArenaSettings,
    supreme: SupremeSettings,
    diamond_hourglasses: crate::routine::DiamondHourglassSettings,
    emporium: crate::routine::EmporiumSettings,
    homestead: crate::routine::HomesteadSettings,
    guild_scan: scanner::GuildSettings,
    hero_db_max_age_days: Option<u32>,
}

impl RunSettings {
    fn mode(&self, action: StageAction) -> Option<GameMode> {
        match action {
            StageAction::AfkStages => self.selection.modes().first().copied(),
            StageAction::SeasonLegendTrial => self
                .towers
                .selected()
                .first()
                .copied()
                .map(GameMode::SeasonLegendTrial),
            StageAction::UnionCampaign => Some(GameMode::UnionCampaign),
            StageAction::DurasTrials => Some(GameMode::DurasTrials),
            StageAction::Arena => Some(GameMode::Arena),
            StageAction::SupremeArena => Some(GameMode::SupremeArena),
            StageAction::DreamRealm => Some(GameMode::DreamRealm),
            StageAction::FriendRewards => Some(GameMode::FriendRewards),
            StageAction::MailRewards => Some(GameMode::MailRewards),
            StageAction::BattlePassRewards => Some(GameMode::BattlePassRewards),
            StageAction::DailyQuestRewards => Some(GameMode::DailyQuestRewards),
            StageAction::GuildQuestRewards => Some(GameMode::GuildQuestRewards),
            StageAction::CollectAffinity => Some(GameMode::CollectAffinity),
            StageAction::LevelUpHeroes => Some(GameMode::LevelUpHeroes),
            StageAction::EquipNewEquipment => Some(GameMode::EquipNewEquipment),
            StageAction::Emporium => Some(GameMode::Emporium),
            StageAction::SinglePull => Some(GameMode::SinglePull),
            StageAction::EssenceSwap => Some(GameMode::EssenceSwap),
            StageAction::HeroScan => Some(GameMode::HeroScan),
            StageAction::GuildScan => Some(GameMode::GuildScan),
            StageAction::HeroDatabase => Some(GameMode::HeroDatabase),
            StageAction::HeroBoxScan => Some(GameMode::HeroBoxScan),
            StageAction::Fishing => Some(GameMode::Fishing),
            StageAction::ForgeEquipment => Some(GameMode::ForgeEquipment),
            StageAction::HomesteadRequests => Some(GameMode::HomesteadRequests),
            StageAction::AfkRewards => Some(GameMode::AfkRewards),
            StageAction::FreeHourglasses => Some(GameMode::FreeHourglasses),
            StageAction::DiamondHourglasses => Some(GameMode::DiamondHourglasses),
            StageAction::StageRewards => Some(GameMode::StageRewards),
            StageAction::SeasonRankingRewards => Some(GameMode::SeasonRankingRewards(
                crate::activity::RankingScope::District,
            )),
            StageAction::Daily => None,
        }
    }
}

pub struct PlayerApp {
    sender: Sender<Event>,
    receiver: Receiver<Event>,
    devices: Vec<Device>,
    selected_serial: Option<String>,
    logs: VecDeque<String>,
    log_file: crate::logfile::LogFile,
    log_folder_error: Option<String>,
    busy: bool,
    page: Page,
    language_save_error: Option<String>,
    daily_routine: Routine,
    daily_category: DailyCategory,
    daily_settings_error: Option<String>,
    daily_step: Option<usize>,
    custom_routines: CustomRoutines,
    /// Why `custom-routines.json` could not be loaded or saved.
    custom_routines_error: Option<String>,
    custom_editor: Option<daily_editor::CustomEditor>,
    /// The custom routine being run; its run uses `StageAction::Daily`.
    running_routine: Option<u32>,
    /// The last start or run error of a custom routine, shown on its row.
    custom_error: Option<(u32, String)>,
    adb_path: String,
    /// The ADB path the user applied in Settings; `None` finds ADB itself.
    adb_path_applied: Option<String>,
    /// Settings as last written to `settings.json`.
    saved_settings: saved_settings::SavedSettings,
    settings_save_error: Option<String>,
    stage_cancel: Option<Arc<AtomicBool>>,
    stage_selection: StageSelection,
    tower_selection: TowerSelection,
    dura_sweep_when_available: bool,
    dream_spend_gold: bool,
    dream_battle_limit: u32,
    dream_battle_limit_error: Option<String>,
    guild_scan: scanner::GuildSettings,
    guild_access_error: Option<String>,
    /// Hero database scan: skip heroes whose stats are newer than this.
    hero_db_max_age_days: Option<u32>,
    /// Last write of heroes.json, read at start and after each scan.
    hero_db_updated: Option<String>,
    hero_db_folder_error: Option<String>,
    hero_box: hero_box::HeroBox,
    comp_builder: comp_builder::CompBuilder,
    /// `assets::generation()` the pages last read their pictures at.
    assets_seen: u64,
    scan_exports: Vec<(StageAction, std::path::PathBuf)>,
    active_action: Option<StageAction>,
    battle_options: [ActionBattleOptions; 6],
    arena_settings: ArenaSettings,
    supreme_settings: SupremeSettings,
    action_settings_dialog: Option<StageAction>,
    recovery_notice: Option<String>,
    daily_notice: Option<String>,
    logo: egui::TextureHandle,
    activity: RunActivity,
    action_error: Option<(StageAction, String)>,
    available_update: Option<updater::Release>,
    update_artwork: Option<(updater::ReleaseArtwork, ArtworkState)>,
    update_checking: bool,
    update_checked: bool,
    last_update_check: Option<Instant>,
    update_progress: Option<u8>,
    update_error: Option<String>,
    update_notice: Option<String>,
    close_for_update: bool,
    update_dialog_open: bool,
    fishing_warning_open: bool,
    fishing_warning_accepted: bool,
    runs_installed: bool,
    installer_progress: Option<u8>,
    installer_error: Option<String>,
    old_copy: Option<std::path::PathBuf>,
    old_copy_error: Option<String>,
    update_requests: Sender<()>,
    /// The remote worker while remote control is on (started by Settings).
    remote: Option<RemoteHandle>,
    /// Last status the worker reported, for the settings page.
    remote_status: RemoteStatus,
    /// The state last sent to the worker; `None` sends the next one at once.
    remote_sent_state: Option<StateMessage>,
    /// When the state last went to the worker; activity changes go out at
    /// most once per second.
    remote_sent_at: Option<Instant>,
    /// The settings last sent to the worker, without `rev` (and without the
    /// fields the worker fills in); `None` sends the next one at once.
    remote_sent_settings: Option<SettingsMessage>,
    /// `rev` of the last settings sent. Only ever goes up while the app
    /// runs, also across remote off and on: the worker keeps the higher one.
    remote_settings_rev: u64,
    /// Result of the last Daily of this session.
    last_daily: Option<LastDailyMessage>,
    /// The Settings switch; saved in `settings.json`, the secret is not.
    remote_enabled: bool,
    /// QR code, link and confirm state of the remote settings.
    remote_ui: remote_settings::RemoteUi,
}

/// When heroes.json was last written, if it exists and can be read.
fn hero_db_updated() -> Option<String> {
    crate::afk_journey::progression::hero_db::HeroDatabase::updated()
}

impl PlayerApp {
    pub fn new(context: &eframe::CreationContext<'_>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let (update_requests, update_receiver) = mpsc::channel();
        let (daily_routine, daily_settings_error) = match Routine::load() {
            Ok(routine) => (routine, None),
            Err(error) => (Routine::default(), Some(error)),
        };
        let (custom_routines, custom_routines_error) = match CustomRoutines::load() {
            Ok(routines) => (routines, None),
            Err(error) => (CustomRoutines::default(), Some(error)),
        };
        let (dream_battle_limit, dream_battle_limit_error) = match dream_realm::load_battle_limit()
        {
            Ok(limit) => (limit, None),
            Err(error) => (
                dream_realm::Settings::default().max_battles,
                Some(error.to_string()),
            ),
        };
        let logo_image =
            image::load_from_memory(include_bytes!("../../assets/adbhelper-logo-v2.png"))
                .expect("embedded ADBHelper logo should be a valid PNG")
                .to_rgba8();
        let (logo_width, logo_height) = logo_image.dimensions();
        let logo = context.egui_ctx.load_texture(
            "adbhelper-logo",
            egui::ColorImage::from_rgba_unmultiplied(
                [logo_width as usize, logo_height as usize],
                logo_image.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        );
        let mut app = Self {
            sender,
            receiver,
            devices: Vec::new(),
            selected_serial: None,
            logs: VecDeque::new(),
            log_file: crate::logfile::LogFile::open_default(),
            log_folder_error: None,
            busy: false,
            page: Page::Automations,
            language_save_error: None,
            daily_routine,
            daily_category: DailyCategory::Rewards,
            daily_settings_error,
            daily_step: None,
            custom_routines,
            custom_routines_error,
            custom_editor: None,
            running_routine: None,
            custom_error: None,
            adb_path: std::env::var("ADB_PATH")
                .or_else(|_| std::env::var("ADBUTILS_ADB_PATH"))
                .unwrap_or_else(|_| adb::suggested_adb_path()),
            adb_path_applied: None,
            saved_settings: saved_settings::SavedSettings::default(),
            settings_save_error: None,
            stage_cancel: None,
            stage_selection: StageSelection::default(),
            tower_selection: TowerSelection::default(),
            dura_sweep_when_available: true,
            dream_spend_gold: false,
            dream_battle_limit,
            dream_battle_limit_error,
            guild_scan: {
                let mut settings = scanner::GuildSettings::default();
                settings.load_saved_access();
                settings
            },
            guild_access_error: None,
            hero_db_max_age_days: Some(7),
            hero_db_updated: hero_db_updated(),
            hero_db_folder_error: None,
            hero_box: hero_box::HeroBox::default(),
            comp_builder: comp_builder::CompBuilder::default(),
            assets_seen: crate::assets::generation(),
            scan_exports: Vec::new(),
            active_action: None,
            battle_options: [ActionBattleOptions::default(); 6],
            arena_settings: ArenaSettings::default(),
            supreme_settings: SupremeSettings::default(),
            action_settings_dialog: None,
            recovery_notice: None,
            daily_notice: None,
            logo,
            activity: RunActivity::default(),
            action_error: None,
            available_update: None,
            update_artwork: None,
            update_checking: true,
            update_checked: false,
            last_update_check: None,
            update_progress: None,
            update_error: None,
            update_notice: updater::startup_notice(),
            close_for_update: false,
            update_dialog_open: false,
            fishing_warning_open: false,
            fishing_warning_accepted: false,
            runs_installed: crate::install_info::runs_installed(),
            installer_progress: None,
            installer_error: None,
            old_copy: crate::install_info::standalone_copy(),
            old_copy_error: None,
            update_requests,
            remote: None,
            remote_status: RemoteStatus::Connecting,
            remote_sent_state: None,
            remote_sent_at: None,
            remote_sent_settings: None,
            remote_settings_rev: 0,
            last_daily: None,
            remote_enabled: false,
            remote_ui: remote_settings::RemoteUi::default(),
        };
        app.log(format!(
            "ADBHelper {} · {}",
            updater::VERSION,
            std::env::consts::OS
        ));
        app.log(tr!("app-afk-journey-app-started-connect-an"));
        match saved_settings::SavedSettings::load() {
            Ok(saved) => saved.apply(&mut app),
            Err(error) => app.log(tr!("app-settings-could-not-be-loaded", error = error)),
        }
        app.saved_settings = saved_settings::SavedSettings::from_app(&app);
        if app.remote_enabled {
            // Keeps the phone working across restarts.
            app.start_remote(&context.egui_ctx);
        }
        app.refresh_devices();
        // A copy without pictures (a single EXE) loads those of its release once.
        if crate::assets::find("assets.json").is_none() {
            app.hero_box.startup_download = true;
            let sender = app.sender.clone();
            let context = context.egui_ctx.clone();
            thread::spawn(move || {
                let result = updater::fetch_assets_of_running_version(|_| {});
                let _ = sender.send(Event::PicturesLoaded(hero_box::pictures_message(result)));
                context.request_repaint();
            });
        }
        let update_sender = app.sender.clone();
        let update_context = context.egui_ctx.clone();
        thread::spawn(move || {
            updater::watch_updates(update_receiver, |event| {
                let message = match event {
                    updater::CheckEvent::Started => Event::UpdateCheckStarted,
                    updater::CheckEvent::Finished(result) => Event::UpdateChecked(*result),
                };
                let _ = update_sender.send(message);
                update_context.request_repaint();
            })
        });
        design_system::apply_theme(&context.egui_ctx);
        app
    }

    /// An app for tests: no files read, no threads, no device, logs only in memory.
    #[cfg(test)]
    fn for_tests() -> Self {
        let (sender, receiver) = mpsc::channel();
        let (update_requests, _) = mpsc::channel();
        let logo = egui::Context::default().load_texture(
            "adbhelper-logo",
            egui::ColorImage::new([1, 1], vec![egui::Color32::WHITE]),
            egui::TextureOptions::LINEAR,
        );
        Self {
            sender,
            receiver,
            devices: Vec::new(),
            selected_serial: None,
            logs: VecDeque::new(),
            log_file: crate::logfile::LogFile::in_directory(None),
            log_folder_error: None,
            busy: false,
            page: Page::Automations,
            language_save_error: None,
            daily_routine: Routine::default(),
            daily_category: DailyCategory::Rewards,
            daily_settings_error: None,
            daily_step: None,
            custom_routines: CustomRoutines::default(),
            custom_routines_error: None,
            custom_editor: None,
            running_routine: None,
            custom_error: None,
            adb_path: String::new(),
            adb_path_applied: None,
            saved_settings: saved_settings::SavedSettings::default(),
            settings_save_error: None,
            stage_cancel: None,
            stage_selection: StageSelection::default(),
            tower_selection: TowerSelection::default(),
            dura_sweep_when_available: true,
            dream_spend_gold: false,
            dream_battle_limit: dream_realm::Settings::default().max_battles,
            dream_battle_limit_error: None,
            guild_scan: scanner::GuildSettings::default(),
            guild_access_error: None,
            hero_db_max_age_days: Some(7),
            hero_db_updated: None,
            hero_db_folder_error: None,
            hero_box: hero_box::HeroBox::default(),
            comp_builder: comp_builder::CompBuilder::default(),
            assets_seen: 0,
            scan_exports: Vec::new(),
            active_action: None,
            battle_options: [ActionBattleOptions::default(); 6],
            arena_settings: ArenaSettings::default(),
            supreme_settings: SupremeSettings::default(),
            action_settings_dialog: None,
            recovery_notice: None,
            daily_notice: None,
            logo,
            activity: RunActivity::default(),
            action_error: None,
            available_update: None,
            update_artwork: None,
            update_checking: false,
            update_checked: false,
            last_update_check: None,
            update_progress: None,
            update_error: None,
            update_notice: None,
            close_for_update: false,
            update_dialog_open: false,
            fishing_warning_open: false,
            fishing_warning_accepted: false,
            runs_installed: false,
            installer_progress: None,
            installer_error: None,
            old_copy: None,
            old_copy_error: None,
            update_requests,
            remote: None,
            remote_status: RemoteStatus::Connecting,
            remote_sent_state: None,
            remote_sent_at: None,
            remote_sent_settings: None,
            remote_settings_rev: 0,
            last_daily: None,
            remote_enabled: false,
            remote_ui: remote_settings::RemoteUi::default(),
        }
    }

    /// Pictures and data of the package were unpacked while the app runs (the
    /// download after an update starts later than the pages): the pages read
    /// them again. Their own state, such as the comps, stays.
    fn reload_after_new_pictures(&mut self, context: &egui::Context) {
        if crate::assets::changed_since(self.assets_seen) {
            self.assets_seen = crate::assets::generation();
            self.hero_box.reload();
            self.comp_builder.reload_pictures();
            context.request_repaint();
        }
    }

    /// Writes `settings.json` when a setting changed since the last write; a
    /// failure is logged once until saving works again.
    fn save_settings_if_changed(&mut self) {
        let current = saved_settings::SavedSettings::from_app(self);
        if current == self.saved_settings {
            return;
        }
        match current.save() {
            Ok(()) => {
                self.saved_settings = current;
                self.settings_save_error = None;
            }
            Err(error) => {
                if self.settings_save_error.as_deref() != Some(error.as_str()) {
                    self.log(tr!(
                        "app-settings-could-not-be-saved",
                        error = error.clone()
                    ));
                    self.settings_save_error = Some(error);
                }
            }
        }
    }

    fn log(&mut self, message: impl Into<String>) {
        let stamp = crate::logfile::Stamp::now();
        record_log(&mut self.log_file, &mut self.logs, &stamp, message.into());
    }

    fn refresh_devices(&self) {
        let sender = self.sender.clone();
        thread::spawn(move || {
            let result = adb::scan().map_err(|error| error.to_string());
            let _ = sender.send(Event::Devices(result));
        });
    }

    fn selected_serial(&self) -> Option<String> {
        self.selected_serial.clone()
    }

    fn receive_events(&mut self, context: &egui::Context) {
        while let Ok(event) = self.receiver.try_recv() {
            match event {
                Event::DailyStep(index) => self.daily_step = Some(index),
                Event::ScanExport(action, path) => self.scan_exports.push((action, path)),
                Event::Devices(Ok(scan)) => {
                    for line in adb_report(&scan) {
                        self.log(line);
                    }
                    let devices = scan.devices;
                    if self
                        .selected_serial
                        .as_ref()
                        .is_none_or(|serial| !devices.iter().any(|device| &device.serial == serial))
                    {
                        self.selected_serial = devices.first().map(|device| device.serial.clone());
                    }
                    if devices.is_empty() {
                        self.log(tr!("app-no-authorized-adb-devices-found"));
                    } else {
                        self.log(tr!(
                            "app-found-devices-authorized-adb-device-s",
                            devices = devices.len()
                        ));
                    }
                    self.devices = devices;
                }
                Event::Devices(Err(error)) => {
                    self.log(tr!("app-adb-device-discovery-failed-error", error = error))
                }
                Event::Log(stamp, message) => {
                    record_log(&mut self.log_file, &mut self.logs, &stamp, message)
                }
                Event::RecoveryStatus(message) => {
                    self.log(&message);
                    self.recovery_notice = Some(message);
                }
                Event::Activity(event) => {
                    if let ActivityEvent::InviteLetterOverBudget { price, budget } = event {
                        let notice = tr!(
                            "app-invite-letter-skipped-price-price-diamonds",
                            price = price,
                            budget = budget
                        );
                        self.log(&notice);
                        self.daily_notice = Some(notice);
                    }
                    if matches!(event, ActivityEvent::ModeEntered(_)) {
                        self.recovery_notice = None;
                    }
                    self.activity.apply(event);
                }
                Event::StagesFinished(action, error) => {
                    if matches!(
                        action,
                        StageAction::HeroDatabase
                            | StageAction::HeroScan
                            | StageAction::HeroBoxScan
                    ) {
                        self.hero_db_updated = hero_db_updated();
                        self.hero_box.reload();
                    }
                    self.recovery_notice = None;
                    self.daily_step = None;
                    self.log(crate::timing::summary());
                    match self.running_routine {
                        Some(id) => self.custom_error = error.map(|error| (id, error)),
                        None => self.action_error = error.map(|error| (action, error)),
                    }
                }
                Event::UpdateChecked(result) => {
                    self.update_checking = false;
                    self.update_checked = true;
                    if self.update_progress.is_none() {
                        match result {
                            Ok(release) => {
                                if self.update_artwork.as_ref().is_some_and(|(cached, _)| {
                                    release
                                        .as_ref()
                                        .and_then(|release| release.artwork.as_ref())
                                        != Some(cached)
                                }) {
                                    self.update_artwork = None;
                                }
                                self.available_update = release;
                                self.update_error = None;
                            }
                            Err(error) => self.update_error = Some(error),
                        }
                    }
                }
                Event::UpdateArtworkLoaded(artwork, image) => {
                    if let Some((cached, state)) = &mut self.update_artwork {
                        if *cached == artwork {
                            *state = match image {
                                Some(image) => ArtworkState::Ready(context.load_texture(
                                    "update-release-artwork",
                                    image,
                                    egui::TextureOptions::LINEAR,
                                )),
                                None => ArtworkState::Unavailable,
                            };
                        }
                    }
                }
                Event::UpdateCheckStarted => {
                    self.update_checking = true;
                    self.last_update_check = Some(Instant::now());
                }
                Event::UpdateProgress(percent) => self.update_progress = Some(percent),
                Event::UpdateReady(Ok(())) => self.close_for_update = true,
                Event::UpdateReady(Err(error)) => {
                    self.busy = false;
                    self.update_progress = None;
                    self.update_error = Some(error);
                }
                Event::InstallerProgress(percent) => self.installer_progress = Some(percent),
                Event::InstallerReady(result) => self.installer_ready(result),
                Event::DailyFinished(run) => self.daily_finished(run),
                Event::PicturesLoaded(message) => {
                    self.log(message);
                    self.hero_box.startup_download = false;
                    self.hero_box.reload();
                    self.comp_builder.reload_pictures();
                }
                Event::Busy(busy) => {
                    self.busy = busy;
                    if !busy {
                        self.activity.finish(Instant::now());
                        self.stage_cancel = None;
                        self.active_action = None;
                        self.running_routine = None;
                    }
                }
            }
        }
    }
}

const MUTED: egui::Color32 = design_system::ColorTokens::TEXT_SECONDARY;

/// How close to the window edge the pointer resizes the window.
const RESIZE_EDGE: f32 = 6.0;

/// The direction the window is resized in when the pointer is at `pointer`
/// in a window of `size`; `None` away from the edges.
fn resize_direction(pointer: egui::Pos2, size: egui::Vec2) -> Option<egui::ResizeDirection> {
    use egui::ResizeDirection as Direction;
    let left = pointer.x <= RESIZE_EDGE;
    let right = pointer.x >= size.x - RESIZE_EDGE;
    let top = pointer.y <= RESIZE_EDGE;
    let bottom = pointer.y >= size.y - RESIZE_EDGE;
    Some(match (left, right, top, bottom) {
        (true, _, true, _) => Direction::NorthWest,
        (_, true, true, _) => Direction::NorthEast,
        (true, _, _, true) => Direction::SouthWest,
        (_, true, _, true) => Direction::SouthEast,
        (true, ..) => Direction::West,
        (_, true, ..) => Direction::East,
        (_, _, true, _) => Direction::North,
        (_, _, _, true) => Direction::South,
        _ => return None,
    })
}

/// The window has no system frame, so its edges and corners resize it
/// here: the pointer shows the resize arrows and a press starts resizing.
fn resize_at_edges(context: &egui::Context) {
    if context.input(|input| input.viewport().maximized.unwrap_or(false)) {
        return;
    }
    let size = context.content_rect().size();
    let Some(direction) = context
        .input(|input| input.pointer.hover_pos())
        .and_then(|pointer| resize_direction(pointer, size))
    else {
        return;
    };
    use egui::ResizeDirection as Direction;
    context.set_cursor_icon(match direction {
        Direction::North | Direction::South => egui::CursorIcon::ResizeVertical,
        Direction::East | Direction::West => egui::CursorIcon::ResizeHorizontal,
        Direction::NorthWest | Direction::SouthEast => egui::CursorIcon::ResizeNwSe,
        Direction::NorthEast | Direction::SouthWest => egui::CursorIcon::ResizeNeSw,
    });
    if context.input(|input| input.pointer.primary_pressed()) {
        context.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
    }
}

impl eframe::App for PlayerApp {
    /// Runs every frame and also while the window is minimized, where `ui`
    /// does not (spec §8.4): a long Daily and the phone keep being served.
    fn logic(&mut self, context: &egui::Context, _frame: &mut eframe::Frame) {
        self.receive_events(context);
        self.handle_remote();
        if self.remote.is_some() {
            // Keeps the state moving while minimized.
            context.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        ui.painter()
            .rect_filled(ui.max_rect(), 0.0, ColorTokens::BG_VIEWPORT);
        egui::Frame::new()
            .inner_margin(egui::Margin::same(GeometryTokens::APP_INSET))
            .show(ui, |ui| {
                let context = ui.ctx().clone();
                resize_at_edges(&context);
                self.reload_after_new_pictures(&context);
                self.save_settings_if_changed();
                if self.close_for_update {
                    context.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
                context.request_repaint_after(Duration::from_secs(1));
                if self.busy {
                    context.request_repaint_after(Duration::from_millis(100));
                }

                egui::Frame::new()
                    .fill(ColorTokens::BG_VIEWPORT)
                    .inner_margin(egui::Margin::symmetric(
                        GeometryTokens::TITLEBAR_X,
                        GeometryTokens::TITLEBAR_Y,
                    ))
                    .show(ui, |bar| {
                        bar.set_width(bar.available_width());
                        bar.horizontal(|ui| {
                            ui.add(egui::Image::new(&self.logo).fit_to_exact_size(egui::vec2(
                                GeometryTokens::BRAND_MARK_WIDTH,
                                GeometryTokens::BRAND_MARK_HEIGHT,
                            )));
                            ui.label(
                                egui::RichText::new("ADBHelper")
                                    .strong()
                                    .size(TypeTokens::BRAND),
                            );
                            ui.add_space(SpaceTokens::NAV_BRAND);
                            if nav_tab(
                                ui,
                                self.page == Page::Automations,
                                "Dashboard",
                                GeometryTokens::NAV_DASHBOARD_WIDTH,
                            ) {
                                self.page = Page::Automations;
                            }
                            if nav_tab(
                                ui,
                                self.page == Page::HeroBox,
                                tr!("app-hero-box"),
                                GeometryTokens::NAV_SETTINGS_WIDTH,
                            ) {
                                if self.page != Page::HeroBox {
                                    self.hero_box.reload();
                                }
                                self.page = Page::HeroBox;
                            }
                            if nav_tab(
                                ui,
                                self.page == Page::CompBuilder,
                                tr!("app-comp-builder"),
                                GeometryTokens::NAV_SETTINGS_WIDTH,
                            ) {
                                if self.page != Page::CompBuilder {
                                    self.comp_builder.reload_units();
                                }
                                self.page = Page::CompBuilder;
                            }
                            if nav_tab(
                                ui,
                                self.page == Page::Settings,
                                tr!("app-settings"),
                                GeometryTokens::NAV_SETTINGS_WIDTH,
                            ) {
                                self.page = Page::Settings;
                            }
                            if let Some(release) = &self.available_update {
                                if update_icon(ui, &release.version).clicked() {
                                    self.update_dialog_open = true;
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let context = ui.ctx().clone();
                                    if window_button(ui, WindowButton::Close).clicked() {
                                        context.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                    let maximized = context
                                        .input(|input| input.viewport().maximized.unwrap_or(false));
                                    if window_button(ui, WindowButton::Maximize { maximized })
                                        .clicked()
                                    {
                                        context.send_viewport_cmd(
                                            egui::ViewportCommand::Maximized(!maximized),
                                        );
                                    }
                                    if window_button(ui, WindowButton::Minimize).clicked() {
                                        context.send_viewport_cmd(
                                            egui::ViewportCommand::Minimized(true),
                                        );
                                    }
                                    if self.busy {
                                        ui.spinner();
                                        ui.colored_label(
                                            ColorTokens::TEXT_PRIMARY,
                                            if self.update_progress.is_some() {
                                                tr!("app-downloading-update")
                                            } else {
                                                tr!("app-automation-running")
                                            },
                                        );
                                        ui.add_space(SpaceTokens::SM);
                                    }
                                    if let Some(serial) = &self.selected_serial {
                                        status_badge(
                                            ui,
                                            &tr!("app-connected-serial", serial = serial),
                                            true,
                                        );
                                        ui.add_space(SpaceTokens::MD);
                                    }
                                    if self.remote.is_some() {
                                        status_badge(ui, tr!("remote-indicator"), true);
                                        ui.add_space(SpaceTokens::MD);
                                    }
                                    let drag = ui.allocate_response(
                                        egui::vec2(
                                            ui.available_width().max(0.0),
                                            GeometryTokens::WINDOW_CONTROL_SIZE,
                                        ),
                                        egui::Sense::click_and_drag(),
                                    );
                                    if drag.drag_started() {
                                        context.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(SpaceTokens::TIGHT);
                ui.separator();
                ui.add_space(SpaceTokens::GAP);
                let dashboard_height = ui.available_height();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let notice_top = ui.cursor().top();
                        self.show_update_notice(ui);
                        let remaining_height = dashboard_height - (ui.cursor().top() - notice_top);
                        match self.page {
                            Page::Automations => self.show_dashboard(ui, remaining_height),
                            Page::HeroBox => self.show_hero_box(ui),
                            Page::CompBuilder => self.show_comp_builder(ui),
                            Page::Settings => self.show_settings(ui),
                        }
                    });
            });
        if self.update_dialog_open {
            self.action_settings_dialog = None;
            self.show_update_dialog(ui.ctx());
        } else {
            self.show_action_settings_dialog(ui.ctx());
            self.show_custom_editor(ui.ctx());
        }
        self.show_fishing_warning(ui.ctx());
        self.show_old_copy_notice(ui.ctx());
    }
}

#[derive(Clone, Copy)]
enum WindowButton {
    Minimize,
    Maximize { maximized: bool },
    Close,
}

/// Log lines that explain a device search: which adb, which MuMu Player
/// ports answered, and devices that adb lists but that are not ready.
fn adb_report(scan: &adb::Scan) -> Vec<String> {
    let mut lines = vec![match &scan.adb {
        adb::AdbSource::Setting(path) => {
            tr!("app-adb-using-setting", path = path.display().to_string())
        }
        adb::AdbSource::Path(path) => {
            tr!("app-adb-using-path", path = path.display().to_string())
        }
        adb::AdbSource::MuMu(path) => {
            tr!("app-adb-using-mumu", path = path.display().to_string())
        }
        adb::AdbSource::NotFound => tr!("app-adb-not-found").into(),
    }];
    let (tried, answered) = &scan.ports;
    let list = |ports: &[u16]| {
        ports
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    };
    if answered.is_empty() {
        lines.push(tr!("app-adb-no-mumu-port", ports = list(tried)));
    } else {
        lines.push(tr!("app-adb-mumu-ports", ports = list(answered)));
    }
    for (serial, state) in &scan.waiting {
        lines.push(match state.as_str() {
            "offline" => tr!("app-adb-device-offline", serial = serial.clone()),
            "unauthorized" => tr!("app-adb-device-unauthorized", serial = serial.clone()),
            _ => tr!(
                "app-adb-device-state",
                serial = serial.clone(),
                state = state.clone()
            ),
        });
    }
    lines
}

#[cfg(test)]
mod adb_report_tests {
    use super::*;

    #[test]
    fn the_report_names_a_missing_adb_closed_ports_and_offline_devices() {
        let scan = adb::Scan {
            adb: adb::AdbSource::NotFound,
            ports: (vec![7555, 16384], Vec::new()),
            devices: Vec::new(),
            waiting: vec![("127.0.0.1:7555".into(), "offline".into())],
        };
        let report = adb_report(&scan);
        assert_eq!(report.len(), 3, "{report:?}");
        assert_eq!(report[0], String::from(tr!("app-adb-not-found")));
        assert!(report[1].contains("7555, 16384"), "{report:?}");
        assert!(report[2].contains("127.0.0.1:7555"), "{report:?}");
        assert_eq!(
            report[2],
            tr!(
                "app-adb-device-offline",
                serial = "127.0.0.1:7555".to_owned()
            )
        );
    }

    #[test]
    fn the_report_names_the_adb_and_the_ports_that_answered() {
        let scan = adb::Scan {
            adb: adb::AdbSource::MuMu("C:/MuMu/shell/adb.exe".into()),
            ports: (vec![7555, 16384], vec![16384]),
            devices: Vec::new(),
            waiting: Vec::new(),
        };
        let report = adb_report(&scan);
        assert!(report[0].contains("C:/MuMu/shell/adb.exe"), "{report:?}");
        assert!(
            report[1].contains("16384") && !report[1].contains("7555"),
            "{report:?}"
        );
    }
}

#[cfg(test)]
mod resize_tests {
    use super::*;

    #[test]
    fn edges_and_corners_resize_the_window() {
        let size = egui::vec2(1000.0, 700.0);
        let at = |x, y| resize_direction(egui::pos2(x, y), size);
        assert_eq!(at(500.0, 350.0), None);
        assert_eq!(at(2.0, 350.0), Some(egui::ResizeDirection::West));
        assert_eq!(at(998.0, 350.0), Some(egui::ResizeDirection::East));
        assert_eq!(at(500.0, 1.0), Some(egui::ResizeDirection::North));
        assert_eq!(at(500.0, 698.0), Some(egui::ResizeDirection::South));
        assert_eq!(at(1.0, 1.0), Some(egui::ResizeDirection::NorthWest));
        assert_eq!(at(999.0, 699.0), Some(egui::ResizeDirection::SouthEast));
    }
}

#[cfg(test)]
mod log_stamp_tests {
    use super::*;
    use crate::logfile::{LogFile, Stamp};

    #[test]
    fn worker_lines_keep_the_time_they_were_sent() {
        let directory =
            std::env::temp_dir().join(format!("adbhelper-log-stamp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let mut file = LogFile::in_directory(Some(directory.clone()));
        let mut lines = VecDeque::new();
        let sent = Stamp {
            year: 2026,
            month: 12,
            day: 6,
            hour: 3,
            minute: 4,
            second: 5,
        };
        // The window may drain the queue hours later (for example while it
        // is minimized); the file must still show when the line was sent.
        let Event::Log(stamp, message) = Event::log_at(sent, "Battle result detected: Next.")
        else {
            panic!("not a log event");
        };
        record_log(&mut file, &mut lines, &stamp, message);
        let written = std::fs::read_to_string(directory.join("adbhelper-2026-12-06.log")).unwrap();
        assert_eq!(written, "03:04:05  Battle result detected: Next.\r\n");
        assert_eq!(
            lines.back().map(String::as_str),
            Some("Battle result detected: Next.")
        );
        let _ = std::fs::remove_dir_all(&directory);
    }
}
