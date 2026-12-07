<?php
// ADBHelper relay admin page: on/off switch and usage counts (numbers only).
// Password only; the config holds just its hash (ADMIN_PASS_HASH). Failed logins are counted globally:
// this page never reads or stores IP addresses, like api.php. No JavaScript; POST forms with a CSRF token.

declare(strict_types=1);

require_once __DIR__ . '/api.php';

const ADMIN_MAX_FAILS = 8;          // failed logins ...
const ADMIN_FAIL_WINDOW = 900;      // ... within 15 minutes lock the login for everyone
const ADMIN_IDLE_SECONDS = 1800;    // logged out after 30 minutes without a request
const ADMIN_TZ = 'Europe/Berlin';
const ADMIN_LOGIN_LOCK = 'adbhelper_relay_admin_login';  // MySQL named lock: one login check at a time
const ADMIN_LOGIN_LOCK_WAIT = 5;    // seconds to wait for it

function admin_h(string $s): string
{
    return htmlspecialchars($s, ENT_QUOTES | ENT_SUBSTITUTE, 'UTF-8');
}

/** Seconds until the login opens again (0 = not locked). Also deletes expired failure rows. */
function admin_lock_wait(PDO $db, int $now): int
{
    $db->prepare('DELETE FROM relay_admin_fail WHERE at <= ?')->execute([$now - ADMIN_FAIL_WINDOW]);
    $sel = $db->prepare('SELECT at FROM relay_admin_fail ORDER BY at DESC LIMIT 1 OFFSET ' . (ADMIN_MAX_FAILS - 1));
    $sel->execute();
    $at = $sel->fetchColumn();
    return $at === false ? 0 : max(1, (int) $at + ADMIN_FAIL_WINDOW - $now);
}

function admin_record_fail(PDO $db, int $now): void
{
    $db->prepare('INSERT INTO relay_admin_fail (at) VALUES (?)')->execute([$now]);
}

/** Deletes all usage-count client rows and salts (when the relay is switched off). Hourly numbers stay. */
function admin_forget_clients(PDO $db): void
{
    $db->exec('DELETE FROM relay_seen');
    $db->exec('DELETE FROM relay_salt');
}

/** Switches the relay off (writes the empty flag file) or on (removes it). Returns an error text or null. */
function admin_set_off(string $dir, bool $off): ?string
{
    $flag = relay_flag_path($dir);
    clearstatcache(true, $flag);
    if ($off === is_file($flag)) {
        return null;
    }
    $ok = $off ? @file_put_contents($flag, '') !== false : @unlink($flag);
    clearstatcache(true, $flag);
    if (!$ok || $off !== is_file($flag)) {
        return 'Could not ' . ($off ? 'create' : 'delete') . ' the file ' . OFF_FLAG . ' in the folder of admin.php. '
            . 'PHP needs write access to that folder (in the FTP program: folder permissions 755 if PHP runs as '
            . 'your FTP user, otherwise ask the hoster). '
            . ($off ? 'Until then, set RELAY_ENABLED to false in the config to stop the relay.'
                : 'Delete ' . OFF_FLAG . ' by FTP to switch the relay on.');
    }
    return null;
}

/** @return array{status:int, headers:array<string,string>, body:string, session:?string} */
function admin_out(int $status, string $body, array $extra = [], ?string $session = null): array
{
    return [
        'status' => $status,
        'headers' => $extra + [
            'Content-Type' => 'text/html; charset=utf-8',
            'Content-Security-Policy' => "default-src 'none'; style-src 'self'; img-src 'self'; form-action 'self'; "
                . "base-uri 'none'; frame-ancestors 'none'",
            'Referrer-Policy' => 'no-referrer',
            'X-Content-Type-Options' => 'nosniff',
            'X-Robots-Tag' => 'noindex, nofollow',
            'Cache-Control' => 'no-store',
        ],
        'body' => $body,
        'session' => $session,
    ];
}

