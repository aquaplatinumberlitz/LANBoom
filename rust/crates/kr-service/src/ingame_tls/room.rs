//! Reuse the managed room kernel with the original in-game account handles.
//! No identity lookup, socket alias or new DB grant is introduced here.
use super::*;
pub(super) mod f2_special;
use crate::{accounts::CharacterPreference, room_io, room_service};
use std::collections::BTreeSet;

/// Choices name a local ordinal, never a DB or room identity. Translate only
/// the typed selector before passing the measured single-member envelope to
/// the existing policy/authority checks.
fn local_command(opcode: u32, body: &[u8], count: usize) -> io::Result<(usize, Option<Vec<u8>>)> {
    if count == 1 {
        return Ok((0, None));
    }
    use kr_wire::{Width, kr00967 as wire, write_uint};
    match opcode {
        92 => {
            let (index, character) = wire::local_character92(body, count)?;
            let mut body = write_uint(0, Width::U8).map_err(io::Error::other)?;
            body.extend(write_uint(character.into(), Width::U16).map_err(io::Error::other)?);
            Ok((index, Some(body)))
        }
        97 => {
            let (index, team) = wire::local_team97_extended(body, count)?;
            Ok((
                index,
                Some(write_uint(team.into(), Width::U8).map_err(io::Error::other)?),
            ))
        }
        // Room-wide control and bounded observations without an actor index.
        44
        | 59
        | 79
        | 86
        | 90
        | 96
        | 99
        | 101
        | 102
        | 103
        | 104
        | 105
        | 119
        | 122
        | 123
        | 129
        | 130
        | 132
        | 138
        | 142
        | 147
        | 148
        | 167
        | 172
        | 180
        | 186..=188
        | 190
        | 199
        | 202
        | 203..=205
        | 228
        | 266
        | 306
        | 528
        | 585 => Ok((0, None)),
        // The room verifies any reported slot against the whole local transport.
        opcode if crate::room::is_f2_inround_opcode(opcode) => Ok((0, None)),
        opcode if crate::hidden_catch::is_hidden_catch_opcode(opcode) => Ok((0, None)),
        _ => Err(io::Error::other("unmeasured multi-local room command")),
    }
}

// Preserve the original event fields while identifying the channel and the
// exact managed room. The controller can then distinguish host-only setup
// from two streams that actually joined the same room.
fn emit_room_gate(
    resources: &Resources,
    session: &room_io::Session,
    stream_id: u64,
    mut event: serde_json::Value,
) {
    event["stream_id"] = serde_json::json!(stream_id);
    if let Some(room) = session.public_room_key() {
        event["room_id"] = serde_json::json!(room.id.0);
        event["room_session"] = serde_json::json!(room.session);
        event["generation"] = serde_json::json!(room.generation);
    }
    let _ = resources.events.try_send(event);
}

fn peer_ready_result(error: Option<&io::Error>) -> &'static str {
    match error.map(io::Error::to_string).as_deref() {
        None => "ready",
        Some("authenticated peer readiness deadline") => "deadline",
        Some("loading changed during peer readiness") => "loading_changed",
        Some("room unavailable") => "room_unavailable",
        Some("room slot does not belong to this transport") => "foreign_room_slot",
        Some(_) => "other",
    }
}

fn authority_result(error: Option<&crate::account_bridge::Error>) -> &'static str {
    use crate::{account_bridge::Error, account_worker};
    match error {
        None => "ready",
        Some(Error::Denied) => "roster_mismatch",
        Some(Error::Stale) => "owner_stale",
        Some(Error::Unavailable) => "worker_unavailable",
        Some(Error::Backend(account_worker::Error::Busy)) => "worker_busy",
        Some(Error::Backend(account_worker::Error::QueueExpired)) => "worker_queue_expired",
        Some(Error::Backend(
            account_worker::Error::Closed | account_worker::Error::WorkerFault,
        )) => "worker_unavailable",
        Some(Error::Backend(_)) => "storage_or_clock",
        Some(_) => "denied",
    }
}

#[derive(Default)]
pub(super) struct State {
    relay_wake: Option<Arc<tokio::sync::Notify>>,
    next_pump: Option<tokio::time::Instant>,
    sessions: Vec<room_io::Session>,
    pending: Vec<(usize, room_io::Batch)>,
    last_lobby_users: Vec<(Vec<u8>, u16)>,
    known: BTreeSet<(u16, u32)>,
    preferences: Vec<Option<CharacterPreference>>,
    pre_match_exp: Vec<u64>,
    last_chat: Option<Instant>,
    lobby_chat: Option<lobby_chat::Visit>,
    custom_map_replayed: bool,
    exchange_ready_sent: bool,
}
impl State {
    pub(super) async fn trigger_exchange_room_ready(
        &mut self,
        driver: &mut Driver,
        lane: &mut Lane,
        send: &mut quinn::SendStream,
        resources: &Resources,
    ) -> io::Result<()> {
        if self.exchange_ready_sent {
            return Ok(());
        }
        let Some(primary) = self.sessions.first() else {
            return Ok(());
        };
        let Some(room_key) = primary.public_room_key() else {
            return Ok(());
        };
        let Some(owner) = driver.authorities().first().cloned() else {
            return Ok(());
        };
        self.exchange_ready_sent = true;
        // `CExchangeStage` (Stage 17) does not emit `C->S 585`; synthesize `zero585` (u32=0)
        // so `room_io` immediately projects `S->C 106` player avatars/names for both seats!
        if let Ok(zero585) = kr_wire::write_uint(0, kr_wire::Width::U32) {
            let _ = primary.packet(585, &zero585);
        }
        if let Some(fg) = resources.full_game.as_ref() {
            let p = owner.player();
            let own_slot = (0..2u8)
                .find(|&slot| primary.owns_slot(slot).unwrap_or(false))
                .unwrap_or(u8::MAX);
            let deliveries = fg.exchange_enter_room(
                p.player_id,
                p.display_name.clone(),
                u32::from(room_key.session),
                own_slot,
            )?;
            for delivery in deliveries {
                super::live_fullgame::primary_write(driver, lane, send, &delivery).await?;
            }
        }
        Ok(())
    }
    pub(super) fn in_room(&self) -> bool {
        !self.sessions.is_empty()
    }

    pub(super) fn note_shop_return(&self) {
        for session in &self.sessions {
            session.note_shop_return();
        }
    }

    pub(super) fn in_waiting_room(&self) -> bool {
        !self.sessions.is_empty() && self.sessions.iter().all(|s| s.in_waiting_room())
    }

    /// A post-match LuckyCard pick is sent while the room is finishing the
    /// round, before the normal return-to-room `180` handshake.  It is still
    /// tied to the current room membership and must not be treated as a lobby
    /// side effect.
    pub(super) fn in_ending(&self) -> bool {
        !self.sessions.is_empty() && self.sessions.iter().all(|session| session.in_ending())
    }

    pub(super) fn select_loaded_custom_map(
        &self,
        res: &super::live_fullgame::CustomMapRoomResolution,
    ) -> io::Result<()> {
        if let Some(host_session) = self.sessions.first() {
            host_session.select_custom_map(room_io::CustomMapRoomSelection {
                wire_id: res.wire_id,
                code: res.code,
                table_index: res.table_index,
                width: res.width,
                height: res.height,
                spawn_count: res.spawn_count,
                block_cells: &res.block_cells,
                broadcast_117: true,
            })?;
        }
        Ok(())
    }

    fn owned_slot(&self, slot: u8) -> io::Result<usize> {
        for (i, session) in self.sessions.iter().enumerate() {
            if session.owns_slot(slot)? {
                return Ok(i);
            }
        }
        Err(io::Error::other(
            "room slot does not belong to this transport",
        ))
    }

    fn visit_lobby(&mut self, driver: &Driver, resources: &Resources) -> io::Result<()> {
        // Two-principal transports share one in-game chat box attributed to
        // the primary local player (`authorities[0]`). Keep an existing visit
        // across idempotent lobby re-entries (`C->S 67` / `return241`).
        if self.lobby_chat.is_none()
            && resources.patched_chat
            && let Some(owner) = driver.authorities().first()
        {
            self.lobby_chat = Some(resources.lobby_chat.enter(owner.clone())?);
        }
        Ok(())
    }

