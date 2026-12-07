# Remote Control (Fernsteuerung) – Design

Status: 2026-12-06, approved by Dennis. Builds on v0.7.5 (`main`). The questions in §13 are still open; the start values stand until they are answered.

Calls made while writing this document (not decided by Dennis) are marked **[call]**.

## 1. Why

Dennis wants to control ADBHelper from his phone as if he were sitting at the PC: start and stop the Daily and single actions, see what is running, follow the same Activity panel the PC shows, and see how the last Daily went. ADBHelper is public, so this has to work for **every** user, with no VPN, no port forwarding and no extra software, and it must never become a way into anyone's PC.

## 2. Goals, non-goals, anti-goals

### Goals

- A phone web page that shows: emulator connected or not, the running action and Daily step, the PC's Activity panel (current or last game mode and the counters per mode), the result of the last Daily; and lets the user start the Daily or a single action and stop it.
- Works behind CGNAT/DS-Lite, on mobile data, without installing anything on the phone.
- Pairing by QR code; access by a per-installation key (a token, not a login).
- End-to-end encrypted and authenticated. The relay sees only opaque blobs.
- GDPR-compliant: the relay keeps nothing but encrypted messages for a few minutes.

### Non-goals (PC only for now)

- Comp Builder, Hero Box, settings, updates, game accounts, Daily editor, scans, Fishing.
- Push notifications, multiple-PC switcher UI, user accounts, PIN or second factor.

### Anti-goals (would be a failure even if it "works")

- Any open port, listener or inbound connection on the PC.
- Any command that reaches files, a shell, ADB directly, settings or the updater.
- The relay operator (Dennis) or anyone who breaks into the relay being able to read content or issue commands.
- Any network traffic for this feature while it is switched off.
- Third-party scripts, fonts, CDNs, trackers or cookies on the phone page.

## 3. Constraints

- Relay: shared webspace at webspace.bz (dennis-guse.de, nginx, PHP + MySQL, upload via FTPS). No long-running processes, no WebSockets, no cron assumed → both sides poll.
- ADBHelper: Rust, egui/eframe 0.37, `ureq` 3 with rustls (HTTPS only), all UI texts via `tr!` (en/de), `cargo clippy -D warnings`, licenses checked by `cargo deny` against `deny.toml`.
- No secret ever in the repo. The repo is public; the relay source lives in it too, its DB config does not.
- Push, FTPS upload and release only with Dennis's explicit OK.
- ADBHelper ships for Windows only (installer, Credential Manager, OCR via WinRT). The remote feature is therefore Windows-only too; the non-Windows `credentials.rs` stub just keeps the switch disabled.

## 4. Approaches

| | Approach | Trade-off | Verdict |
|---|---|---|---|
| **A** | **Encrypted relay on Dennis's webspace**, both sides poll over HTTPS, content end-to-end encrypted | Works everywhere, no third party, ~1 s latency, some load on the webspace | **Chosen by Dennis** |
| B | Local web server in ADBHelper, phone connects directly (LAN or port forwarding) | No relay, but needs an open port, fails behind CGNAT, only works in the home network | Rejected: violates "no open ports" and "every user" |
| C | Third-party broker (public MQTT, Firebase, ntfy) | No own server, but a third party sees metadata, extra GDPR processor, dependency on their terms | Rejected: GDPR and trust |

## 5. Overview

```text
Phone browser                      Relay (PHP+MySQL)                    ADBHelper (PC)
static page + JS     --HTTPS-->    api.php: put/get opaque blobs  <--HTTPS--   remote worker thread
(key in URL fragment               in two mailboxes per install,            (outbound only, polls)
 + localStorage)                    TTL 5 min, no IPs, no logs
```

Two mailboxes per installation: **to-PC** (commands) and **to-phone** (state with the activity, acknowledgements). Mailbox IDs and keys are derived from one random secret that exists only on the PC and on paired phones.

## 6. Cryptography and message format

### 6.1 Secret and derived values

- `S` = 32 random bytes from the OS CSPRNG, created when the user first switches remote control on, and again on "Generate new code".
- Derivation: HKDF-SHA256, `ikm = S`, `salt = "adbhelper-remote-v1"`, 32-byte outputs:

| info string | Value | Use |
|---|---|---|
| `box-to-pc` | `B_pc` | mailbox ID for commands |
| `box-to-phone` | `B_phone` | mailbox ID for state |
| `key-to-pc` | `K_pc` | AES-256-GCM key, phone → PC |
| `key-to-phone` | `K_phone` | AES-256-GCM key, PC → phone |

