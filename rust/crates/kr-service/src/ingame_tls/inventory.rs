//! Owned inventory snapshots, purchase notifications and DIYBomb slots.
use super::{Driver, Lane, Resources, bag_page_increment, ext_slot_increment};
use std::io;

#[allow(clippy::too_many_arguments)]
pub(super) async fn emit_f4_inventory_313(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    local_idx: u8,
    sys_item_id: u32,
    quantity: u32,
    stage: &'static str,
) -> io::Result<()> {
    use kr_wire::kr00967::inventory::{Inventory313, Inventory313Lookup, InventoryTail};

    let tail = Inventory313Lookup {
        d: 0,
        e: 255, // 0xFF = unequipped bag slot in sub_117E750
        f: 0,
        tail: InventoryTail(Vec::new()),
    }
    .encode()?;
    let payload = Inventory313 {
        a: local_idx,
        b: sys_item_id,
        c: quantity.max(1),
        tail,
    }
    .encode()?;
    driver
        .lobby_reply(lane, send, Inventory313::OPCODE, &payload)
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_inventory_313_emitted",
        "stage": stage,
        "local_idx": local_idx,
        "sys_item_id": sys_item_id,
        "quantity": quantity.max(1),
        "bytes": payload.len(),
    }));
    Ok(())
}

const BOMB_SLOTS: [&str; kr_wire::kr00967::f4_shop_mypage::PERMANENT_BOMB_SLOTS] =
    ["kr-slot-t14-0", "kr-slot-t14-1"];

pub(super) async fn persist_bomb_change(
    player_id: i64,
    resources: &Resources,
    change: kr_wire::kr00967::f4_shop_mypage::BombChange,
) -> bool {
    let (Some(cat), Some(service), Some(&slot)) = (
        resources.shop_ssi1_catalog.as_deref(),
        resources.account_service.as_ref(),
        BOMB_SLOTS.get(change.slot as usize),
    ) else {
        return false;
    };
    if change.local != 0 || !cat.is_bomb(change.item) {
        return false;
    }
    let Ok(equipped) = service.equipped_list(player_id).await else {
        return false;
    };
    for eq in equipped {
        if cat.native_sys_id(&eq.sku_id) == Some(change.item) {
            return eq.slot == slot
                && (change.equip || service.unequip_slot(player_id, slot).await == Ok(true));
        }
    }
    if !change.equip {
        return false;
    }
    let Ok(items) = service.inventory_list(player_id).await else {
        return false;
    };
    let Some(item) = items
        .iter()
        .find(|i| i.active && cat.native_sys_id(&i.sku_id) == Some(change.item))
    else {
        return false;
    };
    service
        .equip_native_item(player_id, &item.sku_id, slot)
        .await
        .is_ok()
}

pub(super) struct BagSnapshot {
    pub(super) payload: Vec<u8>,
    pub(super) emitted: usize,
    pub(super) bombs: [u32; BOMB_SLOTS.len()],
}

// 00967 uses an OLE DATE for the permanent flag (year >= 2100,
// 11CB740) and an independent whole-hour countdown (11CB780).
pub(super) fn inventory_expiry(end: Option<i64>, now: i64) -> ([u8; 8], u32) {
    const PERMANENT: f64 = 73_051.0; // 2100-01-01
    match end {
        None => (PERMANENT.to_le_bytes(), 2_400_000),
        Some(end) => {
            let date = 25_569.0 + end as f64 / 86_400.0;
            let hours = (end.saturating_sub(now).max(0) as u64).div_ceil(3600);
            (date.to_le_bytes(), hours.min(i32::MAX as u64) as u32)
        }
    }
}

