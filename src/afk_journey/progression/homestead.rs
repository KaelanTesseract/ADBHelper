//! Homestead Requests: enters the Homestead, collects the mine, delivers every
//! request best-first and crafts missing materials up to a stop limit.
use super::{common, tr, vision, Driver, Point, Progress, Screen};
use crate::afk_journey::error::ActionError;
use crate::routine::{HomesteadGoal, HomesteadSettings};
use std::collections::BTreeSet;
use std::ops::Range;
use std::time::{Duration, Instant};

/// "Deck Setup (0/6)": process cards set up out of those the recipe needs.
pub(super) fn parse_deck(text: &str) -> Option<(u32, u32)> {
    let text = ocr_digits(text);
    let inner = text.split_once('(')?.1.split_once(')')?.0;
    let (set, needed) = inner.split_once('/')?;
    Some((set.trim().parse().ok()?, needed.trim().parse().ok()?))
}

/// No complete process deck means the item has no recipe yet. An unreadable
/// counter does not count as missing; the grey button path still applies.
pub(super) fn recipe_missing(deck: Option<(u32, u32)>) -> bool {
    deck.is_some_and(|(set, needed)| set < needed)
}

/// Every crafting batch runs at x10 and costs the same Stamina.
const BATCH_STAMINA: u32 = 100;
/// Requests rounds in a row without progress before the action gives up.
const OUTER_ROUNDS: u32 = 15;

