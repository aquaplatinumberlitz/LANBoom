//! Measured body serializers; result/death/pickup authority stays in service.
use super::uint;
use crate::{Width, read_uint, write_uint};
use std::io;
pub fn rank175(teams: &[u8], winner: u8) -> io::Result<Vec<u8>> {
    let count = teams.len();
    if !matches!(count, 4 | 8)
        || winner > 1
        || !(teams
            .iter()
            .copied()
            .eq((0..count).map(|slot| (slot % 2) as u8))
            || teams == [0, 1, 1, 1, 1, 1, 1, 1])
    {
        return Err(io::Error::other("unsupported fixed-four winning team"));
    }
    rank175_players(
        &teams
            .iter()
            .enumerate()
            .map(|(slot, team)| (slot as u8, *team))
            .collect::<Vec<_>>(),
        winner,
    )
}

/// Slot-indexed rank rows for an explicit current roster. Service decides the
/// outcome. Sparse/variable native acceptance is independent of serialization.
pub fn rank175_players(players: &[(u8, u8)], winner: u8) -> io::Result<Vec<u8>> {
    rank175_players_outcome(players, winner, true)
}
/// Slot-indexed rank rows distinguishing normal `WIN` (`row[5] = 0`) from
/// `PERFECT` (`row[5] = 1`, zero deaths on winning team). Verified in KR 00967
/// `CA.exe`: `0xe4aef0` loads `row[5]` to `row+8`, `0xa32640` treats `0 | 1`
/// as winning, and `Game/ResultImg fr[61..64]` maps `0=WIN, 1=PERFECT, 2=LOSE, 3=DRAW`.
pub fn rank175_players_outcome(
    players: &[(u8, u8)],
    winner: u8,
    perfect: bool,
) -> io::Result<Vec<u8>> {
    player_rank_rows(players, Some(winner), false, false, perfect)
}
/// CP083 measured rank2 for each eliminated player, without a new tie enum.
/// The general roster service policy and native acceptance are separate.
pub fn rank175_all_dead_players(players: &[(u8, u8)]) -> io::Result<Vec<u8>> {
    player_rank_rows(players, None, false, false, true)
}
/// PvP stalemate: both teams remain alive when the clock expires.
pub fn rank175_draw_players(players: &[(u8, u8)]) -> io::Result<Vec<u8>> {
    player_rank_rows(players, None, false, true, true)
}
/// Opt-in co-op single-team all-dead rank175 (every participant receives rank 2).
pub fn rank175_coop_all_dead_players(players: &[(u8, u8)]) -> io::Result<Vec<u8>> {
    player_rank_rows(players, None, true, false, true)
}
/// Opt-in co-op single-team victory rank175.
///
/// `perfect` is true only when every participant on the winning co-op team
/// survived. The server owns that decision; this serializer writes the KR
/// result code (`1 = PERFECT`, `0 = WIN`).
pub fn rank175_coop_victory_players(players: &[(u8, u8)], perfect: bool) -> io::Result<Vec<u8>> {
    if !(2..=8).contains(&players.len()) {
        return Err(io::Error::other(
            "co-op victory rank requires 2..=8 players",
        ));
    }
    let first_team = players[0].1;
    if players.iter().any(|&(_, team)| team != first_team) {
        return Err(io::Error::other("co-op victory rank requires one team"));
    }
    player_rank_rows(players, Some(first_team), true, false, perfect)
}
fn player_rank_rows(
    players: &[(u8, u8)],
    winner: Option<u8>,
    allow_single_team: bool,
    draw: bool,
    perfect: bool,
) -> io::Result<Vec<u8>> {
    if !(2..=8).contains(&players.len()) || winner.is_some_and(|team| team > 31) {
        return Err(io::Error::other("invalid player rank roster"));
    }
    let mut slots = std::collections::BTreeMap::new();
    let mut teams = std::collections::BTreeSet::new();
    for &(slot, team) in players {
        if slot >= 8 || team > 31 || slots.insert(slot, team).is_some() {
            return Err(io::Error::other("invalid or duplicate player rank slot"));
        }
        teams.insert(team);
    }
    let min_teams = if allow_single_team { 1 } else { 2 };
    if teams.len() < min_teams || winner.is_some_and(|team| !teams.contains(&team)) {
        return Err(io::Error::other(
            "rank requires two teams and a current winner",
        ));
    }
    let mut inner = vec![0; 16];
    inner[9] = 255;
    for slot in 0..16 {
        if let Some(team) = slots.get(&slot) {
            let mut row = vec![0; 131];
            row[0] = 1;
            row[5] = if draw {
                3
            } else if Some(*team) == winner {
                if perfect { 1 } else { 0 }
            } else {
                2
            };
            inner.extend(row);
        } else {
            inner.push(0);
        }
    }
    let mut stream = vec![24];
    stream.extend_from_slice(&((inner.len() + 1) as u32).to_le_bytes());
    stream.push(0);
    stream.extend(inner);
    let mut body = write_uint(stream.len() as u64, Width::U32).map_err(io::Error::other)?;
    let mut at = 0;
    while at < stream.len() {
        let (n, w) = if stream.len() - at >= 4 {
            (4, Width::U32)
        } else if stream.len() - at >= 2 {
            (2, Width::U16)
        } else {
            (1, Width::U8)
        };
        let mut value = [0; 8];
        value[..n].copy_from_slice(&stream[at..at + n]);
        body.extend(write_uint(u64::from_le_bytes(value), w).map_err(io::Error::other)?);
        at += n;
    }
    Ok(body)
}
/// Static-confirmed KR 00967 `S->C 175` `case 1` row progression fields (`sub_E4AEF0`
/// -> `sub_E5F610`):
/// - `Raw +43..45` (`a2+76`, `u16`, clamped `0..=999`): pre-match EXP permille (`sub_E655B0`).
/// - `Raw +45..47` (`a2+80`, `u16`, clamped `0..=999`): post-match EXP permille (`sub_E65A10`).
/// - `Raw +47..49` (`a2+84`, `u16`): lobby HUD level (`sub_D2F440` -> `UserSimpleInfo+0x58`).
/// - `Raw +49..51` (`a2+88`, `u16`): local level counter (`sub_13E4790` / `sub_E400D0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowProgression175 {
    pub old_exp_permille: u16,
    pub new_exp_permille: u16,
    pub level: u16,
}

