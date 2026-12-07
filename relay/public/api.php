<?php
// ADBHelper relay (spec section 10). Stores end-to-end encrypted blobs only; never sees plaintext.
// Mailbox IDs arrive only in the POST body. No IPs, cookies, sessions or CORS headers.

declare(strict_types=1);

// Limits (spec 10.5). Start values; adjust here.
const LIMIT_READS_BOX = 600;       // reads per mailbox per minute
const LIMIT_WRITES_BOX = 120;      // writes per mailbox per minute
const LIMIT_WRITES_GLOBAL = 6000;  // writes, all mailboxes, per minute
const LIMIT_READS_GLOBAL = 30000;  // reads, all mailboxes, per minute
const MAX_ROWS = 20000;            // rows in relay_message
const MAX_PER_BOX = 200;           // messages kept per mailbox
const MAX_BODY_BYTES = 20480;      // request body
const MAX_BLOB_CHARS = 16384;      // msg as base64url text
const MAX_BLOB_BYTES = 12288;      // msg decoded
const PAGE_SIZE = 50;
const TTL_SECONDS = 300;
const CLEANUP_LIMIT = 500;
const DEFAULT_POLL_IDLE = 15;
const DEFAULT_POLL_ACTIVE = 1;

// Off switch of the admin page: an empty file next to api.php. Checked with one is_file before
// anything else (no config lookup, no database).
const OFF_FLAG = 'relay-off.flag';

// Usage counts (spec 10.7). Numbers only; see relay_stats() for what is stored and for how long.
const ROLE_PC = 1;
const ROLE_PHONE = 2;
const STATS_WINDOW_MINUTES = 2;     // "online" = seen in the current or the previous minute
const STATS_KEEP_HOURS = 14 * 24;   // hourly history kept for 14 days

function relay_response(int $status, array|string $body, array $extra = []): array
{
    return [
        'status' => $status,
        'headers' => $extra + [
            'Content-Type' => 'application/json',
            'Cache-Control' => 'no-store',
            'X-Content-Type-Options' => 'nosniff',
        ],
        'body' => is_string($body) ? json_encode(['error' => $body]) : json_encode($body),
    ];
}

function relay_default_settings(): array
{
    return [
        'enabled' => defined('RELAY_ENABLED') ? (bool) RELAY_ENABLED : true,
        'poll_idle' => defined('POLL_IDLE') ? (int) POLL_IDLE : DEFAULT_POLL_IDLE,
        'poll_active' => defined('POLL_ACTIVE') ? (int) POLL_ACTIVE : DEFAULT_POLL_ACTIVE,
        'reads_box' => LIMIT_READS_BOX,
        'writes_box' => LIMIT_WRITES_BOX,
        'writes_global' => LIMIT_WRITES_GLOBAL,
        'reads_global' => LIMIT_READS_GLOBAL,
        'max_rows' => MAX_ROWS,
    ];
}

/** Decode base64url (no padding) strictly; null if invalid. */
function relay_decode_blob(string $msg): ?string
{
    if ($msg === '' || strlen($msg) > MAX_BLOB_CHARS || !preg_match('/^[A-Za-z0-9_-]+$/D', $msg)) {
        return null;
    }
    if (strlen($msg) % 4 === 1) {
        return null;
    }
    $raw = base64_decode(strtr($msg, '-_', '+/') . str_repeat('=', (4 - strlen($msg) % 4) % 4), true);
    if ($raw === false || strlen($raw) > MAX_BLOB_BYTES) {
        return null;
    }
    return $raw;
}

function relay_encode_blob(string $raw): string
{
    return rtrim(strtr(base64_encode($raw), '+/', '-_'), '=');
}

/** Count one request in relay_rate and return the new counter value. */
function relay_count(PDO $db, string $box, int $minute, string $column): int
{
    // $column is one of two fixed literals below, never user input.
    $col = $column === 'reads' ? '`reads`' : '`writes`';  // READS is reserved in MariaDB
    $up = $db->prepare("INSERT INTO relay_rate (box, minute, $col) VALUES (?, ?, 1) ON DUPLICATE KEY UPDATE $col = $col + 1");
    $up->execute([$box, $minute]);
    $sel = $db->prepare("SELECT $col FROM relay_rate WHERE box = ? AND minute = ?");
    $sel->execute([$box, $minute]);
    return (int) $sel->fetchColumn();
}

/**
 * @param array{method?:string, body?:string} $request
 * @param array<string,mixed> $override test hook: replaces entries of the default settings
 * @return array{status:int, headers:array<string,string>, body:string}
 */
