//! KR 00967 Matchmaking, Ranked (`CA Jjang`), Weekly Ladder, and Elimination
//! Tournament (`GIẢI ĐẤU` / `CSpecialTournamentMatchTableElim`) wire codecs.
//!
//! Static provenance (`kr_static`, `kr-full.exe` SHA-256
//! `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`):
//!
//! ### `C->S` Request Builders
//! - `736` (`0x2E0` @ `0x007807B0` `CAutoMatchingWnd`): `0 bytes` (normal mode).
//! - `671` (`0x29F` Normal Quick-Start Matching, normal mode):
//!   - `sub = 1` (`0x00A230B0` Start): `u32(1), u8 mode_kind, u32 sub_mode, u16 count, count * u32 local_sns`.
//!   - `sub = 2` (`0x00A20F88` Cancel): `u32(2)`.
//!   - `sub = 3` (`0x00A231D0` Accept): `u32(3), u64 match_id`.
//!   - `sub = 4` (`0x00A1AC20` Query Detail View): `u32(4)`.
//! - `672` (`0x2A0` Ranked CA Jjang, normal mode):
//!   - `sub = 1` (`0x00A22CE0` + optional `0x009F42B0` Start): `u32(1), u16 count, count * u32 local_sns`,
//!     plus optional `u8 ban_count + ban_count * u32 banned_map_ids`.
//!   - `sub = 2` (`0x00A20EFD` / `0x00A22DF0` Cancel): `u32(2)`.
//!   - `sub = 3` (`0x00A22E60` Accept): `u32(3), u64 match_id`.
//!   - `sub = 4` (`0x009EDF80` Query Detail View): `u32(4)`.
//!   - `sub = 6` (`0x009EFA40` Claim Tier Reward): `u32(6), u32 reward_index`.
//! - `673` (`0x2A1` CA Jjang Ranking & Record, normal mode):
//!   - `sub = 7` (`0x009F3AE0` List Page): `u32(7), u32 page_or_tab`.
//!   - `sub = 1001 | 1002` (`0x009F53D0` / `0x009F54C0` Search): `u32(sub), string target_name`.
//! - `674` (`0x2A2` Weekly Ladder Start / Cancel / Accept — hybrid object + normal mode):
//!   - Start (`0x00A22F00 -> 0x014EBFC0 -> 0x004F5D00`): `OBJECT_PACKET_MODE (200), subtype = 1`,
//!     body `u8 count + count * u32 local_sns`.
//!   - Cancel #1 (`0x00A22FA0 -> 0x014ECE70`): normal mode `2`, header `subtype = 2`, `0-byte` body.
//!   - Cancel #2 (`0x00A20F44 -> 0x014EBD90`): normal mode `2`, `u32(2)` (`4-byte` body).
//!   - Accept (`0x00A23010`): normal mode `2`, `u32(3) + u64 match_id`.
//! - `675` (`0x2A3` Weekly Ladder Detail & Ranking — `OBJECT_PACKET_MODE (200)` via `0x014EBFC0`):
//!   - `subtype = 7` (`0x00A26E50 -> 0x004F6880`): `u32 page_or_group`.
//!   - `subtype = 1001 | 1002` (`0x00A273C0 -> 0x004F6760`): `string target_name`.
//! - `695` (`0x2B7` Elimination Tournament Bracket `GIẢI ĐẤU`, normal mode):
//!   - `0x00BEC8B0` (`CGlobalButtonDlg`) / `0x00C39830` (`CSpecialTournamentMatchTableElim`): `u16 tournament_id`
//!     (`0xFFFF` opens the active tournament bracket).
//!
//! ### `S->C` Readers & Stage Handlers
//! - `527` (`0x20F` @ `0x00D774A0` -> `CSpecialTournamentMatchTableElim @ 0x00C38140` when `table_type == 0`):
//!   `u8 table_type, u8 round_stage, u8 tournament_state, u32 entry_count, u16 tournament_id`,
//!   followed by `entry_count * (CISmartStream18(0x00D30BF0 -> 0x00AE6330), u32 seed_slot, u32 match_state)`.
//! - `676` (`0x2A4` @ `0x00D89FA0`), `677` (`0x2A5` @ `0x00D89EE0`), `678` (`0x2A6` @ `0x00D8A160`),
//!   `679` (`0x2A7` @ `0x00D8A350`), `680` (`0x2A8` @ `0x0079E350 -> 0x00A08080 -> 0x005222E0` `Dig_Matching`),
//!   `683` (`0x2AB` @ `0x00D8A3C0`), `684` (`0x2AC` @ `0x00D6B3DD`), `685` (`0x2AD` @ `0x00D3B7A6 -> 0x00D439D0`),
//!   `687` (`0x2AF` @ `0x00D6A54F -> 0x012425A0` + `0x00A18490`), `688`/`689`/`691`/`692`/`723` (`0x00A20560`),
//!   `690` (`0x2B2` @ `0x009F55D0`), `693` (`0x2B5` @ `0x009F4F70`), `694` (`0x2B6` @ `0x009F5040`),
//!   `695` (`0x2B7` @ `0x009F4E20`), `696` (`0x2B8` @ `0x009F4F10`), `697` (`0x2B9` @ `0x009EDC20`),
//!   `698` (`0x2BA` @ `0x009EFB30`), `699` (`0x2BB` @ `0x00A234D0`), `700` (`0x2BC` @ `0x00D83F30`),
//!   `701` (`0x2BD` @ `0x00D83ED0 -> 0x004C72C0`), `702` (`0x2BE` @ `0x00D83F00 -> 0x004C73D0`),
//!   `706` (`0x2C2` @ `0x00D83D80 -> 0x01247FD0`), `707` (`0x2C3` @ `0x00D83DB0`),
//!   `715` (`0x2CB` @ `0x00D8AC90 / 0x00A23400`), `716` (`0x2CC` @ `0x00D8AED0`),
//!   `722`/`724`/`725`/`726`/`727`/`728` (`CWeeklyLadderRankDlg @ 0x00A26C20`, `OBJECT_PACKET_MODE = 200`),
//!   `736` (`0x2E0` @ `0x01248570`), `744..=747` (`0x00D787F0..0x00D8AF60`).

#![deny(unsafe_code)]

use super::{
    OBJECT_PACKET_MODE,
    custom_map::{decode_smart_stream_18, encode_smart_stream_18_raw},
    f4_shop_mypage::{Reader, Writer},
};
use std::io;

const MAX_LOCAL_PLAYERS: usize = 8;
const MAX_BANNED_MAPS: usize = 16;
const MAX_LIST_ROWS: usize = 256;
const MAX_SMART_STREAM_BYTES: usize = 32_768;
const NORMAL_HEADER_SUBTYPE: u32 = 0xFFFF_FFFF;

fn bad_wire(msg: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn push_str32(out: &mut Vec<u8>, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > 512 || bytes.contains(&0) {
        return Err(bad_wire("invalid str32"));
    }
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn read_str32(input: &mut &[u8]) -> io::Result<Vec<u8>> {
    let (len_b, rest) = input
        .split_at_checked(4)
        .ok_or_else(|| bad_wire("truncated str32 length"))?;
    let len = u32::from_le_bytes(len_b.try_into().expect("4B")) as usize;
    if len > 512 {
        return Err(bad_wire("str32 exceeds bound"));
    }
    let (data, tail) = rest
        .split_at_checked(len)
        .ok_or_else(|| bad_wire("truncated str32 payload"))?;
    if data.contains(&0) {
        return Err(bad_wire("nul byte in str32"));
    }
    *input = tail;
    Ok(data.to_vec())
}

fn read_u8_raw(input: &mut &[u8]) -> io::Result<u8> {
    let (b, tail) = input
        .split_at_checked(1)
        .ok_or_else(|| bad_wire("truncated raw u8"))?;
    *input = tail;
    Ok(b[0])
}

fn read_u16_raw(input: &mut &[u8]) -> io::Result<u16> {
    let (b, tail) = input
        .split_at_checked(2)
        .ok_or_else(|| bad_wire("truncated raw u16"))?;
    *input = tail;
    Ok(u16::from_le_bytes(b.try_into().expect("2B")))
}

fn read_i16_raw(input: &mut &[u8]) -> io::Result<i16> {
    let (b, tail) = input
        .split_at_checked(2)
        .ok_or_else(|| bad_wire("truncated raw i16"))?;
    *input = tail;
    Ok(i16::from_le_bytes(b.try_into().expect("2B")))
}

fn read_u32_raw(input: &mut &[u8]) -> io::Result<u32> {
    let (b, tail) = input
        .split_at_checked(4)
        .ok_or_else(|| bad_wire("truncated raw u32"))?;
    *input = tail;
    Ok(u32::from_le_bytes(b.try_into().expect("4B")))
}

fn read_i32_raw(input: &mut &[u8]) -> io::Result<i32> {
    let (b, tail) = input
        .split_at_checked(4)
        .ok_or_else(|| bad_wire("truncated raw i32"))?;
    *input = tail;
    Ok(i32::from_le_bytes(b.try_into().expect("4B")))
}

/// Windows `SYSTEMTIME` (`8 * u16`: `[year, month, day_of_week, day, hour, minute, second, millis]`).
/// - Packet-level (`0x014EC710` / vtable `+0x80`): `8 * Width::U16`.
/// - `CISmartStream18`-level (`0x014E9DA0`): `8 * u16_le`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchSystemTime16 {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millis: u16,
}

impl Default for MatchSystemTime16 {
    fn default() -> Self {
        Self::ymd_hms(2026, 1, 1, 0, 0, 0)
    }
}

impl MatchSystemTime16 {
    pub const fn ymd_hms(
        year: u16,
        month: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
    ) -> Self {
        Self {
            year,
            month,
            day_of_week: 0,
            day,
            hour,
            minute,
            second,
            millis: 0,
        }
    }

    pub(super) fn write_packet(&self, out: &mut Writer) -> io::Result<()> {
        for word in [
            self.year,
            self.month,
            self.day_of_week,
            self.day,
            self.hour,
            self.minute,
            self.second,
            self.millis,
        ] {
            out.u16(word)?;
        }
        Ok(())
    }

    pub(super) fn read_packet(input: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            year: input.u16()?,
            month: input.u16()?,
            day_of_week: input.u16()?,
            day: input.u16()?,
            hour: input.u16()?,
            minute: input.u16()?,
            second: input.u16()?,
            millis: input.u16()?,
        })
    }

    pub fn push_raw(&self, out: &mut Vec<u8>) {
        for word in [
            self.year,
            self.month,
            self.day_of_week,
            self.day,
            self.hour,
            self.minute,
            self.second,
            self.millis,
        ] {
            out.extend_from_slice(&word.to_le_bytes());
        }
    }

    pub fn read_raw(input: &mut &[u8]) -> io::Result<Self> {
        Ok(Self {
            year: read_u16_raw(input)?,
            month: read_u16_raw(input)?,
            day_of_week: read_u16_raw(input)?,
            day: read_u16_raw(input)?,
            hour: read_u16_raw(input)?,
            minute: read_u16_raw(input)?,
            second: read_u16_raw(input)?,
            millis: read_u16_raw(input)?,
        })
    }
}

/// `CTimeStamp` (`6 * u16 + 1 * u32`: `[year, month, day, hour, minute, second, fraction_ns]`).
/// - Packet-level (`0x014EBFF0` / vtable `+0x84`): **`6 * Width::U16 + 1 * Width::U32`**.
/// - `CISmartStream18`-level (`0x014E9A40`): `6 * u16_le + 1 * u32_le`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchTimestamp16 {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub fraction_ns: u32,
}

