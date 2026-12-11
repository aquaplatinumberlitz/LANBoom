//! CP226/227 room selection carriers. These bytes identify a requested public
//! tuple; only the service can authorize its account, room, membership and epoch.
use super::{decode_bytes, encode_bytes, put, uint};
use crate::Width;
use std::io;

/// Room modes that take the one-team `(1, 1)` diagnostic threshold branch.
pub const COOP_DIAGNOSTIC_ROOM_MODES: &[u8] =
    &[6, 14, 16, 17, 18, 19, 21, 22, 27, 32, 33, 36, 39, 43];

pub fn is_coop_diagnostic_room_mode(mode: u8) -> bool {
    COOP_DIAGNOSTIC_ROOM_MODES.contains(&mode)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinSelection {
    pub session: u16,
    pub room_id: u32,
}

/// Modes from the P465 + Wave 3B/4 solo scope (`AIBattleSeason2` `33`, `HiddenCatch` `28/29/31`).
/// Tutorial additionally needs a solo map game type; the server must apply its explicit map policy.
pub const fn is_solo_start_room_mode(mode: u8) -> bool {
    matches!(
        mode,
        14 | 15 | 16 | 17 | 19 | 22 | 28 | 29 | 31 | 32 | 33 | 39
    )
}

pub const fn is_solo_game_type(game_type: u16) -> bool {
    matches!(
        game_type,
        89..=99 | 107 | 116 | 118 | 121 | 124 | 127 | 129 | 131 | 132 | 134 | 136 | 155 | 178
    )
}

/// Exact measured empty-password branch (`character == 5`). Existing callers stay strict.
pub fn join82_selection(body: &[u8]) -> io::Result<JoinSelection> {
    if body.len() != 11 {
        return Err(io::Error::other("unsupported join82 length"));
    }
    let mut tail = &body[6..];
    let password = super::room_string(&mut tail)?;
    if !password.is_empty() {
        return Err(io::Error::other("passworded join82 requires opt-in"));
    }
    if tail.len() != 3 || uint(&tail[..1], Width::U8)? != 1 || uint(&tail[1..], Width::U16)? != 5 {
        return Err(io::Error::other("unsupported measured join82 suffix"));
    }
    Ok(JoinSelection {
        session: uint(&body[..2], Width::U16)? as u16,
        room_id: uint(&body[2..6], Width::U32)? as u32,
    })
}

/// Full `C->S 82`:
/// - Room-list click (`0x0082EA8F`): `u16 session`, `u32 room_id`, `room_string password`,
///   `u8 local_player_count` (`1..=2`), `local_player_count * u16` character selectors.
/// - Invite / Quick-Join (`0x00811AD0` / `0x00816820` when `0x1220520() == 1`): inserts `u8(1)`
///   (`0x5b`) immediately before `room_string password`.
pub fn join82_with_password(body: &[u8]) -> io::Result<(JoinSelection, Vec<u8>)> {
    if body.len() < 11 {
        return Err(io::Error::other("unsupported join82 length"));
    }
    let mut tail = &body[6..];
    if tail.first().is_some_and(|&b| b == 0x5b) && body.len() >= 12 {
        tail = &tail[1..];
    }
    let password = super::room_string(&mut tail)?;
    let Some(first) = tail.get(..1) else {
        return Err(io::Error::other("unsupported measured join82 suffix"));
    };
    let local_count = uint(first, Width::U8)? as usize;
    if !(1..=2).contains(&local_count) || tail.len() != 1 + 2 * local_count {
        return Err(io::Error::other("unsupported measured join82 suffix"));
    }
    for chunk in tail[1..].as_chunks::<2>().0 {
        let ch = uint(chunk, Width::U16)?;
        if ch > 255 && ch != 0x1fff {
            return Err(io::Error::other("unsupported join82 character selector"));
        }
    }
    Ok((
        JoinSelection {
            session: uint(&body[..2], Width::U16)? as u16,
            room_id: uint(&body[2..6], Width::U32)? as u32,
        },
        password,
    ))
}

/// CP017 successful create86: only the measured session field is projected.
/// The following u32 and remaining bytes stay opaque; it is not a room ID echo.
pub fn create86_session(template: &[u8], session: u16) -> io::Result<Vec<u8>> {
    if template.len() != 11 || uint(&template[..1], Width::U8)? != 0 {
        return Err(io::Error::other("unsupported successful create86"));
    }
    let mut out = template.to_vec();
    out[1..3].copy_from_slice(&put(u64::from(session), Width::U16)?);
    Ok(out)
}

pub fn create86_room_mode(template: &[u8], mode: u8) -> io::Result<Vec<u8>> {
    if template.len() != 11 || uint(&template[..1], Width::U8)? != 0 {
        return Err(io::Error::other("unsupported successful create86"));
    }
    let mut out = template.to_vec();
    out[8..9].copy_from_slice(&put(u64::from(mode), Width::U8)?);
    Ok(out)
}

/// CP227 successful87 binds session and slot, with the existing opaque tail.
/// Client derives the selected room ID/title from its list row, not this body.
pub fn join87_session(template: &[u8], slot: u8, session: u16) -> io::Result<Vec<u8>> {
    if slot >= 26 || template.len() != 7 || uint(&template[..1], Width::U8)? != 0 {
        return Err(io::Error::other("unsupported successful join87"));
    }
    let mut out = super::room::join87(template, slot)?;
    out[2..4].copy_from_slice(&put(u64::from(session), Width::U16)?);
    Ok(out)
}

pub fn join87_room_mode(template: &[u8], mode: u8) -> io::Result<Vec<u8>> {
    if template.len() != 7 || uint(&template[..1], Width::U8)? != 0 {
        return Err(io::Error::other("unsupported successful join87"));
    }
    let mut out = template.to_vec();
    out[4..5].copy_from_slice(&put(u64::from(mode), Width::U8)?);
    Ok(out)
}

/// Room modes (`0x0135FCB0` in KR 00967) where `Start121` (`0x00DC8852..0x00DC88A8`)
/// reads an 11-byte SuperFighter config struct (`0x006FE030 -> 0x006FE060`:
/// `u32, u8, u8, u8, u8, u16, u8`) immediately before the 26-byte player rows.
pub const SUPERFIGHTER_START121_EXTRA_LEN: usize = 11;

/// Default 11-byte struct from ctor `0x013EB950` (`u32=80000 (0x13880)`, zeros).
pub const SUPERFIGHTER_START121_DEFAULT_EXTRA: [u8; SUPERFIGHTER_START121_EXTRA_LEN] =
    [0x80, 0x38, 0x01, 0x00, 0, 0, 0, 0, 0, 0, 0];

/// `Start121` (`0xDC88B1` / `0x6E842B`) reads `u8 has_stage` (plus `u8 stage` when non-zero)
/// when `room_mode == 16` (`AIBattle` Season 1). `room_mode == 33` (`AIBattleSeason2`) reads `0` extra bytes.
pub const AIBATTLE_S1_START121_DEFAULT_EXTRA: [u8; 1] = [0x00];

pub fn is_superfighter_start121_mode(mode: u8) -> bool {
    matches!(mode, 18 | 21 | 25 | 26 | 39)
}

pub fn start121_mode_extra_len(mode: u8, after_base_rows: &[u8]) -> Option<usize> {
    if is_superfighter_start121_mode(mode) {
        (after_base_rows.len() >= SUPERFIGHTER_START121_EXTRA_LEN)
            .then_some(SUPERFIGHTER_START121_EXTRA_LEN)
    } else if mode == 16 {
        match after_base_rows.first().copied()? {
            0 => Some(1),
            _ => (after_base_rows.len() >= 2).then_some(2),
        }
    } else {
        Some(0)
    }
}

fn default_start121_extra_for_mode(mode: u8) -> &'static [u8] {
    if is_superfighter_start121_mode(mode) {
        &SUPERFIGHTER_START121_DEFAULT_EXTRA
    } else if mode == 16 {
        &AIBATTLE_S1_START121_DEFAULT_EXTRA
    } else {
        &[]
    }
}

