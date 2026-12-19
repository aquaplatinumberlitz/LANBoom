-- F6-05: Drop The Tem (Săn Đồ Hiếm) & Season Point Shop persistent state
CREATE TABLE f6_dtt_state (
    player_id INTEGER PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    season_id INTEGER NOT NULL DEFAULT 1,
    my_point INTEGER NOT NULL DEFAULT 0 CHECK (my_point >= 0),
    season_point INTEGER NOT NULL DEFAULT 0 CHECK (season_point >= 0),
    claimed_mask INTEGER NOT NULL DEFAULT 0 CHECK (claimed_mask >= 0),
    lower_board_json TEXT NOT NULL,
    high_board_json TEXT NOT NULL,
    lower_lock_mask INTEGER NOT NULL DEFAULT 0 CHECK (lower_lock_mask >= 0 AND lower_lock_mask <= 255),
    high_lock_mask INTEGER NOT NULL DEFAULT 0 CHECK (high_lock_mask >= 0 AND high_lock_mask <= 255),
    spin_seq INTEGER NOT NULL DEFAULT 0 CHECK (spin_seq >= 0),
    pcroom_refresh_left INTEGER NOT NULL DEFAULT 3 CHECK (pcroom_refresh_left >= 0),
    updated_at_utc INTEGER NOT NULL
);

CREATE TABLE f6_dtt_season_purchases (
    player_id INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    shop_uid INTEGER NOT NULL,
    purchased_at_utc INTEGER NOT NULL,
    PRIMARY KEY (player_id, shop_uid)
);

CREATE INDEX idx_f6_dtt_season_purchases_player ON f6_dtt_season_purchases(player_id);
