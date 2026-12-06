# Remote Control Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let users start/stop the Daily and single actions and watch status and the live log of ADBHelper from a phone web page, through an end-to-end encrypted relay on dennis-guse.de.

**Architecture:** A background worker in ADBHelper polls a PHP/MySQL relay over HTTPS (outbound only) and exchanges AES-256-GCM sealed JSON with a static phone page. Keys and mailbox IDs come from one per-install secret via HKDF; the relay stores only opaque blobs for 5 minutes. Commands become a typed Rust enum and run through the same `start_action`/stop path as the dashboard buttons, handled in `App::logic` so they work while the window is minimized.

**Tech Stack:** Rust (eframe 0.37, ureq 3 + rustls, `ring` 0.17, `base64`, `qrcodegen`), vanilla JS (ES modules, WebCrypto), PHP 8 + PDO MySQL, MariaDB.

**Spec:** `docs/superpowers/specs/2026-12-06-remote-control-design.md` (read it first; section numbers below refer to it).

## Global Constraints

- Branch: work on `feat/remote-control`, cut from `docs/remote-control-design`. Commit per task. Never push, merge, upload via FTPS or release without Dennis's explicit OK.
- Remote control is **off by default**; while off, no thread and no network request for it.
- All new UI texts in Rust via `tr!("id")` with entries in `locales/en.ftl` and `locales/de.ftl`; `src/localization/tests.rs` must stay green.
- `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo deny check`, `cargo test` must pass after every task.
- New Rust deps only with a license from `deny.toml`: `ring = "0.17"` (already in the tree via rustls), `base64 = "0.23"` (already in the tree), `qrcodegen = "1.8"` (MIT). Nothing else.
- Relay URL constant: `https://dennis-guse.de/adbhelper/remote/api.php`; page URL: `https://dennis-guse.de/adbhelper/remote/`.
- Crypto constants: HKDF-SHA256, salt `adbhelper-remote-v1`, infos `box-to-pc`, `box-to-phone`, `key-to-pc`, `key-to-phone`; AAD `adbhelper-remote-v1/to-pc` / `adbhelper-remote-v1/to-phone`; blob = base64url-no-pad(`0x01` ‖ nonce[12] ‖ ct ‖ tag[16]); max blob 16 384 chars.
- Timing: challenge rotates every 30 s (current + previous valid); watch window 60 s; phone `watch` every 20 s; poll hint default idle 15 s / active 1 s, clamped idle 1–60 s, active 1–10 s; TTL 300 s; backoff 2,4,…,60 s.
- Relay limits (constants at the top of `api.php`): reads/box/min 600, writes/box/min 120, writes global/min 6 000, reads global/min 30 000, rows 20 000, messages/box 200, body ≤ 20 KiB, `get` returns ≤ 50.
- Never put secrets, Dennis's email, DB credentials or test captures in the repo. `relay/config.php` is git-ignored.
- Windows-only feature: on non-Windows the switch is disabled (no credential store).

## Review Focus

1. **PC restarted while old commands sit in the relay** → nothing old executes. Test in Task 2 (`stale_challenge_from_previous_session_is_rejected`).
2. **Phone taps Start while an action is already running or no device is selected** → phone gets an ack with the PC's error text, PC state unchanged. Test in Task 4 (`start_while_busy_returns_error_ack`).
3. **Window minimized during a Daily** → remote commands and log lines still flow. Covered by moving `receive_events` into `logic` (Task 4) plus the hand test in Task 8.
4. **Relay down / 429 / 503 kill switch** → worker backs off, status line says so, a running action is unaffected. Test in Task 3 (`backs_off_on_503_and_resumes`).
5. **Log line containing `<script>` or very long text** → shown as plain text, message split under 16 KiB. Tests in Task 2 (`log_catch_up_is_split_under_blob_limit`) and Task 7 (`renders_log_as_text`).

---

### Task 1: Crypto core and shared test vectors

