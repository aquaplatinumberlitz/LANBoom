use kr_wire::kr00967::{
    COOP_DIAGNOSTIC_ROOM_MODES, create86_room_mode, decode_bytes, encode_bytes,
    is_coop_diagnostic_room_mode, join87_room_mode, start121_map_context, start121_room_mode,
};
use kr_wire::{Width, read_uint, write_uint};

fn start_body(roomtype: u8) -> Vec<u8> {
    let name = b"Factory07";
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
    let mut body = write_uint(0, Width::U8).unwrap();
    body.extend(write_uint(size as u64, Width::U32).unwrap());
    body.extend(encode_bytes(&stream).unwrap());
    body.extend([0; 18]);
    body
}

#[test]
fn unsupported_diagnostic_coop_modes_are_rejected() {
    for mode in [6, 14, 18, 19, 21, 27, 36, 43] {
        assert!(is_coop_diagnostic_room_mode(mode));
        assert!(COOP_DIAGNOSTIC_ROOM_MODES.contains(&mode));
    }
    for mode in [0, 1, 99] {
        assert!(!is_coop_diagnostic_room_mode(mode));
        assert!(!COOP_DIAGNOSTIC_ROOM_MODES.contains(&mode));
    }
}

#[test]
fn none_mode_keeps_create_join_and_start_bytes_identical() {
    let create = [0x5a, 1, 2, 3, 4, 5, 6, 7, 0x52, 9, 10];
    let join = [0x5a, 1, 2, 3, 0x52, 5, 6];
    assert_eq!(create86_room_mode(&create, 8).unwrap(), create);
    assert_eq!(join87_room_mode(&join, 8).unwrap(), join);
    let start = start_body(0);
    assert_eq!(start121_room_mode(&start, 0).unwrap(), start);
}

#[test]
fn popcade_and_mon_diagnostic_modes_project_without_touching_session_map_or_roster() {
    let create = [
        0x5a, 0x82, 0x84, 0x86, 0x88, 0x8a, 0x8c, 0x8e, 0x90, 0x92, 0x94,
    ];
    let join = [0x5a, 0x82, 0x84, 0x86, 0x88, 0x8a, 0x8c];
    let start = start_body(0);
    let original_stream =
        decode_bytes(&start[5..5 + read_uint(&start[1..5], Width::U32).unwrap() as usize]).unwrap();
    for mode in [19, 14, 18] {
        let projected_create = create86_room_mode(&create, mode).unwrap();
        let projected_join = join87_room_mode(&join, mode).unwrap();
        assert_eq!(
            read_uint(&projected_create[8..9], Width::U8).unwrap(),
            u64::from(mode)
        );
        assert_eq!(
            read_uint(&projected_join[4..5], Width::U8).unwrap(),
            u64::from(mode)
        );
        assert_eq!(&projected_create[..8], &create[..8]);
        assert_eq!(&projected_create[9..], &create[9..]);
        assert_eq!(&projected_join[..4], &join[..4]);
        assert_eq!(&projected_join[5..], &join[5..]);

        let projected_start = start121_room_mode(&start, mode).unwrap();
        let projected_stream = decode_bytes(
            &projected_start
                [5..5 + read_uint(&projected_start[1..5], Width::U32).unwrap() as usize],
        )
        .unwrap();
        let roomtype = 36 + b"Factory07".len();
        let base_rows = 43 + b"Factory07".len();
        assert_eq!(projected_stream[roomtype], mode);
        if kr_wire::kr00967::is_superfighter_start121_mode(mode) {
            let orig_inner = u32::from_le_bytes(original_stream[1..5].try_into().unwrap());
            let proj_inner = u32::from_le_bytes(projected_stream[1..5].try_into().unwrap());
            assert_eq!(
                proj_inner,
                orig_inner + kr_wire::kr00967::SUPERFIGHTER_START121_EXTRA_LEN as u32
            );
            assert_eq!(projected_stream[0], original_stream[0]);
            assert_eq!(
                &projected_stream[5..roomtype],
                &original_stream[5..roomtype]
            );
            assert_eq!(
                &projected_stream[roomtype + 1..base_rows],
                &original_stream[roomtype + 1..base_rows]
            );
            assert_eq!(
                &projected_stream
                    [base_rows..base_rows + kr_wire::kr00967::SUPERFIGHTER_START121_EXTRA_LEN],
                &kr_wire::kr00967::SUPERFIGHTER_START121_DEFAULT_EXTRA
            );
            assert_eq!(
                &projected_stream[base_rows + kr_wire::kr00967::SUPERFIGHTER_START121_EXTRA_LEN..],
                &original_stream[base_rows..]
            );
        } else {
            assert_eq!(&projected_stream[..roomtype], &original_stream[..roomtype]);
            assert_eq!(
                &projected_stream[roomtype + 1..],
                &original_stream[roomtype + 1..]
            );
        }
        assert_eq!(start121_map_context(&projected_start).unwrap().map_code, 7);
        assert_eq!(
            start121_map_context(&projected_start)
                .unwrap()
                .dynamic_index,
            11
        );
        assert_eq!(
            &projected_start[projected_start.len() - 18..],
            &start[start.len() - 18..]
        );
    }
}
