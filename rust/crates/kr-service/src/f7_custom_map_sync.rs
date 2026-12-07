//! Opt-in room policy for normalized F7 maps. The KR 00967 Type 666 dispatcher
//! and hash-check serializer are static evidence (p283/p303). SHA-256, the
//! transfer steps, and the start gate below are local policy; KR room handoff,
//! guest sync, and wire encoding remain unmeasured.
#![deny(unsafe_code)]

use crate::{
    custom_map_store::{CustomMapMetadata, CustomMapStore, CustomMapStoreError},
    sha256_hex,
};
use kr_wire::kr00967::custom_map::{
    CUSTOM_MAP_TYPE_666_ANCHORS, CustomMap, CustomMapError, MAX_CUSTOM_MAP_BYTES,
};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    error::Error,
    fmt,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapSelectionId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GuestMembership {
    guest_id: u64,
    epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransferId(u64);

/// Cache evidence supplied by the trusted caller after checking its origin.
/// A digest claimed by a remote guest is not verified cache evidence.
#[derive(Clone, Copy, Debug)]
pub enum GuestCache<'a> {
    VerifiedPayload(&'a [u8]),
    Missing,
    Untrusted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuestHashCheck {
    CacheHit,
    TransferRequired(TransferId),
}

#[derive(Debug)]
pub enum CustomMapSyncError {
    NotHost,
    WrongPacketType,
    MapNotFound,
    Store(CustomMapStoreError),
    InvalidMap(CustomMapError),
    HostCannotJoinAsGuest,
    GuestAlreadyActive,
    InactiveGuest,
    NoSelection,
    StaleSelection,
    MissingCache,
    UntrustedCache,
    InvalidCacheLength,
    InactiveTransfer,
    InvalidChunkSize,
    IncompleteTransfer,
    TransferPayloadMismatch,
    EpochExhausted,
    Wire,
    UnresolvedContract,
    NotReady,
}

impl fmt::Display for CustomMapSyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::NotHost => "only the room host can change the custom map",
            Self::WrongPacketType => "expected CustomMap Type 666",
            Self::MapNotFound => "custom map is missing from the store",
            Self::Store(error) => return write!(f, "custom map store: {error}"),
            Self::InvalidMap(error) => return write!(f, "custom map validation: {error}"),
            Self::HostCannotJoinAsGuest => "the host cannot join as a guest",
            Self::GuestAlreadyActive => "guest is already active",
            Self::InactiveGuest => "guest membership is no longer active",
            Self::NoSelection => "no custom map is selected",
            Self::StaleSelection => "custom map selection has changed",
            Self::MissingCache => "guest cache is missing",
            Self::UntrustedCache => "guest cache is untrusted",
            Self::InvalidCacheLength => "guest cache payload length is out of bounds",
            Self::InactiveTransfer => "guest transfer is no longer active",
            Self::InvalidChunkSize => "custom map chunk size is out of bounds",
            Self::IncompleteTransfer => "custom map transfer is incomplete",
            Self::TransferPayloadMismatch => "transferred payload does not match the selected map",
            Self::EpochExhausted => "custom map sync sequence exhausted",
            Self::Wire => "invalid custom map packet or selection",
            Self::UnresolvedContract => "custom map operation has no approved wire implementation",
            Self::NotReady => "custom map has not been loaded by the current roster",
        };
        f.write_str(message)
    }
}

impl Error for CustomMapSyncError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Store(error) => Some(error),
            Self::InvalidMap(error) => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub struct SelectedCustomMap {
    id: MapSelectionId,
    metadata: CustomMapMetadata,
    map: CustomMap,
    payload: Vec<u8>,
    native: Option<NativeSelection>,
}

impl SelectedCustomMap {
    pub fn id(&self) -> MapSelectionId {
        self.id
    }

    pub fn metadata(&self) -> &CustomMapMetadata {
        &self.metadata
    }

    pub fn payload_len(&self) -> usize {
        self.payload.len()
    }

    fn matches_payload(&self, payload: &[u8]) -> bool {
        self.native.is_none()
            && payload.len() == self.payload.len()
            && sha256_hex(payload) == self.metadata.sha256
    }
}

#[derive(Debug)]
enum GuestState {
    Pending,
    Transferring { id: TransferId, sent: usize },
    Synchronized(MapSelectionId),
}

#[derive(Debug)]
struct ActiveGuest {
    epoch: u64,
    state: GuestState,
}

/// One room's custom map state, created only when enabled by its caller.
/// The caller authenticates actor IDs, keeps membership tokens scoped to this
/// room instance, and serializes roster changes with the start decision.
#[derive(Debug)]
pub struct CustomMapSyncRoom {
    host_id: u64,
    trusted_palette: BTreeMap<u16, bool>,
    sequence: u64,
    selected: Option<SelectedCustomMap>,
    guests: BTreeMap<u64, ActiveGuest>,
}

