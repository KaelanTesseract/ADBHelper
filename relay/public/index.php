<?php
header("Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'");
header('Referrer-Policy: no-referrer');
header('X-Content-Type-Options: nosniff');
header('Permissions-Policy: camera=(), microphone=(), geolocation=()');
header('Cache-Control: no-store');
header('Content-Type: text/html; charset=utf-8');
// Cache key for the static files: changes whenever one of them changes, so a
// phone never runs a new page with cached old scripts or styles.
$assets = ['app.js', 'settings.js', 'crypto.js', 'i18n.js', 'app.css'];
$stamp = '';
foreach ($assets as $asset) {
    $stamp .= $asset . ':' . (@filemtime(__DIR__ . '/' . $asset) ?: 0) . ';';
}
$v = substr(sha1($stamp), 0, 10);
?>
<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<meta name="color-scheme" content="dark">
<meta name="theme-color" content="#111115">
<meta name="robots" content="noindex, nofollow">
<title>ADBHelper</title>
<link rel="stylesheet" href="app.css?v=<?= $v ?>">
<link rel="manifest" href="manifest.webmanifest">
<link rel="icon" href="icon-192.png" type="image/png">
<link rel="apple-touch-icon" href="icon-192.png">
<script type="module" src="app.js?v=<?= $v ?>"></script>
</head>
<body>
<main id="app">
  <header class="top">
    <img class="logo" src="icon-192.png" alt="" width="34" height="34">
    <h1 id="title">ADBHelper</h1>
    <nav class="views" id="views" hidden>
      <button id="view-control" type="button"></button>
      <button id="view-settings" type="button"></button>
    </nav>
  </header>
  <p id="setup" class="setup">Loading…</p>
  <section id="remote" hidden>
    <p id="conn" class="conn"></p>
    <p id="proto" class="warn" hidden></p>
    <div id="control-view" class="control-grid">
      <div class="col">
        <div class="card">
          <h2 id="h-emulator"></h2>
          <p id="emulator" class="value"></p>
          <p id="running" class="value"></p>
          <p id="daily-step" class="muted" hidden></p>
        </div>
        <div class="card">
          <h2 id="h-actions"></h2>
          <div id="actions" class="actions"></div>
          <div id="routines-box" hidden>
            <h2 id="h-routines"></h2>
            <div id="routines" class="actions"></div>
          </div>
          <button id="stop" class="stop" type="button" disabled></button>
          <p id="cmd-status" class="muted"></p>
        </div>
      </div>
      <div class="col">
        <div class="card">
          <h2 id="h-activity"></h2>
          <div id="activity" class="activity"></div>
        </div>
        <div class="card">
          <div class="row">
            <h2 id="h-daily"></h2>
            <button id="refresh-daily" class="small" type="button"></button>
          </div>
          <div id="daily-result" class="daily"></div>
        </div>
      </div>
    </div>
    <div id="settings-view" hidden>
      <div id="settings-body" class="card settings"></div>
    </div>
    <footer class="foot">
      <p id="dev" class="muted"></p>
      <button id="forget" class="link" type="button"></button>
    </footer>
  </section>
</main>
</body>
</html>
