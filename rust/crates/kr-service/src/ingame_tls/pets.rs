//! My Page pet care and bag updates. The dispatcher supplies the same player
//! and Unlock All snapshot used by other Shop and My Page operations.
use super::{LocalAuthority, Resources, build_f4_inventory_224_payload, encode_inventory_316_body};
use kr_wire::kr00967::{
    Pet428Projection, PetInfo, PetList226,
    f4_shop_mypage::{PetBag584, PetBagEquip223, PetBagReply333Full, PetCare583},
    inventory::{Inventory224, Inventory316},
};
use std::io;

pub(super) async fn build_mypage_pet_sync_packets(
    owner: &LocalAuthority,
    resources: &Resources,
) -> io::Result<Vec<(u32, Vec<u8>)>> {
    let Some(service) = resources.account_service.as_ref() else {
        return Ok(Vec::new());
    };
    let Ok(records) = service
        .get_or_init_player_pets(owner.player().player_id, false)
        .await
    else {
        return Ok(Vec::new());
    };
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let owner_wire = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
        .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
    let mut wire_pets = Vec::with_capacity(records.len());
    let mut equipped_wire: Option<PetInfo> = None;
    for rec in &records {
        let info = PetInfo::for_mypage_pet(
            rec.pet_type,
            rec.pet_sys_id,
            &owner_wire,
            if rec.custom_name.is_empty() {
                b"Mini Bunny"
            } else {
                &rec.custom_name
            },
            rec.affection,
            rec.upgrade_level,
            rec.is_limitless_unsealed,
            rec.pet_bag_id,
        )?;
        if rec.equipped && equipped_wire.is_none() {
            equipped_wire = Some(info.clone());
        }
        wire_pets.push(info);
    }
    let mut out = Vec::with_capacity(2);
    out.push((
        PetList226::OPCODE,
        PetList226 {
            local_index: 0,
            pets: wire_pets,
        }
        .encode()?,
    ));
    let p428 = match equipped_wire {
        Some(pet) => Pet428Projection {
            room_slot: 0,
            present: 1,
            pet: Some(pet),
        },
        None => Pet428Projection {
            room_slot: 0,
            present: 0,
            pet: None,
        },
    };
    out.push((Pet428Projection::OPCODE, p428.encode()?));
    Ok(out)
}

pub(super) async fn care(
    owner: &LocalAuthority,
    resources: &Resources,
    player_id: i64,
    body: &[u8],
    unlock_all: bool,
) -> io::Result<Option<(Vec<(u32, Vec<u8>)>, serde_json::Value)>> {
    let Ok(req) = PetCare583::decode(body) else {
        return Ok(Some((
            Vec::new(),
            serde_json::json!({"event":"native_tls_f4_pet_583_decode_failed"}),
        )));
    };
    let Some(service) = resources.account_service.as_ref() else {
        return Ok(None);
    };
    let inferred_mode = match req.arg {
        1..=6 => req.arg,
        _ => match req.material_key {
            610_001 | 1_443 | 1_600_283 => 1,
            610_002 | 1_444 | 1_600_284 | 1_501_523 => 2,
            610_003 | 1_441 | 1_600_285 | 1_500_610 => 3,
            610_004 | 1_442 | 1_600_286 | 1_500_611 => 4,
            610_005 | 1_600_287 | 1_501_524 => 5,
            151_419 | 1_600_382 | 1_501_674 | 5_100_071 => 6,
            _ => 0,
        },
    };
    let effective_pet_key = if (600_001..=600_094).contains(&req.arg) {
        req.arg
    } else {
        req.pet_key
    };
    let default_mat_sys = match inferred_mode {
        1 => 610_001,
        2 => 610_002,
        3 => 610_003,
        4 => 610_004,
        5 => 610_005,
        6 => 151_419,
        _ => req.material_key,
    };
    let raw_mat_key = if req.material_key != 0 {
        req.material_key
    } else {
        default_mat_sys
    };
    let (mat_shop_key, mat_sys_id) = if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
        if let Some(sys_id) = cat.sys_item_id(raw_mat_key) {
            (raw_mat_key, sys_id)
        } else if let Some(shop_key) = cat.item_key_for_sys_item_id(raw_mat_key) {
            (shop_key, raw_mat_key)
        } else {
            (0, default_mat_sys)
        }
    } else {
        (0, default_mat_sys)
    };
    let Ok(receipt) = service
        .apply_pet_care_583(
            player_id,
            effective_pet_key,
            mat_shop_key,
            mat_sys_id,
            inferred_mode,
            unlock_all,
        )
        .await
    else {
        return Ok(Some((
            Vec::new(),
            serde_json::json!({"event":"native_tls_f4_pet_583_rejected","mode":inferred_mode,"pet_key":req.pet_key,"material_key":req.material_key,"arg":req.arg}),
        )));
    };
    let owner_wire = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
        .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
    // Keep the same owned roster and order as the initial MyPage list.
    let mut wire_pets = Vec::with_capacity(receipt.all_pets.len());
    for p in &receipt.all_pets {
        wire_pets.push(PetInfo::for_mypage_pet(
            p.pet_type,
            p.pet_sys_id,
            &owner_wire,
            if p.custom_name.is_empty() {
                b"Mini Bunny"
            } else {
                &p.custom_name
            },
            p.affection,
            p.upgrade_level,
            p.is_limitless_unsealed,
            p.pet_bag_id,
        )?);
    }
    let active_wire = PetInfo::for_mypage_pet(
        receipt.updated_pet.pet_type,
        receipt.updated_pet.pet_sys_id,
        &owner_wire,
        if receipt.updated_pet.custom_name.is_empty() {
            b"Mini Bunny"
        } else {
            &receipt.updated_pet.custom_name
        },
        receipt.updated_pet.affection,
        receipt.updated_pet.upgrade_level,
        receipt.updated_pet.is_limitless_unsealed,
        receipt.updated_pet.pet_bag_id,
    )?;
    let replies = vec![
        (
            Inventory316::OPCODE,
            encode_inventory_316_body(req.group.min(1), mat_sys_id, 1)?,
        ),
        (
            PetList226::OPCODE,
            PetList226 {
                local_index: req.group.min(1),
                pets: wire_pets,
            }
            .encode()?,
        ),
        (
            Pet428Projection::OPCODE,
            Pet428Projection {
                room_slot: 0,
                present: 1,
                pet: Some(active_wire),
            }
            .encode()?,
        ),
    ];
    Ok(Some((
        replies,
        serde_json::json!({
            "event": "native_tls_f4_pet_583_applied",
            "mode": inferred_mode,
            "pet_type": receipt.updated_pet.pet_type,
            "affection": receipt.updated_pet.affection,
            "upgrade_level": receipt.updated_pet.upgrade_level,
            "limitless": receipt.updated_pet.is_limitless_unsealed,
        }),
    )))
}

