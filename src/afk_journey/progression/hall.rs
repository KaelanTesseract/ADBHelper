use super::{ocr, tr, Driver, Point, Progress, Screen};
use crate::afk_journey::error::ActionError;
use crate::afk_journey::text_match::ascii_key;
use crate::afk_journey::vision;
use crate::afk_journey::{daily_extras::amount_with_thresholds, BASE_RESOLUTION};
use image::{GrayImage, Luma};

pub(super) const NEXT_HERO: Point = (995, 1090);
/// The arrow on the left edge of the hero profile, mirrored to [`NEXT_HERO`].
const PREVIOUS_HERO: Point = (85, 1090);

fn hall(screen: &Screen) -> bool {
    screen
        .point(70..405, 790..910, "handsofresonance")
        .is_some()
        && screen
            .point(60..415, 1170..1315, "resonanceheroes")
            .is_some()
}

pub(super) fn open_hall(
    driver: &Driver<'_>,
    log: &mut impl FnMut(String),
) -> Result<Screen, ActionError> {
    let screen = driver.read()?;
    if hall(&screen) {
        return Ok(screen);
    }
    driver.overview_tab(620, log)?;
    driver
        .wait_for(hall)?
        .ok_or_else(|| tr!("hall-could-not-verify-the-resonating-hall").into())
}

pub(super) fn hero_profile(screen: &Screen) -> bool {
    // The Skin button shifts Affinity to the left on some hero profiles.
    let affinity = screen
        .line(680..1070, 75..160, |value| value.starts_with("affin"))
        .is_some()
        || matches!(
            screen.template(
                "progression/hero_affinity_icon.png",
                720..945,
                28..115,
                0.88
            ),
            Ok(Some(_))
        );
    affinity
        && (screen
            .line(610..980, 1310..1530, |value| {
                matches!(value, "seasonlevel" | "resonancelevel")
            })
            .is_some()
            || screen
                .line(300..1000, 1720..1850, |value| {
                    matches!(value, "levelup" | "noneedtolevelup")
                })
                .is_some()
            || matches!(
                screen.template("progression/hero_profile_tab.png", 945..1069, 525..678, 0.9),
                Ok(Some(_))
            ))
}

pub(super) fn hero_name(screen: &Screen) -> Option<String> {
    if !hero_profile(screen) {
        return None;
    }
    name_from_header(screen).or_else(|| {
        screen
            .lines
            .iter()
            .filter(|line| {
                let (x, y) = line.center();
                (115..630).contains(&x)
                    && (60..154).contains(&y)
                    && line.height > 36.0
                    && line.text.chars().any(char::is_alphabetic)
            })
            .max_by(|a, b| a.height.total_cmp(&b.height))
            .map(|line| ascii_key(&line.text))
            .filter(|name| name.len() >= 2)
    })
}

fn name_from_header(screen: &Screen) -> Option<String> {
    // Pale backdrops such as Lily May's require a higher threshold.
    [210, 197]
        .into_iter()
        .find_map(|threshold| header_name(screen, threshold))
}

/// The stylized name in the isolated header, read with letters at least
/// `threshold` bright. The isolated header avoids split or missing names
/// during hero transitions.
fn header_name(screen: &Screen, threshold: u8) -> Option<String> {
    let name = image::imageops::crop_imm(&screen.gray, 112, 52, 613, 99).to_image();
    let mut patch = GrayImage::from_pixel(name.width() + 32, name.height() + 32, Luma([255]));
    for (x, y, pixel) in name.enumerate_pixels() {
        if pixel.0[0] >= threshold {
            patch.put_pixel(x + 16, y + 16, Luma([0]));
        }
    }
    let patch = image::imageops::resize(
        &patch,
        patch.width() * 3,
        patch.height() * 3,
        image::imageops::FilterType::CatmullRom,
    );
    let lines = ocr::recognize(&patch).ok()?;
    lines
        .iter()
        .filter(|line| line.height >= 108.0 && line.text.chars().any(char::is_alphabetic))
        .max_by(|a, b| a.height.total_cmp(&b.height))
        .map(|line| ascii_key(&line.text))
        .filter(|name| name.len() >= 2)
}

/// Every reading of the profile's stylized name: the header at several
/// brightness thresholds and the line on the whole screen. The OCR misreads
/// the lettering differently at each, so the hero is looked up with all.
pub(super) fn name_reads(screen: &Screen) -> Vec<String> {
    if !hero_profile(screen) {
        return Vec::new();
    }
    let mut reads: Vec<String> = [210, 197, 225, 185]
        .into_iter()
        .filter_map(|threshold| header_name(screen, threshold))
        .collect();
    reads.extend(hero_name(screen));
    reads.sort();
    reads.dedup();
    reads
}

/// The hero's title in plain letters above its name ("Misty Scorpion" over
/// Phraesto), as a name key. Every hero has its own.
pub(super) fn hero_epithet(screen: &Screen) -> Option<String> {
    screen.lines.iter().find_map(|line| {
        // Some profiles sit a little higher ("Celestial of Dreams" at y 3).
        if !(140.0..600.0).contains(&line.x)
            || !(0.0..50.0).contains(&line.y)
            || !(16.0..45.0).contains(&line.height)
        {
            return None;
        }
        let title = ascii_key(&line.text);
        (title.len() >= 5
            && title
                .bytes()
                .all(|character| character.is_ascii_alphabetic()))
        .then_some(title)
    })
}

/// The header with title, name and badges, kept for heroes the scan could
/// not name so the user can recognize them.
pub(super) fn header_picture(screen: &Screen) -> image::RgbImage {
    image::imageops::crop_imm(&screen.color, 20, 0, 720, 250).to_image()
}

fn model_view(screen: &Screen) -> bool {
    screen
        .line(245..915, 1740..1870, |value| {
            value.contains("fingertorotate") || value.contains("fingerstozoom")
        })
        .is_some()
        || matches!(
            screen.template("progression/hero_model_eye.png", 968..1060, 38..101, 0.9),
            Ok(Some(_))
        )
}

/// What the Affinity walk sees while it waits for a hero profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AffinityScreen {
    Profile,
    /// The full-screen 3D model viewer ("Use one finger to rotate and two
    /// fingers to zoom.") that a tap on the hero opens.
    ModelView,
    Other,
}