impl Default for MatchTimestamp16 {
    fn default() -> Self {
        Self {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            fraction_ns: 0,
        }
    }
}

impl MatchTimestamp16 {
    pub const fn ymd_hms(
        year: u16,
        month: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
    ) -> Self {
        Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
            fraction_ns: 0,
        }
    }

    pub(super) fn write_packet(&self, out: &mut Writer) -> io::Result<()> {
        for word in [
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
        ] {
            out.u16(word)?;
        }
        out.u32(self.fraction_ns)
    }

    pub(super) fn read_packet(input: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            year: input.u16()?,
            month: input.u16()?,
            day: input.u16()?,
            hour: input.u16()?,
            minute: input.u16()?,
            second: input.u16()?,
            fraction_ns: input.u32()?,
        })
    }

    pub fn push_raw(&self, out: &mut Vec<u8>) {
        for word in [
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
        ] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&self.fraction_ns.to_le_bytes());
    }

    pub fn read_raw(input: &mut &[u8]) -> io::Result<Self> {
        Ok(Self {
            year: read_u16_raw(input)?,
            month: read_u16_raw(input)?,
            day: read_u16_raw(input)?,
            hour: read_u16_raw(input)?,
            minute: read_u16_raw(input)?,
            second: read_u16_raw(input)?,
            fraction_ns: read_u32_raw(input)?,
        })
    }
}

// ============================================================================
// C->S Requests (`671, 672, 673, 674, 675, 695, 736`)
// ============================================================================

/// `C->S 736` (`0x2E0` @ `0x007807B0` `CAutoMatchingWnd` open bootstrap): `0 bytes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AutoMatchBootstrapReq736;

impl AutoMatchBootstrapReq736 {
    pub const OPCODE: u32 = 736;

    pub fn encode(self) -> Vec<u8> {
        Vec::new()
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        Reader::new(body)?.finish()?;
        Ok(Self)
    }
}

/// `C->S 671` (`0x29F` Normal Quick-Start Matching).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NormalMatchReq671 {
    /// `sub = 1` (`0x00A230B0`): `u32(1), u8 mode_kind, u32 sub_mode, u16 count, count * u32 local_sns`.
    Start {
        mode_kind: u8,
        sub_mode: u32,
        local_sns: Vec<u32>,
    },
    /// `sub = 2` (`0x00A20F88`): `u32(2)`.
    Cancel,
    /// `sub = 3` (`0x00A231D0`): `u32(3), u64 match_id`.
    Accept { match_id: u64 },
    /// `sub = 4` (`0x00A1AC20`): `u32(4)`.
    QueryDetail,
}

impl NormalMatchReq671 {
    pub const OPCODE: u32 = 671;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Start {
                mode_kind,
                sub_mode,
                local_sns,
            } => {
                if local_sns.len() > MAX_LOCAL_PLAYERS {
                    return Err(bad_wire("671 local_sns exceeds bound"));
                }
                out.u32(1)?;
                out.u8(*mode_kind)?;
                out.u32(*sub_mode)?;
                out.u16(local_sns.len() as u16)?;
                for &sn in local_sns {
                    out.u32(sn)?;
                }
            }
            Self::Cancel => out.u32(2)?,
            Self::Accept { match_id } => {
                out.u32(3)?;
                out.u64(*match_id)?;
            }
            Self::QueryDetail => out.u32(4)?,
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let req = match input.u32()? {
            1 => {
                let mode_kind = input.u8()?;
                let sub_mode = input.u32()?;
                let count = usize::from(input.u16()?);
                if count > MAX_LOCAL_PLAYERS {
                    return Err(bad_wire("671 local_sns count out of range"));
                }
                let local_sns = input.list(count, 4, Reader::u32)?;
                Self::Start {
                    mode_kind,
                    sub_mode,
                    local_sns,
                }
            }
            2 => Self::Cancel,
            3 => Self::Accept {
                match_id: input.u64()?,
            },
            4 => Self::QueryDetail,
            _ => return Err(bad_wire("unsupported 671 subcommand")),
        };
        input.finish()?;
        Ok(req)
    }
}

/// `C->S 672` (`0x2A0` Ranked CA Jjang Matching & Tier Reward Claim).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaJjangMatchReq672 {
    /// `sub = 1` (`0x00A22CE0` + optional `0x009F42B0`):
    /// `u32(1), u16 count, count * u32 local_sns`, optional `u8 ban_count + ban_count * u32`.
    Start {
        local_sns: Vec<u32>,
        banned_maps: Option<Vec<u32>>,
    },
    /// `sub = 2` (`0x00A20EFD` / `0x00A22DF0`): `u32(2)`.
    Cancel,
    /// `sub = 3` (`0x00A22E60`): `u32(3), u64 match_id`.
    Accept { match_id: u64 },
    /// `sub = 4` (`0x009EDF80`): `u32(4)`.
    QueryDetail,
    /// `sub = 6` (`0x009EFA40`): `u32(6), u32 reward_index`.
    ClaimReward { reward_index: u32 },
}

impl CaJjangMatchReq672 {
    pub const OPCODE: u32 = 672;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Start {
                local_sns,
                banned_maps,
            } => {
                if local_sns.len() > MAX_LOCAL_PLAYERS {
                    return Err(bad_wire("672 local_sns exceeds bound"));
                }
                out.u32(1)?;
                out.u16(local_sns.len() as u16)?;
                for &sn in local_sns {
                    out.u32(sn)?;
                }
                if let Some(maps) = banned_maps {
                    if maps.len() > MAX_BANNED_MAPS {
                        return Err(bad_wire("672 banned_maps exceeds bound"));
                    }
                    out.u8(maps.len() as u8)?;
                    for &map_id in maps {
                        out.u32(map_id)?;
                    }
                }
            }
            Self::Cancel => out.u32(2)?,
            Self::Accept { match_id } => {
                out.u32(3)?;
                out.u64(*match_id)?;
            }
            Self::QueryDetail => out.u32(4)?,
            Self::ClaimReward { reward_index } => {
                out.u32(6)?;
                out.u32(*reward_index)?;
            }
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let req = match input.u32()? {
            1 => {
                let count = usize::from(input.u16()?);
                if count > MAX_LOCAL_PLAYERS {
                    return Err(bad_wire("672 local_sns count out of range"));
                }
                let local_sns = input.list(count, 4, Reader::u32)?;
                let banned_maps = if !input.0.is_empty() {
                    let ban_count = usize::from(input.u8()?);
                    if ban_count > MAX_BANNED_MAPS {
                        return Err(bad_wire("672 banned_maps count out of range"));
                    }
                    Some(input.list(ban_count, 4, Reader::u32)?)
                } else {
                    None
                };
                Self::Start {
                    local_sns,
                    banned_maps,
                }
            }
            2 => Self::Cancel,
            3 => Self::Accept {
                match_id: input.u64()?,
            },
            4 => Self::QueryDetail,
            6 => Self::ClaimReward {
                reward_index: input.u32()?,
            },
            _ => return Err(bad_wire("unsupported 672 subcommand")),
        };
        input.finish()?;
        Ok(req)
    }
}

/// `C->S 673` (`0x2A1` CA Jjang Ranking & Record Dialog `CCAJJangRankDlg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaJjangRankReq673 {
    /// `sub = 7` (`0x009F3AE0`): `u32(7), u32 page_or_tab`.
    ListPage { page_or_tab: u32 },
    /// `sub = 1001 | 1002` (`0x009F53D0` / `0x009F54C0`): `u32(sub), string target_name`.
    SearchPlayer { sub: u32, target_name: Vec<u8> },
}

impl CaJjangRankReq673 {
    pub const OPCODE: u32 = 673;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::ListPage { page_or_tab } => {
                out.u32(7)?;
                out.u32(*page_or_tab)?;
            }
            Self::SearchPlayer { sub, target_name } => {
                if !matches!(*sub, 1001 | 1002) || target_name.len() > 64 {
                    return Err(bad_wire("invalid 673 search request"));
                }
                out.u32(*sub)?;
                out.string(target_name)?;
            }
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let req = match input.u32()? {
            7 => Self::ListPage {
                page_or_tab: input.u32()?,
            },
            sub @ (1001 | 1002) => {
                let target_name = input.string()?;
                if target_name.len() > 64 {
                    return Err(bad_wire("673 target_name too long"));
                }
                Self::SearchPlayer { sub, target_name }
            }
            _ => return Err(bad_wire("unsupported 673 subcommand")),
        };
        input.finish()?;
        Ok(req)
    }
}

/// `C->S 674` (`0x2A2` Weekly Ladder Start / Cancel / Accept — hybrid object + normal mode).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeeklyLadderMatchReq674 {
    /// `0x00A22F00 -> 0x014EBFC0 -> 0x004F5D00`:
    /// `mode = OBJECT_PACKET_MODE (200), subtype = 1`, body `u8 count + count * u32 local_sns`.
    Start { local_sns: Vec<u32> },
    /// `0x00A22FA0` (`via_header_subtype = true`: `mode = 2, subtype = 2, 0B body`)
    /// or `0x00A20F44` (`via_header_subtype = false`: `mode = 2, subtype = 0xFFFFFFFF, u32(2)`).
    Cancel { via_header_subtype: bool },
    /// `0x00A23010`: `mode = 2, subtype = 0xFFFFFFFF, u32(3) + u64 match_id`.
    Accept { match_id: u64 },
}

impl WeeklyLadderMatchReq674 {
    pub const OPCODE: u32 = 674;

    /// Returns `(mode, header_subtype, body)`.
    pub fn encode_parts(&self) -> io::Result<(u32, u32, Vec<u8>)> {
        match self {
            Self::Start { local_sns } => {
                if local_sns.len() > MAX_LOCAL_PLAYERS {
                    return Err(bad_wire("674 local_sns exceeds bound"));
                }
                let mut out = Writer::default();
                out.u8(local_sns.len() as u8)?;
                for &sn in local_sns {
                    out.u32(sn)?;
                }
                Ok((OBJECT_PACKET_MODE, 1, out.0))
            }
            Self::Cancel {
                via_header_subtype: true,
            } => Ok((2, 2, Vec::new())),
            Self::Cancel {
                via_header_subtype: false,
            } => {
                let mut out = Writer::default();
                out.u32(2)?;
                Ok((2, NORMAL_HEADER_SUBTYPE, out.0))
            }
            Self::Accept { match_id } => {
                let mut out = Writer::default();
                out.u32(3)?;
                out.u64(*match_id)?;
                Ok((2, NORMAL_HEADER_SUBTYPE, out.0))
            }
        }
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode == OBJECT_PACKET_MODE {
            let mut input = Reader::new(body)?;
            let req = match subtype {
                1 => {
                    let count = usize::from(input.u8()?);
                    if count > MAX_LOCAL_PLAYERS {
                        return Err(bad_wire("674 object local_sns out of range"));
                    }
                    let local_sns = input.list(count, 4, Reader::u32)?;
                    Self::Start { local_sns }
                }
                2 => Self::Cancel {
                    via_header_subtype: true,
                },
                3 => Self::Accept {
                    match_id: input.u64()?,
                },
                _ => return Err(bad_wire("unsupported 674 object subtype")),
            };
            input.finish()?;
            return Ok(req);
        }
        if subtype == 2 && body.is_empty() {
            return Ok(Self::Cancel {
                via_header_subtype: true,
            });
        }
        let mut input = Reader::new(body)?;
        let req = match input.u32()? {
            1 => {
                let count = usize::from(input.u8()?);
                if count > MAX_LOCAL_PLAYERS {
                    return Err(bad_wire("674 normal local_sns out of range"));
                }
                let local_sns = input.list(count, 4, Reader::u32)?;
                Self::Start { local_sns }
            }
            2 => Self::Cancel {
                via_header_subtype: false,
            },
            3 => Self::Accept {
                match_id: input.u64()?,
            },
            _ => return Err(bad_wire("unsupported 674 normal subcommand")),
        };
        input.finish()?;
        Ok(req)
    }
}