function handle(array $request, PDO $db, int $now, array $override = []): array
{
    $cfg = $override + relay_default_settings();

    if (!$cfg['enabled']) {
        return relay_response(503, 'disabled', ['Retry-After' => '300']);
    }
    if (($request['method'] ?? '') !== 'POST') {
        return relay_response(405, 'method', ['Allow' => 'POST']);
    }
    $raw = (string) ($request['body'] ?? '');
    if (strlen($raw) > MAX_BODY_BYTES) {
        return relay_response(413, 'too_large');
    }
    $in = json_decode($raw, true);
    if (!is_array($in) || array_is_list($in)) {
        return relay_response(400, 'bad_request');
    }
    $op = $in['op'] ?? null;
    $boxId = $in['box'] ?? null;
    // Optional client role, only for the usage counts. Missing or unknown values are ignored.
    $role = match ($in['r'] ?? null) {
        'pc' => ROLE_PC,
        'phone' => ROLE_PHONE,
        default => 0,
    };
    if (($op !== 'put' && $op !== 'get') || !is_string($boxId) || !preg_match('/^[A-Za-z0-9_-]{43}$/D', $boxId)) {
        return relay_response(400, 'bad_request');
    }
    $body = null;
    $after = 0;
    if ($op === 'put') {
        $msg = $in['msg'] ?? null;
        $body = is_string($msg) ? relay_decode_blob($msg) : null;
        if ($body === null) {
            return relay_response(400, 'bad_request');
        }
    } else {
        $after = $in['after'] ?? 0;
        if (!is_int($after) || $after < 0) {
            return relay_response(400, 'bad_request');
        }
    }

    try {
        return relay_dispatch($db, $now, $cfg, $op, hash('sha256', $boxId, true), $body, $after, $op === 'get' ? $role : 0, $boxId);
    } catch (Throwable $e) {
        return relay_response(500, 'error');
    }
}

function relay_dispatch(
    PDO $db,
    int $now,
    array $cfg,
    string $op,
    string $box,
    ?string $body,
    int $after,
    int $role = 0,
    string $boxId = '',
): array {
    $db->prepare('DELETE FROM relay_message WHERE created < ? LIMIT ' . CLEANUP_LIMIT)->execute([$now - TTL_SECONDS]);
    $db->prepare('DELETE FROM relay_rate WHERE minute < ? LIMIT ' . CLEANUP_LIMIT)->execute([intdiv($now, 60) - 2]);

    $minute = intdiv($now, 60);
    $wait = (string) max(1, 60 - $now % 60);
    $global = str_repeat("\0", 32);
    $col = $op === 'put' ? 'writes' : 'reads';

    if (relay_count($db, $box, $minute, $col) > $cfg[$col . '_box']) {
        return relay_response(429, 'rate_limited', ['Retry-After' => $wait]);
    }
    $globalCount = relay_count($db, $global, $minute, $col);
    if ($globalCount > $cfg[$col . '_global']) {
        return relay_response(429, 'rate_limited', ['Retry-After' => $wait]);
    }
    try {
        relay_stats($db, $now, $role, $boxId, $globalCount === 1, $op === 'get');
    } catch (Throwable $e) {
        // Counting must never break the relay (e.g. stats tables not created yet).
    }

    if ($op === 'put') {
        $rows = (int) $db->query('SELECT COUNT(*) FROM relay_message')->fetchColumn();
        if ($rows >= $cfg['max_rows']) {
            return relay_response(503, 'full', ['Retry-After' => $wait]);
        }
        $db->prepare('INSERT INTO relay_message (box, created, body) VALUES (?, ?, ?)')->execute([$box, $now, $body]);
        $id = (int) $db->lastInsertId();
        $cut = $db->prepare('SELECT id FROM relay_message WHERE box = ? ORDER BY id DESC LIMIT 1 OFFSET ' . MAX_PER_BOX);
        $cut->execute([$box]);
        $oldest = $cut->fetchColumn();
        if ($oldest !== false) {
            $db->prepare('DELETE FROM relay_message WHERE box = ? AND id <= ?')->execute([$box, (int) $oldest]);
        }
        return relay_response(200, ['id' => $id]);
    }

    // Page and \`last\` are read in one snapshot: a put landing between the two reads must not show up in \`last\`
    // without being in \`msgs\`, or clients would skip it for good.
    $db->exec('START TRANSACTION WITH CONSISTENT SNAPSHOT');
    try {
        $sel = $db->prepare('SELECT id, body FROM relay_message WHERE box = ? AND id > ? AND created >= ? ORDER BY id LIMIT ' . PAGE_SIZE);
        $sel->execute([$box, $after, $now - TTL_SECONDS]);
        $msgs = [];
        foreach ($sel->fetchAll(PDO::FETCH_NUM) as [$id, $blob]) {
            $msgs[] = ['id' => (int) $id, 'msg' => relay_encode_blob((string) $blob)];
        }
        if (isset($cfg['between_reads']) && is_callable($cfg['between_reads'])) {
            ($cfg['between_reads'])(); // test hook: lets a test insert from a second connection here
        }
        // \`last\` is the newest id in the whole box (not the end of this page), so clients can detect a full page.
        $max = $db->prepare('SELECT MAX(id) FROM relay_message WHERE box = ? AND created >= ?');
        $max->execute([$box, $now - TTL_SECONDS]);
        $last = $max->fetchColumn();
        $db->exec('COMMIT');
    } catch (Throwable $e) {
        try {
            $db->exec('ROLLBACK');
        } catch (Throwable $ignored) {
        }
        throw $e;
    }
    return relay_response(200, [
        'msgs' => $msgs,
        'last' => $last === null || $last === false ? $after : max((int) $last, $after),
        'poll' => [
            'idle' => max(1, min(60, $cfg['poll_idle'])),
            'active' => max(1, min(10, $cfg['poll_active'])),
        ],
    ]);
}

