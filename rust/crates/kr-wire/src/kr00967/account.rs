//! Zero-profile account projection from retained KR templates. This module
//! builds bytes; backend ownership and native admission are service concerns.
use super::{PlayerTemplate, decode_bytes, encode_bytes, put, uint};
use crate::Width;
use std::io;

pub struct AccountTemplate {
    auth_prefix: Vec<u8>,
    auth_tail: Vec<u8>,
    player: PlayerTemplate,
}
pub struct AccountPackets {
    pub auth: Vec<u8>,
    pub own291: Vec<u8>,
    pub player106: Vec<u8>,
}
impl AccountTemplate {
    /// Source templates stay on the independently measured name5/name7 branch.
    /// Only identity/name/echo are projected; every other auth byte is retained.
    pub fn parse(auth: &[u8], own: &[u8], player: &[u8]) -> io::Result<Self> {
        if !matches!(auth.len(), 135 | 137) || uint(&auth[..1], Width::U8)? != 0 {
            return Err(io::Error::other("unsupported account auth template"));
        }
        let n = uint(&auth[29..31], Width::U16)? as usize;
        if !matches!(n, 5 | 7) || auth.len() != 130 + n {
            return Err(io::Error::other("auth template name branch"));
        }
        let name = decode_bytes(&auth[31..31 + n])?;
        super::player::account_name(&name)?;
        let identity = uint(&auth[25..29], Width::U32)? as u32;
        if identity == 0
            || uint(
                player
                    .get(1..5)
                    .ok_or_else(|| io::Error::other("short player template"))?,
                Width::U32,
            )? != u64::from(identity)
        {
            return Err(io::Error::other("account template identity mismatch"));
        }
        let template = PlayerTemplate::parse(player)?;
        if template.project(identity, &name)? != player || own291(&name)? != own {
            return Err(io::Error::other(
                "account templates disagree or nonzero profile branch",
            ));
        }
        Ok(Self {
            auth_prefix: auth[..25].to_vec(),
            auth_tail: auth[31 + n..].to_vec(),
            player: template,
        })
    }
    pub fn project(&self, identity: u32, name: &[u8], echo: u32) -> io::Result<AccountPackets> {
        super::player::account_name(name)?;
        if identity == 0 {
            return Err(io::Error::other("zero account wire identity"));
        }
        let mut auth = self.auth_prefix.clone();
        auth.extend(put(u64::from(identity), Width::U32)?);
        auth.extend(put(name.len() as u64, Width::U16)?);
        auth.extend(encode_bytes(name)?);
        auth.extend(&self.auth_tail);
        let offset = 86 + name.len();
        auth[offset..offset + 4].copy_from_slice(&put(u64::from(echo), Width::U32)?);
        Ok(AccountPackets {
            auth,
            own291: own291(name)?,
            player106: self.player.project_account(identity, name)?,
        })
    }

    /// Project only the login reply for one or two local accounts.
    /// The two-player layout was consumed by the declared KR compatibility
    /// copy in r55: common13-byte prefix, per-player record, common19-byte tail.
    /// This does not authorize accounts or define multi-player291/channel data.
    pub fn project_local_auth(&self, players: &[(u32, &[u8], u32)]) -> io::Result<Vec<u8>> {
        self.project_local_auth_with_identity_strings(players, |_| None)
    }