fn affinity_screen(screen: &Screen) -> AffinityScreen {
    // The viewer comes first: while it is open, nothing on the profile works.
    if model_view(screen) {
        AffinityScreen::ModelView
    } else if hero_profile(screen) {
        AffinityScreen::Profile
    } else {
        AffinityScreen::Other
    }
}

/// How often "next hero" is tried again after it opened the model viewer.
const NEXT_HERO_RETRIES: u32 = 1;

/// A tap meant for the next-hero arrow can reach the hero model instead, for
/// example while the profile is still sliding in. That opens the 3D viewer.
/// Only then is Back pressed and the hero tried again, once; on any other
/// screen the step ends with its error.
fn retry_next_hero(seen: AffinityScreen, retries: u32) -> bool {
    seen == AffinityScreen::ModelView && retries < NEXT_HERO_RETRIES
}

/// Closes the 3D model viewer with its back button, or Android Back if the
/// button is not found. Does nothing on any other screen.
fn leave_model_view(driver: &Driver<'_>, screen: &Screen) -> Result<bool, ActionError> {
    if affinity_screen(screen) != AffinityScreen::ModelView {
        return Ok(false);
    }
    match screen.template("back.png", 20..190, 1720..1880, 0.88)? {
        Some(back) => driver.tap(screen, back)?,
        None => driver.back()?,
    }
    Ok(true)
}

#[derive(Clone)]
pub(super) struct HeroNameplate {
    outline: Vec<u8>,
    title: Option<String>,
}

impl HeroNameplate {
    pub(super) fn read(screen: &Screen) -> Option<Self> {
        if !hero_profile(screen) {
            return None;
        }
        // Compare the outline of the rendered name across frames. Local contrast
        // removes the changing background behind the pale lettering.
        let mut outline = Vec::new();
        let gray = &screen.gray;
        for y in (61..162).step_by(2) {
            for x in (130..725).step_by(2) {
                let light = gray.get_pixel(x, y).0[0];
                let dark = [x - 4, x, x + 4]
                    .into_iter()
                    .flat_map(|px| [y - 4, y, y + 4].map(|py| gray.get_pixel(px, py).0[0]))
                    .min()
                    .unwrap_or(light);
                outline.push(u8::from(light >= 180 && light - dark >= 24));
            }
        }
        let title = hero_epithet(screen);
        (outline
            .iter()
            .map(|&pixel| usize::from(pixel))
            .sum::<usize>()
            >= 150)
            .then_some(Self { outline, title })
    }

    pub(super) fn matches(&self, other: &Self) -> bool {
        let (shared, total) = self.outline.iter().zip(&other.outline).fold(
            (0_u32, 0_u32),
            |(shared, total), (&left, &right)| {
                (
                    shared + u32::from(left & right),
                    total + u32::from(left | right),
                )
            },
        );
        // A matching title corroborates the lettering when animated effects
        // obscure part of the name or make the background brighter.
        let minimum = if self.title.is_some() && self.title == other.title {
            45
        } else {
            72
        };
        shared * 100 >= total * minimum
    }
}

fn interact_for_affinity(
    driver: &Driver<'_>,
    detail: &Screen,
    hero: &HeroNameplate,
    attempted: &mut Vec<HeroNameplate>,
) -> Result<Screen, ActionError> {
    let center = (BASE_RESOLUTION.0 / 2, BASE_RESOLUTION.1 / 2);
    let interaction_error = || tr!("hall-the-hero-interaction-view-could-not").to_owned();
    driver.tap(detail, center)?;
    let model = driver.wait_for(model_view)?.ok_or_else(interaction_error)?;
    // Reserve the second click before sending input so recovery cannot repeat
    // it if the game disconnects before we see the result.
    vision::ensure_not_cancelled(driver.cancelled)?;
    attempted.push(hero.clone());
    driver.tap(&model, center)?;
    let current = driver
        .wait_for(|screen| model_view(screen) || hero_profile(screen))?
        .ok_or_else(interaction_error)?;
    if !model_view(&current) {
        return Ok(current);
    }
    leave_model_view(driver, &current)?;
    // Back closes the verified model view and returns to the underlying profile.
    // Its controls are sufficient to confirm this transition during animations.
    driver
        .wait_for(hero_profile)?
        .ok_or_else(|| tr!("hall-the-hero-details-could-not-be").to_owned())
        .map_err(ActionError::from)
}

pub(super) fn open_first_hero(
    driver: &Driver<'_>,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    let screen = open_hall(driver, log)?;
    driver.tap(&screen, (130, 1040))
}

pub(super) fn first_hero(
    driver: &Driver<'_>,
    log: &mut impl FnMut(String),
) -> Result<Screen, ActionError> {
    open_first_hero(driver, log)?;
    wait_for_hero(driver, None)?.ok_or_else(|| tr!("hall-could-not-verify-the-first-hero").into())
}

fn next_hero(driver: &Driver<'_>, detail: &Screen, hero: &str) -> Result<Screen, ActionError> {
    driver.tap(detail, NEXT_HERO)?;
    wait_for_hero(driver, Some(hero))?
        .ok_or_else(|| tr!("hall-could-not-verify-the-next-hero").into())
}

fn wait_for_hero(
    driver: &Driver<'_>,
    previous: Option<&str>,
) -> Result<Option<Screen>, ActionError> {
    let mut observed = None;
    driver.wait_for(|frame| {
        let name = hero_name(frame).filter(|name| Some(name.as_str()) != previous);
        let stable = name.is_some() && name == observed;
        observed = name;
        stable
    })
}

pub(super) fn wait_for_affinity_profile(
    driver: &Driver<'_>,
    previous: Option<&HeroNameplate>,
) -> Result<(Screen, HeroNameplate), ActionError> {
    let mut observed: Option<HeroNameplate> = None;
    let screen = driver.wait_for(|frame| {
        let name = HeroNameplate::read(frame)
            .filter(|name| !previous.is_some_and(|previous| previous.matches(name)));
        let stable = name
            .as_ref()
            .zip(observed.as_ref())
            .is_some_and(|(name, last)| name.matches(last));
        observed = name;
        stable
    })?;
    screen
        .zip(observed)
        .ok_or_else(|| tr!("hall-could-not-verify-the-hero-profile").to_owned())
        .map_err(ActionError::from)
}

