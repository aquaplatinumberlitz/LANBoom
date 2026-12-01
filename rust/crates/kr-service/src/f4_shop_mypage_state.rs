//! Pure B1 state for one authenticated local profile. The KR 00967 client
//! anchors are in `docs/protocol/f4-*-re.md` (#857, #867, #876, #880, #885).
//! Reply order, admission and catalog bindings here are service design. Effects
//! identify consumers; they are not packet bodies or evidence of client acceptance.

use std::collections::BTreeMap;

const SHOP_INTENT: u8 = 14;
const LUCCI_CURRENCY: u8 = 1;
const EQUIP_SLOTS: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    ProfilePending,
    Lobby,
    AwaitShopCatalog,
    AwaitShopReady,
    Shop,
    MyPagePending,
    MyPagePrepared,
    MyPage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipProjection {
    Private,
    Appearance,
    Pet,
}

/// Server-configured binding. The client notes do not map tokens to item keys
/// or assign a visual role to each numbered slot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipBinding {
    pub slot: u8,
    pub token: u32,
    pub name: Vec<u8>,
    pub projection: EquipProjection,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CatalogItem {
    pub key: u32,
    /// Server price per unit. None means the item is not for sale in this flow.
    pub lucci_price: Option<u32>,
    pub equip: Option<EquipBinding>,
}

/// Normalized 535 line. This slice supports Lucci and no requested term.
/// Prices and other catalog metadata in the client record carry no authority.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuyLine {
    pub item_key: u32,
    pub quantity: u32,
    pub period_days: u32,
    pub currency: u8,
}

/// Decoded, normalized inputs. The adapter owns full packet validation,
/// including lengths, guards and any fields omitted here (e.g. 38's pairs,
/// 535's opaque stage context and 519's optional guard bytes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request<'a> {
    ShopConnect573 {
        local_index: u8,
    },
    ShopCatalog38 {
        local_index: u8,
    },
    ShopReady109 {
        flag: u8,
    },
    ShopBuy535 {
        lines: &'a [BuyLine],
    },
    MyPageProfile201 {
        name: &'a [u8],
        flag: u8,
    },
    MyPagePending702 {
        flag: u8,
    },
    MyPagePrepare548,
    MyPageSelect69 {
        name: &'a [u8],
        flag: u8,
        local_index: u8,
    },
    MyPageEquip519 {
        local_index: u8,
        slot: u8,
        token: u32,
        name: &'a [u8],
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    ShopConnect297 {
        ok: bool,
    },
    ShopProfile20 {
        local_index: u8,
        remain_lucci: u32,
        /// Preexisting client context required by the reader, not a wire field.
        required_client_intent: u8,
    },
    /// A committed in-memory purchase; no 229 result subtype is selected here.
    ShopPurchase229 {
        granted: BTreeMap<u32, u32>,
    },
    Lucci135 {
        local_index: u8,
        remain_lucci: u32,
    },
    /// Owner-only inventory and selection state for a refresh. No 235 tail
    /// or inventory wire record mapping is asserted.
    MyPageRefresh235 {
        local_index: u8,
        inventory: BTreeMap<u32, u32>,
        equipment: BTreeMap<u8, u32>,
    },
    RoomAppearance106 {
        room_slot: u8,
        equipment: BTreeMap<u8, u32>,
    },
    RoomPet428 {
        room_slot: u16,
        pet_item: Option<u32>,
    },
}