    /// Reuse the measured optional local string within each individual profile
    /// row before combining the roster. The echo and tail move with the row.
    pub fn project_local_auth_with_identity_strings<'a>(
        &self,
        players: &[(u32, &[u8], u32)],
        identity_string: impl Fn(usize) -> Option<&'a [u8]>,
    ) -> io::Result<Vec<u8>> {
        self.project_local_auth_with_identities_and_nexon_sn(players, identity_string, |_| None)
    }

    /// Project local login reply rows with optional identity strings and optional
    /// non-zero `u64 nexon_sn` (`0x10FDA89 -> CUserMgr::SetNexonSN`, which undims
    /// `YÊU THÍCH`, `MÁY TÍNH`, and CustomMap voting when `> 0`).
    pub fn project_local_auth_with_identities_and_nexon_sn<'a>(
        &self,
        players: &[(u32, &[u8], u32)],
        identity_string: impl Fn(usize) -> Option<&'a [u8]>,
        nexon_sn: impl Fn(usize) -> Option<u64>,
    ) -> io::Result<Vec<u8>> {
        self.project_local_auth_with_full_game(players, identity_string, nexon_sn, |_| None)
    }

    /// Project local login reply rows with optional identity strings, `nexon_sn`, and
    /// full-game level/guild state (`0x10FDCFC` level + `0x10FDED4..0x10FE05A` guild fields).
    pub fn project_local_auth_with_full_game<'a>(
        &self,
        players: &[(u32, &[u8], u32)],
        identity_string: impl Fn(usize) -> Option<&'a [u8]>,
        nexon_sn: impl Fn(usize) -> Option<u64>,
        full_game: impl Fn(usize) -> Option<AuthFullGameProjection<'a>>,
    ) -> io::Result<Vec<u8>> {
        if !(1..=2).contains(&players.len()) {
            return Err(io::Error::other("unsupported local account count"));
        }
        let mut rows = Vec::with_capacity(players.len());
        for (index, &(identity, name, echo)) in players.iter().enumerate() {
            if players[..index].iter().any(|p| p.0 == identity) {
                return Err(io::Error::other("duplicate local account identity"));
            }
            let auth = self.project(identity, name, echo)?.auth;
            let mut row = match identity_string(index) {
                Some(tag) => with_identity_string(&auth, name.len(), tag)?,
                None => auth,
            };
            if let Some(sn) = nexon_sn(index) {
                row = with_nexon_sn(&row, name.len(), sn)?;
            }
            if let Some(proj) = full_game(index) {
                row = with_full_game_auth_projection(&row, name.len(), proj)?;
            }
            rows.push(row);
        }
        let first = &rows[0];
        let mut auth = first[..13].to_vec();
        auth[4..5].copy_from_slice(&put(players.len() as u64, Width::U8)?);
        let tail = &first[first.len() - 19..];
        for row in &rows {
            if row[..13] != first[..13] || row[row.len() - 19..] != *tail {
                return Err(io::Error::other("inconsistent local account auth profile"));
            }
            auth.extend_from_slice(&row[13..row.len() - 19]);
        }
        auth.extend_from_slice(tail);
        Ok(auth)
    }
}
/// Diagnostic test accounts only: fill the empty per-player identity string that
/// follows the name and one u8 in the auth reply (client 0x10FD540 stores it at
/// CSelfInfo+0x21C; an empty value blocks room-title editing). Only the string
/// value changes; field order and encoding stay as measured.
pub fn with_identity_string(auth: &[u8], name_len: usize, id: &[u8]) -> io::Result<Vec<u8>> {
    let at = 31 + name_len + 1;
    if id.is_empty()
        || id.len() > 40
        || !id.iter().all(|b| b.is_ascii_graphic())
        || auth.len() < at + 2
        || uint(&auth[at..at + 2], Width::U16)? != 0
    {
        return Err(io::Error::other("unsupported identity string patch"));
    }
    let mut out = auth[..at].to_vec();
    out.extend(put(id.len() as u64, Width::U16)?);
    out.extend(encode_bytes(id)?);
    out.extend(&auth[at + 2..]);
    Ok(out)
}

/// Project a non-zero `u64 nexon_sn` into a single-player `S->C 4` auth packet
/// (`0x10FDA89`: right after `name`, `u8`, `str id_str`, `str s2`, `u8`).
pub fn with_nexon_sn(auth: &[u8], name_len: usize, nexon_sn: u64) -> io::Result<Vec<u8>> {
    if nexon_sn == 0 {
        return Err(io::Error::other("zero nexon_sn is not allowed"));
    }
    let id_at = 31usize
        .checked_add(name_len)
        .and_then(|v| v.checked_add(1))
        .ok_or_else(|| io::Error::other("auth nexon_sn offset overflow"))?;
    let id_len = uint(
        auth.get(id_at..id_at + 2)
            .ok_or_else(|| io::Error::other("short auth id_str length"))?,
        Width::U16,
    )? as usize;
    let s2_at = id_at
        .checked_add(2 + id_len)
        .ok_or_else(|| io::Error::other("auth s2 offset overflow"))?;
    let s2_len = uint(
        auth.get(s2_at..s2_at + 2)
            .ok_or_else(|| io::Error::other("short auth s2 length"))?,
        Width::U16,
    )? as usize;
    let sn_at = s2_at
        .checked_add(2 + s2_len + 1)
        .ok_or_else(|| io::Error::other("auth nexon_sn offset overflow"))?;
    if auth.len() < sn_at + 8 {
        return Err(io::Error::other("short auth nexon_sn field"));
    }
    let mut out = auth.to_vec();
    out[sn_at..sn_at + 8].copy_from_slice(&put(nexon_sn, Width::U64)?);
    Ok(out)
}

/// Full-game per-player `S->C 4` (`0x10FD540`) level & guild state projection:
/// - `level`: `u16` at `sn_at + 23..25` (`0x10FDCFC -> CSelfInfo::SetLevel`, checked by
///   `CGuildNoGuildWnd::OnMakeGuild` `0x10DDA4A >= 51`).
/// - `guild`: `None` -> `(has_name=0, guild_state=0, guild_role=0, guild_key=0)` so
///   `CMyPageDialog` (`0x131C2B9`) opens `CGuildNoGuildWnd` (`TẠO HỘI` / `TÌM HỘI`);
///   `Some((guild_key, guild_name_949x, guild_role))` -> `(has_name=1, str16 guild_name,
///   guild_state=2, guild_role=0..=3, guild_key)` (`0x10FDED4..0x10FE05A`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuthFullGameProjection<'a> {
    pub level: u16,
    pub guild: Option<(u32, &'a [u8], u16)>,
}

