-- Wave 2B (F5-C4): Persistent Couple relationships and Advanced Guild metadata/applicants/posts.
CREATE TABLE couples (
  player_low_id INTEGER NOT NULL UNIQUE REFERENCES players(id),
  player_high_id INTEGER NOT NULL UNIQUE REFERENCES players(id),
  proposer_id INTEGER NOT NULL REFERENCES players(id),
  ring_sys_id INTEGER NOT NULL CHECK(ring_sys_id>0),
  ring_type INTEGER NOT NULL CHECK(ring_type BETWEEN 1 AND 30),
  ring_name TEXT NOT NULL DEFAULT '' CHECK(length(ring_name)<=64),
  propose_msg TEXT NOT NULL DEFAULT '' CHECK(length(propose_msg)<=512),
  memo_low TEXT NOT NULL DEFAULT '' CHECK(length(memo_low)<=256),
  memo_high TEXT NOT NULL DEFAULT '' CHECK(length(memo_high)<=256),
  created_at INTEGER NOT NULL CHECK(created_at>=0),
  anniversary_ymd INTEGER NOT NULL DEFAULT 0 CHECK(anniversary_ymd>=0),
  CHECK(player_low_id<player_high_id AND proposer_id IN (player_low_id,player_high_id)),
  PRIMARY KEY(player_low_id,player_high_id)
) STRICT;
CREATE INDEX couples_high ON couples(player_high_id,player_low_id);

ALTER TABLE guilds ADD COLUMN is_public INTEGER NOT NULL DEFAULT 1 CHECK(is_public IN (0,1));
ALTER TABLE guilds ADD COLUMN join_password TEXT NOT NULL DEFAULT '' CHECK(length(join_password)<=128);
ALTER TABLE guilds ADD COLUMN min_level INTEGER NOT NULL DEFAULT 1 CHECK(min_level BETWEEN 0 AND 999);
ALTER TABLE guilds ADD COLUMN introduction TEXT NOT NULL DEFAULT '' CHECK(length(introduction)<=600);
ALTER TABLE guilds ADD COLUMN guild_mark INTEGER NOT NULL DEFAULT 0 CHECK(guild_mark>=0);

ALTER TABLE guild_members ADD COLUMN sub_role INTEGER NOT NULL DEFAULT 0 CHECK(sub_role IN (0,1,2));

CREATE TABLE guild_applications (
  guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
  player_id INTEGER NOT NULL UNIQUE REFERENCES players(id),
  intro TEXT NOT NULL DEFAULT '' CHECK(length(intro)<=256),
  created_at INTEGER NOT NULL CHECK(created_at>=0),
  PRIMARY KEY(guild_id,player_id)
) STRICT;
CREATE INDEX guild_applications_guild ON guild_applications(guild_id,created_at,player_id);

CREATE TABLE guild_posts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  guild_id INTEGER NOT NULL REFERENCES guilds(id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK(kind IN ('notice','bbs')),
  author_id INTEGER NOT NULL REFERENCES players(id),
  title TEXT NOT NULL DEFAULT '' CHECK(length(title)<=128),
  body TEXT NOT NULL DEFAULT '' CHECK(length(body)<=1024),
  created_at INTEGER NOT NULL CHECK(created_at>=0)
) STRICT;
CREATE INDEX guild_posts_guild_kind ON guild_posts(guild_id,kind,id DESC);
