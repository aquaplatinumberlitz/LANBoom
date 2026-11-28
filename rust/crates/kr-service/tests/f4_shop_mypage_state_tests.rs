use kr_service::f4_shop_mypage_state::{
    BuyLine, CatalogItem, Effect, EquipBinding, EquipProjection, Error, Phase, Request,
    ShopMyPageState,
};
use std::collections::BTreeMap;

const NAME: &[u8] = b"Player";
const HAT: u32 = 10;
const PET: u32 = 20;
const PRIVATE: u32 = 30;
const SECOND_HAT: u32 = 40;

fn item(key: u32, slot: u8, projection: EquipProjection, price: Option<u32>) -> CatalogItem {
    CatalogItem {
        key,
        lucci_price: price,
        equip: Some(EquipBinding {
            slot,
            token: key + 100,
            name: format!("item-{key}").into_bytes(),
            projection,
        }),
    }
}

fn state(local_index: u8, lucci: u32, owned: &[(u32, u32)]) -> ShopMyPageState {
    ShopMyPageState::new(
        local_index,
        NAME.to_vec(),
        lucci,
        [
            item(HAT, 2, EquipProjection::Appearance, Some(25)),
            item(PET, 7, EquipProjection::Pet, Some(75)),
            item(PRIVATE, 5, EquipProjection::Private, None),
            item(SECOND_HAT, 2, EquipProjection::Appearance, Some(10)),
        ],
        BTreeMap::from_iter(owned.iter().copied()),
    )
    .unwrap()
}

fn request(state: &mut ShopMyPageState, request: Request<'_>) -> Result<Vec<Effect>, Error> {
    state.handle(request, None)
}

fn enter_shop(state: &mut ShopMyPageState, local_index: u8) {
    request(state, Request::ShopConnect573 { local_index }).unwrap();
    request(state, Request::ShopCatalog38 { local_index }).unwrap();
    request(state, Request::ShopReady109 { flag: 1 }).unwrap();
}

fn select(local_index: u8) -> Request<'static> {
    Request::MyPageSelect69 {
        name: NAME,
        flag: 1,
        local_index,
    }
}

fn line(item_key: u32, quantity: u32) -> BuyLine {
    BuyLine {
        item_key,
        quantity,
        period_days: 0,
        currency: 1,
    }
}

fn buy(state: &mut ShopMyPageState, lines: &[BuyLine]) -> Result<Vec<Effect>, Error> {
    request(state, Request::ShopBuy535 { lines })
}

fn equip(local_index: u8, slot: u8, token: u32, name: &[u8]) -> Request<'_> {
    Request::MyPageEquip519 {
        local_index,
        slot,
        token,
        name,
    }
}

#[test]
fn shop_requires_profile_gate_and_ordered_handshake() {
    let mut state = state(1, 70, &[]);
    let connect = Request::ShopConnect573 { local_index: 1 };
    let catalog = Request::ShopCatalog38 { local_index: 1 };
    let ready = Request::ShopReady109 { flag: 1 };

    state.leave_panel();
    assert_eq!(request(&mut state, connect), Err(Error::InvalidPhase));
    assert_eq!(request(&mut state, select(1)), Err(Error::InvalidPhase));
    assert_eq!(state.phase(), Phase::ProfilePending);
    state.mark_profile_ready().unwrap();
    assert_eq!(request(&mut state, catalog), Err(Error::InvalidPhase));
    assert_eq!(
        request(&mut state, Request::ShopConnect573 { local_index: 0 }),
        Err(Error::WrongProfile)
    );
    assert_eq!(
        request(&mut state, connect).unwrap(),
        [Effect::ShopConnect297 { ok: true }]
    );
    assert_eq!(request(&mut state, ready), Err(Error::InvalidPhase));
    assert_eq!(buy(&mut state, &[line(HAT, 1)]), Err(Error::InvalidPhase));
    assert_eq!(
        request(&mut state, Request::ShopCatalog38 { local_index: 0 }),
        Err(Error::WrongProfile)
    );
    assert!(request(&mut state, catalog).unwrap().is_empty());
    assert_eq!(request(&mut state, catalog), Err(Error::InvalidPhase));
    assert_eq!(
        request(&mut state, Request::ShopReady109 { flag: 2 }),
        Err(Error::InvalidFlag)
    );
    assert_eq!(
        request(&mut state, ready).unwrap(),
        [Effect::ShopProfile20 {
            local_index: 1,
            remain_lucci: 70,
            required_client_intent: 14,
        }]
    );
    assert_eq!(state.phase(), Phase::Shop);
    assert_eq!(request(&mut state, ready), Err(Error::InvalidPhase));
    assert_eq!(request(&mut state, select(1)), Err(Error::InvalidPhase));

    state.leave_panel();
    assert_eq!(request(&mut state, ready), Err(Error::InvalidPhase));
    assert_eq!(buy(&mut state, &[line(HAT, 1)]), Err(Error::InvalidPhase));
}

