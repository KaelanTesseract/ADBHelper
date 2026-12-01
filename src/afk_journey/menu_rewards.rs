use super::{afk_stages as common, ocr, phase_rewards};
use crate::afk_journey::error::ActionError;
use crate::afk_journey::text_match::ascii_key;
use crate::afk_journey::vision;
use crate::{
    activity::{ActivityEvent, GameMode},
    adb,
    localization::tr,
};
use image::{GrayImage, RgbImage};
use std::sync::atomic::AtomicBool;

type Point = (u32, u32);

const MENU_BUTTON: vision::Rect = vision::Rect {
    x: 885,
    y: 1760,
    width: 195,
    height: 160,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Menu,
    Friends,
    Mail,
    Pass,
    QuestHub,
    Daily,
    Guild,
}

impl Page {
    fn menu_entry(self) -> &'static str {
        match self {
            Self::Friends => "social",
            Self::Mail => "mail",
            Self::Pass => "noblepath",
            Self::QuestHub | Self::Daily | Self::Guild => "quests",
            Self::Menu => unreachable!(),
        }
    }
}

struct Frame {
    gray: GrayImage,
    color: RgbImage,
    lines: Vec<ocr::TextLine>,
    size: Point,
}

impl Frame {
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
        x: std::ops::Range<u32>,
        y: std::ops::Range<u32>,
        matches: impl Fn(&str) -> bool,
    ) -> Option<&ocr::TextLine> {
        self.lines.iter().find(|line| {
            let (px, py) = line.center();
            x.contains(&px) && y.contains(&py) && matches(&ascii_key(&line.text))
        })
    }

    fn menu_entry(&self, label: &str) -> Option<Point> {
        let (x, y) = match label {
            "social" => (35..220, 1560..1680),
            "mail" => (240..425, 1350..1460),
            "noblepath" => (640..850, 1350..1460),
            "quests" => (740..1030, 1100..1200),
            _ => return None,
        };
        self.line(x, y, |value| value == label)
            .map(ocr::TextLine::center)
    }

    fn main_menu_button(&self) -> Result<Option<Point>, ActionError> {
        Ok(vision::find_template(
            &self.gray,
            "navigation/hamburger_menu.png",
            MENU_BUTTON,
            0.9,
        )?
        .map(|button| button.center()))
    }

    fn page(&self) -> Option<Page> {
        let header = |name| self.line(25..510, 20..220, |value| value == name).is_some();
        let footer = |name| {
            self.line(210..1040, 1780..1905, |value| value.contains(name))
                .is_some()
        };
        if ["social", "mail", "noblepath", "quests"]
            .into_iter()
            .filter(|entry| self.menu_entry(entry).is_some())
            .count()
            >= 3
        {
            Some(Page::Menu)
        } else if header("dailyquests") {
            Some(Page::Daily)
        } else if self
            .line(50..470, 20..115, |value| {
                value.ends_with("questsi") || value.ends_with("quests")
            })
            .is_some()
            && self
                .line(350..780, 145..285, |value| value.contains("weeklylimit"))
                .is_some()
        {
            Some(Page::Guild)
        } else if footer("dailyquests") && footer("luckyflip") && footer("seasonquests") {
            Some(Page::QuestHub)
        } else if header("mail") {
            Some(Page::Mail)
        } else if footer("friends")
            && self
                .line(430..930, 1510..1700, |value| value == "sendreceive")
                .is_some()
        {
            Some(Page::Friends)
        } else if self.pass_header() && (footer("noblepath") || footer("fabledroad")) {
            Some(Page::Pass)
        } else {
            None
        }
    }

    /// The top of a battle pass page. The OCR often misses the small
    /// "Ends in" line over bright pass art, so the progress bar and the
    /// level badge with the secret pass button count as well. None of these
    /// depend on the pass name, which changes with every event pass.
    fn pass_header(&self) -> bool {
        let ends_in = self
            .line(50..390, 115..215, |value| value.contains("endsin"))
            .is_some();
        let progress = self
            .line(180..640, 280..380, |value| value.starts_with("progress"))
            .is_some();
        let level = self
            .line(30..150, 340..430, |value| value == "level")
            .is_some();
        let secret_pass = self
            .line(700..1060, 290..400, |value| {
                value.starts_with("view") && (value.contains("secret") || value.contains("season"))
            })
            .is_some();
        ends_in || progress || (level && secret_pass)
    }

    fn claim_button(&self, page: Page) -> Option<Point> {
        let line = match page {
            Page::Friends => self.line(420..910, 1540..1710, |value| value == "sendreceive"),
            Page::Mail => self.line(510..1020, 1720..1870, |value| {
                matches!(value, "readall" | "reada11")
            }),
            Page::Pass => self.line(660..1030, 1550..1720, |value| value == "quickclaim"),
            Page::Daily | Page::Guild => {
                self.line(660..1030, 1440..1590, |value| value == "quickclaim")
            }
            Page::Menu | Page::QuestHub => None,
        };
        match line {
            Some(line) => phase_rewards::green_control(&self.color, line).then(|| line.center()),
            None => self.quick_claim_lettering(page),
        }
    }

    /// The green Quick Claim button found by its lettering when the OCR does
    /// not read it: the italic letters over the Fabled Road reward art are
    /// often not recognized at all.
    fn quick_claim_lettering(&self, page: Page) -> Option<Point> {
        let top = match page {
            Page::Pass => 1530,
            Page::Daily | Page::Guild => 1420,
            _ => return None,
        };
        let lettering = vision::find_template(
            &self.gray,
            "dailies/hamburger/quick_claim.png",
            vision::Rect {
                x: 600,
                y: top,
                width: 470,
                height: 210,
            },
            0.8,
        )
        .ok()??;
        let area = ocr::TextLine {
            text: String::new(),
            x: lettering.x as f32,
            y: lettering.y as f32,
            width: lettering.width as f32,
            height: lettering.height as f32,
        };
        phase_rewards::green_control(&self.color, &area).then(|| lettering.center())
    }

    fn milestone(&self) -> Option<Point> {
        // The point labels turn green at the threshold. Unclaimed items still
        // have a light corner; claimed ones get a dark green overlay.
        [
            (224, 199, 278, 191, 117),
            (372, 347, 278, 342, 117),
            (520, 499, 278, 487, 117),
            (668, 644, 278, 635, 117),
            (906, 854, 357, 847, 100),
        ]
        .into_iter()
        .find_map(|(x, chip_x, chip_y, item_x, item_y)| {
            let [r, g, b] = self.color.get_pixel(chip_x, chip_y).0;
            let [white_r, white_g, white_b] = self.color.get_pixel(item_x, item_y).0;
            (g > 135
                && g.saturating_sub(r) > 30
                && g.saturating_sub(b) > 25
                && white_r > 215
                && white_g > 210
                && white_b > 195)
                .then_some((x, 175))
        })
    }

    fn pass_reward_tab(&self) -> Result<Option<Point>, ActionError> {
        let badge = vision::find_template(
            &self.gray,
            "dailies/hamburger/rewards_available.png",
            vision::Rect {
                x: 220,
                y: 1718,
                width: 860,
                height: 102,
            },
            0.83,
        )?;
        Ok(badge.and_then(|badge| {
            let (x, y) = badge.center();
            let [r, g, b] = self.color.get_pixel(x, y).0;
            (r > 220 && g > 110 && b < 190).then_some((x.saturating_sub(45), y + 36))
        }))
    }

    fn quest_complete(&self, labels: &[&str]) -> Option<bool> {
        if self.page() != Some(Page::Daily) {
            return None;
        }
        let title = self.line(240..850, 415..1440, |label| labels.contains(&label))?;
        let bottom = (title.y + title.height) as u32;
        // The progress bar stays visible after the reward is collected.
        let mut empty_bar = false;
        for y in bottom + 4..bottom + 32 {
            let mut green = 0;
            let mut gray = 0;
            for x in (260..989).step_by(24) {
                let [r, g, b] = self.color.get_pixel(x, y).0;
                green += usize::from(g.saturating_sub(r) >= 7 && g.saturating_sub(b) >= 4);
                gray += usize::from(r < 190 && b < 190 && r.saturating_sub(g) >= 5);
            }
            if green >= 29 {
                return Some(true);
            }
            empty_bar |= gray >= 29;
        }
        empty_bar.then_some(false)
    }

    fn receipt_close(&self) -> Option<Point> {
        phase_rewards::loot_close(&self.lines).or_else(|| {
            self.line(260..820, 195..630, |value| {
                matches!(
                    value,
                    "friendgifts" | "herecomegifts" | "successfullyclaimed"
                )
            })?;
            self.line(280..800, 1720..1870, |value| value == "taptoclose")
                .map(ocr::TextLine::center)
        })
    }
}