pub(super) async fn refresh_bag(
    owner: &LocalAuthority,
    resources: &Resources,
    player_id: i64,
    body: &[u8],
) -> io::Result<Option<(Vec<(u32, Vec<u8>)>, serde_json::Value)>> {
    // `0x132D020` (`CPetWnd::RefreshEquippedPet`) sends `C->S 584` (`0x248`) when
    // `CAvatarEquip` Slot 3 holds an equipped Pet whose `PetInfo` is not yet cached
    // in `CPetMan`. Sync `PetList226` + `Pet428Projection` without clearing `equipped`.
    let local_idx = PetBag584::decode(body).map_or(0, |p| p.group.min(1));
    let mut replies = Vec::new();
    if let Some(bag) = build_f4_inventory_224_payload(player_id, resources).await? {
        replies.push((Inventory224::OPCODE, bag.payload));
        replies.push((
            kr_wire::kr00967::f4_shop_mypage::BOMB_SLOTS_S2C,
            kr_wire::kr00967::f4_shop_mypage::bomb_slots_654(0, bag.bombs)?,
        ));
    }
    replies.extend(build_mypage_pet_sync_packets(owner, resources).await?);
    if replies.is_empty() {
        replies.push((
            Pet428Projection::OPCODE,
            Pet428Projection {
                room_slot: u16::from(local_idx),
                present: 0,
                pet: None,
            }
            .encode()?,
        ));
    }
    Ok(Some((
        replies,
        serde_json::json!({"event":"native_tls_f4_pet_584_synced","local_idx":local_idx}),
    )))
}

pub(super) async fn equip_bag(
    owner: &LocalAuthority,
    resources: &Resources,
    player_id: i64,
    body: &[u8],
) -> io::Result<Option<(Vec<(u32, Vec<u8>)>, serde_json::Value)>> {
    let Ok(req) = PetBagEquip223::decode(body) else {
        return Ok(Some((
            Vec::new(),
            serde_json::json!({"event":"native_tls_f4_petbag_223_decode_failed"}),
        )));
    };
    if let Some(service) = resources.account_service.as_ref() {
        let _ = service.equip_pet_bag_223(player_id, req.bag_sub_type).await;
    }
    let mut replies = vec![(
        PetBagReply333Full::OPCODE,
        PetBagReply333Full {
            local_index: 0,
            bag_sub_type: req.bag_sub_type,
            slot_idx: req.slot_idx,
        }
        .encode()?,
    )];
    replies.extend(build_mypage_pet_sync_packets(owner, resources).await?);
    Ok(Some((
        replies,
        serde_json::json!({"event":"native_tls_f4_petbag_223_replied","bag_sub_type":req.bag_sub_type}),
    )))
}
