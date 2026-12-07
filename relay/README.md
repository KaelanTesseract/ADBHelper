# ADBHelper relay

A tiny PHP + MySQL relay. The app and the phone page swap end-to-end encrypted blobs through it. The relay never sees plaintext, never reads IP addresses, and no longer serves any message after 5 minutes and permanently deletes it on the next request to the relay.

Files: `public/api.php` (the API), `public/index.php` + assets (the phone page), `schema.sql` (tables), `config.example.php` (template for the real `config.php`).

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

## Switches (edit the config file on the server, no release needed)

- Stop everything: set `RELAY_ENABLED` to `false`. All clients get a "busy, try later" answer and back off for 5 minutes.
- Slow clients down: raise `POLL_IDLE` (seconds, 1-60) or `POLL_ACTIVE` (seconds, 1-10).
- Other limits (requests per minute, row cap) are constants at the top of `public/api.php`.

## Local tests

Needs PHP 8 with `pdo_mysql` and a MySQL/MariaDB test database (never a real one, the tests empty the tables).

```bash
php -l relay/public/api.php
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

It covers watch, state, the activity view, last Daily, start and stop with acks, a replayed command, and a PC restart with commands still in the relay (they are dropped: the new session has new challenges). Afterwards delete `config.php` and empty the tables.