impl CustomMapSyncRoom {
    /// Recognize static candidate IDs (and live r12 C->S 268 CustomMap list query
    /// `0x10C` from CCustomMapMgr `0x005A40AC`) for observation.
    pub(crate) fn is_live_probe_opcode(opcode: u32) -> bool {
        let anchors = CUSTOM_MAP_TYPE_666_ANCHORS;
        [anchors.packet_type, anchors.room_meta_opcode, 268].contains(&opcode)
    }

    pub(crate) fn observe_live_probe(opcode: u32, body: &[u8]) -> bool {
        Self::is_live_probe_opcode(opcode) && body.len() <= 65_536
    }

    /// Build the opt-in empty `S->C 666` reply (`sub 26/27/28/29/33`) for `C->S 268`
    /// `GoodList`/`NewMap`/`Best`/`Search`/`Festa` (`sub 8/9/10/11/14`) object packets.
    /// Non-empty entries (`kr_wire::kr00967::custom_map::encode_load_list_res`) invoke
    /// `CA.exe` `0x005B7210 -> 0x00806B50` (`libcef` 150x130 `.png` thumbnail), so the
    /// headless Wine probe keeps `count = 0`.
    pub(crate) fn empty_list_reply_for_probe(
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: &[u8],
    ) -> std::io::Result<Option<(u32, Vec<u8>)>> {
        use kr_wire::kr00967::{
            OBJECT_PACKET_MODE,
            custom_map::{
                C2S_CUSTOM_MAP_OPCODE, C2S_SUB_LOAD_BEST, C2S_SUB_LOAD_FESTA,
                C2S_SUB_LOAD_GOOD_LIST, C2S_SUB_LOAD_NEW_MAP, C2S_SUB_LOAD_SEARCH,
                S2C_SUB_LOAD_BEST, S2C_SUB_LOAD_FESTA, S2C_SUB_LOAD_GOOD_LIST,
                S2C_SUB_LOAD_NEW_MAP, S2C_SUB_LOAD_SEARCH, decode_load_festa_req,
                decode_load_good_list_req, decode_load_list_req, decode_load_search_req,
                encode_empty_load_festa_res, encode_empty_load_good_list_res,
                encode_empty_load_list_res, encode_empty_load_search_res,
            },
        };
        if opcode != C2S_CUSTOM_MAP_OPCODE || mode != OBJECT_PACKET_MODE {
            return Ok(None);
        }
        match subtype {
            C2S_SUB_LOAD_NEW_MAP | C2S_SUB_LOAD_BEST => {
                let (page, sort) = decode_load_list_req(body)?;
                let reply_sub = if subtype == C2S_SUB_LOAD_NEW_MAP {
                    S2C_SUB_LOAD_NEW_MAP
                } else {
                    S2C_SUB_LOAD_BEST
                };
                Ok(Some((reply_sub, encode_empty_load_list_res(page, sort)?)))
            }
            C2S_SUB_LOAD_FESTA => {
                decode_load_festa_req(body)?;
                Ok(Some((S2C_SUB_LOAD_FESTA, encode_empty_load_festa_res()?)))
            }
            C2S_SUB_LOAD_GOOD_LIST => {
                let (id, _cursor, query) = decode_load_good_list_req(body)?;
                Ok(Some((
                    S2C_SUB_LOAD_GOOD_LIST,
                    encode_empty_load_good_list_res(id, &query)?,
                )))
            }
            C2S_SUB_LOAD_SEARCH => {
                let (primary, _secondary) = decode_load_search_req(body)?;
                Ok(Some((
                    S2C_SUB_LOAD_SEARCH,
                    encode_empty_load_search_res(&primary)?,
                )))
            }
            _ => Ok(None),
        }
    }

    pub fn new(host_id: u64, trusted_palette: BTreeMap<u16, bool>) -> Self {
        Self {
            host_id,
            trusted_palette,
            sequence: 0,
            selected: None,
            guests: BTreeMap::new(),
        }
    }

    pub fn selected(&self) -> Option<&SelectedCustomMap> {
        self.selected.as_ref()
    }

    /// Load a bounded, integrity-checked store record and validate it against
    /// the room palette and a pin supplied by server policy. A rejected
    /// selection leaves the prior selection and guest states intact.
    pub fn select_map(
        &mut self,
        actor_id: u64,
        packet_type: u32,
        store: &CustomMapStore,
        owner_id: &str,
        map_id: &str,
        approved_pin: &str,
    ) -> Result<MapSelectionId, CustomMapSyncError> {
        self.check_host(actor_id)?;
        if packet_type != CUSTOM_MAP_TYPE_666_ANCHORS.packet_type {
            return Err(CustomMapSyncError::WrongPacketType);
        }
        let record = store
            .get(owner_id, map_id)
            .map_err(CustomMapSyncError::Store)?
            .ok_or(CustomMapSyncError::MapNotFound)?;
        let map = CustomMap::parse_normalized(&record.payload, &self.trusted_palette)
            .map_err(CustomMapSyncError::InvalidMap)?;
        map.verify_pin(approved_pin)
            .map_err(CustomMapSyncError::InvalidMap)?;
        let id = MapSelectionId(next_epoch(&mut self.sequence)?);
        self.selected = Some(SelectedCustomMap {
            id,
            metadata: record.metadata,
            map,
            payload: record.payload,
            native: None,
        });
        self.reset_guests();
        Ok(id)
    }

