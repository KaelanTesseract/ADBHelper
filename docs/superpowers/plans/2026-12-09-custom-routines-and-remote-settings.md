# Custom Routines and Remote Settings Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Named custom routines on the PC (non-battle steps only), and editing of action settings, the Daily and custom routines from the phone page.

**Architecture:** Custom routines reuse `routine::Routine` and the Daily editor/runner, stored in their own JSON file. The remote gets per-area commands (`set_action`, `set_daily`, `set_routine`, `delete_routine`, `start_routine`, `get_settings`) and a new outgoing `settings` message. The UI thread applies changes through the same fields and `save()` paths as the PC dialogs, and checks them with shared validators.

**Tech Stack:** Rust (eframe/egui 0.37, serde_json, ring), vanilla ES modules on the phone page (`relay/public/*.js`, node:test).

**Spec:** `docs/superpowers/specs/2026-12-09-custom-routines-and-remote-settings-design.md` (read it; sections are cited as §n).

## Global Constraints

- Every UI text goes through `tr!` with keys in both `locales/en.ftl` and `locales/de.ftl`. Phone texts go in `relay/public/i18n.js` (en + de).
- `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings` and `cargo test` must pass. Phone tests: `node --test "relay/tests/*.test.mjs"` (quoted glob; the directory form fails on Windows).
- Phone page: strict CSP, no inline script or style, DOM is built with `textContent` and `createElement` only (never `innerHTML`), no third-party code.
- Commit on branch `feature/custom-routines-remote-settings` only. No push, no FTPS upload, no release.
- Never commit test captures or secrets. `target/relay-upload/` stays untracked.
- The relay PHP (`relay/public/api.php`, `admin.php`, schema) does not change.
- Limits: at most 10 custom routines; name 1–30 characters after trim, no control characters; custom steps only from `DailyCategory::Rewards`, `Heroes`, `Shop`.
- Ranges (current dialog values):

  | Setting | Range |
  |---|---|
  | Arena attempts | 1–5 |
  | Supreme attempts | 1–10 |
  | Battle `max_formations` | 1–10 |
  | Battle `attempts_per_formation` | 1–10 |
  | Dream Realm limit | 1–`dream_realm::MAX_BATTLES` (30) |
  | Diamond purchases | 1–10 |
  | Diamond budget | 0–5000 |
  | Each Emporium budget | 0–100 000 |

- Incoming plaintext ≤ 4 KiB (`MAX_INCOMING_BYTES`). Every outgoing message ≤ 12 000 bytes (`MAX_OUTGOING_PLAINTEXT`).
- `PROTO` stays 1. All additions are new message types and fields; an old phone page ignores them.

## Review Focus

- A phone edit arrives while a run is active, or a run starts between the worker check and the UI apply. Expected: ack `ok:false` (busy) and nothing changed. Owned by Task 6.
- The phone sends `set_routine` for a routine id that the PC deleted meanwhile. Expected: rejection "unknown routine", no new routine created. Owned by Task 6.
- A settings file on disk was edited by hand to contain a battle step, a duplicate, an 11th routine or a 200-character name. Expected: it loads without a crash, and the invalid parts are dropped. Owned by Task 2.
- Worst-case `settings` message: 10 routines with every allowed step, long names and German labels. Expected: ≤ 12 000 bytes. Owned by Task 4.
- A routine name with HTML or emoji. Expected: shown literally on the phone (`textContent`), and emoji count as characters, not bytes, for the 30 limit. Owned by Tasks 2 and 7.

---

### Task 1: Shared limits and the custom-step rule

**Files:**
- Create: `src/app/settings_limits.rs`
- Modify:
  - `src/app/mod.rs` (add `mod settings_limits;`)
  - `src/app/action_settings.rs` (use the constants instead of the literals at lines ~106, 147, 172, 380, 384)
  - `src/app/daily_editor.rs` (use them at lines ~100, 104, 116)
  - `src/app/saved_settings.rs` (clamp with them)
  - `src/routine.rs`
- Test: in-file `#[cfg(test)]` modules.

**Interfaces:**
- Produces in `settings_limits.rs`:
  - The `RangeInclusive<u32>` constants `ARENA_ATTEMPTS`, `SUPREME_ATTEMPTS`, `MAX_FORMATIONS`, `ATTEMPTS_PER_FORMATION`, `DREAM_BATTLES`, `DIAMOND_PURCHASES`, `DIAMOND_BUDGET`, `EMPORIUM_BUDGET`.
  - `pub(super) fn check(range: &RangeInclusive<u32>, value: u32, what: &str) -> Result<u32, String>`. It returns a translated error naming `what` and the range.