/// Project full-game `level` and real SQLite guild membership (`guild_key = 0` when guildless)
/// into a single-player `S->C 4` auth packet.
pub fn with_full_game_auth_projection(
    auth: &[u8],
    name_len: usize,
    proj: AuthFullGameProjection<'_>,
) -> io::Result<Vec<u8>> {
    let id_at = 31usize
        .checked_add(name_len)
        .and_then(|v| v.checked_add(1))
        .ok_or_else(|| io::Error::other("auth guild offset overflow"))?;
    let id_len = uint(
        auth.get(id_at..id_at + 2)
            .ok_or_else(|| io::Error::other("short auth id_str length"))?,
        Width::U16,
    )? as usize;
    let s2_at = id_at
        .checked_add(2 + id_len)
        .ok_or_else(|| io::Error::other("auth s2 offset overflow"))?;
    let s2_len = uint(
        auth.get(s2_at..s2_at + 2)
            .ok_or_else(|| io::Error::other("short auth s2 length"))?,
        Width::U16,
    )? as usize;
    let sn_at = s2_at
        .checked_add(2 + s2_len + 1)
        .ok_or_else(|| io::Error::other("auth sn offset overflow"))?;
    if auth.len() < sn_at + 72 || uint(&auth[sn_at + 39..sn_at + 40], Width::U8)? != 0 {
        return Err(io::Error::other("unsupported auth guild template branch"));
    }
    let mut base = auth.to_vec();
    base[sn_at + 23..sn_at + 25].copy_from_slice(&put(u64::from(proj.level), Width::U16)?);
    match proj.guild {
        None => {
            base[sn_at + 39..sn_at + 40].copy_from_slice(&put(0, Width::U8)?);
            base[sn_at + 40..sn_at + 42].copy_from_slice(&put(0, Width::U16)?);
            base[sn_at + 42..sn_at + 44].copy_from_slice(&put(0, Width::U16)?);
            base[sn_at + 49..sn_at + 53].copy_from_slice(&put(0, Width::U32)?);
            Ok(base)
        }
        Some((guild_key, guild_name, guild_role)) => {
            if guild_key == 0 || guild_name.is_empty() || guild_name.len() > 32 || guild_role > 3 {
                return Err(io::Error::other("invalid auth guild projection"));
            }
            let mut out = Vec::with_capacity(base.len() + 2 + guild_name.len());
            out.extend_from_slice(&base[..sn_at + 39]);
            out.extend(put(1, Width::U8)?);
            out.extend(put(guild_name.len() as u64, Width::U16)?);
            out.extend(encode_bytes(guild_name)?);
            out.extend(put(2, Width::U16)?);
            out.extend(put(u64::from(guild_role), Width::U16)?);
            out.extend_from_slice(&base[sn_at + 44..sn_at + 49]);
            out.extend(put(u64::from(guild_key), Width::U32)?);
            out.extend_from_slice(&base[sn_at + 53..]);
            Ok(out)
        }
    }
}

/// Read `u64 nexon_sn` from a projected `S->C 4` per-player row starting at `row_start`
/// (`row_start == 13` for the first player row).
pub fn read_auth_row_nexon_sn(auth: &[u8], row_start: usize) -> io::Result<u64> {
    let name_len = uint(
        auth.get(row_start + 16..row_start + 18)
            .ok_or_else(|| io::Error::other("short auth row name length"))?,
        Width::U16,
    )? as usize;
    let id_at = row_start + 19 + name_len;
    let id_len = uint(
        auth.get(id_at..id_at + 2)
            .ok_or_else(|| io::Error::other("short auth row id_str length"))?,
        Width::U16,
    )? as usize;
    let s2_at = id_at + 2 + id_len;
    let s2_len = uint(
        auth.get(s2_at..s2_at + 2)
            .ok_or_else(|| io::Error::other("short auth row s2 length"))?,
        Width::U16,
    )? as usize;
    let sn_at = s2_at + 2 + s2_len + 1;
    uint(
        auth.get(sn_at..sn_at + 8)
            .ok_or_else(|| io::Error::other("short auth row nexon_sn"))?,
        Width::U64,
    )
}
/// Static-confirmed KR 00967 `UserSimpleInfo` EXP permille upper bound (`sub_902A50`
/// formats `0..=999` as `00.0%..99.9%` and `1000` as `100%`).
pub const EXP_PERMILLE_MAX: u32 = 1000;

/// Static-confirmed KR 00967 `UserSimpleInfoPacket` (`0xAE6330` -> `0x9022D0`
/// `"Lv.%3d"`): bounds DB `i64` level into the wire `u16` domain, rejecting
/// negative levels fail-closed.
pub fn wire_level_u16(level: i64) -> io::Result<u16> {
    if level < 0 {
        return Err(io::Error::other("negative profile level"));
    }
    Ok(u16::try_from(level).unwrap_or(u16::MAX))
}

