//! Optional hero, equipment and shopping steps in the Daily routine.
use crate::afk_journey::error::ActionError;
use crate::afk_journey::text_match::ascii_key;
mod forge;
mod hall;
pub mod hero_card;
pub mod hero_db;
mod hero_facts;
mod hero_identity;
pub mod hero_portraits;
pub mod hero_skills_web;
mod hero_stats;
mod homestead;
pub mod scanner;
mod shop;

use super::{afk_stages as common, ocr, phase_rewards};
use crate::afk_journey::vision;
use crate::{
    activity::{ActivityEvent, GameMode},
    adb,
    localization::tr,
    routine::{EmporiumSettings, HomesteadSettings},
};
use image::{GrayImage, RgbImage};
use std::{collections::BTreeMap, ops::Range, sync::atomic::AtomicBool};

type Point = (u32, u32);

#[derive(Default)]
pub struct RunState {
    completed: BTreeMap<GameMode, u32>,
    // A crash after an irreversible input can leave its outcome unknown.
    // Only that step stays blocked; other steps still run.
    pending: Option<GameMode>,
    purchased_essences: Vec<String>,
    affinity_attempted: Vec<hall::HeroNameplate>,
    shop: shop::State,
}

struct Screen {
    gray: GrayImage,
    color: RgbImage,
    lines: Vec<ocr::TextLine>,
    size: Point,
}

impl Screen {
    fn decode(bytes: &[u8]) -> Result<Self, ActionError> {
        let (gray, size) = vision::normalize_screenshot(bytes)?;
        let color = image::load_from_memory(bytes)
            .map_err(|error| error.to_string())?
            .resize_exact(
                gray.width(),
                gray.height(),
                image::imageops::FilterType::Triangle,
            )
            .to_rgb8();
        let lines = ocr::recognize(&gray)?;
        Ok(Self {
            gray,
            color,
            lines,
            size,
        })
    }

    fn line(
        &self,
        x: Range<u32>,
        y: Range<u32>,
        matches: impl Fn(&str) -> bool,
    ) -> Option<&ocr::TextLine> {
        self.lines.iter().find(|line| {
            let (px, py) = line.center();
            x.contains(&px) && y.contains(&py) && matches(&ascii_key(&line.text))
        })
    }

    fn point(&self, x: Range<u32>, y: Range<u32>, name: &str) -> Option<Point> {
        self.line(x, y, |value| value == name)
            .map(ocr::TextLine::center)
    }

    fn template(
        &self,
        path: &str,
        x: Range<u32>,
        y: Range<u32>,
        confidence: f32,
    ) -> Result<Option<Point>, ActionError> {
        vision::find_template(
            &self.gray,
            path,
            vision::Rect {
                x: x.start,
                y: y.start,
                width: x.end - x.start,
                height: y.end - y.start,
            },
            confidence,
        )
        .map(|found| found.map(|m| m.center()))
    }

    fn receipt_close(&self) -> Option<Point> {
        phase_rewards::loot_close(&self.lines).or_else(|| {
            self.line(200..880, 200..1050, |label| {
                matches!(
                    label,
                    "treasureobtained"
                        | "treasurebtained"
                        | "successfullypurchased"
                        | "purchasesuccessful"
                        | "swapsuccessful"
                        | "successfullyswapped"
                )
            })?;
            self.point(300..780, 1630..1880, "taptoclose")
        })
    }
}

struct Driver<'a> {
    serial: &'a str,
    cancelled: &'a AtomicBool,
}

impl Driver<'_> {
    fn read(&self) -> Result<Screen, ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        let bytes = adb::screenshot(self.serial).map_err(|error| error.to_string())?;
        let screen = Screen::decode(&bytes)?;
        vision::ensure_not_cancelled(self.cancelled)?;
        Ok(screen)
    }

    fn wait_for(
        &self,
        mut ready: impl FnMut(&Screen) -> bool,
    ) -> Result<Option<Screen>, ActionError> {
        for _ in 0..8 {
            let screen = self.read()?;
            if ready(&screen) {
                return Ok(Some(screen));
            }
            vision::settle_cancellable(self.cancelled)?;
        }
        Ok(None)
    }

    fn tap_at(&self, size: Point, (x, y): Point) -> Result<(), ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        adb::tap_game_point(self.serial, x, y, size).map_err(|error| error.to_string())?;
        vision::settle_cancellable(self.cancelled)
    }

    fn tap(&self, screen: &Screen, point: Point) -> Result<(), ActionError> {
        self.tap_at(screen.size, point)
    }

    fn back(&self) -> Result<(), ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        adb::press_back(self.serial).map_err(|error| error.to_string())?;
        vision::settle_cancellable(self.cancelled)
    }

    fn overview_tab(&self, x: u32, log: &mut impl FnMut(String)) -> Result<(), ActionError> {
        let size = common::navigate_to_current_overview(self.serial, self.cancelled, log)?;
        self.tap_at(size, (x, 1830))
    }
}

struct Progress<'a> {
    mode: GameMode,
    state: &'a mut RunState,
    report: &'a mut dyn FnMut(ActivityEvent),
}

impl Progress<'_> {
    fn entered(&mut self) {
        (self.report)(ActivityEvent::ModeEntered(self.mode));
    }

    fn count(&self) -> u32 {
        self.state.completed.get(&self.mode).copied().unwrap_or(0)
    }

    fn completed(&mut self) {
        self.state.pending = None;
        *self.state.completed.entry(self.mode).or_default() += 1;
        (self.report)(ActivityEvent::Collected(self.mode, 1));
    }
}