**Files:**
- Modify: `Cargo.toml` (add `ring = "0.17"`, `base64 = "0.23"`)
- Create: `src/remote/mod.rs`, `src/remote/crypto.rs`
- Modify: `src/main.rs` (`mod remote;`)
- Create: `relay/test-vectors.json`

**Interfaces:**
- Produces:
  - `pub struct Secret([u8; 32])` with `Secret::generate() -> Secret`, `Secret::from_b64(&str) -> Option<Secret>`, `Secret::to_b64(&self) -> String`; `Debug` prints `Secret(…)` only.
  - `pub enum Direction { ToPc, ToPhone }`
  - `pub struct Keys { pub box_to_pc: String, pub box_to_phone: String, .. }` with `Keys::derive(&Secret) -> Keys`, `Keys::seal(&self, Direction, &[u8]) -> String`, `Keys::open(&self, Direction, &str) -> Option<Vec<u8>>` (`None` for bad base64, wrong version, size > 16 384, failed tag).
  - `relay/test-vectors.json`: `{ "secret", "box_to_pc", "box_to_phone", "key_to_pc_hex", "key_to_phone_hex", "nonce_hex", "plaintext", "blob_to_pc" }`.

- [ ] **Step 1: Write failing tests** in `src/remote/crypto.rs` (`#[cfg(test)]`): `derivation_matches_vectors` (loads `relay/test-vectors.json` via `include_str!`, asserts both box IDs and both keys), `seal_open_round_trip`, `open_rejects_wrong_direction`, `open_rejects_unknown_version` (first byte `0x02`), `open_rejects_tampered_tag`, `open_rejects_oversize` (16 385 chars), `fixed_nonce_blob_matches_vector` (uses a `#[cfg(test)] fn seal_with_nonce`).
- [ ] **Step 2: Create the vectors** with a fixed secret (32 bytes `00..1f`) and fixed nonce (`000102…0b`); compute expected values once with Python `cryptography` or Node WebCrypto (not with the code under test), write them into the JSON.
- [ ] **Step 3: Run** `cargo test remote::crypto` → FAIL (not implemented).
- [ ] **Step 4: Implement** with `ring::hkdf` (`HKDF_SHA256`), `ring::aead::{LessSafeKey, AES_256_GCM}`, `ring::rand::SystemRandom`; base64url no padding via `base64::engine::general_purpose::URL_SAFE_NO_PAD`.
- [ ] **Step 5: Run** `cargo test remote::crypto` → PASS; `cargo deny check` → ok.
- [ ] **Step 6: Commit** `feat(remote): crypto core with shared test vectors`.

### Task 2: Protocol, allowlist and replay guard

**Files:**
- Create: `src/remote/protocol.rs`

**Interfaces:**
- Consumes: nothing from Task 1 (pure data).
- Produces:
  - `pub enum RemoteAction { Daily, AfkStages, LegendTrial, UnionCampaign, DurasTrials, Arena, SupremeArena, DreamRealm }` with `fn id(self) -> &'static str` (wire ids from spec §7), `fn from_id(&str) -> Option<Self>`, `fn action(self) -> crate::routine::Action`, `const ALL: [Self; 8]`.
  - `pub enum RemoteCommand { Watch { log_after: i64 }, Start(RemoteAction), Stop, LastDaily }`
  - `pub struct Incoming { pub id: [u8;16] (from b64), pub dev: String, pub challenge: Option<String>, pub command: RemoteCommand }`; `pub fn parse_incoming(plaintext: &[u8]) -> Option<Incoming>` (≤ 4 KiB, `dev` must match `^[0-9A-F]{4}$`, unknown `t`/`a` → `None`).
  - `pub struct ReplayGuard` with `new(rng)`, `current(&self) -> &str`, `rotate_if_due(&mut self, now: Instant)`, `accept(&mut self, &Incoming, now: Instant) -> bool` (Watch/LastDaily always true; Start/Stop need current or previous challenge and an unseen id; seen ids dropped when their challenge leaves the window).
  - Outgoing serde structs `StateMessage`, `LastDailyMessage`, `LogLine { n: u64, time: String, text: String }`, `Ack { id, ok, msg }` exactly as spec §6.3, with `s`, `q`, `time`, `ver`, `proto: 1`.
  - `pub fn split_state(base: StateMessage, log: &[LogLine], limit: usize) -> Vec<StateMessage>` so each serialized message, once sealed, stays under 16 384 chars (use plaintext limit 12 000 bytes).

