# ADBHelper relay

A tiny PHP + MySQL relay. The app and the phone page swap end-to-end encrypted blobs through it. The relay never sees plaintext, never reads IP addresses, and no longer serves any message after 5 minutes and permanently deletes it on the next request to the relay. It also counts how many devices use it (numbers only; see "Usage counts" below). The relay and the phone page set no cookies; only the admin login page sets a technically necessary session cookie.

Files: `public/api.php` (the API), `public/index.php` + assets (the phone page), `public/admin.php` + `admin.css` (admin page), `schema.sql` (tables), `config.example.php` (template for the real `config.php`), `tools/make_admin_password.php` (admin password, run locally, never uploaded).

## Go-live checklist

Do these steps in order. Nothing is uploaded until you say so.

1. In the hosting panel (Froxlor), create a MySQL database and a database user. Write down the database name, user and password.
2. Open phpMyAdmin, select that database, go to "Import" (or "SQL") and run the contents of `relay/schema.sql`.
3. Copy `relay/config.example.php` to `adbhelper-relay-config.php` on your PC (not in the repo folder) and fill in the database name, user and password.
4. In Froxlor, check whether access logging can be switched off for the domain. If yes, switch it off and tell the developer, because then the hoster sentence in the privacy text is dropped.
5. Upload `adbhelper-relay-config.php` by FTPS to your FTPS home folder above the web root, if you can see a folder above `www`/`htdocs`; otherwise rename it to `config.php` and upload it next to `api.php` (it prints nothing, so this is acceptable).
6. Upload everything inside `relay/public/` (not the config file, not `tests/`) by FTPS to `/adbhelper/remote/`.
7. Open `https://dennis-guse.de/adbhelper/remote/` in a browser: the ADBHelper page must load.
8. Open the page address with `api.php` at the end: it must show `{"error":"method"}` (this means the relay is running).
9. In ADBHelper, switch remote control on, scan the QR code with your phone, and check that the phone shows the PC state.

## Settings messages

The relay only carries sealed blobs, so settings need no relay change: `api.php` and the database are unchanged for this feature. The new message type and commands live inside the encrypted payload (see `src/remote/settings_msg.rs` and `src/remote/protocol.rs`).

- PC to phone: `settings` (like `state` and `last_daily`, it carries `s`, `q`, `time`, `ver`, `proto`). Fields: `rev` (counter, bumped on each settings change), `busy`, `actions` (fields per start-able action id), `daily`, `routines` and `catalog`. It is published on three triggers only, not continuously: when a new watch window starts, when a newer `rev` arrives while a phone is watching, and when the phone sends `get_settings`. It carries no acks; those ride on the next `state`.
- Phone to PC commands: `get_settings` (asks for a `settings` message), `set_action` (`a` = action id, `v` = its complete new settings), `set_daily` (`v` = the whole routine), `set_routine` (`v` = `{id?, name, steps, emporium, diamond}`; without `id` a new custom routine is created), `delete_routine` (`rid`) and `start_routine` (`rid`). `get_settings` needs only `dev` and is answered by the `settings` message. All others need the usual `id`, `ch` and `dev` and are answered with an ack. The PC checks ranges, busy state and the battle-step rule when it applies the change.

Phone files to upload for this feature (by FTPS, only after approval): `relay/public/app.js`, `settings.js`, `app.css`, `i18n.js` and `index.php` to `/adbhelper/remote/`.

## Admin page

`https://dennis-guse.de/adbhelper/remote/admin.php`: an on/off switch for the relay and usage numbers. Password only, no JavaScript, not indexed.

Setup (once):

