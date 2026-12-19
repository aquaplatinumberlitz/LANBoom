//! F6-12: CCFesta (`Lễ Hội Sáng Tạo` / CustomMap Creator Festa) live engine.
//!
//! Verified against `kr-full.exe` (`kr-00967`) IDA symbols:
//! - `CCustomMapFestaMgr` (`0x0059F6C0`, `0x0059FF60`, `0x0059FA40`)
//! - `CLobbySquareLeftSideUI::OnCommand` cmd `2211` (`BtnCCFestaOpen` -> `0x008245F0` -> `C->S 84 [49, 178, 1]`)
//! - `S->C 87` result `15` (`0x00818575` -> `sub_1248870` -> `sub_D7FD30(festa_map_id, 1, 1)`)
//! - `S->C 666` (`sub 33` `P_RES_LOAD_FESTA`, `sub 34` `P_RES_FESTA_MAP_IDX_LIST`,
//!   `sub 35` `CFestaGradeMgr` `CISmartStream`, `sub 36` `P_RES_FESTA_SCHEDULE`,
//!   `sub 37` `P_FESTA_VOTE`, `sub 38` `P_REQ_FESTA_CHANGE_VOTE`)
//! - `C->S 268` (`sub 14` `P_REQ_LOAD_FESTA`, `sub 15` `P_REQ_FESTA_CHANGE_VOTE`, `sub 16` `P_FESTA_VOTE`).

#![deny(unsafe_code)]

use crate::{
    accounts::{Admin, F6CCFestaProfileRow, ItemGrant, Store},
    custom_map_store::{CustomMapPublication, CustomMapStore, ValidatedCustomMap},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    custom_map::{
        CUSTOM_MAP_SCHEMA, CustomMapListEntry, FestaChangeVotePacket, FestaScheduleWindow,
        FestaVotePacket, NativeCustomMap, NativeSpawnGroup, S2C_CUSTOM_MAP_OPCODE,
        S2C_SUB_FESTA_CHANGE_VOTE, S2C_SUB_FESTA_GRADE, S2C_SUB_FESTA_MAP_IDX_LIST,
        S2C_SUB_FESTA_SCHEDULE, S2C_SUB_FESTA_VOTE, S2C_SUB_LOAD_FESTA, encode_festa_grade_res,
        encode_festa_map_idx_list_res, encode_festa_schedule_res, encode_load_festa_res,
    },
    text949x,
};
use std::io;

/// Deterministic positive signed `i32` IDs for curated official CCFesta arenas.
pub const FESTA_CURATED_MAP_IDS: [u32; 3] = [900_001, 900_002, 900_003];

/// Exact `QuickJoin84.words` sent by `CA.exe` `0x008245F0` when clicking `BtnCCFestaOpen`.
pub const FESTA_QUICK_JOIN_WORDS: [u16; 3] = [49, 178, 1];

/// `S->C 87` result code that tells `CA.exe` (`0x00818575`) to auto-create a CCFesta room
/// using a map ID from `P_RES_FESTA_MAP_IDX_LIST` when no open Festa room exists yet.
pub const FESTA_NO_ROOM_CREATE_CODE: u8 = 15;

/// Synthetic `S->C 51` `CSysItem` ID registered with `item_type = 87` (`sub_11CFEC0(0) -> sub_11D0DF0(0, 87)`).
pub const FESTA_VOTE_TICKET_SYS_ID: u32 = 991_020;
pub const FESTA_VOTE_TICKET_SKU: &str = "kr-item-991020";

const FESTA_ADMIN: Admin<'static> = Admin {
    actor: "f6-ccfesta",
    reason: "ccfesta-vote-ticket",
};

#[derive(Clone, Debug)]
struct CuratedFestaSpec {
    id: u32,
    name_vi: &'static str,
    name_en: &'static str,
    creator: &'static str,
    summary_vi: &'static str,
    summary_en: &'static str,
    seed_variant: u8,
}

