# Homestead Requests Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A new action that enters the Homestead, collects the mine, delivers every request best-first and crafts missing materials up to a stop limit.

**Architecture:** A new `progression/homestead.rs` module ports the Python `homestead_helper.py` flow onto the existing progression `Driver`/`Screen`/`Progress` (OCR lines plus embedded templates from `assets/AFKJourney/homestead/`). It is wired exactly like Forge Equipment (commit 87f5787 lists every touch point), plus a `HomesteadSettings` block stored in the `Routine` like `emporium`.

**Tech Stack:** Rust, egui 0.37, Windows OCR via `ocr::recognize`, template matching via `vision::find_template`.

**Spec:** `docs/superpowers/specs/2026-12-11-homestead-requests-design.md`

**Reference flow:** `D:\Testumgebung\Codex\src-tauri\src-python\adb_auto_player\games\afk_journey\mixins\homestead_helper.py` (coordinates there are 1080x1920, same as `Screen`).

## Global Constraints

- All user-facing texts via `tr!`, keys in `locales/en.ftl` and `locales/de.ftl`.
- Label en "Homestead Requests", de "Homestead-Aufträge"; dashboard metric en "Requests delivered", de "Aufträge geliefert".
- Stop limit defaults: item count 80, stamina target 4000; stamina cost per x10 batch 100.
- Loop limits: outer 15, inner 25; stop after 2 "Insufficient resources" blocks.
- `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` clean.
- Tests: `cargo test --offline -q --bin adbhelper -- <filter>` (binary crate, no `--lib`).
- Emulator captures stay in `D:\Testumgebung\ADBHelper-Captures\homestead`, never committed; capture tests are `#[ignore]` and read `ADBHELPER_TEST_HOMESTEAD_CAPTURES`.
- Every emulator run needs the user's go first.

## Review Focus

- Stamina cannot be confirmed (two reads never agree): crafting stops instead of continuing blind (my call; the Python original continued). Test in Task 1.
- Request list empty or all four requesters exhausted: the action ends cleanly back in the world with count 0, not an error. Test in Task 1 (`best_request` returns None).
- Same unfulfillable request picked again and again: blocked counter reaches 2 and the action ends. Test in Task 1 (`RequestLoop`).
- Wish Point OCR noise ("1,200", "1200 ", "l200"): parsed or rejected, never misread as a different number. Test in Task 1.
- Daily routine saved before this version: loads with default `HomesteadSettings`. Test in Task 3.

---

### Task 1: Pure decision logic and settings type

**Files:**
- Modify: `src/routine.rs` (add `HomesteadSettings`, `CraftStop`)
- Create: `src/afk_journey/progression/homestead.rs` (logic part only, plus `#[cfg(test)] mod tests`)
- Modify: `src/afk_journey/progression.rs` (`mod homestead;`)

**Interfaces:**
- Produces:
  - `routine::CraftStop` enum `{ ItemCount, Stamina }`, serde `snake_case`, default `ItemCount`.
  - `routine::HomesteadSettings { stop: CraftStop, item_limit: u32, stamina_target: u32 }`, `#[serde(default)]`, `Default` = `ItemCount, 80, 4000`, Copy + Serialize/Deserialize like `EmporiumSettings`.
  - `homestead::parse_wish_points(text: &str) -> Option<u32>`
  - `homestead::parse_stamina(text: &str) -> Option<u32>` (format `current/max`, returns current)
  - `homestead::agreed(reads: impl IntoIterator<Item = Option<u32>>) -> Option<u32>` (first value read twice in a row)
  - `homestead::best_request(points: &[Option<u32>; 4], exclude: &BTreeSet<usize>) -> Option<usize>`
  - `homestead::stop_crafting(settings: HomesteadSettings, crafted: u32, stamina: Option<u32>) -> bool`
  - `homestead::RequestLoop { blocked: u32, rounds: u32 }` with `fn blocked(&mut self) -> bool` (true = stop) and `fn next_round(&mut self) -> bool` (false once 15 rounds are used).

- [ ] **Step 1: Write the failing tests** in `homestead.rs`:

```rust
#[test] fn wish_points_read_plain_and_grouped_numbers() {
    assert_eq!(parse_wish_points("1200"), Some(1200));
    assert_eq!(parse_wish_points(" 1,200 "), Some(1200));
    assert_eq!(parse_wish_points(""), None);
    assert_eq!(parse_wish_points("12a0"), None);
}
#[test] fn stamina_reads_the_current_value() {
    assert_eq!(parse_stamina("5230/6000"), Some(5230));
    assert_eq!(parse_stamina("5230"), None);
}
#[test] fn stamina_counts_only_when_two_reads_agree() {
    assert_eq!(agreed([Some(5230), Some(5230)]), Some(5230));
    assert_eq!(agreed([Some(5230), Some(5280), None, Some(5280)]), None);
    assert_eq!(agreed([Some(5230), Some(5280), Some(5280)]), Some(5280));
}
#[test] fn the_best_request_has_the_most_wish_points() {
    let none = BTreeSet::new();
    assert_eq!(best_request(&[Some(100), Some(300), None, Some(300)], &none), Some(1));
    assert_eq!(best_request(&[Some(100), Some(300), None, None], &BTreeSet::from([1])), Some(0));
    assert_eq!(best_request(&[None; 4], &none), None);
}
#[test] fn crafting_stops_at_the_limit_or_unclear_stamina() {
    let items = HomesteadSettings::default();
    assert!(!stop_crafting(items, 70, None));
    assert!(stop_crafting(items, 80, None));
    let stamina = HomesteadSettings { stop: CraftStop::Stamina, ..items };
    assert!(!stop_crafting(stamina, 0, Some(4100)));
    assert!(stop_crafting(stamina, 0, Some(4099)));
    assert!(stop_crafting(stamina, 0, None));
}
#[test] fn two_blocks_or_fifteen_rounds_end_the_requests() {
    let mut run = RequestLoop::default();
    assert!(!run.blocked());
    assert!(run.blocked());
    let mut run = RequestLoop::default();
    assert_eq!((0..20).filter(|_| run.next_round()).count(), 15);
}
```

- [ ] **Step 2: Run** `cargo test --offline -q --bin adbhelper -- homestead` → FAIL (items not defined).
- [ ] **Step 3: Implement** the types and functions above. Stamina rule: stop when `stamina` is None or `stamina - 100 < stamina_target` (saturating). Ties in `best_request` go to the lowest index.
- [ ] **Step 4: Run** the same command → all pass.
- [ ] **Step 5: Commit** "Add Homestead request decisions and settings".

### Task 2: The Homestead flow

**Files:**
- Modify: `src/afk_journey/progression/homestead.rs` (screen detection + flow)
- Modify: `src/afk_journey/progression.rs` (dispatch `GameMode::HomesteadRequests`, extra `homestead: HomesteadSettings` parameter on `run`)

**Interfaces:**
- Consumes: Task 1 items; `Driver::{read, wait_for, tap, back}`, `Screen::{line, point, template}`, `Progress::{entered, completed}`, `common::navigate_to_current_overview`.
- Produces: `pub(super) fn requests(driver: &Driver<'_>, progress: &mut Progress<'_>, settings: HomesteadSettings, log: &mut impl FnMut(String)) -> Result<(), ActionError>`; `progression::run(serial, mode, settings: EmporiumSettings, homestead: HomesteadSettings, state, cancelled, log, report)`.

Flow (port of `homestead_orders_helper`, one function per Python method):

- `enter_homestead`: `navigate_to_current_overview`, then the `navigation/homestead/homestead_enter.png` / `homestead_invaded.png` button; ready when `homestead/homestead_overview_check.png` shows (10 tries).
- `collect_mine`: Python `_collect_homestead_resources` (buildings tab, mine building, go, harvest all); a missing mine is logged and skipped, not an error.
- `deliver_requests`: Python `_handle_homestead_requests` + `_fulfill_requests_best_first` + `_select_best_request` + `_fulfill_selected_request`, with `RequestLoop`, portraits at x 270/452/640/822, y 1815, Wish Point crop (190,745)-(330,850) via OCR lines in that box, requests icon at (60,1245). Each delivery calls `progress.completed()`.
- `craft_missing`: Python `_handle_crafting_to_max`, `_handle_insufficient_resources_popup`, `_handle_missing_ingredient_craft`, `_craft_ingredient_batch`; check `stop_crafting` before every batch; stamina from crop (760,15)-(950,70) read up to 5 times through `agreed`; crafted items count +10 per batch.
- Always end with `navigate_to_current_overview` back in the world, also after an error inside the loop.
- Templates are referenced by their `homestead/...png` names so `build.rs` embeds them.