- Mailbox IDs go over the wire as base64url without padding (43 chars). The relay stores only `SHA-256(mailbox ID)`.
- Separate keys and mailboxes per direction: a message can never be reflected into the other direction.
- **[call] AEAD = AES-256-GCM**, because the browser's WebCrypto has AES-GCM and HKDF built in (no JS crypto library needed) and ADBHelper already ships `ring` (via rustls), which has both. No new crypto crate in Rust.
- **[call] "Signed" = AEAD authentication with the shared key.** Both ends hold `S`, so a public-key signature would add nothing: anyone who could forge a signature already has `S`. The GCM tag proves the message came from a holder of `S` and was not changed.

### 6.2 Wire format (what the relay stores)

```text
blob = base64url( 0x01 || nonce[12] || ciphertext || tag[16] )
AAD  = "adbhelper-remote-v1/to-pc"   or   "adbhelper-remote-v1/to-phone"
```

- `0x01` = format version. Unknown versions are dropped.
- **[call] Nonce = 12 random bytes** per message. Several phones share the key and the page can reload at any time, so a counter-based nonce would need shared state; with random nonces a collision is negligible at this message volume (2^32 messages per key ≈ 136 years at 1 msg/s), and "Generate new code" resets the key anyway.
- Max blob size: 16 KiB after base64. The PC keeps every plaintext within 12 000 bytes (`MAX_OUTGOING_PLAINTEXT`); a `state` that would be larger drops the oldest inactive activity cards first (see §6.3).

### 6.3 Plaintext (JSON inside the ciphertext)

Phone → PC (`to-pc`):

```json
{ "t": "start", "id": "<16 random bytes b64url>", "ch": "<challenge>", "dev": "7F3A", "a": "daily" }
```

| `t` | Fields | Needs valid challenge |
|---|---|---|
| `watch` | – | no |
| `start` | `a` (action id, see §7) | yes |
| `stop` | – | yes |
| `last_daily` | – | no |

- `dev` = random 4-hex-digit label the page creates once and keeps in localStorage. ADBHelper writes it into the PC log for every start/stop ("Daily started from phone 7F3A"), so a stranger's phone shows up. Not an identity, not trusted for anything.

PC → phone (`to-phone`):

```json
{ "t": "state", "s": "<session>", "q": 42, "time": 1765000000000, "ver": "0.8.0", "proto": 1,
  "ch": "<challenge>", "device": { "connected": true, "name": "127.0.0.1:16384" },
  "busy": true, "action": "daily", "daily": { "step": 3, "steps": ["AFK Stages", "..."] },
  "actions": [ { "id": "daily", "label": "Daily" }, "..." ],
  "activity": { "header": "CURRENT GAME MODE", "mode": "AFK Stages", "mode_is_label": true, "sub": null,
    "cards": [ { "label": "AFK Stages", "active": true,
                 "metrics": [ { "label": "ATTEMPTS", "value": "12" }, { "label": "CLEARED", "value": "9" } ],
                 "note": null }, "..." ] },
  "acks": [ { "id": "<cmd id>", "ok": false, "msg": "Another action is running." } ] }
```

and `{ "t": "last_daily", "s", "q", ... "result": { "finished": "...", "stopped": false, "steps": [ { "label", "ok", "error" } ], "stats": [ { "mode", "attempts", "cleared", "wins", "losses" } ] } }`.

- `actions` and all labels come from the PC in the PC's language (`tr!`), so the phone matches what the PC shows.
- `activity` is the PC's Activity panel as display-ready text, built by the same function (`activity_view` in `src/activity.rs`) that the Windows panel draws from, so the two cannot drift: `header` is "CURRENT GAME MODE" while a run is going, otherwise "LAST GAME MODE"; `mode` is the mode label (`mode_is_label: true`), "Opening game mode …" with the target in `sub`, or "No mode started yet"; `cards` has one entry per mode of the run in the panel's order, with `active` for the mode that is running and the panel's counters as `label`/`value` pairs (values already formatted), plus `note` for the reason Diamond Hourglasses stopped. All texts are in the PC's UI language. There is no log on the phone; the PC log window and the log file stay on the PC.
- If a `state` would exceed 12 000 bytes, the PC drops the inactive cards of the modes that appeared first in the run, then (only if still needed) the remaining ones. The running mode's card goes last.

### 6.4 Replay protection

