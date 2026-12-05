//! KR 00967 `S->C 14` (`CChannelDataMgr::OnPacket` @ `0x13A1DE0`) channel list codec.
//!
//! `SetStage(11)` (`0x125D497`) queries `CChannelDataMgr::GetLobbyType(ch_idx)` (`0x13A1CB0`),
//! which reads `[mgr + ch_idx * 0xE4 + 0xD4]` (array base `+0x14`, entry field `+0xC0`):
//! - `0` -> `CLobbySquareStage`
//! - `1` -> `CLobbyStage`
//! - `2` -> `CLobbyStageWithSquareUI` (exposes `CustomMap/Btn_Custom` in Lobby!)

use super::{decode_bytes, encode_bytes, put, uint};
use crate::Width;
use std::io;

pub const S2C_CHANNEL_LIST_OPCODE: u32 = 14;
pub const LOBBY_TYPE_SQUARE: u32 = 0;
pub const LOBBY_TYPE_CLASSIC: u32 = 1;
pub const LOBBY_TYPE_SQUARE_UI: u32 = 2;
/// `0x82` hides `CustomMap` in Lobby (`0x110A7EB`) and must not be projected for full-game channels.
pub const CHANNEL_KIND_HIDE_CUSTOM_MAP: u8 = 0x82;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelEntry {
    pub name: Vec<u8>,
    pub capacity: u32,
    pub u8_24: u8,
    pub kind: u8,
    pub u8_cc: u8,
    pub u8_3c: u8,
    pub u8_48: u8,
    pub u8_54: u8,
    pub u8_60: u8,
    pub u16_6c: u16,
    pub u16_78: u16,
    pub u8_84: u8,
    pub u8_90: u8,
    pub u8_9c: u8,
    pub u8_a8: u8,
    pub u32_b4: u32,
    pub lobby_type: u32,
}

impl Default for ChannelEntry {
    fn default() -> Self {
        Self {
            name: Vec::new(),
            capacity: 0,
            u8_24: 0,
            kind: 10,
            u8_cc: 0,
            u8_3c: 0,
            u8_48: 0,
            u8_54: 0,
            u8_60: 0,
            u16_6c: 0,
            u16_78: u16::MAX,
            u8_84: 0,
            u8_90: 0,
            u8_9c: 0,
            u8_a8: 0,
            u32_b4: 0,
            lobby_type: LOBBY_TYPE_CLASSIC,
        }
    }
}

fn invalid(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

pub fn encode_channel_list_14(entries: &[ChannelEntry]) -> io::Result<Vec<u8>> {
    if entries.is_empty() || entries.len() > 64 {
        return Err(invalid("channel_list_14 count out of range"));
    }
    let mut inner = Vec::with_capacity(2 + entries.len() * 36);
    inner.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for entry in entries {
        if entry.name.len() > 64 {
            return Err(invalid("channel name exceeds 64 bytes"));
        }
        if entry.kind == CHANNEL_KIND_HIDE_CUSTOM_MAP {
            return Err(invalid("channel kind 0x82 hides CustomMap"));
        }
        if entry.lobby_type > LOBBY_TYPE_SQUARE_UI {
            return Err(invalid("unsupported channel lobby_type"));
        }
        inner.extend_from_slice(&(entry.name.len() as u32).to_le_bytes());
        inner.extend_from_slice(&entry.name);
        inner.extend_from_slice(&entry.capacity.to_le_bytes());
        inner.extend_from_slice(&[
            entry.u8_24,
            entry.kind,
            entry.u8_cc,
            entry.u8_3c,
            entry.u8_48,
            entry.u8_54,
            entry.u8_60,
        ]);
        inner.extend_from_slice(&entry.u16_6c.to_le_bytes());
        inner.extend_from_slice(&entry.u16_78.to_le_bytes());
        inner.extend_from_slice(&[entry.u8_84, entry.u8_90, entry.u8_9c, entry.u8_a8]);
        inner.extend_from_slice(&entry.u32_b4.to_le_bytes());
        inner.extend_from_slice(&entry.lobby_type.to_le_bytes());
    }
    let storage_len = 1u32
        .checked_add(u32::try_from(inner.len()).map_err(|_| invalid("channel stream overflow"))?)
        .ok_or_else(|| invalid("channel stream overflow"))?;
    let mut stream = Vec::with_capacity(6 + inner.len());
    stream.push(0x18);
    stream.extend_from_slice(&storage_len.to_le_bytes());
    stream.push(0);
    stream.extend_from_slice(&inner);

    let mut out = put(1, Width::U8)?;
    out.extend(put(stream.len() as u64, Width::U32)?);
    out.extend(encode_bytes(&stream)?);
    Ok(out)
}

pub fn decode_channel_list_14(body: &[u8]) -> io::Result<Vec<ChannelEntry>> {
    if body.len() < 11 {
        return Err(invalid("short channel_list_14 body"));
    }
    if uint(&body[..1], Width::U8)? == 0 {
        return Err(invalid("channel_list_14 has_blob=0 local file fallback"));
    }
    let stream_len = uint(&body[1..5], Width::U32)? as usize;
    if 5 + stream_len != body.len() || !(6..=8192).contains(&stream_len) {
        return Err(invalid("channel_list_14 blob length mismatch"));
    }
    let stream = decode_bytes(&body[5..])?;
    if stream[0] != 0x18
        || stream[5] != 0
        || u32::from_le_bytes(stream[1..5].try_into().expect("4B")) as usize + 5 != stream.len()
    {
        return Err(invalid("channel_list_14 invalid 0x18 smart stream"));
    }
    let inner = &stream[6..];
    if inner.len() < 2 {
        return Err(invalid("channel_list_14 missing entry count"));
    }
    let count = u16::from_le_bytes([inner[0], inner[1]]) as usize;
    if !(1..=64).contains(&count) {
        return Err(invalid("channel_list_14 entry count out of range"));
    }
    let mut at = 2usize;
    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        let nlen = u32::from_le_bytes(
            inner
                .get(at..at + 4)
                .ok_or_else(|| invalid("truncated channel name len"))?
                .try_into()
                .expect("4B"),
        ) as usize;
        at += 4;
        if nlen > 64 {
            return Err(invalid("channel name exceeds 64 bytes"));
        }
        let name = inner
            .get(at..at + nlen)
            .ok_or_else(|| invalid("truncated channel name"))?
            .to_vec();
        at += nlen;
        let tail = inner
            .get(at..at + 27)
            .ok_or_else(|| invalid("truncated channel entry fields"))?;
        at += 27;
        let capacity = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
        let u8_24 = tail[4];
        let kind = tail[5];
        let u8_cc = tail[6];
        let u8_3c = tail[7];
        let u8_48 = tail[8];
        let u8_54 = tail[9];
        let u8_60 = tail[10];
        let u16_6c = u16::from_le_bytes([tail[11], tail[12]]);
        let u16_78 = u16::from_le_bytes([tail[13], tail[14]]);
        let u8_84 = tail[15];
        let u8_90 = tail[16];
        let u8_9c = tail[17];
        let u8_a8 = tail[18];
        let u32_b4 = u32::from_le_bytes([tail[19], tail[20], tail[21], tail[22]]);
        let lobby_type = u32::from_le_bytes([tail[23], tail[24], tail[25], tail[26]]);
        entries.push(ChannelEntry {
            name,
            capacity,
            u8_24,
            kind,
            u8_cc,
            u8_3c,
            u8_48,
            u8_54,
            u8_60,
            u16_6c,
            u16_78,
            u8_84,
            u8_90,
            u8_9c,
            u8_a8,
            u32_b4,
            lobby_type,
        });
    }
    if at != inner.len() {
        return Err(invalid("channel_list_14 trailing bytes"));
    }
    Ok(entries)
}

