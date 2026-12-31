//! Captured KR00967 mode2/selector3 framing profile only.
//! R1d foundation; limits: docs/PLAN.md#rust-r1 and existing codec evidence.
//! This measured profile does not establish other modes or original-server policy.
use crate::{CodecError, HEADER_LEN, Width, read_uint, write_uint};
use std::io;
mod account;
mod battle;
mod bomb_motion;
pub mod channel;
mod chat;
pub mod cosmetics;
pub mod custom_map;
pub mod f2_inround;
mod f2_modes;
pub mod f2_result175;
pub mod f2_special;
pub mod f3_monaction;
pub mod f3_pve;
pub mod f4_mypage_pet;
pub mod f4_shop_mypage;
pub mod f5_choco_commands;
mod f5_social;
pub mod f6_events;
pub mod f6_triggers;
pub mod hidden_catch;
pub mod inventory;
pub mod matching_tournament;
mod player;
mod room;
mod room_selection;
pub mod text949x;
pub use account::{
    AccountPackets, AccountTemplate, AuthFullGameProjection, CASH_SYNC_S2C_OPCODE,
    EXP_PERMILLE_MAX, LUCCI_RATE_S2C_OPCODE, LobbyUserSimpleEntry, cash18, cash227, decode_cash18,
    decode_cash227, decode_lucci_rate300, decode_lucci135, lobby_user_list69,
    lobby_user_list69_with_intro, local_own291, local_own291_with_levels,
    local_own291_with_progression, lucci_rate300, lucci135, own291, own291_with_intro,
    own291_with_level, own291_with_progression, read_auth_row_nexon_sn, user_simple_info_blob,
    user_simple_info_blob_with_intro, wire_cash_u32, wire_exp_permille_u32, wire_level_u16,
    wire_lucci_u32, with_full_game_auth_projection, with_identity_string, with_nexon_sn,
};
pub use battle::*;
pub use bomb_motion::{BombAction119, BombMotion162, rebind158};
pub use chat::{
    MAX_ROOM_CHAT_BYTES, MAX_ROOM_CHAT_REPLY_BYTES, chat28_from18, room_chat18,
    room_chat28_literal, whisper22, whisper25_literal, whisper25_pair,
};
pub use f2_modes::*;
pub use f4_mypage_pet::{Pet428Projection, PetInfo, PetList226, PetSay205, SystemTimeWire};
pub use f5_social::*;
pub use player::{PlayerTemplate, SlotAccessoryPacket};
pub use room::*;
pub use room_selection::*;

/// Captured header with opcode/length fields zeroed; encode recomputes both.
pub const HEADER: [u8; HEADER_LEN] = [
    0x69, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00,
    0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x01, 0x00, 0x00, 0x00,
];

pub fn header_matches(captured: &[u8]) -> bool {
    let Ok(mut normalized) = <[u8; HEADER_LEN]>::try_from(captured) else {
        return false;
    };
    normalized[5..9].fill(0);
    normalized[13..17].fill(0);
    normalized == HEADER
}

/// Object-mode flag carried in `header[1..5]` for `268`/`666` carriers (`0xC8`).
pub const OBJECT_PACKET_MODE: u32 = 200;

pub fn encode(opcode: u32, payload: &[u8], sequence: u32) -> Result<Vec<u8>, CodecError> {
    crate::encode(&HEADER, opcode, payload, sequence)
}

/// Encode a KR 00967 object-mode packet (`header[1..5] = 200`, `header[9..13] = subtype`).
pub fn encode_object(
    opcode: u32,
    subtype: u32,
    payload: &[u8],
    sequence: u32,
) -> Result<Vec<u8>, CodecError> {
    let mut header = HEADER;
    header[1..5].copy_from_slice(&OBJECT_PACKET_MODE.to_le_bytes());
    header[9..13].copy_from_slice(&subtype.to_le_bytes());
    crate::encode(&header, opcode, payload, sequence)
}

/// Measured107 body; transport/membership authority belongs to the service.
pub fn removal107(slot: u8, identity: u32) -> Result<Vec<u8>, CodecError> {
    let mut body = crate::write_uint(u64::from(slot), crate::Width::U8)?;
    body.extend(crate::write_uint(u64::from(identity), crate::Width::U32)?);
    body.extend(crate::write_uint(0, crate::Width::U8)?);
    Ok(body)
}

/// Measured110 body; the service selects the existing projected player state.
pub fn slot110(slot: u8, state: u32) -> Result<Vec<u8>, CodecError> {
    slot110_with_captain(slot, state, false)
}

/// `S->C 110` (`0x00DC6700`): byte 5 sets `slotRecord + 0x18` (`Character/CaptainFlag`).
pub fn slot110_with_captain(slot: u8, state: u32, is_captain: bool) -> Result<Vec<u8>, CodecError> {
    let mut body = crate::write_uint(u64::from(slot), crate::Width::U8)?;
    body.extend(crate::write_uint(u64::from(state), crate::Width::U32)?);
    body.extend(crate::write_uint(u64::from(is_captain), crate::Width::U8)?);
    Ok(body)
}

fn uint(b: &[u8], w: Width) -> io::Result<u64> {
    read_uint(b, w).map_err(io::Error::other)
}
fn put(v: u64, w: Width) -> io::Result<Vec<u8>> {
    write_uint(v, w).map_err(io::Error::other)
}

pub fn encode_bytes(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut at = 0;
    let mut out = Vec::new();
    while at < data.len() {
        let (n, w) = if data.len() - at >= 4 {
            (4, Width::U32)
        } else if data.len() - at >= 2 {
            (2, Width::U16)
        } else {
            (1, Width::U8)
        };
        let mut raw = [0; 8];
        raw[..n].copy_from_slice(&data[at..at + n]);
        out.extend(put(u64::from_le_bytes(raw), w)?);
        at += n;
    }
    Ok(out)
}

pub fn decode_bytes(mut encoded: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(encoded.len());
    while !encoded.is_empty() {
        let (n, w) = if encoded.len() >= 4 {
            (4, Width::U32)
        } else if encoded.len() >= 2 {
            (2, Width::U16)
        } else {
            (1, Width::U8)
        };
        let value = read_uint(&encoded[..n], w).map_err(io::Error::other)?;
        out.extend_from_slice(&value.to_le_bytes()[..n]);
        encoded = &encoded[n..];
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn donor_opcode_and_length_are_not_part_of_the_pinned_header_profile() {
        let mut captured = HEADER;
        captured[5..9].copy_from_slice(&175u32.to_le_bytes());
        captured[13..17].copy_from_slice(&1082u32.to_le_bytes());
        assert!(header_matches(&captured));
        assert!(!header_matches(&captured[..36]));
        for at in (0..HEADER_LEN).filter(|at| !(5..9).contains(at) && !(13..17).contains(at)) {
            let mut unsupported = captured;
            unsupported[at] ^= 1;
            assert!(
                !header_matches(&unsupported),
                "unexpectedly normalized byte {at}"
            );
        }
    }
}
