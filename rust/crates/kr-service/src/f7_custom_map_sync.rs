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
        payload.len() == self.payload.len() && sha256_hex(payload) == self.metadata.sha256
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

    /// Build the opt-in `S->C 666` reply (`sub 26/27/28/29/33`) for `C->S 268`
    /// `GoodList`/`NewMap`/`Best`/`Search`/`Festa` (`sub 8/9/10/11/14`) object packets.
    /// Returns 1 probe `CustomMapListEntry` (`0x004E4290`) on page `<= 1` for `NewMap`/`Best`.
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
                CustomMapListEntry, S2C_SUB_LOAD_BEST, S2C_SUB_LOAD_FESTA, S2C_SUB_LOAD_GOOD_LIST,
                S2C_SUB_LOAD_NEW_MAP, S2C_SUB_LOAD_SEARCH, decode_load_festa_req,
                decode_load_good_list_req, decode_load_list_req, decode_load_search_req,
                encode_empty_load_festa_res, encode_empty_load_good_list_res,
                encode_empty_load_list_res, encode_empty_load_search_res, encode_load_list_res,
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
                let reply = if page <= 1 {
                    let demo = CustomMapListEntry {
                        id: 1,
                        name: b"ProbeMap01",
                        creator: b"CookieA",
                        summary: b"2026-12-01",
                        metric_a: 1,
                        metric_b: 1,
                        extra: b"",
                    };
                    encode_load_list_res(page, sort, false, false, &[demo])?
                } else {
                    encode_empty_load_list_res(page, sort)?
                };
                Ok(Some((reply_sub, reply)))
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