function admin_redirect(?string $session = null): array
{
    return admin_out(303, '', ['Location' => 'admin.php'], $session);
}

function admin_html(string $inner): string
{
    return "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n"
        . "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"
        . "<meta name=\"robots\" content=\"noindex, nofollow\">\n<meta name=\"color-scheme\" content=\"dark\">\n"
        . "<title>ADBHelper relay admin</title>\n<link rel=\"stylesheet\" href=\"admin.css\">\n</head>\n<body>\n<main>\n"
        . "<h1>ADBHelper relay</h1>\n" . $inner . "</main>\n</body>\n</html>\n";
}

function admin_form(string $csrf, string $action, string $label, string $class = '', string $fields = ''): string
{
    return '<form method="post" action="admin.php">' . $fields
        . '<input type="hidden" name="csrf" value="' . admin_h($csrf) . '">'
        . '<button type="submit" name="action" value="' . admin_h($action) . '"' . ($class !== '' ? ' class="' . admin_h($class) . '"' : '')
        . '>' . admin_h($label) . "</button></form>\n";
}

function admin_login_page(string $csrf, string $error = '', int $status = 200): array
{
    $err = $error !== '' ? '<p class="error" role="alert">' . admin_h($error) . "</p>\n" : '';
    $pw = '<label for="password">Password</label>'
        . '<input id="password" name="password" type="password" autocomplete="current-password" required autofocus>';
    return admin_out($status, admin_html($err . admin_form($csrf, 'login', 'Log in', '', $pw)));
}

/** @param array{relay_enabled:bool} $opt */
function admin_dashboard(string $csrf, string $dir, callable $connect, int $now, array $opt, string $flash): array
{
    $off = is_file(relay_flag_path($dir));
    $cfgOn = $opt['relay_enabled'];
    $running = !$off && $cfgOn;
    $out = $flash !== '' ? '<p class="error" role="alert">' . admin_h($flash) . "</p>\n" : '';
    $out .= '<section><h2>Relay</h2><p class="state ' . ($running ? 'on' : 'off') . '">'
        . ($running ? 'Running' : 'Stopped: clients get 503 and retry in 5 minutes') . "</p>\n<ul>\n"
        . '<li>Switch on this page: <strong>' . ($off ? 'off' : 'on') . "</strong></li>\n"
        . '<li>RELAY_ENABLED in the config: <strong>' . ($cfgOn ? 'true' : 'false') . '</strong>'
        . ($cfgOn ? '' : ' (hard switch; only an edit of the config turns it back on)') . "</li>\n</ul>\n"
        . admin_form($csrf, $off ? 'on' : 'off', $off ? 'Switch relay on' : 'Switch relay off', $off ? 'go' : 'stop')
        . "</section>\n";

    try {
        $db = $connect();
        relay_stats_prune($db, $now);  // also while the relay is off or idle
        $minute = intdiv($now, 60);
        $online = relay_stats_online($db, $minute - (STATS_WINDOW_MINUTES - 1));
        $rpm = relay_stats_requests($db, $minute - 1);
        $hist = $db->prepare('SELECT hour, pcs, phones, rpm FROM relay_stat_hour WHERE hour > ? ORDER BY hour DESC');
        $hist->execute([intdiv($now, 3600) - STATS_KEEP_HOURS]);
        $rows = $hist->fetchAll(PDO::FETCH_NUM);
        $out .= "<section><h2>Now</h2>\n<ul>\n"
            . '<li>PCs online (last 2 minutes): <strong>' . $online['pcs'] . "</strong></li>\n"
            . '<li>Phones watching (last 2 minutes; several phones of one PC count once): <strong>'
            . $online['phones'] . "</strong></li>\n"
            . '<li>Requests per minute (last full minute): <strong>' . $rpm . "</strong></li>\n</ul>\n</section>\n";
        $tz = new DateTimeZone(ADMIN_TZ);
        $out .= "<section><h2>Last 14 days (peak per hour, newest first)</h2>\n";
        if ($rows === []) {
            $out .= "<p>No data yet.</p>\n";
        } else {
            $out .= "<table>\n<thead><tr><th scope=\"col\">Hour</th><th scope=\"col\">PCs</th>"
                . "<th scope=\"col\">Phones</th><th scope=\"col\">Requests/min</th></tr></thead>\n<tbody>\n";
            foreach ($rows as [$hour, $pcs, $phones, $r]) {
                $label = (new DateTimeImmutable('@' . ((int) $hour * 3600)))->setTimezone($tz)->format('Y-m-d H:00');
                $out .= '<tr><td>' . admin_h($label) . '</td><td>' . (int) $pcs . '</td><td>' . (int) $phones . '</td><td>'
                    . (int) $r . "</td></tr>\n";
            }
            $out .= "</tbody>\n</table>\n";
        }
        $out .= "</section>\n";
    } catch (Throwable $e) {
        $out .= "<section><h2>Usage</h2><p class=\"error\">Database not reachable or tables missing "
            . "(run schema.sql in phpMyAdmin). The switch above still works.</p></section>\n";
    }
    $out .= admin_form($csrf, 'logout', 'Log out', 'link');
    return admin_out(200, admin_html($out));
}