pub(super) fn affinity(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    open_first_hero(driver, log)?;
    let (detail, hero) = wait_for_affinity_profile(driver, None)?;
    collect_affinity_profiles(driver, progress, log, detail, hero)
}

/// Which way the Affinity walk moves through the hero list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Walk {
    /// From the first hero with the next-hero arrow, the normal way.
    Forward,
    /// From the first hero with the previous-hero arrow, after the next-hero
    /// arrow stopped working. The list wraps around, so this reaches every
    /// hero the forward walk did not, from the end of the list backward.
    Backward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkStep {
    Visit,
    Finished,
    /// A visited hero that cannot be the end of the list.
    Lost,
}

/// Decides what to do with the hero that is shown now.
fn walk_step(walk: Walk, visited: bool, first: bool) -> WalkStep {
    match (walk, visited, first) {
        (_, false, _) => WalkStep::Visit,
        (Walk::Forward, true, true) | (Walk::Backward, true, _) => WalkStep::Finished,
        (Walk::Forward, true, false) => WalkStep::Lost,
    }
}

impl Walk {
    fn arrow(self) -> Point {
        match self {
            Self::Forward => NEXT_HERO,
            Self::Backward => PREVIOUS_HERO,
        }
    }

    /// Chippy stands at the end of the list.
    fn ends_at_chippy(self) -> bool {
        self == Self::Forward
    }

    /// The way to go on after the arrow did not lead to another hero, even
    /// after the retry in [`next_affinity_hero`]. Only a hero profile that
    /// could not be verified falls back; Stop, a crash or a lost connection
    /// are left to the run and its recovery.
    fn after_arrow_failure(self, error: &ActionError) -> Option<Self> {
        let screen_problem = matches!(error, ActionError::Message(_)) && !error.is_transport();
        (self == Self::Forward && screen_problem).then_some(Self::Backward)
    }
}

fn collect_affinity_profiles(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    log: &mut impl FnMut(String),
    mut detail: Screen,
    mut hero: HeroNameplate,
) -> Result<(), ActionError> {
    progress.entered();
    let first = hero.clone();
    let mut visited: Vec<HeroNameplate> = Vec::new();
    let mut walk = Walk::Forward;
    for _ in 0..175 {
        let seen = visited.iter().any(|visited| visited.matches(&hero));
        match walk_step(walk, seen, first.matches(&hero)) {
            WalkStep::Visit => {}
            WalkStep::Finished => return Ok(()),
            WalkStep::Lost => break,
        }
        visited.push(hero.clone());
        if !progress
            .state
            .affinity_attempted
            .iter()
            .any(|attempted| attempted.matches(&hero))
        {
            detail = interact_for_affinity(
                driver,
                &detail,
                &hero,
                &mut progress.state.affinity_attempted,
            )?;
            progress.completed();
        }
        if walk.ends_at_chippy()
            && detail
                .template("dailies/resonating_hall/chippy.png", 15..590, 20..330, 0.88)?
                .is_some()
        {
            return Ok(());
        }
        let previous = HeroNameplate::read(&detail).unwrap_or(hero);
        (detail, hero) = match next_affinity_hero(driver, detail, &previous, walk.arrow()) {
            Ok(found) => found,
            Err(error) => {
                let Some(next) = walk.after_arrow_failure(&error) else {
                    return Err(error);
                };
                log(tr!(
                    "hall-affinity-continues-from-the-list",
                    error = error.to_string()
                ));
                walk = next;
                // Without the hero list there is no way on; the step ends here.
                let (start, start_hero) = reopen_first_hero(driver, log)?;
                next_affinity_hero(driver, start, &start_hero, walk.arrow())?
            }
        };
    }
    Err(tr!("hall-the-hero-list-did-not-reach").into())
}

/// Leaves the model viewer or hero profile for the Resonating Hall's hero
/// list and opens its first hero again.
fn reopen_first_hero(
    driver: &Driver<'_>,
    log: &mut impl FnMut(String),
) -> Result<(Screen, HeroNameplate), ActionError> {
    let screen = driver.read()?;
    let screen = if leave_model_view(driver, &screen)? {
        driver.read()?
    } else {
        screen
    };
    if hero_profile(&screen) {
        // Back on a profile returns to the list; `open_hall` finds the way
        // from wherever the game is otherwise.
        driver.back()?;
    }
    open_first_hero(driver, log)?;
    wait_for_affinity_profile(driver, None)
}

/// Taps a hero arrow (`arrow`, next or previous) and waits for the following
/// profile. If the tap opened the 3D model viewer instead, it is closed with
/// Back and the arrow is tried once more.
fn next_affinity_hero(
    driver: &Driver<'_>,
    mut detail: Screen,
    previous: &HeroNameplate,
    arrow: Point,
) -> Result<(Screen, HeroNameplate), ActionError> {
    let mut retries = 0;
    loop {
        driver.tap(&detail, arrow)?;
        let error = match wait_for_affinity_profile(driver, Some(previous)) {
            Ok(found) => return Ok(found),
            Err(error) => error,
        };
        let screen = driver.read()?;
        if !retry_next_hero(affinity_screen(&screen), retries)
            || !leave_model_view(driver, &screen)?
        {
            return Err(error);
        }
        retries += 1;
        let (profile, hero) = wait_for_affinity_profile(driver, None)?;
        // The arrow may have worked before the viewer opened on the new hero.
        if !previous.matches(&hero) {
            return Ok((profile, hero));
        }
        detail = profile;
    }
}

fn level_up_hall(screen: &Screen) -> bool {
    // OCR can omit the roster heading even when the hall is visible.
    hall(screen)
        || (screen
            .point(70..405, 790..910, "handsofresonance")
            .is_some()
            && screen
                .line(280..810, 605..675, |label| label.contains("resonancelevel"))
                .is_some())
}