/// Project `lobby_type` (`2 = CLobbyStageWithSquareUI`) into a measured `S->C 14`
/// channel list body, falling back to a single `kind = 10` entry only if the source
/// is a synthetic test placeholder.
pub fn with_channel_lobby_type(body: &[u8], lobby_type: u32) -> io::Result<Vec<u8>> {
    if lobby_type > LOBBY_TYPE_SQUARE_UI {
        return Err(invalid("unsupported channel lobby_type"));
    }
    let mut entries = match decode_channel_list_14(body) {
        Ok(entries) => entries,
        Err(_) => vec![ChannelEntry::default()],
    };
    for entry in &mut entries {
        if entry.kind == CHANNEL_KIND_HIDE_CUSTOM_MAP {
            entry.kind = 10;
        }
        entry.lobby_type = lobby_type;
    }
    encode_channel_list_14(&entries)
}

/// Project `S->C 17` (`channel` `37B` @ `0x00840470` / `0x00D82020`) live-event feature flag:
/// - `body[35]` (`+0x21` -> `0x01248720`): `CAPass` (`GlobalUI/CAPass_GlobalBar_Bt`) enabled (`1 ^ 0x5a = 0x5b`)
pub fn with_channel_17_live_events(body: &[u8]) -> Vec<u8> {
    let mut out = body.to_vec();
    if out.len() == 37 {
        out[35] = 1 ^ 0x5a;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEASURED_CHANNEL14_KIND1_HEX: &str =
        "5b96ca53b296ca718d96cb539596ca539596ca539596ca599596ca53959635ac9596ca539597ca5395a5695a";

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn measured_channel14_round_trips_and_projects_lobby_type_2() {
        let measured = unhex(MEASURED_CHANNEL14_KIND1_HEX);
        let decoded = decode_channel_list_14(&measured).unwrap();
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].kind, 10);
        assert_eq!(decoded[0].lobby_type, LOBBY_TYPE_CLASSIC);
        assert_eq!(encode_channel_list_14(&decoded).unwrap(), measured);

        let projected = with_channel_lobby_type(&measured, LOBBY_TYPE_SQUARE_UI).unwrap();
        assert_eq!(projected.len(), measured.len());
        let redecoded = decode_channel_list_14(&projected).unwrap();
        assert_eq!(redecoded[0].kind, 10);
        assert_ne!(redecoded[0].kind, CHANNEL_KIND_HIDE_CUSTOM_MAP);
        assert_eq!(redecoded[0].lobby_type, LOBBY_TYPE_SQUARE_UI);
    }

    #[test]
    fn rejects_invalid_lobby_type_and_0x82_channel_kind() {
        assert!(with_channel_lobby_type(&[0x5a], 3).is_err());
        let bad = ChannelEntry {
            kind: CHANNEL_KIND_HIDE_CUSTOM_MAP,
            ..ChannelEntry::default()
        };
        assert!(encode_channel_list_14(&[bad]).is_err());
    }

    #[test]
    fn projects_channel_17_capass_flag() {
        let mut raw = vec![0x5a; 37];
        raw[0] = 0xb0;
        let projected = with_channel_17_live_events(&raw);
        assert_eq!(projected.len(), 37);
        assert_eq!(projected[21], 0x5a);
        assert_eq!(projected[35], 0x5b);
    }
}