/// `C->S 675` (`0x2A3` Weekly Ladder Detail & Ranking — `OBJECT_PACKET_MODE = 200`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeeklyLadderRankReq675 {
    /// `subtype = 7` (`0x00A26E50 -> 0x004F6880`): `u32 page_or_group`.
    ListPage { page_or_group: u32 },
    /// `subtype = 1001 | 1002` (`0x00A273C0 -> 0x004F6760`): `string target_name`.
    SearchPlayer { subtype: u32, target_name: Vec<u8> },
}

impl WeeklyLadderRankReq675 {
    pub const OPCODE: u32 = 675;

    /// Returns `(OBJECT_PACKET_MODE, subtype, body)`.
    pub fn encode_object(&self) -> io::Result<(u32, u32, Vec<u8>)> {
        let mut out = Writer::default();
        match self {
            Self::ListPage { page_or_group } => {
                out.u32(*page_or_group)?;
                Ok((OBJECT_PACKET_MODE, 7, out.0))
            }
            Self::SearchPlayer {
                subtype,
                target_name,
            } => {
                if !matches!(*subtype, 1001 | 1002) || target_name.len() > 64 {
                    return Err(bad_wire("invalid 675 search request"));
                }
                out.string(target_name)?;
                Ok((OBJECT_PACKET_MODE, *subtype, out.0))
            }
        }
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let effective_sub = if mode == OBJECT_PACKET_MODE {
            subtype
        } else {
            input.u32()?
        };
        let req = match effective_sub {
            7 => Self::ListPage {
                page_or_group: input.u32()?,
            },
            sub @ (1001 | 1002) => {
                let target_name = input.string()?;
                if target_name.len() > 64 {
                    return Err(bad_wire("675 target_name too long"));
                }
                Self::SearchPlayer {
                    subtype: sub,
                    target_name,
                }
            }
            _ => return Err(bad_wire("unsupported 675 subtype")),
        };
        input.finish()?;
        Ok(req)
    }
}

/// `C->S 695` (`0x2B7` Elimination Tournament Bracket `GIẢI ĐẤU`).
/// - `0x00BEC8B0` (`CGlobalButtonDlg`): sends `u16(0xFFFF)`.
/// - `0x00C39830` (`CSpecialTournamentMatchTableElim`): sends `u16 tournament_id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TournamentElimReq695 {
    pub tournament_id: u16,
}

impl TournamentElimReq695 {
    pub const OPCODE: u32 = 695;
    pub const GLOBAL_OPEN_ID: u16 = 0xFFFF;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u16(self.tournament_id)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let tournament_id = input.u16()?;
        input.finish()?;
        Ok(Self { tournament_id })
    }
}

// ============================================================================
// S->C Replies — Core Matching & UXMatching/Dig_Matching
// ============================================================================

/// `S->C 676` (`0x2A4` @ `0x00D89FA0`): Restricted / missing items per local player slot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchRestrictedItems676 {
    pub slots: Vec<Vec<u32>>,
}

impl MatchRestrictedItems676 {
    pub const OPCODE: u32 = 676;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.slots.len() > MAX_LOCAL_PLAYERS {
            return Err(bad_wire("676 slots exceed bound"));
        }
        let mut out = Writer::default();
        out.u8(self.slots.len() as u8)?;
        for items in &self.slots {
            if items.len() > MAX_LIST_ROWS {
                return Err(bad_wire("676 slot items exceed bound"));
            }
            out.u32(items.len() as u32)?;
            for &id in items {
                out.u32(id)?;
            }
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let slot_count = usize::from(input.u8()?);
        if slot_count > MAX_LOCAL_PLAYERS {
            return Err(bad_wire("676 slot_count out of range"));
        }
        let mut slots = Vec::with_capacity(slot_count);
        for _ in 0..slot_count {
            let item_count = input.count32()?;
            if item_count > MAX_LIST_ROWS {
                return Err(bad_wire("676 item_count out of range"));
            }
            slots.push(input.list(item_count, 4, Reader::u32)?);
        }
        input.finish()?;
        Ok(Self { slots })
    }
}

/// `S->C 677` (`0x2A5` @ `0x00D89EE0`): Top ranker ticker names (`u8 count + count * string`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchTopRankers677 {
    pub names: Vec<Vec<u8>>,
}

impl MatchTopRankers677 {
    pub const OPCODE: u32 = 677;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.names.len() > MAX_LIST_ROWS {
            return Err(bad_wire("677 names exceed bound"));
        }
        let mut out = Writer::default();
        out.u8(self.names.len() as u8)?;
        for name in &self.names {
            out.string(name)?;
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let names = input.list8(2, Reader::string)?;
        input.finish()?;
        Ok(Self { names })
    }
}

/// `S->C 678` (`0x2A6` @ `0x00D8A160`): CA Jjang player grade, ELO rating, and promotion modal flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaJjangPlayerGrade678 {
    pub slot_idx: u8,
    pub grade: u8,
    pub elo_rating: u32,
    pub wins_or_points: u32,
    pub tier_title: Vec<u8>,
    pub season_desc: Vec<u8>,
    pub show_promo_modal: bool,
}

impl CaJjangPlayerGrade678 {
    pub const OPCODE: u32 = 678;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.slot_idx)?;
        out.u8(self.grade)?;
        out.u32(self.elo_rating)?;
        out.u32(self.wins_or_points)?;
        out.string(&self.tier_title)?;
        out.string(&self.season_desc)?;
        out.u8(u8::from(self.show_promo_modal))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            slot_idx: input.u8()?,
            grade: input.u8()?,
            elo_rating: input.u32()?,
            wins_or_points: input.u32()?,
            tier_title: input.string()?,
            season_desc: input.string()?,
            show_promo_modal: input.bool()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 679` (`0x2A7` @ `0x00D8A350`): Matching mode availability flags (`4 * Width::U8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchModeAvailability679 {
    pub flags: [u8; 4],
}

impl MatchModeAvailability679 {
    pub const OPCODE: u32 = 679;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        for flag in self.flags {
            out.u8(flag)?;
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let flags = input.array(Reader::u8)?;
        input.finish()?;
        Ok(Self { flags })
    }
}

/// Inner queue rule config deserialized at `0x00521B70` inside `S->C 680` `CISmartStream18`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchQueueRuleCfg {
    pub match_type: u32,
    pub sub_mode: u32,
    pub team_size: u32,
    pub open_start: MatchSystemTime16,
    pub open_end: MatchSystemTime16,
    pub min_lv: u32,
    pub max_lv: u32,
    pub extra_cfg: u32,
}

impl Default for MatchQueueRuleCfg {
    fn default() -> Self {
        Self {
            match_type: 1,
            sub_mode: 0,
            team_size: 1,
            open_start: MatchSystemTime16::ymd_hms(2025, 1, 1, 0, 0, 0),
            open_end: MatchSystemTime16::ymd_hms(2030, 12, 31, 23, 59, 59),
            min_lv: 1,
            max_lv: 999,
            extra_cfg: 0,
        }
    }
}

impl MatchQueueRuleCfg {
    fn push_raw(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.match_type.to_le_bytes());
        out.extend_from_slice(&self.sub_mode.to_le_bytes());
        out.extend_from_slice(&self.team_size.to_le_bytes());
        self.open_start.push_raw(out);
        self.open_end.push_raw(out);
        out.extend_from_slice(&self.min_lv.to_le_bytes());
        out.extend_from_slice(&self.max_lv.to_le_bytes());
        out.extend_from_slice(&self.extra_cfg.to_le_bytes());
    }

    fn read_raw(input: &mut &[u8]) -> io::Result<Self> {
        Ok(Self {
            match_type: read_u32_raw(input)?,
            sub_mode: read_u32_raw(input)?,
            team_size: read_u32_raw(input)?,
            open_start: MatchSystemTime16::read_raw(input)?,
            open_end: MatchSystemTime16::read_raw(input)?,
            min_lv: read_u32_raw(input)?,
            max_lv: read_u32_raw(input)?,
            extra_cfg: read_u32_raw(input)?,
        })
    }
}

/// Active `UXMatching/Dig_Matching` wait dialog payload (`0x005222E0`).
/// `wait_state` (`0x005225B0`):
/// - `1`: idle / hidden
/// - `2`: actively searching spinner
/// - `3`: match found (`9s` accept countdown)
/// - `4`: penalty / failed notice
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchWaitingState680 {
    pub rule: MatchQueueRuleCfg,
    pub queue_id: u32,
    pub wait_state: u32,
    pub est_wait_secs: u32,
    pub elapsed_secs: u32,
    pub times: [MatchSystemTime16; 4],
    pub entries: Vec<(MatchSystemTime16, Vec<u8>)>,
}

/// `S->C 680` (`0x2A8` @ `0x0079E350 -> 0x00A08080`):
/// - `Closed`: `u8(0)` (`1 byte` -> immediately closes `UXMatching/Dig_Matching` @ `0x0079E270`).
/// - `Active(state)`: `u8(1)` + `CISmartStream18(0x005222E0)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchWaitingDlg680 {
    Closed,
    Active(Box<MatchWaitingState680>),
}

impl MatchWaitingDlg680 {
    pub const OPCODE: u32 = 680;
    pub const WAIT_IDLE: u32 = 1;
    pub const WAIT_SEARCHING: u32 = 2;
    pub const WAIT_FOUND_COUNTDOWN: u32 = 3;
    pub const WAIT_PENALTY: u32 = 4;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Closed => out.u8(0)?,
            Self::Active(state) => {
                if state.entries.len() > MAX_LIST_ROWS {
                    return Err(bad_wire("680 entries exceed bound"));
                }
                let mut inner = Vec::with_capacity(140 + state.entries.len() * 32);
                state.rule.push_raw(&mut inner);
                inner.extend_from_slice(&state.queue_id.to_le_bytes());
                inner.extend_from_slice(&state.wait_state.to_le_bytes());
                inner.extend_from_slice(&state.est_wait_secs.to_le_bytes());
                inner.extend_from_slice(&state.elapsed_secs.to_le_bytes());
                for st in &state.times {
                    st.push_raw(&mut inner);
                }
                inner.extend_from_slice(&(state.entries.len() as u32).to_le_bytes());
                for (joined_at, name) in &state.entries {
                    joined_at.push_raw(&mut inner);
                    push_str32(&mut inner, name)?;
                }
                let stream = encode_smart_stream_18_raw(&inner)?;
                out.u8(1)?;
                out.blob(&stream)?;
            }
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        if !input.bool()? {
            input.finish()?;
            return Ok(Self::Closed);
        }
        let stream = input.blob()?;
        input.finish()?;
        let inner = decode_smart_stream_18(&stream, MAX_SMART_STREAM_BYTES)?;
        let mut cur: &[u8] = &inner;
        let rule = MatchQueueRuleCfg::read_raw(&mut cur)?;
        let queue_id = read_u32_raw(&mut cur)?;
        let wait_state = read_u32_raw(&mut cur)?;
        let est_wait_secs = read_u32_raw(&mut cur)?;
        let elapsed_secs = read_u32_raw(&mut cur)?;
        let times = [
            MatchSystemTime16::read_raw(&mut cur)?,
            MatchSystemTime16::read_raw(&mut cur)?,
            MatchSystemTime16::read_raw(&mut cur)?,
            MatchSystemTime16::read_raw(&mut cur)?,
        ];
        let count = read_u32_raw(&mut cur)? as usize;
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("680 entry count exceeds bound"));
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let st = MatchSystemTime16::read_raw(&mut cur)?;
            let name = read_str32(&mut cur)?;
            entries.push((st, name));
        }
        if !cur.is_empty() {
            return Err(bad_wire("trailing bytes in 680 CISmartStream"));
        }
        Ok(Self::Active(Box::new(MatchWaitingState680 {
            rule,
            queue_id,
            wait_state,
            est_wait_secs,
            elapsed_secs,
            times,
            entries,
        })))
    }
}