fn resonance_level(screen: &Screen) -> Result<Option<u32>, ActionError> {
    if !level_up_hall(screen) {
        return Ok(None);
    }
    amount_with_thresholds(
        &screen.gray,
        vision::Rect {
            x: 690,
            y: 619,
            width: 69,
            height: 42,
        },
        &[180, 200, 190],
        4,
    )
}

fn ready_level_control(driver: &Driver<'_>) -> Result<Option<(Screen, Point, u32)>, ActionError> {
    let mut absent = 0;
    for _ in 0..8 {
        let screen = driver.read()?;
        if level_up_hall(&screen) {
            match screen.template(
                "resonating_hall/level_up_all.png",
                400..690,
                1490..1750,
                0.95,
            )? {
                Some(button) => {
                    absent = 0;
                    if let Some(level) = resonance_level(&screen)? {
                        return Ok(Some((screen, button, level)));
                    }
                }
                None => {
                    absent += 1;
                    if absent >= 3 {
                        return Ok(None);
                    }
                }
            }
        } else {
            absent = 0;
        }
        vision::settle_cancellable(driver.cancelled)?;
    }
    Err(tr!("hall-the-current-resonance-level-could-not").into())
}

pub(super) fn level_up(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    open_hall(driver, log)?;
    progress.entered();
    while progress.count() < 30 {
        let Some((screen, button, before)) = ready_level_control(driver)? else {
            return Ok(());
        };
        progress.state.pending = Some(progress.mode);
        driver.tap(&screen, button)?;
        let mut unchanged = None;
        for _ in 0..8 {
            let screen = driver.read()?;
            if let Some(after) = resonance_level(&screen)? {
                if after == before + 1 {
                    progress.completed();
                    break;
                }
                if after == before && unchanged == Some(before) {
                    progress.state.pending = None;
                    return Ok(());
                }
                unchanged = Some(after);
            }
            vision::settle_cancellable(driver.cancelled)?;
        }
        if progress.state.pending.is_some() {
            return Err(tr!("hall-the-new-resonance-level-could-not").into());
        }
    }
    Ok(())
}

pub(super) const CLASSES: [(&str, Point); 6] = [
    ("support", (272, 980)),
    ("mage", (297, 1190)),
    ("warrior", (323, 1400)),
    ("rogue", (815, 980)),
    ("marksman", (770, 1200)),
    ("tank", (756, 1408)),
];

pub(super) fn equipment_class_button(screen: &Screen, class: &str, (x, y): Point) -> Option<Point> {
    screen
        .template(
            &format!("equipment/{class}.png"),
            x - 105..x + 105,
            y - 115..y + 115,
            0.86,
        )
        .ok()
        .flatten()
}

pub(super) fn equipment_overview(screen: &Screen) -> bool {
    let icons = CLASSES
        .iter()
        .filter(|(class, center)| equipment_class_button(screen, class, *center).is_some())
        .count();
    icons == CLASSES.len()
        || (icons >= 4
            && screen
                .line(240..830, 1540..1855, |value| {
                    value.contains("averageresonancelevel")
                })
                .is_some())
}

pub(super) fn equipment_class(screen: &Screen, class: &str) -> bool {
    let class_heading = format!("{class}equipment");
    if screen
        .line(105..650, 1130..1280, |value| {
            value.starts_with(&class_heading)
        })
        .is_some()
        && screen
            .line(105..1005, 1130..1280, |value| {
                value.contains("forginglevel")
            })
            .is_some()
    {
        return true;
    }

    // The full-frame OCR can drop the entire equipment panel heading.
    // Read that row at double size, excluding the title art and item grid.
    let heading = image::imageops::crop_imm(&screen.gray, 28, 1157, 1012, 88).to_image();
    let heading = image::imageops::resize(
        &heading,
        heading.width() * 2,
        heading.height() * 2,
        image::imageops::FilterType::CatmullRom,
    );
    let Ok(lines) = ocr::recognize(&heading) else {
        return false;
    };
    let labels: Vec<_> = lines.iter().map(|line| ascii_key(&line.text)).collect();
    labels.iter().any(|label| label.starts_with(&class_heading))
        && labels.iter().any(|label| label.contains("forginglevel"))
}

fn equipment_exhausted(screen: &Screen) -> bool {
    screen
        .line(180..900, 1460..1700, |value| {
            value.contains("noavailableequipment") || value.contains("noequipmenttoreplace")
        })
        .is_some()
}

/// Opens the Equipment overview with its six class icons from anywhere.
pub(super) fn open_equipment(
    driver: &Driver<'_>,
    log: &mut impl FnMut(String),
) -> Result<Screen, ActionError> {
    let hall = open_hall(driver, log)?;
    let entry = hall
        .template("resonating_hall/equipment.png", 670..1070, 1530..1765, 0.84)?
        .ok_or_else(|| tr!("hall-could-not-locate-equipment").to_owned())?;
    driver.tap(&hall, entry)?;
    let mut screen = driver.read()?;
    for _ in 0..8 {
        if let Some(close) = screen.receipt_close() {
            driver.tap(&screen, close)?;
        } else if let Some(open) =
            screen.template("equipment/open_all.png", 220..850, 750..1536, 0.9)?
        {
            driver.tap(&screen, open)?;
        } else if equipment_overview(&screen) {
            break;
        }
        vision::settle_cancellable(driver.cancelled)?;
        screen = driver.read()?;
    }
    if !equipment_overview(&screen) {
        return Err(tr!("hall-could-not-verify-the-equipment-overview").into());
    }
    Ok(screen)
}

pub(super) fn equipment(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    let mut screen = open_equipment(driver, log)?;
    progress.entered();
    for (class, center) in CLASSES {
        let point = equipment_class_button(&screen, class, center)
            .ok_or_else(|| tr!("hall-could-not-locate-the-equipment-icon", class = class))?;
        driver.tap(&screen, point)?;
        let detail = driver
            .wait_for(|frame| equipment_class(frame, class))?
            .ok_or_else(|| tr!("hall-the-equipment-class-could-not-be").to_owned())?;
        if let Some(button) =
            detail.template("equipment/quick_equip.png", 140..950, 1390..1740, 0.9)?
        {
            driver.tap(&detail, button)?;
            driver
                .wait_for(|frame| equipment_class(frame, class) && equipment_exhausted(frame))?
                .ok_or_else(|| tr!("hall-quick-equip-could-not-be-confirmed").to_owned())?;
            progress.completed();
        }
        driver.back()?;
        screen = driver
            .wait_for(equipment_overview)?
            .ok_or_else(|| tr!("hall-could-not-return-to-the-equipment").to_owned())?;
    }
    Ok(())
}