- [ ] **Step 1: Write failing tests:** `allowlist_has_exactly_the_eight_ids`, `scans_and_fishing_are_not_mappable` (`from_id("fishing")`, `"hero_scan"`, `"guild_scan"` → `None`), `rejects_bad_dev_label`, `rejects_unknown_type`, `start_needs_current_or_previous_challenge`, `challenge_older_than_two_rotations_is_rejected`, `duplicate_command_id_is_rejected`, `stale_challenge_from_previous_session_is_rejected` (new `ReplayGuard` rejects a challenge from another guard), `watch_needs_no_challenge`, `log_catch_up_is_split_under_blob_limit` (300 lines of 200 chars, including `<script>`; every part sealed < 16 384 chars, no line lost or duplicated).
- [ ] **Step 2: Run** `cargo test remote::protocol` → FAIL.
- [ ] **Step 3: Implement** the types and functions above; `ReplayGuard` takes the time as a parameter so tests need no sleeping.
- [ ] **Step 4: Run** `cargo test remote::protocol` → PASS.
- [ ] **Step 5: Commit** `feat(remote): protocol, allowlist and replay guard`.

### Task 3: Relay client and worker loop

**Files:**
- Create: `src/remote/relay.rs`, `src/remote/worker.rs`

**Interfaces:**
- Consumes: `Keys`, `Direction` (Task 1); `parse_incoming`, `ReplayGuard`, `Incoming`, `RemoteCommand`, `StateMessage`, `split_state` (Task 2).
- Produces:
  - `pub trait Relay: Send { fn get(&mut self, box_id: &str, after: u64) -> Result<GetReply, RelayError>; fn put(&mut self, box_id: &str, blob: &str) -> Result<(), RelayError>; }`
  - `pub struct GetReply { pub msgs: Vec<(u64, String)>, pub last: u64, pub poll: PollHint }`, `pub struct PollHint { pub idle: Duration, pub active: Duration }` (clamped as in Global Constraints), `pub enum RelayError { RateLimited(Duration), Unavailable(Duration), Other(String) }`.
  - `pub struct HttpRelay` implementing `Relay` with the existing ureq agent pattern from `src/updater.rs` (`https_only`, `User-Agent: ADBHelper/<version>`, timeout 10 s, body capped at 256 KiB, POST JSON per spec §10.2).
  - `pub enum WorkerEvent { Command { id: [u8;16], dev: String, command: RemoteCommand }, Status(RemoteStatus) }`, `pub enum RemoteStatus { Connecting, Ok { phone_seen: Option<(String, Instant)> }, Backoff { until: Instant, reason: String } }`.
  - `pub enum AppUpdate { State(StateMessage), Log(Vec<LogLine>), Ack(Ack), LastDaily(LastDailyMessage) }`.
  - `pub struct RemoteHandle { pub events: Receiver<WorkerEvent>, pub updates: Sender<AppUpdate>, stop: Arc<AtomicBool>, .. }` with `RemoteHandle::start(secret: Secret, relay: Box<dyn Relay>, wake: impl Fn() + Send + 'static) -> RemoteHandle` and `RemoteHandle::stop(self)`.
  - `pub fn run_once(state: &mut WorkerState, relay: &mut dyn Relay, now: Instant) -> Duration` (one poll cycle, returns sleep time) so the loop is testable without threads.