1. Make the password on your PC, in the repo folder (PHP via WSL is fine): `wsl php relay/tools/make_admin_password.php`. It writes the password ONLY to `relay/tools/admin-password.txt` (git-ignored, never upload it) and prints one line like `define('ADMIN_PASS_HASH', '$2y$...');`. The password itself is never printed. To replace it later, run it again with `--force`.
2. Paste that line into the config file on the server (`adbhelper-relay-config.php` or `config.php`), below `RELAY_ENABLED`.
3. In phpMyAdmin, run `relay/schema.sql` again (it only adds the new tables; existing ones are kept).
4. Upload `relay/public/admin.php`, `relay/public/admin.css` and the changed `relay/public/api.php`, `app.js`, `index.php` to `/adbhelper/remote/`.
5. Open the admin page and log in with the password from `admin-password.txt`.

How the switch works: "Switch relay off" creates an empty file `relay-off.flag` next to `api.php`; "Switch relay on" deletes it. While it exists, `api.php` answers every request with 503 and `Retry-After: 300` before it even reads the config or connects to the database, so clients back off for 5 minutes. PHP needs write access to the folder; if it has none, the page says so. Do not let an FTP "mirror" upload delete `relay-off.flag` by accident (a normal upload does not touch it). `RELAY_ENABLED` in the config stays as a second, hard switch: the page shows it but cannot change it.

Login lockout: after 8 wrong passwords within 15 minutes the login is closed for everyone (also for you) until the oldest of them is 15 minutes old. It is counted globally because the relay never reads IP addresses. If someone keeps it locked, empty the table `relay_admin_fail` in phpMyAdmin or stop the relay with `RELAY_ENABLED`.

Usage counts (numbers only): ADBHelper sends `"r":"pc"` and the phone page `"r":"phone"` with each poll. The relay keeps a row per polling client, keyed by an HMAC of the mailbox ID with a random salt that changes every day, so these rows cannot be matched with the stored messages. A row is used for a few minutes and deleted at the latest on the next request to the relay (the first request of each minute cleans up, also after an idle spell); old salts the same. Switching the relay off on the admin page deletes all client rows and salts at once, because no request reaches the database while it is off. The page shows PCs online and phones watching in the last 2 minutes (several phones of one PC count once) and requests in the last full minute; the history table holds per hour the peak of those numbers for 14 days, then they are deleted on the next request (or when the admin page is opened).

## Switches (edit the config file on the server, no release needed)

- Stop everything: use the admin page, or set `RELAY_ENABLED` to `false`. All clients get a "busy, try later" answer and back off for 5 minutes.
- Slow clients down: raise `POLL_IDLE` (seconds, 1-60) or `POLL_ACTIVE` (seconds, 1-10).
- Other limits (requests per minute, row cap) are constants at the top of `public/api.php`.

## Local tests

Needs PHP 8 with `pdo_mysql` and a MySQL/MariaDB test database (never a real one, the tests empty the tables).

```bash
php -l relay/public/api.php
php -l relay/public/admin.php
RELAY_TEST_DSN='mysql:host=localhost;dbname=relay_test;charset=utf8mb4' \
RELAY_TEST_USER=relay RELAY_TEST_PASS=relay-test-only \
php relay/tests/relay_test.php
```

The browser-side tests (`relay/tests/*.test.mjs`) run with Node.

### Local end-to-end check (headless)

The Rust test `remote::e2e_tests` plays the PC (real worker and HTTP client), `relay/tests/e2e_phone.mjs` plays the phone (the page's `crypto.js`). Debug builds accept a plain `http://localhost` relay; release builds stay HTTPS-only.

```bash
# 1. a temporary relay/public/config.php (git-ignored) pointing at the test database, then:
php -S 0.0.0.0:8099 -t relay/public
# 2. in two shells, with the same variables (a new, empty folder each run):
export ADBHELPER_E2E_RELAY=http://localhost:8099/api.php ADBHELPER_E2E_DIR=<empty folder>
cargo test e2e -- --ignored --nocapture
node relay/tests/e2e_phone.mjs
```

It covers watch, state, the activity view, last Daily, `get_settings` and `set_action` (arena attempts) with their acks and the next `settings` message, start and stop with acks, a replayed command, and a PC restart with commands still in the relay (they are dropped: the new session has new challenges). Afterwards delete `config.php` and empty the tables.