/**
 * The whole page logic without PHP globals, so tests can drive it.
 *
 * @param array{method?:string, post?:array<string,mixed>} $req
 * @param array<string,mixed> $sess the session data (changed in place)
 * @param callable():PDO $connect
 * @param array{hash:?string, relay_enabled:bool, lock_wait?:int} $opt
 * @return array{status:int, headers:array<string,string>, body:string, session:?string}
 *         session: 'regenerate' (new session ID after login), 'destroy' (logout) or null
 */
function admin_handle(array $req, array &$sess, callable $connect, int $now, string $dir, array $opt): array
{
    $hash = $opt['hash'] ?? null;
    if (!is_string($hash) || $hash === '') {
        return admin_out(503, admin_html('<p class="error">Not set up: ADMIN_PASS_HASH is missing in the config. '
            . 'See relay/README.md, section "Admin page".</p>'));
    }
    if (!isset($sess['csrf']) || !is_string($sess['csrf'])) {
        $sess['csrf'] = bin2hex(random_bytes(32));
    }
    $authed = ($sess['auth'] ?? false) === true && $now - (int) ($sess['seen'] ?? 0) <= ADMIN_IDLE_SECONDS;
    if (!$authed) {
        unset($sess['auth'], $sess['seen']);
    } else {
        $sess['seen'] = $now;
    }

    if (($req['method'] ?? 'GET') === 'POST') {
        $post = $req['post'] ?? [];
        $token = $post['csrf'] ?? null;
        if (!is_string($token) || !hash_equals($sess['csrf'], $token)) {
            return $authed
                ? admin_out(403, admin_html('<p class="error">The form has expired. <a href="admin.php">Reload the page</a>.</p>'))
                : admin_login_page($sess['csrf'], 'The form has expired. Please try again.', 403);
        }
        $action = $post['action'] ?? '';
        if (!$authed) {
            if ($action !== 'login') {
                return admin_login_page($sess['csrf']);
            }
            try {
                $db = $connect();
                // Check, verify and record under one named lock, so parallel attempts cannot all pass
                // the lockout check before any of them is recorded.
                $got = $db->prepare('SELECT GET_LOCK(?, ?)');
                $got->execute([ADMIN_LOGIN_LOCK, (int) ($opt['lock_wait'] ?? ADMIN_LOGIN_LOCK_WAIT)]);
                if ((int) $got->fetchColumn() !== 1) {
                    return admin_login_page($sess['csrf'], 'Another login is in progress. Please try again.', 503);
                }
                try {
                    $wait = admin_lock_wait($db, $now);
                    if ($wait > 0) {
                        return admin_login_page($sess['csrf'], 'Too many failed logins. Try again in '
                            . (int) ceil($wait / 60) . ' minutes.', 429);
                    }
                    $pw = $post['password'] ?? null;
                    if (is_string($pw) && password_verify($pw, $hash)) {
                        $sess = ['auth' => true, 'seen' => $now, 'csrf' => bin2hex(random_bytes(32))];
                        return admin_redirect('regenerate');
                    }
                    admin_record_fail($db, $now);
                } finally {
                    $db->prepare('SELECT RELEASE_LOCK(?)')->execute([ADMIN_LOGIN_LOCK]);
                }
            } catch (Throwable $e) {
                // Without the database the lockout cannot be counted, so no login (fail closed).
                return admin_login_page($sess['csrf'], 'Database not reachable, login is not possible right now. '
                    . 'To stop the relay, set RELAY_ENABLED to false in the config.', 503);
            }
            return admin_login_page($sess['csrf'], 'Wrong password.', 403);
        }
        if ($action === 'logout') {
            $sess = [];
            return admin_redirect('destroy');
        }
        if ($action === 'on' || $action === 'off') {
            $err = admin_set_off($dir, $action === 'off');
            if ($err !== null) {
                $sess['flash'] = $err;
            } elseif ($action === 'off') {
                // While off no request reaches the database, so nothing would delete the client rows.
                try {
                    admin_forget_clients($connect());
                } catch (Throwable $e) {
                    // The next request after switching on deletes them.
                }
            }
        }
        return admin_redirect();
    }

    if (!$authed) {
        return admin_login_page($sess['csrf']);
    }
    $flash = is_string($sess['flash'] ?? null) ? $sess['flash'] : '';
    unset($sess['flash']);
    return admin_dashboard($sess['csrf'], $dir, $connect, $now, $opt, $flash);
}