    pub fn cancel_selection(&mut self, actor_id: u64) -> Result<(), CustomMapSyncError> {
        self.check_host(actor_id)?;
        self.selected = None;
        self.reset_guests();
        Ok(())
    }

    pub fn add_guest(&mut self, guest_id: u64) -> Result<GuestMembership, CustomMapSyncError> {
        if guest_id == self.host_id {
            return Err(CustomMapSyncError::HostCannotJoinAsGuest);
        }
        match self.guests.entry(guest_id) {
            Entry::Occupied(_) => Err(CustomMapSyncError::GuestAlreadyActive),
            Entry::Vacant(entry) => {
                let epoch = next_epoch(&mut self.sequence)?;
                entry.insert(ActiveGuest {
                    epoch,
                    state: GuestState::Pending,
                });
                Ok(GuestMembership { guest_id, epoch })
            }
        }
    }

    pub fn remove_guest(&mut self, guest: GuestMembership) -> Result<(), CustomMapSyncError> {
        match self.guests.entry(guest.guest_id) {
            Entry::Occupied(entry) if entry.get().epoch == guest.epoch => {
                entry.remove();
                Ok(())
            }
            _ => Err(CustomMapSyncError::InactiveGuest),
        }
    }

    /// A fresh check replaces prior evidence for this guest and selection.
    /// Only a verified cache with a different digest starts a transfer.
    pub fn check_guest_hash(
        &mut self,
        guest: GuestMembership,
        selection: MapSelectionId,
        cache: GuestCache<'_>,
    ) -> Result<GuestHashCheck, CustomMapSyncError> {
        let selected = self
            .selected
            .as_ref()
            .ok_or(CustomMapSyncError::NoSelection)?;
        if selection != selected.id {
            return Err(CustomMapSyncError::StaleSelection);
        }
        let state = guest_state(&mut self.guests, guest)?;
        *state = GuestState::Pending;
        let payload = match cache {
            GuestCache::VerifiedPayload(payload) => payload,
            GuestCache::Missing => return Err(CustomMapSyncError::MissingCache),
            GuestCache::Untrusted => return Err(CustomMapSyncError::UntrustedCache),
        };
        if !(1..=MAX_CUSTOM_MAP_BYTES).contains(&payload.len()) {
            return Err(CustomMapSyncError::InvalidCacheLength);
        }
        if selected.matches_payload(payload) {
            *state = GuestState::Synchronized(selection);
            return Ok(GuestHashCheck::CacheHit);
        }
        let id = TransferId(next_epoch(&mut self.sequence)?);
        *state = GuestState::Transferring { id, sent: 0 };
        Ok(GuestHashCheck::TransferRequired(id))
    }

    /// Return the next contiguous slice of the selected payload. Delivery is
    /// the caller's responsibility; serving the last chunk does not mark ready.
    pub fn next_guest_chunk(
        &mut self,
        guest: GuestMembership,
        transfer: TransferId,
        max_bytes: usize,
    ) -> Result<Option<&[u8]>, CustomMapSyncError> {
        if !(1..=MAX_CUSTOM_MAP_BYTES).contains(&max_bytes) {
            return Err(CustomMapSyncError::InvalidChunkSize);
        }
        let selected = self
            .selected
            .as_ref()
            .ok_or(CustomMapSyncError::NoSelection)?;
        let state = guest_state(&mut self.guests, guest)?;
        let sent = transfer_progress(state, transfer)?;
        if *sent == selected.payload_len() {
            return Ok(None);
        }
        let start = *sent;
        *sent += max_bytes.min(selected.payload_len() - start);
        Ok(Some(&selected.payload[start..*sent]))
    }

    /// Verify the actual assembled bytes supplied by the trusted caller.
    /// Incomplete delivery can continue; a mismatched completion cancels it.
    pub fn complete_guest_sync(
        &mut self,
        guest: GuestMembership,
        transfer: TransferId,
        received_payload: &[u8],
    ) -> Result<(), CustomMapSyncError> {
        let selected = self
            .selected
            .as_ref()
            .ok_or(CustomMapSyncError::NoSelection)?;
        let state = guest_state(&mut self.guests, guest)?;
        if *transfer_progress(state, transfer)? != selected.payload_len() {
            return Err(CustomMapSyncError::IncompleteTransfer);
        }
        *state = GuestState::Pending;
        if !selected.matches_payload(received_payload) {
            return Err(CustomMapSyncError::TransferPayloadMismatch);
        }
        *state = GuestState::Synchronized(selected.id);
        Ok(())
    }

    /// Every active guest must have verified the current selection's digest.
    /// The validated map must also have enough spawns for the current roster.
    pub fn ready_to_start(&self) -> bool {
        self.selected.as_ref().is_some_and(|selected| {
            selected.map.validate_roster(self.guests.len() + 1).is_ok()
                && selected.native.as_ref().is_none_or(|native| native.host_loaded)
                && self.guests.values().all(
                    |guest| matches!(guest.state, GuestState::Synchronized(id) if id == selected.id),
                )
        })
    }

