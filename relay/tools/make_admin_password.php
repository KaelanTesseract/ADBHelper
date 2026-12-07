<?php
// Makes the admin page password. Run on your own PC (never on the server):
//   php relay/tools/make_admin_password.php
// The password goes ONLY into relay/tools/admin-password.txt (git-ignored); it is never printed.
// The script prints the line to paste into the server config: define('ADMIN_PASS_HASH', '...');
// Run it again with --force to replace an existing password.

declare(strict_types=1);

const PASSWORD_FILE = __DIR__ . '/admin-password.txt';
const PASSWORD_LENGTH = 24;
// No look-alikes (0/O, 1/l/I) so the password can be typed from the file without mistakes.
const ALPHABET = 'abcdefghijkmnpqrstuvwxyzABCDEFGHJKLMNPQRSTUVWXYZ23456789';

if (PHP_SAPI !== 'cli') {
    exit(1);
}
$force = in_array('--force', array_slice($argv, 1), true);
if (is_file(PASSWORD_FILE) && !$force) {
    fwrite(STDERR, PASSWORD_FILE . " already exists. Use it, or run again with --force to make a new password.\n");
    exit(1);
}

$password = '';
for ($i = 0; $i < PASSWORD_LENGTH; $i++) {
    $password .= ALPHABET[random_int(0, strlen(ALPHABET) - 1)];
}

$old = umask(0077);
$ok = file_put_contents(PASSWORD_FILE, $password . "\n", LOCK_EX);
umask($old);
if ($ok === false) {
    fwrite(STDERR, 'Could not write ' . PASSWORD_FILE . "\n");
    exit(1);
}
@chmod(PASSWORD_FILE, 0600);

$hash = password_hash($password, PASSWORD_DEFAULT);
$password = '';

echo "Password written to " . PASSWORD_FILE . " (open it to log in; it is git-ignored).\n";
echo "Paste this line into the config file on the server (adbhelper-relay-config.php or config.php):\n\n";
echo "define('ADMIN_PASS_HASH', '" . $hash . "');\n";