/**
 * Usage counts, numbers only (spec 10.7).
 *
 * - relay_seen: one row per client (role + last-seen minute). Its key is HMAC-SHA256 of the raw mailbox ID
 *   with a random salt that changes every UTC day (relay_salt), so it cannot be joined to relay_message or
 *   relay_rate (those hold SHA-256 of the ID, from which this key cannot be computed). Rows are deleted by
 *   the next request a few minutes after they were last seen, salts by the next request of a later day.
 * - relay_stat_hour: per hour the peak of PCs, phones and requests per minute. Kept STATS_KEEP_HOURS.
 *
 * Per counted `get`: one salt read and one upsert. The roll-up runs on the first `get` of each minute
 * (the global read counter is 1), so it needs no cron job; every client polls with `get`. The clean-up
 * (relay_stats_prune) runs on the first `get` and the first `put` of each minute, so after an idle spell
 * the very next request deletes what has expired; the admin page also runs it and empties relay_seen
 * and relay_salt when it switches the relay off (no request reaches the database then).
 */
function relay_stats(PDO $db, int $now, int $role, string $boxId, bool $firstOfMinute, bool $isGet = true): void
{
    if ($firstOfMinute) {
        if ($isGet) {
            relay_stats_rollup($db, $now);
        }
        relay_stats_prune($db, $now);
    }
    if ($role === 0 || $boxId === '') {
        return;
    }
    $minute = intdiv($now, 60);
    $dev = hash_hmac('sha256', $boxId, relay_stats_salt($db, intdiv($now, 86400)), true);
    $db->prepare('INSERT INTO relay_seen (dev, role, minute) VALUES (?, ?, ?) ON DUPLICATE KEY UPDATE minute = ?')
        ->execute([$dev, $role, $minute, $minute]);
}

/** Today's random salt for relay_seen keys; created on first use. */
function relay_stats_salt(PDO $db, int $day): string
{
    $sel = $db->prepare('SELECT salt FROM relay_salt WHERE day = ?');
    $sel->execute([$day]);
    $salt = $sel->fetchColumn();
    if ($salt === false) {
        $db->prepare('INSERT IGNORE INTO relay_salt (day, salt) VALUES (?, ?)')->execute([$day, random_bytes(32)]);
        $sel->execute([$day]);
        $salt = $sel->fetchColumn();
    }
    return (string) $salt;
}

/** Distinct PCs and phones seen since $fromMinute. @return array{pcs:int, phones:int} */
function relay_stats_online(PDO $db, int $fromMinute): array
{
    $sel = $db->prepare('SELECT role, COUNT(*) FROM relay_seen WHERE minute >= ? GROUP BY role');
    $sel->execute([$fromMinute]);
    $n = [ROLE_PC => 0, ROLE_PHONE => 0];
    foreach ($sel->fetchAll(PDO::FETCH_NUM) as [$role, $count]) {
        $n[(int) $role] = (int) $count;
    }
    return ['pcs' => $n[ROLE_PC], 'phones' => $n[ROLE_PHONE]];
}

/** All requests (reads + writes) the relay counted in $minute. */
function relay_stats_requests(PDO $db, int $minute): int
{
    $sel = $db->prepare('SELECT `reads` + `writes` FROM relay_rate WHERE box = ? AND minute = ?');
    $sel->execute([str_repeat("\0", 32), $minute]);
    return (int) $sel->fetchColumn();
}

