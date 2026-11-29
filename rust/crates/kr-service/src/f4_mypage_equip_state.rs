//! Opt-in Phase B1 MyPage equipment and pet projection state.
//!
//! This is a state policy boundary, not a packet codec.  The KR 00967 static
//! evidence proves the 519 request fields and the 428 header, while the full
//! 235/106/291 payloads and server acceptance remain unmeasured.  Callers
//! therefore receive typed, bounded projection events and must encode them
//! with the appropriate kr-wire route.

#![deny(unsafe_code)]

use std::{collections::HashMap, fmt};

pub const C2S_EQUIP_519: u16 = 519;
pub const S2C_EQUIP_ACK_235: u16 = 235;
pub const S2C_PLAYER_106: u16 = 106;
pub const S2C_PROFILE_291: u16 = 291;
pub const S2C_PET_428: u16 = 428;
pub const C2S_COSMETIC_NOTIFY_566: u16 = 566;
pub const MAX_EQUIP_SLOTS: u8 = 8;
/// Conservative service bound for the room-manager vector. The native store
/// checks bounds, but its exact capacity is not part of the #845 evidence.
pub const MAX_PET_ROOM_SLOTS: u16 = 256;

/// Provenance for the bounded state and event routes.
pub const EVIDENCE_880: &str = "docs/protocol/f4-mypage-equip-519-and-pet-428-re.md";
pub const EVIDENCE_845: &str = "docs/evidence/content/f4-mypage-equip-519-and-pet-428-re.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemKind {
    Cosmetic,
    Pet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedItem {
    pub token: u32,
    pub name: String,
    pub kind: ItemKind,
    /// An entitlement is usable while `now < expires_at`.
    pub expires_at: Option<u64>,
}

impl OwnedItem {
    pub fn cosmetic(token: u32, name: impl Into<String>, expires_at: Option<u64>) -> Self {
        Self {
            token,
            name: name.into(),
            kind: ItemKind::Cosmetic,
            expires_at,
        }
    }

    pub fn pet(token: u32, name: impl Into<String>, expires_at: Option<u64>) -> Self {
        Self {
            token,
            name: name.into(),
            kind: ItemKind::Pet,
            expires_at,
        }
    }