fn swap_action(screen: &Screen) -> Result<Option<Point>, ActionError> {
    for path in [
        "resonating_hall/hero_action.png",
        "resonating_hall/action.png",
    ] {
        if let Some(point) = screen.template(path, 150..1050, 1710..1920, 0.88)? {
            return Ok(Some(point));
        }
    }
    Ok(None)
}

fn mentions(screen: &Screen, hero: &str, y: std::ops::Range<u32>) -> bool {
    screen
        .line(60..1035, y, |value| value.contains(hero))
        .is_some()
}

fn find_hero(
    driver: &Driver<'_>,
    target: &str,
    log: &mut impl FnMut(String),
) -> Result<Option<Screen>, ActionError> {
    let mut detail = first_hero(driver, log)?;
    let mut visited = std::collections::BTreeSet::new();
    for _ in 0..175 {
        let name = hero_name(&detail).expect("verified hero");
        if name == target {
            return Ok(Some(detail));
        }
        if !visited.insert(name.clone()) || name == "chippy" {
            return Ok(None);
        }
        detail = next_hero(driver, &detail, &name)?;
    }
    Err(tr!("hall-the-hero-list-did-not-reach").into())
}

fn exclusive_equipment(screen: &Screen, hero: &str) -> bool {
    screen.point(90..435, 1320..1420, "basicstats").is_some() && mentions(screen, hero, 1030..1240)
}

fn swap_button(screen: &Screen) -> Option<Point> {
    screen
        .line(190..1030, 1380..1900, |value| {
            matches!(
                value,
                "swap" | "essenceswap" | "swapessence" | "exchangeessence"
            )
        })
        .map(|line| line.center())
}

fn swap_confirm(screen: &Screen) -> Option<Point> {
    screen.line(160..960, 450..1510, |value| {
        value.contains("temporalessence")
    })?;
    screen.line(160..960, 420..1510, |value| {
        value.contains("swap") || value.contains("exchange")
    })?;
    screen.point(500..960, 1060..1850, "confirm")
}

#[cfg(test)]
pub(super) fn preview(
    driver: &Driver<'_>,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    open_hall(driver, log)?;
    let (_, _, level) = ready_level_control(driver)?.expect("available Level Up All");
    println!("Resonating Hall and Level Up All: {level}");
    let detail = first_hero(driver, log)?;
    let name = hero_name(&detail).expect("verified hero");
    let next = next_hero(driver, &detail, &name)?;
    println!("Hero details: {name}, next {:?}", hero_name(&next));
    let hero = hero_name(&next).expect("verified hero");
    driver.tap(&next, (105, 1600))?;
    assert!(driver
        .wait_for(|frame| exclusive_equipment(frame, &hero))?
        .is_some());
    let hall = open_hall(driver, log)?;
    let entry = hall
        .template("resonating_hall/equipment.png", 670..1070, 1530..1765, 0.84)?
        .expect("equipment entry");
    driver.tap(&hall, entry)?;
    let screen = driver
        .wait_for(equipment_overview)?
        .expect("equipment overview");
    driver.tap(&screen, CLASSES[0].1)?;
    assert!(driver
        .wait_for(|frame| equipment_class(frame, CLASSES[0].0))?
        .is_some());
    println!("Equipment class preview verified");
    Ok(())
}