const CURATED_FESTA_SPECS: [CuratedFestaSpec; 3] = [
    CuratedFestaSpec {
        id: 900_001,
        name_vi: "Lễ Hội Bóng Nước",
        name_en: "Bubble Festa Arena",
        creator: "LANBoom",
        summary_vi: "Đấu trường Lễ Hội Sáng Tạo 15x13 cổ điển!",
        summary_en: "Classic 15x13 Creator Festa battle arena!",
        seed_variant: 0,
    },
    CuratedFestaSpec {
        id: 900_002,
        name_vi: "Đấu Trường Sáng Tạo",
        name_en: "Creator Crossroad",
        creator: "LANBoom",
        summary_vi: "Bản đồ giao lộ đối xứng nhịp độ nhanh!",
        summary_en: "Fast-paced symmetric crossroads Festa map!",
        seed_variant: 1,
    },
    CuratedFestaSpec {
        id: 900_003,
        name_vi: "Mê Cung Lễ Hội",
        name_en: "Festa Labyrinth",
        creator: "LANBoom",
        summary_vi: "Mê cung đặt bom vui nhộn cho Lễ Hội!",
        summary_en: "Fun maze arena built for Creator Festa!",
        seed_variant: 2,
    },
];

pub fn is_curated_festa_map_id(id: u32) -> bool {
    FESTA_CURATED_MAP_IDS.contains(&id)
}