/// Only the step whose irreversible input is unconfirmed stays blocked, so
/// one unclear pull does not stop the other hero and shop steps.
fn blocked(state: &RunState, mode: GameMode) -> bool {
    state.pending == Some(mode)
}

/// The settings of the progression steps that have any.
#[derive(Clone, Copy, Debug, Default)]
pub struct StepSettings {
    pub emporium: EmporiumSettings,
    pub homestead: HomesteadSettings,
}

pub fn run(
    serial: &str,
    mode: GameMode,
    settings: StepSettings,
    state: &mut RunState,
    cancelled: &AtomicBool,
    log: &mut impl FnMut(String),
    report: &mut dyn FnMut(ActivityEvent),
) -> Result<u32, ActionError> {
    if blocked(state, mode) {
        return Err(tr!("progression-the-previous-operation-could-not-be").into());
    }
    report(ActivityEvent::ModeOpening(mode));
    let driver = Driver { serial, cancelled };
    let mut progress = Progress {
        mode,
        state,
        report,
    };
    match mode {
        GameMode::CollectAffinity => hall::affinity(&driver, &mut progress, log)?,
        GameMode::LevelUpHeroes => hall::level_up(&driver, &mut progress, log)?,
        GameMode::EquipNewEquipment => hall::equipment(&driver, &mut progress, log)?,
        GameMode::ForgeEquipment => forge::forge(&driver, &mut progress, log)?,
        GameMode::HomesteadRequests => {
            homestead::requests(&driver, &mut progress, settings.homestead, log)?
        }
        GameMode::EssenceSwap => hall::swap(&driver, &mut progress, log)?,
        GameMode::Emporium => shop::purchase(&driver, &mut progress, settings.emporium, log)?,
        GameMode::SinglePull => shop::recruit(&driver, &mut progress, log)?,
        _ => {
            return Err(tr!(
                "progression-invalid-progression-step-label",
                label = mode.label()
            )
            .into())
        }
    }
    Ok(progress.count())
}

#[test]
fn an_unconfirmed_step_blocks_only_itself() {
    let state = RunState {
        pending: Some(GameMode::SinglePull),
        ..RunState::default()
    };
    assert!(blocked(&state, GameMode::SinglePull));
    for other in [
        GameMode::CollectAffinity,
        GameMode::LevelUpHeroes,
        GameMode::EquipNewEquipment,
        GameMode::Emporium,
    ] {
        assert!(!blocked(&state, other), "{other:?}");
    }
    assert!(!blocked(&RunState::default(), GameMode::SinglePull));
}

#[cfg(test)]
fn captured(name: &str) -> Screen {
    captured_in("ADBHELPER_TEST_PROGRESSION_CAPTURES", name)
}

/// Loads `name.png` from the private capture folder that `variable` names.
#[cfg(test)]
fn captured_in(variable: &str, name: &str) -> Screen {
    let root = std::path::PathBuf::from(std::env::var_os(variable).unwrap());
    let bytes = std::fs::read(root.join(format!("{name}.png"))).unwrap();
    Screen::decode(&bytes).unwrap()
}

#[test]
#[ignore = "opens gameplay views on a connected AFK Journey device"]
fn connected_emulator_progression_previews() {
    let serial = std::env::var("ADBHELPER_TEST_SERIAL").unwrap();
    let cancelled = AtomicBool::new(false);
    let driver = Driver {
        serial: &serial,
        cancelled: &cancelled,
    };
    let log = &mut |message| println!("{message}");
    hall::preview(&driver, log).unwrap();
    shop::preview(&driver, log).unwrap();
}

#[test]
#[ignore = "forges and recycles equipment on a connected AFK Journey device"]
fn connected_emulator_forge_equipment() {
    let serial = std::env::var("ADBHELPER_TEST_SERIAL").unwrap();
    let cancelled = AtomicBool::new(false);
    let mut state = RunState::default();
    let forged = run(
        &serial,
        GameMode::ForgeEquipment,
        StepSettings::default(),
        &mut state,
        &cancelled,
        &mut |message| println!("{message}"),
        &mut |event| println!("{event:?}"),
    )
    .unwrap();
    println!("forged {forged} items");
}

#[test]
#[ignore = "delivers Homestead requests and crafts on a connected AFK Journey device"]
fn connected_emulator_homestead_requests() {
    let serial = std::env::var("ADBHELPER_TEST_SERIAL").unwrap();
    let goal = match std::env::var("ADBHELPER_TEST_HOMESTEAD_GOAL").as_deref() {
        Ok("all") => crate::routine::HomesteadGoal::AllStamina,
        _ => crate::routine::HomesteadGoal::DailyReward,
    };
    let cancelled = AtomicBool::new(false);
    let mut state = RunState::default();
    let delivered = run(
        &serial,
        GameMode::HomesteadRequests,
        StepSettings {
            homestead: HomesteadSettings { goal },
            ..StepSettings::default()
        },
        &mut state,
        &cancelled,
        &mut |message| println!("{message}"),
        &mut |event| println!("{event:?}"),
    )
    .unwrap();
    println!("delivered {delivered} requests");
}

#[test]
#[ignore = "spends one Invite Letter on a single Noble Tavern pull on a connected device"]
fn connected_emulator_single_pull() {
    let serial = std::env::var("ADBHELPER_TEST_SERIAL").unwrap();
    let cancelled = AtomicBool::new(false);
    let mut state = RunState::default();
    let pulled = run(
        &serial,
        GameMode::SinglePull,
        StepSettings::default(),
        &mut state,
        &cancelled,
        &mut |message| println!("{message}"),
        &mut |event| println!("{event:?}"),
    )
    .unwrap();
    println!("pulled {pulled}");
}
