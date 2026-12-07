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