- Produces in `routine.rs`: `pub fn custom_routine_allows(action: Action) -> bool`, true exactly for the actions of `DailyCategory::Rewards | Heroes | Shop`.

Steps:

- [ ] **Step 1: Write the tests.**
  - `custom_routine_allows` is true for every action of Rewards, Heroes and Shop.
  - It is false for every Battles action and for `Daily`, `HeroScan`, `GuildScan`, `HeroDatabase`, `HeroBoxScan` and `Fishing`.
  - `check(&ARENA_ATTEMPTS, 6, "x")` is `Err` and `check(&ARENA_ATTEMPTS, 5, "x")` is `Ok(5)`.
- [ ] **Step 2: Run the tests.** Run `cargo test custom_routine_allows settings_limits`. Expected: FAIL, the items are not defined yet.
- [ ] **Step 3: Implement.** Replace the literals in the three dialog files with the constants. Behaviour must stay identical; the existing `saved_battle_values_are_kept_in_range` test must still pass.
- [ ] **Step 4: Run the checks.** Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. Expected: both pass.
- [ ] **Step 5: Commit.** Message: `refactor: shared settings ranges and the custom routine step rule`.

### Task 2: Custom routine model and storage

**Files:**
- Create: `src/custom_routine.rs`, registered in `src/lib.rs` or `src/main.rs` (whichever declares `mod routine`).
- Test: in-file.

**Interfaces:**
- Consumes: `routine::{Routine, Action, custom_routine_allows}`, and `crate::settings::{file, write}` (used the way `Routine::load` and `Routine::save` use them).
- Produces:
  - `pub const MAX_ROUTINES: usize = 10;` and `pub const MAX_NAME_CHARS: usize = 30;`
  - `pub struct CustomRoutine { pub id: u32, pub name: String, pub routine: Routine }` (Serialize, Deserialize, Clone, Debug, PartialEq).
  - `pub struct CustomRoutines { next_id: u32, list: Vec<CustomRoutine> }` (serde, `#[serde(default)]`).
  - `pub fn load() -> Result<CustomRoutines, String>`. File `custom-routines.json`; a missing file gives an empty list. It drops entries that are invalid or over the limit, and drops steps that are not allowed or are duplicates. `next_id` is raised above every loaded id.
  - `pub fn save(&self) -> Result<(), String>`
  - `pub fn list(&self) -> &[CustomRoutine]` and `pub fn get(&self, id: u32) -> Option<&CustomRoutine>`
  - `pub fn clean_name(name: &str) -> Result<String, String>`. It trims, rejects control characters, rejects empty names and names over 30 `chars()`.
  - `pub fn check_steps(routine: &Routine) -> Result<(), String>`. It applies `custom_routine_allows` and `Routine::validate`, and checks that both budgets are inside the Task 1 ranges.
  - `pub fn create(&mut self, name: &str, routine: Routine) -> Result<u32, String>`. It rejects an 11th routine, uses `next_id` and then increments it.
  - `pub fn replace(&mut self, id: u32, name: &str, routine: Routine) -> Result<(), String>`. It rejects an unknown id.
  - `pub fn remove(&mut self, id: u32) -> Result<(), String>`
- Note: Task 1's limits live in `app::settings_limits`. If `custom_routine.rs` sits outside `app`, move `settings_limits` to `src/settings_limits.rs` (crate level) in this task and update the Task 1 imports.

Steps:

- [ ] **Step 1: Write the tests.**
  - `create`, `replace` and `remove` round-trip.
  - An id is never reused after a remove.
  - An 11th `create` is `Err`.
  - `clean_name("  ab  ")` is `Ok("ab")`.
  - A 31-character name is `Err`.
  - 30 emoji are `Ok`.
  - `"\u{7}"` is `Err`.
  - A battle step in `check_steps` is `Err`.
  - Parsing a JSON file with a battle step, a duplicate step, 12 routines and a 200-character name keeps the valid rest and never panics. Test the parse function separately from file IO, the way `saved_settings.rs` uses `parse(bytes)`.
- [ ] **Step 2: Run the tests.** Run `cargo test custom_routine`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the tests.** Run `cargo test custom_routine`. Expected: PASS.
- [ ] **Step 5: Commit.** Message: `feat: custom routine model and storage`.

### Task 3: Custom routines in the PC UI and runner

