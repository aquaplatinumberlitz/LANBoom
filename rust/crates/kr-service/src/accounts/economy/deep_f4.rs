//! Wave 2A (`p501a`) Deep F4 Shop, Gift, Coupon, Sell-Back, Pet Care, Title,
//! Self-Intro / In-Game Password Change, and Leaderboard SQLite operations.
use super::*;
use serde_json::json;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCartLine {
    pub item_key: u32,
    pub bundle_quantity: u32,
    pub lucci_cost: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCartGrantedItem {
    pub item_key: u32,
    pub was_new: bool,
    pub total_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCartPurchaseReceipt {
    pub profile: PlayerProfile,
    pub items: Vec<NativeCartGrantedItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeGiftReceipt {
    pub sender_profile: PlayerProfile,
    pub recipient_player_id: i64,
    pub recipient_display_name: String,
    pub item_key: u32,
    pub recipient_total_quantity: u32,
    pub unread_gift_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeGiftOutcome {
    Sent(NativeGiftReceipt),
    RecipientNotFound,
    CannotGiftSelf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCouponGrantedItem {
    pub shop_item_key: u32,
    pub sys_item_id: u32,
    pub granted_quantity: u32,
    pub was_new: bool,
    pub total_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCouponReceipt {
    pub profile: PlayerProfile,
    pub lucci_granted: u32,
    pub items: Vec<NativeCouponGrantedItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NativeCouponOutcome {
    Redeemed(NativeCouponReceipt),
    InvalidCode,
    AlreadyUsed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeSellBackReceipt {
    pub profile: PlayerProfile,
    pub refund_lucci: u32,
    pub remaining_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerPetRecord {
    pub pet_type: u32,
    pub pet_sys_id: u32,
    pub custom_name: Vec<u8>,
    pub affection: u32,
    pub upgrade_level: u8,
    pub is_limitless_unsealed: bool,
    pub pet_bag_id: u32,
    pub equipped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetCareReceipt {
    pub updated_pet: PlayerPetRecord,
    pub all_pets: Vec<PlayerPetRecord>,
    pub material_remaining_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlayerProfileExt {
    pub self_intro: Vec<u8>,
    pub show_self_intro: u8,
    pub open_real_name: u8,
    pub email: String,
    pub couple_intro: Vec<u8>,
    pub title_w1: u32,
    pub title_w2: u32,
}

impl Default for PlayerProfileExt {
    fn default() -> Self {
        Self {
            self_intro: Vec::new(),
            show_self_intro: 1,
            open_real_name: 0,
            email: String::new(),
            couple_intro: Vec::new(),
            title_w1: 0,
            title_w2: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModifyUserInfoUpdate {
    pub new_password: Vec<u8>,
    pub open_real_name: u8,
    pub self_intro: Vec<u8>,
    pub show_self_intro: u8,
    pub email: String,
    pub couple_intro: Vec<u8>,
    pub is_pwd_changed: bool,
}

struct BuiltinCouponSpec {
    lucci: u64,
    items: &'static [(u32, u32, u32)],
}

fn builtin_coupon_spec(code: &str) -> Option<BuiltinCouponSpec> {
    match code {
        "BOOMWELCOME" => Some(BuiltinCouponSpec {
            lucci: 50_000,
            items: &[(1_600_283, 610_001, 10), (1_600_377, 151_348, 1)],
        }),
        "BOOMVIP" => Some(BuiltinCouponSpec {
            lucci: 100_000,
            items: &[(3_500_003, 50_001, 1), (1_600_382, 151_419, 1)],
        }),
        "N7BOOM2026" => Some(BuiltinCouponSpec {
            lucci: 77_000,
            items: &[(1_600_281, 600_001, 1), (1_600_283, 610_001, 10)],
        }),
        _ => None,
    }
}

fn normalize_coupon_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return None;
    }
    Some(trimmed.to_ascii_uppercase())
}

fn default_pet_001() -> PlayerPetRecord {
    PlayerPetRecord {
        pet_type: 1,
        pet_sys_id: 600_001,
        custom_name: b"Mini Bunny".to_vec(),
        affection: 5,
        upgrade_level: 0,
        is_limitless_unsealed: false,
        pet_bag_id: 0xFFFF_FFFF,
        equipped: true,
    }
}

fn read_pets_db(db: &Connection, player_id: i64) -> Result<Vec<PlayerPetRecord>> {
    let mut stmt = db.prepare(
        "SELECT pet_type, pet_sys_id, custom_name, affection, upgrade_level,
                is_limitless_unsealed, pet_bag_id, equipped
         FROM player_pets
         WHERE player_id = ?1
         ORDER BY pet_type ASC",
    )?;
    let rows = stmt.query_map([player_id], |r| {
        Ok(PlayerPetRecord {
            pet_type: r.get::<_, i64>(0)? as u32,
            pet_sys_id: r.get::<_, i64>(1)? as u32,
            custom_name: r.get(2)?,
            affection: r.get::<_, i64>(3)? as u32,
            upgrade_level: r.get::<_, i64>(4)? as u8,
            is_limitless_unsealed: r.get::<_, i64>(5)? != 0,
            pet_bag_id: r.get::<_, i64>(6)? as u32,
            equipped: r.get::<_, i64>(7)? != 0,
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

fn upsert_pet_tx(
    tx: &Transaction<'_>,
    player_id: i64,
    pet: &PlayerPetRecord,
    now: i64,
) -> Result<()> {
    let custom_name = &pet.custom_name[..pet.custom_name.len().min(64)];
    tx.execute(
        "INSERT INTO player_pets(
           player_id, pet_type, pet_sys_id, custom_name, affection,
           upgrade_level, is_limitless_unsealed, pet_bag_id, equipped, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(player_id, pet_type) DO UPDATE SET
           pet_sys_id = excluded.pet_sys_id,
           custom_name = excluded.custom_name,
           affection = excluded.affection,
           upgrade_level = excluded.upgrade_level,
           is_limitless_unsealed = excluded.is_limitless_unsealed,
           pet_bag_id = excluded.pet_bag_id,
           equipped = excluded.equipped,
           updated_at = excluded.updated_at",
        params![
            player_id,
            i64::from(pet.pet_type),
            i64::from(pet.pet_sys_id),
            custom_name,
            i64::from(pet.affection.min(10)),
            i64::from(pet.upgrade_level.min(3)),
            i64::from(u8::from(pet.is_limitless_unsealed)),
            i64::from(pet.pet_bag_id),
            i64::from(u8::from(pet.equipped)),
            now,
        ],
    )?;
    Ok(())
}

pub(super) fn read_profile_ext_db(db: &Connection, player_id: i64) -> Result<PlayerProfileExt> {
    use kr_wire::kr00967::text949x::clamp_949x_box_bytes;
    Ok(db
        .query_row(
            "SELECT self_intro, show_self_intro, open_real_name, email, couple_intro, title_w1, title_w2
             FROM player_profile_ext
             WHERE player_id = ?1",
            [player_id],
            |r| {
                let raw_self_intro: Vec<u8> = r.get(0)?;
                let raw_couple_intro: Vec<u8> = r.get(4)?;
                Ok(PlayerProfileExt {
                    self_intro: clamp_949x_box_bytes(&raw_self_intro, 172, 3, 120),
                    show_self_intro: r.get::<_, i64>(1)? as u8,
                    open_real_name: r.get::<_, i64>(2)? as u8,
                    email: r.get(3)?,
                    couple_intro: clamp_949x_box_bytes(&raw_couple_intro, 160, 2, 80),
                    title_w1: r.get::<_, i64>(5)? as u32,
                    title_w2: r.get::<_, i64>(6)? as u32,
                })
            },
        )
        .optional()?
        .unwrap_or_default())
}

impl Store {
    /// Atomic multi-item cart purchase (`C->S 535`). Validates total Lucci, grants
    /// all items in one SQLite transaction, and records `shop_purchase` ledger rows.
    pub fn purchase_native_lucci_cart(
        &self,
        player_id: i64,
        lines: &[NativeCartLine],
        key: &str,
        now: i64,
    ) -> Result<NativeCartPurchaseReceipt> {
        idempotency_key(key)?;
        if lines.is_empty() || lines.len() > 32 {
            return Err(Error::InvalidInput);
        }
        let mut total_lucci_u64 = 0u64;
        for line in lines {
            if line.item_key == 0 || line.lucci_cost > ECONOMY_AMOUNT_MAX {
                return Err(Error::InvalidInput);
            }
            total_lucci_u64 = total_lucci_u64
                .checked_add(line.lucci_cost)
                .ok_or(Error::InvalidInput)?;
        }
        if total_lucci_u64 > ECONOMY_AMOUNT_MAX {
            return Err(Error::InvalidInput);
        }
        let total_cost = amount(total_lucci_u64)?;

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let profile = Self::read_profile(tx, player_id)?;

            let line_hash = |idx: usize, line: &NativeCartLine| {
                request_hash(&json!({
                    "v": 1,
                    "op": "native_shop_cart_line",
                    "player_id": player_id,
                    "total_lines": lines.len(),
                    "idx": idx,
                    "item_key": line.item_key,
                    "qty": line.bundle_quantity.max(1),
                    "lucci_cost": line.lucci_cost,
                }))
            };
            let first_key = format!("{key}:0");
            if let Some(existing) = Self::find_ledger(tx, player_id, "shop_purchase", &first_key)? {
                if existing.request_hash != line_hash(0, &lines[0]) {
                    return Err(Error::Conflict);
                }
                let mut replayed_items = Vec::with_capacity(lines.len());
                for line in lines {
                    let sku_id = format!("kr-item-{}", line.item_key);
                    let qty = inventory::read_item(tx, player_id, &sku_id, now)?.map_or(1, |row| {
                        u32::try_from(row.quantity.max(1)).unwrap_or(u32::MAX)
                    });
                    replayed_items.push(NativeCartGrantedItem {
                        item_key: line.item_key,
                        was_new: false,
                        total_quantity: qty,
                    });
                }
                return Ok(NativeCartPurchaseReceipt {
                    profile,
                    items: replayed_items,
                });
            }

            let lucci = profile
                .lucci
                .checked_sub(total_cost)
                .ok_or(Error::InsufficientFunds)?;
            if lucci < 0 {
                return Err(Error::InsufficientFunds);
            }

            let mut granted_items = Vec::with_capacity(lines.len());
            for (idx, line) in lines.iter().enumerate() {
                let sku_id = format!("kr-item-{}", line.item_key);
                sku(&sku_id)?;
                let existed = inventory::read_item(tx, player_id, &sku_id, now)?.is_some();
                let qty = line.bundle_quantity.max(1);
                let granted = inventory::grant_item(
                    tx,
                    player_id,
                    &sku_id,
                    ItemGrant::Stackable {
                        max_stack: u32::MAX,
                    },
                    qty,
                    now,
                )?;
                let line_key = format!("{key}:{idx}");
                let line_cost = amount(line.lucci_cost)?;
                let hash = line_hash(idx, line);
                Self::insert_ledger(
                    tx,
                    player_id,
                    "shop_purchase",
                    &line_key,
                    &hash,
                    (0, -line_cost),
                    None,
                    Some(&sku_id),
                    now,
                )?;
                granted_items.push(NativeCartGrantedItem {
                    item_key: line.item_key,
                    was_new: !existed,
                    total_quantity: u32::try_from(granted.quantity.max(1)).unwrap_or(u32::MAX),
                });
            }

            let updated_profile = Self::write_profile(tx, &PlayerProfile { lucci, ..profile })?;
            Ok(NativeCartPurchaseReceipt {
                profile: updated_profile,
                items: granted_items,
            })
        })
    }

    /// Direct Shop gift (`C->S 524`): debits sender Lucci, grants item into recipient's
    /// SQLite inventory (online or offline), and records an unread `player_gifts` row.
    #[allow(clippy::too_many_arguments)]
    pub fn send_native_shop_gift(
        &self,
        sender_player_id: i64,
        recipient_name: &str,
        item_key: u32,
        bundle_quantity: u32,
        lucci_cost: u64,
        memo: &[u8],
        key: &str,
        now: i64,
    ) -> Result<NativeGiftOutcome> {
        idempotency_key(key)?;
        if item_key == 0 || lucci_cost > ECONOMY_AMOUNT_MAX {
            return Err(Error::InvalidInput);
        }
        let trimmed = recipient_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Ok(NativeGiftOutcome::RecipientNotFound);
        }
        let cost = amount(lucci_cost)?;
        let sku_id = format!("kr-item-{item_key}");
        sku(&sku_id)?;
        let bounded_memo = &memo[..memo.len().min(256)];

        self.economy_tx(now, |tx| {
            Self::active_player(tx, sender_player_id, now)?;
            let recipient: Option<(i64, String)> = tx
                .query_row(
                    "SELECT p.id, p.display_name
                     FROM players p
                     JOIN accounts a ON a.id = p.account_id
                     WHERE (p.display_name = ?1 OR lower(p.display_name) = lower(?1))
                       AND a.disabled = 0
                       AND a.login NOT GLOB '~deleted_*'
                     ORDER BY p.display_name = ?1 DESC, p.id ASC
                     LIMIT 1",
                    [trimmed],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((recipient_player_id, recipient_display_name)) = recipient else {
                return Ok(NativeGiftOutcome::RecipientNotFound);
            };
            if recipient_player_id == sender_player_id {
                return Ok(NativeGiftOutcome::CannotGiftSelf);
            }

            let sender_profile = Self::read_profile(tx, sender_player_id)?;
            let lucci = sender_profile
                .lucci
                .checked_sub(cost)
                .ok_or(Error::InsufficientFunds)?;
            if lucci < 0 {
                return Err(Error::InsufficientFunds);
            }

            let qty = bundle_quantity.max(1);
            let granted = inventory::grant_item(
                tx,
                recipient_player_id,
                &sku_id,
                ItemGrant::Stackable {
                    max_stack: u32::MAX,
                },
                qty,
                now,
            )?;
            let hash = request_hash(&json!({
                "v": 1,
                "op": "native_shop_gift",
                "sender": sender_player_id,
                "recipient": recipient_player_id,
                "item_key": item_key,
                "qty": qty,
                "lucci_cost": lucci_cost,
            }));
            Self::insert_ledger(
                tx,
                sender_player_id,
                "shop_purchase",
                key,
                &hash,
                (0, -cost),
                None,
                Some(&sku_id),
                now,
            )?;
            let sender_profile =
                Self::write_profile(tx, &PlayerProfile { lucci, ..sender_profile })?;

            tx.execute(
                "INSERT INTO player_gifts(
                   sender_player_id, recipient_player_id, shop_item_key, quantity, memo, unread, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)",
                params![
                    sender_player_id,
                    recipient_player_id,
                    i64::from(item_key),
                    i64::from(qty),
                    bounded_memo,
                    now,
                ],
            )?;
            let unread_count: i64 = tx.query_row(
                "SELECT count(*) FROM player_gifts WHERE recipient_player_id = ?1 AND unread = 1",
                [recipient_player_id],
                |r| r.get(0),
            )?;

            Ok(NativeGiftOutcome::Sent(NativeGiftReceipt {
                sender_profile,
                recipient_player_id,
                recipient_display_name,
                item_key,
                recipient_total_quantity: u32::try_from(granted.quantity.max(1))
                    .unwrap_or(u32::MAX),
                unread_gift_count: u32::try_from(unread_count.max(1)).unwrap_or(u32::MAX),
            }))
        })
    }

    /// Redeem an Event Coupon (`C->S 527` / `526`), enforcing single-use per account in SQLite.
    pub fn redeem_native_event_coupon(
        &self,
        player_id: i64,
        serial_code: &str,
        policy: &crate::f4_extended_policy::GiftCouponPolicy,
        now: i64,
    ) -> Result<NativeCouponOutcome> {
        let Some(code) = normalize_coupon_code(serial_code) else {
            return Ok(NativeCouponOutcome::InvalidCode);
        };
        let (lucci_u64, spec_items, policy_sku) = if let Some(spec) = builtin_coupon_spec(&code) {
            (spec.lucci, spec.items.to_vec(), None)
        } else if policy.enabled
            && let Some(offer) = policy
                .coupon_offers
                .iter()
                .find(|row| row.offer.eq_ignore_ascii_case(&code))
        {
            let qty = offer.grant.quantity.max(1);
            if let Some(rest) = offer.grant.sku.strip_prefix("kr-item-")
                && let Ok(shop_key) = rest.parse::<u32>()
            {
                (0, vec![(shop_key, 0, qty)], None)
            } else {
                sku(&offer.grant.sku)?;
                (0, Vec::new(), Some((offer.grant.sku.clone(), qty)))
            }
        } else {
            return Ok(NativeCouponOutcome::InvalidCode);
        };
        if lucci_u64 > ECONOMY_AMOUNT_MAX {
            return Err(Error::InvalidInput);
        }
        let lucci_delta = amount(lucci_u64)?;

        self.economy_tx(now, |tx| {
            let account_id = Self::active_player(tx, player_id, now)?;
            let already: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM player_coupon_redemptions WHERE account_id=?1 AND coupon_code=?2)",
                params![account_id, &code],
                |r| r.get(0),
            )?;
            if already {
                return Ok(NativeCouponOutcome::AlreadyUsed);
            }

            tx.execute(
                "INSERT INTO player_coupon_redemptions(account_id, coupon_code, player_id, lucci_granted, redeemed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![account_id, &code, player_id, lucci_delta, now],
            )?;

            let mut granted_items =
                Vec::with_capacity(spec_items.len() + usize::from(policy_sku.is_some()));
            if let Some((raw_sku, qty)) = policy_sku {
                let granted = inventory::grant_item(
                    tx,
                    player_id,
                    &raw_sku,
                    ItemGrant::Stackable {
                        max_stack: u32::MAX,
                    },
                    qty,
                    now,
                )?;
                granted_items.push(NativeCouponGrantedItem {
                    shop_item_key: 0,
                    sys_item_id: 0,
                    granted_quantity: qty,
                    was_new: granted.quantity == i64::from(qty),
                    total_quantity: u32::try_from(granted.quantity.max(1)).unwrap_or(u32::MAX),
                });
            }
            for (shop_key, sys_item_id, qty) in spec_items {
                let sku_id = format!("kr-item-{shop_key}");
                sku(&sku_id)?;
                let existed = inventory::read_item(tx, player_id, &sku_id, now)?.is_some();
                let granted = inventory::grant_item(
                    tx,
                    player_id,
                    &sku_id,
                    ItemGrant::Stackable {
                        max_stack: u32::MAX,
                    },
                    qty.max(1),
                    now,
                )?;
                if sys_item_id == 600_001 && read_pets_db(tx, player_id)?.is_empty() {
                    upsert_pet_tx(tx, player_id, &default_pet_001(), now)?;
                }
                granted_items.push(NativeCouponGrantedItem {
                    shop_item_key: shop_key,
                    sys_item_id,
                    granted_quantity: qty.max(1),
                    was_new: !existed,
                    total_quantity: u32::try_from(granted.quantity.max(1)).unwrap_or(u32::MAX),
                });
            }

            let mut profile = Self::read_profile(tx, player_id)?;
            if lucci_delta > 0 {
                let idem = format!("coupon:{account_id}:{code}");
                let hash = request_hash(&json!({
                    "v": 1,
                    "op": "native_event_coupon",
                    "account_id": account_id,
                    "player_id": player_id,
                    "code": code,
                    "lucci_delta": lucci_delta,
                }));
                Self::insert_ledger(
                    tx,
                    player_id,
                    "admin_grant",
                    &idem,
                    &hash,
                    (0, lucci_delta),
                    None,
                    None,
                    now,
                )?;
                let lucci = profile
                    .lucci
                    .checked_add(lucci_delta)
                    .ok_or(Error::Exhausted)?;
                profile = Self::write_profile(tx, &PlayerProfile { lucci, ..profile })?;
            }

            Ok(NativeCouponOutcome::Redeemed(NativeCouponReceipt {
                profile,
                lucci_granted: u32::try_from(lucci_u64).unwrap_or(u32::MAX),
                items: granted_items,
            }))
        })
    }

    /// Sell back one permanent Lucci item (`C->S 529`), removing 1 unit from inventory
    /// (or consuming a single-shot `unlock_all` fallback once) and crediting `refund_lucci`.
    pub fn sell_native_lucci_item(
        &self,
        player_id: i64,
        item_key: u32,
        refund_lucci: u64,
        allow_unlock_all_once: bool,
        key: &str,
        now: i64,
    ) -> Result<NativeSellBackReceipt> {
        idempotency_key(key)?;
        if item_key == 0 || refund_lucci > ECONOMY_AMOUNT_MAX {
            return Err(Error::InvalidInput);
        }
        let refund = amount(refund_lucci)?;
        let sku_id = format!("kr-item-{item_key}");
        sku(&sku_id)?;

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let current_qty: Option<i64> = tx
                .query_row(
                    "SELECT quantity FROM player_inventory WHERE player_id=?1 AND sku_id=?2",
                    params![player_id, &sku_id],
                    |r| r.get(0),
                )
                .optional()?;

            let remaining_qty: u32 = match current_qty {
                Some(q) if q > 1 => {
                    tx.execute(
                        "UPDATE player_inventory SET quantity = quantity - 1, updated_at = ?3
                         WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &sku_id, now],
                    )?;
                    u32::try_from(q - 1).unwrap_or(u32::MAX)
                }
                Some(1) => {
                    tx.execute(
                        "DELETE FROM player_equipped WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &sku_id],
                    )?;
                    tx.execute(
                        "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &sku_id],
                    )?;
                    0
                }
                _ if allow_unlock_all_once => {
                    let once_key = format!("sell-unlock-once:{item_key}");
                    if Self::find_ledger(tx, player_id, "admin_grant", &once_key)?.is_some() {
                        return Err(Error::InsufficientQuantity);
                    }
                    let mut profile = Self::read_profile(tx, player_id)?;
                    if refund > 0 {
                        let hash = request_hash(&json!({
                            "v": 1,
                            "op": "native_sell_back_unlock_once",
                            "player_id": player_id,
                            "item_key": item_key,
                            "refund": refund,
                        }));
                        Self::insert_ledger(
                            tx,
                            player_id,
                            "admin_grant",
                            &once_key,
                            &hash,
                            (0, refund),
                            None,
                            Some(&sku_id),
                            now,
                        )?;
                        let lucci = profile.lucci.checked_add(refund).ok_or(Error::Exhausted)?;
                        profile = Self::write_profile(tx, &PlayerProfile { lucci, ..profile })?;
                    }
                    return Ok(NativeSellBackReceipt {
                        profile,
                        refund_lucci: u32::try_from(refund_lucci).unwrap_or(u32::MAX),
                        remaining_quantity: 0,
                    });
                }
                _ => return Err(Error::InsufficientQuantity),
            };

            let mut profile = Self::read_profile(tx, player_id)?;
            if refund > 0 {
                let hash = request_hash(&json!({
                    "v": 1,
                    "op": "native_sell_back",
                    "player_id": player_id,
                    "item_key": item_key,
                    "refund": refund,
                    "key": key,
                }));
                Self::insert_ledger(
                    tx,
                    player_id,
                    "admin_grant",
                    key,
                    &hash,
                    (0, refund),
                    None,
                    Some(&sku_id),
                    now,
                )?;
                let lucci = profile.lucci.checked_add(refund).ok_or(Error::Exhausted)?;
                profile = Self::write_profile(tx, &PlayerProfile { lucci, ..profile })?;
            }
            Ok(NativeSellBackReceipt {
                profile,
                refund_lucci: u32::try_from(refund_lucci).unwrap_or(u32::MAX),
                remaining_quantity: remaining_qty,
            })
        })
    }

    /// Load or initialize the player's Pet roster (`S->C 226` / `S->C 428`).
    pub fn get_or_init_player_pets(
        &self,
        player_id: i64,
        unlock_all: bool,
        now: i64,
    ) -> Result<Vec<PlayerPetRecord>> {
        Self::player_exists(&self.db, player_id)?;
        let existing = read_pets_db(&self.db, player_id)?;
        if !existing.is_empty() {
            return Ok(existing);
        }
        let owns_pet_001: bool = self.db.query_row(
            "SELECT EXISTS(
               SELECT 1 FROM player_inventory
               WHERE player_id = ?1
                 AND sku_id IN ('kr-item-1600281', 'kr-item-600001', 'collection.fx.Pet.Pet_001')
             )",
            [player_id],
            |r| r.get(0),
        )?;
        if !unlock_all && !owns_pet_001 {
            return Ok(Vec::new());
        }
        self.economy_tx(now, |tx| {
            let inside = read_pets_db(tx, player_id)?;
            if !inside.is_empty() {
                return Ok(inside);
            }
            let pet = default_pet_001();
            upsert_pet_tx(tx, player_id, &pet, now)?;
            Ok(vec![pet])
        })
    }

    /// Apply a MyPage Pet care action (`C->S 583` `mode = 1..=6`), consuming 1 material unit.
    #[allow(clippy::too_many_arguments)]
    pub fn apply_pet_care_583(
        &self,
        player_id: i64,
        pet_key: u32,
        material_shop_key: u32,
        material_sys_id: u32,
        mode: u32,
        unlock_all: bool,
        now: i64,
    ) -> Result<PetCareReceipt> {
        if !(1..=6).contains(&mode) {
            return Err(Error::InvalidInput);
        }
        let pet_type = if (600_001..=600_094).contains(&pet_key) {
            pet_key - 600_000
        } else if (1..=94).contains(&pet_key) {
            pet_key
        } else {
            1
        };
        let pet_sys_id = 600_000 + pet_type;
        let primary_mat_sku = if material_shop_key != 0 {
            format!("kr-item-{material_shop_key}")
        } else {
            format!("kr-sysitem-{material_sys_id}")
        };
        sku(&primary_mat_sku)?;

        let mut candidate_skus = vec![primary_mat_sku.clone()];
        let mut push_cand = |s: String| {
            if sku(&s).is_ok() && !candidate_skus.contains(&s) {
                candidate_skus.push(s);
            }
        };
        if material_sys_id != 0 {
            push_cand(format!("kr-sysitem-{material_sys_id}"));
            push_cand(format!("kr-item-{material_sys_id}"));
        }
        let alias_shop_keys: &[u32] = match (mode, material_sys_id) {
            (1, _) | (_, 610_001) => &[1_600_283, 1_443],
            (2, _) | (_, 610_002) => &[1_600_284, 1_501_523, 1_444],
            (3, _) | (_, 610_003) => &[1_600_285, 1_500_610, 1_441],
            (4, _) | (_, 610_004) => &[1_600_286, 1_500_611, 1_442],
            (5, _) | (_, 610_005) => &[1_600_287, 1_501_524],
            (6, _) | (_, 151_419) => &[1_600_382, 1_501_674, 5_100_071],
            _ => &[],
        };
        for &alias_key in alias_shop_keys {
            push_cand(format!("kr-item-{alias_key}"));
        }

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;

            // Consume 1 material charge across any owned SKU alias for this Pet Care material
            // (or materialize seeded stack - 1 when unlock_all is active).
            let mut matched_mat: Option<(String, i64)> = None;
            for cand in &candidate_skus {
                let qty_opt: Option<i64> = tx
                    .query_row(
                        "SELECT quantity FROM player_inventory WHERE player_id=?1 AND sku_id=?2",
                        params![player_id, cand],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(q) = qty_opt
                    && q >= 1
                {
                    matched_mat = Some((cand.clone(), q));
                    break;
                }
            }
            let mat_remaining: u32 = match matched_mat {
                Some((owned_sku, q)) if q > 1 => {
                    tx.execute(
                        "UPDATE player_inventory SET quantity = quantity - 1, updated_at = ?3
                         WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &owned_sku, now],
                    )?;
                    u32::try_from(q - 1).unwrap_or(u32::MAX)
                }
                Some((owned_sku, 1)) => {
                    tx.execute(
                        "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &owned_sku],
                    )?;
                    0
                }
                _ if unlock_all => {
                    let initial_seed: u32 = if material_sys_id == 610_001 { 9 } else { 1 };
                    let granted = inventory::grant_item(
                        tx,
                        player_id,
                        &primary_mat_sku,
                        ItemGrant::Stackable {
                            max_stack: u32::MAX,
                        },
                        initial_seed,
                        now,
                    )?;
                    u32::try_from(granted.quantity.max(0)).unwrap_or(0)
                }
                _ => return Err(Error::InsufficientQuantity),
            };

            let mut pets = read_pets_db(tx, player_id)?;
            let mut target = pets
                .iter()
                .find(|p| p.pet_type == pet_type)
                .cloned()
                .unwrap_or(PlayerPetRecord {
                    pet_type,
                    pet_sys_id,
                    ..default_pet_001()
                });

            match mode {
                1 => target.affection = target.affection.saturating_add(2).clamp(1, 10),
                2 => target.affection = target.affection.max(5),
                3 => target.upgrade_level = target.upgrade_level.max(1),
                4 => target.upgrade_level = target.upgrade_level.max(2),
                5 => target.upgrade_level = target.upgrade_level.max(3),
                6 => {
                    target.is_limitless_unsealed = true;
                    target.affection = 10;
                }
                _ => return Err(Error::InvalidInput),
            }
            target.equipped = true;

            tx.execute(
                "UPDATE player_pets SET equipped = 0, updated_at = ?2 WHERE player_id = ?1",
                params![player_id, now],
            )?;
            upsert_pet_tx(tx, player_id, &target, now)?;
            pets = read_pets_db(tx, player_id)?;
            Ok(PetCareReceipt {
                updated_pet: target,
                all_pets: pets,
                material_remaining_quantity: mat_remaining,
            })
        })
    }

    /// Unequip active Pet (`C->S 584`).
    pub fn unequip_player_pet_584(&self, player_id: i64, now: i64) -> Result<Vec<PlayerPetRecord>> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            tx.execute(
                "UPDATE player_pets SET equipped = 0, updated_at = ?2 WHERE player_id = ?1",
                params![player_id, now],
            )?;
            tx.execute(
                "DELETE FROM player_equipped
                 WHERE player_id = ?1
                   AND (slot = 'pet'
                        OR sku_id IN ('kr-item-1600281', 'kr-item-600001', 'collection.fx.Pet.Pet_001')
                        OR sku_id LIKE 'kr-sysitem-6000%')",
                [player_id],
            )?;
            read_pets_db(tx, player_id)
        })
    }

    /// Equip or clear PetBag (`C->S 223`).
    pub fn equip_pet_bag_223(
        &self,
        player_id: i64,
        bag_sub_type: u32,
        now: i64,
    ) -> Result<Option<PlayerPetRecord>> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let pets = read_pets_db(tx, player_id)?;
            let Some(mut active) = pets.iter().find(|p| p.equipped).or(pets.first()).cloned()
            else {
                return Ok(None);
            };
            active.pet_bag_id = if bag_sub_type == 0 {
                0xFFFF_FFFF
            } else {
                bag_sub_type
            };
            upsert_pet_tx(tx, player_id, &active, now)?;
            Ok(Some(active))
        })
    }

    /// Read extended profile (`self_intro`, `show_self_intro`, `title_w1/w2`, `couple_intro`).
    pub fn get_profile_ext(&self, player_id: i64) -> Result<PlayerProfileExt> {
        Self::player_exists(&self.db, player_id)?;
        read_profile_ext_db(&self.db, player_id)
    }

    /// Persist selected MyPage Title (`C->S 593`).
    pub fn set_player_title_593(
        &self,
        player_id: i64,
        title_w1: u32,
        title_w2: u32,
        now: i64,
    ) -> Result<PlayerProfileExt> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            tx.execute(
                "INSERT INTO player_profile_ext(player_id, title_w1, title_w2, updated_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(player_id) DO UPDATE SET
                   title_w1 = excluded.title_w1,
                   title_w2 = excluded.title_w2,
                   updated_at = excluded.updated_at",
                params![player_id, i64::from(title_w1), i64::from(title_w2), now],
            )?;
            read_profile_ext_db(tx, player_id)
        })
    }

    /// Persist `C->S 68` (`PModifyUserInfo`) profile fields and optional in-game password change.
    pub fn modify_user_info_68(
        &self,
        player_id: i64,
        update: &ModifyUserInfoUpdate,
        now: i64,
    ) -> Result<PlayerProfileExt> {
        use kr_wire::kr00967::text949x::clamp_949x_box_bytes;
        let self_intro = clamp_949x_box_bytes(&update.self_intro, 172, 3, 120);
        let couple_intro = clamp_949x_box_bytes(&update.couple_intro, 160, 2, 80);
        let email: String = update.email.chars().take(128).collect();
        let show_self_intro = i64::from(u8::from(update.show_self_intro != 0));
        let open_real_name = i64::from(u8::from(update.open_real_name != 0));

        // Compute Argon2id outside the write transaction when a valid 6..=8 ASCII password is supplied.
        let new_phc = if update.is_pwd_changed && !update.new_password.is_empty() {
            let salt = self.random::<16>()?;
            Some(crate::accounts::password_hash_ingame_6_to_8(
                &update.new_password,
                &salt,
            )?)
        } else {
            None
        };

        self.economy_tx(now, |tx| {
            let account_id = Self::active_player(tx, player_id, now)?;
            tx.execute(
                "INSERT INTO player_profile_ext(
                   player_id, self_intro, show_self_intro, open_real_name, email, couple_intro, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(player_id) DO UPDATE SET
                   self_intro = excluded.self_intro,
                   show_self_intro = excluded.show_self_intro,
                   open_real_name = excluded.open_real_name,
                   email = excluded.email,
                   couple_intro = excluded.couple_intro,
                   updated_at = excluded.updated_at",
                params![
                    player_id,
                    self_intro,
                    show_self_intro,
                    open_real_name,
                    &email,
                    couple_intro,
                    now,
                ],
            )?;

            if let Some(phc) = new_phc {
                tx.execute(
                    "UPDATE accounts
                     SET password_phc = ?1,
                         credential_version = credential_version + 1
                     WHERE id = ?2",
                    params![phc, account_id],
                )?;
                let new_ver: i64 = tx.query_row(
                    "SELECT credential_version FROM accounts WHERE id = ?1",
                    [account_id],
                    |r| r.get(0),
                )?;
                tx.execute(
                    "UPDATE sessions
                     SET credential_version = ?1
                     WHERE account_id = ?2 AND revoked_at IS NULL",
                    params![new_ver, account_id],
                )?;
            }

            read_profile_ext_db(tx, player_id)
        })
    }

    /// Top server leaderboard entries for `CRankDlg` (`C->S 215 -> S->C 583`).
    pub fn leaderboard_top_583(&self, _rank_type: u32, limit: usize) -> Result<Vec<(String, u16)>> {
        let bounded = limit.clamp(1, 50) as i64;
        let mut stmt = self.db.prepare(
            "SELECT p.display_name,
                    coalesce((SELECT sum(mp.outcome='win') FROM match_players mp WHERE mp.player_id = p.id), 0) AS wins,
                    coalesce(pr.level, 1) AS lvl,
                    coalesce(pr.exp, 0) AS xp
             FROM players p
             JOIN accounts a ON a.id = p.account_id
             LEFT JOIN player_profiles pr ON pr.player_id = p.id
             WHERE a.disabled = 0
               AND a.login NOT GLOB '~deleted_*'
               AND NOT EXISTS (SELECT 1 FROM guest_accounts g WHERE g.account_id = a.id)
             ORDER BY wins DESC, lvl DESC, xp DESC, p.id ASC
             LIMIT ?1",
        )?;
        let rows = stmt.query_map([bounded], |r| {
            let name: String = r.get(0)?;
            let wins: i64 = r.get(1)?;
            let lvl: i64 = r.get(2)?;
            let score = if wins > 0 {
                u16::try_from(wins).unwrap_or(u16::MAX)
            } else {
                u16::try_from(lvl.max(1)).unwrap_or(u16::MAX)
            };
            Ok((name, score))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{TEST_SERIAL, tests::fresh};
    use crate::f4_extended_policy::GiftCouponPolicy;

    const INIT_PW: &[u8] = b"test-only-password-one";

    fn test_admin() -> Admin<'static> {
        Admin {
            actor: "wave2a-test",
            reason: "deep f4 test",
        }
    }

    fn register_peer(store: &mut Store, login: &str, display: &str) -> Player {
        store
            .create_account(&test_admin(), login, display, b"peer-initial-password", 100)
            .unwrap()
    }

    #[test]
    fn wave2a_cart_gift_coupon_and_sell_back_preserve_ledger_invariants() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let (temp, mut store, sender) = fresh();
        let recipient = register_peer(&mut store, "cookieb", "CookieB");
        store
            .admin_grant_lucci(&test_admin(), sender.player_id, 60_000, "seed-sender", 110)
            .unwrap();

        // 1. Multi-item Cart Buy (535): atomic commit + idempotent replay
        let lines = vec![
            NativeCartLine {
                item_key: 1_500_001,
                bundle_quantity: 1,
                lucci_cost: 5_000,
            },
            NativeCartLine {
                item_key: 1_500_002,
                bundle_quantity: 3,
                lucci_cost: 7_500,
            },
        ];
        let cart = store
            .purchase_native_lucci_cart(sender.player_id, &lines, "cart-535-1", 120)
            .unwrap();
        assert_eq!(cart.profile.lucci, 47_500);
        assert_eq!(cart.items.len(), 2);
        assert!(cart.items[0].was_new && cart.items[1].was_new);

        let replay = store
            .purchase_native_lucci_cart(sender.player_id, &lines, "cart-535-1", 121)
            .unwrap();
        assert_eq!(replay.profile.lucci, 47_500);

        // Insufficient funds leaves SQLite untouched
        assert_eq!(
            store.purchase_native_lucci_cart(
                sender.player_id,
                &[NativeCartLine {
                    item_key: 1_500_003,
                    bundle_quantity: 1,
                    lucci_cost: 999_999,
                }],
                "cart-535-over",
                122,
            ),
            Err(Error::InsufficientFunds)
        );

        // 2. Direct Gift (524): deducts sender, grants into recipient's inventory + player_gifts
        let gift_outcome = store
            .send_native_shop_gift(
                sender.player_id,
                "CookieB",
                1_500_010,
                1,
                4_000,
                b"Qua tang ban!",
                "gift-524-1",
                130,
            )
            .unwrap();
        let NativeGiftOutcome::Sent(gift) = gift_outcome else {
            panic!("expected Sent gift outcome, got {gift_outcome:?}");
        };
        assert_eq!(gift.recipient_player_id, recipient.player_id);
        assert_eq!(gift.sender_profile.lucci, 43_500);
        assert_eq!(gift.unread_gift_count, 1);
        let recip_inv = store.list_inventory(recipient.player_id, 131).unwrap();
        assert!(recip_inv.iter().any(|it| it.sku_id == "kr-item-1500010"));

        // 3. Event Coupon (527): built-in BOOMWELCOME + N7BOOM2026 + single-use check
        let policy = GiftCouponPolicy::default();
        let NativeCouponOutcome::Redeemed(welcome) = store
            .redeem_native_event_coupon(sender.player_id, "boomwelcome", &policy, 140)
            .unwrap()
        else {
            panic!("expected BOOMWELCOME redemption");
        };
        assert_eq!(welcome.lucci_granted, 50_000);
        assert_eq!(welcome.profile.lucci, 93_500);
        assert_eq!(welcome.items.len(), 2);
        assert_eq!(
            store
                .redeem_native_event_coupon(sender.player_id, "BOOMWELCOME", &policy, 141)
                .unwrap(),
            NativeCouponOutcome::AlreadyUsed
        );
        let NativeCouponOutcome::Redeemed(n7) = store
            .redeem_native_event_coupon(sender.player_id, "N7BOOM2026", &policy, 142)
            .unwrap()
        else {
            panic!("expected N7BOOM2026 redemption");
        };
        assert_eq!(n7.lucci_granted, 77_000);
        assert_eq!(n7.profile.lucci, 170_500);
        assert_eq!(
            store
                .redeem_native_event_coupon(sender.player_id, "NOTACOUPON", &policy, 143)
                .unwrap(),
            NativeCouponOutcome::InvalidCode
        );

        // 4. Sell-Back (529): removes kr-item-1500001 and credits 2_500 Lucci
        let sell = store
            .sell_native_lucci_item(sender.player_id, 1_500_001, 2_500, false, "sell-529-1", 150)
            .unwrap();
        assert_eq!(sell.refund_lucci, 2_500);
        assert_eq!(sell.remaining_quantity, 0);
        assert_eq!(sell.profile.lucci, 173_000);

        // Re-opening via Store::open runs full schema + ledger balance invariant validation!
        drop(store);
        let _reopened = temp.store();
    }

    #[test]
    fn wave2a_pet_care_title_self_intro_password_change_and_ranking_work() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let (temp, mut store, alice) = fresh();
        let _bob = register_peer(&mut store, "bobplayer", "BobRank");

        // Pet init + Feed (mode=1) + Limitless Unseal (mode=6) + Bag (223) + Unequip (584)
        let pets = store
            .get_or_init_player_pets(alice.player_id, true, 200)
            .unwrap();
        assert_eq!(pets.len(), 1);
        assert_eq!(pets[0].affection, 5);
        assert!(!pets[0].is_limitless_unsealed);

        let fed = store
            .apply_pet_care_583(alice.player_id, 600_001, 0, 610_001, 1, true, 201)
            .unwrap();
        assert_eq!(fed.updated_pet.affection, 7);
        assert_eq!(fed.material_remaining_quantity, 9);

        let limitless = store
            .apply_pet_care_583(alice.player_id, 600_001, 0, 151_419, 6, true, 202)
            .unwrap();
        assert!(limitless.updated_pet.is_limitless_unsealed);
        assert_eq!(limitless.updated_pet.affection, 10);

        let bagged = store
            .equip_pet_bag_223(alice.player_id, 2, 203)
            .unwrap()
            .unwrap();
        assert_eq!(bagged.pet_bag_id, 2);

        let unequipped = store.unequip_player_pet_584(alice.player_id, 204).unwrap();
        assert!(!unequipped[0].equipped);

        // Progression-mode (unlock_all=false) coupon-granted Pet Feed (kr-item-1600283)
        // and Limitless Unseal (kr-item-1600382) consume cleanly even when C->S 583
        // arrives with sys_item_id (610_001 / 151_419) or an alternate fxstock shop key.
        let policy = GiftCouponPolicy::default();
        store
            .redeem_native_event_coupon(_bob.player_id, "N7BOOM2026", &policy, 205)
            .unwrap();
        store
            .redeem_native_event_coupon(_bob.player_id, "BOOMVIP", &policy, 206)
            .unwrap();
        let bob_fed = store
            .apply_pet_care_583(_bob.player_id, 600_001, 0, 610_001, 1, false, 207)
            .unwrap();
        assert_eq!(bob_fed.updated_pet.affection, 7);
        assert_eq!(bob_fed.material_remaining_quantity, 9);
        let bob_unsealed = store
            .apply_pet_care_583(_bob.player_id, 600_001, 5_100_071, 151_419, 6, false, 208)
            .unwrap();
        assert!(bob_unsealed.updated_pet.is_limitless_unsealed);
        assert_eq!(bob_unsealed.material_remaining_quantity, 0);

        // CAvatarEquip Slot 3 (`kr-slot-3`) unequip & re-equip syncs `player_pets.equipped`!
        assert!(store.unequip_slot(_bob.player_id, "kr-slot-3", 209).unwrap());
        assert!(
            !store
                .get_or_init_player_pets(_bob.player_id, false, 209)
                .unwrap()[0]
                .equipped
        );
        store
            .equip_native_item(_bob.player_id, "kr-item-1600281", "kr-slot-3", 210)
            .unwrap();
        assert!(
            store
                .get_or_init_player_pets(_bob.player_id, false, 210)
                .unwrap()[0]
                .equipped
        );

        // Title (593) + Self-Intro & In-Game 6..=8 char Password Change (68)
        let titled = store
            .set_player_title_593(alice.player_id, 3, 7, 210)
            .unwrap();
        assert_eq!((titled.title_w1, titled.title_w2), (3, 7));

        // Open a session first, change password in-game to "NewPass7", verify live session stays valid
        // AND subsequent login succeeds with "NewPass7"!
        let sess = store.login("alice", INIT_PW, 60, 211).unwrap();
        let ext = store
            .modify_user_info_68(
                alice.player_id,
                &ModifyUserInfoUpdate {
                    self_intro: b"Xin chao Boom VN!".to_vec(),
                    show_self_intro: 1,
                    open_real_name: 1,
                    email: "alice@example.com".into(),
                    couple_intro: b"Couple <3".to_vec(),
                    is_pwd_changed: true,
                    new_password: b"NewPass7".to_vec(),
                },
                212,
            )
            .unwrap();
        assert_eq!(ext.self_intro, b"Xin chao Boom VN!");
        assert_eq!(ext.show_self_intro, 1);
        assert_eq!(ext.title_w1, 3);
        store.authorize(&sess.token, alice.player_id, 213).unwrap();
        store.logout(&sess.token, alice.player_id, 214).unwrap();
        assert!(matches!(
            store.login("alice", INIT_PW, 60, 215),
            Err(Error::InvalidCredentials)
        ));
        let relogin = store.login("alice", b"NewPass7", 60, 216).unwrap();
        assert_eq!(relogin.player.player_id, alice.player_id);

        // Leaderboard (215 -> 583)
        let board = store.leaderboard_top_583(0, 10).unwrap();
        assert!(board.len() >= 2);

        drop(store);
        let _reopened = temp.store();
    }
}
