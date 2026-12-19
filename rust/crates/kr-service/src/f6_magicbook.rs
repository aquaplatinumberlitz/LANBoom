//! F6-10A: Real MagicBookMarket (`Chợ Sách Phép` — `CMagicBookMarketStage`, Stage 21) engine.
//!
//! Verified against `kr-full.exe` (`docs/f6/re-exchange-magicbook.md`):
//! - `S->C 17 ch[21] = 1` unlocks `GlobalUI/BtMagicBookMarket` (button ID `6023`).
//! - `C->S 606` (`Enter`) -> `S->C 449` (`ok=1`) + `S->C 410` (bag) + `411/412/413` (config) + `S->C 18` (Cash)
//! - `C->S 504` / `505` -> aux / `S->C 410` bag refresh
//! - `C->S 576` (`Open`) -> `S->C 450` (active listings) + pending `S->C 454` sold-item alerts
//! - `C->S 607` (`Category`) / `C->S 608` (`Search`) -> `S->C 451` (filtered listings)
//! - `C->S 609` (`Register`) -> atomic SQLite move from bag to market -> `S->C 452` + `S->C 450`
//! - `C->S 610` (`Buy`) -> atomic SQLite anti-double-buy + cash transfer -> buyer `S->C 453` + `S->C 18` + `S->C 450`,
//!   and seller (cross-session if online!) `S->C 18` + `S->C 454`.

#![deny(unsafe_code)]