/// Wish Points under a requester: digits with optional group separators, or
/// the game's shorthand such as "10K" (one decimal allowed, "1.5K").
pub(super) fn parse_wish_points(text: &str) -> Option<u32> {
    let text = text.trim();
    let (number, factor) = match text.chars().last()?.to_ascii_uppercase() {
        'K' => (&text[..text.len() - 1], 1_000.0),
        'M' => (&text[..text.len() - 1], 1_000_000.0),
        _ => {
            let digits: String = text
                .chars()
                .filter(|c| !matches!(c, ',' | '.' | ' '))
                .collect();
            if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            return digits.parse().ok();
        }
    };
    let number = number.trim();
    if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let value = (value * factor).round();
    (value <= f64::from(u32::MAX)).then_some(value as u32)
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

/// Whether the next crafting batch must not run: it would not fit the
/// Stamina, or the Stamina could not be confirmed.
pub(super) fn stop_crafting(stamina: Option<u32>) -> bool {
    stamina.is_none_or(|value| value < BATCH_STAMINA)
}

/// Whether the run is done for the day: the daily goal is set and the bar
/// shows its check mark, which appears once the last tier is claimed.
pub(super) fn daily_goal_reached(goal: HomesteadGoal, bar_done: bool) -> bool {
    goal == HomesteadGoal::DailyReward && bar_done
}

/// Bounds the Requests rounds without progress; skipped requests keep it
/// from spinning on one that cannot be fulfilled. A crafted batch starts the
/// count again, so a long "use all Stamina" run is not cut short.
#[derive(Debug, Default)]
pub(super) struct RequestLoop {
    rounds: u32,
}

impl RequestLoop {
    /// Starts another Requests round; false once the rounds are used up.
    pub(super) fn next_round(&mut self) -> bool {
        if self.rounds >= OUTER_ROUNDS {
            return false;
        }
        self.rounds += 1;
        true
    }

    /// A round made progress, such as a crafted batch.
    pub(super) fn progressed(&mut self) {
        self.rounds = 0;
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
/// The reward chest at the right end of the Requests bar.
const CHEST: Point = (296, 140);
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
        .join(" ")
}

/// The card font makes OCR read "10K" as "IOK": letters that look like
/// digits become those digits; the K/M suffix stays.
fn ocr_digits(text: &str) -> String {
    let text = text.trim();
    let text = ["1<", "I<", "l<", "|<"]
        .iter()
        .find_map(|k| text.strip_suffix(k))
        .map_or_else(|| text.to_owned(), |number| format!("{number}K"));
    text.chars()
        .map(|c| match c {
            'O' | 'o' => '0',
            'I' | 'l' | '|' => '1',
            'B' => '8',
            other => other,
        })
        .collect()
}

/// Brightness cut-off and crop (top, height) tried for the Wish Points, in
/// order. The card font reads differently with each: "18K" came out as
/// "IBK", and "17K" only with a lower crop.
const WISH_READS: [(u8, u32, u32); 4] = [
    (215, 745, 105),
    (215, 735, 60),
    (230, 745, 105),
    (200, 735, 60),
];

/// The Wish Points of the selected request: the small white number on the
/// left "Basic Rewards" card. Its height differs between requesters, and
/// exactly one line must be read, so two numbers never merge into one.
fn read_wish_points(screen: &Screen) -> Result<Option<u32>, ActionError> {
    for (cut, y, height) in WISH_READS {
        let rect = vision::Rect {
            x: 190,
            y,
            width: 140,
            height,
        };
        if let [line] = white_text_at(screen, rect, cut)?.as_slice() {
            if let Some(points) = parse_wish_points(&ocr_digits(line)) {
                return Ok(Some(points));
            }
        }
    }
    Ok(None)
}

/// What tapping the Requests bar's chest opened.
#[derive(Debug, PartialEq, Eq)]
enum ChestState {
    /// "Rewards Obtained": a reward tier was claimed.
    Rewards,
    /// The "Daily Rewards" overview: nothing was waiting.
    Panel,
    Closed,
}

fn chest_state(screen: &Screen) -> ChestState {
    let text = text_in(screen, FULL_X, 0..1000).to_lowercase();
    // The decorative O of "Obtained" often reads as "@".
    if text.contains("btained") {
        ChestState::Rewards
    } else if text.contains("daily rewards") || text.contains("deliver star") {
        ChestState::Panel
    } else {
        ChestState::Closed
    }
}

/// Taps the chest on the Requests bar and claims whatever is waiting. The
/// chest blinks only while a tier is ready, so it is simply tapped; the
/// overview it opens otherwise closes with a second tap.
fn claim_chest(driver: &Driver<'_>, log: &mut impl FnMut(String)) -> Result<(), ActionError> {
    let screen = driver.read()?;
    driver.tap(&screen, CHEST)?;
    pause(driver, 2)?;
    for _ in 0..3 {
        let screen = driver.read()?;
        match chest_state(&screen) {
            ChestState::Rewards => {
                driver.tap(&screen, REWARD_CLOSE)?;
                log(tr!("homestead-chest-claimed").to_owned());
                pause(driver, 2)?;
            }
            ChestState::Panel => {
                driver.tap(&screen, CHEST)?;
                pause(driver, 2)?;
            }
            ChestState::Closed => return Ok(()),
        }
    }
    Ok(())
}

/// The green check mark that replaces the chest on the Requests bar once
/// every daily tier is claimed. The bar's numbers are not read: OCR drops
/// digits or the slash ("58/70" read as "70" stopped a run early).
fn daily_done(screen: &Screen) -> Result<bool, ActionError> {
    Ok(screen
        .template(
            "homestead/requests_bar_done.png",
            200..400,
            60..220,
            CONFIDENCE,
        )?
        .is_some())
}

/// "Deck Setup (a/b)" above the process cards of a workshop.
fn read_deck(screen: &Screen) -> Option<(u32, u32)> {
    parse_deck(&text_in(screen, 0..700, 1080..1145))
}

/// OCR of white text in `rect`: only near-white strokes are kept, so card
/// art and bright banners behind the game's outlined white numbers and names
/// do not turn into extra letters.
fn white_text(screen: &Screen, rect: vision::Rect) -> Result<Vec<String>, ActionError> {
    white_text_at(screen, rect, 215)
}

/// [`white_text`] with its own brightness cut-off.
fn white_text_at(screen: &Screen, rect: vision::Rect, cut: u8) -> Result<Vec<String>, ActionError> {
    let mut white =
        image::imageops::crop_imm(&screen.gray, rect.x, rect.y, rect.width, rect.height).to_image();
    for pixel in white.pixels_mut() {
        pixel.0[0] = if pixel.0[0] > cut { 0 } else { 255 };
    }
    let lines = crate::afk_journey::daily::crop_lines(
        &white,
        vision::Rect {
            x: 0,
            y: 0,
            width: rect.width,
            height: rect.height,
        },
    )?;
    Ok(lines
        .into_iter()
        .map(|line| line.text.trim().to_owned())
        .collect())
}

/// The name of the item a workshop is set to, such as "Shaved Ice", white in
/// a decorative font.
fn craft_item(screen: &Screen) -> Result<String, ActionError> {
    let rect = vision::Rect {
        x: 450,
        y: 720,
        width: 550,
        height: 100,
    };
    Ok(white_text(screen, rect)?.join(" "))
}

/// The cross of "You have Process Cards available to upgrade. Upgrade now?"
const PROCESS_CARDS_DECLINE: Point = (636, 1272);

/// The prompt to upgrade Process Cards that can open on the way to a
/// workshop.
fn process_cards_prompt(screen: &Screen) -> bool {
    let text = crate::afk_journey::text_match::ascii_key(&text_in(screen, FULL_X, 820..1060));
    text.contains("processcards") && text.contains("upgrade")
}

/// Crops around the Stamina counter, tried in order: on the overview the
/// counter is about 770..950, in a workshop it runs further right before a
/// "+". The OCR is sensitive to the crop edges, so several are tried.
const STAMINA_CROPS: [(u32, u32); 3] = [(770, 180), (760, 200), (760, 300)];

/// The Stamina counter top right of the Homestead overview or a workshop.
/// The full-screen OCR misses it on the dark night sky, so the counter is
/// also read on its own, enlarged.
fn read_stamina(screen: &Screen) -> Option<u32> {
    parse_stamina(&text_in(screen, 760..950, 15..70)).or_else(|| {
        STAMINA_CROPS.iter().find_map(|&(x, width)| {
            let rect = vision::Rect {
                x,
                y: 10,
                width,
                height: 65,
            };
            crate::afk_journey::daily::crop_lines(&screen.gray, rect)
                .ok()?
                .iter()
                .find_map(|line| parse_stamina(&line.text))
        })
    })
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
    let mut looks = 0;
    loop {
        let screen = driver.read()?;
        if let Some(found) = ready(&screen)? {
            return Ok(Some((screen, found)));
        }
        looks += 1;
        if give_up(Instant::now() >= deadline, looks) {
            return Ok(None);
        }
        vision::settle_cancellable(driver.cancelled)?;
    }
}

/// Matching several templates can take longer than the whole wait on a
/// slow machine, so the first look may still show the previous screen.
/// Waiting ends only after the deadline and at least three looks.
pub(super) fn give_up(past_deadline: bool, looks: u32) -> bool {
    past_deadline && looks >= 3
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
    let mut entered = false;
    let result = (|| {
        enter_homestead(driver, log)?;
        entered = true;
        progress.entered();
        collect_mine(driver, log)?;
        deliver_requests(driver, progress, settings, log)
    })();
    // Back to the world in any case, so the next step starts from a known
    // screen. Without the Homestead ever shown, plain navigation does it.
    let back = if entered {
        leave_homestead(driver, log)
    } else {
        common::navigate_to_current_overview(driver.serial, driver.cancelled, log).map(|_| ())
    };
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
    // The mine opened but offers no harvest: it was emptied recently.
    let Some((screen, harvest)) = harvest else {
        log(tr!("homestead-mine-empty").to_owned());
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
    /// The request cannot be fulfilled in this run; the reason is logged.
    Skipped,
    /// The Requests bar reached the daily maximum.
    GoalReached,
    Nothing,
}

/// State of one Homestead Requests run.
struct Budget {
    settings: HomesteadSettings,
    run: RequestLoop,
    /// Set on the Homestead overview before each Requests visit, where the
    /// Stamina counter shows.
    may_craft: bool,
    /// A request needed crafting while crafting was off.
    out_of_stamina: bool,
    /// The last Stamina check could not confirm a value.
    stamina_unreadable: bool,
    /// The Process Cards prompt was reported once this run.
    process_cards_reported: bool,
    /// Requester slots skipped for the rest of the run.
    skipped: BTreeSet<usize>,
}

impl Budget {
    fn new(settings: HomesteadSettings) -> Self {
        Self {
            settings,
            run: RequestLoop::default(),
            may_craft: true,
            out_of_stamina: false,
            stamina_unreadable: false,
            process_cards_reported: false,
            skipped: BTreeSet::new(),
        }
    }

    /// Whether another batch may start in this round.
    fn may_start_batch(&self) -> bool {
        self.may_craft
    }

    /// Whether the next crafting batch must not run, from the Stamina counter
    /// on whatever screen shows it.
    fn exhausted(&mut self, driver: &Driver<'_>) -> Result<bool, ActionError> {
        let mut reads = Vec::new();
        for _ in 0..5 {
            reads.push(read_stamina(&driver.read()?));
            if let Some(value) = agreed(reads.iter().copied()) {
                self.stamina_unreadable = false;
                return Ok(stop_crafting(Some(value)));
            }
            pause(driver, 1)?;
        }
        self.stamina_unreadable = true;
        Ok(stop_crafting(None))
    }
}

fn deliver_requests(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    settings: HomesteadSettings,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    let mut budget = Budget::new(settings);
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
            Fulfillment::Crafted => {
                budget.run.progressed();
                enter_homestead(driver, log)?;
            }
            Fulfillment::Skipped => enter_homestead(driver, log)?,
            Fulfillment::GoalReached => {
                log(tr!("homestead-daily-goal-reached").to_owned());
                driver.back()?;
                return Ok(());
            }
            Fulfillment::Delivered | Fulfillment::Nothing => {
                log(match (budget.out_of_stamina, budget.stamina_unreadable) {
                    (true, true) => tr!("homestead-stamina-unreadable"),
                    (true, false) => tr!("homestead-stamina-used-up"),
                    (false, _) => tr!("homestead-no-requests-left"),
                }
                .to_owned());
                driver.back()?;
                return Ok(());
            }
        }
    }
    log(tr!("homestead-round-limit").to_owned());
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
    let mut exhausted = budget.skipped.clone();
    claim_chest(driver, log)?;
    for _ in 0..INNER_ROUNDS {
        if daily_goal_reached(budget.settings.goal, daily_done(&driver.read()?)?) {
            return Ok(Fulfillment::GoalReached);
        }
        let Some(selected) = select_best(driver, &exhausted)? else {
            return Ok(Fulfillment::Nothing);
        };
        match fulfill_selected(driver, progress, budget, log)? {
            Fulfillment::Nothing => {
                exhausted.insert(selected);
            }
            // A delivery may fill a tier; claiming the last one shows the
            // check mark that ends a daily run.
            Fulfillment::Delivered => claim_chest(driver, log)?,
            Fulfillment::Skipped => {
                budget.skipped.insert(selected);
                return Ok(Fulfillment::Skipped);
            }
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
        // The reward panel animates in and can still show the previous
        // requester's number, so two reads must agree.
        pause(driver, 1)?;
        let mut reads = Vec::new();
        for _ in 0..5 {
            reads.push(read_wish_points(&driver.read()?)?);
            if let Some(value) = agreed(reads.iter().copied()) {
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
        if !budget.may_start_batch() {
            // Skip this request; others may still be deliverable from stock.
            budget.out_of_stamina = true;
            driver.tap(&screen, INSUFFICIENT_CLOSE)?;
            pause(driver, 2)?;
            return Ok(Fulfillment::Nothing);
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
    let Some((_, (found, _))) = wait_long(driver, 30, |s| {
        if process_cards_prompt(s) {
            // Upgrading spends resources, so the prompt is declined and only
            // reported; the workshop opens behind it.
            if !budget.process_cards_reported {
                log(tr!("homestead-process-cards-upgradable").to_owned());
                budget.process_cards_reported = true;
            }
            driver.tap(s, PROCESS_CARDS_DECLINE)?;
            return Ok(None);
        }
        find_any(s, &blocking)
    })?
    else {
        log(tr!("homestead-crafting-screen-did-not-load").to_owned());
        return Ok(Fulfillment::Skipped);
    };
    pause(driver, 2)?;
    // Read again once the screen settled, for the deck and the item name.
    let screen = driver.read()?;
    let item = craft_item(&screen)?;
    if recipe_missing(read_deck(&screen)) {
        log(tr!("homestead-no-recipe", item = item.as_str()));
        return Ok(Fulfillment::Skipped);
    }
    if found == insufficient {
        return insufficient_popup(driver, budget, &screen, &item, log);
    }
    if gray(found) {
        // Nothing made means the material cannot be converted here.
        return Ok(if missing_ingredient(driver)? {
            Fulfillment::Crafted
        } else {
            log(tr!("homestead-material-not-grown", item = item.as_str()));
            Fulfillment::Skipped
        });
    }
    for _ in 0..2 {
        driver.tap(&screen, MULTIPLIER)?;
        pause(driver, 2)?;
    }
    driver.tap(&screen, ACTION)?;
    pause(driver, 5)?;
    let Some((screen, (found, _))) = wait_long(driver, 30, |s| find_any(s, &blocking))? else {
        log(tr!("homestead-crafting-did-not-finish").to_owned());
        return Ok(Fulfillment::Skipped);
    };
    if found == insufficient {
        return insufficient_popup(driver, budget, &screen, &item, log);
    }
    log(tr!("homestead-crafted-batch").to_owned());
    if gray(found) && budget.may_start_batch() && !budget.exhausted(driver)? {
        missing_ingredient(driver)?;
    }
    Ok(Fulfillment::Crafted)
}

/// The "Insufficient resources" modal links to the building that converts
/// the missing material; without a link, or when that building is no
/// converter (a field still to be grown), the request is skipped.
fn insufficient_popup(
    driver: &Driver<'_>,
    budget: &mut Budget,
    screen: &Screen,
    item: &str,
    log: &mut impl FnMut(String),
) -> Result<Fulfillment, ActionError> {
    let Some(arrow) = missing_material(screen)? else {
        driver.tap(screen, INSUFFICIENT_CLOSE)?;
        pause(driver, 2)?;
        log(tr!("homestead-material-not-grown", item = item));
        return Ok(Fulfillment::Skipped);
    };
    if !budget.may_start_batch() {
        driver.tap(screen, INSUFFICIENT_CLOSE)?;
        pause(driver, 2)?;
        budget.out_of_stamina = true;
        return Ok(Fulfillment::Skipped);
    }
    driver.tap(screen, arrow)?;
    if ingredient_batch(driver)? {
        Ok(Fulfillment::Crafted)
    } else {
        log(tr!("homestead-material-not-grown", item = item));
        Ok(Fulfillment::Skipped)
    }
}

/// A grey action button: its popup leads to the missing ingredient. True
/// when an ingredient batch was made.
fn missing_ingredient(driver: &Driver<'_>) -> Result<bool, ActionError> {
    let screen = driver.read()?;
    driver.tap(&screen, GRAY_ACTION)?;
    pause(driver, 2)?;
    let screen = driver.read()?;
    let Some(arrow) = missing_material(&screen)? else {
        return Ok(false);
    };
    driver.tap(&screen, arrow)?;
    ingredient_batch(driver)
}

/// Smelt, shape or refine a small batch: drag the slider, press the button,
/// close the rewards and go back.
fn ingredient_batch(driver: &Driver<'_>) -> Result<bool, ActionError> {
    // A converter loads within seconds; anything else (a field) never shows
    // these buttons.
    let Some((screen, _)) = wait_long(driver, 20, |s| find_any(s, &INGREDIENT_BUTTONS))? else {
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
        let overview = load("homestead_overview");
        let requests = load("requests");
        let ready = load("request_ready");
        let missing = load("request_missing");
        let craft = load("craft_screen");
        let mut failed = Vec::new();
        let mut check = |name: &str, ok: bool| {
            println!("{name}: {ok}");
            if !ok {
                failed.push(name.to_owned());
            }
        };
        check("in_homestead", in_homestead(&overview).unwrap());
        check(
            "not in_homestead on requests",
            !in_homestead(&requests).unwrap(),
        );
        check("requests_button", requests_button(&overview).unwrap());
        check("stamina overview", read_stamina(&overview) == Some(5150));
        check("stamina craft", read_stamina(&craft) == Some(5150));
        check(
            "wish points",
            read_wish_points(&requests).unwrap() == Some(10_000),
        );
        check("quick_select", quick_select(&requests).unwrap().is_some());
        check(
            "no quick_select when ready",
            quick_select(&ready).unwrap().is_none(),
        );
        check("deliver_button", deliver_button(&ready).unwrap().is_some());
        check(
            "no deliver on requests",
            deliver_button(&requests).unwrap().is_none(),
        );
        check(
            "missing_material",
            missing_material(&missing).unwrap().is_some(),
        );
        check(
            "insufficient popup",
            insufficient_resources(&missing).unwrap(),
        );
        check(
            "craft action button",
            find_any(&craft, &ACTION_BUTTONS).unwrap().is_some(),
        );
        check(
            "no gray button on craft",
            find_any(&craft, &GRAY_BUTTONS).unwrap().is_none(),
        );
        for (name, value) in [("wish_12k", 12_000), ("wish_14k", 14_000)] {
            let read = read_wish_points(&load(name)).unwrap();
            check(name, read == Some(value));
        }
        for name in ["popup_crucible", "popup_forge"] {
            let at = missing_material(&load(name)).unwrap();
            check(name, at.is_some());
        }
        let mut buttons: Vec<&str> = ACTION_BUTTONS.to_vec();
        buttons.extend(GRAY_BUTTONS);
        check(
            "mythic make button",
            find_any(&load("mythic_ready"), &buttons)
                .unwrap()
                .map(|f| f.0)
                == Some(0),
        );
        // Only the check mark after the last tier counts; a bar at 70 whose
        // chest still waits, or any lower bar, is not done.
        for name in ["bar_58", "bar_66", "bar_70", "bar_70_glow", "chest_before"] {
            check(name, !daily_done(&load(name)).unwrap());
        }
        check("bar done check", daily_done(&load("bar_done")).unwrap());
        check(
            "bar done in a run",
            daily_done(&load("bar_done_run")).unwrap(),
        );
        // Orange digits on a dark night sky: the full-screen OCR missed them.
        check(
            "stamina on a dark sky",
            read_stamina(&load("stamina_5000")) == Some(5000),
        );
        // In a workshop the counter sits further right, before a "+".
        check(
            "stamina in a workshop",
            read_stamina(&load("stamina_workshop")) == Some(4900),
        );
        // A crop of 740..980 read this one as "4800/5\"".
        check(
            "stamina 4800",
            read_stamina(&load("stamina_4800")) == Some(4800),
        );
        // Below the cap the digits turn white.
        check(
            "stamina below the cap",
            read_stamina(&load("stamina_4900")) == Some(4900),
        );
        check(
            "stamina on a light sky",
            read_stamina(&load("homestead_overview")) == Some(5150),
        );
        check(
            "process cards prompt",
            process_cards_prompt(&load("process_cards")),
        );
        check(
            "no process cards prompt on the workshop",
            !process_cards_prompt(&load("craft_screen")),
        );
        // "18K" read as "IBK"; "17K" read nothing with the first crop.
        check(
            "wish 18k",
            read_wish_points(&load("wish_18k")).unwrap() == Some(18000),
        );
        check(
            "wish 17k",
            read_wish_points(&load("wish_17k")).unwrap() == Some(17000),
        );
        let rewards = load("chest_rewards");
        let panel = load("chest_panel");
        let before = load("chest_before");
        check(
            "chest rewards shown",
            chest_state(&rewards) == ChestState::Rewards,
        );
        check(
            "chest panel shown",
            chest_state(&panel) == ChestState::Panel,
        );
        check("chest closed", chest_state(&before) == ChestState::Closed);
        let no_recipe = load("no_recipe");
        check("deck 0/6", read_deck(&no_recipe) == Some((0, 6)));
        check("deck 7/7", read_deck(&craft) == Some((7, 7)));
        check(
            "item sweetbean candy",
            craft_item(&no_recipe).unwrap() == "Sweetbean Candy",
        );
        check(
            "item shaved ice",
            craft_item(&craft).unwrap() == "Shaved Ice",
        );
        check(
            "kitchen list is a sub-screen",
            !in_homestead(&load("kitchen_list")).unwrap(),
        );
        check(
            "buildings tab",
            find(&load("panel"), "homestead/buildings_tab.png")
                .unwrap()
                .is_some(),
        );
        check(
            "mine card",
            load("buildings_scroll_1")
                .template("homestead/mine_building.png", FULL_X, FULL_Y, 0.75)
                .unwrap()
                .is_some(),
        );
        check(
            "mine go",
            find(&load("mine_selected"), "homestead/mine_go_button.png")
                .unwrap()
                .is_some(),
        );
        let harvest = load("mine_harvest");
        check(
            "harvest all",
            harvest
                .template("homestead/harvest_all.png", 0..540, FULL_Y, 0.7)
                .unwrap()
                .is_some(),
        );
        check("in homestead at the mine", in_homestead(&harvest).unwrap());
        assert!(failed.is_empty(), "failed: {failed:?}");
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
    fn card_ocr_letters_become_digits() {
        assert_eq!(parse_wish_points(&ocr_digits("IOK")), Some(10_000));
        assert_eq!(parse_wish_points(&ocr_digits("l200 ")), Some(1200));
        assert_eq!(parse_wish_points(&ocr_digits("1OaK")), None);
        // The K's bar and arms come out as "1<" in the card font.
        assert_eq!(parse_wish_points(&ocr_digits("121<")), Some(12_000));
        assert_eq!(parse_wish_points(&ocr_digits("141<")), Some(14_000));
        assert_eq!(parse_wish_points(&ocr_digits("12<")), None);
        // The 8 of "18K" comes out as a B.
        assert_eq!(parse_wish_points(&ocr_digits("IBK")), Some(18_000));
    }

    #[test]
    fn wish_points_read_the_k_and_m_shorthand() {
        assert_eq!(parse_wish_points("10K"), Some(10_000));
        assert_eq!(parse_wish_points("1.5k"), Some(1_500));
        assert_eq!(parse_wish_points("2M"), Some(2_000_000));
        assert_eq!(parse_wish_points("K"), None);
        assert_eq!(parse_wish_points("1.2.3K"), None);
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
    fn crafting_stops_when_a_batch_no_longer_fits_the_stamina() {
        assert!(!stop_crafting(Some(100)));
        assert!(stop_crafting(Some(99)));
        assert!(stop_crafting(None));
    }

    #[test]
    fn only_the_daily_goal_stops_on_the_check_mark() {
        let daily = HomesteadGoal::DailyReward;
        assert!(daily_goal_reached(daily, true));
        assert!(!daily_goal_reached(daily, false));
        assert!(!daily_goal_reached(HomesteadGoal::AllStamina, true));
    }

    #[test]
    fn the_deck_setup_counter_tells_whether_a_recipe_is_set() {
        assert_eq!(parse_deck("Deck Setup (0/6)"), Some((0, 6)));
        assert_eq!(parse_deck("DeckSetup(7/7)"), Some((7, 7)));
        assert_eq!(parse_deck("Deck Setup"), None);
        assert!(recipe_missing(Some((0, 6))));
        assert!(recipe_missing(Some((3, 6))));
        assert!(!recipe_missing(Some((7, 7))));
        // An unreadable counter must not block crafting on its own.
        assert!(!recipe_missing(None));
    }

    #[test]
    fn a_wait_looks_three_times_even_when_matching_is_slow() {
        assert!(!give_up(true, 1));
        assert!(!give_up(true, 2));
        assert!(give_up(true, 3));
        assert!(!give_up(false, 10));
    }

    #[test]
    fn no_batch_starts_once_crafting_is_off_for_the_round() {
        let mut budget = Budget::new(HomesteadSettings::default());
        budget.may_craft = false;
        assert!(!budget.may_start_batch());
    }

    #[test]
    fn fifteen_rounds_end_the_requests() {
        let mut run = RequestLoop::default();
        assert_eq!((0..20).filter(|_| run.next_round()).count(), 15);
    }

    #[test]
    fn a_crafted_batch_starts_the_round_count_again() {
        // A long "use all Stamina" run crafted 15 batches and stopped with
        // 2600 Stamina left; only rounds without progress may end it.
        let mut run = RequestLoop::default();
        for _ in 0..40 {
            assert!(run.next_round());
            run.progressed();
        }
        assert_eq!((0..20).filter(|_| run.next_round()).count(), 15);
    }
}
