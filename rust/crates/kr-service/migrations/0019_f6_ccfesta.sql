-- F6-12: CCFesta (Lễ Hội Sáng Tạo / CustomMap Festa) persistent profile & vote state

CREATE TABLE IF NOT EXISTS f6_ccfesta_profiles (
    player_id INTEGER PRIMARY KEY REFERENCES players(id) ON DELETE CASCADE,
    grade INTEGER NOT NULL DEFAULT 1,
    points INTEGER NOT NULL DEFAULT 0,
    wins INTEGER NOT NULL DEFAULT 0,
    play_count INTEGER NOT NULL DEFAULT 0,
    play_time_sec INTEGER NOT NULL DEFAULT 0,
    vote_tickets INTEGER NOT NULL DEFAULT 3,
    updated_at_utc INTEGER NOT NULL
) STRICT;

CREATE TABLE IF NOT EXISTS f6_ccfesta_votes (
    player_id INTEGER PRIMARY KEY REFERENCES players(id) ON DELETE CASCADE,
    map_id INTEGER NOT NULL,
    vote_type INTEGER NOT NULL DEFAULT 1,
    voted_at_utc INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_f6_ccfesta_votes_map ON f6_ccfesta_votes(map_id);