- **Commands (phone → PC), clock-free challenge:** the PC creates a random 16-byte challenge at start and every 30 s, and puts the current one in every `state`. A `start`/`stop` is accepted only if `ch` equals the current or the previous challenge (so at most ~60 s old) **and** its `id` has not been seen before (the PC keeps the IDs seen during the lifetime of those two challenges). Everything else is dropped silently (only a debug counter). A replayed command is therefore rejected after ~60 s at the latest and immediately if within that window. A restarted PC has new challenges, so old commands still sitting in the relay are dead.
- **[call] Why not timestamps:** phone and PC clocks may differ; the challenge needs no clock.
- **State (PC → phone):** `s` = random session ID per ADBHelper start, `q` = counter per message. The phone drops any message with `q` ≤ the last seen `q` of that session. A replayed old session can at worst show stale state; the page shows "updated X s ago" from the PC's `time`.

### 6.5 What the PC accepts

The remote worker parses only: valid base64url → version byte `0x01` → GCM open with `K_pc` and the to-pc AAD → JSON with a size cap → one of the four `t` values → typed Rust enum. Unknown fields are ignored, unknown `t` or action IDs are dropped. No string from the phone reaches a path, a command line, ADB, the log as code, or settings; the only string echoed is the 4-hex `dev` label after validation (`[0-9A-F]{4}`).

## 7. Command allowlist

Remote commands map to a fixed Rust enum, nothing else:

```text
RemoteCommand::Watch
RemoteCommand::Start(RemoteAction)
RemoteCommand::Stop
RemoteCommand::LastDaily
```

`RemoteAction` (wire id → `routine::Action`), exactly the run buttons on the PC dashboard minus scans and Fishing:

| id | Action |
|---|---|
| `daily` | `Daily` (the user's saved Daily routine) |
| `afk_stages` | `AfkStages` (uses the saved Season/Normal selection) |
| `legend_trial` | `SeasonLegendTrial` |
| `union_campaign` | `UnionCampaign` |
| `duras_trials` | `DurasTrials` |
| `arena` | `Arena` |
| `supreme_arena` | `SupremeArena` |
| `dream_realm` | `DreamRealm` |

- **Excluded on purpose:** `HeroScan`, `GuildScan` (write export files on the PC), `Fishing` (needs the confirmation dialog on the PC), all Hero Box/Comp Builder/settings/update functions.
- Start uses the PC's saved settings for that action, exactly like the PC button. The phone cannot change any setting.

## 8. ADBHelper side

### 8.1 Settings page

New section "Remote control" in `src/app/settings_page.rs` (all texts `tr!`, en + de):

- Switch "Remote control" (default **off**). Stored in `settings.json` as `remote_enabled: bool` (`#[serde(default)]`, so old files stay valid).
- When on: a "Show QR code" button (QR hidden by default, so it is not visible in screenshots or screen shares by accident), the link as text with a "Copy" button for users who cannot scan, a short how-to (scan, then bookmark or add to home screen), a status line ("Phone 7F3A seen 12 s ago" / "No phone yet"), and a "Generate new code" button with a confirm ("All paired phones will be disconnected").
- A small indicator in the title bar while remote control is on, so it is never forgotten.
- **[call] QR code crate: `qrcodegen`** (MIT, no dependencies), rendered into an egui texture.

### 8.2 Secret storage

- `S` lives in the Windows Credential Manager through the existing `src/credentials.rs` (target name `ADBHelper Remote Control`), never in `settings.json`, never in the log.
- "Generate new code" overwrites it. Switching off keeps it, so phones keep working when switched on again. **[call]**
- **[call]** On non-Windows builds `credentials.rs` has no store; remote control is shown as unavailable there in v1.

### 8.3 Remote worker

- New module `src/remote/` (`crypto.rs`, `protocol.rs`, `worker.rs`). One background thread, started when the switch goes on, stopped (and joined or detached) when it goes off. While off: no thread, no request.
- HTTP with the existing `ureq` setup (`https_only`, `User-Agent: ADBHelper/<version>`, no other headers), timeouts 10 s, response body capped at 256 KiB. Relay base URL is a constant (`https://dennis-guse.de/adbhelper/remote/api.php`), not configurable.
- The worker sends validated `RemoteCommand`s to the app over a channel and calls `ctx.request_repaint()`. The app sends `RemoteUpdate`s (state snapshot including the activity view, acks, last-Daily result) back over a second channel.
- Errors (relay down, 429, 503) are retried with backoff (2 s, 4 s, … max 60 s) and shown in the status line; they never stop the app or a running action.

### 8.4 Minimized window (important finding)

Today `receive_events` runs inside `App::ui`, and the code comment in `src/app/mod.rs` already notes the event queue is drained "much later, for example while it is minimized". eframe 0.37 does not run `ui` while the window is minimized, but it does run `App::logic` (also on `request_repaint` from another thread). So:

- Move event draining (`receive_events`) and the handling of remote commands into `App::logic`. Then commands from the phone are acted on, and the state and activity reach the phone, while ADBHelper is minimized, which is exactly the use case.
- `start_action` must not touch UI state that needs a frame; it does not today (it sets fields and spawns the worker), but the builder must confirm.

### 8.5 Executing commands

- `Start(a)`: calls the same `start_action(a)` as the PC button, which keeps all guards (busy, no device, empty Daily, invalid settings). `start_action` currently returns `()` and fails silently when busy; it gets a result (`Ok` / error text) so the phone receives a meaningful ack. The PC log gets "‹label› started from phone ‹dev›".
- `Stop`: same as the PC Stop button (`stage_cancel.store(true)`), logs "Stop requested from phone ‹dev›".
- Both are refused with an ack while the PC shows a modal that a start would conflict with (e.g. the updater is installing). **[call]**

### 8.6 What the PC publishes

- The PC publishes to `to-phone` **only while a phone is watching**: after a `watch`, for 60 s. The page sends `watch` every 20 s while it is visible. Nobody watching → no state traffic.
- While watched: a `state` message when something changed (at most one per second), otherwise a heartbeat every 10 s (carries the rotating challenge).
- Activity: the app hands the worker a new `state` whenever the activity view differs from the one last sent, at most once per second; changes to anything else in the state (a start, the end of a run after a stop, device, Daily step) go out at once together with the current activity. A fresh `watch` is answered with the current state right away.
- Last Daily: kept in memory from the end of the last Daily run in this ADBHelper session (step results from `failed_steps`/`RoutineOutcome`, stats from `RunActivity`). **[call]** Not persisted across restarts in v1; the phone shows "No Daily since ADBHelper started".

## 9. Phone web page

### 9.1 Files and delivery

- Served from `https://dennis-guse.de/adbhelper/remote/`: `index.php` (only emits the HTML with security headers), `app.js`, `app.css`, `manifest.webmanifest`, an icon. No external resource of any kind.
- **[call] `index.php` instead of `index.html`** so the security headers do not depend on nginx config access on shared hosting.
- Headers:

```text
Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:;
  connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'
Referrer-Policy: no-referrer
X-Content-Type-Options: nosniff
Permissions-Policy: camera=(), microphone=(), geolocation=()
Cache-Control: no-store
```

- No inline scripts or styles, no `eval`, no `innerHTML`: every text from the PC (activity, labels, errors) is set with `textContent`.
- UI texts of the page itself in English and German, chosen by `navigator.language`.

### 9.2 Pairing and storage

- QR/link: `https://dennis-guse.de/adbhelper/remote/#k=<base64url S>`. The fragment is never sent to the server.
- On load the page takes `S` from the fragment (or, if absent, from localStorage), stores it in localStorage, derives `B_*` and `K_*` with WebCrypto, and keeps the keys as non-extractable `CryptoKey`s.
- The fragment stays in the URL so a bookmark or home-screen icon opens the right PC even where the home-screen app has its own storage (iOS). The builder must test bookmark and home-screen icon on Android Chrome and iOS Safari.
- "Forget this PC" button: clears localStorage and leaves the page.

### 9.3 Behaviour

- Polls `to-phone` every 1 s while the page is visible (Page Visibility API); stops when hidden; sends `watch` on becoming visible and every 20 s.
- Shows: connection line ("ADBHelper 0.8.0 · updated 2 s ago" or "No answer from ADBHelper for 45 s – is it running with remote control on? Was a new code generated?"), emulator status, running action and Daily step, Start buttons (from `actions`) and Stop, the activity as cards like on the PC (a card with the current or last game mode, then one card per mode with "label value" rows, the running mode highlighted; before the first state it shows the PC's empty text "No mode started yet"), last Daily result.
- Start/Stop buttons are disabled until a fresh `state` (with challenge) has arrived; after a click they wait for the ack (timeout 15 s → "No confirmation").
- If `proto` is newer than the page knows: "Please reload the page"; if older: "Please update ADBHelper".

### 9.4 Look

Mobile-first single column, dark theme consistent with ADBHelper's design tokens. The look is the builder's call within that.

## 10. PHP relay

### 10.1 Files

In the repo under `relay/` (deployed by FTPS to `/adbhelper/remote/`): `api.php`, `config.example.php`, `schema.sql`, `README.md`. The real config (DB credentials) is created on the server only, is git-ignored, and `api.php` finds it by walking up its parent folders for `adbhelper-relay-config.php` (so it can sit above the web root), falling back to `config.php` next to `api.php`.

### 10.2 API

One endpoint, `POST api.php`, `Content-Type: application/json`, body ≤ 20 KiB. Mailbox IDs travel only in the POST body, never in the URL, so they cannot end up in any access log.

| Request | Response |
|---|---|
| `{"op":"put","box":"<43 chars>","msg":"<blob>"}` | `200 {"id":123}` |
| `{"op":"get","box":"<43 chars>","after":120,"r":"pc"}` | `200 {"msgs":[{"id":121,"msg":"..."}],"last":123}` (max 50, ascending) |

`r` is optional and only feeds the usage counts (§10.7): ADBHelper sends `"pc"`, the phone page `"phone"`. A missing or unknown value is ignored; the request works the same.

- Errors: `400` (bad JSON, box not `^[A-Za-z0-9_-]{43}$`, msg not base64url or too large), `405`, `413`, `429` with `Retry-After`, `503` when the global cap is reached. Error bodies are fixed short strings; PHP errors never reach the client (`display_errors=0`).
- No CORS headers (the page is same-origin; other sites' pages cannot read responses). `Cache-Control: no-store`.
- All SQL via prepared statements. No sessions, no cookies, `$_SERVER['REMOTE_ADDR']` is never read.
- Reading does not delete: several phones read the same mailbox; each client keeps its own `after` cursor. On first poll a client uses `after=0`.

### 10.3 MySQL tables

```sql
CREATE TABLE relay_message (
  id      BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  box     BINARY(32)      NOT NULL,           -- SHA-256 of the mailbox ID
  created INT UNSIGNED    NOT NULL,           -- unix seconds
  body    VARBINARY(12300) NOT NULL,          -- decoded blob
  KEY box_id (box, id),
  KEY created (created)
) ENGINE=InnoDB;

CREATE TABLE relay_rate (
  box     BINARY(32)       NOT NULL,          -- SHA-256 of the mailbox ID, or 32 zero bytes = global
  minute  INT UNSIGNED     NOT NULL,          -- unix time / 60
  `reads`  INT UNSIGNED     NOT NULL DEFAULT 0,
  `writes` INT UNSIGNED     NOT NULL DEFAULT 0,
  PRIMARY KEY (box, minute)
) ENGINE=InnoDB;
```

### 10.4 TTL and cleanup

- **TTL 5 minutes.** On every request (cheap, indexed): `DELETE FROM relay_message WHERE created < now-300 LIMIT 500` and `DELETE FROM relay_rate WHERE minute < now/60-2 LIMIT 500`. `get` additionally filters `created >= now-300`, so an expired message is never served even before it is deleted.
- Per mailbox at most 200 messages; on `put` the oldest beyond that are deleted.

### 10.5 Rate limiting without IPs

Counted per hashed mailbox and per minute in `relay_rate` (`INSERT … ON DUPLICATE KEY UPDATE`), plus one global row:

| Limit | Start value **[call]** | Reason |
|---|---|---|
| reads per mailbox per minute | 600 | PC + up to 5 phones polling at 1/s with headroom |
| writes per mailbox per minute | 120 | state at most 1/s plus commands |
| writes, all mailboxes, per minute | 6 000 | protects the shared host from flooding with random mailbox IDs |
| reads, all mailboxes, per minute | 30 000 | caps the PHP/MySQL load from idle polling of many PCs; over it → `429` with `Retry-After` |
| rows in `relay_message` | 20 000 | storage cap: worst case 20 000 × 12 KB ≈ 240 MB, typical rows are far smaller; builder adjusts to the webspace quota |

The constants sit at the top of `api.php`. Without IPs, a flood of random mailbox IDs can hit the global caps and make the service unavailable for everyone for a minute; it cannot read, forge or delete anyone's messages. Accepted residual risk (availability only).

### 10.6 Load

- **[call] Server-side poll hint:** every `get` response carries `"poll": {"idle": 15, "active": 1}` (seconds). ADBHelper and the page use these values, clamped to 1–60 s idle and 1–10 s active. So Dennis can slow all clients down by editing one constant on the server, without a release.

Per user with remote control on: PC idle ~0.07 req/s (polls `to-pc` every 15 s while nobody watches, see §13, every 1 s for 60 s after a `watch`), plus about 2 req/s while a phone is watching (PC get+put, phone get). **[call]** The 15 s idle poll means a phone's first `watch` can take up to 15 s to "wake" the PC; afterwards everything runs at ~1 s.

### 10.7 Admin page and usage counts (added 2026-12-07)

`admin.php` next to `api.php`: an on/off switch and usage numbers for Dennis. `noindex`, same strict CSP as the phone page, no JavaScript (POST forms).

- **Login:** password only; the config holds `ADMIN_PASS_HASH` (`password_hash`), made locally by `relay/tools/make_admin_password.php`, which writes the password only to the git-ignored `relay/tools/admin-password.txt` and prints the hash line. After 8 failed logins within 15 minutes the login is locked for everyone for the rest of that window, even with the right password. Check, verify and record run under a MySQL named lock (`GET_LOCK`), so parallel attempts cannot slip past the count. The count is global (table `relay_admin_fail`, timestamps only), because the page, like `api.php`, never reads or stores IP addresses. Without the database the login fails closed. Session cookie `adbh_admin` (technically necessary, admin page only; the relay and the phone page set none): path of the folder, `HttpOnly`, `Secure`, `SameSite=Strict`, new ID after login, 30 minutes idle timeout (`session.gc_maxlifetime` set above it); a CSRF token on every POST (login included); logout button.
- **Switch:** "off" writes the empty file `relay-off.flag` next to `api.php`, "on" deletes it. `api.php` checks it with one `is_file` on that fixed path before the config lookup and before any database connection, and answers `503 {"error":"disabled"}` with `Retry-After: 300` (same as `RELAY_ENABLED=false`). nginx may serve the file; it is empty. `RELAY_ENABLED` in the config stays as a second, hard switch that the page shows but cannot change. If PHP cannot write the folder, the page says so and points to `RELAY_ENABLED`.
- **Usage counts, numbers only:**
  - Table `relay_seen (dev, role, minute)`: one row per polling client and role, `minute` = last seen. `dev` is HMAC-SHA256 of the **raw mailbox ID** with a random 32-byte salt of the current UTC day (`relay_salt`). It cannot be joined to `relay_message`/`relay_rate`: those hold SHA-256 of the ID, from which `dev` cannot be computed, and the salt changes daily. **[call]** Salt kept in the database (random, deleted when its day is over) rather than derived from a config secret: once deleted, nobody, not even with the config, can recompute old keys. A row is used for a few minutes and deleted at the latest by the next request to the relay: the first `get` and the first `put` of each minute run the clean-up (`relay_stats_prune`), so after an idle spell the very next request deletes expired client rows, past salts and hours older than 14 days. Opening the admin page runs the same clean-up. Switching the relay off on the admin page deletes all client rows and salts at once, because while it is off no request reaches the database.
  - "Now": distinct PCs and phones seen in the current or previous minute, and the requests of the last full minute (the global `relay_rate` row). Phones of one PC share a mailbox, so they count once.
  - Table `relay_stat_hour (hour, pcs, phones, rpm)`: per hour the peaks of those three numbers, counts only; rows older than 14 days are deleted.
  - Cost per counted `get`: one salt read and one upsert. The first `get` of each minute folds the finished minute into its hour (peaks via `GREATEST`, so a repeat is harmless); no cron job. Errors in the counting are swallowed: the relay keeps working even before the new tables exist.

## 11. Privacy text (section for the privacy policy on dennis-guse.de)

Draft in German, as the site's privacy policy is German; the sentence in brackets is defined in §13.

> **Fernsteuerung von ADBHelper**
>
> ADBHelper ist ein kostenloses Programm. Wenn Sie in ADBHelper die Funktion „Fernsteuerung" einschalten, tauschen Ihr PC und Ihr Smartphone über einen Weiterleitungsdienst (Relay) auf dieser Website Nachrichten aus, damit Sie ADBHelper vom Smartphone aus starten, stoppen und beobachten können. Solange die Funktion ausgeschaltet ist, baut ADBHelper dafür keine Verbindung auf.
>
> Die Nachrichten sind Ende-zu-Ende verschlüsselt. Der Schlüssel wird ausschließlich auf Ihrem PC erzeugt und gelangt über den QR-Code direkt auf Ihr Smartphone; er wird nie an diesen Server übertragen. Wir können den Inhalt der Nachrichten deshalb nicht lesen.
>
> Das Relay speichert ausschließlich die verschlüsselten Nachrichten, eine aus dem Schlüssel abgeleitete und zusätzlich gehashte Postfachkennung sowie den Zeitpunkt des Eingangs. Jede Nachricht wird nach spätestens 5 Minuten nicht mehr ausgeliefert und bei der nächsten Anfrage an das Relay endgültig gelöscht. Das Relay speichert keine IP-Adressen und kennt keine Benutzerkonten. Das Relay und die Webseite der Fernsteuerung setzen keine Cookies; nur die Anmeldeseite der Verwaltung (für den Betreiber) setzt ein technisch notwendiges Sitzungs-Cookie. Außerdem zählt das Relay, wie viele Geräte es nutzen: Dafür wird eine weitere, täglich neu gesalzene Kennung nur wenige Minuten verwendet und spätestens bei der nächsten Anfrage an das Relay endgültig gelöscht. Die stündlichen Zahlen (ohne personenbezogene Daten) werden 14 Tage aufbewahrt und danach ebenfalls bei der nächsten Anfrage an das Relay gelöscht. [Hoster-Satz aus §13, entfällt, wenn die Protokollierung abgeschaltet ist.]
>
> Die Webseite der Fernsteuerung speichert den Schlüssel im lokalen Speicher Ihres Browsers (localStorage), damit Sie die Verbindung nicht bei jedem Aufruf neu herstellen müssen. Diese Speicherung ist für die von Ihnen ausdrücklich gewünschte Funktion unbedingt erforderlich (§ 25 Abs. 2 Nr. 2 TDDDG). Mit „Diesen PC vergessen" auf der Seite löschen Sie ihn.
>
> Rechtsgrundlage der Verarbeitung ist Art. 6 Abs. 1 lit. f DSGVO; unser berechtigtes Interesse ist die Bereitstellung der von Ihnen eingeschalteten Funktion. Sie können die Fernsteuerung jederzeit in ADBHelper ausschalten; mit „Neuen Code erzeugen" werden alle gekoppelten Geräte getrennt.
>
> Verantwortlich: Dennis Guse, Fischbeker Str. 2a, 23869 Elmenhorst.

The English README/wiki gets a short matching explanation (no legal text).

## 12. Threat model

| Threat | What an attacker gets | Countermeasure | Residual risk |
|---|---|---|---|
| **Relay compromised** (webspace hacked, DB dump, malicious operator) | Encrypted blobs, hashed mailbox IDs, timing and size | E2E AEAD; key never on the server; hashed box IDs (a DB dump alone does not even give writable mailbox IDs); PC accepts only authenticated, allowlisted commands | Attacker who controls `api.php` sees live mailbox IDs in requests and can drop or delay messages (availability) and **can serve a malicious phone page** that steals `S` from the fragment. See below. |
| **Malicious phone page** (part of the relay compromise) | `S` of every phone that opens the page while it is compromised → remote control of those PCs, limited to the allowlist | Page has no third-party code; files are deployed only by Dennis via FTPS; allowlist means the worst case is starting/stopping game automation, never files or shell | Real. The user's lever is "Generate new code". **[call]** Subresource-integrity or a page hash pinned in ADBHelper does not help, because the browser loads the page from the server; accepted. |
| **QR/link leaked** (screenshot, screen share, chat) | Full remote control within the allowlist, until a new code is generated | QR hidden behind "Show QR code"; PC logs every remote start/stop with the phone label; status line shows when a phone was last seen; "Generate new code" locks everyone out | Damage is bounded by the allowlist (game automation only). |
| **Phone lost/stolen** | Same as leaked QR, if the phone is unlocked | "Generate new code" on the PC; "Forget this PC" on the phone | Bookmark sync (Chrome/iCloud) also copies the link with the key to the user's other devices; documented in the how-to. |
| **Replay** | – | Challenge (≤ ~60 s) + command-ID dedup for commands; session + counter for state | None relevant. |
| **Forged / modified messages** | – | AES-GCM tag with direction-specific key and AAD; unknown versions/types dropped | None. |
| **Brute force on mailbox ID** | Would allow writing junk into a mailbox (not reading content, not forging commands) | 256-bit IDs derived from `S` → infeasible; per-mailbox rate limit | None. |
| **Flooding the relay** | Service unavailable for a while | Size limits, TTL, per-mailbox and global caps | Availability only, accepted (see §10.5). |
| **Admin page attacked** (password guessing, CSRF, stolen session) | Switch the relay off or on; see usage numbers (no message data, no keys) | Strong random password, only its hash on the server; global lockout after 8 failures in 15 min; `SameSite=Strict` + CSRF token; `HttpOnly`/`Secure` cookie; 30 min idle timeout | A guesser can keep the login locked for everyone (Dennis then uses `RELAY_ENABLED` or empties `relay_admin_fail` in phpMyAdmin). Availability only. |
| **XSS on the page** | Would steal `S` from the page | Strict CSP without `unsafe-inline`; no `innerHTML`; no third-party code; all PC text via `textContent` | Low. |
| **Attack on the PC through the relay** | – | Outbound HTTPS only, no listener; fixed relay URL; response size cap; parse only after AEAD verification; typed enum; no phone string reaches a path, shell, ADB or settings | None known. |
| **Network observer / TLS** | Metadata (that a PC talks to dennis-guse.de) | HTTPS only (rustls, webpki roots), content E2E anyway | Metadata visible to the ISP, like any website. |

## 13. Hosting facts and decisions after the builder check

Dennis could not answer the two hosting questions (load limits, access logs); the database does not exist yet. What was found (2026-12-06):

- `webspace.bz` shows only a Froxlor 2.3.16 login; no own Impressum, AGB, privacy policy or FAQ was found. A similarly named provider, webspace-verkauf.de, states in its FAQ that access logs contain the IP, that the IP's last octet is zeroed after 24 hours, and that logs are deleted after at most 7 days; it is **not confirmed** that this is the same company.
- No numeric limits (PHP workers, DB connections, CPU) were found. The webspace-verkauf.de AGB only require "fair use" and forbid scripts that disturb the server.

Decisions **[call]**, since the facts stay unknown:

1. **Assume the host logs every request with IP.** The relay design already keeps mailbox IDs out of URLs (POST body only), so such logs contain only IP, time and `api.php`. The privacy text gets the hoster sentence in its general form (below); before go-live Dennis checks in the Froxlor panel whether logging for the domain can be switched off, and if so the sentence is dropped.
2. **Conservative start values:** idle poll **15 s** instead of 5 s (a phone's first contact can take up to 15 s), global read cap 30 000/min, plus a **server kill switch**: a constant `RELAY_ENABLED` in `config.php`; when false every request returns `503` with `Retry-After: 300`, and clients back off. Together with the poll hint (§10.6) this lets Dennis throttle or stop the load without a release.
3. **The database is created by Dennis** in the hosting panel; `config.php` with its login is written on the server only. The relay README carries a step-by-step checklist.

Hoster sentence for §11: *„Beim Aufruf dieser Website verarbeitet unser Hosting-Anbieter technisch bedingt Ihre IP-Adresse und speichert sie in Server-Logdateien; auf Inhalt und Dauer dieser Protokollierung haben wir nur eingeschränkten Einfluss. Die Postfachkennung und der Inhalt der Nachrichten werden nicht protokolliert.“*

## 14. Out of scope

- Everything in §2 non-goals.
- Changing settings, the Daily routine or game accounts from the phone; scans and Fishing from the phone.
- Push notifications (would need a push service = third party).
- WebSockets/SSE, self-hosted relays, configurable relay URL.
- Remote control on non-Windows builds in v1.
- Persisting the last Daily result across ADBHelper restarts.

## 15. Left to the builder

- Module and function layout inside `src/remote/`, the exact `start_action` result type, how the remote worker shares state with the app (channels as sketched, or a small shared snapshot).
- Moving `receive_events` into `App::logic` without breaking the existing UI (verify with a minimized-window hand test, only with Dennis's go).
- Shared test vectors: a JSON file with a fixed `S`, the derived mailbox IDs and keys, and a sample blob; a Rust unit test checks them, and the page has a small self-test that a developer can run in the browser console.
- Rust tests for: derivation, seal/open round trip, wrong key/AAD/version rejected, challenge acceptance (current, previous, expired), command-ID dedup, allowlist mapping, size caps (including the activity card cap), `activity_view` for collection, PvP and Dream Realm modes, running and finished runs and no run.
- PHP: `php -l`, a small script that exercises put/get, limits and TTL against a local MySQL.
- Look of the phone page and of the settings section within the design system.
- Exact `tr!` ids and wording; English README/wiki section; patch notes.
- Release order: relay and page must be deployed (FTPS, with Dennis's OK) and tested before the ADBHelper release that contains the switch.