fn build_curated_native_map(
    spec: &CuratedFestaSpec,
    english: bool,
) -> io::Result<(Vec<u8>, ValidatedCustomMap)> {
    const W: u16 = 15;
    const H: u16 = 13;
    let name_str = if english { spec.name_en } else { spec.name_vi };
    let desc_str = if english {
        spec.summary_en
    } else {
        spec.summary_vi
    };
    let name = text949x::encode(name_str)?;
    let desc = text949x::encode(desc_str)?;
    let creator = text949x::encode(spec.creator)?;

    // Build symmetric 15x13 arena with 8 reachable corner/edge spawns and destructible blocks
    let spawns_xy: [[u16; 2]; 8] = [
        [1, 1],
        [13, 11],
        [13, 1],
        [1, 11],
        [7, 1],
        [7, 11],
        [1, 6],
        [13, 6],
    ];
    let mut tile_layers: [Vec<(u16, u16)>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    let norm_tiles = vec![0u16; usize::from(W) * usize::from(H)];

    for y in 0..H {
        for x in 0..W {
            let idx = y * W + x;
            // Base ground tile (layer 0) is required by the native client map
            // loader even though the server's normalized collision grid keeps
            // walkable cells at zero.
            // KR 00967 CustomTileIndexList: Grass01 / Grass00 (not ObjectTable IDs).
            tile_layers[0].push((idx, 8 - idx % 2));
            let near_spawn = spawns_xy
                .iter()
                .any(|&[sx, sy]| sx.abs_diff(x) + sy.abs_diff(y) <= 2);
            if near_spawn {
                continue;
            }
            // Symmetric soft obstacles (layer 1) varying by variant while leaving all spawns connected
            let put_block = match spec.seed_variant {
                0 => {
                    (x % 2 == 0 && y % 2 == 0)
                        && ((1..W - 1).contains(&x) && (1..H - 1).contains(&y))
                }
                1 => (x == 5 || x == 9) && ((3..=9).contains(&y) && y != 6),
                _ => ((x + y) % 3 == 0) && ((2..=12).contains(&x) && (2..=10).contains(&y)),
            };
            if put_block {
                tile_layers[1].push((idx, 1)); // BoxOrange
            }
        }
    }

    let spawn_points: Vec<(u16, u8)> = spawns_xy
        .iter()
        .enumerate()
        .map(|(i, &[x, y])| (y * W + x, i as u8))
        .collect();

    let native = NativeCustomMap {
        version: 2,
        map_name: name.clone(),
        map_desc: desc.clone(),
        dim_a: 1,
        dim_b: 1,
        grid_code: 0x0000_0005, // 15x13 (map code 228)
        width: W,
        height: H,
        palette: vec![0, 1, 2, 3],
        tile_layers,
        spawn_groups: vec![NativeSpawnGroup {
            group_key: 0,
            points: spawn_points,
        }],
        rule_obj_count: 0,
        v2_cells: Vec::new(),
        raw_rule_and_v2_tail: Vec::new(),
    };
    let blob = native.encode_stream()?;
    let normalized = serde_json::to_vec(&serde_json::json!({
        "schema": CUSTOM_MAP_SCHEMA,
        "width": W,
        "height": H,
        "tiles": norm_tiles,
        "spawns": spawns_xy,
    }))
    .map_err(io::Error::other)?;

    let validated = ValidatedCustomMap {
        normalized,
        details: CustomMapPublication {
            name,
            creator,
            summary: desc,
            thumbnail_key: Vec::new(),
            slot: spec.seed_variant,
            pc_arg: 0,
            publish_status: 1,
            publish_words: [0, 0],
            is_kind_1: true,
            load_words: [0, 0],
            load_text: Vec::new(),
        },
    };
    Ok((blob, validated))
}

type FestaOwnedRow = (u32, Vec<u8>, Vec<u8>, Vec<u8>, u32, u32);

#[derive(Clone, Debug, Default)]
pub struct F6CCFestaEngine {
    english: bool,
}

impl F6CCFestaEngine {
    pub fn with_english(english: bool) -> Self {
        Self { english }
    }

    /// Seed the 3 curated official CCFesta 15x13 arenas into `CustomMapStore` (idempotent).
    pub fn ensure_curated_maps(&self, store: &CustomMapStore, now_utc: u64) {
        for spec in &CURATED_FESTA_SPECS {
            if let Ok((blob, validated)) = build_curated_native_map(spec, self.english) {
                let _ = store.seed_festa_native_map(spec.id, blob, validated, now_utc);
            }
        }
    }

    fn obj_packet(player_id: i64, subtype: u32, body: Vec<u8>) -> C4Delivery {
        C4Delivery {
            object_subtype: Some(subtype),
            ..C4Delivery::packet(player_id, S2C_CUSTOM_MAP_OPCODE, body)
        }
    }

    /// Active open schedule window (`2025-01-01` .. `2030-12-31`) that lights up `BtnCCFestaOpen`
    /// (`LỄ HỘI SÁNG TẠO / VÀO NGAY`) & starts its animated gleam sweep in Lobby.
    pub fn active_schedule_packet(player_id: i64) -> io::Result<C4Delivery> {
        let windows = [FestaScheduleWindow {
            start: [2025, 1, 3, 1, 0, 0, 0, 0],
            end: [2030, 12, 2, 31, 23, 59, 59, 0],
        }];
        let body = encode_festa_schedule_res(&windows)?;
        Ok(Self::obj_packet(player_id, S2C_SUB_FESTA_SCHEDULE, body))
    }

    /// List of official Festa map IDs (`S->C 666 sub 34`) used by `CA.exe` `sub_5A4720` when
    /// auto-creating a Festa room on `BtnCCFestaOpen` click.
    pub fn map_idx_list_packet(player_id: i64, extra_ids: &[u32]) -> io::Result<C4Delivery> {
        let mut ids = FESTA_CURATED_MAP_IDS.to_vec();
        for &id in extra_ids {
            if id > 0 && !ids.contains(&id) {
                ids.push(id);
            }
        }
        let body = encode_festa_map_idx_list_res(&ids)?;
        Ok(Self::obj_packet(
            player_id,
            S2C_SUB_FESTA_MAP_IDX_LIST,
            body,
        ))
    }

    /// Push player's persisted Festa Grade & Points (`S->C 666 sub 35` -> `CFestaGradeMgr`).
    pub fn grade_packet(player_id: i64, profile: F6CCFestaProfileRow) -> io::Result<C4Delivery> {
        let body = encode_festa_grade_res(
            0,
            profile.grade,
            profile.points,
            profile.wins,
            profile.play_count,
            profile.play_time_sec,
        )?;
        Ok(Self::obj_packet(player_id, S2C_SUB_FESTA_GRADE, body))
    }

    /// Packets sent automatically on Lobby Enter when `features.ccfesta` is enabled.
    pub fn lobby_enter_packets(
        &self,
        store: &mut Store,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        // Ensure every player receives 1 starter Festa Vote Ticket (`item_type = 87`,
        // idempotent per player) so `CA.exe` `sub_11CFEC0(0)` passes on first Festa vote.
        let starter_key = format!("f6-ccfesta-starter-ticket-{player_id}");
        store
            .admin_grant_item(
                &FESTA_ADMIN,
                player_id,
                FESTA_VOTE_TICKET_SKU,
                ItemGrant::Stackable { max_stack: 99 },
                1,
                &starter_key,
                Some(now_utc),
            )
            .map_err(|_| io::Error::other("Festa starter ticket grant failed"))?;
        let profile = store
            .f6_ccfesta_load_or_init(player_id, now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_load_or_init failed"))?;
        Ok(vec![
            Self::active_schedule_packet(player_id)?,
            Self::map_idx_list_packet(player_id, &[])?,
            Self::grade_packet(player_id, profile)?,
        ])
    }

    /// Handle `C->S 268 sub 14` (`P_REQ_LOAD_FESTA`) -> `S->C 666 sub 33` (`P_RES_LOAD_FESTA`).
    pub fn handle_load_festa(
        &self,
        store: &mut Store,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let profile = store
            .f6_ccfesta_load_or_init(player_id, now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_load_or_init failed"))?;
        // `CA.exe` creates a CEF child for every non-empty Festa card and hardcodes
        // the Nexon thumbnail host.  Offline Wine/headless runs cannot reach that
        // host, leaving the Festa wait modal open forever.  The map-index packet
        // sent on lobby entry is sufficient for Quick Join to choose a curated
        // arena, so return an empty card list in the explicitly headless mode.
        if std::env::var_os("KR_HEADLESS_NO_CEF").is_some() {
            let body = encode_load_festa_res(&[], &[])?;
            return Ok(vec![
                Self::obj_packet(player_id, S2C_SUB_LOAD_FESTA, body),
                Self::grade_packet(player_id, profile)?,
            ]);
        }
        let counts = store
            .f6_ccfesta_vote_counts(now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_vote_counts failed"))?;

        let mut owned: Vec<FestaOwnedRow> = Vec::new();
        for spec in &CURATED_FESTA_SPECS {
            let name_str = if self.english {
                spec.name_en
            } else {
                spec.name_vi
            };
            let sum_str = if self.english {
                spec.summary_en
            } else {
                spec.summary_vi
            };
            let votes = counts.get(&spec.id).copied().unwrap_or(0);
            owned.push((
                spec.id,
                text949x::encode(name_str)?,
                text949x::encode(spec.creator)?,
                text949x::encode(sum_str)?,
                votes,
                0,
            ));
        }
        let entries: Vec<CustomMapListEntry<'_>> = owned
            .iter()
            .map(|(id, name, creator, summary, ma, mb)| CustomMapListEntry {
                id: *id,
                name,
                creator,
                summary,
                metric_a: *ma,
                metric_b: *mb,
                extra: b"",
            })
            .collect();
        let my_votes: Vec<(u32, u8)> = profile
            .voted_map_id
            .map(|m| vec![(m, profile.voted_type.max(1))])
            .unwrap_or_default();
        let body = encode_load_festa_res(&entries, &my_votes)?;
        Ok(vec![
            Self::obj_packet(player_id, S2C_SUB_LOAD_FESTA, body),
            Self::grade_packet(player_id, profile)?,
        ])
    }

    /// Handle `C->S 268 sub 16` (`P_FESTA_VOTE` step 1 check & step 2 commit) -> `S->C 666 sub 37`.
    pub fn handle_vote(
        &self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let mut pkt = FestaVotePacket::decode(body)?;
        let profile = store
            .f6_ccfesta_load_or_init(player_id, now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_load_or_init failed"))?;

        if pkt.step == 1 {
            // Check step (`sub_5A6970` `v15 == 1`):
            // - If player has not voted yet: `can_vote = 1`, `prev_account_sn = 0` -> client prompts confirm -> sends step 2!
            // - If player already voted: `can_vote = 1`, `prev_map_id = old`, `prev_account_sn = 1` -> client prompts change vote!
            pkt.can_vote = 1;
            if let Some(old_map) = profile.voted_map_id {
                pkt.prev_map_id = old_map;
                pkt.prev_account_sn = 1;
            } else {
                pkt.prev_map_id = 0;
                pkt.prev_account_sn = 0;
            }
            let reply = pkt.encode()?;
            return Ok(vec![Self::obj_packet(player_id, S2C_SUB_FESTA_VOTE, reply)]);
        }

        // The client echoes the selected map ID, so do not let an untrusted
        // packet create a vote row for an arbitrary CustomMap.  The Festa
        // selector currently advertises only the curated IDs below; accepting
        // anything else would also make the vote counts endpoint report maps
        // that can never be loaded by the client.
        if !is_curated_festa_map_id(pkt.map_id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unknown CCFesta map",
            ));
        }

        // Step 2: commit atomic vote in SQLite & consume 1 vote ticket (`item_type = 87`)
        let updated = store
            .f6_ccfesta_vote_atomic(player_id, pkt.map_id, 1, now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_vote_atomic failed"))?;
        pkt.step = 2;
        pkt.can_vote = 1;
        pkt.prev_map_id = pkt.map_id;
        let reply = pkt.encode()?;
        let mut out = vec![Self::obj_packet(player_id, S2C_SUB_FESTA_VOTE, reply)];
        out.extend(self.handle_load_festa(store, player_id, now_utc)?);
        let _ = updated;
        Ok(out)
    }

    /// Handle `C->S 268 sub 15` (`P_REQ_FESTA_CHANGE_VOTE`) -> `S->C 666 sub 38`.
    pub fn handle_change_vote(
        &self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let pkt = FestaChangeVotePacket::decode(body)?;
        if !is_curated_festa_map_id(pkt.map_id) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unknown CCFesta map",
            ));
        }
        let _updated = store
            .f6_ccfesta_change_vote_atomic(player_id, pkt.map_id, now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_change_vote_atomic failed"))?;
        let reply = pkt.encode()?;
        let mut out = vec![Self::obj_packet(
            player_id,
            S2C_SUB_FESTA_CHANGE_VOTE,
            reply,
        )];
        out.extend(self.handle_load_festa(store, player_id, now_utc)?);
        Ok(out)
    }

    /// Award Festa Points, advance Grade tier, and grant +1 vote ticket when a match
    /// finishes inside a CCFesta room (`is_festa_map == true`).
    pub fn on_festa_match_finished(
        &self,
        store: &mut Store,
        player_id: i64,
        won: bool,
        duration_sec: u32,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let updated = store
            .f6_ccfesta_record_match(player_id, won, duration_sec, now_utc)
            .map_err(|_| io::Error::other("f6_ccfesta_record_match failed"))?;
        Ok(vec![Self::grade_packet(player_id, updated)?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, TEST_SERIAL};
    use kr_wire::kr00967::{OBJECT_PACKET_MODE, custom_map::CustomMapReply};

    #[test]
    fn curated_native_map_keeps_default_floor_walkable() {
        let table: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../docs/content/client-tables/custom-tile-index-list.json"
        ))
        .unwrap();
        let tiles = &table["entries"][0]["tiles"];
        for spec in &CURATED_FESTA_SPECS {
            let (blob, validated) = build_curated_native_map(spec, false).unwrap();
            let decoded = NativeCustomMap::decode_stream(&blob).unwrap();
            assert_eq!(decoded.tile_layers[0].len(), 15 * 13);
            for &(cell, tile) in &decoded.tile_layers[0] {
                assert_eq!(
                    tiles[usize::from(tile)],
                    if cell % 2 == 0 {
                        "Tile00_Ground/Grass01"
                    } else {
                        "Tile00_Ground/Grass00"
                    }
                );
            }
            assert!(!decoded.block_cells().is_empty());
            for &(_, tile) in &decoded.tile_layers[1] {
                assert_eq!(tiles[usize::from(tile)], "Tile00_Box/BoxOrange");
            }
            let spawns = decoded.unique_spawns();
            assert_eq!(spawns.len(), 8);
            assert!(
                decoded
                    .block_cells()
                    .iter()
                    .all(|&(x, y)| { !spawns.contains(&[u16::from(x), u16::from(y)]) })
            );
            assert!(!validated.normalized.is_empty());
        }
    }

    #[test]
    fn f6_12_ccfesta_schedule_vote_change_and_match_points_persist_across_reopen() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let dir =
            std::env::temp_dir().join(format!("lanboom-f6-12-ccfesta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).unwrap();
        let db_path = dir.join("accounts.sqlite");

        let mut store = Store::open(&db_path).unwrap();
        let admin = Admin {
            actor: "test",
            reason: "f6-12",
        };
        let p = store
            .create_account(
                &admin,
                "festaqa",
                "FestaQA",
                b"test-only-password",
                Some(1_700_000_000),
            )
            .unwrap();
        let engine = F6CCFestaEngine::with_english(false);

        // Existing installations must replace the old box-only floor on startup.
        let maps = CustomMapStore::new(
            dir.join("maps"),
            crate::custom_map_store::CustomMapPolicy {
                enabled: true,
                ..Default::default()
            },
        )
        .unwrap();
        let spec = &CURATED_FESTA_SPECS[0];
        let (blob, validated) = build_curated_native_map(spec, false).unwrap();
        let mut legacy = NativeCustomMap::decode_stream(&blob).unwrap();
        for (_, tile) in &mut legacy.tile_layers[0] {
            *tile = 1;
        }
        maps.seed_festa_native_map(spec.id, legacy.encode_stream().unwrap(), validated, 100)
            .unwrap();
        engine.ensure_curated_maps(&maps, 200);
        assert_eq!(maps.load_native(spec.id).unwrap().blob(), blob);
        // 1. Lobby enter sends Schedule (sub 36), MapIdxList (sub 34), Grade (sub 35)
        let init = engine
            .lobby_enter_packets(&mut store, p.player_id, 1_700_000_001)
            .unwrap();
        assert_eq!(
            store
                .f6_ccfesta_load_or_init(p.player_id, 1_700_000_001)
                .unwrap()
                .vote_tickets,
            1
        );
        assert_eq!(init.len(), 3);
        assert_eq!(init[0].object_subtype, Some(S2C_SUB_FESTA_SCHEDULE));
        assert_eq!(init[1].object_subtype, Some(S2C_SUB_FESTA_MAP_IDX_LIST));
        assert_eq!(init[2].object_subtype, Some(S2C_SUB_FESTA_GRADE));

        // The non-empty load response must use the same rows/indexes shape as
        // `CustomMapReply::Festa`; this catches a body that is accepted by the
        // server-side encoder but leaves CA.exe's selector in its wait modal.
        let loaded = engine
            .handle_load_festa(&mut store, p.player_id, 1_700_000_001)
            .unwrap();
        assert_eq!(loaded[0].object_subtype, Some(S2C_SUB_LOAD_FESTA));
        let CustomMapReply::Festa { entries, indexes } =
            CustomMapReply::decode(OBJECT_PACKET_MODE, S2C_SUB_LOAD_FESTA, &loaded[0].body)
                .unwrap()
        else {
            panic!("unexpected CCFesta load response variant");
        };
        assert_eq!(entries.0.len(), FESTA_CURATED_MAP_IDS.len());
        assert_eq!(indexes.0.len(), 0);
        assert_eq!(
            entries.0.iter().map(|row| row.id).collect::<Vec<_>>(),
            FESTA_CURATED_MAP_IDS
        );

        // 2. Vote step 1 check -> step 2 commit -> change vote
        let vote1 = FestaVotePacket {
            step: 1,
            voter_name: b"FestaQA".to_vec(),
            account_sn: 1,
            map_id: 900_001,
            prev_map_id: 0,
            prev_account_sn: 0,
            flag53: 0,
            can_vote: 0,
            s1: Vec::new(),
            s2: Vec::new(),
            s3: Vec::new(),
        };
        let r1 = engine
            .handle_vote(
                &mut store,
                p.player_id,
                &vote1.encode().unwrap(),
                1_700_000_002,
            )
            .unwrap();
        let dec1 = FestaVotePacket::decode(&r1[0].body).unwrap();
        assert_eq!(dec1.can_vote, 1);
        assert_eq!(dec1.prev_account_sn, 0);

        let mut vote2 = vote1.clone();
        vote2.step = 2;
        let r2 = engine
            .handle_vote(
                &mut store,
                p.player_id,
                &vote2.encode().unwrap(),
                1_700_000_003,
            )
            .unwrap();
        assert_eq!(r2[0].object_subtype, Some(S2C_SUB_FESTA_VOTE));

        engine
            .lobby_enter_packets(&mut store, p.player_id, 1_700_000_003)
            .unwrap();
        assert_eq!(
            store
                .f6_ccfesta_load_or_init(p.player_id, 1_700_000_003)
                .unwrap()
                .vote_tickets,
            0
        );
        let chg = FestaChangeVotePacket {
            voter_name: b"FestaQA".to_vec(),
            account_sn: 1,
            map_id: 900_002,
            extra_u64: 0,
            flag48: 0,
            s1: Vec::new(),
            s2: Vec::new(),
            s3: Vec::new(),
        };
        let r3 = engine
            .handle_change_vote(
                &mut store,
                p.player_id,
                &chg.encode().unwrap(),
                1_700_000_004,
            )
            .unwrap();
        assert_eq!(r3[0].object_subtype, Some(S2C_SUB_FESTA_CHANGE_VOTE));

        // 3. Match finish awards +30P win and persists across SQLite reopen!
        let m_out = engine
            .on_festa_match_finished(&mut store, p.player_id, true, 45, 1_700_000_005)
            .unwrap();
        assert_eq!(m_out[0].object_subtype, Some(S2C_SUB_FESTA_GRADE));

        drop(store);
        let reopened = Store::open(&db_path).unwrap();
        let snap = reopened
            .f6_ccfesta_load_or_init(p.player_id, 1_700_000_006)
            .unwrap();
        assert_eq!(snap.points, 30);
        assert_eq!(snap.grade, 3);
        assert_eq!(snap.play_time_sec, 45);
        assert_eq!(snap.vote_tickets, 1);
        assert_eq!(snap.wins, 1);
        assert_eq!(snap.play_count, 1);
        assert_eq!(snap.voted_map_id, Some(900_002));
        let counts = reopened.f6_ccfesta_vote_counts(1_700_000_006).unwrap();
        assert_eq!(counts.get(&900_002).copied(), Some(1));
        assert_eq!(counts.get(&900_001).copied(), None);

        // An untrusted map ID and a missing physical vote ticket must both
        // fail before any vote row or profile counter is mutated.
        let mut reopened = reopened;
        let no_ticket_login = format!("festa_no_ticket_{}", std::process::id());
        let no_ticket = reopened
            .create_account(
                &admin,
                &no_ticket_login,
                "NoTicket",
                b"test-only-password",
                Some(1_700_000_010),
            )
            .unwrap();
        let mut invalid = vote1.clone();
        invalid.step = 2;
        invalid.map_id = 999_999;
        assert!(
            engine
                .handle_vote(
                    &mut reopened,
                    no_ticket.player_id,
                    &invalid.encode().unwrap(),
                    1_700_000_011,
                )
                .is_err()
        );
        invalid.map_id = FESTA_CURATED_MAP_IDS[0];
        assert!(
            engine
                .handle_vote(
                    &mut reopened,
                    no_ticket.player_id,
                    &invalid.encode().unwrap(),
                    1_700_000_012,
                )
                .is_err()
        );
        let untouched = reopened
            .f6_ccfesta_load_or_init(no_ticket.player_id, 1_700_000_013)
            .unwrap();
        assert_eq!(untouched.voted_map_id, None);
        assert_eq!(untouched.vote_tickets, 0);

        let change_without_vote = FestaChangeVotePacket {
            voter_name: b"NoTicket".to_vec(),
            account_sn: 1,
            map_id: FESTA_CURATED_MAP_IDS[1],
            extra_u64: 0,
            flag48: 0,
            s1: Vec::new(),
            s2: Vec::new(),
            s3: Vec::new(),
        };
        assert!(
            engine
                .handle_change_vote(
                    &mut reopened,
                    no_ticket.player_id,
                    &change_without_vote.encode().unwrap(),
                    1_700_000_014,
                )
                .is_err()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