- [ ] **Step 1: Write failing tests** with an in-memory `FakeRelay`: `delivers_valid_command_and_wakes_app`, `drops_forged_blob_silently`, `publishes_only_while_watched` (no `put` to `to-phone` before a `watch`, stops 60 s after the last one), `uses_poll_hint_idle_and_active`, `backs_off_on_503_and_resumes` (2 s, 4 s, … capped at 60 s, resets after success), `honours_retry_after_on_429`, `no_requests_after_stop`.
- [ ] **Step 2: Run** `cargo test remote::worker` → FAIL.
- [ ] **Step 3: Implement** `WorkerState` (cursors per box, watch deadline, `ReplayGuard`, session id, `q` counter, pending updates) and `run_once`; the thread calls `run_once` and sleeps on the stop flag in 100 ms slices.
- [ ] **Step 4: Run** `cargo test remote` → PASS.
- [ ] **Step 5: Commit** `feat(remote): relay client and worker loop`.

### Task 4: App integration (commands, log feed, minimized window)

**Files:**
- Modify: `src/app/mod.rs` (fields, `impl eframe::App` → add `fn logic`, move `receive_events`, `record_log` numbering), `src/app/run.rs:31` (`start_action` returns `Result<(), String>`), `src/app/dashboard.rs` (callers ignore the result as before; extract `request_stop(&mut self, source: StopSource)`)
- Create: `src/app/remote_bridge.rs`
- Modify: `locales/en.ftl`, `locales/de.ftl`

**Interfaces:**
- Consumes: `RemoteHandle`, `WorkerEvent`, `AppUpdate`, `RemoteAction`, protocol messages (Tasks 2–3).
- Produces:
  - `PlayerApp` fields: `remote: Option<RemoteHandle>`, `remote_status: RemoteStatus`, `log_counter: u64`, `remote_log: VecDeque<LogLine>` (last 300), `last_daily: Option<LastDailyMessage>`.
  - `fn handle_remote(&mut self)` in `remote_bridge.rs`, called from `logic` after `receive_events`.
  - `fn remote_state(&self) -> StateMessage` (busy, active action id, daily step + step labels, device connected/serial, `actions` with labels from `Action::label()`).
  - `tr!` ids: `remote-started-from-phone` (`label`, `dev`), `remote-stop-from-phone` (`dev`), `remote-error-busy`, `remote-error-not-running`, `remote-error-update-running`.

- [ ] **Step 1: Write failing tests** in `src/app/remote_bridge.rs` using a test-constructed `PlayerApp` (follow existing tests in `src/app/mod.rs:938`): `start_while_busy_returns_error_ack`, `start_without_device_returns_error_ack` (text = `app-run-connect-a-device-in-settings-first`), `stop_sets_cancel_flag_and_logs_dev_label`, `stop_when_idle_returns_error_ack`, `start_refused_while_update_installs` (spec §8.5; ack with `remote-error-update-running`), `last_daily_request_answers_with_result_or_none`, `log_lines_are_numbered_and_capped_at_300`, `daily_end_records_last_daily_result` (from `RoutineOutcome` via `failed_steps` + `RunActivity` counters).
- [ ] **Step 2: Run** `cargo test app::remote_bridge` → FAIL.
- [ ] **Step 3: Implement.** `start_action` returns the error it already sets in `action_error` (busy → `remote-error-busy`); Fishing is unreachable from remote because `RemoteAction` has no such variant. Implement `fn logic(&mut self, ctx, _frame)` calling `self.receive_events(ctx)` and `self.handle_remote()`; remove the call from `ui`. Every `record_log` also pushes a `LogLine` with the next number. Worker `wake` closure = `ctx.request_repaint()`.
- [ ] **Step 4: Run** `cargo test` → PASS (including `localization::tests`), `cargo clippy --all-targets -- -D warnings` → clean.
- [ ] **Step 5: Commit** `feat(remote): run phone commands through the dashboard paths`.

### Task 5: Settings section, secret storage, QR code

**Files:**
- Modify: `Cargo.toml` (`qrcodegen = "1.8"`), `src/app/saved_settings.rs` (`remote_enabled: bool`, serde default false), `src/app/settings_page.rs:81`, title bar in `src/app/mod.rs` (indicator)
- Create: `src/app/remote_settings.rs`, `src/remote/secret_store.rs`
- Modify: `locales/en.ftl`, `locales/de.ftl`