use crate::{
    accounts::{F6MagicBookBuyError, F6MagicBookListingRow, F6MagicBookRow, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    CASH_SYNC_S2C_OPCODE, cash18,
    f6_events::{
        MagicBookBuyRequest610, MagicBookItemWire, MagicBookKeyWire, MagicBookListingEntry,
        MagicBookRegisterRequest609, decode_magic_book_cat_607, decode_magic_book_enter_606,
        decode_magic_book_search_608, encode_magic_book_allowed_items_413,
        encode_magic_book_bag_410, encode_magic_book_buy_result_453,
        encode_magic_book_categories_412, encode_magic_book_enter_449,
        encode_magic_book_listings_451, encode_magic_book_open_450_listings,
        encode_magic_book_prices_411, encode_magic_book_register_ack_452,
        encode_magic_book_rewards_454,
    },
    text949x, wire_cash_u32,
};
use std::io;

/// Allowed MagicBook registration prices in Cash (`S->C 411` — 5 choices matches `sub_11595F0` 5-btn layout).
pub const MAGIC_BOOK_ALLOWED_PRICES: &[u32] = &[100, 200, 500, 1_000, 2_000];

/// Curated MagicBook catalog `(result_item_id, category_id)` (`S->C 412` & `S->C 413`).
pub const MAGIC_BOOK_CATALOG: &[(u32, u32)] = &[
    (crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID, 1), // 150443: Búa đập trứng
    (crate::f6_gachapon::BINGBING_GLORY_SYS_ID, 1), // 150457: Vé quay BingBing
    (151_348, 2),                                   // Cần câu tập sự
    (151_350, 2),                                   // Mồi tôm
    (10_008, 3),                                    // Loa
    (50_001, 3),                                    // Kim
];

/// Starter tradable MagicBooks seeded once per player on first MagicBook bag load (`mat1, mat2, result`).
pub const STARTER_MAGIC_BOOKS: &[(u32, u32, u32)] = &[
    (
        crate::f6_magic_market::MM_POWDER_WHITE_SYS_ID,
        crate::f6_magic_market::MM_POWDER_RED_SYS_ID,
        crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID,
    ),
    (
        crate::f6_magic_market::MM_POWDER_RED_SYS_ID,
        crate::f6_magic_market::MM_POWDER_GOLD_SYS_ID,
        crate::f6_gachapon::BINGBING_GLORY_SYS_ID,
    ),
];

#[derive(Debug, Default)]
pub struct F6MagicBookEngine {
    english: bool,
}

impl F6MagicBookEngine {
    pub fn with_english(english: bool) -> Self {
        Self { english }
    }

    pub const fn recognizes(opcode: u32) -> bool {
        matches!(opcode, 504 | 505 | 576 | 606 | 607 | 608 | 609 | 610)
    }

    fn encode_name_bytes(name: &str) -> Vec<u8> {
        text949x::encode(name).unwrap_or_else(|_| name.as_bytes().to_vec())
    }

    fn to_item_wire(row: &F6MagicBookRow) -> MagicBookItemWire {
        MagicBookItemWire {
            key: MagicBookKeyWire {
                mat1_item_id: row.mat1_item_id,
                mat2_item_id: row.mat2_item_id,
                result_item_id: row.result_item_id,
                extra: 0,
            },
            uid: row.uid,
            tradable: u8::from(row.tradable),
            qty_or_level: row.qty_or_level,
            filetime: [0; 8],
        }
    }

    fn to_listing_entry(row: &F6MagicBookListingRow) -> MagicBookListingEntry {
        MagicBookListingEntry::from_market_row(
            row.id,
            row.qty_or_level,
            row.price_cash,
            Self::encode_name_bytes(&row.seller_name),
            row.mat1_item_id,
            row.mat2_item_id,
            row.result_item_id,
        )
    }

    pub fn config_packets(&self, player_id: i64) -> io::Result<Vec<C4Delivery>> {
        let allowed_ids: Vec<u32> = MAGIC_BOOK_CATALOG.iter().map(|&(id, _)| id).collect();
        Ok(vec![
            C4Delivery::packet(
                player_id,
                411,
                encode_magic_book_prices_411(MAGIC_BOOK_ALLOWED_PRICES)?,
            ),
            C4Delivery::packet(
                player_id,
                412,
                encode_magic_book_categories_412(MAGIC_BOOK_CATALOG)?,
            ),
            C4Delivery::packet(
                player_id,
                413,
                encode_magic_book_allowed_items_413(&allowed_ids)?,
            ),
        ])
    }

    fn bag_packet(
        store: &Store,
        player_id: i64,
        player_idx: u8,
        now_utc: i64,
    ) -> io::Result<C4Delivery> {
        let books = store
            .f6_magicbook_list_bag_or_seed(player_id, STARTER_MAGIC_BOOKS, now_utc)
            .map_err(|_| io::Error::other("magic book bag load failed"))?;
        let wire_items: Vec<MagicBookItemWire> = books.iter().map(Self::to_item_wire).collect();
        Ok(C4Delivery::packet(
            player_id,
            410,
            encode_magic_book_bag_410(player_idx, &wire_items)?,
        ))
    }

    fn listings_from_db(
        store: &Store,
        filter_item_ids: Option<&[u32]>,
    ) -> io::Result<Vec<MagicBookListingEntry>> {
        let rows = store
            .f6_magicbook_active_listings(filter_item_ids)
            .map_err(|_| io::Error::other("magic book listings query failed"))?;
        Ok(rows.iter().map(Self::to_listing_entry).collect())
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        opcode: u32,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        match opcode {
            504 => Ok(Vec::new()),
            505 => {
                let player_idx = if body.is_empty() {
                    0
                } else {
                    decode_magic_book_enter_606(body).unwrap_or(0)
                };
                Ok(vec![Self::bag_packet(
                    store, player_id, player_idx, now_utc,
                )?])
            }
            606 => {
                let player_idx = decode_magic_book_enter_606(body)?;
                let mut out = self.config_packets(player_id)?;
                out.push(Self::bag_packet(store, player_id, player_idx, now_utc)?);
                if let Ok(cash) = store.f6_magicbook_player_cash(player_id, now_utc)
                    && let Ok(wc) = wire_cash_u32(cash)
                {
                    out.push(C4Delivery::packet(
                        player_id,
                        CASH_SYNC_S2C_OPCODE,
                        cash18(player_idx, wc)?,
                    ));
                }
                let notice = if self.english {
                    Self::encode_name_bytes("Magic Book Market - F2P Player Exchange")
                } else {
                    Self::encode_name_bytes("Chợ Sách Phép LANBoom")
                };
                out.push(C4Delivery::packet(
                    player_id,
                    449,
                    encode_magic_book_enter_449(1, &notice)?,
                ));
                Ok(out)
            }
            576 => {
                let listings = Self::listings_from_db(store, None)?;
                let mut out = vec![C4Delivery::packet(
                    player_id,
                    450,
                    encode_magic_book_open_450_listings(&listings)?,
                )];
                if let Ok(sold) = store.f6_magicbook_pop_sales_inbox(player_id, now_utc)
                    && !sold.is_empty()
                {
                    let encoded_names: Vec<(u32, u32, Vec<u8>)> = sold
                        .iter()
                        .map(|s| {
                            (
                                s.result_item_id,
                                s.price_cash,
                                Self::encode_name_bytes(&s.buyer_name),
                            )
                        })
                        .collect();
                    let refs: Vec<(u32, u32, &[u8])> = encoded_names
                        .iter()
                        .map(|(id, p, n)| (*id, *p, n.as_slice()))
                        .collect();
                    out.push(C4Delivery::packet(
                        player_id,
                        454,
                        encode_magic_book_rewards_454(&refs)?,
                    ));
                }
                Ok(out)
            }
            607 => {
                let (cat_id, _page) = decode_magic_book_cat_607(body)?;
                let cat_ids: Vec<u32> = if cat_id == 0 {
                    Vec::new()
                } else {
                    MAGIC_BOOK_CATALOG
                        .iter()
                        .filter(|&&(_, c)| c == u32::from(cat_id))
                        .map(|&(id, _)| id)
                        .collect()
                };
                let filter = if cat_id == 0 {
                    None
                } else {
                    Some(cat_ids.as_slice())
                };
                let listings = Self::listings_from_db(store, filter)?;
                Ok(vec![C4Delivery::packet(
                    player_id,
                    451,
                    encode_magic_book_listings_451(&listings)?,
                )])
            }
            608 => {
                let (_query, _page, _flag, ids) = decode_magic_book_search_608(body)?;
                let filter = if ids.is_empty() {
                    None
                } else {
                    Some(ids.as_slice())
                };
                let listings = Self::listings_from_db(store, filter)?;
                Ok(vec![C4Delivery::packet(
                    player_id,
                    451,
                    encode_magic_book_listings_451(&listings)?,
                )])
            }
            609 => {
                let req = MagicBookRegisterRequest609::decode(body)?;
                match store.f6_magicbook_register_atomic(
                    player_id,
                    req.book_uid,
                    req.price_cash,
                    MAGIC_BOOK_ALLOWED_PRICES,
                    now_utc,
                ) {
                    Ok(_row) => {
                        let listings = Self::listings_from_db(store, None)?;
                        Ok(vec![
                            C4Delivery::packet(
                                player_id,
                                452,
                                encode_magic_book_register_ack_452(
                                    req.player_idx,
                                    1,
                                    1,
                                    req.book_uid,
                                )?,
                            ),
                            C4Delivery::packet(
                                player_id,
                                450,
                                encode_magic_book_open_450_listings(&listings)?,
                            ),
                        ])
                    }
                    Err(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        452,
                        encode_magic_book_register_ack_452(req.player_idx, 0, 0, req.book_uid)?,
                    )]),
                }
            }
            610 => {
                let req = MagicBookBuyRequest610::decode(body)?;
                match store.f6_magicbook_buy_atomic(
                    player_id,
                    req.listing_uid,
                    req.result_item_id,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        let item_wire = Self::to_item_wire(&receipt.bought_book);
                        let listings = Self::listings_from_db(store, None)?;
                        let mut out = vec![
                            C4Delivery::packet(
                                player_id,
                                453,
                                encode_magic_book_buy_result_453(1, 0, Some(&item_wire))?,
                            ),
                            C4Delivery::packet(
                                player_id,
                                CASH_SYNC_S2C_OPCODE,
                                cash18(0, wire_cash_u32(receipt.buyer_new_cash)?)?,
                            ),
                            C4Delivery::packet(
                                player_id,
                                450,
                                encode_magic_book_open_450_listings(&listings)?,
                            ),
                        ];
                        // Cross-session live credit + sold toast for seller (if online!).
                        out.push(C4Delivery::packet(
                            receipt.seller_player_id,
                            CASH_SYNC_S2C_OPCODE,
                            cash18(0, wire_cash_u32(receipt.seller_new_cash)?)?,
                        ));
                        let buyer_name_bytes = Self::encode_name_bytes(&receipt.buyer_name);
                        out.push(C4Delivery::packet(
                            receipt.seller_player_id,
                            454,
                            encode_magic_book_rewards_454(&[(
                                receipt.bought_book.result_item_id,
                                receipt.price_cash,
                                &buyer_name_bytes,
                            )])?,
                        ));
                        Ok(out)
                    }
                    Err(F6MagicBookBuyError::AlreadyHave) => Ok(vec![C4Delivery::packet(
                        player_id,
                        453,
                        encode_magic_book_buy_result_453(1, 1, None)?,
                    )]),
                    Err(F6MagicBookBuyError::AlreadySold) => Ok(vec![C4Delivery::packet(
                        player_id,
                        453,
                        encode_magic_book_buy_result_453(1, 2, None)?,
                    )]),
                    Err(
                        F6MagicBookBuyError::SelfBuy
                        | F6MagicBookBuyError::InsufficientCash
                        | F6MagicBookBuyError::Storage,
                    ) => Ok(vec![C4Delivery::packet(
                        player_id,
                        453,
                        encode_magic_book_buy_result_453(1, 3, None)?,
                    )]),
                }
            }
            _ => Ok(Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, Store};
    use kr_wire::kr00967::decode_cash18;

    const ADMIN: Admin<'static> = Admin {
        actor: "test-admin",
        reason: "f6-10 magicbook test",
    };

    #[test]
    fn f6_10_magicbook_register_buy_anti_double_buy_and_relogin_persist() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("f6-magicbook-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let db = dir.join("mb.sqlite");
        let mut store = Store::open(&db).unwrap();
        let now = 1_700_000_100;
        let seller = store
            .create_account(&ADMIN, "seller1", "SellerA", b"StrongPass123!", Some(now))
            .unwrap();
        let buyer1 = store
            .create_account(&ADMIN, "buyer1", "BuyerB", b"StrongPass123!", Some(now + 1))
            .unwrap();
        let buyer2 = store
            .create_account(&ADMIN, "buyer2", "BuyerC", b"StrongPass123!", Some(now + 2))
            .unwrap();
        store
            .admin_grant_cash(&ADMIN, buyer1.player_id, 1_500, "seed-b1", Some(now + 3))
            .unwrap();
        store
            .admin_grant_cash(&ADMIN, buyer2.player_id, 1_500, "seed-b2", Some(now + 4))
            .unwrap();

        let mut engine = F6MagicBookEngine::with_english(false);

        // Seller enters Stage 21 (C->S 606): seeds 2 starter tradable MagicBooks!
        let enter_body = kr_wire::write_uint(0, kr_wire::Width::U8).unwrap();
        let enter_pkts = engine
            .dispatch(&mut store, seller.player_id, 606, &enter_body, now + 5)
            .unwrap();
        assert!(enter_pkts.iter().any(|d| d.opcode == 449));
        assert!(enter_pkts.iter().any(|d| d.opcode == 410));
        assert!(enter_pkts.iter().any(|d| d.opcode == 411));
        assert!(enter_pkts.iter().any(|d| d.opcode == 412));
        assert!(enter_pkts.iter().any(|d| d.opcode == 413));

        let bag = store
            .f6_magicbook_list_bag_or_seed(seller.player_id, STARTER_MAGIC_BOOKS, now + 5)
            .unwrap();
        assert_eq!(bag.len(), 2);
        let first_book = bag[0].clone();

        // Seller lists book #1 for 500 Cash (C->S 609).
        let reg_body = MagicBookRegisterRequest609 {
            player_idx: 0,
            book_uid: first_book.uid,
            price_cash: 500,
        }
        .encode()
        .unwrap();
        let reg_pkts = engine
            .dispatch(&mut store, seller.player_id, 609, &reg_body, now + 6)
            .unwrap();
        assert!(reg_pkts.iter().any(|d| d.opcode == 452));
        assert!(reg_pkts.iter().any(|d| d.opcode == 450));
        assert_eq!(
            store
                .f6_magicbook_list_bag_or_seed(seller.player_id, STARTER_MAGIC_BOOKS, now + 6)
                .unwrap()
                .len(),
            1
        );

        let active = store.f6_magicbook_active_listings(None).unwrap();
        assert_eq!(active.len(), 1);
        let listing = active[0].clone();
        assert_eq!(listing.price_cash, 500);

        // Self-buy is rejected!
        let buy_body = MagicBookBuyRequest610 {
            mat1_item_id: listing.mat1_item_id,
            mat2_item_id: listing.mat2_item_id,
            result_item_id: listing.result_item_id,
            listing_uid: listing.id,
        }
        .encode()
        .unwrap();
        let self_buy = engine
            .dispatch(&mut store, seller.player_id, 610, &buy_body, now + 7)
            .unwrap();
        assert_eq!(self_buy.len(), 1);
        assert_eq!(self_buy[0].opcode, 453);
        assert_eq!(store.f6_magicbook_active_listings(None).unwrap().len(), 1);

        // Buyer 1 buys listing atomically!
        let buy_pkts = engine
            .dispatch(&mut store, buyer1.player_id, 610, &buy_body, now + 8)
            .unwrap();
        let buyer_cash_pkt = buy_pkts
            .iter()
            .find(|d| d.recipient == buyer1.player_id && d.opcode == CASH_SYNC_S2C_OPCODE)
            .unwrap();
        assert_eq!(decode_cash18(&buyer_cash_pkt.body).unwrap(), (0, 1_000));
        let seller_cash_pkt = buy_pkts
            .iter()
            .find(|d| d.recipient == seller.player_id && d.opcode == CASH_SYNC_S2C_OPCODE)
            .unwrap();
        assert_eq!(decode_cash18(&seller_cash_pkt.body).unwrap(), (0, 500));
        assert!(
            buy_pkts
                .iter()
                .any(|d| d.recipient == seller.player_id && d.opcode == 454)
        );

        // Double-buy race by Buyer 2 MUST fail cleanly with zero balance change!
        let dbl_pkts = engine
            .dispatch(&mut store, buyer2.player_id, 610, &buy_body, now + 9)
            .unwrap();
        assert_eq!(dbl_pkts.len(), 1);
        assert_eq!(dbl_pkts[0].opcode, 453);
        assert_eq!(
            store
                .f6_magicbook_player_cash(buyer2.player_id, now + 9)
                .unwrap(),
            1_500
        );

        // Relogin persistence: reopen SQLite DB and verify balances, sold listing, buyer book!
        drop(store);
        let reopened = Store::open_existing(&db).unwrap();
        assert_eq!(
            reopened
                .f6_magicbook_player_cash(buyer1.player_id, now + 20)
                .unwrap(),
            1_000
        );
        assert_eq!(
            reopened
                .f6_magicbook_player_cash(seller.player_id, now + 20)
                .unwrap(),
            500
        );
        assert!(
            reopened
                .f6_magicbook_active_listings(None)
                .unwrap()
                .is_empty()
        );
        let b1_books = reopened
            .f6_magicbook_list_bag_or_seed(buyer1.player_id, STARTER_MAGIC_BOOKS, now + 20)
            .unwrap();
        assert_eq!(b1_books.len(), 1);
        assert_eq!(b1_books[0].result_item_id, first_book.result_item_id);
        assert!(!b1_books[0].tradable);
    }
}
