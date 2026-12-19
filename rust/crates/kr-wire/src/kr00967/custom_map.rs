//! F7 normalized map validation for KR 00967.
//! Policy source: docs/evidence/content/f7-custom-map-spec.json (design).
//! Normalized JSON and content pins are for server storage. KR upload and
//! selection remain unmeasured, and validation grants no approval or authority.
//! Static anchors come from p233: docs/evidence/content/f5-f6-f7-ingame-wire-re.json.

use std::{
    collections::{BTreeMap, VecDeque},
    fmt::{self, Write as _},
};

pub const MAX_CUSTOM_MAP_BYTES: usize = 8192;
pub const MIN_CUSTOM_MAP_SPAWNS: usize = 2;
pub const MAX_CUSTOM_MAP_SPAWNS: usize = 8;
pub const CUSTOM_MAP_SCHEMA: &str = "kre-f7-normalized-map-v1";
pub const C2S_CUSTOM_MAP_OPCODE: u32 = 268;
pub const S2C_CUSTOM_MAP_OPCODE: u32 = 666;
pub const C2S_SUB_LOAD_GOOD_LIST: u32 = 8;
pub const C2S_SUB_LOAD_NEW_MAP: u32 = 9;
pub const C2S_SUB_LOAD_BEST: u32 = 10;
pub const C2S_SUB_LOAD_SEARCH: u32 = 11;
pub const C2S_SUB_LOAD_FESTA: u32 = 14;
pub const C2S_SUB_FESTA_CHANGE_VOTE: u32 = 15;
pub const C2S_SUB_FESTA_VOTE: u32 = 16;
pub const S2C_SUB_LOAD_GOOD_LIST: u32 = 26;
pub const S2C_SUB_LOAD_NEW_MAP: u32 = 27;
pub const S2C_SUB_LOAD_BEST: u32 = 28;
pub const S2C_SUB_LOAD_SEARCH: u32 = 29;
pub const S2C_SUB_LOAD_FESTA: u32 = 33;
pub const S2C_SUB_FESTA_MAP_IDX_LIST: u32 = 34;
pub const S2C_SUB_FESTA_GRADE: u32 = 35;
pub const S2C_SUB_FESTA_SCHEDULE: u32 = 36;
pub const S2C_SUB_FESTA_VOTE: u32 = 37;
pub const S2C_SUB_FESTA_CHANGE_VOTE: u32 = 38;
const MAX_LOAD_QUERY_BYTES: usize = 256;

fn read_masked_str(rest: &mut &[u8]) -> std::io::Result<Vec<u8>> {
    let (len_bytes, tail) = rest
        .split_at_checked(2)
        .ok_or_else(|| std::io::Error::other("truncated CustomMap string length"))?;
    let len =
        crate::read_uint(len_bytes, crate::Width::U16).map_err(std::io::Error::other)? as usize;
    if len > MAX_LOAD_QUERY_BYTES {
        return Err(std::io::Error::other("CustomMap string exceeds bound"));
    }
    let (encoded, after) = tail
        .split_at_checked(len)
        .ok_or_else(|| std::io::Error::other("truncated CustomMap string body"))?;
    *rest = after;
    super::decode_bytes(encoded)
}

fn write_masked_str(out: &mut Vec<u8>, bytes: &[u8]) -> std::io::Result<()> {
    if bytes.len() > MAX_LOAD_QUERY_BYTES {
        return Err(std::io::Error::other("CustomMap string exceeds bound"));
    }
    out.extend(
        crate::write_uint(bytes.len() as u64, crate::Width::U16).map_err(std::io::Error::other)?,
    );
    out.extend(super::encode_bytes(bytes)?);
    Ok(())
}

/// Decode `C->S 268` list queries (`P_REQ_LOAD_NEW_MAP` sub 9 / `P_REQ_LOAD_BEST` sub 10):
/// masked `u32 page` + masked `u8 sort` (`5B`).
pub fn decode_load_list_req(body: &[u8]) -> std::io::Result<(u32, u8)> {
    if body.len() != 5 {
        return Err(std::io::Error::other(
            "invalid CustomMap load list request length",
        ));
    }
    let page =
        crate::read_uint(&body[..4], crate::Width::U32).map_err(std::io::Error::other)? as u32;
    let sort =
        crate::read_uint(&body[4..5], crate::Width::U8).map_err(std::io::Error::other)? as u8;
    Ok((page, sort))
}

/// One entry read by `CA.exe` `0x004E4290` (`0x004E4180` base + 2×`u32` + `str`)
/// inside `P_RES_LOAD_NEW_MAP` (`sub 27`) / `P_RES_LOAD_BEST` (`sub 28`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomMapListEntry<'a> {
    pub id: u32,
    pub name: &'a [u8],
    pub creator: &'a [u8],
    pub summary: &'a [u8],
    pub metric_a: u32,
    pub metric_b: u32,
    pub extra: &'a [u8],
}

/// Encode `S->C 666` list replies (`P_RES_LOAD_NEW_MAP::Read` `0x004D78E0` sub 27 /
/// `P_RES_LOAD_BEST::Read` `0x004D7AD0` sub 28):
/// `u32 page, u8 sort, u8 prev, u8 next, u16 count`, followed by `count` entries
/// serialized in `0x004E4290` (`0x004E4180`) order (`u32, str, str, str, u32, u32, str`).
pub fn encode_load_list_res(
    page: u32,
    sort: u8,
    has_prev: bool,
    has_next: bool,
    entries: &[CustomMapListEntry<'_>],
) -> std::io::Result<Vec<u8>> {
    let count = u16::try_from(entries.len())
        .map_err(|_| std::io::Error::other("CustomMap list count exceeds u16"))?;
    let mut body = Vec::with_capacity(9 + entries.len() * 32);
    for (value, width) in [
        (u64::from(page), crate::Width::U32),
        (u64::from(sort), crate::Width::U8),
        (u64::from(has_prev), crate::Width::U8),
        (u64::from(has_next), crate::Width::U8),
        (u64::from(count), crate::Width::U16),
    ] {
        body.extend(crate::write_uint(value, width).map_err(std::io::Error::other)?);
    }
    for entry in entries {
        body.extend(
            crate::write_uint(u64::from(entry.id), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, entry.name)?;
        write_masked_str(&mut body, entry.creator)?;
        write_masked_str(&mut body, entry.summary)?;
        body.extend(
            crate::write_uint(u64::from(entry.metric_a), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(entry.metric_b), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, entry.extra)?;
    }
    Ok(body)
}

/// Encode empty `S->C 666` list replies (`P_RES_LOAD_NEW_MAP::Read` `0x004D78E0` sub 27 /
/// `P_RES_LOAD_BEST::Read` `0x004D7AD0` sub 28): `u32 page, u8 sort, u8 prev=0, u8 next=0, u16 count=0` (`9B`).
pub fn encode_empty_load_list_res(page: u32, sort: u8) -> std::io::Result<Vec<u8>> {
    encode_load_list_res(page, sort, false, false, &[])
}

/// Decode `C->S 268` Festa query (`P_REQ_LOAD_FESTA::Write` `0x004D86E0` sub 14): empty (`0B`).
pub fn decode_load_festa_req(body: &[u8]) -> std::io::Result<()> {
    if !body.is_empty() {
        return Err(std::io::Error::other(
            "invalid CustomMap Festa request length",
        ));
    }
    Ok(())
}

/// Encode `S->C 666 sub 33` Festa map list + user votes (`P_RES_LOAD_FESTA::Read` `0x004D8830`):
/// `u16 map_count` + `map_count * CustomMapListEntry` (`0x4E4290`) + `u16 vote_count` + `vote_count * (u32 map_id, u8 vote_type)`.
pub fn encode_load_festa_res(
    maps: &[CustomMapListEntry<'_>],
    votes: &[(u32, u8)],
) -> std::io::Result<Vec<u8>> {
    let map_count = u16::try_from(maps.len())
        .map_err(|_| std::io::Error::other("CustomMap Festa map count exceeds u16"))?;
    let vote_count = u16::try_from(votes.len())
        .map_err(|_| std::io::Error::other("CustomMap Festa vote count exceeds u16"))?;
    let mut body = Vec::with_capacity(4 + maps.len() * 32 + votes.len() * 5);
    body.extend(
        crate::write_uint(u64::from(map_count), crate::Width::U16)
            .map_err(std::io::Error::other)?,
    );
    for entry in maps {
        body.extend(
            crate::write_uint(u64::from(entry.id), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, entry.name)?;
        write_masked_str(&mut body, entry.creator)?;
        write_masked_str(&mut body, entry.summary)?;
        body.extend(
            crate::write_uint(u64::from(entry.metric_a), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(entry.metric_b), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, entry.extra)?;
    }
    body.extend(
        crate::write_uint(u64::from(vote_count), crate::Width::U16)
            .map_err(std::io::Error::other)?,
    );
    for &(map_id, vote_type) in votes {
        body.extend(
            crate::write_uint(u64::from(map_id), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(vote_type), crate::Width::U8)
                .map_err(std::io::Error::other)?,
        );
    }
    Ok(body)
}

/// Encode empty `S->C 666` Festa reply (`P_RES_LOAD_FESTA::Read` `0x004D8830` sub 33):
/// two masked `u16` counts equal to zero (`4B`).
pub fn encode_empty_load_festa_res() -> std::io::Result<Vec<u8>> {
    encode_load_festa_res(&[], &[])
}

/// One active `CCFesta` schedule window (`start..=end`), each as 8 `SYSTEMTIME` `u16` fields:
/// `[year, month, day_of_week, day, hour, minute, second, millisecond]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FestaScheduleWindow {
    pub start: [u16; 8],
    pub end: [u16; 8],
}

/// Encode `S->C 666 sub 36` (`P_RES_FESTA_SCHEDULE::Read` `0x005A1A40` + `0x005A19B0` + `0x014EE150`):
/// masked `u8 count` followed by `count` pairs of 8 masked `u16` `SYSTEMTIME` fields.
pub fn encode_festa_schedule_res(windows: &[FestaScheduleWindow]) -> std::io::Result<Vec<u8>> {
    let count = u8::try_from(windows.len())
        .map_err(|_| std::io::Error::other("Festa schedule window count exceeds u8"))?;
    let mut body = Vec::with_capacity(1 + windows.len() * 32);
    body.extend(
        crate::write_uint(u64::from(count), crate::Width::U8).map_err(std::io::Error::other)?,
    );
    for w in windows {
        for &word in &w.start {
            body.extend(
                crate::write_uint(u64::from(word), crate::Width::U16)
                    .map_err(std::io::Error::other)?,
            );
        }
        for &word in &w.end {
            body.extend(
                crate::write_uint(u64::from(word), crate::Width::U16)
                    .map_err(std::io::Error::other)?,
            );
        }
    }
    Ok(body)
}

/// Encode `S->C 666 sub 34` (`P_RES_FESTA_MAP_IDX_LIST::Read` `0x004D89F0`):
/// masked `u16 count` followed by `count` masked `u32` map IDs.
pub fn encode_festa_map_idx_list_res(map_ids: &[u32]) -> std::io::Result<Vec<u8>> {
    let count = u16::try_from(map_ids.len())
        .map_err(|_| std::io::Error::other("Festa map idx count exceeds u16"))?;
    let mut body = Vec::with_capacity(2 + map_ids.len() * 4);
    body.extend(
        crate::write_uint(u64::from(count), crate::Width::U16).map_err(std::io::Error::other)?,
    );
    for &id in map_ids {
        body.extend(
            crate::write_uint(u64::from(id), crate::Width::U32).map_err(std::io::Error::other)?,
        );
    }
    Ok(body)
}

/// Encode `S->C 666 sub 35` (`sub_5A6F30 -> sub_5DD200 -> sub_5DD500` `CFestaGradeMgr` update):
/// masked `u8 slot` (`0 = 1P`, `1 = 2P`), masked `u32 stream_len`, masked `CISmartStream` (`0x18`)
/// containing raw LE `u8 grade`, `u32 points`, `u32 wins`, `u32 plays`, `u32 reserved`.
pub fn encode_festa_grade_res(
    slot: u8,
    grade: u8,
    points: u32,
    wins: u32,
    plays: u32,
    reserved: u32,
) -> std::io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(17);
    inner.push(grade);
    inner.extend_from_slice(&points.to_le_bytes());
    inner.extend_from_slice(&wins.to_le_bytes());
    inner.extend_from_slice(&plays.to_le_bytes());
    inner.extend_from_slice(&reserved.to_le_bytes());
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut body = Vec::with_capacity(1 + 4 + stream.len());
    body.extend(
        crate::write_uint(u64::from(slot), crate::Width::U8).map_err(std::io::Error::other)?,
    );
    body.extend(
        crate::write_uint(stream.len() as u64, crate::Width::U32).map_err(std::io::Error::other)?,
    );
    body.extend(super::encode_bytes(&stream)?);
    Ok(body)
}

/// Bidirectional `P_FESTA_VOTE` (`C->S 268 sub 16` / `S->C 666 sub 37`, verified `0x004D8140` / `0x004D8270`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FestaVotePacket {
    pub step: u8,
    pub voter_name: Vec<u8>,
    pub account_sn: u64,
    pub map_id: u32,
    pub prev_map_id: u32,
    pub prev_account_sn: u64,
    pub flag53: u8,
    pub can_vote: u8,
    pub s1: Vec<u8>,
    pub s2: Vec<u8>,
    pub s3: Vec<u8>,
}

impl FestaVotePacket {
    pub fn decode(mut body: &[u8]) -> std::io::Result<Self> {
        fn take<'a>(rest: &mut &'a [u8], n: usize) -> std::io::Result<&'a [u8]> {
            let (head, tail) = rest
                .split_at_checked(n)
                .ok_or_else(|| std::io::Error::other("truncated P_FESTA_VOTE"))?;
            *rest = tail;
            Ok(head)
        }
        let step = crate::read_uint(take(&mut body, 1)?, crate::Width::U8)
            .map_err(std::io::Error::other)? as u8;
        let voter_name = read_masked_str(&mut body)?;
        let account_sn = crate::read_uint(take(&mut body, 8)?, crate::Width::U64)
            .map_err(std::io::Error::other)?;
        let map_id = crate::read_uint(take(&mut body, 4)?, crate::Width::U32)
            .map_err(std::io::Error::other)? as u32;
        let prev_map_id = crate::read_uint(take(&mut body, 4)?, crate::Width::U32)
            .map_err(std::io::Error::other)? as u32;
        let prev_account_sn = crate::read_uint(take(&mut body, 8)?, crate::Width::U64)
            .map_err(std::io::Error::other)?;
        let flag53 = crate::read_uint(take(&mut body, 1)?, crate::Width::U8)
            .map_err(std::io::Error::other)? as u8;
        let can_vote = crate::read_uint(take(&mut body, 1)?, crate::Width::U8)
            .map_err(std::io::Error::other)? as u8;
        let s1 = read_masked_str(&mut body)?;
        let s2 = read_masked_str(&mut body)?;
        let s3 = read_masked_str(&mut body)?;
        if !body.is_empty() {
            return Err(std::io::Error::other("trailing bytes in P_FESTA_VOTE"));
        }
        Ok(Self {
            step,
            voter_name,
            account_sn,
            map_id,
            prev_map_id,
            prev_account_sn,
            flag53,
            can_vote,
            s1,
            s2,
            s3,
        })
    }

    pub fn encode(&self) -> std::io::Result<Vec<u8>> {
        let mut body = Vec::with_capacity(64);
        body.extend(
            crate::write_uint(u64::from(self.step), crate::Width::U8)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, &self.voter_name)?;
        body.extend(
            crate::write_uint(self.account_sn, crate::Width::U64).map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(self.map_id), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(self.prev_map_id), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(self.prev_account_sn, crate::Width::U64)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(self.flag53), crate::Width::U8)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(self.can_vote), crate::Width::U8)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, &self.s1)?;
        write_masked_str(&mut body, &self.s2)?;
        write_masked_str(&mut body, &self.s3)?;
        Ok(body)
    }
}