**Interfaces:**
- Consumes: `Secret`, `Keys` (Task 1), `RemoteHandle::start/stop`, `HttpRelay` (Task 3), `crate::credentials` (`save`/`load`).
- Produces:
  - `secret_store::load() -> Option<Secret>`, `secret_store::create() -> Result<Secret, String>` (overwrites), target name `ADBHelper Remote Control`, `user` field `remote`.
  - `fn pairing_url(secret: &Secret) -> String` = `https://dennis-guse.de/adbhelper/remote/#k=<b64>`.
  - `fn qr_texture(ctx, url) -> egui::TextureHandle` (qrcodegen, ECC Medium, 4-module quiet zone).
  - `tr!` ids (en/de): `remote-title`, `remote-switch`, `remote-how-to`, `remote-show-qr`, `remote-hide-qr`, `remote-copy-link`, `remote-new-code`, `remote-new-code-confirm`, `remote-status-none`, `remote-status-seen` (`dev`, `seconds`), `remote-status-backoff` (`reason`), `remote-unavailable-platform`, `remote-indicator`, `remote-bookmark-sync-note`.

- [ ] **Step 1: Write failing tests:** `remote_is_off_in_old_settings_files` (deserialize a `settings.json` without the field → false), `pairing_url_round_trips_secret`, `new_code_changes_mailbox_ids`.
- [ ] **Step 2: Run** `cargo test remote_settings saved_settings` → FAIL.
- [ ] **Step 3: Implement** the section per spec §8.1/§8.2: switching on loads or creates the secret and starts `RemoteHandle`; switching off stops it (secret kept); "Generate new code" asks for confirmation, creates a new secret, restarts the handle. QR hidden until "Show QR code". Indicator in the title bar while on. Non-Windows: switch disabled with `remote-unavailable-platform`.
- [ ] **Step 4: Run** `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo deny check` → all pass.
- [ ] **Step 5: Commit** `feat(remote): settings section with QR pairing and new-code button`.

### Task 6: PHP relay

**Files:**
- Create: `relay/public/api.php`, `relay/schema.sql`, `relay/config.example.php`, `relay/tests/relay_test.php`, `relay/README.md`
- Modify: `.gitignore` (`relay/config.php`, `relay/public/config.php`)

**Interfaces:**
- Consumes: the API contract in spec §10.2 and constants in Global Constraints.
- Produces: `POST api.php` with `op` `put`/`get`; `get` response includes `"poll":{"idle":15,"active":1}`; `config.php` defines `DB_DSN`, `DB_USER`, `DB_PASS`, `RELAY_ENABLED`, `POLL_IDLE`, `POLL_ACTIVE`; `api.php` looks for `config.php` one level above the web root first, then next to itself.

- [ ] **Step 1: Write failing test script** `relay/tests/relay_test.php` (CLI, runs `api.php` handler function against a local MariaDB): `put_then_get_returns_message`, `get_after_cursor_skips_old`, `invalid_box_is_400`, `oversize_is_413`, `expired_messages_are_not_served` (insert with `created = now-301`), `per_box_cap_keeps_200`, `box_write_limit_gives_429_with_retry_after`, `global_row_cap_gives_503`, `kill_switch_gives_503_retry_after_300`, `stores_only_hashed_box` (raw box string not in any column), `never_reads_remote_addr` (grep `REMOTE_ADDR` in `api.php` → none).
- [ ] **Step 2: Set up** MariaDB + PHP CLI in WSL Ubuntu (`sudo apt install php-cli php-mysql mariadb-server`), load `schema.sql`; run `php relay/tests/relay_test.php` → FAIL.
- [ ] **Step 3: Implement** `api.php`: structure the code as `handle(array $request, PDO $db, int $now): array{status,headers,body}` plus a thin entry point, so tests call `handle` directly. Prepared statements only, `display_errors=0`, no CORS headers, `Cache-Control: no-store`, cleanup per spec §10.4 on every request.
- [ ] **Step 4: Run** `php -l relay/public/api.php` and `php relay/tests/relay_test.php` → all PASS.
- [ ] **Step 5: Write** `relay/README.md`: step-by-step go-live checklist for Dennis (create DB in the panel → run `schema.sql` in phpMyAdmin → create `config.php` from the example on the server only → check Froxlor whether access logging can be switched off → FTPS upload of `relay/public/` to `/adbhelper/remote/` → open the page → test), each step one line.
- [ ] **Step 6: Commit** `feat(relay): PHP relay with TTL, hashed mailboxes and rate limits`.

