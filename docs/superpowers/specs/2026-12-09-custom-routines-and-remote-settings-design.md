# Custom Routines and Remote Settings – Design

Status: 2026-12-09, draft for Dennis. Builds on the remote control (`docs/superpowers/specs/2026-12-06-remote-control-design.md`, merged into local `main`).

Calls made while writing this document (not decided by Dennis) are marked **[call]**.

## 1. Why

Dennis controls ADBHelper from his phone today, but only start, stop and watch. When he is away from the PC he also wants to:

- change the settings of the actions the phone can start (the gear dialog on the PC),
- edit the Daily routine,
- build his own short routines, for example "level up heroes + equip new equipment", and start them,

all from the phone, with the same result as if he had done it at the PC. Custom routines do not exist on the PC yet, so they are built there first.

## 2. Goals, non-goals, anti-goals

### Goals

- **Part 1 – custom routines (PC):** named routines built from the non-battle Daily building blocks, edited with the same editor as the Daily, started with their own button, saved across restarts.
- **Part 2 – remote settings (phone):** the phone shows and edits, per area: the settings of each of the 8 remote actions, the Daily routine, and the custom routines (create, edit, rename, delete, start).

### Non-goals

- Scheduled or automatic runs of custom routines.
- Battle actions (AFK Stages, Season Legend Trial, Union Campaign, Dura's Trials, Arena, Supreme Arena, Dream Realm) inside custom routines. **Decided by Dennis.**
- Per-step settings inside a routine. Each step uses its action's normal settings, as in the Daily today.
- App settings over the remote: language, ADB path/device connection, updates, logs, hero database, remote switch, player name, Guild Manager.

### Anti-goals

- Any remote command that reaches the ADB path, the updater, the remote on/off switch, files, a shell, or ADB directly. The original remote design listed "settings" as an anti-goal; this design lifts that only for the allowlisted fields in §7 and nothing else.
- Settings changing while a run is active (PC or phone).
- A value from the phone that the PC dialog could not produce (out of range, unknown step, battle step in a custom routine).
- The phone overwriting a PC change in another area.

## 3. Constraints

- Everything from the remote control design still holds: E2E encryption, replay guard, strict CSP, `textContent` only on the phone, all UI texts via `tr!` (en/de) on the PC and `i18n.js` on the phone, `cargo clippy -D warnings`, no secrets in the repo, push/release/FTPS upload only with Dennis's OK.
- Incoming commands are limited to 4 KiB plaintext (`MAX_INCOMING_BYTES`); outgoing to 12 000 bytes (`MAX_OUTGOING_PLAINTEXT`).
- Approach C (per area) was chosen by Dennis: each edit sends one whole area.

## 4. Approaches (remote transport)

- **A – whole settings block each time.** One command, but large messages that soon break the 4 KiB limit, and an edit overwrites unrelated areas changed meanwhile at the PC.
- **B – one field at a time.** Tiny messages, but one validator per field, and reordering the Daily becomes many commands.
- **C – per area (chosen by Dennis).** One command per area: one action's settings, the Daily, one custom routine; plus delete and start for routines. Matches the PC dialogs, reuses their validation, stays small, and only a simultaneous edit of the *same* area is last-write-wins.

## 5. Part 1 – Custom routines on the PC

### 5.1 Model

- A custom routine is `CustomRoutine { id: u32, name: String, routine: Routine }`, reusing `routine::Routine` (steps + Emporium + Diamond Hourglass settings) so the Daily editor works unchanged. **[call]** Budgets are per routine because the editor already carries them. They are ceilings for the whole game day: the runner reads what was already bought today from the game itself (e.g. the next Diamond Hourglass price, `daily_extras::allowed_price`), so purchases by the Daily, by another routine or by hand all count. No new spend counter is needed.
- Allowed steps: exactly the actions of `DailyCategory::Rewards`, `Heroes` and `Shop` (`DailyCategory::Battles` excluded; Daily, scans, Hero Database, Hero Box and Fishing are in no category and stay out). A shared `fn custom_routine_allows(action: Action) -> bool` is the single rule, used by the editor, loading, the phone catalog and the remote; `Routine::validate` (no Daily, no duplicates) still applies on top.
- Limits **[call]**: at most 10 routines; name 1–30 characters after trimming, no control characters; steps as in the Daily (each action at most once). An empty routine can be saved but its start button is disabled, like the Daily.
- `id` is assigned by the PC (max existing + 1) and never reused within the file, so a phone edit never hits the wrong routine after a delete.

### 5.2 Storage

- Own file `custom_routines.json` next to the Daily's file, same load/save pattern (missing file → empty list; unknown or battle steps dropped on load; over-limit entries dropped). Saved immediately on every change, like the Daily.

### 5.3 UI

- Dashboard: below the Daily card, a "My routines" card **[call]** listing each routine with a start button and a gear button, plus "New routine".
- Gear / New opens the Daily editor in "custom" mode: a name field at the top, the Battles category hidden from "available actions", plus a "Delete routine" button with a confirmation.
- Running a routine uses the Daily runner (same step progress, stop, activity). The steps are copied at start (editing is blocked while busy anyway). **[call]** The "last Daily" result stays Daily-only; custom runs show their progress live but do not replace the last Daily result.
- In the PC progress text and in the phone `state`, a running routine is shown by its name: `action` becomes `routine:<id>` with the routine's name as label, and the existing `daily` progress field (`step`, `steps`) carries its step progress.
- Editing is read-only while busy, as everywhere.

## 6. Part 2 – Remote settings

### 6.1 New outgoing message `settings`

Sent by the PC when a phone starts watching (first `watch` after a pause, as the `state` push starts), in reply to `get_settings`, and once after every accepted change (from PC or phone) while a phone is watching. So the control view has the routine start buttons without asking. Plaintext JSON, same envelope fields as `state` (`t:"settings"`, `s`, `q`, `time`, `ver`, `proto`):

- `rev`: a counter bumped on every settings change in this session, starting at 1, not saved. Advisory only: the phone ignores a `settings` message whose `rev` is lower than the one it shows for the same session `s`.
- `busy`: bool (phone disables editing).
- `actions`: object per remote action id with its fields (§7).
- `daily`: `{ steps: [action id…], emporium: {...}, diamond: {...} }`.
- `routines`: `[{ id, name, steps, emporium, diamond }]`.
- `catalog`: the step ids the phone may offer, with their label and category, plus which are allowed in custom routines. Labels come from the PC in the PC's language, so the phone needs no step texts.

Worst case (10 full routines + Daily + actions + catalog) is checked by a test to stay under 12 000 bytes.

### 6.2 New incoming commands

All except `get_settings` need `id` + current/previous challenge (same replay rules as `start`); `get_settings` is read-only and needs neither, like `watch`. Each answer is an ack in the next `state` (`ok`, `msg`).

| type | fields | effect |
|---|---|---|
| `get_settings` | – | PC sends `settings` |
| `set_action` | `a` (remote action id, not Daily), `v` (object) | replace that action's settings |
| `set_daily` | `v` (`steps`, `emporium`, `diamond`) | replace the Daily routine |
| `set_routine` | `v` (`id` or absent for new, `name`, `steps`, `emporium`, `diamond`) | create or replace one routine |
| `delete_routine` | `rid` | delete one routine |
| `start_routine` | `rid` | start one routine (like `start`) |

Rejections (ack `ok:false`, nothing changed): busy; unknown action/routine; invalid or out-of-range value; battle step in a routine; limit reached (11th routine, name too long); message over 4 KiB. **[call]** Out-of-range numbers are rejected, not clamped, so the phone never shows a value the PC did not store. **[call]** `v` must always be the complete area (every field of that action, the whole Daily, the whole routine); a missing field is a rejection, so there are no partial merges.

### 6.3 Applying on the PC

The worker parses and checks the command fully, then hands a typed change to the UI thread through the same bridge as `start`. The UI thread re-checks `busy`, applies the change to the same fields the dialogs edit, saves with the same `save()` paths, bumps `rev`, and replies. The PC dialogs and the phone therefore share one store and one validation.

Save failures behave as on the PC: the PC dialogs keep the new value in memory and show the save error. A remote change does the same and acks `ok:false` with the save error ("applied but not saved"). Dream Realm's battle limit has its own file (`dream_realm::save_battle_limit`), so `set_action` for `dream_realm` may save one file and fail the other; the ack then names what was not saved. No rollback **[call]**: a rollback could itself fail and the PC dialogs do not roll back either.

### 6.4 Phone page

- A "Settings" view next to the existing control view **[call]**: a list of the 8 actions (tap → form for that action), "Daily routine", and "My routines" (list + "New").
- Forms use plain inputs (checkboxes, number fields, a select for the Supreme opponent). Step lists use up/down/remove buttons and an "add step" select. No drag and drop on the phone.
- "Save" sends one area; the form shows "saving…" until the ack arrives, then refreshes from the next `settings` message. On ack `ok:false` it shows the PC's message and keeps the user's input.
- Routines also appear as start buttons in the control view.
- Editing is disabled while `busy`.

## 7. Allowlisted fields per remote action

| action id | fields (range as in the PC dialog) |
|---|---|
| `afk_stages` | `season`, `normal` (bool, at least one true) + battle options |
| `legend_trial` | `towers` [4 bool] + battle options |
| `union_campaign` | battle options |
| `duras_trials` | `sweep` (bool) + battle options |
| `arena` | `attempts`, `claim_free` (ranges as the dialog) |
| `supreme_arena` | `attempts`, `opponent` (`left`/`middle`/`right`) |
| `dream_realm` | `battle_limit` (as the dialog), `spend_gold` (bool) |

Battle options: `suggested`, `current_first`, `skip_manual` (bool), `max_formations` 1–10, `attempts_per_formation` 1–10. Arena attempts 1–5, Supreme attempts 1–10, Dream Realm limit up to `dream_realm::MAX_BATTLES`, as the PC dialog has them today. Part of the work (in scope): move these literals out of `action_settings.rs` / `saved_settings.rs` into shared constants and one validator per area, used by the dialog, the loader and the remote.

## 8. Threat model additions

- A paired phone can now change what the allowlisted actions do and what the Daily/custom routines contain. It still cannot add a step outside the Daily catalog, touch ADB/updater/remote switch, or reach files. Battle actions cannot be put into custom routines.
- Anyone with the pairing key could already start the Daily; editing it adds no new reach beyond the existing catalog. The pairing key protection stays the trust boundary; "new code" on the PC still revokes the phone.
- Spending: Emporium and Diamond Hourglass budgets become editable remotely. They are bounded by the same limits as the PC editor. **[call]** No extra confirmation step on the phone.

## 9. Order of work

- Part 1 first (custom routines on the PC, with tests), then Part 2 (protocol, worker, bridge, phone page, tests incl. JS tests and the e2e test). Each part ends with a test build for Dennis's hand test. The phone page files go live only with Dennis's OK via the FTPS upload; the relay PHP does not change.

## 10. Left to the builder

- Exact JSON field names beyond those fixed above, layout details of the phone forms, and where on the dashboard the routines card sits, as long as the behaviour above holds.