/// Bidirectional `P_REQ_FESTA_CHANGE_VOTE` (`C->S 268 sub 15` / `S->C 666 sub 38`, verified `0x004D8450` / `0x004D8530`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FestaChangeVotePacket {
    pub voter_name: Vec<u8>,
    pub account_sn: u64,
    pub map_id: u32,
    pub extra_u64: u64,
    pub flag48: u8,
    pub s1: Vec<u8>,
    pub s2: Vec<u8>,
    pub s3: Vec<u8>,
}

impl FestaChangeVotePacket {
    pub fn decode(mut body: &[u8]) -> std::io::Result<Self> {
        fn take<'a>(rest: &mut &'a [u8], n: usize) -> std::io::Result<&'a [u8]> {
            let (head, tail) = rest
                .split_at_checked(n)
                .ok_or_else(|| std::io::Error::other("truncated P_REQ_FESTA_CHANGE_VOTE"))?;
            *rest = tail;
            Ok(head)
        }
        let voter_name = read_masked_str(&mut body)?;
        let account_sn = crate::read_uint(take(&mut body, 8)?, crate::Width::U64)
            .map_err(std::io::Error::other)?;
        let map_id = crate::read_uint(take(&mut body, 4)?, crate::Width::U32)
            .map_err(std::io::Error::other)? as u32;
        let extra_u64 = crate::read_uint(take(&mut body, 8)?, crate::Width::U64)
            .map_err(std::io::Error::other)?;
        let flag48 = crate::read_uint(take(&mut body, 1)?, crate::Width::U8)
            .map_err(std::io::Error::other)? as u8;
        let s1 = read_masked_str(&mut body)?;
        let s2 = read_masked_str(&mut body)?;
        let s3 = read_masked_str(&mut body)?;
        if !body.is_empty() {
            return Err(std::io::Error::other(
                "trailing bytes in P_REQ_FESTA_CHANGE_VOTE",
            ));
        }
        Ok(Self {
            voter_name,
            account_sn,
            map_id,
            extra_u64,
            flag48,
            s1,
            s2,
            s3,
        })
    }

    pub fn encode(&self) -> std::io::Result<Vec<u8>> {
        let mut body = Vec::with_capacity(56);
        write_masked_str(&mut body, &self.voter_name)?;
        body.extend(
            crate::write_uint(self.account_sn, crate::Width::U64).map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(self.map_id), crate::Width::U32)
                .map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(self.extra_u64, crate::Width::U64).map_err(std::io::Error::other)?,
        );
        body.extend(
            crate::write_uint(u64::from(self.flag48), crate::Width::U8)
                .map_err(std::io::Error::other)?,
        );
        write_masked_str(&mut body, &self.s1)?;
        write_masked_str(&mut body, &self.s2)?;
        write_masked_str(&mut body, &self.s3)?;
        Ok(body)
    }
}

/// Decode `C->S 268` GoodList query (`P_REQ_LOAD_GOOD_LIST::Write` `0x004D7BD0` sub 8):
/// masked `u32`, `u64`, and bounded `str`.
pub fn decode_load_good_list_req(body: &[u8]) -> std::io::Result<(u32, u64, Vec<u8>)> {
    let (head, mut rest) = body
        .split_at_checked(12)
        .ok_or_else(|| std::io::Error::other("truncated CustomMap GoodList request"))?;
    let id = crate::read_uint(&head[..4], crate::Width::U32).map_err(std::io::Error::other)? as u32;
    let cursor =
        crate::read_uint(&head[4..12], crate::Width::U64).map_err(std::io::Error::other)?;
    let query = read_masked_str(&mut rest)?;
    if !rest.is_empty() {
        return Err(std::io::Error::other(
            "trailing bytes in CustomMap GoodList request",
        ));
    }
    Ok((id, cursor, query))
}

/// Encode empty `S->C 666` GoodList reply (`P_RES_LOAD_GOOD_LIST::Read` `0x004D7D80` sub 26):
/// masked `u32`, bounded `str`, and `u16 count=0`.
pub fn encode_empty_load_good_list_res(id: u32, query: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::with_capacity(8 + query.len());
    body.extend(
        crate::write_uint(u64::from(id), crate::Width::U32).map_err(std::io::Error::other)?,
    );
    write_masked_str(&mut body, query)?;
    body.extend(crate::write_uint(0, crate::Width::U16).map_err(std::io::Error::other)?);
    Ok(body)
}

/// Decode `C->S 268` Search query (`P_REQ_LOAD_SEARCH::Write` `0x004D7E90` sub 11): two bounded `str` fields.
pub fn decode_load_search_req(mut body: &[u8]) -> std::io::Result<(Vec<u8>, Vec<u8>)> {
    let primary = read_masked_str(&mut body)?;
    let secondary = read_masked_str(&mut body)?;
    if !body.is_empty() {
        return Err(std::io::Error::other(
            "trailing bytes in CustomMap Search request",
        ));
    }
    Ok((primary, secondary))
}

/// Encode empty `S->C 666` Search reply (`P_RES_LOAD_SEARCH::Read` `0x004D8040` sub 29):
/// bounded `str` and `u16 count=0`.
pub fn encode_empty_load_search_res(query: &[u8]) -> std::io::Result<Vec<u8>> {
    let mut body = Vec::with_capacity(4 + query.len());
    write_masked_str(&mut body, query)?;
    body.extend(crate::write_uint(0, crate::Width::U16).map_err(std::io::Error::other)?);
    Ok(body)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomMapError {
    EmptyPayload,
    PayloadTooLarge,
    InvalidNormalizedJson,
    UnsupportedGrid,
    WrongTileCount,
    MissingTrustedPalette,
    UnknownTile(u16),
    InvalidSpawnCount,
    SpawnOutOfBounds([u16; 2]),
    DuplicateSpawn([u16; 2]),
    SolidSpawn([u16; 2]),
    UnreachableSpawn([u16; 2]),
    InsufficientSpawns,
    PinMismatch,
    UnmeasuredWireContract,
}

impl fmt::Display for CustomMapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPayload => f.write_str("empty custom map payload"),
            Self::PayloadTooLarge => write!(f, "custom map exceeds {MAX_CUSTOM_MAP_BYTES} bytes"),
            Self::InvalidNormalizedJson => f.write_str("invalid normalized custom map JSON"),
            Self::UnsupportedGrid => f.write_str("unsupported custom map grid"),
            Self::WrongTileCount => f.write_str("tile count does not match custom map grid"),
            Self::MissingTrustedPalette => f.write_str("no trusted custom map tile palette"),
            Self::UnknownTile(id) => {
                write!(f, "custom map tile {id} is not in the trusted palette")
            }
            Self::InvalidSpawnCount => write!(
                f,
                "custom map must have {MIN_CUSTOM_MAP_SPAWNS}–{MAX_CUSTOM_MAP_SPAWNS} spawns"
            ),
            Self::SpawnOutOfBounds([x, y]) => {
                write!(f, "custom map spawn ({x}, {y}) is out of bounds")
            }
            Self::DuplicateSpawn([x, y]) => write!(f, "duplicate custom map spawn ({x}, {y})"),
            Self::SolidSpawn([x, y]) => write!(f, "custom map spawn ({x}, {y}) is on a solid tile"),
            Self::UnreachableSpawn([x, y]) => {
                write!(f, "custom map spawn ({x}, {y}) is unreachable")
            }
            Self::InsufficientSpawns => f.write_str("custom map does not cover the active roster"),
            Self::PinMismatch => f.write_str("custom map content pin does not match"),
            Self::UnmeasuredWireContract => f.write_str("unmeasured_wire_contract"),
        }
    }
}

impl std::error::Error for CustomMapError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomMapGrid {
    width: u16,
    height: u16,
}

impl CustomMapGrid {
    pub const fn new(width: u16, height: u16) -> Result<Self, CustomMapError> {
        match (width, height) {
            (15, 13) | (21, 21) | (31, 13) => Ok(Self { width, height }),
            _ => Err(CustomMapError::UnsupportedGrid),
        }
    }