### Task 7: Phone page

**Files:**
- Create: `relay/public/index.php`, `relay/public/app.js`, `relay/public/crypto.js`, `relay/public/i18n.js`, `relay/public/app.css`, `relay/public/manifest.webmanifest`, `relay/public/icon-192.png` (from existing `assets/` logo)
- Create: `relay/tests/crypto.test.mjs`, `relay/tests/render.test.mjs`

**Interfaces:**
- Consumes: `relay/test-vectors.json` (Task 1), API (Task 6), messages (spec §6.3).
- Produces (`crypto.js`, ES module): `deriveKeys(secretB64) -> Promise<{boxToPc, boxToPhone, keyToPc: CryptoKey, keyToPhone: CryptoKey}>`, `seal(key, direction, obj) -> Promise<string>`, `open(key, direction, blob) -> Promise<object|null>`. `app.js` exports `renderLog(container, lines)` for tests.

- [ ] **Step 1: Write failing tests:** `crypto.test.mjs` — `derives_vector_boxes`, `opens_vector_blob`, `rejects_tampered_blob`, `rust_and_js_agree` (open `blob_to_pc` from the vectors). `render.test.mjs` (minimal DOM stub) — `renders_log_as_text` (a line `<img src=x onerror=alert(1)>` ends up in `textContent`, no element created).
- [ ] **Step 2: Run** `node relay/tests/crypto.test.mjs` and `node relay/tests/render.test.mjs` → FAIL.
- [ ] **Step 3: Implement** per spec §9: `index.php` sends the headers from §9.1 and the static HTML (no inline script/style); keys non-extractable; secret from `#k=` else localStorage; device label 4 hex once in localStorage; polling 1 s while visible, `watch` on visible and every 20 s, poll hint respected; state `s`/`q` check; Start/Stop disabled until a fresh challenge, ack timeout 15 s; "No answer for 45 s" text; "Forget this PC"; proto mismatch texts; en/de by `navigator.language`. Manifest without `start_url` override issues: set `"start_url": "."` only if the hand test in Task 8 shows the fragment survives; otherwise omit `start_url`.
- [ ] **Step 4: Run** both node tests → PASS; open `index.php` via `php -S localhost:8080 -t relay/public` in WSL against the local relay and check the browser console shows no CSP violation.
- [ ] **Step 5: Commit** `feat(relay): phone page with WebCrypto and strict CSP`.

### Task 8: Docs, privacy text, end-to-end check

**Files:**
- Create: `relay/PRIVACY.de.md` (the §11 text with the §13 hoster sentence)
- Modify: `README.md` (short "Remote control" section, English, incl. bookmark-sync note), `ROADMAP.md` if it lists features

- [ ] **Step 1: Local end-to-end** (no live server): run the relay with `php -S` in WSL, point a debug build at it via a `#[cfg(debug_assertions)]` env var `ADBHELPER_RELAY_URL` (ignored in release builds), pair a desktop browser, start/stop an action. **Emulator hand test only after Dennis's go.** Include: window minimized during the run, PC restart with commands still in the relay.
- [ ] **Step 2: Run** `scripts/Build-Release.ps1` checks (fmt, clippy `-D warnings`, `cargo deny check`, tests) → all pass. Clean the WSL disk afterwards if a large build ran there.
- [ ] **Step 3: Commit** `docs(remote): README section and privacy text`.
- [ ] **Step 4: Hand over to Dennis:** go-live checklist in `relay/README.md` (DB, config, Froxlor log check, FTPS upload, privacy page) — each external step only with his OK; phone hand tests on Android Chrome and iOS Safari (bookmark + home-screen icon); release only after the relay is live and tested.
