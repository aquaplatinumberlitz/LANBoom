-- F6-09 Battle Pass (CAPass): persistent season points, Plus unlock, tier claim history,
-- and CAPass Coin Shop purchase restriction counters.

CREATE TABLE IF NOT EXISTS f6_capass_state (
    player_id       INTEGER NOT NULL,
    season_id       INTEGER NOT NULL DEFAULT 1,
    pass_points     INTEGER NOT NULL DEFAULT 0 CHECK (pass_points >= 0),
    has_plus        INTEGER NOT NULL DEFAULT 0 CHECK (has_plus IN (0, 1)),
    updated_at_utc  INTEGER NOT NULL,
    PRIMARY KEY (player_id, season_id),
    FOREIGN KEY (player_id) REFERENCES players(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS f6_capass_claims (
    player_id       INTEGER NOT NULL,
    season_id       INTEGER NOT NULL DEFAULT 1,
    point_item_sn   INTEGER NOT NULL,
    claimed_at_utc  INTEGER NOT NULL,
    PRIMARY KEY (player_id, season_id, point_item_sn),
    FOREIGN KEY (player_id) REFERENCES players(id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS f6_capass_shop_purchases (
    player_id           INTEGER NOT NULL,
    season_id           INTEGER NOT NULL DEFAULT 1,
    shop_uid            INTEGER NOT NULL,
    bought_count        INTEGER NOT NULL DEFAULT 0 CHECK (bought_count >= 0),
    last_bought_at_utc  INTEGER NOT NULL,
    PRIMARY KEY (player_id, season_id, shop_uid),
    FOREIGN KEY (player_id) REFERENCES players(id) ON DELETE CASCADE
);
