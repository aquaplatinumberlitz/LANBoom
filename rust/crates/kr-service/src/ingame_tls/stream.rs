use super::*;

pub(super) async fn stream(
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
    id: u64,
    resources: Arc<Resources>,
    transport: quinn::Connection,
    guest_name: Option<String>,
    live: Option<Arc<live_fullgame::ConnectionLive>>,
) -> io::Result<()> {
    let port = prelogin::accept_header(&mut recv, &resources.ports)
        .await
        .map_err(|e| native_failure(e, "native_stream_header", None, None))?;
    let hello_frame = match &resources.wda_channel_hello {
        Some((ch_port, wda_hello)) if *ch_port == port => wda_hello.as_slice(),
        _ => resources.hello.as_slice(),
    };
    tokio::time::timeout(Duration::from_secs(2), send.write_all(hello_frame))
        .await
        .map_err(|_| io::Error::other("native hello deadline"))?
        .map_err(io::Error::other)?;
    let mut sequence = 40;
    let first = match native::read(&mut recv, &mut sequence).await {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
        result => result.map_err(|e| native_failure(e, "native_frame_read", None, None))?,
    };
    if first.opcode == 0 {
        tokio::time::timeout(Duration::from_secs(2), send.write_all(&resources.wcp))
            .await
            .map_err(|_| io::Error::other("native WCP deadline"))?
            .map_err(io::Error::other)?;
        let mut extra = [0; 1];
        let _ = tokio::time::timeout(Duration::from_secs(120), recv.read(&mut extra)).await;
        return Ok(());
    }
    if first.opcode == 6
        && let Some(live) = &live
        && live.hub.has_social()
        && resources.lobby.lock().await.is_some()
    {
        // The auxiliary lane borrows the primary authority only while its
        // matching Plaza entry is pending. Its failure retires only this lane.
        if let Err(error) = live
            .square(&resources, id, first, sequence, &mut send, &mut recv)
            .await
        {
            let mut event = owner_ended(&Err(native_failure(error, "native_square", None, None)));
            event["event"] = serde_json::json!("native_tls_square_stream_ended");
            let _ = resources.events.try_send(event);
        }
        return Ok(());
    }
    let mut first = first;
    let mut pre65_rebind = false;
    if first.opcode == 5 && resources.player_full_game_mode && first.payload_len() == 9 {
        resources.lobby.lock().await.take();
        if let Some(bm) = &resources.bot_manager {
            let bm = bm.clone();
            tokio::spawn(async move {
                bm.sweep_humanless_rooms().await;
            });
        }
        let (moved_player, target_idx) = {
            let mut owner = resources.owner.lock().await;
            let driver = owner
                .as_mut()
                .ok_or_else(|| io::Error::other("native hot channel owner absent"))?;
            let pid = driver.authorities().first().map(|a| a.player().player_id);
            let idx = driver
                .redirect_hot_channel_select(&mut send, first.body(), 43)
                .await?;
            (pid, idx)
        };
        if let (Some(live), Some(pid)) = (&live, moved_player) {
            live.hub.evict_primary_for_channel_move(pid).await;
        }
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_channel_switched",
            "sub_idx": target_idx,
            "via": "stream5",
            "stream_id": id,
        }));
        let mut extra = [0u8; 1];
        let _ = tokio::time::timeout(Duration::from_secs(3), recv.read(&mut extra)).await;
        return Ok(());
    }
    if first.opcode == 65 {
        if !resources.player_full_game_mode
            && kr_wire::kr00967::f4_shop_mypage::ChannelMovePre65::decode(first.body()).is_err()
        {
            return Err(native_failure(
                io::Error::other("native channel move pre65 shape"),
                "native_first_opcode",
                Some(65),
                None,
            ));
        }
        let ack_body = kr_wire::kr00967::f4_shop_mypage::ChannelMovePreAck63 { ok: true }
            .encode()
            .map_err(io::Error::other)?;
        let ack_frame = kr_wire::kr00967::encode(63, &ack_body, 43).map_err(io::Error::other)?;
        tokio::time::timeout(Duration::from_secs(2), send.write_all(&ack_frame))
            .await
            .map_err(|_| io::Error::other("native channel move ack63 deadline"))?
            .map_err(io::Error::other)?;
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_channel_move_pre65_acked",
            "stream_id": id,
        }));
        loop {
            match tokio::time::timeout(
                Duration::from_secs(15),
                native::read(&mut recv, &mut sequence),
            )
            .await
            {
                Err(_) => return Ok(()),
                Ok(Err(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::NotConnected
                    ) =>
                {
                    return Ok(());
                }
                Ok(Err(error)) => {
                    return Err(native_failure(error, "native_frame_read", Some(65), None));
                }
                Ok(Ok(next_input)) if next_input.opcode == 66 => {
                    continue;
                }
                Ok(Ok(next_input)) if next_input.opcode == 5 && next_input.payload_len() == 9 => {
                    resources.lobby.lock().await.take();
                    if let Some(bm) = &resources.bot_manager {
                        let bm = bm.clone();
                        tokio::spawn(async move {
                            bm.sweep_humanless_rooms().await;
                        });
                    }
                    let (moved_player, target_idx) = {
                        let mut owner = resources.owner.lock().await;
                        let driver = owner
                            .as_mut()
                            .ok_or_else(|| io::Error::other("native hot channel owner absent"))?;
                        let pid = driver.authorities().first().map(|a| a.player().player_id);
                        let idx = driver
                            .redirect_hot_channel_select(&mut send, next_input.body(), 46)
                            .await?;
                        (pid, idx)
                    };
                    if let (Some(live), Some(pid)) = (&live, moved_player) {
                        live.hub.evict_primary_for_channel_move(pid).await;
                    }
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_channel_switched",
                        "sub_idx": target_idx,
                        "via": "pre65_5",
                        "stream_id": id,
                    }));
                    let mut extra = [0u8; 1];
                    let _ =
                        tokio::time::timeout(Duration::from_secs(3), recv.read(&mut extra)).await;
                    return Ok(());
                }
                Ok(Ok(next_input)) if next_input.opcode == 6 => {
                    resources.lobby.lock().await.take();
                    if let Some(bm) = &resources.bot_manager {
                        let bm = bm.clone();
                        tokio::spawn(async move {
                            bm.sweep_humanless_rooms().await;
                        });
                    }
                    let moved_player = {
                        let mut owner_guard = resources.owner.lock().await;
                        if let Some(driver) = owner_guard.as_mut() {
                            let pid = driver.authorities().first().map(|a| a.player().player_id);
                            if resources.player_full_game_mode {
                                let target_idx =
                                    driver.prepare_hot_channel_rebind(next_input.body())?;
                                let _ = resources.events.try_send(serde_json::json!({
                                    "event": "native_tls_channel_switched",
                                    "sub_idx": target_idx,
                                    "via": "pre65",
                                    "stream_id": id,
                                }));
                            } else {
                                let _ = driver.prepare_hot_channel_rebind(next_input.body());
                            }
                            pid
                        } else {
                            None
                        }
                    };
                    if let (Some(live), Some(pid)) = (&live, moved_player) {
                        live.hub.evict_primary_for_channel_move(pid).await;
                    }
                    first = next_input;
                    pre65_rebind = resources.player_full_game_mode;
                    break;
                }
                Ok(Ok(_)) if resources.player_full_game_mode => continue,
                Ok(Ok(_)) => return Ok(()),
            }
        }
    }
    let mut lane = match first.opcode {
        1 | 62 => Lane::login(id)?,
        6 if pre65_rebind => Lane::channel_after_pre65(id)?,
        6 => Lane::channel(id)?,
        66 => return Ok(()),
        _ => {
            return Err(native_failure(
                io::Error::other("native first opcode"),
                "native_first_opcode",
                Some(first.opcode),
                None,
            ));
        }
    };
    let mut pending = Some(first);
    let mut map_requests = 0u32;
    let mut last_lobby_table238_sent: Option<Instant> = None;
    let mut f4_lobby_585_count = 0u32;
    let mut f4_shop_573_count = 0u32;
    let mut f4_shop_20_count = 0u8;
    let mut in_magic_book_market = false;
    let mut f4_mypage_69_count = 0u8;
    let mut f4_ui_request_count = 0u32;
    let mut f4_sys_item_51_sent = false;
    let mut f4_shop_exit_pending_return = false;
    // CAMarble's lobby script is mounted once per native lobby stream.  The
    // client can resend zero-585 while refreshing the lobby or opening the
    // exit dialog; replaying S->C 273 at that point opens a `CAMarble2.luc`
    // notification over the exit flow and prevents CA.exe from closing.
    let mut f6_camarble_sync_sent = false;
    let mut pending_f6_camarble_sync_273: Option<crate::f5_choco_router::C4Delivery> = None;
    let mut room_character_change = false;
    let mut profile_exit = ProfileExit::default();
    let mut profile_items = None;
    let mut awaiting_preview_reset = false;
    let mut session_map_bookmarks: Vec<String> = Vec::new();
    let mut stage_exit_103_sent = false;
    let mut room = room::State::default();
    let mut primary: Option<live_fullgame::Primary> = None;
    let mut lobby_fishing = crate::plaza_fishing::PlazaFishingState::default();
    let mut clock = tokio::time::interval(Duration::from_millis(100));
    let mut last = (None, None);
    let result = async {
        loop {
            let input = if let Some(input) = pending.take() {
                input
            } else {
                // Retain this read future across ticks so fragmented native
                // headers are never lost by cancellation and a fresh read.
                let probe = resources.enable_b4_live_probe;
                let full_game = resources.player_full_game_mode;
                let player_mode = full_game && lane.in_lobby();
                let live_limits = live.as_ref().filter(|_| lane.in_lobby());
                let read = native::read_with_payload_limit(&mut recv, &mut sequence, move |opcode| {
                    if let Some(limit) = live_limits.and_then(|live| live.hub.body_limit(opcode)) {
                        Some(limit)
                    } else if probe {
                        B4ProbeFamily::for_opcode(opcode)
                            .map(B4ProbeFamily::body_limit)
                            .or(player_mode.then_some(4096))
                    } else if player_mode || (full_game && matches!(opcode, 691 | 692)) {
                        Some(if opcode == 268 { 65_536 } else { 4096 })
                    } else {
                        None
                    }
                });
                tokio::pin!(read);
                loop {
                    tokio::select! {
                        input = &mut read => {
                            match input {
                                Err(e) if lane.is_closing_after_channel_move()
                                    && matches!(
                                        e.kind(),
                                        io::ErrorKind::UnexpectedEof
                                            | io::ErrorKind::ConnectionReset
                                            | io::ErrorKind::NotConnected
                                    ) =>
                                {
                                    return Ok(());
                                }
                                Err(e) if e.kind() == io::ErrorKind::NotConnected
                                    && transport.close_reason().as_ref().is_some_and(peer_closed_normally) =>
                                {
                                    // Own the normal close at the connection level. Do
                                    // not mark the DB roster stale here while its health
                                    // poll can still be running.
                                    return Ok(());
                                }
                                result => break result.map_err(|e|
                                    native_failure(e, "native_frame_read", None, None))?,
                            }
                        }
                        _ = room.relay_ready(), if lane.in_lobby() && room.in_room() => {
                            let mut owner = resources.owner.lock().await;
                            let driver = owner.as_mut().ok_or_else(|| io::Error::other("native owner absent"))?;
                            room.relay_only(driver).await.map_err(|error| room_poll_stream(error, id))?;
                        }
                        _ = clock.tick(), if lane.in_lobby() => {
                            let mut owner = resources.owner.lock().await;
                            let driver = owner.as_mut().ok_or_else(|| io::Error::other("native owner absent"))?;
                            if let Some(sync273) = pending_f6_camarble_sync_273.take() {
                                if resources
                                    .camarble_pak_ready
                                    .load(std::sync::atomic::Ordering::Acquire)
                                {
                                    live_fullgame::primary_write(driver, &mut lane, &mut send, &sync273)
                                        .await?;
                                    let _ = resources.events.try_send(serde_json::json!({
                                        "event": "native_tls_f6_camarble_sync_273",
                                        "opcodes": [273],
                                        "deferred_until_wda": true,
                                        "stream_id": id,
                                    }));
                                } else {
                                    pending_f6_camarble_sync_273 = Some(sync273);
                                }
                            }
                            room.poll(driver, &mut lane, &mut send, &resources, id).await
                                .map_err(|error| room_poll_stream(error, id))?;
                            if lobby_fishing.is_active() {
                                for (op, body) in lobby_fishing.poll_timer(Instant::now())? {
                                    driver.lobby_reply(&mut lane, &mut send, op, &body).await?;
                                    if op == kr_wire::kr00967::f2_special::FISHING_EVT_OPCODE
                                        && body.len() == 5
                                    {
                                        let _ = resources.events.try_send(serde_json::json!({
                                            "event": "native_tls_plaza_fishing_bite_651",
                                            "stream_id": id,
                                        }));
                                    }
                                }
                            }
                        }
                        delivery = async { primary.as_mut().expect("registered primary").recv().await }, if primary.is_some() => {
                            let delivery = delivery?;
                            let mut owner = resources.owner.lock().await;
                            let driver = owner.as_mut().ok_or_else(|| io::Error::other("native owner absent"))?;
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                            primary.as_mut().expect("registered primary").sent(&delivery);
                        }
                    }
                }
            };
            let subtype = if input.opcode == 127 {
                input.body().get(..1).and_then(|body|
                    kr_wire::read_uint(body, kr_wire::Width::U8).ok()).map(|v| v as u8)
            } else {
                None
            };
            last = (Some(input.opcode), subtype);
            charge_bytes(&resources, &input, lane.in_lobby())?;
            let mut owner = resources.owner.lock().await;
            if matches!(input.opcode, 1 | 62)
                && owner
                    .as_ref()
                    .is_none_or(|d| !d.has_roster() && d.login_connection() != id)
            {
                *owner = Some(Driver::new(
                    LocalSession::new(resources.client.clone(), id)
                        .map_err(|_| io::Error::other("native owner creation"))?
                        .with_guest_name(guest_name.clone())
                        .with_unlock_all_state(resources.unlock_all_state.clone()),
                    resources.templates.clone(),
                )?);
            }
            let driver = owner
                .as_mut()
                .ok_or_else(|| io::Error::other("native owner absent"))?;
            let opcode = input.opcode;
            if opcode == 99 {
                let body = input.body();
                let port_field = body
                    .get(8..10)
                    .and_then(|field| kr_wire::read_uint(field, kr_wire::Width::U16).ok());
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_loading99_wire_outer",
                    "bytes": body.len(),
                    "port_field": port_field,
                    "sha256": crate::sha256_hex(body),
                }));
            }
            // In-room character selection (92) can bracket a transient 512
            // removal. Keep dispatching it, but do not erase MyPage gear.
            if opcode == 771 {
                profile_items = None;
            } else if opcode == 770 && matches!(profile_exit, ProfileExit::Equipment) {
                profile_items = profile_items_770(input.body());
            }
            let profile_refresh = profile_exit.observe(opcode);
            let mode = if opcode == 512 {
                input.body().get(..1).and_then(|b| kr_wire::read_uint(b, kr_wire::Width::U8).ok())
            } else {
                None
            };
            // The next MyPage open can report the inverse of the preview,
            // even though the new 224 already shows the committed equipment.
            let profile_switch = profile_refresh && !room.in_room() && mode == Some(3);
            let character_refresh = if room.in_room() {
                awaiting_preview_reset = false;
                opcode == 512 && room_character_change
            } else if opcode == 512 {
                let reset = awaiting_preview_reset && mode == Some(9);
                awaiting_preview_reset = profile_switch;
                reset
            } else {
                false
            };
            if opcode != 15 {
                room_character_change = opcode == 92 && room.in_room();
            }
            if lane.is_closing_after_channel_move() && resources.player_full_game_mode {
                continue;
            }
            if opcode == 44
                && room::f2_special::consume_lua_trigger_44(input.body(), &resources).is_ok()
            {
                driver.inspect().await?;
                continue;
            }
            if opcode == 5
                && resources.player_full_game_mode
                && lane.in_lobby()
                && !room.in_room()
                && input.payload_len() == 9
            {
                let moved_player = driver.authorities().first().map(|a| a.player().player_id);
                if let Some(p) = primary.take() {
                    p.close().await;
                }
                if let (Some(live), Some(pid)) = (&live, moved_player) {
                    live.hub.evict_primary_for_channel_move(pid).await;
                }
                *resources.lobby.lock().await = None;
                let target_idx = driver
                    .switch_channel_from_lobby(&mut lane, &mut send, input.body())
                    .await?;
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_channel_switched",
                    "sub_idx": target_idx,
                    "stream_id": id,
                }));
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && !room.in_room()
                && matches!(
                    opcode,
                    12 | 65 | 66 | 647 | 648 | 650 | 652 | 653 | 654 | 655 | 664
                )
            {
                driver.inspect().await?;
                if opcode == 12 {
                    let is_leave_move = input
                        .body()
                        .get(..4)
                        .and_then(|b| kr_wire::read_uint(b, kr_wire::Width::U32).ok())
                        == Some(2);
                    if !is_leave_move
                        && let Some(lobby_tmpl) = resources.templates.lobby.as_ref()
                    {
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                14,
                                &lobby_tmpl.channel_list.clone(),
                            )
                            .await?;
                        if let Ok(status16) =
                            kr_wire::kr00967::f2_special::encode_channel_status16(6, 2)
                        {
                            driver.lobby_reply(&mut lane, &mut send, 16, &status16).await?;
                        }
                    }
                    // Unblock `0x12D8820` (`[0x54EAE0() + 0x4E] = 1` via `S->C 273`) at the head of
                    // `[CChannelMgr + 0x14C]` and set `[CPlayerMgr + ack_684] = 1` (`S->C 684`) so
                    // `0x12D2E40` -> `0xD4DF30` immediately sends `C->S 5` on this lobby stream!
                    if let Ok(sync273) = kr_wire::kr00967::f2_special::encode_lobby_quest_sync273()
                    {
                        driver.lobby_reply(&mut lane, &mut send, 273, &sync273).await?;
                    }
                    driver.lobby_reply(&mut lane, &mut send, 684, &[]).await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_channel_move_12_replied",
                        "stream_id": id,
                        "is_leave_move": is_leave_move,
                    }));
                    continue;
                }
                if opcode == 65 {
                    let ack_body =
                        kr_wire::write_uint(1, kr_wire::Width::U8).map_err(io::Error::other)?;
                    driver.lobby_reply(&mut lane, &mut send, 63, &ack_body).await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_channel_move_65_acked",
                        "stream_id": id,
                    }));
                    continue;
                }
                if matches!(opcode, 66 | 650 | 652 | 653 | 654 | 655) {
                    continue;
                }
                if opcode == 648 {
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_lobby_square_loaded",
                        "stream_id": id,
                    }));
                    continue;
                }
                if opcode == 647 {
                    if driver.selected_channel_idx() == 1
                        && let Some(auth) = driver.authorities().first()
                    {
                        let player = auth.player();
                        let name_bytes =
                            kr_wire::kr00967::text949x::encode_name(&player.display_name)
                                .unwrap_or_else(|_| b"Player1".to_vec());
                        let profile =
                            kr_wire::kr00967::PlazaBlob::from_user_simple_info(&name_bytes, 1)?;
                        let actor = kr_wire::kr00967::PlazaActor {
                            square_slot: 1,
                            player_id: player.wire_id,
                            profile,
                            character: 0,
                            character_variant: 0,
                            x: 820,
                            y: 340,
                            actor_state: 0,
                            accessories: kr_wire::kr00967::SlotAccessoryPacket::default(),
                            extra: kr_wire::kr00967::PlazaBlob::from_inner(&[0])?,
                            lookup_key: u64::from(player.wire_id),
                            extensions: Vec::new(),
                        };
                        let actors_body = kr_wire::kr00967::PlazaActors(vec![actor]).encode()?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::PlazaActors::OPCODE,
                                &actors_body,
                            )
                            .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_lobby_square_actors_496_sent",
                            "stream_id": id,
                        }));
                        if let Ok(sync273) =
                            kr_wire::kr00967::f2_special::encode_lobby_quest_sync273()
                        {
                            driver.lobby_reply(&mut lane, &mut send, 273, &sync273).await?;
                        }
                    } else {
                        let stage_20 = kr_wire::kr00967::PlazaStage::Square.encode()?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::PlazaStage::OPCODE,
                                &stage_20,
                            )
                            .await?;
                        let defaults78 =
                            kr_wire::write_uint(0, kr_wire::Width::U32).map_err(io::Error::other)?;
                        driver.lobby_reply(&mut lane, &mut send, 78, &defaults78).await?;
                    }
                    continue;
                }
                if opcode == 664 {
                    let outcome = lobby_fishing.on_request_664(input.body(), Instant::now())?;
                    for (op, body) in &outcome.replies {
                        driver.lobby_reply(&mut lane, &mut send, *op, body).await?;
                    }
                    if outcome.fish_caught
                        && let Some(auth) = driver.authorities().first()
                    {
                        credit_system_lucci_reward(
                            &resources,
                            auth.player().player_id,
                            outcome.lucci_earned,
                            "plaza_fishing_catch",
                        )
                        .await?;
                        emit_lucci_135(driver, &mut lane, &mut send, &resources, "plaza_fishing")
                            .await?;
                    }
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_plaza_fishing_664",
                        "fish_caught": outcome.fish_caught,
                        "lucci_earned": outcome.lucci_earned,
                        "stream_id": id,
                    }));
                    continue;
                }
            }
            if let Some(live) = &live
                && lane.in_lobby()
                && matches!(opcode, 81 | 82)
                && let Some(owner) = driver.authorities().first()
            {
                live.hub.check_room_selection(owner.player().player_id).await?;
            }
            if let Some(live) = &live
                && lane.in_lobby()
                && !room.in_room()
                && opcode == 18
                && driver.authorities().len() == 1
                && live.hub.is_plaza_chat_shortcut(input.body())
            {
                live.take_frame_with_mode(resources.player_full_game_mode)?;
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native full-game owner absent"))?
                    .clone();
                for delivery in live
                    .hub
                    .enter_plaza_shortcut(owner, primary.as_ref())
                    .await?
                {
                    live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                }
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_c4_plaza_shortcut",
                    "stream_id": id,
                }));
                continue;
            }
            if let Some(live) = &live
                && resources.player_full_game_mode
                && lane.in_lobby()
                && (!room.in_room() || room.in_waiting_room())
                && opcode == 18
                && let Some(owner) = driver.authorities().first().cloned()
                && let Some(deliveries) = live
                    .hub
                    .try_execute_f6_bingo_chat_command(owner, input.body(), &resources)
                    .await?
            {
                live.take_frame_with_mode(true)?;
                driver.inspect().await?;
                for delivery in deliveries {
                    live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                }
                continue;
            }
            if let Some(live) = &live
                && resources.player_full_game_mode
                && lane.in_lobby()
                && (!room.in_room() || room.in_waiting_room())
                && opcode == 18
                && let Some(synth_input) = live.hub.f6_chat_shortcut_input(input.body())
            {
                live.take_frame_with_mode(true)?;
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native full-game owner absent"))?
                    .clone();
                let deliveries = live
                    .hub
                    .dispatch(
                        live_fullgame::Family::F6,
                        owner,
                        primary.as_ref(),
                        synth_input?,
                        &resources,
                    )
                    .await?;
                for delivery in deliveries {
                    live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                }
                continue;
            }
            let room_packet = match room
                .packet(
                    &input,
                    driver,
                    &mut lane,
                    &mut send,
                    &resources,
                    id,
                    &transport,
                )
                .await
            {
                Ok(value) => value,
                Err(error) => {
                    let error_tag = crate::sha256_hex(error.to_string().as_bytes());
                    let error = native_failure(error, "room_request", last.0, last.1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_room_packet_error",
                        "opcode": input.opcode,
                        "stream_id": id,
                        "guard": native_error_guard(&error),
                        "error_tag": error_tag,
                    }));
                    return Err(error);
                }
            };
            if room_packet {
                continue;
            }
            if opcode == kr_wire::kr00967::f4_shop_mypage::BOMB_CHANGE_C2S
                && resources.allow_f4_shop_521_746
                && lane.in_lobby() && (!room.in_room() || room.in_waiting_room())
                && let Ok(change) = kr_wire::kr00967::f4_shop_mypage::BombChange::decode(input.body())
            {
                driver.inspect().await?;
                // MyPage inventory 224 currently projects only the primary authority.
                if change.local == 0 && let Some(owner) = driver.authorities().first() {
                    let player_id = owner.player().player_id;
                    let persisted = persist_bomb_change(player_id, &resources, change).await;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event":"native_tls_f4_bomb_registration", "player_id":player_id,
                        "slot":change.slot, "sys_item_id":change.item, "equip":change.equip,
                        "persisted":persisted
                    }));
                }
                continue;
            }
            if let Some(live) = &live
                && let Some(family) = live.hub.family_for_input(&input)
            {
                live.take_frame_with_mode(resources.player_full_game_mode)?;
                let allowed = match family {
                    live_fullgame::Family::Plaza => lane.in_lobby() && !room.in_room(),
                    live_fullgame::Family::F6 if opcode == 216 => {
                        lane.in_lobby() || room.in_ending()
                    }
                    _ => lane.in_lobby() && (!room.in_room() || room.in_waiting_room()),
                };
                if !allowed {
                    if resources.player_full_game_mode {
                        driver.inspect().await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_live_fullgame_soft_rejected",
                            "opcode": opcode,
                            "reason": "outside_lobby",
                        }));
                        continue;
                    }
                    return Err(io::Error::other("native full-game request outside lobby"));
                }
                driver.inspect().await?;
                if opcode == 594 {
                    maybe_emit_f4_sys_item_51(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &mut f4_sys_item_51_sent,
                    )
                    .await?;
                }
                if opcode == 606 {
                    in_magic_book_market = true;
                }
                let owner = driver.authorities().first()
                    .ok_or_else(|| io::Error::other("native full-game owner absent"))?.clone();
                if opcode == 695 {
                    let policy = resources.bot_manager.as_ref().map(|bm| {
                        let p = owner.player();
                        serde_json::json!({
                            "bot_mode": bm.bot_mode().as_str(),
                            "allow_matchmaking": bm.player_allows_matchmaking_bots(
                                (p.account_id > 0).then_some(p.account_id),
                                &p.display_name,
                            ),
                        })
                    });
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f6_bot_policy",
                        "policy": policy,
                    }));
                }
                let in_room = room.in_room();
                let in_waiting_room = room.in_waiting_room();
                let req_subtype = input.subtype();
                let owner_player_id = owner.player().player_id;
                if opcode == 268
                    && req_subtype == 6
                    && let Ok(kr_wire::kr00967::custom_map::CustomMapRequest::Load { load }) =
                        kr_wire::kr00967::custom_map::CustomMapRequest::decode(
                            input.mode(), req_subtype, input.body(),
                        )
                {
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_custom_map_load_request",
                        "player_id": owner_player_id,
                        "key": load.key,
                        "is_kind_1": load.is_kind_1,
                        "query_bytes": load.query.len(),
                    }));
                }
                let equip_512_body = (opcode == 512 && !character_refresh).then(|| input.body().to_vec());
                match live
                    .hub
                    .dispatch(family, owner, primary.as_ref(), input, &resources)
                    .await
                {
                    Ok(deliveries) => {
                        for delivery in deliveries {
                            if delivery.opcode == kr_wire::kr00967::custom_map::CustomMapReply::OPCODE
                                && delivery.object_subtype == Some(24)
                            {
                                let decoded = kr_wire::kr00967::custom_map::CustomMapReply::decode(
                                    kr_wire::kr00967::OBJECT_PACKET_MODE,
                                    24,
                                    &delivery.body,
                                )
                                .ok()
                                .and_then(|reply| match reply {
                                    kr_wire::kr00967::custom_map::CustomMapReply::Load { load } =>
                                        Some(serde_json::json!({
                                            "key": load.key,
                                            "is_kind_1": load.is_kind_1,
                                            "map_bytes": load.map.0.len(),
                                            "a": load.a,
                                            "b": load.b,
                                            "text_bytes": load.text.len(),
                                        })),
                                    _ => None,
                                });
                                let _ = resources.events.try_send(serde_json::json!({
                                    "event": "native_tls_custom_map_load_delivery",
                                    "player_id": owner_player_id,
                                    "opcode": delivery.opcode,
                                    "subtype": delivery.object_subtype,
                                    "bytes": delivery.body.len(),
                                    "sha256": crate::sha256_hex(&delivery.body),
                                    "in_room": in_room,
                                    "decoded": decoded,
                                }));
                            }
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                            if let Some(primary) = &mut primary {
                                primary.sent(&delivery);
                            }
                            if opcode == kr_wire::kr00967::custom_map::C2S_CUSTOM_MAP_OPCODE
                                && req_subtype == kr_wire::kr00967::custom_map::C2S_SUB_LOAD_FESTA
                                && delivery.opcode == kr_wire::kr00967::custom_map::S2C_CUSTOM_MAP_OPCODE
                                && delivery.object_subtype
                                    == Some(kr_wire::kr00967::custom_map::S2C_SUB_LOAD_FESTA)
                            {
                                let map_count = delivery
                                    .body
                                    .get(..2)
                                    .and_then(|head| {
                                        kr_wire::read_uint(head, kr_wire::Width::U16).ok()
                                    });
                                let _ = resources.events.try_send(serde_json::json!({
                                    "event": "native_tls_ccfesta_load_replied",
                                    "bytes": delivery.body.len(),
                                    "map_count": map_count,
                                }));
                            }
                        }
                        if opcode == 268
                            && req_subtype == 6
                            && in_waiting_room
                            && let Ok(res) =
                                live.hub
                                    .resolve_custom_map_for_room(owner_player_id, None, None)
                        {
                            let _ = room.select_loaded_custom_map(&res);
                        }
                        if let Some(body512) = equip_512_body.as_deref()
                            && let Some((sys_item_id, item_key, slot_idx, equip_flag, persisted)) =
                                persist_f4_changes(
                                    owner_player_id,
                                    &resources,
                                    body512,
                                    profile_switch.then_some(profile_items.as_deref().unwrap_or_default()),
                                )
                                .await
                        {
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_equip_770_persisted",
                                "opcode": 512,
                                "player_id": owner_player_id,
                                "sys_item_id": sys_item_id,
                                "item_key": item_key,
                                "slot_idx": slot_idx,
                                "equip_flag": equip_flag,
                                "persisted": persisted,
                            }));
                        }
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_live_fullgame_dispatched",
                            "opcode": opcode,
                            "subtype": req_subtype,
                            "in_room": in_room,
                        }));
                    }
                    Err(error) if resources.player_full_game_mode => {
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_live_fullgame_soft_rejected",
                            "opcode": opcode,
                            "reason": error.to_string(),
                        }));
                    }
                    Err(error) => return Err(error),
                }
                continue;
            }
            if opcode == 79
                && let Some(primary) = &mut primary
                && primary.acknowledge_exit_notice(input.body())
            {
                driver.inspect().await?;
                continue;
            }
            if opcode == 86
                && let Some(primary) = &mut primary
                && primary.acknowledge_return(input.body())
            {
                let catalog = resources
                    .lobby
                    .lock()
                    .await
                    .as_mut()
                    .ok_or_else(|| io::Error::other("native lobby absent on Plaza return"))?
                    .catalog()?;
                driver.reply_lobby_ready(&mut lane, &mut send).await?;
                for (opcode, body) in &catalog.packets {
                    driver.lobby_reply(&mut lane, &mut send, *opcode, body).await?;
                }
                room.set_catalog(&catalog);
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_c4_plaza_returned",
                    "stream_id": id,
                }));
                continue;
            }
            if opcode == 86
                && input.body().is_empty()
                && lane.in_lobby()
                && !room.in_room()
                && (resources.allow_f4_shop_521_746 || resources.player_full_game_mode)
            {
                for auth in driver.authorities() {
                    auth.authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                }
                let mut lobby_guard = resources.lobby.lock().await;
                let lobby_ref = lobby_guard
                    .as_mut()
                    .ok_or_else(|| io::Error::other("native lobby absent on stage return"))?;
                let catalog = lobby_ref.catalog()?;
                let lobby_users = lobby_ref.lobby_users()?;
                drop(lobby_guard);
                if f4_shop_exit_pending_return {
                    f4_shop_exit_pending_return = false;
                    driver.reply_lobby_ready(&mut lane, &mut send).await?;
                    let exit_ack = encode_f4_shop_exit_258(&resources)?;
                    driver
                        .lobby_reply(
                            &mut lane,
                            &mut send,
                            kr_wire::kr00967::f4_shop_mypage::SHOP_EXIT_ACK_S2C_OPCODE,
                            &exit_ack,
                        )
                        .await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_shop_exit_258_emitted",
                        "ack_258_bytes": exit_ack.len(),
                        "via": "stage_return_86",
                    }));
                } else if stage_exit_103_sent {
                    // `CLobbyStage` (`Stage 11`) emits a single `C->S 86(0B)` handshake upon
                    // finishing construction after `S->C 103(11)`; complete Lobby readiness
                    // without re-sending `S->C 103(11)` so `Stage 11` does not recreate in a loop.
                    stage_exit_103_sent = false;
                    driver.reply_lobby_ready(&mut lane, &mut send).await?;
                } else {
                    // Direct `C->S 86` (`0B`) while `in_room == false` (e.g. exiting
                    // `CCustomMapStage` `Stage 23` Map Editor via `THOÁT` @ `0x111E2DF`):
                    // emit `S->C 103(11)` (`0x111E460 -> SetStage(11)`) once, then await
                    // `Stage 11`'s arrival `86` above.
                    stage_exit_103_sent = true;
                    let stage_103 = kr_wire::write_uint(11, kr_wire::Width::U16)
                        .map_err(io::Error::other)?;
                    driver.lobby_reply(&mut lane, &mut send, 103, &stage_103).await?;
                    driver.reply_lobby_ready(&mut lane, &mut send).await?;
                }
                for (opcode, body) in &catalog.packets {
                    driver.lobby_reply(&mut lane, &mut send, *opcode, body).await?;
                }
                emit_lucci_135(driver, &mut lane, &mut send, &resources, "stage_return").await?;
                if resources.enable_b4_live_probe {
                    let users = emit_b4_lobby_user_list_69(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &lobby_users,
                    )
                    .await?;
                    room.set_last_lobby_users(users);
                }
                room.set_catalog(&catalog);
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_f4_stage_returned_to_lobby",
                    "stream_id": id,
                }));
                continue;
            }
            if resources.enable_b4_live_probe
                && matches!(
                    B4ProbeFamily::for_opcode(opcode),
                    Some(B4ProbeFamily::F6 | B4ProbeFamily::F7)
                )
                && observe_b4_live_probe(
                    &resources,
                    opcode,
                    input.mode(),
                    input.subtype(),
                    input.body(),
                )?
            {
                if matches!(B4ProbeFamily::for_opcode(opcode), Some(B4ProbeFamily::F7))
                    && lane.in_lobby()
                    && let Some((reply_sub, reply_body)) = CustomMapSyncRoom::empty_list_reply_for_probe(
                        opcode,
                        input.mode(),
                        input.subtype(),
                        input.body(),
                    )?
                {
                    let reply_opcode = kr_wire::kr00967::custom_map::S2C_CUSTOM_MAP_OPCODE;
                    driver
                        .lobby_object_reply(&mut lane, &mut send, reply_opcode, reply_sub, &reply_body)
                        .await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_b4_f7_replied",
                        "opcode": reply_opcode,
                        "subtype": reply_sub,
                        "bytes": reply_body.len(),
                    }));
                }
                continue;
            }
            if resources.enable_b4_live_probe
                && matches!(B4ProbeFamily::for_opcode(opcode), Some(B4ProbeFamily::F5))
            {
                let _ = observe_b4_live_probe(
                    &resources,
                    opcode,
                    input.mode(),
                    input.subtype(),
                    input.body(),
                );
                continue;
            }
            if resources.emit_f4_profile_23 && lane.in_lobby() {
                if opcode == 585 {
                    if !kr_wire::kr00967::zero585_setup(input.body()).unwrap_or(false) {
                        return Err(io::Error::other("native F4 lobby 585 shape"));
                    }
                    if !resources.player_full_game_mode && f4_lobby_585_count >= 8 {
                        return Err(io::Error::other("native F4 lobby 585 budget"));
                    }
                    f4_lobby_585_count = f4_lobby_585_count.saturating_add(1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_lobby_585_ignored",
                        "count": f4_lobby_585_count,
                    }));
                    if resources.player_full_game_mode
                        && !f6_camarble_sync_sent
                        && !room.in_room()
                        && let Some(live) = &live
                        && let Some(owner) = driver.authorities().first().cloned()
                        && let Ok(syncs) = live.hub.camarble_stage11_sync_273(owner).await
                    {
                        let ops: Vec<u32> = syncs.iter().map(|p| p.opcode).collect();
                        for pkt in syncs {
                            if should_defer_camarble_sync(
                                pkt.opcode,
                                resources
                                    .camarble_pak_ready
                                    .load(std::sync::atomic::Ordering::Acquire),
                            ) {
                                pending_f6_camarble_sync_273 = Some(pkt);
                            } else {
                                live_fullgame::primary_write(driver, &mut lane, &mut send, &pkt)
                                    .await?;
                            }
                        }
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f6_camarble_sync_273",
                            "opcodes": ops,
                            "deferred_until_wda": pending_f6_camarble_sync_273.is_some(),
                            "stream_id": id,
                        }));
                        f6_camarble_sync_sent = true;
                    }
                    continue;
                }
                if opcode == 573 {
                    if input.payload_len() != 1 {
                        return Err(io::Error::other("native F4 shop 573 shape"));
                    }
                    if !resources.player_full_game_mode && f4_shop_573_count >= 8 {
                        return Err(io::Error::other("native F4 shop 573 budget"));
                    }
                    f4_shop_573_count = f4_shop_573_count.saturating_add(1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_shop_573_received",
                        "bytes": input.payload_len(),
                    }));
                    let ack = kr_wire::write_uint(1, kr_wire::Width::U8)
                        .map_err(|e| io::Error::other(format!("f4 shop 297 encode: {e}")))?;
                    driver.lobby_reply(&mut lane, &mut send, 297, &ack).await?;
                    continue;
                }
                if resources.emit_f4_shop_20_reply && opcode == 109 {
                    if (resources.allow_f4_shop_521_746 || resources.player_full_game_mode)
                        && kr_wire::kr00967::f4_shop_mypage::decode_shop109_flag(input.body())
                            .is_ok_and(|flag| flag == 0)
                    {
                        driver.inspect().await?;
                        // Reset CShopEnterMgr+0x10 = 1 while CShopStageNew (which inherits
                        // CCommonStage::OnPacket at 0xD68C90) is active, then instruct
                        // CShopStageNew::OnStageChange103 (0x1076820) to transition back to
                        // CLobbyStage (11) or CPrepareStage (12).
                        let exit_ack = encode_f4_shop_exit_258(&resources)?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f4_shop_mypage::SHOP_EXIT_ACK_S2C_OPCODE,
                                &exit_ack,
                            )
                            .await?;
                        let target_stage: u16 = if room.in_room() { 12 } else { 11 };
                        let stage_103 = kr_wire::write_uint(target_stage.into(), kr_wire::Width::U16)
                            .map_err(io::Error::other)?;
                        driver.lobby_reply(&mut lane, &mut send, 103, &stage_103).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_shop_109_exit_observed",
                            "bytes": input.payload_len(),
                            "target_stage": target_stage,
                        }));
                        in_magic_book_market = false;
                        if !room.in_room() {
                            f4_shop_exit_pending_return = true;
                        } else {
                            room.note_shop_return();
                            emit_lucci_135(driver, &mut lane, &mut send, &resources, "shop_exit")
                                .await?;
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_shop_exit_258_emitted",
                                "ack_258_bytes": exit_ack.len(),
                                "via": "room_direct",
                            }));
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_stage_returned_to_lobby",
                                "stream_id": id,
                                "in_room": true,
                            }));
                        }
                        continue;
                    }
                    f4_shop_20_count = validate_f4_shop20_request_with_mode(
                        input.body(),
                        f4_shop_20_count,
                        resources.player_full_game_mode,
                    )?;
                    maybe_emit_f4_sys_item_51(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &mut f4_sys_item_51_sent,
                    )
                    .await?;
                    if resources.allow_f4_shop_521_746 {
                        emit_f4_shop_profile_23(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "shop_enter",
                        )
                        .await?;
                        let unix_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(1_735_689_600, |duration| duration.as_secs());
                        let time_payload =
                            kr_wire::kr00967::f4_shop_mypage::encode_server_time_564(
                                kr_wire::kr00967::f4_shop_mypage::WireSystemTime::from_unix_secs(
                                    unix_secs,
                                ),
                            )?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f4_shop_mypage::SHOP_SERVER_TIME_S2C_OPCODE,
                                &time_payload,
                            )
                            .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_shop_564_emitted",
                            "bytes": time_payload.len(),
                            "count": f4_shop_20_count,
                        }));
                    }
                    if in_magic_book_market {
                        if resources.allow_f4_shop_521_746 {
                            emit_cash_18(driver, &mut lane, &mut send, &resources, "mbm_enter_109")
                                .await?;
                        }
                        continue;
                    }
                    let remain_lucci = current_account_lucci(driver, &resources).await;
                    let payload = if resources.allow_f4_shop_521_746 {
                        if let Some(cat) = &resources.shop_ssi1_catalog {
                            catalog_ready_f4_shop20_payload_with(
                                remain_lucci,
                                cat.stringtable_checksum().unwrap_or(0),
                                cat.packagemap_checksum().unwrap_or(
                                    kr_wire::kr00967::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
                                ),
                                &cat.fxstock_checksums(),
                            )?
                        } else {
                            let loc = fallback_shop_locale(&resources);
                            catalog_ready_f4_shop20_payload_with(
                                remain_lucci,
                                0,
                                kr_wire::kr00967::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
                                loc.fxstock_checksums(),
                            )?
                        }
                    } else {
                        minimal_f4_shop20_payload(remain_lucci)?
                    };
                    driver
                        .lobby_reply(
                            &mut lane,
                            &mut send,
                            kr_wire::kr00967::f4_shop_mypage::Stage20::OPCODE,
                            &payload,
                        )
                        .await?;
                    if resources.allow_f4_shop_521_746 {
                        emit_cash_18(driver, &mut lane, &mut send, &resources, "shop_enter_20")
                            .await?;
                    }
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_shop_20_emitted",
                        "bytes": payload.len(),
                        "count": f4_shop_20_count,
                    }));
                    continue;
                }
                if (resources.emit_f4_shop_20_reply || resources.player_full_game_mode)
                    && opcode == 69
                {
                    f4_mypage_69_count = validate_f4_mypage69_request_with_mode(
                        input.body(),
                        f4_mypage_69_count,
                        resources.player_full_game_mode,
                    )?;
                    let req = kr_wire::kr00967::f4_shop_mypage::MyPageSelect69::decode(
                        input.body(),
                    )
                    .map_err(|_| io::Error::other("native F4 MyPage 69 shape"))?;
                    if !req.is_own {
                        driver.inspect().await?;
                        emit_peer_user_profile_response(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                            &req.name,
                            false,
                        )
                        .await?;
                        continue;
                    }
                    if resources.enable_b4_live_probe && !room.in_room() {
                        let lobby_users = {
                            let mut lobby = resources.lobby.lock().await;
                            match lobby.as_mut() {
                                Some(lobby_ref) => lobby_ref.lobby_users().unwrap_or_default(),
                                None => Vec::new(),
                            }
                        };
                        let refreshed = emit_b4_lobby_user_list_69(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &lobby_users,
                        )
                        .await?;
                        room.set_last_lobby_users(refreshed);
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_mypage_69_emitted",
                            "bytes": 0,
                            "count": f4_mypage_69_count,
                        }));
                    } else {
                        let payload = minimal_f4_mypage69_payload()?;
                        // p352 proved S->C 69 feeds 0xD2F670 and does not by itself open CMyPageDialog.
                        driver.lobby_reply(&mut lane, &mut send, 69, &payload).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_mypage_69_emitted",
                            "bytes": payload.len(),
                            "count": f4_mypage_69_count,
                        }));
                    }
                    if resources.allow_f4_shop_521_746 {
                        maybe_emit_f4_sys_item_51(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                        )
                        .await?;
                        emit_f4_shop_profile_23(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "mypage_enter",
                        )
                        .await?;
                        sync_f4_owned_inventory_313(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "mypage_enter",
                        )
                        .await?;
                        if let Some(owner) = driver.authorities().first().cloned() {
                            for (pet_op, pet_body) in
                                build_mypage_pet_sync_packets(&owner, &resources).await?
                            {
                                driver
                                    .lobby_reply(&mut lane, &mut send, pet_op, &pet_body)
                                    .await?;
                            }
                            for (t_op, t_body) in
                                build_mypage_title_sync_packets(&owner, &resources).await?
                            {
                                driver
                                    .lobby_reply(&mut lane, &mut send, t_op, &t_body)
                                    .await?;
                            }
                        }
                        let info_payload = if let Some(owner) = driver.authorities().first() {
                            build_own_mypage_user_info_70_payload(
                                owner,
                                &resources,
                                req.local_index,
                                &req.name,
                            )
                            .await?
                        } else {
                            kr_wire::kr00967::f4_shop_mypage::encode_mypage_user_info_70(
                                req.local_index,
                                &req.name,
                            )?
                        };
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f4_shop_mypage::MYPAGE_USER_INFO_S2C_OPCODE,
                                &info_payload,
                            )
                            .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_mypage_70_emitted",
                            "bytes": info_payload.len(),
                            "count": f4_mypage_69_count,
                        }));
                        if let Some(live) = &live
                            && let Some(owner) = driver.authorities().first().cloned()
                            && let Some(status) = live.hub.couple_status_for_primary(owner).await?
                        {
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &status)
                                .await?;
                        }
                    }
                    continue;
                }
                if resources.player_full_game_mode
                    && opcode == 201
                    && let Ok(req201) =
                        kr_wire::kr00967::f4_shop_mypage::MyPageProfile201::decode(input.body())
                {
                    driver.inspect().await?;
                    if req201.is_own {
                        emit_local_own291_refresh(driver, &mut lane, &mut send, &resources)
                            .await?;
                    } else {
                        emit_peer_user_profile_response(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                            &req201.name,
                            true,
                        )
                        .await?;
                    }
                    continue;
                }
                if resources.player_full_game_mode && matches!(opcode, 574 | 580) {
                    driver.inspect().await?;
                    handle_cash_inventory_locker(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        opcode,
                        input.body(),
                    )
                    .await?;
                    continue;
                }
                if resources.allow_f4_shop_521_746 {
                    use kr_wire::kr00967::f4_shop_mypage::{
                        SHOP_CATEGORIES_S2C_OPCODE,
                        SHOP_PACKAGEMAP_S2C_OPCODE, SHOP_PRODUCT_S2C_OPCODE,
                        SHOP_STOCK_S2C_OPCODE, SHOP_STRINGTABLE_S2C_OPCODE,
                        encode_empty_shop_packagemap_65, encode_empty_shop_product_406,
                        encode_empty_shop_stock_64, encode_empty_shop_stringtable_231,
                        encode_shop_categories_675, encode_shop_packagemap_65,
                        encode_shop_product_406, encode_shop_stock_part_64,
                        encode_shop_stringtable_231,
                    };
                    let body = input.body();
                    let count = resources
                        .shop_probe_counts
                        .lock()
                        .map_err(|_| io::Error::other("native F4 shop probe budget unavailable"))?
                        .observe_with_mode(opcode, body, resources.player_full_game_mode)?;
                    if let Some(count) = count {
                        let cat = resources.shop_ssi1_catalog.as_deref();
                        let event = match opcode {
                            521 => {
                                if let Some(cat) = cat {
                                    let parts = cat.effective_fxstock_parts();
                                    let total_parts = u32::try_from(parts.len())
                                        .map_err(|_| io::Error::other("fxstock parts overflow"))?;
                                    let mut total_bytes = 0usize;
                                    let mut window_bytes = 0usize;
                                    for (idx, part) in parts.iter().enumerate() {
                                        let payload = encode_shop_stock_part_64(
                                            total_parts,
                                            idx as u32,
                                            &part.stream_bytes,
                                        )?;
                                        let frame_len = payload.len() + kr_wire::FRAME_OVERHEAD;
                                        // Pace within kr-prelogin's 128 KiB/s TrafficBudget window.
                                        if window_bytes > 0 && window_bytes + frame_len > 96 * 1024
                                        {
                                            tokio::time::sleep(Duration::from_millis(1050)).await;
                                            window_bytes = 0;
                                        }
                                        driver
                                            .lobby_reply(
                                                &mut lane,
                                                &mut send,
                                                SHOP_STOCK_S2C_OPCODE,
                                                &payload,
                                            )
                                            .await?;
                                        total_bytes = total_bytes.saturating_add(payload.len());
                                        window_bytes = window_bytes.saturating_add(frame_len);
                                    }
                                    serde_json::json!({
                                        "event": "native_tls_f4_shop_521_replied",
                                        "bytes": total_bytes,
                                        "parts": total_parts,
                                        "count": count,
                                    })
                                } else {
                                    let payload = encode_empty_shop_stock_64()?;
                                    driver
                                        .lobby_reply(
                                            &mut lane,
                                            &mut send,
                                            SHOP_STOCK_S2C_OPCODE,
                                            &payload,
                                        )
                                        .await?;
                                    serde_json::json!({
                                        "event": "native_tls_f4_shop_521_replied",
                                        "bytes": payload.len(),
                                        "count": count,
                                    })
                                }
                            }
                            501 | 523 | 581 => {
                                let (reply_opcode, payload, event_name) = match opcode {
                                    501 => (
                                        SHOP_PACKAGEMAP_S2C_OPCODE,
                                        match cat.and_then(|c| c.packagemap.as_ref()) {
                                            Some(s) => encode_shop_packagemap_65(&s.stream_bytes)?,
                                            None => encode_empty_shop_packagemap_65()?,
                                        },
                                        "native_tls_f4_shop_501_replied",
                                    ),
                                    523 => (
                                        SHOP_STRINGTABLE_S2C_OPCODE,
                                        match cat.and_then(|c| c.stringtable.as_ref()) {
                                            Some(s) => encode_shop_stringtable_231(&s.stream_bytes)?,
                                            None => encode_empty_shop_stringtable_231()?,
                                        },
                                        "native_tls_f4_shop_523_replied",
                                    ),
                                    581 => (
                                        SHOP_PRODUCT_S2C_OPCODE,
                                        match cat.and_then(|c| c.product.as_ref()) {
                                            Some(s) => encode_shop_product_406(&s.stream_bytes)?,
                                            None => encode_empty_shop_product_406()?,
                                        },
                                        "native_tls_f4_shop_581_replied",
                                    ),
                                    _ => unreachable!(),
                                };
                                driver
                                    .lobby_reply(&mut lane, &mut send, reply_opcode, &payload)
                                    .await?;
                                if opcode == 523 {
                                    let cat_payload = match cat
                                        .and_then(|c| c.shop_categories_675_wire())
                                    {
                                        Some(wire) => wire.to_vec(),
                                        None => encode_shop_categories_675(
                                            fallback_shop_locale(&resources).shop_categories(),
                                        )?,
                                    };
                                    driver
                                        .lobby_reply(
                                            &mut lane,
                                            &mut send,
                                            SHOP_CATEGORIES_S2C_OPCODE,
                                            &cat_payload,
                                        )
                                        .await?;
                                    serde_json::json!({
                                        "event": event_name,
                                        "bytes": payload.len(),
                                        "categories_bytes": cat_payload.len(),
                                        "count": count,
                                    })
                                } else {
                                    serde_json::json!({
                                        "event": event_name,
                                        "bytes": payload.len(),
                                        "count": count,
                                    })
                                }
                            }
                            744 => serde_json::json!({
                                "event": "native_tls_f4_shop_744_observed",
                                "bytes": body.len(),
                                "count": count,
                            }),
                            745 => serde_json::json!({
                                "event": "native_tls_f4_shop_745_observed",
                                "bytes": body.len(),
                                "count": count,
                            }),
                            505 => {
                                emit_cash_18(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                    "shop_cash_505",
                                )
                                .await?;
                                serde_json::json!({
                                    "event": "native_tls_f4_shop_505_observed",
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            746 => {
                                let payload = match cat.and_then(|c| c.shop_categories_675_wire()) {
                                    Some(wire) => wire.to_vec(),
                                    None => encode_shop_categories_675(
                                        fallback_shop_locale(&resources).shop_categories(),
                                    )?,
                                };
                                driver
                                    .lobby_reply(
                                        &mut lane,
                                        &mut send,
                                        SHOP_CATEGORIES_S2C_OPCODE,
                                        &payload,
                                    )
                                    .await?;
                                serde_json::json!({
                                    "event": "native_tls_f4_shop_746_replied",
                                    "reply_opcode": SHOP_CATEGORIES_S2C_OPCODE,
                                    "bytes": payload.len(),
                                    "count": count,
                                })
                            }
                            506 | 508 | 535 | 749 | 637 | 524 | 526 | 527 | 529 | 583 | 584 | 223
                            | 593 | 68 | 64 | 71 | 215 | 639 | 12 | 65 | 66 => {
                                if matches!(opcode, 506 | 535 | 749 | 524 | 526 | 527 | 583) {
                                    maybe_emit_f4_sys_item_51(
                                        driver,
                                        &mut lane,
                                        &mut send,
                                        &resources,
                                        &mut f4_sys_item_51_sent,
                                    )
                                    .await?;
                                }
                                if let Some(owner) = driver.authorities().first().cloned()
                                    && let Some((replies, ev)) = execute_wave2a_deep_f4_packet(
                                        &owner,
                                        &resources,
                                        opcode,
                                        body,
                                        count,
                                    )
                                    .await?
                                {
                                    for (reply_op, reply_body) in replies {
                                        driver
                                            .lobby_reply(
                                                &mut lane,
                                                &mut send,
                                                reply_op,
                                                &reply_body,
                                            )
                                            .await?;
                                    }
                                    if let Some(reason) = ev["reason"].as_str()
                                        && let Some(message) = super::qol::shop_denial_notice(reason)
                                    {
                                        let notice = kr_wire::kr00967::room_chat28_literal(&message)?;
                                        driver.lobby_reply(&mut lane, &mut send, 28, &notice).await?;
                                    }
                                    ev
                                } else if opcode == 506 {
                                    handle_f4_shop_506(
                                        driver,
                                        &mut lane,
                                        &mut send,
                                        &resources,
                                        body,
                                        count,
                                    )
                                    .await?
                                } else {
                                    serde_json::json!({
                                        "event": "native_tls_f4_shop_followup_observed",
                                        "opcode": opcode,
                                        "bytes": body.len(),
                                        "count": count,
                                    })
                                }
                            }
                            512 => {
                                handle_f4_equip_512(driver, &resources, body, count).await?
                            }
                            770 => {
                                handle_f4_equip_770(driver, &resources, body, count).await?
                            }
                            574 | 580 => {
                                handle_cash_inventory_locker(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                    opcode,
                                    body,
                                )
                                .await?;
                                serde_json::json!({
                                    "event": "native_tls_f4_cash_inventory_replied",
                                    "opcode": opcode,
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            536 if resources.player_full_game_mode => {
                                if let Ok(target_name) =
                                    kr_wire::kr00967::f4_shop_mypage::decode_peer_status_query536(
                                        body,
                                    )
                                {
                                    emit_peer_avatar_253_for_name(
                                        driver,
                                        &mut lane,
                                        &mut send,
                                        &resources,
                                        &target_name,
                                    )
                                    .await?;
                                }
                                serde_json::json!({
                                    "event": "native_tls_f4_shop_followup_observed",
                                    "opcode": opcode,
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            776 if resources.player_full_game_mode => {
                                let flags = {
                                    let mut guard = resources.shop_probe_counts.lock().map_err(
                                        |_| io::Error::other("native F4 shop probe budget unavailable"),
                                    )?;
                                    if let Ok((_user_name, parsed_flags)) =
                                        kr_wire::kr00967::f4_shop_mypage::decode_game_options_save_776(
                                            body,
                                        )
                                    {
                                        guard.game_option_flags = parsed_flags;
                                    } else if let Ok(v) = kr_wire::read_uint(body, kr_wire::Width::U32)
                                        && let Ok(parsed_flags) = u32::try_from(v)
                                    {
                                        guard.game_option_flags = parsed_flags;
                                    }
                                    guard.game_option_flags
                                };
                                serde_json::json!({
                                    "event": "native_tls_game_options_776_saved",
                                    "flags": flags,
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            777 if resources.player_full_game_mode => {
                                let flags = resources
                                    .shop_probe_counts
                                    .lock()
                                    .map_err(|_| {
                                        io::Error::other("native F4 shop probe budget unavailable")
                                    })?
                                    .game_option_flags;
                                let reply =
                                    kr_wire::kr00967::f4_shop_mypage::encode_game_options_746(flags)?;
                                driver.lobby_reply(&mut lane, &mut send, 746, &reply).await?;
                                serde_json::json!({
                                    "event": "native_tls_game_options_746_emitted",
                                    "flags": flags,
                                    "count": count,
                                })
                            }
                            703 if resources.player_full_game_mode
                                && driver.selected_channel_idx() == 5
                                && room.in_waiting_room() =>
                            {
                                room.trigger_exchange_room_ready(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                )
                                .await?;
                                serde_json::json!({
                                    "event": "native_tls_f6_exchange_room_ready_703",
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            _ => serde_json::json!({
                                "event": "native_tls_f4_shop_followup_observed",
                                "opcode": opcode,
                                "bytes": body.len(),
                                "count": count,
                            }),
                        };
                        let _ = resources.events.try_send(event);
                        continue;
                    }
                }
                if matches!(opcode, 38 | 109 | 201 | 702 | 548 | 69) {
                    if input.payload_len() > 512 {
                        return Err(io::Error::other("native F4 UI request size"));
                    }
                    if !resources.player_full_game_mode && f4_ui_request_count >= 32 {
                        return Err(io::Error::other("native F4 UI request budget"));
                    }
                    f4_ui_request_count = f4_ui_request_count.saturating_add(1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_ui_request_observed",
                        "opcode": opcode,
                        "bytes": input.payload_len(),
                    }));
                    continue;
                }
            }
            if opcode == 528 {
                map_requests = map_requests.saturating_add(1);
                if input.payload_len() != 0 || (!resources.player_full_game_mode && map_requests > 16) {
                    return Err(io::Error::other("native map request shape/budget"));
                }
                if resources.player_full_game_mode {
                    let now = Instant::now();
                    if last_lobby_table238_sent.is_some_and(|prev| {
                        now.saturating_duration_since(prev) < Duration::from_secs(5)
                    }) {
                        continue;
                    }
                    last_lobby_table238_sent = Some(now);
                }
                let reply = resources
                    .lobby
                    .lock()
                    .await
                    .as_ref()
                    .ok_or_else(|| io::Error::other("native lobby admission absent"))?
                    .map_table()?;
                driver
                    .lobby_reply(&mut lane, &mut send, reply.opcode, &reply.payload)
                    .await?;
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && matches!(opcode, 253 | 254)
            {
                driver.inspect().await?;
                handle_map_bookmark_update(
                    driver,
                    &mut lane,
                    &mut send,
                    &resources,
                    &mut session_map_bookmarks,
                    opcode == 253,
                    input.body(),
                )
                .await?;
                continue;
            }
            if resources.player_full_game_mode
                && !resources.emit_f4_profile_23
                && lane.in_lobby()
                && matches!(opcode, 69 | 201 | 536 | 574 | 580)
            {
                driver.inspect().await?;
                match opcode {
                    69 => {
                        if let Ok(req) =
                            kr_wire::kr00967::f4_shop_mypage::MyPageSelect69::decode(input.body())
                            && !req.is_own
                        {
                            emit_peer_user_profile_response(
                                driver,
                                &mut lane,
                                &mut send,
                                &resources,
                                &mut f4_sys_item_51_sent,
                                &req.name,
                                false,
                            )
                            .await?;
                            continue;
                        }
                    }
                    201 => {
                        if let Ok(req201) =
                            kr_wire::kr00967::f4_shop_mypage::MyPageProfile201::decode(input.body())
                        {
                            if req201.is_own {
                                emit_local_own291_refresh(driver, &mut lane, &mut send, &resources)
                                    .await?;
                            } else {
                                emit_peer_user_profile_response(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                    &mut f4_sys_item_51_sent,
                                    &req201.name,
                                    true,
                                )
                                .await?;
                            }
                            continue;
                        }
                    }
                    536 => {
                        if let Ok(target_name) =
                            kr_wire::kr00967::f4_shop_mypage::decode_peer_status_query536(
                                input.body(),
                            )
                        {
                            emit_peer_avatar_253_for_name(
                                driver,
                                &mut lane,
                                &mut send,
                                &resources,
                                &target_name,
                            )
                            .await?;
                            continue;
                        }
                    }
                    574 | 580 => {
                        handle_cash_inventory_locker(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            opcode,
                            input.body(),
                        )
                        .await?;
                        continue;
                    }
                    _ => {}
                }
            }
            if resources.player_full_game_mode
                && !resources.allow_f4_shop_521_746
                && lane.in_lobby()
                && matches!(
                    opcode,
                    12 | 64 | 65 | 66 | 68 | 71 | 215 | 223 | 524 | 526 | 527 | 529 | 583 | 584
                        | 593 | 637 | 639
                )
            {
                driver.inspect().await?;
                if let Some(owner) = driver.authorities().first().cloned()
                    && let Some((replies, ev)) =
                        execute_wave2a_deep_f4_packet(&owner, &resources, opcode, input.body(), 1)
                            .await?
                {
                    for (reply_op, reply_body) in replies {
                        driver
                            .lobby_reply(&mut lane, &mut send, reply_op, &reply_body)
                            .await?;
                    }
                    if let Some(reason) = ev["reason"].as_str()
                        && let Some(message) = super::qol::shop_denial_notice(reason)
                    {
                        let notice = kr_wire::kr00967::room_chat28_literal(&message)?;
                        driver.lobby_reply(&mut lane, &mut send, 28, &notice).await?;
                    }
                    let _ = resources.events.try_send(ev);
                }
                continue;
            }
            if opcode == 67 || (resources.player_full_game_mode && matches!(opcode, 691 | 692)) {
                if lane.in_lobby() && resources.player_full_game_mode {
                    if opcode == 67
                        && kr_wire::read_uint(input.body(), kr_wire::Width::U16).is_err()
                    {
                        return Err(io::Error::other("native lobby refresh 67 shape"));
                    }
                    driver.inspect().await?;
                    if !room.in_room() {
                        let mut lobby = resources.lobby.lock().await;
                        let lobby_ref = lobby
                            .as_mut()
                            .ok_or_else(|| io::Error::other("native lobby admission absent"))?;
                        let catalog = lobby_ref.catalog()?;
                        let lobby_users = lobby_ref.lobby_users()?;
                        drop(lobby);
                        for (opcode, body) in &catalog.packets {
                            driver.lobby_reply(&mut lane, &mut send, *opcode, body).await?;
                        }
                        let refreshed_users = emit_b4_lobby_user_list_69(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &lobby_users,
                        )
                        .await?;
                        room.set_last_lobby_users(refreshed_users);
                        room.admitted(&catalog, driver, &resources)?;
                        if driver.selected_channel_idx() == 1 || matches!(opcode, 691 | 692) {
                            let map495 = kr_wire::kr00967::f2_special::encode_lobby_square_map495(
                                0,
                                "LobbySquare01",
                                "Square",
                                0,
                            )?;
                            driver
                                .lobby_reply(
                                    &mut lane,
                                    &mut send,
                                    kr_wire::kr00967::f2_special::LOBBY_SQUARE_MAP_OPCODE,
                                    &map495,
                                )
                                .await?;
                            let defaults78 = kr_wire::write_uint(0, kr_wire::Width::U32)
                                .map_err(io::Error::other)?;
                            driver.lobby_reply(&mut lane, &mut send, 78, &defaults78).await?;
                        }
                    }
                    continue;
                }
                if opcode == 67 && !input.lobby_ready() {
                    return Err(io::Error::other("native lobby request shape"));
                }
                let mut lobby = resources.lobby.lock().await;
                let lobby_ref = lobby
                    .as_mut()
                    .ok_or_else(|| io::Error::other("native lobby admission absent"))?;
                let catalog = lobby_ref.catalog()?;
                let lobby_users = lobby_ref.lobby_users()?;
                drop(lobby);
                enter_lobby_with_projection(
                    driver,
                    &mut lane,
                    &mut send,
                    &catalog.packets,
                    &resources,
                )
                .await?;
                emit_lucci_135(driver, &mut lane, &mut send, &resources, "lobby_enter").await?;
                emit_lucci_rate_300(driver, &mut lane, &mut send, &resources, "lobby_enter")
                    .await?;
                if resources.allow_f4_shop_521_746 {
                    emit_cash_18(driver, &mut lane, &mut send, &resources, "lobby_enter").await?;
                }
                emit_f4_profile_23(driver, &mut lane, &mut send, &resources, "lobby_enter")
                    .await?;
                emit_b4_choco_730_ready(driver, &mut lane, &mut send, &resources).await?;
                if resources.player_full_game_mode && resources.allow_f4_shop_521_746 {
                    maybe_emit_f4_sys_item_51(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &mut f4_sys_item_51_sent,
                    )
                    .await?;
                    sync_f4_owned_inventory_313(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        "lobby_enter",
                    )
                    .await?;
                    if let Some(owner) = driver.authorities().first().cloned() {
                        for (pet_op, pet_body) in
                            build_mypage_pet_sync_packets(&owner, &resources).await?
                        {
                            driver
                                .lobby_reply(&mut lane, &mut send, pet_op, &pet_body)
                                .await?;
                        }
                        for (t_op, t_body) in
                            build_mypage_title_sync_packets(&owner, &resources).await?
                        {
                            driver
                                .lobby_reply(&mut lane, &mut send, t_op, &t_body)
                                .await?;
                        }
                    }
                }
                if resources.player_full_game_mode {
                    if resources.allow_f4_shop_521_746 {
                        maybe_emit_f4_sys_item_51(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                        )
                        .await?;
                        sync_f4_owned_inventory_313(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "lobby_enter",
                        )
                        .await?;
                    }
                    if driver.selected_channel_idx() == 1 || matches!(opcode, 691 | 692) {
                        let map495 = kr_wire::kr00967::f2_special::encode_lobby_square_map495(
                            0,
                            "LobbySquare01",
                            "Square",
                            0,
                        )?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f2_special::LOBBY_SQUARE_MAP_OPCODE,
                                &map495,
                            )
                            .await?;
                        let defaults78 = kr_wire::write_uint(0, kr_wire::Width::U32)
                            .map_err(io::Error::other)?;
                        driver.lobby_reply(&mut lane, &mut send, 78, &defaults78).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_lobby_square_495_sent",
                            "via_opcode": opcode,
                            "stream_id": id,
                        }));
                    }
                    session_map_bookmarks = load_player_map_bookmarks(driver, &resources);
                    if !session_map_bookmarks.is_empty() {
                        let body336 =
                            kr_wire::kr00967::encode_map_bookmarks336(&session_map_bookmarks)?;
                        driver.lobby_reply(&mut lane, &mut send, 336, &body336).await?;
                    }
                    if let Ok(status16) =
                        kr_wire::kr00967::f2_special::encode_channel_status16(6, 2)
                    {
                        driver.lobby_reply(&mut lane, &mut send, 16, &status16).await?;
                    }
                    if let Ok(sync273) = kr_wire::kr00967::f2_special::encode_lobby_quest_sync273()
                    {
                        driver.lobby_reply(&mut lane, &mut send, 273, &sync273).await?;
                    }
                }
                let initial_users = emit_b4_lobby_user_list_69(
                    driver,
                    &mut lane,
                    &mut send,
                    &resources,
                    &lobby_users,
                )
                .await?;
                room.set_last_lobby_users(initial_users);
                room.admitted(&catalog, driver, &resources)?;
                let is_bot_peer = resources
                    .bot_manager
                    .as_ref()
                    .zip(driver.authorities().first())
                    .is_some_and(|(bm, owner)| {
                        bm.is_bot_wire_id(owner.player().wire_id)
                            || bm.is_active_bot_name(&owner.player().display_name)
                    });
                if !is_bot_peer {
                    if primary.is_none()
                        && let Some(live) = &live
                        && live.hub.has_social()
                    {
                        primary = live
                            .hub
                            .register(driver.authorities()[0].clone(), live.claim()?)
                            .await?;
                    }
                    if resources.player_full_game_mode
                        && let Some(live) = &live
                        && let Some(owner) = driver.authorities().first().cloned()
                    {
                        let pid = owner.player().player_id;
                        let deliveries = live.hub.lobby_enter_f6(owner).await?;
                        let has_ccfesta = deliveries.iter().any(|d| {
                            d.opcode == kr_wire::kr00967::custom_map::S2C_CUSTOM_MAP_OPCODE
                                && d.object_subtype
                                    == Some(kr_wire::kr00967::custom_map::S2C_SUB_FESTA_SCHEDULE)
                        });
                        for delivery in deliveries {
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery)
                                .await?;
                        }
                        // Sync `Inventory224` once so starter CCFesta Vote Ticket (`item_type = 87`)
                        // is live in `CInvenMgr` on the very first login without requiring relogin.
                        if has_ccfesta
                            && let Some(bag) = build_f4_inventory_224_payload(pid, &resources).await?
                        {
                            let inv_delivery = crate::f5_choco_router::C4Delivery::packet(
                                pid,
                                kr_wire::kr00967::inventory::Inventory224::OPCODE,
                                bag.payload,
                            );
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &inv_delivery)
                                .await?;
                        }
                    }
                }
                let _ = resources
                    .events
                    .try_send(serde_json::json!({"event":"native_local_lobby_ready"}));
                continue;
            }
            if opcode == 5
                && lane.in_lobby()
                && resources.player_full_game_mode
                && matches!(input.payload_len(), 9 | 10)
            {
                let moved_player = driver.authorities().first().map(|a| a.player().player_id);
                primary.take();
                if let (Some(live), Some(pid)) = (&live, moved_player) {
                    live.hub.evict_primary_for_channel_move(pid).await;
                }
                resources.lobby.lock().await.take();
    if let Some(bm) = &resources.bot_manager {
        let bm = bm.clone();
        tokio::spawn(async move {
            bm.sweep_humanless_rooms().await;
        });
    }
                driver.redirect_channel_move(&mut lane, &mut send).await?;
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_channel_move_5_redirected",
                    "stream_id": id,
                    "bytes": input.payload_len(),
                }));
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && !room.in_room()
                && matches!(opcode, 740 | 98 | 104)
            {
                for auth in driver.authorities() {
                    auth.authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                }
                if opcode == 104 {
                    // `CAutoMatchingWnd` (`CA.exe @ 0x819210`): clicking orange `BẮT ĐẦU` on Tab 0
                    // `BẮT ĐẦU NHANH` (`Quick Start`) while in Lobby sends `C->S 104`.
                    let open_human_room = {
                        let guard = resources.lobby.lock().await;
                        guard
                            .as_ref()
                            .and_then(|lobby| lobby.find_quick_join_room().ok().flatten())
                    };
                    if let Some(((session, room_id), listing91)) = open_human_room {
                        driver.lobby_reply(&mut lane, &mut send, 91, &listing91).await?;
                        let body519 = kr_wire::kr00967::quick_join_target519(session, room_id)?;
                        driver.lobby_reply(&mut lane, &mut send, 519, &body519).await?;
                        continue;
                    }
                    let allow_bots = match (&resources.bot_manager, driver.authorities().first()) {
                        (Some(bm), Some(owner)) => {
                            let p = owner.player();
                            let acct = (p.account_id > 0).then_some(p.account_id);
                            bm.player_allows_matchmaking_bots(acct, &p.display_name)
                        }
                        _ => false,
                    };
                    if allow_bots
                        && let Some(bm) = &resources.bot_manager
                        && let Ok(((session, room_id), _)) = bm
                            .host_match_room_with_bots(
                                "[Quick] Forest07",
                                1,
                                bm.default_difficulty(),
                                1,
                            )
                            .await
                    {
                        let listing_opt = {
                            let guard = resources.lobby.lock().await;
                            guard.as_ref().and_then(|l| l.listing91_snapshot().ok())
                        };
                        if let Some(listing91) = listing_opt {
                            driver.lobby_reply(&mut lane, &mut send, 91, &listing91).await?;
                        }
                        let body519 = kr_wire::kr00967::quick_join_target519(session, room_id)?;
                        driver.lobby_reply(&mut lane, &mut send, 519, &body519).await?;
                        continue;
                    }
                    if let Ok(notice28) = kr_wire::kr00967::room_chat28_literal(
                        "[Ghép trận] Hiện chưa có phòng mở (gõ !bot match on để ghép cùng Bot AI).",
                    ) {
                        driver.lobby_reply(&mut lane, &mut send, 28, &notice28).await?;
                    }
                }
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && !matches!(opcode, 1 | 6 | 62 | 67 | 81 | 82 | 528)
            {
                for auth in driver.authorities() {
                    auth.authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                }
                let role_kind = if matches!(opcode, 182 | 236) && !input.body().is_empty() {
                    kr_wire::read_uint(&input.body()[..1], kr_wire::Width::U8).ok()
                } else {
                    None
                };
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_soft_guard_ignored",
                    "stream_id": id,
                    "role_kind": role_kind,
                    "opcode": opcode,
                    "bytes": input.payload_len(),
                    "in_room": room.in_room(),
                }));
                continue;
            }
            let claims = if opcode == 6 && live.as_ref().is_some_and(|live| live.hub.has_social()) {
                crate::account_bridge::wire::local_channel_identities(input.body()).ok()
            } else {
                None
            };
            driver
                .packet(
                    &mut lane,
                    input,
                    &mut send,
                    resources.config.session_ttl_seconds,
                    Some(resources.config.session_idle_seconds),
                )
                .await?;
            if let Some(reason) = driver.take_last_login_denied() {
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_login_denied_retry",
                    "reason": reason,
                    "stream_id": id,
                }));
            }
            if matches!(opcode, 1 | 6) && !driver.authorities().is_empty() {
                resources.update_live_registration(driver.authorities(), &transport);
            }
            if opcode == 6 {
                if let Some(live) = &live && let Some(claims) = claims {
                    live.set_claim(claims)?;
                }
                if let Some(hub) = &resources.hub {
                    let lobby = hub.register_local(driver.authorities())?;
                    *resources.lobby.lock().await = Some(lobby);
                }
                if let Some(hub) = &resources.authenticated
                    && !driver
                        .authorities()
                        .iter()
                        .all(|owner| hub.connected_local(&owner.relay_authority()))
                {
                    // Only the authenticated channel roster can receive UDP
                    // capabilities, on a separate server TLS stream.
                    let offers = driver.authorities().iter().map(|owner| {
                        hub.offer_local(owner.relay_authority(), Duration::from_secs(30))
                    }).collect::<io::Result<Vec<_>>>()?;
                    tokio::time::timeout(Duration::from_secs(2), async {
                        let mut bytes = zeroize::Zeroizing::new(vec![offers.len() as u8]);
                        for offer in offers {
                            bytes.extend(offer.endpoint.ip().octets());
                            bytes.extend(offer.endpoint.port().to_be_bytes());
                            bytes.extend((offer.certificate_der.len() as u16).to_be_bytes());
                            bytes.extend(offer.certificate_der);
                            bytes.extend(offer.capability.expose());
                        }
                        let mut control = transport.open_uni().await.map_err(io::Error::other)?;
                        control.write_all(&bytes).await.map_err(io::Error::other)?;
                        control.finish().map_err(io::Error::other)?;
                        Ok::<_, io::Error>(())
                    }).await.map_err(|_| io::Error::other("native peer offer delivery deadline"))??;
                }
                let players: Vec<_> = driver
                    .authorities()
                    .iter()
                    .map(|authority| authority.player().wire_id)
                    .collect();
                let connection_id = driver.authorities().first().map(|owner| owner.connection());
                let _ = resources.events.try_send(
                    serde_json::json!({"event":"native_tls_db_channel","connection":connection_id,"players":players}),
                );
            }
        }
    }
    .await
    .map_err(|e| native_failure(e, "native_stage_guard", last.0, last.1));
    if result.is_ok()
        && transport
            .close_reason()
            .as_ref()
            .is_some_and(peer_closed_normally)
    {
        return result;
    }
    if let Some(driver) = resources.owner.lock().await.as_mut() {
        let retired = match driver.retire_disconnected(&lane) {
            Ok(retired) => retired,
            Err(e) if result.is_ok() => {
                return Err(native_failure(e, "account_cleanup", None, None));
            }
            Err(_) => return result,
        };
        if retired && result.is_err() {
            // The health task may observe retirement before it joins this
            // stream. Preserve its original redacted guard in that case.
            let mut event = owner_ended(&result);
            event["event"] = serde_json::json!("native_tls_owned_stream_ended");
            event["stream_id"] = serde_json::json!(id);
            if transport
                .close_reason()
                .as_ref()
                .is_some_and(peer_closed_normally)
            {
                event["classification"] = serde_json::json!("expected_peer_close");
            }
            let _ = resources.events.try_send(event);
        }
        if !retired
            && result
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::UnexpectedEof)
        {
            return Ok(());
        }
    }
    result
}