- [ ] **Step 1: Write the failing capture test** `captured_homestead_screens` (`#[ignore = "needs Windows OCR and private captures"]`) using `captured_in("ADBHELPER_TEST_HOMESTEAD_CAPTURES", name)` that asserts: `homestead_overview` on `homestead_overview`, `requests_open` on `requests`, `quick_select` found on `request_selected`, `deliver_button` on `request_ready`, `missing_material` on `request_missing`, `insufficient_resources` on `insufficient`, and `read_wish_points` returns `Some` for `requests`. (Captures come in Task 4; until then it fails for lack of files.)
- [ ] **Step 2: Implement** the detection helpers named in Step 1 and the flow above.
- [ ] **Step 3: Run** `cargo test --offline -q --bin adbhelper -- homestead` (non-ignored pass) and `cargo build --offline` → OK.
- [ ] **Step 4: Commit** "Port the Homestead request flow".

### Task 3: Action, settings UI, dashboard and Daily step

**Files (as in commit 87f5787):** `src/routine.rs`, `src/activity.rs`, `src/afk_journey/afk_stages.rs`, `src/app/mod.rs`, `src/app/run.rs`, `src/app/dashboard.rs`, `src/app/action_settings.rs`, `locales/en.ftl`, `locales/de.ftl`.

**Interfaces:**
- Consumes: Task 1 `HomesteadSettings`, Task 2 `progression::run(..., homestead, ...)`.
- Produces: `Action::HomesteadRequests` (index 30, in `DailyCategory::Rewards` after `GuildQuestRewards`, so `custom_routine_allows` is true); `GameMode::HomesteadRequests`; `Routine.homestead: HomesteadSettings` (`#[serde(default)]`); `RunSettings.homestead`.

- [ ] **Step 1: Write failing tests** in `routine.rs`:

```rust
#[test] fn an_old_routine_loads_with_default_homestead_settings() {
    let routine: Routine = serde_json::from_str(r#"{"steps":["afk_rewards"]}"#).unwrap();
    assert_eq!(routine.homestead, HomesteadSettings::default());
}
#[test] fn homestead_requests_is_a_daily_reward_step() {
    assert!(DailyCategory::Rewards.actions().contains(&Action::HomesteadRequests));
    assert!(custom_routine_allows(Action::HomesteadRequests));
}
```

- [ ] **Step 2: Run** `cargo test --offline -q --bin adbhelper -- routine` → FAIL.
- [ ] **Step 3: Implement** the wiring; dashboard card after Forge Equipment with en "Deliver every Homestead request and craft missing materials" / de "Alle Homestead-Aufträge liefern und fehlendes Material herstellen". Action settings: a radio choice "Item count" / "Stamina down to" (de "Stückzahl" / "Ausdauer bis auf") with a `DragValue` for the active value (items 1..=1000, stamina 0..=50000), saved with the routine like the Emporium settings. Metric "Requests delivered".
- [ ] **Step 4: Run** full `cargo test --offline -q --bin adbhelper`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` → all clean.
- [ ] **Step 5: Commit** "Add Homestead Requests action".

### Task 4: Captures and template check (needs the user's go)

- [ ] Ask the user for a go, then capture with the emulator the screens named in Task 2 Step 1 into `D:\Testumgebung\ADBHelper-Captures\homestead`.
- [ ] Run `ADBHELPER_TEST_HOMESTEAD_CAPTURES=... cargo test --offline -q --bin adbhelper -- --ignored captured_homestead_screens`; replace any template under `assets/AFKJourney/homestead/` that no longer matches, from the captures.
- [ ] Commit only template changes, never captures.

### Task 5: Hand test (needs the user's go)

- [ ] Ask for a go, run the action from a test build against the emulator, check delivery, crafting stop and return to the world; clean up test builds and screenshots afterwards; write the vault note.
