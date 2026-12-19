-- F6-04: Persistent calendar-day-locked DailyMission & Attendance tables.
CREATE TABLE f6_daily_wallets (
    player_id INTEGER PRIMARY KEY REFERENCES players(id) ON DELETE CASCADE,
    dm_coins INTEGER NOT NULL DEFAULT 0 CHECK (dm_coins >= 0),
    total_checkin_days INTEGER NOT NULL DEFAULT 0 CHECK (total_checkin_days >= 0),
    last_checkin_day INTEGER NOT NULL DEFAULT -1,
    updated_at INTEGER NOT NULL
);

CREATE TABLE f6_daily_missions (
    player_id INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    day_key INTEGER NOT NULL,
    mission_id INTEGER NOT NULL,
    mission_key TEXT NOT NULL,
    progress INTEGER NOT NULL DEFAULT 0 CHECK (progress >= 0),
    goal INTEGER NOT NULL CHECK (goal >= 1),
    reward_coins INTEGER NOT NULL CHECK (reward_coins >= 0),
    rewarded INTEGER NOT NULL DEFAULT 0 CHECK (rewarded IN (0, 1)),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (player_id, day_key, mission_id)
);