    /// Accepts all 5 grids supported by `CA.exe` `CCustomMap::ReadFromStream`
    /// (`0x004E3B70`): `15x13`, `15x27`, `21x21`, `31x13`, and `31x27`.
    pub const fn new_native(width: u16, height: u16) -> Result<Self, CustomMapError> {
        match (width, height) {
            (15, 13) | (15, 27) | (21, 21) | (31, 13) | (31, 27) => Ok(Self { width, height }),
            _ => Err(CustomMapError::UnsupportedGrid),
        }
    }

    pub const fn dimensions(self) -> (u16, u16) {
        (self.width, self.height)
    }

    pub fn tile_count(self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }

    fn index(self, [x, y]: [u16; 2]) -> Option<usize> {
        (x < self.width && y < self.height)
            .then(|| usize::from(y) * usize::from(self.width) + usize::from(x))
    }
}

/// An immutable validated snapshot. A consumer must check authorization and
/// verify an approved pin against a fresh validation with its current palette.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomMap {
    grid: CustomMapGrid,
    tiles: Vec<u16>,
    spawns: Vec<[u16; 2]>,
    content_pin: String,
}

impl CustomMap {
    /// Validates server storage JSON with the server's trusted palette (tile ID
    /// to walkability). The caller must also bound file reads before buffering.
    pub fn parse_normalized(
        payload: &[u8],
        trusted_palette: &BTreeMap<u16, bool>,
    ) -> Result<Self, CustomMapError> {
        Self::parse_normalized_inner(payload, trusted_palette, false)
    }

    /// Validates normalized server storage JSON while permitting all 5 native
    /// `CA.exe` `0x004E3B70` CustomMap grids (`15x13`, `15x27`, `21x21`,
    /// `31x13`, `31x27`).
    pub fn parse_native_normalized(
        payload: &[u8],
        trusted_palette: &BTreeMap<u16, bool>,
    ) -> Result<Self, CustomMapError> {
        Self::parse_normalized_inner(payload, trusted_palette, true)
    }

    fn parse_normalized_inner(
        payload: &[u8],
        trusted_palette: &BTreeMap<u16, bool>,
        allow_native_grids: bool,
    ) -> Result<Self, CustomMapError> {
        check_payload_size(payload.len())?;
        let (grid, tiles, spawns) = Parser {
            rest: payload,
            allow_native_grids,
        }
        .map()?;
        if tiles.len() != grid.tile_count() {
            return Err(CustomMapError::WrongTileCount);
        }
        if trusted_palette.is_empty() {
            return Err(CustomMapError::MissingTrustedPalette);
        }
        let walkable = tiles
            .iter()
            .map(|id| {
                trusted_palette
                    .get(id)
                    .copied()
                    .ok_or(CustomMapError::UnknownTile(*id))
            })
            .collect::<Result<Vec<_>, _>>()?;
        validate_spawns(grid, &walkable, &spawns)?;

        let mut map = Self {
            grid,
            tiles,
            spawns,
            content_pin: String::new(),
        };
        let canonical = map.canonical_map();
        // The normalized map itself has one trailing LF at the storage boundary.
        check_payload_size(canonical.len() + 1)?;
        let palette_pin = palette_sha256(trusted_palette);
        let bundle = format!("{{\"map\":{canonical},\"palette_sha256\":\"{palette_pin}\"}}\n");
        map.content_pin = sha256_hex(bundle.as_bytes());
        Ok(map)
    }

    pub const fn grid(&self) -> CustomMapGrid {
        self.grid
    }

    pub fn tiles(&self) -> &[u16] {
        &self.tiles
    }

    pub fn spawns(&self) -> &[[u16; 2]] {
        &self.spawns
    }

    /// Lowercase SHA-256 over canonical JSON binding the map and full palette.
    pub fn content_pin(&self) -> &str {
        &self.content_pin
    }

    pub fn verify_pin(&self, approved_pin: &str) -> Result<(), CustomMapError> {
        if self.content_pin == approved_pin {
            Ok(())
        } else {
            Err(CustomMapError::PinMismatch)
        }
    }

    /// Check the number of current players, independently of room capacity.
    pub fn validate_roster(&self, active_players: usize) -> Result<(), CustomMapError> {
        if active_players > self.spawns.len() {
            Err(CustomMapError::InsufficientSpawns)
        } else {
            Ok(())
        }
    }

    fn canonical_map(&self) -> String {
        let (width, height) = self.grid.dimensions();
        let mut json =
            format!("{{\"height\":{height},\"schema\":\"{CUSTOM_MAP_SCHEMA}\",\"spawns\":[");
        for (i, [x, y]) in self.spawns.iter().enumerate() {
            if i != 0 {
                json.push(',');
            }
            write!(json, "[{x},{y}]").expect("writing to a String cannot fail");
        }
        json.push_str("],\"tiles\":[");
        for (i, tile) in self.tiles.iter().enumerate() {
            if i != 0 {
                json.push(',');
            }
            write!(json, "{tile}").expect("writing to a String cannot fail");
        }
        write!(json, "],\"width\":{width}}}").expect("writing to a String cannot fail");
        json
    }
}

fn check_payload_size(len: usize) -> Result<(), CustomMapError> {
    match len {
        0 => Err(CustomMapError::EmptyPayload),
        1..=MAX_CUSTOM_MAP_BYTES => Ok(()),
        _ => Err(CustomMapError::PayloadTooLarge),
    }
}

fn validate_spawns(
    grid: CustomMapGrid,
    walkable: &[bool],
    spawns: &[[u16; 2]],
) -> Result<(), CustomMapError> {
    if !(MIN_CUSTOM_MAP_SPAWNS..=MAX_CUSTOM_MAP_SPAWNS).contains(&spawns.len()) {
        return Err(CustomMapError::InvalidSpawnCount);
    }

    let mut visited = vec![false; grid.tile_count()];
    let mut indices = Vec::with_capacity(spawns.len());
    for &spawn in spawns {
        let at = grid
            .index(spawn)
            .ok_or(CustomMapError::SpawnOutOfBounds(spawn))?;
        if indices.contains(&at) {
            return Err(CustomMapError::DuplicateSpawn(spawn));
        }
        if !walkable[at] {
            return Err(CustomMapError::SolidSpawn(spawn));
        }
        indices.push(at);
    }

    let width = usize::from(grid.width);
    let start = indices[0];
    visited[start] = true;
    let mut queue = VecDeque::from([start]);
    while let Some(at) = queue.pop_front() {
        let x = at % width;
        let neighbors = [
            (x > 0).then(|| at - 1),
            (x + 1 < width).then_some(at + 1),
            at.checked_sub(width),
            (at + width < walkable.len()).then_some(at + width),
        ];
        for next in neighbors.into_iter().flatten() {
            if walkable[next] && !visited[next] {
                visited[next] = true;
                queue.push_back(next);
            }
        }
    }

    for (at, &spawn) in indices.into_iter().zip(spawns) {
        if !visited[at] {
            return Err(CustomMapError::UnreachableSpawn(spawn));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomMapWireStatus {
    Unmeasured,
}

impl CustomMapWireStatus {
    /// Name used by static anchors; it intentionally retains the existing
    /// unmeasured status and does not promote live wire acceptance.
    #[allow(non_upper_case_globals)]
    pub const UnmeasuredWireContract: Self = Self::Unmeasured;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomMapWireRoute {
    Upload,
    Select,
}

impl CustomMapWireRoute {
    pub const fn status(self) -> CustomMapWireStatus {
        match self {
            Self::Upload | Self::Select => CustomMapWireStatus::Unmeasured,
        }
    }

    /// Reject before a caller dispatches a request or sends an acknowledgement.
    pub const fn validate_dispatch(self) -> Result<(), CustomMapError> {
        match self.status() {
            CustomMapWireStatus::Unmeasured => Err(CustomMapError::UnmeasuredWireContract),
        }
    }

    /// A valid storage snapshot still cannot be serialized onto the KR wire.
    pub const fn encode(self, _map: &CustomMap) -> Result<Vec<u8>, CustomMapError> {
        match self.status() {
            CustomMapWireStatus::Unmeasured => Err(CustomMapError::UnmeasuredWireContract),
        }
    }
}

/// Static provenance for the KR 00967 CustomMap packet family.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomMapType666Anchors {
    pub dispatcher_va: u32,
    pub packet_type: u32,
    /// Inclusive bounds of the client switch; gaps can take the default branch.
    pub subtype_range: (u8, u8),
    pub upload_ctor_va: u32,
    pub upload_handler_va: u32,
    pub usermap_rtti_va: u32,
    pub usermap_vtable_va: u32,
    pub room_meta_opcode: u32,
    pub room_meta_reader_va: u32,
    pub status: CustomMapWireStatus,
}

/// The p233 static dispatcher and object anchors for packet type 666.
/// The local editor and object serializers (`0x508370`, `0x5091F0`,
/// `0x4621C0`, `0x57FD80`) do not establish a wire layout.
pub const CUSTOM_MAP_TYPE_666_ANCHORS: CustomMapType666Anchors = CustomMapType666Anchors {
    dispatcher_va: 0x5A3BF0,
    packet_type: 666,
    subtype_range: (19, 38),
    upload_ctor_va: 0x9BFC80,
    upload_handler_va: 0x5B11D0,
    usermap_rtti_va: 0x19C7E80,
    usermap_vtable_va: 0x175E38C,
    room_meta_opcode: 273,
    room_meta_reader_va: 0xD72FD0,
    status: CustomMapWireStatus::UnmeasuredWireContract,
};

/// Static reader/writer locations by class, without subtype or wire opcode mappings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CustomMapPacketAnchor {
    pub name: &'static str,
    pub reader_va: u32,
    pub writer_va: u32,
    pub status: CustomMapWireStatus,
}

pub static CUSTOM_MAP_PACKET_ANCHORS: &[CustomMapPacketAnchor] = &[
    CustomMapPacketAnchor {
        name: "P_REQ_CHECK_HASH_VALUE",
        reader_va: 0x4D6980,
        writer_va: 0x4D68F0,
        status: CustomMapWireStatus::UnmeasuredWireContract,
    },
    CustomMapPacketAnchor {
        name: "P_REQ_PUBLISH",
        reader_va: 0x4D6C10,
        writer_va: 0x4D6B80,
        status: CustomMapWireStatus::UnmeasuredWireContract,
    },
    CustomMapPacketAnchor {
        name: "P_REQ_LOAD",
        reader_va: 0x4D6EC0,
        writer_va: 0x4D6E60,
        status: CustomMapWireStatus::UnmeasuredWireContract,
    },
    CustomMapPacketAnchor {
        name: "P_REQ_LOAD_SEARCH",
        reader_va: 0x4D7080,
        writer_va: 0x4D6FC0,
        status: CustomMapWireStatus::UnmeasuredWireContract,
    },
    CustomMapPacketAnchor {
        name: "P_REQ_GOOD",
        reader_va: 0x4D73E0,
        writer_va: 0x4D7350,
        status: CustomMapWireStatus::UnmeasuredWireContract,
    },
];

/// Finds a static packet anchor by its RTTI class name.
pub fn custom_map_anchor(name: &str) -> Option<&'static CustomMapPacketAnchor> {
    CUSTOM_MAP_PACKET_ANCHORS
        .iter()
        .find(|anchor| anchor.name == name)
}

type ParsedMap = (CustomMapGrid, Vec<u16>, Vec<[u16; 2]>);

/// Only the normalized F7 schema is accepted. Its only strings are known ASCII
/// keys and the schema tag, and its numbers are unsigned 16-bit integers.
struct Parser<'a> {
    rest: &'a [u8],
    allow_native_grids: bool,
}

