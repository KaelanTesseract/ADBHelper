//! Homestead Requests: enters the Homestead, collects the mine, delivers every
//! request best-first and crafts missing materials up to a stop limit.
use crate::routine::{CraftStop, HomesteadSettings};
use std::collections::BTreeSet;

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