pub(super) async fn build_f4_inventory_224_payload(
    player_id: i64,
    resources: &Resources,
) -> io::Result<Option<BagSnapshot>> {
    use kr_wire::kr00967::inventory::{Inventory224, InventoryItemGroup, ItemRecord11CE930};

    if !resources.allow_f4_shop_521_746 {
        return Ok(None);
    }
    let Some(cat) = resources.shop_ssi1_catalog.as_deref() else {
        return Ok(None);
    };
    let Some(service) = resources.account_service.as_ref() else {
        return Ok(None);
    };
    let Ok(items) = service.inventory_list(player_id).await else {
        return Ok(None);
    };
    let mut bombs = [0; BOMB_SLOTS.len()];
    let equipped = service.equipped_list(player_id).await.unwrap_or_default();
    // A legacy SlotDeco may still use the shared, inaccessible key. Keep
    // that key for 512 removal. Never project over a newer item in the tile.
    let legacy_tile = equipped
        .iter()
        .find(|eq| eq.slot == "kr-slot-t10-219")
        .and_then(|eq| cat.native_sys_id(&eq.sku_id))
        .and_then(|id| cat.decor_tile(id));
    let occupied_tile = legacy_tile.is_some_and(|tile| {
        let key = format!("kr-slot-t10-{tile}");
        equipped.iter().any(|eq| eq.slot == key)
    });
    let equipped_by_sku: std::collections::HashMap<String, u8> = equipped
        .into_iter()
        .filter_map(|eq| {
            // 654 supplies the order; 224 must also set the native DIYBomb marker.
            if let Some(id) = cat.native_sys_id(&eq.sku_id)
                && cat.is_bomb(id)
            {
                if let Some(idx) = BOMB_SLOTS.iter().position(|&s| s == eq.slot)
                    && items.iter().any(|i| i.active && i.sku_id == eq.sku_id)
                {
                    bombs[idx] = id;
                }
                return None;
            }
            if cat
                .native_sys_id(&eq.sku_id)
                .is_some_and(|id| cat.uses_cosmetic_subslot(id) || cat.is_battle_slot_item(id))
                && !eq.slot.starts_with("kr-slot-t")
            {
                return None;
            }
            let slot_idx = eq
                .slot
                .strip_prefix("kr-slot-")
                .and_then(|s| s.rsplit('-').next())
                .and_then(|s| s.parse::<u8>().ok())?;
            let slot_idx = if eq.slot == "kr-slot-t10-219" {
                if occupied_tile {
                    return None;
                }
                legacy_tile.unwrap_or(slot_idx)
            } else {
                slot_idx
            };
            Some((eq.sku_id, slot_idx))
        })
        .collect();
    let equipped_pet_sys_id = {
        service
            .get_or_init_player_pets(player_id, false)
            .await
            .ok()
            .and_then(|pets| pets.into_iter().find(|p| p.equipped).map(|p| p.pet_sys_id))
    };
    // S→C 224 resets the bag, including when empty. Session entitlements are not ownership.
    let now = crate::account_serving::LoadedShopSsi1Catalog::now_unix_secs();
    let mut records: Vec<ItemRecord11CE930> = Vec::with_capacity(items.len());
    let mut stackable_index: std::collections::HashMap<u32, (usize, Option<i64>)> =
        std::collections::HashMap::new();
    for item in items.into_iter().filter(|i| i.active) {
        let sys_item_id = if let Some(item_key) = item
            .sku_id
            .strip_prefix("kr-item-")
            .and_then(|s| s.parse::<u32>().ok())
        {
            cat.sys_item_id(item_key)
                .or_else(|| {
                    cat.sys_items_by_id
                        .contains_key(&item_key)
                        .then_some(item_key)
                })
                .or(match item_key {
                    3_500_003 | 1_600_438 => Some(50_001),
                    1_600_439 => Some(50_002),
                    1_600_441 => Some(50_004),
                    94 => Some(10_008),
                    700_135 | 5_100_000 => Some(150_552),
                    5_100_001 => Some(150_512),
                    3_700_053 | 1_600_451 => Some(76_000),
                    1_600_376 => Some(151_320),
                    1_600_377 => Some(151_348),
                    1_600_281 | 600_001 => Some(600_001),
                    1_600_283 | 610_001 => Some(610_001),
                    1_600_284 | 610_002 | 1_501_523 => Some(610_002),
                    1_600_285 | 610_003 | 1_500_610 => Some(610_003),
                    1_600_286 | 610_004 | 1_500_611 => Some(610_004),
                    1_600_287 | 610_005 | 1_501_524 => Some(610_005),
                    1_600_382 | 151_419 | 1_501_674 | 5_100_071 => Some(151_419),
                    1_500_590 | 1_500_591 | 150_443 => Some(150_443),
                    1_500_592 | 1_500_593 | 150_444 => Some(150_444),
                    1_501_440 | 1_600_579 | 87_002 => Some(87_002),
                    1_600_532 | 1_600_533 | 1_600_534 | 3_700_088..=3_700_090 | 151_108 => {
                        Some(151_108)
                    }
                    1_600_535 | 1_600_536 | 1_600_537 | 3_700_091..=3_700_093 | 151_109 => {
                        Some(151_109)
                    }
                    8_000_281 | 150_457 => Some(150_457),
                    8_000_140 | 153_450 => Some(153_450),
                    8_000_141 | 153_451 => Some(153_451),
                    2_000_001..=2_000_007 | 1_700_018 | 1_700_058 | 700_001 => Some(700_001),
                    1_502_178 | 151_887 => Some(151_887),
                    1_501_500 | 151_248 => Some(151_248),
                    1_600_547 | 151_911 => Some(151_911),
                    1_600_548 | 151_912 => Some(151_912),
                    1_600_549 | 151_913 => Some(151_913),
                    1_600_736 | 152_056 => Some(152_056),
                    1_600_740 | 152_057 => Some(152_057),
                    _ => None,
                })
        } else if let Some(char_idx) = item
            .sku_id
            .strip_prefix("character.")
            .and_then(|s| s.parse::<u32>().ok())
        {
            cat.bomber_unlock_sys_ids()
                .get(char_idx.saturating_sub(2) as usize)
                .copied()
        } else {
            item.sku_id
                .strip_prefix("kr-sysitem-")
                .and_then(|s| s.parse::<u32>().ok())
        };
        let Some(sys_item_id) = sys_item_id else {
            continue;
        };
        if bag_page_increment(sys_item_id) != 0 || ext_slot_increment(sys_item_id) != 0 {
            continue;
        }
        let qty = u32::try_from(item.quantity.max(1)).unwrap_or(u32::MAX);
        // 0x11862A0 only returns registered items marked 249 to the bag on removal.
        let is_battle = cat.is_battle_slot_item(sys_item_id);
        let is_stackable = cat.is_stackable_sys_item(sys_item_id);
        let equip_slot: u8 = if sys_item_id != 0 && bombs.contains(&sys_item_id) {
            249
        } else if cat.uses_cosmetic_subslot(sys_item_id) || is_battle {
            equipped_by_sku.get(&item.sku_id).copied().unwrap_or(255)
        } else if equipped_pet_sys_id == Some(sys_item_id)
            || equipped_by_sku.contains_key(&item.sku_id)
        {
            0
        } else {
            255
        };
        let (raw8, d) = inventory_expiry(item.expires_at, now);
        // Stackable consumables (KR 00967 CA.exe 0x11e8a20: battle items type 1,
        // speakers 15, BingBing tickets 34, egg hammers 38, ...) can exist under
        // multiple SKUs (e.g. Shop kr-item-<stock_key> and F6 kr-sysitem-<id>).
        // Merge them into one S->C 224 stack so the bag/dialog shows one combined
        // count and quickslots (192, 193, ...) have no duplicate 255 rows.
        if is_stackable {
            if let Some((idx, existing_end)) = stackable_index.get_mut(&sys_item_id) {
                let rec = &mut records[*idx];
                rec.c = rec.c.saturating_add(qty);
                if rec.b == 255 && equip_slot != 255 {
                    rec.b = u16::from(equip_slot);
                }
                match (*existing_end, item.expires_at) {
                    (None, _) => {}
                    (Some(_), None) => {
                        *existing_end = None;
                        rec.raw8 = raw8;
                        rec.d = d;
                    }
                    (Some(cur), Some(cand)) if cand > cur => {
                        *existing_end = Some(cand);
                        rec.raw8 = raw8;
                        rec.d = d;
                    }
                    (Some(_), Some(_)) => {}
                }
                continue;
            }
            stackable_index.insert(sys_item_id, (records.len(), item.expires_at));
        }
        records.push(ItemRecord11CE930 {
            a: sys_item_id,
            b: u16::from(equip_slot),
            c: qty,
            text: String::new(),
            raw8,
            d,
            e: 0,
        });
    }
    if resources.is_unlock_all() {
        // 224 also feeds the character picker. Only advertise missing
        // character rights in avatar slots (never 255, the bag). Several
        // stock rows can refer to one character. Keep owned items intact.
        let (raw8, d) = inventory_expiry(None, now);
        let mut seen: std::collections::HashSet<_> = records
            .iter()
            .filter_map(|item| cat.sys_items_by_id.get(&item.a))
            .filter(|rec| rec.item_type == 16)
            .map(|rec| rec.field_56)
            .collect();
        for id in cat.bomber_unlock_sys_ids() {
            let Some(rec) = cat.sys_items_by_id.get(id) else {
                continue;
            };
            if rec.field_56 < 8 || !seen.insert(rec.field_56) {
                continue;
            }
            records.push(ItemRecord11CE930 {
                a: *id,
                b: if rec.field_56 <= 11 {
                    144 + rec.field_56 as u16
                } else {
                    144
                },
                c: 1,
                text: String::new(),
                raw8,
                d,
                e: 0,
            });
        }
    }
    let emitted = records.len();
    let payload = Inventory224 {
        groups: vec![InventoryItemGroup {
            selector: 0,
            items: records,
        }],
    }
    .encode()?;
    Ok(Some(BagSnapshot {
        payload,
        emitted,
        bombs,
    }))
}

