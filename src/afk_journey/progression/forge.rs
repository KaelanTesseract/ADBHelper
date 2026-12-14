//! Forge Equipment: recycles old equipment and forges every item that shows
//! "Forge" up to the class's maximum forging level, class by class.
use super::hall::{
    equipment_class, equipment_class_button, equipment_overview, open_equipment, CLASSES,
};
use super::{tr, Driver, Point, Progress, Screen};
use crate::afk_journey::error::ActionError;

/// A class has six items; two extra rounds cover a slow screen.
const FORGE_ROUNDS: usize = 8;
/// The X in the top right corner of the forge dialog, just above the
/// "Forgeable" heading. The dialog grows with the item's stat count.
const DIALOG_CLOSE_X: u32 = 962;
const DIALOG_CLOSE_ABOVE_HEADING: u32 = 18;
/// Centres of the six item cards of a class, left to right.
const ITEM_SLOTS_X: [u32; 6] = [148, 306, 464, 624, 782, 940];
/// The green "Forge" label strip below the item cards.
const ITEM_LABELS_Y: std::ops::Range<u32> = 1478..1514;
/// Share of green pixels that marks a label; a card without one has none.
const LABEL_GREEN_SHARE: f32 = 0.5;

/// Cards that show the green "Forge" label. Read by colour, not OCR: OCR
/// joins two neighbouring labels into one "Forge Forge" line and missed both.
fn forgeable_slots(color: &image::RgbImage) -> Vec<usize> {
    ITEM_SLOTS_X
        .iter()
        .enumerate()
        .filter(|&(_, &x)| {
            let mut green = 0u32;
            let mut total = 0u32;
            for y in ITEM_LABELS_Y.step_by(2) {
                for px in (x - 50..x + 50).step_by(2) {
                    let [r, g, b] = color.get_pixel(px, y).0;
                    total += 1;
                    if g > 120 && g > r.saturating_add(40) && g > b.saturating_add(40) {
                        green += 1;
                    }
                }
            }
            green as f32 >= total as f32 * LABEL_GREEN_SHARE
        })
        .map(|(slot, _)| slot)
        .collect()
}

/// The first item that can still be forged.
fn forgeable_item(screen: &Screen) -> Option<Point> {
    let middle = (ITEM_LABELS_Y.start + ITEM_LABELS_Y.end) / 2;
    forgeable_slots(&screen.color)
        .first()
        .map(|&slot| (ITEM_SLOTS_X[slot], middle))
}

/// The button above the class banner reads "Recycle" while old items wait
/// and "Forge" (the forge station) otherwise; only "Recycle" is used.
fn recycle_button(screen: &Screen) -> Option<Point> {
    screen
        .line(700..1000, 780..870, |value| value == "recycle")
        .map(|line| line.center())
}

/// The "Forgeable" heading of the forge dialog; its height depends on how
/// many stats the item has (two for a weapon, four for a helmet).
fn forgeable_heading(screen: &Screen) -> Option<Point> {
    screen
        .line(500..1000, 520..820, |value| value == "forgeable")
        .map(|line| line.center())
}

fn forge_dialog(screen: &Screen) -> bool {
    forgeable_heading(screen).is_some()
}

fn dialog_close(screen: &Screen) -> Option<Point> {
    forgeable_heading(screen)
        .map(|(_, y)| (DIALOG_CLOSE_X, y.saturating_sub(DIALOG_CLOSE_ABOVE_HEADING)))
}

fn dialog_forge_button(screen: &Screen) -> Option<Point> {
    screen
        .line(500..1000, 1150..1400, |value| value == "forge")
        .map(|line| line.center())
}

fn forge_success(screen: &Screen) -> bool {
    screen
        // OCR reads the title as "Successfu//yForged".
        .line(0..1080, 40..240, |value| {
            value.starts_with("success") && value.ends_with("forged")
        })
        .is_some()
}

fn equip_button(screen: &Screen) -> Option<Point> {
    screen
        .line(200..880, 1700..1860, |value| value == "equip")
        .map(|line| line.center())
}