#[derive(Default)]
pub struct Cursor {
    collected: u32,
    submitted: bool,
}

struct Session<'a> {
    serial: &'a str,
    cancelled: &'a AtomicBool,
}

impl Session<'_> {
    fn read(&self) -> Result<Frame, ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        let frame =
            Frame::decode(&adb::screenshot(self.serial).map_err(|error| error.to_string())?)?;
        vision::ensure_not_cancelled(self.cancelled)?;
        Ok(frame)
    }

    fn tap(&self, frame: &Frame, (x, y): Point) -> Result<(), ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        adb::tap_game_point(self.serial, x, y, frame.size).map_err(|error| error.to_string())?;
        vision::settle_cancellable(self.cancelled)
    }

    fn back(&self) -> Result<(), ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        adb::press_back(self.serial).map_err(|error| error.to_string())?;
        vision::settle_cancellable(self.cancelled)
    }

    fn open_main_menu(&self, log: &mut impl FnMut(String)) -> Result<(), ActionError> {
        let size = common::navigate_to_current_overview(self.serial, self.cancelled, log)?;
        vision::ensure_not_cancelled(self.cancelled)?;
        adb::tap_game_point(self.serial, 990, 1840, size).map_err(|error| error.to_string())?;
        vision::settle_cancellable(self.cancelled)
    }

    fn leave_reward_page(&self, frame: &Frame) -> Result<(), ActionError> {
        let back = vision::find_template(
            &frame.gray,
            "back.png",
            vision::Rect {
                x: 0,
                y: 1710,
                width: 210,
                height: 190,
            },
            0.88,
        )?;
        match back {
            Some(back) => self.tap(frame, back.center()),
            None => self.back(),
        }
    }

    fn reset_pass_tabs(&self, frame: &Frame) -> Result<Frame, ActionError> {
        vision::ensure_not_cancelled(self.cancelled)?;
        adb::swipe_game_points(self.serial, (270, 1805), (1010, 1805), frame.size, 400)
            .map_err(|error| error.to_string())?;
        vision::settle_cancellable(self.cancelled)?;
        self.wait_for(|frame| frame.page() == Some(Page::Pass))?
            .ok_or_else(|| tr!("menu-rewards-could-not-verify-the-noble-path").into())
    }

    fn wait_for(&self, accept: impl Fn(&Frame) -> bool) -> Result<Option<Frame>, ActionError> {
        for _ in 0..8 {
            let frame = self.read()?;
            if accept(&frame) {
                return Ok(Some(frame));
            }
            vision::settle_cancellable(self.cancelled)?;
        }
        Ok(None)
    }

    fn open(&self, target: Page, log: &mut impl FnMut(String)) -> Result<Frame, ActionError> {
        let mut frame = self.read()?;
        if let Some(close) = frame.receipt_close() {
            self.tap(&frame, close)?;
            frame = self.read()?;
        }
        for _ in 0..8 {
            let page = frame.page();
            match page {
                Some(current) if current == target => return Ok(frame),
                Some(Page::QuestHub) if matches!(target, Page::Daily | Page::Guild) => {
                    self.tap(&frame, (275, 1840))?;
                }
                Some(Page::Daily | Page::Guild) if matches!(target, Page::Daily | Page::Guild) => {
                    let x = if target == Page::Daily { 245 } else { 860 };
                    self.tap(&frame, (x, 1665))?;
                    if let Some(next) = self.wait_for(|next| next.page() == Some(target))? {
                        return Ok(next);
                    }
                    break;
                }
                Some(Page::Menu) => {
                    if let Some(point) = frame.menu_entry(target.menu_entry()) {
                        self.tap(&frame, point)?;
                    } else {
                        break;
                    }
                }
                Some(_) => self.leave_reward_page(&frame)?,
                None => self.open_main_menu(log)?,
            }
            let Some(next) = self.wait_for_page_change(page)? else {
                break;
            };
            frame = next;
        }
        Err(tr!("menu-rewards-the-reward-screen-could-not-be").into())
    }

    fn wait_for_page_change(&self, previous: Option<Page>) -> Result<Option<Frame>, ActionError> {
        for _ in 0..8 {
            let frame = self.read()?;
            let page = frame.page();
            if page.is_some() && page != previous {
                return Ok(Some(frame));
            }
            if page.is_none() && matches!(previous, Some(Page::Pass | Page::Friends | Page::Mail)) {
                // The Back control can close directly onto the world.
                if let Some(menu) = frame.main_menu_button()? {
                    self.tap(&frame, menu)?;
                    return self.wait_for(|frame| frame.page() == Some(Page::Menu));
                }
            }
            vision::settle_cancellable(self.cancelled)?;
        }
        Ok(None)
    }

    fn confirm(
        &self,
        page: Page,
        milestone: bool,
        report: &mut impl FnMut(),
    ) -> Result<Frame, ActionError> {
        let mut missing = false;
        for _ in 0..8 {
            let frame = self.read()?;
            if let Some(close) = frame.receipt_close() {
                report();
                self.tap(&frame, close)?;
                return self
                    .wait_for(|frame| frame.page() == Some(page))?
                    .ok_or_else(|| tr!("menu-rewards-could-not-close-the-reward-summary").into());
            }
            let gone = frame.page() == Some(page)
                && if milestone {
                    frame.milestone().is_none()
                } else {
                    frame.claim_button(page).is_none()
                };
            if gone && missing {
                if !matches!(page, Page::Friends | Page::Mail) {
                    report();
                }
                return Ok(frame);
            }
            missing = gone;
            vision::settle_cancellable(self.cancelled)?;
        }
        Err(tr!("menu-rewards-the-game-did-not-confirm-the").into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_frame(lines: &[(&str, f32, f32)]) -> Frame {
        Frame {
            gray: GrayImage::new(1080, 1920),
            color: RgbImage::new(1080, 1920),
            lines: lines
                .iter()
                .map(|&(text, x, y)| ocr::TextLine {
                    text: text.into(),
                    x: x - 50.0,
                    y: y - 15.0,
                    width: 100.0,
                    height: 30.0,
                })
                .collect(),
            size: (1080, 1920),
        }
    }

    #[test]
    fn a_pass_without_rewards_is_known_even_when_ends_in_is_not_read() {
        let footer = [
            ("Season Noble Path II", 365.0, 1846.0),
            ("Fabled Road", 639.0, 1851.0),
        ];
        let with = |header: &[(&'static str, f32, f32)]| {
            let mut lines = header.to_vec();
            lines.extend(footer);
            text_frame(&lines).page()
        };
        // What the OCR read on a fully claimed Fabled Road (Trek tab).
        assert_eq!(
            with(&[("Level", 88.0, 384.0), ("ViewSecret Trek", 887.0, 346.0)]),
            Some(Page::Pass)
        );
        assert_eq!(
            with(&[("Progress: 700/1000", 404.0, 333.0)]),
            Some(Page::Pass)
        );
        assert_eq!(
            with(&[("X Ends in 37d 5h", 170.0, 165.0)]),
            Some(Page::Pass)
        );
        // A level badge alone is not a pass, and neither is a pass header
        // without the pass tabs at the bottom.
        assert_eq!(with(&[("Level", 88.0, 384.0)]), None);
        assert_eq!(
            text_frame(&[("Progress: 700/1000", 404.0, 333.0)]).page(),
            None
        );
    }

    #[test]
    #[ignore = "requires Windows OCR and AFK Journey captures"]
    fn captured_fabled_road_quick_claim() {
        let root =
            std::path::PathBuf::from(std::env::var_os("ADBHELPER_TEST_MENU_CAPTURES").unwrap());
        let frame = Frame::decode(
            &std::fs::read(root.join("pass_fabled_road_trek_quick_claim.png")).unwrap(),
        )
        .unwrap();
        // The OCR does not read the italic "Quick Claim" over the reward art.
        assert_eq!(frame.page(), Some(Page::Pass));
        let (x, y) = frame.claim_button(Page::Pass).unwrap();
        assert!(
            (800..900).contains(&x) && (1600..1690).contains(&y),
            "{x},{y}"
        );
    }

    #[test]
    #[ignore = "requires Windows OCR and AFK Journey captures"]
    fn captured_menu_rewards() {
        let root =
            std::path::PathBuf::from(std::env::var_os("ADBHELPER_TEST_MENU_CAPTURES").unwrap());
        let load = |name| {
            Frame::decode(&std::fs::read(root.join(format!("{name}.png"))).unwrap()).unwrap()
        };
        assert_eq!(load("guild_after_pass_reported").page(), Some(Page::Pass));
        assert!(load("guild_after_pass_reported")
            .main_menu_button()
            .unwrap()
            .is_none());
        assert_eq!(load("guild_check_on_screen_back").page(), Some(Page::Menu));
        let world = load("guild_pass_second_back");
        assert_eq!(world.page(), None);
        assert!(world.main_menu_button().unwrap().is_some());
        assert_eq!(load("menu").page(), Some(Page::Menu));
        assert_eq!(load("live_daily_failure").page(), Some(Page::QuestHub));
        for (name, page) in [
            ("social", Page::Friends),
            ("mail", Page::Mail),
            ("pass", Page::Pass),
            ("daily", Page::Daily),
            ("guild", Page::Guild),
        ] {
            let frame = load(name);
            assert_eq!(frame.page(), Some(page), "{name}");
            assert!(frame.claim_button(page).is_some(), "{name}");
        }
        assert!(load("pass").pass_reward_tab().unwrap().is_some());
        assert_eq!(load("passswipe").page(), Some(Page::Pass));
        // Nothing left to claim, and the OCR missed "Ends in" over the art.
        assert_eq!(load("passother").page(), Some(Page::Pass));
        assert!(load("passother").claim_button(Page::Pass).is_none());
        assert!(load("daily").milestone().is_none());
        assert_eq!(load("dailyreceipt").milestone(), Some((224, 175)));
        assert!(load("dailyclaimed").milestone().is_none());
        assert!(load("friends_claimed")
            .claim_button(Page::Friends)
            .is_none());
        assert!(load("mail_claimed").claim_button(Page::Mail).is_none());
        for name in ["milestone20", "friends_after", "mail_after"] {
            let receipt = load(name);
            assert!(
                receipt.receipt_close().is_some(),
                "{name}: {:?}",
                receipt.lines
            );
        }
    }

    #[test]
    #[ignore = "verifies the transition from an open Battle Pass to Guild Quests without claiming"]
    fn connected_emulator_pass_to_guild_quests() {
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").unwrap();
        let cancelled = AtomicBool::new(false);
        let session = Session {
            serial: &serial,
            cancelled: &cancelled,
        };
        let log = &mut |message| println!("{message}");
        session.open(Page::Pass, log).unwrap();
        let frame = session.open(Page::Guild, log).unwrap();
        assert_eq!(frame.page(), Some(Page::Guild));
        println!("Guild Quests reached from the Battle Pass.");
    }

    #[test]
    #[ignore = "collects available free rewards on a connected AFK Journey account"]
    fn connected_emulator_menu_rewards() {
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").unwrap();
        let selected = std::env::var("ADBHELPER_TEST_MENU_MODE").unwrap_or_default();
        for (name, mode) in [
            ("friends", GameMode::FriendRewards),
            ("mail", GameMode::MailRewards),
            ("pass", GameMode::BattlePassRewards),
            ("daily", GameMode::DailyQuestRewards),
            ("guild", GameMode::GuildQuestRewards),
        ] {
            if !selected.is_empty() && !selected.split(',').any(|candidate| candidate == name) {
                continue;
            }
            let mut cursor = Cursor::default();
            let cancelled = AtomicBool::new(false);
            let result = super::super::recovery::run(
                &serial,
                &cancelled,
                |_, report| {
                    run(
                        &serial,
                        mode,
                        &mut cursor,
                        &cancelled,
                        &mut |log| println!("{log}"),
                        report,
                    )
                },
                |status| println!("{status}"),
                |event| println!("{event:?}"),
            );
            println!("{name}: {result:?}");
            assert!(result.is_ok(), "{name}: {result:?}");
        }
    }
}

const EMPORIUM_QUEST: &[&str] = &["purchasefromemporiumx1", "purchasefromemporiumxl"];

#[test]
#[ignore = "verifies open and completed Daily Quest progress from a supplied AFK Journey capture"]
fn captured_daily_quest_progress() {
    let folder = std::path::PathBuf::from(
        std::env::var_os("ADBHELPER_TEST_DAILY_MENU").expect("capture folder"),
    );
    let frame =
        Frame::decode(&std::fs::read(folder.join("skip_fix_quest_mid.png")).unwrap()).unwrap();
    assert_eq!(frame.quest_complete(EMPORIUM_QUEST), Some(false));
    assert_eq!(
        frame.quest_complete(&["participateindreamrealmxl", "participateindreamrealmx1"]),
        Some(true)
    );
    assert_eq!(frame.quest_complete(&["questnotonscreen"]), None);
}

pub(super) fn emporium_already_purchased(
    serial: &str,
    cancelled: &AtomicBool,
    log: &mut impl FnMut(String),
) -> Result<bool, ActionError> {
    let session = Session { serial, cancelled };
    let mut frame = session.open(Page::Daily, log)?;
    // The quest list remembers its scroll position. Completed rows may be
    // below unfinished rows after their rewards have been collected.
    for (from, to) in [((540, 550), (540, 1460)), ((540, 1460), (540, 550))] {
        for _ in 0..5 {
            if let Some(done) = frame.quest_complete(EMPORIUM_QUEST) {
                if !done || session.read()?.quest_complete(EMPORIUM_QUEST) == Some(true) {
                    return Ok(done);
                }
            }
            if frame.page() != Some(Page::Daily) {
                return Ok(false);
            }
            vision::ensure_not_cancelled(cancelled)?;
            adb::swipe_game_points(serial, from, to, frame.size, 380)
                .map_err(|error| error.to_string())?;
            vision::settle_cancellable(cancelled)?;
            frame = session.read()?;
        }
    }
    Ok(false)
}

pub fn run(
    serial: &str,
    mode: GameMode,
    cursor: &mut Cursor,
    cancelled: &AtomicBool,
    log: &mut impl FnMut(String),
    report: &mut dyn FnMut(ActivityEvent),
) -> Result<u32, ActionError> {
    let page = match mode {
        GameMode::FriendRewards => Page::Friends,
        GameMode::MailRewards => Page::Mail,
        GameMode::BattlePassRewards => Page::Pass,
        GameMode::DailyQuestRewards => Page::Daily,
        GameMode::GuildQuestRewards => Page::Guild,
        _ => return Err("Invalid menu reward mode".into()),
    };
    let once = matches!(page, Page::Friends | Page::Mail);
    if once && cursor.submitted {
        return Ok(cursor.collected);
    }
    report(ActivityEvent::ModeOpening(mode));
    let session = Session { serial, cancelled };
    let mut frame = session.open(page, log)?;
    if page == Page::Pass {
        frame = session.reset_pass_tabs(&frame)?;
    }
    report(ActivityEvent::ModeEntered(mode));
    for _ in 0..15 {
        let button = frame.claim_button(page);
        let milestone = page == Page::Daily && button.is_none();
        let point = button.or_else(|| milestone.then(|| frame.milestone()).flatten());
        if let Some(point) = point {
            session.tap(&frame, point)?;
            frame = session.confirm(page, milestone, &mut || {
                cursor.collected += 1;
                cursor.submitted = once;
                report(ActivityEvent::Collected(mode, 1));
            })?;
            if once {
                return Ok(cursor.collected);
            }
        } else if page == Page::Pass {
            let Some(tab) = frame.pass_reward_tab()? else {
                return Ok(cursor.collected);
            };
            session.tap(&frame, tab)?;
            frame = session
                .wait_for(|next| next.page() == Some(page) && next.claim_button(page).is_some())?
                .ok_or_else(|| {
                    tr!(
                        "menu-rewards-label-shows-an-available-reward-but",
                        label = mode.label()
                    )
                })?;
        } else {
            return Ok(cursor.collected);
        }
    }
    Err(tr!("menu-rewards-the-reward-screen-did-not-settle").into())
}