#[test]
fn shop_uses_catalog_price_and_returns_purchase_then_absolute_balance() {
    let mut state = state(1, 150, &[(HAT, 1)]);
    state.mark_profile_ready().unwrap();
    enter_shop(&mut state, 1);

    let effects = buy(&mut state, &[line(HAT, 2), line(PET, 1), line(HAT, 1)]).unwrap();
    assert_eq!(
        effects,
        [
            Effect::ShopPurchase229 {
                granted: BTreeMap::from([(HAT, 3), (PET, 1)]),
            },
            Effect::Lucci135 {
                local_index: 1,
                remain_lucci: 0,
            },
        ]
    );
    assert_eq!(
        effects.iter().map(Effect::opcode).collect::<Vec<_>>(),
        [229, 135]
    );
    assert_eq!(state.lucci(), 0);
    assert_eq!(state.quantity_owned(HAT), 4);
    assert_eq!(state.quantity_owned(PET), 1);

    state.leave_panel();
    request(&mut state, select(1)).unwrap();
    assert!(request(&mut state, equip(1, 7, 120, b"item-20")).is_ok());
}

#[test]
fn invalid_carts_leave_wallet_and_every_inventory_line_unchanged() {
    let mut state = state(0, 100, &[(HAT, 2), (SECOND_HAT, u32::MAX)]);
    state.mark_profile_ready().unwrap();
    enter_shop(&mut state, 0);

    assert_eq!(buy(&mut state, &[]), Err(Error::EmptyCart));
    for (invalid, error) in [
        (line(99, 1), Error::UnknownItem),
        (line(PET, 2), Error::InsufficientLucci),
        (line(HAT, 0), Error::InvalidQuantity),
        (line(PRIVATE, 1), Error::NotForSale),
        (line(SECOND_HAT, 1), Error::Overflow),
        (line(PET, u32::MAX), Error::Overflow),
        (
            BuyLine {
                currency: 0,
                ..line(PET, 1)
            },
            Error::UnsupportedPurchase,
        ),
        (
            BuyLine {
                period_days: 30,
                ..line(PET, 1)
            },
            Error::UnsupportedPurchase,
        ),
    ] {
        assert_eq!(buy(&mut state, &[line(HAT, 1), invalid]), Err(error));
        assert_eq!(state.lucci(), 100);
        assert_eq!(state.quantity_owned(HAT), 2);
        assert_eq!(state.quantity_owned(SECOND_HAT), u32::MAX);
        assert_eq!(state.quantity_owned(PET), 0);
        assert_eq!(state.phase(), Phase::Shop);
    }
}

#[test]
fn mypage_accepts_alternative_entry_paths_without_guessing_an_ack() {
    let mut state = state(0, 0, &[]);
    state.mark_profile_ready().unwrap();
    assert_eq!(
        request(
            &mut state,
            Request::MyPageProfile201 {
                name: b"Other",
                flag: 1,
            },
        ),
        Err(Error::WrongProfile)
    );
    assert_eq!(
        request(&mut state, Request::MyPagePending702 { flag: 0 }),
        Err(Error::InvalidFlag)
    );
    for entry in [
        Request::MyPageProfile201 {
            name: NAME,
            flag: 1,
        },
        Request::MyPagePending702 { flag: 1 },
    ] {
        assert!(request(&mut state, entry).unwrap().is_empty());
        assert_eq!(state.phase(), Phase::MyPagePending);
        assert_eq!(
            request(&mut state, equip(0, 2, 110, b"item-10")),
            Err(Error::InvalidPhase)
        );
        assert!(
            request(&mut state, Request::MyPagePrepare548)
                .unwrap()
                .is_empty()
        );
        assert_eq!(request(&mut state, select(1)), Err(Error::WrongProfile));
        assert_eq!(state.phase(), Phase::MyPagePrepared);
        assert!(request(&mut state, select(0)).unwrap().is_empty());
        assert_eq!(state.phase(), Phase::MyPage);
        state.leave_panel();
    }

    // Stage 14's normal path need not send 548.
    assert!(request(&mut state, select(0)).unwrap().is_empty());
    assert_eq!(state.phase(), Phase::MyPage);
}

