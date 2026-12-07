<?php
// CLI tests for relay/public/api.php against a local MySQL/MariaDB.
// Env: RELAY_TEST_DSN, RELAY_TEST_USER, RELAY_TEST_PASS (local test defaults below).
// Run: php relay/tests/relay_test.php
declare(strict_types=1);

require __DIR__ . '/../public/api.php';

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
    foreach (['relay_message', 'relay_rate'] as $t) {
        foreach ($db->query("SELECT * FROM $t")->fetchAll(PDO::FETCH_NUM) as $row) {
            $dump .= implode("\x00", array_map('strval', $row)) . "\x00";
        }
    }
    assert_true(strpos($dump, BOX) === false, 'raw box not stored');
    assert_true(strpos($dump, $hash) !== false, 'hash stored');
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
