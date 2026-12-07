<?php
// Copy this file to config.php ON THE SERVER ONLY and fill in the real values.
// Best place: one level above the web root. api.php looks there first, then next to itself.
// Never commit config.php (it is git-ignored).

define('DB_DSN', 'mysql:host=localhost;dbname=CHANGE_ME;charset=utf8mb4');
define('DB_USER', 'CHANGE_ME');
define('DB_PASS', 'CHANGE_ME');

// Kill switch: set to false and every request gets 503 with Retry-After: 300.
define('RELAY_ENABLED', true);

// Poll hint sent to all clients, in seconds (clients clamp: idle 1-60, active 1-10).
define('POLL_IDLE', 15);
define('POLL_ACTIVE', 1);