pub fn start121_room_mode(body: &[u8], mode: u8) -> io::Result<Vec<u8>> {
    let map = super::start121_map_context(body)?;
    let size = uint(&body[1..5], Width::U32)? as usize;
    let stream_end = 5usize
        .checked_add(size)
        .ok_or_else(|| io::Error::other("unsupported Start map/profile layout"))?;
    if stream_end > body.len() {
        return Err(io::Error::other("unsupported Start map/profile layout"));
    }
    let mut stream = decode_bytes(&body[5..stream_end])?;
    let roomtype = 36usize
        .checked_add(map.name.len())
        .ok_or_else(|| io::Error::other("unsupported Start map/profile layout"))?;
    let base_rows = 43usize
        .checked_add(map.name.len())
        .ok_or_else(|| io::Error::other("unsupported Start map/profile layout"))?;
    if base_rows > stream.len() {
        return Err(io::Error::other("unsupported Start map/profile layout"));
    }
    let prior_extra = start121_mode_extra_len(stream[roomtype], &stream[base_rows..])
        .ok_or_else(|| io::Error::other("unsupported Start map/profile layout"))?;
    let extra_end = base_rows
        .checked_add(prior_extra)
        .ok_or_else(|| io::Error::other("unsupported Start map/profile layout"))?;
    if extra_end > stream.len() {
        return Err(io::Error::other("unsupported Start map/profile layout"));
    }
    stream[roomtype] = mode;
    if super::hidden_catch::is_hidden_catch_room_mode(mode) {
        let idx_pos = 32 + map.name.len();
        stream[idx_pos..idx_pos + 4].copy_from_slice(&0u32.to_le_bytes());
    }
    stream.splice(
        base_rows..extra_end,
        default_start121_extra_for_mode(mode).iter().copied(),
    );
    let inner_len = u32::try_from(stream.len() - 5)
        .map_err(|_| io::Error::other("unsupported Start map/profile layout"))?;
    stream[1..5].copy_from_slice(&inner_len.to_le_bytes());
    let mut out = body[..1].to_vec();
    out.extend(put(stream.len() as u64, Width::U32)?);
    out.extend(encode_bytes(&stream)?);
    out.extend_from_slice(&body[stream_end..]);
    if super::start121_map_context(&out)?.roomtype != mode {
        return Err(io::Error::other("Start room mode projection mismatch"));
    }
    Ok(out)
}