impl Parser<'_> {
    fn map(mut self) -> Result<ParsedMap, CustomMapError> {
        use CustomMapError::InvalidNormalizedJson;

        let (mut width, mut height, mut tiles, mut spawns) = (None, None, None, None);
        let mut schema_seen = false;
        self.expect(b'{')?;
        loop {
            let key = self.string()?;
            self.expect(b':')?;
            match key.as_slice() {
                b"schema" if !schema_seen => {
                    if self.string()? != CUSTOM_MAP_SCHEMA.as_bytes() {
                        return Err(InvalidNormalizedJson);
                    }
                    schema_seen = true;
                }
                b"width" if width.is_none() => width = Some(self.number()?),
                b"height" if height.is_none() => height = Some(self.number()?),
                b"tiles" if tiles.is_none() => tiles = Some(self.array(Self::number)?),
                b"spawns" if spawns.is_none() => {
                    spawns = Some(self.array(|parser| {
                        parser.expect(b'[')?;
                        let x = parser.number()?;
                        parser.expect(b',')?;
                        let y = parser.number()?;
                        parser.expect(b']')?;
                        Ok([x, y])
                    })?);
                }
                _ => return Err(InvalidNormalizedJson),
            }
            if self.take(b'}') {
                break;
            }
            self.expect(b',')?;
        }
        self.skip_space();
        let (Some(width), Some(height), Some(tiles), Some(spawns)) = (width, height, tiles, spawns)
        else {
            return Err(InvalidNormalizedJson);
        };
        if !schema_seen || !self.rest.is_empty() {
            return Err(InvalidNormalizedJson);
        }
        let grid = if self.allow_native_grids {
            CustomMapGrid::new_native(width, height)?
        } else {
            CustomMapGrid::new(width, height)?
        };
        Ok((grid, tiles, spawns))
    }

    fn array<T>(
        &mut self,
        mut element: impl FnMut(&mut Self) -> Result<T, CustomMapError>,
    ) -> Result<Vec<T>, CustomMapError> {
        self.expect(b'[')?;
        let mut values = Vec::new();
        if !self.take(b']') {
            loop {
                values.push(element(self)?);
                if self.take(b']') {
                    break;
                }
                self.expect(b',')?;
            }
        }
        Ok(values)
    }

    fn skip_space(&mut self) {
        while matches!(self.rest.first(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
            self.rest = &self.rest[1..];
        }
    }

    fn take(&mut self, byte: u8) -> bool {
        self.skip_space();
        if let Some(rest) = self.rest.strip_prefix(&[byte]) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), CustomMapError> {
        if self.take(byte) {
            Ok(())
        } else {
            Err(CustomMapError::InvalidNormalizedJson)
        }
    }

    fn number(&mut self) -> Result<u16, CustomMapError> {
        use CustomMapError::InvalidNormalizedJson;

        self.skip_space();
        let digits = self.rest.iter().take_while(|b| b.is_ascii_digit()).count();
        let (number, rest) = self.rest.split_at(digits);
        if digits > 1 && number[0] == b'0' {
            return Err(InvalidNormalizedJson);
        }
        self.rest = rest;
        std::str::from_utf8(number)
            .ok()
            .and_then(|number| number.parse().ok())
            .ok_or(InvalidNormalizedJson)
    }

    fn string(&mut self) -> Result<Vec<u8>, CustomMapError> {
        use CustomMapError::InvalidNormalizedJson;

        self.expect(b'"')?;
        let mut bytes = Vec::new();
        while let Some((&byte, rest)) = self.rest.split_first() {
            self.rest = rest;
            match byte {
                b'"' => return Ok(bytes),
                b'\\' => {
                    // No recognized key or tag needs any escape besides \uXXXX.
                    let escape = rest.get(..5).ok_or(InvalidNormalizedJson)?;
                    if escape[0] != b'u' || !escape[1..].iter().all(u8::is_ascii_hexdigit) {
                        return Err(InvalidNormalizedJson);
                    }
                    let hex =
                        std::str::from_utf8(&escape[1..]).map_err(|_| InvalidNormalizedJson)?;
                    bytes.push(u8::from_str_radix(hex, 16).map_err(|_| InvalidNormalizedJson)?);
                    self.rest = &rest[5..];
                }
                b' '..=b'~' => bytes.push(byte),
                _ => return Err(InvalidNormalizedJson),
            }
        }
        Err(InvalidNormalizedJson)
    }
}

fn palette_sha256(palette: &BTreeMap<u16, bool>) -> String {
    let mut json = String::from("[");
    for (i, (&id, &walkable)) in palette.iter().enumerate() {
        if i != 0 {
            json.push(',');
        }
        write!(json, "[{id},{walkable}]").expect("writing to a String cannot fail");
    }
    json.push_str("]\n");
    sha256_hex(json.as_bytes())
}

// SHA-256 per FIPS 180-4. Kept private because kr-wire has no digest dependency.
fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let (blocks, tail) = data.as_chunks::<64>();
    for block in blocks {
        sha256_block(&mut state, block);
    }
    let mut padding = [0; 128];
    let end = if tail.len() < 56 { 64 } else { 128 };
    padding[..tail.len()].copy_from_slice(tail);
    padding[tail.len()] = 0x80;
    padding[end - 8..end].copy_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in padding[..end].as_chunks::<64>().0 {
        sha256_block(&mut state, block);
    }

    let mut hex = String::with_capacity(64);
    for word in state {
        write!(hex, "{word:08x}").expect("writing to a String cannot fail");
    }
    hex
}

