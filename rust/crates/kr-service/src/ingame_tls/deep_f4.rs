use super::*;

pub async fn execute_wave2a_deep_f4_packet(
    owner: &LocalAuthority,
    resources: &Resources,
    opcode: u32,
    body: &[u8],
    count: u8,
) -> io::Result<Option<(Vec<(u32, Vec<u8>)>, serde_json::Value)>> {
    use crate::accounts::{ModifyUserInfoUpdate, NativeCouponOutcome};
    use kr_wire::kr00967::{
        f4_shop_mypage::{
            ChannelMovePre65, ChannelMovePreAck63, ChannelMoveReq12, Coupon237, Coupon526,
            Coupon527, ItemDelete508, MYPAGE_USER_INFO_S2C_OPCODE, ModifyUserInfo68,
            MonsterRankReply362, MonsterRankReq639, RankList583, RankRequest215, SecondPassword64,
            SecondPasswordReply62, ShopSellBack529, ShopSellResult245, SlashCommand637,
            TitleSelect593,
        },
        inventory::{Inventory313, Inventory314, Inventory316},
    };

    let unix_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1_735_689_600, |d| d.as_secs());
    let player_id = owner.player().player_id;
    let unlock_all = resources.is_unlock_all();

    match opcode {
        506 | 524 | 535 | 749 => {
            shop_orders::execute(owner, resources, opcode, body, count, unix_secs, unlock_all).await
        }
        508 => {
            let Ok(req) = ItemDelete508::decode_kr00967(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({
                        "event": "native_tls_f4_delete_508_decode_failed",
                        "bytes": body.len(),
                        "count": count,
                    }),
                )));
            };
            let mut candidate_skus = vec![format!("kr-sysitem-{}", req.sys_item_id)];
            if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
                for key in lookup_all_item_keys_for_sys_id(cat, req.sys_item_id) {
                    let sku = format!("kr-item-{key}");
                    if !candidate_skus.contains(&sku) && candidate_skus.len() < 64 {
                        candidate_skus.push(sku);
                    }
                }
            }
            let db_removed = if let Some(service) = resources.account_service.as_ref() {
                service
                    .delete_native_item(player_id, candidate_skus)
                    .await
                    .unwrap_or(0)
            } else {
                0
            };
            let removed_qty = if db_removed > 0 {
                db_removed
            } else if unlock_all {
                999
            } else {
                0
            };
            let mut replies = Vec::new();
            if removed_qty > 0 {
                replies.push((
                    Inventory316::OPCODE,
                    encode_inventory_316_body(0, req.sys_item_id, removed_qty)?,
                ));
            }
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_delete_508_replied",
                    "sys_item_id": req.sys_item_id,
                    "db_removed": db_removed,
                    "removed_qty": removed_qty,
                    "unlock_all": unlock_all,
                    "count": count,
                }),
            )))
        }
        637 => {
            let cmd = SlashCommand637::decode(body).ok();
            Ok(Some((
                Vec::new(),
                serde_json::json!({
                    "event": "native_tls_f4_shop_637_absorbed",
                    "valid": cmd.is_some(),
                    "bytes": body.len(),
                }),
            )))
        }
        526 | 527 => {
            let Some(service) = resources.account_service.as_ref() else {
                let err237 = Coupon237 {
                    result: 1,
                    arg: 0,
                    items: None,
                }
                .encode()?;
                return Ok(Some((
                    vec![(Coupon237::OPCODE, err237)],
                    serde_json::json!({"event":"native_tls_f4_coupon_rejected","reason":"no_service"}),
                )));
            };
            let serial_bytes = if opcode == 527 {
                Coupon527::decode(body).map(|c| c.serial)
            } else {
                Coupon526::decode(body).map(|c| c.code)
            };
            let Ok(serial_bytes) = serial_bytes else {
                let err237 = Coupon237 {
                    result: 1,
                    arg: 0,
                    items: None,
                }
                .encode()?;
                return Ok(Some((
                    vec![(Coupon237::OPCODE, err237)],
                    serde_json::json!({"event":"native_tls_f4_coupon_decode_failed","opcode":opcode}),
                )));
            };
            let serial_str = kr_wire::kr00967::text949x::decode(&serial_bytes)
                .unwrap_or_else(|_| String::from_utf8_lossy(&serial_bytes).into_owned());
            match service
                .redeem_native_event_coupon(player_id, &serial_str)
                .await
            {
                Ok(NativeCouponOutcome::Redeemed(receipt)) => {
                    let mut replies = Vec::new();
                    let cat_opt = resources.shop_ssi1_catalog.as_deref();
                    let mut granted_pet = false;
                    for item in &receipt.items {
                        let resolved_sys_id = if item.sys_item_id != 0 {
                            item.sys_item_id
                        } else if item.shop_item_key != 0 {
                            cat_opt
                                .and_then(|c| c.sys_item_id(item.shop_item_key))
                                .unwrap_or(0)
                        } else if let Some(char_idx) = item
                            .sku_id
                            .strip_prefix("character.")
                            .and_then(|s| s.parse::<u32>().ok())
                        {
                            cat_opt
                                .and_then(|c| {
                                    c.bomber_unlock_sys_ids()
                                        .get(char_idx.saturating_sub(2) as usize)
                                        .copied()
                                })
                                .unwrap_or(0)
                        } else {
                            item.sku_id
                                .strip_prefix("kr-sysitem-")
                                .and_then(|s| s.parse::<u32>().ok())
                                .unwrap_or(0)
                        };
                        if (600_001..=600_094).contains(&resolved_sys_id) {
                            granted_pet = true;
                        }
                        if resolved_sys_id != 0 {
                            if item.was_new {
                                replies.push((
                                    Inventory313::OPCODE,
                                    encode_inventory_313_body(
                                        0,
                                        resolved_sys_id,
                                        item.granted_quantity,
                                    )?,
                                ));
                            } else {
                                replies.push((
                                    Inventory314::OPCODE,
                                    encode_inventory_314_body(
                                        0,
                                        resolved_sys_id,
                                        item.granted_quantity,
                                    )?,
                                ));
                            }
                        }
                    }
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.profile.lucci)?,
                        unlock_all,
                    );
                    replies.push((135, kr_wire::kr00967::lucci135(0, rem)?));
                    let rem_cash = display_cash_u32(
                        kr_wire::kr00967::wire_cash_u32(receipt.cash_balance)?,
                        unlock_all,
                    );
                    replies.push((
                        kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
                        kr_wire::kr00967::cash18(0, rem_cash)?,
                    ));
                    if granted_pet {
                        replies.extend(build_mypage_pet_sync_packets(owner, resources).await?);
                    }
                    let reward_pairs: Vec<(u32, u32)> = receipt
                        .items
                        .iter()
                        .filter_map(|i| {
                            let candidate = if i.shop_item_key != 0 {
                                Some(i.shop_item_key)
                            } else {
                                cat_opt.and_then(|c| c.item_key_for_sys_item_id(i.sys_item_id))
                            };
                            let shop_key = match (candidate, cat_opt) {
                                (Some(k), Some(c)) => c
                                    .sys_item_id(k)
                                    .is_some()
                                    .then_some(k)
                                    .or_else(|| c.item_key_for_sys_item_id(i.sys_item_id)),
                                (Some(k), None) => Some(k),
                                (None, _) => None,
                            }?;
                            // 0x1075AC0 passes pair.1 to CShopMan::GetStockItem(shop_item_key)!
                            Some((0, shop_key))
                        })
                        .collect();
                    let ok237 = Coupon237 {
                        result: 0,
                        arg: 0,
                        items: Some(reward_pairs),
                    }
                    .encode()?;
                    replies.push((Coupon237::OPCODE, ok237));
                    Ok(Some((
                        replies,
                        serde_json::json!({
                            "event": "native_tls_f4_coupon_redeemed",
                            "opcode": opcode,
                            "lucci_granted": receipt.lucci_granted,
                            "cash_granted": receipt.cash_granted,
                            "items": receipt.items.len(),
                            "remain_lucci": receipt.profile.lucci,
                            "remain_cash": receipt.cash_balance,
                        }),
                    )))
                }
                Ok(NativeCouponOutcome::AlreadyUsed) => {
                    let dup237 = Coupon237 {
                        result: 2,
                        arg: 0,
                        items: None,
                    }
                    .encode()?;
                    Ok(Some((
                        vec![(Coupon237::OPCODE, dup237)],
                        serde_json::json!({"event":"native_tls_f4_coupon_rejected","reason":"already_used","opcode":opcode}),
                    )))
                }
                Ok(NativeCouponOutcome::InvalidCode) | Err(_) => {
                    let bad237 = Coupon237 {
                        result: 1,
                        arg: 0,
                        items: None,
                    }
                    .encode()?;
                    Ok(Some((
                        vec![(Coupon237::OPCODE, bad237)],
                        serde_json::json!({"event":"native_tls_f4_coupon_rejected","reason":"invalid_code","opcode":opcode}),
                    )))
                }
            }
        }
        529 => {
            let Ok(req) = ShopSellBack529::decode(body) else {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_decode_failed"}),
                )));
            };
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"no_service"}),
                )));
            };
            let resolved_metas = resources
                .shop_ssi1_catalog
                .as_deref()
                .map(|cat| lookup_all_lucci_fxstock_metas_by_key_or_sys_id(cat, req.shop_item_key))
                .unwrap_or_default();
            let Some(first_meta) = resolved_metas.first().cloned() else {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"not_lucci_resellable","key":req.shop_item_key}),
                )));
            };
            if first_meta.currency != 1 || matches!(first_meta.item_type, 13 | 39 | 75 | 76) {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"forbidden_category","cat":first_meta.item_type}),
                )));
            }
            let mut sold_ok = None;
            for cand_meta in &resolved_metas {
                if cand_meta.currency != 1 || matches!(cand_meta.item_type, 13 | 39 | 75 | 76) {
                    continue;
                }
                let refund = cand_meta.price / 2;
                let idem = format!(
                    "sell529-c{}-k{}-u{}-n{}-t{}",
                    owner.connection(),
                    cand_meta.key,
                    req.slot_or_uid,
                    count,
                    unix_secs
                );
                if let Ok(receipt) = service
                    .sell_native_lucci_item(
                        player_id,
                        cand_meta.key,
                        u64::from(refund),
                        unlock_all,
                        &idem,
                    )
                    .await
                {
                    sold_ok = Some((cand_meta.clone(), receipt));
                    break;
                }
            }
            match sold_ok {
                Some((meta, receipt)) => {
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.profile.lucci)?,
                        unlock_all,
                    );
                    let replies = inventory::sell_packets(
                        &meta,
                        req.slot_or_uid,
                        receipt.remaining_quantity,
                        receipt.refund_lucci,
                        rem,
                        unlock_all,
                    )?;
                    Ok(Some((
                        replies,
                        serde_json::json!({
                            "event": "native_tls_f4_sell_529_replied",
                            "item_key": meta.key,
                            "sys_item_id": meta.item_id,
                            "refund_lucci": receipt.refund_lucci,
                            "remain_lucci": rem,
                        }),
                    )))
                }
                None => Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"not_owned","item_key":first_meta.key}),
                ))),
            }
        }
        583 => pets::care(owner, resources, player_id, body, unlock_all).await,
        584 => pets::refresh_bag(owner, resources, player_id, body).await,
        223 => pets::equip_bag(owner, resources, player_id, body).await,
        593 => {
            let Ok(req) = TitleSelect593::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_title_593_decode_failed"}),
                )));
            };
            if let Some(service) = resources.account_service.as_ref() {
                let _ = service.set_player_title_593(player_id, req.a, req.b).await;
            }
            let wire_name = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
            let info70 = build_own_mypage_user_info_70_payload(
                owner,
                resources,
                req.profile.min(1),
                &wire_name,
            )
            .await?;
            let mut replies = build_mypage_title_sync_packets(owner, resources).await?;
            replies.push((MYPAGE_USER_INFO_S2C_OPCODE, info70));
            Ok(Some((
                replies,
                serde_json::json!({"event":"native_tls_f4_title_593_persisted","w1":req.a,"w2":req.b}),
            )))
        }
        68 => {
            let Ok(req) = ModifyUserInfo68::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_modify_68_decode_failed","bytes":body.len()}),
                )));
            };
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_modify_68_ignored"}),
                )));
            };
            let email_utf8 = String::from_utf8_lossy(&req.email).into_owned();
            let pwd_changed = req.is_pwd_changed != 0
                && (6..=8).contains(&req.new_password.len())
                && req.new_password.iter().all(u8::is_ascii_graphic);
            let update = ModifyUserInfoUpdate {
                new_password: if pwd_changed {
                    req.new_password.clone()
                } else {
                    Vec::new()
                },
                open_real_name: req.open_real_name,
                self_intro: req.self_intro.clone(),
                show_self_intro: req.show_self_intro,
                email: email_utf8,
                couple_intro: req.couple_intro.clone(),
                is_pwd_changed: pwd_changed,
            };
            let ext = service
                .modify_user_info_68(player_id, update)
                .await
                .unwrap_or_default();
            let wire_name = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
            let mut level = display_level_u16(1, unlock_all);
            let mut permille = 0u32;
            if let Ok(profile) = service.profile_get(player_id).await {
                let raw_lv = kr_wire::kr00967::wire_level_u16(profile.level).unwrap_or(1);
                level = display_level_u16(raw_lv, unlock_all);
                if let Ok(raw_exp) = u64::try_from(profile.exp) {
                    let exp_u64 = display_exp_u64(raw_exp, unlock_all);
                    permille = service.settings().policy().exp_permille_for(exp_u64);
                }
            }
            let own291 = kr_wire::kr00967::own291_with_intro(
                &wire_name,
                level,
                permille,
                &ext.self_intro,
                ext.show_self_intro,
            )?;
            Ok(Some((
                vec![(291, own291)],
                serde_json::json!({
                    "event": "native_tls_f4_modify_68_saved",
                    "intro_len": ext.self_intro.len(),
                    "show_self_intro": ext.show_self_intro,
                    "pwd_changed": pwd_changed,
                }),
            )))
        }
        64 => {
            let mode = SecondPassword64::decode(body).map_or(0, |p| p.mode);
            let reply = SecondPasswordReply62 {
                mode,
                result: 0,
                fail_count: 0,
            }
            .encode()?;
            Ok(Some((
                vec![(SecondPasswordReply62::OPCODE, reply)],
                serde_json::json!({"event":"native_tls_f4_second_pwd_64_acked","mode":mode}),
            )))
        }
        71 | 215 | 639 => {
            let (rank_type, req639) = if opcode == 639 {
                match MonsterRankReq639::decode(body) {
                    Ok(r) => (u32::from(r.mode), Some(r)),
                    Err(_) => (0, None),
                }
            } else if opcode == 215 {
                (
                    RankRequest215::decode(body).map_or(0, |r| r.rank_type),
                    None,
                )
            } else {
                (0, None)
            };
            let mut wire_entries = Vec::new();
            if let Some(service) = resources.account_service.as_ref()
                && let Ok(rows) = service.leaderboard_top_583(player_id, rank_type, 20).await
            {
                for (name, score) in rows {
                    let encoded = kr_wire::kr00967::text949x::encode_name(&name)
                        .unwrap_or_else(|_| name.into_bytes());
                    wire_entries.push((encoded, score));
                }
            }
            if wire_entries.is_empty() {
                let encoded = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                    .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
                wire_entries.push((encoded, 1));
            }
            let count_entries = wire_entries.len();
            let reply = RankList583 {
                entries: wire_entries,
            }
            .encode()?;
            let mut replies = vec![(RankList583::OPCODE, reply)];
            if opcode == 639 {
                let target_name = match req639 {
                    Some(r) if !r.target_name.is_empty() => r.target_name,
                    _ => kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                        .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec()),
                };
                let modal362 = MonsterRankReply362 {
                    target_name,
                    mode: u8::try_from(rank_type.min(1)).unwrap_or(0),
                    entries: Vec::new(),
                }
                .encode()?;
                replies.push((MonsterRankReply362::OPCODE, modal362));
            }
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_rank_583_emitted",
                    "via_opcode": opcode,
                    "rank_type": rank_type,
                    "entries": count_entries,
                }),
            )))
        }
        12 => {
            let req = ChannelMoveReq12::decode(body).ok();
            let mut replies = Vec::new();
            if let Some(lobby_tmpl) = resources.templates.lobby.as_ref() {
                replies.push((14, lobby_tmpl.channel_list.clone()));
            }
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_channel_move_12_replied",
                    "channel_id": req.map_or(0, |r| r.channel_id),
                }),
            )))
        }
        65 => {
            let _ = ChannelMovePre65::decode(body);
            let ack = ChannelMovePreAck63 { ok: true }.encode()?;
            Ok(Some((
                vec![(ChannelMovePreAck63::OPCODE, ack)],
                serde_json::json!({"event":"native_tls_channel_move_65_acked"}),
            )))
        }
        66 => Ok(Some((
            Vec::new(),
            serde_json::json!({"event":"native_tls_channel_move_66_keepalive"}),
        ))),
        _ => Ok(None),
    }
}
