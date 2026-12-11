//! Homestead Requests: enters the Homestead, collects the mine, delivers every
//! request best-first and crafts missing materials up to a stop limit.
use super::{common, tr, vision, Driver, Point, Progress, Screen};
use crate::afk_journey::error::ActionError;
use crate::routine::{CraftStop, HomesteadSettings};
use std::collections::BTreeSet;
use std::ops::Range;
use std::time::{Duration, Instant};

/// Every crafting batch runs at x10 and costs the same Stamina.
const BATCH_ITEMS: u32 = 10;
const BATCH_STAMINA: u32 = 100;
/// Requests rounds before the action gives up, as in the Python original.
const OUTER_ROUNDS: u32 = 15;
/// "Insufficient resources" blocks before the action stops crafting.
const MAX_BLOCKS: u32 = 2;

/// Wish Points under a requester: digits with optional group separators.
pub(super) fn parse_wish_points(text: &str) -> Option<u32> {
    let digits: String = text
        .trim()
        .chars()
        .filter(|c| !matches!(c, ',' | '.' | ' '))
        .collect();
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The Stamina counter reads "current/max"; only the current value counts.
pub(super) fn parse_stamina(text: &str) -> Option<u32> {
    let (current, max) = text.trim().split_once('/')?;
    let number = |part: &str| parse_wish_points(part);
    number(max)?;
    number(current)
}

/// The first value read twice in a row; a single OCR pass can misread a
/// digit and still look plausible.
pub(super) fn agreed(reads: impl IntoIterator<Item = Option<u32>>) -> Option<u32> {
    let mut last = None;
    for read in reads {
        if read.is_some() && read == last {
            return read;
        }
        last = read;
    }
    None
}

/// The requester with the most Wish Points that is not exhausted yet; ties
/// go to the leftmost one.
pub(super) fn best_request(points: &[Option<u32>; 4], exclude: &BTreeSet<usize>) -> Option<usize> {
    points
        .iter()
        .enumerate()
        .filter(|(index, _)| !exclude.contains(index))
        .filter_map(|(index, value)| value.map(|value| (index, value)))
        .fold(
            None,
            |best: Option<(usize, u32)>, (index, value)| match best {
                Some((_, top)) if top >= value => best,
                _ => Some((index, value)),
            },
        )
        .map(|(index, _)| index)
}

/// Whether the next crafting batch must not run. Stamina mode predicts the
/// next batch, and an unconfirmed Stamina read stops rather than guesses.
pub(super) fn stop_crafting(
    settings: HomesteadSettings,
    crafted: u32,
    stamina: Option<u32>,
) -> bool {
    match settings.stop {
        CraftStop::ItemCount => crafted >= settings.item_limit,
        CraftStop::Stamina => stamina
            .is_none_or(|value| value.saturating_sub(BATCH_STAMINA) < settings.stamina_target),
    }
}

/// Guards the Requests loop against spinning on one unfulfillable request.
#[derive(Debug, Default)]
pub(super) struct RequestLoop {
    blocked: u32,
    rounds: u32,
}

impl RequestLoop {
    /// Notes an "Insufficient resources" block; true once crafting must stop.
    pub(super) fn blocked(&mut self) -> bool {
        self.blocked += 1;
        self.blocked >= MAX_BLOCKS
    }

    /// Starts another Requests round; false once the rounds are used up.
    pub(super) fn next_round(&mut self) -> bool {
        if self.rounds >= OUTER_ROUNDS {
            return false;
        }
        self.rounds += 1;
        true
    }
}

// ------------------------------------------------------------------------
// Screens. Coordinates and templates come from the Python Homestead Orders
// Helper; the screen is normalized to 1080x1920.
// ------------------------------------------------------------------------

const FULL_X: Range<u32> = 0..1080;
const FULL_Y: Range<u32> = 0..1920;
/// Inner Requests rounds per visit, as in the Python original.
const INNER_ROUNDS: usize = 25;
const PORTRAITS: [Point; 4] = [(270, 1815), (452, 1815), (640, 1815), (822, 1815)];
const REQUESTS_ICON: Point = (60, 1245);
const MULTIPLIER: Point = (760, 1660);
const ACTION: Point = (540, 1680);
const GRAY_ACTION: Point = (520, 1675);
const INGREDIENT_ACTION: Point = (631, 1811);
const TAP_TO_CLOSE: Point = (540, 1800);
const REWARD_CLOSE: Point = (540, 1400);
const INSUFFICIENT_CLOSE: Point = (540, 1307);
const SLIDER: (Point, Point) = ((245, 1582), (375, 1582));
const ACTION_BUTTONS: [&str; 3] = [
    "homestead/cook_button.png",
    "homestead/alchem_button.png",
    "homestead/forge_button.png",
];
const GRAY_BUTTONS: [&str; 3] = [
    "homestead/gray_make_button.png",
    "homestead/gray_alchem_button.png",
    "homestead/gray_forge_button.png",
];
const INGREDIENT_BUTTONS: [&str; 3] = [
    "homestead/ingredient_smelt_button.png",
    "homestead/ingredient_shape_button.png",
    "homestead/ingredient_refine_button.png",
];
const INSUFFICIENT: &str = "homestead/insufficient_resources_popup.png";
const CONFIDENCE: f32 = 0.85;

fn find(screen: &Screen, path: &str) -> Result<Option<Point>, ActionError> {
    screen.template(path, FULL_X, FULL_Y, CONFIDENCE)
}

fn find_any(screen: &Screen, paths: &[&str]) -> Result<Option<(usize, Point)>, ActionError> {
    for (index, path) in paths.iter().enumerate() {
        if let Some(point) = find(screen, path)? {
            return Ok(Some((index, point)));
        }
    }
    Ok(None)
}

/// The stacked-coins icon top right shows only on the Homestead overview.
fn in_homestead(screen: &Screen) -> Result<bool, ActionError> {
    Ok(find(screen, "homestead/homestead_overview_check.png")?.is_some())
}

/// The Requests label next to its icon on the Homestead overview.
fn requests_button(screen: &Screen) -> Result<bool, ActionError> {
    Ok(screen
        .template("homestead/requests_label.png", 0..810, 1056..1920, 0.6)?
        .is_some())
}

fn quick_select(screen: &Screen) -> Result<Option<Point>, ActionError> {
    find(screen, "homestead/quick_select.png")
}

fn deliver_button(screen: &Screen) -> Result<Option<Point>, ActionError> {
    find(screen, "homestead/deliver_button.png")
}

/// The arrow of the popup that leads to where a missing material is made.
fn missing_material(screen: &Screen) -> Result<Option<Point>, ActionError> {
    find(screen, "homestead/missing_item_navigate_to_crafting.png")
}

#[cfg(test)]
fn insufficient_resources(screen: &Screen) -> Result<bool, ActionError> {
    Ok(find(screen, INSUFFICIENT)?.is_some())
}

/// Joined OCR text whose center lies in the box; the raw text keeps the
/// separators that `Screen::line` drops.
fn text_in(screen: &Screen, x: Range<u32>, y: Range<u32>) -> String {
    screen
        .lines
        .iter()
        .filter(|line| {
            let (px, py) = line.center();
            x.contains(&px) && y.contains(&py)
        })
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("")
}

/// The Wish Points of the selected request (left "Basic Rewards" card).
fn read_wish_points(screen: &Screen) -> Option<u32> {
    parse_wish_points(&text_in(screen, 190..330, 745..850))
}

/// The Stamina counter top right of the Homestead overview.
fn read_stamina(screen: &Screen) -> Option<u32> {
    parse_stamina(&text_in(screen, 760..950, 15..70))
}

// ------------------------------------------------------------------------
// Flow
// ------------------------------------------------------------------------

/// Reads until `ready` finds something or `seconds` pass.
fn wait_long<T>(
    driver: &Driver<'_>,
    seconds: u64,
    mut ready: impl FnMut(&Screen) -> Result<Option<T>, ActionError>,
) -> Result<Option<(Screen, T)>, ActionError> {
    let deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let screen = driver.read()?;
        if let Some(found) = ready(&screen)? {
            return Ok(Some((screen, found)));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        vision::settle_cancellable(driver.cancelled)?;
    }
}

fn pause(driver: &Driver<'_>, times: usize) -> Result<(), ActionError> {
    for _ in 0..times {
        vision::settle_cancellable(driver.cancelled)?;
    }
    Ok(())
}

pub(super) fn requests(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    settings: HomesteadSettings,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    let result = (|| {
        enter_homestead(driver, log)?;
        progress.entered();
        collect_mine(driver, log)?;
        deliver_requests(driver, progress, settings, log)
    })();
    // Back to the world in any case, so the next step starts from a known screen.
    let back = leave_homestead(driver, log);
    result.and(back)
}

/// From the world (or a Homestead sub-screen) to the Homestead overview.
fn enter_homestead(driver: &Driver<'_>, log: &mut impl FnMut(String)) -> Result<(), ActionError> {
    let mut navigated = false;
    for _ in 0..10 {
        let screen = driver.read()?;
        if in_homestead(&screen)? {
            return Ok(());
        }
        let enter = find_any(
            &screen,
            &[
                "navigation/homestead/homestead_enter.png",
                "navigation/homestead/homestead_invaded.png",
            ],
        )?;
        if let Some((_, enter)) = enter {
            driver.tap(&screen, enter)?;
            pause(driver, 4)?;
        } else if !navigated {
            common::navigate_to_current_overview(driver.serial, driver.cancelled, log)?;
            navigated = true;
        } else {
            driver.back()?;
            pause(driver, 2)?;
            let screen = driver.read()?;
            if let Some(cancel) = find(&screen, "cancel.png")? {
                driver.tap(&screen, cancel)?;
            }
        }
    }
    Err(tr!("homestead-could-not-enter").into())
}

/// Homestead's "World" button, bottom right.
fn leave_homestead(driver: &Driver<'_>, log: &mut impl FnMut(String)) -> Result<(), ActionError> {
    for _ in 0..5 {
        let screen = driver.read()?;
        if let Some(world) =
            screen.template("navigation/homestead/world.png", 700..1080, 1300..1900, 0.8)?
        {
            driver.tap(&screen, world)?;
            pause(driver, 4)?;
            return Ok(());
        }
        if !in_homestead(&screen)? {
            driver.back()?;
            pause(driver, 2)?;
        } else {
            break;
        }
    }
    common::navigate_to_current_overview(driver.serial, driver.cancelled, log).map(|_| ())
}

/// Buildings tab, Mine, Go, Harvest All. A missing mine is only logged.
fn collect_mine(driver: &Driver<'_>, log: &mut impl FnMut(String)) -> Result<(), ActionError> {
    let mut tab = None;
    for _ in 0..3 {
        let screen = driver.read()?;
        if let Some(found) = find(&screen, "homestead/buildings_tab.png")? {
            tab = Some((screen, found));
            break;
        }
        if let Some(icon) = find(&screen, "homestead/homestead_overview_check.png")? {
            driver.tap(&screen, icon)?;
            pause(driver, 3)?;
        }
    }
    let Some((screen, tab)) = tab else {
        log(tr!("homestead-mine-skipped").to_owned());
        return Ok(());
    };
    driver.tap(&screen, tab)?;
    pause(driver, 2)?;
    let mut mine = None;
    for _ in 0..5 {
        let screen = driver.read()?;
        if let Some(found) = screen.template("homestead/mine_building.png", FULL_X, FULL_Y, 0.75)? {
            mine = Some((screen, found));
            break;
        }
        crate::adb::swipe_game_points(driver.serial, (540, 1500), (540, 700), screen.size, 600)
            .map_err(|error| error.to_string())?;
        pause(driver, 2)?;
    }
    let Some((screen, mine)) = mine else {
        log(tr!("homestead-mine-skipped").to_owned());
        driver.back()?;
        return Ok(());
    };
    driver.tap(&screen, mine)?;
    let Some((screen, go)) = wait_long(driver, 15, |s| find(s, "homestead/mine_go_button.png"))?
    else {
        log(tr!("homestead-mine-skipped").to_owned());
        driver.back()?;
        return Ok(());
    };
    driver.tap(&screen, go)?;
    let harvest = wait_long(driver, 30, |s| {
        s.template("homestead/harvest_all.png", 0..540, FULL_Y, 0.7)
    })?;
    let Some((screen, harvest)) = harvest else {
        log(tr!("homestead-mine-skipped").to_owned());
        return Ok(());
    };
    driver.tap(&screen, harvest)?;
    pause(driver, 4)?;
    log(tr!("homestead-mine-collected").to_owned());
    Ok(())
}

/// What one Quick Select on the selected request did.
#[derive(Debug, PartialEq, Eq)]
enum Fulfillment {
    Delivered,
    Crafted,
    Blocked,
    Nothing,
    Stopped,
}

/// Running totals of one Homestead Requests run.
struct Budget {
    settings: HomesteadSettings,
    crafted: u32,
    run: RequestLoop,
    /// Set on the Homestead overview before each Requests visit, where the
    /// Stamina counter shows.
    may_craft: bool,
}

impl Budget {
    /// Whether the next crafting batch must not run; reads Stamina only in
    /// Stamina mode, on whatever screen shows the counter.
    fn exhausted(&self, driver: &Driver<'_>) -> Result<bool, ActionError> {
        let stamina = match self.settings.stop {
            CraftStop::ItemCount => None,
            CraftStop::Stamina => {
                let mut reads = Vec::new();
                for _ in 0..5 {
                    reads.push(read_stamina(&driver.read()?));
                    if let Some(value) = agreed(reads.iter().copied()) {
                        return Ok(stop_crafting(self.settings, self.crafted, Some(value)));
                    }
                    pause(driver, 1)?;
                }
                None
            }
        };
        Ok(stop_crafting(self.settings, self.crafted, stamina))
    }
}

fn deliver_requests(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    settings: HomesteadSettings,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    let mut budget = Budget {
        settings,
        crafted: 0,
        run: RequestLoop::default(),
        may_craft: true,
    };
    while budget.run.next_round() {
        budget.may_craft = !budget.exhausted(driver)?;
        let screen = driver.read()?;
        if !requests_button(&screen)? {
            log(tr!("homestead-no-requests-left").to_owned());
            return Ok(());
        }
        driver.tap(&screen, REQUESTS_ICON)?;
        pause(driver, 2)?;
        match deliver_visit(driver, progress, &mut budget, log)? {
            Fulfillment::Crafted => enter_homestead(driver, log)?,
            Fulfillment::Blocked => {
                if budget.run.blocked() {
                    log(tr!("homestead-blocked").to_owned());
                    driver.back()?;
                    return Ok(());
                }
                enter_homestead(driver, log)?;
            }
            Fulfillment::Stopped => {
                log(tr!("homestead-craft-limit-reached").to_owned());
                driver.back()?;
                return Ok(());
            }
            Fulfillment::Delivered | Fulfillment::Nothing => {
                log(tr!("homestead-no-requests-left").to_owned());
                driver.back()?;
                return Ok(());
            }
        }
    }
    Ok(())
}

/// One visit of the Requests view: delivers best-first until a craft trip
/// leaves the view or nothing is left.
fn deliver_visit(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    budget: &mut Budget,
    log: &mut impl FnMut(String),
) -> Result<Fulfillment, ActionError> {
    let mut exhausted = BTreeSet::new();
    for _ in 0..INNER_ROUNDS {
        let Some(selected) = select_best(driver, &exhausted)? else {
            return Ok(Fulfillment::Nothing);
        };
        match fulfill_selected(driver, progress, budget, log)? {
            Fulfillment::Nothing => {
                exhausted.insert(selected);
            }
            Fulfillment::Delivered => {}
            other => return Ok(other),
        }
    }
    Ok(Fulfillment::Nothing)
}

/// Taps every requester, reads its Wish Points and selects the best one.
fn select_best(
    driver: &Driver<'_>,
    exclude: &BTreeSet<usize>,
) -> Result<Option<usize>, ActionError> {
    let mut points = [None; 4];
    for (index, portrait) in PORTRAITS.iter().enumerate() {
        if exclude.contains(&index) {
            continue;
        }
        let screen = driver.read()?;
        driver.tap(&screen, *portrait)?;
        // The reward panel animates in, so the number can be blank at first.
        for _ in 0..5 {
            if let Some(value) = read_wish_points(&driver.read()?) {
                points[index] = Some(value);
                break;
            }
        }
    }
    let Some(best) = best_request(&points, exclude) else {
        return Ok(None);
    };
    let screen = driver.read()?;
    driver.tap(&screen, PORTRAITS[best])?;
    pause(driver, 2)?;
    Ok(Some(best))
}

fn fulfill_selected(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    budget: &mut Budget,
    log: &mut impl FnMut(String),
) -> Result<Fulfillment, ActionError> {
    let screen = driver.read()?;
    let Some(select) = quick_select(&screen)? else {
        return Ok(Fulfillment::Nothing);
    };
    driver.tap(&screen, select)?;
    pause(driver, 2)?;
    let screen = driver.read()?;
    if let Some(arrow) = missing_material(&screen)? {
        if !budget.may_craft {
            return Ok(Fulfillment::Stopped);
        }
        driver.tap(&screen, arrow)?;
        pause(driver, 2)?;
        return craft_to_max(driver, budget, log);
    }
    if let Some(deliver) = deliver_button(&screen)? {
        driver.tap(&screen, deliver)?;
        pause(driver, 3)?;
        driver.tap(&screen, REWARD_CLOSE)?;
        progress.completed();
        log(tr!("homestead-request-delivered").to_owned());
        wait_long(driver, 15, quick_select)?;
        return Ok(Fulfillment::Delivered);
    }
    Ok(Fulfillment::Nothing)
}

/// On a workshop screen: x10, craft, and follow a missing ingredient.
fn craft_to_max(
    driver: &Driver<'_>,
    budget: &mut Budget,
    log: &mut impl FnMut(String),
) -> Result<Fulfillment, ActionError> {
    let mut blocking: Vec<&str> = ACTION_BUTTONS.to_vec();
    blocking.extend(GRAY_BUTTONS);
    blocking.push(INSUFFICIENT);
    let gray = |index: usize| {
        (ACTION_BUTTONS.len()..ACTION_BUTTONS.len() + GRAY_BUTTONS.len()).contains(&index)
    };
    let insufficient = blocking.len() - 1;
    let (screen, (found, _)) = wait_long(driver, 30, |s| find_any(s, &blocking))?
        .ok_or_else(|| tr!("homestead-crafting-screen-did-not-load").to_owned())?;
    pause(driver, 2)?;
    if found == insufficient {
        return insufficient_popup(driver, &screen);
    }
    if gray(found) {
        missing_ingredient(driver)?;
        return Ok(Fulfillment::Crafted);
    }
    for _ in 0..2 {
        driver.tap(&screen, MULTIPLIER)?;
        pause(driver, 2)?;
    }
    driver.tap(&screen, ACTION)?;
    pause(driver, 5)?;
    let (screen, (found, _)) = wait_long(driver, 30, |s| find_any(s, &blocking))?
        .ok_or_else(|| tr!("homestead-crafting-did-not-finish").to_owned())?;
    if found == insufficient {
        return insufficient_popup(driver, &screen);
    }
    budget.crafted += BATCH_ITEMS;
    log(tr!("homestead-crafted-batch").to_owned());
    if gray(found) && !budget.exhausted(driver)? {
        missing_ingredient(driver)?;
    }
    Ok(Fulfillment::Crafted)
}

/// The "Insufficient resources" modal links to the building that makes the
/// missing material; without a link it can only be closed.
fn insufficient_popup(driver: &Driver<'_>, screen: &Screen) -> Result<Fulfillment, ActionError> {
    let Some(arrow) = missing_material(screen)? else {
        driver.tap(screen, INSUFFICIENT_CLOSE)?;
        pause(driver, 2)?;
        return Ok(Fulfillment::Blocked);
    };
    driver.tap(screen, arrow)?;
    if ingredient_batch(driver)? {
        Ok(Fulfillment::Crafted)
    } else {
        Ok(Fulfillment::Blocked)
    }
}

/// A grey action button: its popup leads to the missing ingredient.
fn missing_ingredient(driver: &Driver<'_>) -> Result<(), ActionError> {
    let screen = driver.read()?;
    driver.tap(&screen, GRAY_ACTION)?;
    pause(driver, 2)?;
    let screen = driver.read()?;
    let Some(arrow) = missing_material(&screen)? else {
        driver.back()?;
        return Ok(());
    };
    driver.tap(&screen, arrow)?;
    ingredient_batch(driver).map(|_| ())
}

/// Smelt, shape or refine a small batch: drag the slider, press the button,
/// close the rewards and go back.
fn ingredient_batch(driver: &Driver<'_>) -> Result<bool, ActionError> {
    let Some((screen, _)) = wait_long(driver, 30, |s| find_any(s, &INGREDIENT_BUTTONS))? else {
        driver.back()?;
        return Ok(false);
    };
    pause(driver, 2)?;
    crate::adb::swipe_game_points(driver.serial, SLIDER.0, SLIDER.1, screen.size, 600)
        .map_err(|error| error.to_string())?;
    pause(driver, 2)?;
    driver.tap(&screen, INGREDIENT_ACTION)?;
    let closed = wait_long(driver, 30, |s| {
        s.template("homestead/ingredient_tap_to_close.png", FULL_X, FULL_Y, 0.6)
    })?;
    let Some((screen, _)) = closed else {
        driver.back()?;
        return Ok(false);
    };
    driver.tap(&screen, TAP_TO_CLOSE)?;
    pause(driver, 2)?;
    driver.back()?;
    pause(driver, 2)?;
    Ok(true)
}

#[cfg(test)]
mod captures {
    use super::*;

    fn load(name: &str) -> Screen {
        super::super::captured_in("ADBHELPER_TEST_HOMESTEAD_CAPTURES", name)
    }

    #[test]
    #[ignore = "needs Windows OCR and private captures"]
    fn captured_homestead_screens() {
        assert!(in_homestead(&load("homestead_overview")).unwrap());
        assert!(requests_button(&load("homestead_overview")).unwrap());
        assert!(read_wish_points(&load("requests")).is_some());
        assert!(quick_select(&load("request_selected")).unwrap().is_some());
        assert!(deliver_button(&load("request_ready")).unwrap().is_some());
        assert!(missing_material(&load("request_missing"))
            .unwrap()
            .is_some());
        assert!(insufficient_resources(&load("insufficient")).unwrap());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wish_points_read_plain_and_grouped_numbers() {
        assert_eq!(parse_wish_points("1200"), Some(1200));
        assert_eq!(parse_wish_points(" 1,200 "), Some(1200));
        assert_eq!(parse_wish_points(""), None);
        assert_eq!(parse_wish_points("12a0"), None);
    }

    #[test]
    fn stamina_reads_the_current_value() {
        assert_eq!(parse_stamina("5230/6000"), Some(5230));
        assert_eq!(parse_stamina("5230"), None);
    }

    #[test]
    fn stamina_counts_only_when_two_reads_agree() {
        assert_eq!(agreed([Some(5230), Some(5230)]), Some(5230));
        assert_eq!(agreed([Some(5230), Some(5280), None, Some(5280)]), None);
        assert_eq!(agreed([Some(5230), Some(5280), Some(5280)]), Some(5280));
    }

    #[test]
    fn the_best_request_has_the_most_wish_points() {
        let none = BTreeSet::new();
        assert_eq!(
            best_request(&[Some(100), Some(300), None, Some(300)], &none),
            Some(1)
        );
        assert_eq!(
            best_request(&[Some(100), Some(300), None, None], &BTreeSet::from([1])),
            Some(0)
        );
        assert_eq!(best_request(&[None; 4], &none), None);
    }

    #[test]
    fn crafting_stops_at_the_limit_or_unclear_stamina() {
        let items = HomesteadSettings::default();
        assert!(!stop_crafting(items, 70, None));
        assert!(stop_crafting(items, 80, None));
        let stamina = HomesteadSettings {
            stop: CraftStop::Stamina,
            ..items
        };
        assert!(!stop_crafting(stamina, 0, Some(4100)));
        assert!(stop_crafting(stamina, 0, Some(4099)));
        assert!(stop_crafting(stamina, 0, None));
    }

    #[test]
    fn two_blocks_or_fifteen_rounds_end_the_requests() {
        let mut run = RequestLoop::default();
        assert!(!run.blocked());
        assert!(run.blocked());
        let mut run = RequestLoop::default();
        assert_eq!((0..20).filter(|_| run.next_round()).count(), 15);
    }
}
