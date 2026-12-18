-- F6-10: MagicBookMarket (`CMagicBookMarketStage`) & Exchange (`CExchangeStage`) persistent tables.

CREATE TABLE IF NOT EXISTS f6_player_magic_books (
    uid             INTEGER PRIMARY KEY AUTOINCREMENT,
    player_id       INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    mat1_item_id    INTEGER NOT NULL,
    mat2_item_id    INTEGER NOT NULL,
    result_item_id  INTEGER NOT NULL,
    tradable        INTEGER NOT NULL DEFAULT 1,
    qty_or_level    INTEGER NOT NULL DEFAULT 1,
    created_at_utc  INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_f6_player_magic_books_player
    ON f6_player_magic_books(player_id, tradable);

CREATE TABLE IF NOT EXISTS f6_magic_book_listings (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_player_id INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    seller_name      TEXT NOT NULL,
    book_uid         INTEGER NOT NULL,
    mat1_item_id     INTEGER NOT NULL,
    mat2_item_id     INTEGER NOT NULL,
    result_item_id   INTEGER NOT NULL,
    qty_or_level     INTEGER NOT NULL DEFAULT 1,
    price_cash       INTEGER NOT NULL,
    status           TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'sold', 'cancelled')),
    buyer_player_id  INTEGER,
    created_at_utc   INTEGER NOT NULL,
    sold_at_utc      INTEGER
) STRICT;

CREATE INDEX IF NOT EXISTS idx_f6_magic_book_listings_active
    ON f6_magic_book_listings(status, result_item_id, id DESC);

CREATE TABLE IF NOT EXISTS f6_magic_book_sales_inbox (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    seller_player_id INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    result_item_id   INTEGER NOT NULL,
    price_cash       INTEGER NOT NULL,
    buyer_name       TEXT NOT NULL,
    delivered        INTEGER NOT NULL DEFAULT 0,
    created_at_utc   INTEGER NOT NULL
) STRICT;

CREATE INDEX IF NOT EXISTS idx_f6_magic_book_sales_inbox_seller
    ON f6_magic_book_sales_inbox(seller_player_id, delivered);

CREATE TABLE IF NOT EXISTS f6_exchange_trades (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    room_id          INTEGER NOT NULL,
    player_a_id      INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    player_b_id      INTEGER NOT NULL REFERENCES players(id) ON DELETE CASCADE,
    a_lucci          INTEGER NOT NULL,
    b_lucci          INTEGER NOT NULL,
    a_items_json     TEXT NOT NULL,
    b_items_json     TEXT NOT NULL,
    completed_at_utc INTEGER NOT NULL
) STRICT;
