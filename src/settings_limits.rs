//! Value ranges shared by the settings dialogs, the saved settings and the
//! remote settings editor.

use crate::localization::tr;
use std::ops::RangeInclusive;

pub(crate) const ARENA_ATTEMPTS: RangeInclusive<u32> = 1..=5;
pub(crate) const SUPREME_ATTEMPTS: RangeInclusive<u32> = 1..=10;
pub(crate) const MAX_FORMATIONS: RangeInclusive<u32> = 1..=10;
pub(crate) const ATTEMPTS_PER_FORMATION: RangeInclusive<u32> = 1..=10;
pub(crate) const DREAM_BATTLES: RangeInclusive<u32> =
    1..=crate::afk_journey::dream_realm::MAX_BATTLES;
pub(crate) const DIAMOND_PURCHASES: RangeInclusive<u32> = 1..=10;
pub(crate) const DIAMOND_BUDGET: RangeInclusive<u32> = 0..=5000;
pub(crate) const EMPORIUM_BUDGET: RangeInclusive<u32> = 0..=100_000;

/// Returns `value` when it lies in `range`, otherwise a translated error that
/// names `what` and the range.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the remote settings editor in a later task"
    )
)]
pub(crate) fn check(range: &RangeInclusive<u32>, value: u32, what: &str) -> Result<u32, String> {
    if range.contains(&value) {
        Ok(value)
    } else {
        Err(tr!(
            "settings-limit-out-of-range",
            what = what,
            min = *range.start(),
            max = *range.end()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_accepts_values_inside_and_rejects_outside() {
        assert_eq!(check(&ARENA_ATTEMPTS, 5, "x"), Ok(5));
        assert!(check(&ARENA_ATTEMPTS, 6, "x").is_err());
        assert!(check(&ARENA_ATTEMPTS, 0, "x").is_err());
    }
}
