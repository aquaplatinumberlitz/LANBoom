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