fn sha256_block(state: &mut [u32; 8], block: &[u8]) {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut words = [0u32; 64];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for i in 16..64 {
        let x = words[i - 15];
        let y = words[i - 2];
        let s0 = x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3);
        let s1 = y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10);
        words[i] = words[i - 16]
            .wrapping_add(s0)
            .wrapping_add(words[i - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (k, w) in K.into_iter().zip(words) {
        let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choose = (e & f) ^ (!e & g);
        let t1 = h
            .wrapping_add(sum1)
            .wrapping_add(choose)
            .wrapping_add(k)
            .wrapping_add(w);
        let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let t2 = sum0.wrapping_add(majority);
        [a, b, c, d, e, f, g, h] = [t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g];
    }
    for (out, word) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *out = out.wrapping_add(word);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn payload(width: u16, height: u16, tiles: &str, spawns: &str) -> Vec<u8> {
        format!(
            r#"{{"schema":"{CUSTOM_MAP_SCHEMA}","width":{width},"height":{height},"tiles":{tiles},"spawns":{spawns}}}"#
        )
        .into_bytes()
    }

    fn palette() -> BTreeMap<u16, bool> {
        BTreeMap::from([(0, true), (1, false)])
    }

    fn open_tiles(count: usize) -> String {
        format!("[{}]", vec!["0"; count].join(","))
    }

    #[test]
    fn only_the_three_committed_grids_are_accepted() {
        for dimensions in [(15, 13), (21, 21), (31, 13)] {
            let (width, height) = dimensions;
            let tiles = open_tiles(usize::from(width) * usize::from(height));
            let bytes = payload(width, height, &tiles, "[[0,0],[1,0]]");
            let map = CustomMap::parse_normalized(&bytes, &palette()).unwrap();
            assert_eq!(map.grid().dimensions(), dimensions);
        }
        for (width, height) in [
            (0, 0),
            (15, 27),
            (31, 27),
            (16, 13),
            (13, 15),
            (u16::MAX, u16::MAX),
        ] {
            assert_eq!(
                CustomMapGrid::new(width, height),
                Err(CustomMapError::UnsupportedGrid)
            );
        }
    }

    #[test]
    fn parser_bounds_payload_and_requires_exact_tile_count() {
        assert_eq!(
            CustomMap::parse_normalized(&[], &palette()),
            Err(CustomMapError::EmptyPayload)
        );
        assert_eq!(
            CustomMap::parse_normalized(&vec![b' '; MAX_CUSTOM_MAP_BYTES + 1], &palette()),
            Err(CustomMapError::PayloadTooLarge)
        );
        for count in [194, 196] {
            let bytes = payload(15, 13, &open_tiles(count), "[[0,0],[1,0]]");
            assert_eq!(
                CustomMap::parse_normalized(&bytes, &palette()),
                Err(CustomMapError::WrongTileCount)
            );
        }
        let mut bytes = payload(15, 13, &open_tiles(195), "[[0,0],[1,0]]");
        bytes.resize(MAX_CUSTOM_MAP_BYTES, b' ');
        assert!(CustomMap::parse_normalized(&bytes, &palette()).is_ok());
        assert_eq!(
            CustomMap::parse_normalized(&bytes, &BTreeMap::new()),
            Err(CustomMapError::MissingTrustedPalette)
        );
        assert_eq!(
            CustomMap::parse_normalized(&bytes, &BTreeMap::from([(1, true)])),
            Err(CustomMapError::UnknownTile(0))
        );
    }

    #[test]
    fn rejects_invalid_json_and_schema() {
        let bytes = payload(15, 13, &open_tiles(195), "[[0,0],[1,0]]");
        let json = std::str::from_utf8(&bytes).unwrap();
        for invalid in [
            json.replace("\"width\":15", "\"width\":15,\"wid\\u0074h\":15"),
            json.replace("\"width\":15,", ""),
            json.replace("\"width\":15", "\"width\":15,\"script\":null"),
            json.replace(CUSTOM_MAP_SCHEMA, "kre-map-v2"),
            json.replace("\"width\":15", "\"width\":015"),
            json.replace("[0,0]", "[0,0.0]"),
            json.replace("[0,0]", "[0,-1]"),
            json.replace("[0,0]", "[0,0,0]"),
            json.replace("[0,0]", "[0,0,]"),
            json.replacen("\"tiles\":[0", "\"tiles\":[65536", 1),
            format!("{json}null"),
        ] {
            assert_eq!(
                CustomMap::parse_normalized(invalid.as_bytes(), &palette()),
                Err(CustomMapError::InvalidNormalizedJson),
                "accepted {invalid}"
            );
        }
        let mut invalid_utf8 = bytes;
        invalid_utf8[3] = 0xff;
        assert_eq!(
            CustomMap::parse_normalized(&invalid_utf8, &palette()),
            Err(CustomMapError::InvalidNormalizedJson)
        );
    }

    #[test]
    fn spawn_count_bounds_and_active_roster() {
        let tiles = open_tiles(195);
        let spawns = [
            "[0,0]", "[1,0]", "[2,0]", "[3,0]", "[4,0]", "[5,0]", "[6,0]", "[7,0]", "[8,0]",
        ];
        let parse = |count| {
            CustomMap::parse_normalized(
                &payload(15, 13, &tiles, &format!("[{}]", spawns[..count].join(","))),
                &palette(),
            )
        };
        for count in [0, 1, 9] {
            assert_eq!(parse(count), Err(CustomMapError::InvalidSpawnCount));
        }
        let map = parse(8).unwrap();
        assert_eq!(map.spawns().len(), 8);
        assert_eq!(map.validate_roster(8), Ok(()));
        assert_eq!(
            map.validate_roster(9),
            Err(CustomMapError::InsufficientSpawns)
        );
        for (spawns, coordinate) in [("[[0,0],[15,0]]", [15, 0]), ("[[0,0],[0,13]]", [0, 13])] {
            let bytes = payload(15, 13, &tiles, spawns);
            assert_eq!(
                CustomMap::parse_normalized(&bytes, &palette()),
                Err(CustomMapError::SpawnOutOfBounds(coordinate))
            );
        }
    }

    #[test]
    fn spawn_rules_reject_duplicates_solids_and_disconnected_components() {
        let tiles = open_tiles(195);
        let duplicate = payload(15, 13, &tiles, "[[0,0],[0,0]]");
        assert!(matches!(
            CustomMap::parse_normalized(&duplicate, &palette()),
            Err(CustomMapError::DuplicateSpawn([0, 0]))
        ));

        let mut solid_tiles = vec!["0"; 195];
        solid_tiles[1] = "1";
        let solid = payload(
            15,
            13,
            &format!("[{}]", solid_tiles.join(",")),
            "[[1,0],[0,0]]",
        );
        assert!(matches!(
            CustomMap::parse_normalized(&solid, &palette()),
            Err(CustomMapError::SolidSpawn([1, 0]))
        ));

        let mut split_tiles = vec!["0"; 195];
        for y in 0..13 {
            split_tiles[y * 15 + 7] = "1";
        }
        let disconnected = payload(
            15,
            13,
            &format!("[{}]", split_tiles.join(",")),
            "[[0,0],[14,0]]",
        );
        assert!(matches!(
            CustomMap::parse_normalized(&disconnected, &palette()),
            Err(CustomMapError::UnreachableSpawn([14, 0]))
        ));
    }

    #[test]
    fn reachability_uses_cardinal_edges_and_does_not_wrap_rows() {
        for (a, b, spawns, target) in [
            (0, 16, "[[0,0],[1,1]]", [1, 1]),
            (14, 15, "[[14,0],[0,1]]", [0, 1]),
        ] {
            let mut tiles = vec!["1"; 195];
            tiles[a] = "0";
            tiles[b] = "0";
            let bytes = payload(15, 13, &format!("[{}]", tiles.join(",")), spawns);
            assert_eq!(
                CustomMap::parse_normalized(&bytes, &palette()),
                Err(CustomMapError::UnreachableSpawn(target))
            );
        }
    }

    #[test]
    fn pin_matches_canonical_sha256_and_binds_order_and_full_palette() {
        let palette = BTreeMap::from([(65535, true), (2, false), (1, true)]);
        let tiles = format!("[1,2{}]", ",1".repeat(193));
        let bytes = payload(15, 13, &tiles, "[[0,0],[14,12]]");
        let map = CustomMap::parse_normalized(&bytes, &palette).unwrap();
        // Independent canonical JSON vectors from Python json and hashlib.
        let pin = "98e7efa8523bb17b8954c0967b81350b3589847cb5250e381fea70928d349b9e";
        assert_eq!(map.verify_pin(pin), Ok(()));
        let reordered = format!(
            "{{\"tiles\": {tiles}, \"spawns\": [[0,0],[14,12]], \"height\": 13, \"wid\\u0074h\": 15, \"schema\": \"{CUSTOM_MAP_SCHEMA}\"}}\n"
        );
        assert_eq!(
            CustomMap::parse_normalized(reordered.as_bytes(), &palette)
                .unwrap()
                .content_pin(),
            pin
        );

        let spawn_order = payload(15, 13, &tiles, "[[14,12],[0,0]]");
        let tile_order = payload(
            15,
            13,
            &tiles.replacen("1,2,1", "1,1,2", 1),
            "[[0,0],[14,12]]",
        );
        for changed in [&spawn_order, &tile_order] {
            let changed = CustomMap::parse_normalized(changed, &palette).unwrap();
            assert_eq!(changed.verify_pin(pin), Err(CustomMapError::PinMismatch));
        }
        let mut changed_palette = palette;
        changed_palette.insert(65535, false); // Unused tile still changes the pin.
        let changed = CustomMap::parse_normalized(&bytes, &changed_palette).unwrap();
        assert_eq!(changed.verify_pin(pin), Err(CustomMapError::PinMismatch));
    }

    #[test]
    fn sha256_matches_standard_vectors_including_two_block_padding() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn valid_map_cannot_encode_or_dispatch_either_wire_route() {
        let bytes = payload(15, 13, &open_tiles(195), "[[0,0],[14,12]]");
        let map = CustomMap::parse_normalized(&bytes, &palette()).unwrap();
        for route in [CustomMapWireRoute::Upload, CustomMapWireRoute::Select] {
            assert_eq!(route.status(), CustomMapWireStatus::Unmeasured);
            assert_eq!(
                route.validate_dispatch(),
                Err(CustomMapError::UnmeasuredWireContract)
            );
            assert_eq!(
                route.encode(&map),
                Err(CustomMapError::UnmeasuredWireContract)
            );
        }
    }

    #[test]
    fn custom_map_268_request_and_empty_666_reply_round_trip_in_object_mode() {
        let req = [0x96, 0xca, 0x53, 0x95, 0x5a];
        let (page, sort) = decode_load_list_req(&req).unwrap();
        assert_eq!((page, sort), (0, 0));
        assert!(decode_load_list_req(&req[..4]).is_err());

        let reply = encode_empty_load_list_res(page, sort).unwrap();
        assert_eq!(
            reply,
            [0x96, 0xca, 0x53, 0x95, 0x5a, 0x5a, 0x5a, 0xa5, 0x69]
        );
        let frame =
            crate::kr00967::encode_object(S2C_CUSTOM_MAP_OPCODE, S2C_SUB_LOAD_NEW_MAP, &reply, 43)
                .unwrap();
        assert_eq!(
            &frame[1..5],
            &crate::kr00967::OBJECT_PACKET_MODE.to_le_bytes()
        );
        assert_eq!(&frame[5..9], &666u32.to_le_bytes());
        assert_eq!(&frame[9..13], &27u32.to_le_bytes());
        assert_eq!(&frame[13..17], &9u32.to_le_bytes());
        let decoded = crate::decode(&frame, 43).unwrap();
        assert_eq!(decoded.opcode, 666);
        assert_eq!(decoded.payload, reply);
    }

    #[test]
    fn custom_map_268_festa_good_list_and_search_codecs_round_trip() {
        assert_eq!(decode_load_festa_req(&[]).unwrap(), ());
        assert!(decode_load_festa_req(&[0x5a]).is_err());
        let festa = encode_empty_load_festa_res().unwrap();
        assert_eq!(festa, [0xa5, 0x69, 0xa5, 0x69]);

        let mut good_req = Vec::new();
        good_req.extend(crate::write_uint(7, crate::Width::U32).unwrap());
        good_req.extend(crate::write_uint(9, crate::Width::U64).unwrap());
        write_masked_str(&mut good_req, b"CookieA").unwrap();
        let (id, cursor, query) = decode_load_good_list_req(&good_req).unwrap();
        assert_eq!(
            (id, cursor, query.as_slice()),
            (7, 9, b"CookieA".as_slice())
        );
        let good_res = encode_empty_load_good_list_res(id, &query).unwrap();
        assert_eq!(
            crate::read_uint(&good_res[..4], crate::Width::U32).unwrap(),
            7
        );
        let mut search_req = Vec::new();
        write_masked_str(&mut search_req, b"Tomb").unwrap();
        write_masked_str(&mut search_req, b"").unwrap();
        let (primary, secondary) = decode_load_search_req(&search_req).unwrap();
        assert_eq!(
            (primary.as_slice(), secondary.as_slice()),
            (b"Tomb".as_slice(), b"".as_slice())
        );
        let search_res = encode_empty_load_search_res(&primary).unwrap();
        assert_eq!(search_res.len(), 2 + 4 + 2);
    }

    #[test]
    fn custom_map_666_list_entry_encodes_004e4290_layout_fields() {
        let entry = CustomMapListEntry {
            id: 1,
            name: b"ProbeMap01",
            creator: b"CookieA",
            summary: b"2026-12-01",
            metric_a: 1,
            metric_b: 1,
            extra: b"",
        };
        let body = encode_load_list_res(0, 0, false, false, &[entry]).unwrap();
        // 9B header + 4B id + (2+10) name + (2+7) creator + (2+10) summary + 4B + 4B + (2+0) extra = 56B
        assert_eq!(body.len(), 56);
        assert_eq!(crate::read_uint(&body[7..9], crate::Width::U16).unwrap(), 1);
        assert_eq!(
            crate::read_uint(&body[9..13], crate::Width::U32).unwrap(),
            1
        );
        let mut rest = &body[13..];
        assert_eq!(read_masked_str(&mut rest).unwrap(), b"ProbeMap01");
        assert_eq!(read_masked_str(&mut rest).unwrap(), b"CookieA");
        assert_eq!(read_masked_str(&mut rest).unwrap(), b"2026-12-01");
        assert_eq!(crate::read_uint(&rest[..4], crate::Width::U32).unwrap(), 1);
        assert_eq!(crate::read_uint(&rest[4..8], crate::Width::U32).unwrap(), 1);
        rest = &rest[8..];
        assert_eq!(read_masked_str(&mut rest).unwrap(), b"");
        assert!(rest.is_empty());
    }
}

// p466 serializers, with the subtype supplied by the object-mode header.
use super::{
    OBJECT_PACKET_MODE,
    f4_shop_mypage::{Reader, Writer},
};
use std::io;

fn bad_custom_map_body() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid CustomMap object body")
}

trait MapField: Sized {
    const MIN_BYTES: usize;
    fn read(input: &mut Reader<'_>) -> io::Result<Self>;
    fn write(&self, out: &mut Writer) -> io::Result<()>;
}

macro_rules! map_number {
    ($ty:ident, $width:literal) => {
        impl MapField for $ty {
            const MIN_BYTES: usize = $width;
            fn read(input: &mut Reader<'_>) -> io::Result<Self> {
                input.$ty()
            }
            fn write(&self, out: &mut Writer) -> io::Result<()> {
                out.$ty(*self)
            }
        }
    };
}

map_number!(u8, 1);
map_number!(u16, 2);
map_number!(u32, 4);
map_number!(u64, 8);

impl MapField for bool {
    const MIN_BYTES: usize = 1;
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        input.bool()
    }
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        out.u8(u8::from(*self))
    }
}

impl MapField for Vec<u8> {
    const MIN_BYTES: usize = 2;
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        input.string()
    }
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        out.string(self)
    }
}

impl<T: MapField + Default, const N: usize> MapField for [T; N] {
    const MIN_BYTES: usize = T::MIN_BYTES * N;
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        input.array(T::read)
    }
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        for value in self {
            value.write(out)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomMapRows<T>(pub Vec<T>);

impl<T: MapField> MapField for CustomMapRows<T> {
    const MIN_BYTES: usize = 2;
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        let count = usize::from(input.u16()?);
        Ok(Self(input.list(count, T::MIN_BYTES, T::read)?))
    }
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        out.u16(u16::try_from(self.0.len()).map_err(|_| bad_custom_map_body())?)?;
        for record in &self.0 {
            record.write(out)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomMapSlots<T>(pub Vec<T>);

impl<T: MapField> MapField for CustomMapSlots<T> {
    const MIN_BYTES: usize = 1;
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self(input.list8(T::MIN_BYTES, T::read)?))
    }
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        out.count8(self.0.len())?;
        for record in &self.0 {
            record.write(out)?;
        }
        Ok(())
    }
}

/// The decoded contents of a map buf32. This is a native object, not the
/// normalized JSON used in CustomMapStore. Its grid serializer is unresolved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomMapBlob(pub Vec<u8>);

impl MapField for CustomMapBlob {
    const MIN_BYTES: usize = 4;
    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self(input.blob()?))
    }
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        out.blob(&self.0)
    }
}

macro_rules! map_record {
    ($name:ident { $($field:ident: $ty:ty),+ $(,)? }) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: $ty),+
        }
        impl MapField for $name {
            const MIN_BYTES: usize = 0 $(+ <$ty as MapField>::MIN_BYTES)+;
            fn read(input: &mut Reader<'_>) -> io::Result<Self> {
                Ok(Self { $($field: <$ty>::read(input)?),+ })
            }
            fn write(&self, out: &mut Writer) -> io::Result<()> {
                $(self.$field.write(out)?;)+
                Ok(())
            }
        }
    };
}

map_record!(CustomMapWireEntry {
    id: u32,
    name: Vec<u8>,
    creator: Vec<u8>,
    summary: Vec<u8>,
    metric_a: u32,
    metric_b: u32,
    extra: Vec<u8>,
});

impl CustomMapWireEntry {
    pub fn as_list_entry(&self) -> CustomMapListEntry<'_> {
        CustomMapListEntry {
            id: self.id,
            name: &self.name,
            creator: &self.creator,
            summary: &self.summary,
            metric_a: self.metric_a,
            metric_b: self.metric_b,
            extra: &self.extra,
        }
    }
}

map_record!(CustomMapHashSlot { slot: u8, key: u32, name: Vec<u8> });
map_record!(CustomMapPcSlot {
    slot: u8,
    key: u32,
    arg: u32
});
map_record!(CustomMapFestaIndex { id: u32, arg: u8 });
map_record!(CustomMapPublish {
    arg: u64, name: Vec<u8>, slot: u8, key: u32, map: CustomMapBlob,
});
map_record!(CustomMapLoad {
    query: Vec<u8>, is_kind_1: bool, key: u32,
});
map_record!(CustomMapLoadPayload {
    query: Vec<u8>, is_kind_1: bool, key: u32, map: CustomMapBlob,
    a: u32, b: u32, text: Vec<u8>,
});
map_record!(CustomMapPage {
    page: u32, sort: u8, has_prev: bool, has_next: bool, entries: CustomMapRows<CustomMapWireEntry>,
});