/// Bounds a calculated EXP permille into KR 00967 `sub_902A50` `[0, 1000]`.
pub fn wire_exp_permille_u32(permille: u32) -> u32 {
    permille.min(EXP_PERMILLE_MAX)
}

/// Encode one `UserSimpleInfo` (`sub_AE6330` / `sub_D30BF0`) length-prefixed blob
/// shared by `S->C 291` (`0x00D2FEB0`) and `S->C 69` (`0x00D2F670`).
pub fn user_simple_info_blob(name: &[u8], level: u16) -> io::Result<Vec<u8>> {
    user_simple_info_blob_with_intro(name, level, b"", 0)
}

/// Extended `UserSimpleInfo` (`0xAE6330`) carrying `(str32 self_intro, u8 show_self_intro)`
/// at the tail (`0xAE6612..0xAE6642`). When `(self_intro, show_self_intro) == (b"", 0)`,
/// output is byte-identical to `user_simple_info_blob`.
pub fn user_simple_info_blob_with_intro(
    name: &[u8],
    level: u16,
    self_intro: &[u8],
    show_self_intro: u8,
) -> io::Result<Vec<u8>> {
    super::player::account_name(name)?;
    if self_intro.len() > 256 {
        return Err(io::Error::other("self_intro exceeds UserSimpleInfo bound"));
    }
    let size = 108 + name.len() + self_intro.len();
    let mut raw = vec![24];
    raw.extend(((size - 5) as u32).to_le_bytes());
    raw.push(0);
    raw.extend((name.len() as u32).to_le_bytes());
    raw.extend(name);
    let mut prefix = [0u8; 93];
    prefix[11..13].copy_from_slice(&level.to_le_bytes());
    raw.extend(prefix);
    raw.extend((self_intro.len() as u32).to_le_bytes());
    raw.extend(self_intro);
    raw.push(u8::from(show_self_intro != 0));
    let mut out = put(size as u64, Width::U32)?;
    out.extend(encode_bytes(&raw)?);
    Ok(out)
}

/// Lobby user entry for `lobby_user_list69_with_intro`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbyUserSimpleEntry<'a> {
    pub name: &'a [u8],
    pub level: u16,
    pub self_intro: &'a [u8],
    pub show_self_intro: u8,
}

/// Encode `S->C 69` (`CUserMap::OnUserList`, `0x00D2F670`):
/// `u16 total_users`, followed by the 3 `CUserMap` sort buckets (`+12`, `+5996`,
/// `+11980` selected by `0x00D2F1F0` according to `sub_122A3D0(23)` = `2/1/0`;
/// default `일반` view reads bucket 3 at `+11980`).
pub fn lobby_user_list69(users: &[(&[u8], u16)]) -> io::Result<Vec<u8>> {
    let entries: Vec<LobbyUserSimpleEntry<'_>> = users
        .iter()
        .map(|&(name, level)| LobbyUserSimpleEntry {
            name,
            level,
            self_intro: b"",
            show_self_intro: 0,
        })
        .collect();
    lobby_user_list69_with_intro(&entries)
}

