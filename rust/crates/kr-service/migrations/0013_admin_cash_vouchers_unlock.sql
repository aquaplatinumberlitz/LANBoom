-- p521: Server-wide Unlock All override, Custom Vouchers (Event Coupons), and Player Cash (XU) ledger.
CREATE TABLE server_runtime_settings (
  id INTEGER PRIMARY KEY CHECK(id=1),
  unlock_all_override INTEGER NULL CHECK(unlock_all_override IN (0,1)),
  updated_at INTEGER NOT NULL CHECK(updated_at>=0),
  updated_by TEXT NOT NULL CHECK(length(updated_by) BETWEEN 1 AND 64)
) STRICT;

CREATE TABLE custom_vouchers (
  coupon_code TEXT PRIMARY KEY CHECK(length(coupon_code) BETWEEN 1 AND 64),
  lucci_reward INTEGER NOT NULL DEFAULT 0 CHECK(lucci_reward>=0),
  cash_reward INTEGER NOT NULL DEFAULT 0 CHECK(cash_reward>=0),
  items_json TEXT NOT NULL DEFAULT '[]',
  max_uses INTEGER NOT NULL DEFAULT 0 CHECK(max_uses>=0),
  used_count INTEGER NOT NULL DEFAULT 0 CHECK(used_count>=0),
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  note TEXT NOT NULL DEFAULT '',
  created_by TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL CHECK(created_at>=0)
) STRICT;

ALTER TABLE player_coupon_redemptions
  ADD COLUMN cash_granted INTEGER NOT NULL DEFAULT 0 CHECK(cash_granted>=0);

CREATE TABLE player_cash (
  player_id INTEGER PRIMARY KEY REFERENCES players(id),
  cash INTEGER NOT NULL DEFAULT 0 CHECK(cash>=0),
  updated_at INTEGER NOT NULL CHECK(updated_at>=0)
) STRICT;

CREATE TABLE cash_ledger_entries (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  player_id INTEGER NOT NULL REFERENCES players(id),
  kind TEXT NOT NULL CHECK(length(kind) BETWEEN 1 AND 64),
  delta INTEGER NOT NULL,
  balance_after INTEGER NOT NULL CHECK(balance_after>=0),
  idempotency_key TEXT NOT NULL UNIQUE CHECK(length(idempotency_key) BETWEEN 1 AND 128),
  detail TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL CHECK(created_at>=0)
) STRICT;
CREATE INDEX cash_ledger_player_history ON cash_ledger_entries(player_id,id);

-- p522: Dynamic Shop Item Price & Currency Overrides, Scheduled % Sale Campaigns, and TLShop Flash Sale Shelf.
CREATE TABLE shop_item_overrides (
  item_key INTEGER PRIMARY KEY CHECK(item_key>0),
  price INTEGER NOT NULL CHECK(price>=0),
  ref_price INTEGER NOT NULL DEFAULT 0 CHECK(ref_price>=0),
  currency INTEGER NOT NULL CHECK(currency IN (0,1)),
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  note TEXT NOT NULL DEFAULT '',
  updated_by TEXT NOT NULL DEFAULT '',
  updated_at INTEGER NOT NULL CHECK(updated_at>=0)
) STRICT;

CREATE TABLE shop_sale_campaigns (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 128),
  discount_percent INTEGER NOT NULL CHECK(discount_percent BETWEEN 1 AND 100),
  target_scope TEXT NOT NULL CHECK(target_scope IN ('all','lucci','cash','items')),
  item_keys_json TEXT NOT NULL DEFAULT '[]',
  start_utc INTEGER NOT NULL CHECK(start_utc>=0),
  end_utc INTEGER NOT NULL CHECK(end_utc>start_utc),
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  created_by TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL CHECK(created_at>=0)
) STRICT;

CREATE TABLE tlshop_flash_items (
  tl_item_key INTEGER PRIMARY KEY AUTOINCREMENT,
  sys_item_id INTEGER NOT NULL CHECK(sys_item_id>0),
  title TEXT NOT NULL CHECK(length(title) BETWEEN 1 AND 128),
  desc_text TEXT NOT NULL DEFAULT '',
  qty INTEGER NOT NULL DEFAULT 1 CHECK(qty>=1),
  duration_days INTEGER NOT NULL DEFAULT 30 CHECK(duration_days>=0),
  grade INTEGER NOT NULL DEFAULT 1 CHECK(grade BETWEEN 1 AND 3),
  currency INTEGER NOT NULL DEFAULT 0 CHECK(currency IN (0,1)),
  orig_price INTEGER NOT NULL DEFAULT 0 CHECK(orig_price>=0),
  sale_price INTEGER NOT NULL DEFAULT 0 CHECK(sale_price>=0),
  badge_text TEXT NOT NULL DEFAULT '-50%',
  is_hot INTEGER NOT NULL DEFAULT 1 CHECK(is_hot IN (0,1)),
  start_utc INTEGER NOT NULL DEFAULT 0 CHECK(start_utc>=0),
  end_utc INTEGER NOT NULL DEFAULT 0 CHECK(end_utc>=0),
  enabled INTEGER NOT NULL DEFAULT 1 CHECK(enabled IN (0,1)),
  updated_at INTEGER NOT NULL CHECK(updated_at>=0)
) STRICT;