/// Patches per-slot progression fields into an existing `S->C 175` payload built
/// with 131-byte active (`case 1`, `row[32] == 0`) slot rows while keeping zero
/// updates byte-identical.
pub fn patch_rank175_progression(
    body: &[u8],
    updates: &[(u8, RowProgression175)],
) -> io::Result<Vec<u8>> {
    patch_rank175_result(body, updates, &[])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowReward175 {
    pub peer_progress: Option<(u16, u16)>,
    pub exp: u16,
    pub lucci: u32,
    pub exp_permille: u16,
}

/// KR 00967 case 1: the visible score row and the personal summary
/// consume separate amounts. Never synthesize bonus flags or totals.
pub fn patch_rank175_result(
    body: &[u8],
    updates: &[(u8, RowProgression175)],
    rewards: &[(u8, RowReward175)],
) -> io::Result<Vec<u8>> {
    patch_rank175_rows(body, updates, rewards, &[], &[0; 8])
}

/// One slot per opposing player eliminated by direct bubble contact.
/// Repeated slots are distinct eliminations, not cumulative counter values.
/// Saves are totals per rescuer slot, after completed delivery.
pub fn patch_rank175_scores(body: &[u8], contacts: &[u8], saves: &[u8; 8]) -> io::Result<Vec<u8>> {
    patch_rank175_rows(body, &[], &[], contacts, saves)
}

fn patch_rank175_rows(
    body: &[u8],
    updates: &[(u8, RowProgression175)],
    rewards: &[(u8, RowReward175)],
    contacts: &[u8],
    saves: &[u8; 8],
) -> io::Result<Vec<u8>> {
    if body.len() < 4 {
        return Err(io::Error::other("short rank175 payload"));
    }
    let stream_len = usize::try_from(uint(&body[..4], Width::U32)?).map_err(io::Error::other)?;
    if body.len() != 4 + stream_len {
        return Err(io::Error::other("rank175 outer stream length mismatch"));
    }
    let mut stream = super::decode_bytes(&body[4..])?;
    if stream.len() < 22 || stream[0] != 24 || stream[5] != 0 || stream[6 + 9] != 255 {
        return Err(io::Error::other("unsupported rank175 inner header"));
    }
    let inner_plus_one = u32::from_le_bytes(stream[1..5].try_into().expect("checked len")) as usize;
    if inner_plus_one != stream.len() - 5 {
        return Err(io::Error::other("rank175 inner length mismatch"));
    }
    let mut slot_offsets = [None; 16];
    let mut pos = 6 + 16;
    for entry in &mut slot_offsets {
        if pos >= stream.len() {
            return Err(io::Error::other("truncated rank175 slot table"));
        }
        match stream[pos] {
            0 => pos += 1,
            1 => {
                if pos + 131 > stream.len() || stream[pos + 32] != 0 {
                    return Err(io::Error::other("unsupported rank175 active row"));
                }
                *entry = Some(pos);
                pos += 131;
            }
            _ => return Err(io::Error::other("unsupported rank175 row tag")),
        }
    }
    if pos != stream.len() {
        return Err(io::Error::other("trailing bytes in rank175 stream"));
    }
    if !contacts.is_empty() {
        let mut counts = [0u8; 16];
        for &slot in contacts {
            let i = usize::from(slot);
            let Some(&Some(row)) = slot_offsets.get(i) else {
                return Err(io::Error::other("rank175 contact slot missing"));
            };
            counts[i] = counts[i]
                .checked_add(1)
                .ok_or_else(|| io::Error::other("rank175 kill overflow"))?;
            stream[row + 6] = counts[i];
        }
    }
    for (&offset, &count) in slot_offsets.iter().zip(saves) {
        if count != 0 {
            let row = offset.ok_or_else(|| io::Error::other("rank175 rescue slot missing"))?;
            stream[row + 7] = count;
        }
    }
    for &(slot, prog) in updates {
        let Some(row) = usize::from(slot)
            .lt(&16)
            .then(|| slot_offsets[usize::from(slot)])
            .flatten()
        else {
            return Err(io::Error::other("rank175 progression slot missing"));
        };
        stream[row + 43..row + 45].copy_from_slice(&prog.old_exp_permille.min(999).to_le_bytes());
        stream[row + 45..row + 47].copy_from_slice(&prog.new_exp_permille.min(999).to_le_bytes());
        stream[row + 47..row + 49].copy_from_slice(&prog.level.to_le_bytes());
        stream[row + 49..row + 51].copy_from_slice(&prog.level.to_le_bytes());
    }
    for &(slot, reward) in rewards {
        // A departed participant can be present only in the settlement.
        let Some(&Some(row)) = slot_offsets.get(usize::from(slot)) else {
            continue;
        };
        if let Some((old, new)) = reward.peer_progress {
            stream[row + 43..row + 45].copy_from_slice(&old.min(999).to_le_bytes());
            stream[row + 45..row + 47].copy_from_slice(&new.min(999).to_le_bytes());
        }
        stream[row + 67..row + 69].copy_from_slice(&reward.exp.to_le_bytes());
        stream[row + 69..row + 73].copy_from_slice(&reward.lucci.to_le_bytes());
        stream[row + 74..row + 76].copy_from_slice(&reward.exp_permille.min(999).to_le_bytes());
        stream[row + 80..row + 84].copy_from_slice(&reward.lucci.to_le_bytes());
    }
    let mut out = crate::write_uint(stream.len() as u64, Width::U32).map_err(io::Error::other)?;
    out.extend(super::encode_bytes(&stream)?);
    Ok(out)
}

pub fn return180(selector: u8) -> io::Result<Vec<u8>> {
    if selector > 1 {
        return Err(io::Error::other("unsupported room selector"));
    }
    let mut body = Vec::new();
    for value in [0, selector, 0] {
        body.extend(write_uint(value as u64, Width::U8).map_err(io::Error::other)?);
    }
    Ok(body)
}
pub fn spawn159(
    owner: u8,
    serial: u32,
    row: u8,
    column: u8,
    power: u8,
    id: u16,
) -> io::Result<Vec<u8>> {
    spawn159_with_flags(owner, serial, row, column, power, id, 0)
}
/// Serializes S2C 159 with an explicit bomb flags byte (`v9` read at `sub_E5E8F0`
/// into `var_108`, checked via `sub_B36750` `& 4` for RemoteBomb).
pub fn spawn159_with_flags(
    owner: u8,
    serial: u32,
    row: u8,
    column: u8,
    power: u8,
    id: u16,
    flags: u8,
) -> io::Result<Vec<u8>> {
    spawn159_with_extra(owner, serial, row, column, power, id, flags, None)
}
/// KR 00967 `0xE5E8F0`: when `(flags & 0x03) != 0`, client reads 7 extra bytes
/// (`u8 extra_a, u8 extra_b, u8 extra_c, u32 extra_d`) between `flags` and `id`.
#[allow(clippy::too_many_arguments)]
pub fn spawn159_with_extra(
    owner: u8,
    serial: u32,
    row: u8,
    column: u8,
    power: u8,
    id: u16,
    flags: u8,
    extra: Option<(u8, u8, u8, u32)>,
) -> io::Result<Vec<u8>> {
    let has_extra = (flags & 0x03) != 0;
    if has_extra != extra.is_some() {
        return Err(io::Error::other("spawn159 extra/flags mismatch"));
    }
    let mut out = Vec::with_capacity(if has_extra { 46 } else { 39 });
    for (v, w) in [
        (0, Width::U8),
        (u64::from(owner), Width::U8),
        (0, Width::U16),
        (u64::from(serial), Width::U32),
        (0, Width::U32),
        (0, Width::U32),
        (u64::from(row), Width::U8),
        (u64::from(column), Width::U8),
        (u64::from(power), Width::U8),
        (1, Width::U32),
        (u64::from(flags), Width::U8),
    ] {
        out.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    if let Some((a, b, c, d)) = extra {
        for (v, w) in [
            (u64::from(a), Width::U8),
            (u64::from(b), Width::U8),
            (u64::from(c), Width::U8),
            (u64::from(d), Width::U32),
        ] {
            out.extend(write_uint(v, w).map_err(io::Error::other)?);
        }
    }
    for (v, w) in [
        (u64::from(id), Width::U16),
        (0, Width::U16),
        (1, Width::U8),
        (0, Width::U64),
        (0, Width::U8),
        (0, Width::U8),
    ] {
        out.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(out)
}
/// KR 00967 E5EEC0 -> E14960. Cancel a predicted basic bomb by
/// local actor and placement serial, not by the server's allocated ID.
pub fn cancel_bomb160(slot: u8, serial: u32) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(8);
    for (v, w) in [
        (0, Width::U8),
        (u64::from(slot), Width::U16),
        (u64::from(serial), Width::U32),
        (0, Width::U8),
    ] {
        out.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(out)
}

pub fn explode158(id: u16) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(13);
    for (v, w) in [
        (1, Width::U8),
        (u64::from(id), Width::U16),
        (0, Width::U8),
        (2, Width::U32),
        (u64::from(u32::MAX), Width::U32),
        (255, Width::U8),
    ] {
        out.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(out)
}

/// Measured C2S122 writer shape, not an authorization or detonation decision.
///
/// Camp08 native evidence: B731D0 writes widths 4/2/2/4/1/4. The first
/// property was FFFFFFFF before the observed local effect; it must not be
/// narrowed to a server bomb ID. The auxiliary fields remain opaque.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BombReport122 {
    pub property: u32,
    pub row: u16,
    pub column: u16,
    pub reason: u32,
    pub auxiliary: u8,
    pub trailing: u32,
}

pub fn bomb_report122(body: &[u8]) -> io::Result<BombReport122> {
    if body.len() != 17 {
        return Err(io::Error::other("bomb122 exact measured body size"));
    }
    Ok(BombReport122 {
        property: uint(&body[..4], Width::U32)? as u32,
        row: uint(&body[4..6], Width::U16)? as u16,
        column: uint(&body[6..8], Width::U16)? as u16,
        reason: uint(&body[8..12], Width::U32)? as u32,
        auxiliary: uint(&body[12..13], Width::U8)? as u8,
        trailing: uint(&body[13..17], Width::U32)? as u32,
    })
}
/// C2S 122 reason written by the RemoteBomb detonation path `B4C0C0 -> B7A8A0 -> B731D0`.
pub const REMOTE_DETONATION_REASON: u32 = 2;
/// C2S 122 reason written by KR 00967 dart/object early-detonation reports
/// (verified live on CaJJ_Forest07: reason=0, slot=0, delay=96/144 ms).
pub const BOMB_HIT_REASON: u32 = 0;
/// `delay = max(0, 200 - 2 * latency)` on the same path, so it never exceeds 200.
pub const REMOTE_DETONATION_MAX_DELAY: u32 = 200;

/// Static o8 C2S 122 RemoteBomb detonation (`[u32 bomb_id, u16 row, u16 col, u32 reason=2,
/// u8 slot, u32 delay]`). Codec bound only; the server reply is unknown and no
/// service handler consumes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RemoteDetonation122 {
    pub bomb_id: u32,
    pub row: u16,
    pub column: u16,
    pub slot: u8,
    pub delay: u32,
}

pub fn remote_detonation122(body: &[u8]) -> io::Result<RemoteDetonation122> {
    let report = bomb_report122(body)?;
    if report.reason != REMOTE_DETONATION_REASON || report.trailing > REMOTE_DETONATION_MAX_DELAY {
        return Err(io::Error::other("unsupported remote detonation122 shape"));
    }
    Ok(RemoteDetonation122 {
        bomb_id: report.property,
        row: report.row,
        column: report.column,
        slot: report.auxiliary,
        delay: report.trailing,
    })
}

/// KR 00967 C2S 122 early bomb-hit report (`reason=0`, e.g. Dart hitting a bomb).
pub fn bomb_hit122(body: &[u8]) -> io::Result<BombHit108> {
    let report = bomb_report122(body)?;
    let row =
        u8::try_from(report.row).map_err(|_| io::Error::other("unsupported bomb hit122 row"))?;
    let column = u8::try_from(report.column)
        .map_err(|_| io::Error::other("unsupported bomb hit122 column"))?;
    let delay_ms = u16::try_from(report.trailing)
        .map_err(|_| io::Error::other("unsupported bomb hit122 delay"))?;
    if report.reason != BOMB_HIT_REASON {
        return Err(io::Error::other("unsupported bomb hit122 reason"));
    }
    Ok(BombHit108 {
        target_object_id: u16::try_from(report.property).unwrap_or(u16::MAX),
        row,
        column,
        delay_ms,
    })
}

pub fn pickup165(
    context: u8,
    slot: u8,
    row: u8,
    column: u8,
    index: u32,
    kind: u16,
) -> io::Result<Vec<u8>> {
    let mut result = Vec::with_capacity(12);
    for (v, w) in [
        (1, Width::U8),
        (u64::from(context), Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(row), Width::U8),
        (u64::from(column), Width::U8),
        (u64::from(index), Width::U32),
        (u64::from(kind), Width::U16),
        (0, Width::U8),
    ] {
        result.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(result)
}

/// KR 00967 `S->C 165` confirmation for Lucci coin/bag pickups (`item_group`
/// `0x63` / `0x61`, kinds `67..=72 | 77`). Appends the 20-byte `LucciInfo` tail
/// read by `0x00E6340F -> 0x0136D410` and sets byte 11 to `1` (`0x00E63424`)
/// so `0x00B4A230` spawns the floating `LucciPopup` (`+50`, etc.) instead of
/// hitting EOF with `amount == 0`.
pub fn pickup165_lucci(
    context: u8,
    slot: u8,
    row: u8,
    column: u8,
    index: u32,
    kind: u16,
    amount: u32,
) -> io::Result<Vec<u8>> {
    let mut result = Vec::with_capacity(32);
    for (v, w) in [
        (1, Width::U8),
        (u64::from(context), Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(row), Width::U8),
        (u64::from(column), Width::U8),
        (u64::from(index), Width::U32),
        (u64::from(kind), Width::U16),
        (1, Width::U8),
        // LucciInfo (`0x0136D410`): +0x00 display_lucci, +0x04 bonus_kind,
        // +0x08 multiplier (ctor default 1), +0x0C inner_b (0), +0x10 flags (0,
        // bit 3 clear), +0x18 total_lucci, +0x1C total_exp.
        (u64::from(amount), Width::U32),
        (0, Width::U8),
        (1, Width::U8),
        (0, Width::U16),
        (0, Width::U32),
        (u64::from(amount), Width::U32),
        (0, Width::U32),
    ] {
        result.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(result)
}

/// KR 00967 `S->C 164` (`0xA4`, handler `0x00E5F2C0 -> 0x00EA56C0`): pushable-block
/// move confirmation broadcast. Byte 0 must equal the recipient's slot
/// (`0x00E5F354: cmp [ebp - 0x1c], eax`).
pub const BLOCK_MOVE_S2C_OPCODE: u32 = 164;

/// KR 00967 `C->S 123` (`0x7B`, sender `0x00E2E770`): 10-byte pushable-block
/// request queued by `0x00E6F8D9 -> 0x00E2CA40` after >5 push frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockMove123 {
    pub slot: u8,
    pub obj_id: u32,
    pub from_row: u8,
    pub from_col: u8,
    pub to_row: u8,
    pub to_col: u8,
    pub flags: u8,
}

pub fn decode_block_move123(body: &[u8]) -> io::Result<BlockMove123> {
    if body.len() != 10 {
        return Err(io::Error::other("block_move123 requires 10 bytes"));
    }
    let map = io::Error::other;
    Ok(BlockMove123 {
        slot: crate::read_uint(&body[0..1], Width::U8).map_err(map)? as u8,
        obj_id: crate::read_uint(&body[1..5], Width::U32).map_err(map)? as u32,
        from_row: crate::read_uint(&body[5..6], Width::U8).map_err(map)? as u8,
        from_col: crate::read_uint(&body[6..7], Width::U8).map_err(map)? as u8,
        to_row: crate::read_uint(&body[7..8], Width::U8).map_err(map)? as u8,
        to_col: crate::read_uint(&body[8..9], Width::U8).map_err(map)? as u8,
        flags: crate::read_uint(&body[9..10], Width::U8).map_err(map)? as u8,
    })
}

pub fn block_move164(
    recipient_slot: u8,
    obj_id: u32,
    from_row: u8,
    from_col: u8,
    to_row: u8,
    to_col: u8,
    flags: u8,
) -> io::Result<Vec<u8>> {
    let mut result = Vec::with_capacity(10);
    for (v, w) in [
        (u64::from(recipient_slot), Width::U8),
        (u64::from(obj_id), Width::U32),
        (u64::from(from_row), Width::U8),
        (u64::from(from_col), Width::U8),
        (u64::from(to_row), Width::U8),
        (u64::from(to_col), Width::U8),
        (u64::from(flags), Width::U8),
    ] {
        result.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(result)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemUseKind {
    Dart = 143,
    Oxygen = 144,
    Needle = 145,
    Scanner = 146,
    Potion = 147,
    Spring = 148,
    /// Group 27 Ctrl case `119108B -> B4BB40` (`127/sub3` + `127/sub0`).
    Drill = 149,
    /// Group 28 Ctrl case `11910CF -> B4BE10` (`118` flag `0x04` + `127/sub0`).
    RemoteBomb = 150,
    /// Group 29 Ctrl case `11910F8`; shares the 127/sub0 writer (o8 `shield_g29`).
    Shield = 151,
    /// Group 30 Ctrl case `119114A`; sub0 is its only report (o8 `sensor_g30`).
    Sensor = 152,
    Nitro = 153,
    Fuel = 154,
    HollowBomb = 155,
    CookieRoller = 157,
    Bond = 224,
    Trap = 225,
    Pin = 226,
    Banana1 = 227,
    Banana2 = 228,
    Banana3 = 229,
    Banana8 = 230,
}

pub const DART_KIND: u16 = ItemUseKind::Dart as u16;
pub const OXYGEN_KIND: u16 = ItemUseKind::Oxygen as u16;
pub const SCANNER_KIND: u16 = ItemUseKind::Scanner as u16;
pub const POTION_KIND: u16 = ItemUseKind::Potion as u16;
pub const SPRING_KIND: u16 = ItemUseKind::Spring as u16;
pub const NITRO_KIND: u16 = ItemUseKind::Nitro as u16;
pub const FUEL_KIND: u16 = ItemUseKind::Fuel as u16;
pub const HOLLOW_BOMB_KIND: u16 = ItemUseKind::HollowBomb as u16;
pub const COOKIE_ROLLER_KIND: u16 = ItemUseKind::CookieRoller as u16;
pub const BOND_KIND: u16 = ItemUseKind::Bond as u16;
pub const TRAP_KIND: u16 = ItemUseKind::Trap as u16;
pub const PIN_KIND: u16 = ItemUseKind::Pin as u16;
pub const BANANA1_KIND: u16 = ItemUseKind::Banana1 as u16;
pub const BANANA8_KIND: u16 = ItemUseKind::Banana8 as u16;
pub const SHIELD_KIND: u16 = ItemUseKind::Shield as u16;
pub const SENSOR_KIND: u16 = ItemUseKind::Sensor as u16;
pub const DRILL_KIND: u16 = ItemUseKind::Drill as u16;
pub const REMOTE_BOMB_KIND: u16 = ItemUseKind::RemoteBomb as u16;

pub const SPRING_SUBTYPE: u8 = 2;
pub const DRILL_SUBTYPE: u8 = 3;
pub const SHIELD_SUBTYPE: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemUse127 {
    pub slot: u8,
    pub x: u16,
    pub y: u16,
    pub tick: u32,
    /// Common prefix field, not a validated round key.
    pub auxiliary: u32,
    /// Round/floor pickup count consumed (`body[14]`).
    pub count: u8,
    pub kind: ItemUseKind,
    /// Equipped/inventory bag count consumed (`body[17]`, `0x00AEE720`).
    pub bag_count: u8,
    /// Equipped/inventory item id (`body[18..22]`, `0` when `bag_count == 0`, else `[entry + 8]`).
    pub bag_item_id: u32,
}

/// The observed 22-byte C2S 127/sub0 body (Needle CP037, Scanner p93, active/group11 p100b,
/// and equipped/bag quickslot uses proven from KR 00967 `0x00AEE708..0x00AEE85B`).
/// This report does not provide a peer response layout.
pub fn item_use127(body: &[u8]) -> io::Result<ItemUse127> {
    let error = || io::Error::other("unsupported item-use127/sub0 shape");
    if body.len() != 22 || uint(&body[..1], Width::U8)? != 0 {
        return Err(error());
    }
    let count = uint(&body[14..15], Width::U8)? as u8;
    let kind = match uint(&body[15..17], Width::U16)? as u16 {
        DART_KIND => ItemUseKind::Dart,
        OXYGEN_KIND => ItemUseKind::Oxygen,
        145 => ItemUseKind::Needle,
        SCANNER_KIND => ItemUseKind::Scanner,
        POTION_KIND => ItemUseKind::Potion,
        SPRING_KIND => ItemUseKind::Spring,
        DRILL_KIND => ItemUseKind::Drill,
        REMOTE_BOMB_KIND => ItemUseKind::RemoteBomb,
        SHIELD_KIND => ItemUseKind::Shield,
        SENSOR_KIND => ItemUseKind::Sensor,
        NITRO_KIND => ItemUseKind::Nitro,
        FUEL_KIND => ItemUseKind::Fuel,
        HOLLOW_BOMB_KIND => ItemUseKind::HollowBomb,
        COOKIE_ROLLER_KIND => ItemUseKind::CookieRoller,
        BOND_KIND => ItemUseKind::Bond,
        TRAP_KIND => ItemUseKind::Trap,
        PIN_KIND => ItemUseKind::Pin,
        BANANA1_KIND => ItemUseKind::Banana1,
        228 => ItemUseKind::Banana2,
        229 => ItemUseKind::Banana3,
        BANANA8_KIND => ItemUseKind::Banana8,
        _ => return Err(error()),
    };
    let bag_count = uint(&body[17..18], Width::U8)? as u8;
    let bag_item_id = uint(&body[18..22], Width::U32)? as u32;
    // KR 00967 `0x00AEE729`: `bag_item_id` is 0 iff `bag_count == 0`, else `[entry + 8]`.
    if (bag_count == 0) != (bag_item_id == 0) {
        return Err(error());
    }
    // KR 00967 `B4B5A0 -> B4D710` allows Spring `jumpCount` (1..=3); all other active items use 1.
    let total = u16::from(count) + u16::from(bag_count);
    if total != 1 && !((1..=3).contains(&total) && kind == ItemUseKind::Spring) {
        return Err(error());
    }
    Ok(ItemUse127 {
        slot: uint(&body[1..2], Width::U8)? as u8,
        x: uint(&body[2..4], Width::U16)? as u16,
        y: uint(&body[4..6], Width::U16)? as u16,
        tick: uint(&body[6..10], Width::U32)? as u32,
        auxiliary: uint(&body[10..14], Width::U32)? as u32,
        count,
        kind,
        bag_count,
        bag_item_id,
    })
}

/// Measured C2S 138 / S2C 172 9-byte Dart projectile report (E2EB30 / E64570).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dart138 {
    pub world_index: u8,
    pub x_px: u16,
    pub y_px: u16,
    pub dir: u8,
    pub distance_px: u16,
}

pub fn dart138(body: &[u8]) -> io::Result<Dart138> {
    let error = || io::Error::other("unsupported dart138 shape");
    if body.len() != 9 || uint(&body[1..2], Width::U8)? != 0 {
        return Err(error());
    }
    Ok(Dart138 {
        world_index: uint(&body[..1], Width::U8)? as u8,
        x_px: uint(&body[2..4], Width::U16)? as u16,
        y_px: uint(&body[4..6], Width::U16)? as u16,
        dir: uint(&body[6..7], Width::U8)? as u8,
        distance_px: uint(&body[7..9], Width::U16)? as u16,
    })
}

pub fn dart172(dart: Dart138) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(9);
    for (v, w) in [
        (u64::from(dart.world_index), Width::U8),
        (0, Width::U8),
        (u64::from(dart.x_px), Width::U16),
        (u64::from(dart.y_px), Width::U16),
        (u64::from(dart.dir), Width::U8),
        (u64::from(dart.distance_px), Width::U16),
    ] {
        out.extend(super::put(v, w)?);
    }
    Ok(out)
}

/// C2S 108 object-hit report used by darts and other early-detonation paths.
/// The same opcode is used by the lobby map selector, so this decoder is only
/// meaningful while a battle is armed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombHit108 {
    pub target_object_id: u16,
    pub row: u8,
    pub column: u8,
    pub delay_ms: u16,
}

pub fn bomb_hit108(body: &[u8]) -> io::Result<BombHit108> {
    if body.len() != 6 {
        return Err(io::Error::other("unsupported bomb hit108 shape"));
    }
    Ok(BombHit108 {
        target_object_id: uint(&body[..2], Width::U16)? as u16,
        row: uint(&body[2..3], Width::U8)? as u8,
        column: uint(&body[3..4], Width::U8)? as u8,
        delay_ms: uint(&body[4..6], Width::U16)? as u16,
    })
}

/// S2C 138 single bomb state update. State zero carries the opaque native
/// parameter dword and is the authoritative early-detonation notification.
pub fn bomb_state138(id: u16, state: u8, param: u32) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(if state == 0 { 8 } else { 4 });
    out.extend(write_uint(1, Width::U8).map_err(io::Error::other)?);
    out.extend(write_uint(u64::from(id), Width::U16).map_err(io::Error::other)?);
    out.extend(write_uint(u64::from(state), Width::U8).map_err(io::Error::other)?);
    if state == 0 {
        out.extend(write_uint(u64::from(param), Width::U32).map_err(io::Error::other)?);
    }
    Ok(out)
}