/// `S->C 683` (`0x2AB` @ `0x00D8A3C0`): Matching notice string (empty suppresses modal).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchNotice683 {
    pub message: Vec<u8>,
}

impl MatchNotice683 {
    pub const OPCODE: u32 = 683;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.string(&self.message)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let message = input.string()?;
        input.finish()?;
        Ok(Self { message })
    }
}

/// `S->C 684` (`0x2AC` @ `0x00D6B3DD`): `0 bytes` (sets `[CMatchMgr + 0xB2C] = 1`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MatchReadyFlag684;

impl MatchReadyFlag684 {
    pub const OPCODE: u32 = 684;

    pub fn encode(self) -> Vec<u8> {
        Vec::new()
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        Reader::new(body)?.finish()?;
        Ok(Self)
    }
}

/// `S->C 685` (`0x2AD` @ `0x00D3B7A6 -> 0x00D439D0`): Binds `match_id` in `CMatchMgr`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchSessionBind685 {
    pub is_match_room: bool,
    pub match_state: u32,
    pub match_id: u64,
}

impl MatchSessionBind685 {
    pub const OPCODE: u32 = 685;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.is_match_room))?;
        out.u32(self.match_state)?;
        out.u64(self.match_id)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            is_match_room: input.bool()?,
            match_state: input.u32()?,
            match_id: input.u64()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// Mode row shared by `S->C 687` (`0x012425A0`) and `S->C 690` table 1 (`0x009F55D0`):
/// `8 * u32_le + str32 label + u32_le tail_word`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchModeDescRow {
    pub words: [u32; 8],
    pub label: Vec<u8>,
    pub tail_word: u32,
}

impl MatchModeDescRow {
    fn push_raw(&self, out: &mut Vec<u8>) -> io::Result<()> {
        for &w in &self.words {
            out.extend_from_slice(&w.to_le_bytes());
        }
        push_str32(out, &self.label)?;
        out.extend_from_slice(&self.tail_word.to_le_bytes());
        Ok(())
    }

    fn read_raw(input: &mut &[u8]) -> io::Result<Self> {
        let mut words = [0u32; 8];
        for w in &mut words {
            *w = read_u32_raw(input)?;
        }
        let label = read_str32(input)?;
        let tail_word = read_u32_raw(input)?;
        Ok(Self {
            words,
            label,
            tail_word,
        })
    }
}

/// `S->C 687` (`0x2AF` @ `0x00D6A54F -> 0x012425A0` + `0x00A18490` `CMatchNormalDetailView`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MatchNormalConfig687 {
    pub modes: Vec<MatchModeDescRow>,
}

impl MatchNormalConfig687 {
    pub const OPCODE: u32 = 687;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.modes.len() > MAX_LIST_ROWS {
            return Err(bad_wire("687 modes exceed bound"));
        }
        let mut inner = Vec::with_capacity(self.modes.len() * 48);
        for row in &self.modes {
            row.push_raw(&mut inner)?;
        }
        let stream = encode_smart_stream_18_raw(&inner)?;
        let mut out = Writer::default();
        out.u32(self.modes.len() as u32)?;
        out.blob(&stream)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let count = input.count32()?;
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("687 mode count out of range"));
        }
        let stream = input.blob()?;
        input.finish()?;
        let inner = decode_smart_stream_18(&stream, MAX_SMART_STREAM_BYTES)?;
        let mut cur: &[u8] = &inner;
        let mut modes = Vec::with_capacity(count);
        for _ in 0..count {
            modes.push(MatchModeDescRow::read_raw(&mut cur)?);
        }
        if !cur.is_empty() {
            return Err(bad_wire("trailing bytes in 687 CISmartStream"));
        }
        Ok(Self { modes })
    }
}

/// Zero-byte match-found accept triggers (`688` Normal, `691` CA Jjang, `723` Weekly Ladder)
/// and match-aborted notices (`689` Normal, `692` CA Jjang) handled at `0x00A20560`.
pub const OPCODE_NORMAL_MATCH_ACCEPT_688: u32 = 688;
pub const OPCODE_NORMAL_MATCH_FAILED_689: u32 = 689;
pub const OPCODE_CAJJANG_MATCH_ACCEPT_691: u32 = 691;
pub const OPCODE_CAJJANG_MATCH_FAILED_692: u32 = 692;
pub const OPCODE_WEEKLY_LADDER_MATCH_ACCEPT_723: u32 = 723;

pub fn encode_empty_match_signal() -> Vec<u8> {
    Vec::new()
}

pub fn decode_empty_match_signal(body: &[u8]) -> io::Result<()> {
    Reader::new(body)?.finish()
}

// ============================================================================
// S->C Replies — CA Jjang Detail, Reward Claim, and Ranking (`690, 693..702`)
// ============================================================================

/// Season banner row inside `S->C 690` table 4 (`4 * u32_le + str32 title + str32 desc`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaJjangBannerRow {
    pub words: [u32; 4],
    pub title: Vec<u8>,
    pub desc: Vec<u8>,
}

/// `S->C 690` (`0x2B2` @ `0x009F55D0` `CMatchCAJJangDetailView` season & reward configuration).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaJjangSeasonConfig690 {
    pub season_id: u32,
    pub modes: Vec<MatchModeDescRow>,
    pub grade_thresholds: Vec<[u32; 3]>,
    pub tier_rewards: Vec<[u32; 3]>,
    pub season_banners: Vec<CaJjangBannerRow>,
}

impl CaJjangSeasonConfig690 {
    pub const OPCODE: u32 = 690;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.modes.len() > MAX_LIST_ROWS
            || self.grade_thresholds.len() > MAX_LIST_ROWS
            || self.tier_rewards.len() > MAX_LIST_ROWS
            || self.season_banners.len() > MAX_LIST_ROWS
        {
            return Err(bad_wire("690 table exceeds bound"));
        }
        let mut s1 = Vec::with_capacity(self.modes.len() * 48);
        for m in &self.modes {
            m.push_raw(&mut s1)?;
        }
        let mut s2 = Vec::with_capacity(self.grade_thresholds.len() * 12);
        for row in &self.grade_thresholds {
            for &w in row {
                s2.extend_from_slice(&w.to_le_bytes());
            }
        }
        let mut s3 = Vec::with_capacity(self.tier_rewards.len() * 12);
        for row in &self.tier_rewards {
            for &w in row {
                s3.extend_from_slice(&w.to_le_bytes());
            }
        }
        let mut s4 = Vec::with_capacity(self.season_banners.len() * 48);
        for b in &self.season_banners {
            for &w in &b.words {
                s4.extend_from_slice(&w.to_le_bytes());
            }
            push_str32(&mut s4, &b.title)?;
            push_str32(&mut s4, &b.desc)?;
        }

        let mut out = Writer::default();
        out.u32(self.season_id)?;
        out.u32(self.modes.len() as u32)?;
        out.blob(&encode_smart_stream_18_raw(&s1)?)?;
        out.u32(self.grade_thresholds.len() as u32)?;
        out.blob(&encode_smart_stream_18_raw(&s2)?)?;
        out.u32(self.tier_rewards.len() as u32)?;
        out.blob(&encode_smart_stream_18_raw(&s3)?)?;
        out.u32(self.season_banners.len() as u32)?;
        out.blob(&encode_smart_stream_18_raw(&s4)?)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let season_id = input.u32()?;

        let c1 = input.count32()?;
        let b1 = decode_smart_stream_18(&input.blob()?, MAX_SMART_STREAM_BYTES)?;
        let c2 = input.count32()?;
        let b2 = decode_smart_stream_18(&input.blob()?, MAX_SMART_STREAM_BYTES)?;
        let c3 = input.count32()?;
        let b3 = decode_smart_stream_18(&input.blob()?, MAX_SMART_STREAM_BYTES)?;
        let c4 = input.count32()?;
        let b4 = decode_smart_stream_18(&input.blob()?, MAX_SMART_STREAM_BYTES)?;
        input.finish()?;

        if c1 > MAX_LIST_ROWS || c2 > MAX_LIST_ROWS || c3 > MAX_LIST_ROWS || c4 > MAX_LIST_ROWS {
            return Err(bad_wire("690 table count out of range"));
        }

        let mut r1: &[u8] = &b1;
        let mut modes = Vec::with_capacity(c1);
        for _ in 0..c1 {
            modes.push(MatchModeDescRow::read_raw(&mut r1)?);
        }
        if !r1.is_empty() {
            return Err(bad_wire("trailing bytes in 690 s1"));
        }

        let mut r2: &[u8] = &b2;
        let mut grade_thresholds = Vec::with_capacity(c2);
        for _ in 0..c2 {
            grade_thresholds.push([
                read_u32_raw(&mut r2)?,
                read_u32_raw(&mut r2)?,
                read_u32_raw(&mut r2)?,
            ]);
        }
        if !r2.is_empty() {
            return Err(bad_wire("trailing bytes in 690 s2"));
        }

        let mut r3: &[u8] = &b3;
        let mut tier_rewards = Vec::with_capacity(c3);
        for _ in 0..c3 {
            tier_rewards.push([
                read_u32_raw(&mut r3)?,
                read_u32_raw(&mut r3)?,
                read_u32_raw(&mut r3)?,
            ]);
        }
        if !r3.is_empty() {
            return Err(bad_wire("trailing bytes in 690 s3"));
        }

        let mut r4: &[u8] = &b4;
        let mut season_banners = Vec::with_capacity(c4);
        for _ in 0..c4 {
            let words = [
                read_u32_raw(&mut r4)?,
                read_u32_raw(&mut r4)?,
                read_u32_raw(&mut r4)?,
                read_u32_raw(&mut r4)?,
            ];
            let title = read_str32(&mut r4)?;
            let desc = read_str32(&mut r4)?;
            season_banners.push(CaJjangBannerRow { words, title, desc });
        }
        if !r4.is_empty() {
            return Err(bad_wire("trailing bytes in 690 s4"));
        }

        Ok(Self {
            season_id,
            modes,
            grade_thresholds,
            tier_rewards,
            season_banners,
        })
    }
}

/// Recent match row inside `S->C 694` (`str32 opponent_name, u32 outcome, i32 delta_elo`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaJjangHistoryRow {
    pub opponent_name: Vec<u8>,
    pub outcome: u32,
    pub delta_elo: i32,
}

/// `S->C 694` (`0x2B6` @ `0x009F5040`, also embedded in `S->C 693 tag 0x44E`):
/// Player CA Jjang profile + recent match history `CISmartStream18`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaJjangPlayerDetailStream694 {
    /// `[rank, elo, wins, losses, draws, streak, best_elo]`
    pub header_words: [u32; 7],
    pub grade_u16: u16,
    pub tier_u8: u8,
    pub updated_at: MatchTimestamp16,
    pub tail_words: [u32; 3],
    pub history: Vec<CaJjangHistoryRow>,
}