pub(super) async fn sync_f4_owned_inventory_313(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    stage: &'static str,
) -> io::Result<()> {
    use kr_wire::kr00967::inventory::Inventory224;

    let Some(player_id) = driver
        .authorities()
        .first()
        .map(|authority| authority.player().player_id)
    else {
        return Ok(());
    };
    let Some(BagSnapshot {
        payload,
        emitted,
        bombs,
    }) = build_f4_inventory_224_payload(player_id, resources).await?
    else {
        return Ok(());
    };
    driver
        .lobby_reply(lane, send, Inventory224::OPCODE, &payload)
        .await?;
    let slots = kr_wire::kr00967::f4_shop_mypage::bomb_slots_654(0, bombs)?;
    driver
        .lobby_reply(
            lane,
            send,
            kr_wire::kr00967::f4_shop_mypage::BOMB_SLOTS_S2C,
            &slots,
        )
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_inventory_synced",
        "stage": stage,
        "emitted": emitted,
        "bytes": payload.len(),
    }));
    Ok(())
}

pub(super) fn sell_packets(
    item: &kr_wire::kr00967::f4_shop_mypage::FxStockItemMeta,
    slot_or_uid: u32,
    remaining: u32,
    refund: u32,
    balance: u32,
    unlock_all: bool,
) -> io::Result<Vec<(u32, Vec<u8>)>> {
    use kr_wire::kr00967::{
        f4_shop_mypage::{ShopSellResult245, sell_result_244},
        inventory::Inventory316,
    };

    // 244 removes the entire entry by sys ID and credits the refund locally.
    // Keep the existing delta path for stacks, virtual ownership and the
    // separate RPG inventory (type dispatch at 0x11E8F70).
    let rpg = matches!(item.item_type, 47 | 48 | 49 | 51 | 53 | 54 | 57);
    let mut replies = if !unlock_all && !rpg && remaining == 0 && !item.name.is_empty() {
        vec![(244, sell_result_244(&item.name, item.item_id, refund)?)]
    } else {
        vec![
            (
                ShopSellResult245::OPCODE,
                ShopSellResult245::ok(0, u64::from(slot_or_uid), refund, balance).encode()?,
            ),
            (
                Inventory316::OPCODE,
                super::encode_inventory_316_body(0, item.item_id, 1)?,
            ),
        ]
    };
    replies.push((135, kr_wire::kr00967::lucci135(0, balance)?));
    Ok(replies)
}