/// Encode `S->C 69` with `(self_intro, show_self_intro)` projected into each `UserSimpleInfo`.
pub fn lobby_user_list69_with_intro(users: &[LobbyUserSimpleEntry<'_>]) -> io::Result<Vec<u8>> {
    if users.len() > 11 {
        return Err(io::Error::other("lobby user list exceeds 11-entry page"));
    }
    let mut blobs = Vec::new();
    for entry in users {
        blobs.extend(user_simple_info_blob_with_intro(
            entry.name,
            entry.level,
            entry.self_intro,
            entry.show_self_intro,
        )?);
    }
    let mut out = put(users.len() as u64, Width::U16)?;
    for _ in 0..3 {
        out.extend(put(users.len() as u64, Width::U8)?);
        out.extend(&blobs);
    }
    Ok(out)
}

/// CP183/184 `own291` template with optional `UserSimpleInfo` level at
/// `tail[11..13]` (`sub_AE6330` -> `sub_9022D0` `"Lv.%3d"`) and outer EXP permille
/// `u32` (`sub_D2FEB0` `0xd2ffc4` -> `UserSimpleInfo + 0x208` -> `sub_902A50`
/// `00.0%..100%`). When `(level, exp_permille) == (0, 0)`, output is
/// byte-identical to `own291`.
pub fn own291_with_progression(name: &[u8], level: u16, exp_permille: u32) -> io::Result<Vec<u8>> {
    own291_with_intro(name, level, exp_permille, b"", 0)
}

/// Extended `S->C 291` (`0xD2FEB0`) carrying `(self_intro, show_self_intro)` inside `UserSimpleInfo`.
pub fn own291_with_intro(
    name: &[u8],
    level: u16,
    exp_permille: u32,
    self_intro: &[u8],
    show_self_intro: u8,
) -> io::Result<Vec<u8>> {
    let mut out = put(1, Width::U8)?;
    out.extend(user_simple_info_blob_with_intro(
        name,
        level,
        self_intro,
        show_self_intro,
    )?);
    out.extend(put(
        u64::from(wire_exp_permille_u32(exp_permille)),
        Width::U32,
    )?);
    for _ in 0..4 {
        out.extend(put(0, Width::U8)?);
    }
    Ok(out)
}

/// Wrapper keeping byte-identical `exp_permille = 0` for level-only callers.
pub fn own291_with_level(name: &[u8], level: u16) -> io::Result<Vec<u8>> {
    own291_with_progression(name, level, 0)
}

/// CP183/184 zero-profile branch: name plus98 zero bytes, zero trailing fields.
pub fn own291(name: &[u8]) -> io::Result<Vec<u8>> {
    own291_with_level(name, 0)
}

/// D2FEB0 loops over the authenticated local roster and reads one active/blob
/// record for each slot; there is no count field in291 itself.
pub fn local_own291_with_progression(players: &[(&[u8], u16, u32)]) -> io::Result<Vec<u8>> {
    if !(1..=2).contains(&players.len()) {
        return Err(io::Error::other("unsupported local own-profile roster"));
    }
    let mut out = Vec::new();
    for &(name, level, exp_permille) in players {
        out.extend(own291_with_progression(name, level, exp_permille)?);
    }
    Ok(out)
}

/// Zero-EXP wrapper around `local_own291_with_progression`.
pub fn local_own291_with_levels(players: &[(&[u8], u16)]) -> io::Result<Vec<u8>> {
    let triples: Vec<(&[u8], u16, u32)> = players
        .iter()
        .map(|&(name, level)| (name, level, 0))
        .collect();
    local_own291_with_progression(&triples)
}

/// Zero-level wrapper around `local_own291_with_levels` keeping byte-identical
/// M5/M7/F1 output when `project_own291_level` is disabled.
pub fn local_own291(names: &[&[u8]]) -> io::Result<Vec<u8>> {
    let pairs: Vec<(&[u8], u16)> = names.iter().map(|&name| (name, 0)).collect();
    local_own291_with_levels(&pairs)
}

/// Static-confirmed KR 00967 `CStage` `S->C 135` (`0xD6CED0`): bounds DB `i64`
/// Lucci into the wire `u32` domain, rejecting negative balances fail-closed.
pub fn wire_lucci_u32(balance: i64) -> io::Result<u32> {
    if balance < 0 {
        return Err(io::Error::other("negative lucci balance"));
    }
    Ok(u32::try_from(balance).unwrap_or(u32::MAX))
}

/// Static-confirmed KR 00967 `CStage` `S->C 135` (`0xD6CED0` -> `0x13E4950`):
/// `{ u8 local_idx, u32 remain_lucci }` encoded with standard `Width::U8` and
/// `Width::U32` typed primitives.
pub fn lucci135(local_idx: u8, remain_lucci: u32) -> io::Result<Vec<u8>> {
    if local_idx > 1 {
        return Err(io::Error::other("unsupported local slot for lucci135"));
    }
    let mut out = put(u64::from(local_idx), Width::U8)?;
    out.extend(put(u64::from(remain_lucci), Width::U32)?);
    Ok(out)
}

/// Decode `CStage` `S->C 135` `{ u8 local_idx, u32 remain_lucci }` with strict
/// 5-byte length and local slot validation.
pub fn decode_lucci135(payload: &[u8]) -> io::Result<(u8, u32)> {
    if payload.len() != 5 {
        return Err(io::Error::other("unsupported lucci135 payload length"));
    }
    let local_idx = uint(&payload[..1], Width::U8)? as u8;
    if local_idx > 1 {
        return Err(io::Error::other("unsupported local slot for lucci135"));
    }
    let remain_lucci = uint(&payload[1..5], Width::U32)? as u32;
    Ok((local_idx, remain_lucci))
}

/// Static-confirmed KR 00967 `S->C 300` (`0x12C`, `0xD3B6F0` -> `0xD3B9E6` ->
/// `CUserMan::SetLucciRate` `0x13E55D0` -> `0xD41DF0`): sets per-slot Lucci
/// pickup rate percentage (`0..=100`). Without this, `0x13E5620(slot)` returns
/// `0`, causing `0xB4A2AF..0xB4A2F8` to scale pickup amounts to `0` and skip
/// spawning the floating `LucciPopup` (`0xD8`). Passing `msg_type = 0xFF`
/// (`> 4`) jumps to `0xD42262`, suppressing any chat/system message.
pub const LUCCI_RATE_S2C_OPCODE: u32 = 300;

pub fn lucci_rate300(local_idx: u8, rate: u8) -> io::Result<Vec<u8>> {
    if local_idx > 1 {
        return Err(io::Error::other("unsupported local slot for lucci_rate300"));
    }
    if rate > 100 {
        return Err(io::Error::other("unsupported rate for lucci_rate300"));
    }
    let mut out = put(u64::from(local_idx), Width::U8)?;
    out.extend(put(u64::from(rate), Width::U8)?);
    // Empty u16-prefixed string + msg_type 0xFF (> 4) => silent update (`0xD42262`).
    out.extend(put(0, Width::U16)?);
    out.extend(put(0xff, Width::U8)?);
    Ok(out)
}

pub fn decode_lucci_rate300(payload: &[u8]) -> io::Result<(u8, u8)> {
    if payload.len() < 5 {
        return Err(io::Error::other("truncated lucci_rate300 payload"));
    }
    let local_idx = uint(&payload[..1], Width::U8)? as u8;
    let rate = uint(&payload[1..2], Width::U8)? as u8;
    if local_idx > 1 {
        return Err(io::Error::other("unsupported local slot for lucci_rate300"));
    }
    if rate > 100 {
        return Err(io::Error::other("unsupported rate for lucci_rate300"));
    }
    let msg_len = usize::from(uint(&payload[2..4], Width::U16)? as u16);
    if payload.len() != 4 + msg_len + 1 {
        return Err(io::Error::other("invalid lucci_rate300 string length"));
    }
    Ok((local_idx, rate))
}

/// Static-confirmed KR 00967 `CStage::OnPacket` (`0xD68C90` -> `0xD6B244` ->
/// `vtable + 0x158` -> `CStage` `0xD764E0`, `CLobbyStage` `0xDA3810`, and
/// `CShopStageNew` `0x10764C0` -> `CUserMan::SetRemainCash` `0x13E49E0`):
/// wire S->C opcode `227` (`0xE3`).
pub const CASH_SYNC_S2C_OPCODE: u32 = 227;

/// Bounds `u64` Cash (`XU`) into the KR 00967 wire `u32` domain.
pub fn wire_cash_u32(cash: u64) -> io::Result<u32> {
    Ok(u32::try_from(cash).unwrap_or(u32::MAX))
}

/// Static-confirmed KR 00967 `S->C 227` (`0xD6B244` -> `0x10764C0` -> `0x13E49E0`):
/// `{ u8 local_slot, u32 remain_cash }` encoded with standard `Width::U8` and
/// `Width::U32` typed primitives.
pub fn cash18(local_slot: u8, amount: u32) -> io::Result<Vec<u8>> {
    if local_slot > 1 {
        return Err(io::Error::other("unsupported local slot for cash18"));
    }
    let mut out = put(u64::from(local_slot), Width::U8)?;
    out.extend(put(u64::from(amount), Width::U32)?);
    Ok(out)
}

/// Alias of [`cash18`] named after the verified wire S->C opcode `227`.
pub fn cash227(local_slot: u8, amount: u32) -> io::Result<Vec<u8>> {
    cash18(local_slot, amount)
}

/// Decode `CStage` / `CShopStageNew` `S->C 227` `{ u8 local_slot, u32 remain_cash }`
/// with strict 5-byte length and local slot validation.
pub fn decode_cash18(body: &[u8]) -> io::Result<(u8, u32)> {
    if body.len() != 5 {
        return Err(io::Error::other("unsupported cash18 payload length"));
    }
    let local_slot = uint(&body[..1], Width::U8)? as u8;
    if local_slot > 1 {
        return Err(io::Error::other("unsupported local slot for cash18"));
    }
    let remain_cash = uint(&body[1..5], Width::U32)? as u32;
    Ok((local_slot, remain_cash))
}

/// Alias of [`decode_cash18`] named after the verified wire S->C opcode `227`.
pub fn decode_cash227(body: &[u8]) -> io::Result<(u8, u32)> {
    decode_cash18(body)
}

/// Static-confirmed KR 00967 zero-record `S->C 23` profile payload.
#[allow(dead_code)]
pub const F4_PROFILE23_EMPTY_LEN: usize = 6;

/// Encode the minimal zero-record profile accepted by the KR parser.
#[allow(dead_code)]
pub fn profile23_empty() -> io::Result<Vec<u8>> {
    let mut out = put(0, Width::U8)?;
    out.extend(put(0, Width::U8)?);
    out.extend(put(0, Width::U32)?);
    Ok(out)
}

/// Decode the strict six-byte zero-record profile payload.
#[allow(dead_code)]
pub fn decode_profile23_empty(body: &[u8]) -> io::Result<(u8, u8, u32)> {
    if body.len() != F4_PROFILE23_EMPTY_LEN {
        return Err(io::Error::other("unsupported profile23 payload length"));
    }
    let flag = uint(&body[..1], Width::U8)? as u8;
    let record_count = uint(&body[1..2], Width::U8)? as u8;
    let common_blob_len = uint(&body[2..6], Width::U32)? as u32;
    if record_count != 0 || common_blob_len != 0 {
        return Err(io::Error::other("non-empty profile23 payload"));
    }
    Ok((flag, record_count, common_blob_len))
}

#[cfg(test)]
mod identity_string_tests {
    use super::*;
    #[test]
    fn identity_string_replaces_only_the_empty_field() {
        let name = b"KRLocal";
        let mut auth = vec![0x5a; 31];
        auth.extend(encode_bytes(name).unwrap());
        auth.extend(put(0, Width::U8).unwrap());
        auth.extend(put(0, Width::U16).unwrap());
        auth.extend([1, 2, 3, 4]);
        let out = with_identity_string(&auth, name.len(), b"id@test").unwrap();
        let at = 31 + name.len() + 1;
        assert_eq!(&out[..at], &auth[..at]);
        assert_eq!(uint(&out[at..at + 2], Width::U16).unwrap(), 7);
        assert_eq!(decode_bytes(&out[at + 2..at + 9]).unwrap(), b"id@test");
        assert_eq!(&out[at + 9..], &[1, 2, 3, 4]);
        assert!(with_identity_string(&out, name.len(), b"again").is_err());
        assert!(with_identity_string(&auth, name.len(), b"bad id").is_err());
    }

    #[test]
    fn nexon_sn_projects_exact_row_offset_and_rejects_zero() {
        let name = b"KRLocal";
        let mut auth = vec![0x5a; 25];
        auth.extend(put(1, Width::U32).unwrap());
        auth.extend(put(name.len() as u64, Width::U16).unwrap());
        auth.extend(encode_bytes(name).unwrap());
        auth.extend(put(0, Width::U8).unwrap());
        auth.extend(put(0, Width::U16).unwrap());
        auth.extend(put(0, Width::U16).unwrap());
        auth.extend(put(0, Width::U8).unwrap());
        auth.extend(put(0, Width::U64).unwrap());
        auth.extend([0x5a; 83]);
        assert_eq!(read_auth_row_nexon_sn(&auth, 13).unwrap(), 0);
        assert!(with_nexon_sn(&auth, name.len(), 0).is_err());

        let projected = with_nexon_sn(&auth, name.len(), 42).unwrap();
        assert_eq!(projected.len(), auth.len());
        assert_eq!(read_auth_row_nexon_sn(&projected, 13).unwrap(), 42);

        let with_id = with_identity_string(&auth, name.len(), b"Player42").unwrap();
        let projected_with_id = with_nexon_sn(&with_id, name.len(), 9001).unwrap();
        assert_eq!(
            read_auth_row_nexon_sn(&projected_with_id, 13).unwrap(),
            9001
        );
    }

    #[test]
    fn lucci135_round_trip_and_bounds() {
        assert_eq!(wire_lucci_u32(0).unwrap(), 0);
        assert_eq!(wire_lucci_u32(123_456).unwrap(), 123_456);
        assert_eq!(wire_lucci_u32(i64::from(u32::MAX) + 99).unwrap(), u32::MAX);
        assert!(wire_lucci_u32(-1).is_err());

        for (slot, amount) in [(0, 0), (0, 123_456), (1, u32::MAX)] {
            let body = lucci135(slot, amount).unwrap();
            assert_eq!(body.len(), 5);
            assert_eq!(decode_lucci135(&body).unwrap(), (slot, amount));
        }
        assert!(lucci135(2, 100).is_err());
        assert!(decode_lucci135(&[0x5a; 4]).is_err());
        assert!(decode_lucci135(&[0x5a; 6]).is_err());
        let mut bad_slot = lucci135(1, 50).unwrap();
        bad_slot[0] = put(2, Width::U8).unwrap()[0];
        assert!(decode_lucci135(&bad_slot).is_err());
    }

    #[test]
    fn lucci_rate300_round_trip_and_bounds() {
        for (slot, rate) in [(0, 0), (0, 100), (1, 50), (1, 100)] {
            let body = lucci_rate300(slot, rate).unwrap();
            assert_eq!(body.len(), 5);
            assert_eq!(decode_lucci_rate300(&body).unwrap(), (slot, rate));
        }
        assert!(lucci_rate300(2, 100).is_err());
        assert!(lucci_rate300(0, 101).is_err());
        assert!(decode_lucci_rate300(&[0x5a; 4]).is_err());
        assert!(decode_lucci_rate300(&[0x5a; 6]).is_err());
    }

    #[test]
    fn cash18_round_trip_and_bounds() {
        assert_eq!(wire_cash_u32(0).unwrap(), 0);
        assert_eq!(wire_cash_u32(50_000).unwrap(), 50_000);
        assert_eq!(wire_cash_u32(u64::from(u32::MAX) + 99).unwrap(), u32::MAX);

        for (slot, amount) in [(0, 0), (0, 50_000), (1, u32::MAX)] {
            let body = cash18(slot, amount).unwrap();
            assert_eq!(body.len(), 5);
            assert_eq!(decode_cash18(&body).unwrap(), (slot, amount));
        }
        assert!(cash18(2, 100).is_err());
        assert!(decode_cash18(&[0x5a; 4]).is_err());
        assert!(decode_cash18(&[0x5a; 6]).is_err());
        let mut bad_slot = cash18(1, 50).unwrap();
        bad_slot[0] = put(2, Width::U8).unwrap()[0];
        assert!(decode_cash18(&bad_slot).is_err());
    }

    #[test]
    fn profile23_empty_round_trip_and_rejects_invalid_payloads() {
        let body = profile23_empty().unwrap();
        assert_eq!(body, vec![0x5a, 0x5a, 0x96, 0xca, 0x53, 0x95]);
        assert_eq!(body.len(), F4_PROFILE23_EMPTY_LEN);
        assert_eq!(decode_profile23_empty(&body).unwrap(), (0, 0, 0));
        assert!(decode_profile23_empty(&body[..5]).is_err());
        assert!(decode_profile23_empty(&[0; 7]).is_err());
        let mut non_zero_count = body.clone();
        non_zero_count[1] = 1;
        assert!(decode_profile23_empty(&non_zero_count).is_err());
        let mut non_zero_blob = body;
        non_zero_blob[5] = 1;
        assert!(decode_profile23_empty(&non_zero_blob).is_err());
    }

    #[test]
    fn own291_with_level_projects_offset_11_and_keeps_zero_byte_identical() {
        assert_eq!(wire_level_u16(0).unwrap(), 0);
        assert_eq!(wire_level_u16(720).unwrap(), 720);
        assert_eq!(wire_level_u16(i64::from(u16::MAX) + 5).unwrap(), u16::MAX);
        assert!(wire_level_u16(-1).is_err());

        let name = b"CookieA";
        assert_eq!(own291_with_level(name, 0).unwrap(), own291(name).unwrap());
        let lv2 = own291_with_level(name, 2).unwrap();
        let size = 108 + name.len();
        assert_eq!(uint(&lv2[1..5], Width::U32).unwrap() as usize, size);
        let raw = decode_bytes(&lv2[5..5 + size]).unwrap();
        let tail_start = 10 + name.len();
        assert_eq!(raw.len(), size);
        assert_eq!(
            u16::from_le_bytes([raw[tail_start + 11], raw[tail_start + 12]]),
            2
        );
        assert!(
            raw[tail_start..]
                .iter()
                .enumerate()
                .all(|(idx, &b)| matches!(idx, 11 | 12) || b == 0)
        );
        assert!(local_own291_with_levels(&[]).is_err());
        assert!(local_own291_with_levels(&[(name, 1), (b"CookieB", 2), (b"CookieC", 3)]).is_err());
        let multi = local_own291_with_levels(&[(name, 1), (b"CookieB", 2)]).unwrap();
        assert_eq!(
            multi.len(),
            own291_with_level(name, 1).unwrap().len()
                + own291_with_level(b"CookieB", 2).unwrap().len()
        );

        assert_eq!(wire_exp_permille_u32(0), 0);
        assert_eq!(wire_exp_permille_u32(166), 166);
        assert_eq!(wire_exp_permille_u32(1500), EXP_PERMILLE_MAX);
        assert_eq!(
            own291_with_progression(name, 2, 0).unwrap(),
            own291_with_level(name, 2).unwrap()
        );
        let prog = own291_with_progression(name, 2, 166).unwrap();
        assert_eq!(prog.len(), lv2.len());
        let trailing_u32_at = 5 + size;
        assert_eq!(
            uint(&prog[trailing_u32_at..trailing_u32_at + 4], Width::U32).unwrap(),
            166
        );
        let multi_prog =
            local_own291_with_progression(&[(name, 2, 166), (b"CookieB", 1, 75)]).unwrap();
        assert_eq!(
            multi_prog,
            [
                own291_with_progression(name, 2, 166).unwrap(),
                own291_with_progression(b"CookieB", 1, 75).unwrap(),
            ]
            .concat()
        );
    }

    #[test]
    fn lobby_user_list69_encodes_00d2f670_counts_and_blobs() {
        let body = lobby_user_list69(&[(b"CookieA", 1), (b"CookieB", 2)]).unwrap();
        assert_eq!(uint(&body[0..2], Width::U16).unwrap(), 2);
        let expected_blobs = [
            user_simple_info_blob(b"CookieA", 1).unwrap(),
            user_simple_info_blob(b"CookieB", 2).unwrap(),
        ]
        .concat();
        let group_len = 1 + expected_blobs.len();
        assert_eq!(body.len(), 2 + 3 * group_len);
        for g in 0..3 {
            let start = 2 + g * group_len;
            assert_eq!(uint(&body[start..start + 1], Width::U8).unwrap(), 2);
            assert_eq!(
                &body[start + 1..start + group_len],
                expected_blobs.as_slice()
            );
        }
        let too_many: Vec<(&[u8], u16)> = (0..12).map(|_| (b"CookieA".as_slice(), 0)).collect();
        assert!(lobby_user_list69(&too_many).is_err());
    }
}