impl CaJjangPlayerDetailStream694 {
    pub const OPCODE: u32 = 694;

    pub fn encode_stream(&self) -> io::Result<Vec<u8>> {
        if self.history.len() > MAX_LIST_ROWS {
            return Err(bad_wire("694 history exceeds bound"));
        }
        let mut inner = Vec::with_capacity(64 + self.history.len() * 24);
        for &w in &self.header_words {
            inner.extend_from_slice(&w.to_le_bytes());
        }
        inner.extend_from_slice(&self.grade_u16.to_le_bytes());
        inner.push(self.tier_u8);
        self.updated_at.push_raw(&mut inner);
        for &w in &self.tail_words {
            inner.extend_from_slice(&w.to_le_bytes());
        }
        inner.extend_from_slice(&(self.history.len() as u16).to_le_bytes());
        for row in &self.history {
            push_str32(&mut inner, &row.opponent_name)?;
            inner.extend_from_slice(&row.outcome.to_le_bytes());
            inner.extend_from_slice(&row.delta_elo.to_le_bytes());
        }
        encode_smart_stream_18_raw(&inner)
    }

    pub fn decode_stream(stream: &[u8]) -> io::Result<Self> {
        let inner = decode_smart_stream_18(stream, MAX_SMART_STREAM_BYTES)?;
        let mut cur: &[u8] = &inner;
        let mut header_words = [0u32; 7];
        for w in &mut header_words {
            *w = read_u32_raw(&mut cur)?;
        }
        let grade_u16 = read_u16_raw(&mut cur)?;
        let tier_u8 = read_u8_raw(&mut cur)?;
        let updated_at = MatchTimestamp16::read_raw(&mut cur)?;
        let tail_words = [
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
        ];
        let count = usize::from(read_u16_raw(&mut cur)?);
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("694 history count out of range"));
        }
        let mut history = Vec::with_capacity(count);
        for _ in 0..count {
            let opponent_name = read_str32(&mut cur)?;
            let outcome = read_u32_raw(&mut cur)?;
            let delta_elo = read_i32_raw(&mut cur)?;
            history.push(CaJjangHistoryRow {
                opponent_name,
                outcome,
                delta_elo,
            });
        }
        if !cur.is_empty() {
            return Err(bad_wire("trailing bytes in 694 CISmartStream"));
        }
        Ok(Self {
            header_words,
            grade_u16,
            tier_u8,
            updated_at,
            tail_words,
            history,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.blob(&self.encode_stream()?)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let stream = input.blob()?;
        input.finish()?;
        Self::decode_stream(&stream)
    }
}

/// Leaderboard entry shared by `S->C 693 tag 0x44F` (`0x009FA270`) and
/// `S->C 725 subtype 0x451` (`0x004F6A90`): `string name, u32 rank, u32 rating_or_score, u32 wins`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankLeaderboardRow {
    pub name: Vec<u8>,
    pub rank: u32,
    pub rating_or_score: u32,
    pub wins: u32,
}

/// `S->C 693` (`0x2B5` @ `0x009F4F70` `CCAJJangRankDlg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaJjangRankReply693 {
    /// `tag = 0x44D` (`1101` @ `0x009FA420`): `u32 season_no, u32 total_players, u32 my_rank`.
    Summary1101 {
        season_no: u32,
        total_players: u32,
        my_rank: u32,
    },
    /// `tag = 0x44E` (`1102` @ `0x009FA4C0`): `u32 slot_or_idx + 694 CISmartStream18`.
    PlayerDetail1102 {
        slot_or_idx: u32,
        detail: CaJjangPlayerDetailStream694,
    },
    /// `tag = 0x44F` (`1103` @ `0x009FA270`): `u32 total, u32 page, u32 count, count * RankLeaderboardRow`.
    Leaderboard1103 {
        total: u32,
        page: u32,
        rows: Vec<RankLeaderboardRow>,
    },
    /// `tag = 0x450` (`1104`).
    Empty1104,
    /// `tag = 0x451` (`1105`).
    Empty1105,
}

impl CaJjangRankReply693 {
    pub const OPCODE: u32 = 693;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Summary1101 {
                season_no,
                total_players,
                my_rank,
            } => {
                out.u32(0x44D)?;
                out.u32(*season_no)?;
                out.u32(*total_players)?;
                out.u32(*my_rank)?;
            }
            Self::PlayerDetail1102 {
                slot_or_idx,
                detail,
            } => {
                out.u32(0x44E)?;
                out.u32(*slot_or_idx)?;
                out.blob(&detail.encode_stream()?)?;
            }
            Self::Leaderboard1103 { total, page, rows } => {
                if rows.len() > MAX_LIST_ROWS {
                    return Err(bad_wire("693 rows exceed bound"));
                }
                out.u32(0x44F)?;
                out.u32(*total)?;
                out.u32(*page)?;
                out.u32(rows.len() as u32)?;
                for row in rows {
                    out.string(&row.name)?;
                    out.u32(row.rank)?;
                    out.u32(row.rating_or_score)?;
                    out.u32(row.wins)?;
                }
            }
            Self::Empty1104 => out.u32(0x450)?,
            Self::Empty1105 => out.u32(0x451)?,
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let reply = match input.u32()? {
            0x44D => Self::Summary1101 {
                season_no: input.u32()?,
                total_players: input.u32()?,
                my_rank: input.u32()?,
            },
            0x44E => {
                let slot_or_idx = input.u32()?;
                let stream = input.blob()?;
                Self::PlayerDetail1102 {
                    slot_or_idx,
                    detail: CaJjangPlayerDetailStream694::decode_stream(&stream)?,
                }
            }
            0x44F => {
                let total = input.u32()?;
                let page = input.u32()?;
                let count = input.count32()?;
                if count > MAX_LIST_ROWS {
                    return Err(bad_wire("693 leaderboard count out of range"));
                }
                let rows = input.list(count, 14, |r| {
                    Ok(RankLeaderboardRow {
                        name: r.string()?,
                        rank: r.u32()?,
                        rating_or_score: r.u32()?,
                        wins: r.u32()?,
                    })
                })?;
                Self::Leaderboard1103 { total, page, rows }
            }
            0x450 => Self::Empty1104,
            0x451 => Self::Empty1105,
            _ => return Err(bad_wire("unsupported 693 tag")),
        };
        input.finish()?;
        Ok(reply)
    }
}

/// `S->C 695` (`0x2B7` @ `0x009F4E20`): CA Jjang season schedule window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaJjangSchedule695 {
    pub open: bool,
    pub start: MatchSystemTime16,
    pub end: MatchSystemTime16,
    pub active: bool,
}

impl CaJjangSchedule695 {
    pub const OPCODE: u32 = 695;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.open))?;
        self.start.write_packet(&mut out)?;
        self.end.write_packet(&mut out)?;
        out.u8(u8::from(self.active))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            open: input.bool()?,
            start: MatchSystemTime16::read_packet(&mut input)?,
            end: MatchSystemTime16::read_packet(&mut input)?,
            active: input.bool()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 696` (`0x2B8` @ `0x009F4F10`): CA Jjang availability flag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaJjangAvailable696 {
    pub available: bool,
}

impl CaJjangAvailable696 {
    pub const OPCODE: u32 = 696;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.available))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let available = input.bool()?;
        input.finish()?;
        Ok(Self { available })
    }
}

/// `S->C 697` (`0x2B9` @ `0x009EDC20`): CA Jjang tier reward claim result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaJjangRewardClaim697 {
    pub ok: bool,
    pub reward_id: u32,
}

impl CaJjangRewardClaim697 {
    pub const OPCODE: u32 = 697;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.ok))?;
        out.u32(self.reward_id)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            ok: input.bool()?,
            reward_id: input.u32()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 698` (`0x2BA` @ `0x009EFB30`): CA Jjang tier reward button enable state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaJjangRewardBtnState698 {
    pub reward_index: u32,
    pub enabled: bool,
}

impl CaJjangRewardBtnState698 {
    pub const OPCODE: u32 = 698;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.reward_index)?;
        out.u8(u8::from(self.enabled))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            reward_index: input.u32()?,
            enabled: input.bool()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 699` (`0x2BB` @ `0x00A234D0`): Matching pair arguments (`2 * Width::U32`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchPairArgs699 {
    pub arg1: u32,
    pub arg2: u32,
}

impl MatchPairArgs699 {
    pub const OPCODE: u32 = 699;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.arg1)?;
        out.u32(self.arg2)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            arg1: input.u32()?,
            arg2: input.u32()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 700` (`0x2BC` @ `0x00D83F30`): CA Jjang reward state acknowledgement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaJjangRewardAck700 {
    pub reset: bool,
    pub reward_id: u32,
    pub extra_flag: bool,
}

impl CaJjangRewardAck700 {
    pub const OPCODE: u32 = 700;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.reset))?;
        out.u32(self.reward_id)?;
        out.u8(u8::from(self.extra_flag))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            reset: input.bool()?,
            reward_id: input.u32()?,
            extra_flag: input.bool()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 701` (`0x2BD` @ `0x00D83ED0 -> 0x004C72C0`): CA Jjang player status & claimed reward IDs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaJjangStatus701 {
    pub active: bool,
    pub playable: bool,
    pub rating_or_tier: u32,
    pub claimed_ids: Vec<u32>,
    pub extra_flag: bool,
}

impl CaJjangStatus701 {
    pub const OPCODE: u32 = 701;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.claimed_ids.len() > MAX_LIST_ROWS {
            return Err(bad_wire("701 claimed_ids exceed bound"));
        }
        let mut out = Writer::default();
        out.u8(u8::from(self.active))?;
        out.u8(u8::from(self.playable))?;
        out.u32(self.rating_or_tier)?;
        out.u32(self.claimed_ids.len() as u32)?;
        for &id in &self.claimed_ids {
            out.u32(id)?;
        }
        out.u8(u8::from(self.extra_flag))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let active = input.bool()?;
        let playable = input.bool()?;
        let rating_or_tier = input.u32()?;
        let count = input.count32()?;
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("701 claimed_ids count out of range"));
        }
        let claimed_ids = input.list(count, 4, Reader::u32)?;
        let extra_flag = input.bool()?;
        input.finish()?;
        Ok(Self {
            active,
            playable,
            rating_or_tier,
            claimed_ids,
            extra_flag,
        })
    }
}

/// `S->C 702` (`0x2BE` @ `0x00D83F00 -> 0x004C73D0`): Populates `[CCAJJangMgr + 0xFC]`
/// claimable tier reward IDs (enabling `C->S 672 sub=6`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CaJjangClaimable702 {
    pub claimable_ids: Vec<u32>,
}

impl CaJjangClaimable702 {
    pub const OPCODE: u32 = 702;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.claimable_ids.len() > MAX_LIST_ROWS {
            return Err(bad_wire("702 claimable_ids exceed bound"));
        }
        let mut out = Writer::default();
        out.u32(self.claimable_ids.len() as u32)?;
        for &id in &self.claimable_ids {
            out.u32(id)?;
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let count = input.count32()?;
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("702 claimable_ids count out of range"));
        }
        let claimable_ids = input.list(count, 4, Reader::u32)?;
        input.finish()?;
        Ok(Self { claimable_ids })
    }
}

/// `S->C 715` (`0x2CB` @ `0x00D8AC90 / 0x00A23400`):
/// - `reason == 0`: silently resets `match_state = 0, match_id = -1` without popup.
/// - `reason == 3`: followed by `u32 penalty_secs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchCancelOrPenalty715 {
    pub reason: u32,
    pub penalty_secs: Option<u32>,
}

