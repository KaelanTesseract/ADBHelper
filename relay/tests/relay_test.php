<?php
// CLI tests for relay/public/api.php against a local MySQL/MariaDB.
// Env: RELAY_TEST_DSN, RELAY_TEST_USER, RELAY_TEST_PASS (local test defaults below).
// Run: php relay/tests/relay_test.php
declare(strict_types=1);

require __DIR__ . '/../public/api.php';
require __DIR__ . '/../public/admin.php';

$db = new PDO(
    getenv('RELAY_TEST_DSN') ?: 'mysql:host=localhost;dbname=relay_test;charset=utf8mb4',
    getenv('RELAY_TEST_USER') ?: 'relay',
    getenv('RELAY_TEST_PASS') ?: 'relay-test-only',
    [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION]
);
$db->exec(file_get_contents(__DIR__ . '/../schema.sql'));

const BOX = 'AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA'; // 43 chars
const BOX2 = 'BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB';
$NOW = 1_800_000_030; // 30 s into a minute, fixed per run

function call(array $req, int $now, array $cfg = []): array
{
    global $db;
    return handle($req, $db, $now, $cfg);
}
function post(array $json, int $now, array $cfg = []): array
{
    return call(['method' => 'POST', 'body' => json_encode($json)], $now, $cfg);
}
function put(string $box, string $msg, int $now, array $cfg = []): array
{
    return post(['op' => 'put', 'box' => $box, 'msg' => $msg], $now, $cfg);
}
function get(string $box, int $after, int $now, array $cfg = []): array
{
    return post(['op' => 'get', 'box' => $box, 'after' => $after], $now, $cfg);
}
function blob(string $s = 'hello'): string
{
    return relay_encode_blob("\x01" . $s);
}
function reset_db(): void
{
    global $db;
    $db->exec('TRUNCATE relay_message');
    $db->exec('TRUNCATE relay_rate');
    foreach (['relay_seen', 'relay_salt', 'relay_stat_hour', 'relay_admin_fail'] as $t) {
        $db->exec("TRUNCATE $t");
    }
}
function get_as(string $box, mixed $role, int $now): array
{
    return post(['op' => 'get', 'box' => $box, 'after' => 0, 'r' => $role], $now);
}
function box_n(int $i): string
{
    return str_pad((string) $i, 43, 'x', STR_PAD_LEFT);
}
function temp_dir(): string
{
    $d = sys_get_temp_dir() . '/relay_admin_' . bin2hex(random_bytes(4));
    mkdir($d);
    return $d;
}
function remove_dir(string $d): void
{
    foreach (glob("$d/*") ?: [] as $f) {
        unlink($f);
    }
    rmdir($d);
}
const ADMIN_PW = 'correct horse battery staple';
function admin(array &$sess, array $post = [], ?string $dir = null, int $now = 1_800_000_030): array
{
    global $db;
    static $hash = null;
    $hash ??= password_hash(ADMIN_PW, PASSWORD_DEFAULT);
    return admin_handle(
        $post === [] ? ['method' => 'GET'] : ['method' => 'POST', 'post' => $post],
        $sess,
        fn () => $db,
        $now,
        $dir ?? sys_get_temp_dir(),
        ['hash' => $hash, 'relay_enabled' => true, 'lock_wait' => 0],
    );
}
function count_rows(string $table): int
{
    global $db;
    return (int) $db->query("SELECT COUNT(*) FROM $table")->fetchColumn();
}
function seed_stale_stats(int $now): void
{
    global $db;
    $db->prepare('INSERT INTO relay_seen (dev, role, minute) VALUES (?, 1, ?)')->execute([random_bytes(32), intdiv($now, 60) - 60]);
    $db->prepare('INSERT INTO relay_salt (day, salt) VALUES (?, ?)')->execute([intdiv($now, 86400) - 1, random_bytes(32)]);
    $db->prepare('INSERT INTO relay_stat_hour (hour, pcs, phones, rpm) VALUES (?, 1, 1, 1)')
        ->execute([intdiv($now, 3600) - STATS_KEEP_HOURS - 1]);
}
function admin_login(array &$sess, string $pw = ADMIN_PW, int $now = 1_800_000_030): array
{
    admin($sess, [], null, $now);
    return admin($sess, ['action' => 'login', 'csrf' => $sess['csrf'], 'password' => $pw], null, $now);
}
function j(array $r): array
{
    return json_decode($r['body'], true);
}

