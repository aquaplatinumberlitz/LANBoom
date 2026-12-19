-- F6-11: Minigames persistence (LuckyCard post-match offers, CAMarble board state, 5x5 Bingo card).

CREATE TABLE IF NOT EXISTS f6_lucky_card_offers (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    player_id       INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    round_tag       INTEGER NOT NULL,
    cards_json      TEXT NOT NULL,
    claimed_idx     INTEGER,
    created_at      INTEGER NOT NULL,
    claimed_at      INTEGER
);
CREATE INDEX IF NOT EXISTS idx_f6_lucky_card_player
    ON f6_lucky_card_offers(player_id, claimed_idx, id DESC);

CREATE TABLE IF NOT EXISTS f6_camarble_state (
    player_id       INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    board_id        INTEGER NOT NULL DEFAULT 0,
    tile_pos        INTEGER NOT NULL DEFAULT 1,
    lap_count       INTEGER NOT NULL DEFAULT 0,
    dice_left       INTEGER NOT NULL DEFAULT 5,
    last_dice       INTEGER NOT NULL DEFAULT 1,
    reward_flags    INTEGER NOT NULL DEFAULT 0,
    stars           INTEGER NOT NULL DEFAULT 0,
    updated_at      INTEGER NOT NULL,
    PRIMARY KEY (player_id, board_id)
);

CREATE TABLE IF NOT EXISTS f6_bingo_state (
    player_id            INTEGER PRIMARY KEY REFERENCES players(id) ON DELETE CASCADE,
    drawn_mask           INTEGER NOT NULL DEFAULT 0,
    completed_lines_mask INTEGER NOT NULL DEFAULT 0,
    draws_left           INTEGER NOT NULL DEFAULT 5,
    total_bingos         INTEGER NOT NULL DEFAULT 0,
    last_number          INTEGER NOT NULL DEFAULT 0,
    updated_at           INTEGER NOT NULL
);