impl MatchCancelOrPenalty715 {
    pub const OPCODE: u32 = 715;

    pub const fn silent_reset() -> Self {
        Self {
            reason: 0,
            penalty_secs: None,
        }
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        if (self.reason == 3) != self.penalty_secs.is_some() {
            return Err(bad_wire("715 penalty_secs must be present iff reason == 3"));
        }
        let mut out = Writer::default();
        out.u32(self.reason)?;
        if let Some(secs) = self.penalty_secs {
            out.u32(secs)?;
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let reason = input.u32()?;
        let penalty_secs = if reason == 3 {
            Some(input.u32()?)
        } else {
            None
        };
        input.finish()?;
        Ok(Self {
            reason,
            penalty_secs,
        })
    }
}

/// `S->C 716` (`0x2CC` @ `0x00D8AED0 -> 0x012481D0`): `CMatchMgr::SetQueueFlag`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchQueueFlag716 {
    pub queue_flag: u32,
}

impl MatchQueueFlag716 {
    pub const OPCODE: u32 = 716;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.queue_flag)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let queue_flag = input.u32()?;
        input.finish()?;
        Ok(Self { queue_flag })
    }
}

/// `S->C 736` (`0x2E0` @ `0x01248570` `CMatchMgr::OnPacket`): `u8 mode_idx, u8(bool) enabled`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AutoMatchModeToggle736 {
    pub mode_idx: u8,
    pub enabled: bool,
}

impl AutoMatchModeToggle736 {
    pub const OPCODE: u32 = 736;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.mode_idx)?;
        out.u8(u8::from(self.enabled))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            mode_idx: input.u8()?,
            enabled: input.bool()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// Reward entry inside `S->C 744` (`3 * u32_le + str32 desc + SYSTEMTIME16`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRewardBoxEntry744 {
    pub item_id: u32,
    pub qty: u32,
    pub grade: u32,
    pub desc: Vec<u8>,
    pub expires_at: MatchSystemTime16,
}

/// `S->C 744` (`0x2E8` @ `0x00D787F0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchRewardBox744 {
    pub box_type: u8,
    pub box_id: u32,
    pub entries: Vec<MatchRewardBoxEntry744>,
}

impl MatchRewardBox744 {
    pub const OPCODE: u32 = 744;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.entries.len() > MAX_LIST_ROWS {
            return Err(bad_wire("744 entries exceed bound"));
        }
        let mut inner = Vec::with_capacity(self.entries.len() * 36);
        for entry in &self.entries {
            inner.extend_from_slice(&entry.item_id.to_le_bytes());
            inner.extend_from_slice(&entry.qty.to_le_bytes());
            inner.extend_from_slice(&entry.grade.to_le_bytes());
            push_str32(&mut inner, &entry.desc)?;
            entry.expires_at.push_raw(&mut inner);
        }
        let mut out = Writer::default();
        out.u8(self.box_type)?;
        out.u32(self.box_id)?;
        out.u32(self.entries.len() as u32)?;
        out.blob(&encode_smart_stream_18_raw(&inner)?)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let box_type = input.u8()?;
        let box_id = input.u32()?;
        let count = input.count32()?;
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("744 entry count out of range"));
        }
        let stream = input.blob()?;
        input.finish()?;
        let inner = decode_smart_stream_18(&stream, MAX_SMART_STREAM_BYTES)?;
        let mut cur: &[u8] = &inner;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            entries.push(MatchRewardBoxEntry744 {
                item_id: read_u32_raw(&mut cur)?,
                qty: read_u32_raw(&mut cur)?,
                grade: read_u32_raw(&mut cur)?,
                desc: read_str32(&mut cur)?,
                expires_at: MatchSystemTime16::read_raw(&mut cur)?,
            });
        }
        if !cur.is_empty() {
            return Err(bad_wire("trailing bytes in 744 CISmartStream"));
        }
        Ok(Self {
            box_type,
            box_id,
            entries,
        })
    }
}

/// `S->C 745` (`0x2E9` @ `0x00D78990 -> 0x00C70190`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchResult745 {
    Ok(u32),
    Err(u8),
}

impl MatchResult745 {
    pub const OPCODE: u32 = 745;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Ok(val) => {
                out.u8(1)?;
                out.u32(val)?;
            }
            Self::Err(code) => {
                out.u8(0)?;
                out.u8(code)?;
            }
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = if input.bool()? {
            Self::Ok(input.u32()?)
        } else {
            Self::Err(input.u8()?)
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 746` (`0x2EA` @ `0x00D6B5F5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchWord746 {
    pub value: u32,
}

impl MatchWord746 {
    pub const OPCODE: u32 = 746;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.value)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let value = input.u32()?;
        input.finish()?;
        Ok(Self { value })
    }
}

/// `S->C 747` (`0x2EB` @ `0x00D8AF60`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchFlag747 {
    pub enabled: bool,
}

impl MatchFlag747 {
    pub const OPCODE: u32 = 747;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.enabled))?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let enabled = input.bool()?;
        input.finish()?;
        Ok(Self { enabled })
    }
}

// ============================================================================
// S->C Replies — Weekly Ladder (`722, 724..728`, `OBJECT_PACKET_MODE = 200`)
// ============================================================================

/// `S->C 722` (`0x2D2`, `OBJECT_PACKET_MODE`, `subtype = 0` @ `0x004F7DC0`):
/// Weekly Ladder season header, reward text, and map-group identifier.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WeeklyLadderInfo722 {
    pub start: MatchSystemTime16,
    pub end: MatchSystemTime16,
    pub title: Vec<u8>,
    pub subtitle: Vec<u8>,
    pub reward_desc: Vec<u8>,
    pub season_id: u32,
    pub map_group_id: u32,
}