pub(super) fn swap(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    log: &mut impl FnMut(String),
) -> Result<(), ActionError> {
    progress.entered();
    while let Some(hero) = progress.state.purchased_essences.first().cloned() {
        let Some(detail) = find_hero(driver, &hero, log)? else {
            progress.state.purchased_essences.remove(0);
            continue;
        };
        driver.tap(&detail, (105, 1600))?;
        let mut screen = driver
            .wait_for(|frame| exclusive_equipment(frame, &hero))?
            .ok_or_else(|| tr!("hall-the-hero-s-exclusive-equipment-could").to_owned())?;
        if swap_button(&screen).is_none() {
            let Some(action) = swap_action(&screen)? else {
                progress.state.purchased_essences.remove(0);
                continue;
            };
            driver.tap(&screen, action)?;
            screen = driver.read()?;
        }
        if swap_confirm(&screen).is_none() {
            if let Some(button) = swap_button(&screen).or(swap_action(&screen)?) {
                driver.tap(&screen, button)?;
            } else {
                progress.state.purchased_essences.remove(0);
                continue;
            }
        }
        let dialog = driver
            .wait_for(|frame| swap_confirm(frame).is_some())?
            .ok_or_else(|| tr!("hall-the-essence-swap-confirmation-could-not").to_owned())?;
        progress.state.pending = Some(progress.mode);
        driver.tap(&dialog, swap_confirm(&dialog).expect("verified swap"))?;
        let result = driver
            .wait_for(|frame| frame.receipt_close().is_some())?
            .ok_or_else(|| tr!("hall-the-essence-swap-result-could-not").to_owned())?;
        progress.state.purchased_essences.remove(0);
        progress.completed();
        driver.tap(&result, result.receipt_close().expect("verified receipt"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::captured;
    use super::*;

    fn text_screen(lines: &[(&str, f32, f32)]) -> Screen {
        Screen {
            gray: GrayImage::from_pixel(BASE_RESOLUTION.0, BASE_RESOLUTION.1, Luma([0])),
            color: image::RgbImage::new(BASE_RESOLUTION.0, BASE_RESOLUTION.1),
            lines: lines
                .iter()
                .map(|&(text, x, y)| ocr::TextLine {
                    text: text.into(),
                    x,
                    y,
                    width: 400.0,
                    height: 40.0,
                })
                .collect(),
            size: BASE_RESOLUTION,
        }
    }

    #[test]
    fn the_3d_model_viewer_is_told_apart_from_the_hero_profile() {
        let viewer = text_screen(&[
            ("Use one finger to rotate and two", 280.0, 1760.0),
            ("fingers to zoom.", 380.0, 1810.0),
        ]);
        assert_eq!(affinity_screen(&viewer), AffinityScreen::ModelView);
        let profile = text_screen(&[
            ("Affinity", 700.0, 90.0),
            ("Season Level", 600.0, 1410.0),
            ("Level Up", 450.0, 1750.0),
        ]);
        assert_eq!(affinity_screen(&profile), AffinityScreen::Profile);
        // The caption wins: the viewer is left with Back before anything else.
        let both = text_screen(&[
            ("Affinity", 700.0, 90.0),
            ("Season Level", 600.0, 1410.0),
            ("Use one finger to rotate and two", 280.0, 1760.0),
        ]);
        assert_eq!(affinity_screen(&both), AffinityScreen::ModelView);
        assert_eq!(affinity_screen(&text_screen(&[])), AffinityScreen::Other);
    }

    #[test]
    fn a_missing_next_hero_is_retried_once_and_only_from_the_viewer() {
        assert!(retry_next_hero(AffinityScreen::ModelView, 0));
        assert!(!retry_next_hero(
            AffinityScreen::ModelView,
            NEXT_HERO_RETRIES
        ));
        // An unknown screen is not guessed at; the step ends with its error.
        assert!(!retry_next_hero(AffinityScreen::Other, 0));
        assert!(!retry_next_hero(AffinityScreen::Profile, 0));
    }

    #[test]
    fn the_affinity_walk_ends_where_it_meets_heroes_it_already_visited() {
        use WalkStep::{Finished, Lost, Visit};
        // Forward: only the return to the first hero is the normal end.
        assert_eq!(walk_step(Walk::Forward, false, false), Visit);
        assert_eq!(walk_step(Walk::Forward, true, true), Finished);
        assert_eq!(walk_step(Walk::Forward, true, false), Lost);
        // Backward from the first hero: the first visited hero is where the
        // forward walk stopped, so every hero in between has been seen.
        assert_eq!(walk_step(Walk::Backward, false, false), Visit);
        assert_eq!(walk_step(Walk::Backward, true, false), Finished);
        assert_eq!(walk_step(Walk::Backward, true, true), Finished);
        // Chippy closes the list only on the way forward; walking backward it
        // is simply the last hero and the walk goes on.
        assert!(Walk::Forward.ends_at_chippy());
        assert!(!Walk::Backward.ends_at_chippy());
        assert_eq!(Walk::Forward.arrow(), NEXT_HERO);
        assert_eq!(Walk::Backward.arrow(), PREVIOUS_HERO);
    }

    #[test]
    fn a_broken_next_arrow_falls_back_to_the_list_once() {
        let profile = ActionError::from(tr!("hall-could-not-verify-the-hero-profile").to_owned());
        assert_eq!(
            Walk::Forward.after_arrow_failure(&profile),
            Some(Walk::Backward)
        );
        // The way back is the fallback already: a second broken arrow ends the step.
        assert_eq!(Walk::Backward.after_arrow_failure(&profile), None);
        // Stop, a crash and a lost connection belong to the run and its recovery.
        for error in [
            ActionError::Cancelled,
            ActionError::GameCrashed,
            ActionError::Unrecoverable("adb".into()),
            ActionError::from("ADB command failed: error: device offline"),
        ] {
            assert_eq!(Walk::Forward.after_arrow_failure(&error), None, "{error:?}");
        }
    }

    #[test]
    #[ignore = "requires Windows OCR and AFK Journey captures"]
    fn captured_affinity_fallback_stops() {
        // The fallback leaves a profile for the list and starts again there.
        assert!(hall(&captured("hall")));
        assert_eq!(
            affinity_screen(&captured("affinity_roster_99_failure")),
            AffinityScreen::Profile
        );
        assert!(!hall(&captured("affinity_roster_99_failure")));
    }

    #[test]
    #[ignore = "checks the highlighted Season Equipment tiles in emulator captures"]
    fn captured_highlighted_equipment_overview() {
        let mut overview = captured("equipment_new_reported");
        assert!(equipment_overview(&overview));
        overview.lines.clear();
        assert!(equipment_overview(&overview));
        for (class, center) in CLASSES {
            assert!(
                equipment_class_button(&overview, class, center).is_some(),
                "{class}"
            );
        }
        let support = captured("equipment_new_support");
        assert!(!equipment_overview(&support));
        assert!(equipment_class(&support, "support"));
        assert!(!equipment_exhausted(&support));
        let replaced = captured("equipment_after_quick_equip");
        assert!(equipment_class(&replaced, "support"));
        assert!(equipment_exhausted(&replaced));
        assert!(equipment_exhausted(&captured("equip_class")));
        let marksman = captured("equipment_current_class_failure");
        assert!(equipment_class(&marksman, "marksman"));
        assert!(!equipment_class(&marksman, "mage"));
        assert!(marksman
            .template("equipment/quick_equip.png", 140..950, 1390..1740, 0.9)
            .unwrap()
            .is_some());
        for class in ["tank", "rogue", "warrior", "mage", "support"] {
            let detail = captured(&format!("equipment_detail_{class}"));
            assert!(equipment_class(&detail, class), "{class}");
        }
        let mut warrior = captured("equipment_warrior_latest");
        warrior.lines.clear();
        assert!(equipment_class(&warrior, "warrior"));
        assert!(!equipment_class(&warrior, "tank"));
        assert!(!equipment_class(&overview, "warrior"));
        assert!(warrior
            .template("equipment/quick_equip.png", 140..950, 1390..1740, 0.9)
            .unwrap()
            .is_some());
    }

    #[test]
    #[ignore = "equips available class equipment, then reruns on the connected emulator"]
    fn connected_emulator_equip_new_equipment() {
        use super::super::{run, GameMode, RunState};
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").expect("set serial");
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let equip = || {
            run(
                &serial,
                GameMode::EquipNewEquipment,
                Default::default(),
                &mut RunState::default(),
                &cancelled,
                &mut |message| println!("{message}"),
                &mut |event| println!("{event:?}"),
            )
            .unwrap()
        };
        println!("Classes with confirmed equipment changes: {}", equip());
        assert_eq!(equip(), 0);
    }

    #[test]
    #[ignore = "verifies Lily May's max-level hero profile with the supplied emulator capture"]
    fn captured_lily_may_profile() {
        let mut frame = captured("lily_may_reported");
        assert_eq!(hero_name(&frame).as_deref(), Some("lilymay"));
        frame.lines.clear();
        assert!(hero_profile(&frame), "profile controls without OCR");
        assert_eq!(hero_name(&frame).as_deref(), Some("lilymay"));
        assert!(HeroNameplate::read(&frame).is_some());
    }

    #[test]
    #[ignore = "compares Lyca's profile before and after the interaction against neighboring profiles"]
    fn captured_lyca_nameplate() {
        let lyca = HeroNameplate::read(&captured("affinity_lyca_idle")).unwrap();
        assert!(lyca.matches(&HeroNameplate::read(&captured("affinity_lyca_after")).unwrap()));
        assert!(lyca.matches(&HeroNameplate::read(&captured("lily_roster_23_failure")).unwrap()));
        assert!(!lyca.matches(&HeroNameplate::read(&captured("affinity_lyca_next")).unwrap()));
        assert!(!lyca.matches(&HeroNameplate::read(&captured("lily_may_reported")).unwrap()));
        assert!(HeroNameplate::read(&captured("affinity_lyca_model")).is_none());
    }

    #[test]
    #[ignore = "compares Cryonaia's profile across animation frames using Windows OCR"]
    fn captured_cryonaia_nameplate() {
        let mut before = HeroNameplate::read(&captured("affinity_cryonaia_idle")).unwrap();
        let after = HeroNameplate::read(&captured("affinity_cryonaia_restored")).unwrap();
        let next = HeroNameplate::read(&captured("affinity_cryonaia_next")).unwrap();
        assert_eq!(before.title.as_deref(), Some("arcticrevenant"));
        assert!(before.matches(&after));
        assert!(!before.matches(&next));
        before.title = None;
        assert!(!before.matches(&after));
    }

    #[test]
    #[ignore = "checks the profile and model controls in Dunlingr's emulator captures"]
    fn captured_dunlingr_affinity_views() {
        for name in ["affinity_dunlingr_reported", "affinity_dunlingr_restored"] {
            let frame = captured(name);
            assert!(hero_profile(&frame), "{name}");
            assert!(!model_view(&frame), "{name}");
        }
        for name in ["affinity_dunlingr_model", "affinity_dunlingr_interacted"] {
            let frame = captured(name);
            assert!(model_view(&frame), "{name}");
            assert!(!hero_profile(&frame), "{name}");
        }
    }

    #[test]
    #[ignore = "runs free affinity from an open hero profile to the end of the roster"]
    fn connected_emulator_affinity_tail() {
        use super::super::{ActivityEvent, GameMode, RunState};
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").expect("set serial");
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let driver = Driver {
            serial: &serial,
            cancelled: &cancelled,
        };
        let (detail, hero) = wait_for_affinity_profile(&driver, None).unwrap();
        println!("Starting from hero profile with title {:?}.", hero.title);
        let mut visited = 0;
        let mut progress = Progress {
            mode: GameMode::CollectAffinity,
            state: &mut RunState::default(),
            report: &mut |event| {
                if let ActivityEvent::Collected(GameMode::CollectAffinity, count) = event {
                    visited += count;
                    println!("Heroes visited in the final part of the roster: {visited}");
                }
            },
        };
        collect_affinity_profiles(
            &driver,
            &mut progress,
            &mut |line| println!("{line}"),
            detail,
            hero,
        )
        .unwrap();
        let last = driver.read().unwrap();
        assert!(last
            .template("dailies/resonating_hall/chippy.png", 15..590, 20..330, 0.88)
            .unwrap()
            .is_some());
        assert!(visited >= 2);
    }

    #[test]
    #[ignore = "runs the complete free affinity routine on a connected emulator with Lily May"]
    fn connected_emulator_affinity_routine() {
        use super::super::{run, ActivityEvent, GameMode, RunState};
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").expect("set serial");
        let mut state = RunState::default();
        let mut visited = 0;
        let mode = GameMode::CollectAffinity;
        let result = run(
            &serial,
            mode,
            Default::default(),
            &mut state,
            &std::sync::atomic::AtomicBool::new(false),
            &mut |message| println!("{message}"),
            &mut |event| {
                if let ActivityEvent::Collected(GameMode::CollectAffinity, count) = event {
                    visited += count;
                    println!("Heroes visited: {visited}");
                }
            },
        );
        assert_eq!(result.as_ref(), Ok(&visited), "{result:?}");
        for name in ["lily_may_reported", "affinity_lyca_after"] {
            let known = HeroNameplate::read(&captured(name)).unwrap();
            assert!(
                state
                    .affinity_attempted
                    .iter()
                    .any(|hero| hero.matches(&known)),
                "{name}"
            );
        }
        assert!(visited > 22);
    }

    #[test]
    #[ignore = "reads captures of Baelran during the hero transition and after interacting"]
    fn captured_baelran_transition() {
        for frame in [
            "baelran_transition_1",
            "baelran_transition_2",
            "affinity_baelran_restored",
        ] {
            assert_eq!(
                hero_name(&captured(frame)).as_deref(),
                Some("baelran"),
                "{frame}"
            );
        }
        assert!(model_view(&captured("affinity_baelran_interacted")));
    }

    #[test]
    #[ignore = "verifies the skin, model view, and next hero from AFK Journey captures"]
    fn captured_affinity_skin_and_next_hero() {
        let sinbad = captured("affinity_fix_sinbad_detail");
        assert_eq!(hero_name(&sinbad).as_deref(), Some("sinbad"));
        assert!(!model_view(&sinbad));
        assert_eq!(affinity_screen(&sinbad), AffinityScreen::Profile);
        assert!(hero_name(&captured("affinity_fix_sinbad_before")).is_none());
        for name in ["affinity_fix_center_one", "affinity_fix_center_two"] {
            let model = captured(name);
            assert!(model_view(&model), "{name}");
            assert_eq!(affinity_screen(&model), AffinityScreen::ModelView, "{name}");
            assert!(hero_name(&model).is_none(), "{name}");
            assert!(
                model
                    .template("back.png", 20..190, 1720..1880, 0.88)
                    .unwrap()
                    .is_some(),
                "{name}"
            );
        }
        assert_eq!(
            hero_name(&captured("affinity_fix_detail_after")).as_deref(),
            Some("sinbad")
        );
        assert_eq!(
            hero_name(&captured("affinity_fix_next_stable")).as_deref(),
            Some("elijahlailah")
        );
    }

    #[test]
    #[ignore = "runs the two free affinity clicks on three heroes on a connected emulator"]
    fn connected_emulator_two_center_affinity_clicks() {
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").expect("set serial");
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let driver = Driver {
            serial: &serial,
            cancelled: &cancelled,
        };
        let mut log = |message| println!("{message}");
        let baelran = find_hero(&driver, "baelran", &mut log)
            .unwrap()
            .expect("Baelran");
        let mut attempted = Vec::new();
        let nameplate = HeroNameplate::read(&baelran).unwrap();
        let baelran = interact_for_affinity(&driver, &baelran, &nameplate, &mut attempted).unwrap();
        let next = next_hero(&driver, &baelran, "baelran").unwrap();
        assert_eq!(hero_name(&next).as_deref(), Some("kruger"));
        println!("Baelran's details were restored and the run advanced to Kruger.");
        let sinbad = find_hero(&driver, "sinbad", &mut log)
            .unwrap()
            .expect("Sinbad");
        let nameplate = HeroNameplate::read(&sinbad).unwrap();
        let sinbad = interact_for_affinity(&driver, &sinbad, &nameplate, &mut attempted).unwrap();
        let next = next_hero(&driver, &sinbad, "sinbad").unwrap();
        let name = hero_name(&next).expect("next hero");
        assert_eq!(name, "elijahlailah");
        let nameplate = HeroNameplate::read(&next).unwrap();
        let detail = interact_for_affinity(&driver, &next, &nameplate, &mut attempted).unwrap();
        assert_eq!(hero_name(&detail).as_deref(), Some(name.as_str()));
        assert_eq!(attempted.len(), 3);
        println!(
            "Both center clicks completed for Sinbad and {name}, with the hero details restored."
        );
    }

    #[test]
    #[ignore = "performs one Level Up All upgrade in the connected emulator"]
    fn connected_emulator_single_resonance_upgrade() {
        use super::super::{run, GameMode, RunState};
        let serial = std::env::var("ADBHELPER_TEST_SERIAL").expect("set serial");
        let cancelled = std::sync::atomic::AtomicBool::new(false);
        let driver = Driver {
            serial: &serial,
            cancelled: &cancelled,
        };
        let before = resonance_level(&driver.read().unwrap()).unwrap().unwrap();
        let mode = GameMode::LevelUpHeroes;
        let mut state = RunState::default();
        state.completed.insert(mode, 29);
        let total = run(
            &serial,
            mode,
            Default::default(),
            &mut state,
            &cancelled,
            &mut |message| println!("{message}"),
            &mut |event| println!("{event:?}"),
        )
        .unwrap();
        assert_eq!(total, 30);
        let after = resonance_level(&driver.read().unwrap()).unwrap().unwrap();
        assert_eq!(after, before + 1);
        println!("Resonance Level {before} -> {after}");
    }

    #[test]
    #[ignore = "requires Windows OCR and AFK Journey captures"]
    fn captured_hall_views() {
        let overview = captured("hall");
        assert!(hall(&overview));
        assert_eq!(resonance_level(&overview).unwrap(), Some(809));
        for name in ["resonance_842_current", "resonance_842_report"] {
            assert_eq!(
                resonance_level(&captured(name)).unwrap(),
                Some(842),
                "{name}"
            );
        }
        for name in [
            "resonance_846_current",
            "resonance_846_current_second",
            "resonance_846_report",
        ] {
            assert_eq!(
                resonance_level(&captured(name)).unwrap(),
                Some(846),
                "{name}"
            );
        }
        let mut missing_roster_title = captured("resonance_846_current");
        missing_roster_title
            .lines
            .retain(|line| ascii_key(&line.text) != "resonanceheroes");
        assert!(!hall(&missing_roster_title));
        assert_eq!(resonance_level(&missing_roster_title).unwrap(), Some(846));
        assert_eq!(
            resonance_level(&captured("resonance_847_live")).unwrap(),
            Some(847)
        );
        assert!(overview
            .template(
                "resonating_hall/level_up_all.png",
                400..690,
                1490..1750,
                0.95
            )
            .unwrap()
            .is_some());
        assert_eq!(
            hero_name(&captured("hero_ready")).as_deref(),
            Some("baelran")
        );
        assert_eq!(
            hero_name(&captured("affinity_next_observe")).as_deref(),
            Some("kruger")
        );
        assert!(model_view(&captured("affinity_touch_two")));
        assert!(equipment_overview(&captured("equip_overview")));
        assert!(equipment_class(&captured("equip_class"), "support"));
        assert!(!equipment_class(&captured("equip_class"), "mage"));
        assert!(exclusive_equipment(&captured("weapon_final"), "kruger"));
        assert!(!exclusive_equipment(&captured("weapon_final"), "parisa"));
        assert!(swap_confirm(&captured("weapon_final")).is_none());
    }

    #[test]
    #[ignore = "prints name readings of private profile captures (ADBHELPER_TEST_HERO_DB)"]
    fn print_profile_name_readings() {
        let folder = std::env::var_os("ADBHELPER_TEST_HERO_DB").expect("capture folder");
        let mut files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("profile-"))
            })
            .collect();
        files.sort();
        for file in files {
            let screen = Screen::decode(&std::fs::read(&file).unwrap()).unwrap();
            println!(
                "{}: names {:?}, title {:?}",
                file.display(),
                name_reads(&screen),
                hero_epithet(&screen)
            );
            for line in screen.lines.iter().filter(|line| line.y < 120.0) {
                println!(
                    "   {:?} x {} y {} h {}",
                    line.text, line.x, line.y, line.height
                );
            }
        }
    }
}