/// CP226 measured deletion branch only: count1=0, count2=1, tag0/session/ID.
/// A zero-row91 did not clear the client list; deletion needs this guarded path.
/// Sending it does not retire the server room or prove stale82 rejection.
pub fn removal90_one(selection: JoinSelection) -> io::Result<Vec<u8>> {
    let mut inner = vec![0];
    inner.extend(selection.session.to_le_bytes());
    inner.extend(selection.room_id.to_le_bytes());
    let mut stream = vec![0x18];
    stream.extend(8u32.to_le_bytes());
    stream.push(0);
    stream.extend(inner);
    let mut body = put(0, Width::U16)?;
    body.extend(put(1, Width::U16)?);
    body.extend(put(stream.len() as u64, Width::U32)?);
    body.extend(encode_bytes(&stream)?);
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    // CP226 actual client82 and CP227 native-accepted87 inputs; provenance in
    // local/research/codex/m7-room-source-r1/wire-vectors.json. No Rust encoder
    // generated these expected bytes. Captures remain local.
    const JOIN_A: &[u8] = &[165, 104, 150, 202, 83, 240, 165, 105, 91, 165, 108];
    const JOIN_B: &[u8] = &[165, 107, 150, 202, 83, 95, 165, 105, 91, 165, 108];
    const REPLY_A: &[u8] = &[90, 90, 165, 104, 90, 90, 90];
    const REPLY_B: &[u8] = &[90, 91, 165, 107, 90, 90, 90];
    const DELETE: &[u8] = &[
        165, 105, 165, 104, 150, 202, 83, 152, 150, 202, 91, 141, 148, 202, 83, 149, 150, 202, 153,
        149, 90,
    ];

    #[test]
    fn captured_selection_tuple_is_preserved_and_not_a_fixed_room_alias() {
        assert_eq!(
            join82_selection(JOIN_A).unwrap(),
            JoinSelection {
                session: 1,
                room_id: 101
            }
        );
        assert_eq!(
            join82_selection(JOIN_B).unwrap(),
            JoinSelection {
                session: 2,
                room_id: 202
            }
        );
        for length in 0..JOIN_A.len() {
            assert!(join82_selection(&JOIN_A[..length]).is_err());
        }
        let mut trailing = JOIN_A.to_vec();
        trailing.push(0);
        assert!(join82_selection(&trailing).is_err());
        for offset in 6..11 {
            let mut malformed = JOIN_A.to_vec();
            malformed[offset] ^= 1;
            assert!(join82_selection(&malformed).is_err());
        }
    }

    #[test]
    fn join82_with_password_accepts_full_game_character_selectors() {
        for character in [0u64, 1, 5, 28, 255, 0x1fff] {
            let mut join = JOIN_A[..9].to_vec();
            join.extend_from_slice(&put(character, Width::U16).unwrap());
            assert_eq!(
                join82_with_password(&join).unwrap(),
                (
                    JoinSelection {
                        session: 1,
                        room_id: 101,
                    },
                    Vec::new(),
                )
            );
        }
        let mut invalid = JOIN_A[..9].to_vec();
        invalid.extend_from_slice(&put(256, Width::U16).unwrap());
        assert!(join82_with_password(&invalid).is_err());
    }
    #[test]
    fn successful_reply_projects_the_native_measured_session_and_slot_only() {
        assert_eq!(join87_session(REPLY_A, 1, 2).unwrap(), REPLY_B);
        assert_eq!(join87_session(REPLY_B, 0, 1).unwrap(), REPLY_A);
        assert!(join87_session(&REPLY_A[..6], 0, 1).is_err());
        assert!(join87_session(REPLY_A, 26, 1).is_err());
        assert!(join87_session(&[0x58], 0, 1).is_err());
        // CP017 measured successful86, preserving the still-opaque u32/tail.
        let baseline = [
            0x5a, 0xa5, 0x68, 0x96, 0xca, 0x53, 0x95, 0x5a, 0x5a, 0x5a, 0x5a,
        ];
        let projected = create86_session(&baseline, 2).unwrap();
        assert_eq!(uint(&projected[1..3], Width::U16).unwrap(), 2);
        assert_eq!(&projected[3..], &baseline[3..]);
        assert_eq!(create86_session(&baseline, 1).unwrap(), baseline);
    }

    #[test]
    fn coop_room_mode_carriers_preserve_shape_and_patch_only_the_mode_byte() {
        let create = [0x5a, 1, 2, 3, 4, 5, 6, 7, 0x52, 9, 10];
        let join = [0x5a, 1, 2, 3, 0x52, 5, 6];
        assert_eq!(create86_room_mode(&create, 8).unwrap(), create);
        assert_eq!(join87_room_mode(&join, 8).unwrap(), join);
        let projected_create = create86_room_mode(&create, 19).unwrap();
        assert_eq!(&projected_create[..8], &create[..8]);
        assert_eq!(&projected_create[9..], &create[9..]);
        assert_eq!(uint(&projected_create[8..9], Width::U8).unwrap(), 19);
        let projected_join = join87_room_mode(&join, 14).unwrap();
        assert_eq!(&projected_join[..4], &join[..4]);
        assert_eq!(&projected_join[5..], &join[5..]);
        assert_eq!(uint(&projected_join[4..5], Width::U8).unwrap(), 14);
    }

    fn start_body(name: &[u8], roomtype: u8) -> Vec<u8> {
        let rows = 43 + name.len();
        let size = rows + 2 * 26;
        let mut stream = vec![0; size];
        stream[0] = 24;
        stream[1..5].copy_from_slice(&((size - 5) as u32).to_le_bytes());
        stream[26..28].copy_from_slice(&7u16.to_le_bytes());
        stream[28..32].copy_from_slice(&(name.len() as u32).to_le_bytes());
        stream[32..32 + name.len()].copy_from_slice(name);
        let name_end = 32 + name.len();
        stream[name_end..name_end + 4].copy_from_slice(&11u32.to_le_bytes());
        stream[name_end + 4] = roomtype;
        stream[rows - 5] = 2;
        for slot in 0..2u8 {
            let row = rows + usize::from(slot) * 26;
            stream[row] = slot;
            stream[row + 2] = slot;
            stream[row + 3..row + 5].copy_from_slice(&u16::from(slot).to_le_bytes());
        }
        let mut body = put(0, Width::U8).unwrap();
        body.extend(put(size as u64, Width::U32).unwrap());
        body.extend(encode_bytes(&stream).unwrap());
        body.extend([0; 18]);
        body
    }

    #[test]
    fn coop_start_room_mode_preserves_envelope_roster_and_prefix() {
        let body = start_body(b"Factory07", 0);
        assert_eq!(start121_room_mode(&body, 0).unwrap(), body);
        let projected = start121_room_mode(&body, 19).unwrap();
        let size = uint(&body[1..5], Width::U32).unwrap() as usize;
        let before = decode_bytes(&body[5..5 + size]).unwrap();
        let after = decode_bytes(&projected[5..5 + size]).unwrap();
        assert_eq!(&before[..45], &after[..45]);
        assert_eq!(&before[46..], &after[46..]);
        assert_eq!(&projected[..5], &body[..5]);
        assert_eq!(&projected[projected.len() - 18..], &body[body.len() - 18..]);
        assert_eq!(
            crate::kr00967::start121_map_context(&projected)
                .unwrap()
                .roomtype,
            19
        );
    }

    #[test]
    fn coop_start_room_mode_inserts_and_strips_superfighter_11_byte_struct() {
        let body = start_body(b"SuperFighter16", 0);
        let sf = start121_room_mode(&body, 18).unwrap();
        let orig_size = uint(&body[1..5], Width::U32).unwrap() as usize;
        let sf_size = uint(&sf[1..5], Width::U32).unwrap() as usize;
        assert_eq!(sf_size, orig_size + SUPERFIGHTER_START121_EXTRA_LEN);
        let orig_stream = decode_bytes(&body[5..5 + orig_size]).unwrap();
        let sf_stream = decode_bytes(&sf[5..5 + sf_size]).unwrap();
        let base_rows = 43 + b"SuperFighter16".len();
        assert_eq!(
            &sf_stream[base_rows..base_rows + SUPERFIGHTER_START121_EXTRA_LEN],
            &SUPERFIGHTER_START121_DEFAULT_EXTRA
        );
        assert_eq!(
            &sf_stream[base_rows + SUPERFIGHTER_START121_EXTRA_LEN..],
            &orig_stream[base_rows..]
        );
        let ctx = crate::kr00967::start121_map_context(&sf).unwrap();
        assert_eq!(ctx.roomtype, 18);
        assert_eq!(ctx.name, b"SuperFighter16");
        assert_eq!(
            crate::kr00967::start121_characters(&sf).unwrap(),
            crate::kr00967::start121_characters(&body).unwrap()
        );
        assert_eq!(start121_room_mode(&sf, 0).unwrap(), body);
    }

    #[test]
    fn coop_room_mode_carriers_reject_truncated_invalid_and_nonzero_results() {
        assert!(create86_room_mode(&[0; 10], 19).is_err());
        assert!(create86_room_mode(&[1; 11], 19).is_err());
        assert!(join87_room_mode(&[0; 6], 19).is_err());
        assert!(join87_room_mode(&[1; 7], 19).is_err());
        let body = start_body(b"Factory07", 0);
        assert!(start121_room_mode(&body[..body.len() - 1], 19).is_err());
        let mut invalid = body;
        invalid[0] = 1;
        assert!(start121_room_mode(&invalid, 19).is_err());
    }
    #[test]
    fn guarded_deletion_matches_the_independently_native_accepted_input() {
        assert_eq!(
            removal90_one(JoinSelection {
                session: 2,
                room_id: 202
            })
            .unwrap(),
            DELETE
        );
    }

    #[test]
    fn join82_with_password_accepts_kr_invite_and_quick_join_prefix_byte() {
        let mut body = put(4, Width::U16).unwrap();
        body.extend(put(12, Width::U32).unwrap());
        body.push(0x5b); // u8(1) prefix emitted by 0x811AD0 / 0x816820
        body.extend(put(4, Width::U16).unwrap());
        body.extend(encode_bytes(b"pass").unwrap());
        body.extend(put(1, Width::U8).unwrap());
        body.extend(put(5, Width::U16).unwrap());
        let (sel, pw) = join82_with_password(&body).unwrap();
        assert_eq!(
            sel,
            JoinSelection {
                session: 4,
                room_id: 12
            }
        );
        assert_eq!(pw, b"pass");
    }

    #[test]
    fn aibattle_s1_vs_s2_and_hiddencatch_start121_modes_roundtrip_cleanly() {
        let body = start_body(b"Fm_AIBtlForest24", 0);
        let s1 = start121_room_mode(&body, 16).unwrap();
        let s2 = start121_room_mode(&s1, 33).unwrap();
        let hc = start121_room_mode(&s2, 31).unwrap();
        let orig_size = uint(&body[1..5], Width::U32).unwrap() as usize;
        assert_eq!(uint(&s1[1..5], Width::U32).unwrap() as usize, orig_size + 1);
        assert_eq!(uint(&s2[1..5], Width::U32).unwrap() as usize, orig_size);
        assert_eq!(uint(&hc[1..5], Width::U32).unwrap() as usize, orig_size);
        assert_eq!(start121_room_mode(&s1, 0).unwrap(), body);
        assert!(is_solo_start_room_mode(33));
        assert!(is_solo_start_room_mode(31));
        assert!(is_solo_start_room_mode(28));
        assert!(is_solo_start_room_mode(29));
    }
}
