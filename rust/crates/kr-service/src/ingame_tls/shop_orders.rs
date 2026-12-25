//! Single purchases, cart/wish orders and direct gifts share the 229 receipt.
//! The caller takes one time and Unlock All snapshot per request.
use super::*;
use crate::accounts::{NativeCartLine, NativeGiftOutcome};
use kr_wire::kr00967::{
    f4_shop_mypage::{
        DirectGift524, GiftCount230, ShopBuy229, ShopBuy229Fields, ShopBuy535, ShopBuySingle506,
        ShopWishBuy749, WireSystemTime,
    },
    inventory::{Inventory313, Inventory314, Inventory315, InventoryTail},
};

pub(super) async fn execute(
    owner: &LocalAuthority,
    resources: &Resources,
    opcode: u32,
    body: &[u8],
    count: u8,
    unix_secs: u64,
    unlock_all: bool,
) -> io::Result<Option<(Vec<(u32, Vec<u8>)>, serde_json::Value)>> {
    let player_id = owner.player().player_id;
    let reject_229 = |code: u8| -> io::Result<Vec<u8>> {
        ShopBuy229 {
            result: code,
            fields: ShopBuy229Fields::None,
        }
        .encode(SHOP_BUY_229_LAYOUT)
    };
    let ok_229_item = |item_key: u32, is_self_buy: bool| -> io::Result<Vec<u8>> {
        let t = WireSystemTime::from_unix_secs(unix_secs);
        ShopBuy229 {
            result: 0,
            fields: ShopBuy229Fields::Item {
                preview: Some((is_self_buy, item_key)),
                words: [
                    t.year,
                    t.month,
                    t.day_of_week,
                    t.day,
                    t.hour,
                    t.minute,
                    t.second,
                    t.milliseconds,
                ],
                entries: None,
            },
        }
        .encode(SHOP_BUY_229_LAYOUT)
    };

    match opcode {
        506 => {
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(None);
            };
            let Ok(req) = ShopBuySingle506::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_shop_506_decode_failed","bytes":body.len(),"count":count}),
                )));
            };
            if !matches!(req.currency, 0 | 1) {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unsupported_currency","item_key":req.item_key,"currency":req.currency,"count":count}),
                )));
            }
            let Some(cat) = resources.shop_ssi1_catalog.as_deref() else {
                if resources.player_full_game_mode {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"no_catalog","item_key":req.item_key,"count":count}),
                    )));
                }
                return Ok(None);
            };
            let (lucci_cost, cash_cost) = if unlock_all {
                if !cat.has_stock_key(req.item_key) {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unknown_item_key","item_key":req.item_key,"count":count}),
                    )));
                }
                (0u64, 0u64)
            } else if req.currency == 1 {
                let Some(p) = cat.lucci_price(req.item_key) else {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unknown_item_key","item_key":req.item_key,"currency":req.currency,"count":count}),
                    )));
                };
                (u64::from(p), 0u64)
            } else {
                let Some(p) = cat.cash_price(req.item_key) else {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unknown_item_key","item_key":req.item_key,"currency":req.currency,"count":count}),
                    )));
                };
                (0u64, u64::from(p))
            };
            let expands =
                bag_pages_for_key(req.item_key) != 0 || ext_slots_for_key(req.item_key) != 0;
            if expands && unlock_all {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"bag_limit","count":count}),
                )));
            }
            let meta = lookup_fxstock_meta(cat, req.item_key);
            let bundle_qty = meta.as_ref().map_or(1, |m| m.bundle_count);
            let idem = format!(
                "native506-c{}-k{}-n{}-t{}",
                owner.connection(),
                req.item_key,
                count,
                unix_secs
            );
            let lines = vec![NativeCartLine {
                rental_days: meta.as_ref().map_or(0, |m| m.rental_days),
                item_key: req.item_key,
                bundle_quantity: bundle_qty,
                lucci_cost,
                cash_cost,
            }];
            match service
                .purchase_native_lucci_cart(player_id, lines, &idem)
                .await
            {
                Ok(receipt) => {
                    let mut replies = Vec::new();
                    replies.push((ShopBuy229::OPCODE, ok_229_item(req.item_key, true)?));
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
                    if expands {
                        let level = u16::try_from(receipt.profile.level.max(1)).unwrap_or(u16::MAX);
                        let (bag_pages, ext_slots) =
                            player_bag_capacity(resources, player_id).await;
                        replies.push((
                            23,
                            kr_wire::kr00967::f4_shop_mypage::encode_profile_23_single_player(
                                level, rem, bag_pages, ext_slots,
                            )?,
                        ));
                    } else if let Some(sys_id) = cat.sys_item_id(req.item_key)
                        && let Some(granted) = receipt.items.first()
                    {
                        if granted.was_new {
                            replies.push((
                                Inventory313::OPCODE,
                                encode_inventory_313_body(req.local_index, sys_id, bundle_qty)?,
                            ));
                        } else {
                            replies.push((
                                Inventory314::OPCODE,
                                encode_inventory_314_body(req.local_index, sys_id, bundle_qty)?,
                            ));
                        }
                    }
                    Ok(Some((
                        replies,
                        serde_json::json!({
                            "event": "native_tls_f4_shop_506_replied",
                            "item_key": req.item_key,
                            "currency": req.currency,
                            "unlock_all": unlock_all,
                            "lucci_spent": lucci_cost,
                            "cash_spent": cash_cost,
                            "remain_lucci": receipt.profile.lucci,
                            "remain_cash": receipt.cash_balance,
                            "count": count,
                        }),
                    )))
                }
                Err(err) => Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":purchase_rejection(err, expands),"item_key":req.item_key,"currency":req.currency,"count":count}),
                ))),
            }
        }
        535 | 749 => {
            struct CartReqLine {
                key: u32,
                quantity: u32,
                currency: u8,
                fallback_price: u32,
            }
            let parsed_lines: Vec<CartReqLine> = if opcode == 535 {
                let Ok(buy) = ShopBuy535::decode(body) else {
                    return Ok(Some((
                        Vec::new(),
                        serde_json::json!({"event":"native_tls_f4_shop_535_decode_failed","opcode":opcode,"bytes":body.len(),"count":count}),
                    )));
                };
                buy.records
                    .into_iter()
                    .map(|r| CartReqLine {
                        key: r.key,
                        quantity: r.quantity.max(1),
                        currency: r.currency,
                        fallback_price: r.base_price,
                    })
                    .collect()
            } else {
                let Ok(wish) = ShopWishBuy749::decode(body) else {
                    return Ok(Some((
                        Vec::new(),
                        serde_json::json!({"event":"native_tls_f4_shop_535_decode_failed","opcode":opcode,"bytes":body.len(),"count":count}),
                    )));
                };
                wish.entries
                    .into_iter()
                    .map(|e| CartReqLine {
                        key: e.item.item_key,
                        quantity: 1,
                        currency: e.item.currency,
                        fallback_price: 0,
                    })
                    .collect()
            };
            if parsed_lines.is_empty() {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_shop_535_decode_failed","opcode":opcode,"bytes":body.len(),"count":count}),
                )));
            }
            if parsed_lines.iter().any(|r| !matches!(r.currency, 0 | 1)) {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unsupported_currency","count":count}),
                )));
            }
            let mut cart_lines = Vec::with_capacity(parsed_lines.len());
            let mut line_sys_ids = Vec::with_capacity(parsed_lines.len());
            let mut total_lucci = 0u64;
            let mut total_cash = 0u64;
            if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
                for rec in &parsed_lines {
                    let (lucci_cost, cash_cost) = if unlock_all {
                        if !cat.has_stock_key(rec.key) {
                            return Ok(Some((
                                vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                                serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unknown_item_key","item_key":rec.key,"count":count}),
                            )));
                        }
                        (0u64, 0u64)
                    } else if rec.currency == 1 {
                        let Some(unit_price) = cat.lucci_price(rec.key) else {
                            return Ok(Some((
                                vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                                serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unknown_item_key","item_key":rec.key,"count":count}),
                            )));
                        };
                        (u64::from(unit_price), 0u64)
                    } else {
                        let Some(unit_price) = cat.cash_price(rec.key) else {
                            return Ok(Some((
                                vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                                serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unknown_item_key","item_key":rec.key,"count":count}),
                            )));
                        };
                        (0u64, u64::from(unit_price))
                    };
                    let meta = lookup_fxstock_meta(cat, rec.key);
                    let bundle_qty = meta.as_ref().map_or(1, |m| m.bundle_count);
                    let req_mult = rec.quantity.max(1);
                    total_lucci = total_lucci.saturating_add(lucci_cost);
                    total_cash = total_cash.saturating_add(cash_cost);
                    cart_lines.push(NativeCartLine {
                        rental_days: meta.as_ref().map_or(0, |m| m.rental_days),
                        item_key: rec.key,
                        bundle_quantity: bundle_qty.max(req_mult),
                        lucci_cost,
                        cash_cost,
                    });
                    line_sys_ids.push((cat.sys_item_id(rec.key), bundle_qty.max(req_mult)));
                }
            } else {
                for rec in &parsed_lines {
                    let (lucci_cost, cash_cost) = if unlock_all {
                        (0, 0)
                    } else if rec.currency == 1 {
                        (u64::from(rec.fallback_price), 0)
                    } else {
                        (0, u64::from(rec.fallback_price))
                    };
                    total_lucci = total_lucci.saturating_add(lucci_cost);
                    total_cash = total_cash.saturating_add(cash_cost);
                    cart_lines.push(NativeCartLine {
                        rental_days: 0,
                        item_key: rec.key,
                        bundle_quantity: rec.quantity.max(1),
                        lucci_cost,
                        cash_cost,
                    });
                    line_sys_ids.push((None, rec.quantity.max(1)));
                }
            }

            let mut replies = Vec::new();
            if let Some(service) = resources.account_service.as_ref() {
                let expands = cart_lines
                    .iter()
                    .any(|l| bag_pages_for_key(l.item_key) != 0 || ext_slots_for_key(l.item_key) != 0);
                if expands && unlock_all {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_535_rejected","reason":"bag_limit","count":count}),
                    )));
                }
                let idem = format!(
                    "native{}-c{}-n{}-t{}-r{}",
                    opcode,
                    owner.connection(),
                    count,
                    unix_secs,
                    parsed_lines.len()
                );
                match service
                    .purchase_native_lucci_cart(player_id, cart_lines, &idem)
                    .await
                {
                    Ok(receipt) => {
                        for (granted, (sys_id_opt, added_qty)) in
                            receipt.items.iter().zip(line_sys_ids.iter())
                        {
                            if let Some(sys_id) = *sys_id_opt
                                && bag_page_increment(sys_id) == 0
                                && ext_slot_increment(sys_id) == 0
                            {
                                if granted.was_new {
                                    replies.push((
                                        Inventory313::OPCODE,
                                        encode_inventory_313_body(0, sys_id, *added_qty)?,
                                    ));
                                } else {
                                    replies.push((
                                        Inventory314::OPCODE,
                                        encode_inventory_314_body(0, sys_id, *added_qty)?,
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
                        if expands {
                            let level =
                                u16::try_from(receipt.profile.level.max(1)).unwrap_or(u16::MAX);
                            let (bag_pages, ext_slots) =
                                player_bag_capacity(resources, player_id).await;
                            replies.push((
                                23,
                                kr_wire::kr00967::f4_shop_mypage::encode_profile_23_single_player(
                                    level, rem, bag_pages, ext_slots,
                                )?,
                            ));
                        }
                        let multi_ok = ShopBuy229 {
                            result: 60,
                            fields: ShopBuy229Fields::MultipleBuy(true),
                        }
                        .encode(SHOP_BUY_229_LAYOUT)?;
                        replies.push((ShopBuy229::OPCODE, multi_ok));
                        return Ok(Some((
                            replies,
                            serde_json::json!({
                                "event": "native_tls_f4_shop_535_replied",
                                "request_opcode": opcode,
                                "records": parsed_lines.len(),
                                "unlock_all": unlock_all,
                                "lucci_spent": total_lucci,
                                "cash_spent": total_cash,
                                "remain_lucci": receipt.profile.lucci,
                                "remain_cash": receipt.cash_balance,
                                "result_code": 60,
                                "count": count,
                            }),
                        )));
                    }
                    Err(err) => {
                        return Ok(Some((
                            vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                            serde_json::json!({
                                "event": "native_tls_f4_shop_535_rejected",
                                "request_opcode": opcode,
                                "reason": purchase_rejection(err, expands),
                                "records": parsed_lines.len(),
                                "total_lucci": total_lucci,
                                "total_cash": total_cash,
                                "count": count,
                            }),
                        )));
                    }
                }
            }
            let multi_ok = ShopBuy229 {
                result: 60,
                fields: ShopBuy229Fields::MultipleBuy(true),
            }
            .encode(SHOP_BUY_229_LAYOUT)?;
            replies.push((ShopBuy229::OPCODE, multi_ok));
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_shop_535_replied",
                    "request_opcode": opcode,
                    "records": parsed_lines.len(),
                    "result_code": 60,
                    "count": count,
                }),
            )))
        }
        524 => {
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"no_service"}),
                )));
            };
            let Ok(gift) = DirectGift524::decode_kr00967(body) else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_decode_failed","bytes":body.len()}),
                )));
            };
            let Some(cat) = resources.shop_ssi1_catalog.as_deref() else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"no_catalog"}),
                )));
            };
            let (lucci_cost, cash_cost) = if unlock_all {
                if !cat.has_stock_key(gift.item_key) {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"unknown_item_key","item_key":gift.item_key}),
                    )));
                }
                (0u64, 0u64)
            } else if let Some(price_lucci) = cat.lucci_price(gift.item_key) {
                (u64::from(price_lucci), 0u64)
            } else if let Some(price_cash) = cat.cash_price(gift.item_key) {
                (0u64, u64::from(price_cash))
            } else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"unknown_item_key","item_key":gift.item_key}),
                )));
            };
            let meta = lookup_fxstock_meta(cat, gift.item_key);
            let bundle_qty = meta.as_ref().map_or(1, |m| m.bundle_count);
            let sys_item_id = cat.sys_item_id(gift.item_key).unwrap_or(0);
            let recipient_utf8 = kr_wire::kr00967::text949x::decode(&gift.recipient)
                .unwrap_or_else(|_| String::from_utf8_lossy(&gift.recipient).into_owned());
            let idem = format!(
                "gift524-c{}-k{}-n{}-t{}",
                owner.connection(),
                gift.item_key,
                count,
                unix_secs
            );
            match service
                .send_native_shop_gift(
                    player_id,
                    &recipient_utf8,
                    gift.item_key,
                    bundle_qty,
                    meta.as_ref().map_or(0, |m| m.rental_days),
                    lucci_cost,
                    cash_cost,
                    gift.message,
                    &idem,
                )
                .await
            {
                Ok(NativeGiftOutcome::Sent(receipt)) => {
                    let mut sender_replies = Vec::new();
                    sender_replies.push((ShopBuy229::OPCODE, ok_229_item(gift.item_key, false)?));
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.sender_profile.lucci)?,
                        unlock_all,
                    );
                    sender_replies.push((135, kr_wire::kr00967::lucci135(0, rem)?));
                    let rem_cash = display_cash_u32(
                        kr_wire::kr00967::wire_cash_u32(receipt.sender_cash_balance)?,
                        unlock_all,
                    );
                    sender_replies.push((
                        kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
                        kr_wire::kr00967::cash18(0, rem_cash)?,
                    ));

                    if sys_item_id != 0 {
                        let mut push_packets = Vec::new();
                        for payload in cat.sys_item_51_packets() {
                            push_packets.push((
                                kr_wire::kr00967::f4_shop_mypage::SYS_ITEM_CATALOG_S2C_OPCODE,
                                payload.clone(),
                            ));
                        }
                        let p313 = encode_inventory_313_body(0, sys_item_id, bundle_qty)?;
                        let p315 = Inventory315 {
                            a: 0,
                            b: 1,
                            c: sys_item_id,
                            d: bundle_qty,
                            e: 0,
                            f: 0,
                            tail: InventoryTail(Vec::new()),
                        }
                        .encode()?;
                        // 0xD6D910 reads u32 local_idx (0) and increments unread gift count by +1!
                        let p230 = GiftCount230 { unread_count: 0 }.encode()?;
                        push_packets.push((Inventory313::OPCODE, p313));
                        push_packets.push((Inventory315::OPCODE, p315));
                        push_packets.push((GiftCount230::OPCODE, p230));
                        let pushed_lobby = resources
                            .lobby_chat
                            .deliver_packets_to_player(
                                &receipt.recipient_display_name,
                                &push_packets,
                            )
                            .unwrap_or(false);
                        if !pushed_lobby && let Some(fg) = resources.full_game.as_ref() {
                            let _ = fg.deliver_packets_to_player(
                                receipt.recipient_player_id,
                                &push_packets,
                            );
                        }
                    }

                    Ok(Some((
                        sender_replies,
                        serde_json::json!({
                            "event": "native_tls_f4_gift_524_sent",
                            "item_key": gift.item_key,
                            "sys_item_id": sys_item_id,
                            "recipient": receipt.recipient_display_name,
                            "unread_gifts": receipt.unread_gift_count,
                            "remain_lucci": receipt.sender_profile.lucci,
                        }),
                    )))
                }
                Ok(NativeGiftOutcome::RecipientNotFound | NativeGiftOutcome::CannotGiftSelf) => {
                    Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(25)?)],
                        serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"invalid_recipient","item_key":gift.item_key}),
                    )))
                }
                Err(_) => Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"insufficient_lucci","item_key":gift.item_key}),
                ))),
            }
        }
        _ => Ok(None),
    }
}