    pub(super) fn set_last_lobby_users(&mut self, users: Vec<(Vec<u8>, u16)>) {
        self.last_lobby_users = users;
    }
    pub(super) fn set_catalog(&mut self, catalog: &room_service::Catalog) {
        self.known.clone_from(&catalog.tuples);
    }
    pub(super) fn admitted(
        &mut self,
        catalog: &room_service::Catalog,
        driver: &Driver,
        resources: &Resources,
    ) -> io::Result<()> {
        self.set_catalog(catalog);
        self.visit_lobby(driver, resources)
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn packet(
        &mut self,
        input: &native::Input,
        driver: &mut Driver,
        lane: &mut Lane,
        send: &mut quinn::SendStream,
        resources: &Resources,
        stream_id: u64,
        transport: &quinn::Connection,
    ) -> io::Result<bool> {
        if !lane.in_lobby() {
            return Ok(false);
        }
        let opcode = input.opcode;
        // The client can consume the initial 666/24 while transitioning from
        // the CustomMap dialog into the room. Replay it once on a waiting-room
        // keepalive after the roster and map table are visible.
        if opcode == 15
            && resources.player_full_game_mode
            && self.in_waiting_room()
            && !self.custom_map_replayed
            && let Some(owner) = driver.authorities().first()
            && let player_id = owner.player().player_id
            && let Some(hub) = resources.full_game.as_ref()
            && let Some(key) = self
                .sessions
                .first()
                .and_then(|s| s.selected_custom_map_id())
            && let Ok(delivery) = hub.custom_map_for_guest(player_id, key)
        {
            live_fullgame::primary_write(driver, lane, send, &delivery).await?;
            self.custom_map_replayed = true;
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_custom_map_load_replayed",
                "player_id": player_id,
                "stream_id": stream_id,
            }));
        }
        if opcode == 44 && f2_special::consume_lua_trigger_44(input.body(), resources).is_ok() {
            driver.inspect().await?;
            return Ok(true);
        }
        if matches!(opcode, 83 | 84) && self.sessions.is_empty() && resources.player_full_game_mode
        {
            let is_festa_quick_join = if opcode == 83 {
                kr_wire::kr00967::QuickJoin83::decode(input.body())?;
                false
            } else if !crate::f6_live_events::F6FeatureFlags::from_env().ccfesta {
                // Keep the wire validation for a disabled Festa request, but
                // route it through ordinary Quick Join so a stale client can
                // never create or enter a Festa room after the server flag is off.
                kr_wire::kr00967::QuickJoin84::decode(input.body())?;
                false
            } else {
                let qj = kr_wire::kr00967::QuickJoin84::decode(input.body())?;
                qj.words == crate::f6_ccfesta::FESTA_QUICK_JOIN_WORDS
            };
            driver.inspect().await?;
            for owner in driver.authorities() {
                owner
                    .authorize_activity()
                    .await
                    .map_err(Driver::authority_error)?;
            }
            // F6-12 CCFesta (`BtnCCFestaOpen` -> `C->S 84 [49, 178, 1]`):
            // Reply `S->C 87` with code `15` (`0x00818575 -> sub_1248870 -> sub_D7FD30`)
            // so `CA.exe` automatically picks an official Festa map from `P_RES_FESTA_MAP_IDX_LIST`
            // and opens a dedicated `Prepare/CAStage_CCFesta` room when no Festa room exists yet.
            let target = if is_festa_quick_join {
                None
            } else {
                resources
                    .lobby
                    .lock()
                    .await
                    .as_ref()
                    .ok_or_else(|| io::Error::other("native lobby absent"))?
                    .find_quick_join_room()?
            };
            match target {
                Some(((session, room_id), listing91)) => {
                    driver.lobby_reply(lane, send, 91, &listing91).await?;
                    let body519 = kr_wire::kr00967::quick_join_target519(session, room_id)?;
                    driver.lobby_reply(lane, send, 519, &body519).await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_quick_join_matched",
                        "opcode": opcode,
                        "room_session": session,
                        "room_id": room_id,
                        "stream_id": stream_id,
                    }));
                }
                None => {
                    let (reply_op, code) = if is_festa_quick_join {
                        (88u32, crate::f6_ccfesta::FESTA_NO_ROOM_CREATE_CODE)
                    } else {
                        (87u32, 2u8)
                    };
                    let full_res = kr_wire::write_uint(u64::from(code), kr_wire::Width::U8)
                        .map_err(io::Error::other)?;
                    driver.lobby_reply(lane, send, reply_op, &full_res).await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": if is_festa_quick_join {
                            "native_tls_festa_auto_create_15"
                        } else {
                            "native_tls_quick_join_no_room"
                        },
                        "opcode": opcode,
                        "reply_opcode": reply_op,
                        "code": code,
                        "stream_id": stream_id,
                    }));
                }
            }
            return Ok(true);
        }
        if matches!(opcode, 81 | 82) {
            if !self.sessions.is_empty() {
                return Err(io::Error::other("native selection before completed return"));
            }
            driver.inspect().await?;
            self.preferences.clear();
            for owner in driver.authorities() {
                owner
                    .authorize_activity()
                    .await
                    .map_err(Driver::authority_error)?;
                let is_bot_owner = resources.bot_manager.as_ref().is_some_and(|bm| {
                    let wire_name =
                        kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                            .unwrap_or_default();
                    bm.loadout_for_bot_member(
                        owner.player().wire_id,
                        &owner.player().display_name,
                        &wire_name,
                    )
                    .is_some()
                });
                self.preferences
                    .push(if resources.persist_character && !is_bot_owner {
                        let deadline = Instant::now() + Duration::from_secs(2);
                        let pref = loop {
                            match owner.character_preference(None).await {
                                Ok(stored) => break stored,
                                Err(crate::account_bridge::Error::Backend(
                                    crate::account_worker::Error::Busy
                                    | crate::account_worker::Error::QueueExpired
                                    | crate::account_worker::Error::Backend(
                                        crate::accounts::Error::Busy,
                                    ),
                                )) if Instant::now() < deadline => {
                                    tokio::time::sleep(Duration::from_millis(20)).await
                                }
                                Err(_) => {
                                    return Err(io::Error::other("native preference denied"));
                                }
                            }
                        };
                        Some(pref)
                    } else {
                        None
                    });
            }
            let exchange_create = if opcode == 81 && driver.selected_channel_idx() == 5 {
                kr_wire::kr00967::f6_events::rewrite_exchange_create81(input.body())?
            } else {
                None
            };
            let custom_create = if opcode == 81 && exchange_create.is_none() {
                kr_wire::kr00967::custom_map::decode_custom_map_create81(input.body())?
            } else {
                None
            };
            let select_body = if let Some((rewritten, _)) = exchange_create.as_ref() {
                rewritten.as_slice()
            } else {
                custom_create
                    .as_ref()
                    .map_or(input.body(), |(rewritten, _)| rewritten.as_slice())
            };
            let selection = resources
                .lobby
                .lock()
                .await
                .as_ref()
                .ok_or_else(|| io::Error::other("native lobby absent"))?
                .select_roster(opcode, select_body, Ipv4Addr::LOCALHOST)?;
            match selection {
                room_service::LocalSelection::Full => {
                    driver
                        .lobby_reply(
                            lane,
                            send,
                            87,
                            &kr_wire::write_uint(2, kr_wire::Width::U8)
                                .map_err(io::Error::other)?,
                        )
                        .await?;
                }
                room_service::LocalSelection::Joined(sessions) => {
                    // KR 00967 can crash drawing a My Page badge on return.
                    // Clear the old rows while the lobby is still active, before
                    // room entry (86). The next lobby poll restores even the
                    // same names; waiting until return (241) is too late.
                    if !self.last_lobby_users.is_empty() {
                        self.last_lobby_users =
                            super::emit_b4_lobby_user_list_69(driver, lane, send, resources, &[])
                                .await?;
                    }
                    self.lobby_chat = None;
                    if let Some((_, table_idx)) = custom_create
                        && let Some(hub) = resources.full_game.as_ref()
                        && let Some(owner) = driver.authorities().first()
                        && let Some(host_session) = sessions.first()
                        && let Ok(res) = hub.resolve_custom_map_for_room(
                            owner.player().player_id,
                            None,
                            Some(table_idx),
                        )
                    {
                        let _ = host_session.select_custom_map(room_io::CustomMapRoomSelection {
                            wire_id: res.wire_id,
                            code: res.code,
                            table_index: res.table_index,
                            width: res.width,
                            height: res.height,
                            spawn_count: res.spawn_count,
                            block_cells: &res.block_cells,
                            broadcast_117: true,
                        });
                        let _ = super::live_fullgame::primary_write(
                            driver,
                            lane,
                            send,
                            &res.load_delivery,
                        )
                        .await;
                    } else if matches!(opcode, 82 | 83)
                        && resources.player_full_game_mode
                        && let Some(hub) = resources.full_game.as_ref()
                        && let Some(owner) = driver.authorities().first()
                        && let Some(key) = sessions.first().and_then(|s| s.selected_custom_map_id())
                        && let Ok(delivery) =
                            hub.custom_map_for_guest(owner.player().player_id, key)
                    {
                        // Deliver `S->C 666 sub 24` (`buf32`) to joining guests so `Stage 12` /
                        // `Stage 13` can load the room's published CustomMap immediately.
                        let _ = super::live_fullgame::primary_write(driver, lane, send, &delivery)
                            .await;
                    }
                    for (session, preference) in sessions.iter().zip(&self.preferences) {
                        if let Some(preference) = preference {
                            session.restore_character(preference.character_key)?;
                        }
                    }
                    for (session, owner) in sessions.iter().zip(driver.authorities()) {
                        let player_id = owner.player().player_id;
                        let display_name =
                            kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)?;
                        if let Some(bot_loadout) = resources.bot_manager.as_ref().and_then(|bm| {
                            bm.loadout_for_bot_member(
                                owner.player().wire_id,
                                &owner.player().display_name,
                                &display_name,
                            )
                        }) {
                            if !bot_loadout.accessories.is_empty() {
                                let slot_decos = bot_loadout.accessories.slot_decos.len();
                                let char_decos = bot_loadout.accessories.char_decos.len();
                                let bomb_decos = bot_loadout.accessories.bomb_decos.len();
                                let avatar_decos = bot_loadout.accessories.avatar_decos.len();
                                session.set_accessories(bot_loadout.accessories, None)?;
                                emit_room_gate(
                                    resources,
                                    session,
                                    stream_id,
                                    serde_json::json!({
                                        "event": "native_tls_b1_room_accessories_projected",
                                        "player_id": player_id,
                                        "slot_decos": slot_decos,
                                        "char_decos": char_decos,
                                        "bomb_decos": bomb_decos,
                                        "avatar_decos": avatar_decos,
                                    }),
                                );
                            }
                            if let Some(pet) = bot_loadout.pet {
                                let pet_type = pet.id;
                                session.set_pet(Some(pet))?;
                                emit_room_gate(
                                    resources,
                                    session,
                                    stream_id,
                                    serde_json::json!({
                                        "event": "native_tls_c1_room_pet_projected",
                                        "player_id": player_id,
                                        "pet_type": pet_type,
                                    }),
                                );
                            }
                            if bot_loadout.level > 0 {
                                session.set_level(bot_loadout.level)?;
                            }
                            if bot_loadout.carried_needle {
                                session.set_bot_carried_needle(true)?;
                            }
                        } else if resources.emit_f4_profile_23
                            && let Some(service) = resources.account_service.as_ref()
                        {
                            let equipped =
                                service.equipped_list(player_id).await.unwrap_or_default();
                            // Match the level shown by 291/MyPage in the room's 106.
                            // A missing profile must not break guest or trial room entry.
                            if let Ok(profile) = service.profile_get(player_id).await
                                && let Ok(raw) = kr_wire::kr00967::wire_level_u16(profile.level)
                            {
                                let level =
                                    super::display_level_u16(raw, resources.is_unlock_all());
                                let medal = resources
                                    .shop_ssi1_catalog
                                    .as_deref()
                                    .and_then(|cat| cat.room_level_delta(&equipped))
                                    .map_or(level, |delta| {
                                        level
                                            .saturating_add_signed(delta)
                                            .clamp(1, super::UNLOCK_ALL_DISPLAY_LEVEL)
                                    });
                                session.set_level(medal)?;
                            }
                            let accessories =
                                if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
                                    cat.project_equipped_accessories(
                                        equipped.iter().map(|eq| eq.sku_id.as_str()),
                                    )
                                } else {
                                    kr_wire::kr00967::SlotAccessoryPacket::from_equipped_skus(
                                        equipped.iter().map(|eq| eq.sku_id.as_str()),
                                    )
                                };
                            let fanfare = resources
                                .shop_ssi1_catalog
                                .as_deref()
                                .and_then(|cat| cat.room_fanfare(&equipped));
                            let id_deco = resources
                                .shop_ssi1_catalog
                                .as_deref()
                                .map_or(0, |cat| cat.room_id_deco(&equipped));
                            if id_deco != 0 {
                                session.set_id_deco(id_deco)?;
                            }
                            if !accessories.is_empty() || fanfare.is_some() || id_deco != 0 {
                                let slot_decos = accessories.slot_decos.len();
                                let char_decos = accessories.char_decos.len();
                                let bomb_decos = accessories.bomb_decos.len();
                                let avatar_decos = accessories.avatar_decos.len();
                                session.set_accessories(accessories, fanfare)?;
                                emit_room_gate(
                                    resources,
                                    session,
                                    stream_id,
                                    serde_json::json!({
                                        "event": "native_tls_b1_room_accessories_projected",
                                        "fanfare": fanfare,
                                        "id_deco": id_deco,
                                        "player_id": player_id,
                                        "slot_decos": slot_decos,
                                        "char_decos": char_decos,
                                        "bomb_decos": bomb_decos,
                                        "avatar_decos": avatar_decos,
                                    }),
                                );
                            }
                            let mut room_pet = kr_wire::kr00967::PetInfo::from_equipped_skus(
                                equipped.iter().map(|eq| eq.sku_id.as_str()),
                                &display_name,
                            );
                            if room_pet.is_none()
                                && let Ok(pets) =
                                    service.get_or_init_player_pets(player_id, false).await
                                && let Some(active) = pets.into_iter().find(|p| p.equipped)
                            {
                                let pet_label = if active.custom_name.is_empty() {
                                    display_name.as_slice()
                                } else {
                                    active.custom_name.as_slice()
                                };
                                room_pet = kr_wire::kr00967::PetInfo::for_pet_type(
                                    active.pet_type,
                                    pet_label,
                                )
                                .ok();
                            }
                            if let Some(pet) = room_pet {
                                let pet_type = pet.id;
                                session.set_pet(Some(pet))?;
                                emit_room_gate(
                                    resources,
                                    session,
                                    stream_id,
                                    serde_json::json!({
                                        "event": "native_tls_c1_room_pet_projected",
                                        "player_id": player_id,
                                        "pet_type": pet_type,
                                    }),
                                );
                            }
                        }
                    }
                    self.relay_wake = driver.authorities().first().map(|a| a.relay_wake.clone());
                    self.custom_map_replayed = false;
                    self.exchange_ready_sent = false;
                    self.sessions = sessions;
                    if let Some(session) = self.sessions.first() {
                        if opcode == 81
                            && resources.player_full_game_mode
                            && let Some(owner) = driver.authorities().first()
                        {
                            let database = resources.database.clone();
                            let player_id = owner.player().player_id;
                            let mode = session.waiting_mode();
                            let remembered = tokio::task::spawn_blocking(move || {
                                super::qol::last_map(database.as_deref(), player_id, mode)
                            })
                            .await
                            .map_err(io::Error::other)??;
                            if let Some((code, _name)) = remembered
                                && let Ok((code, name)) = session.apply_initial_map_by_code(code)
                            {
                                emit_room_gate(
                                    resources,
                                    session,
                                    stream_id,
                                    serde_json::json!({
                                        "event": "native_tls_qol_last_map_applied",
                                        "map_code": code,
                                        "map_name": name,
                                        "mode": mode,
                                    }),
                                );
                            }
                            let remember_no_items = tokio::task::spawn_blocking({
                                let database = resources.database.clone();
                                let player_id = owner.player().player_id;
                                move || {
                                    super::qol::last_no_items(database.as_deref(), player_id, mode)
                                }
                            })
                            .await
                            .map_err(io::Error::other)??;
                            if remember_no_items {
                                let _ = session.set_initial_no_items(true);
                                emit_room_gate(
                                    resources,
                                    session,
                                    stream_id,
                                    serde_json::json!({
                                        "event": "native_tls_qol_no_items_applied",
                                        "enabled": true,
                                        "mode": mode,
                                    }),
                                );
                            }
                        }
                        if opcode == 81
                            && resources.player_full_game_mode
                            && driver.selected_channel_idx() == 4
                        {
                            let _ = session.set_initial_no_items(true);
                            emit_room_gate(
                                resources,
                                session,
                                stream_id,
                                serde_json::json!({
                                    "event": "native_tls_c2_no_items_toggled",
                                    "enabled": true,
                                    "via": "no_item_channel_0x6c",
                                }),
                            );
                        }
                        emit_room_gate(
                            resources,
                            session,
                            stream_id,
                            serde_json::json!({
                                "event": "native_tls_room_selected", "opcode": opcode, "players": self.sessions.len()
                            }),
                        );
                        let ai_battle = session.ai_battle_player();
                        let is_exchange_channel = driver.selected_channel_idx() == 5;
                        if !is_exchange_channel
                            && let Some(bm) = resources.bot_manager.as_ref()
                            && (ai_battle || (opcode == 81 && bm.initial_bots() > 0))
                            && driver
                                .authorities()
                                .first()
                                .is_some_and(|owner| !bm.is_bot_wire_id(owner.player().wire_id))
                            && let Some(room_key) = session.public_room_key()
                        {
                            let bm = bm.clone();
                            let room_num = room_key.session;
                            tokio::spawn(async move {
                                // Brief yield so host sends C->S 585 setup before guests enter.
                                tokio::time::sleep(Duration::from_millis(60)).await;
                                let _ = bm.spawn_opening_bots(room_num, ai_battle).await;
                            });
                        }
                    }
                }
            }
            return Ok(true);
        }
        let count = self.sessions.len();
        if opcode == 18 && resources.patched_chat {
            if let Some(fg) = resources.full_game.as_ref()
                && crate::f5_choco_bridge::F5ChocoBridge::is_social_chat_body18(input.body())
            {
                driver.inspect().await?;
                if let Some(owner) = driver.authorities().first().cloned()
                    && fg
                        .try_execute_social_chat_command(owner, input.body(), resources)
                        .await?
                {
                    return Ok(true);
                }
            }
            if let Some(gm_text) = super::gm::try_decode_gm_command(input.body())? {
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native gm chat has no owner"))?
                    .clone();
                owner
                    .authorize_activity()
                    .await
                    .map_err(Driver::authority_error)?;
                let current_room = self
                    .sessions
                    .first()
                    .and_then(room_io::Session::public_room_key);
                let reply_28 = super::gm::execute_gm_command(
                    resources.gm_env(),
                    owner.player(),
                    current_room,
                    &gm_text,
                )
                .await?;
                driver.lobby_reply(lane, send, 28, &reply_28).await?;
                return Ok(true);
            }
            if let Some(bot_text) = super::bot_cmd::try_decode_bot_command(input.body())? {
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native bot chat has no owner"))?
                    .clone();
                owner
                    .authorize_activity()
                    .await
                    .map_err(Driver::authority_error)?;
                let current_room = self
                    .sessions
                    .first()
                    .and_then(room_io::Session::public_room_key);
                let reply_28 = super::bot_cmd::execute_bot_command(
                    resources.bot_manager.as_ref(),
                    resources.hub.as_ref(),
                    owner.player(),
                    current_room,
                    &bot_text,
                )
                .await?;
                driver.lobby_reply(lane, send, 28, &reply_28).await?;
                return Ok(true);
            }
            if resources.player_full_game_mode
                && let Ok(chat_utf8) = kr_wire::kr00967::room_chat18(input.body())
                && let Some(command) = super::qol::parse(&chat_utf8)
            {
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native QOL chat has no owner"))?
                    .clone();
                owner
                    .authorize_activity()
                    .await
                    .map_err(Driver::authority_error)?;
                let primary = self.sessions.first();
                let room = primary.and_then(|session| {
                    let key = session.public_room_key()?;
                    resources
                        .hub
                        .as_ref()?
                        .bot_room_snapshot_by_number(key.session)
                        .ok()?
                });
                let reply = match command {
                    super::qol::Command::Stats | super::qol::Command::Last => {
                        let database = resources.database.clone();
                        let account = owner.player().account_id;
                        let player_id = owner.player().player_id;
                        let history = tokio::task::spawn_blocking(move || {
                            let Some(database) = database else {
                                return Ok(Vec::new());
                            };
                            crate::accounts::Store::open_existing(&database)
                                .map_err(|error| io::Error::other(error.to_string()))?
                                .player_match_history(account, 20)
                                .map_err(|error| io::Error::other(error.to_string()))
                        })
                        .await
                        .map_err(io::Error::other)??;
                        super::qol::history_notice(command, &history, player_id)
                    }
                    _ => {
                        let lobby = resources.hub.as_ref().and_then(|hub| hub.health().ok());
                        let (bot_enabled, bot_count, room_bot_count) = resources
                            .bot_manager
                            .as_ref()
                            .map(|manager| {
                                (
                                    manager.bot_mode() != crate::bot_ai::BotMode::Off,
                                    manager.total_active_bots(),
                                    room.as_ref().map_or(0, |snapshot| {
                                        manager.active_bot_count_in_room(snapshot.key.session)
                                    }),
                                )
                            })
                            .unwrap_or((false, 0, 0));
                        super::qol::notice(
                            command,
                            lobby.as_ref(),
                            room.as_ref(),
                            bot_enabled,
                            bot_count,
                            room_bot_count,
                            Some(transport.rtt()),
                        )
                    }
                };
                let reply_28 = kr_wire::kr00967::room_chat28_literal(&reply)?;
                driver.lobby_reply(lane, send, 28, &reply_28).await?;
                return Ok(true);
            }
            if resources.player_full_game_mode
                && self.in_waiting_room()
                && let Ok(chat_utf8) = kr_wire::kr00967::room_chat18(input.body())
            {
                let trimmed = chat_utf8.trim();
                let lower = trimmed.to_ascii_lowercase();
                if let Some(rest) = lower
                    .strip_prefix("!map ")
                    .or_else(|| lower.strip_prefix("/map "))
                {
                    let arg = trimmed[trimmed.len() - rest.len()..].trim();
                    driver.inspect().await?;
                    driver.authorities()[0]
                        .authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                    let msg = match self.sessions[0].host_select_map_by_name(arg) {
                        Ok((code, name, is_random)) => {
                            let database = resources.database.clone();
                            let player_id = driver.authorities()[0].player().player_id;
                            let mode = self.sessions[0].waiting_mode();
                            let remembered_name = name.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                super::qol::remember_map(
                                    database.as_deref(),
                                    player_id,
                                    mode,
                                    code,
                                    &remembered_name,
                                )
                            })
                            .await;
                            emit_room_gate(
                                resources,
                                &self.sessions[0],
                                stream_id,
                                serde_json::json!({
                                    "event": "native_tls_c2_host_map_selected",
                                    "map_code": code,
                                    "map_name": name,
                                    "random": is_random,
                                }),
                            );
                            format!("[Map] {name} (#{code})")
                        }
                        Err(e) => format!("[Map] {e}"),
                    };
                    let reply_28 = kr_wire::kr00967::room_chat28_literal(&msg)?;
                    driver.lobby_reply(lane, send, 28, &reply_28).await?;
                    return Ok(true);
                }
                if lower == "!noitem"
                    || lower == "/noitem"
                    || lower.starts_with("!noitem ")
                    || lower.starts_with("/noitem ")
                {
                    let explicit = if lower.ends_with(" on") || lower.ends_with(" 1") {
                        Some(true)
                    } else if lower.ends_with(" off") || lower.ends_with(" 0") {
                        Some(false)
                    } else {
                        None
                    };
                    driver.inspect().await?;
                    driver.authorities()[0]
                        .authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                    let msg = match self.sessions[0].host_set_no_items(explicit) {
                        Ok(enabled) => {
                            let database = resources.database.clone();
                            let player_id = driver.authorities()[0].player().player_id;
                            let mode = self.sessions[0].waiting_mode();
                            let _ = tokio::task::spawn_blocking(move || {
                                super::qol::remember_no_items(
                                    database.as_deref(),
                                    player_id,
                                    mode,
                                    enabled,
                                )
                            })
                            .await;
                            emit_room_gate(
                                resources,
                                &self.sessions[0],
                                stream_id,
                                serde_json::json!({
                                    "event": "native_tls_c2_no_items_toggled",
                                    "enabled": enabled,
                                    "via": "chat_cmd",
                                }),
                            );
                            format!("[Room] No-Item: {}", if enabled { "ON" } else { "OFF" })
                        }
                        Err(e) => format!("[Room] {e}"),
                    };
                    let reply_28 = kr_wire::kr00967::room_chat28_literal(&msg)?;
                    driver.lobby_reply(lane, send, 28, &reply_28).await?;
                    return Ok(true);
                }
            }
            if self
                .last_chat
                .is_some_and(|at| at.elapsed() < Duration::from_millis(500))
            {
                if resources.player_full_game_mode {
                    return Ok(true);
                }
                return Err(io::Error::other("native chat rate bound"));
            }
            driver.inspect().await?;
            if let Some(db) = resources.database.as_deref()
                && let Some(owner) = driver.authorities().first()
                && let Some(muted_28) =
                    super::gm::check_sender_muted(db, owner.player().player_id).await?
            {
                driver.lobby_reply(lane, send, 28, &muted_28).await?;
                self.last_chat = Some(Instant::now());
                return Ok(true);
            }
            match self.sessions.first() {
                None => {
                    self.lobby_chat
                        .as_ref()
                        .ok_or_else(|| io::Error::other("native chat has no lobby visit"))?
                        .send(input.body())
                        .await?;
                }
                Some(session) => {
                    session.wait_journal().await?;
                    driver.inspect().await?;
                    driver.authorities()[0]
                        .authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                    session.room_chat_with_mode(input.body(), resources.player_full_game_mode)?;
                }
            }
            self.last_chat = Some(Instant::now());
            return Ok(true);
        }
        if opcode == 22 && resources.patched_chat && self.sessions.is_empty() {
            if let Ok((target, msg)) = kr_wire::kr00967::whisper22(input.body())
                && target.eq_ignore_ascii_case("bot")
            {
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native bot lobby whisper has no owner"))?
                    .clone();
                owner
                    .authorize_activity()
                    .await
                    .map_err(Driver::authority_error)?;
                let synth = format!("!bot {}", msg.trim());
                let reply_28 = super::bot_cmd::execute_bot_command(
                    resources.bot_manager.as_ref(),
                    resources.hub.as_ref(),
                    owner.player(),
                    None,
                    &synth,
                )
                .await?;
                driver.lobby_reply(lane, send, 28, &reply_28).await?;
                return Ok(true);
            }
            if self
                .last_chat
                .is_some_and(|at| at.elapsed() < Duration::from_millis(500))
            {
                if resources.player_full_game_mode {
                    return Ok(true);
                }
                return Err(io::Error::other("native chat rate bound"));
            }
            driver.inspect().await?;
            if let Some(db) = resources.database.as_deref()
                && let Some(owner) = driver.authorities().first()
                && let Some(muted_28) =
                    super::gm::check_sender_muted(db, owner.player().player_id).await?
            {
                driver.lobby_reply(lane, send, 28, &muted_28).await?;
                self.last_chat = Some(Instant::now());
                return Ok(true);
            }
            let delivered = self
                .lobby_chat
                .as_ref()
                .ok_or_else(|| io::Error::other("native whisper has no lobby visit"))?
                .send_whisper(input.body())
                .await?;
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_b4_lobby_whisper_22_routed",
                "stream_id": stream_id,
                "delivered": delivered,
            }));
            self.last_chat = Some(Instant::now());
            return Ok(true);
        }
        let Some(primary) = self.sessions.first() else {
            return Ok(false);
        };
        if opcode == 23
            && self.in_waiting_room()
            && (resources.patched_chat || resources.player_full_game_mode)
        {
            let invite = kr_wire::kr00967::RoomInvite23::decode(input.body())?;
            driver.inspect().await?;
            let owner = driver
                .authorities()
                .first()
                .ok_or_else(|| io::Error::other("native room invite has no owner"))?
                .clone();
            owner
                .authorize_activity()
                .await
                .map_err(Driver::authority_error)?;
            let delivered = if let Some(room_key) = primary.public_room_key()
                && (invite.session == room_key.session || invite.session == 0)
                && (invite.room_id == room_key.id.0 || invite.room_id == 0)
            {
                let password = primary.room_password()?;
                let listing91 = resources
                    .lobby
                    .lock()
                    .await
                    .as_ref()
                    .ok_or_else(|| io::Error::other("native lobby absent"))?
                    .listing91_snapshot()?;
                let target_utf8 = kr_wire::kr00967::text949x::decode(&invite.target_name)?;
                let inviter_wire =
                    kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)?;
                resources.lobby_chat.deliver_room_invite(
                    owner.connection(),
                    &target_utf8,
                    &listing91,
                    |receiver_display| {
                        let recv_wire = kr_wire::kr00967::text949x::encode_name(receiver_display)?;
                        kr_wire::kr00967::encode_room_invite26(
                            room_key.session,
                            room_key.id.0,
                            &inviter_wire,
                            &recv_wire,
                            &password,
                        )
                    },
                )?
            } else {
                false
            };
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_room_invite_23_routed",
                "stream_id": stream_id,
                "room_session": invite.session,
                "room_id": invite.room_id,
                "delivered": delivered,
            }));
            return Ok(true);
        }
        if resources.player_full_game_mode && opcode == 79 && self.in_waiting_room() {
            driver.inspect().await?;
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_room_exit_notice_79_ignored",
                "bytes": input.payload_len(),
            }));
            return Ok(true);
        }
        if resources.player_full_game_mode
            && driver.selected_channel_idx() == 5
            && opcode == 112
            && self.in_waiting_room()
        {
            driver.inspect().await?;
            let ssn_ok = kr_wire::kr00967::f6_events::encode_exchange_ssn_147(1)?;
            driver.lobby_reply(lane, send, 147, &ssn_ok).await?;
            return Ok(true);
        }
        if resources.player_full_game_mode
            && driver.selected_channel_idx() == 5
            && opcode == 111
            && self.in_waiting_room()
            && let Some(fg) = resources.full_game.as_ref()
            && let Some(room_key) = primary.public_room_key()
        {
            driver.inspect().await?;
            let owner = driver
                .authorities()
                .first()
                .ok_or_else(|| io::Error::other("native exchange owner absent"))?
                .clone();
            owner
                .authorize_activity()
                .await
                .map_err(Driver::authority_error)?;
            let deliveries = fg
                .exchange_handle_111(
                    owner,
                    u32::from(room_key.session),
                    input.body().to_vec(),
                    resources,
                )
                .await?;
            for delivery in deliveries {
                super::live_fullgame::primary_write(driver, lane, send, &delivery).await?;
            }
            return Ok(true);
        }
        if resources.player_full_game_mode
            && !primary.is_active_member()
            && matches!(opcode, 79 | 86 | 118 | 127 | 142 | 167 | 190 | 202 | 585)
        {
            // Ignore stray exit/in-round packets arriving after active departure
            // while return241 is transitioning the client back to the lobby.
            driver.inspect().await?;
            return Ok(true);
        }
        if !primary.handles_room_packet(opcode) {
            return Ok(false);
        }
        driver.inspect().await?;
        if count == 2 && opcode == 79 {
            if input.body().len() == 3
                && kr_wire::read_uint(&input.body()[..1], kr_wire::Width::U8).ok() == Some(2)
            {
                let b0 = [0x5b, input.body()[1]];
                let b1 = [0x5b, input.body()[2]];
                let r0 = self.sessions[0].packet(79, &b0);
                let r1 = self.sessions[1].packet(79, &b1);
                if !resources.player_full_game_mode {
                    r0?;
                    r1?;
                }
            } else if !resources.player_full_game_mode {
                return Err(io::Error::other("unsupported multi-local observed79 body"));
            }
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_room_request",
                "opcode": 79,
                "players": 2,
            }));
            return Ok(true);
        }
        let (index, normalized) = match (count, opcode) {
            // A short waiting-room envelope has no bomb owner slot. The room
            // still validates the opcode, phase and body before applying it.
            (2, 118) if input.body().len() < 20 => (0, None),
            (2, 118) => {
                let slot =
                    crate::bombs::Request::parse_with_remote(input.body(), true)?.owner_slot();
                (self.owned_slot(slot)?, None)
            }
            (2, 124 | 127) => {
                let slot = kr_wire::read_uint(
                    input
                        .body()
                        .get(1..2)
                        .ok_or_else(|| io::Error::other("missing room slot"))?,
                    kr_wire::Width::U8,
                )
                .map_err(io::Error::other)? as u8;
                (self.owned_slot(slot)?, None)
            }
            (2, 126) => {
                let trig = kr_wire::kr00967::trigger_item126(input.body())?;
                (self.owned_slot(trig.slot)?, None)
            }
            (2, 139) => {
                let place = kr_wire::kr00967::place_item139(input.body())?;
                (self.owned_slot(place.slot)?, None)
            }
            // RemoteBomb's 122 report carries the local actor slot in its
            // auxiliary byte. Route it to that session before invoking the
            // room ledger; treating 122 as room-wide would always execute
            // against session 0 and reject a bomb owned by the other seat.
            (2, 122) => {
                let report = kr_wire::kr00967::bomb_report122(input.body())?;
                if matches!(
                    report.reason,
                    kr_wire::kr00967::REMOTE_DETONATION_REASON | kr_wire::kr00967::BOMB_HIT_REASON
                ) {
                    (self.owned_slot(report.auxiliary)?, None)
                } else {
                    local_command(opcode, input.body(), count)?
                }
            }
            _ => local_command(opcode, input.body(), count)?,
        };
        let body = normalized.as_deref().unwrap_or(input.body());
        let session = &self.sessions[index];
        session.wait_journal().await?;
        driver.inspect().await?;
        let owner = driver.authorities()[index].clone();
        if !matches!(opcode, 44 | 59 | 79 | 231 | 238 | 240 | 528)
            && !crate::room::is_f2_inround_opcode(opcode)
        {
            owner
                .authorize_activity()
                .await
                .map_err(Driver::authority_error)?;
        }
        if count == 2 && matches!(opcode, 585 | 86 | 99 | 104) {
            emit_room_gate(
                resources,
                session,
                stream_id,
                serde_json::json!({
                    "event": "native_tls_room_secondary_authority",
                    "opcode": opcode,
                    "result": "waiting",
                }),
            );
            let secondary_authority = driver.authorities()[1].authorize_activity().await;
            emit_room_gate(
                resources,
                session,
                stream_id,
                serde_json::json!({
                    "event": "native_tls_room_secondary_authority",
                    "opcode": opcode,
                    "result": authority_result(secondary_authority.as_ref().err()),
                }),
            );
            secondary_authority.map_err(Driver::authority_error)?;
            if matches!(opcode, 585 | 86) {
                session.local_waiting_room(opcode, body)?;
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_room_request", "opcode": opcode, "players": count
                }));
                return Ok(true);
            }
        }
        if opcode == 99 {
            emit_room_gate(
                resources,
                session,
                stream_id,
                serde_json::json!({
                    "event": "native_tls_room_peer_wait",
                    "opcode": 99,
                    "result": "waiting",
                }),
            );
            let peer_ready = session.wait_peer_ready().await;
            emit_room_gate(
                resources,
                session,
                stream_id,
                serde_json::json!({
                    "event": "native_tls_room_peer_wait",
                    "opcode": 99,
                    "result": peer_ready_result(peer_ready.as_ref().err()),
                }),
            );
            peer_ready?;
            driver.inspect().await?;
        }
        if opcode == 96
            && body.len() == 6
            && let Ok(code) = kr_wire::read_uint(&body[..2], kr_wire::Width::U16)
            && kr_wire::kr00967::custom_map::is_custom_map_code(code as u16)
            && let Ok(table_idx) = kr_wire::read_uint(&body[2..6], kr_wire::Width::U32)
            && let Some(hub) = resources.full_game.as_ref()
            && let Ok(res) = hub.resolve_custom_map_for_room(
                owner.player().player_id,
                Some(code as u16),
                Some(table_idx as u32),
            )
        {
            session.select_custom_map(room_io::CustomMapRoomSelection {
                wire_id: res.wire_id,
                code: res.code,
                table_index: res.table_index,
                width: res.width,
                height: res.height,
                spawn_count: res.spawn_count,
                block_cells: &res.block_cells,
                broadcast_117: true,
            })?;
            return Ok(true);
        }
        let observation = if opcode == 92
            && resources.persist_character
            && self.preferences.get(index).is_some_and(Option::is_some)
        {
            if let Some((membership, character)) = session.prepare_character(body)? {
                let expected = self.preferences[index]
                    .as_ref()
                    .ok_or_else(|| io::Error::other("native character preference absent"))?
                    .revision;
                let deadline = Instant::now() + Duration::from_secs(2);
                let stored = loop {
                    match owner
                        .character_preference(Some((character, expected)))
                        .await
                    {
                        Ok(stored) => break stored,
                        Err(crate::account_bridge::Error::Backend(
                            crate::account_worker::Error::Busy
                            | crate::account_worker::Error::QueueExpired
                            | crate::account_worker::Error::Backend(crate::accounts::Error::Busy),
                        )) if Instant::now() < deadline => {
                            tokio::time::sleep(Duration::from_millis(20)).await
                        }
                        Err(_) => {
                            return Err(io::Error::other("native character persistence denied"));
                        }
                    }
                };
                self.preferences[index] = Some(stored);
                session.persisted_character(membership, body)?
            } else {
                session.packet(opcode, body)?
            }
        } else {
            session.packet(opcode, body)?
        };
        if opcode == 122 {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_remote_detonation_observation",
                "session_index": index,
                "accepted": observation.bomb.as_ref().map(|b| b.accepted),
                "reason": observation.bomb.as_ref().map(|b| b.reason),
                "id": observation.bomb.as_ref().and_then(|b| b.id),
            }));
        }
        if resources.player_full_game_mode
            && driver.selected_channel_idx() == 5
            && let Some(fg) = resources.full_game.as_ref()
            && let Some(room_key) = session.public_room_key()
        {
            if opcode == 585 {
                let p = owner.player();
                let deliveries = fg.exchange_enter_room(
                    p.player_id,
                    p.display_name.clone(),
                    u32::from(room_key.session),
                    u8::MAX,
                )?;
                for delivery in deliveries {
                    super::live_fullgame::primary_write(driver, lane, send, &delivery).await?;
                }
            } else if opcode == 86 {
                fg.exchange_leave_room(owner.player().player_id, u32::from(room_key.session));
            }
        }
        if observation.hc_lucci_reward > 0 {
            super::credit_system_lucci_reward(
                resources,
                owner.player().player_id,
                observation.hc_lucci_reward,
                "hidden_catch_win",
            )
            .await?;
        }
        if !observation.character_stats.is_empty() {
            emit_room_gate(
                resources,
                session,
                stream_id,
                serde_json::json!({
                    "event": "native_tls_character_stats", "opcode": opcode,
                    "players": observation.character_stats, "pickup": observation.pickup,
                }),
            );
        }
        if let Some(ref d) = observation.pickup {
            let bytes_hex: String = body.iter().take(32).map(|b| format!("{b:02x}")).collect();
            let event_name = if d.accepted {
                "native_tls_pickup_accepted"
            } else {
                "native_tls_pickup_rejected"
            };
            let _ = resources.events.try_send(serde_json::json!({
                "event": event_name,
                "opcode": opcode,
                "reason": d.reason,
                "slot": d.slot,
                "index": d.index,
                "row": d.row,
                "col": d.column,
                "has_clearance": d.has_clearance,
                "client_tick": d.client_tick,
                "bytes_hex": bytes_hex,
                "stream_id": stream_id,
            }));
        }
        if let Some(notice) = observation.terrain_notice {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_terrain_notice",
                "opcode": opcode,
                "notice": notice,
                "stream_id": stream_id,
            }));
        }
        if let Some((reason, op, bytes, kind)) = observation.soft_guard_ignored {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_room_soft_guard_ignored",
                "reason": reason,
                "opcode": op,
                "bytes": bytes,
                "kind": kind,
                "bytes_hex": observation.soft_guard_hex,
                "detail": observation.soft_guard_detail,
            }));
        }
        if let Some((map_code, map_name)) = &observation.selected_map_info {
            let mut remembered = false;
            if !observation.selected_map_is_random
                && resources.player_full_game_mode
                && resources.database.is_some()
            {
                let database = resources.database.clone();
                let player_id = owner.player().player_id;
                let mode = session.waiting_mode();
                let code = *map_code;
                let name = map_name.clone();
                remembered = tokio::task::spawn_blocking(move || {
                    super::qol::remember_map(database.as_deref(), player_id, mode, code, &name)
                })
                .await
                .is_ok_and(|res| res.is_ok());
            }
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_room_map_selected",
                "map_code": map_code,
                "map_name": map_name,
                "random": observation.selected_map_is_random,
                "qol_remembered": remembered,
            }));
        }
        if opcode == kr_wire::kr00967::hidden_catch::HC_C2S_CLICK_238
            && let Ok(click) = kr_wire::kr00967::hidden_catch::HcClick238::decode(body)
        {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_hc_click_238",
                "round_id": click.round_id,
                "slot": click.slot,
                "x": click.x,
                "y": click.y,
            }));
        }
        if opcode == 129
            && let Ok(hit) = kr_wire::kr00967::f3_pve::MonStateReport129::decode(body)
        {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_coop_hit",
                "object": hit.object_id, "stage": hit.stage,
                "a": hit.state_a, "b": hit.state_b,
                "x": hit.tile_x, "y": hit.tile_y,
            }));
        }
        if matches!(opcode, 127 | 182 | 236) && !body.is_empty() {
            let subtype = kr_wire::read_uint(&body[..1], kr_wire::Width::U8)
                .ok()
                .map(|v| v as u8);
            let item_kind = if opcode == 127 && subtype == Some(0) {
                kr_wire::kr00967::item_use127(body)
                    .ok()
                    .map(|u| u.kind as u16)
            } else {
                None
            };
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_room_request",
                "opcode": opcode,
                "subtype": subtype,
                "item_kind": item_kind,
            }));
        } else {
            let _ = resources
                .events
                .try_send(serde_json::json!({"event":"native_tls_room_request","opcode":opcode}));
        }
        if opcode == 122
            && let Ok(report) = kr_wire::kr00967::remote_detonation122(body)
        {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_remote_detonation_decoded",
                "bomb_id": report.bomb_id,
                "row": report.row,
                "column": report.column,
                "slot": report.slot,
                "delay": report.delay,
            }));
        }
        Ok(true)
    }

    // Coalesce bursts without ticking room rules or advancing the periodic clock.
    // Wait for the cooldown first so a cancelled read cannot consume our wake.
    pub(super) async fn relay_ready(&self) {
        let Some(wake) = &self.relay_wake else {
            return std::future::pending().await;
        };
        if let Some(deadline) = self.next_pump {
            tokio::time::sleep_until(deadline).await;
        }
        wake.notified().await;
    }

    pub(super) async fn relay_only(&mut self, driver: &mut Driver) -> io::Result<()> {
        self.next_pump = Some(tokio::time::Instant::now() + Duration::from_millis(8));
        if let Some(primary) = self.sessions.first() {
            driver
                .inspect()
                .await
                .map_err(|e| room_poll_failure(e, "authority", None))?;
            primary
                .pump_relay()
                .await
                .map_err(|e| room_poll_failure(e, "relay", None))?;
        }
        Ok(())
    }

    pub(super) async fn poll(
        &mut self,
        driver: &mut Driver,
        lane: &mut Lane,
        send: &mut quinn::SendStream,
        resources: &Resources,
        stream_id: u64,
    ) -> io::Result<()> {
        let per_session = if self
            .sessions
            .iter()
            .any(room_io::Session::allows_f1e_dynamic_scripts)
        {
            256
        } else {
            16
        };
        let queue_bound = per_session * self.sessions.len();
        if let Some(primary) = self.sessions.first() {
            driver
                .inspect()
                .await
                .map_err(|error| room_poll_failure(error, "authority", None))?;
            if self
                .sessions
                .iter()
                .any(|session| !session.channel_current())
            {
                return Err(room_poll_failure(
                    io::Error::other("native room channel retired"),
                    "membership",
                    None,
                ));
            }
            primary
                .tick()
                .map_err(|error| room_poll_failure(error, "tick", None))?;
            primary
                .pump_relay()
                .await
                .map_err(|error| room_poll_failure(error, "relay", None))?;
            for (index, session) in self.sessions.iter_mut().enumerate() {
                while let Ok(batch) = session.inbox.try_recv() {
                    if self.pending.len() >= queue_bound {
                        return Err(room_poll_failure(
                            io::Error::other("native room timer queue bound"),
                            "queue",
                            None,
                        ));
                    }
                    self.pending.push((index, batch));
                }
            }
        }
        self.pending.sort_by_key(|(_, batch)| batch.due);
        while self
            .pending
            .first()
            .is_some_and(|(_, batch)| batch.due <= Instant::now())
        {
            let (index, mut batch) = self.pending.remove(0);
            let session = &self.sessions[index];
            driver
                .inspect()
                .await
                .map_err(|error| room_poll_failure(error, "authority", None))?;
            if !session.valid(&batch) {
                continue;
            }
            if let Some(ticket) = &batch.journal {
                ticket
                    .wait()
                    .await
                    .map_err(|error| room_poll_failure(error, "journal", None))?;
                driver
                    .inspect()
                    .await
                    .map_err(|error| room_poll_failure(error, "authority", None))?;
                if !session.valid(&batch) {
                    continue;
                }
            }
            if !session
                .prepare_delivery(&mut batch)
                .map_err(|error| room_poll_failure(error, "prepare_batch", None))?
            {
                continue;
            }
            for (label, reply) in &batch.packets {
                if !session
                    .authorize_batch_source(&batch)
                    .await
                    .map_err(|error| room_poll_failure(error, "batch_source", Some(reply.opcode)))?
                {
                    break;
                }
                driver
                    .inspect()
                    .await
                    .map_err(|error| room_poll_failure(error, "authority", None))?;
                if !session.valid(&batch) {
                    if resources.player_full_game_mode
                        && matches!(batch.guard, room_io::Guard::RoomChat { .. })
                    {
                        break;
                    }
                    return Err(room_poll_failure(
                        io::Error::other("native room batch retired"),
                        "membership",
                        Some(reply.opcode),
                    ));
                }
                let Some(mut reply) = session
                    .project(reply)
                    .map_err(|error| room_poll_failure(error, "project", Some(reply.opcode)))?
                else {
                    continue;
                };
                if reply.opcode == 91 {
                    continue;
                }
                if reply.opcode == 121
                    && resources.project_own291_level
                    && let Some(service) = &resources.account_service
                {
                    let mut pre = Vec::with_capacity(driver.authorities().len());
                    for owner in driver.authorities() {
                        let profile = service
                            .profile_get(owner.player().player_id)
                            .await
                            .map_err(|error| {
                                room_poll_failure(
                                    io::Error::other(format!("pre-match profile: {error:?}")),
                                    "project",
                                    Some(121),
                                )
                            })?;
                        let exp_u64 = u64::try_from(profile.exp).map_err(|_| {
                            room_poll_failure(
                                io::Error::other("negative profile exp"),
                                "project",
                                Some(121),
                            )
                        })?;
                        pre.push(exp_u64);
                    }
                    self.pre_match_exp = pre;
                }
                if reply.opcode == 175
                    && resources.project_own291_level
                    && let Some(service) = &resources.account_service
                {
                    let policy = service.settings().policy();
                    let settlement = match (&batch.guard, &batch.journal) {
                        (room_io::Guard::Outcome(_, round), Some(ticket)) => ticket.rewards(*round),
                        _ => None,
                    };
                    let settled = settlement
                        .as_ref()
                        .map_or(&[][..], |r| r.players.as_slice());
                    let mut earned = std::collections::BTreeMap::new();
                    let mut updates = Vec::with_capacity(self.sessions.len());
                    for (idx, (member_session, owner)) in self
                        .sessions
                        .iter()
                        .zip(driver.authorities().iter())
                        .enumerate()
                    {
                        let mut owned_slot = None;
                        for candidate in 0..8u8 {
                            if member_session
                                .owns_slot(candidate)
                                .map_err(|e| room_poll_failure(e, "project", Some(175)))?
                            {
                                owned_slot = Some(candidate);
                                break;
                            }
                        }
                        let Some(slot) = owned_slot else {
                            continue;
                        };
                        let profile = service
                            .profile_get(owner.player().player_id)
                            .await
                            .map_err(|error| {
                                room_poll_failure(
                                    io::Error::other(format!("post-match profile: {error:?}")),
                                    "project",
                                    Some(175),
                                )
                            })?;
                        let unlock_all = resources.is_unlock_all();
                        let raw_level = kr_wire::kr00967::wire_level_u16(profile.level)
                            .map_err(|e| room_poll_failure(e, "project", Some(175)))?;
                        let raw_exp = u64::try_from(profile.exp).map_err(|_| {
                            room_poll_failure(
                                io::Error::other("negative profile exp"),
                                "project",
                                Some(175),
                            )
                        })?;
                        let before = self.pre_match_exp.get(idx).copied();
                        if !unlock_all
                            && let Some(before) = before
                            && let Some(row) = settled
                                .iter()
                                .find(|r| r.slot == slot && r.player_id == owner.player().player_id)
                        {
                            earned.insert(
                                slot,
                                policy.earned_permille(before, row.exp_delta.max(0) as u64),
                            );
                        }
                        let level = super::display_level_u16(raw_level, unlock_all);
                        let exp_u64 = super::display_exp_u64(raw_exp, unlock_all);
                        let new_permille =
                            u16::try_from(policy.exp_permille_for(exp_u64).min(999)).unwrap_or(999);
                        let old_permille = before.map_or(0, |exp| {
                            policy.exp_permille_for(super::display_exp_u64(exp, unlock_all)) as u16
                        });
                        updates.push((
                            slot,
                            kr_wire::kr00967::RowProgression175 {
                                old_exp_permille: old_permille,
                                new_exp_permille: new_permille,
                                level,
                            },
                        ));
                    }
                    let mut rewards = Vec::new();
                    for row in settled {
                        let peer_progress = settlement
                            .as_ref()
                            .filter(|_| {
                                !resources.is_unlock_all() && !earned.contains_key(&row.slot)
                            })
                            .and_then(|r| r.exp_before.get(&row.slot))
                            .map(|&before| {
                                let after = before.saturating_add(row.exp_delta.max(0) as u64);
                                (
                                    policy.exp_permille_for(before) as u16,
                                    policy.exp_permille_for(after) as u16,
                                )
                            });
                        rewards.push((
                            row.slot,
                            kr_wire::kr00967::RowReward175 {
                                exp: row.exp_delta.clamp(0, i64::from(u16::MAX)) as u16,
                                // Six visible decimal digits in this client.
                                lucci: row.lucci_delta.clamp(0, 999_999) as u32,
                                peer_progress,
                                exp_permille: earned.get(&row.slot).copied().unwrap_or_default(),
                            },
                        ));
                    }
                    if !updates.is_empty() {
                        reply.payload = kr_wire::kr00967::patch_rank175_result(
                            &reply.payload,
                            &updates,
                            &rewards,
                        )
                        .map_err(|e| room_poll_failure(e, "project", Some(175)))?;
                        let summary: Vec<_> = updates
                            .iter()
                            .map(|(slot, p)| {
                                serde_json::json!({
                                    "slot": slot,
                                    "old_exp_permille": p.old_exp_permille,
                                    "new_exp_permille": p.new_exp_permille,
                                    "level": p.level,
                                })
                            })
                            .collect();
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_economy_175_projected",
                            "updates": summary,
                        }));
                    }
                }
                if driver.selected_channel_idx() == 5
                    && matches!(
                        (reply.opcode, label.as_str()),
                        (86, "create86") | (87, "join87")
                    )
                {
                    let sel_off = if reply.opcode == 86 && reply.payload.len() == 11 {
                        Some(7)
                    } else if reply.opcode == 87 && reply.payload.len() == 7 {
                        Some(5)
                    } else {
                        None
                    };
                    if let Some(off) = sel_off
                        && let Ok(sel) =
                            kr_wire::read_uint(&reply.payload[off..off + 1], kr_wire::Width::U8)
                    {
                        // Verified in `kr-full.exe` (`sub_815740 -> sub_DAEB30` & `sub_8169C0 -> sub_DAEC80`):
                        // - `byte[1] == 0` -> `SetStage(17)` (`CExchangeStage`, 2-seat direct trade!)
                        // - `byte[1] == 1` -> `SetStage(16)` (`CChattingStage`, 12-seat chat lounge!)
                        // `rewrite_exchange_create81` stores `sel = 1` for Exchange and `sel = 0` for Chat.
                        let room_kind_wire =
                            kr_wire::write_uint(if sel == 1 { 0 } else { 1 }, kr_wire::Width::U8)
                                .map_err(|e| {
                                room_poll_failure(
                                    io::Error::other(e),
                                    "project",
                                    Some(reply.opcode),
                                )
                            })?[0];
                        if reply.opcode == 86 {
                            let mut ex86 = Vec::with_capacity(8);
                            ex86.push(reply.payload[0]); // err = 0
                            ex86.push(room_kind_wire); // 0 = CExchangeStage (17), 1 = CChattingStage (16)
                            ex86.extend_from_slice(&reply.payload[1..3]); // u16 session
                            ex86.extend_from_slice(&reply.payload[3..7]); // u32 room_id
                            reply.payload = ex86;
                        } else {
                            reply.payload[1] = room_kind_wire;
                        }
                    }
                }
                driver
                    .lobby_reply(lane, send, reply.opcode, &reply.payload)
                    .await
                    .map_err(|error| room_poll_failure(error, "write", Some(reply.opcode)))?;
                if reply.opcode == 175 {
                    super::emit_lucci_135(driver, lane, send, resources, "post_match_175")
                        .await
                        .map_err(|error| room_poll_failure(error, "write", Some(135)))?;
                    if let (Some(fg), Some(owner)) =
                        (&resources.full_game, driver.authorities().first())
                        && let Some(first_sess) = self.sessions.first()
                    {
                        let mut own_slot = None;
                        for candidate in 0..8u8 {
                            if first_sess.owns_slot(candidate).unwrap_or(false) {
                                own_slot = Some(candidate);
                                break;
                            }
                        }
                        if let Some(slot) = own_slot {
                            let won = slot_won_in_rank175(&reply.payload, slot);
                            let duration = match batch.guard {
                                room_io::Guard::Outcome(_, round) => {
                                    first_sess.festa_duration(round)
                                }
                                _ => None,
                            };
                            let _ = fg
                                .settle_player_match_outcome(
                                    owner.player().player_id,
                                    won,
                                    duration,
                                )
                                .await;
                        }
                    }
                    // The KR client starts its result banner from S->C 175,
                    // consumes the 135 economy refresh, and only then opens
                    // LuckyCard after the banner completes. Keep the offer
                    // after both result/economy packets so it cannot corrupt
                    // the result reward digits. Opcode, persistence and claim
                    // semantics remain unchanged.
                    if resources.player_full_game_mode
                        && let (Some(fg), Some(owner)) =
                            (&resources.full_game, driver.authorities().first())
                    {
                        let round_tag = match &batch.guard {
                            room_io::Guard::Outcome(_, round) => i64::try_from(*round).unwrap_or(0),
                            _ => 0,
                        };
                        if let Ok(offers) =
                            fg.emit_lucky_card_offer_584(owner.clone(), round_tag).await
                        {
                            for pkt in offers {
                                let _ =
                                    super::live_fullgame::primary_write(driver, lane, send, &pkt)
                                        .await;
                            }
                        }
                    }
                }
                if reply.opcode == 153 && label == "peer153" {
                    super::emit_lucci_rate_300(driver, lane, send, resources, "peer153")
                        .await
                        .map_err(|error| room_poll_failure(error, "write", Some(300)))?;
                }
                if reply.opcode == 153 && label == "peer153" && resources.enable_b4_live_probe {
                    super::emit_b4_f6_stage_553(driver, lane, send, resources)
                        .await
                        .map_err(|error| room_poll_failure(error, "write", Some(553)))?;
                }
                let event = match (reply.opcode, label.as_str()) {
                    (110, "ready110") => Some("native_tls_room_ready_written"),
                    (121, "start121") => Some("native_tls_room_start_written"),
                    (153, "peer153") => Some("native_tls_room_peer_written"),
                    _ => None,
                };
                if let Some(event) = event {
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": event,
                        "opcode": reply.opcode,
                        "stream_id": stream_id,
                    }));
                } else if matches!(
                    reply.opcode,
                    158 | 159
                        | 160
                        | 164
                        | 165
                        | 168
                        | 170
                        | 172
                        | 149
                        | 173
                        | 175
                        | 176
                        | 180
                        | 196
                        | 198
                        | 199
                        | 203
                        | 204
                        | 205
                        | 212
                        | 350
                        | 351
                        | 353
                        | 355
                        | 357
                        | 600
                        | 614
                        | 617
                        | 624
                        | 659
                        | 662
                ) {
                    let mut ev = serde_json::json!({
                        "event": "native_tls_room_s2c",
                        "opcode": reply.opcode,
                        "label": label,
                        "stream_id": stream_id,
                    });
                    if label == "life170-19" {
                        ev["payload_len"] = serde_json::json!(reply.payload.len());
                        ev["payload_hex"] = serde_json::json!(
                            reply
                                .payload
                                .iter()
                                .take(96)
                                .map(|b| format!("{b:02x}"))
                                .collect::<String>()
                        );
                        if reply.payload.len() >= 14
                            && let Ok(stream) = kr_wire::kr00967::decode_bytes(&reply.payload[10..])
                        {
                            ev["stream_len"] = serde_json::json!(stream.len());
                            ev["stream_hex"] = serde_json::json!(
                                stream
                                    .iter()
                                    .take(96)
                                    .map(|b| format!("{b:02x}"))
                                    .collect::<String>()
                            );
                            if stream.len() >= 11 && stream[0] == 24 && stream[5] == 0 {
                                let count = usize::from(stream[10]);
                                let tail = &stream[11..];
                                if tail.len() == count * 8 {
                                    let drops: Vec<serde_json::Value> = tail
                                        .as_chunks::<8>()
                                        .0
                                        .iter()
                                        .map(|e| {
                                            serde_json::json!({
                                                "row": e[0],
                                                "col": e[1],
                                                "index": u32::from_le_bytes([e[2], e[3], e[4], e[5]]),
                                                "kind": u16::from_le_bytes([e[6], e[7]]),
                                            })
                                        })
                                        .collect();
                                    ev["drops"] = serde_json::Value::Array(drops);
                                }
                            }
                        }
                    }
                    let _ = resources.events.try_send(ev);
                }
            }
            session
                .finish(&batch)
                .map_err(|error| room_poll_failure(error, "finish_batch", None))?;
            if batch.outcome_complete.is_some() {
                if let Some(summary) = session.sync_audit_summary() {
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_room_sync_audit_summary",
                        "stream_id": stream_id,
                        "summary": summary,
                    }));
                }
                // Input drivers can wait for each recipient's room refresh
                // instead of treating the result or the return packet as Idle.
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_room_return_refreshed",
                    "stream_id": stream_id,
                }));
            }
            if batch.setup.is_some() {
                emit_room_gate(
                    resources,
                    session,
                    stream_id,
                    serde_json::json!({
                        "event": "native_tls_room_setup_written", "players": self.sessions.len()
                    }),
                );
            }
            if batch.packets.iter().any(|(alias, _)| alias == "return241") {
                self.sessions.clear();
                self.exchange_ready_sent = false;
                self.relay_wake = None;
                self.next_pump = None;
                self.pending.clear();
                resources
                    .lobby
                    .lock()
                    .await
                    .as_ref()
                    .ok_or_else(|| io::Error::other("native lobby absent"))?
                    .returned()?;
                if let Some(bm) = &resources.bot_manager {
                    let bm = bm.clone();
                    tokio::spawn(async move {
                        bm.sweep_humanless_rooms().await;
                    });
                }
                self.visit_lobby(driver, resources)?;
            }
        }
        if self.sessions.is_empty() {
            if let Some(visit) = self.lobby_chat.as_mut() {
                // One tick drains at most the queue bound even if new
                // messages arrive while checking the source and recipient.
                for _ in 0..lobby_chat::QUEUE {
                    let Some(message) = visit.receive() else {
                        break;
                    };
                    if message.source_is_current().await {
                        driver
                            .inspect()
                            .await
                            .map_err(|error| room_poll_failure(error, "authority", None))?;
                        if message.source_still_current() {
                            driver
                                .lobby_reply(lane, send, message.opcode, &message.body)
                                .await?;
                        }
                    }
                }
            }
            let mut lobby_guard = resources.lobby.lock().await;
            let lobby = lobby_guard
                .as_mut()
                .ok_or_else(|| io::Error::other("native lobby absent"))?;
            if lobby.changed()? {
                let catalog = lobby.catalog_since(&self.known)?;
                for (opcode, body) in catalog.packets {
                    driver.lobby_reply(lane, send, opcode, &body).await?;
                }
                self.known = catalog.tuples;
            }
            if resources.enable_b4_live_probe {
                let lobby_users = lobby.lobby_users()?;
                drop(lobby_guard);
                let names_only: Vec<&[u8]> =
                    lobby_users.iter().map(|u| u.name.as_slice()).collect();
                let prev_names: Vec<&[u8]> = self
                    .last_lobby_users
                    .iter()
                    .map(|(n, _)| n.as_slice())
                    .collect();
                if names_only != prev_names {
                    self.last_lobby_users = super::emit_b4_lobby_user_list_69(
                        driver,
                        lane,
                        send,
                        resources,
                        &lobby_users,
                    )
                    .await?;
                }
            }
        }
        Ok(())
    }
}

