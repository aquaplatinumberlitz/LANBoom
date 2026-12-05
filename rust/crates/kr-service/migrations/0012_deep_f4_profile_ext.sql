-- Wave 2A (p501a): Extended MyPage profile, Pet care state, Event Coupon redemptions, and Direct Gifts.
CREATE TABLE player_profile_ext (
  player_id INTEGER PRIMARY KEY REFERENCES players(id),
  self_intro BLOB NOT NULL DEFAULT x'' CHECK(length(self_intro)<=256),
  show_self_intro INTEGER NOT NULL DEFAULT 1 CHECK(show_self_intro IN (0,1)),
  open_real_name INTEGER NOT NULL DEFAULT 0 CHECK(open_real_name IN (0,1)),
  email TEXT NOT NULL DEFAULT '' CHECK(length(email)<=128),
  couple_intro BLOB NOT NULL DEFAULT x'' CHECK(length(couple_intro)<=256),
  title_w1 INTEGER NOT NULL DEFAULT 0 CHECK(title_w1>=0),
  title_w2 INTEGER NOT NULL DEFAULT 0 CHECK(title_w2>=0),
  updated_at INTEGER NOT NULL CHECK(updated_at>=0)
) STRICT;

CREATE TABLE player_pets (
  player_id INTEGER NOT NULL REFERENCES players(id),
  pet_type INTEGER NOT NULL CHECK(pet_type BETWEEN 1 AND 94),
  pet_sys_id INTEGER NOT NULL CHECK(pet_sys_id>0),
  custom_name BLOB NOT NULL DEFAULT x'' CHECK(length(custom_name)<=64),
  affection INTEGER NOT NULL DEFAULT 5 CHECK(affection BETWEEN 0 AND 10),
  upgrade_level INTEGER NOT NULL DEFAULT 0 CHECK(upgrade_level BETWEEN 0 AND 3),
  is_limitless_unsealed INTEGER NOT NULL DEFAULT 0 CHECK(is_limitless_unsealed IN (0,1)),
  pet_bag_id INTEGER NOT NULL DEFAULT 4294967295 CHECK(pet_bag_id>=0),
  equipped INTEGER NOT NULL DEFAULT 1 CHECK(equipped IN (0,1)),
  updated_at INTEGER NOT NULL CHECK(updated_at>=0),
  PRIMARY KEY(player_id,pet_type)
) STRICT;

CREATE TABLE player_coupon_redemptions (
  account_id INTEGER NOT NULL REFERENCES accounts(id),
  coupon_code TEXT NOT NULL CHECK(length(coupon_code) BETWEEN 1 AND 64),
  player_id INTEGER NOT NULL REFERENCES players(id),
  lucci_granted INTEGER NOT NULL DEFAULT 0 CHECK(lucci_granted>=0),
  redeemed_at INTEGER NOT NULL CHECK(redeemed_at>=0),
  PRIMARY KEY(account_id,coupon_code)
) STRICT;

CREATE TABLE player_gifts (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  sender_player_id INTEGER NOT NULL REFERENCES players(id),
  recipient_player_id INTEGER NOT NULL REFERENCES players(id),
  shop_item_key INTEGER NOT NULL CHECK(shop_item_key>0),
  quantity INTEGER NOT NULL CHECK(quantity>=1),
  memo BLOB NOT NULL DEFAULT x'' CHECK(length(memo)<=256),
  unread INTEGER NOT NULL DEFAULT 1 CHECK(unread IN (0,1)),
  created_at INTEGER NOT NULL CHECK(created_at>=0)
) STRICT;
CREATE INDEX player_gifts_recipient_unread ON player_gifts(recipient_player_id,unread,id DESC);