/// Measured C2S 139 4-byte Group 11 cell placement report (E781B0 -> E646E0 S2C 173).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaceItem139 {
    pub slot: u8,
    pub kind_flags: u8,
    pub row: u8,
    pub col: u8,
}

impl PlaceItem139 {
    pub fn selector(self) -> u8 {
        self.kind_flags & 0x0f
    }
}

pub fn place_item139(body: &[u8]) -> io::Result<PlaceItem139> {
    if body.len() != 4 {
        return Err(io::Error::other("unsupported place139 shape"));
    }
    Ok(PlaceItem139 {
        slot: uint(&body[..1], Width::U8)? as u8,
        kind_flags: uint(&body[1..2], Width::U8)? as u8,
        row: uint(&body[2..3], Width::U8)? as u8,
        col: uint(&body[3..4], Width::U8)? as u8,
    })
}

/// S2C 173 strips the leading slot byte from C2S 139.
pub fn place_item173(kind_flags: u8, row: u8, col: u8) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(3);
    for v in [kind_flags, row, col] {
        out.extend(super::put(u64::from(v), Width::U8)?);
    }
    Ok(out)
}

/// Measured C2S 126 4-byte Group 11 trigger report (E2E610 -> E63F10 S2C 168).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerItem126 {
    pub world_index: u8,
    pub slot: u8,
    pub row: u8,
    pub col: u8,
}

pub fn trigger_item126(body: &[u8]) -> io::Result<TriggerItem126> {
    if body.len() != 4 {
        return Err(io::Error::other("unsupported trigger126 shape"));
    }
    Ok(TriggerItem126 {
        world_index: uint(&body[..1], Width::U8)? as u8,
        slot: uint(&body[1..2], Width::U8)? as u8,
        row: uint(&body[2..3], Width::U8)? as u8,
        col: uint(&body[3..4], Width::U8)? as u8,
    })
}

pub fn trigger_item168(
    result: u8,
    world_index: u8,
    slot: u8,
    row: u8,
    col: u8,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(5);
    for v in [result, world_index, slot, row, col] {
        out.extend(super::put(u64::from(v), Width::U8)?);
    }
    Ok(out)
}

/// Measured 27-byte C2S 127/sub2 Spring jump report (B4B5A0 -> E86DD0 S2C 170/sub2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spring127 {
    pub slot: u8,
    pub x: u16,
    pub y: u16,
    pub tick: u32,
    pub extra: u32,
    pub row: u8,
    pub col: u8,
    pub packed_step: u8,
}

pub fn spring127(body: &[u8]) -> io::Result<Spring127> {
    let error = || io::Error::other("unsupported spring127/sub2 shape");
    if body.len() != 27
        || uint(&body[..1], Width::U8)? != u64::from(SPRING_SUBTYPE)
        || uint(&body[14..18], Width::U32)? != 9
    {
        return Err(error());
    }
    let raw = super::decode_bytes(&body[18..27])?;
    if raw.len() != 9 || raw[..6] != [24, 4, 0, 0, 0, 0] {
        return Err(error());
    }
    Ok(Spring127 {
        slot: uint(&body[1..2], Width::U8)? as u8,
        x: uint(&body[2..4], Width::U16)? as u16,
        y: uint(&body[4..6], Width::U16)? as u16,
        tick: uint(&body[6..10], Width::U32)? as u32,
        extra: uint(&body[10..14], Width::U32)? as u32,
        row: raw[6],
        col: raw[7],
        packed_step: raw[8],
    })
}

/// S2C 170/sub2 unpacks the serialized blob into 3 plain inline bytes after the 6-byte header.
pub fn spring170(
    slot: u8,
    x: u16,
    y: u16,
    row: u8,
    col: u8,
    packed_step: u8,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(9);
    for (v, w) in [
        (u64::from(SPRING_SUBTYPE), Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(x), Width::U16),
        (u64::from(y), Width::U16),
        (u64::from(row), Width::U8),
        (u64::from(col), Width::U8),
        (u64::from(packed_step), Width::U8),
    ] {
        out.extend(super::put(v, w)?);
    }
    Ok(out)
}