#[test]
fn equip_requires_matching_profile_slot_token_name_and_ownership() {
    let mut state = state(0, 0, &[(HAT, 1)]);
    state.mark_profile_ready().unwrap();
    request(&mut state, select(0)).unwrap();

    for (input, error) in [
        (equip(1, 2, 110, b"item-10"), Error::WrongProfile),
        (equip(0, 8, 110, b"item-10"), Error::InvalidEquipSlot),
        (equip(0, 7, 110, b"item-10"), Error::UnknownEquipItem),
        (equip(0, 2, 110, b"item-20"), Error::UnknownEquipItem),
        (equip(0, 7, 120, b"item-20"), Error::UnownedItem),
        (equip(0, 2, 0, b""), Error::EmptyEquipSlot),
    ] {
        assert_eq!(state.handle(input, Some(3)), Err(error));
        assert_eq!(state.equipped(2), None);
        assert_eq!(state.equipped(7), None);
    }

    let set_hat = equip(0, 2, 110, b"item-10");
    assert_eq!(
        state.handle(set_hat, Some(3)).unwrap(),
        [
            Effect::MyPageRefresh235 {
                local_index: 0,
                inventory: BTreeMap::from([(HAT, 1)]),
                equipment: BTreeMap::from([(2, HAT)]),
            },
            Effect::RoomAppearance106 {
                room_slot: 3,
                equipment: BTreeMap::from([(2, HAT)]),
            },
        ]
    );
    assert_eq!(state.handle(set_hat, Some(3)), Err(Error::AlreadyEquipped));
    assert_eq!(state.equipped(2), Some(HAT));
    assert_eq!(state.quantity_owned(HAT), 1);
}

#[test]
fn room_projection_hides_private_slots_and_clears_pet() {
    let mut state = state(1, 0, &[(HAT, 1), (PET, 1), (PRIVATE, 1), (SECOND_HAT, 1)]);
    state.mark_profile_ready().unwrap();
    request(&mut state, select(1)).unwrap();

    let no_room = request(&mut state, equip(1, 2, 110, b"item-10")).unwrap();
    let private = state.handle(equip(1, 5, 130, b"item-30"), Some(6)).unwrap();
    assert!(matches!(
        no_room.as_slice(),
        [Effect::MyPageRefresh235 { .. }]
    ));
    assert!(matches!(
        private.as_slice(),
        [Effect::MyPageRefresh235 { .. }]
    ));

    let pet = state.handle(equip(1, 7, 120, b"item-20"), Some(6)).unwrap();
    assert_eq!(
        pet[1..],
        [
            Effect::RoomAppearance106 {
                room_slot: 6,
                equipment: BTreeMap::from([(2, HAT), (7, PET)]),
            },
            Effect::RoomPet428 {
                room_slot: 6,
                pet_item: Some(PET),
            },
        ]
    );
    let replace = state.handle(equip(1, 2, 140, b"item-40"), Some(6)).unwrap();
    assert!(matches!(
        replace.as_slice(),
        [
            Effect::MyPageRefresh235 { .. },
            Effect::RoomAppearance106 { .. }
        ]
    ));

    let clear = state.handle(equip(1, 7, 0, b""), Some(6)).unwrap();
    assert!(matches!(
        clear.first(),
        Some(Effect::MyPageRefresh235 { local_index: 1, .. })
    ));
    assert_eq!(
        clear[1..],
        [
            Effect::RoomAppearance106 {
                room_slot: 6,
                equipment: BTreeMap::from([(2, SECOND_HAT)]),
            },
            Effect::RoomPet428 {
                room_slot: 6,
                pet_item: None,
            },
        ]
    );
    assert_eq!(state.equipped(7), None);
    assert_eq!(state.equipped(5), Some(PRIVATE));
    assert_eq!(state.quantity_owned(PET), 1);
}

#[test]
fn construction_rejects_ambiguous_bindings_and_unlisted_inventory() {
    let mut duplicate = item(SECOND_HAT, 2, EquipProjection::Appearance, None);
    duplicate.equip.as_mut().unwrap().token = 110;
    assert!(matches!(
        ShopMyPageState::new(
            0,
            NAME.to_vec(),
            0,
            [item(HAT, 2, EquipProjection::Appearance, None), duplicate],
            BTreeMap::new(),
        ),
        Err(Error::InvalidCatalog)
    ));
    assert!(matches!(
        ShopMyPageState::new(0, NAME.to_vec(), 0, [], BTreeMap::from([(HAT, 1)])),
        Err(Error::InvalidInventory)
    ));
}