/** Folds the minute that just ended into its hour (peaks, so running it twice is harmless). */
function relay_stats_rollup(PDO $db, int $now): void
{
    $minute = intdiv($now, 60);
    $prev = $minute - 1;
    $online = relay_stats_online($db, $minute - STATS_WINDOW_MINUTES);
    $rpm = relay_stats_requests($db, $prev);
    if ($online['pcs'] + $online['phones'] + $rpm > 0) {
        $db->prepare('INSERT INTO relay_stat_hour (hour, pcs, phones, rpm) VALUES (?, ?, ?, ?)
        ON DUPLICATE KEY UPDATE pcs = GREATEST(pcs, ?), phones = GREATEST(phones, ?), rpm = GREATEST(rpm, ?)')
        ->execute([
            intdiv($prev, 60), $online['pcs'], $online['phones'], $rpm,
            $online['pcs'], $online['phones'], $rpm,
        ]);
    }
}

/** Deletes what is no longer needed: client rows outside the window, salts of past days, hours older than 14 days. */
function relay_stats_prune(PDO $db, int $now): void
{
    $minute = intdiv($now, 60);
    $db->prepare('DELETE FROM relay_seen WHERE minute < ?')->execute([$minute - STATS_WINDOW_MINUTES]);
    $db->prepare('DELETE FROM relay_salt WHERE day < ?')->execute([intdiv($now, 86400)]);
    $db->prepare('DELETE FROM relay_stat_hour WHERE hour <= ?')->execute([intdiv($now, 3600) - STATS_KEEP_HOURS]);
}

/** Path of the admin page's off switch for the folder $dir (api.php's folder). */
function relay_flag_path(string $dir): string
{
    return $dir . '/' . OFF_FLAG;
}

/** The 503 answer while the admin page has switched the relay off, else null. One is_file, nothing else. */
function relay_gate(string $dir): ?array
{
    return is_file(relay_flag_path($dir)) ? relay_response(503, 'disabled', ['Retry-After' => '300']) : null;
}

const CONFIG_NAME = 'adbhelper-relay-config.php';

/** Find the config: CONFIG_NAME in any parent of $dir (nearest first), else config.php inside $dir. */
function relay_find_config(string $dir): ?string
{
    $d = dirname($dir);
    while (true) {
        if (@is_file($d . '/' . CONFIG_NAME)) {
            return $d . '/' . CONFIG_NAME;
        }
        $up = dirname($d);
        if ($up === $d) {
            break;
        }
        $d = $up;
    }
    return @is_file($dir . '/config.php') ? $dir . '/config.php' : null;
}

/**
 * Entry logic: the kill switch is checked before any database connection, and a failed connection
 * answers 503 + Retry-After (clients back off on 503, not on 500).
 *
 * @param callable():PDO $connect
 * @return array{status:int, headers:array<string,string>, body:string}
 */
function relay_serve(array $request, callable $connect, int $now, bool $enabled, array $override = []): array
{
    if (!$enabled) {
        return relay_response(503, 'disabled', ['Retry-After' => '300']);
    }
    try {
        $db = $connect();
    } catch (Throwable $e) {
        return relay_response(503, 'unavailable', ['Retry-After' => '60']);
    }
    return handle($request, $db, $now, $override);
}

function relay_main(): void
{
    ini_set('display_errors', '0');
    $send = static function (array $r): void {
        http_response_code($r['status']);
        foreach ($r['headers'] as $k => $v) {
            header("$k: $v");
        }
        echo $r['body'];
    };
    // The admin page's off switch comes first: no config lookup, no database connection.
    $off = relay_gate(__DIR__);
    if ($off !== null) {
        $send($off);
        return;
    }
    $file = relay_find_config(__DIR__);
    if ($file !== null) {
        require $file;
    }
    if (!defined('DB_DSN')) {
        $send(relay_response(500, 'error'));
        return;
    }
    $request = [
        'method' => $_SERVER['REQUEST_METHOD'] ?? '',
        'body' => (string) file_get_contents('php://input', false, null, 0, MAX_BODY_BYTES + 1),
    ];
    $send(relay_serve($request, static fn (): PDO => new PDO(DB_DSN, DB_USER, DB_PASS, [
        PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION,
        PDO::ATTR_EMULATE_PREPARES => false,
    ]), time(), relay_default_settings()['enabled']));
}

if (isset($_SERVER['SCRIPT_FILENAME']) && realpath($_SERVER['SCRIPT_FILENAME']) === __FILE__) {
    relay_main();
}
