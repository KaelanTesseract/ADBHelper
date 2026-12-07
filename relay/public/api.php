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
        return relay_dispatch($db, $now, $cfg, $op, hash('sha256', $boxId, true), $body, $after);
    } catch (Throwable $e) {
        return relay_response(500, 'error');
    }
}

function relay_dispatch(PDO $db, int $now, array $cfg, string $op, string $box, ?string $body, int $after): array
{
    $db->prepare('DELETE FROM relay_message WHERE created < ? LIMIT ' . CLEANUP_LIMIT)->execute([$now - TTL_SECONDS]);
    $db->prepare('DELETE FROM relay_rate WHERE minute < ? LIMIT ' . CLEANUP_LIMIT)->execute([intdiv($now, 60) - 2]);

    $minute = intdiv($now, 60);
    $wait = (string) max(1, 60 - $now % 60);
    $global = str_repeat("\0", 32);
    $col = $op === 'put' ? 'writes' : 'reads';

    if (relay_count($db, $box, $minute, $col) > $cfg[$col . '_box']
        || relay_count($db, $global, $minute, $col) > $cfg[$col . '_global']) {
        return relay_response(429, 'rate_limited', ['Retry-After' => $wait]);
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