fn recycle_screen(screen: &Screen) -> bool {
    screen
        .line(400..1080, 730..830, |value| {
            // OCR may read "low" as "Iow".
            value.starts_with("recycle") && value.contains("levelequipment")
        })
        .is_some()
}

fn recycle_confirm(screen: &Screen) -> Option<Point> {
    screen
        .line(200..880, 1550..1660, |value| value == "recycle")
        .map(|line| line.center())
}

fn obtained_close(screen: &Screen) -> Option<Point> {
    // OCR reads the decorated "O" as "@", which the key drops.
    screen.line(200..880, 420..640, |value| value.ends_with("btained"))?;
    screen.point(300..780, 1740..1880, "taptoclose")
}

pub(super) fn forge(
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
        let detail = recycle(driver, detail, class, log)?;
        let detail = forge_class(driver, progress, detail, class, log)?;
        // Forging replaces items; the replaced ones wait in Recycle again.
        recycle(driver, detail, class, log)?;
        screen = back_to_overview(driver)?;
    }
    Ok(())
}

/// After forging and equipping, one Back can stay in the class view, so it
/// presses Back up to three times.
fn back_to_overview(driver: &Driver<'_>) -> Result<Screen, ActionError> {
    for _ in 0..3 {
        driver.back()?;
        if let Some(screen) = driver.wait_for(equipment_overview)? {
            return Ok(screen);
        }
    }
    Err(tr!("hall-could-not-return-to-the-equipment").into())
}

/// Recycles all old equipment when the class view offers it. The recycle list
/// spans every class, so later classes usually show the forge station instead.
fn recycle(
    driver: &Driver<'_>,
    detail: Screen,
    class: &str,
    log: &mut impl FnMut(String),
) -> Result<Screen, ActionError> {
    let Some(button) = recycle_button(&detail) else {
        return Ok(detail);
    };
    driver.tap(&detail, button)?;
    let list = driver
        .wait_for(|frame| recycle_screen(frame) && recycle_confirm(frame).is_some())?
        .ok_or_else(|| tr!("forge-could-not-open-recycle").to_owned())?;
    let confirm = recycle_confirm(&list).expect("checked by wait_for");
    driver.tap(&list, confirm)?;
    let mut screen = driver.read()?;
    for _ in 0..8 {
        if let Some(close) = obtained_close(&screen) {
            driver.tap(&screen, close)?;
        } else if equipment_class(&screen, class) && recycle_button(&screen).is_none() {
            log(tr!("forge-recycled-old-equipment").to_owned());
            return Ok(screen);
        }
        crate::afk_journey::vision::settle_cancellable(driver.cancelled)?;
        screen = driver.read()?;
    }
    Err(tr!("forge-recycle-could-not-be-confirmed").into())
}