impl Effect {
    pub const fn opcode(&self) -> u16 {
        match self {
            Self::ShopConnect297 { .. } => 297,
            Self::ShopProfile20 { .. } => 20,
            Self::ShopPurchase229 { .. } => 229,
            Self::Lucci135 { .. } => 135,
            Self::MyPageRefresh235 { .. } => 235,
            Self::RoomAppearance106 { .. } => 106,
            Self::RoomPet428 { .. } => 428,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidProfile,
    InvalidCatalog,
    InvalidInventory,
    InvalidPhase,
    InvalidFlag,
    WrongProfile,
    EmptyCart,
    InvalidQuantity,
    UnsupportedPurchase,
    UnknownItem,
    NotForSale,
    InsufficientLucci,
    Overflow,
    InvalidEquipSlot,
    UnknownEquipItem,
    UnownedItem,
    AlreadyEquipped,
    EmptyEquipSlot,
}

pub struct ShopMyPageState {
    phase: Phase,
    local_index: u8,
    name: Vec<u8>,
    lucci: u32,
    catalog: BTreeMap<u32, CatalogItem>,
    equip_keys: BTreeMap<(u8, u32), u32>,
    slot_projections: BTreeMap<u8, EquipProjection>,
    inventory: BTreeMap<u32, u32>,
    equipment: BTreeMap<u8, u32>,
    pets: BTreeMap<u32, PetInfo>,
    pet_bag: bool,
    title: Option<(u32, u32)>,
}

impl ShopMyPageState {
    /// Catalog, wallet and inventory are supplied by the authenticated server.
    pub fn new(
        local_index: u8,
        name: Vec<u8>,
        lucci: u32,
        catalog: impl IntoIterator<Item = CatalogItem>,
        inventory: BTreeMap<u32, u32>,
    ) -> Result<Self, Error> {
        if local_index > 1 || name.is_empty() {
            return Err(Error::InvalidProfile);
        }
        let mut items = BTreeMap::new();
        let mut equip_keys = BTreeMap::new();
        let mut slot_projections = BTreeMap::new();
        for item in catalog {
            if item.key == 0 || items.contains_key(&item.key) {
                return Err(Error::InvalidCatalog);
            }
            if let Some(binding) = &item.equip
                && (binding.token == 0
                    || binding.slot >= EQUIP_SLOTS
                    || binding.name.is_empty()
                    || equip_keys
                        .insert((binding.slot, binding.token), item.key)
                        .is_some()
                    || slot_projections
                        .insert(binding.slot, binding.projection)
                        .is_some_and(|previous| previous != binding.projection))
            {
                return Err(Error::InvalidCatalog);
            }
            items.insert(item.key, item);
        }
        if slot_projections
            .values()
            .filter(|&&projection| projection == EquipProjection::Pet)
            .count()
            > 1
        {
            return Err(Error::InvalidCatalog);
        }
        if inventory
            .iter()
            .any(|(key, &quantity)| quantity == 0 || !items.contains_key(key))
        {
            return Err(Error::InvalidInventory);
        }
        Ok(Self {
            phase: Phase::ProfilePending,
            local_index,
            name,
            lucci,
            catalog: items,
            equip_keys,
            slot_projections,
            inventory,
            equipment: BTreeMap::new(),
            pets: BTreeMap::new(),
            pet_bag: false,
            title: None,
        })
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn lucci(&self) -> u32 {
        self.lucci
    }

    pub fn quantity_owned(&self, item_key: u32) -> u32 {
        self.inventory.get(&item_key).copied().unwrap_or_default()
    }

    pub fn equipped(&self, slot: u8) -> Option<u32> {
        self.equipment.get(&slot).copied()
    }

    /// Trusted readiness signal for the profile 23 gate, not a client request.
    pub fn mark_profile_ready(&mut self) -> Result<(), Error> {
        self.require_phase(Phase::ProfilePending)?;
        self.phase = Phase::Lobby;
        Ok(())
    }

    /// Trusted cancellation or return to lobby; keeps wallet and inventory.
    pub fn leave_panel(&mut self) {
        if self.phase != Phase::ProfilePending {
            self.phase = Phase::Lobby;
        }
    }

    /// `room_slot` is the current authenticated prepare-room roster slot,
    /// if any. It is independent of the local index in the client request.
    /// An error leaves state unchanged and produces no effects.
    pub fn handle(
        &mut self,
        request: Request<'_>,
        room_slot: Option<u8>,
    ) -> Result<Vec<Effect>, Error> {
        match request {
            Request::ShopConnect573 { local_index } => {
                self.require_phase(Phase::Lobby)?;
                self.require_local_index(local_index)?;
                self.phase = Phase::AwaitShopCatalog;
                Ok(vec![Effect::ShopConnect297 { ok: true }])
            }
            Request::ShopCatalog38 { local_index } => {
                self.require_phase(Phase::AwaitShopCatalog)?;
                self.require_local_index(local_index)?;
                self.phase = Phase::AwaitShopReady;
                Ok(Vec::new())
            }
            Request::ShopReady109 { flag } => {
                self.require_phase(Phase::AwaitShopReady)?;
                require_flag(flag)?;
                self.phase = Phase::Shop;
                Ok(vec![Effect::ShopProfile20 {
                    local_index: self.local_index,
                    remain_lucci: self.lucci,
                    required_client_intent: SHOP_INTENT,
                }])
            }
            Request::ShopBuy535 { lines } => {
                self.require_phase(Phase::Shop)?;
                self.buy(lines)
            }
            Request::MyPageProfile201 { name, flag } => {
                self.require_phase(Phase::Lobby)?;
                self.require_local_index(0)?;
                self.require_name(name)?;
                require_flag(flag)?;
                self.phase = Phase::MyPagePending;
                Ok(Vec::new())
            }
            Request::MyPagePending702 { flag } => {
                self.require_phase(Phase::Lobby)?;
                require_flag(flag)?;
                self.phase = Phase::MyPagePending;
                Ok(Vec::new())
            }
            Request::MyPagePrepare548 => {
                self.require_mypage_entry()?;
                self.phase = Phase::MyPagePrepared;
                Ok(Vec::new())
            }
            Request::MyPageSelect69 {
                name,
                flag,
                local_index,
            } => {
                // 548 is absent in the stage-14 path. Neither 201 nor 702
                // is a prerequisite for the normal selection path.
                if self.phase != Phase::MyPagePrepared {
                    self.require_mypage_entry()?;
                }
                self.require_local_index(local_index)?;
                self.require_name(name)?;
                require_flag(flag)?;
                self.phase = Phase::MyPage;
                Ok(Vec::new())
            }
            Request::MyPageEquip519 {
                local_index,
                slot,
                token,
                name,
            } => {
                self.require_phase(Phase::MyPage)?;
                self.require_local_index(local_index)?;
                self.equip(slot, token, name, room_slot)
            }
        }
    }

    fn require_phase(&self, expected: Phase) -> Result<(), Error> {
        if self.phase != expected {
            return Err(Error::InvalidPhase);
        }
        Ok(())
    }

    fn require_mypage_entry(&self) -> Result<(), Error> {
        if !matches!(self.phase, Phase::Lobby | Phase::MyPagePending) {
            return Err(Error::InvalidPhase);
        }
        Ok(())
    }

    fn require_local_index(&self, index: u8) -> Result<(), Error> {
        if index != self.local_index {
            return Err(Error::WrongProfile);
        }
        Ok(())
    }

    fn require_name(&self, name: &[u8]) -> Result<(), Error> {
        if name != self.name {
            return Err(Error::WrongProfile);
        }
        Ok(())
    }

    fn buy(&mut self, lines: &[BuyLine]) -> Result<Vec<Effect>, Error> {
        if lines.is_empty() {
            return Err(Error::EmptyCart);
        }
        let mut granted = BTreeMap::<u32, u32>::new();
        let mut total = 0u32;
        for line in lines {
            if line.quantity == 0 {
                return Err(Error::InvalidQuantity);
            }
            if line.currency != LUCCI_CURRENCY || line.period_days != 0 {
                return Err(Error::UnsupportedPurchase);
            }
            let item = self.catalog.get(&line.item_key).ok_or(Error::UnknownItem)?;
            let price = item.lucci_price.ok_or(Error::NotForSale)?;
            let cost = price.checked_mul(line.quantity).ok_or(Error::Overflow)?;
            total = total.checked_add(cost).ok_or(Error::Overflow)?;

            let quantity = granted.entry(line.item_key).or_default();
            *quantity = quantity.checked_add(line.quantity).ok_or(Error::Overflow)?;
            self.quantity_owned(line.item_key)
                .checked_add(*quantity)
                .ok_or(Error::Overflow)?;
        }
        let remain_lucci = self
            .lucci
            .checked_sub(total)
            .ok_or(Error::InsufficientLucci)?;

        // Every line and the full debit have been validated before any mutation.
        for (&key, &quantity) in &granted {
            let new_quantity = self.quantity_owned(key) + quantity;
            self.inventory.insert(key, new_quantity);
        }
        self.lucci = remain_lucci;
        Ok(vec![
            Effect::ShopPurchase229 { granted },
            Effect::Lucci135 {
                local_index: self.local_index,
                remain_lucci,
            },
        ])
    }

    fn equip(
        &mut self,
        slot: u8,
        token: u32,
        name: &[u8],
        room_slot: Option<u8>,
    ) -> Result<Vec<Effect>, Error> {
        let projection = *self
            .slot_projections
            .get(&slot)
            .ok_or(Error::InvalidEquipSlot)?;
        let item_key = if token == 0 {
            // A clear acts only on the bound profile's current selection.
            if self.equipment.remove(&slot).is_none() {
                return Err(Error::EmptyEquipSlot);
            }
            None
        } else {
            let key = *self
                .equip_keys
                .get(&(slot, token))
                .ok_or(Error::UnknownEquipItem)?;
            let binding = self.catalog[&key]
                .equip
                .as_ref()
                .filter(|binding| binding.name == name)
                .ok_or(Error::UnknownEquipItem)?;
            if self.quantity_owned(key) == 0 {
                return Err(Error::UnownedItem);
            }
            if self.equipped(binding.slot) == Some(key) {
                return Err(Error::AlreadyEquipped);
            }
            self.equipment.insert(slot, key);
            Some(key)
        };

        let mut effects = vec![Effect::MyPageRefresh235 {
            local_index: self.local_index,
            inventory: self.inventory.clone(),
            equipment: self.equipment.clone(),
        }];
        if let Some(room_slot) = room_slot.filter(|_| projection != EquipProjection::Private) {
            effects.push(Effect::RoomAppearance106 {
                room_slot,
                equipment: self
                    .equipment
                    .iter()
                    .filter(|(slot, _)| self.slot_projections[slot] != EquipProjection::Private)
                    .map(|(&slot, &key)| (slot, key))
                    .collect(),
            });
            if projection == EquipProjection::Pet {
                effects.push(Effect::RoomPet428 {
                    room_slot: u16::from(room_slot),
                    pet_item: item_key,
                });
            }
        }
        Ok(effects)
    }
}

fn require_flag(flag: u8) -> Result<(), Error> {
    if flag != 1 {
        return Err(Error::InvalidFlag);
    }
    Ok(())
}

use crate::{f4_extended_policy::PrimarySession, f4_security_kits::F4SecurityKitsRuntime};
use kr_wire::kr00967::{
    Pet428Projection, PetInfo, encode_bytes,
    f4_shop_mypage::{
        Coupon236, Coupon236Fields, Coupon237, Coupon526, CouponGiftNotice345, DirectGift524,
        DirectGift524Layout, InstanceReward720, LevelUpChest707, PetBag333, PetBag584, PetCare583,
        PowerUpKit719, ShopBuy229, ShopBuy229Fields, ShopBuy229Layout, TitleSelect593,
    },
    f6_triggers::{LobbyReward, LobbyRewardItem, LobbyRewardOpcode},
};

/// Local economy decisions are explicit opt-ins. No numeric pet progression,
/// coupon fields, or reward odds are inferred from the request fields.
#[derive(Default)]
pub struct DeepF4Policy {
    pub pet_care: BTreeMap<(u32, u32, u32), Vec<PetCareStep>>,
    pub pet_bag: Option<PetBagOffer>,
    pub gift: Option<DirectGiftPolicy>,
    pub coupons: BTreeMap<Vec<u8>, CouponOffer>,
    pub titles: BTreeMap<(u32, u32), u32>,
    pub crates: BTreeMap<(u32, u32), CrateOffer>,
}

pub struct PetCareStep {
    pub before: PetInfo,
    pub after: PetInfo,
}

pub struct PetBagOffer {
    pub consume_item: u32,
    /// The success pairing is local policy; p466 only pins the 333 reader.
    pub success_result: u8,
}

pub struct DirectGiftPolicy {
    pub request_layout: DirectGift524Layout,
    pub result_layout: ShopBuy229Layout,
    /// Client layouts and fields are selected by the server for each giftable SKU.
    pub results: BTreeMap<u32, ShopBuy229>,
}

pub struct CouponOffer {
    /// A code may open the list on self-entry or redeem directly by local policy.
    /// An optional list is configured for the receiving client's guard state.
    pub preview: Option<(Coupon236, bool)>,
    pub item_key: u32,
    pub quantity: u32,
    pub result_arg: u32,
    pub result_items: Vec<(u32, u32)>,
    pub gift_notice: Option<Vec<u8>>,
}

pub struct CrateOffer {
    pub min_level: u32,
    pub item_key: u32,
    pub quantity: u32,
    pub result_extra: u32,
    pub result_text: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeepF4Destination {
    Sender,
    Recipient,
    Room,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DeepF4Reply {
    pub destination: DeepF4Destination,
    pub opcode: u32,
    pub body: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DeepF4Error {
    Disabled,
    Unsupported,
    UnknownOffer,
    NotAllowed,
    WrongRecipient,
    Wire,
    State(Error),
}

impl From<Error> for DeepF4Error {
    fn from(value: Error) -> Self {
        Self::State(value)
    }
}

pub struct DeepF4Session<'a> {
    pub primary: PrimarySession,
    pub owner: &'a mut ShopMyPageState,
    /// Authenticated room slot and server level; neither comes from this request.
    pub room_slot: Option<u16>,
    pub level: u32,
}

impl ShopMyPageState {
    pub fn pet_bag_enabled(&self) -> bool {
        self.pet_bag
    }

    pub fn title(&self) -> Option<(u32, u32)> {
        self.title
    }

    pub fn pet_info(&self, key: u32) -> Option<&PetInfo> {
        self.pets.get(&key)
    }

    /// Seed the current specimen from trusted server inventory state.
    pub fn register_pet(&mut self, key: u32, info: PetInfo) -> Result<(), DeepF4Error> {
        if self.quantity_owned(key) == 0 {
            return Err(Error::UnownedItem.into());
        }
        if !self.catalog[&key]
            .equip
            .as_ref()
            .is_some_and(|binding| binding.projection == EquipProjection::Pet)
        {
            return Err(DeepF4Error::NotAllowed);
        }
        pet_reply(0, &info)?;
        self.pets.insert(key, info);
        Ok(())
    }

    fn grant_quantity(&self, key: u32, quantity: u32) -> Result<u32, Error> {
        if !self.catalog.contains_key(&key) {
            return Err(Error::UnknownItem);
        }
        if quantity == 0 {
            return Err(Error::InvalidQuantity);
        }
        self.quantity_owned(key)
            .checked_add(quantity)
            .ok_or(Error::Overflow)
    }

    // Deep operations cannot consume the last copy of an equipped item.
    fn consume_one(&mut self, key: u32) -> Result<(), Error> {
        let remaining = self
            .quantity_owned(key)
            .checked_sub(1)
            .ok_or(Error::UnownedItem)?;
        if remaining == 0 {
            if self.equipment.values().any(|&equipped| equipped == key) {
                return Err(Error::AlreadyEquipped);
            }
            self.inventory.remove(&key);
            self.pets.remove(&key);
        } else {
            self.inventory.insert(key, remaining);
        }
        Ok(())
    }
}

/// One service instance should own the configured coupon set so redemption
/// cannot be replayed in another session. State and redemption are in memory.
#[derive(Default)]
pub struct DeepF4Runtime {
    policy: DeepF4Policy,
}

impl DeepF4Runtime {
    pub fn new(policy: DeepF4Policy) -> Self {
        Self { policy }
    }

    /// The recipient is the account store's resolved recipient. These
    /// payloads use the existing stage transport.
    pub fn dispatch(
        &mut self,
        security: &F4SecurityKitsRuntime,
        session: DeepF4Session<'_>,
        recipient: Option<&mut ShopMyPageState>,
        opcode: u32,
        body: &[u8],
    ) -> Result<Vec<DeepF4Reply>, DeepF4Error> {
        let owner = session.owner;
        let group = owner.local_index;
        if !security
            .inventory_access_allowed(session.primary)
            .map_err(|_| DeepF4Error::NotAllowed)?
        {
            return Err(DeepF4Error::NotAllowed);
        }
        match opcode {
            PetCare583::OPCODE => {
                if self.policy.pet_care.is_empty() {
                    return Err(DeepF4Error::Disabled);
                }
                owner.require_phase(Phase::MyPage)?;
                let request = PetCare583::decode(body).map_err(|_| DeepF4Error::Wire)?;
                owner.require_local_index(request.group)?;
                let steps = self
                    .policy
                    .pet_care
                    .get(&(request.pet_key, request.material_key, request.arg))
                    .ok_or(DeepF4Error::UnknownOffer)?;
                care_for_pet(owner, request, steps, session.room_slot)
            }
            PetBag584::OPCODE => {
                let offer = self.policy.pet_bag.as_ref().ok_or(DeepF4Error::Disabled)?;
                owner.require_phase(Phase::MyPage)?;
                let request = PetBag584::decode(body).map_err(|_| DeepF4Error::Wire)?;
                owner.require_local_index(request.group)?;
                let result = if owner.pet_bag {
                    2
                } else {
                    offer.success_result
                };
                let reply = sender_reply(PetBag333::OPCODE, PetBag333 { result }.encode())?;
                if !owner.pet_bag {
                    if result == 2 {
                        return Err(DeepF4Error::NotAllowed);
                    }
                    owner.consume_one(offer.consume_item)?;
                    owner.pet_bag = true;
                }
                Ok(vec![reply])
            }
            DirectGift524::OPCODE => self.gift(owner, recipient, body),
            Coupon526::OPCODE => self.coupon(owner, recipient, body),
            TitleSelect593::OPCODE => {
                if self.policy.titles.is_empty() {
                    return Err(DeepF4Error::Disabled);
                }
                owner.require_phase(Phase::MyPage)?;
                let request = TitleSelect593::decode(body).map_err(|_| DeepF4Error::Wire)?;
                owner.require_local_index(request.profile)?;
                let pair = (request.a, request.b);
                // Local rule: the currently attached pair clears it. There is
                // no separate clear bit or confirmed ACK in the p466 request.
                if owner.title == Some(pair) {
                    owner.title = None;
                } else {
                    let key = self
                        .policy
                        .titles
                        .get(&pair)
                        .ok_or(DeepF4Error::UnknownOffer)?;
                    if owner.quantity_owned(*key) == 0 {
                        return Err(Error::UnownedItem.into());
                    }
                    owner.title = Some(pair);
                }
                Ok(Vec::new())
            }
            LevelUpChest707::OPCODE | PowerUpKit719::OPCODE | InstanceReward720::OPCODE => {
                if !self
                    .policy
                    .crates
                    .keys()
                    .any(|&(request, _)| request == opcode)
                    || (opcode == PowerUpKit719::OPCODE && !security.allows_powerup_kit_wire())
                {
                    return Err(DeepF4Error::Disabled);
                }
                if !matches!(owner.phase, Phase::Lobby | Phase::MyPage) {
                    return Err(Error::InvalidPhase.into());
                }
                let (request_group, key, kind) = crate_request(opcode, body)?;
                owner.require_local_index(request_group)?;
                let offer = self
                    .policy
                    .crates
                    .get(&(opcode, key))
                    .ok_or(DeepF4Error::UnknownOffer)?;
                open_crate(owner, group, key, kind, offer, session.level)
            }
            // The KR PE gates off ItemLock. The separate credential flow stays
            // on the existing trusted service surface and has no KR reply.
            56 | 57 | 64 => Err(DeepF4Error::Disabled),
            _ => Err(DeepF4Error::Unsupported),
        }
    }

    fn gift(
        &self,
        owner: &mut ShopMyPageState,
        recipient: Option<&mut ShopMyPageState>,
        body: &[u8],
    ) -> Result<Vec<DeepF4Reply>, DeepF4Error> {
        let policy = self.policy.gift.as_ref().ok_or(DeepF4Error::Disabled)?;
        owner.require_phase(Phase::Shop)?;
        let request =
            DirectGift524::decode(body, policy.request_layout).map_err(|_| DeepF4Error::Wire)?;
        let recipient = checked_recipient(owner, recipient, &request.recipient)?;
        let key = request.item_key;
        let result = policy.results.get(&key).ok_or(DeepF4Error::UnknownOffer)?;
        if !matches!(result.result, 0 | 2 | 37 | 47 | 48)
            || !matches!(&result.fields, ShopBuy229Fields::Item { preview, .. }
                if preview.is_none_or(|(_, item)| item == key))
        {
            return Err(DeepF4Error::NotAllowed);
        }
        let price = owner
            .catalog
            .get(&key)
            .ok_or(Error::UnknownItem)?
            .lucci_price
            .ok_or(Error::NotForSale)?;
        let balance = owner
            .lucci
            .checked_sub(price)
            .ok_or(Error::InsufficientLucci)?;
        let quantity = recipient.grant_quantity(key, 1)?;
        let result = sender_reply(ShopBuy229::OPCODE, result.encode(policy.result_layout))?;

        owner.lucci = balance;
        recipient.inventory.insert(key, quantity);
        Ok(vec![result])
    }

    fn coupon(
        &mut self,
        owner: &mut ShopMyPageState,
        recipient: Option<&mut ShopMyPageState>,
        body: &[u8],
    ) -> Result<Vec<DeepF4Reply>, DeepF4Error> {
        if self.policy.coupons.is_empty() {
            return Err(DeepF4Error::Disabled);
        }
        owner.require_phase(Phase::Shop)?;
        let request = Coupon526::decode(body).map_err(|_| DeepF4Error::Wire)?;
        let offer = self
            .policy
            .coupons
            .get(&request.code)
            .ok_or(DeepF4Error::UnknownOffer)?;
        let mut replies = Vec::new();
        let target = if request.recipient.is_empty() {
            if !request.message.is_empty() {
                return Err(DeepF4Error::NotAllowed);
            }
            if let Some((preview, alternate)) = &offer.preview {
                if !matches!(preview.fields, Coupon236Fields::List { .. }) {
                    return Err(DeepF4Error::NotAllowed);
                }
                return Ok(vec![sender_reply(
                    Coupon236::OPCODE,
                    preview.encode(*alternate),
                )?]);
            }
            owner
        } else {
            let text = offer
                .gift_notice
                .as_ref()
                .filter(|text| !text.is_empty())
                .ok_or(DeepF4Error::NotAllowed)?;
            replies.push(DeepF4Reply {
                destination: DeepF4Destination::Recipient,
                opcode: CouponGiftNotice345::OPCODE,
                body: CouponGiftNotice345 { text: text.clone() }
                    .encode()
                    .map_err(|_| DeepF4Error::Wire)?,
            });
            checked_recipient(owner, recipient, &request.recipient)?
        };
        let key = offer.item_key;
        let quantity = target.grant_quantity(key, offer.quantity)?;
        let receipt = Coupon237 {
            result: 0,
            arg: offer.result_arg,
            items: Some(offer.result_items.clone()),
        };
        replies.insert(0, sender_reply(Coupon237::OPCODE, receipt.encode())?);
        target.inventory.insert(key, quantity);
        self.policy.coupons.remove(&request.code);
        Ok(replies)
    }
}

fn care_for_pet(
    owner: &mut ShopMyPageState,
    request: PetCare583,
    steps: &[PetCareStep],
    room_slot: Option<u16>,
) -> Result<Vec<DeepF4Reply>, DeepF4Error> {
    if request.pet_key == request.material_key || owner.quantity_owned(request.pet_key) == 0 {
        return Err(DeepF4Error::NotAllowed);
    }
    let current = owner
        .pet_info(request.pet_key)
        .ok_or(DeepF4Error::NotAllowed)?;
    let updated = &steps
        .iter()
        .find(|step| &step.before == current)
        .ok_or(DeepF4Error::NotAllowed)?
        .after;
    let projection = pet_reply(room_slot.unwrap_or_default(), updated)?;
    owner.consume_one(request.material_key)?;
    owner.pets.insert(request.pet_key, updated.clone());
    let equipped = owner.equipment.iter().any(|(slot, &key)| {
        key == request.pet_key && owner.slot_projections[slot] == EquipProjection::Pet
    });
    Ok(if room_slot.is_some() && equipped {
        vec![projection]
    } else {
        Vec::new()
    })
}

fn checked_recipient<'a>(
    owner: &ShopMyPageState,
    recipient: Option<&'a mut ShopMyPageState>,
    expected_name: &[u8],
) -> Result<&'a mut ShopMyPageState, DeepF4Error> {
    recipient
        .filter(|state| owner.name != state.name && state.name == expected_name)
        .ok_or(DeepF4Error::WrongRecipient)
}

fn sender_reply(opcode: u32, body: std::io::Result<Vec<u8>>) -> Result<DeepF4Reply, DeepF4Error> {
    let body = body.map_err(|_| DeepF4Error::Wire)?;
    if body.len() > kr_wire::MAX_FRAME_LEN - kr_wire::FRAME_OVERHEAD {
        return Err(DeepF4Error::Wire);
    }
    Ok(DeepF4Reply {
        destination: DeepF4Destination::Sender,
        opcode,
        body,
    })
}

fn pet_reply(room_slot: u16, pet: &PetInfo) -> Result<DeepF4Reply, DeepF4Error> {
    let packet = Pet428Projection {
        room_slot,
        present: 1,
        pet: Some(pet.clone()),
    };
    let mut reply = sender_reply(Pet428Projection::OPCODE, packet.encode())?;
    reply.destination = DeepF4Destination::Room;
    Ok(reply)
}

fn crate_request(opcode: u32, body: &[u8]) -> Result<(u8, u32, LobbyRewardOpcode), DeepF4Error> {
    match opcode {
        LevelUpChest707::OPCODE => LevelUpChest707::decode(body)
            .map(|r| (r.group, r.item_key, LobbyRewardOpcode::PowerUpKit)),
        PowerUpKit719::OPCODE => PowerUpKit719::decode(body)
            .map(|r| (r.group, r.item_key, LobbyRewardOpcode::PowerUpKit)),
        InstanceReward720::OPCODE => InstanceReward720::decode(body)
            .map(|r| (r.group, r.item_key, LobbyRewardOpcode::InstanceReward)),
        _ => return Err(DeepF4Error::Unsupported),
    }
    .map_err(|_| DeepF4Error::Wire)
}

fn open_crate(
    owner: &mut ShopMyPageState,
    group: u8,
    key: u32,
    kind: LobbyRewardOpcode,
    offer: &CrateOffer,
    level: u32,
) -> Result<Vec<DeepF4Reply>, DeepF4Error> {
    if !owner.catalog.contains_key(&key) || offer.item_key == key {
        return Err(DeepF4Error::UnknownOffer);
    }
    let mut result = LobbyReward {
        opcode: kind,
        group,
        status: 0,
        key,
        item: None,
    };
    if level < offer.min_level || owner.quantity_owned(key) == 0 {
        return Ok(vec![sender_reply(
            kind.opcode().into(),
            result.encode().map_err(std::io::Error::other),
        )?]);
    }
    let quantity = owner.grant_quantity(offer.item_key, offer.quantity)?;
    let text = encode_bytes(&offer.result_text).map_err(|_| DeepF4Error::Wire)?;
    result.status = 1;
    result.item = Some(LobbyRewardItem {
        extra: offer.result_extra,
        text_bytes: &text,
    });
    let reply = sender_reply(
        kind.opcode().into(),
        result.encode().map_err(std::io::Error::other),
    )?;
    owner.consume_one(key)?;
    owner.inventory.insert(offer.item_key, quantity);
    Ok(vec![reply])
}