$tests = [];
$tests['put_then_get_returns_message'] = function () use ($NOW) {
    $p = put(BOX, blob('abc'), $NOW);
    assert_eq(200, $p['status']);
    $id = j($p)['id'];
    $g = get(BOX, 0, $NOW);
    assert_eq(200, $g['status']);
    $b = j($g);
    assert_eq([['id' => $id, 'msg' => blob('abc')]], $b['msgs']);
    assert_eq($id, $b['last']);
    assert_eq(['idle' => 15, 'active' => 1], $b['poll']);
    assert_eq('no-store', $g['headers']['Cache-Control']);
    assert_true(!isset($g['headers']['Access-Control-Allow-Origin']), 'no CORS header');
};
$tests['get_after_cursor_skips_old'] = function () use ($NOW) {
    $a = j(put(BOX, blob('1'), $NOW))['id'];
    $b = j(put(BOX, blob('2'), $NOW))['id'];
    $r = j(get(BOX, $a, $NOW));
    assert_eq([['id' => $b, 'msg' => blob('2')]], $r['msgs']);
    assert_eq(0, count(j(get(BOX2, 0, $NOW))['msgs']), 'other box is empty');
};
$tests['get_last_is_newest_in_box_not_page_end'] = function () use ($NOW) {
    $cfg = ['writes_box' => 100000];
    $ids = [];
    for ($i = 0; $i < 60; $i++) {
        $ids[] = j(put(BOX, blob("m$i"), $NOW, $cfg))['id'];
    }
    $r = j(get(BOX, 0, $NOW));
    assert_eq(50, count($r['msgs']));
    assert_eq($ids[49], $r['msgs'][49]['id']);
    assert_eq($ids[59], $r['last']);
    $r2 = j(get(BOX, $ids[49], $NOW));
    assert_eq(10, count($r2['msgs']));
};
$tests['get_last_comes_from_same_snapshot_as_page'] = function () use ($NOW) {
    $first = j(put(BOX, blob('first'), $NOW))['id'];
    $db2 = new PDO(
        getenv('RELAY_TEST_DSN') ?: 'mysql:host=localhost;dbname=relay_test;charset=utf8mb4',
        getenv('RELAY_TEST_USER') ?: 'relay',
        getenv('RELAY_TEST_PASS') ?: 'relay-test-only',
        [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION]
    );
    $late = 0;
    $hook = function () use ($db2, $NOW, &$late) {
        // a put from another connection lands between the page read and the MAX(id) read
        $db2->prepare('INSERT INTO relay_message (box, created, body) VALUES (?, ?, ?)')
            ->execute([hash('sha256', BOX, true), $NOW, "late"]);
        $late = (int) $db2->lastInsertId();
    };
    $r = j(get(BOX, 0, $NOW, ['between_reads' => $hook]));
    assert_true($late > $first, 'hook ran');
    assert_eq([$first], array_column($r['msgs'], 'id'));
    assert_eq($first, $r['last'], 'last must not include the late put');
    $r2 = j(get(BOX, $r['last'], $NOW));
    assert_eq([$late], array_column($r2['msgs'], 'id'), 'next poll delivers it');
};
$tests['invalid_box_is_400'] = function () use ($NOW) {
    foreach (['short', str_repeat('A', 44), str_repeat('+', 43), "AAAA\n" . str_repeat('A', 38)] as $bad) {
        assert_eq(400, put($bad, blob(), $NOW)['status'], 'put ' . json_encode($bad));
        assert_eq(400, get($bad, 0, $NOW)['status']);
    }
    assert_eq(400, call(['method' => 'POST', 'body' => '{nope'], $NOW)['status']);
    assert_eq(400, post(['op' => 'put', 'box' => BOX, 'msg' => 'not base64!'], $NOW)['status']);
    assert_eq(400, post(['op' => 'zap', 'box' => BOX], $NOW)['status']);
    assert_eq(400, post(['op' => 'get', 'box' => BOX, 'after' => -1], $NOW)['status']);
    assert_eq(400, put(BOX, str_repeat('A', 16385), $NOW)['status'], 'blob too large');
    assert_eq(405, call(['method' => 'GET', 'body' => ''], $NOW)['status']);
};
$tests['oversize_is_413'] = function () use ($NOW) {
    $r = call(['method' => 'POST', 'body' => str_repeat('x', 20481)], $NOW);
    assert_eq(413, $r['status']);
};
$tests['expired_messages_are_not_served'] = function () use ($NOW, &$db) {
    $db->prepare('INSERT INTO relay_message (box, created, body) VALUES (?, ?, ?)')
        ->execute([hash('sha256', BOX, true), $NOW - 301, "\x01old"]);
    $r = j(get(BOX, 0, $NOW));
    assert_eq([], $r['msgs']);
    assert_eq(0, (int) $db->query('SELECT COUNT(*) FROM relay_message')->fetchColumn(), 'cleanup removed it');
    // not yet deleted case: a row at the edge is still filtered by the query itself
    $db->prepare('INSERT INTO relay_message (box, created, body) VALUES (?, ?, ?)')
        ->execute([hash('sha256', BOX, true), $NOW - 300, "\x01edge"]);
    assert_eq(1, count(j(get(BOX, 0, $NOW))['msgs']), 'age exactly 300 is served');
};
$tests['per_box_cap_keeps_200'] = function () use ($NOW, &$db) {
    $cfg = ['writes_box' => 100000, 'writes_global' => 100000];
    $last = 0;
    for ($i = 0; $i < 205; $i++) {
        $last = j(put(BOX, blob("m$i"), $NOW, $cfg))['id'];
    }
    $n = $db->prepare('SELECT COUNT(*), MAX(id) FROM relay_message WHERE box = ?');
    $n->execute([hash('sha256', BOX, true)]);
    [$count, $max] = $n->fetch(PDO::FETCH_NUM);
    assert_eq(200, (int) $count);
    assert_eq($last, (int) $max);
};
$tests['box_write_limit_gives_429_with_retry_after'] = function () use ($NOW) {
    for ($i = 0; $i < 120; $i++) {
        assert_eq(200, put(BOX, blob(), $NOW)['status'], "put $i");
    }
    $r = put(BOX, blob(), $NOW);
    assert_eq(429, $r['status']);
    assert_eq('30', $r['headers']['Retry-After']);
    assert_eq(200, put(BOX2, blob(), $NOW)['status'], 'other box unaffected');
    assert_eq(200, put(BOX, blob(), $NOW + 30)['status'], 'next minute works');
};
$tests['box_read_limit_gives_429'] = function () use ($NOW) {
    $cfg = ['reads_box' => 3];
    for ($i = 0; $i < 3; $i++) {
        assert_eq(200, get(BOX, 0, $NOW, $cfg)['status']);
    }
    $r = get(BOX, 0, $NOW, $cfg);
    assert_eq(429, $r['status']);
    assert_true(isset($r['headers']['Retry-After']));
};
$tests['global_write_and_read_caps_give_429'] = function () use ($NOW) {
    $cfg = ['writes_global' => 2, 'reads_global' => 2];
    assert_eq(200, put(BOX, blob(), $NOW, $cfg)['status']);
    assert_eq(200, put(BOX2, blob(), $NOW, $cfg)['status']);
    assert_eq(429, put('C' . str_repeat('A', 42), blob(), $NOW, $cfg)['status']);
    assert_eq(200, get(BOX, 0, $NOW, $cfg)['status']);
    assert_eq(200, get(BOX2, 0, $NOW, $cfg)['status']);
    $r = get('D' . str_repeat('A', 42), 0, $NOW, $cfg);
    assert_eq(429, $r['status']);
    assert_true(isset($r['headers']['Retry-After']));
};
$tests['global_row_cap_gives_503'] = function () use ($NOW) {
    $cfg = ['max_rows' => 3];
    for ($i = 0; $i < 3; $i++) {
        assert_eq(200, put(BOX, blob(), $NOW, $cfg)['status']);
    }
    $r = put(BOX2, blob(), $NOW, $cfg);
    assert_eq(503, $r['status']);
    assert_true(isset($r['headers']['Retry-After']));
    assert_eq(200, get(BOX, 0, $NOW, $cfg)['status'], 'reads still work');
};
$tests['kill_switch_gives_503_retry_after_300'] = function () use ($NOW) {
    foreach ([put(BOX, blob(), $NOW, ['enabled' => false]), get(BOX, 0, $NOW, ['enabled' => false]),
              call(['method' => 'GET', 'body' => ''], $NOW, ['enabled' => false])] as $r) {
        assert_eq(503, $r['status']);
        assert_eq('300', $r['headers']['Retry-After']);
    }
};
$tests['poll_hint_comes_from_settings_and_is_clamped'] = function () use ($NOW) {
    assert_eq(['idle' => 30, 'active' => 2], j(get(BOX, 0, $NOW, ['poll_idle' => 30, 'poll_active' => 2]))['poll']);
    assert_eq(['idle' => 60, 'active' => 1], j(get(BOX, 0, $NOW, ['poll_idle' => 999, 'poll_active' => 0]))['poll']);
};
$tests['stores_only_hashed_box'] = function () use ($NOW, &$db) {
    put(BOX, blob(), $NOW);
    get(BOX, 0, $NOW);
    $hash = hash('sha256', BOX, true);
    $dump = '';
    foreach (['relay_message', 'relay_rate', 'relay_seen', 'relay_stat_hour'] as $t) {
        foreach ($db->query("SELECT * FROM $t")->fetchAll(PDO::FETCH_NUM) as $row) {
            $dump .= implode("\x00", array_map('strval', $row)) . "\x00";
        }
    }
    assert_true(strpos($dump, BOX) === false, 'raw box not stored');
    assert_true(strpos($dump, $hash) !== false, 'hash stored');
};
$tests['stats_key_is_not_the_message_hash'] = function () use ($NOW, &$db) {
    put(BOX, blob(), $NOW);
    get_as(BOX, 'pc', $NOW);
    $dev = (string) $db->query('SELECT dev FROM relay_seen')->fetchColumn();
    assert_eq(32, strlen($dev));
    $msgBox = (string) $db->query('SELECT box FROM relay_message')->fetchColumn();
    assert_true($dev !== $msgBox && $dev !== hash('sha256', BOX, true), 'different key');
    assert_true(strpos($dev, BOX) === false, 'raw box not stored');
    // Salt of the next day gives another key for the same mailbox.
    get_as(BOX, 'pc', $NOW + 86400);
    $next = $db->query('SELECT dev FROM relay_seen')->fetchAll(PDO::FETCH_COLUMN);
    assert_eq(1, count($next), 'old row deleted');
    assert_true($next[0] !== $dev, 'new key on a new day');
};
$tests['never_reads_remote_addr_admin'] = function () {
    foreach (['admin.php', 'index.php'] as $f) {
        assert_true(strpos((string) file_get_contents(__DIR__ . "/../public/$f"), 'REMOTE_ADDR') === false, $f);
    }
};
$tests['role_counts_are_distinct_per_role'] = function () use ($NOW, &$db) {
    get_as(box_n(1), 'pc', $NOW);
    get_as(box_n(1), 'pc', $NOW + 5);        // same PC again
    get_as(box_n(2), 'pc', $NOW);
    get_as(box_n(3), 'phone', $NOW);
    get_as(box_n(3), 'phone', $NOW + 1);     // second phone of the same PC (same mailbox)
    get_as(box_n(4), 'phone', $NOW);
    assert_eq(['pcs' => 2, 'phones' => 2], relay_stats_online($db, intdiv($NOW, 60) - 1));
};
$tests['unknown_or_missing_role_is_ignored'] = function () use ($NOW, &$db) {
    assert_eq(200, get(BOX, 0, $NOW)['status']);
    foreach (['tablet', '', 1, null, ['pc'], 'PC'] as $role) {
        assert_eq(200, get_as(BOX, $role, $NOW)['status'], json_encode($role));
    }
    assert_eq(200, post(['op' => 'put', 'box' => BOX, 'msg' => blob(), 'r' => 'pc'], $NOW)['status']);
    assert_eq(0, (int) $db->query('SELECT COUNT(*) FROM relay_seen')->fetchColumn(), 'nothing counted');
};
$tests['online_window_is_two_minutes'] = function () use ($NOW, &$db) {
    $m = intdiv($NOW, 60);
    get_as(box_n(1), 'pc', ($m - 2) * 60 + 10);  // two minutes ago: out
    get_as(box_n(2), 'pc', ($m - 1) * 60 + 10);  // previous minute: in
    get_as(box_n(3), 'pc', $m * 60 + 5);         // this minute: in
    assert_eq(['pcs' => 2, 'phones' => 0], relay_stats_online($db, $m - (STATS_WINDOW_MINUTES - 1)));
    // The admin page shows the same numbers.
    $sess = [];
    admin_login($sess, ADMIN_PW, $NOW);
    $page = admin($sess, [], null, $NOW)['body'];
    assert_true(str_contains($page, 'PCs online (last 2 minutes): <strong>2</strong>'), 'page shows 2 PCs');
};
$tests['rollup_keeps_hourly_peaks'] = function () use ($NOW, &$db) {
    $h = intdiv($NOW, 3600) * 3600;               // start of an hour
    // Minute 0 of the hour: three PCs and one phone are online, 5 requests in total.
    foreach ([1, 2, 3] as $i) {
        get_as(box_n($i), 'pc', $h + 10);
    }
    get_as(box_n(9), 'phone', $h + 11);
    put(box_n(1), blob(), $h + 12);              // a put never rolls up
    assert_eq(0, (int) $db->query('SELECT COUNT(*) FROM relay_stat_hour')->fetchColumn(), 'empty minutes leave no row');
    // First get of minute 1 rolls minute 0 up.
    get_as(box_n(1), 'pc', $h + 60);
    assert_eq([[intdiv($h, 3600), 3, 1, 5]], $db->query('SELECT hour, pcs, phones, rpm FROM relay_stat_hour')->fetchAll(PDO::FETCH_NUM));
    // Later in the hour only one PC is left: the peak stays.
    get_as(box_n(1), 'pc', $h + 600);
    get_as(box_n(1), 'pc', $h + 660);
    assert_eq([3, 1, 5], array_map('intval', $db->query('SELECT pcs, phones, rpm FROM relay_stat_hour')->fetch(PDO::FETCH_NUM)));
    // Rows of clients not seen for more than the window are gone.
    assert_eq(1, (int) $db->query('SELECT COUNT(*) FROM relay_seen')->fetchColumn(), 'old client rows deleted');
    // The next hour gets its own row.
    get_as(box_n(1), 'pc', $h + 3600 + 5);
    get_as(box_n(1), 'pc', $h + 3600 + 65);
    assert_eq(2, (int) $db->query('SELECT COUNT(*) FROM relay_stat_hour')->fetchColumn());
};
$tests['rollup_prunes_after_14_days_and_old_salts'] = function () use ($NOW, &$db) {
    $hour = intdiv($NOW, 3600);
    $ins = $db->prepare('INSERT INTO relay_stat_hour (hour, pcs, phones, rpm) VALUES (?, 1, 1, 1)');
    foreach ([$hour - STATS_KEEP_HOURS - 5, $hour - STATS_KEEP_HOURS, $hour - STATS_KEEP_HOURS + 1, $hour - 1] as $h) {
        $ins->execute([$h]);
    }
    $db->prepare('INSERT INTO relay_salt (day, salt) VALUES (?, ?)')->execute([intdiv($NOW, 86400) - 1, random_bytes(32)]);
    get_as(BOX, 'pc', intdiv($NOW, 60) * 60);    // first request of the minute
    $left = array_map('intval', $db->query('SELECT hour FROM relay_stat_hour ORDER BY hour')->fetchAll(PDO::FETCH_COLUMN));
    assert_eq([$hour - STATS_KEEP_HOURS + 1, $hour - 1], $left);
    assert_eq([intdiv($NOW, 86400)], array_map('intval', $db->query('SELECT day FROM relay_salt')->fetchAll(PDO::FETCH_COLUMN)));
    // The admin table lists them newest first.
    $sess = [];
    admin_login($sess, ADMIN_PW, $NOW);
    $page = admin($sess, [], null, $NOW)['body'];
    assert_eq(2, substr_count($page, '<tr><td>'));
};
$tests['stats_failure_does_not_break_the_relay'] = function () use ($NOW, &$db) {
    $db->exec('RENAME TABLE relay_seen TO relay_seen_gone');
    try {
        assert_eq(200, get_as(BOX, 'pc', $NOW)['status']);
    } finally {
        $db->exec('RENAME TABLE relay_seen_gone TO relay_seen');
    }
};
$tests['admin_login_ok_and_wrong'] = function () {
    $sess = [];
    $r = admin($sess);
    assert_eq(200, $r['status']);
    assert_true(str_contains($r['body'], 'name="password"'), 'login form');
    assert_true(str_contains($r['headers']['Content-Security-Policy'], "default-src 'none'"), 'csp');
    assert_eq('noindex, nofollow', $r['headers']['X-Robots-Tag']);
    $r = admin_login($sess, 'wrong');
    assert_eq(403, $r['status']);
    assert_true(empty($sess['auth']), 'not logged in');
    $csrf = $sess['csrf'];
    $r = admin_login($sess);
    assert_eq(303, $r['status']);
    assert_eq('regenerate', $r['session']);
    assert_true($sess['auth'] === true, 'logged in');
    assert_true($sess['csrf'] !== $csrf, 'new csrf token after login');
    $r = admin($sess);
    assert_true(str_contains($r['body'], 'Switch relay off'), 'dashboard');
    $r = admin($sess, ['action' => 'logout', 'csrf' => $sess['csrf']]);
    assert_eq('destroy', $r['session']);
    assert_true(str_contains(admin($sess)['body'], 'name="password"'), 'logged out');
};
$tests['admin_session_expires_when_idle'] = function () use ($NOW) {
    $sess = [];
    admin_login($sess, ADMIN_PW, $NOW);
    assert_true(str_contains(admin($sess, [], null, $NOW + 600)['body'], 'Switch relay'), 'still in');
    assert_true(str_contains(admin($sess, [], null, $NOW + 600 + ADMIN_IDLE_SECONDS + 1)['body'], 'name="password"'), 'expired');
};
$tests['admin_lockout_after_8_failures'] = function () use ($NOW) {
    $sess = [];
    for ($i = 0; $i < ADMIN_MAX_FAILS; $i++) {
        assert_eq(403, admin_login($sess, 'wrong', $NOW + $i)['status'], "try $i");
    }
    // Locked for everyone (a fresh session too), even with the right password.
    $other = [];
    $r = admin_login($other, ADMIN_PW, $NOW + 10);
    assert_eq(429, $r['status']);
    assert_true(empty($other['auth']), 'locked out');
    // 15 minutes after the first failure one slot frees up.
    assert_eq(303, admin_login($other, ADMIN_PW, $NOW + ADMIN_FAIL_WINDOW)['status']);
};
$tests['admin_rejects_bad_csrf'] = function () {
    $sess = [];
    admin($sess);
    $r = admin($sess, ['action' => 'login', 'csrf' => 'nope', 'password' => ADMIN_PW]);
    assert_eq(403, $r['status']);
    assert_true(empty($sess['auth']), 'no login without token');
    $dir = temp_dir();
    try {
        admin_login($sess);
        foreach ([[], ['csrf' => ''], ['csrf' => ['x']], ['csrf' => strrev($sess['csrf'])]] as $bad) {
            $r = admin($sess, $bad + ['action' => 'off'], $dir);
            assert_eq(403, $r['status']);
        }
        assert_true(!is_file(relay_flag_path($dir)), 'switch untouched');
    } finally {
        remove_dir($dir);
    }
};
$tests['admin_switch_writes_flag_and_api_answers_503_without_db'] = function () use ($NOW) {
    $dir = temp_dir();
    try {
        $sess = [];
        admin_login($sess);
        assert_eq(303, admin($sess, ['action' => 'off', 'csrf' => $sess['csrf']], $dir)['status']);
        assert_true(is_file(relay_flag_path($dir)), 'flag written');
        assert_eq(0, filesize(relay_flag_path($dir)), 'flag is empty');
        assert_true(str_contains(admin($sess, [], $dir)['body'], 'Switch relay on'), 'page shows off');
        // Real entry point: a copy of api.php in that folder, run as a script, without any config.
        copy(__DIR__ . '/../public/api.php', "$dir/api.php");
        $run = fn () => shell_exec(escapeshellarg(PHP_BINARY) . ' -r ' . escapeshellarg(
            '$_SERVER["SCRIPT_FILENAME"] = $argv[1]; $_SERVER["REQUEST_METHOD"] = "POST"; require $argv[1];'
        ) . ' ' . escapeshellarg("$dir/api.php"));
        assert_eq('{"error":"disabled"}', $run(), 'flag answers before config and DB');
        $gate = relay_gate($dir);
        assert_eq(503, $gate['status']);
        assert_eq('300', $gate['headers']['Retry-After']);
        assert_eq(303, admin($sess, ['action' => 'on', 'csrf' => $sess['csrf']], $dir)['status']);
        assert_true(!is_file(relay_flag_path($dir)), 'flag removed');
        assert_eq(null, relay_gate($dir));
        assert_eq('{"error":"error"}', $run(), 'without flag it goes on to the (missing) config');
        unlink("$dir/api.php");
    } finally {
        remove_dir($dir);
    }
};
$tests['admin_switch_reports_unwritable_folder'] = function () {
    $sess = [];
    admin_login($sess);
    $missing = sys_get_temp_dir() . '/relay_admin_missing_' . bin2hex(random_bytes(4));
    assert_eq(303, admin($sess, ['action' => 'off', 'csrf' => $sess['csrf']], $missing)['status']);
    $page = admin($sess, [], $missing)['body'];
    assert_true(str_contains($page, 'Could not create the file relay-off.flag'), 'clear error');
    assert_true(str_contains($page, 'RELAY_ENABLED'), 'names the fallback');
};
$tests['admin_switch_off_forgets_clients_and_salts'] = function () use ($NOW) {
    get_as(box_n(1), 'pc', $NOW);
    get_as(box_n(2), 'phone', $NOW);
    global $db;
    $db->exec('INSERT INTO relay_stat_hour (hour, pcs, phones, rpm) VALUES (' . (intdiv($NOW, 3600) - 1) . ', 1, 1, 1)');
    assert_eq(2, count_rows('relay_seen'));
    assert_eq(1, count_rows('relay_salt'));
    $dir = temp_dir();
    try {
        $sess = [];
        admin_login($sess);
        assert_eq(303, admin($sess, ['action' => 'off', 'csrf' => $sess['csrf']], $dir)['status']);
        assert_eq(0, count_rows('relay_seen'), 'client rows deleted on off');
        assert_eq(0, count_rows('relay_salt'), 'salts deleted on off');
        assert_eq(1, count_rows('relay_stat_hour'), 'hourly numbers stay');
    } finally {
        remove_dir($dir);
    }
};
$tests['admin_dashboard_runs_the_cleanup'] = function () use ($NOW) {
    seed_stale_stats($NOW);
    $sess = [];
    admin_login($sess, ADMIN_PW, $NOW);
    admin($sess, [], null, $NOW);
    assert_eq(0, count_rows('relay_seen'), 'stale client row');
    assert_eq(0, count_rows('relay_salt'), 'old salt');
    assert_eq(0, count_rows('relay_stat_hour'), 'hour older than 14 days');
};
$tests['next_request_after_idle_runs_the_cleanup'] = function () use ($NOW) {
    foreach ([fn () => put(BOX, blob(), $NOW), fn () => get(BOX, 0, $NOW)] as $request) {
        reset_db();
        seed_stale_stats($NOW);
        assert_eq(200, $request()['status']);
        assert_eq(0, count_rows('relay_seen') + count_rows('relay_salt') + count_rows('relay_stat_hour'), 'all stale rows gone');
    }
};
$tests['admin_logout_needs_csrf'] = function () {
    $sess = [];
    admin_login($sess);
    foreach ([[], ['csrf' => 'nope'], ['csrf' => ['x']]] as $bad) {
        $r = admin($sess, $bad + ['action' => 'logout']);
        assert_eq(403, $r['status']);
        assert_eq(null, $r['session']);
        assert_true(($sess['auth'] ?? false) === true, 'still logged in');
    }
};
$tests['admin_login_waits_for_the_login_lock'] = function () {
    $other = new PDO(
        getenv('RELAY_TEST_DSN') ?: 'mysql:host=localhost;dbname=relay_test;charset=utf8mb4',
        getenv('RELAY_TEST_USER') ?: 'relay',
        getenv('RELAY_TEST_PASS') ?: 'relay-test-only',
        [PDO::ATTR_ERRMODE => PDO::ERRMODE_EXCEPTION]
    );
    $other->query("SELECT GET_LOCK('" . ADMIN_LOGIN_LOCK . "', 0)");
    try {
        $sess = [];
        $r = admin_login($sess);
        assert_eq(503, $r['status']);
        assert_true(empty($sess['auth']), 'no login while another check runs');
        assert_eq(0, count_rows('relay_admin_fail'), 'nothing recorded');
    } finally {
        $other->query("SELECT RELEASE_LOCK('" . ADMIN_LOGIN_LOCK . "')");
    }
    $sess = [];
    assert_eq(403, admin_login($sess, 'wrong')['status']);
    assert_eq(1, (int) $other->query("SELECT GET_LOCK('" . ADMIN_LOGIN_LOCK . "', 0)")->fetchColumn(), 'released after a failure');
    $other->query("SELECT RELEASE_LOCK('" . ADMIN_LOGIN_LOCK . "')");
    assert_eq(303, admin_login($sess)['status']);
    assert_eq(1, (int) $other->query("SELECT GET_LOCK('" . ADMIN_LOGIN_LOCK . "', 0)")->fetchColumn(), 'released after a login');
    $other->query("SELECT RELEASE_LOCK('" . ADMIN_LOGIN_LOCK . "')");
};
$tests['admin_without_hash_stays_locked'] = function () {
    global $db;
    $sess = [];
    $r = admin_handle(['method' => 'POST', 'post' => ['action' => 'login', 'password' => '']], $sess, fn () => $db,
        1_800_000_030, sys_get_temp_dir(), ['hash' => null, 'relay_enabled' => true]);
    assert_eq(503, $r['status']);
    assert_true(empty($sess['auth']), 'not logged in');
};
$tests['never_reads_remote_addr'] = function () {
    assert_true(strpos((string) file_get_contents(__DIR__ . '/../public/api.php'), 'REMOTE_ADDR') === false);
};
$tests['kill_switch_skips_db_connect'] = function () use ($NOW) {
    $called = false;
    $r = relay_serve(['method' => 'POST', 'body' => '{}'], function () use (&$called) {
        $called = true;
        throw new RuntimeException('must not connect');
    }, $NOW, false);
    assert_eq(503, $r['status']);
    assert_eq('300', $r['headers']['Retry-After']);
    assert_true(!$called, 'no connect while disabled');
};
$tests['db_connect_failure_gives_503_retry_after'] = function () use ($NOW) {
    $r = relay_serve(['method' => 'POST', 'body' => '{}'], function () {
        throw new PDOException('down');
    }, $NOW, true);
    assert_eq(503, $r['status']);
    assert_eq('60', $r['headers']['Retry-After']);
};
$tests['serve_passes_through_when_enabled'] = function () use ($NOW, &$db) {
    $r = relay_serve(['method' => 'POST', 'body' => json_encode(['op' => 'get', 'box' => BOX, 'after' => 0])], fn () => $db, $NOW, true);
    assert_eq(200, $r['status']);
};
$tests['config_lookup_order'] = function () {
    $root = sys_get_temp_dir() . '/relay_cfg_' . bin2hex(random_bytes(4));
    $web = "$root/home/www/adbhelper/remote";
    mkdir($web, 0777, true);
    assert_eq(null, relay_find_config($web), 'nothing found');
    file_put_contents("$web/config.php", '');
    assert_eq("$web/config.php", relay_find_config($web), 'fallback next to api.php');
    file_put_contents("$root/home/adbhelper-relay-config.php", '');
    assert_eq("$root/home/adbhelper-relay-config.php", relay_find_config($web), 'parent beats config.php');
    file_put_contents("$root/home/www/adbhelper-relay-config.php", '');
    assert_eq("$root/home/www/adbhelper-relay-config.php", relay_find_config($web), 'nearest parent wins');
    foreach ([
        "$root/home/www/adbhelper-relay-config.php", "$root/home/adbhelper-relay-config.php", "$web/config.php",
    ] as $f) {
        unlink($f);
    }
    foreach (["$web", "$root/home/www/adbhelper", "$root/home/www", "$root/home", $root] as $d) {
        rmdir($d);
    }
};

function assert_eq(mixed $want, mixed $got, string $note = ''): void
{
    if ($want !== $got) {
        throw new RuntimeException("$note expected " . json_encode($want) . ' got ' . json_encode($got));
    }
}
function assert_true(bool $v, string $note = ''): void
{
    if (!$v) {
        throw new RuntimeException("assertion failed: $note");
    }
}

$pass = 0;
$fail = 0;
foreach ($tests as $name => $fn) {
    reset_db();
    try {
        $fn();
        $pass++;
        echo "PASS $name\n";
    } catch (Throwable $e) {
        $fail++;
        echo "FAIL $name: {$e->getMessage()}\n";
    }
}
reset_db();
echo "$pass passed, $fail failed\n";
exit($fail === 0 ? 0 : 1);