/// Static 31-byte C2S 127/sub3 Drill report (B4BB40 -> E86520 S2C 170/sub3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drill127 {
    pub slot: u8,
    pub x: u16,
    pub y: u16,
    pub tick: u32,
    pub extra: u32,
    pub box_id: u32,
    pub row: u8,
    pub col: u8,
    pub dir: u8,
}

pub fn drill127(body: &[u8]) -> io::Result<Drill127> {
    let error = || io::Error::other("unsupported drill127/sub3 shape");
    if body.len() != 31
        || uint(&body[..1], Width::U8)? != u64::from(DRILL_SUBTYPE)
        || uint(&body[14..18], Width::U32)? != 13
    {
        return Err(error());
    }
    let raw = super::decode_bytes(&body[18..31])?;
    if raw.len() != 13 || raw[..6] != [24, 8, 0, 0, 0, 0] {
        return Err(error());
    }
    Ok(Drill127 {
        slot: uint(&body[1..2], Width::U8)? as u8,
        x: uint(&body[2..4], Width::U16)? as u16,
        y: uint(&body[4..6], Width::U16)? as u16,
        tick: uint(&body[6..10], Width::U32)? as u32,
        extra: uint(&body[10..14], Width::U32)? as u32,
        box_id: u32::from_le_bytes(raw[6..10].try_into().expect("bounded")),
        row: raw[10],
        col: raw[11],
        dir: raw[12],
    })
}

pub fn drill170(drill: Drill127) -> io::Result<Vec<u8>> {
    let mut raw = vec![24, 8, 0, 0, 0, 0];
    raw.extend_from_slice(&drill.box_id.to_le_bytes());
    raw.extend_from_slice(&[drill.row, drill.col, drill.dir]);
    let mut out = Vec::with_capacity(23);
    for (v, w) in [
        (u64::from(DRILL_SUBTYPE), Width::U8),
        (u64::from(drill.slot), Width::U8),
        (u64::from(drill.x), Width::U16),
        (u64::from(drill.y), Width::U16),
        (raw.len() as u64, Width::U32),
    ] {
        out.extend(super::put(v, w)?);
    }
    out.extend(super::encode_bytes(&raw)?);
    Ok(out)
}

/// Static 14-byte C2S 127/sub5 Shield report (B73DC0 -> E86670 S2C 170/sub5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shield127 {
    pub slot: u8,
    pub x: u16,
    pub y: u16,
    pub tick: u32,
    pub extra: u32,
}

pub fn shield127(body: &[u8]) -> io::Result<Shield127> {
    if body.len() != 14 || uint(&body[..1], Width::U8)? != u64::from(SHIELD_SUBTYPE) {
        return Err(io::Error::other("unsupported shield127/sub5 shape"));
    }
    Ok(Shield127 {
        slot: uint(&body[1..2], Width::U8)? as u8,
        x: uint(&body[2..4], Width::U16)? as u16,
        y: uint(&body[4..6], Width::U16)? as u16,
        tick: uint(&body[6..10], Width::U32)? as u32,
        extra: uint(&body[10..14], Width::U32)? as u32,
    })
}

pub fn shield170(slot: u8, x: u16, y: u16) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(6);
    for (v, w) in [
        (u64::from(SHIELD_SUBTYPE), Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(x), Width::U16),
        (u64::from(y), Width::U16),
    ] {
        out.extend(super::put(v, w)?);
    }
    Ok(out)
}

pub const VEHICLE_DISMOUNT_SUBTYPE: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VehicleDismount127 {
    pub slot: u8,
    pub x: u16,
    pub y: u16,
    pub tick: u32,
    /// The trailing client field is not a validated round key.
    pub extra: u32,
}

/// Exact 14-byte C2S 127/sub16 body measured in p97b.
pub fn vehicle_dismount127(body: &[u8]) -> io::Result<VehicleDismount127> {
    if body.len() != 14 || uint(&body[..1], Width::U8)? != u64::from(VEHICLE_DISMOUNT_SUBTYPE) {
        return Err(io::Error::other(
            "unsupported vehicle dismount127/sub16 shape",
        ));
    }
    Ok(VehicleDismount127 {
        slot: uint(&body[1..2], Width::U8)? as u8,
        x: uint(&body[2..4], Width::U16)? as u16,
        y: uint(&body[4..6], Width::U16)? as u16,
        tick: uint(&body[6..10], Width::U32)? as u32,
        extra: uint(&body[10..14], Width::U32)? as u32,
    })
}

/// The peer receives only the six-byte header, without the tick and extra.
pub fn vehicle_dismount170(slot: u8, x: u16, y: u16) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(6);
    for (value, width) in [
        (u64::from(VEHICLE_DISMOUNT_SUBTYPE), Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(x), Width::U16),
        (u64::from(y), Width::U16),
    ] {
        out.extend(super::put(value, width)?);
    }
    Ok(out)
}