**Files:**
- Modify:
  - `src/app/mod.rs` (fields: `custom_routines: CustomRoutines`, `custom_routines_error: Option<String>`, `custom_editor: Option<CustomEditor>`, `running_routine: Option<u32>`; load in `new`)
  - `src/app/daily_editor.rs` (custom mode)
  - `src/app/dashboard.rs` ("My routines" card below the Daily card)
  - `src/app/run.rs` (`start_custom_routine`)
  - `locales/en.ftl`, `locales/de.ftl`

**Interfaces:**
- Consumes: Task 2 API.
- Produces:
  - `pub(super) struct CustomEditor { id: Option<u32>, name: String, routine: Routine, error: Option<String>, confirm_delete: bool }`. `id` is `None` for a new routine.
  - `pub(super) fn start_custom_routine(&mut self, id: u32) -> Result<(), String>`. It has the same guards as `start_action` (busy, empty, device, `settings.mode` per step). It snapshots the steps at start and sets `running_routine = Some(id)` until the run ends. It does not send `Event::DailyFinished`.
  - Progress: during a custom run the dashboard shows `"<name> · step i/n"` with the existing Daily step events. Reuse `Event::DailyStep`; the progress line picks the steps from the running routine when `running_routine` is set.

Steps:

- [ ] **Step 1: Write the tests.** Put them in `run.rs` / `dashboard.rs`, using the existing test helpers in `remote_bridge.rs` for an app without a device.
  - `start_custom_routine` with an unknown id gives `Err`.
  - An empty routine gives the "add at least one step" error.
  - Starting while busy gives the busy error.
- [ ] **Step 2: Implement the editor.** The editor reuses the Daily editor body through a shared function that takes `&mut Routine` plus a flag `custom: bool`. With `custom`, the Battles category is hidden and a name field and a "Delete routine" button (with confirmation) are shown. Saving goes through `CustomRoutines::create` or `replace`, then `save()`. Errors are shown in the dialog. While busy, everything is read-only.
- [ ] **Step 3: Implement the card and the runner.** Each card row has a start button, disabled when busy or empty, plus a gear. "New routine" is disabled at 10 routines.
- [ ] **Step 4: Run the checks.** Run `cargo test`, `cargo clippy --all-targets -- -D warnings` and `cargo fmt --all`. Expected: all pass.
- [ ] **Step 5: Commit.** Message: `feat: custom routines on the dashboard`.

### Task 4: Protocol – settings commands and message

**Files:**
- Create: `src/remote/settings_msg.rs`, registered in `src/remote/mod.rs`.
- Modify: `src/remote/protocol.rs`.

**Interfaces:**
- Produces in `protocol.rs`. `RemoteCommand` gets these variants:
  - `GetSettings`
  - `SetAction(ActionPatch)`
  - `SetDaily(RoutineDto)`
  - `SetRoutine { id: Option<u32>, name: String, routine: RoutineDto }`
  - `DeleteRoutine(u32)`
  - `StartRoutine(u32)`
- `parse_incoming` rules:
  - `get_settings` needs no id or challenge, like `watch`.
  - All the others need `id` and a challenge, like `start`.
  - Wire fields are `a` and `v` for `set_action`, `v` for `set_daily` and `set_routine`, and `rid` for `delete_routine` and `start_routine`.
- Produces in `settings_msg.rs`. These are pure parsing types with no app state.
  - `pub enum ActionPatch`, one variant per §7 row, with exactly the §7 fields. Parsing uses `#[serde(deny_unknown_fields)]` and requires every field; a missing field is a parse failure, so the command is dropped. Phone-side forms always send complete areas.
  - `pub struct BattleDto { suggested, current_first, skip_manual: bool, max_formations, attempts_per_formation: u32 }`
  - `pub struct RoutineDto { steps: Vec<String>, emporium: EmporiumDto, diamond: DiamondDto }` with `fn to_routine(&self) -> Result<Routine, String>`. It maps step ids with the `Action` serde names (`snake_case`), so an unknown id is `Err`.
  - `pub struct SettingsMessage { t: "settings", s, q, time, ver, proto, rev: u64, busy: bool, actions: serde_json::Map, daily: RoutineDto, routines: Vec<RoutineEntry>, catalog: Vec<CatalogEntry> }`
  - `CatalogEntry { id, label, category, custom: bool }`
  - `RoutineEntry { id: u32, name: String, steps, emporium, diamond }`
- Range checks are NOT done here. They happen in Task 6 with the Task 1 validators, so that the ack can carry a translated message. Here only shape and types are checked.

Steps:

- [ ] **Step 1: Write the tests.**
  - Each new type parses from valid JSON.
  - `set_action` with a missing field is `None`.
  - `set_action` with an unknown field is `None`.
  - `set_action` with `a:"daily"` is `None`.
  - `set_routine` without a challenge is rejected by `ReplayGuard`.
  - `get_settings` without an id is accepted.
  - `RoutineDto::to_routine` with `"afk_stages"` is `Ok` here, because battle steps are filtered in Task 6, but with `"nope"` it is `Err`.
  - Worst-case `SettingsMessage`: 10 routines × all allowed steps, 30-character names, German labels in the catalog. Its serde_json length must be ≤ `MAX_OUTGOING_PLAINTEXT`.
- [ ] **Step 2: Run the tests.** Run `cargo test remote::`. Expected: FAIL.
- [ ] **Step 3: Implement.** If the worst case is over the limit, shorten the catalog: drop `label` for steps whose label the phone already has, or send category labels once. Do not raise the limit.
- [ ] **Step 4: Run the tests.** Run `cargo test remote::`. Expected: PASS.
- [ ] **Step 5: Commit.** Message: `feat(remote): settings commands and message format`.

### Task 5: Worker – forward commands, cache and publish settings

**Files:**
- Modify: `src/remote/worker.rs`.

**Interfaces:**
- Consumes: Task 4 types.
- Produces:
  - `AppUpdate::Settings(SettingsMessage)`
  - The worker stores the latest settings and keeps a `settings_wanted: bool`. It publishes the stored settings (setting `s` and `q` like the other messages) in these cases:
    - a `watch` that starts a new watch window (it was not watched before);
    - a `get_settings`;
    - an `AppUpdate::Settings` with a higher `rev` that arrives while watched.
  - All `Set*`, `DeleteRoutine` and `StartRoutine` commands are forwarded as `WorkerEvent::Command`, like `Start`.

Steps:

- [ ] **Step 1: Write the tests.** Use the existing `Harness`.
  - The first watch publishes one `settings` message after the app has sent one.
  - A second watch inside the window publishes none.
  - `get_settings` publishes one.
  - A new rev while watched publishes one, and while unwatched publishes none.
  - `set_routine` with a valid challenge appears in `h.commands()`.
- [ ] **Step 2: Run the tests.** Run `cargo test remote::worker`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the tests.** Run `cargo test remote::worker`. Expected: PASS.
- [ ] **Step 5: Commit.** Message: `feat(remote): worker publishes settings`.

### Task 6: Bridge – apply remote settings on the UI thread

**Files:**
- Modify:
  - `src/app/remote_bridge.rs`
  - `src/app/saved_settings.rs` (a `save_from_app` helper if one does not exist)
  - `locales/*.ftl`

**Interfaces:**
- Consumes: Tasks 1, 2, 4, 5.
- Produces in `remote_bridge.rs`:
  - `fn settings_message(&self) -> SettingsMessage`, built from the app fields, `daily_routine`, `custom_routines` and the catalog. The catalog is the Daily categories in order, with `custom = custom_routine_allows`.
  - `fn apply_remote_settings(&mut self, dev: &str, command: RemoteCommand) -> Result<(), String>`. For each command it does the following, in order:
    1. Refuse when busy or while an update installs.
    2. Check every value with the Task 1 validators. `SetRoutine` and `SetDaily` use `CustomRoutines::clean_name` and `check_steps`, or `Routine::validate` plus the ranges.
    3. Write to the same app fields the dialogs edit.
    4. Save with the same paths: `SavedSettings::from_app(self).save()`, `dream_realm::save_battle_limit`, `daily_routine.save()`, `custom_routines.save()`.
    5. On a save error, keep the value and return `Err(tr!("remote-error-not-saved", error = …))`.
    6. On success, log `remote-settings-changed-from-phone` with the area and the dev label.
  - `StartRoutine(id)` calls `start_custom_routine` with the same update guard as `start_from_phone`.
  - The `rev` field is `remote_settings_rev: u64` on the app. In `handle_remote`, compute `settings_message()` without `rev`, `s`, `q` and `time`, and compare it to the last one sent. When it differs, bump `rev` and send `AppUpdate::Settings`. This catches PC-side dialog edits too, with no hook per dialog.
  - The state's `action` field during a custom run is `routine:<id>`, its label is the routine name in `actions`, and `daily` carries the step progress.

Steps:

- [ ] **Step 1: Write the tests.** Use the existing `attached()` helper.
  - `SetAction` arena with `attempts` 6 gives an error ack and leaves the value unchanged.
  - `SetAction` arena with 3 gives an ok ack and `arena_settings.attempts == 3`.
  - Any `Set*` while busy gives a busy ack and leaves everything unchanged.
  - `SetRoutine` with an unknown id gives an "unknown routine" ack and leaves the count unchanged.
  - `SetRoutine` with a battle step gives an error ack.
  - `SetRoutine` creating an 11th routine gives an error ack.
  - `DeleteRoutine` removes it.
  - A PC-side change of `dura_sweep_when_available` makes the next `handle_remote` send a `Settings` update with a higher rev.
  - An unchanged app sends no second `Settings`.
  - The state during a custom run shows `routine:<id>`.

  The tests must not write to the user's real settings folder. Use the same test isolation the existing `saved_settings` tests use; check how `crate::settings::file` is redirected in tests and follow it.
- [ ] **Step 2: Run the tests.** Run `cargo test remote_bridge`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run the checks.** Run `cargo test` and `cargo clippy --all-targets -- -D warnings`. Expected: both pass.
- [ ] **Step 5: Commit.** Message: `feat(remote): apply settings from the phone`.

### Task 7: Phone page – settings view and routine buttons

**Files:**
- Modify:
  - `relay/public/app.js`
  - `relay/public/index.php` (markup for the view switch, if markup lives there)
  - `relay/public/app.css`
  - `relay/public/i18n.js`
- Create: `relay/public/settings.js` (pure render and serialize functions).
- Test: `relay/tests/settings.test.mjs`.

**Interfaces:**
- Consumes: the `settings` message (Task 4) and the ack in `state`.
- Produces in `settings.js`:
  - `export function renderSettingsList(container, settings, t)`: lists the 7 actions, the Daily and "My routines", with a "New" button that is disabled at 10.
  - `export function renderActionForm(container, actionId, values, t)`
  - `export function renderRoutineForm(container, routine, catalog, { custom }, t)`: step list with up, down and remove buttons; an "add step" select offering only `custom:true` entries when `custom`; budget number fields; a name field when `custom`.
  - `export function readActionForm(container, actionId) -> object`, `export function readRoutineForm(container) -> object`: complete areas as Task 4 expects.
- `app.js` does the following:
  - It sends `get_settings` once on boot after pairing.
  - It keeps the latest `settings`, ignoring a lower `rev` for the same `s`.
  - It shows a "Settings" / "Control" switch.
  - Save sends `set_*` through `sendCommand`; the form shows "saving…" until the ack, then shows the error or reloads from the next `settings` message.
  - Edits are disabled while `busy`.
  - Routines appear as start buttons (`start_routine`) in the control view.

Steps:

- [ ] **Step 1: Write the tests.** Use `node:test` with the same fake-DOM approach as `relay/tests/render.test.mjs`.
  - A name `<b>x</b>` renders as literal text.
  - `readActionForm` after `renderActionForm` round-trips the values.
  - Up and down reorder the steps.
  - The add select in custom mode has no battle step.
  - "New" is disabled with 10 routines.
- [ ] **Step 2: Run the tests.** Run `node --test "relay/tests/*.test.mjs"`. Expected: FAIL.
- [ ] **Step 3: Implement.** Texts go into `i18n.js` in en and de.
- [ ] **Step 4: Run the tests.** Run `node --test "relay/tests/*.test.mjs"`. Expected: PASS, 0 failures.
- [ ] **Step 5: Commit.** Message: `feat(phone): settings view and routine buttons`.

### Task 8: Docs, e2e and test build

**Files:**
- Modify:
  - `README.md` (remote section: settings and custom routines)
  - `relay/README.md` (new message types)
  - `src/remote/e2e_tests.rs` (one `get_settings` → `settings` and one `set_action` round-trip, still `#[ignore]` and env-gated)
  - Vault note `D:/Vault/Vault/Projekte/ADBHelper/2026-12-06 Fernsteuerung Design.md` (new section).

Steps:

- [ ] **Step 1: Update the docs and the e2e test.**
- [ ] **Step 2: Run the full checks.** Run `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` and `node --test "relay/tests/*.test.mjs"`. Expected: all pass.
- [ ] **Step 3: Build the test build.** Run `cargo build --release`. If the exe is locked by a running test build, ask Dennis to close it.
- [ ] **Step 4: Commit.** Message: `docs: custom routines and remote settings`.
- [ ] **Step 5: Hand-test notice.** The phone files go live only after Dennis's OK, by FTPS upload of `relay/public/{app.js,settings.js,app.css,i18n.js,index.php}` with the existing upload script.