impl WeeklyLadderInfo722 {
    pub const OPCODE: u32 = 722;
    pub const SUBTYPE: u32 = 0;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        self.start.write_packet(&mut out)?;
        self.end.write_packet(&mut out)?;
        out.string(&self.title)?;
        out.string(&self.subtitle)?;
        out.string(&self.reward_desc)?;
        out.u32(self.season_id)?;
        out.u32(self.map_group_id)?;
        Ok(out.0)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != OBJECT_PACKET_MODE || subtype != Self::SUBTYPE {
            return Err(bad_wire("722 requires OBJECT_PACKET_MODE subtype 0"));
        }
        let mut input = Reader::new(body)?;
        let decoded = Self {
            start: MatchSystemTime16::read_packet(&mut input)?,
            end: MatchSystemTime16::read_packet(&mut input)?,
            title: input.string()?,
            subtitle: input.string()?,
            reward_desc: input.string()?,
            season_id: input.u32()?,
            map_group_id: input.u32()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 724` (`0x2D4`, `OBJECT_PACKET_MODE`, `subtype = 0` @ `0x004F81F0`):
/// Minimum level rejection (`WeeklyLadder_LimitLadderLv`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyLadderLimit724 {
    pub min_lv: u32,
    pub cur_lv: u32,
}

impl WeeklyLadderLimit724 {
    pub const OPCODE: u32 = 724;
    pub const SUBTYPE: u32 = 0;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.min_lv)?;
        out.u32(self.cur_lv)?;
        Ok(out.0)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != OBJECT_PACKET_MODE || subtype != Self::SUBTYPE {
            return Err(bad_wire("724 requires OBJECT_PACKET_MODE subtype 0"));
        }
        let mut input = Reader::new(body)?;
        let decoded = Self {
            min_lv: input.u32()?,
            cur_lv: input.u32()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// Player ladder record stats read at `0x004F6E60` (`6 * Width::U32 + MatchTimestamp16 + Width::U32`),
/// shared by `S->C 725 subtype 0x450` and `S->C 726 subtype 0x452`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyLadderRecordStats {
    /// `[rank, score, wins, losses, draws, streak]`
    pub words: [u32; 6],
    pub updated_at: MatchTimestamp16,
    pub extra: u32,
}

impl WeeklyLadderRecordStats {
    fn write(&self, out: &mut Writer) -> io::Result<()> {
        for &w in &self.words {
            out.u32(w)?;
        }
        self.updated_at.write_packet(out)?;
        out.u32(self.extra)
    }

    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        let words = input.array(Reader::u32)?;
        let updated_at = MatchTimestamp16::read_packet(input)?;
        let extra = input.u32()?;
        Ok(Self {
            words,
            updated_at,
            extra,
        })
    }
}

/// `S->C 725` (`0x2D5`, `OBJECT_PACKET_MODE` @ `CWeeklyLadderRankDlg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeeklyLadderRank725 {
    /// `subtype = 0x44F` (`1103` @ `0x004F6C80`).
    Summary1103 {
        season_no: u32,
        total_players: u32,
        my_rank: u32,
    },
    /// `subtype = 0x450` (`1104` @ `0x004F6E60`).
    MyStats1104(WeeklyLadderRecordStats),
    /// `subtype = 0x451` (`1105` @ `0x004F6A90`).
    Leaderboard1105 {
        total: u32,
        page: u32,
        rows: Vec<RankLeaderboardRow>,
    },
}

impl WeeklyLadderRank725 {
    pub const OPCODE: u32 = 725;

    pub const fn subtype(&self) -> u32 {
        match self {
            Self::Summary1103 { .. } => 0x44F,
            Self::MyStats1104(_) => 0x450,
            Self::Leaderboard1105 { .. } => 0x451,
        }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Summary1103 {
                season_no,
                total_players,
                my_rank,
            } => {
                out.u32(*season_no)?;
                out.u32(*total_players)?;
                out.u32(*my_rank)?;
            }
            Self::MyStats1104(stats) => stats.write(&mut out)?,
            Self::Leaderboard1105 { total, page, rows } => {
                if rows.len() > MAX_LIST_ROWS {
                    return Err(bad_wire("725 rows exceed bound"));
                }
                out.u32(*total)?;
                out.u32(*page)?;
                out.u32(rows.len() as u32)?;
                for row in rows {
                    out.string(&row.name)?;
                    out.u32(row.rank)?;
                    out.u32(row.rating_or_score)?;
                    out.u32(row.wins)?;
                }
            }
        }
        Ok(out.0)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != OBJECT_PACKET_MODE {
            return Err(bad_wire("725 requires OBJECT_PACKET_MODE"));
        }
        let mut input = Reader::new(body)?;
        let decoded = match subtype {
            0x44F => Self::Summary1103 {
                season_no: input.u32()?,
                total_players: input.u32()?,
                my_rank: input.u32()?,
            },
            0x450 => Self::MyStats1104(WeeklyLadderRecordStats::read(&mut input)?),
            0x451 => {
                let total = input.u32()?;
                let page = input.u32()?;
                let count = input.count32()?;
                if count > MAX_LIST_ROWS {
                    return Err(bad_wire("725 row count out of range"));
                }
                let rows = input.list(count, 14, |r| {
                    Ok(RankLeaderboardRow {
                        name: r.string()?,
                        rank: r.u32()?,
                        rating_or_score: r.u32()?,
                        wins: r.u32()?,
                    })
                })?;
                Self::Leaderboard1105 { total, page, rows }
            }
            _ => return Err(bad_wire("unsupported 725 subtype")),
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 726` (`0x2D6`, `OBJECT_PACKET_MODE` @ `CWeeklyLadderRankDlg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WeeklyLadderDetail726 {
    /// `subtype = 0x452` (`1106` @ `0x004F6E60`).
    TargetStats1106(WeeklyLadderRecordStats),
    /// `subtype = 0x453` (`1107` @ `0x004F6FC0`).
    Status1107 { status: u32 },
    /// `subtype = 0x454` (`1108` @ `0x004F7120`): `LadderMapGroup` official map pool.
    MapGroup1108 {
        group_name: Vec<u8>,
        map_ids: Vec<u32>,
    },
}

impl WeeklyLadderDetail726 {
    pub const OPCODE: u32 = 726;

    pub const fn subtype(&self) -> u32 {
        match self {
            Self::TargetStats1106(_) => 0x452,
            Self::Status1107 { .. } => 0x453,
            Self::MapGroup1108 { .. } => 0x454,
        }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::TargetStats1106(stats) => stats.write(&mut out)?,
            Self::Status1107 { status } => out.u32(*status)?,
            Self::MapGroup1108 {
                group_name,
                map_ids,
            } => {
                if map_ids.len() > MAX_LIST_ROWS {
                    return Err(bad_wire("726 map_ids exceed bound"));
                }
                out.string(group_name)?;
                out.u32(map_ids.len() as u32)?;
                for &id in map_ids {
                    out.u32(id)?;
                }
            }
        }
        Ok(out.0)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != OBJECT_PACKET_MODE {
            return Err(bad_wire("726 requires OBJECT_PACKET_MODE"));
        }
        let mut input = Reader::new(body)?;
        let decoded = match subtype {
            0x452 => Self::TargetStats1106(WeeklyLadderRecordStats::read(&mut input)?),
            0x453 => Self::Status1107 {
                status: input.u32()?,
            },
            0x454 => {
                let group_name = input.string()?;
                let count = input.count32()?;
                if count > MAX_LIST_ROWS {
                    return Err(bad_wire("726 map count out of range"));
                }
                let map_ids = input.list(count, 4, Reader::u32)?;
                Self::MapGroup1108 {
                    group_name,
                    map_ids,
                }
            }
            _ => return Err(bad_wire("unsupported 726 subtype")),
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 727` (`0x2D7`, `OBJECT_PACKET_MODE`, `subtype = 0` @ `0x004F8080`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyLadderSchedule727 {
    pub open: bool,
    pub next_open: MatchSystemTime16,
}

impl WeeklyLadderSchedule727 {
    pub const OPCODE: u32 = 727;
    pub const SUBTYPE: u32 = 0;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.open))?;
        self.next_open.write_packet(&mut out)?;
        Ok(out.0)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != OBJECT_PACKET_MODE || subtype != Self::SUBTYPE {
            return Err(bad_wire("727 requires OBJECT_PACKET_MODE subtype 0"));
        }
        let mut input = Reader::new(body)?;
        let decoded = Self {
            open: input.bool()?,
            next_open: MatchSystemTime16::read_packet(&mut input)?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 728` (`0x2D8`, `OBJECT_PACKET_MODE`, `subtype = 0` @ `0x004F7FC0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeeklyLadderAvailable728 {
    pub available: bool,
}

impl WeeklyLadderAvailable728 {
    pub const OPCODE: u32 = 728;
    pub const SUBTYPE: u32 = 0;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.available))?;
        Ok(out.0)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != OBJECT_PACKET_MODE || subtype != Self::SUBTYPE {
            return Err(bad_wire("728 requires OBJECT_PACKET_MODE subtype 0"));
        }
        let mut input = Reader::new(body)?;
        let available = input.bool()?;
        input.finish()?;
        Ok(Self { available })
    }
}

// ============================================================================
// S->C Replies — Elimination Bracket Tournament (`527, 706, 707`)
// ============================================================================

/// Contender profile serialized inside `S->C 527` (`0x00D30BF0 -> 0x00AE6330` `CISmartStream18`).
/// Matches active `CA.exe 00967` gates (`0x7036F0() == 1`, `0x48D8D0() == 1`, `0x7A0130() == 0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TournamentUserSimpleProfile {
    pub nickname: Vec<u8>,
    pub char_id: u8,
    pub flag_a: u8,
    pub exp: u32,
    pub flag_b: u8,
    pub ladder_pts: u32,
    pub level: u16,
    pub avatar_code: u32,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub grade_flag: u8,
    pub guild_mark: u32,
    pub guild_name: Vec<u8>,
    pub deco: [u16; 4],
    pub deco_signed: i16,
    pub extras: [u32; 6],
    pub tail_flag_1: u8,
    pub ca_jjang_stats: [u32; 5],
    pub intro: Vec<u8>,
    pub tail_flag_2: u8,
}

impl TournamentUserSimpleProfile {
    pub fn simple(nickname: Vec<u8>, level: u16, elo: u32, grade: u8, wins: u32) -> Self {
        Self {
            nickname,
            char_id: 0,
            flag_a: 0,
            exp: u32::from(level) * 100,
            flag_b: 0,
            ladder_pts: elo,
            level,
            avatar_code: 0,
            wins,
            losses: 0,
            draws: 0,
            grade_flag: grade,
            guild_mark: 0,
            guild_name: Vec::new(),
            deco: [0; 4],
            deco_signed: 0,
            extras: [0; 6],
            tail_flag_1: 0,
            ca_jjang_stats: [u32::from(grade), elo, wins, 0, 1],
            intro: Vec::new(),
            tail_flag_2: 0,
        }
    }

    pub fn encode_stream(&self) -> io::Result<Vec<u8>> {
        let mut inner = Vec::with_capacity(
            104 + self.nickname.len() + self.guild_name.len() + self.intro.len(),
        );
        push_str32(&mut inner, &self.nickname)?;
        inner.push(self.char_id);
        inner.push(self.flag_a);
        inner.extend_from_slice(&self.exp.to_le_bytes());
        inner.push(self.flag_b);
        inner.extend_from_slice(&self.ladder_pts.to_le_bytes());
        inner.extend_from_slice(&self.level.to_le_bytes());
        inner.extend_from_slice(&self.avatar_code.to_le_bytes());
        inner.extend_from_slice(&self.wins.to_le_bytes());
        inner.extend_from_slice(&self.losses.to_le_bytes());
        inner.extend_from_slice(&self.draws.to_le_bytes());
        inner.push(self.grade_flag);
        inner.extend_from_slice(&self.guild_mark.to_le_bytes());
        push_str32(&mut inner, &self.guild_name)?;
        for &d in &self.deco {
            inner.extend_from_slice(&d.to_le_bytes());
        }
        inner.extend_from_slice(&self.deco_signed.to_le_bytes());
        for &e in &self.extras {
            inner.extend_from_slice(&e.to_le_bytes());
        }
        inner.push(self.tail_flag_1);
        for &s in &self.ca_jjang_stats {
            inner.extend_from_slice(&s.to_le_bytes());
        }
        push_str32(&mut inner, &self.intro)?;
        inner.push(self.tail_flag_2);
        encode_smart_stream_18_raw(&inner)
    }

    pub fn decode_stream(stream: &[u8]) -> io::Result<Self> {
        let inner = decode_smart_stream_18(stream, MAX_SMART_STREAM_BYTES)?;
        let mut cur: &[u8] = &inner;
        let nickname = read_str32(&mut cur)?;
        let char_id = read_u8_raw(&mut cur)?;
        let flag_a = read_u8_raw(&mut cur)?;
        let exp = read_u32_raw(&mut cur)?;
        let flag_b = read_u8_raw(&mut cur)?;
        let ladder_pts = read_u32_raw(&mut cur)?;
        let level = read_u16_raw(&mut cur)?;
        let avatar_code = read_u32_raw(&mut cur)?;
        let wins = read_u32_raw(&mut cur)?;
        let losses = read_u32_raw(&mut cur)?;
        let draws = read_u32_raw(&mut cur)?;
        let grade_flag = read_u8_raw(&mut cur)?;
        let guild_mark = read_u32_raw(&mut cur)?;
        let guild_name = read_str32(&mut cur)?;
        let deco = [
            read_u16_raw(&mut cur)?,
            read_u16_raw(&mut cur)?,
            read_u16_raw(&mut cur)?,
            read_u16_raw(&mut cur)?,
        ];
        let deco_signed = read_i16_raw(&mut cur)?;
        let extras = [
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
        ];
        let tail_flag_1 = read_u8_raw(&mut cur)?;
        let ca_jjang_stats = [
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
            read_u32_raw(&mut cur)?,
        ];
        let intro = read_str32(&mut cur)?;
        let tail_flag_2 = read_u8_raw(&mut cur)?;
        if !cur.is_empty() {
            return Err(bad_wire("trailing bytes in 527 profile CISmartStream"));
        }
        Ok(Self {
            nickname,
            char_id,
            flag_a,
            exp,
            flag_b,
            ladder_pts,
            level,
            avatar_code,
            wins,
            losses,
            draws,
            grade_flag,
            guild_mark,
            guild_name,
            deco,
            deco_signed,
            extras,
            tail_flag_1,
            ca_jjang_stats,
            intro,
            tail_flag_2,
        })
    }
}

/// Bracket slot entry inside `S->C 527`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TournamentElimEntry527 {
    pub profile: TournamentUserSimpleProfile,
    pub seed_slot: u32,
    pub match_state_or_wins: u32,
}

/// `S->C 527` (`0x20F` @ `0x00D774A0` -> `CSpecialTournamentMatchTableElim @ 0x00C38140`).
/// Wire header order verified at `0x00D774D0..0x00D7751E`:
/// `u8 table_type (0 = Elim), u8 round_stage, u8 tournament_state, u32 entry_count, u16 tournament_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TournamentMatchTable527 {
    pub table_type: u8,
    pub round_stage: u8,
    pub tournament_state: u8,
    pub tournament_id: u16,
    pub entries: Vec<TournamentElimEntry527>,
}

impl TournamentMatchTable527 {
    pub const OPCODE: u32 = 527;
    pub const TABLE_TYPE_ELIM: u8 = 0;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.entries.len() > MAX_LIST_ROWS {
            return Err(bad_wire("527 entries exceed bound"));
        }
        let mut out = Writer::default();
        out.u8(self.table_type)?;
        out.u8(self.round_stage)?;
        out.u8(self.tournament_state)?;
        out.u32(self.entries.len() as u32)?;
        out.u16(self.tournament_id)?;
        for entry in &self.entries {
            out.blob(&entry.profile.encode_stream()?)?;
            out.u32(entry.seed_slot)?;
            out.u32(entry.match_state_or_wins)?;
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let table_type = input.u8()?;
        let round_stage = input.u8()?;
        let tournament_state = input.u8()?;
        let count = input.count32()?;
        if count > MAX_LIST_ROWS {
            return Err(bad_wire("527 entry count out of range"));
        }
        let tournament_id = input.u16()?;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let stream = input.blob()?;
            let profile = TournamentUserSimpleProfile::decode_stream(&stream)?;
            let seed_slot = input.u32()?;
            let match_state_or_wins = input.u32()?;
            entries.push(TournamentElimEntry527 {
                profile,
                seed_slot,
                match_state_or_wins,
            });
        }
        input.finish()?;
        Ok(Self {
            table_type,
            round_stage,
            tournament_state,
            tournament_id,
            entries,
        })
    }
}

/// `S->C 706` (`0x2C2` @ `0x00D83D80 -> 0x01247FD0` + `0x0071DD50`):
/// Tournament schedule & HUD banner (`u64 start_unix, u64 end_unix, u8 state_flag`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TournamentSchedule706 {
    pub start_unix: u64,
    pub end_unix: u64,
    pub state_flag: u8,
}

impl TournamentSchedule706 {
    pub const OPCODE: u32 = 706;

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u64(self.start_unix)?;
        out.u64(self.end_unix)?;
        out.u8(self.state_flag)?;
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let decoded = Self {
            start_unix: input.u64()?,
            end_unix: input.u64()?,
            state_flag: input.u8()?,
        };
        input.finish()?;
        Ok(decoded)
    }
}

/// `S->C 707` (`0x2C3` @ `0x00D83DB0`): Tournament champion announcement (`u32 count + count * string`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TournamentChampions707 {
    pub champion_names: Vec<Vec<u8>>,
}

impl TournamentChampions707 {
    pub const OPCODE: u32 = 707;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.champion_names.len() > MAX_LIST_ROWS {
            return Err(bad_wire("707 champion_names exceed bound"));
        }
        let mut out = Writer::default();
        out.u32(self.champion_names.len() as u32)?;
        for name in &self.champion_names {
            out.string(name)?;
        }
        Ok(out.0)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let champion_names = input.list32(2, Reader::string)?;
        input.finish()?;
        Ok(Self { champion_names })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn c2s_671_672_673_674_675_695_736_roundtrip_strictly() {
        assert_eq!(
            AutoMatchBootstrapReq736::decode(&AutoMatchBootstrapReq736.encode()).unwrap(),
            AutoMatchBootstrapReq736
        );
        assert!(AutoMatchBootstrapReq736::decode(&[0x5a]).is_err());

        for req in [
            NormalMatchReq671::Start {
                mode_kind: 1,
                sub_mode: 2,
                local_sns: vec![1001, 1002],
            },
            NormalMatchReq671::Cancel,
            NormalMatchReq671::Accept { match_id: 99_887 },
            NormalMatchReq671::QueryDetail,
        ] {
            let encoded = req.encode().unwrap();
            assert_eq!(NormalMatchReq671::decode(&encoded).unwrap(), req);
            let mut trailing = encoded;
            trailing.push(0x5a);
            assert!(NormalMatchReq671::decode(&trailing).is_err());
        }

        for req in [
            CaJjangMatchReq672::Start {
                local_sns: vec![77],
                banned_maps: None,
            },
            CaJjangMatchReq672::Start {
                local_sns: vec![77],
                banned_maps: Some(vec![101, 102]),
            },
            CaJjangMatchReq672::Cancel,
            CaJjangMatchReq672::Accept { match_id: 42 },
            CaJjangMatchReq672::QueryDetail,
            CaJjangMatchReq672::ClaimReward { reward_index: 3 },
        ] {
            let encoded = req.encode().unwrap();
            assert_eq!(CaJjangMatchReq672::decode(&encoded).unwrap(), req);
        }

        for req in [
            CaJjangRankReq673::ListPage { page_or_tab: 0 },
            CaJjangRankReq673::SearchPlayer {
                sub: 1001,
                target_name: b"DaoPro".to_vec(),
            },
            CaJjangRankReq673::SearchPlayer {
                sub: 1002,
                target_name: b"Bazzi".to_vec(),
            },
        ] {
            let encoded = req.encode().unwrap();
            assert_eq!(CaJjangRankReq673::decode(&encoded).unwrap(), req);
        }

        for req in [
            WeeklyLadderMatchReq674::Start {
                local_sns: vec![11],
            },
            WeeklyLadderMatchReq674::Cancel {
                via_header_subtype: true,
            },
            WeeklyLadderMatchReq674::Cancel {
                via_header_subtype: false,
            },
            WeeklyLadderMatchReq674::Accept { match_id: 5555 },
        ] {
            let (mode, sub, body) = req.encode_parts().unwrap();
            assert_eq!(
                WeeklyLadderMatchReq674::decode(mode, sub, &body).unwrap(),
                req
            );
        }

        for req in [
            WeeklyLadderRankReq675::ListPage { page_or_group: 1 },
            WeeklyLadderRankReq675::SearchPlayer {
                subtype: 1001,
                target_name: b"Marid".to_vec(),
            },
        ] {
            let (mode, sub, body) = req.encode_object().unwrap();
            assert_eq!(mode, OBJECT_PACKET_MODE);
            assert_eq!(
                WeeklyLadderRankReq675::decode(mode, sub, &body).unwrap(),
                req
            );
        }

        for id in [TournamentElimReq695::GLOBAL_OPEN_ID, 0, 7] {
            let req = TournamentElimReq695 { tournament_id: id };
            let encoded = req.encode().unwrap();
            assert_eq!(encoded.len(), 2);
            assert_eq!(TournamentElimReq695::decode(&encoded).unwrap(), req);
        }
    }