macro_rules! map_packet {
    ($name:ident, $opcode:ident,
        $($subtype:literal => $variant:ident { $($field:ident: $ty:ty),* $(,)? }),+ $(,)?
    ) => {
        #[derive(Clone, Debug, PartialEq, Eq)]
        pub enum $name {
            $( $variant { $($field: $ty),* }, )+
        }

        impl $name {
            pub const OPCODE: u32 = $opcode;

            pub const fn subtype(&self) -> u32 {
                match self {
                    $( Self::$variant { .. } => $subtype, )+
                }
            }

            pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
                if mode != OBJECT_PACKET_MODE {
                    return Err(bad_custom_map_body());
                }
                let mut input = Reader::new(body)?;
                let packet = match subtype {
                    $( $subtype => Self::$variant { $($field: <$ty>::read(&mut input)?),* }, )+
                    _ => return Err(bad_custom_map_body()),
                };
                input.finish()?;
                Ok(packet)
            }

            pub fn encode(&self) -> io::Result<Vec<u8>> {
                let mut out = Writer::default();
                match self {
                    $( Self::$variant { $($field),* } => { $($field.write(&mut out)?;)* }, )+
                }
                Ok(out.0)
            }
        }
    };
}

map_packet!(CustomMapRequest, C2S_CUSTOM_MAP_OPCODE,
    1 => CheckHash { arg: u64, query: Vec<u8>, hashes: [u32; 2] },
    2 => PublishSlot { publish: CustomMapPublish },
    3 => PublishEditor { publish: CustomMapPublish },
    4 => Vote { a: u64, key: u32, b: u8, text: Vec<u8>, c: u64, d: u8 },
    5 => Report { text: Vec<u8> },
    6 => Load { load: CustomMapLoad },
    7 => Remove { flag: bool, a: u64, query: Vec<u8>, slot: u8, key: u32, b: u32 },
    8 => GoodList { id: u32, cursor: u64, query: Vec<u8> },
    9 => NewMaps { page: u32, sort: u8 },
    10 => BestMaps { page: u32, sort: u8 },
    11 => Search { primary: Vec<u8>, secondary: Vec<u8> },
    13 => MyPc { query: Vec<u8>, arg: u64, slots: CustomMapSlots<u8> },
    14 => Festa {},
);

map_packet!(CustomMapReply, S2C_CUSTOM_MAP_OPCODE,
    19 => CheckHash { query: Vec<u8>, slots: [CustomMapHashSlot; 2] },
    20 => Publish { query: Vec<u8>, status: u8, entry: CustomMapWireEntry, a: u32, b: u32 },
    21 => SearchLocal { query: Vec<u8>, entries: CustomMapRows<CustomMapWireEntry> },
    22 => Vote { a: u64, key: u32, accepted: bool, text: Vec<u8>, c: u64, d: u8 },
    23 => Report { text: Vec<u8> },
    24 => Load { load: CustomMapLoadPayload },
    25 => Remove { flag: bool, query: Vec<u8>, slot: u8, key: u32, entry: CustomMapWireEntry },
    26 => GoodList { id: u32, query: Vec<u8>, entries: CustomMapRows<CustomMapWireEntry> },
    27 => NewMaps { page: CustomMapPage },
    28 => BestMaps { page: CustomMapPage },
    29 => Search { query: Vec<u8>, entries: CustomMapRows<CustomMapWireEntry> },
    30 => MyPc { query: Vec<u8>, slots: CustomMapSlots<CustomMapPcSlot> },
    32 => Error { query: Vec<u8>, code: u32 },
    33 => Festa { entries: CustomMapRows<CustomMapWireEntry>, indexes: CustomMapRows<CustomMapFestaIndex> },
    34 => FestaMapIndexes { keys: CustomMapRows<u32> },
);

/// Client start envelope. Its configuration buffer is independent of the map
/// object (which the client obtains via 666/24).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomMapStart104 {
    pub config: Vec<u8>,
    pub arg: u32,
}

impl CustomMapStart104 {
    pub const OPCODE: u32 = 104;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let config = input.blob()?;
        let arg = input.u32()?;
        input.finish()?;
        Ok(Self { config, arg })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.blob(&self.config)?;
        out.u32(self.arg)?;
        Ok(out.0)
    }
}

/// Exact `FxMap.idx` (`Map/*`) `local_code` indices (`228..=232`, verified via
/// `0x006F9A0B -> 0x00EDC7D0` in `CA.exe 00967`) and internal names for all 5
/// `GameType == 178` (`0xB2`) CustomMap grids (`0x00E05FD0`).
pub const CUSTOM_MAP_GAME_TYPE: u8 = 0xB2;
pub const CUSTOM_MAP_SPECS: [(u16, u16, u16, &str); 5] = [
    (228, 15, 13, "CustomMap15x13"),
    (229, 15, 27, "CustomMap15x27"),
    (230, 21, 21, "CustomMap21x21"),
    (231, 31, 13, "CustomMap31x13"),
    (232, 31, 27, "CustomMap31x27"),
];

pub const fn is_custom_map_code(code: u16) -> bool {
    matches!(code, 228..=232)
}

pub const fn custom_map_spec_by_dimensions(width: u16, height: u16) -> Option<(u16, &'static str)> {
    match (width, height) {
        (15, 13) => Some((228, "CustomMap15x13")),
        (15, 27) => Some((229, "CustomMap15x27")),
        (21, 21) => Some((230, "CustomMap21x21")),
        (31, 13) => Some((231, "CustomMap31x13")),
        (31, 27) => Some((232, "CustomMap31x27")),
        _ => None,
    }
}

