-- ADBHelper relay schema (spec 10.3). Safe to run more than once.
CREATE TABLE IF NOT EXISTS relay_message (
  id      BIGINT UNSIGNED  NOT NULL AUTO_INCREMENT PRIMARY KEY,
  box     BINARY(32)       NOT NULL,   -- SHA-256 of the mailbox ID
  created INT UNSIGNED     NOT NULL,   -- unix seconds
  body    VARBINARY(12300) NOT NULL,   -- decoded blob
  KEY box_id (box, id),
  KEY created (created)
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS relay_rate (
  box     BINARY(32)   NOT NULL,       -- SHA-256 of the mailbox ID, or 32 zero bytes = global
  minute  INT UNSIGNED NOT NULL,       -- unix time / 60
  `reads`  INT UNSIGNED NOT NULL DEFAULT 0,
  `writes` INT UNSIGNED NOT NULL DEFAULT 0,
  PRIMARY KEY (box, minute)
) ENGINE=InnoDB;

-- Usage counts (spec 10.7): numbers only, see relay_stats() in api.php.
CREATE TABLE IF NOT EXISTS relay_seen (
  dev     BINARY(32)       NOT NULL,   -- HMAC-SHA256(mailbox ID, salt of the day); not joinable to the tables above
  role    TINYINT UNSIGNED NOT NULL,   -- 1 = PC, 2 = phone
  minute  INT UNSIGNED     NOT NULL,   -- last seen, unix time / 60; deleted a few minutes later
  PRIMARY KEY (dev, role),
  KEY minute (minute)
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS relay_salt (
  day     INT UNSIGNED NOT NULL PRIMARY KEY,   -- unix time / 86400 (UTC day)
  salt    BINARY(32)   NOT NULL                -- random; deleted when the day is over
) ENGINE=InnoDB;

CREATE TABLE IF NOT EXISTS relay_stat_hour (
  hour    INT UNSIGNED NOT NULL PRIMARY KEY,   -- unix time / 3600; kept 14 days
  pcs     INT UNSIGNED NOT NULL DEFAULT 0,     -- peak of PCs online (seen in the last 2 minutes)
  phones  INT UNSIGNED NOT NULL DEFAULT 0,     -- peak of watched PCs (phones of one PC share a mailbox)
  rpm     INT UNSIGNED NOT NULL DEFAULT 0      -- peak of requests per minute
) ENGINE=InnoDB;

-- Admin page lockout: one row per failed login, counted globally (no IPs); deleted after 15 minutes.
CREATE TABLE IF NOT EXISTS relay_admin_fail (
  id      BIGINT UNSIGNED NOT NULL AUTO_INCREMENT PRIMARY KEY,
  at      INT UNSIGNED    NOT NULL,            -- unix seconds
  KEY at (at)
) ENGINE=InnoDB;