    #[test]
    fn s2c_matching_cajjang_weekly_ladder_and_tournament_527_roundtrip() {
        let closed = MatchWaitingDlg680::Closed;
        let closed_bytes = closed.encode().unwrap();
        assert_eq!(closed_bytes.len(), 1);
        assert_eq!(MatchWaitingDlg680::decode(&closed_bytes).unwrap(), closed);

        let st = MatchSystemTime16::ymd_hms(2026, 12, 7, 23, 0, 0);
        let active = MatchWaitingDlg680::Active(Box::new(MatchWaitingState680 {
            rule: MatchQueueRuleCfg::default(),
            queue_id: 1,
            wait_state: MatchWaitingDlg680::WAIT_SEARCHING,
            est_wait_secs: 5,
            elapsed_secs: 1,
            times: [st; 4],
            entries: vec![(st, b"PlayerOne".to_vec())],
        }));
        assert_eq!(
            MatchWaitingDlg680::decode(&active.encode().unwrap()).unwrap(),
            active
        );

        let bind = MatchSessionBind685 {
            is_match_room: true,
            match_state: 2,
            match_id: 0x0102_0304_0506_0708,
        };
        let bind_bytes = bind.encode().unwrap();
        assert_eq!(bind_bytes.len(), 13);
        assert_eq!(MatchSessionBind685::decode(&bind_bytes).unwrap(), bind);

        let cfg687 = MatchNormalConfig687 {
            modes: vec![MatchModeDescRow {
                words: [1, 0, 1, 1, 8, 0, 0, 1],
                label: b"QuickMatch".to_vec(),
                tail_word: 0,
            }],
        };
        assert_eq!(
            MatchNormalConfig687::decode(&cfg687.encode().unwrap()).unwrap(),
            cfg687
        );

        let cfg690 = CaJjangSeasonConfig690 {
            season_id: 1,
            modes: cfg687.modes.clone(),
            grade_thresholds: vec![[1, 0, 1049], [2, 1050, 1199]],
            tier_rewards: vec![[1, 151350, 1000], [2, 151350, 2000]],
            season_banners: vec![CaJjangBannerRow {
                words: [1, 0, 0, 0],
                title: b"CA Jjang Season 1".to_vec(),
                desc: b"Ranked 1v1".to_vec(),
            }],
        };
        assert_eq!(
            CaJjangSeasonConfig690::decode(&cfg690.encode().unwrap()).unwrap(),
            cfg690
        );

        let detail694 = CaJjangPlayerDetailStream694 {
            header_words: [1, 1320, 12, 4, 0, 3, 1350],
            grade_u16: 3,
            tier_u8: 3,
            updated_at: MatchTimestamp16::ymd_hms(2026, 12, 7, 23, 30, 0),
            tail_words: [1, 0, 0],
            history: vec![CaJjangHistoryRow {
                opponent_name: b"Bot_Dao".to_vec(),
                outcome: 1,
                delta_elo: 16,
            }],
        };
        assert_eq!(
            CaJjangPlayerDetailStream694::decode(&detail694.encode().unwrap()).unwrap(),
            detail694
        );

        for r693 in [
            CaJjangRankReply693::Summary1101 {
                season_no: 1,
                total_players: 8,
                my_rank: 1,
            },
            CaJjangRankReply693::PlayerDetail1102 {
                slot_or_idx: 0,
                detail: detail694,
            },
            CaJjangRankReply693::Leaderboard1103 {
                total: 1,
                page: 0,
                rows: vec![RankLeaderboardRow {
                    name: b"PlayerOne".to_vec(),
                    rank: 1,
                    rating_or_score: 1320,
                    wins: 12,
                }],
            },
        ] {
            assert_eq!(
                CaJjangRankReply693::decode(&r693.encode().unwrap()).unwrap(),
                r693
            );
        }

        // Weekly Ladder object-mode packets (`mode = 200`).
        let info722 = WeeklyLadderInfo722 {
            start: st,
            end: st,
            title: b"Weekly Ladder".to_vec(),
            subtitle: b"Top 100".to_vec(),
            reward_desc: b"Lucci Cup".to_vec(),
            season_id: 1,
            map_group_id: 1,
        };
        assert_eq!(
            WeeklyLadderInfo722::decode(
                OBJECT_PACKET_MODE,
                WeeklyLadderInfo722::SUBTYPE,
                &info722.encode().unwrap()
            )
            .unwrap(),
            info722
        );

        let stats = WeeklyLadderRecordStats {
            words: [1, 1450, 9, 2, 0, 4],
            updated_at: MatchTimestamp16 {
                year: 2026,
                month: 12,
                day: 7,
                hour: 23,
                minute: 35,
                second: 12,
                fraction_ns: 123_456_789,
            },
            extra: 0,
        };
        let r725 = WeeklyLadderRank725::MyStats1104(stats);
        assert_eq!(
            WeeklyLadderRank725::decode(
                OBJECT_PACKET_MODE,
                r725.subtype(),
                &r725.encode().unwrap()
            )
            .unwrap(),
            r725
        );
        let r726 = WeeklyLadderDetail726::MapGroup1108 {
            group_name: b"LadderMapGroup".to_vec(),
            map_ids: vec![8, 107, 207, 310, 412, 514],
        };
        assert_eq!(
            WeeklyLadderDetail726::decode(
                OBJECT_PACKET_MODE,
                r726.subtype(),
                &r726.encode().unwrap()
            )
            .unwrap(),
            r726
        );

        // Elimination bracket `S->C 527`, `706`, `707`.
        let table527 = TournamentMatchTable527 {
            table_type: TournamentMatchTable527::TABLE_TYPE_ELIM,
            round_stage: 1,
            tournament_state: 1,
            tournament_id: 1,
            entries: (0..8)
                .map(|slot| TournamentElimEntry527 {
                    profile: TournamentUserSimpleProfile::simple(
                        format!("Seed{}", slot + 1).into_bytes(),
                        25,
                        1200 + slot * 25,
                        3,
                        5 + slot,
                    ),
                    seed_slot: slot,
                    match_state_or_wins: u32::from(slot % 2 == 0),
                })
                .collect(),
        };
        assert_eq!(
            TournamentMatchTable527::decode(&table527.encode().unwrap()).unwrap(),
            table527
        );

        let s706 = TournamentSchedule706 {
            start_unix: 1_765_000_000,
            end_unix: 1_795_000_000,
            state_flag: 1,
        };
        let b706 = s706.encode().unwrap();
        assert_eq!(b706.len(), 17);
        assert_eq!(TournamentSchedule706::decode(&b706).unwrap(), s706);

        let c707 = TournamentChampions707 {
            champion_names: vec![b"Seed1".to_vec()],
        };
        assert_eq!(
            TournamentChampions707::decode(&c707.encode().unwrap()).unwrap(),
            c707
        );
    }
}