    fn check_host(&self, actor_id: u64) -> Result<(), CustomMapSyncError> {
        if actor_id != self.host_id {
            return Err(CustomMapSyncError::NotHost);
        }
        Ok(())
    }

    fn reset_guests(&mut self) {
        for guest in self.guests.values_mut() {
            guest.state = GuestState::Pending;
        }
    }
}

fn next_epoch(sequence: &mut u64) -> Result<u64, CustomMapSyncError> {
    *sequence = sequence
        .checked_add(1)
        .ok_or(CustomMapSyncError::EpochExhausted)?;
    Ok(*sequence)
}

fn guest_state(
    guests: &mut BTreeMap<u64, ActiveGuest>,
    guest: GuestMembership,
) -> Result<&mut GuestState, CustomMapSyncError> {
    guests
        .get_mut(&guest.guest_id)
        .filter(|active| active.epoch == guest.epoch)
        .map(|active| &mut active.state)
        .ok_or(CustomMapSyncError::InactiveGuest)
}

fn transfer_progress(
    state: &mut GuestState,
    transfer: TransferId,
) -> Result<&mut usize, CustomMapSyncError> {
    match state {
        GuestState::Transferring { id, sent } if *id == transfer => Ok(sent),
        _ => Err(CustomMapSyncError::InactiveTransfer),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::custom_map_store::CustomMapPolicy;
    use kr_wire::kr00967::custom_map::CUSTOM_MAP_SCHEMA;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);

    fn fixture() -> (CustomMapStore, Vec<u8>, String, PathBuf) {
        let id = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("kr-f7-sync-{id}"));
        let payload = format!(
            "{{\"schema\":\"{CUSTOM_MAP_SCHEMA}\",\"width\":15,\"height\":13,\"spawns\":[[0,0],[1,0],[2,0]],\"tiles\":[{}]}}",
            (0..195).map(|_| "0").collect::<Vec<_>>().join(",")
        ).into_bytes();
        let palette = BTreeMap::from([(0, true)]);
        let map = CustomMap::parse_normalized(&payload, &palette).expect("fixture map");
        let pin = map.content_pin().to_owned();
        let store = CustomMapStore::with_palette(
            &root,
            CustomMapPolicy {
                enabled: true,
                max_maps_per_owner: 4,
                max_payload_bytes: MAX_CUSTOM_MAP_BYTES,
            },
            palette,
        )
        .expect("fixture store");
        store.save("owner", "map", &payload).expect("save fixture");
        (store, payload, pin, root)
    }

    fn room_with_guest() -> (
        CustomMapSyncRoom,
        CustomMapStore,
        Vec<u8>,
        String,
        GuestMembership,
        PathBuf,
    ) {
        let (store, payload, pin, root) = fixture();
        let mut room = CustomMapSyncRoom::new(1, BTreeMap::from([(0, true)]));
        let guest = room.add_guest(2).expect("guest joins");
        (room, store, payload, pin, guest, root)
    }

    #[test]
    fn cache_hit_allows_start() {
        let (mut room, store, payload, pin, guest, root) = room_with_guest();
        let selection = room
            .select_map(1, 666, &store, "owner", "map", &pin)
            .expect("select");
        assert!(matches!(
            room.check_guest_hash(guest, selection, GuestCache::VerifiedPayload(&payload)),
            Ok(GuestHashCheck::CacheHit)
        ));
        assert!(room.ready_to_start());
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn hash_mismatch_transfers_and_completes() {
        let (mut room, store, _payload, pin, guest, root) = room_with_guest();
        let selection = room
            .select_map(1, 666, &store, "owner", "map", &pin)
            .expect("select");
        let transfer =
            match room.check_guest_hash(guest, selection, GuestCache::VerifiedPayload(b"old")) {
                Ok(GuestHashCheck::TransferRequired(id)) => id,
                other => panic!("unexpected hash result: {other:?}"),
            };
        let mut received = Vec::new();
        while let Some(chunk) = room.next_guest_chunk(guest, transfer, 31).expect("chunk") {
            received.extend_from_slice(chunk);
        }
        room.complete_guest_sync(guest, transfer, &received)
            .expect("complete");
        assert!(room.ready_to_start());
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn start_is_blocked_until_every_guest_is_synchronized() {
        let (mut room, store, payload, pin, first, root) = room_with_guest();
        let second = room.add_guest(3).expect("second guest joins");
        let selection = room
            .select_map(1, 666, &store, "owner", "map", &pin)
            .expect("select");
        room.check_guest_hash(first, selection, GuestCache::VerifiedPayload(&payload))
            .expect("first ready");
        assert!(!room.ready_to_start());
        room.check_guest_hash(second, selection, GuestCache::VerifiedPayload(&payload))
            .expect("second ready");
        assert!(room.ready_to_start());
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn changing_map_invalidates_guest_syncs_and_departure_is_clean() {
        let (mut room, store, payload, pin, guest, root) = room_with_guest();
        let selection = room
            .select_map(1, 666, &store, "owner", "map", &pin)
            .expect("select");
        room.check_guest_hash(guest, selection, GuestCache::VerifiedPayload(&payload))
            .expect("ready");
        let changed_selection = room
            .select_map(1, 666, &store, "owner", "map", &pin)
            .expect("change map");
        assert_ne!(selection, changed_selection);
        assert!(!room.ready_to_start());
        room.cancel_selection(1).expect("cancel");
        assert!(!room.ready_to_start());
        assert!(room.remove_guest(guest).is_ok());
        assert!(matches!(
            room.remove_guest(guest),
            Err(CustomMapSyncError::InactiveGuest)
        ));
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn bounds_and_untrusted_cache_fail_closed() {
        let (mut room, store, _payload, pin, guest, root) = room_with_guest();
        let selection = room
            .select_map(1, 666, &store, "owner", "map", &pin)
            .expect("select");
        assert!(matches!(
            room.check_guest_hash(guest, selection, GuestCache::Missing),
            Err(CustomMapSyncError::MissingCache)
        ));
        assert!(matches!(
            room.check_guest_hash(guest, selection, GuestCache::Untrusted),
            Err(CustomMapSyncError::UntrustedCache)
        ));
        assert!(matches!(
            room.check_guest_hash(guest, selection, GuestCache::VerifiedPayload(&[])),
            Err(CustomMapSyncError::InvalidCacheLength)
        ));
        assert!(matches!(
            room.next_guest_chunk(guest, TransferId(9), 0),
            Err(CustomMapSyncError::InvalidChunkSize)
        ));
        assert!(!room.ready_to_start());
        assert!(matches!(
            room.select_map(1, 665, &store, "owner", "map", &pin),
            Err(CustomMapSyncError::WrongPacketType)
        ));
        fs::remove_dir_all(root).expect("cleanup");
    }

    #[test]
    fn live_probe_accepts_custom_map_list_268_and_bounds_body_length() {
        assert!(CustomMapSyncRoom::is_live_probe_opcode(268));
        assert!(CustomMapSyncRoom::observe_live_probe(
            268,
            &[0x96, 0xca, 0x53, 0x95, 0x5a]
        ));
        assert!(!CustomMapSyncRoom::observe_live_probe(
            268,
            &vec![0u8; 65_537]
        ));
    }

    #[test]
    fn empty_list_reply_handles_festa_good_list_and_search_probes() {
        use kr_wire::kr00967::{
            OBJECT_PACKET_MODE,
            custom_map::{
                C2S_CUSTOM_MAP_OPCODE, C2S_SUB_LOAD_FESTA, C2S_SUB_LOAD_GOOD_LIST,
                C2S_SUB_LOAD_SEARCH, S2C_SUB_LOAD_FESTA, S2C_SUB_LOAD_GOOD_LIST,
                S2C_SUB_LOAD_SEARCH, encode_empty_load_good_list_res,
            },
        };
        assert_eq!(
            CustomMapSyncRoom::empty_list_reply_for_probe(
                C2S_CUSTOM_MAP_OPCODE,
                OBJECT_PACKET_MODE,
                C2S_SUB_LOAD_FESTA,
                &[],
            )
            .unwrap(),
            Some((S2C_SUB_LOAD_FESTA, vec![0xa5, 0x69, 0xa5, 0x69]))
        );

        let mut good_req = Vec::new();
        good_req.extend(kr_wire::write_uint(42, kr_wire::Width::U32).unwrap());
        good_req.extend(kr_wire::write_uint(0, kr_wire::Width::U64).unwrap());
        good_req.extend(kr_wire::write_uint(0, kr_wire::Width::U16).unwrap());
        assert_eq!(
            CustomMapSyncRoom::empty_list_reply_for_probe(
                C2S_CUSTOM_MAP_OPCODE,
                OBJECT_PACKET_MODE,
                C2S_SUB_LOAD_GOOD_LIST,
                &good_req,
            )
            .unwrap(),
            Some((
                S2C_SUB_LOAD_GOOD_LIST,
                encode_empty_load_good_list_res(42, &[]).unwrap(),
            ))
        );

        let mut search_req = Vec::new();
        search_req.extend(kr_wire::write_uint(0, kr_wire::Width::U16).unwrap());
        search_req.extend(kr_wire::write_uint(0, kr_wire::Width::U16).unwrap());
        assert_eq!(
            CustomMapSyncRoom::empty_list_reply_for_probe(
                C2S_CUSTOM_MAP_OPCODE,
                OBJECT_PACKET_MODE,
                C2S_SUB_LOAD_SEARCH,
                &search_req,
            )
            .unwrap(),
            Some((S2C_SUB_LOAD_SEARCH, vec![0xa5, 0x69, 0xa5, 0x69]))
        );
    }
}

use crate::custom_map_store::{NativeMapListItem, ValidatedCustomMap};
use kr_wire::kr00967::custom_map::{
    CustomMapHashSlot, CustomMapLoad, CustomMapLoadPayload, CustomMapPage, CustomMapPcSlot,
    CustomMapPublish, CustomMapReply, CustomMapRequest, CustomMapRows, CustomMapSlots,
    CustomMapStart104,
};

const MAX_OBJECT_QUERY: usize = 256;
const MAX_MAPS_PER_PAGE: usize = 16;

impl From<CustomMapStoreError> for CustomMapSyncError {
    fn from(error: CustomMapStoreError) -> Self {
        Self::Store(error)
    }
}

#[derive(Clone, Copy)]
pub struct CustomMapActor {
    /// Trusted account identity and server time from the adapter.
    pub account_id: u64,
    pub now_utc: u64,
}

/// Native grids and the client's cache hash are unresolved in p466. A native
/// implementation must validate the entire published blob and convert its
/// grid to normalized storage; accepting an arbitrary blob is insufficient.
pub trait CustomMapObjectPolicy {
    fn validate_publish(
        &self,
        actor: CustomMapActor,
        editor: bool,
        publish: &CustomMapPublish,
    ) -> Result<ValidatedCustomMap, CustomMapSyncError>;

    fn check_hash(
        &self,
        _actor: CustomMapActor,
        _arg: u64,
        _query: &[u8],
        _hashes: [u32; 2],
        _owner_slots: [CustomMapHashSlot; 2],
    ) -> Result<[CustomMapHashSlot; 2], CustomMapSyncError> {
        Err(CustomMapSyncError::UnresolvedContract)
    }

    fn report(&self, _actor: CustomMapActor, _text: &[u8]) -> Result<(), CustomMapSyncError> {
        Err(CustomMapSyncError::UnresolvedContract)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct CustomMapPacket {
    pub opcode: u32,
    pub subtype: u32,
    pub body: Vec<u8>,
}

fn object_reply(reply: CustomMapReply) -> Result<CustomMapPacket, CustomMapSyncError> {
    Ok(CustomMapPacket {
        opcode: CustomMapReply::OPCODE,
        subtype: reply.subtype(),
        body: reply.encode().map_err(|_| CustomMapSyncError::Wire)?,
    })
}

fn validate_queries(queries: &[&[u8]]) -> Result<(), CustomMapSyncError> {
    if queries
        .iter()
        .any(|data| data.len() > MAX_OBJECT_QUERY || data.contains(&0))
    {
        return Err(CustomMapSyncError::Wire);
    }
    Ok(())
}

fn matches_query(row: &NativeMapListItem, query: &[u8]) -> bool {
    query.is_empty()
        || [&row.entry.name, &row.entry.creator, &row.entry.summary]
            .iter()
            .any(|field| {
                field
                    .windows(query.len())
                    .any(|window| window.eq_ignore_ascii_case(query))
            })
}

fn sort_native(rows: &mut [NativeMapListItem], best: bool) {
    rows.sort_unstable_by_key(|row| {
        std::cmp::Reverse((
            if best { row.entry.metric_a } else { 0 },
            row.published_at,
            row.entry.id,
        ))
    });
}

/// Object-mode browse and authoring. A separate room membership token is
/// required for a load that participates in a room's start gate.
pub struct CustomMapObjectDispatcher<'a> {
    pub store: &'a mut CustomMapStore,
    pub policy: &'a dyn CustomMapObjectPolicy,
}

impl CustomMapObjectDispatcher<'_> {
    pub fn dispatch(
        &mut self,
        actor: CustomMapActor,
        mode: u32,
        subtype: u32,
        body: &[u8],
    ) -> Result<CustomMapPacket, CustomMapSyncError> {
        if !self.store.policy().enabled {
            return Err(CustomMapStoreError::Disabled.into());
        }
        if actor.account_id == 0 {
            return Err(CustomMapSyncError::Wire);
        }
        let owner = actor.account_id.to_string();
        let request =
            CustomMapRequest::decode(mode, subtype, body).map_err(|_| CustomMapSyncError::Wire)?;
        let reply = match request {
            CustomMapRequest::CheckHash { arg, query, hashes } => {
                validate_queries(&[&query])?;
                let mut rows = self.store.native_list()?;
                sort_native(&mut rows, false);
                let slots = [0, 1].map(|slot| {
                    let row = rows
                        .iter()
                        .find(|row| row.owner_id == owner && row.slot == slot);
                    CustomMapHashSlot {
                        slot,
                        key: row.map_or(0, |row| row.entry.id),
                        name: row.map_or_else(Vec::new, |row| row.entry.name.clone()),
                    }
                });
                let slots = self.policy.check_hash(actor, arg, &query, hashes, slots)?;
                CustomMapReply::CheckHash { query, slots }
            }
            CustomMapRequest::PublishSlot { publish }
            | CustomMapRequest::PublishEditor { publish } => {
                validate_queries(&[&publish.name])?;
                if publish.map.0.is_empty()
                    || publish.map.0.len() > self.store.policy().max_payload_bytes
                {
                    return Err(CustomMapStoreError::PayloadTooLarge.into());
                }
                let validated = self
                    .policy
                    .validate_publish(actor, subtype == 3, &publish)?;
                let record =
                    self.store
                        .publish_native(&owner, publish.map.0, validated, actor.now_utc)?;
                let (status, [a, b]) = record.publish_fields();
                CustomMapReply::Publish {
                    query: publish.name,
                    status,
                    entry: record.list_item(0).entry,
                    a,
                    b,
                }
            }
            CustomMapRequest::Vote {
                a, key, text, c, d, ..
            } => {
                validate_queries(&[&text])?;
                let record = self.store.load_native(key)?;
                self.store
                    .record_good_vote(&record.metadata.map_id, actor.account_id)?;
                CustomMapReply::Vote {
                    a,
                    key,
                    accepted: true,
                    text,
                    c,
                    d,
                }
            }
            CustomMapRequest::Report { text } => {
                validate_queries(&[&text])?;
                self.policy.report(actor, &text)?;
                CustomMapReply::Report { text }
            }
            CustomMapRequest::Load { load } => {
                validate_queries(&[&load.query])?;
                let body = self.store.load_native(load.key)?.load_reply(load.query);
                if body.is_kind_1 != load.is_kind_1 {
                    return Err(CustomMapSyncError::Wire);
                }
                CustomMapReply::Load { load: body }
            }
            CustomMapRequest::Remove {
                flag,
                query,
                slot,
                key,
                ..
            } => {
                validate_queries(&[&query])?;
                let row = self.store.remove_native(&owner, key, slot)?;
                CustomMapReply::Remove {
                    flag,
                    query,
                    slot,
                    key,
                    entry: row.entry,
                }
            }
            CustomMapRequest::GoodList { id, cursor, query } => {
                validate_queries(&[&query])?;
                let mut rows = self.store.native_list()?;
                sort_native(&mut rows, true);
                let offset = usize::try_from(cursor).unwrap_or(usize::MAX);
                let entries = rows
                    .into_iter()
                    .filter(|row| row.entry.metric_a != 0 && matches_query(row, &query))
                    .skip(offset)
                    .take(MAX_MAPS_PER_PAGE)
                    .map(|row| row.entry)
                    .collect();
                CustomMapReply::GoodList {
                    id,
                    query,
                    entries: CustomMapRows(entries),
                }
            }
            CustomMapRequest::NewMaps { page, sort }
            | CustomMapRequest::BestMaps { page, sort } => {
                if sort != 0 {
                    return Err(CustomMapSyncError::UnresolvedContract);
                }
                let best = subtype == 10;
                let mut rows = self.store.native_list()?;
                sort_native(&mut rows, best);
                let start = (page as usize).saturating_mul(MAX_MAPS_PER_PAGE);
                let has_prev = start > 0 && !rows.is_empty();
                let has_next = start.saturating_add(MAX_MAPS_PER_PAGE) < rows.len();
                let entries = rows
                    .into_iter()
                    .skip(start)
                    .take(MAX_MAPS_PER_PAGE)
                    .map(|row| row.entry)
                    .collect();
                let page = CustomMapPage {
                    page,
                    sort,
                    has_prev,
                    has_next,
                    entries: CustomMapRows(entries),
                };
                if best {
                    CustomMapReply::BestMaps { page }
                } else {
                    CustomMapReply::NewMaps { page }
                }
            }
            CustomMapRequest::Search { primary, secondary } => {
                validate_queries(&[&primary, &secondary])?;
                let mut rows = self.store.native_list()?;
                sort_native(&mut rows, false);
                let entries = rows
                    .into_iter()
                    .filter(|row| matches_query(row, &primary) && matches_query(row, &secondary))
                    .take(MAX_MAPS_PER_PAGE)
                    .map(|row| row.entry)
                    .collect();
                CustomMapReply::Search {
                    query: primary,
                    entries: CustomMapRows(entries),
                }
            }
            CustomMapRequest::MyPc { query, slots, .. } => {
                validate_queries(&[&query])?;
                let mut rows = self.store.native_list()?;
                sort_native(&mut rows, false);
                let slots = slots
                    .0
                    .into_iter()
                    .filter_map(|slot| {
                        rows.iter()
                            .find(|row| row.owner_id == owner && row.slot == slot)
                            .map(|row| CustomMapPcSlot {
                                slot,
                                key: row.entry.id,
                                arg: row.pc_arg,
                            })
                    })
                    .collect();
                CustomMapReply::MyPc {
                    query,
                    slots: CustomMapSlots(slots),
                }
            }
            CustomMapRequest::Festa {} => CustomMapReply::Festa {
                entries: CustomMapRows::default(),
                indexes: CustomMapRows::default(),
            },
        };
        object_reply(reply)
    }
}

#[derive(Debug)]
struct NativeSelection {
    load: CustomMapLoadPayload,
    host_loaded: bool,
}

#[derive(Clone, Copy)]
pub enum CustomMapPeer {
    Host(u64),
    Guest(GuestMembership),
}

#[derive(Debug, PartialEq, Eq)]
pub struct CustomMapDelivery {
    pub selection: MapSelectionId,
    pub packet: CustomMapPacket,
}

#[derive(Debug)]
pub struct CustomMapStartHandoff<'a> {
    pub selection: MapSelectionId,
    pub key: u32,
    pub start: CustomMapStart104,
    pub map: &'a CustomMap,
}

impl CustomMapSyncRoom {
    /// Host counterpart of 268/6. Selects a separately approved grid and
    /// prepares the client buffer from the same verified stored record.
    pub fn select_native_map(
        &mut self,
        host: u64,
        store: &CustomMapStore,
        request: CustomMapLoad,
        approved_pin: &str,
    ) -> Result<CustomMapDelivery, CustomMapSyncError> {
        self.check_host(host)?;
        validate_queries(&[&request.query])?;
        let record = store.load_native(request.key)?;
        let load = record.load_reply(request.query);
        if load.is_kind_1 != request.is_kind_1 {
            return Err(CustomMapSyncError::Wire);
        }
        let map = CustomMap::parse_native_normalized(&record.normalized, &self.trusted_palette)
            .map_err(CustomMapSyncError::InvalidMap)?;
        map.verify_pin(approved_pin)
            .map_err(CustomMapSyncError::InvalidMap)?;
        let packet = object_reply(CustomMapReply::Load { load: load.clone() })?;
        let id = MapSelectionId(next_epoch(&mut self.sequence)?);
        self.selected = Some(SelectedCustomMap {
            id,
            metadata: record.metadata,
            map,
            payload: record.normalized,
            native: Some(NativeSelection {
                load,
                host_loaded: false,
            }),
        });
        self.reset_guests();
        Ok(CustomMapDelivery {
            selection: id,
            packet,
        })
    }

    /// A 268/6 from a current guest can only load the selected map, never
    /// change it or acknowledge a stale selection.
    pub fn native_guest_load(
        &self,
        guest: GuestMembership,
        request: CustomMapLoad,
    ) -> Result<CustomMapDelivery, CustomMapSyncError> {
        validate_queries(&[&request.query])?;
        let selected = self
            .selected
            .as_ref()
            .ok_or(CustomMapSyncError::NoSelection)?;
        if self
            .guests
            .get(&guest.guest_id)
            .is_none_or(|row| row.epoch != guest.epoch)
        {
            return Err(CustomMapSyncError::InactiveGuest);
        }
        let native = selected
            .native
            .as_ref()
            .ok_or(CustomMapSyncError::UnresolvedContract)?;
        if request.key != native.load.key || request.is_kind_1 != native.load.is_kind_1 {
            return Err(CustomMapSyncError::StaleSelection);
        }
        let mut load = native.load.clone();
        load.query = request.query;
        Ok(CustomMapDelivery {
            selection: selected.id,
            packet: object_reply(CustomMapReply::Load { load })?,
        })
    }

    /// The adapter must observe that the peer loaded the buffer. Sending a
    /// packet, or receiving a client-claimed digest, is not load evidence.
    pub fn confirm_native_load(
        &mut self,
        peer: CustomMapPeer,
        selection: MapSelectionId,
        evidence: GuestCache<'_>,
    ) -> Result<(), CustomMapSyncError> {
        if let CustomMapPeer::Host(host) = peer {
            self.check_host(host)?;
        }
        let selected = self
            .selected
            .as_mut()
            .ok_or(CustomMapSyncError::NoSelection)?;
        if selected.id != selection {
            return Err(CustomMapSyncError::StaleSelection);
        }
        let native = selected
            .native
            .as_mut()
            .ok_or(CustomMapSyncError::UnresolvedContract)?;
        match evidence {
            GuestCache::VerifiedPayload(bytes) if bytes == native.load.map.0 => {}
            GuestCache::VerifiedPayload(_) => {
                return Err(CustomMapSyncError::TransferPayloadMismatch);
            }
            GuestCache::Missing => return Err(CustomMapSyncError::MissingCache),
            GuestCache::Untrusted => return Err(CustomMapSyncError::UntrustedCache),
        }
        match peer {
            CustomMapPeer::Host(_) => native.host_loaded = true,
            CustomMapPeer::Guest(guest) => {
                *guest_state(&mut self.guests, guest)? = GuestState::Synchronized(selection);
            }
        }
        Ok(())
    }

    /// Hand the validated snapshot to the room start path. The regular 104
    /// config is retained for the caller's existing room checks and start flow.
    pub fn native_start_104(
        &self,
        host: u64,
        body: &[u8],
    ) -> Result<CustomMapStartHandoff<'_>, CustomMapSyncError> {
        self.check_host(host)?;
        let selected = self
            .selected
            .as_ref()
            .ok_or(CustomMapSyncError::NoSelection)?;
        let native = selected
            .native
            .as_ref()
            .ok_or(CustomMapSyncError::UnresolvedContract)?;
        let start = CustomMapStart104::decode(body).map_err(|_| CustomMapSyncError::Wire)?;
        if !self.ready_to_start() {
            return Err(CustomMapSyncError::NotReady);
        }
        Ok(CustomMapStartHandoff {
            selection: selected.id,
            key: native.load.key,
            start,
            map: &selected.map,
        })
    }
}
