//! Wave 2A (`p501a`) Deep F4 Shop, Gift, Coupon, Sell-Back, Pet Care, Title,
//! Self-Intro / In-Game Password Change, and Leaderboard SQLite operations.
use super::*;
use serde_json::json;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCartLine {
    pub rental_days: u16,
    pub item_key: u32,
    pub bundle_quantity: u32,
    pub lucci_cost: u64,
    pub cash_cost: u64,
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
    pub cash_balance: u64,
    pub items: Vec<NativeCartGrantedItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeGiftReceipt {
    pub sender_profile: PlayerProfile,
    pub sender_cash_balance: u64,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherRewardItem {
    pub sku_id: String,
    #[serde(default)]
    pub shop_item_key: u32,
    #[serde(default)]
    pub sys_item_id: u32,
    pub quantity: u32,
    #[serde(default)]
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoucherSummary {
    pub coupon_code: String,
    pub builtin: bool,
    pub lucci_reward: u64,
    pub cash_reward: u64,
    pub items: Vec<VoucherRewardItem>,
    pub max_uses: u64,
    pub used_count: u64,
    pub enabled: bool,
    pub note: String,
    pub created_by: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateCustomVoucherParams {
    pub coupon_code: String,
    pub lucci_reward: u64,
    pub cash_reward: u64,
    pub items: Vec<VoucherRewardItem>,
    pub max_uses: u64,
    pub enabled: bool,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopItemOverrideRecord {
    pub item_key: u32,
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub enabled: bool,
    pub note: String,
    pub updated_by: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpsertShopItemOverrideParams {
    pub item_key: u32,
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub enabled: bool,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShopSaleCampaignRecord {
    pub id: i64,
    pub name: String,
    pub discount_percent: u8,
    pub target_scope: String,
    pub item_keys: Vec<u32>,
    pub start_utc: i64,
    pub end_utc: i64,
    pub enabled: bool,
    pub created_by: String,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateShopSaleCampaignParams {
    pub name: String,
    pub discount_percent: u8,
    pub target_scope: String,
    pub item_keys: Vec<u32>,
    pub start_utc: i64,
    pub end_utc: i64,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TlShopFlashItemRecord {
    pub tl_item_key: u32,
    pub sys_item_id: u32,
    pub title: String,
    pub desc_text: String,
    pub qty: u32,
    pub duration_days: u32,
    pub grade: u8,
    pub currency: u8,
    pub orig_price: u32,
    pub sale_price: u32,
    pub badge_text: String,
    pub is_hot: bool,
    pub start_utc: i64,
    pub end_utc: i64,
    pub enabled: bool,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpsertTlShopFlashItemParams {
    pub tl_item_key: Option<u32>,
    pub sys_item_id: u32,
    pub title: String,
    pub desc_text: String,
    pub qty: u32,
    pub duration_days: u32,
    pub grade: u8,
    pub currency: u8,
    pub orig_price: u32,
    pub sale_price: u32,
    pub badge_text: String,
    pub is_hot: bool,
    pub start_utc: i64,
    pub end_utc: i64,
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCouponGrantedItem {
    pub sku_id: String,
    pub shop_item_key: u32,
    pub sys_item_id: u32,
    pub granted_quantity: u32,
    pub was_new: bool,
    pub total_quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCouponReceipt {
    pub profile: PlayerProfile,
    pub cash_balance: u64,
    pub lucci_granted: u32,
    pub cash_granted: u32,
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
pub struct GachaponSpinReceipt {
    pub replayed: bool,
    pub consumed_sku: String,
    pub consumed_remaining_qty: u32,
    pub reward_sku: String,
    pub reward_qty: u32,
    pub fallback_lucci_credited: i64,
    pub profile: PlayerProfile,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6ConsumeSpec {
    pub candidate_skus: Vec<String>,
    pub quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6GrantSpec {
    pub sku_id: String,
    pub grant: ItemGrant,
    pub quantity: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6ExchangeReceipt {
    pub replayed: bool,
    pub consumed_skus: Vec<(String, u32)>,
    pub profile: PlayerProfile,
}

/// Curated daily missions (`(mission_id, csysstr key_suffix, initial_progress, goal, reward_coins)`).
pub const F6_DAILY_MISSION_SPECS: &[(u32, &str, u32, u32, u32)] = &[
    (1, "Login", 1, 1, 20),
    (2, "NormalPlay", 0, 1, 30),
    (3, "NormalWin", 0, 1, 40),
    (4, "ShopPurchase", 0, 1, 25),
    (5, "FishingMinnow", 0, 1, 35),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6DailyMissionRow {
    pub mission_id: u32,
    pub mission_key: String,
    pub progress: u32,
    pub goal: u32,
    pub reward_coins: u32,
    pub rewarded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6DailySnapshot {
    pub day_key: i64,
    pub dm_coins: u32,
    pub total_checkin_days: u32,
    pub missions: Vec<F6DailyMissionRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6DailyClaimReceipt {
    pub newly_claimed: bool,
    pub dm_coins: u32,
    pub lucci_bonus: i64,
    pub profile: PlayerProfile,
    pub mission: F6DailyMissionRow,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6DailyShopBuyReceipt {
    pub replayed: bool,
    pub dm_coins: u32,
    pub profile: PlayerProfile,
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

const BUILTIN_COUPON_CODES: [&str; 3] = ["BOOMWELCOME", "BOOMVIP", "N7BOOM2026"];

pub fn normalize_voucher_code(raw: &str) -> Option<String> {
    normalize_coupon_code(raw)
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

pub(crate) const STANDARD_BAG_PAGES: u16 = 20;
use kr_wire::kr00967::f4_shop_mypage::{
    MAX_BAG_PAGES, MAX_EXT_SLOTS, bag_page_increment, ext_slot_increment,
};

// The ledger stores stock keys, not SysItem IDs. Include sale and gift aliases
// from 00967 so an earlier purchase remains effective after a sale ends.
pub(crate) fn bag_pages_for_key(key: u32) -> u16 {
    bag_page_increment(match key {
        1211 | 1_501_511 | 1_501_783 | 1_600_017 | 1_600_519 | 1_601_416 | 1_601_820
        | 1_601_823 => 10_016,
        1_700_008 => 153_448,
        1_601_690 | 1_601_821 | 1_601_824 | 1_601_844 | 1_601_846 | 1_700_026 => 152_703,
        1_601_684 | 1_601_822 | 1_601_825 | 1_601_845 | 1_601_847 => 152_689,
        _ => return 0,
    })
}

// `10_006` (확장 슬롯 / Ô mở rộng, Item/ItemBag) unlocks the 4 corner 2x2 equip clusters
// (`sub_13E5020`, `0..=4`). Exclude coupon dummy `1_601_415` (사용못함).
pub(crate) fn ext_slots_for_key(key: u32) -> u8 {
    ext_slot_increment(match key {
        80_224 | 1_600_280 => 10_006,
        _ => return 0,
    })
}

fn read_bag_pages(db: &Connection, player: i64, now: i64) -> Result<u16> {
    let mut query=db.prepare("SELECT sku_id,quantity FROM player_inventory WHERE player_id=?1 AND (expires_at IS NULL OR expires_at>?2)")?;
    let mut rows = query.query(params![player, now])?;
    let mut pages = STANDARD_BAG_PAGES;
    while let Some(row) = rows.next()? {
        let sku: String = row.get(0)?;
        if let Some(key) = sku.strip_prefix("kr-item-").and_then(|s| s.parse().ok()) {
            let qty = u16::try_from(row.get::<_, u32>(1)?).unwrap_or(u16::MAX);
            pages = pages.saturating_add(bag_pages_for_key(key).saturating_mul(qty));
        }
    }
    Ok(pages.min(MAX_BAG_PAGES))
}

fn read_ext_slots(db: &Connection, player: i64, now: i64) -> Result<u8> {
    let mut query=db.prepare("SELECT sku_id,quantity FROM player_inventory WHERE player_id=?1 AND (expires_at IS NULL OR expires_at>?2)")?;
    let mut rows = query.query(params![player, now])?;
    let mut slots = 0u8;
    while let Some(row) = rows.next()? {
        let sku: String = row.get(0)?;
        if let Some(key) = sku.strip_prefix("kr-item-").and_then(|s| s.parse().ok()) {
            let qty = u8::try_from(row.get::<_, u32>(1)?).unwrap_or(u8::MAX);
            slots = slots.saturating_add(ext_slots_for_key(key).saturating_mul(qty));
        }
    }
    Ok(slots.min(MAX_EXT_SLOTS))
}

// Preserve existing non-expiring grants from older builds. Never charge for
// a rental on top of a legacy permanent/stackable copy of the same SKU.
fn grant_native_stock(
    tx: &rusqlite::Transaction<'_>,
    player: i64,
    sku: &str,
    quantity: u32,
    days: u16,
    now: i64,
) -> Result<InventoryItem> {
    let grant = if days == 0 {
        ItemGrant::Stackable {
            max_stack: u32::MAX,
        }
    } else {
        if quantity != 1 {
            return Err(Error::InvalidInput);
        }
        // Repurchasing after expiry must not re-equip an old outfit.
        tx.execute(
            "DELETE FROM player_equipped WHERE player_id=?1 AND sku_id=?2 AND EXISTS
          (SELECT 1 FROM player_inventory WHERE player_id=?1 AND sku_id=?2 AND expires_at<=?3)",
            params![player, sku, now],
        )?;
        ItemGrant::Timed {
            duration_seconds: u64::from(days) * 86_400,
        }
    };
    inventory::grant_item(tx, player, sku, grant, quantity, now)
}

fn check_bag_grant(db: &Connection, player: i64, key: u32, qty: u32, now: i64) -> Result<()> {
    let delta = bag_pages_for_key(key);
    if delta != 0
        && u32::from(delta).saturating_mul(qty)
            > u32::from(MAX_BAG_PAGES - read_bag_pages(db, player, now)?)
    {
        return Err(Error::InvalidInput);
    }
    let ext_delta = ext_slots_for_key(key);
    if ext_delta != 0
        && u32::from(ext_delta).saturating_mul(qty)
            > u32::from(MAX_EXT_SLOTS - read_ext_slots(db, player, now)?)
    {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

impl Store {
    pub(crate) fn native_bag_pages(&self, player: i64, now: i64) -> Result<u16> {
        read_bag_pages(&self.db, player, now)
    }
    pub(crate) fn native_ext_slots(&self, player: i64, now: i64) -> Result<u8> {
        read_ext_slots(&self.db, player, now)
    }
    /// Atomic single/multi-item cart purchase (`C->S 506`, `535`, `749`). Validates
    /// total Lucci and Cash (`XU`), grants all items in one SQLite transaction, and
    /// records `shop_purchase` ledger rows.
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
        let mut total_cash_u64 = 0u64;
        for line in lines {
            if line.item_key == 0
                || line.lucci_cost > ECONOMY_AMOUNT_MAX
                || line.cash_cost > ECONOMY_AMOUNT_MAX
            {
                return Err(Error::InvalidInput);
            }
            total_lucci_u64 = total_lucci_u64
                .checked_add(line.lucci_cost)
                .ok_or(Error::InvalidInput)?;
            total_cash_u64 = total_cash_u64
                .checked_add(line.cash_cost)
                .ok_or(Error::InvalidInput)?;
        }
        if total_lucci_u64 > ECONOMY_AMOUNT_MAX || total_cash_u64 > ECONOMY_AMOUNT_MAX {
            return Err(Error::InvalidInput);
        }
        let total_cost = amount(total_lucci_u64)?;
        let _total_cash_cost = amount(total_cash_u64)?;

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let profile = Self::read_profile(tx, player_id)?;
            let current_cash = Self::read_cash(tx, player_id)?;

            let line_hash = |idx: usize, line: &NativeCartLine| {
                let mut request = json!({
                    "v": 2,
                    "op": "native_shop_cart_line",
                    "player_id": player_id,
                    "total_lines": lines.len(),
                    "idx": idx,
                    "item_key": line.item_key,
                    "qty": line.bundle_quantity.max(1),
                    "lucci_cost": line.lucci_cost,
                    "cash_cost": line.cash_cost,
                });
                if line.rental_days != 0 {
                    request["rental_days"] = json!(line.rental_days);
                }
                request_hash(&request)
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
                    cash_balance: current_cash,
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
            if current_cash < total_cash_u64 {
                return Err(Error::InsufficientFunds);
            }
            let mut running_cash = current_cash;

            let mut granted_items = Vec::with_capacity(lines.len());
            for (idx, line) in lines.iter().enumerate() {
                let sku_id = format!("kr-item-{}", line.item_key);
                sku(&sku_id)?;
                let existed =
                    inventory::read_item(tx, player_id, &sku_id, now)?.is_some_and(|i| i.active);
                let qty = line.bundle_quantity.max(1);
                check_bag_grant(tx, player_id, line.item_key, qty, now)?;
                let granted =
                    grant_native_stock(tx, player_id, &sku_id, qty, line.rental_days, now)?;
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
                if line.cash_cost > 0 {
                    running_cash = running_cash
                        .checked_sub(line.cash_cost)
                        .ok_or(Error::InsufficientFunds)?;
                    let line_cash_delta = -amount(line.cash_cost)?;
                    let cash_key = bounded_cash_key(&format!("cash_buy:{player_id}:{key}:{idx}"));
                    let detail = json!({
                        "sku_id": sku_id,
                        "item_key": line.item_key,
                        "qty": qty,
                    })
                    .to_string();
                    Self::insert_cash_ledger(
                        tx,
                        player_id,
                        "shop_purchase",
                        line_cash_delta,
                        running_cash,
                        &cash_key,
                        &detail,
                        now,
                    )?;
                }
                granted_items.push(NativeCartGrantedItem {
                    item_key: line.item_key,
                    was_new: !existed,
                    total_quantity: u32::try_from(granted.quantity.max(1)).unwrap_or(u32::MAX),
                });
            }

            if total_cash_u64 > 0 {
                Self::write_cash(tx, player_id, running_cash, now)?;
            }
            let updated_profile = Self::write_profile(tx, &PlayerProfile { lucci, ..profile })?;
            Ok(NativeCartPurchaseReceipt {
                profile: updated_profile,
                cash_balance: running_cash,
                items: granted_items,
            })
        })
    }

    /// Direct Shop gift (`C->S 524`): debits sender Lucci and/or Cash (`XU`), grants
    /// item into recipient's SQLite inventory (online or offline), and records an unread `player_gifts` row.
    #[allow(clippy::too_many_arguments)]
    pub fn send_native_shop_gift(
        &self,
        sender_player_id: i64,
        recipient_name: &str,
        item_key: u32,
        bundle_quantity: u32,
        rental_days: u16,
        lucci_cost: u64,
        cash_cost: u64,
        memo: &[u8],
        key: &str,
        now: i64,
    ) -> Result<NativeGiftOutcome> {
        idempotency_key(key)?;
        if item_key == 0 || lucci_cost > ECONOMY_AMOUNT_MAX || cash_cost > ECONOMY_AMOUNT_MAX {
            return Err(Error::InvalidInput);
        }
        let trimmed = recipient_name.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Ok(NativeGiftOutcome::RecipientNotFound);
        }
        let cost = amount(lucci_cost)?;
        let _cash_cost_i64 = amount(cash_cost)?;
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
            let current_cash = Self::read_cash(tx, sender_player_id)?;
            let next_cash = current_cash
                .checked_sub(cash_cost)
                .ok_or(Error::InsufficientFunds)?;

            let qty = bundle_quantity.max(1);
            check_bag_grant(tx,recipient_player_id,item_key,qty,now)?;
            let granted = grant_native_stock(tx,recipient_player_id,&sku_id,qty,rental_days,now)?;
            let hash = request_hash(&json!({
                "v": 2,
                "op": "native_shop_gift",
                "sender": sender_player_id,
                "recipient": recipient_player_id,
                "item_key": item_key,
                "qty": qty,
                "lucci_cost": lucci_cost,
                "cash_cost": cash_cost,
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
            if cash_cost > 0 {
                let cash_key = bounded_cash_key(&format!("cash_gift:{sender_player_id}:{key}"));
                let detail = json!({
                    "recipient_player_id": recipient_player_id,
                    "sku_id": sku_id,
                    "item_key": item_key,
                    "qty": qty,
                })
                .to_string();
                Self::insert_cash_ledger(
                    tx,
                    sender_player_id,
                    "shop_gift",
                    -amount(cash_cost)?,
                    next_cash,
                    &cash_key,
                    &detail,
                    now,
                )?;
                Self::write_cash(tx, sender_player_id, next_cash, now)?;
            }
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
                sender_cash_balance: next_cash,
                recipient_player_id,
                recipient_display_name,
                item_key,
                recipient_total_quantity: u32::try_from(granted.quantity.max(1))
                    .unwrap_or(u32::MAX),
                unread_gift_count: u32::try_from(unread_count.max(1)).unwrap_or(u32::MAX),
            }))
        })
    }

    /// List built-in and operator-created custom Event Coupons (`custom_vouchers`).
    pub fn list_vouchers(&self) -> Result<Vec<VoucherSummary>> {
        let mut out = Vec::new();
        for &code in &BUILTIN_COUPON_CODES {
            let Some(spec) = builtin_coupon_spec(code) else {
                continue;
            };
            let used: i64 = self.db.query_row(
                "SELECT count(*) FROM player_coupon_redemptions WHERE coupon_code = ?1",
                [code],
                |r| r.get(0),
            )?;
            let items = spec
                .items
                .iter()
                .map(|&(shop_key, sys_id, qty)| VoucherRewardItem {
                    sku_id: format!("kr-item-{shop_key}"),
                    shop_item_key: shop_key,
                    sys_item_id: sys_id,
                    quantity: qty,
                    label: String::new(),
                })
                .collect();
            out.push(VoucherSummary {
                coupon_code: code.to_owned(),
                builtin: true,
                lucci_reward: spec.lucci,
                cash_reward: 0,
                items,
                max_uses: 0,
                used_count: u64::try_from(used.max(0)).unwrap_or(0),
                enabled: true,
                note: "Mã mặc định hệ thống (1 lần / tài khoản)".to_owned(),
                created_by: "system".to_owned(),
                created_at: 0,
            });
        }

        let mut stmt = self.db.prepare(
            "SELECT coupon_code, lucci_reward, cash_reward, items_json, max_uses,
                    used_count, enabled, note, created_by, created_at
             FROM custom_vouchers
             ORDER BY created_at DESC, coupon_code ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            let items_raw: String = r.get(3)?;
            let items: Vec<VoucherRewardItem> =
                serde_json::from_str(&items_raw).unwrap_or_default();
            Ok(VoucherSummary {
                coupon_code: r.get(0)?,
                builtin: false,
                lucci_reward: u64::try_from(r.get::<_, i64>(1)?.max(0)).unwrap_or(0),
                cash_reward: u64::try_from(r.get::<_, i64>(2)?.max(0)).unwrap_or(0),
                items,
                max_uses: u64::try_from(r.get::<_, i64>(4)?.max(0)).unwrap_or(0),
                used_count: u64::try_from(r.get::<_, i64>(5)?.max(0)).unwrap_or(0),
                enabled: r.get::<_, i64>(6)? != 0,
                note: r.get(7)?,
                created_by: r.get(8)?,
                created_at: r.get(9)?,
            })
        })?;
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn create_custom_voucher(
        &mut self,
        admin: &Admin<'_>,
        params: &CreateCustomVoucherParams,
        now: impl Into<Option<i64>>,
    ) -> Result<VoucherSummary> {
        admin.validate()?;
        let code = normalize_coupon_code(&params.coupon_code).ok_or(Error::InvalidInput)?;
        if builtin_coupon_spec(&code).is_some() {
            return Err(Error::Conflict);
        }
        if params.lucci_reward > ECONOMY_AMOUNT_MAX
            || params.cash_reward > ECONOMY_AMOUNT_MAX
            || params.max_uses > ECONOMY_AMOUNT_MAX
            || params.items.len() > 32
            || params.note.len() > 256
            || params.note.chars().any(char::is_control)
        {
            return Err(Error::InvalidInput);
        }
        if params.lucci_reward == 0 && params.cash_reward == 0 && params.items.is_empty() {
            return Err(Error::InvalidInput);
        }
        for item in &params.items {
            sku(&item.sku_id)?;
            if item.quantity == 0 || item.quantity > 100_000 || item.label.len() > 128 {
                return Err(Error::InvalidInput);
            }
        }
        let lucci_i64 = amount(params.lucci_reward)?;
        let cash_i64 = amount(params.cash_reward)?;
        let max_uses_i64 = amount(params.max_uses)?;
        let items_json = serde_json::to_string(&params.items).map_err(|_| Error::InvalidInput)?;
        let request = hex(&self.random::<32>()?);
        let mut created_ts = 0i64;
        self.at_admin(now, |tx, now| {
            created_ts = now;
            tx.execute(
                "INSERT INTO custom_vouchers(
                   coupon_code, lucci_reward, cash_reward, items_json, max_uses,
                   used_count, enabled, note, created_by, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9)",
                params![
                    &code,
                    lucci_i64,
                    cash_i64,
                    &items_json,
                    max_uses_i64,
                    i64::from(u8::from(params.enabled)),
                    params.note.trim(),
                    admin.actor,
                    now,
                ],
            )?;
            let details = json!({
                "coupon_code": code,
                "lucci_reward": params.lucci_reward,
                "cash_reward": params.cash_reward,
                "items_count": params.items.len(),
                "max_uses": params.max_uses,
                "enabled": params.enabled,
            })
            .to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'voucher_create',?3,?4,?5,'voucher',?6)",
                params![request, admin.actor, admin.reason, now, details, &code],
            )?;
            Ok(())
        })?;
        Ok(VoucherSummary {
            coupon_code: code,
            builtin: false,
            lucci_reward: params.lucci_reward,
            cash_reward: params.cash_reward,
            items: params.items.clone(),
            max_uses: params.max_uses,
            used_count: 0,
            enabled: params.enabled,
            note: params.note.trim().to_owned(),
            created_by: admin.actor.to_owned(),
            created_at: created_ts,
        })
    }

    pub fn toggle_custom_voucher(
        &mut self,
        admin: &Admin<'_>,
        coupon_code: &str,
        enabled: bool,
        now: impl Into<Option<i64>>,
    ) -> Result<VoucherSummary> {
        admin.validate()?;
        let code = normalize_coupon_code(coupon_code).ok_or(Error::InvalidInput)?;
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            if tx.execute(
                "UPDATE custom_vouchers SET enabled = ?1 WHERE coupon_code = ?2",
                params![i64::from(u8::from(enabled)), &code],
            )? != 1
            {
                return Err(Error::InvalidInput);
            }
            let details = json!({"coupon_code": code, "enabled": enabled}).to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'voucher_toggle',?3,?4,?5,'voucher',?6)",
                params![request, admin.actor, admin.reason, now, details, &code],
            )?;
            Ok(())
        })?;
        self.list_vouchers()?
            .into_iter()
            .find(|v| !v.builtin && v.coupon_code == code)
            .ok_or(Error::InvalidInput)
    }

    pub fn delete_custom_voucher(
        &mut self,
        admin: &Admin<'_>,
        coupon_code: &str,
        now: impl Into<Option<i64>>,
    ) -> Result<bool> {
        admin.validate()?;
        let code = normalize_coupon_code(coupon_code).ok_or(Error::InvalidInput)?;
        let request = hex(&self.random::<32>()?);
        let mut deleted = false;
        self.at_admin(now, |tx, now| {
            deleted = tx.execute(
                "DELETE FROM custom_vouchers WHERE coupon_code = ?1",
                [&code],
            )? == 1;
            if !deleted {
                return Err(Error::InvalidInput);
            }
            let details = json!({"coupon_code": code}).to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'voucher_delete',?3,?4,?5,'voucher',?6)",
                params![request, admin.actor, admin.reason, now, details, &code],
            )?;
            Ok(())
        })?;
        Ok(deleted)
    }

    pub fn list_shop_item_overrides(&self) -> Result<Vec<ShopItemOverrideRecord>> {
        let mut stmt = self.db.prepare(
            "SELECT item_key, price, ref_price, currency, enabled, note, updated_by, updated_at
             FROM shop_item_overrides
             ORDER BY updated_at DESC, item_key ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(ShopItemOverrideRecord {
                item_key: u32::try_from(r.get::<_, i64>(0)?.max(0)).unwrap_or(0),
                price: u32::try_from(r.get::<_, i64>(1)?.max(0)).unwrap_or(0),
                ref_price: u32::try_from(r.get::<_, i64>(2)?.max(0)).unwrap_or(0),
                currency: u8::try_from(r.get::<_, i64>(3)?.clamp(0, 1)).unwrap_or(1),
                enabled: r.get::<_, i64>(4)? != 0,
                note: r.get(5)?,
                updated_by: r.get(6)?,
                updated_at: r.get(7)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_shop_item_override(
        &mut self,
        admin: &Admin<'_>,
        params: &UpsertShopItemOverrideParams,
        now: impl Into<Option<i64>>,
    ) -> Result<ShopItemOverrideRecord> {
        admin.validate()?;
        if params.item_key == 0
            || params.currency > 1
            || params.note.len() > 256
            || params.note.chars().any(char::is_control)
        {
            return Err(Error::InvalidInput);
        }
        let note_clean = params.note.trim().to_owned();
        let request = hex(&self.random::<32>()?);
        let mut ts = 0i64;
        self.at_admin(now, |tx, now| {
            ts = now;
            tx.execute(
                "INSERT INTO shop_item_overrides(
                   item_key, price, ref_price, currency, enabled, note, updated_by, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(item_key) DO UPDATE SET
                   price = excluded.price,
                   ref_price = excluded.ref_price,
                   currency = excluded.currency,
                   enabled = excluded.enabled,
                   note = excluded.note,
                   updated_by = excluded.updated_by,
                   updated_at = excluded.updated_at",
                params![
                    i64::from(params.item_key),
                    i64::from(params.price),
                    i64::from(params.ref_price),
                    i64::from(params.currency),
                    i64::from(u8::from(params.enabled)),
                    &note_clean,
                    admin.actor,
                    now,
                ],
            )?;
            let details = json!({
                "item_key": params.item_key,
                "price": params.price,
                "ref_price": params.ref_price,
                "currency": params.currency,
                "enabled": params.enabled,
                "note": note_clean,
            })
            .to_string();
            let target_id = params.item_key.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'shop_item_override_upsert',?3,?4,?5,'shop_item',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        Ok(ShopItemOverrideRecord {
            item_key: params.item_key,
            price: params.price,
            ref_price: params.ref_price,
            currency: params.currency,
            enabled: params.enabled,
            note: note_clean,
            updated_by: admin.actor.to_owned(),
            updated_at: ts,
        })
    }

    pub fn delete_shop_item_override(
        &mut self,
        admin: &Admin<'_>,
        item_key: u32,
        now: impl Into<Option<i64>>,
    ) -> Result<bool> {
        admin.validate()?;
        if item_key == 0 {
            return Err(Error::InvalidInput);
        }
        let request = hex(&self.random::<32>()?);
        let mut deleted = false;
        self.at_admin(now, |tx, now| {
            deleted = tx.execute(
                "DELETE FROM shop_item_overrides WHERE item_key = ?1",
                [i64::from(item_key)],
            )? == 1;
            let details = json!({"item_key": item_key, "deleted": deleted}).to_string();
            let target_id = item_key.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'shop_item_override_delete',?3,?4,?5,'shop_item',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        Ok(deleted)
    }

    pub fn list_shop_sale_campaigns(&self) -> Result<Vec<ShopSaleCampaignRecord>> {
        let mut stmt = self.db.prepare(
            "SELECT id, name, discount_percent, target_scope, item_keys_json,
                    start_utc, end_utc, enabled, created_by, created_at
             FROM shop_sale_campaigns
             ORDER BY start_utc DESC, id DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let keys_raw: String = r.get(4)?;
            let item_keys: Vec<u32> = serde_json::from_str(&keys_raw).unwrap_or_default();
            Ok(ShopSaleCampaignRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                discount_percent: u8::try_from(r.get::<_, i64>(2)?.clamp(1, 100)).unwrap_or(1),
                target_scope: r.get(3)?,
                item_keys,
                start_utc: r.get(5)?,
                end_utc: r.get(6)?,
                enabled: r.get::<_, i64>(7)? != 0,
                created_by: r.get(8)?,
                created_at: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn create_shop_sale_campaign(
        &mut self,
        admin: &Admin<'_>,
        params: &CreateShopSaleCampaignParams,
        now: impl Into<Option<i64>>,
    ) -> Result<ShopSaleCampaignRecord> {
        admin.validate()?;
        let name = params.name.trim().to_owned();
        let scope = params.target_scope.trim().to_ascii_lowercase();
        if name.is_empty()
            || name.len() > 128
            || name.chars().any(char::is_control)
            || !(1..=100).contains(&params.discount_percent)
            || !matches!(scope.as_str(), "all" | "lucci" | "cash" | "items")
            || params.start_utc < 0
            || params.end_utc <= params.start_utc
            || params.item_keys.len() > 2_000
        {
            return Err(Error::InvalidInput);
        }
        let mut dedup_keys: Vec<u32> = params
            .item_keys
            .iter()
            .copied()
            .filter(|&k| k > 0)
            .collect();
        dedup_keys.sort_unstable();
        dedup_keys.dedup();
        if scope == "items" && dedup_keys.is_empty() {
            return Err(Error::InvalidInput);
        }
        let item_keys_json = serde_json::to_string(&dedup_keys).map_err(|_| Error::InvalidInput)?;
        let request = hex(&self.random::<32>()?);
        let mut inserted_id = 0i64;
        let mut created_ts = 0i64;
        self.at_admin(now, |tx, now| {
            created_ts = now;
            tx.execute(
                "INSERT INTO shop_sale_campaigns(
                   name, discount_percent, target_scope, item_keys_json,
                   start_utc, end_utc, enabled, created_by, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    &name,
                    i64::from(params.discount_percent),
                    &scope,
                    &item_keys_json,
                    params.start_utc,
                    params.end_utc,
                    i64::from(u8::from(params.enabled)),
                    admin.actor,
                    now,
                ],
            )?;
            inserted_id = tx.last_insert_rowid();
            let details = json!({
                "id": inserted_id,
                "name": name,
                "discount_percent": params.discount_percent,
                "target_scope": scope,
                "item_keys_count": dedup_keys.len(),
                "start_utc": params.start_utc,
                "end_utc": params.end_utc,
                "enabled": params.enabled,
            })
            .to_string();
            let target_id = inserted_id.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'shop_campaign_create',?3,?4,?5,'shop_campaign',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        Ok(ShopSaleCampaignRecord {
            id: inserted_id,
            name,
            discount_percent: params.discount_percent,
            target_scope: scope,
            item_keys: dedup_keys,
            start_utc: params.start_utc,
            end_utc: params.end_utc,
            enabled: params.enabled,
            created_by: admin.actor.to_owned(),
            created_at: created_ts,
        })
    }

    pub fn toggle_shop_sale_campaign(
        &mut self,
        admin: &Admin<'_>,
        id: i64,
        enabled: bool,
        now: impl Into<Option<i64>>,
    ) -> Result<ShopSaleCampaignRecord> {
        admin.validate()?;
        if id <= 0 {
            return Err(Error::InvalidInput);
        }
        let request = hex(&self.random::<32>()?);
        self.at_admin(now, |tx, now| {
            if tx.execute(
                "UPDATE shop_sale_campaigns SET enabled = ?1 WHERE id = ?2",
                params![i64::from(u8::from(enabled)), id],
            )? != 1
            {
                return Err(Error::InvalidInput);
            }
            let details = json!({"id": id, "enabled": enabled}).to_string();
            let target_id = id.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'shop_campaign_toggle',?3,?4,?5,'shop_campaign',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        self.list_shop_sale_campaigns()?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or(Error::InvalidInput)
    }

    pub fn delete_shop_sale_campaign(
        &mut self,
        admin: &Admin<'_>,
        id: i64,
        now: impl Into<Option<i64>>,
    ) -> Result<bool> {
        admin.validate()?;
        if id <= 0 {
            return Err(Error::InvalidInput);
        }
        let request = hex(&self.random::<32>()?);
        let mut deleted = false;
        self.at_admin(now, |tx, now| {
            deleted = tx.execute("DELETE FROM shop_sale_campaigns WHERE id = ?1", [id])? == 1;
            if !deleted {
                return Err(Error::InvalidInput);
            }
            let details = json!({"id": id}).to_string();
            let target_id = id.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'shop_campaign_delete',?3,?4,?5,'shop_campaign',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        Ok(deleted)
    }

    pub fn list_tlshop_flash_items(&self) -> Result<Vec<TlShopFlashItemRecord>> {
        let mut stmt = self.db.prepare(
            "SELECT tl_item_key, sys_item_id, title, desc_text, qty, duration_days,
                    grade, currency, orig_price, sale_price, badge_text, is_hot,
                    start_utc, end_utc, enabled, updated_at
             FROM tlshop_flash_items
             ORDER BY tl_item_key ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TlShopFlashItemRecord {
                tl_item_key: u32::try_from(r.get::<_, i64>(0)?.max(1)).unwrap_or(1),
                sys_item_id: u32::try_from(r.get::<_, i64>(1)?.max(1)).unwrap_or(1),
                title: r.get(2)?,
                desc_text: r.get(3)?,
                qty: u32::try_from(r.get::<_, i64>(4)?.max(1)).unwrap_or(1),
                duration_days: u32::try_from(r.get::<_, i64>(5)?.max(0)).unwrap_or(30),
                grade: u8::try_from(r.get::<_, i64>(6)?.clamp(1, 3)).unwrap_or(1),
                currency: u8::try_from(r.get::<_, i64>(7)?.clamp(0, 1)).unwrap_or(0),
                orig_price: u32::try_from(r.get::<_, i64>(8)?.max(0)).unwrap_or(0),
                sale_price: u32::try_from(r.get::<_, i64>(9)?.max(0)).unwrap_or(0),
                badge_text: r.get(10)?,
                is_hot: r.get::<_, i64>(11)? != 0,
                start_utc: r.get(12)?,
                end_utc: r.get(13)?,
                enabled: r.get::<_, i64>(14)? != 0,
                updated_at: r.get(15)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn list_active_tlshop_flash_items(
        &self,
        now_utc: i64,
    ) -> Result<Vec<TlShopFlashItemRecord>> {
        let all = self.list_tlshop_flash_items()?;
        Ok(all
            .into_iter()
            .filter(|item| {
                item.enabled
                    && now_utc >= item.start_utc
                    && (item.end_utc == 0 || now_utc < item.end_utc)
            })
            .collect())
    }

    pub fn upsert_tlshop_flash_item(
        &mut self,
        admin: &Admin<'_>,
        params: &UpsertTlShopFlashItemParams,
        now: impl Into<Option<i64>>,
    ) -> Result<TlShopFlashItemRecord> {
        admin.validate()?;
        let title = params.title.trim().to_owned();
        let desc_text = params.desc_text.trim().to_owned();
        let badge_text = if params.badge_text.trim().is_empty() {
            "-50%".to_owned()
        } else {
            params.badge_text.trim().to_owned()
        };
        if params.sys_item_id == 0
            || title.is_empty()
            || title.len() > 128
            || title.chars().any(char::is_control)
            || desc_text.len() > 256
            || desc_text.chars().any(char::is_control)
            || badge_text.len() > 32
            || badge_text.chars().any(char::is_control)
            || params.qty == 0
            || params.qty > 100_000
            || !(1..=3).contains(&params.grade)
            || params.currency > 1
            || params.start_utc < 0
            || params.end_utc < 0
            || (params.end_utc > 0 && params.end_utc <= params.start_utc)
        {
            return Err(Error::InvalidInput);
        }
        if let Some(k) = params.tl_item_key
            && k == 0
        {
            return Err(Error::InvalidInput);
        }
        let request = hex(&self.random::<32>()?);
        let mut final_key = params.tl_item_key.unwrap_or(0);
        let mut ts = 0i64;
        self.at_admin(now, |tx, now| {
            ts = now;
            if let Some(existing_key) = params.tl_item_key {
                tx.execute(
                    "INSERT INTO tlshop_flash_items(
                       tl_item_key, sys_item_id, title, desc_text, qty, duration_days,
                       grade, currency, orig_price, sale_price, badge_text, is_hot,
                       start_utc, end_utc, enabled, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
                     ON CONFLICT(tl_item_key) DO UPDATE SET
                       sys_item_id = excluded.sys_item_id,
                       title = excluded.title,
                       desc_text = excluded.desc_text,
                       qty = excluded.qty,
                       duration_days = excluded.duration_days,
                       grade = excluded.grade,
                       currency = excluded.currency,
                       orig_price = excluded.orig_price,
                       sale_price = excluded.sale_price,
                       badge_text = excluded.badge_text,
                       is_hot = excluded.is_hot,
                       start_utc = excluded.start_utc,
                       end_utc = excluded.end_utc,
                       enabled = excluded.enabled,
                       updated_at = excluded.updated_at",
                    params![
                        i64::from(existing_key),
                        i64::from(params.sys_item_id),
                        &title,
                        &desc_text,
                        i64::from(params.qty),
                        i64::from(params.duration_days),
                        i64::from(params.grade),
                        i64::from(params.currency),
                        i64::from(params.orig_price),
                        i64::from(params.sale_price),
                        &badge_text,
                        i64::from(u8::from(params.is_hot)),
                        params.start_utc,
                        params.end_utc,
                        i64::from(u8::from(params.enabled)),
                        now,
                    ],
                )?;
                final_key = existing_key;
            } else {
                tx.execute(
                    "INSERT INTO tlshop_flash_items(
                       sys_item_id, title, desc_text, qty, duration_days,
                       grade, currency, orig_price, sale_price, badge_text, is_hot,
                       start_utc, end_utc, enabled, updated_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    params![
                        i64::from(params.sys_item_id),
                        &title,
                        &desc_text,
                        i64::from(params.qty),
                        i64::from(params.duration_days),
                        i64::from(params.grade),
                        i64::from(params.currency),
                        i64::from(params.orig_price),
                        i64::from(params.sale_price),
                        &badge_text,
                        i64::from(u8::from(params.is_hot)),
                        params.start_utc,
                        params.end_utc,
                        i64::from(u8::from(params.enabled)),
                        now,
                    ],
                )?;
                final_key = u32::try_from(tx.last_insert_rowid().max(1)).unwrap_or(1);
            }
            let details = json!({
                "tl_item_key": final_key,
                "sys_item_id": params.sys_item_id,
                "title": title,
                "currency": params.currency,
                "orig_price": params.orig_price,
                "sale_price": params.sale_price,
                "badge_text": badge_text,
                "enabled": params.enabled,
            })
            .to_string();
            let target_id = final_key.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'tlshop_flash_item_upsert',?3,?4,?5,'tlshop_item',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        Ok(TlShopFlashItemRecord {
            tl_item_key: final_key,
            sys_item_id: params.sys_item_id,
            title,
            desc_text,
            qty: params.qty,
            duration_days: params.duration_days,
            grade: params.grade,
            currency: params.currency,
            orig_price: params.orig_price,
            sale_price: params.sale_price,
            badge_text,
            is_hot: params.is_hot,
            start_utc: params.start_utc,
            end_utc: params.end_utc,
            enabled: params.enabled,
            updated_at: ts,
        })
    }

    pub fn delete_tlshop_flash_item(
        &mut self,
        admin: &Admin<'_>,
        tl_item_key: u32,
        now: impl Into<Option<i64>>,
    ) -> Result<bool> {
        admin.validate()?;
        if tl_item_key == 0 {
            return Err(Error::InvalidInput);
        }
        let request = hex(&self.random::<32>()?);
        let mut deleted = false;
        self.at_admin(now, |tx, now| {
            deleted = tx.execute(
                "DELETE FROM tlshop_flash_items WHERE tl_item_key = ?1",
                [i64::from(tl_item_key)],
            )? == 1;
            if !deleted {
                return Err(Error::InvalidInput);
            }
            let details = json!({"tl_item_key": tl_item_key}).to_string();
            let target_id = tl_item_key.to_string();
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,'tlshop_flash_item_delete',?3,?4,?5,'tlshop_item',?6)",
                params![request, admin.actor, admin.reason, now, details, target_id],
            )?;
            Ok(())
        })?;
        Ok(deleted)
    }

    /// Redeem an Event Coupon (`C->S 527` / `526`), supporting both custom operator
    /// vouchers (`custom_vouchers` with Lucci, Cash/`XU`, items, `max_uses`, and `enabled`)
    /// and built-in/policy coupons, enforcing 1-time-per-account in SQLite.
    pub fn redeem_native_event_coupon(
        &self,
        player_id: i64,
        serial_code: &str,
        policy: &crate::f4_extended_policy::GiftCouponPolicy,
        catalog: &ShopCatalog,
        now: i64,
    ) -> Result<NativeCouponOutcome> {
        let Some(code) = normalize_coupon_code(serial_code) else {
            return Ok(NativeCouponOutcome::InvalidCode);
        };

        self.economy_tx(now, |tx| {
            let account_id = Self::active_player(tx, player_id, now)?;
            let already: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM player_coupon_redemptions WHERE account_id=?1 AND coupon_code=?2)",
                params![account_id, &code],
                |r| r.get(0),
            )?;

            let custom_row: Option<(i64, i64, String, i64, i64, i64)> = tx
                .query_row(
                    "SELECT lucci_reward, cash_reward, items_json, max_uses, used_count, enabled
                     FROM custom_vouchers
                     WHERE coupon_code = ?1",
                    [&code],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .optional()?;

            let (lucci_u64, cash_u64, reward_items): (u64, u64, Vec<VoucherRewardItem>) =
                if let Some((lucci_i64, cash_i64, items_json, max_uses, used_count, enabled)) =
                    custom_row
                {
                    if already {
                        return Ok(NativeCouponOutcome::AlreadyUsed);
                    }
                    if enabled == 0 || (max_uses > 0 && used_count >= max_uses) {
                        return Ok(NativeCouponOutcome::InvalidCode);
                    }
                    if tx.execute(
                        "UPDATE custom_vouchers
                         SET used_count = used_count + 1
                         WHERE coupon_code = ?1
                           AND enabled = 1
                           AND (max_uses = 0 OR used_count < max_uses)",
                        [&code],
                    )? != 1
                    {
                        return Ok(NativeCouponOutcome::InvalidCode);
                    }
                    let parsed_items: Vec<VoucherRewardItem> =
                        serde_json::from_str(&items_json).map_err(|_| Error::Schema)?;
                    (
                        u64::try_from(lucci_i64.max(0)).unwrap_or(0),
                        u64::try_from(cash_i64.max(0)).unwrap_or(0),
                        parsed_items,
                    )
                } else if let Some(spec) = builtin_coupon_spec(&code) {
                    if already {
                        return Ok(NativeCouponOutcome::AlreadyUsed);
                    }
                    let items = spec
                        .items
                        .iter()
                        .map(|&(shop_key, sys_id, qty)| VoucherRewardItem {
                            sku_id: format!("kr-item-{shop_key}"),
                            shop_item_key: shop_key,
                            sys_item_id: sys_id,
                            quantity: qty,
                            label: String::new(),
                        })
                        .collect();
                    (spec.lucci, 0, items)
                } else if policy.enabled
                    && let Some(offer) = policy
                        .coupon_offers
                        .iter()
                        .find(|row| row.offer.eq_ignore_ascii_case(&code))
                {
                    if already {
                        return Ok(NativeCouponOutcome::AlreadyUsed);
                    }
                    sku(&offer.grant.sku)?;
                    let qty = offer.grant.quantity.max(1);
                    let shop_key = offer
                        .grant
                        .sku
                        .strip_prefix("kr-item-")
                        .and_then(|s| s.parse::<u32>().ok())
                        .unwrap_or(0);
                    (
                        0,
                        0,
                        vec![VoucherRewardItem {
                            sku_id: offer.grant.sku.clone(),
                            shop_item_key: shop_key,
                            sys_item_id: 0,
                            quantity: qty,
                            label: String::new(),
                        }],
                    )
                } else {
                    return Ok(NativeCouponOutcome::InvalidCode);
                };

            if lucci_u64 > ECONOMY_AMOUNT_MAX || cash_u64 > ECONOMY_AMOUNT_MAX {
                return Err(Error::InvalidInput);
            }
            let lucci_delta = amount(lucci_u64)?;
            let cash_delta = amount(cash_u64)?;

            tx.execute(
                "INSERT INTO player_coupon_redemptions(
                   account_id, coupon_code, player_id, lucci_granted, cash_granted, redeemed_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![account_id, &code, player_id, lucci_delta, cash_delta, now],
            )?;

            let mut granted_items = Vec::with_capacity(reward_items.len());
            for item in reward_items {
                sku(&item.sku_id)?;
                let grant_rule = catalog.item(&item.sku_id).map_or(
                    ItemGrant::Stackable {
                        max_stack: u32::MAX,
                    },
                    |ci| ci.grant,
                );
                let existed = inventory::read_item(tx, player_id, &item.sku_id, now)?.is_some();
                let req_qty = if matches!(grant_rule, ItemGrant::Permanent) {
                    1
                } else {
                    item.quantity.max(1)
                };
                let total_qty = if matches!(grant_rule, ItemGrant::Permanent) && existed {
                    1
                } else {
                    let granted = inventory::grant_item(
                        tx,
                        player_id,
                        &item.sku_id,
                        grant_rule,
                        req_qty,
                        now,
                    )?;
                    u32::try_from(granted.quantity.max(1)).unwrap_or(u32::MAX)
                };
                if item.sys_item_id == 600_001 && read_pets_db(tx, player_id)?.is_empty() {
                    upsert_pet_tx(tx, player_id, &default_pet_001(), now)?;
                }
                granted_items.push(NativeCouponGrantedItem {
                    sku_id: item.sku_id,
                    shop_item_key: item.shop_item_key,
                    sys_item_id: item.sys_item_id,
                    granted_quantity: req_qty,
                    was_new: !existed,
                    total_quantity: total_qty,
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

            let mut cash_balance = Self::read_cash(tx, player_id)?;
            if cash_u64 > 0 {
                cash_balance = cash_balance
                    .checked_add(cash_u64)
                    .ok_or(Error::Exhausted)?;
                if cash_balance > ECONOMY_AMOUNT_MAX {
                    return Err(Error::Exhausted);
                }
                let cash_key = bounded_cash_key(&format!("cash_coupon:{account_id}:{code}"));
                let detail = json!({
                    "op": "event_coupon",
                    "coupon_code": code,
                    "cash_reward": cash_u64,
                })
                .to_string();
                Self::insert_cash_ledger(
                    tx,
                    player_id,
                    "event_coupon",
                    cash_delta,
                    cash_balance,
                    &cash_key,
                    &detail,
                    now,
                )?;
                Self::write_cash(tx, player_id, cash_balance, now)?;
            }

            Ok(NativeCouponOutcome::Redeemed(NativeCouponReceipt {
                profile,
                cash_balance,
                lucci_granted: u32::try_from(lucci_u64).unwrap_or(u32::MAX),
                cash_granted: u32::try_from(cash_u64).unwrap_or(u32::MAX),
                items: granted_items,
            }))
        })
    }

    /// Delete an owned item from MyPage (`C->S 508`), removing all matching SKU rows
    /// (`kr-item-<key>` / `kr-sysitem-<id>`) from `player_inventory` and `player_equipped`.
    /// Returns the total removed quantity (`0` if none matched in SQLite).
    pub fn delete_native_item(
        &self,
        player_id: i64,
        candidate_skus: &[String],
        now: i64,
    ) -> Result<u32> {
        if candidate_skus.is_empty() || candidate_skus.len() > 64 {
            return Err(Error::InvalidInput);
        }
        for s in candidate_skus {
            sku(s)?;
        }
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let mut removed: u32 = 0;
            for sku_id in candidate_skus {
                let qty: Option<i64> = tx
                    .query_row(
                        "SELECT quantity FROM player_inventory WHERE player_id=?1 AND sku_id=?2",
                        params![player_id, sku_id],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(q) = qty {
                    tx.execute(
                        "DELETE FROM player_equipped WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, sku_id],
                    )?;
                    tx.execute(
                        "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, sku_id],
                    )?;
                    removed = removed.saturating_add(u32::try_from(q.max(1)).unwrap_or(u32::MAX));
                }
            }
            Ok(removed)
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
                    "SELECT CASE WHEN expires_at IS NULL THEN quantity ELSE 0 END FROM player_inventory WHERE player_id=?1 AND sku_id=?2",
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
                Some(0) => return Err(Error::InsufficientQuantity),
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

    // 226 and care replies must contain the same owned roster, including species
    // never equipped. The slot is committed separately by 512 on leaving MyPage.
    fn owned_pets(
        &self,
        db: &Connection,
        player_id: i64,
        now: i64,
    ) -> Result<Vec<PlayerPetRecord>> {
        let saved = read_pets_db(db, player_id)?;
        let mut pets = std::collections::BTreeMap::new();
        let mut query = db.prepare(
            "SELECT i.sku_id, e.slot IS NOT NULL FROM player_inventory i
             LEFT JOIN player_equipped e ON e.player_id=i.player_id AND e.sku_id=i.sku_id
                AND e.slot IN ('pet','kr-slot-3')
             WHERE i.player_id=?1 AND (i.expires_at IS NULL OR i.expires_at>?2)
             ORDER BY e.slot IS NULL, i.acquired_at, i.sku_id",
        )?;
        let mut rows = query.query(params![player_id, now])?;
        while let Some(row) = rows.next()? {
            let Some(id) = self.pet_catalog.get(&row.get::<_, String>(0)?) else {
                continue;
            };
            let equipped = row.get::<_, bool>(1)?;
            pets.entry(id.kind).or_insert_with(|| {
                let mut pet = saved
                    .iter()
                    .find(|p| p.pet_type == id.kind)
                    .cloned()
                    .unwrap_or_else(default_pet_001);
                // Older care replies persisted synthetic 600000 + type IDs and Bunny labels.
                if pet.pet_sys_id != id.item
                    || pet.custom_name.is_empty()
                    || (id.kind != 1 && pet.custom_name == b"Mini Bunny")
                {
                    pet.custom_name.clone_from(&id.name);
                }
                pet.pet_type = id.kind;
                pet.pet_sys_id = id.item;
                pet.equipped = equipped;
                pet
            });
        }
        Ok(pets.into_values().collect())
    }

    /// Load or initialize the player's Pet roster (`S->C 226` / `S->C 428`).
    pub fn get_or_init_player_pets(
        &self,
        player_id: i64,
        unlock_all: bool,
        now: i64,
    ) -> Result<Vec<PlayerPetRecord>> {
        Self::player_exists(&self.db, player_id)?;
        if !self.pet_catalog.is_empty() && !unlock_all {
            return self.owned_pets(&self.db, player_id, now);
        }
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

            let native = !self.pet_catalog.is_empty();
            let pets = if native {
                self.owned_pets(tx, player_id, now)?
            } else {
                read_pets_db(tx, player_id)?
            };
            let mut target = if let Some(pet) = pets
                .iter()
                .find(|p| pet_key == p.pet_type || pet_key == p.pet_sys_id)
            {
                pet.clone()
            } else if !native && (pet_key == 1 || pet_key == 600_001) {
                default_pet_001()
            } else {
                return Err(Error::InvalidInput);
            };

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
            // Feeding a just-selected Pet must not overwrite the previously
            // committed slot until the client sends the equip batch.
            if !native {
                target.equipped = true;
                tx.execute(
                    "UPDATE player_pets SET equipped = 0, updated_at = ?2 WHERE player_id = ?1",
                    params![player_id, now],
                )?;
            }
            upsert_pet_tx(tx, player_id, &target, now)?;
            let pets = if native {
                self.owned_pets(tx, player_id, now)?
            } else {
                read_pets_db(tx, player_id)?
            };
            Ok(PetCareReceipt {
                updated_pet: target,
                all_pets: pets,
                material_remaining_quantity: mat_remaining,
            })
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

    /// Atomically execute one F6 Gachapon / Basket Egg draw:
    /// 1. Check idempotency ledger `(player_id, "admin_grant", key)`.
    /// 2. Deduct `consume_qty` from the first matching owned SKU in `consume_candidate_skus`
    ///    (fails with `Error::InsufficientQuantity` if the player lacks enough items).
    /// 3. Grant `reward_sku` (`reward_grant`, `reward_qty`) in the same SQLite transaction;
    ///    if `reward_grant` is `Permanent` and already owned, credits `duplicate_fallback_lucci`
    ///    instead of failing so no hammer/ticket is ever lost.
    #[allow(clippy::too_many_arguments)]
    pub fn f6_gachapon_spin_atomic(
        &self,
        player_id: i64,
        consume_candidate_skus: &[String],
        consume_qty: u32,
        reward_sku: &str,
        reward_grant: ItemGrant,
        reward_qty: u32,
        duplicate_fallback_lucci: u64,
        key: &str,
        now: i64,
    ) -> Result<GachaponSpinReceipt> {
        idempotency_key(key)?;
        if consume_candidate_skus.is_empty()
            || consume_qty == 0
            || reward_qty == 0
            || duplicate_fallback_lucci > ECONOMY_AMOUNT_MAX
        {
            return Err(Error::InvalidInput);
        }
        for s in consume_candidate_skus {
            sku(s)?;
        }
        sku(reward_sku)?;
        let fallback_lucci = amount(duplicate_fallback_lucci)?;
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_gachapon_spin",
            "player_id": player_id,
            "consume_skus": consume_candidate_skus,
            "consume_qty": consume_qty,
            "reward_sku": reward_sku,
            "reward_qty": reward_qty,
        }));

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            if let Some(existing) = Self::find_ledger(tx, player_id, "admin_grant", key)? {
                if existing.request_hash != req_hash {
                    return Err(Error::Conflict);
                }
                let profile = Self::read_profile(tx, player_id)?;
                let mut rem = 0u32;
                let mut matched_sku = consume_candidate_skus[0].clone();
                for cand in consume_candidate_skus {
                    if let Some(item) = inventory::read_item(tx, player_id, cand, now)? {
                        matched_sku = cand.clone();
                        rem = u32::try_from(item.quantity.max(0)).unwrap_or(u32::MAX);
                        break;
                    }
                }
                return Ok(GachaponSpinReceipt {
                    replayed: true,
                    consumed_sku: matched_sku,
                    consumed_remaining_qty: rem,
                    reward_sku: reward_sku.to_owned(),
                    reward_qty,
                    fallback_lucci_credited: existing.lucci_delta,
                    profile,
                });
            }

            let need = i64::from(consume_qty);
            let mut chosen: Option<(String, i64)> = None;
            for cand in consume_candidate_skus {
                let qty: Option<i64> = tx
                    .query_row(
                        "SELECT quantity FROM player_inventory
                         WHERE player_id=?1 AND sku_id=?2
                           AND (expires_at IS NULL OR expires_at > ?3)",
                        params![player_id, cand, now],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(q) = qty
                    && q >= need
                {
                    chosen = Some((cand.clone(), q));
                    break;
                }
            }
            let (consumed_sku, cur_qty) = chosen.ok_or(Error::InsufficientQuantity)?;
            let new_qty = cur_qty - need;
            if new_qty > 0 {
                tx.execute(
                    "UPDATE player_inventory SET quantity = ?3, updated_at = ?4
                     WHERE player_id = ?1 AND sku_id = ?2",
                    params![player_id, &consumed_sku, new_qty, now],
                )?;
            } else {
                tx.execute(
                    "DELETE FROM player_equipped WHERE player_id = ?1 AND sku_id = ?2",
                    params![player_id, &consumed_sku],
                )?;
                tx.execute(
                    "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                    params![player_id, &consumed_sku],
                )?;
            }

            let mut fallback_credited = 0i64;
            match inventory::grant_item(tx, player_id, reward_sku, reward_grant, reward_qty, now) {
                Ok(_) => {}
                Err(Error::Conflict)
                    if matches!(reward_grant, ItemGrant::Permanent) && fallback_lucci > 0 =>
                {
                    let mut profile = Self::read_profile(tx, player_id)?;
                    let lucci = profile
                        .lucci
                        .checked_add(fallback_lucci)
                        .ok_or(Error::Exhausted)?;
                    profile = Self::write_profile(tx, &PlayerProfile { lucci, ..profile })?;
                    let _ = profile;
                    fallback_credited = fallback_lucci;
                }
                Err(err) => return Err(err),
            }

            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, fallback_credited),
                None,
                Some(reward_sku),
                now,
            )?;
            let profile = Self::read_profile(tx, player_id)?;
            Ok(GachaponSpinReceipt {
                replayed: false,
                consumed_sku,
                consumed_remaining_qty: u32::try_from(new_qty.max(0)).unwrap_or(u32::MAX),
                reward_sku: reward_sku.to_owned(),
                reward_qty,
                fallback_lucci_credited: fallback_credited,
                profile,
            })
        })
    }

    /// Atomically consume one or more inventory items (plus optional Lucci fee)
    /// and grant one or more output items (plus optional Lucci) in a single
    /// SQLite transaction with `economy_ledger` idempotency.
    ///
    /// Used by F6-03 MagicMarket (Disassemble / Craft / Synthesis) so no input
    /// item or material is ever lost on failure or granted without consuming
    /// its real cost.
    #[allow(clippy::too_many_arguments)]
    pub fn f6_exchange_items_atomic(
        &self,
        player_id: i64,
        consumes: &[F6ConsumeSpec],
        lucci_cost: u64,
        grants: &[F6GrantSpec],
        lucci_grant: u64,
        key: &str,
        now: i64,
    ) -> Result<F6ExchangeReceipt> {
        use std::collections::BTreeMap;

        idempotency_key(key)?;
        if (consumes.is_empty() && lucci_cost == 0)
            || (grants.is_empty() && lucci_grant == 0)
            || lucci_cost > ECONOMY_AMOUNT_MAX
            || lucci_grant > ECONOMY_AMOUNT_MAX
        {
            return Err(Error::InvalidInput);
        }
        for c in consumes {
            if c.candidate_skus.is_empty() || c.quantity == 0 {
                return Err(Error::InvalidInput);
            }
            for s in &c.candidate_skus {
                sku(s)?;
            }
        }
        for g in grants {
            sku(&g.sku_id)?;
            if g.quantity == 0 {
                return Err(Error::InvalidInput);
            }
        }
        let cost_i64 = amount(lucci_cost)?;
        let grant_i64 = amount(lucci_grant)?;
        let net_lucci_delta = grant_i64.checked_sub(cost_i64).ok_or(Error::InvalidInput)?;

        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_exchange_items",
            "player_id": player_id,
            "consumes": consumes.iter().map(|c| (&c.candidate_skus, c.quantity)).collect::<Vec<_>>(),
            "lucci_cost": lucci_cost,
            "grants": grants.iter().map(|g| (&g.sku_id, g.quantity)).collect::<Vec<_>>(),
            "lucci_grant": lucci_grant,
        }));

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            if let Some(existing) = Self::find_ledger(tx, player_id, "admin_grant", key)? {
                if existing.request_hash != req_hash {
                    return Err(Error::Conflict);
                }
                let profile = Self::read_profile(tx, player_id)?;
                return Ok(F6ExchangeReceipt {
                    replayed: true,
                    consumed_skus: Vec::new(),
                    profile,
                });
            }

            let profile = Self::read_profile(tx, player_id)?;
            if cost_i64 > 0 && profile.lucci < cost_i64 {
                return Err(Error::InsufficientFunds);
            }

            // Plan all deductions first (tracking remaining available per SKU
            // in case multiple consume specs target the same SKU).
            let mut available: BTreeMap<String, i64> = BTreeMap::new();
            let mut planned_deducts: BTreeMap<String, i64> = BTreeMap::new();
            let mut consumed_log: Vec<(String, u32)> = Vec::with_capacity(consumes.len());

            for spec in consumes {
                let need = i64::from(spec.quantity);
                let mut matched: Option<String> = None;
                for cand in &spec.candidate_skus {
                    let cur_avail = if let Some(&v) = available.get(cand) {
                        v
                    } else {
                        let q: Option<i64> = tx
                            .query_row(
                                "SELECT quantity FROM player_inventory
                                 WHERE player_id=?1 AND sku_id=?2
                                   AND (expires_at IS NULL OR expires_at > ?3)",
                                params![player_id, cand, now],
                                |r| r.get(0),
                            )
                            .optional()?;
                        let v = q.unwrap_or(0);
                        available.insert(cand.clone(), v);
                        v
                    };
                    if cur_avail >= need {
                        available.insert(cand.clone(), cur_avail - need);
                        *planned_deducts.entry(cand.clone()).or_insert(0) += need;
                        consumed_log.push((cand.clone(), spec.quantity));
                        matched = Some(cand.clone());
                        break;
                    }
                }
                if matched.is_none() {
                    return Err(Error::InsufficientQuantity);
                }
            }

            // Apply all validated deductions.
            for (sku_id, deduct_qty) in planned_deducts {
                let cur_qty: i64 = tx.query_row(
                    "SELECT quantity FROM player_inventory
                     WHERE player_id=?1 AND sku_id=?2",
                    params![player_id, &sku_id],
                    |r| r.get(0),
                )?;
                let new_qty = cur_qty - deduct_qty;
                if new_qty > 0 {
                    tx.execute(
                        "UPDATE player_inventory SET quantity = ?3, updated_at = ?4
                         WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &sku_id, new_qty, now],
                    )?;
                } else {
                    tx.execute(
                        "DELETE FROM player_equipped WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &sku_id],
                    )?;
                    tx.execute(
                        "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                        params![player_id, &sku_id],
                    )?;
                }
            }

            // Apply all output grants.
            for g in grants {
                inventory::grant_item(tx, player_id, &g.sku_id, g.grant, g.quantity, now)?;
            }

            // Apply net Lucci delta if non-zero.
            let final_profile = if net_lucci_delta != 0 {
                let new_lucci = profile
                    .lucci
                    .checked_add(net_lucci_delta)
                    .ok_or(Error::Exhausted)?;
                if new_lucci < 0 {
                    return Err(Error::InsufficientFunds);
                }
                Self::write_profile(
                    tx,
                    &PlayerProfile {
                        lucci: new_lucci,
                        ..profile
                    },
                )?
            } else {
                profile
            };

            let primary_sku = grants.first().map(|g| g.sku_id.as_str());
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, net_lucci_delta),
                None,
                primary_sku,
                now,
            )?;

            Ok(F6ExchangeReceipt {
                replayed: false,
                consumed_skus: consumed_log,
                profile: final_profile,
            })
        })
    }

    fn seed_f6_daily_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        day_key: i64,
        now: i64,
    ) -> Result<()> {
        tx.execute(
            "INSERT OR IGNORE INTO f6_daily_wallets(player_id, dm_coins, total_checkin_days, last_checkin_day, updated_at)
             VALUES(?1, 0, 0, -1, ?2)",
            params![player_id, now],
        )?;
        for &(mission_id, key, init_prog, goal, reward_coins) in F6_DAILY_MISSION_SPECS {
            tx.execute(
                "INSERT OR IGNORE INTO f6_daily_missions(
                    player_id, day_key, mission_id, mission_key, progress, goal, reward_coins, rewarded, updated_at
                 ) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8)",
                params![
                    player_id,
                    day_key,
                    i64::from(mission_id),
                    key,
                    i64::from(init_prog),
                    i64::from(goal),
                    i64::from(reward_coins),
                    now
                ],
            )?;
        }
        Ok(())
    }

    fn read_f6_daily_snapshot_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        day_key: i64,
    ) -> Result<F6DailySnapshot> {
        let (dm_coins, total_checkin_days): (i64, i64) = tx.query_row(
            "SELECT dm_coins, total_checkin_days FROM f6_daily_wallets WHERE player_id = ?1",
            params![player_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut stmt = tx.prepare(
            "SELECT mission_id, mission_key, progress, goal, reward_coins, rewarded
             FROM f6_daily_missions
             WHERE player_id = ?1 AND day_key = ?2
             ORDER BY mission_id ASC",
        )?;
        let rows = stmt.query_map(params![player_id, day_key], |r| {
            Ok(F6DailyMissionRow {
                mission_id: u32::try_from(r.get::<_, i64>(0)?.max(0)).unwrap_or(0),
                mission_key: r.get(1)?,
                progress: u32::try_from(r.get::<_, i64>(2)?.max(0)).unwrap_or(0),
                goal: u32::try_from(r.get::<_, i64>(3)?.max(1)).unwrap_or(1),
                reward_coins: u32::try_from(r.get::<_, i64>(4)?.max(0)).unwrap_or(0),
                rewarded: r.get::<_, i64>(5)? != 0,
            })
        })?;
        let mut missions = Vec::new();
        for row in rows {
            missions.push(row?);
        }
        Ok(F6DailySnapshot {
            day_key,
            dm_coins: u32::try_from(dm_coins.max(0)).unwrap_or(u32::MAX),
            total_checkin_days: u32::try_from(total_checkin_days.max(0)).unwrap_or(u32::MAX),
            missions,
        })
    }

    /// Increment one or more daily mission keys inside an existing SQLite transaction
    /// (called from `finish_tx` on real match completions as well as Shop/Fishing hooks).
    pub(crate) fn f6_daily_increment_progress_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        keys: &[&str],
        delta: u32,
        now: i64,
    ) -> Result<()> {
        if keys.is_empty() || delta == 0 {
            return Ok(());
        }
        let day_key = now.div_euclid(86_400);
        Self::seed_f6_daily_tx(tx, player_id, day_key, now)?;
        for &key in keys {
            tx.execute(
                "UPDATE f6_daily_missions
                 SET progress = MIN(goal, progress + ?1), updated_at = ?2
                 WHERE player_id = ?3 AND day_key = ?4 AND mission_key = ?5",
                params![i64::from(delta), now, player_id, day_key, key],
            )?;
        }
        Ok(())
    }

    /// Load (or idempotently seed for today's UTC calendar day) a player's F6-04 DailyMission
    /// wallet and mission progress in SQLite.
    pub fn f6_daily_load_or_seed(&self, player_id: i64, now: i64) -> Result<F6DailySnapshot> {
        let day_key = now.div_euclid(86_400);
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::seed_f6_daily_tx(tx, player_id, day_key, now)?;
            Self::read_f6_daily_snapshot_tx(tx, player_id, day_key)
        })
    }

    /// Increment progress on one or more Daily Missions for today's UTC day.
    pub fn f6_daily_increment_progress(
        &self,
        player_id: i64,
        keys: &[&str],
        delta: u32,
        now: i64,
    ) -> Result<()> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::f6_daily_increment_progress_tx(tx, player_id, keys, delta, now)
        })
    }

    /// Atomically claim a completed Daily Mission for today's UTC calendar day.
    ///
    /// Enforces:
    /// - Mission must exist for `day_key = now / 86400` and have `progress >= goal`.
    /// - Strictly once per calendar day per mission (`rewarded == 0 -> 1`).
    /// - Credits `reward_coins` into `f6_daily_wallets` + optional `lucci_bonus` into
    ///   `player_profiles` with `economy_ledger` idempotency.
    pub fn f6_daily_claim_mission(
        &self,
        player_id: i64,
        mission_id: u32,
        lucci_bonus: u64,
        now: i64,
    ) -> Result<F6DailyClaimReceipt> {
        let day_key = now.div_euclid(86_400);
        let bonus_i64 = if lucci_bonus > 0 {
            amount(lucci_bonus)?
        } else {
            0
        };
        let idem_key = format!("f6-daily-claim-{player_id}-d{day_key}-m{mission_id}");
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_daily_claim",
            "player_id": player_id,
            "day_key": day_key,
            "mission_id": mission_id,
            "lucci_bonus": lucci_bonus,
        }));

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::seed_f6_daily_tx(tx, player_id, day_key, now)?;

            let row_opt: Option<F6DailyMissionRow> = tx
                .query_row(
                    "SELECT mission_id, mission_key, progress, goal, reward_coins, rewarded
                     FROM f6_daily_missions
                     WHERE player_id = ?1 AND day_key = ?2 AND mission_id = ?3",
                    params![player_id, day_key, i64::from(mission_id)],
                    |r| {
                        Ok(F6DailyMissionRow {
                            mission_id: u32::try_from(r.get::<_, i64>(0)?.max(0)).unwrap_or(0),
                            mission_key: r.get(1)?,
                            progress: u32::try_from(r.get::<_, i64>(2)?.max(0)).unwrap_or(0),
                            goal: u32::try_from(r.get::<_, i64>(3)?.max(1)).unwrap_or(1),
                            reward_coins: u32::try_from(r.get::<_, i64>(4)?.max(0)).unwrap_or(0),
                            rewarded: r.get::<_, i64>(5)? != 0,
                        })
                    },
                )
                .optional()?;
            let mut row = row_opt.ok_or(Error::InvalidInput)?;

            if row.rewarded {
                let dm_coins: i64 = tx.query_row(
                    "SELECT dm_coins FROM f6_daily_wallets WHERE player_id = ?1",
                    params![player_id],
                    |r| r.get(0),
                )?;
                let profile = Self::read_profile(tx, player_id)?;
                return Ok(F6DailyClaimReceipt {
                    newly_claimed: false,
                    dm_coins: u32::try_from(dm_coins.max(0)).unwrap_or(u32::MAX),
                    lucci_bonus: 0,
                    profile,
                    mission: row,
                });
            }
            if row.progress < row.goal {
                return Err(Error::Conflict);
            }

            tx.execute(
                "UPDATE f6_daily_missions SET rewarded = 1, updated_at = ?1
                 WHERE player_id = ?2 AND day_key = ?3 AND mission_id = ?4 AND rewarded = 0",
                params![now, player_id, day_key, i64::from(mission_id)],
            )?;
            let is_login = row.mission_key == "Login";
            tx.execute(
                "UPDATE f6_daily_wallets
                 SET dm_coins = dm_coins + ?1,
                     total_checkin_days = total_checkin_days + CASE WHEN ?2 THEN 1 ELSE 0 END,
                     last_checkin_day = CASE WHEN ?2 THEN ?3 ELSE last_checkin_day END,
                     updated_at = ?4
                 WHERE player_id = ?5",
                params![
                    i64::from(row.reward_coins),
                    i64::from(u8::from(is_login)),
                    day_key,
                    now,
                    player_id
                ],
            )?;
            // F6-09 Battle Pass: every claimed Daily Mission also awards +50 Pass points.
            Self::f6_capass_add_points_tx(tx, player_id, 1, 50, now)?;
            row.rewarded = true;

            let profile = if bonus_i64 > 0
                && Self::find_ledger(tx, player_id, "admin_grant", &idem_key)?.is_none()
            {
                let cur = Self::read_profile(tx, player_id)?;
                let lucci = cur.lucci.checked_add(bonus_i64).ok_or(Error::Exhausted)?;
                let updated = Self::write_profile(tx, &PlayerProfile { lucci, ..cur })?;
                Self::insert_ledger(
                    tx,
                    player_id,
                    "admin_grant",
                    &idem_key,
                    &req_hash,
                    (0, bonus_i64),
                    None,
                    None,
                    now,
                )?;
                updated
            } else {
                Self::read_profile(tx, player_id)?
            };

            let dm_coins: i64 = tx.query_row(
                "SELECT dm_coins FROM f6_daily_wallets WHERE player_id = ?1",
                params![player_id],
                |r| r.get(0),
            )?;
            Ok(F6DailyClaimReceipt {
                newly_claimed: true,
                dm_coins: u32::try_from(dm_coins.max(0)).unwrap_or(u32::MAX),
                lucci_bonus: bonus_i64,
                profile,
                mission: row,
            })
        })
    }

    /// Atomically spend `DMPoint` coins in `Siêu Thị Bong Bóng` (`C->S 759 action = 4`)
    /// and grant the purchased item into `player_inventory` inside one SQLite transaction.
    pub fn f6_daily_shop_buy_atomic(
        &self,
        player_id: i64,
        stock_id: u32,
        cost_coins: u32,
        grant: &F6GrantSpec,
        key: &str,
        now: i64,
    ) -> Result<F6DailyShopBuyReceipt> {
        idempotency_key(key)?;
        sku(&grant.sku_id)?;
        if cost_coins == 0 || grant.quantity == 0 {
            return Err(Error::InvalidInput);
        }
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_daily_shop_buy",
            "player_id": player_id,
            "stock_id": stock_id,
            "cost_coins": cost_coins,
            "sku_id": grant.sku_id,
            "quantity": grant.quantity,
        }));

        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let day_key = now.div_euclid(86_400);
            Self::seed_f6_daily_tx(tx, player_id, day_key, now)?;

            if let Some(existing) = Self::find_ledger(tx, player_id, "admin_grant", key)? {
                if existing.request_hash != req_hash {
                    return Err(Error::Conflict);
                }
                let dm_coins: i64 = tx.query_row(
                    "SELECT dm_coins FROM f6_daily_wallets WHERE player_id = ?1",
                    params![player_id],
                    |r| r.get(0),
                )?;
                let profile = Self::read_profile(tx, player_id)?;
                return Ok(F6DailyShopBuyReceipt {
                    replayed: true,
                    dm_coins: u32::try_from(dm_coins.max(0)).unwrap_or(u32::MAX),
                    profile,
                });
            }

            let cur_coins: i64 = tx.query_row(
                "SELECT dm_coins FROM f6_daily_wallets WHERE player_id = ?1",
                params![player_id],
                |r| r.get(0),
            )?;
            let cost_i64 = i64::from(cost_coins);
            if cur_coins < cost_i64 {
                return Err(Error::InsufficientFunds);
            }
            let new_coins = cur_coins - cost_i64;
            tx.execute(
                "UPDATE f6_daily_wallets SET dm_coins = ?1, updated_at = ?2 WHERE player_id = ?3",
                params![new_coins, now, player_id],
            )?;

            inventory::grant_item(
                tx,
                player_id,
                &grant.sku_id,
                grant.grant,
                grant.quantity,
                now,
            )?;
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, 0),
                None,
                Some(&grant.sku_id),
                now,
            )?;
            let profile = Self::read_profile(tx, player_id)?;
            Ok(F6DailyShopBuyReceipt {
                replayed: false,
                dm_coins: u32::try_from(new_coins.max(0)).unwrap_or(u32::MAX),
                profile,
            })
        })
    }

    // -------------------------------------------------------------------------
    // F6-05: Drop The Tem (Săn Đồ Hiếm) & Season Point Shop atomic SQLite state
    // -------------------------------------------------------------------------

    fn read_f6_dtt_state_tx(tx: &Transaction<'_>, player_id: i64) -> Result<F6DttStateRow> {
        let (
            season_id,
            my_point,
            season_point,
            claimed_mask,
            lower_json,
            high_json,
            lower_lock_mask,
            high_lock_mask,
            spin_seq,
            pcroom_refresh_left,
            updated_at_utc,
        ): (i64, i64, i64, i64, String, String, i64, i64, i64, i64, i64) = tx.query_row(
            "SELECT season_id, my_point, season_point, claimed_mask,
                    lower_board_json, high_board_json,
                    lower_lock_mask, high_lock_mask, spin_seq,
                    pcroom_refresh_left, updated_at_utc
             FROM f6_dtt_state WHERE player_id = ?1",
            params![player_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                    r.get(8)?,
                    r.get(9)?,
                    r.get(10)?,
                ))
            },
        )?;
        let mut stmt = tx.prepare(
            "SELECT shop_uid FROM f6_dtt_season_purchases
             WHERE player_id = ?1 ORDER BY shop_uid ASC",
        )?;
        let purchased_shop_uids: Vec<u32> = stmt
            .query_map(params![player_id], |r| {
                let v: i64 = r.get(0)?;
                Ok(u32::try_from(v.max(0)).unwrap_or(0))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let parse_board = |raw: &str| -> [u8; 8] {
            serde_json::from_str::<[u8; 8]>(raw).unwrap_or([0, 1, 2, 3, 4, 5, 6, 7])
        };
        Ok(F6DttStateRow {
            season_id: u32::try_from(season_id.max(1)).unwrap_or(1),
            my_point: u32::try_from(my_point.max(0)).unwrap_or(0),
            season_point: u32::try_from(season_point.max(0)).unwrap_or(0),
            claimed_mask: u8::try_from(claimed_mask.clamp(0, 15)).unwrap_or(0),
            lower_board: parse_board(&lower_json),
            high_board: parse_board(&high_json),
            lower_lock_mask: u8::try_from(lower_lock_mask.clamp(0, 255)).unwrap_or(0),
            high_lock_mask: u8::try_from(high_lock_mask.clamp(0, 255)).unwrap_or(0),
            spin_seq: u64::try_from(spin_seq.max(0)).unwrap_or(0),
            pcroom_refresh_left: u32::try_from(pcroom_refresh_left.max(0)).unwrap_or(0),
            updated_at_utc,
            purchased_shop_uids,
        })
    }

    fn seed_f6_dtt_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        default_lower: [u8; 8],
        default_high: [u8; 8],
        now: i64,
    ) -> Result<()> {
        let lower_json = serde_json::to_string(&default_lower)
            .unwrap_or_else(|_| "[0,1,2,3,4,5,6,7]".to_owned());
        let high_json =
            serde_json::to_string(&default_high).unwrap_or_else(|_| "[0,1,2,3,4,5,6,7]".to_owned());
        tx.execute(
            "INSERT OR IGNORE INTO f6_dtt_state(
                player_id, season_id, my_point, season_point, claimed_mask,
                lower_board_json, high_board_json, lower_lock_mask, high_lock_mask,
                spin_seq, pcroom_refresh_left, updated_at_utc
             ) VALUES (?1, 1, 0, 0, 0, ?2, ?3, 0, 0, 0, 3, ?4)",
            params![player_id, &lower_json, &high_json, now],
        )?;
        Ok(())
    }

    fn consume_candidate_skus_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        candidate_skus: &[String],
        consume_qty: u32,
        now: i64,
    ) -> Result<u32> {
        let need = i64::from(consume_qty);
        let mut total_after = 0i64;
        let mut chosen: Option<(String, i64)> = None;
        for cand in candidate_skus {
            let qty: Option<i64> = tx
                .query_row(
                    "SELECT quantity FROM player_inventory
                     WHERE player_id=?1 AND sku_id=?2
                       AND (expires_at IS NULL OR expires_at > ?3)",
                    params![player_id, cand, now],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(q) = qty {
                total_after += q;
                if chosen.is_none() && q >= need {
                    chosen = Some((cand.clone(), q));
                }
            }
        }
        let (consumed_sku, cur_qty) = chosen.ok_or(Error::InsufficientQuantity)?;
        let new_qty = cur_qty - need;
        if new_qty > 0 {
            tx.execute(
                "UPDATE player_inventory SET quantity = ?3, updated_at = ?4
                 WHERE player_id = ?1 AND sku_id = ?2",
                params![player_id, &consumed_sku, new_qty, now],
            )?;
        } else {
            tx.execute(
                "DELETE FROM player_equipped WHERE player_id = ?1 AND sku_id = ?2",
                params![player_id, &consumed_sku],
            )?;
            tx.execute(
                "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                params![player_id, &consumed_sku],
            )?;
        }
        let rem_total = (total_after - need).max(0);
        Ok(u32::try_from(rem_total).unwrap_or(u32::MAX))
    }

    pub fn f6_dtt_load_or_seed(
        &self,
        player_id: i64,
        default_lower: [u8; 8],
        default_high: [u8; 8],
        now: i64,
    ) -> Result<F6DttStateRow> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::seed_f6_dtt_tx(tx, player_id, default_lower, default_high, now)?;
            Self::read_f6_dtt_state_tx(tx, player_id)
        })
    }

    pub fn f6_dtt_save_locks(
        &self,
        player_id: i64,
        lower_lock_mask: u8,
        high_lock_mask: u8,
        now: i64,
    ) -> Result<()> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            tx.execute(
                "UPDATE f6_dtt_state
                 SET lower_lock_mask = ?2, high_lock_mask = ?3, updated_at_utc = ?4
                 WHERE player_id = ?1",
                params![
                    player_id,
                    i64::from(lower_lock_mask),
                    i64::from(high_lock_mask),
                    now
                ],
            )?;
            Ok(())
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn f6_dtt_spin_atomic(
        &self,
        player_id: i64,
        cd_candidate_skus: &[String],
        cd_cost: u32,
        board_kind: u8,
        new_board: [u8; 8],
        new_lock_mask: u8,
        point_gain: u32,
        season_point_gain: u32,
        reward_sku: &str,
        reward_grant: ItemGrant,
        reward_qty: u32,
        key: &str,
        now: i64,
    ) -> Result<F6DttSpinReceipt> {
        idempotency_key(key)?;
        sku(reward_sku)?;
        if cd_cost == 0 || reward_qty == 0 {
            return Err(Error::InvalidInput);
        }
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_dtt_spin",
            "player_id": player_id,
            "board_kind": board_kind,
            "cd_cost": cd_cost,
            "reward_sku": reward_sku,
            "reward_qty": reward_qty,
        }));
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let rem_cd =
                Self::consume_candidate_skus_tx(tx, player_id, cd_candidate_skus, cd_cost, now)?;
            let board_json =
                serde_json::to_string(&new_board).unwrap_or_else(|_| "[0,1,2,3,4,5,6,7]".to_owned());
            if board_kind == 0 {
                tx.execute(
                    "UPDATE f6_dtt_state
                     SET my_point = my_point + ?2,
                         season_point = season_point + ?3,
                         lower_board_json = ?4,
                         lower_lock_mask = ?5,
                         spin_seq = spin_seq + 1,
                         updated_at_utc = ?6
                     WHERE player_id = ?1",
                    params![
                        player_id,
                        i64::from(point_gain),
                        i64::from(season_point_gain),
                        &board_json,
                        i64::from(new_lock_mask),
                        now
                    ],
                )?;
            } else {
                tx.execute(
                    "UPDATE f6_dtt_state
                     SET my_point = my_point + ?2,
                         season_point = season_point + ?3,
                         high_board_json = ?4,
                         high_lock_mask = ?5,
                         spin_seq = spin_seq + 1,
                         updated_at_utc = ?6
                     WHERE player_id = ?1",
                    params![
                        player_id,
                        i64::from(point_gain),
                        i64::from(season_point_gain),
                        &board_json,
                        i64::from(new_lock_mask),
                        now
                    ],
                )?;
            }
            // Grant won item (fallback to 500 Lucci if already permanent-owned)
            if let Err(Error::Conflict) =
                inventory::grant_item(tx, player_id, reward_sku, reward_grant, reward_qty, now)
            {
                let _ = tx.execute(
                    "UPDATE player_profiles SET lucci = lucci + 500, updated_at = ?2 WHERE player_id = ?1",
                    params![player_id, now],
                );
            }
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, 0),
                None,
                Some(reward_sku),
                now,
            )?;
            let state = Self::read_f6_dtt_state_tx(tx, player_id)?;
            Ok(F6DttSpinReceipt {
                new_cd_count: rem_cd,
                state,
            })
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn f6_dtt_refresh_atomic(
        &self,
        player_id: i64,
        cd_candidate_skus: &[String],
        cd_cost: u32,
        use_pcroom_free: bool,
        board_kind: u8,
        new_board: [u8; 8],
        now: i64,
    ) -> Result<F6DttSpinReceipt> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let cur = Self::read_f6_dtt_state_tx(tx, player_id)?;
            let rem_cd = if use_pcroom_free {
                if cur.pcroom_refresh_left == 0 {
                    return Err(Error::InsufficientQuantity);
                }
                tx.execute(
                    "UPDATE f6_dtt_state
                     SET pcroom_refresh_left = pcroom_refresh_left - 1,
                         updated_at_utc = ?2
                     WHERE player_id = ?1",
                    params![player_id, now],
                )?;
                // Compute current CD count without deducting
                let mut total = 0i64;
                for cand in cd_candidate_skus {
                    let q: Option<i64> = tx
                        .query_row(
                            "SELECT quantity FROM player_inventory
                             WHERE player_id=?1 AND sku_id=?2
                               AND (expires_at IS NULL OR expires_at > ?3)",
                            params![player_id, cand, now],
                            |r| r.get(0),
                        )
                        .optional()?;
                    total += q.unwrap_or(0);
                }
                u32::try_from(total.max(0)).unwrap_or(u32::MAX)
            } else {
                Self::consume_candidate_skus_tx(tx, player_id, cd_candidate_skus, cd_cost, now)?
            };
            let board_json = serde_json::to_string(&new_board)
                .unwrap_or_else(|_| "[0,1,2,3,4,5,6,7]".to_owned());
            if board_kind == 0 {
                tx.execute(
                    "UPDATE f6_dtt_state
                     SET lower_board_json = ?2, spin_seq = spin_seq + 1, updated_at_utc = ?3
                     WHERE player_id = ?1",
                    params![player_id, &board_json, now],
                )?;
            } else {
                tx.execute(
                    "UPDATE f6_dtt_state
                     SET high_board_json = ?2, spin_seq = spin_seq + 1, updated_at_utc = ?3
                     WHERE player_id = ?1",
                    params![player_id, &board_json, now],
                )?;
            }
            let state = Self::read_f6_dtt_state_tx(tx, player_id)?;
            Ok(F6DttSpinReceipt {
                new_cd_count: rem_cd,
                state,
            })
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn f6_dtt_claim_point_reward_atomic(
        &self,
        player_id: i64,
        reward_idx: u8,
        required_point: u32,
        reward_sku: &str,
        reward_grant: ItemGrant,
        reward_qty: u32,
        key: &str,
        now: i64,
    ) -> Result<F6DttStateRow> {
        idempotency_key(key)?;
        sku(reward_sku)?;
        if reward_idx >= 4 || reward_qty == 0 {
            return Err(Error::InvalidInput);
        }
        let bit = 1u8 << reward_idx;
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_dtt_claim_point",
            "player_id": player_id,
            "reward_idx": reward_idx,
            "reward_sku": reward_sku,
        }));
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let st = Self::read_f6_dtt_state_tx(tx, player_id)?;
            if st.my_point < required_point {
                return Err(Error::InsufficientFunds);
            }
            if (st.claimed_mask & bit) != 0 {
                return Err(Error::Conflict);
            }
            let new_mask = st.claimed_mask | bit;
            tx.execute(
                "UPDATE f6_dtt_state SET claimed_mask = ?2, updated_at_utc = ?3 WHERE player_id = ?1",
                params![player_id, i64::from(new_mask), now],
            )?;
            let _ = inventory::grant_item(tx, player_id, reward_sku, reward_grant, reward_qty, now);
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, 0),
                None,
                Some(reward_sku),
                now,
            )?;
            Self::read_f6_dtt_state_tx(tx, player_id)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn f6_dtt_buy_season_shop_atomic(
        &self,
        player_id: i64,
        shop_uid: u32,
        price_season_point: u32,
        reward_sku: &str,
        reward_grant: ItemGrant,
        reward_qty: u32,
        key: &str,
        now: i64,
    ) -> Result<F6DttStateRow> {
        idempotency_key(key)?;
        sku(reward_sku)?;
        if reward_qty == 0 {
            return Err(Error::InvalidInput);
        }
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_dtt_season_buy",
            "player_id": player_id,
            "shop_uid": shop_uid,
            "price": price_season_point,
        }));
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let st = Self::read_f6_dtt_state_tx(tx, player_id)?;
            if st.season_point < price_season_point {
                return Err(Error::InsufficientFunds);
            }
            if st.purchased_shop_uids.contains(&shop_uid) {
                return Err(Error::Conflict);
            }
            let new_sp = st.season_point - price_season_point;
            tx.execute(
                "UPDATE f6_dtt_state SET season_point = ?2, updated_at_utc = ?3 WHERE player_id = ?1",
                params![player_id, i64::from(new_sp), now],
            )?;
            tx.execute(
                "INSERT INTO f6_dtt_season_purchases(player_id, shop_uid, purchased_at_utc)
                 VALUES (?1, ?2, ?3)",
                params![player_id, i64::from(shop_uid), now],
            )?;
            let _ = inventory::grant_item(tx, player_id, reward_sku, reward_grant, reward_qty, now);
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, 0),
                None,
                Some(reward_sku),
                now,
            )?;
            Self::read_f6_dtt_state_tx(tx, player_id)
        })
    }

    /// F6-08 TimeStop (`C->S 722 -> S->C 317`): atomically consumes 1 TimeStop item
    /// (`77_173`) and upgrades a matching active timed item (`expires_at IS NOT NULL`)
    /// in `player_inventory` to `grant_kind = 'permanent', expires_at = NULL`.
    pub fn f6_timestop_make_permanent_atomic(
        &self,
        player_id: i64,
        timestop_skus: &[String],
        target_skus: &[String],
        key: &str,
        now: i64,
    ) -> Result<String> {
        idempotency_key(key)?;
        if timestop_skus.is_empty() || target_skus.is_empty() {
            return Err(Error::InvalidInput);
        }
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_timestop_permanent",
            "player_id": player_id,
            "target_skus": target_skus,
        }));
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            // 1. Locate an active timed non-stackable row matching `target_skus`.
            let mut matched_sku: Option<String> = None;
            for cand in target_skus {
                let row: Option<(String, Option<i64>)> = tx
                    .query_row(
                        "SELECT grant_kind, expires_at FROM player_inventory
                         WHERE player_id = ?1 AND sku_id = ?2 AND quantity >= 1",
                        params![player_id, cand],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                if let Some((grant_kind, Some(exp))) = row
                    && grant_kind != "stackable"
                    && exp > now
                {
                    matched_sku = Some(cand.clone());
                    break;
                }
            }
            let Some(target_sku) = matched_sku else {
                return Err(Error::Conflict);
            };
            // 2. Atomically consume 1 TimeStop item (rolls back everything if missing).
            Self::consume_candidate_skus_tx(tx, player_id, timestop_skus, 1, now)?;
            // 3. Upgrade the timed target item to permanent in-place.
            tx.execute(
                "UPDATE player_inventory
                 SET grant_kind = 'permanent', expires_at = NULL, updated_at = ?3
                 WHERE player_id = ?1 AND sku_id = ?2",
                params![player_id, &target_sku, now],
            )?;
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, 0),
                None,
                Some(&target_sku),
                now,
            )?;
            Ok(target_sku)
        })
    }

    /// F6-09 Battle Pass (`CAPass`): add pass points inside an existing transaction
    /// (called on match completion and daily mission claims).
    pub(crate) fn f6_capass_add_points_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        season_id: u32,
        delta_points: u32,
        now: i64,
    ) -> Result<u32> {
        tx.execute(
            "INSERT OR IGNORE INTO f6_capass_state(player_id, season_id, pass_points, has_plus, updated_at_utc)
             VALUES (?1, ?2, 0, 0, ?3)",
            params![player_id, i64::from(season_id), now],
        )?;
        if delta_points > 0 {
            tx.execute(
                "UPDATE f6_capass_state
                 SET pass_points = pass_points + ?3, updated_at_utc = ?4
                 WHERE player_id = ?1 AND season_id = ?2",
                params![
                    player_id,
                    i64::from(season_id),
                    i64::from(delta_points),
                    now
                ],
            )?;
        }
        let pts: i64 = tx.query_row(
            "SELECT pass_points FROM f6_capass_state WHERE player_id = ?1 AND season_id = ?2",
            params![player_id, i64::from(season_id)],
            |r| r.get(0),
        )?;
        Ok(u32::try_from(pts.max(0)).unwrap_or(u32::MAX))
    }

    fn read_f6_capass_snapshot_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        season_id: u32,
        now: i64,
    ) -> Result<F6CaPassSnapshot> {
        tx.execute(
            "INSERT OR IGNORE INTO f6_capass_state(player_id, season_id, pass_points, has_plus, updated_at_utc)
             VALUES (?1, ?2, 0, 0, ?3)",
            params![player_id, i64::from(season_id), now],
        )?;
        let (pass_points, has_plus): (i64, i64) = tx.query_row(
            "SELECT pass_points, has_plus FROM f6_capass_state WHERE player_id = ?1 AND season_id = ?2",
            params![player_id, i64::from(season_id)],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let mut claims_stmt = tx.prepare(
            "SELECT point_item_sn, claimed_at_utc FROM f6_capass_claims
             WHERE player_id = ?1 AND season_id = ?2 ORDER BY point_item_sn",
        )?;
        let claimed_sns: Vec<(u32, i64)> = claims_stmt
            .query_map(params![player_id, i64::from(season_id)], |r| {
                let sn: i64 = r.get(0)?;
                let at: i64 = r.get(1)?;
                Ok((u32::try_from(sn.max(0)).unwrap_or(0), at))
            })?
            .collect::<std::result::Result<_, _>>()?;
        let mut shop_stmt = tx.prepare(
            "SELECT shop_uid, bought_count, last_bought_at_utc FROM f6_capass_shop_purchases
             WHERE player_id = ?1 AND season_id = ?2 ORDER BY shop_uid",
        )?;
        let shop_counts: Vec<(u32, u32, i64)> = shop_stmt
            .query_map(params![player_id, i64::from(season_id)], |r| {
                let uid: i64 = r.get(0)?;
                let cnt: i64 = r.get(1)?;
                let at: i64 = r.get(2)?;
                Ok((
                    u32::try_from(uid.max(0)).unwrap_or(0),
                    u32::try_from(cnt.max(0)).unwrap_or(0),
                    at,
                ))
            })?
            .collect::<std::result::Result<_, _>>()?;
        Ok(F6CaPassSnapshot {
            season_id,
            pass_points: u32::try_from(pass_points.max(0)).unwrap_or(u32::MAX),
            has_plus: has_plus != 0,
            claimed_sns,
            shop_counts,
        })
    }

    pub fn f6_capass_load_or_init(
        &self,
        player_id: i64,
        season_id: u32,
        now: i64,
    ) -> Result<F6CaPassSnapshot> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::read_f6_capass_snapshot_tx(tx, player_id, season_id, now)
        })
    }

    pub fn f6_capass_add_points(
        &self,
        player_id: i64,
        season_id: u32,
        delta_points: u32,
        now: i64,
    ) -> Result<F6CaPassSnapshot> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::f6_capass_add_points_tx(tx, player_id, season_id, delta_points, now)?;
            Self::read_f6_capass_snapshot_tx(tx, player_id, season_id, now)
        })
    }

    /// Atomically claim a Battle Pass point tier reward (`C->S 668 tag 3 -> S->C 661 tag 9`).
    #[allow(clippy::too_many_arguments)]
    pub fn f6_capass_claim_tier_atomic(
        &self,
        player_id: i64,
        season_id: u32,
        point_item_sn: u32,
        req_points: u32,
        requires_plus: bool,
        reward_sku: &str,
        reward_grant: ItemGrant,
        reward_qty: u32,
        key: &str,
        now: i64,
    ) -> Result<F6CaPassSnapshot> {
        idempotency_key(key)?;
        sku(reward_sku)?;
        if reward_qty == 0 {
            return Err(Error::InvalidInput);
        }
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_capass_claim",
            "player_id": player_id,
            "season_id": season_id,
            "point_item_sn": point_item_sn,
            "reward_sku": reward_sku,
        }));
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let snap = Self::read_f6_capass_snapshot_tx(tx, player_id, season_id, now)?;
            if snap.pass_points < req_points {
                return Err(Error::InsufficientFunds);
            }
            if requires_plus && !snap.has_plus {
                return Err(Error::InsufficientFunds);
            }
            if snap.claimed_sns.iter().any(|&(sn, _)| sn == point_item_sn) {
                return Err(Error::Conflict);
            }
            tx.execute(
                "INSERT INTO f6_capass_claims(player_id, season_id, point_item_sn, claimed_at_utc)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    player_id,
                    i64::from(season_id),
                    i64::from(point_item_sn),
                    now
                ],
            )?;
            let _ = inventory::grant_item(tx, player_id, reward_sku, reward_grant, reward_qty, now);
            Self::insert_ledger(
                tx,
                player_id,
                "admin_grant",
                key,
                &req_hash,
                (0, 0),
                None,
                Some(reward_sku),
                now,
            )?;
            Self::read_f6_capass_snapshot_tx(tx, player_id, season_id, now)
        })
    }

    /// Atomically purchase an item (or unlock Boom Pass Plus) in the CAPass Shop (`C->S 668 tag 2 -> S->C 661 tag 8`).
    /// When `coin_skus` is empty, deducts `price` in Lucci (`Vàng`); otherwise deducts `price` from `coin_skus` (`Xu Boom Pass`).
    #[allow(clippy::too_many_arguments)]
    pub fn f6_capass_shop_buy_atomic(
        &self,
        player_id: i64,
        season_id: u32,
        shop_uid: u32,
        req_points: u32,
        limit_count: u32,
        coin_skus: &[String],
        price: u32,
        reward_sku: Option<&str>,
        reward_grant: ItemGrant,
        reward_qty: u32,
        unlock_plus_pass: bool,
        key: &str,
        now: i64,
    ) -> Result<F6CaPassShopBuyReceipt> {
        idempotency_key(key)?;
        if let Some(rs) = reward_sku {
            sku(rs)?;
        }
        let req_hash = request_hash(&json!({
            "v": 1,
            "op": "f6_capass_shop_buy",
            "player_id": player_id,
            "season_id": season_id,
            "shop_uid": shop_uid,
            "price": price,
            "unlock_plus": unlock_plus_pass,
        }));
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let snap = Self::read_f6_capass_snapshot_tx(tx, player_id, season_id, now)?;
            if snap.pass_points < req_points {
                return Err(Error::InsufficientFunds);
            }
            let prev_bought = snap
                .shop_counts
                .iter()
                .find(|&&(uid, _, _)| uid == shop_uid)
                .map_or(0, |&(_, c, _)| c);
            if limit_count > 0 && prev_bought >= limit_count {
                return Err(Error::Conflict);
            }
            if unlock_plus_pass && snap.has_plus {
                return Err(Error::Conflict);
            }
            let mut new_lucci: Option<i64> = None;
            if coin_skus.is_empty() {
                if price > 0 {
                    let profile = Self::read_profile(tx, player_id)?;
                    let cost = i64::from(price);
                    if profile.lucci < cost {
                        return Err(Error::InsufficientFunds);
                    }
                    let updated_lucci = profile.lucci - cost;
                    tx.execute(
                        "UPDATE player_profiles SET lucci = ?2, version = version + 1 WHERE player_id = ?1",
                        params![player_id, updated_lucci],
                    )?;
                    new_lucci = Some(updated_lucci);
                }
            } else if price > 0 {
                Self::consume_candidate_skus_tx(tx, player_id, coin_skus, price, now)?;
            }
            if unlock_plus_pass {
                tx.execute(
                    "UPDATE f6_capass_state SET has_plus = 1, updated_at_utc = ?3
                     WHERE player_id = ?1 AND season_id = ?2",
                    params![player_id, i64::from(season_id), now],
                )?;
            }
            if let Some(rs) = reward_sku
                && reward_qty > 0
            {
                let _ = inventory::grant_item(tx, player_id, rs, reward_grant, reward_qty, now);
            }
            tx.execute(
                "INSERT INTO f6_capass_shop_purchases(player_id, season_id, shop_uid, bought_count, last_bought_at_utc)
                 VALUES (?1, ?2, ?3, 1, ?4)
                 ON CONFLICT(player_id, season_id, shop_uid)
                 DO UPDATE SET bought_count = bought_count + 1, last_bought_at_utc = excluded.last_bought_at_utc",
                params![player_id, i64::from(season_id), i64::from(shop_uid), now],
            )?;
            let lucci_delta = if coin_skus.is_empty() {
                -i64::from(price)
            } else {
                0
            };
            Self::insert_ledger(
                tx,
                player_id,
                "shop_purchase",
                key,
                &req_hash,
                (0, lucci_delta),
                None,
                reward_sku.or(Some("f6-capass-plus")),
                now,
            )?;
            let updated_snap = Self::read_f6_capass_snapshot_tx(tx, player_id, season_id, now)?;
            Ok(F6CaPassShopBuyReceipt {
                snapshot: updated_snap,
                new_bought_count: prev_bought + 1,
                new_lucci,
            })
        })
    }

    /// F6-10A MagicBookMarket: list player's MagicBook bag, seeding starter tradable books once
    /// if the player has never owned or listed any MagicBook before.
    pub fn f6_magicbook_list_bag_or_seed(
        &self,
        player_id: i64,
        starter_books: &[(u32, u32, u32)],
        now: i64,
    ) -> Result<Vec<F6MagicBookRow>> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let bag_cnt: i64 = tx.query_row(
                "SELECT COUNT(*) FROM f6_player_magic_books WHERE player_id = ?1",
                params![player_id],
                |r| r.get(0),
            )?;
            let listing_cnt: i64 = tx.query_row(
                "SELECT COUNT(*) FROM f6_magic_book_listings WHERE seller_player_id = ?1",
                params![player_id],
                |r| r.get(0),
            )?;
            if bag_cnt == 0 && listing_cnt == 0 {
                for &(mat1, mat2, res) in starter_books {
                    tx.execute(
                        "INSERT INTO f6_player_magic_books(
                           player_id, mat1_item_id, mat2_item_id, result_item_id,
                           tradable, qty_or_level, created_at_utc
                         ) VALUES (?1, ?2, ?3, ?4, 1, 1, ?5)",
                        params![
                            player_id,
                            i64::from(mat1),
                            i64::from(mat2),
                            i64::from(res),
                            now
                        ],
                    )?;
                }
            }
            let mut stmt = tx.prepare(
                "SELECT uid, mat1_item_id, mat2_item_id, result_item_id, tradable, qty_or_level, created_at_utc
                 FROM f6_player_magic_books
                 WHERE player_id = ?1
                 ORDER BY uid ASC",
            )?;
            let rows = stmt.query_map(params![player_id], |r| {
                Ok(F6MagicBookRow {
                    uid: u32::try_from(r.get::<_, i64>(0)?).unwrap_or(0),
                    mat1_item_id: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                    mat2_item_id: u32::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                    result_item_id: u32::try_from(r.get::<_, i64>(3)?).unwrap_or(0),
                    tradable: r.get::<_, i64>(4)? != 0,
                    qty_or_level: u32::try_from(r.get::<_, i64>(5)?).unwrap_or(1),
                    created_at_utc: r.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn f6_magicbook_player_cash(&self, player_id: i64, now: i64) -> Result<u64> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::read_cash(tx, player_id)
        })
    }

    pub fn f6_magicbook_active_listings(
        &self,
        filter_item_ids: Option<&[u32]>,
    ) -> Result<Vec<F6MagicBookListingRow>> {
        let mut stmt = self.db.prepare(
            "SELECT id, seller_player_id, seller_name, book_uid,
                    mat1_item_id, mat2_item_id, result_item_id, qty_or_level, price_cash
             FROM f6_magic_book_listings
             WHERE status = 'active'
             ORDER BY id DESC
             LIMIT 100",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(F6MagicBookListingRow {
                id: u32::try_from(r.get::<_, i64>(0)?).unwrap_or(0),
                seller_player_id: r.get(1)?,
                seller_name: r.get(2)?,
                book_uid: u32::try_from(r.get::<_, i64>(3)?).unwrap_or(0),
                mat1_item_id: u32::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
                mat2_item_id: u32::try_from(r.get::<_, i64>(5)?).unwrap_or(0),
                result_item_id: u32::try_from(r.get::<_, i64>(6)?).unwrap_or(0),
                qty_or_level: u32::try_from(r.get::<_, i64>(7)?).unwrap_or(1),
                price_cash: u32::try_from(r.get::<_, i64>(8)?).unwrap_or(0),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            let item = row?;
            if let Some(allowed) = filter_item_ids
                && !allowed.is_empty()
                && !allowed.contains(&item.result_item_id)
            {
                continue;
            }
            out.push(item);
        }
        Ok(out)
    }

    /// Atomically remove a tradable MagicBook from seller's bag and list it on the market (`C->S 609`).
    pub fn f6_magicbook_register_atomic(
        &self,
        seller_id: i64,
        book_uid: u32,
        price_cash: u32,
        allowed_prices: &[u32],
        now: i64,
    ) -> Result<F6MagicBookListingRow> {
        if !allowed_prices.contains(&price_cash) {
            return Err(Error::InvalidInput);
        }
        self.economy_tx(now, |tx| {
            Self::active_player(tx, seller_id, now)?;
            let seller_name: String = tx.query_row(
                "SELECT display_name FROM players WHERE id = ?1",
                params![seller_id],
                |r| r.get(0),
            )?;
            let book: Option<(i64, i64, i64, i64)> = tx
                .query_row(
                    "SELECT mat1_item_id, mat2_item_id, result_item_id, qty_or_level
                     FROM f6_player_magic_books
                     WHERE uid = ?1 AND player_id = ?2 AND tradable = 1",
                    params![i64::from(book_uid), seller_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let (mat1, mat2, res_id, qty_or_level) = book.ok_or(Error::InvalidInput)?;
            let deleted = tx.execute(
                "DELETE FROM f6_player_magic_books
                 WHERE uid = ?1 AND player_id = ?2 AND tradable = 1",
                params![i64::from(book_uid), seller_id],
            )?;
            if deleted != 1 {
                return Err(Error::Conflict);
            }
            tx.execute(
                "INSERT INTO f6_magic_book_listings(
                   seller_player_id, seller_name, book_uid, mat1_item_id, mat2_item_id,
                   result_item_id, qty_or_level, price_cash, status, created_at_utc
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'active', ?9)",
                params![
                    seller_id,
                    &seller_name,
                    i64::from(book_uid),
                    mat1,
                    mat2,
                    res_id,
                    qty_or_level,
                    i64::from(price_cash),
                    now,
                ],
            )?;
            let listing_id = u32::try_from(tx.last_insert_rowid()).unwrap_or(0);
            Ok(F6MagicBookListingRow {
                id: listing_id,
                seller_player_id: seller_id,
                seller_name,
                book_uid,
                mat1_item_id: u32::try_from(mat1).unwrap_or(0),
                mat2_item_id: u32::try_from(mat2).unwrap_or(0),
                result_item_id: u32::try_from(res_id).unwrap_or(0),
                qty_or_level: u32::try_from(qty_or_level).unwrap_or(1),
                price_cash,
            })
        })
    }

    /// Atomically buy an active MagicBook listing (`C->S 610`).
    /// Prevents double-buy, self-buy, duplicate bound ownership, and insufficient cash.
    pub fn f6_magicbook_buy_atomic(
        &mut self,
        buyer_id: i64,
        listing_id: u32,
        expected_result_item_id: u32,
        now: i64,
    ) -> std::result::Result<F6MagicBookBuyReceipt, F6MagicBookBuyError> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| F6MagicBookBuyError::Storage)?;
        let res = (|| -> std::result::Result<F6MagicBookBuyReceipt, F6MagicBookBuyError> {
            Self::active_player(&tx, buyer_id, now).map_err(|_| F6MagicBookBuyError::Storage)?;
            let buyer_name: String = tx
                .query_row(
                    "SELECT display_name FROM players WHERE id = ?1",
                    params![buyer_id],
                    |r| r.get(0),
                )
                .map_err(|_| F6MagicBookBuyError::Storage)?;
            let row: Option<(i64, i64, i64, i64, i64, i64)> = tx
                .query_row(
                    "SELECT seller_player_id, mat1_item_id, mat2_item_id, result_item_id,
                            qty_or_level, price_cash
                     FROM f6_magic_book_listings
                     WHERE id = ?1 AND status = 'active'",
                    params![i64::from(listing_id)],
                    |r| {
                        Ok((
                            r.get(0)?,
                            r.get(1)?,
                            r.get(2)?,
                            r.get(3)?,
                            r.get(4)?,
                            r.get(5)?,
                        ))
                    },
                )
                .optional()
                .map_err(|_| F6MagicBookBuyError::Storage)?;
            let (seller_id, mat1, mat2, res_id, qty_or_level, price_cash_i64) =
                row.ok_or(F6MagicBookBuyError::AlreadySold)?;
            if expected_result_item_id != 0 && res_id != i64::from(expected_result_item_id) {
                return Err(F6MagicBookBuyError::AlreadySold);
            }
            if seller_id == buyer_id {
                return Err(F6MagicBookBuyError::SelfBuy);
            }
            let already_bound: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM f6_player_magic_books
                     WHERE player_id = ?1 AND mat1_item_id = ?2 AND mat2_item_id = ?3
                       AND result_item_id = ?4 AND tradable = 0",
                    params![buyer_id, mat1, mat2, res_id],
                    |r| r.get(0),
                )
                .map_err(|_| F6MagicBookBuyError::Storage)?;
            if already_bound > 0 {
                return Err(F6MagicBookBuyError::AlreadyHave);
            }
            let price_cash =
                u64::try_from(price_cash_i64).map_err(|_| F6MagicBookBuyError::Storage)?;
            let buyer_cash =
                Self::read_cash(&tx, buyer_id).map_err(|_| F6MagicBookBuyError::Storage)?;
            if buyer_cash < price_cash {
                return Err(F6MagicBookBuyError::InsufficientCash);
            }
            let seller_cash =
                Self::read_cash(&tx, seller_id).map_err(|_| F6MagicBookBuyError::Storage)?;
            let seller_new_cash = seller_cash
                .checked_add(price_cash)
                .filter(|&v| v <= ECONOMY_AMOUNT_MAX)
                .ok_or(F6MagicBookBuyError::Storage)?;
            let buyer_new_cash = buyer_cash - price_cash;

            let updated = tx
                .execute(
                    "UPDATE f6_magic_book_listings
                     SET status = 'sold', buyer_player_id = ?2, sold_at_utc = ?3
                     WHERE id = ?1 AND status = 'active'",
                    params![i64::from(listing_id), buyer_id, now],
                )
                .map_err(|_| F6MagicBookBuyError::Storage)?;
            if updated != 1 {
                return Err(F6MagicBookBuyError::AlreadySold);
            }

            Self::write_cash(&tx, buyer_id, buyer_new_cash, now)
                .map_err(|_| F6MagicBookBuyError::Storage)?;
            Self::write_cash(&tx, seller_id, seller_new_cash, now)
                .map_err(|_| F6MagicBookBuyError::Storage)?;

            tx.execute(
                "INSERT INTO f6_player_magic_books(
                   player_id, mat1_item_id, mat2_item_id, result_item_id,
                   tradable, qty_or_level, created_at_utc
                 ) VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
                params![buyer_id, mat1, mat2, res_id, qty_or_level, now],
            )
            .map_err(|_| F6MagicBookBuyError::Storage)?;
            let new_book_uid = u32::try_from(tx.last_insert_rowid()).unwrap_or(0);

            tx.execute(
                "INSERT INTO f6_magic_book_sales_inbox(
                   seller_player_id, result_item_id, price_cash, buyer_name, delivered, created_at_utc
                 ) VALUES (?1, ?2, ?3, ?4, 0, ?5)",
                params![seller_id, res_id, price_cash_i64, &buyer_name, now],
            )
            .map_err(|_| F6MagicBookBuyError::Storage)?;

            Ok(F6MagicBookBuyReceipt {
                seller_player_id: seller_id,
                buyer_name,
                bought_book: F6MagicBookRow {
                    uid: new_book_uid,
                    mat1_item_id: u32::try_from(mat1).unwrap_or(0),
                    mat2_item_id: u32::try_from(mat2).unwrap_or(0),
                    result_item_id: u32::try_from(res_id).unwrap_or(0),
                    tradable: false,
                    qty_or_level: u32::try_from(qty_or_level).unwrap_or(1),
                    created_at_utc: now,
                },
                price_cash: u32::try_from(price_cash).unwrap_or(0),
                buyer_new_cash,
                seller_new_cash,
            })
        })();
        match res {
            Ok(receipt) => {
                tx.commit().map_err(|_| F6MagicBookBuyError::Storage)?;
                Ok(receipt)
            }
            Err(err) => {
                let _ = tx.rollback();
                Err(err)
            }
        }
    }

    pub fn f6_magicbook_pop_sales_inbox(
        &self,
        seller_id: i64,
        now: i64,
    ) -> Result<Vec<F6MagicBookSaleInboxRow>> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, seller_id, now)?;
            let mut stmt = tx.prepare(
                "SELECT id, result_item_id, price_cash, buyer_name
                 FROM f6_magic_book_sales_inbox
                 WHERE seller_player_id = ?1 AND delivered = 0
                 ORDER BY id ASC",
            )?;
            let rows = stmt.query_map(params![seller_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    F6MagicBookSaleInboxRow {
                        result_item_id: u32::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                        price_cash: u32::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                        buyer_name: r.get(3)?,
                    },
                ))
            })?;
            let mut ids = Vec::new();
            let mut out = Vec::new();
            for row in rows {
                let (id, item) = row?;
                ids.push(id);
                out.push(item);
            }
            drop(stmt);
            for id in ids {
                tx.execute(
                    "UPDATE f6_magic_book_sales_inbox SET delivered = 1 WHERE id = ?1",
                    params![id],
                )?;
            }
            Ok(out)
        })
    }

    /// F6-10B Exchange (`CExchangeStage`): single-transaction atomic 2-player swap of Lucci & items.
    /// Zero dupe possible: any validation error rolls back both sides completely.
    #[allow(clippy::too_many_arguments)]
    pub fn f6_exchange_trade_atomic(
        &mut self,
        room_id: u32,
        player_a_id: i64,
        a_lucci: u32,
        a_items: &[F6ExchangeTradeItem],
        player_b_id: i64,
        b_lucci: u32,
        b_items: &[F6ExchangeTradeItem],
        now: i64,
    ) -> std::result::Result<F6ExchangeTradeReceipt, F6ExchangeTradeError> {
        if player_a_id == player_b_id {
            return Err(F6ExchangeTradeError::SelfTrade);
        }
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| F6ExchangeTradeError::Storage)?;
        let res = (|| -> std::result::Result<F6ExchangeTradeReceipt, F6ExchangeTradeError> {
            Self::active_player(&tx, player_a_id, now)
                .map_err(|_| F6ExchangeTradeError::Storage)?;
            Self::active_player(&tx, player_b_id, now)
                .map_err(|_| F6ExchangeTradeError::Storage)?;
            let prof_a =
                Self::read_profile(&tx, player_a_id).map_err(|_| F6ExchangeTradeError::Storage)?;
            let prof_b =
                Self::read_profile(&tx, player_b_id).map_err(|_| F6ExchangeTradeError::Storage)?;

            let a_offer_lucci = i64::from(a_lucci);
            let b_offer_lucci = i64::from(b_lucci);
            if prof_a.lucci < a_offer_lucci || prof_b.lucci < b_offer_lucci {
                return Err(F6ExchangeTradeError::IllegalLucci);
            }
            let a_new_lucci = prof_a
                .lucci
                .checked_sub(a_offer_lucci)
                .and_then(|v| v.checked_add(b_offer_lucci))
                .ok_or(F6ExchangeTradeError::IllegalLucci)?;
            let b_new_lucci = prof_b
                .lucci
                .checked_sub(b_offer_lucci)
                .and_then(|v| v.checked_add(a_offer_lucci))
                .ok_or(F6ExchangeTradeError::IllegalLucci)?;

            // Resolve & validate offered items for both sides BEFORE any mutation.
            let plan_side = |owner_id: i64,
                             recv_id: i64,
                             items: &[F6ExchangeTradeItem]|
             -> std::result::Result<
                Vec<(String, ItemGrant, u32)>,
                F6ExchangeTradeError,
            > {
                let mut avail: std::collections::BTreeMap<String, i64> =
                    std::collections::BTreeMap::new();
                let mut plan = Vec::with_capacity(items.len());
                for item in items {
                    if item.qty == 0 {
                        return Err(F6ExchangeTradeError::MissingItem);
                    }
                    let need = i64::from(item.qty);
                    let mut chosen_sku = None;
                    for cand in &item.candidate_skus {
                        let cur = if let Some(&v) = avail.get(cand) {
                            v
                        } else {
                            let v = inventory::read_item(&tx, owner_id, cand, now)
                                .map_err(|_| F6ExchangeTradeError::Storage)?
                                .filter(|row| row.active)
                                .map_or(0, |row| row.quantity);
                            avail.insert(cand.clone(), v);
                            v
                        };
                        if cur >= need {
                            avail.insert(cand.clone(), cur - need);
                            chosen_sku = Some(cand.clone());
                            break;
                        }
                    }
                    let sku_id = chosen_sku.ok_or(F6ExchangeTradeError::MissingItem)?;
                    if matches!(item.grant, ItemGrant::Permanent) {
                        let recv_has = inventory::read_item(&tx, recv_id, &sku_id, now)
                            .map_err(|_| F6ExchangeTradeError::Storage)?
                            .is_some_and(|row| row.active);
                        if recv_has {
                            return Err(F6ExchangeTradeError::AlreadyHave);
                        }
                    }
                    plan.push((sku_id, item.grant, item.qty));
                }
                Ok(plan)
            };

            let plan_a_to_b = plan_side(player_a_id, player_b_id, a_items)?;
            let plan_b_to_a = plan_side(player_b_id, player_a_id, b_items)?;

            // Apply deductions from both senders first.
            let deduct = |owner_id: i64,
                          plan: &[(String, ItemGrant, u32)]|
             -> std::result::Result<(), F6ExchangeTradeError> {
                for (sku_id, _, qty) in plan {
                    let cur_qty: i64 = tx
                        .query_row(
                            "SELECT quantity FROM player_inventory
                             WHERE player_id = ?1 AND sku_id = ?2",
                            params![owner_id, sku_id],
                            |r| r.get(0),
                        )
                        .map_err(|_| F6ExchangeTradeError::MissingItem)?;
                    let new_qty = cur_qty - i64::from(*qty);
                    if new_qty < 0 {
                        return Err(F6ExchangeTradeError::MissingItem);
                    }
                    if new_qty > 0 {
                        tx.execute(
                            "UPDATE player_inventory SET quantity = ?3, updated_at = ?4
                             WHERE player_id = ?1 AND sku_id = ?2",
                            params![owner_id, sku_id, new_qty, now],
                        )
                        .map_err(|_| F6ExchangeTradeError::Storage)?;
                    } else {
                        tx.execute(
                            "DELETE FROM player_equipped WHERE player_id = ?1 AND sku_id = ?2",
                            params![owner_id, sku_id],
                        )
                        .map_err(|_| F6ExchangeTradeError::Storage)?;
                        tx.execute(
                            "DELETE FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2",
                            params![owner_id, sku_id],
                        )
                        .map_err(|_| F6ExchangeTradeError::Storage)?;
                    }
                }
                Ok(())
            };
            deduct(player_a_id, &plan_a_to_b)?;
            deduct(player_b_id, &plan_b_to_a)?;

            // Apply grants to both recipients.
            for (sku_id, grant, qty) in &plan_a_to_b {
                inventory::grant_item(&tx, player_b_id, sku_id, *grant, *qty, now)
                    .map_err(|_| F6ExchangeTradeError::Storage)?;
            }
            for (sku_id, grant, qty) in &plan_b_to_a {
                inventory::grant_item(&tx, player_a_id, sku_id, *grant, *qty, now)
                    .map_err(|_| F6ExchangeTradeError::Storage)?;
            }

            // Update Lucci on both profiles.
            if a_new_lucci != prof_a.lucci {
                tx.execute(
                    "UPDATE player_profiles SET lucci = ?2, version = version + 1 WHERE player_id = ?1",
                    params![player_a_id, a_new_lucci],
                )
                .map_err(|_| F6ExchangeTradeError::Storage)?;
            }
            if b_new_lucci != prof_b.lucci {
                tx.execute(
                    "UPDATE player_profiles SET lucci = ?2, version = version + 1 WHERE player_id = ?1",
                    params![player_b_id, b_new_lucci],
                )
                .map_err(|_| F6ExchangeTradeError::Storage)?;
            }

            let a_json = serde_json::to_string(
                &a_items
                    .iter()
                    .map(|i| (i.sys_item_id, i.qty))
                    .collect::<Vec<_>>(),
            )
            .unwrap_or_else(|_| "[]".into());
            let b_json = serde_json::to_string(
                &b_items
                    .iter()
                    .map(|i| (i.sys_item_id, i.qty))
                    .collect::<Vec<_>>(),
            )
            .unwrap_or_else(|_| "[]".into());
            tx.execute(
                "INSERT INTO f6_exchange_trades(
                   room_id, player_a_id, player_b_id, a_lucci, b_lucci,
                   a_items_json, b_items_json, completed_at_utc
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    i64::from(room_id),
                    player_a_id,
                    player_b_id,
                    a_offer_lucci,
                    b_offer_lucci,
                    &a_json,
                    &b_json,
                    now
                ],
            )
            .map_err(|_| F6ExchangeTradeError::Storage)?;

            Ok(F6ExchangeTradeReceipt {
                a_new_lucci,
                b_new_lucci,
            })
        })();
        match res {
            Ok(receipt) => {
                tx.commit().map_err(|_| F6ExchangeTradeError::Storage)?;
                Ok(receipt)
            }
            Err(err) => {
                let _ = tx.rollback();
                Err(err)
            }
        }
    }

    /// F6-11A: Record a fresh 3-card LuckyCard post-match offer in SQLite (`f6_lucky_card_offers`).
    pub fn f6_luckycard_create_offer(
        &mut self,
        player_id: i64,
        round_tag: i64,
        cards_json: &str,
        now: i64,
    ) -> Result<i64> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        tx.execute(
            "INSERT INTO f6_lucky_card_offers(player_id, round_tag, cards_json, claimed_idx, created_at, claimed_at)
             VALUES (?1, ?2, ?3, NULL, ?4, NULL)",
            params![player_id, round_tag, cards_json, now],
        )?;
        let id = tx.last_insert_rowid();
        tx.commit()?;
        Ok(id)
    }

    /// F6-11A: Atomically claim the latest unclaimed LuckyCard offer for `player_id`.
    /// Returns `Ok(Some((offer_id, cards_json)))` on first claim, or `Ok(None)` if already claimed.
    pub fn f6_luckycard_claim_latest(
        &mut self,
        player_id: i64,
        card_idx: u8,
        now: i64,
    ) -> Result<Option<(i64, String)>> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        let found: Option<(i64, String)> = tx
            .query_row(
                "SELECT id, cards_json FROM f6_lucky_card_offers
                 WHERE player_id = ?1 AND claimed_idx IS NULL
                 ORDER BY id DESC LIMIT 1",
                params![player_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        let Some((id, cards_json)) = found else {
            return Ok(None);
        };
        let changed = tx.execute(
            "UPDATE f6_lucky_card_offers
             SET claimed_idx = ?2, claimed_at = ?3
             WHERE id = ?1 AND claimed_idx IS NULL",
            params![id, i64::from(card_idx), now],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        tx.commit()?;
        Ok(Some((id, cards_json)))
    }

    /// F6-11B: Load or initialize a player's `CAMarble` board state (`5` free starter dice).
    pub fn f6_camarble_load_or_init(
        &mut self,
        player_id: i64,
        board_id: u8,
        now: i64,
    ) -> Result<F6CaMarbleStateRow> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        tx.execute(
            "INSERT OR IGNORE INTO f6_camarble_state(
               player_id, board_id, tile_pos, lap_count, dice_left, last_dice, reward_flags, stars, updated_at
             ) VALUES (?1, ?2, 1, 0, 5, 1, 0, 0, ?3)",
            params![player_id, i64::from(board_id), now],
        )?;
        let row = tx.query_row(
            "SELECT tile_pos, lap_count, dice_left, last_dice, reward_flags, stars
             FROM f6_camarble_state WHERE player_id = ?1 AND board_id = ?2",
            params![player_id, i64::from(board_id)],
            |r| {
                Ok(F6CaMarbleStateRow {
                    board_id,
                    tile_pos: r.get::<_, i64>(0)?.clamp(1, 22) as u32,
                    lap_count: r.get::<_, i64>(1)?.max(0) as u32,
                    dice_left: r.get::<_, i64>(2)?.max(0) as u32,
                    last_dice: r.get::<_, i64>(3)?.clamp(1, 6) as u32,
                    reward_flags: r.get::<_, i64>(4)?.max(0) as u32,
                    stars: r.get::<_, i64>(5)?.clamp(0, 999) as u32,
                })
            },
        )?;
        tx.commit()?;
        Ok(row)
    }

    /// F6-11B: Award `+delta` free CAMarble dice (e.g., on match completion).
    pub fn f6_camarble_add_dice(
        &mut self,
        player_id: i64,
        board_id: u8,
        delta: u32,
        now: i64,
    ) -> Result<F6CaMarbleStateRow> {
        let _ = self.f6_camarble_load_or_init(player_id, board_id, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE f6_camarble_state
             SET dice_left = MIN(99, dice_left + ?3), updated_at = ?4
             WHERE player_id = ?1 AND board_id = ?2",
            params![player_id, i64::from(board_id), i64::from(delta), now],
        )?;
        tx.commit()?;
        self.f6_camarble_load_or_init(player_id, board_id, now)
    }

    /// F6-11B: Atomically consume 1 CAMarble dice, advance tile (`1..=22`), increment lap on wrap,
    /// and grant tile reward (Lucci + optional stackable item) in a single SQLite transaction.
    pub fn f6_camarble_roll_atomic(
        &mut self,
        player_id: i64,
        board_id: u8,
        dice_roll: u32,
        lucci_reward: i64,
        item_reward: Option<(&str, u32)>,
        now: i64,
    ) -> Result<Option<(F6CaMarbleStateRow, i64)>> {
        let roll = dice_roll.clamp(1, 6);
        let _ = self.f6_camarble_load_or_init(player_id, board_id, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        let (tile_pos, lap_count, dice_left, reward_flags, stars): (i64, i64, i64, i64, i64) = tx
            .query_row(
            "SELECT tile_pos, lap_count, dice_left, reward_flags, stars
                 FROM f6_camarble_state WHERE player_id = ?1 AND board_id = ?2",
            params![player_id, i64::from(board_id)],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        if dice_left <= 0 {
            return Ok(None);
        }
        let raw_next = tile_pos + i64::from(roll);
        let (new_tile, wrapped) = if raw_next > 22 {
            (((raw_next - 1) % 22) + 1, 1i64)
        } else {
            (raw_next, 0i64)
        };
        let new_lap = lap_count + wrapped;
        let new_dice = dice_left - 1;
        let new_stars = (stars + 1).min(999);
        tx.execute(
            "UPDATE f6_camarble_state
             SET tile_pos = ?3, lap_count = ?4, dice_left = ?5, last_dice = ?6,
                 stars = ?7, updated_at = ?8
             WHERE player_id = ?1 AND board_id = ?2",
            params![
                player_id,
                i64::from(board_id),
                new_tile,
                new_lap,
                new_dice,
                i64::from(roll),
                new_stars,
                now
            ],
        )?;
        let mut new_lucci = Self::read_profile(&tx, player_id)?.lucci;
        if lucci_reward > 0 {
            new_lucci = new_lucci.saturating_add(lucci_reward);
            tx.execute(
                "UPDATE player_profiles SET lucci = ?2, version = version + 1 WHERE player_id = ?1",
                params![player_id, new_lucci],
            )?;
        }
        if let Some((sku, qty)) = item_reward
            && qty > 0
        {
            inventory::grant_item(
                &tx,
                player_id,
                sku,
                ItemGrant::Stackable { max_stack: 9999 },
                qty,
                now,
            )?;
        }
        tx.commit()?;
        Ok(Some((
            F6CaMarbleStateRow {
                board_id,
                tile_pos: new_tile as u32,
                lap_count: new_lap as u32,
                dice_left: new_dice as u32,
                last_dice: roll,
                reward_flags: reward_flags.max(0) as u32,
                stars: new_stars as u32,
            },
            new_lucci,
        )))
    }

    /// F6-11B: Atomically claim a CAMarble milestone slot (`slot_idx` `0..=2`, anti-double-claim).
    pub fn f6_camarble_claim_milestone_atomic(
        &mut self,
        player_id: i64,
        board_id: u8,
        slot_idx: u8,
        lucci_reward: i64,
        item_reward: Option<(&str, u32)>,
        now: i64,
    ) -> Result<Option<(F6CaMarbleStateRow, i64)>> {
        if slot_idx > 2 {
            return Ok(None);
        }
        let bit = 1i64 << slot_idx;
        let _ = self.f6_camarble_load_or_init(player_id, board_id, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        let (tile_pos, lap_count, dice_left, last_dice, reward_flags, stars): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = tx.query_row(
            "SELECT tile_pos, lap_count, dice_left, last_dice, reward_flags, stars
             FROM f6_camarble_state WHERE player_id = ?1 AND board_id = ?2",
            params![player_id, i64::from(board_id)],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )?;
        if (reward_flags & bit) != 0 {
            return Ok(None);
        }
        let new_flags = reward_flags | bit;
        tx.execute(
            "UPDATE f6_camarble_state SET reward_flags = ?3, updated_at = ?4
             WHERE player_id = ?1 AND board_id = ?2",
            params![player_id, i64::from(board_id), new_flags, now],
        )?;
        let mut new_lucci = Self::read_profile(&tx, player_id)?.lucci;
        if lucci_reward > 0 {
            new_lucci = new_lucci.saturating_add(lucci_reward);
            tx.execute(
                "UPDATE player_profiles SET lucci = ?2, version = version + 1 WHERE player_id = ?1",
                params![player_id, new_lucci],
            )?;
        }
        if let Some((sku, qty)) = item_reward
            && qty > 0
        {
            inventory::grant_item(
                &tx,
                player_id,
                sku,
                ItemGrant::Stackable { max_stack: 9999 },
                qty,
                now,
            )?;
        }
        tx.commit()?;
        Ok(Some((
            F6CaMarbleStateRow {
                board_id,
                tile_pos: tile_pos.clamp(1, 22) as u32,
                lap_count: lap_count.max(0) as u32,
                dice_left: dice_left.max(0) as u32,
                last_dice: last_dice.clamp(1, 6) as u32,
                reward_flags: new_flags as u32,
                stars: stars.clamp(0, 999) as u32,
            },
            new_lucci,
        )))
    }

    /// F6-11C: Load or initialize a player's 5x5 Bingo card (`5` free starter draws).
    pub fn f6_bingo_load_or_init(&mut self, player_id: i64, now: i64) -> Result<F6BingoStateRow> {
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        tx.execute(
            "INSERT OR IGNORE INTO f6_bingo_state(
               player_id, drawn_mask, completed_lines_mask, draws_left, total_bingos, last_number, updated_at
             ) VALUES (?1, 0, 0, 5, 0, 0, ?2)",
            params![player_id, now],
        )?;
        let row = tx.query_row(
            "SELECT drawn_mask, completed_lines_mask, draws_left, total_bingos, last_number
             FROM f6_bingo_state WHERE player_id = ?1",
            params![player_id],
            |r| {
                Ok(F6BingoStateRow {
                    drawn_mask: r.get::<_, i64>(0)?.max(0) as u32,
                    completed_lines_mask: r.get::<_, i64>(1)?.max(0) as u32,
                    draws_left: r.get::<_, i64>(2)?.max(0) as u32,
                    total_bingos: r.get::<_, i64>(3)?.max(0) as u32,
                    last_number: r.get::<_, i64>(4)?.max(0) as u32,
                })
            },
        )?;
        tx.commit()?;
        Ok(row)
    }

    /// F6-11C: Award `+delta` free Bingo draws (e.g., on match completion).
    pub fn f6_bingo_add_draws(
        &mut self,
        player_id: i64,
        delta: u32,
        now: i64,
    ) -> Result<F6BingoStateRow> {
        let _ = self.f6_bingo_load_or_init(player_id, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE f6_bingo_state
             SET draws_left = MIN(99, draws_left + ?2), updated_at = ?3
             WHERE player_id = ?1",
            params![player_id, i64::from(delta), now],
        )?;
        tx.commit()?;
        self.f6_bingo_load_or_init(player_id, now)
    }

    /// F6-11C: Atomically consume 1 Bingo draw, mark an unmarked number `1..=25`,
    /// detect newly completed lines (5 rows, 5 cols, 2 diagonals), and grant Lucci/Items.
    pub fn f6_bingo_draw_atomic(
        &mut self,
        player_id: i64,
        seed: u64,
        now: i64,
    ) -> Result<Option<F6BingoDrawReceipt>> {
        const LINES: [u32; 12] = [
            0b00000_00000_00000_00000_11111, // row 0
            0b00000_00000_00000_11111_00000, // row 1
            0b00000_00000_11111_00000_00000, // row 2
            0b00000_11111_00000_00000_00000, // row 3
            0b11111_00000_00000_00000_00000, // row 4
            0b00001_00001_00001_00001_00001, // col 0
            0b00010_00010_00010_00010_00010, // col 1
            0b00100_00100_00100_00100_00100, // col 2
            0b01000_01000_01000_01000_01000, // col 3
            0b10000_10000_10000_10000_10000, // col 4
            0b10000_01000_00100_00010_00001, // diag 1
            0b00001_00010_00100_01000_10000, // diag 2
        ];
        let _ = self.f6_bingo_load_or_init(player_id, now)?;
        let tx = self
            .db
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Self::active_player(&tx, player_id, now)?;
        let (mut drawn_mask, mut lines_mask, draws_left, total_bingos): (i64, i64, i64, i64) = tx
            .query_row(
            "SELECT drawn_mask, completed_lines_mask, draws_left, total_bingos
                 FROM f6_bingo_state WHERE player_id = ?1",
            params![player_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        if draws_left <= 0 {
            return Ok(None);
        }
        // Reset full 5x5 card cleanly once all 25 cells are marked.
        if (drawn_mask as u32 & 0x01FF_FFFF) == 0x01FF_FFFF {
            drawn_mask = 0;
            lines_mask = 0;
        }
        let mut unmarked = Vec::with_capacity(25);
        for bit in 0..25u32 {
            if ((drawn_mask as u32) & (1u32 << bit)) == 0 {
                unmarked.push(bit);
            }
        }
        let chosen_bit = unmarked[(seed as usize) % unmarked.len()];
        let drawn_number = chosen_bit + 1;
        let new_drawn = (drawn_mask as u32) | (1u32 << chosen_bit);
        let mut new_lines_mask = lines_mask as u32;
        let mut newly_completed_lines = 0u32;
        for (idx, &mask) in LINES.iter().enumerate() {
            let lbit = 1u32 << idx;
            if (new_lines_mask & lbit) == 0 && (new_drawn & mask) == mask {
                new_lines_mask |= lbit;
                newly_completed_lines += 1;
            }
        }
        let new_draws_left = (draws_left - 1) as u32;
        let new_total_bingos = (total_bingos as u32) + newly_completed_lines;

        tx.execute(
            "UPDATE f6_bingo_state
             SET drawn_mask = ?2, completed_lines_mask = ?3, draws_left = ?4,
                 total_bingos = ?5, last_number = ?6, updated_at = ?7
             WHERE player_id = ?1",
            params![
                player_id,
                i64::from(new_drawn),
                i64::from(new_lines_mask),
                i64::from(new_draws_left),
                i64::from(new_total_bingos),
                i64::from(drawn_number),
                now
            ],
        )?;

        let lucci_reward: i64 = 1_000 + i64::from(newly_completed_lines) * 5_000;
        let new_lucci = Self::read_profile(&tx, player_id)?
            .lucci
            .saturating_add(lucci_reward);
        tx.execute(
            "UPDATE player_profiles SET lucci = ?2, version = version + 1 WHERE player_id = ?1",
            params![player_id, new_lucci],
        )?;
        let reward_item = if newly_completed_lines > 0 {
            ("kr-item-151705", 151_705u32, 1u32)
        } else {
            ("kr-item-150443", 150_443u32, 1u32)
        };
        inventory::grant_item(
            &tx,
            player_id,
            reward_item.0,
            ItemGrant::Stackable { max_stack: 9999 },
            reward_item.2,
            now,
        )?;
        tx.commit()?;
        Ok(Some(F6BingoDrawReceipt {
            state: F6BingoStateRow {
                drawn_mask: new_drawn,
                completed_lines_mask: new_lines_mask,
                draws_left: new_draws_left,
                total_bingos: new_total_bingos,
                last_number: drawn_number,
            },
            drawn_number,
            newly_completed_lines,
            lucci_reward,
            new_lucci,
            reward_sys_item_id: reward_item.1,
            reward_qty: reward_item.2,
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F6CaMarbleStateRow {
    pub board_id: u8,
    pub tile_pos: u32,
    pub lap_count: u32,
    pub dice_left: u32,
    pub last_dice: u32,
    pub reward_flags: u32,
    pub stars: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F6BingoStateRow {
    pub drawn_mask: u32,
    pub completed_lines_mask: u32,
    pub draws_left: u32,
    pub total_bingos: u32,
    pub last_number: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F6BingoDrawReceipt {
    pub state: F6BingoStateRow,
    pub drawn_number: u32,
    pub newly_completed_lines: u32,
    pub lucci_reward: i64,
    pub new_lucci: i64,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6MagicBookRow {
    pub uid: u32,
    pub mat1_item_id: u32,
    pub mat2_item_id: u32,
    pub result_item_id: u32,
    pub tradable: bool,
    pub qty_or_level: u32,
    pub created_at_utc: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6MagicBookListingRow {
    pub id: u32,
    pub seller_player_id: i64,
    pub seller_name: String,
    pub book_uid: u32,
    pub mat1_item_id: u32,
    pub mat2_item_id: u32,
    pub result_item_id: u32,
    pub qty_or_level: u32,
    pub price_cash: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6MagicBookBuyReceipt {
    pub seller_player_id: i64,
    pub buyer_name: String,
    pub bought_book: F6MagicBookRow,
    pub price_cash: u32,
    pub buyer_new_cash: u64,
    pub seller_new_cash: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6MagicBookSaleInboxRow {
    pub result_item_id: u32,
    pub price_cash: u32,
    pub buyer_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F6MagicBookBuyError {
    AlreadyHave,
    AlreadySold,
    SelfBuy,
    InsufficientCash,
    Storage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6ExchangeTradeItem {
    pub sys_item_id: u32,
    pub candidate_skus: Vec<String>,
    pub grant: ItemGrant,
    pub qty: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F6ExchangeTradeReceipt {
    pub a_new_lucci: i64,
    pub b_new_lucci: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F6ExchangeTradeError {
    SelfTrade,
    IllegalLucci,
    MissingItem,
    AlreadyHave,
    Storage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6CaPassSnapshot {
    pub season_id: u32,
    pub pass_points: u32,
    pub has_plus: bool,
    pub claimed_sns: Vec<(u32, i64)>,
    pub shop_counts: Vec<(u32, u32, i64)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6CaPassShopBuyReceipt {
    pub snapshot: F6CaPassSnapshot,
    pub new_bought_count: u32,
    pub new_lucci: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6DttStateRow {
    pub season_id: u32,
    pub my_point: u32,
    pub season_point: u32,
    pub claimed_mask: u8,
    pub lower_board: [u8; 8],
    pub high_board: [u8; 8],
    pub lower_lock_mask: u8,
    pub high_lock_mask: u8,
    pub spin_seq: u64,
    pub pcroom_refresh_left: u32,
    pub updated_at_utc: i64,
    pub purchased_shop_uids: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F6DttSpinReceipt {
    pub new_cd_count: u32,
    pub state: F6DttStateRow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F6CCFestaProfileRow {
    pub grade: u8,
    pub points: u32,
    pub wins: u32,
    pub play_count: u32,
    pub play_time_sec: u32,
    pub vote_tickets: u32,
    pub voted_map_id: Option<u32>,
    pub voted_type: u8,
}

impl Store {
    fn compute_f6_ccfesta_grade(points: u32) -> u8 {
        // KR 00967: 0x40BFC7..0x40C230 stores inclusive ceilings. The room
        // (0xDE48F0) displays ceiling + 1, except at the final Dan (110).
        const TIERS: [(u8, u32); 19] = [
            (1, 1),
            (2, 9),
            (3, 99),
            (4, 249),
            (5, 449),
            (6, 719),
            (7, 1049),
            (8, 1499),
            (9, 2249),
            (10, 3499),
            (101, 4999),
            (102, 6999),
            (103, 9499),
            (104, 12499),
            (105, 15999),
            (106, 19999),
            (107, 24999),
            (108, 29999),
            (109, 39999),
        ];
        TIERS
            .iter()
            .find(|(_, max)| points <= *max)
            .map_or(110, |&(grade, _)| grade)
    }

    fn read_f6_ccfesta_profile_tx(
        tx: &Transaction<'_>,
        player_id: i64,
        now: i64,
    ) -> Result<F6CCFestaProfileRow> {
        tx.execute(
            "INSERT OR IGNORE INTO f6_ccfesta_profiles
             (player_id, grade, points, wins, play_count, play_time_sec, vote_tickets, updated_at_utc)
             VALUES (?1, 1, 0, 0, 0, 0, 0, ?2)",
            params![player_id, now],
        )?;
        // Inventory is authoritative, including for legacy profiles seeded with three tickets.
        tx.execute(
            "UPDATE f6_ccfesta_profiles SET vote_tickets = COALESCE((
                SELECT quantity FROM player_inventory WHERE player_id = ?1 AND sku_id = ?2
                AND (expires_at IS NULL OR expires_at > ?3)
             ), 0) WHERE player_id = ?1",
            params![player_id, crate::f6_ccfesta::FESTA_VOTE_TICKET_SKU, now],
        )?;
        let (grade, points, wins, play_count, play_time_sec, vote_tickets): (
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        ) = tx.query_row(
            "SELECT grade, points, wins, play_count, play_time_sec, vote_tickets
             FROM f6_ccfesta_profiles WHERE player_id = ?1",
            params![player_id],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )?;
        // Repair pre-fix grades on first access without replaying a reward.
        let points = u32::try_from(points.max(0)).unwrap_or(u32::MAX);
        let expected_grade = Self::compute_f6_ccfesta_grade(points);
        if grade != i64::from(expected_grade) {
            tx.execute(
                "UPDATE f6_ccfesta_profiles SET grade = ?2 WHERE player_id = ?1",
                params![player_id, expected_grade],
            )?;
        }
        let vote_row: Option<(i64, i64)> = tx
            .query_row(
                "SELECT map_id, vote_type FROM f6_ccfesta_votes WHERE player_id = ?1",
                params![player_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(F6CCFestaProfileRow {
            grade: expected_grade,
            points,
            wins: u32::try_from(wins.max(0)).unwrap_or(u32::MAX),
            play_count: u32::try_from(play_count.max(0)).unwrap_or(u32::MAX),
            play_time_sec: u32::try_from(play_time_sec.max(0)).unwrap_or(u32::MAX),
            vote_tickets: u32::try_from(vote_tickets.max(0)).unwrap_or(u32::MAX),
            voted_map_id: vote_row.map(|(m, _)| u32::try_from(m.max(0)).unwrap_or(0)),
            voted_type: vote_row
                .map(|(_, t)| u8::try_from(t.clamp(0, 255)).unwrap_or(1))
                .unwrap_or(0),
        })
    }

    pub fn f6_ccfesta_load_or_init(&self, player_id: i64, now: i64) -> Result<F6CCFestaProfileRow> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            Self::read_f6_ccfesta_profile_tx(tx, player_id, now)
        })
    }

    pub fn f6_ccfesta_record_match(
        &self,
        player_id: i64,
        won: bool,
        duration_sec: u32,
        now: i64,
    ) -> Result<F6CCFestaProfileRow> {
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let cur = Self::read_f6_ccfesta_profile_tx(tx, player_id, now)?;
            let delta_pts: u32 = if won { 30 } else { 15 };
            let new_pts = cur.points.saturating_add(delta_pts);
            let new_grade = Self::compute_f6_ccfesta_grade(new_pts);
            let new_wins = cur.wins.saturating_add(u32::from(won));
            let new_plays = cur.play_count.saturating_add(1);
            let new_time = cur.play_time_sec.saturating_add(duration_sec);
            if cur.vote_tickets < 99 {
                inventory::grant_item(
                    tx,
                    player_id,
                    crate::f6_ccfesta::FESTA_VOTE_TICKET_SKU,
                    ItemGrant::Stackable { max_stack: 99 },
                    1,
                    now,
                )?;
            }
            tx.execute(
                "UPDATE f6_ccfesta_profiles
                 SET grade = ?2, points = ?3, wins = ?4, play_count = ?5,
                     play_time_sec = ?6, updated_at_utc = ?7
                 WHERE player_id = ?1",
                params![
                    player_id,
                    i64::from(new_grade),
                    i64::from(new_pts),
                    i64::from(new_wins),
                    i64::from(new_plays),
                    i64::from(new_time),
                    now,
                ],
            )?;
            Self::read_f6_ccfesta_profile_tx(tx, player_id, now)
        })
    }

    pub fn f6_ccfesta_vote_atomic(
        &self,
        player_id: i64,
        map_id: u32,
        vote_type: u8,
        now: i64,
    ) -> Result<F6CCFestaProfileRow> {
        if map_id == 0 {
            return Err(Error::InvalidInput);
        }
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let cur = Self::read_f6_ccfesta_profile_tx(tx, player_id, now)?;
            if cur.voted_map_id.is_some() {
                return Err(Error::Conflict);
            }
            if cur.vote_tickets == 0 {
                return Err(Error::InsufficientFunds);
            }
            Self::consume_candidate_skus_tx(
                tx,
                player_id,
                &[crate::f6_ccfesta::FESTA_VOTE_TICKET_SKU.to_owned()],
                1,
                now,
            )?;
            tx.execute(
                "INSERT INTO f6_ccfesta_votes(player_id, map_id, vote_type, voted_at_utc)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    player_id,
                    i64::from(map_id),
                    i64::from(vote_type.max(1)),
                    now
                ],
            )?;
            Self::read_f6_ccfesta_profile_tx(tx, player_id, now)
        })
    }

    pub fn f6_ccfesta_change_vote_atomic(
        &self,
        player_id: i64,
        new_map_id: u32,
        now: i64,
    ) -> Result<F6CCFestaProfileRow> {
        if new_map_id == 0 {
            return Err(Error::InvalidInput);
        }
        self.economy_tx(now, |tx| {
            Self::active_player(tx, player_id, now)?;
            let profile = Self::read_f6_ccfesta_profile_tx(tx, player_id, now)?;
            if profile.voted_map_id.is_none() {
                return Err(Error::Conflict);
            }
            tx.execute(
                "INSERT INTO f6_ccfesta_votes(player_id, map_id, vote_type, voted_at_utc)
                 VALUES (?1, ?2, 1, ?3)
                 ON CONFLICT(player_id) DO UPDATE SET map_id = ?2, voted_at_utc = ?3",
                params![player_id, i64::from(new_map_id), now],
            )?;
            Self::read_f6_ccfesta_profile_tx(tx, player_id, now)
        })
    }

    pub fn f6_ccfesta_vote_counts(&self, now: i64) -> Result<std::collections::BTreeMap<u32, u32>> {
        self.economy_tx(now, |tx| {
            let mut stmt =
                tx.prepare("SELECT map_id, COUNT(*) FROM f6_ccfesta_votes GROUP BY map_id")?;
            let mut out = std::collections::BTreeMap::new();
            let rows = stmt.query_map([], |r| {
                let m: i64 = r.get(0)?;
                let c: i64 = r.get(1)?;
                Ok((
                    u32::try_from(m.max(0)).unwrap_or(0),
                    u32::try_from(c.max(0)).unwrap_or(0),
                ))
            })?;
            for row in rows {
                let (m, c) = row?;
                if m > 0 {
                    out.insert(m, c);
                }
            }
            Ok(out)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{TEST_SERIAL, tests::fresh};
    use crate::f4_extended_policy::GiftCouponPolicy;

    const INIT_PW: &[u8] = b"test-only-password-one";

    #[test]
    fn f6_ccfesta_kr_promotion_boundaries_and_max_grade() {
        for (points, grade) in [
            (0, 1),
            (1, 1),
            (2, 2),
            (9, 2),
            (10, 3),
            (85, 3),
            (99, 3),
            (100, 4),
            (200, 4),
            (249, 4),
            (250, 5),
            (1000, 7),
            (3499, 10),
            (3500, 101),
            (39999, 109),
            (40000, 110),
            (u32::MAX, 110),
        ] {
            assert_eq!(
                Store::compute_f6_ccfesta_grade(points),
                grade,
                "{points} pts"
            );
        }
    }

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
    fn native_bag_capacity_rolls_back_whole_cart_and_ignores_replay() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let (_temp, store, player) = fresh();
        let id = player.player_id;
        store
            .admin_grant_lucci(&test_admin(), id, 10_000, "seed-bag", 110)
            .unwrap();
        let line = |item_key, bundle_quantity| NativeCartLine {
            rental_days: 0,
            item_key,
            bundle_quantity,
            lucci_cost: 100,
            cash_cost: 0,
        };
        let buy = |lines: &[NativeCartLine], key: &str| {
            store.purchase_native_lucci_cart(id, lines, key, 120)
        };
        let first = [line(1_601_684, 1), line(1_601_690, 1)];
        buy(&first, "initial").unwrap();
        assert_eq!(store.native_bag_pages(id, 121).unwrap(), 35);
        assert_eq!(
            buy(&[line(1_600_017, 1), line(1_601_824, 1)], "overflow"),
            Err(Error::InvalidInput)
        );
        assert_eq!(store.native_bag_pages(id, 121).unwrap(), 35);
        assert_eq!(bag_pages_for_key(1_700_008), 3);
        buy(&[line(1_700_008, 1)], "x3").unwrap();
        assert_eq!(store.native_bag_pages(id, 121).unwrap(), 38);
        assert_eq!(
            buy(&[line(1_600_017, 2)], "fill").unwrap().profile.lucci,
            9600
        );
        assert_eq!(buy(&first, "initial").unwrap().profile.lucci, 9600);
        assert_eq!(store.native_bag_pages(id, 122).unwrap(), 40);
        assert_eq!(buy(&[line(1_601_823, 1)], "full"), Err(Error::InvalidInput));
        // Slot expansion (10_006 / 1_600_280 / 80_224) uses its own 0..=4 corner cap; coupon dummy stays disabled.
        assert_eq!(bag_pages_for_key(1_600_280), 0);
        assert_eq!(bag_pages_for_key(80_224), 0);
        assert_eq!(ext_slots_for_key(1_600_280), 1);
        assert_eq!(ext_slots_for_key(80_224), 1);
        assert_eq!(ext_slots_for_key(1_601_415), 0);
        assert_eq!(store.native_ext_slots(id, 122).unwrap(), 0);
        buy(&[line(1_600_280, 1)], "ext-1").unwrap();
        assert_eq!(store.native_ext_slots(id, 122).unwrap(), 1);
        buy(&[line(80_224, 3)], "ext-2-4").unwrap();
        assert_eq!(store.native_ext_slots(id, 122).unwrap(), 4);
        assert_eq!(
            buy(&[line(1_600_280, 1)], "ext-full"),
            Err(Error::InvalidInput)
        );
    }

    #[test]
    fn native_rental_renews_from_expiry_and_does_not_revive_expired_slots() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let (_temp, mut store, buyer) = fresh();
        let peer = register_peer(&mut store, "cookieb", "CookieB");
        let id = buyer.player_id;
        let sku = "kr-item-1601031";
        let slot = "kr-slot-t19-125";
        let line = NativeCartLine {
            item_key: 1_601_031,
            bundle_quantity: 1,
            rental_days: 7,
            lucci_cost: 0,
            cash_cost: 0,
        };
        let lines = std::slice::from_ref(&line);
        store
            .purchase_native_lucci_cart(id, lines, "first", 120)
            .unwrap();
        store.equip_native_item(id, sku, slot, 121).unwrap();
        store
            .purchase_native_lucci_cart(id, lines, "first", 122)
            .unwrap();
        store
            .purchase_native_lucci_cart(id, lines, "renew", 123)
            .unwrap();
        let expiry = 120 + 14 * 86_400;
        assert_eq!(store.list_equipped_at(id, expiry - 1).unwrap().len(), 1);
        assert!(store.list_equipped_at(id, expiry).unwrap().is_empty());
        let item = store.list_inventory(id, expiry).unwrap().remove(0);
        assert_eq!(
            (item.quantity, item.expires_at, item.active),
            (1, Some(expiry), false)
        );
        assert!(item.equipped_slots.is_empty());
        assert!(store.equip_native_item(id, sku, slot, expiry).is_err());
        assert!(
            store
                .sell_native_lucci_item(id, line.item_key, 200, true, "sell", expiry)
                .is_err()
        );
        let buy = store
            .purchase_native_lucci_cart(id, lines, "next", expiry + 3)
            .unwrap();
        assert!(buy.items[0].was_new);
        assert!(store.list_equipped_at(id, expiry + 4).unwrap().is_empty());
        store
            .send_native_shop_gift(
                id,
                "CookieB",
                line.item_key,
                1,
                7,
                0,
                0,
                b"",
                "gift",
                expiry + 5,
            )
            .unwrap();
        let gift = store
            .list_inventory(peer.player_id, expiry + 5)
            .unwrap()
            .remove(0);
        assert_eq!(gift.expires_at, Some(expiry + 5 + 7 * 86_400));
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
                rental_days: 0,
                item_key: 1_500_001,
                bundle_quantity: 1,
                lucci_cost: 5_000,
                cash_cost: 0,
            },
            NativeCartLine {
                rental_days: 0,
                item_key: 1_500_002,
                bundle_quantity: 3,
                lucci_cost: 7_500,
                cash_cost: 0,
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
                    rental_days: 0,
                    item_key: 1_500_003,
                    bundle_quantity: 1,
                    lucci_cost: 999_999,
                    cash_cost: 0,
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
                0,
                4_000,
                0,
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
        let catalog = ShopCatalog::default();
        let NativeCouponOutcome::Redeemed(welcome) = store
            .redeem_native_event_coupon(sender.player_id, "boomwelcome", &policy, &catalog, 140)
            .unwrap()
        else {
            panic!("expected BOOMWELCOME redemption");
        };
        assert_eq!(welcome.lucci_granted, 50_000);
        assert_eq!(welcome.profile.lucci, 93_500);
        assert_eq!(welcome.items.len(), 2);
        assert_eq!(
            store
                .redeem_native_event_coupon(
                    sender.player_id,
                    "BOOMWELCOME",
                    &policy,
                    &catalog,
                    141,
                )
                .unwrap(),
            NativeCouponOutcome::AlreadyUsed
        );
        let NativeCouponOutcome::Redeemed(n7) = store
            .redeem_native_event_coupon(sender.player_id, "N7BOOM2026", &policy, &catalog, 142)
            .unwrap()
        else {
            panic!("expected N7BOOM2026 redemption");
        };
        assert_eq!(n7.lucci_granted, 77_000);
        assert_eq!(n7.profile.lucci, 170_500);
        assert_eq!(
            store
                .redeem_native_event_coupon(sender.player_id, "NOTACOUPON", &policy, &catalog, 143,)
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
    fn owned_pet_roster_survives_swaps_without_grants_or_stale_equipment() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let (_temp, mut store, player) = fresh();
        let id = player.player_id;
        let index = std::sync::Arc::make_mut(&mut store.pet_catalog);
        for (key, kind, item, name) in [
            (1_600_282, 2, 600_002, "Mong"),
            (1_600_334, 10, 150_549, "Bong"),
            (4_100_192, 4, 150_151, "Dragoni"),
        ] {
            index.insert(
                format!("kr-item-{key}"),
                crate::accounts::PetIdentity {
                    kind,
                    item,
                    name: name.as_bytes().to_vec(),
                },
            );
        }
        let roster = |now| store.get_or_init_player_pets(id, false, now).unwrap();
        assert!(roster(110).is_empty());
        let lines = [1_600_282, 1_600_334, 1_600_201, 1_600_283].map(|item_key| NativeCartLine {
            rental_days: u16::from(item_key == 1_600_334),
            item_key,
            bundle_quantity: 1,
            lucci_cost: 0,
            cash_cost: 0,
        });
        store
            .purchase_native_lucci_cart(id, &lines, "pet-cart", 120)
            .unwrap();
        let owned = roster(121);
        assert_eq!(owned.len(), 2);
        assert!(owned.iter().all(|p| !p.equipped));
        assert_eq!(owned[1].custom_name, b"Bong");
        // Unowned Dragoni cannot consume the sole food unit. Feed immediately
        // after selecting Bong, before 512 commits the slot on profile close.
        let feed = |pet| store.apply_pet_care_583(id, pet, 0, 610_001, 1, false, 121);
        assert_eq!(feed(4), Err(Error::InvalidInput));
        let fed = feed(10).unwrap();
        assert_eq!(fed.material_remaining_quantity, 0);
        assert_eq!(fed.all_pets.len(), 2);
        assert_eq!(fed.updated_pet.pet_sys_id, 150_549);
        assert_eq!(fed.updated_pet.custom_name, b"Bong");
        assert_eq!(fed.updated_pet.affection, 7);
        store
            .equip_native_item(id, "kr-item-1600282", "kr-slot-3", 122)
            .unwrap();
        store
            .equip_native_item(id, "kr-item-1600334", "kr-slot-3", 123)
            .unwrap();
        store
            .equip_native_item(id, "kr-item-1600201", "kr-slot-t16-3", 124)
            .unwrap();
        store.unequip_slot(id, "kr-slot-t16-3", 125).unwrap();
        let active = roster(126);
        assert!(!active[0].equipped && active[1].equipped);
        assert_eq!(
            active[1],
            PlayerPetRecord {
                equipped: true,
                ..fed.updated_pet
            }
        );
        assert_eq!(roster(120 + 86_400).len(), 1);
        assert!(!roster(120 + 86_400)[0].equipped);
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

        assert!(
            store
                .unequip_slot(alice.player_id, "kr-slot-3", 204)
                .unwrap()
        );
        let unequipped = store
            .get_or_init_player_pets(alice.player_id, true, 204)
            .unwrap();
        assert!(!unequipped[0].equipped);

        // Progression-mode (unlock_all=false) coupon-granted Pet Feed (kr-item-1600283)
        // and Limitless Unseal (kr-item-1600382) consume cleanly even when C->S 583
        // arrives with sys_item_id (610_001 / 151_419) or an alternate fxstock shop key.
        let policy = GiftCouponPolicy::default();
        let shop_catalog = ShopCatalog::default();
        store
            .redeem_native_event_coupon(_bob.player_id, "N7BOOM2026", &policy, &shop_catalog, 205)
            .unwrap();
        store
            .redeem_native_event_coupon(_bob.player_id, "BOOMVIP", &policy, &shop_catalog, 206)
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
        assert!(
            store
                .unequip_slot(_bob.player_id, "kr-slot-3", 209)
                .unwrap()
        );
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