fn slot_won_in_rank175(body: &[u8], target_slot: u8) -> bool {
    if body.len() < 4 || target_slot >= 16 {
        return false;
    }
    let Ok(stream) = kr_wire::kr00967::decode_bytes(&body[4..]) else {
        return false;
    };
    if stream.len() < 22 || stream[0] != 24 || stream[5] != 0 {
        return false;
    }
    let mut pos = 6 + 16;
    for slot in 0..16u8 {
        if pos >= stream.len() {
            return false;
        }
        match stream[pos] {
            1 => {
                if pos + 131 > stream.len() {
                    return false;
                }
                if slot == target_slot {
                    // KR 00967 CA.exe 0xa32640: row[5] == 0 (WIN) or 1 (PERFECT) both win.
                    return matches!(stream[pos + 5], 0 | 1);
                }
                pos += 131;
            }
            0 => {
                if slot == target_slot {
                    return false;
                }
                pos += 1;
            }
            _ => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{authority_result, peer_ready_result};
    use std::io;

    #[test]
    fn peer_ready_result_keeps_bounded_runtime_labels() {
        assert_eq!(peer_ready_result(None), "ready");
        assert_eq!(
            peer_ready_result(Some(&io::Error::other(
                "authenticated peer readiness deadline"
            ))),
            "deadline"
        );
        assert_eq!(
            peer_ready_result(Some(&io::Error::other(
                "loading changed during peer readiness"
            ))),
            "loading_changed"
        );
        assert_eq!(
            peer_ready_result(Some(&io::Error::other("unexpected internal detail"))),
            "other"
        );
        assert_eq!(authority_result(None), "ready");
        assert_eq!(
            authority_result(Some(&crate::account_bridge::Error::Denied)),
            "roster_mismatch"
        );
        assert_eq!(
            authority_result(Some(&crate::account_bridge::Error::InvalidInput)),
            "denied"
        );
    }

    #[test]
    fn slot_won_in_rank175_accepts_both_win_and_perfect() {
        use super::slot_won_in_rank175;
        let roster = [(0, 0), (1, 1)];
        let normal = kr_wire::kr00967::rank175_players_outcome(&roster, 0, false).unwrap();
        let perfect = kr_wire::kr00967::rank175_players_outcome(&roster, 0, true).unwrap();
        let draw = kr_wire::kr00967::rank175_draw_players(&roster).unwrap();
        assert!(slot_won_in_rank175(&normal, 0));
        assert!(!slot_won_in_rank175(&normal, 1));
        assert!(slot_won_in_rank175(&perfect, 0));
        assert!(!slot_won_in_rank175(&perfect, 1));
        assert!(!slot_won_in_rank175(&draw, 0));
        assert!(!slot_won_in_rank175(&draw, 1));
    }
}
