# Homestead Requests: daily goal or all stamina

## Intent

The Requests progress bar ("66/5") reaches at most 70 per day. The user wants
to choose on the action's dashboard card whether a run stops once the daily
reward is reached or keeps going until the stamina is used up, and wants the
bar's reward chest claimed automatically whenever something is waiting.

## Decisions (user, 2026-12-11)

- The old limits (item count 80, "stamina down to" 4000) are removed and
  replaced by this choice.
- Two goals: **Daily reward** (default) stops delivering and crafting once the
  bar shows 70; **All stamina** keeps going until a crafting batch no longer
  fits the stamina (below 100).
- The choice is made on the dashboard card; the Daily editor step and the
  action dialog show the same choice.
- The chest is claimed whenever it shows a reward, in both goals.

## Approaches

- Read the bar's number by OCR on the white text (same white-stroke method as
  Wish Points) and stop at 70 — chosen; the game shows the number directly.
- Count delivered requests — rejected; points per request differ.

## Left to the builder

- Exact chest detection (needs a screenshot with a waiting reward).
- Old saved settings load as Daily reward.
