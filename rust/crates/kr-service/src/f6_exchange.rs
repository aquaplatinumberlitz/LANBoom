//! F6-10B: Real 2-Player Exchange Room (`Phòng Giao Dịch` — `CExchangeStage`, Stage 16) engine.
//!
//! Verified against `kr-full.exe` (`docs/f6/re-exchange-magicbook.md`):
//! - Channel entry: `channel_kind = 128` (`0x80`) installs `CExchangeLobbyStrategy` -> `CExchangeStage` (Stage 16).
//! - Room seats: max 2 players (`seat 0` & `seat 1`).
//! - State machine (`S->C 143` + `S->C 144` + `S->C 145` + `S->C 147`):
//!   - `0`: waiting partner
//!   - `2`: both joined, selecting offers
//!   - `3`: one side locked offer (`C->S 111 action=3`)
//!   - `4`: both sides locked offers -> ready for final execute (`C->S 111 action=5`)
//!   - Both execute -> single-transaction `Store::f6_exchange_trade_atomic` -> `S->C 144 case 10`
//!     (`CExchangeResultDlg`) + live `S->C 135` (Lucci) + reset to state `2`!

#![deny(unsafe_code)]

use crate::{
    accounts::{F6ExchangeTradeError, F6ExchangeTradeItem, ItemGrant, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    f6_events::{
        ExchangeAction111, ExchangeEvent144, ExchangeOfferWire, encode_exchange_event_144,
        encode_exchange_offer_145, encode_exchange_ssn_147, encode_exchange_state_143,
    },
    lucci135, text949x, wire_lucci_u32,
};
use std::{collections::BTreeMap, io};

#[derive(Clone, Debug)]
struct ExchangeSeat {
    player_id: i64,
    display_name: String,
    offer: Option<ExchangeOfferWire>,
    final_confirmed: bool,
}

#[derive(Clone, Debug, Default)]
struct ExchangeRoom {
    seats: [Option<ExchangeSeat>; 2],
    state: u8,
}

impl ExchangeRoom {
    fn seat_of(&self, player_id: i64) -> Option<usize> {
        self.seats
            .iter()
            .position(|s| s.as_ref().is_some_and(|m| m.player_id == player_id))
    }

    fn reset_offers(&mut self) {
        for seat in self.seats.iter_mut().flatten() {
            seat.offer = None;
            seat.final_confirmed = false;
        }
    }

    fn member_count(&self) -> usize {
        self.seats.iter().filter(|s| s.is_some()).count()
    }
}

#[derive(Debug, Default)]
pub struct F6ExchangeEngine {
    rooms: BTreeMap<u32, ExchangeRoom>,
}

impl F6ExchangeEngine {
    pub fn new() -> Self {
        Self::default()
    }

    fn encode_name(name: &str) -> Vec<u8> {
        text949x::encode(name).unwrap_or_else(|_| name.as_bytes().to_vec())
    }

    fn candidate_skus_for_item(sys_item_id: u32) -> (Vec<String>, ItemGrant) {
        let skus = crate::f6_magic_market::candidate_skus_for_sys_id(sys_item_id);
        // Stackable consumables vs permanent cosmetics/equipment.
        let grant = if matches!(
            sys_item_id,
            1 | 10_008
                | 50_001
                | 77_173
                | 150_443
                | 150_457
                | 151_348
                | 151_350
                | 151_887
                | 151_911
                | 151_912
                | 151_913
                | 610_001
                | 700_201
        ) {
            ItemGrant::Stackable { max_stack: 9999 }
        } else {
            ItemGrant::Permanent
        };
        (skus, grant)
    }

    /// Register a player seat upon Exchange room `setup585`.
    pub fn enter_room(
        &mut self,
        room_id: u32,
        player_id: i64,
        display_name: String,
        preferred_slot: u8,
    ) -> io::Result<Vec<C4Delivery>> {
        let room = self.rooms.entry(room_id).or_default();
        if room.seat_of(player_id).is_none() {
            let target_idx =
                if (preferred_slot as usize) < 2 && room.seats[preferred_slot as usize].is_none() {
                    preferred_slot as usize
                } else if room.seats[0].is_none() {
                    0
                } else if room.seats[1].is_none() {
                    1
                } else {
                    return Ok(Vec::new());
                };
            room.seats[target_idx] = Some(ExchangeSeat {
                player_id,
                display_name,
                offer: None,
                final_confirmed: false,
            });
        }
        room.reset_offers();
        let mut out = Vec::new();
        if room.member_count() == 2 {
            room.state = 2;
            let state2 = encode_exchange_state_143(2, &ExchangeEvent144::Joined)?;
            let ssn_ok = encode_exchange_ssn_147(1)?;
            for seat in room.seats.iter().flatten() {
                out.push(C4Delivery::packet(seat.player_id, 147, ssn_ok.clone()));
                out.push(C4Delivery::packet(seat.player_id, 143, state2.clone()));
            }
        } else {
            room.state = 0;
            out.push(C4Delivery::packet(
                player_id,
                147,
                encode_exchange_ssn_147(1)?,
            ));
            out.push(C4Delivery::packet(
                player_id,
                143,
                encode_exchange_state_143(0, &ExchangeEvent144::None)?,
            ));
        }
        Ok(out)
    }

    /// Remove a player seat on room leave / disconnect and notify any remaining partner.
    pub fn leave_room(&mut self, room_id: u32, player_id: i64) -> io::Result<Vec<C4Delivery>> {
        let Some(room) = self.rooms.get_mut(&room_id) else {
            return Ok(Vec::new());
        };
        if let Some(idx) = room.seat_of(player_id) {
            room.seats[idx] = None;
        }
        room.reset_offers();
        let mut out = Vec::new();
        if room.member_count() == 0 {
            self.rooms.remove(&room_id);
        } else {
            room.state = 0;
            let leaved = encode_exchange_state_143(0, &ExchangeEvent144::Leaved)?;
            for seat in room.seats.iter().flatten() {
                out.push(C4Delivery::packet(seat.player_id, 143, leaved.clone()));
            }
        }
        Ok(out)
    }

    /// Handle `C->S 111` inside an active Exchange room.
    /// Returns `(deliveries, traded_player_ids_for_bag_sync)`.
    pub fn handle_111(
        &mut self,
        store: &mut Store,
        room_id: u32,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<(Vec<C4Delivery>, Vec<i64>)> {
        let action = ExchangeAction111::decode(body)?;
        let Some(room) = self.rooms.get_mut(&room_id) else {
            return Ok((Vec::new(), Vec::new()));
        };
        let Some(my_idx) = room.seat_of(player_id) else {
            return Ok((Vec::new(), Vec::new()));
        };
        let peer_idx = 1 - my_idx;
        let Some(peer) = room.seats[peer_idx].clone() else {
            return Ok((
                vec![C4Delivery::packet(
                    player_id,
                    143,
                    encode_exchange_state_143(0, &ExchangeEvent144::None)?,
                )],
                Vec::new(),
            ));
        };
        let me = room.seats[my_idx].clone().expect("seat verified");
        let my_name = Self::encode_name(&me.display_name);
        let peer_name = Self::encode_name(&peer.display_name);

        match action {
            ExchangeAction111::Unlock => {
                room.reset_offers();
                room.state = 2;
                let cancel_pkt =
                    encode_exchange_state_143(2, &ExchangeEvent144::Canceled(my_name))?;
                Ok((
                    vec![
                        C4Delivery::packet(me.player_id, 143, cancel_pkt.clone()),
                        C4Delivery::packet(peer.player_id, 143, cancel_pkt),
                    ],
                    Vec::new(),
                ))
            }
            ExchangeAction111::LockOffer(offer) => {
                if !matches!(room.state, 2 | 3) {
                    return Ok((Vec::new(), Vec::new()));
                }
                if let Some(seat) = room.seats[my_idx].as_mut() {
                    seat.offer = Some(offer.clone());
                    seat.final_confirmed = false;
                }
                let offer_pkt = encode_exchange_offer_145(my_idx as u8, &offer)?;
                let mut out = vec![
                    C4Delivery::packet(me.player_id, 145, offer_pkt.clone()),
                    C4Delivery::packet(peer.player_id, 145, offer_pkt),
                ];
                let both_locked = room.seats[0].as_ref().is_some_and(|s| s.offer.is_some())
                    && room.seats[1].as_ref().is_some_and(|s| s.offer.is_some());
                if both_locked {
                    room.state = 4;
                    out.push(C4Delivery::packet(
                        me.player_id,
                        143,
                        encode_exchange_state_143(4, &ExchangeEvent144::PartnerReady(peer_name))?,
                    ));
                    out.push(C4Delivery::packet(
                        peer.player_id,
                        143,
                        encode_exchange_state_143(4, &ExchangeEvent144::PartnerReady(my_name))?,
                    ));
                } else {
                    room.state = 3;
                    // Only the player who locked enters state 3 (disabling `NHẬP` and flipping
                    // `OK` -> `HỦY`). The unlocked partner MUST remain in state 2 so they can
                    // still enter Lucci / select items and press `OK`!
                    out.push(C4Delivery::packet(
                        me.player_id,
                        143,
                        encode_exchange_state_143(3, &ExchangeEvent144::WaitToConfirm)?,
                    ));
                    out.push(C4Delivery::packet(
                        peer.player_id,
                        144,
                        encode_exchange_event_144(&ExchangeEvent144::PartnerReady(my_name))?,
                    ));
                }
                Ok((out, Vec::new()))
            }
            ExchangeAction111::Execute => {
                if room.state != 4 {
                    return Ok((Vec::new(), Vec::new()));
                }
                if let Some(seat) = room.seats[my_idx].as_mut() {
                    seat.final_confirmed = true;
                }
                let both_final = room.seats[0].as_ref().is_some_and(|s| s.final_confirmed)
                    && room.seats[1].as_ref().is_some_and(|s| s.final_confirmed);
                if !both_final {
                    return Ok((
                        vec![
                            C4Delivery::packet(
                                me.player_id,
                                144,
                                encode_exchange_event_144(&ExchangeEvent144::WaitExchange)?,
                            ),
                            C4Delivery::packet(
                                peer.player_id,
                                144,
                                encode_exchange_event_144(&ExchangeEvent144::ExchangePressed(
                                    my_name,
                                ))?,
                            ),
                        ],
                        Vec::new(),
                    ));
                }

                // Both players pressed Final Execute -> run single-transaction atomic swap!
                let seat0 = room.seats[0].clone().expect("seat 0");
                let seat1 = room.seats[1].clone().expect("seat 1");
                let offer0 = seat0.offer.clone().unwrap_or_default();
                let offer1 = seat1.offer.clone().unwrap_or_default();

                let to_trade_items = |offer: &ExchangeOfferWire| -> Vec<F6ExchangeTradeItem> {
                    offer
                        .items
                        .iter()
                        .map(|it| {
                            let (candidate_skus, grant) =
                                Self::candidate_skus_for_item(it.sys_item_id);
                            F6ExchangeTradeItem {
                                sys_item_id: it.sys_item_id,
                                candidate_skus,
                                grant,
                                qty: u32::from(it.qty.max(1)),
                            }
                        })
                        .collect()
                };
                let items0 = to_trade_items(&offer0);
                let items1 = to_trade_items(&offer1);

                room.reset_offers();
                room.state = 2;

                match store.f6_exchange_trade_atomic(
                    room_id,
                    seat0.player_id,
                    offer0.lucci,
                    &items0,
                    seat1.player_id,
                    offer1.lucci,
                    &items1,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        // In `CExchangeStage::On144 case 10`:
                        // slot[0] shows what seat 0 RECEIVED (= offer1),
                        // slot[1] shows what seat 1 RECEIVED (= offer0).
                        let complete_pkt = encode_exchange_event_144(
                            &ExchangeEvent144::TradeComplete(offer1, offer0),
                        )?;
                        let mut out = vec![
                            C4Delivery::packet(
                                seat0.player_id,
                                135,
                                lucci135(0, wire_lucci_u32(receipt.a_new_lucci)?)?,
                            ),
                            C4Delivery::packet(
                                seat1.player_id,
                                135,
                                lucci135(0, wire_lucci_u32(receipt.b_new_lucci)?)?,
                            ),
                            C4Delivery::packet(seat0.player_id, 144, complete_pkt.clone()),
                            C4Delivery::packet(seat1.player_id, 144, complete_pkt),
                        ];
                        // Ensure caller receives their own packets cleanly; caller/remote split happens in hub.
                        let _ = &mut out;
                        Ok((out, vec![seat0.player_id, seat1.player_id]))
                    }
                    Err(err) => {
                        let ev = match err {
                            F6ExchangeTradeError::IllegalLucci => ExchangeEvent144::IllegalLucci,
                            F6ExchangeTradeError::AlreadyHave => ExchangeEvent144::AlreadyHave,
                            _ => ExchangeEvent144::ResetOnError,
                        };
                        let err_pkt = encode_exchange_state_143(2, &ev)?;
                        Ok((
                            vec![
                                C4Delivery::packet(seat0.player_id, 143, err_pkt.clone()),
                                C4Delivery::packet(seat1.player_id, 143, err_pkt),
                            ],
                            Vec::new(),
                        ))
                    }
                }
            }
            ExchangeAction111::Other(_) => Ok((Vec::new(), Vec::new())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, ItemGrant, Store};
    use kr_wire::kr00967::f6_events::ExchangeOfferItemWire;

    const ADMIN: Admin<'static> = Admin {
        actor: "test-admin",
        reason: "f6-10 exchange test",
    };

    #[test]
    fn f6_10_exchange_atomic_swap_anti_dupe_and_relogin_persist() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("f6-exchange-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let db = dir.join("ex.sqlite");
        let mut store = Store::open(&db).unwrap();
        let now = 1_700_000_100;
        let alice = store
            .create_account(&ADMIN, "aliceex", "Alice", b"StrongPass123!", Some(now))
            .unwrap();
        let bob = store
            .create_account(&ADMIN, "bobex", "Bob", b"StrongPass123!", Some(now + 1))
            .unwrap();

        // Seed Lucci + stackable items on Alice & Bob.
        store
            .admin_grant_lucci(&ADMIN, alice.player_id, 20_000, "a-lucci", Some(now + 2))
            .unwrap();
        store
            .admin_grant_lucci(&ADMIN, bob.player_id, 15_000, "b-lucci", Some(now + 3))
            .unwrap();
        store
            .admin_grant_item(
                &ADMIN,
                alice.player_id,
                "kr-item-150443",
                ItemGrant::Stackable { max_stack: 9999 },
                5,
                "a-hammer",
                Some(now + 4),
            )
            .unwrap();
        store
            .admin_grant_item(
                &ADMIN,
                bob.player_id,
                "kr-item-50001",
                ItemGrant::Stackable { max_stack: 9999 },
                10,
                "b-needle",
                Some(now + 5),
            )
            .unwrap();

        let a_start_lucci = store.get_profile(alice.player_id).unwrap().lucci;
        let b_start_lucci = store.get_profile(bob.player_id).unwrap().lucci;

        let mut engine = F6ExchangeEngine::new();
        let d0 = engine
            .enter_room(1, alice.player_id, "Alice".into(), 0)
            .unwrap();
        assert!(d0.iter().any(|d| d.opcode == 143));
        let d1 = engine
            .enter_room(1, bob.player_id, "Bob".into(), 1)
            .unwrap();
        assert!(d1.iter().filter(|d| d.opcode == 143).count() == 2);

        // Alice offers 10_000 Lucci + 2x Egg Hammer (150443)
        let offer_a = ExchangeOfferWire {
            lucci: 10_000,
            items: vec![ExchangeOfferItemWire {
                sys_item_id: 150_443,
                expire_systemtime: [0; 16],
                qty: 2,
            }],
        };
        let lock_a = ExchangeAction111::LockOffer(offer_a).encode().unwrap();
        let (da, traded_a) = engine
            .handle_111(&mut store, 1, alice.player_id, &lock_a, now + 6)
            .unwrap();
        assert!(traded_a.is_empty());
        assert!(
            da.iter()
                .any(|d| d.recipient == bob.player_id && d.opcode == 145)
        );

        // Bob offers 5_000 Lucci + 4x Needle (50001)
        let offer_b = ExchangeOfferWire {
            lucci: 5_000,
            items: vec![ExchangeOfferItemWire {
                sys_item_id: 50_001,
                expire_systemtime: [0; 16],
                qty: 4,
            }],
        };
        let lock_b = ExchangeAction111::LockOffer(offer_b).encode().unwrap();
        let (db_pkts, _) = engine
            .handle_111(&mut store, 1, bob.player_id, &lock_b, now + 7)
            .unwrap();
        assert!(
            db_pkts
                .iter()
                .any(|d| d.recipient == alice.player_id && d.opcode == 145)
        );

        // Both press Final Execute (action = 5)
        let exec_body = ExchangeAction111::Execute.encode().unwrap();
        let (de1, traded1) = engine
            .handle_111(&mut store, 1, alice.player_id, &exec_body, now + 8)
            .unwrap();
        assert!(traded1.is_empty());
        assert!(
            de1.iter()
                .any(|d| d.recipient == bob.player_id && d.opcode == 144)
        );

        let (de2, traded2) = engine
            .handle_111(&mut store, 1, bob.player_id, &exec_body, now + 9)
            .unwrap();
        assert_eq!(traded2, vec![alice.player_id, bob.player_id]);
        assert_eq!(de2.iter().filter(|d| d.opcode == 144).count(), 2);
        assert_eq!(de2.iter().filter(|d| d.opcode == 135).count(), 2);

        // Verify atomic rollback when someone tries to trade more Lucci than owned (zero dupe!).
        let bad_offer = ExchangeOfferWire {
            lucci: 999_999,
            items: vec![],
        };
        let _ = engine
            .handle_111(
                &mut store,
                1,
                alice.player_id,
                &ExchangeAction111::LockOffer(bad_offer).encode().unwrap(),
                now + 10,
            )
            .unwrap();
        let _ = engine
            .handle_111(
                &mut store,
                1,
                bob.player_id,
                &ExchangeAction111::LockOffer(ExchangeOfferWire {
                    lucci: 1_000,
                    items: vec![],
                })
                .encode()
                .unwrap(),
                now + 11,
            )
            .unwrap();
        let _ = engine
            .handle_111(&mut store, 1, alice.player_id, &exec_body, now + 12)
            .unwrap();
        let (_err_pkts, traded_err) = engine
            .handle_111(&mut store, 1, bob.player_id, &exec_body, now + 13)
            .unwrap();
        assert!(traded_err.is_empty());

        // Relogin persistence check!
        drop(store);
        let reopened = Store::open_existing(&db).unwrap();
        assert_eq!(
            reopened.get_profile(alice.player_id).unwrap().lucci,
            a_start_lucci - 10_000 + 5_000
        );
        assert_eq!(
            reopened.get_profile(bob.player_id).unwrap().lucci,
            b_start_lucci - 5_000 + 10_000
        );
        let a_inv = reopened.list_inventory(alice.player_id, now + 20).unwrap();
        let b_inv = reopened.list_inventory(bob.player_id, now + 20).unwrap();
        assert_eq!(
            a_inv
                .iter()
                .find(|i| i.sku_id == "kr-item-150443")
                .map(|i| i.quantity),
            Some(3)
        );
        assert_eq!(
            a_inv
                .iter()
                .find(|i| i.sku_id == "kr-item-50001")
                .map(|i| i.quantity),
            Some(4)
        );
        assert_eq!(
            b_inv
                .iter()
                .find(|i| i.sku_id == "kr-item-150443")
                .map(|i| i.quantity),
            Some(2)
        );
        assert_eq!(
            b_inv
                .iter()
                .find(|i| i.sku_id == "kr-item-50001")
                .map(|i| i.quantity),
            Some(6)
        );
    }
}