pub const fn custom_map_spec_by_code(code: u16) -> Option<(u16, u16, &'static str)> {
    match code {
        228 => Some((15, 13, "CustomMap15x13")),
        229 => Some((15, 27, "CustomMap15x27")),
        230 => Some((21, 21, "CustomMap21x21")),
        231 => Some((31, 13, "CustomMap31x13")),
        232 => Some((31, 27, "CustomMap31x27")),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeSpawnGroup {
    pub group_key: u16,
    pub points: Vec<(u16, u8)>,
}

/// Decoded native `CCustomMap` binary stream (`0x004E3B70` reader /
/// `0x004E4710` writer) carried inside `CustomMapBlob` (`0x18` smart stream).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NativeCustomMap {
    pub version: u8,
    pub map_name: Vec<u8>,
    pub map_desc: Vec<u8>,
    pub dim_a: u8,
    pub dim_b: u8,
    pub grid_code: u32,
    pub width: u16,
    pub height: u16,
    pub palette: Vec<u16>,
    pub tile_layers: [Vec<(u16, u16)>; 3],
    pub spawn_groups: Vec<NativeSpawnGroup>,
    pub rule_obj_count: u16,
    pub v2_cells: Vec<(u16, u16)>,
    pub raw_rule_and_v2_tail: Vec<u8>,
}

pub fn decode_smart_stream_18(stream: &[u8], max_inner: usize) -> io::Result<Vec<u8>> {
    if stream.len() < 6 || stream[0] != 0x18 {
        return Err(bad_custom_map_body());
    }
    let storage_len = u32::from_le_bytes(stream[1..5].try_into().expect("4B")) as usize;
    if storage_len != stream.len() - 5 {
        return Err(bad_custom_map_body());
    }
    match stream[5] {
        0 => {
            let inner = &stream[6..];
            if inner.len() > max_inner {
                return Err(bad_custom_map_body());
            }
            Ok(inner.to_vec())
        }
        1 => {
            if stream.len() < 10 {
                return Err(bad_custom_map_body());
            }
            let expected = u32::from_le_bytes(stream[6..10].try_into().expect("4B")) as usize;
            if expected > max_inner {
                return Err(bad_custom_map_body());
            }
            use std::io::Read as _;
            let mut decoder = flate2::read::ZlibDecoder::new(&stream[10..]);
            let mut out = Vec::with_capacity(expected);
            decoder
                .by_ref()
                .take(expected as u64 + 1)
                .read_to_end(&mut out)?;
            if out.len() != expected || decoder.total_in() as usize != stream[10..].len() {
                return Err(bad_custom_map_body());
            }
            Ok(out)
        }
        _ => Err(bad_custom_map_body()),
    }
}

pub fn encode_smart_stream_18_raw(inner: &[u8]) -> io::Result<Vec<u8>> {
    let storage_len =
        u32::try_from(1usize.saturating_add(inner.len())).map_err(|_| bad_custom_map_body())?;
    let mut out = Vec::with_capacity(6 + inner.len());
    out.push(0x18);
    out.extend_from_slice(&storage_len.to_le_bytes());
    out.push(0);
    out.extend_from_slice(inner);
    Ok(out)
}

impl NativeCustomMap {
    pub fn grid_dimensions_from_code(grid_code: u32) -> Option<(u16, u16)> {
        match grid_code {
            0x0000_0005 | 0x000F_000D => Some((15, 13)),
            0x000F_001B => Some((15, 27)),
            0x0015_0015 => Some((21, 21)),
            0x001F_000D => Some((31, 13)),
            0x001F_001B => Some((31, 27)),
            _ => None,
        }
    }

    pub fn decode_stream(stream: &[u8]) -> io::Result<Self> {
        let inner = decode_smart_stream_18(stream, 65_536)?;
        Self::decode_inner(&inner)
    }

    pub fn decode_inner(mut inner: &[u8]) -> io::Result<Self> {
        let take = |buf: &mut &[u8], n: usize| -> io::Result<Vec<u8>> {
            let (head, tail) = buf.split_at_checked(n).ok_or_else(bad_custom_map_body)?;
            *buf = tail;
            Ok(head.to_vec())
        };
        let u8_le = |buf: &mut &[u8]| -> io::Result<u8> { Ok(take(buf, 1)?[0]) };
        let u16_le = |buf: &mut &[u8]| -> io::Result<u16> {
            let b = take(buf, 2)?;
            Ok(u16::from_le_bytes([b[0], b[1]]))
        };
        let u32_le = |buf: &mut &[u8]| -> io::Result<u32> {
            let b = take(buf, 4)?;
            Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let str32 = |buf: &mut &[u8], max_len: usize| -> io::Result<Vec<u8>> {
            let len = u32_le(buf)? as usize;
            if len > max_len {
                return Err(bad_custom_map_body());
            }
            let s = take(buf, len)?;
            if s.contains(&0) {
                return Err(bad_custom_map_body());
            }
            Ok(s)
        };

        let version = u8_le(&mut inner)?;
        if !matches!(version, 1 | 2) {
            return Err(bad_custom_map_body());
        }
        let map_name = str32(&mut inner, 40)?;
        let map_desc = str32(&mut inner, 200)?;
        let dim_a = u8_le(&mut inner)?;
        let dim_b = u8_le(&mut inner)?;
        let prod = u16::from(dim_a) * u16::from(dim_b);
        if dim_a == 0 || dim_b == 0 || dim_a > 8 || dim_b > 8 || prod == 0 || prod > 8 {
            return Err(bad_custom_map_body());
        }
        let grid_code = u32_le(&mut inner)?;
        let (width, height) =
            Self::grid_dimensions_from_code(grid_code).ok_or_else(bad_custom_map_body)?;
        let cell_limit = width * height;

        let palette_count = usize::from(u8_le(&mut inner)?);
        let mut palette = Vec::with_capacity(palette_count);
        for _ in 0..palette_count {
            palette.push(u16_le(&mut inner)?);
        }

        let mut tile_layers = [Vec::new(), Vec::new(), Vec::new()];
        for layer in &mut tile_layers {
            let count = usize::from(u16_le(&mut inner)?);
            if count > usize::from(cell_limit) * 2 {
                return Err(bad_custom_map_body());
            }
            let mut cells = Vec::with_capacity(count);
            for _ in 0..count {
                let cell_idx = u16_le(&mut inner)?;
                let tile_id = u16_le(&mut inner)?;
                if cell_idx >= cell_limit {
                    return Err(bad_custom_map_body());
                }
                cells.push((cell_idx, tile_id));
            }
            *layer = cells;
        }

        let group_count = usize::from(u16_le(&mut inner)?);
        if group_count > 16 {
            return Err(bad_custom_map_body());
        }
        let mut spawn_groups = Vec::with_capacity(group_count);
        for _ in 0..group_count {
            let pt_count = usize::from(u16_le(&mut inner)?);
            if pt_count > 16 {
                return Err(bad_custom_map_body());
            }
            let group_key = u16_le(&mut inner)?;
            let mut points = Vec::with_capacity(pt_count);
            for _ in 0..pt_count {
                let cell_idx = u16_le(&mut inner)?;
                let dir_or_team = u8_le(&mut inner)?;
                if cell_idx >= cell_limit {
                    return Err(bad_custom_map_body());
                }
                points.push((cell_idx, dir_or_team));
            }
            spawn_groups.push(NativeSpawnGroup { group_key, points });
        }

        let rule_obj_count = u16_le(&mut inner)?;
        let mut v2_cells = Vec::new();
        let raw_rule_and_v2_tail = if rule_obj_count == 0 {
            if version == 2 {
                let extra_count = usize::from(u16_le(&mut inner)?);
                if extra_count > usize::from(cell_limit) {
                    return Err(bad_custom_map_body());
                }
                for _ in 0..extra_count {
                    let cell_idx = u16_le(&mut inner)?;
                    let val = u16_le(&mut inner)?;
                    if cell_idx >= cell_limit {
                        return Err(bad_custom_map_body());
                    }
                    v2_cells.push((cell_idx, val));
                }
            }
            if !inner.is_empty() {
                return Err(bad_custom_map_body());
            }
            Vec::new()
        } else {
            inner.to_vec()
        };

        Ok(Self {
            version,
            map_name,
            map_desc,
            dim_a,
            dim_b,
            grid_code,
            width,
            height,
            palette,
            tile_layers,
            spawn_groups,
            rule_obj_count,
            v2_cells,
            raw_rule_and_v2_tail,
        })
    }

    pub fn encode_inner(&self) -> io::Result<Vec<u8>> {
        if !matches!(self.version, 1 | 2)
            || self.map_name.len() > 40
            || self.map_desc.len() > 200
            || self.map_name.contains(&0)
            || self.map_desc.contains(&0)
            || self.dim_a == 0
            || self.dim_b == 0
            || u16::from(self.dim_a) * u16::from(self.dim_b) > 8
            || Self::grid_dimensions_from_code(self.grid_code) != Some((self.width, self.height))
        {
            return Err(bad_custom_map_body());
        }
        let mut out = Vec::with_capacity(128);
        out.push(self.version);
        out.extend_from_slice(&(self.map_name.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.map_name);
        out.extend_from_slice(&(self.map_desc.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.map_desc);
        out.push(self.dim_a);
        out.push(self.dim_b);
        out.extend_from_slice(&self.grid_code.to_le_bytes());
        out.push(u8::try_from(self.palette.len()).map_err(|_| bad_custom_map_body())?);
        for &pal in &self.palette {
            out.extend_from_slice(&pal.to_le_bytes());
        }
        for layer in &self.tile_layers {
            out.extend_from_slice(
                &u16::try_from(layer.len())
                    .map_err(|_| bad_custom_map_body())?
                    .to_le_bytes(),
            );
            for &(cell_idx, tile_id) in layer {
                out.extend_from_slice(&cell_idx.to_le_bytes());
                out.extend_from_slice(&tile_id.to_le_bytes());
            }
        }
        out.extend_from_slice(
            &u16::try_from(self.spawn_groups.len())
                .map_err(|_| bad_custom_map_body())?
                .to_le_bytes(),
        );
        for group in &self.spawn_groups {
            out.extend_from_slice(
                &u16::try_from(group.points.len())
                    .map_err(|_| bad_custom_map_body())?
                    .to_le_bytes(),
            );
            out.extend_from_slice(&group.group_key.to_le_bytes());
            for &(cell_idx, dir) in &group.points {
                out.extend_from_slice(&cell_idx.to_le_bytes());
                out.push(dir);
            }
        }
        out.extend_from_slice(&self.rule_obj_count.to_le_bytes());
        if self.rule_obj_count == 0 {
            if self.version == 2 {
                out.extend_from_slice(
                    &u16::try_from(self.v2_cells.len())
                        .map_err(|_| bad_custom_map_body())?
                        .to_le_bytes(),
                );
                for &(cell_idx, val) in &self.v2_cells {
                    out.extend_from_slice(&cell_idx.to_le_bytes());
                    out.extend_from_slice(&val.to_le_bytes());
                }
            }
        } else {
            out.extend_from_slice(&self.raw_rule_and_v2_tail);
        }
        Ok(out)
    }

    pub fn encode_stream(&self) -> io::Result<Vec<u8>> {
        encode_smart_stream_18_raw(&self.encode_inner()?)
    }

    pub const fn map_code_and_name(&self) -> Option<(u16, &'static str)> {
        custom_map_spec_by_dimensions(self.width, self.height)
    }

    pub fn unique_spawns(&self) -> Vec<[u16; 2]> {
        let mut spawns = Vec::new();
        for group in &self.spawn_groups {
            for &(cell_idx, _) in &group.points {
                let coord = [cell_idx % self.width, cell_idx / self.width];
                if !spawns.contains(&coord) {
                    spawns.push(coord);
                    if spawns.len() == MAX_CUSTOM_MAP_SPAWNS {
                        return spawns;
                    }
                }
            }
        }
        spawns
    }

    /// Destructible / blocking cells placed on `tile_layers[1]` (`block` layer),
    /// excluding active spawn cells, in `(x, y)` coordinates.
    pub fn block_cells(&self) -> Vec<(u8, u8)> {
        let spawns = self.unique_spawns();
        let mut cells = Vec::new();
        for &(cell_idx, tile_id) in &self.tile_layers[1] {
            if tile_id == 0 {
                continue;
            }
            let x = cell_idx % self.width;
            let y = cell_idx / self.width;
            if spawns.contains(&[x, y]) {
                continue;
            }
            if let (Ok(xb), Ok(yb)) = (u8::try_from(x), u8::try_from(y))
                && !cells.contains(&(xb, yb))
            {
                cells.push((xb, yb));
            }
        }
        cells
    }

    /// Projects the native binary map into canonical server-storage JSON
    /// (`kre-f7-normalized-map-v1`) so `CustomMapStore` validates spawn counts
    /// and computes a deterministic content pin alongside the verbatim `buf32`.
    pub fn to_normalized_json(&self) -> io::Result<Vec<u8>> {
        let spawns = self.unique_spawns();
        if !(MIN_CUSTOM_MAP_SPAWNS..=MAX_CUSTOM_MAP_SPAWNS).contains(&spawns.len()) {
            return Err(bad_custom_map_body());
        }
        let tile_count = usize::from(self.width) * usize::from(self.height);
        let mut json = format!(
            "{{\"height\":{},\"schema\":\"{CUSTOM_MAP_SCHEMA}\",\"spawns\":[",
            self.height
        );
        for (idx, [x, y]) in spawns.iter().enumerate() {
            if idx != 0 {
                json.push(',');
            }
            write!(json, "[{x},{y}]").expect("String write");
        }
        json.push_str("],\"tiles\":[");
        for idx in 0..tile_count {
            if idx != 0 {
                json.push(',');
            }
            json.push('0');
        }
        write!(json, "],\"width\":{}}}", self.width).expect("String write");
        Ok(json.into_bytes())
    }
}

fn encode_table238_custom_map_row(row_id: u32, code: u16, name: &[u8]) -> Vec<u8> {
    let mut row = Vec::with_capacity(64);
    row.extend_from_slice(&row_id.to_le_bytes());
    row.push(0); // flag = 0
    for s in [name, name] {
        row.extend_from_slice(&(s.len() as u32).to_le_bytes());
        row.extend_from_slice(s);
    }
    // u16s[0]: +0x28 = 0x00, +0x29 = 0xB2 (GameType == 178 checked at 0x00E060C2 & 0x00E02A98).
    row.extend_from_slice(&[0x00, CUSTOM_MAP_GAME_TYPE]);
    for s in [b"CustomMap".as_slice(), b"CustomMap".as_slice()] {
        row.extend_from_slice(&(s.len() as u32).to_le_bytes());
        row.extend_from_slice(s);
    }
    // +0x5c = 0x01, +0x5d = 0x01 (`is_enabled` read by `CMapTableMgr::IsMapEnabled` @ `0x00E02C00`).
    row.extend_from_slice(&[0x01, 0x01]);
    row.extend_from_slice(&[0xff, 0xff, 0xff, 0x00, 0x02, 0x00, 0x16]);
    row.extend_from_slice(&code.to_le_bytes());
    row.extend_from_slice(&[0x05, 0x00, 0x00, 0x00, 0x00]);
    row
}

/// Appends the 5 `CustomMap%dx%d` (`GameType == 178` / `0xB2`) rows required by
/// `CMapTable::FindCustomMapIndex` (`0x00E05FD0`) to an existing `S->C 238`
/// (`Table238`) packet body, and updates `S->C 241` (`ready`)'s trailing
/// Adler-32 table checksum if supplied.
pub type CustomMapTableIndices = [(u16, u32); 5];
pub type CustomMapTable238Projection = (Vec<u8>, Option<Vec<u8>>, CustomMapTableIndices);

pub fn append_custom_map_table238(
    table238_body: &[u8],
    ready241_body: Option<&[u8]>,
) -> io::Result<CustomMapTable238Projection> {
    if table238_body.len() < 4 {
        return Err(bad_custom_map_body());
    }
    let size = crate::read_uint(&table238_body[..4], crate::Width::U32).map_err(io::Error::other)?
        as usize;
    if 4usize.checked_add(size) != Some(table238_body.len()) {
        return Err(bad_custom_map_body());
    }
    let stream = super::decode_bytes(&table238_body[4..])?;
    let mut inner = decode_smart_stream_18(&stream, 262_144)?;
    if inner.len() < 2 {
        return Err(bad_custom_map_body());
    }
    let base_count = u16::from_le_bytes([inner[0], inner[1]]);
    let new_count = base_count
        .checked_add(CUSTOM_MAP_SPECS.len() as u16)
        .ok_or_else(bad_custom_map_body)?;
    inner[..2].copy_from_slice(&new_count.to_le_bytes());

    let mut indices = [(0u16, 0u32); 5];
    for (offset, (code, _, _, name)) in CUSTOM_MAP_SPECS.iter().enumerate() {
        let table_index = u32::from(base_count) + offset as u32;
        inner.extend_from_slice(&encode_table238_custom_map_row(
            u32::from(*code),
            *code,
            name.as_bytes(),
        ));
        indices[offset] = (*code, table_index);
    }

    let out_stream = encode_smart_stream_18_raw(&inner)?;
    let crc = super::f4_shop_mypage::adler32_seed0(&out_stream[5..]);
    let mut out_table =
        crate::write_uint(out_stream.len() as u64, crate::Width::U32).map_err(io::Error::other)?;
    out_table.extend(super::encode_bytes(&out_stream)?);

    let out_ready = match ready241_body {
        Some(ready) => {
            if ready.len() < 17 {
                return Err(bad_custom_map_body());
            }
            let ready_blob_len = crate::read_uint(&ready[..4], crate::Width::U32)
                .map_err(io::Error::other)? as usize;
            let end = 4usize
                .checked_add(ready_blob_len)
                .ok_or_else(bad_custom_map_body)?;
            if end.checked_add(13) != Some(ready.len()) {
                return Err(bad_custom_map_body());
            }
            let mut updated = ready.to_vec();
            updated[end..end + 4].copy_from_slice(
                &crate::write_uint(u64::from(crc), crate::Width::U32).map_err(io::Error::other)?,
            );
            Some(updated)
        }
        None => None,
    };

    Ok((out_table, out_ready, indices))
}

/// Detects `C->S 81` (`CreateRoom` from `CCustomMapListDlg::OnPlay` at
/// `0x009900F0`, where `room_mode == 15` (or `178`), `carrier[51] == 1`, and
/// `carrier[16..20]` holds `table_index`), returning a normalized `Create81`
/// body with a non-empty `"CustomMap"` title, `room_mode = 0` (Normal PvP so
/// `S->C 86` opens a multi-player PvP room instead of `S02` Solo Practice and
/// `waiting_projections` never emits a spurious `S->C 97` after `Map117`), plus
/// the requested `table_index`.
pub fn decode_custom_map_create81(mut body: &[u8]) -> io::Result<Option<(Vec<u8>, u32)>> {
    let orig = body;
    let Ok(title) = read_masked_str(&mut body) else {
        return Ok(None);
    };
    let Ok(password) = read_masked_str(&mut body) else {
        return Ok(None);
    };
    if body.len() != 52 {
        return Ok(None);
    }
    let room_mode =
        crate::read_uint(&body[..4], crate::Width::U32).map_err(io::Error::other)? as u32;
    let is_custom =
        crate::read_uint(&body[51..52], crate::Width::U8).map_err(io::Error::other)? == 1;
    if !(is_custom && matches!(room_mode, 0 | 15)) && room_mode != 178 {
        return Ok(None);
    }
    let table_index =
        crate::read_uint(&body[16..20], crate::Width::U32).map_err(io::Error::other)? as u32;
    if !title.is_empty() && room_mode == 0 {
        return Ok(Some((orig.to_vec(), table_index)));
    }
    let out_title = if title.is_empty() {
        b"CustomMap".as_slice()
    } else {
        title.as_slice()
    };
    let mut normalized = Vec::with_capacity(orig.len() + 9);
    write_masked_str(&mut normalized, out_title)?;
    write_masked_str(&mut normalized, &password)?;
    if matches!(room_mode, 15 | 178) {
        normalized.extend(crate::write_uint(0, crate::Width::U32).map_err(io::Error::other)?);
        normalized.extend_from_slice(&body[4..]);
    } else {
        normalized.extend_from_slice(body);
    }
    Ok(Some((normalized, table_index)))
}

pub fn encode_custom_map_117(code: u16, table_index: u32) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(8);
    out.extend(crate::write_uint(0, crate::Width::U16).map_err(io::Error::other)?);
    out.extend(crate::write_uint(u64::from(code), crate::Width::U16).map_err(io::Error::other)?);
    out.extend(
        crate::write_uint(u64::from(table_index), crate::Width::U32).map_err(io::Error::other)?,
    );
    Ok(out)
}

pub fn project_custom_map_play196(template: &[u8], code: u16) -> io::Result<Vec<u8>> {
    if template.len() != 7 {
        return Err(bad_custom_map_body());
    }
    let mut out = template.to_vec();
    out[5..7].copy_from_slice(
        &crate::write_uint(u64::from(code), crate::Width::U16).map_err(io::Error::other)?,
    );
    Ok(out)
}

pub fn project_custom_map_start121(
    template: &[u8],
    code: u16,
    map_name: &[u8],
    table_index: u32,
) -> io::Result<Vec<u8>> {
    if template.len() < 28 || map_name.is_empty() || map_name.len() > 64 {
        return Err(bad_custom_map_body());
    }
    let size =
        crate::read_uint(&template[1..5], crate::Width::U32).map_err(io::Error::other)? as usize;
    let stream_end = 5usize.checked_add(size).ok_or_else(bad_custom_map_body)?;
    if stream_end > template.len() {
        return Err(bad_custom_map_body());
    }
    let stream = super::decode_bytes(&template[5..stream_end])?;
    let inner = decode_smart_stream_18(&stream, 4096)?;
    if inner.len() < 37 {
        return Err(bad_custom_map_body());
    }
    let old_name_len = u32::from_le_bytes(inner[22..26].try_into().expect("4B")) as usize;
    let old_idx_pos = 26usize
        .checked_add(old_name_len)
        .ok_or_else(bad_custom_map_body)?;
    let old_after_idx = old_idx_pos.checked_add(4).ok_or_else(bad_custom_map_body)?;
    if old_after_idx > inner.len() {
        return Err(bad_custom_map_body());
    }
    let mut new_inner = Vec::with_capacity(inner.len() + map_name.len());
    new_inner.extend_from_slice(&inner[..20]);
    new_inner.extend_from_slice(&code.to_le_bytes());
    new_inner.extend_from_slice(&(map_name.len() as u32).to_le_bytes());
    new_inner.extend_from_slice(map_name);
    new_inner.extend_from_slice(&table_index.to_le_bytes());
    new_inner.extend_from_slice(&inner[old_after_idx..]);

    let new_stream = encode_smart_stream_18_raw(&new_inner)?;
    let mut out = template[..1].to_vec();
    out.extend(
        crate::write_uint(new_stream.len() as u64, crate::Width::U32).map_err(io::Error::other)?,
    );
    out.extend(super::encode_bytes(&new_stream)?);
    out.extend_from_slice(&template[stream_end..]);
    Ok(out)
}

#[cfg(test)]
mod wave3a_native_tests {
    use super::*;
    use std::io::Write as _;

    fn sample_v2_map(grid_code: u32, width: u16, height: u16) -> NativeCustomMap {
        NativeCustomMap {
            version: 2,
            map_name: b"Wave3A Arena".to_vec(),
            map_desc: b"Vi CustomMap Test".to_vec(),
            dim_a: 1,
            dim_b: 1,
            grid_code,
            width,
            height,
            palette: vec![1, 2, 7],
            tile_layers: [
                vec![(0, 1), (1, 1)],
                vec![(0, 3), (2, 4), (width + 1, 5)],
                vec![(3, 2)],
            ],
            spawn_groups: vec![NativeSpawnGroup {
                group_key: 0,
                points: vec![(0, 0), (width * height - 1, 1)],
            }],
            rule_obj_count: 0,
            v2_cells: vec![(4, 9)],
            raw_rule_and_v2_tail: Vec::new(),
        }
    }

    #[test]
    fn native_custom_map_roundtrips_raw_and_zlib_across_all_5_grids() {
        let grids = [
            (0x0000_0005, 15, 13, 228),
            (0x000F_001B, 15, 27, 229),
            (0x0015_0015, 21, 21, 230),
            (0x001F_000D, 31, 13, 231),
            (0x001F_001B, 31, 27, 232),
        ];
        for (grid_code, w, h, expected_code) in grids {
            let map = sample_v2_map(grid_code, w, h);
            let raw_stream = map.encode_stream().expect("encode raw stream");
            let decoded_raw = NativeCustomMap::decode_stream(&raw_stream).expect("decode raw");
            assert_eq!(decoded_raw, map);
            assert_eq!(
                decoded_raw.map_code_and_name().map(|x| x.0),
                Some(expected_code)
            );

            // Zlib-compressed `0x18` smart stream (`mode = 1`) must also decode identically.
            let inner = map.encode_inner().expect("inner");
            let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            enc.write_all(&inner).expect("zlib write");
            let compressed = enc.finish().expect("zlib finish");
            let mut zstream = vec![0x18];
            let storage_len = (1 + 4 + compressed.len()) as u32;
            zstream.extend_from_slice(&storage_len.to_le_bytes());
            zstream.push(1);
            zstream.extend_from_slice(&(inner.len() as u32).to_le_bytes());
            zstream.extend_from_slice(&compressed);
            let decoded_zlib = NativeCustomMap::decode_stream(&zstream).expect("decode zlib");
            assert_eq!(decoded_zlib, map);

            // Spawn cell `(0, 0)` is excluded from `block_cells`, while `(2, 0)` & `(1, 1)` remain.
            assert_eq!(decoded_zlib.block_cells(), vec![(2, 0), (1, 1)]);

            let norm = decoded_zlib.to_normalized_json().expect("normalized json");
            let palette = BTreeMap::from([(0, true)]);
            let parsed = CustomMap::parse_native_normalized(&norm, &palette).expect("parse native");
            assert_eq!(parsed.grid().dimensions(), (w, h));
            assert_eq!(parsed.spawns().len(), 2);
        }
    }

    #[test]
    fn table238_ready241_create81_and_start121_project_custom_map_contracts() {
        let base_inner = 2u16.to_le_bytes().to_vec();
        let base_stream = encode_smart_stream_18_raw(&base_inner).unwrap();
        let mut table238 = crate::write_uint(base_stream.len() as u64, crate::Width::U32).unwrap();
        table238.extend(super::super::encode_bytes(&base_stream).unwrap());

        let mut ready241 = crate::write_uint(2, crate::Width::U32).unwrap();
        ready241.extend_from_slice(&[0xaa, 0xbb]);
        ready241.extend_from_slice(&[0u8; 13]);

        let (out_238, out_241, indices) =
            append_custom_map_table238(&table238, Some(&ready241)).expect("append 238");
        assert_eq!(indices, [(228, 2), (229, 3), (230, 4), (231, 5), (232, 6)]);
        let out_241 = out_241.expect("ready241");
        assert_ne!(&out_241[6..10], &[0, 0, 0, 0]);
        assert!(out_238.len() > table238.len());

        // `CCustomMapListDlg::OnPlay` sends empty title, mode = 15, table_index at [16..20], custom flag at [51].
        let mut create81 = Vec::new();
        write_masked_str(&mut create81, b"").unwrap();
        write_masked_str(&mut create81, b"").unwrap();
        let mut carrier = vec![0u8; 52];
        carrier[0..4].copy_from_slice(&crate::write_uint(15, crate::Width::U32).unwrap());
        carrier[16..20].copy_from_slice(&crate::write_uint(4, crate::Width::U32).unwrap());
        carrier[51..52].copy_from_slice(&crate::write_uint(1, crate::Width::U8).unwrap());
        create81.extend_from_slice(&carrier);

        let (normalized_81, tbl_idx) = decode_custom_map_create81(&create81)
            .expect("decode 81")
            .expect("is custom map");
        assert_eq!(tbl_idx, 4);
        assert!(normalized_81.len() > create81.len());

        // `project_custom_map_start121` rewrites `(code, name, table_index)` inside `S->C 121`.
        let mut start_inner = vec![0u8; 20];
        start_inner.extend_from_slice(&1u16.to_le_bytes());
        start_inner.extend_from_slice(&7u32.to_le_bytes());
        start_inner.extend_from_slice(b"Village");
        start_inner.extend_from_slice(&0u32.to_le_bytes());
        start_inner.extend_from_slice(&[9, 8, 7]);
        let start_stream = encode_smart_stream_18_raw(&start_inner).unwrap();
        let mut start_tpl = vec![0x5a];
        start_tpl.extend(crate::write_uint(start_stream.len() as u64, crate::Width::U32).unwrap());
        start_tpl.extend(super::super::encode_bytes(&start_stream).unwrap());
        start_tpl.extend_from_slice(&[0x11, 0x22]);

        let projected =
            project_custom_map_start121(&start_tpl, 230, b"CustomMap21x21", 4).expect("121");
        let proj_len = crate::read_uint(&projected[1..5], crate::Width::U32).unwrap() as usize;
        let proj_stream = super::super::decode_bytes(&projected[5..5 + proj_len]).unwrap();
        let proj_inner = decode_smart_stream_18(&proj_stream, 4096).unwrap();
        assert_eq!(u16::from_le_bytes([proj_inner[20], proj_inner[21]]), 230);
        assert_eq!(
            u32::from_le_bytes(proj_inner[22..26].try_into().unwrap()),
            14
        );
        assert_eq!(&proj_inner[26..40], b"CustomMap21x21");
        assert_eq!(
            u32::from_le_bytes(proj_inner[40..44].try_into().unwrap()),
            4
        );
        assert_eq!(&proj_inner[44..], &[9, 8, 7]);
        assert_eq!(&projected[5 + proj_len..], &[0x11, 0x22]);
    }
}