fn forge_class(
    driver: &Driver<'_>,
    progress: &mut Progress<'_>,
    mut detail: Screen,
    class: &str,
    log: &mut impl FnMut(String),
) -> Result<Screen, ActionError> {
    for _ in 0..FORGE_ROUNDS {
        let Some(item) = forgeable_item(&detail) else {
            return Ok(detail);
        };
        driver.tap(&detail, item)?;
        let dialog = driver
            .wait_for(|frame| forge_dialog(frame) && dialog_forge_button(frame).is_some())?
            .ok_or_else(|| tr!("forge-could-not-open-the-forge-dialog").to_owned())?;
        let button = dialog_forge_button(&dialog).expect("checked by wait_for");
        driver.tap(&dialog, button)?;
        let Some(success) =
            driver.wait_for(|frame| forge_success(frame) && equip_button(frame).is_some())?
        else {
            // No result screen: the game refused, usually for lack of gold or crystals.
            log(tr!("forge-not-enough-materials", class = class));
            let screen = driver.read()?;
            if let Some(close) = dialog_close(&screen) {
                driver.tap(&screen, close)?;
            }
            return driver
                .wait_for(|frame| equipment_class(frame, class) && !forge_dialog(frame))?
                .ok_or_else(|| tr!("hall-the-equipment-class-could-not-be").into());
        };
        let equip = equip_button(&success).expect("checked by wait_for");
        driver.tap(&success, equip)?;
        detail = driver
            .wait_for(|frame| equipment_class(frame, class) && !forge_success(frame))?
            .ok_or_else(|| tr!("forge-could-not-return-after-forging").to_owned())?;
        progress.completed();
    }
    Ok(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A class screen whose cards at the given slots carry the green label.
    fn labels_at(slots: &[usize]) -> image::RgbImage {
        let mut color = image::RgbImage::from_pixel(1080, 1920, image::Rgb([246, 241, 235]));
        for &slot in slots {
            let x = ITEM_SLOTS_X[slot];
            for y in 1482..1514 {
                for dx in 0..140 {
                    color.put_pixel(x - 70 + dx, y, image::Rgb([123, 176, 123]));
                }
            }
        }
        color
    }

    #[test]
    fn neighbouring_forge_labels_are_all_found() {
        // OCR reads two adjacent labels as one "Forge Forge" line; the colour
        // check sees every card on its own.
        assert_eq!(forgeable_slots(&labels_at(&[3, 4])), vec![3, 4]);
        assert_eq!(forgeable_slots(&labels_at(&[0, 1, 2, 3, 4, 5])).len(), 6);
        assert!(forgeable_slots(&labels_at(&[])).is_empty());
    }
    use crate::afk_journey::progression::captured_in;

    fn capture(name: &str) -> Screen {
        captured_in("ADBHELPER_TEST_FORGE_CAPTURES", name)
    }

    #[test]
    #[ignore = "requires Windows OCR and private Forge Equipment captures"]
    fn captured_forge_and_recycle_screens() {
        let class = capture("forge_class_recycle");
        assert!(equipment_class(&class, "warrior"));
        assert!(recycle_button(&class).is_some());
        assert_eq!(forgeable_slots(&class.color), vec![0, 3, 5]);
        assert!(!forge_dialog(&class));

        let station = capture("forge_class_forge_button");
        assert!(equipment_class(&station, "warrior"));
        assert!(
            recycle_button(&station).is_none(),
            "the forge station is not Recycle"
        );
        assert_eq!(forgeable_slots(&station.color), vec![3, 5]);
        // Four neighbouring labels, which OCR read as one line and skipped.
        let adjacent = capture("forge_class_adjacent");
        assert_eq!(forgeable_slots(&adjacent.color), vec![2, 3, 4, 5]);

        let dialog = capture("forge_dialog");
        assert!(forge_dialog(&dialog));
        assert!(dialog_forge_button(&dialog).is_some());
        assert_eq!(dialog_close(&dialog).map(|(x, _)| x), Some(DIALOG_CLOSE_X));
        let (_, close_y) = dialog_close(&dialog).unwrap();
        assert!((690..730).contains(&close_y), "{close_y}");

        // A helmet has four stats, so its dialog starts about 100 px higher.
        let tall = capture("forge_dialog_tall");
        assert!(forge_dialog(&tall));
        assert!(dialog_forge_button(&tall).is_some());
        let (_, close_y) = dialog_close(&tall).unwrap();
        assert!((585..625).contains(&close_y), "{close_y}");

        let animation = capture("forge_animation");
        assert!(!forge_success(&animation));

        let success = capture("forge_success");
        assert!(forge_success(&success));
        assert!(equip_button(&success).is_some());

        let list = capture("forge_recycle_screen");
        assert!(recycle_screen(&list));
        assert!(recycle_confirm(&list).is_some());

        // Forging replaced two items; they now wait in Recycle.
        let forged = capture("forge_class_after_forging");
        assert!(equipment_class(&forged, "warrior"));
        assert!(forgeable_slots(&forged.color).is_empty());
        assert!(recycle_button(&forged).is_some());

        assert!(obtained_close(&capture("forge_obtained")).is_some());
        assert!(obtained_close(&class).is_none());
    }
}