function admin_main(): void
{
    ini_set('display_errors', '0');
    $file = relay_find_config(__DIR__);
    if ($file !== null) {
        require $file;
    }
    $path = rtrim(str_replace('\\', '/', dirname((string) ($_SERVER['SCRIPT_NAME'] ?? '/'))), '/') . '/';
    ini_set('session.use_strict_mode', '1');
    ini_set('session.use_only_cookies', '1');
    // Keep session files at least as long as the idle timeout (PHP's default is 24 minutes).
    ini_set('session.gc_maxlifetime', (string) (ADMIN_IDLE_SECONDS + 300));
    session_name('adbh_admin');
    session_set_cookie_params([
        'lifetime' => 0,
        'path' => $path,
        'secure' => true,
        'httponly' => true,
        'samesite' => 'Strict',
    ]);
    session_start();
    $sess = $_SESSION;
    $connect = static fn (): PDO => new PDO(DB_DSN, DB_USER, DB_PASS, [
        PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
        PDO::ATTR_EMULATE_PREPARES => false,
    ]);
    $r = admin_handle(
        ['method' => (string) ($_SERVER['REQUEST_METHOD'] ?? 'GET'), 'post' => $_POST],
        $sess,
        defined('DB_DSN') ? $connect : static fn (): PDO => throw new RuntimeException('no config'),
        time(),
        __DIR__,
        [
            'hash' => defined('ADMIN_PASS_HASH') ? (string) ADMIN_PASS_HASH : null,
            'relay_enabled' => relay_default_settings()['enabled'],
        ],
    );
    $_SESSION = $sess;
    if ($r['session'] === 'regenerate') {
        session_regenerate_id(true);
    } elseif ($r['session'] === 'destroy') {
        session_destroy();
        setcookie(session_name(), '', [
            'expires' => 1,
            'path' => $path,
            'secure' => true,
            'httponly' => true,
            'samesite' => 'Strict',
        ]);
    }
    http_response_code($r['status']);
    foreach ($r['headers'] as $k => $v) {
        header("$k: $v");
    }
    echo $r['body'];
}

if (isset($_SERVER['SCRIPT_FILENAME']) && realpath($_SERVER['SCRIPT_FILENAME']) === __FILE__) {
    admin_main();
}
