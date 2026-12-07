<?php
// Copy this file to the server ONLY, named adbhelper-relay-config.php, in a folder ABOVE the web root
// (api.php walks up its parent folders looking for that name). If the host shows no such folder,
// name it config.php and put it next to api.php (it prints nothing). Never commit it (git-ignored).

define('DB_DSN', 'mysql:host=localhost;dbname=CHANGE_ME;charset=utf8mb4');
define('DB_USER', 'CHANGE_ME');
define('DB_PASS', 'CHANGE_ME');

// Kill switch: set to false and every request gets 503 with Retry-After: 300.
// Hard switch: the admin page cannot turn it back on (its own switch is the file relay-off.flag).
define('RELAY_ENABLED', true);

// Admin page (admin.php): hash of its password, made by relay/tools/make_admin_password.php.
// Without this line the admin page stays locked.
// define('ADMIN_PASS_HASH', 'PASTE_THE_LINE_FROM_THE_SCRIPT');

// Poll hint sent to all clients, in seconds (clients clamp: idle 1-60, active 1-10).
define('POLL_IDLE', 15);
define('POLL_ACTIVE', 1);