    fn usable_at(&self, now: u64) -> bool {
        self.expires_at.is_none_or(|expiry| now < expiry)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SessionAccess {
    pub account_id: u64,
    pub session_id: u64,
    /// O1 unlock-all is a property of this authenticated session. It never
    /// changes ownership in another session or account.
    pub unlock_all: bool,
}

impl SessionAccess {
    pub const fn new(account_id: u64, session_id: u64) -> Self {
        Self {
            account_id,
            session_id,
            unlock_all: false,
        }
    }

    pub const fn unlock_all(mut self) -> Self {
        self.unlock_all = true;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equip519Request {
    pub index: u8,
    pub slot: u8,
    pub token: u32,
    pub name: String,
}

impl Equip519Request {
    pub fn new(index: u8, slot: u8, token: u32, name: impl Into<String>) -> Self {
        Self {
            index,
            slot,
            token,
            name: name.into(),
        }
    }

    pub fn clear(index: u8, slot: u8, name: impl Into<String>) -> Self {
        Self::new(index, slot, 0, name)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetProjectionRequest {
    pub room_slot: u16,
    pub token: u32,
    pub name: String,
}

impl PetProjectionRequest {
    pub fn new(room_slot: u16, token: u32, name: impl Into<String>) -> Self {
        Self {
            room_slot,
            token,
            name: name.into(),
        }
    }

    pub fn clear(room_slot: u16) -> Self {
        Self::new(room_slot, 0, "")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EquipAck235 {
    pub index: u8,
    pub slot: u8,
    pub token: u32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player106Projection {
    pub index: u8,
    pub equipped: Vec<Option<EquipAck235>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile291Projection {
    pub index: u8,
    pub equipped: Vec<Option<EquipAck235>>,
    pub pet_slots: Vec<Pet428Projection>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pet428Projection {
    pub room_slot: u16,
    pub present: bool,
    pub token: Option<u32>,
    pub name: Option<String>,
}

impl Pet428Projection {
    pub const HEADER_LEN: usize = 3;

    /// The only bounded wire shape established by #845: room slot and
    /// presence. The variable pet blob is deliberately left to kr-wire.
    pub fn encode_header(&self) -> [u8; Self::HEADER_LEN] {
        let [lo, hi] = self.room_slot.to_le_bytes();
        [lo, hi, u8::from(self.present)]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cosmetic566Projection {
    pub index: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectionUpdate {
    EquipAck235(EquipAck235),
    Player106(Player106Projection),
    Profile291(Profile291Projection),
    Pet428(Pet428Projection),
    Cosmetic566(Cosmetic566Projection),
}

impl ProjectionUpdate {
    pub const fn opcode(&self) -> u16 {
        match self {
            Self::EquipAck235(_) => S2C_EQUIP_ACK_235,
            Self::Player106(_) => S2C_PLAYER_106,
            Self::Profile291(_) => S2C_PROFILE_291,
            Self::Pet428(_) => S2C_PET_428,
            Self::Cosmetic566(_) => C2S_COSMETIC_NOTIFY_566,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipError {
    Disabled,
    InvalidSession,
    UnknownSession,
    InvalidIndex,
    InvalidSlot,
    InvalidRoomSlot,
    EmptyToken,
    NotOwned,
    WrongItemKind,
    Expired,
}

impl fmt::Display for EquipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Disabled => "mypage equip is disabled",
            Self::InvalidSession => "invalid session",
            Self::UnknownSession => "unknown session",
            Self::InvalidIndex => "invalid profile index",
            Self::InvalidSlot => "invalid equip slot",
            Self::InvalidRoomSlot => "invalid room slot",
            Self::EmptyToken => "empty item token",
            Self::NotOwned => "item is not owned by the session",
            Self::WrongItemKind => "item kind is not valid for this route",
            Self::Expired => "item entitlement has expired",
        };
        f.write_str(text)
    }
}

impl std::error::Error for EquipError {}

#[derive(Clone, Debug, Default)]
struct AccountState {
    owned: Vec<OwnedItem>,
    equipped: HashMap<(u8, u8), EquipAck235>,
    pets: HashMap<u16, Pet428Projection>,
}

#[derive(Clone, Copy, Debug)]
struct RegisteredSession {
    account_id: u64,
    unlock_all: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerConfig {
    pub enabled: bool,
    pub unlock_all_sessions: bool,
    pub max_equip_slots: u8,
}

impl Default for HandlerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            unlock_all_sessions: false,
            max_equip_slots: MAX_EQUIP_SLOTS,
        }
    }
}

pub struct F4MyPageEquipState {
    config: HandlerConfig,
    accounts: HashMap<u64, AccountState>,
    sessions: HashMap<u64, RegisteredSession>,
}

/// Naming aliases for callers that treat this state object as a handler.
pub type MyPageEquipState = F4MyPageEquipState;
pub type MyPageEquipHandler = F4MyPageEquipState;

impl F4MyPageEquipState {
    pub fn new(config: HandlerConfig) -> Result<Self, EquipError> {
        if config.max_equip_slots == 0 || config.max_equip_slots > MAX_EQUIP_SLOTS {
            return Err(EquipError::InvalidSlot);
        }
        Ok(Self {
            config,
            accounts: HashMap::new(),
            sessions: HashMap::new(),
        })
    }

    pub const fn config(&self) -> HandlerConfig {
        self.config
    }

    pub fn register_session(&mut self, session: SessionAccess) -> Result<(), EquipError> {
        self.require_enabled()?;
        if session.account_id == 0 || session.session_id == 0 {
            return Err(EquipError::InvalidSession);
        }
        self.sessions.insert(
            session.session_id,
            RegisteredSession {
                account_id: session.account_id,
                unlock_all: session.unlock_all && self.config.unlock_all_sessions,
            },
        );
        self.accounts.entry(session.account_id).or_default();
        Ok(())
    }

    pub fn revoke_session(&mut self, session_id: u64) {
        self.sessions.remove(&session_id);
    }

    pub fn set_owned_items(
        &mut self,
        account_id: u64,
        items: Vec<OwnedItem>,
    ) -> Result<(), EquipError> {
        if account_id == 0 {
            return Err(EquipError::InvalidSession);
        }
        self.accounts.entry(account_id).or_default().owned = items;
        Ok(())
    }

    pub fn add_owned_item(&mut self, account_id: u64, item: OwnedItem) -> Result<(), EquipError> {
        if account_id == 0 || item.token == 0 || item.name.is_empty() {
            return Err(EquipError::InvalidSession);
        }
        self.accounts
            .entry(account_id)
            .or_default()
            .owned
            .push(item);
        Ok(())
    }

    pub fn handle_519(
        &mut self,
        session_id: u64,
        request: Equip519Request,
        now: u64,
    ) -> Result<Vec<ProjectionUpdate>, EquipError> {
        self.require_enabled()?;
        let session = self.session(session_id)?;
        self.validate_index_slot(request.index, request.slot)?;
        let account = self
            .accounts
            .get_mut(&session.account_id)
            .ok_or(EquipError::UnknownSession)?;

        if request.token == 0 {
            account.equipped.remove(&(request.index, request.slot));
        } else {
            let item = account
                .owned
                .iter()
                .find(|item| item.token == request.token && item.name == request.name);
            if !session.unlock_all {
                let item = item.ok_or(EquipError::NotOwned)?;
                if item.kind != ItemKind::Cosmetic {
                    return Err(EquipError::WrongItemKind);
                }
                if !item.usable_at(now) {
                    return Err(EquipError::Expired);
                }
            } else if let Some(item) = item {
                if item.kind != ItemKind::Cosmetic {
                    return Err(EquipError::WrongItemKind);
                }
                if !item.usable_at(now) {
                    return Err(EquipError::Expired);
                }
            }
            account.equipped.insert(
                (request.index, request.slot),
                EquipAck235 {
                    index: request.index,
                    slot: request.slot,
                    token: request.token,
                    name: request.name,
                },
            );
        }
        Ok(Self::equip_updates(
            account,
            request.index,
            request.slot,
            self.config.max_equip_slots,
        ))
    }

    pub fn handle_pet_428(
        &mut self,
        session_id: u64,
        request: PetProjectionRequest,
        now: u64,
    ) -> Result<Vec<ProjectionUpdate>, EquipError> {
        self.require_enabled()?;
        let session = self.session(session_id)?;
        if request.room_slot >= MAX_PET_ROOM_SLOTS {
            return Err(EquipError::InvalidRoomSlot);
        }
        let account = self
            .accounts
            .get_mut(&session.account_id)
            .ok_or(EquipError::UnknownSession)?;
        if request.token == 0 {
            account.pets.insert(
                request.room_slot,
                Pet428Projection {
                    room_slot: request.room_slot,
                    present: false,
                    token: None,
                    name: None,
                },
            );
        } else {
            let item = account
                .owned
                .iter()
                .find(|item| item.token == request.token && item.name == request.name);
            if !session.unlock_all {
                let item = item.ok_or(EquipError::NotOwned)?;
                if item.kind != ItemKind::Pet {
                    return Err(EquipError::WrongItemKind);
                }
                if !item.usable_at(now) {
                    return Err(EquipError::Expired);
                }
            } else if let Some(item) = item {
                if item.kind != ItemKind::Pet {
                    return Err(EquipError::WrongItemKind);
                }
                if !item.usable_at(now) {
                    return Err(EquipError::Expired);
                }
            }
            account.pets.insert(
                request.room_slot,
                Pet428Projection {
                    room_slot: request.room_slot,
                    present: true,
                    token: Some(request.token),
                    name: Some(request.name),
                },
            );
        }
        let pet = account
            .pets
            .get(&request.room_slot)
            .cloned()
            .ok_or(EquipError::InvalidRoomSlot)?;
        Ok(vec![ProjectionUpdate::Pet428(pet)])
    }

    fn equip_updates(
        account: &AccountState,
        index: u8,
        slot: u8,
        max_equip_slots: u8,
    ) -> Vec<ProjectionUpdate> {
        let ack = account
            .equipped
            .get(&(index, slot))
            .cloned()
            .unwrap_or(EquipAck235 {
                index,
                slot,
                token: 0,
                name: String::new(),
            });
        let equipped = (0..max_equip_slots)
            .map(|slot| account.equipped.get(&(index, slot)).cloned())
            .collect::<Vec<_>>();
        let pets = account.pets.values().cloned().collect::<Vec<_>>();
        vec![
            ProjectionUpdate::EquipAck235(ack),
            ProjectionUpdate::Player106(Player106Projection {
                index,
                equipped: equipped.clone(),
            }),
            ProjectionUpdate::Profile291(Profile291Projection {
                index,
                equipped,
                pet_slots: pets,
            }),
            ProjectionUpdate::Cosmetic566(Cosmetic566Projection { index }),
        ]
    }

    fn require_enabled(&self) -> Result<(), EquipError> {
        self.config
            .enabled
            .then_some(())
            .ok_or(EquipError::Disabled)
    }

    fn session(&self, session_id: u64) -> Result<RegisteredSession, EquipError> {
        self.sessions
            .get(&session_id)
            .copied()
            .ok_or(EquipError::UnknownSession)
    }

    fn validate_index_slot(&self, index: u8, slot: u8) -> Result<(), EquipError> {
        if index >= MAX_EQUIP_SLOTS {
            return Err(EquipError::InvalidIndex);
        }
        if slot >= self.config.max_equip_slots {
            return Err(EquipError::InvalidSlot);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(unlock_all: bool) -> F4MyPageEquipState {
        F4MyPageEquipState::new(HandlerConfig {
            enabled: true,
            unlock_all_sessions: unlock_all,
            ..HandlerConfig::default()
        })
        .expect("valid config")
    }

    fn session(unlock_all: bool) -> SessionAccess {
        let mut session = SessionAccess::new(7, 99);
        if unlock_all {
            session = session.unlock_all();
        }
        session
    }

    #[test]
    fn owned_item_equip_projects_ack_and_room_surfaces() {
        let mut state = state(false);
        state.register_session(session(false)).expect("session");
        state
            .add_owned_item(7, OwnedItem::cosmetic(2350, "hat-a", None))
            .expect("item");
        let updates = state
            .handle_519(99, Equip519Request::new(0, 2, 2350, "hat-a"), 10)
            .expect("equip");
        assert!(matches!(updates[0], ProjectionUpdate::EquipAck235(ref ack) if ack.token == 2350));
        assert!(
            matches!(updates[1], ProjectionUpdate::Player106(ref p) if p.equipped[2].is_some())
        );
        assert!(
            matches!(updates[2], ProjectionUpdate::Profile291(ref p) if p.equipped[2].is_some())
        );
        assert_eq!(updates[3].opcode(), C2S_COSMETIC_NOTIFY_566);
    }

    #[test]
    fn pet_slot_projects_bounded_428_header() {
        let mut state = state(false);
        state.register_session(session(false)).expect("session");
        state
            .add_owned_item(7, OwnedItem::pet(4280, "pet-a", None))
            .expect("item");
        let updates = state
            .handle_pet_428(99, PetProjectionRequest::new(12, 4280, "pet-a"), 10)
            .expect("pet");
        let ProjectionUpdate::Pet428(pet) = &updates[0] else {
            panic!("expected pet projection");
        };
        assert_eq!(pet.encode_header(), [12, 0, 1]);
        assert_eq!(pet.token, Some(4280));
    }

    #[test]
    fn unowned_expired_and_invalid_slot_requests_fail_closed() {
        let mut state = state(false);
        state.register_session(session(false)).expect("session");
        assert_eq!(
            state.handle_519(99, Equip519Request::new(0, 0, 1, "missing"), 10),
            Err(EquipError::NotOwned)
        );
        state
            .add_owned_item(7, OwnedItem::cosmetic(2, "expired", Some(10)))
            .expect("item");
        assert_eq!(
            state.handle_519(99, Equip519Request::new(0, 0, 2, "expired"), 10),
            Err(EquipError::Expired)
        );
        assert_eq!(
            state.handle_519(99, Equip519Request::new(0, 8, 0, ""), 1),
            Err(EquipError::InvalidSlot)
        );
        assert_eq!(
            state.handle_pet_428(99, PetProjectionRequest::clear(MAX_PET_ROOM_SLOTS), 1),
            Err(EquipError::InvalidRoomSlot)
        );
    }

    #[test]
    fn unlock_all_is_session_scoped() {
        let mut state = state(true);
        state.register_session(session(true)).expect("session");
        let updates = state
            .handle_519(99, Equip519Request::new(0, 0, 9001, "catalog-item"), 10)
            .expect("unlock all session may project catalog item");
        assert!(matches!(updates[0], ProjectionUpdate::EquipAck235(ref ack) if ack.token == 9001));
        state
            .register_session(SessionAccess::new(7, 100))
            .expect("session");
        assert_eq!(
            state.handle_519(100, Equip519Request::new(0, 0, 9001, "catalog-item"), 10),
            Err(EquipError::NotOwned)
        );
    }

    #[test]
    fn disabled_default_is_fail_closed() {
        let mut state = F4MyPageEquipState::new(HandlerConfig::default()).expect("config");
        assert_eq!(
            state.register_session(SessionAccess::new(1, 1)),
            Err(EquipError::Disabled)
        );
    }
}