pub struct LifeReport127 {
    pub subtype: u8,
    pub slot: u8,
    pub tick: u32,
    /// Death19 contact reported by the victim, not a verified kill.
    pub contact_slot: Option<u8>,
    pub forward: Option<Vec<u8>>,
}
/// Candidate disconnect policy using the measured death19/empty serialized
/// branch. Zero coordinates are explicit forfeit policy, not claimed as
/// authoritative position or a fabricated client report/ACK.
pub fn departure170(slot: u8) -> io::Result<Vec<u8>> {
    if slot >= 8 {
        return Err(io::Error::other("departure slot outside measured bound"));
    }
    let mut out = Vec::new();
    for (v, w) in [
        (19, Width::U8),
        (u64::from(slot), Width::U8),
        (0, Width::U16),
        (0, Width::U16),
    ] {
        out.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    let mut raw = vec![24, 6, 0, 0, 0, 0];
    raw.extend(u32::MAX.to_le_bytes());
    raw.push(0);
    out.extend(write_uint(raw.len() as u64, Width::U32).map_err(io::Error::other)?);
    out.extend(super::encode_bytes(&raw)?);
    Ok(out)
}
// Death drops have a u32 followed by a u8 count and eight bytes per entry.
// This bounds inflation even when the client supplies a size of its own.
const DEATH_HEADER: usize = 5;
const DEATH_ENTRY: usize = 8;
const DEATH_MAX: usize = DEATH_HEADER + u8::MAX as usize * DEATH_ENTRY;
/// KR 00967 `CA.exe` item-table capacity (`0x3e8 = 1000`); `0x011902b0` and
/// `0x01190470` write `[esi + index * 0x14 + ...]` without bounds checks.
const MAX_CLIENT_ITEM_INDEX: u32 = 1_000;

fn death_entries_match(inner: &[u8]) -> bool {
    inner
        .get(DEATH_HEADER - 1)
        .is_some_and(|count| inner.len() == DEATH_HEADER + usize::from(*count) * DEATH_ENTRY)
}

fn death_peer_tail(raw: &[u8], encoded: &[u8]) -> io::Result<(Vec<u8>, Option<u8>)> {
    use flate2::{Decompress, FlushDecompress, Status};

    let error = || io::Error::other("report127 death blob layout");
    let mut inflated = [0; DEATH_MAX + 1];
    let inner = match raw[5] {
        0 => &raw[6..],
        1 if raw.len() >= 10 => {
            let size = u32::from_le_bytes(raw[6..10].try_into().expect("bounded")) as usize;
            if !(DEATH_HEADER..=DEATH_MAX).contains(&size)
                || !(size - DEATH_HEADER).is_multiple_of(DEATH_ENTRY)
            {
                return Err(error());
            }
            let compressed = &raw[10..];
            let mut decoder = Decompress::new(true);
            let status = decoder
                .decompress(compressed, &mut inflated[..=size], FlushDecompress::Finish)
                .map_err(|_| error())?;
            if status != Status::StreamEnd
                || decoder.total_in() != compressed.len() as u64
                || decoder.total_out() != size as u64
            {
                return Err(error());
            }
            &inflated[..size]
        }
        _ => return Err(error()),
    };
    if !death_entries_match(inner) {
        return Err(error());
    }
    // CP037/038: slot of the opponent who touched the bubble. Expiry
    // reports u32::MAX. Never truncate an unknown value into a valid slot.
    let contact = u32::from_le_bytes(inner[..4].try_into().expect("death header"));
    let slot = (contact < 8).then_some(contact as u8);
    if inner[4] == 0 {
        return Ok((encoded.to_vec(), slot));
    }

    // The client writes index/kind/row/column in 127, but the 170 consumer
    // (1403E90) reads row/column/index/kind. Preserve the header and values,
    // and strip any index >= MAX_CLIENT_ITEM_INDEX before relaying to CA.exe.
    let valid: Vec<_> = inner[DEATH_HEADER..]
        .as_chunks::<DEATH_ENTRY>()
        .0
        .iter()
        .copied()
        .filter(|entry| {
            u32::from_le_bytes([entry[0], entry[1], entry[2], entry[3]]) < MAX_CLIENT_ITEM_INDEX
        })
        .collect();
    let inner_len = DEATH_HEADER + valid.len() * DEATH_ENTRY;
    let mut stream = Vec::with_capacity(inner_len + 6);
    stream.push(24);
    stream.extend_from_slice(&((inner_len + 1) as u32).to_le_bytes());
    stream.push(0);
    stream.extend_from_slice(&inner[..4]);
    stream.push(valid.len() as u8);
    for entry in valid {
        stream.extend_from_slice(&entry[6..]);
        stream.extend_from_slice(&entry[..6]);
    }
    let mut tail = super::put(stream.len() as u64, Width::U32)?;
    tail.extend(super::encode_bytes(&stream)?);
    Ok((tail, slot))
}

pub fn report127(body: &[u8]) -> io::Result<LifeReport127> {
    if !(14..=4096).contains(&body.len()) {
        return Err(io::Error::other("report127 bounded prefix"));
    }
    let subtype = uint(&body[..1], Width::U8)? as u8;
    let mut contact_slot = None;
    let forward = if matches!(subtype, 17 | 19) {
        let size = body.len().saturating_sub(18);
        if size < 6
            || (subtype == 17 && size != 14)
            || uint(&body[14..18], Width::U32)? != size as u64
        {
            return Err(io::Error::other("report127 supported blob size"));
        }
        let raw = super::decode_bytes(&body[18..])?;
        if raw[0] != 24
            || u32::from_le_bytes(raw[1..5].try_into().expect("bounded")) as usize != size - 5
            || (subtype == 17 && raw[5] != 0)
        {
            return Err(io::Error::other("report127 supported raw envelope"));
        }
        let mut out = body[..6].to_vec();
        if subtype == 17 {
            out.extend(
                write_uint(
                    u32::from_le_bytes(raw[10..14].try_into().expect("trap size")) as u64,
                    Width::U32,
                )
                .map_err(io::Error::other)?,
            );
        } else {
            let (tail, slot) = death_peer_tail(&raw, &body[14..])?;
            contact_slot = slot;
            out.extend(tail);
        }
        Some(out)
    } else if subtype == 21 {
        if body.len() != 14 {
            return Err(io::Error::other("report21 measured prefix size"));
        }
        Some(body[..6].to_vec())
    } else {
        None
    };
    Ok(LifeReport127 {
        subtype,
        contact_slot,
        slot: uint(&body[1..2], Width::U8)? as u8,
        tick: uint(&body[6..10], Width::U32)? as u32,
        forward,
    })
}

/// Wire `S->C 159` owner byte assigned to PangLand `CGOBombSprinkler` spawns (`p108` `0xE5E8F0`).
pub const SPRINKLER_BOMB_OWNER: u8 = 25;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpaceChangeTile228 {
    pub strings: [Vec<u8>; 4],
    pub danger_time: u32,
    pub danger_alpha: u32,
    pub danger_speed: u32,
    pub danger_color: u32,
    pub cells: Vec<(u32, u32)>,
    pub flag_a: u8,
    pub flag_b: u8,
}

/// Decodes host `C->S 228` tile-change broadcast (`p108` `0x483060` / `CaJJ_Space02`).
pub fn space_change_tile228(body: &[u8]) -> io::Result<SpaceChangeTile228> {
    let err = || io::Error::other("unsupported Space C->S 228 payload");
    let mut at = 0usize;
    let take = |at: &mut usize, n: usize| -> io::Result<&[u8]> {
        let end = at.checked_add(n).ok_or_else(err)?;
        let slice = body.get(*at..end).ok_or_else(err)?;
        *at = end;
        Ok(slice)
    };
    let mut strings = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for slot in &mut strings {
        let len = uint(take(&mut at, 2)?, Width::U16)? as usize;
        if len > 64 {
            return Err(err());
        }
        *slot = super::decode_bytes(take(&mut at, len)?)?;
    }
    let danger_time = uint(take(&mut at, 4)?, Width::U32)? as u32;
    let danger_alpha = uint(take(&mut at, 4)?, Width::U32)? as u32;
    let danger_speed = uint(take(&mut at, 4)?, Width::U32)? as u32;
    let danger_color = uint(take(&mut at, 4)?, Width::U32)? as u32;
    let count = uint(take(&mut at, 4)?, Width::U32)? as usize;
    if !(1..=195).contains(&count) {
        return Err(err());
    }
    let mut cells = Vec::with_capacity(count);
    for _ in 0..count {
        let x = uint(take(&mut at, 4)?, Width::U32)? as u32;
        let y = uint(take(&mut at, 4)?, Width::U32)? as u32;
        if (x != u32::MAX && x >= 15)
            || (y != u32::MAX && y >= 13)
            || (x == u32::MAX && y == u32::MAX)
        {
            return Err(err());
        }
        cells.push((x, y));
    }
    let flag_a = uint(take(&mut at, 1)?, Width::U8)? as u8;
    let flag_b = uint(take(&mut at, 1)?, Width::U8)? as u8;
    if at != body.len() {
        return Err(err());
    }
    Ok(SpaceChangeTile228 {
        strings,
        danger_time,
        danger_alpha,
        danger_speed,
        danger_color,
        cells,
        flag_a,
        flag_b,
    })
}

/// Validates host `C->S 228` and mirrors its exact body as `S->C 350` (`p108` `0xE6A3C0`).
pub fn space_change_tile350(body: &[u8]) -> io::Result<Vec<u8>> {
    space_change_tile228(body)?;
    Ok(body.to_vec())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SprinklerReport148 {
    pub script_source: u32,
    pub x: u16,
    pub y: u16,
    pub power: u8,
    pub damage: u32,
    pub state: u16,
    pub cells: Vec<(u8, u8)>,
}

/// Returns the specific shape failure for a host `C->S 148` report.
///
/// This is deliberately separate from the wire parser's error text so runtime
/// telemetry can identify the bad field without depending on an opaque hash.
pub fn sprinkler148_error_reason(body: &[u8]) -> &'static str {
    if body.len() < 16 {
        return "short_header";
    }
    let count = read_uint(&body[4..5], Width::U8).unwrap_or(u64::MAX) as usize;
    if count > 64 {
        return "count_over_64";
    }
    if body.len() != 16 + 2 * count {
        return "length_mismatch";
    }
    let power = read_uint(&body[9..10], Width::U8).unwrap_or(0) as u8;
    if !(1..=10).contains(&power) {
        return "power_out_of_range";
    }
    for i in 0..count {
        let base = 16 + 2 * i;
        let row = read_uint(&body[base..base + 1], Width::U8).unwrap_or(u64::MAX);
        let col = read_uint(&body[base + 1..base + 2], Width::U8).unwrap_or(u64::MAX);
        if row >= 13 || col >= 15 {
            return "cell_out_of_grid";
        }
    }
    "valid"
}

/// Decodes the fixed header fields even when the cell vector is malformed.
pub fn sprinkler148_header_fields(body: &[u8]) -> Option<(usize, u8, u16, u16, u32, u16)> {
    if body.len() < 16 {
        return None;
    }
    Some((
        uint(&body[4..5], Width::U8).ok()? as usize,
        uint(&body[9..10], Width::U8).ok()? as u8,
        uint(&body[7..9], Width::U16).ok()? as u16,
        uint(&body[5..7], Width::U16).ok()? as u16,
        uint(&body[10..14], Width::U32).ok()? as u32,
        uint(&body[14..16], Width::U16).ok()? as u16,
    ))
}

/// Decodes host `C->S 148` sprinkler bomb request (`p108` `0xE733D0` / `PangLand`).
pub fn sprinkler148(body: &[u8]) -> io::Result<SprinklerReport148> {
    let err = || io::Error::other("unsupported PangLand C->S 148 payload");
    if body.len() < 16 {
        return Err(err());
    }
    let script_source = uint(&body[..4], Width::U32)? as u32;
    let count = uint(&body[4..5], Width::U8)? as usize;
    // KR emits a 16-byte header-only report when a scripted wave has no
    // remaining target cells. It is a valid no-op, not a malformed packet.
    if count > 64 || body.len() != 16 + 2 * count {
        return Err(err());
    }
    let y = uint(&body[5..7], Width::U16)? as u16;
    let x = uint(&body[7..9], Width::U16)? as u16;
    let power = uint(&body[9..10], Width::U8)? as u8;
    if !(1..=10).contains(&power) {
        return Err(err());
    }
    let damage = uint(&body[10..14], Width::U32)? as u32;
    let state = uint(&body[14..16], Width::U16)? as u16;
    let mut cells = Vec::with_capacity(count);
    for i in 0..count {
        let base = 16 + 2 * i;
        let row = uint(&body[base..base + 1], Width::U8)? as u8;
        let col = uint(&body[base + 1..base + 2], Width::U8)? as u8;
        if row >= 13 || col >= 15 {
            return Err(err());
        }
        cells.push((row, col));
    }
    Ok(SprinklerReport148 {
        script_source,
        x,
        y,
        power,
        damage,
        state,
        cells,
    })
}

/// Serializes the 39-byte `S->C 159` sprinkler bomb spawn (`owner = 25`, `p108` `pang-159`).
#[allow(clippy::too_many_arguments)]
pub fn sprinkler_spawn159(
    serial: u32,
    x: u32,
    y: u32,
    row: u8,
    column: u8,
    power: u8,
    damage: u32,
    id: u16,
) -> io::Result<Vec<u8>> {
    if row >= 13 || column >= 15 || !(1..=10).contains(&power) {
        return Err(io::Error::other("unsupported sprinkler spawn159 bounds"));
    }
    let mut out = Vec::with_capacity(39);
    for (v, w) in [
        (0, Width::U8),
        (u64::from(SPRINKLER_BOMB_OWNER), Width::U8),
        (0, Width::U16),
        (u64::from(serial), Width::U32),
        (u64::from(x), Width::U32),
        (u64::from(y), Width::U32),
        (u64::from(row), Width::U8),
        (u64::from(column), Width::U8),
        (u64::from(power), Width::U8),
        (u64::from(damage), Width::U32),
        (0, Width::U8),
        (u64::from(id), Width::U16),
        (0, Width::U16),
        (1, Width::U8),
        (0, Width::U64),
        (0, Width::U8),
        (0, Width::U8),
    ] {
        out.extend(write_uint(v, w).map_err(io::Error::other)?);
    }
    Ok(out)
}

/// KR 00967 `CGOItemBird` (`Game/AirPlaneRenew`) opcodes confirmed statically in
/// `kr-full.exe` dispatcher `0x00e5d3a0`:
/// - `S->C 199` (`0x00e72ec0`): single pass, `flag=0`
/// - `S->C 355` (`0x00e73080`): multi-pass staggered `500ms`, `flag=1`, plays `Wave/PPL_006`
/// - `S->C 662` (`0x00e6a5d0`): single pass `count in 1..=2`, `bird_type==5` spawns `Effect/CAPassFogEffect`
pub const AIRPLANE_DROP_199_OPCODE: u32 = 199;
pub const AIRPLANE_DROP_355_OPCODE: u32 = 355;
pub const AIRPLANE_DROP_662_OPCODE: u32 = 662;

/// Prototype `S->C 149` (`0x95`) tile-state switch for patched LANBoom clients:
/// `u8 row, u8 col, u8 state, u8 play_lucci_sfx`.
/// Stock KR 00967 ignores `S->C 149` safely via dispatcher default path.
pub const TILE_STATE_149_OPCODE: u32 = 149;

pub fn tile_state_149(row: u8, col: u8, state: u8, play_sfx: u8) -> io::Result<Vec<u8>> {
    let mut out = Vec::with_capacity(4);
    out.extend(super::put(u64::from(row), Width::U8)?);
    out.extend(super::put(u64::from(col), Width::U8)?);
    out.extend(super::put(u64::from(state), Width::U8)?);
    out.extend(super::put(u64::from(play_sfx), Width::U8)?);
    Ok(out)
}

/// Encode a KR 00967 `S->C 355` multi-wave airplane item drop payload:
/// `u32 server_time_ms, u8 bird_type (0..=100), u8 pass_count, pass_count * (u8 item_count, item_count * (u16 item_kind, u32 item_index, u8 row, u8 col))`.
pub fn airplane_drop_355(
    server_time_ms: u32,
    bird_type: u8,
    passes: &[&[(u16, u32, u8, u8)]],
) -> io::Result<Vec<u8>> {
    if bird_type > 100 {
        return Err(io::Error::other("airplane_drop_355 bird_type > 100"));
    }
    if passes.is_empty() || passes.len() > u8::MAX as usize {
        return Err(io::Error::other("airplane_drop_355 invalid pass count"));
    }
    let mut out = Vec::new();
    out.extend(super::put(u64::from(server_time_ms), Width::U32)?);
    out.extend(super::put(u64::from(bird_type), Width::U8)?);
    out.extend(super::put(passes.len() as u64, Width::U8)?);
    for pass in passes {
        if pass.is_empty() || pass.len() > 2 {
            return Err(io::Error::other(
                "airplane_drop_355 requires 1..=2 items per pass",
            ));
        }
        out.extend(super::put(pass.len() as u64, Width::U8)?);
        for &(kind, index, row, col) in *pass {
            out.extend(super::put(u64::from(kind), Width::U16)?);
            out.extend(super::put(u64::from(index), Width::U32)?);
            out.extend(super::put(u64::from(row), Width::U8)?);
            out.extend(super::put(u64::from(col), Width::U8)?);
        }
    }
    Ok(out)
}

/// Encode a KR 00967 `S->C 199` / `S->C 662` airplane item drop payload:
/// `u32 server_time_ms, u8 bird_type, u8 count (1..=2), count*(u16 item_kind, u32 item_index, u8 row, u8 col)`.
pub fn airplane_drop(
    server_time_ms: u32,
    bird_type: u8,
    items: &[(u16, u32, u8, u8)],
) -> io::Result<Vec<u8>> {
    if items.is_empty() || items.len() > 2 {
        return Err(io::Error::other("airplane_drop requires 1..=2 items"));
    }
    let mut out = Vec::with_capacity(6 + items.len() * 8);
    out.extend(super::put(u64::from(server_time_ms), Width::U32)?);
    out.extend(super::put(u64::from(bird_type), Width::U8)?);
    out.extend(super::put(items.len() as u64, Width::U8)?);
    for &(kind, index, row, col) in items {
        out.extend(super::put(u64::from(kind), Width::U16)?);
        out.extend(super::put(u64::from(index), Width::U32)?);
        out.extend(super::put(u64::from(row), Width::U8)?);
        out.extend(super::put(u64::from(col), Width::U8)?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captain_contact_distinguishes_opponents_from_expiry() {
        // CP037 race-order, CP038 swapped-fixed, CP036 enemy-no-touch.
        for (payload, expected) in [
            (
                "495aa511a5f696ca5ce396ca539596ca539e96ca558d96c85395a5695a",
                Some(2),
            ),
            (
                "495aa511a5f696ca5cf996ca539596ca539e96ca558d96cb5395a5695a",
                Some(1),
            ),
            (
                "495aa511a5f696ca589c96ca539596ca539e96ca558d693553955a965a",
                None,
            ),
        ] {
            let body: Vec<_> = (0..payload.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&payload[i..i + 2], 16).unwrap())
                .collect();
            let report = report127(&body).unwrap();
            assert_eq!(report.contact_slot, expected);
            assert_eq!(report.forward.unwrap(), [&body[..6], &body[14..]].concat());
        }
        for contact in [0, 7, 8, 256, u32::MAX] {
            let mut raw = vec![24, 6, 0, 0, 0, 0];
            raw.extend(contact.to_le_bytes());
            raw.push(0);
            assert_eq!(
                death_peer_tail(&raw, &[]).unwrap().1,
                (contact <= 7).then_some(contact as u8)
            );
        }
        // Out-of-range drop indices (>= 1000) must be stripped before S->C 170/sub19
        // because CA.exe 0x011902b0 / 0x01190470 do not bounds-check index.
        let mut raw = vec![24, (1 + 5 + 3 * 8) as u8, 0, 0, 0, 0];
        raw.extend(u32::MAX.to_le_bytes());
        raw.push(3);
        for (idx, kind, row, col) in [
            (43u32, 2u16, 7u8, 7u8),
            (2_819_847, 0, 2, 0),
            (1_000, 1, 3, 4),
        ] {
            raw.extend(idx.to_le_bytes());
            raw.extend(kind.to_le_bytes());
            raw.push(row);
            raw.push(col);
        }
        let (tail, slot) = death_peer_tail(&raw, &[]).unwrap();
        assert_eq!(slot, None);
        let stream = crate::kr00967::decode_bytes(&tail[4..]).unwrap();
        assert_eq!(stream[0], 24);
        assert_eq!(u32::from_le_bytes(stream[1..5].try_into().unwrap()), 14);
        assert_eq!(stream[10], 1);
        assert_eq!(&stream[11..], &[7, 7, 43, 0, 0, 0, 2, 0],);
    }

    // p97b Cookie07, docs/evidence/item-families/f1d-vehicles-wine.json.
    const DISMOUNT_HOLD: [u8; 14] = [
        0x4a, 0x5a, 0xa5, 0xc9, 0xa7, 0x6e, 0x96, 0xca, 0x5d, 0xf7, 0x96, 0xca, 0x53, 0x94,
    ];
    const DISMOUNT_FORWARD: [u8; 14] = [
        0x4a, 0x5a, 0xa5, 0xc9, 0xa7, 0x6e, 0x96, 0xca, 0x4f, 0x1c, 0x96, 0xca, 0x53, 0x94,
    ];
    const DISMOUNT_PEER: [u8; 6] = [0x4a, 0x5a, 0xa5, 0xc9, 0xa7, 0x6e];

    #[test]
    fn captured_vehicle_dismount_reports_and_peer_body() {
        for (body, tick) in [(DISMOUNT_HOLD, 3682), (DISMOUNT_FORWARD, 7305)] {
            let dismount = vehicle_dismount127(&body).unwrap();
            assert_eq!(
                dismount,
                VehicleDismount127 {
                    slot: 0,
                    x: 160,
                    y: 519,
                    tick,
                    extra: 1,
                }
            );
            assert_eq!(
                vehicle_dismount170(dismount.slot, dismount.x, dismount.y).unwrap(),
                DISMOUNT_PEER
            );
        }
        assert!(vehicle_dismount127(&DISMOUNT_PEER).is_err());
        assert!(vehicle_dismount127(&[DISMOUNT_FORWARD.as_slice(), &[0]].concat()).is_err());
        let mut wrong_subtype = DISMOUNT_FORWARD;
        wrong_subtype[0] = 0x5a;
        assert!(vehicle_dismount127(&wrong_subtype).is_err());
    }

    // p93 run-2 wire.jsonl, CRC-verified C2S payloads A/430 and B/376.
    const SCANNER_A: [u8; 22] = [
        0x5a, 0x5a, 0xa5, 0x69, 0xa4, 0x0e, 0x96, 0xca, 0x4c, 0x30, 0x96, 0xca, 0x53, 0x97, 0x5b,
        0xa5, 0xfb, 0x5a, 0x96, 0xca, 0x53, 0x95,
    ];
    const SCANNER_B: [u8; 22] = [
        0x5a, 0x5b, 0xa5, 0x5d, 0xa4, 0xde, 0x96, 0xca, 0x4c, 0x44, 0x96, 0xca, 0x53, 0x97, 0x5b,
        0xa5, 0xfb, 0x5a, 0x96, 0xca, 0x53, 0x95,
    ];

    #[test]
    fn captured_scanner_reports_decode_without_peer_layout() {
        for (body, slot, x, y, tick) in
            [(SCANNER_A, 0, 0, 359, 8101), (SCANNER_B, 1, 52, 439, 8145)]
        {
            assert_eq!(
                item_use127(&body).unwrap(),
                ItemUse127 {
                    slot,
                    x,
                    y,
                    tick,
                    auxiliary: 2,
                    count: 1,
                    kind: ItemUseKind::Scanner,
                    bag_count: 0,
                    bag_item_id: 0,
                }
            );
            assert!(report127(&body).unwrap().forward.is_none());
        }
    }

    #[test]
    fn captured_needle_still_decodes_and_bad_item_use_is_rejected() {
        // CP037 Needle consume body, also used by the service life-action tests.
        let needle = [
            0x5a, 0x5a, 0xa5, 0x11, 0xa4, 0x64, 0x96, 0xca, 0x59, 0x35, 0x96, 0xca, 0x53, 0x90,
            0x5b, 0xa5, 0xf8, 0x5a, 0x96, 0xca, 0x53, 0x95,
        ];
        assert_eq!(item_use127(&needle).unwrap().kind, ItemUseKind::Needle);
        for len in 0..SCANNER_A.len() {
            assert!(item_use127(&SCANNER_A[..len]).is_err());
        }
        assert!(item_use127(&[SCANNER_A.as_slice(), &[0]].concat()).is_err());
        for (offset, invalid) in [(0, 0x5b), (14, 0x5a), (16, 0x96), (17, 0x5b), (21, 0x94)] {
            let mut body = SCANNER_A;
            body[offset] = invalid;
            assert!(item_use127(&body).is_err());
        }
        // Live equipped/bag 127/sub0 payloads captured from CaJJ_Factory07 (kr-sysitem-1, 10031, 173).
        let hex = |s: &str| -> Vec<u8> {
            s.as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| u8::from_str_radix(std::str::from_utf8(b).unwrap(), 16).unwrap())
                .collect()
        };
        for (raw, kind, bag_count, bag_item_id) in [
            (
                "5a5aa569a55696ca27bb96ca53935aa5f85b96ca5394",
                ItemUseKind::Needle,
                1,
                1,
            ),
            (
                "5a5aa5c9a5a796ca2a8896ca53975aa5fe5b96ca74ba",
                ItemUseKind::Shield,
                1,
                10031,
            ),
            (
                "5a5aa57da52696ca099a96ca539d5aa5fd5996ca5338",
                ItemUseKind::Spring,
                3,
                173,
            ),
            (
                "5a5aa5d1a55c96ca300a96ca539d5aa5fd5b96ca5338",
                ItemUseKind::Spring,
                1,
                173,
            ),
        ] {
            let parsed = item_use127(&hex(raw)).unwrap();
            assert_eq!(parsed.kind, kind);
            assert_eq!(parsed.count, 0);
            assert_eq!(parsed.bag_count, bag_count);
            assert_eq!(parsed.bag_item_id, bag_item_id);
        }
        // Reject bag_count > 0 with zero bag_item_id, bag_count == 0 with nonzero bag_item_id,
        // and non-Spring total > 1.
        let mut bad_bag_needle = hex("5a5aa569a55696ca27bb96ca53935aa5f85b96ca5394");
        bad_bag_needle[14] = 0x5b; // count=1 + bag_count=1 = 2 for Needle
        assert!(item_use127(&bad_bag_needle).is_err());
        let mut bad_bag_zero_id = hex("5a5aa569a55696ca27bb96ca53935aa5f85b96ca5394");
        bad_bag_zero_id[18..22].copy_from_slice(&[0x96, 0xca, 0x53, 0x95]);
        assert!(item_use127(&bad_bag_zero_id).is_err());
    }

    #[test]
    fn captured_dart_group11_spring_drill_and_shield_codecs() {
        // p100b Dart C2S 138 live payloads
        let dart_left = [0x5a, 0x5a, 0xa5, 0xc9, 0xa7, 0x61, 0x5a, 0xa5, 0xc9];
        let parsed_left = dart138(&dart_left).unwrap();
        assert_eq!(
            parsed_left,
            Dart138 {
                world_index: 0,
                x_px: 160,
                y_px: 520,
                dir: 0,
                distance_px: 160,
            }
        );
        assert_eq!(dart172(parsed_left).unwrap(), dart_left);

        let dart_down = [0x5a, 0x5a, 0xa5, 0xc9, 0xa7, 0x61, 0x59, 0xa5, 0x41];
        let parsed_down = dart138(&dart_down).unwrap();
        assert_eq!(
            parsed_down,
            Dart138 {
                world_index: 0,
                x_px: 160,
                y_px: 520,
                dir: 3,
                distance_px: 40,
            }
        );
        assert_eq!(dart172(parsed_down).unwrap(), dart_down);
        assert!(dart138(&[0x5a, 0x5b, 0xa5, 0xc9, 0xa7, 0x61, 0x59, 0xa5, 0x41]).is_err());
        assert!(dart138(&dart_left[..8]).is_err());

        // p100b Group 11 C2S 139 live payloads
        for (bytes, slot, kind_flags, sel, row, col) in [
            ([0x5a, 0x5b, 0x51, 0x58], 0, 1, 1, 11, 2),
            ([0x5a, 0x5b, 0x56, 0x5d], 0, 1, 1, 12, 7),
            ([0x5a, 0xde, 0x51, 0x5a], 0, 132, 4, 11, 0),
            ([0x5a, 0x59, 0x50, 0x5a], 0, 3, 3, 10, 0),
        ] {
            let p = place_item139(&bytes).unwrap();
            assert_eq!(p.slot, slot);
            assert_eq!(p.kind_flags, kind_flags);
            assert_eq!(p.selector(), sel);
            assert_eq!(p.row, row);
            assert_eq!(p.col, col);
            assert_eq!(
                place_item173(p.kind_flags, p.row, p.col).unwrap(),
                bytes[1..]
            );
        }
        assert!(place_item139(&[0x5a, 0x5b, 0x51]).is_err());

        // Trigger 126 <-> 168 round-trip
        let trig_bytes = [
            super::super::put(0, Width::U8).unwrap()[0],
            super::super::put(1, Width::U8).unwrap()[0],
            super::super::put(11, Width::U8).unwrap()[0],
            super::super::put(2, Width::U8).unwrap()[0],
        ];
        let trig = trigger_item126(&trig_bytes).unwrap();
        assert_eq!(
            trig,
            TriggerItem126 {
                world_index: 0,
                slot: 1,
                row: 11,
                col: 2,
            }
        );
        let reply168 = trigger_item168(1, trig.world_index, trig.slot, trig.row, trig.col).unwrap();
        assert_eq!(reply168.len(), 5);
        assert_eq!(uint(&reply168[0..1], Width::U8).unwrap(), 1);
        assert_eq!(reply168[1..], trig_bytes);

        // p100b Spring 127/sub2 live payload
        let spring_bytes = [
            0x58, 0x5a, 0xa5, 0x41, 0xa4, 0xde, 0x96, 0xca, 0x55, 0xee, 0x96, 0xca, 0x53, 0x9d,
            0x96, 0xca, 0x53, 0x9c, 0x96, 0xca, 0x57, 0x8d, 0x97, 0xc2, 0x53, 0x95, 0x4b,
        ];
        let s = spring127(&spring_bytes).unwrap();
        assert_eq!(
            s,
            Spring127 {
                slot: 0,
                x: 40,
                y: 439,
                tick: 1659,
                extra: 8,
                row: 8,
                col: 1,
                packed_step: 17,
            }
        );
        let s170 = spring170(s.slot, s.x, s.y, s.row, s.col, s.packed_step).unwrap();
        assert_eq!(s170.len(), 9);
        assert_eq!(uint(&s170[6..7], Width::U8).unwrap(), 8);
        assert_eq!(uint(&s170[7..8], Width::U8).unwrap(), 1);
        assert_eq!(uint(&s170[8..9], Width::U8).unwrap(), 17);

        // Drill 127/sub3 -> 170/sub3 round-trip
        let mut raw_drill = vec![24, 8, 0, 0, 0, 0];
        raw_drill.extend_from_slice(&0x1122_3344u32.to_le_bytes());
        raw_drill.extend_from_slice(&[5, 6, 2]);
        let mut drill_wire = Vec::new();
        for (v, w) in [
            (u64::from(DRILL_SUBTYPE), Width::U8),
            (1, Width::U8),
            (120, Width::U16),
            (240, Width::U16),
            (555, Width::U32),
            (3, Width::U32),
            (raw_drill.len() as u64, Width::U32),
        ] {
            drill_wire.extend(super::super::put(v, w).unwrap());
        }
        drill_wire.extend(super::super::encode_bytes(&raw_drill).unwrap());
        let d = drill127(&drill_wire).unwrap();
        assert_eq!(d.box_id, 0x1122_3344);
        assert_eq!((d.row, d.col, d.dir), (5, 6, 2));
        let d170 = drill170(d).unwrap();
        assert_eq!(d170[..6], drill_wire[..6]);
        assert_eq!(d170[6..], drill_wire[14..]);

        // Shield 127/sub5 -> 170/sub5 round-trip
        let mut shield_wire = Vec::new();
        for (v, w) in [
            (u64::from(SHIELD_SUBTYPE), Width::U8),
            (0, Width::U8),
            (80, Width::U16),
            (160, Width::U16),
            (999, Width::U32),
            (1, Width::U32),
        ] {
            shield_wire.extend(super::super::put(v, w).unwrap());
        }
        let sh = shield127(&shield_wire).unwrap();
        assert_eq!(
            (sh.slot, sh.x, sh.y, sh.tick, sh.extra),
            (0, 80, 160, 999, 1)
        );
        assert_eq!(shield170(sh.slot, sh.x, sh.y).unwrap(), shield_wire[..6]);

        // p100b live 127/sub0 payloads for Dart 143, Bond 224, Pin 226, Banana1 227, Spring 148
        let live_sub0 = [
            (
                [
                    0x5a, 0x5a, 0xa5, 0xff, 0xa7, 0x6e, 0x96, 0xca, 0x55, 0x2f, 0x96, 0xca, 0x53,
                    0x97, 0x5b, 0xa5, 0xe6, 0x5a, 0x96, 0xca, 0x53, 0x95,
                ],
                ItemUseKind::Dart,
            ),
            (
                [
                    0x5a, 0x5a, 0xa5, 0x39, 0xa4, 0xb6, 0x96, 0xca, 0x5f, 0x11, 0x96, 0xca, 0x53,
                    0x97, 0x5b, 0xa5, 0x89, 0x5a, 0x96, 0xca, 0x53, 0x95,
                ],
                ItemUseKind::Bond,
            ),
            (
                [
                    0x5a, 0x5a, 0xa5, 0x69, 0xa4, 0xb6, 0x96, 0xca, 0x5d, 0x69, 0x96, 0xca, 0x53,
                    0x97, 0x5b, 0xa5, 0x8b, 0x5a, 0x96, 0xca, 0x53, 0x95,
                ],
                ItemUseKind::Pin,
            ),
            (
                [
                    0x5a, 0x5a, 0xa5, 0x69, 0xa4, 0xde, 0x96, 0xca, 0x43, 0xac, 0x96, 0xca, 0x53,
                    0x97, 0x5b, 0xa5, 0x8a, 0x5a, 0x96, 0xca, 0x53, 0x95,
                ],
                ItemUseKind::Banana1,
            ),
            (
                [
                    0x5a, 0x5a, 0xa5, 0x41, 0xa4, 0xde, 0x96, 0xca, 0x55, 0xee, 0x96, 0xca, 0x53,
                    0x9d, 0x5b, 0xa5, 0xfd, 0x5a, 0x96, 0xca, 0x53, 0x95,
                ],
                ItemUseKind::Spring,
            ),
            // Live Cemetery05 Spring 127/sub0 (qa1227-beta-v3): body[14]=0x59 (count=3).
            (
                [
                    0x5a, 0x5b, 0xa4, 0x29, 0xa5, 0x4e, 0x96, 0xca, 0x50, 0x00, 0x96, 0xca, 0x53,
                    0x9d, 0x59, 0xa5, 0xfd, 0x5a, 0x96, 0xca, 0x53, 0x95,
                ],
                ItemUseKind::Spring,
            ),
        ];
        for (bytes, expected) in live_sub0 {
            assert_eq!(item_use127(&bytes).unwrap().kind, expected);
        }
    }

    #[test]
    fn captured_space228_and_pangland148_159_codecs() {
        // p108 CaJJ_Space02 run space-dual, C->S 228 seq 175 -> exact mirror S->C 350.
        let space228 = [
            0xa5, 0x64, 0xf3, 0xa6, 0x3a, 0xe1, 0xe5, 0x95, 0x65, 0xa6, 0xff, 0xbe, 0x32, 0xe1,
            0x39, 0xa5, 0x6f, 0xf3, 0xa6, 0x3a, 0xe1, 0x95, 0x59, 0xa5, 0x6f, 0xf3, 0xa6, 0x3a,
            0xe1, 0x94, 0x59, 0xa5, 0x6d, 0xfa, 0xa6, 0x32, 0xf3, 0x96, 0xca, 0x54, 0x45, 0x96,
            0xca, 0x53, 0xcf, 0x96, 0xca, 0x53, 0x91, 0x96, 0x35, 0x53, 0x95, 0x96, 0xca, 0x53,
            0x94, 0x69, 0x35, 0xac, 0x6a, 0x96, 0xca, 0x53, 0x95, 0x5b, 0x5a,
        ];
        let parsed228 = space_change_tile228(&space228).unwrap();
        assert_eq!(
            parsed228,
            SpaceChangeTile228 {
                strings: [
                    b"tile36_static".to_vec(),
                    b"tile00".to_vec(),
                    b"tile01".to_vec(),
                    b"fall".to_vec(),
                ],
                danger_time: 2000,
                danger_alpha: 90,
                danger_speed: 4,
                danger_color: 16_711_680,
                cells: vec![(u32::MAX, 0)],
                flag_a: 1,
                flag_b: 0,
            }
        );
        assert_eq!(space_change_tile350(&space228).unwrap(), space228);
        assert!(space_change_tile228(&space228[..66]).is_err());
        let mut extra228 = space228.to_vec();
        extra228.push(0);
        assert!(space_change_tile228(&extra228).is_err());

        // p108 NXCL_PangLand15 (18B) & PangLand03 (28B, 30B) C->S 148 captures.
        let pang_early = [
            0x69, 0x35, 0xac, 0x6a, 0x5b, 0xa5, 0xdb, 0xa4, 0x75, 0x5b, 0x96, 0xca, 0x53, 0x94,
            0xa5, 0x6a, 0x5a, 0x5b,
        ];
        assert_eq!(
            sprinkler148(&pang_early).unwrap(),
            SprinklerReport148 {
                script_source: u32::MAX,
                x: 284,
                y: 178,
                power: 1,
                damage: 1,
                state: 3,
                cells: vec![(0, 1)],
            }
        );

        let pang_repeat_6 = [
            0x69, 0x35, 0xac, 0x6a, 0x5c, 0xa5, 0x78, 0xa4, 0x4b, 0x5b, 0x96, 0xca, 0x53, 0x94,
            0xa5, 0x6a, 0x5d, 0x5e, 0x51, 0x57, 0x56, 0x50, 0x5d, 0x51, 0x5a, 0x5f, 0x59, 0x5b,
        ];
        assert_eq!(
            sprinkler148(&pang_repeat_6).unwrap().cells,
            vec![(7, 4), (11, 13), (12, 10), (7, 11), (0, 5), (3, 1)]
        );

        let pang_repeat_7 = [
            0x69, 0x35, 0xac, 0x6a, 0x5d, 0xa5, 0x78, 0xa4, 0x4b, 0x58, 0x96, 0xca, 0x53, 0x94,
            0xa5, 0x6a, 0x5f, 0x5d, 0x5d, 0x53, 0x5d, 0x50, 0x5d, 0x5f, 0x56, 0x52, 0x56, 0x5e,
            0x5b, 0x5e,
        ];
        let parsed_7 = sprinkler148(&pang_repeat_7).unwrap();
        assert_eq!(parsed_7.power, 2);
        assert_eq!(parsed_7.cells.len(), 7);
        assert!(sprinkler148(&pang_early[..17]).is_err());

        assert_eq!(sprinkler148_error_reason(&[0; 15]), "short_header");
        let mut zero_count = vec![0; 16];
        zero_count[4] = 0x5a;
        zero_count[9] = 0x5b;
        assert_eq!(sprinkler148_error_reason(&zero_count), "valid");
        let mut too_many = vec![0; 16];
        too_many[4] = 65 ^ 0x5a;
        assert_eq!(sprinkler148_error_reason(&too_many), "count_over_64");
        let mut wrong_len = vec![0; 16];
        wrong_len[4] = 2 ^ 0x5a;
        assert_eq!(sprinkler148_error_reason(&wrong_len), "length_mismatch");
        let mut bad_power = vec![0; 18];
        bad_power[4] = 1 ^ 0x5a;
        assert_eq!(sprinkler148_error_reason(&bad_power), "power_out_of_range");
        let mut bad_cell = vec![0; 18];
        bad_cell[4] = 1 ^ 0x5a;
        bad_cell[9] = 1 ^ 0x5a;
        bad_cell[16] = 13 ^ 0x5a;
        assert_eq!(sprinkler148_error_reason(&bad_cell), "cell_out_of_grid");

        // Exact 39B body decoded from p108 followup S->C 159 capture (frame seq 115, owner 25, id 901).
        let expected_159 = [
            0x5a, 0x43, 0xa5, 0x69, 0x69, 0x35, 0xac, 0x6a, 0x96, 0xca, 0x53, 0x9f, 0x96, 0xca,
            0x52, 0x80, 0x5d, 0x58, 0x5b, 0x96, 0xca, 0x53, 0x94, 0x5a, 0xa6, 0xec, 0xa5, 0x69,
            0x5b, 0x00, 0x00, 0x00, 0x00, 0x71, 0xb1, 0x85, 0x89, 0x5a, 0x5a,
        ];
        assert_eq!(
            sprinkler_spawn159(u32::MAX, 10, 277, 7, 2, 1, 1, 901).unwrap(),
            expected_159
        );
        assert!(sprinkler_spawn159(u32::MAX, 10, 277, 13, 2, 1, 1, 901).is_err());

        let base175 = rank175_players(&[(0, 0), (1, 1)], 0).unwrap();
        assert_eq!(base175.len(), 302);
        assert_eq!(
            patch_rank175_progression(
                &base175,
                &[(
                    0,
                    RowProgression175 {
                        old_exp_permille: 0,
                        new_exp_permille: 0,
                        level: 0,
                    },
                )],
            )
            .unwrap(),
            base175
        );
        let patched175 = patch_rank175_progression(
            &base175,
            &[
                (
                    0,
                    RowProgression175 {
                        old_exp_permille: 123,
                        new_exp_permille: 1500,
                        level: 2,
                    },
                ),
                (
                    1,
                    RowProgression175 {
                        old_exp_permille: 0,
                        new_exp_permille: 75,
                        level: 1,
                    },
                ),
            ],
        )
        .unwrap();
        assert_eq!(patched175.len(), 302);
        let stream = crate::kr00967::decode_bytes(&patched175[4..]).unwrap();
        let row0 = 6 + 16;
        assert_eq!(
            u16::from_le_bytes([stream[row0 + 43], stream[row0 + 44]]),
            123
        );
        assert_eq!(
            u16::from_le_bytes([stream[row0 + 45], stream[row0 + 46]]),
            999
        );
        assert_eq!(
            u16::from_le_bytes([stream[row0 + 47], stream[row0 + 48]]),
            2
        );
        assert_eq!(
            u16::from_le_bytes([stream[row0 + 49], stream[row0 + 50]]),
            2
        );
        let row1 = row0 + 131;
        assert_eq!(
            u16::from_le_bytes([stream[row1 + 43], stream[row1 + 44]]),
            0
        );
        assert_eq!(
            u16::from_le_bytes([stream[row1 + 45], stream[row1 + 46]]),
            75
        );
        assert_eq!(
            u16::from_le_bytes([stream[row1 + 47], stream[row1 + 48]]),
            1
        );
        assert_eq!(
            u16::from_le_bytes([stream[row1 + 49], stream[row1 + 50]]),
            1
        );
        assert!(
            patch_rank175_progression(
                &base175,
                &[(
                    2,
                    RowProgression175 {
                        old_exp_permille: 0,
                        new_exp_permille: 0,
                        level: 1
                    }
                )]
            )
            .is_err()
        );
    }

    #[test]
    fn contact_kills_follow_sparse_slots_through_payout() {
        let base = rank175_players(&[(5, 3), (1, 0), (3, 0)], 3).unwrap();
        let saves = [0, 0, 0, 1, 0, 0, 0, 0];
        let result = patch_rank175_scores(&base, &[5, 5], &saves).unwrap();
        let paid = patch_rank175_result(
            &result,
            &[],
            &[(
                5,
                RowReward175 {
                    peer_progress: None,
                    exp: 100,
                    lucci: 100,
                    exp_permille: 50,
                },
            )],
        )
        .unwrap();
        let stream = crate::kr00967::decode_bytes(&paid[4..]).unwrap();
        assert_eq!(&stream[23 + 5..23 + 8], &[2, 0, 0]);
        assert_eq!(&stream[155 + 5..155 + 8], &[2, 0, 1]);
        assert_eq!(&stream[287 + 5..287 + 8], &[1, 2, 0]);
        assert_eq!(stream[287 + 69], 100);
        assert!(patch_rank175_scores(&base, &[2], &saves).is_err());
        assert!(patch_rank175_scores(&base, &[255], &saves).is_err());
        assert!(patch_rank175_scores(&base, &[], &[1; 8]).is_err());
    }

    #[test]
    fn result_awards_follow_sparse_slots_and_leave_rank_and_progress_intact() {
        let base = rank175_players(&[(5, 3), (1, 0)], 3).unwrap();
        let win = RowReward175 {
            peer_progress: None,
            exp: 150,
            lucci: 500,
            exp_permille: 250,
        };
        let loss = RowReward175 {
            peer_progress: None,
            exp: 50,
            lucci: 100,
            exp_permille: 75,
        };
        let result = patch_rank175_result(&base, &[], &[(5, win), (2, win), (1, loss)]).unwrap();
        let mut stream = crate::kr00967::decode_bytes(&result[4..]).unwrap();
        for (row, exp, gold, fraction) in [(23, 50u16, 100u32, 75u16), (157, 150, 500, 250)] {
            assert_eq!(&stream[row + 67..row + 69], &exp.to_le_bytes());
            assert_eq!(&stream[row + 69..row + 73], &gold.to_le_bytes());
            assert_eq!(&stream[row + 74..row + 76], &fraction.to_le_bytes());
            assert_eq!(&stream[row + 80..row + 84], &gold.to_le_bytes());
            stream[row + 67..row + 73].fill(0);
            stream[row + 74..row + 76].fill(0);
            stream[row + 80..row + 84].fill(0);
        }
        assert_eq!(stream, crate::kr00967::decode_bytes(&base[4..]).unwrap());
    }

    #[test]
    fn timed_draw_uses_draw_rank_without_changing_all_dead_rank() {
        let roster = [(0, 0), (1, 1)];
        let draw = rank175_draw_players(&roster).unwrap();
        let all_dead = rank175_all_dead_players(&roster).unwrap();
        assert_eq!(draw.len(), all_dead.len());
        assert_ne!(draw, all_dead);
    }

    #[test]
    fn coop_victory_rank175_assigns_rank_one_to_all_coop_players() {
        let win175 = rank175_coop_victory_players(&[(0, 0), (1, 0)], true).unwrap();
        let lose175 = rank175_coop_all_dead_players(&[(0, 0), (1, 0)]).unwrap();
        assert_eq!(win175.len(), 302);
        assert_eq!(win175.len(), lose175.len());
        let stream = crate::kr00967::decode_bytes(&win175[4..]).unwrap();
        let row0 = 6 + 16;
        let row1 = row0 + 131;
        assert_eq!(stream[row0], 1);
        assert_eq!(stream[row0 + 5], 1);
        assert_eq!(stream[row1], 1);
        assert_eq!(stream[row1 + 5], 1);
        assert!(rank175_coop_victory_players(&[(0, 0)], true).is_err());
        assert!(rank175_coop_victory_players(&[(0, 0), (1, 1)], true).is_err());
        assert!(rank175_coop_victory_players(&[(0, 0), (0, 0)], true).is_err());
    }

    #[test]
    fn coop_victory_rank175_downgrades_to_win_when_a_teammate_died() {
        let body = rank175_coop_victory_players(&[(0, 0), (1, 0)], false).unwrap();
        let stream = crate::kr00967::decode_bytes(&body[4..]).unwrap();
        let row0 = 6 + 16;
        let row1 = row0 + 131;
        assert_eq!(stream[row0 + 5], 0);
        assert_eq!(stream[row1 + 5], 0);
    }

    #[test]
    fn block_move123_and_164_round_trip() {
        let mut req_bytes = block_move164(0, 0x1234_5678, 1, 4, 2, 4, 3).unwrap();
        assert_eq!(req_bytes.len(), 10);
        // Verify KR 00967 masked BE wire encoding (`U8 ^ 0x5A`, `U32 BE ^ 0x96CA5395`)
        assert_eq!(req_bytes[0], 0x5a);
        assert_eq!(
            &req_bytes[1..5],
            &(0x1234_5678u32 ^ 0x96ca_5395).to_be_bytes()
        );
        assert_eq!(
            req_bytes[5..10],
            [1 ^ 0x5a, 4 ^ 0x5a, 2 ^ 0x5a, 4 ^ 0x5a, 3 ^ 0x5a]
        );
        let req = decode_block_move123(&req_bytes).unwrap();
        assert_eq!(req.slot, 0);
        assert_eq!(req.obj_id, 0x1234_5678);
        assert_eq!((req.from_row, req.from_col), (1, 4));
        assert_eq!((req.to_row, req.to_col), (2, 4));
        assert_eq!(req.flags, 3);
        let reply = block_move164(
            1,
            req.obj_id,
            req.from_row,
            req.from_col,
            req.to_row,
            req.to_col,
            req.flags,
        )
        .unwrap();
        req_bytes[0] = 1 ^ 0x5a;
        assert_eq!(reply, req_bytes);
        assert!(decode_block_move123(&[0u8; 9]).is_err());
    }

    #[test]
    fn bomb_hit108_and_state138_use_measured_shapes() {
        let body = [
            write_uint(540, Width::U16).unwrap(),
            write_uint(6, Width::U8).unwrap(),
            write_uint(5, Width::U8).unwrap(),
            write_uint(96, Width::U16).unwrap(),
        ]
        .concat();
        assert_eq!(
            bomb_hit108(&body).unwrap(),
            BombHit108 {
                target_object_id: 540,
                row: 6,
                column: 5,
                delay_ms: 96,
            }
        );
        assert!(bomb_hit108(&body[..5]).is_err());
        assert_eq!(
            bomb_state138(540, 0, 0).unwrap(),
            [
                write_uint(1, Width::U8).unwrap(),
                write_uint(540, Width::U16).unwrap(),
                write_uint(0, Width::U8).unwrap(),
                write_uint(0, Width::U32).unwrap(),
            ]
            .concat()
        );
        assert_eq!(
            bomb_state138(540, 1, 0).unwrap(),
            [
                write_uint(1, Width::U8).unwrap(),
                write_uint(540, Width::U16).unwrap(),
                write_uint(1, Width::U8).unwrap(),
            ]
            .concat()
        );
    }

    #[test]
    fn airplane_drop_encodes_kr_00967_layout() {
        let body = airplane_drop(5_000, 0, &[(0, 5001, 6, 5), (1, 5002, 6, 7)]).unwrap();
        assert_eq!(body.len(), 4 + 1 + 1 + 2 * (2 + 4 + 1 + 1));
        assert_eq!(crate::read_uint(&body[0..4], Width::U32).unwrap(), 5_000);
        assert_eq!(crate::read_uint(&body[4..5], Width::U8).unwrap(), 0);
        assert_eq!(crate::read_uint(&body[5..6], Width::U8).unwrap(), 2);
        assert_eq!(crate::read_uint(&body[6..8], Width::U16).unwrap(), 0);
        assert_eq!(crate::read_uint(&body[8..12], Width::U32).unwrap(), 5001);
        assert_eq!(crate::read_uint(&body[12..13], Width::U8).unwrap(), 6);
        assert_eq!(crate::read_uint(&body[13..14], Width::U8).unwrap(), 5);
        assert!(airplane_drop(5_000, 0, &[]).is_err());
        assert!(airplane_drop(5_000, 0, &[(0, 1, 1, 1), (0, 2, 1, 2), (0, 3, 1, 3)]).is_err());
        let p0 = [(0u16, 5001u32, 6u8, 5u8)];
        let p1 = [(1u16, 5002u32, 6u8, 7u8)];
        let body355 = airplane_drop_355(7_000, 0, &[&p0, &p1]).unwrap();
        assert_eq!(body355.len(), 6 + (1 + 8) * 2);
        assert_eq!(crate::read_uint(&body355[0..4], Width::U32).unwrap(), 7_000);
        assert_eq!(crate::read_uint(&body355[4..5], Width::U8).unwrap(), 0);
        assert_eq!(crate::read_uint(&body355[5..6], Width::U8).unwrap(), 2);
        assert_eq!(crate::read_uint(&body355[6..7], Width::U8).unwrap(), 1);
        assert_eq!(crate::read_uint(&body355[7..9], Width::U16).unwrap(), 0);
        assert_eq!(crate::read_uint(&body355[9..13], Width::U32).unwrap(), 5001);
        assert_eq!(crate::read_uint(&body355[13..14], Width::U8).unwrap(), 6);
        assert_eq!(crate::read_uint(&body355[14..15], Width::U8).unwrap(), 5);
        assert!(airplane_drop_355(7_000, 101, &[&p0]).is_err());
        assert!(airplane_drop_355(7_000, 0, &[]).is_err());
    }

    #[test]
    fn rank175_players_outcome_distinguishes_win_and_perfect() {
        let row5 = |body: &[u8], slot: usize| -> u8 {
            let stream = crate::kr00967::decode_bytes(&body[4..]).unwrap();
            let mut pos = 6 + 16;
            for s in 0..16 {
                match stream[pos] {
                    1 => {
                        if s == slot {
                            return stream[pos + 5];
                        }
                        pos += 131;
                    }
                    0 => pos += 1,
                    other => panic!("unexpected row tag {other}"),
                }
            }
            panic!("slot {slot} missing");
        };
        let roster = [(0, 0), (1, 1), (2, 0), (3, 1)];
        let normal = rank175_players_outcome(&roster, 0, false).unwrap();
        let perfect = rank175_players_outcome(&roster, 0, true).unwrap();
        let draw = rank175_draw_players(&roster).unwrap();
        assert_eq!((row5(&normal, 0), row5(&normal, 2)), (0, 0));
        assert_eq!((row5(&normal, 1), row5(&normal, 3)), (2, 2));
        assert_eq!((row5(&perfect, 0), row5(&perfect, 2)), (1, 1));
        assert_eq!((row5(&perfect, 1), row5(&perfect, 3)), (2, 2));
        assert_eq!(rank175_players(&roster, 0).unwrap(), perfect);
        assert_eq!(row5(&draw, 0), 3);
    }
}
