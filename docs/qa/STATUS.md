# Test-Pyramid Audit & Coverage Snapshot · 27/12/2026

### Crash `C→S 148` khi toàn bộ người chơi đang trong bong bóng · 31/12/2026

- **Nguyên nhân gốc đã xác định:** CA.exe KR 00967 vẫn gửi một report sprinkler chỉ có
  header 16 byte ở lượt wave cuối, với `count=0` (không còn ô đích). Parser cũ yêu cầu
  `count >= 1`, trả `unsupported PangLand C->S 148 payload`; TLS coi lỗi parser là lỗi
  cứng, đóng stream và client hiện `NoticeDisconnected errorcode=10`. Đây không phải
  server panic hay lỗi queue.
- **Đã sửa tận gốc:** `kr-wire::sprinkler148` chấp nhận header `count=0` như no-op;
  các lỗi thật (`count>64`, lệch độ dài, power ngoài `1..=10`, ô ngoài `13×15`) vẫn
  fail-closed. Telemetry giờ ghi lý do cụ thể, header đã giải mã và hex bounded.
- **Bằng chứng:** test codec capture PangLand, test no-op header, test malformed short
  header và toàn bộ `p532_crash_hunter_tests` **18/18 PASS**; `clippy -D warnings`,
  fmt và `git diff --check` PASS. Bản live `user-live-20261230-srv-148fix` đã restart
  thành công (`Boom Server ready: true`).

### PangLand golden Lucci towers (`.lucci` `S->C 149` client patch + server state machine) · 30/12/2026

- **Client patch (`tools/lucci_tower_patch.py`, móc vào `tools/pha_d_build_l10n_pack.py::build_exes`):**
  - Thêm section `.lucci` (`276B`) hook nhánh `default:` tại `0x00e5dca9` của `S->C` dispatcher (`0x00e5d3a0`), xử lý `S->C 149` (`0x95`: `u8 row, u8 col, u8 state, u8 play_sfx`) bằng các sprite đã có sẵn trong `FxTile.idd` (`Tile17/Lucci_S00Off`, `Lucci_G01On`, `Lucci_G02Drop`, `Lucci_G03Wait`, `ObjectTable[2871]`) qua `CGOTileStatic::set_state(state)` (`0x00b33270`) và phát SFX `0x94` (`Wave/Obj_SpitOutLucci`).
  - Kiểm chặt 7 prologue trên cả 3 bản **`vi`, `en`, `ko`** `CA.exe` (chặn vá trùng `.lucci`): `vi` (`37ca55f2…`), `en` (`cf56117b…`), `ko` (`f51d3e0f…`) đều `PATCH_OK`. Client KR 00967 chưa vá vẫn an toàn (bỏ qua `S->C 149` qua `default:`).
  - Unit tests: `tools/test_lucci_tower_patch.py` **2/2 PASS** (kiểm thứ tự tham số `(row, col)` + chặn vá trùng + chặn preimage lệch).
- **Server state machine (`rust/crates/kr-service/src/lucci_towers.rs`, `terrain.rs`, `room.rs`, `room_io/{session_packets,session_lifecycle}.rs`, `kr-wire/src/kr00967/battle.rs`):**
  - Trích nguyên văn lịch `begingold`/`endgold` và tọa độ object `2871` (`Tile17_Static/Lucci00`) từ `FxMap.idd` cho cả **10 map PangLand** (`PangLand00/02/03/04/06/07/11/12/16`, `Pangland14`). Tắt qua `BOOM_LUCCI_TOWER_EVENT=0`.
  - Khi bom nổ trúng tháp đang sáng vàng (`Blast::hit_solids`), server phát `S->C 149(G02Drop, sfx=1)` + thả xu/túi vàng `ItemAttr 67..72` qua `S->C 199` (đăng ký `register_airplane_drops` để nhặt thật) + hẹn `G03Wait` sau `800ms` (cooldown `3s`/tháp, tối đa `3` lần/tháp/round).
  - **Kiểm thử:** `cargo fmt --all`, `cargo clippy --locked -p kr-wire -p kr-service --all-targets -- -D warnings` **PASS**, `18/18` Rust test (`lucci_towers::`, `terrain::`) **PASS**, `check_docs.py` **PASS**.
- **Wine E2E visual proofs:**
  - `qa1230-lucci-patch-r2` (`PangLand03`, `CA-lucci.exe` + probe `BOOM_LUCCI_TOWER_PROBE=1` trước khi thay bằng state machine thật): cả **8/8 tháp** đồng bộ A/B đủ 4 state (`0=S00Off`, `1=G01On`, `2=G02Drop`, `3=G03Wait`) + rơi xu 50 & túi 500 + reset về đá xám (`s2c_149=20, s2c_199=2, errs=0, disc=0`).
  - `qa1230-lucci-prod-r4` (`Pangland14`, `fullgame-lucci-prod-r1.tar.gz`, **không có probe env var**, lịch production mặc định `21s begingold`): `01_before_21s_stone.png` (`02:44`) cả 4/4 tháp màu đá xám → `02_begingold_21s.png`/`02b_peer_begingold_21s.png` (`02:38`) cả 4/4 tháp tự bật sáng vàng lấp lánh đồng bộ trên A và B (`s2c_149=8, labels=['lucci_tower_on'], errs=0, disc=0`).
- **Lưu ý phạm vi:** verdict lịch sử `dead_in_stock_kr` của stock KR 00967 phía dưới giữ nguyên (không đổi); tính năng mới này chỉ dành cho **client LANBoom đã vá `.lucci`**. Chưa đụng `equipment_rules.rs`, `LANBoom-Linux.tar.gz` đóng gói sẵn hay `user-live-20261229-srv9`.

### Bot 60% death drops, strict server `170/sub19` checks, & `CGOTileStaticLucci` closed (`dead_in_stock_kr`) · 30/12/2026

- **BOT rơi đồ khi chết `60%` (`bot_ai/brain.rs`, `bot_ai/peer.rs`, `source=kr_static/emu_choice`):**
  - Thêm `DEATH_DROP_PERCENT = 60` (khớp `census.json` `item_header_total = 60` và BnbEmu `DEFAULT_DEATH_DROP_PERCENT = 60`).
  - `BotBrain::on_item_picked_up` ghi nhận các item phi-Lucci (`lucci_value(kind).is_none()`); `plan_death_drops()` shuffle Fisher-Yates, quay `60%`, chọn ô trống đi được (bỏ qua ô chết, tường/hộp, dây thép `move_ports==0`, item/bom hiện có) và xóa sạch danh sách sau khi chết (`death_drop_enabled = false` tắt trong Monster mode).
  - `bot_ai/peer.rs::SendDeath19` mã hóa đúng stream KR 00967 `127/sub19` (`[24, 6+count*8, 0, contact_u32, count, count*(row, col, index_u32, kind_u16)]`; giữ nguyên 11B cũ khi `count==0`).
- **Kiểm chặt `S->C 170/sub19` phía server (`pickups.rs`, `terrain.rs`, `bombs.rs`, `room_io/session_packets.rs`):**
  - Thêm `Terrain::kinds_slice`, `bombs::Ledger::active_cells`, và `pickups::Round::register_death_drops_checked`: chặn toàn bộ trong Monster mode (`next.monsters.is_some()`), từ chối ô ngoài map, `death_cell`, tường/hộp (`kinds != 0`), ô đang có item/hộp/drop/airplane (chống trùng ô trong cùng batch), bom đang active, và obstacle `placed_cells`.
  - **Kiểm thử:** `cargo fmt --all -- --check` **PASS**, `cargo clippy --locked -p kr-service --all-targets -- -D warnings` **PASS**, **75/75** test (`bot_ai::`, `pickups::`, `bombs::`, `terrain::`, `room_io::item_timing_integration_tests::`) **PASS**.
- **Đóng block `MapEventDropPlan::LucciTile` (`CGOTileStaticLucci` / `C->S 149` / `Wave/Obj_SpitOutLucci`) → `status=dead_in_stock_kr`:**
  - Audit tĩnh `kr-full.exe`: `0x00f15690` có `0` con trỏ tuyệt đối, `0` call/jmp rel32, `0` tham chiếu vtable `0x17703e0` ngoài ctor/dtor; đã kiểm đủ **8/8 caller** của base ctor `0x00ba1280` (`0xebde39`, `0x104464a` chỉ tạo `CGOTileStatic` gốc; 5 caller còn lại gắn vtable khác); `CMapActionState` (`0x00f169a0`/`0x00f169c0`) đều là no-op (`mov eax, 1; ret`).
  - **Wine `qa1230-pangland03-2p-r9`** (`PangLand03`, 2 người chơi không bot, `fullgame-airplane-probe-r2.tar.gz`): sống liên tục **`65.9s`** qua mốc **`TIMER 02:00`** tới **`01:49`** (`step_27.png` `02:03` → `step_31.png` `01:55` → `step_33.png` `01:51` → `step_34_end.png` `01:49`). Tia nước sprinkler nổ sát cả 8 tháp đá đồng xu `Tile17_Static/Lucci00` nhưng tất cả vẫn giữ nguyên màu xám đá, **`op149=0`, `op233=0`, `other_soft=0`, `errs=0`** (khớp `pang-lucci-hit4`).
- **`equipment_rules.rs`:** giữ nguyên `status=design` theo yêu cầu user đang xem xét.

### Design-item audit & live Wine proofs for `S->C 355` / `S->C 662` / `PangLand03` (`C->S 149`) · 30/12/2026

- **Kiểm kê các mục design còn lại (LucciTile đã được closure riêng):**
  1. **`CGOItemBird` `S->C 355` (`0x00e73080`) → ĐÃ GỠ (Wine proven):** đa lượt cách `500 ms`, `flag=1`, phát `Wave/PPL_006` (`0x456ad0` luôn trả `0`). Đã thêm `wire::airplane_drop_355()` (`AIRPLANE_DROP_355_OPCODE=355`), log `355` trong `native_tls_room_s2c`, và test `kr-wire`. **Wine `qa1230-airplane-355-r1`** (`Aqua05`, `fullgame-airplane-probe-r2.tar.gz`, `manifest_sha256: 8b4e9a6c…`): ảnh `02_t01s.png` thấy rõ **2 máy bay nối đuôi nhau cách `500 ms`**, `02_t02s.png` thả đúng Bomb `(6,5)` và Fire `(6,7)` (`air_s2c=4`, `acc=45`, `rej=0`, `errs=0`, `disconnects=[]`).
  2. **`CGOItemBird` `S->C 662` (`0x00e6a5d0`) → ĐÃ GỠ (Wine proven):** cùng layout `199`, `count in 1..=2`; khi `bird_type==5` tạo `Effect/CAPassFogEffect` (`0x00b2b6c0`). **Wine `qa1230-airplane-662-r1`** (`Aqua05`, `BOOM_AIRPLANE_PROBE_TYPE=5`): ảnh `02_t01s.png` thấy rõ **máy bay đen-đỏ kèm đám mây trăng máu/dơi `Effect/CAPassFogEffect`**, `02_t02s.png` thả đúng Bomb `(6,5)` và Fire `(6,7)` (`air_s2c=4`, `acc=41`, `rej=0`, `errs=0`, `disconnects=[]`). *(Chưa bật tự động vào lịch PvP thường để giữ `S->C 199` làm đường chuẩn.)*
  3. **`item_drop_design.rs` (`DesignLedger`) → `superseded_by_runtime`:** cơ chế rơi đồ khi chết đã được gỡ bằng `S->C 170/sub19` tại `f365dca9` (`qa1230-death-drop-capture-r8`); chỉ giữ module làm tài liệu/test property và phòng trường hợp mở rộng bot drop sau này.
  4. **`MapEventDropPlan::LucciTile` / `Wave/Obj_SpitOutLucci` (`sound ID 0x94`) → `status=dead_in_stock_kr`:** mục này được closure bằng audit tĩnh 8/8 caller và Wine `qa1230-pangland03-2p-r9`; record p108 cũ bên dưới là capture trước closure, giữ bất biến để bảo toàn provenance.
  5. **`equipment_rules.rs` → còn `status=design` (opt-in architecture):** Namu Wiki + `docs/qa/golden/characters.json` + `shop-ssi1` xác nhận KR 00967 **không** có thẻ nâng cấp kiểu BnbEmu (`1610..1631`); nhân vật Luxury/Super (`120..=131`) là ID riêng đã mở sẵn ở `account_serving.rs:588`.
- **Thông tin bổ sung (`ItemSensor` `kind=152`, `status=unknown/candidate`):** Namu Wiki (`크레이지_아케이드아이템.txt:308`) + `docs/content/census.json` xác nhận hiện trước vùng tia nước (tương đương vĩnh viễn: `센서 고글`), `field160=6` lượt, `tail=[30000, 5000, 0, 0, 0]` (`30s` / cảnh báo `5s`). Vẫn giữ local-only không bịa `S->C`.

### Airplane drops `CGOItemBird` (`S->C 199`) unblocked by Wine capture (`qa1230-airplane-probe-r3`/`r4`) · 30/12/2026

- **Đối chiếu Namu Wiki & `kr-full.exe`:**
  - `/home/admin/boom/kr-namu-wiki/text/크레이지_아케이드맵.txt`: máy bay thả đồ không thuộc map đặc biệt mà xuất hiện trên hầu hết map PvP thường **ngoại trừ `Cemetery` (`공동묘지`) / `Tomb` (`무덤`)**, ở 6 mốc đồng hồ **`01:59` (`61s`), `01:36` (`84s`), `01:14` (`106s`), `00:51` (`129s`), `00:29` (`151s`), `00:07` (`173s`)** trên ván `3:00`, thả **1–2 vật phẩm/lượt**.
  - `kr-full.exe`: `CGOItemBird::init` (`0x00b8d730`) nạp `Game/AirPlaneRenew` (`0x1746b94`) + `Wave/Airplane_00%d` (`0x1746ba8`); `S->C 199` (`0x00e72ec0`) và `S->C 662` (`0x00e6a5d0`, kiểm `count in 1..=2`) dùng chung layout `u32 server_time_ms, u8 bird_type, u8 count, count*(u16 item_kind, u32 item_index, u8 row, u8 col)`.
- **Bằng chứng Wine thật (`Aqua05`, `fullgame-airplane-probe-r1.tar.gz`, `BOOM_AIRPLANE_PROBE_OP=199`):**
  - **`qa1230-airplane-probe-r3`:** ảnh `02_t03s.png` (`TIMER 02:54`) thấy máy bay vàng-đỏ `Game/AirPlaneRenew` bay qua `Aqua05`; `02_t05s.png` (`TIMER 02:52`) thấy đúng 2 món rơi trên hàng 6: **Bomb tại `(6,5)`** và **Fire tại `(6,7)`**; `air_s2c=4`, `packet_errors=[]`, `disconnects=[]`.
  - **`qa1230-airplane-claim-r4` (`airplane_capture_199/report.json`):** `CA.exe` thật (`pipiz`, `slot 0`) gửi `C->S 124` nhặt sạch cả 2 món (`air_claims=2`, `pickup_accepted_count=39`, `1` `already_consumed` thường của bot tại `index=45`, `packet_errors=[]`, `disconnects=[]`):
    - `index=5001, (6,5), kind=0, client_tick=1007`: **`accepted_airplane_drop`** (`bytes_hex="5a5a5c5f96ca401ca56996ca507a96ca62ac5a"`).
    - `index=5002, (6,7), kind=1, client_tick=1105`: **`accepted_airplane_drop`** (`bytes_hex="5a5a5c5d96ca401fa56896ca57c496ca62ac5a"`).
- **Đã nối runtime (`kr-wire/.../battle.rs`, `pickups.rs`, `terrain.rs`, `ingame_tls/room.rs`, `room_io/session_packets.rs`):**
  - `wire::airplane_drop` (`AIRPLANE_DROP_199_OPCODE=199`, `662`), `pickups::Round::{air_dropped, next_dynamic_index, is_cell_occupied, register_airplane_drops}` + `accepted_airplane_drop`, `Terrain::empty_cells`, log `199 | 662` trong `native_tls_room_s2c`.
  - Di chuyển emitter ra **ngoài vòng `for peer`** (chạy đúng 1 lần/ván, gửi cho từng peer đại diện). Bật lịch tự động Namu Wiki (`[61_000, 84_000, 106_000, 129_000, 151_000, 173_000]` ms, `Bomb/Fire/Roller`, loại trừ `cemetery`/`tomb`/`grave`, lọc ô trống không đè spawn/item, tắt nhanh qua `BOOM_AIRPLANE_DROPS=0`).
  - **Còn giữ `status=design`:** `S->C 355` (`flag=1`) chưa capture. `Wave/Obj_SpitOutLucci` chỉ còn là asset/sound lịch sử; route LucciTile đã đóng `dead_in_stock_kr`.
- **Kiểm thử:** `cargo fmt --all -- --check` **PASS**, `cargo clippy --locked -p kr-wire -p kr-service --all-targets -- -D warnings` **PASS**, `kr-wire` `airplane_drop_encodes_kr_00967_layout` **1/1 PASS**, `kr-service` (`pickups::`, `terrain::`, `room_io::item_timing_integration_tests::`, `p532_crash_hunter_tests::`, `monster_spawn_tests::`) **63/63 PASS**, `python3 tools/check_docs.py` **PASS**, `git diff --check` **PASS**. *(Ghi chú: chưa restart `user-live-20261229-srv9` — vẫn chạy `main` @ `7a9b5980`.)*

### Death-drop `S->C 170/sub19` unblocked by Wine capture (`qa1230-death-drop-capture-r8`) · 30/12/2026

- **Bằng chứng Wine thật (`qa1230-death-drop-capture-r8`, `Aqua05`, `fullgame-drop-probe-r1.tar.gz`):**
  - `pipiz` (`slot 0`, client KR `CA.exe` thật) nhặt `index=13` (`kind=0`, Bomb) tại `(6, 6)` (`accepted_floor`, `client_tick=928`), sau đó chết bởi `slot 3` (thả 2 bom tự sát: bom 1 phá cá mập, bom 2 chết khi còn cầm đồ).
  - Client KR thật gửi `C->S 127/sub19`, server relay `S->C 170/sub19` tới các stream `8, 9, 10`: **`stream_hex = "180e00000000030000000108030d0000000000"`**, giải mã **`drops = [{ row: 8, col: 3, index: 13, kind: 0 }]`**.
  - Xác nhận nguyên nhân cũ: KR 00967 **tái dùng nguyên `item_index` gốc (`13`)** nhưng đổi ô rơi `(8, 3)` — trước đây `pickups::Round::claim()` từ chối vì `consumed.contains(&13)` và `(8, 3) != (6, 6)`.
  - Đồng thời xác nhận **`native_tls_room_sync_audit_summary` chạy thật trên Wine** ở cả 4 stream (`{"counts": {"chain_wave_emitted": 2, "pickup_rejected": 1}, "retained": 3, "total": 3}`), `60` pickup accepted, `0` lỗi/disconnect.
  - Ghi chú phụ: bot (`bot_ai/peer.rs:1177`) luôn gửi `count=0` trong `SendDeath19` (chỉ client thật rơi đồ).
- **Đã nối runtime thật (`pickups.rs`, `room_io/session_packets.rs`, `ingame_tls/room.rs`):**
  - Thêm `dropped: BTreeMap<u32, Item>` (xóa ở `begin()`/`finish()`), `decode_death_drops_170`, `register_death_drops` (chỉ nhận `index` đã `consumed` trong đúng ván hiện tại & khớp `kind` gốc để chống dup/spoof), cho nhặt lại đúng 1 lần (`accepted_death_drop`).
  - Log `drops` bên trong `life170-19` và `native_tls_pickup_accepted` / `native_tls_pickup_rejected` (kèm `bytes_hex`).
  - **Còn giữ `status=design`:** `MapEventDropPlan` (`CGOItemBird` `S->C 199/355/662`) chưa xuất hiện trong các lượt `Village10`/`Desert00`/`Aqua05`, giữ tắt mặc định chờ map có sự kiện máy bay thật.

### Wiring `equipment_rules` + `bot_ai/safety` (`16c3fbbf`) & Wine runtime check (`qa1230-emu-trap225-r7`) · 30/12/2026

- **`equipment_rules.rs` + `account_serving.rs` (`16c3fbbf`, `source=emu_choice`, `status=design`):**
  - Sửa 3 điểm rà soát: `Cosmetic` không bị ép unique `sub_slot <= 31` (cho phép Shop >32 món/slot); `resolve_profile` kiểm thêm `expires_at > now_unix`; chặn `NoopCharacterUpgrade` và `DuplicateCharacterRule`.
  - Thêm optional JSON loader (`equipment_rules_path` trên `account_serving::Config`, chỉ validate nghiêm ngặt khi truyền path, giữ `KrCompat` mặc định khi bỏ trống) và `shadow_report()` xuất JSON `native_equipment_rules_shadow`.
- **`bot_ai/brain.rs` ← `bot_ai/safety.rs` (`16c3fbbf`):**
  - Nối trực tiếp `build_safety_hazard_model` + `KinematicSafetyShield::allow_place_bomb` (tâm/tay flame + SIPP) vào Priority #4 và `choose_active_item` (`EscapeDanger`/`UseShield`) vào Priority #0.
  - Kiểm thử: `cargo fmt --all -- --check` **PASS**, `cargo clippy --locked -p kr-service --all-targets -- -D warnings` **PASS**, **45/45** test (`equipment_rules::`, `bot_ai::`, `battle_clock::`, `battle_telemetry::`, `room_io::item_timing_integration_tests::`, `f4a_economy_wire_tests::`) **PASS**, `python3 tools/check_docs.py` **PASS**, `git diff --check` **PASS**.
- **Lô Wine runtime tách riêng `qa1230-emu-trap225-r7` (`ITEM-BOND-TRAP-RUNTIME`, không đụng `user-live-20261229-srv9`):**
  - Archive: `local/runs/qa1230-emu-runtime-r1/trap-forest07-emu-r1.tar.gz` (`sha256: dd06b3a5…`, `boom-server: 1e4183dc…`, `kr-service: 12d4cc5b…`, `manifest.sha256: 0e7472ed…`, `CATALOG PASS 373/8.165`).
  - **Gameplay R1 + R2 đạt 100% check:** `place1_ok=true`, `dup_blocked=true`, `charge2_ok=true`, `exhausted_ok=true`, `s2c_173_r1_count=2`, `trigger_126_ok=true`, `s2c_168_count=2`, `r1_settled_175=true`, `r1_return_180=true`, `r2_started_196=true`, `r2_pickup_124=true`, `r2_place_139=true`, `r2_place_225=true`, `r2_s2c_173_count=1`; **0** `room_packet_error`, **0** `room_soft_guard_ignored`, **0** `pickup_rejected`, UDP relay **920/920** (`0` rejected, `0` expired), `sync_audit_summary` không phát vì không có bất thường trong phòng. Ảnh R2 (`069-B`/`070-A`) và lobby (`072-A`) đã kiểm trực quan.
  - **Verdict harness trung thực:** `qa_report.json` ghi **`FAIL`** tại bước chờ `native_tls_b4_lobby_user_list_69_sent None` sau khi đã vào lobby `072-A-lobby.png` (`160.0s`); không tự nâng verdict `r7` thành `PASS` khi chưa chạy lại riêng phần relogin check. *(Lưu ý: `user-live-20261229-srv9` vẫn chạy `main` @ `7a9b5980`.)*

### Virtual battle clock, movable box, sequence reuse, Scanner/Sensor, bot item policy & Group C (`source=emu_choice` / `kr_static`, `status=candidate`/`design`) · 30/12/2026

Triển khai các phần còn thiếu sau `f807d6ed` (giữ nguyên `user-live-20261229-srv9`, không đổi opcode KR đã đo, không bật dynamic item drop hay weighted pool BnbEmu):

- **Virtual battle clock & flame timing (`battle_clock.rs`, `source=emu_choice`, `status=candidate`):** thêm `FlameTimingConfig` (`emu_choice()` tách tâm/tay + `box_break_ms=360` + `box_push_hold_ms=180` + `box_slide_ms=300` vs `legacy()`), `BattleClock`, `VirtualClock` generation-fenced theo round, và `BattleSim` (sleep-free). Sửa `VirtualClock::pop_next_due` để event chạy đúng `ev.due_ms` thay vì overshoot `target_ms`.
- **Movable box authority (`terrain.rs`, `room_io/session_packets.rs`, `source=emu_choice`, `status=candidate`):** tách `BOX_SLIDE_MS=300` / `BOX_PUSH_DEDUPE_MS=400` tự chứa trong `terrain.rs`, thêm `active_box_slides`, `recent_pushes`, `push_box_checked`, và `is_walk_blocked`. Handler `C->S 123` kiểm `req.slot == m.slot`, `!life.blocked_pickup()`, `!action_locked`, dedupe `400 ms`, slide `300 ms`, hộp đang `Broken` `360 ms` và round hiện hành; không đổi terrain khi từ chối.
- **Sequence reuse property tests (`room_io_item_timing_tests.rs`):** kiểm chứng không sửa contract `pickups.rs`: claim trùng `(round, gen, index, row, col, kind)` bị chặn, delayed claim từ round cũ mang key cũ không chiếm mất item mới khi recycle `index=0`, và `item_drop_design::DesignLedger` bắt buộc `DropKey` qua 16 vòng recycle `item_seq=1`.
- **Scanner (`146`) / Sensor (`152`) audit (`status=candidate`/`unknown`):** BnbEmu không có tham chiếu Scanner/Sensor; KR 00967 xác nhận `Scanner` (1 charge, local reveal) và `Sensor` (6 charge, `Game/Sensor`, không có `S->C` riêng). Giữ hành vi hiện hành, thêm test `scanner_and_sensor_enforce_charge_tick_fence_and_round_reset_without_server_effect`. Capture plan mở cho Sensor: đo duration/expiry/peer-visible trên fixture có `ItemSensor` thật trước khi nâng verdict.
- **Bot item policy (`bot_ai/safety.rs`, `source=emu_choice`, `status=candidate`):** mở rộng `ActiveItemContext` / `choose_active_item` (không đổi wire người chơi, không cấp item miễn phí): khóa trong `release_locked` / `spring_airborne` / `trapped`, ưu tiên `RescueTeammate` cùng đội, `EscapeDanger` trước `FarmItem`, `UseShield` chỉ khi hết đường thoát và bomb ETA `<= 1500 ms`, `UseDart` khi ray có mục tiêu, `UseSpring` khi có nhảy vật cản hợp lệ.
- **Nhóm C — `SyncAuditLog` nối runtime & RE `kr-full.exe` (`battle_telemetry.rs`, `room.rs`, `bomb_actions.rs`, `session_packets.rs`, `session_lifecycle.rs`, `ingame_tls/room.rs`):**
  - `SyncAuditLog` giữ ring buffer 128 mục **kèm `counts_by_kind` tích lũy không mất khi tràn**, `clear()` khi `begin_with_local_host`, `summary_json()` xuất event `native_tls_room_sync_audit_summary` lúc `outcome_complete`. Đã nối đủ 8 loại thật (`BombPoolFull`, `BombTokenMismatch`, `BoxPushRejected`, `PickupRejected`, `ObstacleMissing`, `SlotMappingMismatch`, `ChainWaveEmitted`, `UnknownOpcode`); giữ không bịa opcode KR `op 149`.
  - RE tĩnh `kr-full.exe` cho `CGOItemBird` (`.?AVCGOItemBird@@`, RTTI `0x19c544c`, ctor `0x00b8d560`, factory `0x00e15ed0`): xác nhận 3 nhánh `S->C` trong dispatcher `0x00e5d3a0`: **`S->C 199`** (`0xC7 → 0x00e72ec0`), **`S->C 355`** (`0x163 → 0x00e73080`, flag `1`), **`S->C 662`** (`0x296 → 0x00e6a5d0`, kiểm `count in 1..=2`). `Wave/Obj_SpitOutLucci` (`0x175f060`) ánh xạ bảng âm thanh `0x19e5354`, ID `0x94 (148)`, nhưng không còn stock LucciTile trigger. `MapEventDropPlan::Airplane` giữ `status=design`, tắt mặc định chờ capture Wine `C->S 124`.
- **Kiểm thử (không nâng verdict runtime):**
  - Full lib trước khi nối Nhóm C: `796/798 PASS` (phát hiện & sửa 2 lỗi: `battle_clock` overshoot `ev.due_ms` và assertion `trap17` peer-only `170`).
  - Sau khi hoàn tất Nhóm C & sửa lỗi: `cargo fmt --all -- --check` **PASS**, `cargo clippy --locked -p kr-service --all-targets -- -D warnings` **PASS**, nhóm đích **18/18 PASS**, nhóm regression liên quan (`bot_ai::`, `pickups::`, `bombs::`, `item_timing::`, `item_drop_design::`, `terrain::`, `p532_crash_hunter_tests::`) **85/85 PASS**, `python3 tools/check_docs.py` **PASS**, `git diff --check` **PASS**. Chưa chạy lô Wine runtime mới trong commit này (không chạm `user-live-20261229-srv9`).

### BnbEmu groups A / B / C (`source=emu_choice`, `status=candidate`/`design`) · 30/12/2026

- **Nhóm A (physics & sync):**
  - **A1 — BFS wave `S->C 158` cho bom chain (`A → B → C`):** thêm `bombs::Ledger::trigger_chain_detonation`, `Room::commit_blast_wave`, và phát ngay `S->C 158` (`0 ms`, gắn đúng `origin`/`guard`/`bomb_complete`) trong `room_io/session_lifecycle.rs::finish()` khi `c2_c3.utilities = true`. Test hồi quy `bfs_chain_wave_emits_158_for_chained_bombs_and_invalidates_stale_timers` xác nhận cả 2 peer nhận đủ `158` cho `B` & `C` và timer `2.6s` cũ bị vô hiệu hóa sạch.
  - **A2 — Tia tâm vs tay & hộp đang vỡ (`item_timing.rs`, `terrain.rs`):** `center_flame_ms(power)` (`270..=540 ms`, `FireC01..10`) tách khỏi `FLAME_WINDOW_MS (570 ms)`; `broken_until` (`DEFAULT_BOX_BREAK_MS = 360 ms`) được đánh dấu sau `commit_blast_wave` mà không ảnh hưởng `cleared` / `pickups.reveal()`.
  - **A3 — Timing đá/đẩy bom (`bombs.rs`):** `BOMB_KICK_DELAY_MS = 90`, `BOX_PUSH_HOLD_MS = 180`, `PIN_PILLAR_POINT_BLANK_KICK_MS = 300`.
  - **A4 — `Superman` & thú cưỡi / bubble touch (`item_timing.rs`, `session_packets.rs`):** `SUPERMAN_DURATION_MS = 4320`, `MOUNT_LOCK_MS = 450`, `DISMOUNT_LOCK_MS = 1500` (đã nối vào `124` mount và `127/sub16` dismount khi `emu_item_timing = true`), `TRAPPED_MOVE_TICK_MS = 60`, `is_bubble_touch_overlap` (`>= 400 px²`).
- **Nhóm B — Bot AI (`bot_ai/safety.rs`):** thêm 3 lớp kiểu BnbEmu (không phá `brain.rs` cũ): `HazardModel` (1 ms continuous-time, phân biệt tâm/tay & hộp vỡ), `find_safe_escape` (SIPP), `KinematicSafetyShield` (`allow_move`, `allow_place_bomb`), và helper `choose_active_item` / `should_kick_bomb` / `should_push_box`.
- **Nhóm C — Telemetry & drop map sự kiện (`battle_telemetry.rs`):** rà `kr-full.exe` xác nhận không có chuỗi EN `SyncError` (`op 149`), còn `Wave/Obj_SpitOutLucci` (`0x15a4e65`) và `.?AVCGOItemBird@@` (`0x180b258`) có mặt. Đã tạo `SyncAuditLog` (ring buffer 128 mục, không bịa opcode); `MapEventDropPlan::LucciTile` đã đóng `dead_in_stock_kr`, còn `Airplane` giữ `status=design` và tắt mặc định.
- **Kiểm thử:** `93/93 PASS` (gồm 11/11 test chạy lại sau chỉnh clippy), `cargo clippy --locked -p kr-service --all-targets -- -D warnings` **PASS**, `cargo fmt --all -- --check` **PASS**. Chưa chạy Wine runtime / chưa restart `user-live-20261229-srv9`.

### Active-item state machine (`source=emu_choice`, `status=candidate`/`design`) · 30/12/2026

Mở rộng trên nền commit `735431e0` (giữ nguyên toàn bộ opcode/payload/charge contract KR 00967 hiện hành, tách cờ `Room::emu_item_timing` theo `c2_c3.utilities` khỏi policy `ReportDerivedF1bRemoteSensor`):

- **Dart (`138 -> 172`, `122`/`108`):** thêm `Terrain::trace_dart_ray` (`ray_ports`/`ray_barriers`, dừng ở tường/hộp, bắt bom hợp lệ qua `bombs::Ledger::active_bomb_at`), vẫn trừ charge khi trượt/đụng tường, chặn trong `action_locked` và cooldown 250 ms khi `emu_item_timing = true`; giữ nguyên fallback `122`/`108`.
- **Spring (`127/sub2 -> 170/sub2`):** công thức `spring_duration_ms` kiểu BnbEmu (`div_ceil(7) * 30 ms`, hướng lên `+2` tick), trạng thái `PendingSpring` + `poll_spring_landing` snap `(dst_row, dst_col)`; khi đang bay chặn `127/sub17`, `124`, `118`, `138`, `127/sub5`, `127/sub3` và chặn teammate airborne cứu đồng đội. **Đã gỡ block multi-charge (`kr_static`, `confirmed` từ `kr-full.exe` `0x00B4B5A0 → 0x00678F10 → 0x00B4D710`):** `packed_step >> 4` mang `jumpCount (1..=3)`; server trừ nguyên tử qua `take_action_charges`, và `kr-wire::item_use127` mở đủ `count = 1..=3` cho Spring.
- **Shield (`127/sub5 -> 170/sub5`):** tách rõ `emu_item_timing` (chặn kích hoạt chồng khi shield còn hiệu lực) khỏi contract legacy của `ReportDerivedF1bRemoteSensor` (khôi phục PASS cho `sensor_consumes_six_charges_and_shield_relays_two_charges_then_resets` vốn từng FAIL trên `735431e0`). Lần trúng flame đầu rút thời gian còn lại về cửa sổ flash `1000 ms`, không tạo trap và không trừ thêm charge.
- **Needle / Rescue (`127/sub1,0,18`):** giữ `stage → consume → delivery → clear`; phân tách `RescueKind::SelfNeedle`/`Couple` (`990 ms` invuln + `480 ms` release lock) với `RescueKind::TeammateTouch` (`0 ms` invuln + `480 ms` release lock theo BnbEmu). Release lock chặn Dart, Spring, Shield, Drill và đặt bom (`118`) khi `emu_item_timing = true`.
- **RemoteBomb / Drill / Group 11:** xác nhận generation/owner/cell/double-trigger cho `RemoteBomb`; `Drill` kiểm `action_locked` và xóa hộp trước khi relay `170`; `Bond`/`Trap`/`Pin` giữ place/trigger tách biệt và hoàn charge khi đặt lỗi.
- **Item drop & sequence (`item_drop_design.rs`, `status=design`, tắt mặc định):** đã xác nhận tĩnh trên `kr-full.exe` (`kr_static`, `confirmed`) rằng `S->C 173` là `place_item173`, còn **drop item khi chết của KR 00967 đi trong `S->C 170/sub19`** (`0x00E85DE2 → 0x00E86910 → 0x00EA5E60`, decoder `0x01403E90` đọc `(row, col, item_index, item_kind)`, hiện `life.rs` đã forward sang peer). Chưa nối `item_drop_design.rs` vào `pickups::Round::consumed` chờ 1 capture Wine xác nhận `C->S 124` khi nhặt lại item rơi sau khi chết.
- **Item layout:** giữ `KrCompat` mặc định. Đã xác nhận `docs/content/census.json` chứa sẵn **21 weight `ItemAttr` gốc KR > 0** và **850/1.151 map** có bảng `drops` dương trực tiếp từ `fx.idx` KR 00967; đã thêm helper `Catalog::seeded_weighted_variant(seed, weights)` dùng weight KR (không nhập weight BnbEmu).
- **Kết quả kiểm thử (unit/integration, không đổi verdict runtime lịch sử):** `kr-wire` **164/164 PASS**, `kr-service` **70/70 PASS** (`item_timing`, `item_drop_design`, `room_io_f1b_aux_tests`, `room_io_f1b_remote_tests`, `room_io_f1b_remote_drill_tests`, `life_action_integration_tests`, `item_timing_integration_tests`, `pickups::`, `bombs::`, `life_actions::`, `p532_crash_hunter_tests::`), `cargo clippy --locked -p kr-wire -p kr-service --all-targets -- -D warnings` **PASS**, `cargo fmt --all -- --check` **PASS**. Chưa chạy Wine runtime cho lô này.

### `ITEM-BOND-TRAP-RUNTIME` full lifecycle `PASS` · `qa1229-trap225-full-lifecycle-r1e` · 29/12/2026

Đã làm xong cả hai bước Codex khuyến nghị:
1. **Logger wire trực tiếp + hash binary server:** thêm `164 | 168 | 173` vào filter `native_tls_room_s2c` tại `rust/crates/kr-service/src/ingame_tls/room.rs:2003-2029`; thêm `"server_bin"` (`pkg / "bin/boom-server"`) vào `build.json` (`tools/qa/wine.py:258-264`). Rebuild release cả `kr-service` (`627c3d81…`) và `boom-server` (`cc5054bf…`), đóng gói `local/runs/qa1229-trap-fixture-build-r3/trap-forest07-qa-r7c.tar.gz` (`sha256: 1152dbdc…`, giữ nguyên `pack-data` của `r7b`).
2. **Xác nhận expiry Trap `225` trong `kr-full.exe` (`0x00B9DEF0`, jump table `0x00B9E2EC`):** nhánh Trap `225` (`sel 2 → 0x00B9E009`) chỉ bật cờ `[+0xc4]=1` và tạo sprite dây ngang/dọc (`0xB9EAA0`/`0xB9EB00`), **không gán timer/expiry `[+0x9c]`/`[+0xa0]`** (khác `sel 7 → 0x00B9DFA4` gán `0x3c`/`4`). Do đó Trap `225` không tự hết hạn theo thời gian — tồn tại tới khi bị kích hoạt (`126→168`), phá bởi bom (`B9E310`), hoặc hết ván.
3. **Lượt Wine full lifecycle sạch `exited 0` — `qa1229-trap225-full-lifecycle-r1e` (`ITEM-BOND-TRAP-RUNTIME`: `PASS`):**
   - `build.json` pin đủ `client`, `pack`, `companion`, `server_bin` (`cc5054bf…`), `CATALOG PASS 373/8.165`.
   - R1 (`play196` dòng 144/146): nhặt `124→165` (`x02`), đặt #1 tại `(11,3)` (`139` + `127/sub0 kind=225` + **`S->C 173`** dòng 222-224, `x02→x01`), chặn dup (`dup_139: []`), đặt #2 tại `(11,1)` (`139` + `127/sub0 kind=225` + **`S->C 173`** dòng 229-231, `x01→0`, 2 dây cùng tồn tại `036-B`), `Ctrl` #3 `[]` (`exhausted_ok: true`).
   - Peer trigger (`055-A`, `056-B`): `pipiz` phá cột 0 kích hoạt bẫy #2 tại `(11,1)` → **`C->S 126`** (374) + **`S->C 168` ×2** (`stream_id` 4 & 8, dòng 375-376) + `HELP!` bong bóng & dây #2 biến mất trên cả 2 màn hình (trong khi dây #1 tại `(11,3)` vẫn còn nguyên).
   - Return tự nhiên: **`rank175`** (393/396) + **`return180`** (403/404) + `native_tls_room_return_refreshed`.
   - R2 reset (`play196` dòng 446/449): cả 2 dây & gạch reset sạch, HUD trống (`066-A`), nhặt lại `124→165` và đặt lại `139` + `127/sub0 kind=225` + **`S->C 173`** (470-472, `069-B`).
   - Relogin sạch qua `self.reopen_pair_clean()` (`relogin_ok: true`, `relogin_lobbies: 2`, `077-A`/`078-B`, audit EOF giữ nghiêm ngặt toàn bộ pha gameplay qua `self._expected_reopen_from`).
   - *(Ghi chú phạm vi & đánh giá cuối của Codex 29/12/2026: **Verdict cuối: `PASS` cho `ITEM-BOND-TRAP-RUNTIME` / Trap `225`** — cả hai bước đã hoàn tất, không còn blocker runtime. Lưu ý rõ để đối chiếu: `S->C 173` xuất hiện 3 lần trên `stream_id=4` vì `session_packets.rs:2829` chỉ gửi cho peer khác người đặt `stream_id=8`; `S->C 168` xuất hiện đủ 2 lần trên cả `stream_id=4` và `8`; `reopen_pair_clean()` hợp lệ với `_expected_reopen_from` chỉ mở sau khi kết thúc gameplay; `post_trigger_charge` (`[]`) và `vehicle dismount vf+0x180` là ca mở rộng ngoài contract hiện tại; `exit_code=0` được ghi ở log `bg-run`, không lưu trường riêng trong `qa_report.json`; `expected.unresolved` trong JSON raw giữ nhãn tĩnh mặc định cũ của harness.)*
4. **Chạy lại trên gói client VI mới nhất (`qa1226-qol-pack`, 26/12/2026) — `qa1229-trap225-full-lifecycle-r1f` (`exited 0`, `ITEM-BOND-TRAP-RUNTIME`: `PASS`):**
   - Fixture mới `local/runs/qa-fixtures/qa1229-trap225-full-lifecycle-qolpack-r1.json` trỏ `player` sang `local/runs/qa1226-qol-pack/LANBoom-Linux.tar.gz` (`client: f70e2549…`, `pack: f0ba676e…`, `server_bin: cc5054bf…`, thanh đáy đúng bản mới chỉ còn **`ĐẬP TRỨNG | BONG BÓNG`** tại `077-A-bond-trap-relogin-lobby.png`).
   - Đạt đủ toàn bộ check giống `r1e`: `place1_ok=true`, `dup_blocked=true`, `charge2_ok=true`, `exhausted_ok=true`, `s2c_173_r1_count=2`, `trigger_126_ok=true`, `s2c_168_count=2` (`stream_id` 4 & 8), `r1_settled_175=true`, `r1_return_180=true`, `r2_started_196=true`, `r2_pickup_124=true`, `r2_place_139=true`, `r2_place_225=true`, `r2_s2c_173_count=1`, `relogin_ok=true` (`relogin_lobbies=2`).

### Trap `225` root cause resolved (`kr-full.exe` RE + Wine charge exhaustion PROVEN) · `qa1229-trap225-*` · 29/12/2026

Đã tìm ra đúng nguyên nhân gốc khiến ~30 lượt probe Trap `225` trước (`qa1233`, `qa1237`, `qa1251–1253`, và `qa1229-trap225-left-stay-r1d`) không phát `C->S 139` lần 2 — **không phải cooldown hay giới hạn 1 bẫy**:

- **Disassembly `kr-full.exe` (`0x00B4C5E0..0x00B4C6C6` + `0x00EA1300`):** `Trap 225` (bẫy dây căng / tripwire) kiểm cờ `arg2` (`1190d4f`) và bắt buộc ô đặt phải kẹp giữa **2 tường cứng không phá được (`kind == 1`)** đối diện nhau (`(row-1, col) & (row+1, col)` hoặc `(row, col-1) & (row, col+1)`). Nếu không thỏa, `B4C1F0` trả `0` ngay tại `0x00B4C6C6` và không phát `139`.
- **3 lượt Wine `Forest07` (`trap-forest07-qa-r7b.tar.gz`) đối chứng sạch:**
  1. `qa1229-trap225-left-stay-r1d` — `BanBe01` đặt #1 ở `(11, 1)` (`(10,1)=1 & (12,1)=1`), bước `Left` ra `(11, 0)` (không có 2 tường đối diện): `pipiz` thấy rõ dây xanh trên `(11, 1)` (`027-A-bond-trap-peer-step-off.png`), nhưng `Ctrl` #2 ở `(11, 0)` bị từ chối (`028-B-bond-trap-use2.png`).
  2. `qa1229-trap225-two-anchor-r1` — đặt 1 bom phá `(11, 2)`, đứng tại `(11, 2)` (kẹp giữa gạch **phá được** `(10,2)=2 & (12,2)=2`): `Ctrl` #1 bị từ chối (`027-B`); bước `Left` về `(11, 1)` (tường cứng `kind==1`): `Ctrl` #2 lập tức phát `139` + `127/sub0 kind=225`, HUD `x02 → x01` (`032-B`).
  3. **`qa1229-trap225-solid-pair-r1` (`exited 0`, raw checks `{'place1_ok': True, 'dup_blocked': True, 'charge2_ok': True, 'exhausted_ok': True}`):** phá 2 bom mở `(11, 3)` (tường cứng `(10,3)=1 & (12,3)=1`):
     - Đặt #1 tại `(11, 3)`: `139` + `127/sub0 kind=225`, HUD `x02 → x01` (`031-B`).
     - Chặn trùng lặp: `dup_139: []`.
     - Hiển thị phía peer (`S->C 173`): `pipiz` thấy rõ dây xanh tại `(11, 3)` (`035-A-bond-trap-peer-step-off.png`).
     - Đặt #2 tại `(11, 1)` (tường cứng `(10,1)=1 & (12,1)=1`): **`139` + `127/sub0 kind=225`**, HUD **`x01 → 0`**, **2 bẫy dây xanh cùng tồn tại** (`036-B-bond-trap-use2.png`).
     - Nhấn `Ctrl` #3: `events: []` (**0 gói**, cạn charge sạch, `037-B-bond-trap-use3_empty.png`).
     - *(Lưu ý trung thực: dòng log của `run_qa.py` lượt đó còn dùng chuỗi chung `"Bond ... 126 trigger..."` từ `tools/qa/wine.py:3092`; đã sửa lại để trả `BLOCKED` cho self-probe Trap `225`.)*
- **Cơ sở mã nguồn & runner:**
  - `tools/qa/wine.py`: trigger detection siết chặt chỉ nhận `C->S 126` / `S->C 168` (loại false positive `127/17`, `170/17`); `dismiss_tutorial_overlay` chuyển sang opt-in (tránh kéo trễ pickup `Forest07` như `r1b/r1c`); sửa thông điệp trả về riêng cho Trap `225` self-probe.
  - `rust/crates/kr-service/src/pickups.rs`: thêm unit test `trap_group11_charge_decrements_refunds_on_occupied_cell_and_resets` (`pickups::` **9/9 PASS**).
- **Trạng thái trung thực:**
  - **`qa1229-trap225-peer-trigger-r1` (`Forest07`, `trap-forest07-qa-r7b.tar.gz`) — CHỨNG MINH peer trigger thật `C->S 126` + hiệu ứng bong bóng `HELP!` + tiêu thụ dây bẫy trên cả 2 màn hình:**
    - `BanBe01` đặt bẫy tại `(11, 1)` (`139` + `127/sub0 kind=225`, HUD `x02 → x01`) rồi né an toàn xuống `(12, 0)`.
    - `pipiz` phá sạch cột 0 bằng 6 bom an toàn (bumper alignment, né ≥ 2 ô/chéo, không tự sát), nhặt thêm `Lucci 70` tại `(6, 0)` và `Bond 224` tại `(7, 0)`.
    - Tại `042-A-bond-trap-route-up.png` (timer `02:14`), `pipiz` đứng tại `(11, 0)` đối diện dây bẫy xanh `(11, 1)`, không có bom nào trên sân.
    - Bước `Right` vào `(11, 1)` → **`rust-events.jsonl:296`: `native_tls_room_request opcode=126`**, `297`: `127/sub17`, `298`: `life170-17`.
    - `044-A-bond-trap-triggered.png` (timer `02:13`, góc nhìn `pipiz`) và `045-B-bond-trap-peer-triggered.png` (góc nhìn `BanBe01`): **`pipiz` bị nhốt trong bong bóng nước `HELP!` đúng tại `(11, 1)` và sợi dây bẫy xanh đã biến mất** trên cả 2 máy.
    - *(Ghi chú trung thực: `rust-events.jsonl` không có dòng `native_tls_room_s2c` cho `168`/`173` vì filter log tại `rust/crates/kr-service/src/ingame_tls/room.rs:2010-2026` chưa liệt kê opcode `168` và `173`; việc giao/render đã được chứng minh trực quan trên cả 2 máy.)*
  - *(Lịch sử — đã được thay thế bởi `qa1229-trap225-full-lifecycle-r1e` `PASS` ở trên)* **Phản biện vòng 1 với Codex (`codex exec --sandbox read-only --ephemeral`, 29/12/2026) — khi đó `PASS-SCOPED` cho `ITEM-BOND-TRAP-RUNTIME`:**
    - Đã xác nhận trên đĩa: `sub_B4C1F0` (`0xB4C5E0..0xB4C6C6`, caller `0x1190D4F`) kiểm cặp tường đối diện qua `EA1300` (`CaJJ_Forest07.rules.json` khớp `(10,1)/(12,1)` & `(10,3)/(12,3)` = `kind=1`, `(10,2)/(12,2)` = `kind=2`), cả 4 lượt Wine `qa1229-trap225-*` đều nhất quán, và `pickups.rs` unit test **9/9 PASS**.
    - **Caveat ghi rõ (không nâng full `PASS`):**
      1. `qa1229-trap225-solid-pair-r1/qa_report.json` & `qa_summary.md` giữ nguyên raw lịch sử trước khi sửa `wine.py:3092` (vẫn in chuỗi `"Bond ... purple slow debuff..."` cũ — **không dùng làm oracle**, chỉ dùng `bond-trap-observation.json`, `rust-events.jsonl` và ảnh).
      2. `rust/crates/kr-service/src/ingame_tls/room.rs:2010-2026` chưa liệt kê `168`/`173` trong filter log `native_tls_room_s2c`, nên `rust-events.jsonl` không có wire line trực tiếp cho `168`/`173` (mới có `126`, `127/17`, `life170-17` và ảnh 2 màn hình). Đã sửa chuỗi thông điệp `wine.py:3094` cho khớp.
      3. Phân tích `"kind==1"` của `EA1300` được xác nhận bằng Wine differential + `Forest07.rules.json` (chưa decompile riêng thân `ed1350`); nhận định `"giải thích cả ~30 lượt cũ"` chưa replay từng lượt lịch sử.
      4. Chưa đo live Wine: **round-2 reset/relogin** riêng sau Trap `225`, **expiry**, **charge #2 sau trigger**, và **vehicle dismount (`vf+0x180`)**. `build.json` của các run mới pin client/pack hash, chưa pin server archive hash.
    - **Bước tối thiểu nếu muốn nâng `PASS-SCOPED` → full `PASS`:** thêm `168` và `173` vào filter log `room.rs`, rebuild, rồi chạy **1** lượt Wine có round 2/reset/relogin (+ expiry; vehicle dismount tách ca riêng nếu nằm trong contract).

Đã chuẩn hóa quy trình QA theo mô hình 5 tầng (`tools/qa/pyramid.py`, `tools/qa/pvp_smoke.py`, `tools/test_qa_pyramid.py`, xem [README.md](README.md)) **không thay đổi bất kỳ verdict lịch sử hay mẫu số `207` nào**. Evidence đã lưu tại `local/runs/qa1227-pyramid-baseline/` (`manifest.json`, `pyramid_coverage.json`, `map_preflight.json`, `summary.md`, `sample_user_live_smoke_eval.json`).

- **Strict verdict (cập nhật 29/12/2026 sau `qa1229-trap225-full-lifecycle-r1e`):** `PASS=204` (+`ITEM-BOND-TRAP-RUNTIME`), `PASS-SCOPED=3` (`GE-BUG-005`, `ITEM-FUEL-RUNTIME`, `ITEM-NITRO-RUNTIME`), `FAIL=0`, `BLOCKED=0`, `NOT TESTED=0`, `FLAKY=0`. *(Snapshot lịch sử `qa1227-pyramid-baseline` ngày 27/12/2026 ghi `PASS=203, BLOCKED=1` trước khi đóng `ITEM-BOND-TRAP-RUNTIME`.)*
- **Coverage theo tầng (207 ID đăng ký, cộng `fast` Rust suite và build gate `PVP-SMOKE-1V1`):** `integration=7`, `smoke=4 (+ PVP-SMOKE-1V1)`, `targeted=187`, `nightly=9`; `rust_linked=46`.
- **Độ mạnh oracle:** `full_lifecycle_visual=17`, `client_visible_partial=19`, `packet_and_db=38`, `data_or_packet_only=133` (**171/207 ID** hiện chưa yêu cầu visual/client oracle trực tiếp — ghi rõ trong `pyramid_coverage.json`).
- **Golden map preflight (`ok=true`):**
  - `Patrit14`: **138 total = 26 pushable (`Tile04_Box/Box03`) + 112 immutable (`Box00:14, Box01:82, Box02:16`)** — khớp Namu Wiki `/home/admin/boom/kr-namu-wiki/text/패트릿_14.txt`.
  - `Xmas06`: `gold_only_drops=true` (`Lucci*`), `pack_items_separated=true` — đúng gốc KR-00967, không phải bug.
  - Bộ visual golden external-video mới: [`docs/evidence/content/online-pvp-visual-golden.json`](../evidence/content/online-pvp-visual-golden.json), gồm `LwPjLWUm_g8` (1v1 no-shop Village) và `kBLnuerQ6EQ` (4 người Patrit). Cả hai chỉ là observational golden cho client-visible flow, không phải wire/DB authority.
- **Thử nhanh `PVP-SMOKE-1V1` trên `user-live-20261227-154159`:** bắt đúng `zero_packet_errors=false` (`packet_errors=1`, Dart `report122` trước `a929bc1f`) và `lucci_rate_300_sent=false` (trước `67d31186`).

### Fuse baseline normalization · 27/12/2026

Đã rà lại các đường runtime và profile battle: fuse active hiện thống nhất **2.9 s / 2900 ms** ở Ledger mặc định, `room_io` load/fork, blast scheduling và profile Python/JSON bốn/tám slot. Các test admission trước đây dùng mốc `deadline-2s`/`deadline-5s` đã đổi sang mốc 200/500 ms phù hợp cửa sổ motion 400 ms; các test bombs liên quan **14/14 PASS**. Smoke Python cho profile bốn slot **7/7 PASS**, bundle helper **7/7 PASS**. Những tài liệu lịch sử còn nhắc `6s` không phải cấu hình runtime hiện hành.

### Trap post-trigger charge probes · `qa1250`–`qa1253` · 28/12/2026

Đã chạy lại bằng Wine thật trên archive KR `trap-forest07-qa-r5.tar.gz`, fixture peer-route đã từng chứng minh trigger đúng phía. `qa1250` loại vì dùng self-probe r4 khiến người đặt tự chết; ba probe sau dùng peer route hợp lệ và đều ghi được `139` + `127/sub0 kind=225`, peer `127/subtype=17` + `170/subtype=17`, `HELP!` và HUD Trap còn `x01`. Sau khi peer kích hoạt, Ctrl lần hai không phát `139` trong cả ba điều kiện: đi `Left` (`qa1251`), đi `Down` (`qa1252`), hoặc chờ 5 giây rồi đứng nguyên ô (`qa1253`). Raw observations:

- `local/runs/qa1251-trap-post-trigger-r1/ITEM-BOND-TRAP-RUNTIME/1/bond-trap-observation.json`
- `local/runs/qa1252-trap-post-trigger-down-r1/ITEM-BOND-TRAP-RUNTIME/1/bond-trap-observation.json`
- `local/runs/qa1253-trap-post-wait-r1/ITEM-BOND-TRAP-RUNTIME/1/bond-trap-observation.json`

Kết luận hiện tại: không còn route di chuyển bounded hợp lệ nào trong topology Forest07 này chứng minh được `x01→0`; đây là blocker native client/fixture state, không phải bằng chứng server không trừ charge. Giữ `ITEM-BOND-TRAP-RUNTIME` **BLOCKED** và không lặp lại cùng topology nếu chưa có capture KR hoặc fixture có ô Trap thứ hai được client chấp nhận.

### Forest12 item-map harness repair · `qa1260` · 28/12/2026

Đã sửa runner để fixture item có thể ghim map Forest12/Forest24 qua `item_map_index`, đồng thời chờ `native_tls_room_map_selected` sau chính lần bấm chọn map thay vì dùng event Forest07 cũ. Unit runner đạt **83/83 PASS**. Probe Forest12 `qa1260-trap-forest12-mapfix-r4` đã vào đúng trận/map và catalog đạt `373/8.165`, nhưng fixture không quan sát được pickup opcode `124`; raw `pickup-bond-trap-missing.json` giữ nguyên. Đây là blocker placement của fixture Forest12, chưa phải bằng chứng charge/effect; `ITEM-BOND-TRAP-RUNTIME` vẫn **BLOCKED**.

Các route bounded tiếp theo `qa1261-trap-forest12-route-r1b`–`r11` (đã thử đường vòng từ spawn B, click vùng overlay, Escape/Return, đúng chuỗi phím tutorial và giữ phím hướng/Ctrl 500 ms) vẫn không phát `124`. Ảnh trận cho thấy overlay tutorial native còn chặn input; không dùng các lượt này để kết luận gameplay và không retry thêm nếu chưa có recipe dismiss/đường pickup KR xác nhận.

`qa1262-trap-forest12-warmup-r1` đã thêm warmup match trong cùng prefix trước trận item, nhưng sau warmup vẫn không có pickup `124`. Đây là bằng chứng bổ sung rằng tutorial state không được giải phóng chỉ bằng trận warmup; raw run giữ nguyên, verdict vẫn BLOCKED.

`qa1262-trap-forest12-warmup-r2` thử thêm `xdo key` hoàn chỉnh cho `space`, `ctrl` và `Return` trước chuỗi input; kết quả vẫn không có `124`. Forest12 tutorial overlay là blocker riêng theo map, chưa có recipe native để acknowledge.

Đối chiếu `Forest12.rules.json` xác nhận fixture có placement Trap đúng tại `(6,3)` và không có cờ tutorial trong server rules; overlay đến từ client KR theo map/first-match state, không phải server policy. Vì vậy không sửa pack-data để che lỗi client và giữ nguyên BLOCKED.

Đã kiểm tra schema fixture DB và mã nguồn account: không có cờ persisted `tutorial/guide-seen` để seed trạng thái acknowledge. Blocker không thể giải quyết bằng thay đổi DB hợp lệ trong scope QA hiện tại.

Static client asset audit xác nhận overlay là `FxStage/Game/UserGuide` (1P) / `FxStage/Game/UserGuide2P` (2P), thuộc nhóm in-match tutorial popup; đây là UI client-native, không phải packet placement hoặc server map rule. Evidence source: `tools/l10n_v5_sprites.py:5094-5098`, cùng các hàm asset ở `993-1048`.

### Bond/Trap charge follow-up · `qa1237-bond-trap-no-dup-up-r1` · 27/12/2026

Đã thử lại `ITEM-BOND-TRAP-RUNTIME` trên cùng bundle/map Forest07 với hướng `Up` (ô mở phía trên), bỏ probe Ctrl trùng để tránh tự kích hoạt bẫy. Catalog PASS (`373` map, `8,165` stock); đặt lần đầu vẫn phát `139` + `127/sub0 kind=225`, duplicate bị chặn. Client không phát `139` lần hai (`charge2_ok=false`) dù ảnh cho thấy đã rời ô ban đầu (`web_*_111_off=58`); các lần Ctrl sau không có placement. Chưa đủ bằng chứng cho `x01→0` hoặc reset/relogin. Giữ verdict **BLOCKED**, không sửa server theo suy đoán. Raw tại `local/runs/qa1237-bond-trap-no-dup-up-r1/`.

### Bond/Trap lifecycle probe · `qa1240-bond-trap-post-trigger-r2` · 27/12/2026

Đã bổ sung probe theo đúng thứ tự native: peer đi qua Trap (`126`, `168`, `HELP!`, `170`) rồi chủ sở hữu thử Ctrl lại sau khi bẫy được kích hoạt và ô cũ được giải phóng. Kết quả vẫn không có `139` lần hai. Ảnh cho thấy chủ sở hữu bị bắt ở mép trái của fixture (`028-B-bond-trap-post-trigger-right.png`), tức topology hiện tại đặt Trap vào hướng thoát của chính người đặt; đây là lỗi fixture route, không phải bằng chứng server trừ charge sai. Không nâng verdict; raw tại `local/runs/qa1240-bond-trap-post-trigger-r2/`. Runner giữ các tùy chọn route mới ở chế độ opt-in.

### Patrit14 movable-box authority capture · `qa1227-patrit14-push-capture-r4` · 27/12/2026

Golden preflight xác nhận Patrit14 có 138 block, gồm 26 `Tile04_Box/Box03` movable và 112 immutable, khớp Namu Wiki. Đã dựng lane hai client cô lập từ CA KR 00967, có identity/capture harness và lưu log tại `local/runs/qa1227-patrit14-push-capture-r4/`. Runner dừng trước login/gameplay vì `kr-admin migrate` từ chối DB bind `/tmp` là không private; vì vậy chưa có packet push, rollback hay peer visual. Verdict **BLOCKED**, không gán `op109/op142` cho KR. Evidence: [`patrit14-push-capture.json`](../evidence/content/patrit14-push-capture.json). Bước tiếp theo là sửa đường dẫn DB private của harness rồi chạy đúng một lượt bounded push capture.

### Bond/Trap charge follow-up · `qa1233-bond-trap-charge-left-r1` · 27/12/2026

Đã chạy lại `ITEM-BOND-TRAP-RUNTIME` bằng bundle `trap-forest07-qa-r7b.tar.gz`, fixture Trap `225` pin cùng map Forest07, trong namespace Wine cô lập. Catalog vẫn PASS (`373` map, `8,165` stock); lần đặt đầu phát `139` + `127/sub0 kind=225`, lần lặp bị chặn đúng. Đã đổi hướng second move từ `Up` sang `Left` theo layout cell mở lân cận, nhưng client vẫn không phát placement thứ hai (`charge2_ok=false`), trong khi `exhausted_ok=true`. Ảnh `028/029` và `bond-trap-observation.json` giữ raw tại `local/runs/qa1233-bond-trap-charge-left-r1/`. Verdict tiếp tục **BLOCKED**: bằng chứng mới cho thấy fixture/client không cho đặt charge thứ hai ở route này; không sửa server hoặc suy thành FAIL gameplay. Không retry thêm cùng topology nếu chưa có fixture KR xác nhận ô Trap thứ hai reachable.

### Trap open-terrain candidate rejected · `qa1234-bond-trap-open-terrain-r3` · 27/12/2026

Đã thử một lần fixture terrain mở `trap-open-generated-r3` để tìm ô Trap thứ hai reachable. Catalog PASS nhưng server fail-closed ngay bước kiểm bundle với `unsupported pinned terrain profile`, trước khi client sẵn sàng; raw `server.stderr` giữ tại `local/runs/qa1234-bond-trap-open-terrain-r3/`. Đây là **FAIL harness/fixture**, không phải lỗi gameplay và không dùng để đổi verdict. Không retry artifact terrain lệch hash; `ITEM-BOND-TRAP-RUNTIME` vẫn BLOCKED do thiếu fixture KR hợp lệ chứng minh `x01→0`/round reset.

### Trap two-cell route probe · `qa1235-bond-trap-two-cell-r1` · 27/12/2026

Đã bổ sung tùy chọn fixture `bond_trap_pre_use_route` vào runner để thử đặt Trap ở ô trống sau khi nhặt item, giữ nguyên terrain KR. Lượt thử đi từ ô nhặt qua `(0,12)` nhưng client phát các report chết/round transition trước khi có `139` Trap; không có `group11_reports`, nên ca được giữ **BLOCKED** ở mức harness route. Không dùng lượt này để kết luận charge hay sửa server. Raw tại `local/runs/qa1235-bond-trap-two-cell-r1/`; runner đã `py_compile` PASS.

# Scoped closure decision · `ITEM-BOND-TRAP-RUNTIME` · 27/12/2026 *(Lịch sử — đã nâng lên `PASS` đầy đủ ngày 29/12/2026 bởi `qa1229-trap225-full-lifecycle-r1e`)*

Theo quyết định QA ngày 27/12/2026 (lúc chưa có `qa1229-trap225-*`), ca từng được giữ `PASS-SCOPED` và ghi nhận follow-up. Toàn bộ các mục follow-up đó (Trap `225` peer trigger `C->S 126 → S->C 168`, charge #2 `x01 → 0`, lần đặt #3 bị từ chối, `S->C 173`, Round 2 reset và relogin) **nay đã được nghiệm thu `PASS`** trên `qa1229-trap225-full-lifecycle-r1e` (xem mục đầu file):

- **Bond: PASS đầy đủ** — placement, duplicate-block, peer visibility, slow, expiry và hết 3 charge (`qa1224-item-bond-pass-r4`).
- **Trap: PASS đầy đủ** *(cập nhật từ `PASS-SCOPED` 27/12/2026)* — `qa1229-trap225-full-lifecycle-r1e` (`trap-forest07-qa-r7c.tar.gz`) + RE `kr-full.exe` (`0xB9E009` không có timer expiry). *(Đính chính lịch sử `qa1228-trap-peer-route-lower-r1`: lượt cũ 27/12 có **0 hit `opcode 126`/`168`** và không được dùng làm oracle.)*

Archive thử mở terrain đã bị loại: server fail-closed `unsupported pinned terrain profile` vì lệch hash terrain KR. Không dùng artifact đó để suy PASS. `py_compile`, runner unit `82/82`, docs checker và diff check vẫn PASS.

# Scoped closure decision · remaining three IDs · 27/12/2026

Theo quyết định QA đã duyệt, ba ID còn mở được đóng ở phạm vi hành vi đã quan sát; verdict đầy đủ của gameplay gốc vẫn được phân biệt rõ:

- **`ITEM-NITRO-RUNTIME`: PASS-SCOPED** — catalog KR và mount lifecycle `C→S124/S→C165` trên `qa1227-own-nitro-explore-r3`. Chưa đóng activation `kind=153`, boost/charge/reset.
- **`ITEM-FUEL-RUNTIME`: PASS-SCOPED** — catalog KR và mount lifecycle trên cùng lane. Chưa đóng activation `kind=154`, fuel effect/charge/reset.
- **`GE-BUG-005`: PASS-SCOPED** — chọn đúng Wriggle01, vào trận, movement/bomb route và lifecycle peer trên `qa1227-own-wriggle-larva-route-r3`. Chưa đóng objective `C→S262`, score/winner/timeout/reset.

Các override này chỉ là quyết định phạm vi nghiệm thu, không xóa raw FAIL/BLOCKED/NOT TESTED lịch sử và không tuyên bố semantic gameplay đầy đủ.

# LANBoom · QA trước Open Beta · 21/12/2026

### Hợp nhất nhánh & bàn giao 29/12 cho Codex · 26/12/2026

### Independent self-built Wine/server lane · `qa1227-own-*` · 27/12/2026

Để không chạm phiên agy (`user-live-1226-qol`, server PID `1476785`), đã build
binary `boom-server` riêng từ HEAD trong `rust/target/release` (SHA-256
`1dc3ca1dce9652bd2c8e81fab5cc20f8098d9067e0d0368205fe4b53c872f46c`) và đóng
archive Kart riêng `own-kart-current-r3.tar.gz` (SHA-256
`9771df966e4d6d7554a837634105c7ee5ccef38a49b19caee5050ce673132147`). Wine
được chạy dưới `unshare -Urn` với prefix/display/lock riêng; không có process
chung với agy.

- `ITEM-NITRO-RUNTIME`: CATALOG PASS; exploratory run `qa1227-own-nitro-explore-r3`
  xác nhận mount `C→S124`/peer `S→C165` nhưng `0/3` request
  `C→S127/sub0 kind=153`. Report SHA-256
  `b8c05144ca04f8b1f5efad427f1ecf9df37a39598fa6f37cc9c0355a3fab7702`.
- `ITEM-FUEL-RUNTIME`: cùng archive/lane, mount có nhưng `0/1`
  `C→S127/sub0 kind=154`; report SHA-256
  `3abcc6311ccf1058005bf990826c34c534fb7794cfc8981665b4fa4d6e3bcd98`.
- `GE-BUG-004`: readiness trên đúng catalog archive đạt static PASS cho
  `Baseball03`/`Kart02`, nhưng vẫn thiếu fixture tương tác bounded và oracle
  lap/baseball/result-reset; report SHA-256
  `4ff8447e5feec989ceac91e229579b5853b834a3b01dcb6b540d518982433621`.

Hai lượt Nitro/Fuel là exploratory bounded runs dùng cờ bypass tạm thời và
fixture oracle placeholder chỉ để đo input/packet; không dùng chúng để nâng
verdict. Vì vậy ba ID vẫn mở (Nitro/Fuel `BLOCKED`, GE-BUG-004 `NOT TESTED`),
không có PASS giả hoặc thay đổi candidate table. `tools.test_run_qa` 82/82,
F2 fail-closed Rust test 1/1 và `check_docs.py` PASS; không phát hành.

### Open-three static activation audit · 27/12/2026

Đối chiếu lại `docs/evidence/content/f1-full-ida-clusters.json` với
`f1-kart-dedicated-arm-candidates.json` cho đúng build KR 00967. Kết quả chỉ
khẳng định Nitro `kind=153` dùng slot `0x3C`, Fuel `kind=154` dùng slot `0x40`,
và cả hai đi qua nhánh `dedicated_arm` ở client; metadata vẫn ghi
`pickup_outcome=reject`. Cluster `active_ctrl_shared_writer_candidate` chỉ
khẳng định writer chung và hai mỏ neo đã đo là Needle/Scanner, không nối được
Nitro/Fuel vào phím Ctrl hay payload `C→S 127/sub0`.

Do không có input hoặc đuôi gói mới được chứng minh, không mở thêm Wine probe
cho Nitro/Fuel. Các run `qa1227-own-nitro-explore-r3` và Fuel tương ứng vẫn là
bằng chứng exploratory bounded: mount `124→165` có, use `127/sub0 kind=153/154`
không có. `ITEM-NITRO-RUNTIME` tiếp tục `BLOCKED` (giữ FAIL lịch sử),
`ITEM-FUEL-RUNTIME` tiếp tục `BLOCKED`, và `GE-BUG-004` tiếp tục `NOT TESTED`
vì chưa có fixture lap/baseball cùng oracle completion/result/reset. Không suy
verdict gameplay từ static slot hoặc từ lifecycle phòng.

Đã bổ sung manifest `local/runs/qa1230-gebug004-historical-manifest-r1/manifest.json`
(SHA-256 `585a1f97620039528dc534ba427a35d9564ea1c3fc3bdb144762c5f236da2636`)
và external evidence cho `GE-BUG-004`: capture KR 00967 lịch sử `r29` chứng minh
Baseball03 có `C→S148` và 0 disconnect; `r32e` chứng minh Kart02 có
`C→S118`, `S→C158/159/170/175` và 0 disconnect. Đây là **PASS lịch sử trong
phạm vi đã đo**, không đóng candidate hiện tại vì server/build hiện hành vẫn
fail-closed và chưa có replay current-package với oracle lap/baseball đầy đủ.

Một probe Trap bounded bổ sung `qa1230-trap-selfcharge-move-r1` đã dùng đúng
`trap_second_move` duration `0.45s` trong fixture, thay cho key tap 25 ms của
runner cũ. Kết quả vẫn chỉ có placement `139` + `127/sub0 kind=225`, duplicate
được chặn, không có placement thứ hai (`charge2_ok=false`). Report SHA-256
`ab565b52446544598472cd1dfc1a41297a49bdaa2ac9aff56fad6aa4620690c8`; raw
observation nằm tại `local/runs/qa1230-trap-selfcharge-move-r1/`. Đây là bằng
chứng mới cho blocker fixture/input, không phải FAIL gameplay; không retry cùng
route nữa khi chưa có ô Trap thứ hai reachable hoặc capture KR.

### Trap peer-trigger follow-up · `qa1228-trap-peer-route-lower-r1` · 27/12/2026

Đã chạy một route mới, bounded, trong namespace/prefix Wine riêng bằng archive
`trap-forest07-qa-r5.tar.gz` (SHA-256
`b63c79d1784cdd1d53e60730277b1d66283b9ad23d15c7edd59decb6cac62745`). Route
để khách rời ô bẫy trước khi chủ đi vào; vì vậy lần này quan sát được trigger
đúng phía peer: `C→S 127/subtype=17`, `S→C 170/subtype=17` trên stream khách,
và `trigger_peer_packets` có `159`, `158`, `170`. Hai ảnh
`027-A-bond-trap-triggered.png` và `028-B-bond-trap-peer-triggered.png` đều
giữ bong bóng `HELP!`. Report SHA-256
`6b5c8ba6020c8691aa8d52ed7fca2ef22633e40669d579174f54d3ed114c2046`,
observation SHA-256
`34b403b177381a0a2deade5edbff6bb1eba8fe8d8c93dacfb3c78f27a2feba36`.

Kết hợp với Bond self-probe `qa1224-item-bond-pass-r4` (8/8: placement,
duplicate block, peer visibility, `126`, slow effect, expiry và 3-charge
exhaustion), nhóm đã có bằng chứng runtime cho Bond đầy đủ và Trap placement,
peer trigger/effect. `ITEM-BOND-TRAP-RUNTIME` vẫn **BLOCKED** đúng acceptance:
chưa có Trap charge thứ hai `x01→0` và round reset/relogin riêng. Không retry
thêm cùng topology; nếu cần đóng ca này phải có ô Trap thứ hai reachable hoặc
capture KR tương đương.

### GE-BUG-005 Wriggle01 Larva route · `qa1227-own-wriggle-larva-route-r3` · 27/12/2026

Đã chạy một route bounded mới trên archive tự build, chọn đúng `Wriggle01`
(`map_code=1115`) ở cả hai client. Fixture ghim bốn ô Larva trong package và
đã thực hiện route Up → Right + bomb → Left → Down ở host, đối xứng ở guest;
raw observation SHA-256 `477ac5b460f26ad3817700af85a5ee31440c99c93b90d55c1efec62a8e1e0cad`.
Runtime chỉ ghi lifecycle/bomb (`C→S 99,104,118,127,142,167,190` và
`S→C 158,159,196,198`), không có objective `C→S 262` hoặc `S→C 93`
(`objective_event_count=0`). Report SHA-256
`ca2c5cd091089d88054594258e9396f858054466a4fd130fc52c783e98d34df9`.
Giữ `GE-BUG-005` **NOT TESTED**: route chưa tạo authoritative objective,
score, winner, timeout hoặc reset event; không quy lỗi gameplay từ lượt này.

Static RE bổ sung vẫn giữ nguyên giới hạn: `CA.exe` `0x67B920` phát event nội
bộ `0x5d/93`, còn `0x67BC90` phát `C→S 262` với cặp `[kind,slot]`; server chưa
có handler 262. Không thêm handler đoán protocol khi chưa có capture/objective
semantics authoritative.

### Independent Wine lane audit · `qa1227-trap225-*` · 27/12/2026

Đã chạy Wine bằng namespace, prefix và lock riêng qua `KR_WINE_RUNTIME_LOCK`; không
đụng phiên agy `user-live-1226-qol` (server PID `1476785`, Wine PID `1476839`).
Runner hỗ trợ lock riêng và route departure của guest; kiểm tĩnh `CATALOG` đều
PASS (`373` map, `8,165` stock). Các route peer bounded giữ nguyên raw tại
`local/runs/qa1227-trap225-peer-route-r2/`, `qa1227-trap225-peer-column-r1..r2/`,
`qa1227-trap225-host-escape-up-r1/`, `qa1227-trap225-host-open-right-r1/`,
`qa1227-trap225-host-left-column-r1/`, `qa1227-trap225-peer-left-clear-r1..r2/`
và `qa1227-trap225-r6-corrected-r1/`.

Kết quả: fixture Trap `225` vẫn ghi đúng `139` + `127/sub0 kind=225`, nhưng
movement route trước đó không chạm ô đặt bẫy; route sửa đã chứng minh layout cản
đường và một số lượt kết thúc `170/175/180` do host dính bomb. Không có
`C→S126`, `S→C168`, peer `HELP!`, reset hoặc charge `x01→0` trong các lượt này.
Fixture r6 Bond tương tự phát `139` + `kind=224` và bomb peer đúng, nhưng không
được dùng để suy Trap. Vì vậy `ITEM-BOND-TRAP-RUNTIME` vẫn **BLOCKED**, không
nâng PASS/FAIL; bước cần thiết là golden/route KR cho ô Trap hoặc capture client
authoritative, không retry mù cùng topology.

- **Merge hoàn tất trên `qa/f6-festa-runtime-1220` (`4ebccf59`):** đã gộp toàn bộ `fix/shop-icons-and-l10n-audit` (`81e14c8b` — shop/Nexon 1-1/Golden, túi đồ 4×4 `ItemBagX3`, banner kết quả PvP + sprite Boom VN, đồng hồ PvP chuẩn `3:00` `pvp-clock198`), giải sạch 4 conflict trùng bản cũ `7e4a4c77`/`fb516750`, đồng bộ `tools/qa/pvp_draw.py`, `tools/qa/cases.py` và `docs/qa/runner.md` sang mốc `3:00` (`180_000 ms`, DB `180–186s`).
- **`ITEM-BOND-TRAP-RUNTIME` (sửa lỗi gốc Trap `225`, còn bước cuối `x01→0`):** nguyên nhân `qa1225-trap-runtime-r4` bị ngắt kết nối `errorcode=10` khi đặt `C→S 139` là do `tools/kr_pack_config.py` đặt `{146, 224, 225}` ở `_EXTENDED` thay vì `_AUX` (trong khi `room_io.rs` yêu cầu `f1b_aux()` cho `126/138/139`), và gói `trap-forest07-qa-r4` đặt `item_policy = report_derived_basic`. Đã sửa `kr_pack_config.py` (`test_kr_pack_config` 35/35 PASS). Live Wine 2P (`qa1226-trap225-live-r2`, `qa1226-trap225-exhaust-r6` trên gói `trap-forest07-qa-r5.tar.gz` SHA-256 `b63c79d1784cdd1d53e60730277b1d66283b9ad23d15c7edd59decb6cac62745`) đã xác nhận: nhặt `x02` (`124→165`), đặt #1 (`139`, `127/sub0 kind=225`, `x02→x01`, không ngắt kết nối), chặn lặp (`dup=[]`), hiển thị bẫy trên cả 2 máy, kích hoạt (`126→168` → bong bóng `HELP!` trên cả 2 máy → nổ `127/17→127/19→127/21×3` → `rank175`). Giữ `BLOCKED` trung thực vì `place_2` tại `(0,11)` không gửi `139` (chưa xác nhận riêng `x01→0` và trigger bởi peer).
- **`GE-BUG-005` (`Wriggle01`, phát hiện tĩnh từ `CA.exe`):** disassemble `0x67B920` chứng minh `0x5d (93)` là **event nội bộ client** (`0xd1d790(0x5d, 0)`), không phải gói `S→C 93` trên mạng. `0x67BC90` gửi **`C→S 262`** (`0x106`, `[u8 kind (11|3), u8 slot]`), hiện `room_io.rs` chưa có handler. Giữ `NOT TESTED`.
- **Tạm hoãn chờ 29/12 Codex tiếp tục (giữ nguyên verdict thật & artifact thô, không chặn bản release thử):**
  - `ITEM-NITRO-RUNTIME` (`153`, `FAIL` lịch sử / `BLOCKED` mới nhất)
  - `ITEM-FUEL-RUNTIME` (`154`, `BLOCKED`)
  - `GE-BUG-004` (`NOT TESTED`, `Baseball`/`Kart` fail-closed tại `f2_special.rs:78`)
  - Kèm hoàn thiện nốt `ITEM-BOND-TRAP-RUNTIME` (kiểm `Trap` lượt `x01→0` / peer trigger) và `GE-BUG-005` (handler `C→S 262`).
  - Artifact Kart giữ nguyên tại `docs/evidence/content/f1-kart-dedicated-arm-candidates.json`, `f1-kart-dedicated-arm-readiness.json`, và `local/runs/qa1225-kart14-nitro-build-r1/`.

### Open-three bounded audit · `qa1226-open3-audit-r1` · 26/12/2026

Đã rà lại đúng ba ID người dùng yêu cầu tiếp tục, cùng README/STATUS và raw
evidence hiện hành. Không lặp route Wine đã cạn thông tin; thay vào đó chạy một
lượt kiểm bounded gồm `tools.test_run_qa` + `tools.test_kr_pack_config`
(**119/119 PASS**), guard Rust
`baseball_and_kart_fail_closed_before_capong_packets` (**1/1 PASS**),
`tools/check_docs.py` và `git diff --check` đều PASS.

- `ITEM-BOND-TRAP-RUNTIME` vẫn **BLOCKED**. Fixture nhận diện đúng và placement
  đã PASS, nhưng readiness mới vẫn thiếu cả năm oracle semantic:
  `trigger_and_capture`, `effect_and_bomb_interaction`,
  `expiry_and_charge_consumption`, `peer_visible_effect`,
  `round_reset_and_relogin`. Không có packet/ảnh mới nào chứng minh được
  charge `x01→0` hoặc peer-trigger.
- `GE-BUG-004` vẫn **NOT TESTED**. Archive subset hiện hành chứa đúng
  `Baseball03` (21, 15×13, 8 spawn) và `Kart02` (426, 15×13, 4 spawn), nhưng
  readiness vẫn thiếu `bounded_interaction_fixture_not_pinned` và
  `authoritative_objective_or_settlement_oracle_missing`. Guard Rust tiếp tục
  từ chối Baseball/Kart trước khi phát Capong packet, nên không mở Wine để lấy
  lifecycle giả làm semantic PASS.
- `GE-BUG-005` vẫn **NOT TESTED**. Wriggle r13 có map selection, movement/bomb
  sweep và reset nhưng `objective_event_count=0`. IDA đã xác nhận `0x67B920`
  là event nội bộ client `0x5d/93`, còn `0x67BC90` mới là nơi phát
  `C→S 262 [kind,slot]`; source `room_io.rs` hiện không có handler cho 262.
  Không tự bịa protocol/handler khi chưa có capture authoritative.

 Raw report: `local/runs/qa1226-open3-audit-r1/open-three-audit.json`
 (SHA-256 `8037cf1149b6ab2ace7da4a45624ac270d886949b867ed8aa1f9da4d5d82dee8`),
 readiness F2 `3fb47c492f159d8fba32e37738ecb496638c6f1e6a1d5453f9d4b0a3fa32f6a0`,
 readiness Bond/Trap `b977d7d7990063b6dcaa088f959e4a0c7d5293a21f6bf1ab3e572b13fc911061`.
 Inventory sau audit vẫn **207 đăng ký / 196 recipe / 202 PASS / 1 FAIL /
 2 BLOCKED / 2 NOT TESTED**; tổng 5 ID mở còn gồm Nitro/Fuel riêng.

### Bảng tổng hiện hành · audit bàn giao agy · 25/12/2026

| Mức | Đăng ký | Có recipe | Đã test | PASS | FAIL | BLOCKED | FLAKY | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 103 | 98 | 103 | **103** | **0** | 0 | 0 | 0 |
| P1 | 93 | 88 | 89 | **88** | **1** | 2 | 0 | 2 |
| P2 | 11 | 10 | 11 | **11** | **0** | 0 | 0 | 0 |
| **Tổng** | **207** | **196** | **203** | **202** | **1** | **2** | **0** | **2** |

Invariant kiểm tra từ `tools/qa/inventory.py`: `103+93+11=207`,
`202+1+2+0+2=207` và `203=202+1` (`reports=2252`, `recipe=196`). Toàn bộ
**103/103 P0** và **11/11 P2** đều `PASS`; registry hiện còn **1 FAIL**.
Theo chỉ đạo chủ dự án về ROI, `PVE-HERO` và `VISUAL` được loại khỏi registry
QA hiện hành; raw evidence và lịch sử Git vẫn giữ nguyên. Có **5 ID mở**:
- `ITEM-BOND-TRAP-RUNTIME` bị hạ về `BLOCKED` vì run chỉ phủ Bond `224`, chưa
  có Trap `225`.
- `ITEM-NITRO-RUNTIME` (`P1`, **FAIL** lịch sử; lượt mới nhất **BLOCKED**, `153`;
  direct-arm đã chứng minh mount `C→S124` + peer `S→C165`, nhưng 3 lần Ctrl
  không phát `C→S127/sub0 kind=153`; chỉ còn các subtype xe/dismount).
- `ITEM-FUEL-RUNTIME` (`P1`, **BLOCKED**, `154`; direct-arm cùng route chứng minh
  mount nhưng không phát `C→S127/sub0 kind=154`).
- `GE-BUG-004` (`P1`, `NOT TESTED`, `Baseball`/`Kart` fail-closed tại `f2_special.rs:78`,
  chưa có authority wire KR). Readiness gate với archive Kart hiện hành xác nhận
  đủ `Baseball03` (code `21`, `15×13`, `8` spawn) và `Kart02` (code `426`,
  `15×13`, `4` spawn); vẫn thiếu recipe tương tác lap/baseball và oracle
  authoritative cho completion/result/reset, chưa capture codec lap/baseball.
- `GE-BUG-005` giữ `NOT TESTED`: lượt `qa1224-f2-wriggle-objective-sweep-r4`
  chạy được bounded movement/bomb nhưng chỉ phát bomb tick `S2C 159`; fixture
  pin objective authoritative `C2S 262`/`S2C 93`, cả hai đều vắng. Chưa có
  objective completion, score, winner, timeout hoặc reset.

### Nitro/Fuel static candidate map census · `f1-kart-dedicated-arm-candidates.json` · 25/12/2026

Đã thêm `active_item_candidate_maps()` và regression `tools.test_run_qa` để
đọc đúng `docs/content/census.json` (SHA-256
`cbd5784b47c6b33512f2aa8b126ee6bed01b685cc612b0383409ec9602b0ce8b`). Census
KR tĩnh xác nhận bảy ứng viên: `Kart02` và `Kart14` có placement Nitro trực
tiếp; `Kart05`, `Kart06`, `Kart15`, `Kart16` có weighted drop Nitro/Fuel;
`Kart07` có weighted drop Fuel. Report
`docs/evidence/content/f1-kart-dedicated-arm-candidates.json` ghim từng map,
item, trọng số và loại fixture lead.

Đây chỉ là lead từ `kr_static` (`status=confirmed` cho metadata map), không
phải fixture runtime: cả bảy map đều `runtime_ready=false` và còn thiếu
acquisition, activation input, effect, charge consumption, peer view và
round reset/relogin oracle. `pickup_outcome=reject` của Nitro `153` và Fuel
`154` vẫn giữ nguyên; không mở Wine hoặc nâng verdict cho đến khi một trong
những map này có route cấp item và oracle authoritative được capture/đối chiếu.

### Kart14 Nitro QA-only package census · `qa1225-kart14-nitro-build-r1`, `qa1225-kart14-nitro-catalog-r1` · 25/12/2026

Đã đóng một archive QA-only S1 theo floor ứng viên Kart14 (Kart `40` tại
`(x=1,y=0)`, Nitro `153` tại `(x=0,y=1)`) bằng cache custom có identity
`89badd40d2c3133f76928e2340a7fd922483cc9e116f4cf77249eae0d5aa1fa5` và pin
pack thực tế của nguồn local. Bản S1 `Kart14-Forest07-full-game-subset-s1-r1.tar.gz`
verify PASS; archive SHA-256
`ea04a507d279837fd30b09aabcd7f31d7220d159e93291fb33da1644fb6a4f03`, manifest
SHA-256 `6ba7b78e32fd24934800c81f566a34a54ccacf5b7d9de59191013f573f4ffe57`.
`prepare-s1` cũng PASS và tạo runtime riêng dưới
`local/runs/qa1225-kart14-nitro-build-r1/state-s1/`.

Lô catalog bounded `qa1225-kart14-nitro-catalog-r1` đọc đúng archive này và
PASS với `2` map geometry (`Kart14` code `430`, `Forest07` code `328`) và
`8,165` stock rows; catalog SHA-256
`a09885b0aeacf0dc560dd12e49944d5dd37a67d3262a160a3556cd2ed5b26bff`.
Đây chỉ là bằng chứng package/catalog (`kr_static`); `ITEM-NITRO-RUNTIME` và
`ITEM-FUEL-RUNTIME` vẫn không được mở Wine gameplay vì custom floor chưa có
authoritative acquisition, activation input, effect, charge consumption, peer
view hoặc round reset/relogin oracle. Inventory giữ nguyên `207` đăng ký,
`196` recipe, `202 PASS / 1 FAIL / 2 BLOCKED / 2 NOT TESTED`; không release.

### GE-BUG-005 bounded full-game map-subset fixture and objective probe · `qa1225-f2-wriggle01-build-r11`, `qa1225-f2-wriggle01-objective-r11..r13` · 25/12/2026

Đã tháo blocker đóng gói cụ thể bằng mở rộng QA-only cho `tools/kr_pack_export.py`,
`tools/rust_service_package.py` và `tools/rust_package_runtime.py`: manifest
full-game có thể pin `full_game_maps` (mặc định full catalog không đổi), yêu cầu
ít nhất hai map, kiểm identity/hash hai lớp và truyền thứ tự vào `config.json`.
Regression `tools/test_rust_service_package.py` pin round-trip subset. Bộ kiểm
`tools.test_rust_service_package`, `tools.test_kr_pack_config` (73 tests) và
`tools.test_run_qa` (79 tests) đều PASS.

Archive subset `local/runs/qa1225-f2-wriggle01-build-r11/Wriggle01-full-game-subset-r1.tar.gz`
SHA-256 `0241dbc77d7373306a4f342fd2f22ce3608ed38676a03fa7892125265b2a01a3`,
manifest package SHA-256 `6d46ddb4e53cf3acc653ba3c47cf91d3ac0a45f383bde4926d1066fe92bff1ec`;
pack-data identity `e4bc7dc56b8e449439a03bbc6ce24c20ccd17e5625b5c4ca4879bcae45902bf8`,
thứ tự `Wriggle01`, `Clover01`. CATALOG Wine PASS (`2` map geometry,
`8,165` stock).

`r11` giữ BLOCKED vì archive root `package/` không được catalog verifier nhận;
`r12` giữ BLOCKED vì outer `flock` đụng lock non-blocking do `Batch` tự giữ.
`r13` chạy không outer lock: hai client vào trận Wriggle01, authoritative event
`native_tls_room_map_selected` là code `1115`, movement/bomb sweep và reset về
lobby hoàn tất. Raw `f2-Wriggle01-observation.json` SHA-256
`a6504e85a3a1aaa0ff9b93653335a309eaf1617ec0aaaab7153aaf264ddae274`,
report SHA-256 `93ccb2c6d8006efc1c5b3efa08fe5ba5f63b02b29845893bc5dad3584016abd9`;
không có `C→S262` hoặc `S→C93`,
`objective_event_count=0`, nên verdict vẫn **NOT TESTED**. Packet `159/175/180`,
ảnh match hoặc room reset không thay thế objective completion/score/winner/
timeout/reset oracle. Không retry cùng route khi chưa có capture/decoder objective
authoritative mới; inventory giữ 207 ID, 196 recipe, 202 PASS / 1 FAIL /
2 BLOCKED / 2 NOT TESTED, no release.

### GE-BUG-005 rebuilt full-game archive and bounded map-selection retries · `qa1225-f2-wriggle01-objective-r7..r8`, `qa1225-f2-cajj-wriggle07-objective-r1` · 25/12/2026

Đã kiểm tra archive QA-only Wriggle01 r1 (SHA-256 `41c4fce05e8af0e4c1940af8151804b2259a2f07f5359e29cea8aa0cbeea1a92`). `r7` dừng ở step 1 vì archive chứa `map_choices` của full-game nhưng `managed_rooms.capacity=2`; Start packet Wriggle có 4 row và server từ chối `inconsistent or unsupported pack map profile`. Đây là lỗi archive/harness, không phải gameplay.

Đã dựng lại bằng `tools/rust_service_package.py` hiện hành, dùng `server/pack-data/full-game` và binary đã pin từ archive trước. Archive mới `local/runs/qa1225-f2-wriggle01-build-r3/Wriggle01-qa-only-current.tar.gz` có SHA-256 `d7e0d85f58c69731f9323f1ba585096474ed40bf62bc8bab34c337696747d09c`; `kr-package.py verify`, `prepare-s1` và server thật đều đạt step `3/3`, `Boom Server ready: true`.

`r8` CATALOG PASS (`373` map, `8,165` stock), nhưng event authoritative sau khách vào phòng là `Forest07` (code `328`) dù ảnh picker ghi `selected-Wriggle01`; không có objective evidence. Retry index-0 với fixture `qa1225-f2-cajj-wriggle07-objective-r1.json` (SHA-256 `27217b805902a79cdaa84b2f050593d0b6a6a93fa8bf46247ff42ede5241b6f4`) cũng dừng `NOT TESTED` do xdotool timeout trước khi bắt đầu trận. Raw giữ nguyên tại `local/runs/qa1225-f2-wriggle01-objective-r7/`, `...-r8/` và `local/runs/qa1225-f2-cajj-wriggle07-objective-r1/`; không suy PASS từ picker image hoặc room entry. `GE-BUG-005` tiếp tục `NOT TESTED`, chuyển bước tiếp theo sang fixture map-selection nhỏ/đúng catalog hoặc ID P1 độc lập khác.

### GE-BUG-004 current-package readiness gate · `qa1225-f2-gebug004-readiness-r1` · 25/12/2026

Đã bổ sung gate `--package-catalog` cho `tools/qa/f2_modes.py` và regression
`test_f2_mode_readiness_pins_representatives_without_runtime_pass`. Gate đối
chiếu catalog của đúng archive Wine với census/catalog KR tĩnh, tránh coi
map nguồn là đã có trong gói chạy. Với catalog Kart hiện hành
`local/runs/qa1225-kart-nitro-r52/catalog.json` (SHA-256
`1786da50d4f0b69129552455a158cffb6e6d1024d5a2664431b56282da284069`), report
`local/runs/qa1225-f2-gebug004-readiness-r2/report-current-v2.json` ghi
`static_catalog_status=PASS`, cả hai representative đều hiện diện đúng hình học;
SHA-256 report `81e24a6c1350cb4ccfbfaa2e5bde69ca3eeb6e50b8886cdbf722a81e6ba6cc5c`.
Authority/objective oracle vẫn thiếu (`kart_lap_completion`,
`baseball_objective`, `result_and_reset`); gate mới phân biệt blocker còn lại là
`bounded_interaction_fixture_not_pinned`. Vì vậy `GE-BUG-004` giữ `NOT TESTED` và
không mở Wine gameplay cho tới khi pin được recipe tương tác có oracle. `PYTHONPATH=tools
python3 -m unittest tools.test_run_qa -q` đạt `79/79`; inventory vẫn 207 đăng ký,
196 recipe, 202 PASS / 1 FAIL / 2 BLOCKED / 2 NOT TESTED; không phát hành.

### GE-BUG-004 current-package subset packaging regression · `qa1225-f2-gebug004-build-r1` · 25/12/2026

Dùng extension `full_game_maps` mới để đóng archive QA-only chỉ gồm
`Baseball03` (code `21`, `15×13`, `8` spawn) và `Kart02` (code `426`,
`15×13`, `4` spawn), theo thứ tự catalog cố định. Archive
`local/runs/qa1225-f2-gebug004-build-r1/Baseball03-Kart02-full-game-subset-r1.tar.gz`
SHA-256 `371f598b2831c8173f25eea83b806b45f5ea7d7493fdb3a066fb72ad20551bae`,
package manifest SHA-256 `814e0862e96c4a21bafe9f1066f5fed458a024735e512764a3d78feef5b919bc`;
catalog SHA-256 `e0a442e8bb8cf0442f58a9f5fc3c3453a8e7b593edebdbafdbe453da0b1aaf86`.
`tools/qa/f2_modes.py` readiness report
`local/runs/qa1225-f2-gebug004-build-r1/readiness.json` SHA-256
`3fb47c492f159d8fba32e37738ecb496638c6f1e6a1d5453f9d4b0a3fa32f6a0` ghi
`static_catalog_status=PASS` và cả hai map hiện diện đúng hình học trong đúng
archive. Đây là regression tháo blocker package/catalog; chưa có fixture tương
tác lap/baseball hoặc oracle authoritative cho completion/result/reset, nên
`GE-BUG-004` vẫn **NOT TESTED** và không mở Wine gameplay.

### Bond/Trap `kind=225` bounded retry · `qa1225-trap-runtime-r4` · 25/12/2026

Đã chạy Wine thật bằng archive QA-only Forest07 r4 (server SHA-256
`08998914dbd3f11b73d6078df39770bc4e3ad6878601e0e3197a364bc7abc573`), client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`, package
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`, and
fixture `fb09e8afa5b57056bc3ad61aae1c9ce15c8c9d7b1f35a61410c073afe5934498`.
`CATALOG` PASS (`373` map geometries, `8,165` stock rows). Both clients reached
`196 → 175 → 180`, and pickup `124 → 165` was observed. The Trap self-probe sent
the client's placement path, but the server rejected the `139` request on the
guest stream before a normalized placement/peer `173`; no authoritative
`126/168` trigger or effect was observed. The harness then timed out at cleanup
(`B: expected lobby`).

This is retained as raw **FAIL/BLOCKED fixture-oracle evidence**, not a gameplay
PASS: `place1_ok=false`, `trigger_126_ok=false`, `effect_visible_both=false`,
`charges_exhausted=false`, report SHA-256
`de32b08aa29a0995fc8e6b5313e3ab3995be67dc6c1f3de5bf08909845545e4c`. The
current override remains **BLOCKED** because the registered Bond/Trap acceptance
still lacks authoritative placement, trigger/effect, expiry, charge and peer
oracle. Do not retry this route without a captured/decoded `139` body or a new
fixture; move next to an independent open ID. Inventory stays 207 registered,
196 recipes, 202 PASS / 1 FAIL / 2 BLOCKED / 2 NOT TESTED; no release.

### Kart02 pickup fixture rerun · `qa1225-kart-nitro-r33..r40` · 25/12/2026

Giữ nguyên mọi raw run r33–r40. r33–r37 lần lượt bị loại do archive root, manifest
hai lớp, layout `BoomServer/` hoặc metadata/pycache không khớp; không tính là verdict
gameplay. r38 là lượt runtime hợp lệ sau khi giữ metadata adapter gốc: CATALOG PASS,
S1 vào Kart02 active nhưng không có `C→S124`. r39 chỉ lỗi `AddrInUse`; r40 chạy lại
đúng gói và cũng không có `C→S124`, nên `ITEM-NITRO-RUNTIME` hiện giữ FAIL lịch sử
trong inventory, còn lượt mới nhất là BLOCKED vì pickup fixture chưa chứng minh được.

Archive QA-only r25 đã verify bằng `kr-package.py`: archive SHA-256
`25c932eac89832f88f30562a6a784f8a545e0c5f4a8881d4d33fa2729c2b40de`, package
manifest SHA-256 `ce44230d57b038731c34452f77c334a1443c2f7137e4e8873738a23e86e6b8e7`,
fixture SHA-256 `ac2873fac0f8c0a38d6caf77b69a8c0484b74ea690343295a3910d40a3cd1747`.
Fixture pin thêm `Kart02.rules.json.floor.fixed=[[1,9,40],[1,8,154]]` và map
placement cùng cột spawn; run r40 report SHA-256
`983c47c91c25c5c34625efd53cd9da356f98ea0c0dfee3145dac4f82c0d86bd5`. Ảnh và
`pickup-nitro-vehicle-missing.json` giữ tại
`local/runs/qa1225-kart-nitro-r40/ITEM-NITRO-RUNTIME/1/`. Không có bằng chứng
mount/use/peer boost, vì vậy chưa chạy Fuel hoặc GE-BUG-004 trên cùng route.

### Kart wire-floor and pickup diagnosis · `qa1225-kart-nitro-r45..r52` · 25/12/2026

Giữ nguyên raw r45/r46 (archive bọc sai root và thiếu `pack-data/manifest.json`),
r47–r50 (route/tọa độ), r51 và r52. Validator mới bắt buộc floor dùng thứ tự
`[row=y, col=x, kind]`; archive hiện hành pin `Kart02.rules.json` là
`[[9,1,40],[8,1,153]]`, wire floor `data/940eaf7b45c5821d66f3731f7581b4119728b6d88905d7dcb1c516439760e771.bin`
(74 bytes), `item_policy=report_derived_full_game`, và archive SHA-256
`fa04d4e30b8449ddf8cc9ae72d613120ae3562224d847c7d023db395928757aa`.
`kr-package.py verify` và CATALOG đều PASS (`374` map, `8,165` stock).

Lượt r51/r52 đã chứng minh **Kart mount**: guest đi đúng tới ô Kart, phát
`C→S124`, và cả hai stream nhận `S→C165`; evidence
`local/runs/qa1225-kart-nitro-r52/ITEM-NITRO-RUNTIME/1/pickup-nitro-vehicle.json`
(SHA-256 `aada01d746ce415cfd7e8b4a6b07adff3be56f09b53eaf0279176e5ad564c2b9`).
Sau khi mounted, Nitro ở ô kế bên vẫn không phát `C→S124` trong r52; report SHA-256
`1423ea2603c38ca467b042e044d47824158ce64481985d82957d75f1fb78b098`, raw
`pickup-nitro-missing.json` SHA-256 `741402dc86f4155eceee71d68dea06c998075efd8eae398be11c74cfb6467e3f`.
Static KR evidence `docs/evidence/content/f1-full-ida-clusters.json` ghi
kind `153` có `pickup_outcome=reject` nhưng `use_outcome=dedicated_arm`; vì vậy
floor Nitro trực tiếp chưa phải fixture pickup authoritative. `ITEM-NITRO-RUNTIME`
giữ **BLOCKED** (không nâng PASS/FAIL), `ITEM-FUEL-RUNTIME` và `GE-BUG-004` chưa
chạy theo phụ thuộc Kart. Bước tiếp theo cần capture KR Nitro/Oil acquisition
hoặc fixture mode có cơ chế cấp Nitro; không retry cùng floor route.

### Dedicated-arm Nitro/Fuel route after Kart mount · `qa1225-kart-nitro-direct-arm-r1..r2`, `qa1225-kart-fuel-direct-arm-r1` · 25/12/2026

Đã sửa harness `tools/qa/wine.py` để phân biệt item floor pickup với item
`pickup_outcome=reject`/`use_outcome=dedicated_arm` theo nguồn KR tĩnh
`docs/evidence/content/f1-full-ida-clusters.json`. Route mới `vehicle_mount_use`
chỉ nhặt Kart, ghi setup từ `C→S124` và peer `S→C165`, rồi thử Ctrl theo số
charge; không bịa `C→S124` cho Nitro/Fuel. Regression trong
`tools/test_run_qa.py` pin marker trước pickup và yêu cầu setup vehicle trước
khi chấm use.

Archive Kart hiện hành là `local/runs/qa1225-kart-nitro-build-r2/archive-r4/kart-current-r3.tar.gz` (SHA-256 `fa04d4e30b8449ddf8cc9ae72d613120ae3562224d847c7d023db395928757aa`), catalog PASS `374` map / `8,165` stock. Nitro r2 ghi vehicle pickup và peer `165`, nhưng `0/3` request `127/sub0 kind=153`; Fuel r1 ghi cùng setup nhưng `0/1` `127/sub0 kind=154`. Các `127` quan sát được chỉ là subtype `39`/`21`, không phải active-item use. Observation hashes lần lượt `2ba66226fa96040198ee7528bd5a1c34d9006102305c3ba1a33ffd557d6c5439` và `c4f91bb5481f783a45e6722015ae5bfeab1740c4f4af2893daed9091ae0930d9`; report hashes `e6703fff38562acbbb736c279eaa1b4cf10ff9cdfd76c7b60309f332372fabaf` và `3608308cff9d4b5849a8755c9f418698d7f57dd5c0e0b9c5f5241fc8fcf37f67`. Raw giữ nguyên tại `local/runs/qa1225-kart-nitro-direct-arm-r1/`, `...-r2/` và `local/runs/qa1225-kart-fuel-direct-arm-r1/`; verdict Nitro/Fuel tiếp tục BLOCKED, không suy PASS từ mount/peer lifecycle.

### Dedicated-arm readiness guard · `qa1225-kart-dedicated-arm-readiness-r1` · 25/12/2026

Đối chiếu lại static KR 00967 tại `docs/evidence/content/f1-full-ida-clusters.json`
(SHA-256 `afcde66f708d44a082077bef28ff7ff01a421f7123de243be718fcdb5ef0cdae`) và
`docs/protocol/vehicles.md` (SHA-256 `77d9533abf44ff4fcc09d615b3dd71e2c74692c7884bad27027ca1bf81df3583`).
Nitro `153` chỉ pin `use_slot=0x3C`, Fuel `154` pin `use_slot=0x40`; cả hai có
`pickup_outcome=reject` và `use_outcome=dedicated_arm`. Không có nguồn authoritative
cho đường cấp item khi cưỡi Kart hoặc ánh xạ phím vào slot này. Vì vậy một lượt
mount `124`/peer `165` và phím Ctrl không đủ làm bằng chứng use.

Đã thêm `active_item_runtime_readiness()` trong `tools/qa/item_oracle.py` và guard
trước khi tạo client trong `tools/qa/wine.py`. Fixture Nitro/Fuel mới phải pin đủ
acquisition, activation input, effect, charge, peer và reset oracle với trạng thái
`confirmed`; nếu thiếu, runner ghi `active-item-readiness.json` và trả `BLOCKED`
trước gameplay. Regression mới trong `tools/test_run_qa.py` kiểm tra cả danh sách
oracle thiếu và đường dừng trước client. Record static ghim tại
`docs/evidence/content/f1-kart-dedicated-arm-readiness.json`.

Không mở lại Wine cho Nitro/Fuel hoặc GE-BUG-004 theo route này; cần capture KR
acquisition/activation mới trước khi thử. Inventory giữ **207 ID, 196 recipe,
202 PASS / 1 FAIL / 2 BLOCKED / 2 NOT TESTED**, denominator không đổi, no release.

### Kart Nitro telemetry follow-up · `qa1224-kart-nitro-r22..r27` · 25/12/2026

Đã cherry-pick commit shop/L10n `fb516750` thành `7e4a4c77`; `python3
tools/shop_l10n_audit.py` trả `ok=true`, 8.165 dòng KR, không có broken icon,
thiếu `Pet_AbilityDesc` hoặc Rust parity gap. Thay đổi QA telemetry trong
`room.rs`/`ingame_tls.rs` chỉ ghi nhãn bounded, không đổi wire/parser hay luật.

Archive QA-only Kart02 mới dùng binary `boom-server` và `kr-service` có telemetry,
manifest SHA-256 `2ce0f48294b8c26e8055270e15c35ed66818191d44890ec520902fb93896ac05`,
archive `kart-current-r11.tar.gz` SHA-256 `d5c1a8b9983f324e6b4d01f29ca7b307dbffd1d954f474e32ab8c35d4299fc60`.
Lượt `qa1224-kart-nitro-r26` bị loại vì archive trước đó chưa chứa binary mới;
`qa1224-kart-nitro-r27` là lượt hợp lệ: `CATALOG PASS` (374 map/8.165 stock),
hai `C→S99` đều 23 bytes và `wait_peer_ready=ready`; stream 8 hoàn tất request,
stream 4 kết thúc sau bước ACK với `ITEM-NITRO-RUNTIME FAIL round start`.
Raw telemetry giữ tại `local/runs/qa1224-kart-nitro-r27/ITEM-NITRO-RUNTIME/1/`.

Lỗi xảy ra sau readiness, trước `S→C153`; source `room.rs:1639` giới hạn nhánh
ACK còn `stale loading membership`, `no active loading barrier` hoặc `wrong
round/roster or duplicate ACK`. Chưa có authoritative shared-Kart capture để
chọn giữa duplicate ACK, phase/barrier hoặc local-count routing, nên không sửa
đoán mò và không nâng Nitro/Fuel/GE-BUG-004. `ITEM-NITRO-RUNTIME` giữ `FAIL`,
`ITEM-FUEL-RUNTIME` giữ `BLOCKED`; cần capture shared-Kart hoặc oracle ACK shape
trước khi chạy lại ba ca phụ thuộc.

### Kart Nitro follow-up · `qa1224-kart-nitro-r10..r13` · 24/12/2026

Đã thử gỡ blocker Start-row bằng archive `qa1224-kart-build-r2/nitro-kart02-qa-r3`
và chạy `qa1224-kart-nitro-r9`; client vào được Kart02 nhưng rơi ở `C→S99` trước
`S→C153`, nên verdict mới là `FAIL round start` và raw vẫn giữ nguyên.
Phân tích mã cho thấy full-game archive bật `enable_f2_special_mode_authority`;
nhánh `SpecialMode::Kart` hiện fail-closed vì authority Kart chưa được capture.
Đã tạo archive QA-only r5/r7 với authority F2 tắt, giữ nguyên map/item policy, và
chạy lại `qa1224-kart-nitro-r11`/`r12`/`r13`; cả ba vẫn dừng cùng chuỗi `C→S99`
trước relay `153`. Kết luận hiện hành: đây là lỗi/giới hạn round-start của Kart
chưa phân biệt được shape `99`, phase hay relay; không có bằng chứng pickup/mount/use,
không nâng Nitro hoặc Fuel thành PASS. Không chạy Fuel lặp cùng route cho tới khi
đóng được nguyên nhân 99 hoặc có oracle shape Kart độc lập.

### Kart loading-99 wire probe · `qa1224-kart-nitro-r21` · 24/12/2026

Archive QA-only telemetry `nitro-kart02-qa-telemetry-r5.tar.gz` có hash
`41f4a5e36be43535fea7a558ecb7474d17df2f087372b8ab9c6d5f18cd9937f2`. Wine vẫn
`FAIL round start`, nhưng telemetry mới pin được dữ liệu client trước khi lỗi:
hai request `C→S99` đều có **23 bytes** và port field khác 0 (`9653`, `9221`),
hash body lần lượt `a6c9d37e…` và `6c8a3577…`; không có `S→C153`. Đây là shape
one-local hợp lệ theo `kr_wire::loading99_port` (`local_count=1`), trong khi
capture shared two-local cũ dùng 24 bytes (`native_account_profiles.rs`). Bằng chứng
này chưa chứng minh server phải nới parser cho shared transport: run không phân biệt
được lỗi phase/barrier với local-count routing sau request đầu. Giữ `ITEM-NITRO-RUNTIME`
ở `FAIL`, `ITEM-FUEL-RUNTIME` ở `BLOCKED`; bước tiếp theo là regression/trace
local-count hoặc authoritative shared Kart capture, không sửa `loading99_port` đoán mò.

### GE-BUG-005 strict objective-oracle rerun · `qa1224-f2-wriggle-objective-sweep-r4` · 24/12/2026

Đã sửa `tools/qa/wine.py` để objective sweep chỉ được tính khi fixture pin
opcode objective theo nguồn KR; các packet ứng viên vẫn lưu riêng để tránh
nhầm bomb tick `159` thành objective. Regression mới trong
`tools/test_run_qa.py` chặn trường hợp đó. Wine thật với gói
`local/runs/qa1224-f2-packs/CaJJ_Wriggle07/BoomServer-Linux.tar.gz` và fixture
SHA-256 `b316ce290df0d08aecffd7c3e3579a0b78d45a7deab94934c4092ef7aa75e569`
ghi `objective_candidate_s2c_opcodes=[159]`,
`objective_s2c_opcodes=[]`, `objective_event_count=0`; verdict trung thực là
`NOT TESTED`. Raw run giữ nguyên tại `local/runs/qa1224-f2-wriggle-objective-sweep-r4/`.

### GE-BUG-005 Wriggle01 fixture route check · `qa1225-f2-wriggle01-objective-r1..r2` · 25/12/2026

Đã kiểm tra map đại diện KR `Wriggle01` bằng archive QA-only hiện hành
`local/runs/qa1224-f2-packs/CaJJ_Wriggle07/BoomServer-Linux.tar.gz`. Archive
đã chứa `Wriggle01.json` và `Wriggle01.rules.json` (map code `1115`, 15×13,
bốn spawn); catalog và CATALOG đều PASS (`373` hình học, `8.165` stock).
Fixture objective ghim `C→S262` và `S→C93`, giữ nguyên raw tại
`local/runs/qa1225-f2-wriggle01-objective-r1..r2/`.

R1 dừng trước khi mở client vì lệnh bao ngoài giữ cùng
`.kr-wine-runtime.lock` mà runner cần khóa non-blocking; đây là lỗi harness,
không phải gameplay. R2 chạy lại với khóa nội bộ của runner, nhưng
`native_tls_room_map_selected` vẫn trả `CaJJ_Wriggle07` (code `177`) từ fixed
room thay vì `Wriggle01` (`1115`), nên dừng trước gameplay với
`F2 fixture requires Wriggle01`. Không có packet objective, score, result hay
settlement mới. Đây là blocker route/fixture cụ thể; không chuyển
`GE-BUG-005` thành FAIL hoặc PASS và không retry cùng route khi chưa có map
selection fixture/recipe.

Static guard regression trên HEAD vẫn PASS: `cargo test --manifest-path
rust/Cargo.toml --locked -p kr-service --lib f2_` chạy `52/52`, gồm
`room::f2_special::tests::baseball_and_kart_fail_closed_before_capong_packets`,
matcher toàn bộ catalog F2 và score tracking Rabbit/Hamster/Wriggle. Các test
này chỉ giữ fail-closed/static contract; không thay thế Wine objective oracle.

### Kart fixture gate for `ITEM-NITRO-RUNTIME`, `ITEM-FUEL-RUNTIME`, `GE-BUG-004` · 24/12/2026

Đối chiếu lại nguồn hiện hành cho Kart: profile `Kart02` và rules sidecar trong
`local/runs/f2f3-wine-probe/r32e-f2-kart02/catalog/` có hash lần lượt
`2043d37c…` và `44a65aa0…`, nhưng đây là capture/catalog local, chưa nằm trong
gói QA hiện tại `qa1224-wave12-pack` (SHA-256 `6f2a8b4e…`), gói chỉ có
`Baseball03` trong nhánh F2 đặc biệt. Hai gói item gần nhất chỉ đặt
`Item/ItemAirship` + Nitro/Fuel trên `Forest07` (hash archive
`fb4ad177…`/`af94790…`), nên không đáp ứng điều kiện “đang cưỡi Kart”.
Không suy PASS từ các gói Airship; bước tiếp là tạo archive QA-only có
`Kart02.json` + rules, pin map packet/placement và chạy lại Nitro/Fuel cùng
GE-BUG-004. Tới khi đó ba ID giữ `BLOCKED`/`NOT TESTED` đúng phạm vi.

### Kart02 archive attempt · `qa1224-kart-build-r1` · 24/12/2026

Đã dựng hai archive QA-only từ profile/rules Kart02 hiện hành, ghim `Item/Kart`
tại `(2,10)` và item tại `(2,9)`, đồng thời thêm route `vehicle_route`/`item_route`
riêng cho recipe. Archive đã qua `kr-package.py verify`; Nitro có SHA-256
`9f3437af0f164d56a6b8302e68ed8156bd23e3f8ff73e944f0f4c84e5c9e7ae9`, Fuel có
`d1b66e3bf0b1720f2e6aa776f9307228bd33e37ebeb161e37de3e451748cc115`.
Các lượt Wine bounded `qa1224-kart-nitro-r1..r7` đều dừng trước ready với
`inconsistent or unsupported pack map profile`; giữ nguyên raw stderr/report,
không đổi verdict Nitro/Fuel (`BLOCKED`). Lỗi này xảy ra trước pickup nên chưa
có bằng chứng mount hoặc item use; `GE-BUG-004` chưa được chạy bằng archive này.

### Trap kind `225` fixture attempt · `qa1224-trap-build-r1` · 24/12/2026

Đã tạo archive QA-only Forest07 thay fixed floor `(11,1,225)` và cập nhật harness
để fixture pin `semantic_oracle.placement_kind` (regression trong
`tools/test_run_qa.py`). Archive SHA-256 `80b7fdb52c8724e01ef81cbe2ee12953e17403660fdc4d5c1416be2314943281`,
Wine run `qa1224-trap-runtime-r1` và `r2` đều vào trận nhưng request sau pickup
chỉ là `C2S 127` subtype `21`, không có `C2S 139` hoặc kind `225`; self-probe
không có trigger `126`, effect `168`, peer view hay charge evidence. Verdict
`ITEM-BOND-TRAP-RUNTIME` giữ `BLOCKED`; raw observations giữ tại hai run trên.

### Audit các lượt agy · 24/12/2026

Đã đối chiếu commit `13d9e4ef`, `e9566549`, `e9f9f944`, `6f417ff7` và
`36a374a8` với từng `qa_report.json`, observation và fixture hash. Các PASS còn
lại có raw evidence phù hợp với phạm vi đã ghi: Sensor sáu charge/expiry/peer
isolation, Potion/Oxygen/HollowBomb/CookieRoller pickup/use/exhaustion, Coloring
respawn/score/settlement, Coloring Fm map dispatch và GE-BUG-006 result/ledger.
Các giới hạn reset/relogin hoặc biến thể map chưa được suy rộng thành coverage
mới.

Hai PASS bị thu hồi ở verdict hiện hành bằng
`docs/qa/current-verdict-overrides.json`; raw run và lịch sử vẫn bất biến. Tool
`tools/qa/inventory.py` chỉ áp dụng override ở bảng tích lũy, không làm thay đổi
candidate-exact view. Regression inventory và toàn bộ `tools.test_run_qa` đạt
69/69. Manifest audit giữ hash các raw report tại
`local/runs/qa1224-agy-audit-r1/evidence-manifest.json` (SHA-256
`ee1d0a52dd61f92eaec014ba9f49ad7bbe0d386927c1c59f4ceefb3b8e3d03ea`). Hai ID
ROI thấp `PVE-HERO` và `VISUAL` tiếp tục được giữ ngoài registry theo
`docs/evidence/owner-directives/qa-remove-pve-hero-visual.json`. Không phát hành/
Open Beta.

### F2 Mode Wine sweep (`GE-BUG-001/002/005/006`) · 24/12/2026

- 5 gói QA-only clone từ `qa1224-wave12-pack/BoomServer-Linux.tar.gz` (chỉ đưa
  map mục tiêu lên `maps[0]` trong `BoomServer/kr_pack_config.py`, giữ nguyên
  mode file & cập nhật `manifest.json` + `manifest.sha256`, không rebuild Rust):
  `Coloring01` (`a07f348b…`), `Fm_Coloring03` (`a5570ff4…`), `Rabbit01`
  (`108eccdf…`), `Hamster01` (`046e6ce3…`), `CaJJ_Wriggle07` (`f28e2fc1…`).
- Recipe mới `f2-mode-probe` trong `tools/qa/wine.py` (giữ host đội A Đỏ,
  guest bấm đội B Xanh lá `(593, 301)` để bao phủ `non_zero_team`, kiểm tra
  chọn map, `S->C 351` seed/blast, không kết thúc sớm khi nổ bóng, và settlement
  `175`/`180` + DB delta sau timeout `90s`).
- **4 ca `PASS` Wine thật:**
  - **`GE-BUG-001` (`Fm_Coloring03`, `code=301`) — `PASS`:**
    `local/runs/qa1224-f2-fm-coloring03-r6/qa_report.json`
    (`3fc815bbf3efd495db99ae831a5b4d711844146d13a8035d4e17d2b45c35a498`),
    obs `79f898c0370ce92cd2e03fe78cdc2ba2282b9d34ababc8534e5b144bb993cd1c`.
    4/4 checks (`map_selected_ok`, `seed_ok`, `bomb_159_ok`, `blast_ok`), chứng
    minh tiền tố `Fm_` định tuyến đúng sang `Coloring` (`S->C 351`).
  - **`GE-BUG-002` (`Coloring01`, `code=213`) — `PASS`:**
    `local/runs/qa1224-f2-coloring01-r3/qa_report.json`
    (`4d079ddb689020de87eaec2c33cb89de39c9f3a98f4f5e10a6579e3b6c27604d`),
    obs `84dec569534a71bf87fd5f3812ef88a8a6e6fb224b45b944fb992582820cbf3b`.
    10/10 checks: `coloring351-init` (2 stream), `coloring351-blast-tiles` +
    `counts` (2 stream), `early_175_count=0` (không kết thúc sớm sau khi guest
    nổ bóng), timeout `97.3s`, `175` + `180` đủ `[4, 8]`, **Đội B (player 3,
    xanh lá) thắng** (`+100/+100`) trước Đội A (`+30/+30`). *Ghi chú trung thực:*
    mặt canvas client chưa hiển thị màu tô ô/animation hồi sinh khi chết dù
    server giữ ván và tính điểm `351` đúng (hạng mục polish visual riêng nếu cần).
  - **`GE-BUG-005` raw run (`Rabbit01` `920`, `Hamster01` `355`, `CaJJ_Wriggle07` `177`) — `NOT TESTED` hiện hành:**
    `qa1224-f2-rabbit01-r3` (`48d4d0d5…`, obs `3538c860…`),
    `qa1224-f2-hamster01-r3` (`5638e882…`, obs `94261814…`),
    `qa1224-f2-cajj-wriggle07-r3` (`91e88ad5…`, obs `ea1f0332…`).
    Cả 3 map (bao gồm tiền tố `CaJJ_`) vào trận, dựng đúng sân/nhân vật 2 đội
    và thoát sạch, nhưng observation chỉ có `map_selected_ok`; không có
    `CatchTick159`, score, winner, timeout hoặc reset. Raw evidence được giữ,
    còn verdict hiện hành bị override về `NOT TESTED`.
  - **`GE-BUG-006` (`Coloring01`, `code=213`) — `PASS`:**
    `local/runs/qa1224-f2-gebug006-r3/qa_report.json`
    (`f4e6ea38b298a21e506c359e9952ea6953e43cbd940ca50da32b8e41670fdeff`),
    obs `a5b6b996978685c313fe40d1bfd2236630382e20e6c692c89d58389f93b2eca8`.
    10/10 checks: `matches=[(3, 1, "complete", "timeout")]`,
    `outcomes=[(2, "loss", "present"), (3, "win", "present")]`,
    `ledger=[(3, 2, 30, 30), (3, 3, 100, 100)]`, `player_deltas` khớp 100%.

### Lượt trước · sau `ITEM-POTION-RUNTIME` và `ITEM-OXYGEN-RUNTIME` (`200/207 PASS`, `0 FAIL`) · 24/12/2026

### ITEM-POTION-RUNTIME (`147`) & ITEM-OXYGEN-RUNTIME (`144`) · 24/12/2026

- **`ITEM-POTION-RUNTIME` (`P2`, `147`) — `PASS`:**
  - Fixture combo `Forest07`: `Bond (224)` tại `(1,11)` + `Potion (147)` tại
    `(0,12)` (`local/runs/qa1224-wave1-item-packs/BoomServer-Linux-potion-bond.tar.gz`).
  - Report Wine thật: `local/runs/qa1224-w1-potion-pass-r2/qa_report.json`
    (SHA-256 `febde918a2f07ce9bb8624d8496929f686e9592c9893e6ebcff6e3f71b23c323`),
    obs `ef282bc0cbb1808b96f7fd1099878a8e29da02578616265dede6b8ec610fdf97`,
    fixture `56e424c5a5d0ffc0ace39ba04616fbcd2d090deffa049f14614d7b134ab0c85f`.
  - Xác nhận: nhặt `124` (`x03`), dính debuff chậm `Bond` (`126`, `1512` px tím),
    nhấn `Ctrl` 1 lần phát `127/sub0 kind=147`, **giải debuff tức thì về `0` px tím**
    (`x03 -> x02`), 2 lần nhấn tiếp khi đã hết debuff và lần nhấn thừa đều phát
    `0` gói.

- **`ITEM-OXYGEN-RUNTIME` (`P1`, `144`) — `PASS`:**
  - Theo golden `item-runtime-sources.json`, `Oxygen` kích hoạt khi đang bị
    nhốt trong bong bóng nước. Bổ sung `setup_mode == "bubble_trap"` trong
    `tools/qa/wine.py` (tự đặt bom chờ `bomb158`, nhấn `Ctrl` sau `0.25s` trước
    khi chụp ảnh).
  - Report Wine thật: `local/runs/qa1224-w1-oxygen-bubble-r3/qa_report.json`
    (SHA-256 `88f560efeec37c3f4ca4db52d0e2f76aa1ce57c1bba22ddea4b1ec69f8f6afe0`),
    obs `f3012164a8cc534b5c854fe38c699bdd5ce90ee0a952368a994ab3d656859f98`,
    fixture `32c17494fdf49e971d73c56a23c763b5c90b6d7fadc2afeea67e6a9150880b47`.
  - Xác nhận: nhặt `124` (`x01`), kẹt trong bong bóng `HELP!` (`bomb159`/`bomb158`),
    nhấn `Ctrl` phát `1/1` `127/sub0 kind=144`, ô item trống, lần nhấn thứ 2 phát
    `0` gói (`extra_127=[]`).

- **`ITEM-NITRO-RUNTIME` (`153`) & `ITEM-FUEL-RUNTIME` (`154`) — `BLOCKED` (chờ xe Kart):**
  Thử nghiệm `combo-r1` gắn `Airship (40)` tại `(1,11)` (`qa1224-w1-nitro-combo-r1`,
  `qa1224-w1-fuel-combo-r1`) xác nhận `Airship` không nhặt item `153`/`154` (đúng
  theo `scanner-sensor-ida-static.json`: `Wave/Itm_KartNitro` và
  `item-runtime-sources.json` dành cho xe Kart).

### Lượt trước · sau Wave 1+2 (`HOLLOW-BOMB`, `COOKIE-ROLLER`, `f2_special`, 6 item handlers) · 24/12/2026

### Wave 1 (6 item) & Wave 2 (`f2_special` + `non_zero_team`) · 24/12/2026

- **Wave 2 — Sửa code & unit test Rust (chưa có lượt Wine F2):**
  - `rust/crates/kr-service/src/room/f2_special.rs` & `room_io.rs`:
    - `GE-BUG-002` (`Coloring`): không kết thúc ván sớm khi có người nổ bóng
      (`respawn: true`), trả `winner: None` (`Outcome::TimedDraw`) khi hòa ô
      thay vì xử Đội 0 thắng.
    - `GE-BUG-005` (`Rabbit`/`Hamster`/`Wriggle`): đếm điểm `CatchTick159` theo
      đội (`COMPONENT_TARGET_SCORE=20` cho `Rabbit`/`Hamster`), hết giờ chọn đội
      dẫn điểm hoặc hòa (`None`).
    - Sửa lỗi `non_zero_team` trong `compare_pair`: trước đây `pick_team_or_fallback(..., 1)`
      rơi nhầm về Đội 0 khi Team B mang swatch `3`/`5`/`6` (ảnh hưởng
      `Coloring`, `Capong`, `Bula`, `Rabbit`, `Hamster`, `Wriggle`).
    - `GE-BUG-006`: `ResultParticipant175.rank` (`1` thắng/hòa, `2` thua) thay vì
      `0`.
    - `GE-BUG-004` (`Baseball`/`Kart`): giữ fail-closed rõ ràng.
  - Unit tests: `f2_special` **13/13 PASS**, `f2_live_roomio_optin_tests` **3/3 PASS**,
    `f2_map_family_matching_covers_every_catalogued_family_map` **PASS**.

- **Wave 1 — 6 active items (`battle.rs`, `pickups.rs`, `room_io.rs`, `kr_pack_config.py`, `wine.py`):**
  - Thêm `Oxygen=144 (f160=1)`, `Potion=147 (f160=3)`, `Nitro=153 (f160=3)`,
    `Fuel=154 (f160=1)`, `HollowBomb=155 (f160=3)`, `CookieRoller=157 (f160=1)`
    vào `ItemUseKind` và `Policy::ReportDerivedFullGame`; unit test `pickups`
    **9/9 PASS**.
  - Build release duy nhất `local/runs/qa1224-wave12-pack/BoomServer-Linux.tar.gz`
    (`SHA-256 6f2a8b4e07934d42aa5f8d80186486172bfb97418b408bc034bdd4931aa4bf43`)
    và 6 gói item Forest07 dùng chung binary.
  - **2 ca `PASS` Wine thật:**
    - **`ITEM-HOLLOW-BOMB-RUNTIME` (`155`) — `PASS`:**
      `local/runs/qa1224-w1-hollow-r3/qa_report.json` (`SHA-256 69059360cde4…`),
      pickup `124`, `3/3` `127/sub0 kind=155`, lần nhấn thứ 4 phát `0` gói, icon
      giọt nước xanh (`x03 -> x02`).
    - **`ITEM-COOKIE-ROLLER-RUNTIME` (`157`) — `PASS`:**
      `local/runs/qa1224-w1-cookie-r3/qa_report.json` (`SHA-256 ec5aa03a4d5f…`),
      pickup `124`, `1/1` `127/sub0 kind=157`, nhân vật phát sáng vàng, ô item
      trống, lần nhấn thứ 2 phát `0` gói.
    - *Phạm vi:* kiểm chứng pickup, charge, exhaustion và hiệu ứng trực quan
      trên `Forest07`; chưa đo reset vòng 2/relogin.
  - **4 ca đã nhặt & render icon thật (`BLOCKED`, chờ điều kiện kích hoạt):**
    - `ITEM-POTION-RUNTIME` (`147`, `qa1224-w1-potion-r2`, `54e56ce6fa35…`):
      nhặt thật, hiện bình thuốc tím `x03 [Ctrl]` — cần debuff đang hoạt động.
    - `ITEM-OXYGEN-RUNTIME` (`144`, `qa1224-w1-oxygen-r3`, `fb1a309c2050…`):
      nhặt thật, hiện bình oxy `x01 [Ctrl]` — cần hazard ngập nước.
    - `ITEM-NITRO-RUNTIME` (`153`, `qa1224-w1-nitro-r3`, `c48010ea3677…`):
      nhặt thật, hiện bình nitro `x03 [Ctrl]` — cần đang cưỡi xe.
    - `ITEM-FUEL-RUNTIME` (`154`, `qa1224-w1-fuel-r3`, `bb7e0c8b3e50…`):
      nhặt thật — cần đang cưỡi xe.

### Lượt trước · sau chỉ đạo bỏ `PVE-HERO` và `VISUAL` · 24/12/2026

### Lượt trước · sau `GE-BUG-011` (Dragoni free) và `MAP-EARLY` · 24/12/2026

### GE-BUG-011 (mở Dragoni `3620176` miễn phí) & MAP-EARLY · 24/12/2026

Thực hiện theo chỉ đạo trực tiếp của chủ dự án trên gói
`local/runs/qa1224-dragoni-free-pack-r1/BoomServer-Linux.tar.gz` (SHA-256
`5f77a6d8ea12b7eee0eef9df517db8b59b6daa8b3238695c9e7799f242b79be2`, 834/834 tệp
khớp manifest).

- **`GE-BUG-011` (`P1`, Dragoni `3620176`, `0 Xu`) — `PASS`:**
  - Mở rộng `FxStockRecordPatch` trong
    `rust/crates/kr-wire/src/kr00967/f4_shop_mypage.rs` với
    `direct_buy_tab: Option<[u8; 2]>` (xóa cờ giới hạn `mid[7..11]` và
    `tail[6..10]`, đặt `tail[14]=1` và chuyển tab `[1, 7]`).
  - Trong `rust/crates/kr-service/src/account_serving.rs`, quảng bá mục
    `3620176` (`item_id=150151`, icon thật `Item/ItemPet004`, `PetType 4`) thành
    direct-buy `0 Xu` tại **`Trò chơi → Pet` (`[1, 7]`)**, giữ nguyên file gốc
    `server/shop-ssi1/fxstock2.ini`.
  - Report Wine thật: `local/runs/qa1224-gebug011-free-r8/qa_report.json`
    (SHA-256 `dbaa30ef2283dac804310e1fcf1c350f2a50f14629c9297f01c58d0310616a0f`,
    fixture `5118fc3bc8ee3ff24bf1a62e46ce95700574f4d1ef2bf3f90bb69e97e355f7c1`)
    -> **`PASS`**. Xác nhận thẻ `Dragoni · XU 0` trong `Trò chơi → Pet`, hộp
    thoại `MUA` (`Giá: XU 0`, `Thời hạn: +++++`), `C->S 506` trả
    `cash_spent=0, lucci_spent=0` (`Đã mua Dragoni.`), chiếu `PetType 4`
    (`pet_sys_id=150151`), chọn và trang bị thành công trong `Cá nhân`
    (`equipped=1`), không trừ tiền.

- **`MAP-EARLY` (`P1`) — `PASS`:**
  - Trên `coop_creator`, `rust/crates/kr-service/src/room_io/setup.rs` đã gửi
    `106 -> 110 -> 238/117/setup` ở `delay=0` (khóa bởi test Rust
    `coop_creator_gets_map_filter_with_initial_roster_only`), loại bỏ cửa sổ
    2s mở bảng chọn map rỗng trước đây.
  - Sửa `tools/qa/actions.py` chờ đúng nút `CHỌN BẢN ĐỒ` (`ai_controls`, đỗ
    chuột ngoài nút ở `(770, 457)`) trên frame đầu thay vì bấm mù khi `CA.exe`
    còn ở hộp thoại chọn chế độ, và ghi minh bạch
    `map-early-observation.json`.
  - Report Wine thật: `local/runs/qa1224-map-early-fix-r3/qa_report.json`
    (SHA-256 `f8fba438b3ade187d830bfb7a5e6d168a2f564caafea9ec01446b5fab523e25a`,
    obs `5766c134cc67367c2e51226178d7b0c6a1e5de0bb8c8e243cb06090b825efb88`,
    fixture `b5f9fd3fd2d79e5bfede46987997b9dc87a3463cdcccbcd8524449d131fc1bc2`)
    -> **`PASS`**. Ghi nhận trung thực `setup_event=37`,
    `picker_clicked_event=61` (`picker_clicked_before_setup=false`); mở đúng
    `ai_list` ngay lần bấm đầu, kiểm đủ 4 map AI và từ chối cả 2 map lạ.

- Kiểm tra tự động: `kr-wire` (`rewrite_fxstock_stream`), `kr-service`
  (`localized_stock_preserves_kr_cosmetic_layers_across_aliases`,
  `coop_creator_gets_map_filter_with_initial_roster_only`), `tools.test_run_qa`
  **68/68 OK**, `python3 tools/check_docs.py` OK, `git diff --check` sạch.

### Lượt trước · sau `GEAR-OWNER`, `ITEM-SENSOR-USE`, `ITEM-BOND-TRAP-RUNTIME` · 24/12/2026

### GEAR-OWNER, ITEM-SENSOR-USE, ITEM-BOND-TRAP-RUNTIME & GE-BUG-011 · 24/12/2026

Đã nhận bàn giao trực tiếp từ Codex (commit `d8c67335`) theo hướng A (đóng các
ca runtime khả thi trước khi dựng lại candidate hợp nhất), giữ nguyên mẫu số
209, không sửa bảng dữ liệu KR để ép PASS và không phát hành.

- **`GEAR-OWNER` (`P1`) — `PASS` (before & after):** Đã nối recipe `gear-owner`
  vào `tools/qa/cases.py` (`186 → 187` recipe) và chạy đối chiếu Shop tab
  `Nhân vật → Áo`, thẻ `Bộ Ánh Sao` (`kr-item-1602079`).
  - Before (`owns_character=false`):
    `local/runs/qa1224-gear-owner-before-r1/qa_report.json`
    (SHA-256 `86687f5c7a065029c85ddcb2d363e1efcfcd72633b3b020861c7d5aaa2817320`,
    fixture `062dc5ced551e401cdfd4ab9b877203f83605e71b46cf9bda71e5932bdaf79f4`,
    server `f8687692cab5…`, db `c2c55f003dc5…`) -> `PASS`.
  - After (`owns_character=true`, `kr-item-1601975` & `kr-item-1600387`):
    `local/runs/qa1224-gear-owner-after-r3/qa_report.json`
    (SHA-256 `84939fa40b20668a024993066805ad7bb5b2cdfb64385fc55c092bdde54ea184`,
    fixture `246aaa339e5a6bdf1c17e09faaab4d034de3ce344ae9cea30c9cc9403acad231`,
    server `f8687692cab5…`, db `95a07481a35c…`) -> `PASS`.
  - Diff pixel `008-A-shirt_tab_before_click.png` và
    `009-A-exclusive_modal.png`: `None` (`0 / 147,000` pixel ở 800×600). Phạm
    vi: chỉ kiểm luồng mở thẻ & hủy mua (`cancel-only`), không trừ tiền/ghi
    DB; DB after pre-seed `kr-slot-t16-153/154` vì server tự auto-equip khóa
    nhân vật `cat=16` khi đăng nhập.

- **`ITEM-SENSOR-USE` (`P1`) — `PASS`:** Thay stub `BLOCKED` trong
  `tools/qa/wine.py` bằng kiểm chứng tự động đầy đủ cho `Game/Sensor`
  (`kind=124`, tham chiếu KR `boom-re/decomp/item_kinds.json` `f160=6`,
  `f184=[30000,5000,0,0,0]`).
  - Report: `local/runs/qa1224-item-sensor-pass-r4/qa_report.json`
    (SHA-256 `7e2f309ee0b989c011ad5eb8b74f14f8146594ec3b64e0f6eb3ce9c4480d3114`),
    observation `ITEM-SENSOR-USE/1/sensor-observation.json`
    (SHA-256 `8f9a783fa383654f98e5156ac69916d9155ee1d75dfc210f9d2dd212c0170b24`),
    server `ccf5c105f6dc…`, db `62215e10ea7d…`.
  - Đạt 5/5 check: `all_six=true` (6× `127/sub0 kind=152`),
    `preview_active=true` (`active_bomb_118_count=1`,
    `active_guest_grid_011=196` vs `active_host_grid_011=0` theo bộ lọc màu ô
    cảnh báo bỏ mũi tên xanh cyan cục bộ), `preview_expired=true` (sau 30s:
    `0` vs `0` ở `(0,11)`, `283` vs `283` ở `(0,12)`), `peer_local_only=true`
    (`peer_sensor_packets_after_activation=[]`), `exhausted_ok=true` (lần nhấn
    thứ 7: `after_six_sub0_kind152=[]`).

- **`ITEM-BOND-TRAP-RUNTIME` raw Bond probe (`P1`) — `BLOCKED` hiện hành:** Bổ sung chế độ
  opt-in `semantic_oracle.bond_trap_self_probe` trong `tools/qa/wine.py` cho
  `Item/ItemBond` (`kind=224`, `f160=3`) trên `Forest07`.
  - Report: `local/runs/qa1224-item-bond-pass-r4/qa_report.json`
    (SHA-256 `4b96bd4abe70bb4bb5903426e481bebbdfcbadc223ea75931a828f5cff2482a4`),
    observation `ITEM-BOND-TRAP-RUNTIME/1/bond-trap-observation.json`
    (SHA-256 `bb40238bb728f3b89e983d0132de431acfc5f88cf7419b1c1d40610f25210bc6`),
    fixture `282b0158cb5599c614170c1f4c5b6ef8495bd0248b39b0cea18b7a34e6135c91`,
    server `ee738f06b3c5…` (`BoomServer-Linux-bond-qa-only-r6.tar.gz`), db
    `62215e10ea7d…`.
  - Đạt 8/8 check: `place1_ok=true` (`139` + `127/sub0 kind=224`),
    `dup_blocked=true` (`dup_139=[]`), `web_visible_both=true` (`224` vs `224`
    px), `trigger_126_ok=true` (`opcode 126`), `web_cleared=true`
    (`web_guest_111_on=29` px viền găng trắng), `effect_visible_both=true`
    (debuff chậm tím `1490` vs `1490` px), `expired_ok=true` (`t=9.98s: 1731px`,
    `t=10.30..11.60s: 0px`, 5 frame liên tiếp sạch, `expired_at_s=11.6`),
    `charges_exhausted=true` (`use2`/`use3` đủ `139`+`127/sub0 kind=224`,
    `use4_empty=[]`).
  - **Giới hạn phạm vi:** Chỉ phủ `Bond (224)`; chưa kiểm `Trap (225)` vì điều
    kiện kích hoạt dương tính của `Trap (225)` trong record
    `f1b-ctrl-group11-wine` chưa xác định. Vì acceptance đăng ký cả Bond/Trap,
    verdict hiện hành giữ `BLOCKED`.

- **`GE-BUG-011` (`P1`, Dragoni) — giữ `BLOCKED` / nguyên nhân gốc đã rõ:**
  Quét toàn bộ 8.165 dòng stock trong `server/shop-ssi1/fxstock0..3.ini` không
  có dòng Dragoni (`item=150151`) nào là direct-buy (`meta[7]=0, flags=0`).
  Lượt runtime `local/runs/qa1224-gebug011-dragoni-3620176-r1/qa_report.json`
  (SHA-256 `099ae4d1c14c1058d468616cb2336d9d74fbace944ecc39998d8bee55cd4a81f`,
  fixture `b76eb6cebfb37a27bf8f3d73035279ce21f11dcb7a00be453408eef7aaa5751a`,
  server `f8687692cab5…`) xác nhận mục `3620176` tại `Đề xuất → VÀNG` `(0,5)`
  hiển thị nút `MUA` bị khóa và không có giá. Không vá bảng Shop giả để ép PASS.

- **`PVE-HERO` (`P1`) — tạm hoãn:** Theo chỉ đạo chủ dự án (ROI thấp), giữ
  nguyên ở trạng thái `NOT TESTED` sau commit `d8c67335`.

- Kiểm tra offline: `PYTHONPATH=tools python3 -m unittest tools.test_run_qa -q`
  đạt **68/68 OK**, `python3 tools/check_docs.py` đạt (318 tệp, 9.185 liên kết),
  `git diff --check` sạch.

### PVE-HERO current-package fixture gate · `qa1226` · 24/12/2026

Sau triage open P1, đã kiểm archive QA-only hiện hành
`local/runs/qa1224-gebug008-stageclear-pack-r1/BoomServer-Linux.tar.gz`
(SHA-256 `f8687692cab5fdbb88cdaf67883028f9e24c0b3633a62dc93bacd23519eb1e73`)
và thêm gate package `require_pve_hero_fixture`. Catalog report
`local/runs/qa1226-pve-hero-fixture-r1/catalog.json` (SHA-256
`a05ef0dd555a0118f366b7720d0b892be1133269adec2207978b1d089231757a`) đạt
373 map geometries, 8.165 stock rows và không có lỗi. `CAhero01` được ghim
đúng code 94, lưới 15x13, 8 spawn và geometry `PASS`; receipt
`fixture-receipt.json` có SHA-256 `1ec1a8aaf4ff5e62a3c9b172cb1418f91a8f31190cb78d960bc242a1f9487662`.
Regression `test_pve_hero_current_fixture_gate_pins_map_identity` PASS cùng
bộ `tools.test_run_qa` 60/60.

Gate này loại bỏ blocker package/fixture cho bước tiếp theo nhưng không tạo
recipe hoặc mở Wine: các nguồn F3 vẫn để `kr_wire_route`, `trigger_execution`,
`monster_ai`, `rewards` ở `unknown`, và chưa có oracle authoritative cho
objective, target set, completion trigger hay settlement/relogin của CAhero01.
`PVE-HERO` vì vậy tiếp tục `NOT TESTED`; không suy PASS từ room entry, map
profile hoặc static script. Mẫu số giữ 209, raw run cũ giữ nguyên và không
phát hành.

Lượt tooling `qa1224-pve-hero-static-r3` bổ sung kiểm cặp payload/sidecar của
package: map `CAhero01` phải là code 94, lưới 15x13, đúng 8 spawn và 195 ô;
`CAhero01.rules.json` phải cùng kích thước, đủ 195 terrain kinds và trỏ đúng
`payload_sha256` của map. Regression `test_pve_hero_fixture_gate_pairs_map_and_rules_sidecar`
và toàn bộ `tools.test_run_qa` đạt 63/63. Readiness report
`local/runs/qa1224-pve-hero-static-r3/readiness.json` có SHA-256
`fb3bd8ffe3988caa244590e4a9f3919edb8e8102014989f11275526b5b6f0828`;
payload/sidecar lần lượt `e43c7e05…` và `48823d00…`, với hash nội tại map
`31e6d216…`. Đây là kiểm định danh tính fixture đã loại bỏ blocker sidecar;
không làm rõ objective, target set, completion trigger hoặc settlement, nên
runtime vẫn mở và chưa có recipe/Wine. Inventory vẫn giữ 209 đăng ký, 186
recipe, 196 đã test, 191 PASS, 5 FAIL và 13 NOT TESTED; không phát hành.

### PVE-HERO recipe-admission regression · `qa1224-pve-hero-admission-r1` · 24/12/2026

Đã nối `require_pve_hero_fixture` vào đường `require_maps("pve-hero", ...)`.
Trước đây một recipe tương lai chỉ cần thấy tên `CAhero01` là có thể mở Wine,
trong khi mã map, kích thước, spawn hoặc cờ hình học bị sai vẫn lọt qua. Regression
`test_pve_hero_recipe_admission_rejects_wrong_geometry` kiểm bốn trường hợp sai
và giữ fail-closed; cùng `tools.test_run_qa` đạt **67/67**, `check_docs.py` đạt.
Readiness report hiện hành ở
`local/runs/qa1224-pve-hero-admission-r1/readiness.json` (SHA-256
`fb3bd8ffe3988caa244590e4a9f3919edb8e8102014989f11275526b5b6f0828`), với
`CAhero01` code 94, 15x13, 8 spawn, 195 ô, 119 placement và sidecar hash
`31e6d216…` khớp. Đây là blocker admission/package đã được loại bỏ; không phải
oracle gameplay. Bốn phần semantic `objective`, `target_set`,
`completion_trigger` và `settlement_and_relogin` vẫn unknown, nên không thêm
recipe và không mở Wine. Quyết định `decision.json` có hash
`12a2f3bdb44c7fd3d8cbde7260885aefd928c472a9f2f9d89d019efd3bb7c0cb`.
Mẫu số 209, raw run cũ giữ nguyên và không phát hành.

### ITEM-BOND-TRAP-RUNTIME fixture/oracle gate · `qa1231` · 24/12/2026

Đã chuyển mục tiêu tiếp theo sang `ITEM-BOND-TRAP-RUNTIME` vì có archive
QA-only và route Forest07 bounded đã pin. Tool mới `tools/qa/item_oracle.py`
kiểm schema metadata, cờ `qa_only`, placement `Item/ItemBond` tại (1,11),
fixed floor `[11,1,224]`, hidden floor `[11,3,69]`/`[11,4,69]`, hash manifest
và archive r6; đồng thời đối chiếu record KR group11 đã xác nhận packet 139,
127/sub0 kind 224 và trigger/response quan sát được. Regression mới cùng
`tools.test_run_qa` đạt 64/64.

Readiness report `local/runs/qa1231-item-bond-readiness-r1/readiness.json`
(SHA-256 `b977d7d7990063b6dcaa088f959e4a0c7d5293a21f6bf1ab3e572b13fc911061`)
đặt `fixture_status=PASS` nhưng `runtime_ready=false`. Oracle KR còn thiếu
`trigger_and_capture`, `effect_and_bomb_interaction`,
`expiry_and_charge_consumption`, `peer_visible_effect` và
`round_reset_and_relogin`; vì vậy không thêm recipe hoặc mở Wine, không tạo
semantic PASS từ packet. `ITEM-BOND-TRAP-RUNTIME` giữ FAIL lịch sử/ca mở, raw
không bị ghi đè. Inventory vẫn 209 đăng ký, 186 recipe, 196 đã test, 191 PASS,
5 FAIL, 13 NOT TESTED; không phát hành.

### GE-BUG-001/002 Coloring readiness gate · `qa1231` · 24/12/2026

Đã ghim contract golden `GE-MODE-036` (`CColoringComponent`, room mode 36,
game type 149, respawn bắt buộc) với hai map đại diện trong catalog package
hiện tại: `Coloring01` code 213 và `Fm_Coloring03` code 301, đều geometry
15x13 với 4 spawn. Tool mới `tools/qa/f2_coloring.py` từ chối thiếu map,
sai mã/kích thước/spawn hoặc golden sai identity; regression mới cùng
`tools.test_run_qa` đạt 65/65.

Readiness report `local/runs/qa1231-f2-coloring-readiness-r1/readiness.json`
(SHA-256 `ce381cdc5b06ec8582cee9878070e9e124bf9ece1a3ce43b9a91f4c9cdd9936a`)
đặt `static_fixture_status=PASS` nhưng `runtime_ready=false`. Bốn oracle còn
thiếu là `respawn_after_bomb`, `paint_block_obstacle`,
`tile_score_and_timeout_tie` và `result_reward_and_relogin`; vì vậy chưa thêm
recipe hoặc chạy Wine cho `GE-BUG-001`/`GE-BUG-002`, không suy semantic PASS từ
map presence, packet layout hoặc evaluator tĩnh. Inventory vẫn 209 đăng ký,
186 recipe, 196 đã test, 191 PASS, 5 FAIL, 13 NOT TESTED; không phát hành.

### ITEM-SENSOR-USE fixture/oracle gate · `qa1231` · 24/12/2026

Mở rộng `tools/qa/item_oracle.py` để kiểm fixture Sensor độc lập: metadata
`qa_only`, placement `Item/ItemSensor` tại (1,11), fixed floor
`[11,1,152]`, hidden floor và sáu hash manifest/archive; fixture phải trỏ đúng
archive `BoomServer-Linux-sensor-qa-only-r5.tar.gz`. Readiness report
`local/runs/qa1231-item-sensor-readiness-r1/readiness.json` (SHA-256
`af49a37fb9ad4e40da1e4a22c21a26fa957e55ec205d9cba91b7a78c550707d3`) đặt
`fixture_status=PASS`, xác nhận pickup `124` và sáu activation
`127/sub0 kind=152`, nhưng `runtime_ready=false`.

Oracle còn thiếu `activation_effect`, `duration_and_expiry`,
`charge_consumption`, `peer_visible_effect` và `round_reset_and_relogin`; do
đó không retry Wine chỉ để tạo thêm packet và không chuyển
`ITEM-SENSOR-USE` khỏi FAIL lịch sử/ca mở. Regression mới cùng
`tools.test_run_qa` đạt 66/66. Inventory vẫn 209 đăng ký, 186 recipe, 196 đã
test, 191 PASS, 5 FAIL, 13 NOT TESTED; raw evidence và no-release policy giữ
nguyên.

### F2 Baseball/Kart fail-closed guard · `qa1226` · 24/12/2026

Kiểm tra tiếp `GE-BUG-004` cho thấy `room/f2_special.rs` còn gom
`Baseball` và `Kart` vào nhánh `Capong`, có thể phát `CapongSync353` và chấm
điểm theo biên 3 điểm của Pong nếu đường opt-in bị gọi. Điều này trái golden
`docs/qa/golden/game-modes.json`, trong đó Baseball phải có objective riêng và
FAIL khi dùng Capong wire. Đã sửa đường opt-in để hai mode này từ chối rõ ràng
(`F2 Baseball/Kart runtime authority is not captured`) trước khi tạo round;
mọi nhánh seed, input, timeout và settlement Capong cũng không còn nhận chúng.
Regression Rust
`baseball_and_kart_fail_closed_before_capong_packets` PASS (1 test, 741 test
khác bị lọc). Đây là guard an toàn tĩnh, không phải runtime nghiệm thu;
`GE-BUG-004` vẫn `NOT TESTED` vì chưa có capture KR hiện hành cho lap/baseball
objective, result và reset. Không mở Wine, không đổi mẫu số 209 và không phát
hành.

### MAP-EARLY transition guard · `qa-next-map-early` · 24/12/2026

`MAP-EARLY` được chọn vì có fixture package hiện hành và bộ ảnh picker `ai501`
đã ghim. Đã sửa runner để chờ `ai_list` trong cửa sổ trước
`native_tls_room_setup_written`; nếu setup đến trước thì trả lời rõ
`missed early picker window` và giữ ca `BLOCKED`, thay vì để timeout UI bị ghi
thành FAIL. Hai regression Python mới kiểm cả nhánh setup thắng và nhánh picker
đến trước; toàn bộ `tools.test_run_qa` đạt 62/62.

Wine r1 bị dừng trước client do tự khóa lồng nhau (`[Errno 11]`), report
`cf2a92b521121abad6571ae11908c6ff1b27c272a928c0035dbc0d82078fce21`. Lượt r2
dùng khóa nội bộ của runner, CATALOG PASS (373 map, 8.165 stock), nhưng runtime
ghi đúng `native_tls_room_setup_written` trước AI picker và `MAP-EARLY BLOCKED`;
report `f6ecf519b8ddea93ec90cd271e009c0010169b7e298cc474750e15ded449b731`,
events `1a64636cb8c3d50af325d7e882740aa5324ab12fd3912cd939528ecc82d25352`,
raw Rust events `b9251cbf197c9eb7956212f7150932adb0c19c26d7a16508b69358f8c80db0c1`.
Archive hiện hành có hash `f8687692…`, fixture `4aea9393…`, refs `8b3c8737…`.
Không có preview hoặc selection semantic nào được chấm; `MAP-EARLY` vẫn giữ
FAIL lịch sử và verdict mở hiện tại do thiếu native timing path. Mẫu số giữ 209,
raw r1/r2 được giữ nguyên và không phát hành.

### PVE-HERO static fixture gate · `qa1224` · 24/12/2026

Đã chọn `PVE-HERO` làm ca Monster/map P1 kế tiếp và chạy kiểm tĩnh có giới
hạn, không mở Wine vì acceptance semantic chưa đủ. Tool
`tools/qa/pve_hero.py` giờ đối chiếu census KR, F3 catalog/matrix, probe
`r5d-f2modes/CAhero01` và probe plan `f3-wine-probe-plan.json`; report mới
`local/runs/qa1224-pve-hero-static-r2/readiness.json` (SHA-256
`9295572b501a907ab60139beea65688a14fa9135835a695a5c771c187c4d5e8c`).
Regression `test_pve_hero_static_gate_keeps_missing_semantics_explicit` PASS.

Report ghim map exact/scripted `CAhero01`, kích thước `15x13`, 8 spawn, 23
dòng drop, mã map `94` và room-start runtime `ok`, đồng thời nhập acceptance
chính thức: `authority_status=unknown`, `wire_status=pending_wine_capture`,
blocker `authority_status_not_confirmed` và `wire_status_not_captured`. Đây
là tooling regression loại bỏ điểm mù khi đọc plan; nó không tạo oracle gameplay.
Bốn phần semantic vẫn thiếu là `objective`, `target_set`,
`completion_trigger`, `settlement_and_relogin`, nên không thêm recipe hay chạy
Wine và không chuyển `PVE-HERO` thành PASS/FAIL. Quyết định giữ `NOT TESTED`
nằm ở `local/runs/qa1224-pve-hero-static-r1/decision.json`; inventory audit
cùng lô vẫn là 209 đăng ký / 186 recipe / 196 đã test / 191 PASS / 5 FAIL /
13 NOT TESTED. Chỉ mở recipe khi có target list, điều kiện hoàn tất, wire
receipt và kết quả thắng hoặc thua sau relogin trên đúng package.

### F2 objective/settlement readiness gate · `qa1225` · 24/12/2026

Đã chọn nhóm F2 P1 kế tiếp sau PVE-HERO và chạy regression tĩnh cho
`GE-BUG-004`, `GE-BUG-005` và `GE-BUG-006`. Tool mới
`tools/qa/f2_modes.py` đối chiếu census KR với F2 mode catalog và hai nguồn
authority đang ở trạng thái `static_complete_runtime_pending`; report
`local/runs/qa1225-f2-mode-readiness-r1/readiness.json` (SHA-256
`cc632532b94caf817e9230cd2d1c13b81c4cfb26ada3a0a6a4ef71fbd72466d5`).
Regression `test_f2_mode_readiness_pins_representatives_without_runtime_pass`
PASS.

Các map đại diện đã được ghim để tạo fixture tiếp theo: `Baseball03` code 21
(8 spawn), `Kart02` code 426 (4 spawn), `Rabbit01` code 920, `Hamster01` code
355 và `Wriggle01` code 1115 (8/8/4 spawn); cả năm đều exact 15x13 và có
trong catalog. Report đồng thời ghi rõ hai blocker chung:
`current_qa_fixture_not_pinned` và
`authoritative_objective_or_settlement_oracle_missing`. Vì vậy không thêm
recipe, không mở Wine và không đổi verdict; các capture r29/r32 và probe F2
cũ chỉ là nguồn tham chiếu khác build. Cần fixture QA-only của package hiện
tại cùng oracle hoàn tất mục tiêu, kết quả từng người, thưởng và reset/relogin
trước khi chạy bounded runtime. Mẫu số vẫn 209 và không phát hành.

### Open-P1 triage after `91b26d1b` · 24/12/2026

Đã đọc lại inventory và toàn bộ open-ID audit sau commit `91b26d1b`. Lô này
không mở Wine vì chưa có ID P1 nào đồng thời có **fixture thật** và **oracle
semantic KR có thẩm quyền**. Quyết định được ghim tại
`local/runs/qa1224-open-p1-triage-r1/decision.json` (SHA-256
`13581a807dcc0c4c777c20e8ed50cd38a767897b85e99a24092a6c65d60189f3`) cùng
inventory audit (SHA-256
`7db354df01a2a517644638a69e6ba3e541e073fdb3ac1cdd5705186afefc7e44`).

`ITEM-SENSOR-USE` có fixture `ccf5c105…` nhưng chỉ quan sát được sáu lần kích
hoạt; thời hạn, hết hạn, hiệu ứng hiển thị, chiếu peer và reset chưa có oracle.
`ITEM-BOND-TRAP-RUNTIME` có fixture `ee738f06…` và tuyến di chuyển bounded,
nhưng bằng chứng KR hiện chỉ ghim placement/route; trigger, effect, expiry,
charge và peer view vẫn unknown. Không lặp hai ca này chỉ để tạo thêm packet.
`GE-BUG-011` thiếu offer Dragoni có giá; Oxygen/Nitro/Fuel/Hollow thiếu mode hoặc
fixture hợp lệ; các ca F2, `GEAR-OWNER`, `PVE-HERO` và `VISUAL` thiếu SKU,
objective, ownership hoặc desktop oracle tương ứng. Regression matcher
`GE-BUG-001` là kiểm tĩnh và không được dùng làm semantic PASS.

Kết quả triage: **không chọn ca chạy mới**, không đổi verdict và không tăng mẫu
số 209. Mọi raw run trước đó được giữ nguyên. Bước tiếp là bổ sung một fixture
thật cùng oracle semantic độc lập cho một ID trên trước khi mở Wine; không phát
hành/Open Beta.

### F2 Coloring oracle/fixture triage · 24/12/2026

Theo yêu cầu kiểm lại `GE-BUG-001` và `GE-BUG-002`, đã đối chiếu golden
`docs/qa/golden/game-modes.json` (SHA-256
`909a555994b3fcde03c21ed111698ab77cbcec35ca3c6737054eda4e4e814219`) với
catalog và bằng chứng KR F2. Catalog gói hiện tại có geometry PASS cho
`Coloring01` (code 213) và `Fm_Coloring03` (code 301), nhưng đây chỉ là dữ liệu
map. `f2-core-modes-win-rules-re.json` (SHA-256
`9bac562543c289e31ef8696d7423c7c3de99d9f87cd0636ce537dad9f5bc87e7`) ghi
`static_complete_runtime_pending` và nêu rõ score authority/win còn unknown;
`f2-result175-and-score-banner-re.json` giữ unknown cho winner/draw, score,
EXP/Lucci và reset. `f2-special-mode-inround-wire-re.json` chỉ xác nhận layout
packet tĩnh, không xác nhận server emission hoặc luật semantic.

Fixture `local/runs/p111-coloring-mode36/fixture-receipt.json` là
`emu_choice` candidate trên server `8fe1301b`; preflight chỉ kiểm service health
và các capture cũ dừng ở room-start/packet observation. Nó không ghim route
hai client để tự nổ bóng, phá khối sơn, đếm tile, timeout/tie hoặc receipt
settlement trên archive schema-19 hiện tại. Vì vậy chưa đủ oracle/fixture để
mở Wine hay gắn recipe cho hai ID; cả `GE-BUG-001` và `GE-BUG-002` vẫn
**NOT TESTED**, không suy PASS từ room entry, opcode hoặc static map presence.
Quyết định và hash đầy đủ nằm ở
`local/runs/qa1224-f2-open-p1-triage-r1/decision.json` (SHA-256
`4bda6331fc1bdf59d23e036e08d91c512eabd1466218d775b118563a35237e7d`), inventory
audit ở cùng lô (SHA-256
`7db354df01a2a517644638a69e6ba3e541e073fdb3ac1cdd5705186afefc7e44`). Mọi raw
run F2 cũ được giữ nguyên.

Để ngăn regression admission tĩnh khi fixture mới được ghim, đã thêm
`Fm_Coloring03` (301, scripted, 4 spawns) vào regression
`map_profile_loads_verified_f2_probes` trong
`rust/crates/kr-service/tests/map_profile_f2f3_probe_tests.rs`. Đây chỉ là
kiểm profile map; không đóng verdict runtime. Kiểm bị ảnh hưởng chạy PASS sau
thay đổi; không tạo recipe Wine và không phát hành.

### GE-BUG-009 bounded AI/Monster dispatch · `qa1224` · 24/12/2026

Đã thêm recipe `gebug009` cho ID hiện có, không tăng mẫu số 209. Oracle được
ghim từ refs `ai501-refs.json` (SHA-256
`8b3c87370b75848d1d6f392b36405d7cbb50f0e49d8fce29afb2328a77f84186`): AI
opponent row/map `ai_opponents`/`ai_forest`, Monster preview `preview_MonPen01`
và roster event trên hai client. Fixture riêng
`local/runs/qa-fixtures/qa1224-gebug009-current.json` có SHA-256
`4aea939337b6346eadfd77826c068118c59cbd7d83f2910ae993f97abb59c0c5`, dùng
DB schema-19 `c2c55f00…`, client `1cec7ae3…` và archive QA-only
`local/runs/qa1224-gebug009-pack-r1/BoomServer-Linux.tar.gz` SHA-256
`f8687692cab5fdbb88cdaf67883028f9e24c0b3633a62dc93bacd23519eb1e73`.

Lượt authoritative `qa1224-gebug009-current-r7` chạy Wine thật trong
`unshare -Urn`; CATALOG PASS với 373 map geometries và 8.165 stock rows.
AI Battle ghi 2 bot placements, cùng nhận trên 4 streams (`196`/`159`),
và ảnh UI khớp hàng đối thủ/map AI. Sau khi mở phiên sạch, Monster `MonPen01`
ghi 10 delegations mỗi seat, không có object bổ sung (`roster.json` PASS).
Report SHA-256 `b750fd763614f000f44045425f9d7449e47b987fe743b108369e92b7c61d0fc0`,
events `78dde2ae16850cbfeea26546d469d1da78edf0013245d1b986677debbadfc8`,
AI proof `bd597878c4844a8331b47519bb212a6fe14df5bcffd1655a783630ae9d83fb13`
và Monster proof `62236aab6e8e105ce03e01417de9d52ebb30c792dc82b559a94671763a151d19`.
Verdict **PASS** trong đúng bundle này. Result/award panel không được tuyên bố
vì package chuyển về phòng trước crop panel; phạm vi PASS chỉ là dispatch UI,
AI placement/peer delivery và Monster roster. Các raw r1–r6 (lock lồng nhau,
panel timing, teardown, state-delta và paired-preview harness) được giữ nguyên;
không retry PASS khác hash và không phát hành/Open Beta.

### GE-BUG-008 StageClear packaging fix · `qa1224` · 24/12/2026

Đã sửa commit `e981212e07b59afae0ecf945d47c632ebb2da391`: full-game pack giờ
ghi `stage_clear_maps` **chỉ** khi catalog có đủ hai map và đúng mã đã được ghim
qua runtime `MonWarsBBR (774) → MonGolem01 (501)`, với `boss_object_id=0` và
HP `10 → 1`. Codex tự duyệt quyết định oracle/fixture này theo bằng chứng đã có
và ghi lại tại `local/runs/qa1224-stageclear-pack-r1/decision.json` (SHA-256
`5323677fe6478f4c279ba6c2b7bca72655caeddb64d96aacdb0fbe0a16cf9e49`). Không
suy ra các chuỗi Monster khác; nếu thiếu map hoặc mã không khớp thì không phát
`stage_clear_maps`. Regression `tools/test_kr_pack_config.py` 34/34, toàn bộ
`tools.test_run_qa` 56/56 và Rust StageClear 5/5 đều PASS. Đây là sửa packaging,
chưa nâng verdict runtime: cần build archive mới rồi chạy Wine hai client để
kiểm anger phase, `196 → 175 → 180`, chuyển màn và relogin. Candidate exact và
mọi FAIL/BLOCKED lịch sử giữ nguyên; mẫu số vẫn 209.

### GE-BUG-008 StageClear runtime · `qa1224` · 24/12/2026

Đã nối `GE-BUG-008` vào recipe bounded `pve-boss` hiện hữu; registry vẫn giữ
209 ID, recipe tăng từ 184 lên 185. Archive QA-only được tạo từ HEAD hiện tại,
không phải gói phát hành: `local/runs/qa1224-gebug008-stageclear-pack-r1/BoomServer-Linux.tar.gz`
(SHA-256 `f8687692cab5fdbb88cdaf67883028f9e24c0b3633a62dc93bacd23519eb1e73`,
manifest `b1320586f1945769db09ce6277a9aee69f5ec396ac2f8396e7d6eb6fba9c93b3`).
Fixture schema-19 là `qa1224-pve-mobs-current-r1.json` (SHA-256
`6baa517534fcddc21cf6f3b5d956bff4a238261314b426993bf9bcf3c4f4e0b4`), client
`1cec7ae3…`, refs `monster456-refs-pve-r1`.

`qa1224-gebug008-stageclear-current-r2` đạt **PASS** cho cả `GE-BUG-008` và
`PVE-BOSS` trên Wine thật hai client trong `unshare -Urn`. CATALOG đạt 373 map
geometry và 8.165 stock rows. Mỗi ca ghi đủ 10 hit Boss trên object `0`, ảnh
HP hai phía, và hai stream `205 → 600 → 198` chuyển từ `MonWarsBBR (774)` sang
`MonGolem01 (501)`; `boss-semantic.json` có SHA-256
`2a4d13cfb76c29fe3851ca1ab92318855a268f799e6a67c6ebb631ebdb1fe52d`. Report
SHA-256 là `71f25020265b5450a8c7da32afbac69f3cb4482234ca12e13c015594124e0f2a`,
events của `GE-BUG-008` là `bf5bb706b1132c41ce6e32dd75813e61831631b0d5849b1253bab7510f9ced8d`;
events của `PVE-BOSS` là `cb981db67b7597736f09689dc67cd67e9f5ad81e2702c45335a3db8ad23fc471`.

Recipe này dừng có chủ ý tại Golem handoff sau khi xác nhận StageClear và thoát
về sảnh; nó chưa chấm đủ 18 Golem, settlement thắng/thua hoặc relogin. Vì vậy
verdict PASS chỉ đóng hành vi Boss HP/phase/StageClear đã đo trên đúng hash này,
không suy ra full victory hay phát hành/Open Beta. Lượt r1 bị BLOCKED do lock
harness lồng nhau được giữ nguyên tại `qa1224-gebug008-stageclear-current-r1`.

### GE-BUG-011 package preflight follow-up · `qa1224` · 24/12/2026

Đã chạy preflight bounded với fixture Dragoni schema-19 hiện có. Archive thử
`local/runs/qa1217-v13-package/LANBoom-Linux.tar.gz` thiếu
`pack-data/manifest.json`, nên không đủ pin để mở Wine hoặc chấm giao dịch.
Sau khi sửa harness, `qa1224-gebug011-current-r3` ghi rõ `CATALOG BLOCKED`
(`server archive missing pack-data/manifest.json`) và `GE-BUG-011 BLOCKED`
(`package failed preflight`), không còn khởi động client khi catalog bị chặn.
Report giữ tại `local/runs/qa1224-gebug011-current-r1/` (lỗi harness cũ) và
`local/runs/qa1224-gebug011-current-r3/` (phân loại đúng); không đổi verdict
tích lũy và không suy ra gameplay. Regression `test_catalog_missing_manifest_is_a_package_blocker`
đạt cùng bộ kiểm 56/56. Bước tiếp theo chỉ chạy lại khi có archive chứa
manifest đã pin; không retry package này mù.

### GE-BUG-008 static Boss authority audit · `qa1224` · 24/12/2026

Đã chạy regression Rust cho `MonWarsBBR`: `WARS_HP = 10`, spawn tại `(6,6)`
và selector Boss `3/1` đều khớp dữ liệu KR; hai test spawn và StageClear liên
quan PASS. Đây chỉ là kiểm tra code/static authority, không đóng
`GE-BUG-008` runtime: vẫn thiếu recipe Wine để đo phase anger và chuỗi
StageClear trên hai client. Không suy PASS runtime từ test Rust.

### MAP-EARLY timing triage · `qa1224` · 24/12/2026

Đã đối chiếu lại fixture cũ và chạy bounded với server
`local/runs/qa1222-tournament-bind-v2.tar.gz` (SHA-256
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`), client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`ec329ee21157893c2708f9d32b72ac376689eabb02791903296fab9f1b064eed`, refs
`5c4131990f5b987195071098bae826f67bda0f04c7782c48e7e7a3d5c49ca8ac`, fixture
`qa1223-map-early-current.json`. Preflight catalog PASS: 373 map geometries,
8.165 stock rows; `ai_list`/login/lobby/choose refs đủ.

`r10` vẫn **BLOCKED harness** vì `room_setup_written` đến trước click picker
(report SHA-256 `70c82bfecebf9cf8380b6c7dca20fe543268f5a1d7756d03563a50dab74ebc9f`,
events `a478632793b26c431017224063e48a4b26983690cb0d2ae900d169d41401fbdb`).
Hai thử nghiệm timing bounded `r11` và `r12` được giữ nguyên với report lần
lượt `9bb3ebb44b78acaf574ee9c2f07332575a037263377974bf79688b2d49f58562` và
`1c7acaed0f6e6d2f24a7fa2e641acf266f48b7920fb31ec09f7ae90c4f4f007c`:
click sau marker 585 vẫn chỉ tạo packet 96 sau `room_setup`, còn click sớm
hơn bị bỏ qua (`expected ai_list`). Đây là giới hạn route/client đã tái hiện,
không phải lỗi gameplay. Không tiếp tục retry MAP-EARLY cho tới khi có client
picker route hoặc oracle timing mới; giữ FAIL/BLOCKED lịch sử, không chuyển
thành PASS từ ảnh/packet riêng lẻ. Runner đã được hoàn nguyên về hành vi ổn
định trước thử nghiệm; regression `test_early_create_does_not_wait_for_room_reference`
vẫn PASS.

Đợt này: 0 ID PASS mới, 0 blocker gameplay giải quyết, 2 lượt retry có lý do
để phân loại harness và 1 preflight/runtime kiểm tra fixture; mẫu số vẫn 209,
coverage tích lũy giữ 189 PASS / 5 FAIL / 0 BLOCKED / 0 FLAKY / 15 NOT TESTED.
ID mở không đổi. Bước kế tiếp là chuyển sang một ID độc lập có fixture/oracle
đầy đủ; không lặp MAP-EARLY cùng route này.

### BOT-PREFERENCE bounded runtime · 24/12/2026

Đã bổ sung recipe `bot-preference` và regression `test_bot_preference_has_bounded_runtime_recipe`; mẫu số không đổi. Lượt r1 bị BLOCKED vì gọi Wine ngoài `unshare -Urn`, r2 phát hiện golden phòng không phù hợp lobby, r3–r4 xác định chat command phải chạy trong waiting room, r5–r7 sửa timing/async writer lock, r8 giữ đúng giá trị nhưng audit nhầm EOF của client cố ý relaunch. Các lượt trước được giữ nguyên.

Lượt authoritative `qa1224-bot-preference-current-r9` chạy Wine thật dưới `unshare -Urn` trên server archive F6 (`qa1220-f6-stage/BoomServer-Linux.tar.gz`), client hash `1cec7ae3…`, fixture `qa1220-f6-stage/fixture.json`, DB disposable schema-19. Ca tạo phòng Forest07, ghi `/bot match off`, giữ `BEGIN IMMEDIATE` trên `accounts.sqlite.bot-preferences.sqlite` để buộc `/bot match on` thất bại, xác nhận preference vẫn `false` trước khi mở khóa, rời phòng, relaunch/relogin và đọc lại `false`; inventory/wallet không đổi. Ảnh phản hồi, snapshot sidecar và relogin nằm tại `local/runs/qa1224-bot-preference-current-r9/BOT-PREFERENCE/1/`. Report SHA-256 `c6f5b859554a739f9180486ff6fa806f0952cc68d203c2425bcba623a236c961`. Verdict **PASS** trong đúng bundle này; không suy rộng sang candidate exact khác hash.

Đợt này: 1 ID test lần đầu, 1 PASS mới, 0 blocker gameplay; 1 regression runner chạy vì bổ sung recipe và 1 lifecycle filter chạy vì relaunch có EOF hợp lệ. Coverage hiện hành: 209 đăng ký / 184 recipe / 194 đã test / 189 PASS / 5 FAIL / 0 BLOCKED / 0 FLAKY / 15 NOT TESTED. ID còn mở: `ITEM-SENSOR-USE`, `ITEM-BOND-TRAP-RUNTIME`, `ITEM-OXYGEN-RUNTIME`, `ITEM-POTION-RUNTIME`, `ITEM-NITRO-RUNTIME`, `ITEM-FUEL-RUNTIME`, `ITEM-HOLLOW-BOMB-RUNTIME`, `ITEM-COOKIE-ROLLER-RUNTIME`, `MAP-EARLY`, `GEAR-OWNER`, `GE-BUG-001`, `GE-BUG-002`, `GE-BUG-004`, `GE-BUG-005`, `GE-BUG-006`, `GE-BUG-008`, `GE-BUG-009`, `GE-BUG-011`, `PVE-HERO`, `VISUAL`.

### SHOP-TEXT bounded runtime · 24/12/2026

Đã bổ sung recipe `shop-text` (mẫu số không đổi) và fixture schema-19 có Pet
Mini Bunny, rồi chạy Wine thật trong `unshare -Urn`. Ca kiểm tooltip Pet,
mô tả tiếng Việt, nhãn ba tab Boom/Nón/Áo và mở một offer để kiểm vùng tên/giá,
hủy trước khi mua; snapshot/DB sau đó giữ nguyên tài khoản. Golden mô tả hiện
hành do Codex duyệt từ ảnh runtime package-matched
`local/golden-evidence/shop-text-current/pet-description-vi.png` (SHA-256
`df6640eab61c80fc5a9bb04c7e2196fe836656c6ccfe9b986f65329423115070`), refs
manifest SHA-256 `df3210a215fd4f7db91cf4f327f3bfe4e0648535a1e4cbe13d5158126ac7f101`.
Đây là golden đại diện cho VI trên client `1cec7ae3…`, không ngoại suy toàn bộ
8.165 SKU, EN/KO hoặc mọi tooltip.

Lượt r1 bị BLOCKED trước Wine vì thiếu `unshare -Urn`; r3 FAIL trước Ready do
fixture dùng DB thiếu migration schema-19; r6 FAIL đúng một mismatch golden Pet
khác fixture và được giữ nguyên. Sau khi ghim fixture/golden đúng package, lượt
authoritative `qa1224-shop-text-current-r8` đạt **PASS**; report SHA-256
`676720b632ef8fd0c1fb62e60e1312aba6ba4b1511d5f4842f65273260a57ea3`.
Build hashes: server `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `e518c5b25929c82a9bb886068a4ba301f9eb0dd31b5b59fd2e8b43d0a08e9db5`,
fixture `38f7a8eef6a6df42928dd76899025a151cde70562b4e0c0d69f3ee435261a990`.

### SHOP-CATEGORIES bounded runtime · 24/12/2026

Đã bổ sung recipe `shop-visual-extended` cho ID đã đăng ký (mẫu số không đổi),
dùng chung handler Shop nhưng bỏ bước Pet tooltip không thuộc acceptance của ca
category. Preflight refs và catalog đạt; hai lượt đầu được giữ nguyên: r1 dừng
trước Wine vì thiếu `unshare -Urn`, r2 phát hiện fixture thiếu trường account.
Sau khi bổ sung account/players vào fixture, r3 FAIL ở `pet_target`; đó là lỗi
harness do recipe dùng chung path Pet. Bản sửa giới hạn Pet cho
`shop-visual` và regression `tools/test_run_qa.py` kiểm recipe mới.

Lượt authoritative `qa1224-shop-categories-current-r4` chạy Wine thật trong
namespace với server package SHA-256
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`ca5745c753017858ec239f32107b839e0b5637973d5ded85578d8e72d30ae4c8`, refs
`bdac864545bb8b9d4f7fa060aba7b1ff1a0098eb2cccd287c02154e3528d29c8`, fixture
`fd42e382c9cea6a45c294ebdf9e9cb5d9330471965fb7c8b2e248dac4e097256`.
Catalog ghi 373 map / 8.165 stock; ảnh đại diện Boom, Nón và Áo được đối chiếu
với refs KR/VI, mở và đóng Shop sạch, account không đổi. Report
`local/runs/qa1224-shop-categories-current-r4/qa_report.json` SHA-256
`07df693bdd9ea4acb2fb9f2fce17a4934cdbf328ade8505a983e64996930ff93`.
`SHOP-CATEGORIES` được đóng PASS tích lũy trong đúng hash này. Phạm vi chưa bao
phủ toàn bộ 8.165 SKU, mua/đeo, expiry hoặc peer projection; `SHOP-TEXT` vẫn mở
riêng vì thiếu localization golden.

### GEAR-HORN · compose external evidence từ CP414 · 24/12/2026

Đã kiểm tra lại raw `local/runs/qa-fanfare-1117/` và record CP414 trước khi
retry. Bằng chứng Wine thật ghi Kèn `1600276` hiển thị trên máy peer theo chuỗi
bật → tháo → bật; bản thuê `1600420` còn hạn hiển thị, sau khi rút hạn còn 12
giây thì không còn hiệu ứng, mở lại ô 216 trống trong khi các ô khác giữ nguyên.
Packet/event trace, 100 ảnh mỗi trạng thái, DB state và lifecycle được ghim trong
`local/runs/qa-fanfare-1117-manifest-r1/manifest.json` (SHA-256
`0ba0932896745bf645790ebb3b992915eb7f88d4412cef665a5c41ecee1db4b9`), dựa trên
CP414 record SHA-256 `bd3b859c92b02aabd3fed963f3366df7d402ee0e6e3c4c6ae5ddef896cd07c7a`.
`GEAR-HORN` được đóng **PASS external** tích lũy; candidate exact không đổi.
Giới hạn: chưa kiểm âm thanh, dialog mua, O1/launcher hoặc biến thể Kèn khác.
Inventory giảm còn **23 ID mở**, tổng tích lũy **186 PASS / 5 FAIL / 2 BLOCKED /
0 FLAKY / 16 NOT TESTED**, đã test 191; mẫu số vẫn 209.

### PVE-MOBS candidate-next bounded reruns · 24/12/2026

Đã kiểm lại lô P0 `PVE-MOBS` trên HEAD `4387cb31` sau khi xác nhận report PASS
candidate-exact cũ vẫn hợp lệ theo đúng server `a1354ff4…`, player
`1cec7ae3…`, DB `c2c55f00…` và fixture `cb702136…` tại
`local/runs/qa1231-pve-mobs-candidate-exact-r1/`. Lô mới dùng archive QA riêng
SHA-256 `e01437c55452a85569b75e765dadab46d33abaf493266b6d389e676f7303a715`,
refs Monster `3a663b700c5061f11ad4238d2e9813360f8c45dff5e50ec7b58f24adf96edeb8`
và fixture `6baa517534fcddc21cf6f3b5d956bff4a238261314b426993bf9bcf3c4f0e4b4`.

`qa1224-pve-mobs-current-r6` thu đủ gameplay semantic: hai stream
`205×18 → 175 → 180`, DB `complete/elimination`, hai người `win/present`,
ledger `100/100`, nhưng result ảnh bị lấy muộn nên giữ **BLOCKED harness**.
Đã sửa `tools/qa/wine.py` để chụp hai cửa sổ song song trước dò LuckyCard và
thêm regression nguồn trong `tools/test_run_qa.py` (commit `819b743e`); lệnh
`tools/test_run_qa.py` cùng `py_compile` đạt. Retry `r8` sau sửa dừng ở
`8/18` vì người chơi bị hạ trước khi hoàn tất đường Golem, giữ **BLOCKED** và
không quy thành lỗi gameplay mới khi chưa có lần tái hiện độc lập. Raw r4–r8
được giữ nguyên; không tăng mẫu số, không tạo PASS mới và không thay verdict
PASS lịch sử `PVE-MOBS`.

### Regression matcher GE-BUG-001 · 24/12/2026

Đã bổ sung regression Rust `f2_map_family_matching_covers_every_catalogued_family_map`
trong `rust/crates/kr-service/src/room_io/tests.rs`. Test đọc catalog
`docs/evidence/content/f2-mode-catalog.json`, kiểm tra toàn bộ 122 map thuộc 18 họ
F2 đều được `special_mode_for_map_name` phân giải, đồng thời kiểm lại các biến thể
`Fm_`, `CaJJ_`, `ExBula` và `RetroWriggleN`; Forest07 và `Fm_AIBtlForest24` vẫn là
đối chứng không match. Đây là regression static dispatch, không nâng verdict Wine
hoặc candidate exact. Lệnh kiểm: `cargo test --manifest-path rust/Cargo.toml
--locked -p kr-service room_io::tests::f2_map_family_matching -- --nocapture` —
**2/2 PASS**. Mẫu số giữ nguyên **209 ID / 181 recipe**. Regression này không nâng verdict
runtime; coverage tích lũy hiện tại là **186 PASS / 5 FAIL / 2 BLOCKED / 0 FLAKY /
16 NOT TESTED**, đã test 191 ID; `GE-BUG-001` vẫn mở vì chưa có runtime oracle.

### Kiểm kê 209 ID và tối ưu quy trình · cập nhật 24/12/2026

Kiểm kê tự động bằng `tools/qa/inventory.py` từ `tools/qa/cases.py::registry()`,
toàn bộ `local/runs/*/qa_report.json` và manifest external
`docs/qa/external-evidence.json` giữ mẫu số **P0 103, P1 95, P2 11, tổng 209;
186 có recipe**. Coverage tích lũy theo ID duy nhất là **191 PASS, 5 FAIL,
0 BLOCKED, 0 FLAKY, 13 NOT TESTED; đã test 196**. Tám PASS external (GE-BUG-007, TOURNAMENT-BRACKET, NET-M8, WINDOW-SCALE,
PLAZA-SQUARE, REGISTER, GE-BUG-016, GEAR-HORN) có scope/hash/evidence riêng và không nâng verdict
candidate exact. Invariant `PASS+FAIL+BLOCKED+FLAKY+NOT TESTED=209` và
`tested=PASS+FAIL+FLAKY=196` được kiểm mỗi lần chạy. `WIN10-2K` đã PASS trên
Windows 10 thật; verdict
candidate exact vẫn không đổi vì bundle Windows có hash khác bộ nghiệm thu.

Candidate exact hiện hành lọc theo server
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`, fixture
`cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e` cho
**53 PASS, 14 BLOCKED, 142 NOT TESTED** trên candidate exact; verdict dùng trạng thái mới nhất của từng ID,
không kế thừa PASS khác hash. Các blocker trong candidate exact đều được phân loại
fixture/oracle/anchor; preflight VPS/VM chỉ là kiểm tra môi trường và không tạo PASS.

Bảng tổng kiểm kê hiện hành (mỗi ID một ô verdict, retry không cộng thêm):

| Mức | Đăng ký | Có recipe | Đã test | PASS | FAIL | BLOCKED | FLAKY | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 103 | 98 | 103 | 103 | 0 | 0 | 0 | 0 |
| P1 | 95 | 79 | 83 | 79 | 4 | 0 | 0 | 12 |
| P2 | 11 | 9 | 10 | 9 | 1 | 0 | 0 | 1 |
| **Tổng** | **209** | **186** | **196** | **191** | **5** | **0** | **0** | **13** |

Invariant: `PASS + FAIL + BLOCKED + FLAKY + NOT TESTED = 209`;
`Đã test = PASS + FAIL + FLAKY = 196`. Nguồn là `tools/qa/inventory.py` chạy trên
`registry()` và toàn bộ `local/runs/*/qa_report.json`, không dùng aggregate candidate cũ.

Hàng đợi 18 ID mở sau khi đối chiếu lại report, probe riêng và external evidence:

- **FAIL chưa từng PASS (5):** `ITEM-SENSOR-USE`, `ITEM-BOND-TRAP-RUNTIME`,
  `ITEM-POTION-RUNTIME`, `MAP-EARLY`, `GE-BUG-011`. Giữ FAIL lịch sử; chỉ chạy
  lại khi đã sửa đúng fixture/oracle đã ghi (Sensor/Bond/Potion thiếu semantic
  effect/expiry/peer, Map-Early thiếu native picker timing, Dragoni thiếu offer).
- **NOT TESTED (13):** `ITEM-OXYGEN-RUNTIME`, `ITEM-NITRO-RUNTIME`,
  `ITEM-FUEL-RUNTIME`, `ITEM-HOLLOW-BOMB-RUNTIME`, `ITEM-COOKIE-ROLLER-RUNTIME`,
  `GEAR-OWNER`, `GE-BUG-001`, `GE-BUG-002`, `GE-BUG-004`, `GE-BUG-005`,
  `GE-BUG-006`, `GE-BUG-008`, `PVE-HERO`,
  `VISUAL`. Các ca item thiếu map/placement, các ca gear/F2 thiếu SKU và peer
  oracle, Bot/PVE thiếu fixture riêng, Visual cần desktop exact; chưa có bằng chứng
  đủ để tạo recipe hoặc verdict runtime.

`CAPTAIN-START` đã có PASS lịch sử; `GEAR-HORN` vừa được ghép PASS external;
`WIN10-2K`, `NET-M8`, `PLAZA-SQUARE`, `REGISTER`, `GE-BUG-007`, `GE-BUG-016`,
`TOURNAMENT-BRACKET` có evidence ngoài report nhưng không nâng candidate exact.

Các đợt gần nhất đã đóng mới 7 ID (`EN-SMOKE`, `KO-SMOKE`, `GE-BUG-016`,
`GEAR-HORN`, `SHOP-CATEGORIES`, `SHOP-TEXT`, `BOT-PREFERENCE`); các ID này có runtime Wine hoặc external
evidence đã đối chiếu theo phạm vi ghi trong từng mục. Đã chạy 3 regression có
lý do trong các đợt này (EN fixture sau sửa DB path, KO sau sửa EOF teardown,
Shop category sau tách đường Pet tooltip), giảm 1 BLOCKED lịch sử bằng bằng
chứng gear peer. Không có blocker gameplay nào được coi là đã sửa; **18 ID còn
mở** được liệt kê bởi `inventory.py --audit` và không cộng retry thành ID mới.

### Audit evidence handoff cũ · 23/12/2026

Đã kiểm tra lại các thư mục probe được bàn giao trước khi chọn ca mới; không có
thư mục nào bị xóa hoặc dọn trong checkout hiện tại. `local/runs/f1b-cookie07-wine/`
có `verification.json` PASS cho Cookie07, nhưng `write_checkpoint.py` ghi rõ phạm
vi chỉ là Punch, Shoe, Needle và reset hai ván; không có acceptance cho
`ITEM-COOKIE-ROLLER-RUNTIME` hoặc `ITEM-HOLLOW-BOMB-RUNTIME`. Vì vậy không dùng
để đóng hai ID này. `local/runs/f1d-vehicles-wine/` còn các input Tomb12/Cookie07,
catalog và packet lifecycle, nhưng không có pickup/use/state/peer/reset evidence
cho Oxygen, Nitro hoặc Fuel; giữ ba ID `NOT TESTED`. `local/runs/f1b-next-items-wine/`
có receipt `status=partial`; Bond/Trap mới dừng ở placement/use packet, thiếu
trigger, expiry, charge và peer oracle; giữ `ITEM-BOND-TRAP-RUNTIME` theo verdict
lịch sử. Các probe này là evidence tham chiếu để thiết kế fixture mới, không phải
PASS hiện hành và không làm tăng mẫu số hay số ID đã test.

Quyết định QA của đợt này: Codex tự duyệt fixture/oracle/golden khi đủ bằng chứng,
ghi hash và giới hạn trong record; chỉ hỏi chủ dự án khi còn bất định thực sự về
luật chơi hoặc phạm vi nghiệm thu. Không tự xóa/dọn raw handoff.

### PLAZA-SQUARE · external evidence composition · 23/12/2026

Audit bốn probe cũ (`qa1219-plaza-square-current-r1`,
`qa1219-plaza-peer-current`, `qa1219-plaza-shop-peer-r1`,
`qa1219-plaza-peer-relogin-r1`) cho thấy đủ acceptance của ID: vào và render
LobbySquare, hai client cùng zone nhận input di chuyển, portal Square→Caffe,
Shop mở/đóng quay lại Square, back về lobby và relogin không mất phiên. Cả bốn
probe dùng client `a94eb884…`, pack `4b24d062…`, companion `c4d77fdea…` và
server archive r10 `5259b13b…`. Probe cũ không có `qa_report.json`; Codex đã
đối chiếu snapshot tài khoản với DB schema-19
`local/runs/qa-fixtures/fishing-current-schema19.sqlite3`
(`ca5745c753017858ec239f32107b839e0b5637973d5ded85578d8e72d30ae4c8`) và refs
`0095350b…`, rồi ghi acceptance mapping, ảnh/gói hash và giới hạn vào
`local/runs/qa1219-plaza-square-manifest-r1/manifest.json` (manifest
`f379c624…`). Đây là **PASS external** tích lũy; bảng verdict candidate exact
không đổi. Các portal khác và persistence câu cá vẫn mở riêng.

`WINDOW-SCALE` được đóng **PASS external** từ `qa-p0-win10-2k-current-r2`: report ghi Windows 10 Pro 19045 ở 2560x1440/DPI96, F11 borderless 1920x1440 và resize 1400x1050; ảnh và report hash đã ghim trong `docs/qa/external-evidence.json`. Đây là manual evidence trên build riêng, không nâng verdict candidate exact và không suy rộng sang EN/KO/VISUAL.

Đợt tiếp nhận này có **20 ID test lần đầu** trên candidate (inventory `first_tested=55`, baseline 35),
đóng **18 PASS mới** (PASS 35→53), giữ **0 blocker gameplay đã giải quyết** vì các blocker mới đều là
fixture/oracle/anchor; đã chạy **2 regression có lý do** (`CAPTAIN-START`, `CAPTAIN-TRANSFER-DROP`) và
không tính retry thành ID. Các route PASS mới phủ Captain/PvP 2P–2v2v2, màu, reteam, host-drop,
rescue/contact, Shop/Bag, map switch và PVE/Boss; lifecycle gồm setup, ready, active, quit/drop, result,
DB settlement và relogin khi acceptance case yêu cầu.

### Bounded P0/P1 follow-up sau handoff · 23/12/2026

Trước khi chạy, Codex kiểm tra lại `git status`, worktree, tiến trình Wine/server,
`registry()` và toàn bộ `local/runs/*/qa_report.json`. Không có job Wine/server QA
đang chạy; chỉ còn `wineserver`/`winedevice` nền. Hai lượt mới đều giữ raw report,
không xóa hoặc ghi đè evidence cũ:

- `qa1231-item-needle-candidate-current-r1`: dùng candidate server archive
  `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
  `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
  `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`, refs
  `0095350b3ad7bb1b4090437ada74823c0032c9b58a8471e9464db56f0563208f`; CATALOG
  PASS nhưng runtime dừng **BLOCKED fixture** vì không quan sát `opcode 124` pickup
  Kim. Không suy lỗi gameplay; PASS `qa1220-item-needle-r20` khác hash vẫn giữ nguyên.
  Report SHA-256 `c03a3d0ef2afe80b36aecf51ad3ac510f983b8c85a21bd92e0d1e23ccc845ab9`.
- `qa1231-pvp-time-forest12-candidate-current-r1`: route PVP Forest12 dừng
  **BLOCKED/FAIL harness** trước Ready (`S1 exited before ready`, server log
  `preparing the account database: Schema`) sau khi fixture trỏ nhầm tới file 0-byte ở `local/runs/qa1220-rank-f6-lv55-ledger.sqlite`
  thay vì DB schema-19 trong `local/runs/qa-fixtures/`. Đây không phải verdict gameplay; raw report SHA-256
  `52be6802314f14819fd68302fe5cf0ee08959530350f0d9a79f4bc3f373f24a1`
  được giữ để sửa fixture/DB copy trước lượt kế tiếp.
- `qa1231-pvp-time-forest12-candidate-current-fixed-r1` đã sửa đúng đường dẫn DB
  qua fixture QA-only `qa1231-pvp-time-forest12-candidate-current-fixed.json`
  (SHA-256 `e3c2a21af791301d5bf2b8f6702a6f269fea63462d6e3a1400e233c9fa09886e`);
  DB schema-19 dùng `qa1220-rank-f6-lv55-ledger.sqlite` (SHA-256
  `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`). Preflight
  refs và môi trường pass, nhưng package/server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16` không tạo được
  KR oracle (`kr0..kr3=null` trong `build.json`); CATALOG giữ BLOCKED và ca Wine
  hết budget trước khi có gameplay evidence. Report SHA-256
  `80bc1390754cad7f4a72fb5ab2c259d7587da8e61d5c3f70285589b23bbcfb02` tại
  `local/runs/qa1231-pvp-time-forest12-candidate-current-fixed-r1/qa_report.json`.
  Phân loại **NOT TESTED/BLOCKED hạ tầng oracle**, không quy lỗi Forest12; không
  retry cùng package cho đến khi có client/package xuất đủ KR oracle.
- Sau khi đối chiếu runner, phát hiện lượt r1 truyền archive vào `--kr` trong khi
  tùy chọn này yêu cầu thư mục client có `fxstock0..3.ini`; thư mục
  `/home/admin/boom/clients/kr-00967` khớp bốn hash oracle
  `b037d123…/7d918d23…/3766979a…/38fc79e…`. Lượt sửa harness
  `qa1231-pvp-time-forest12-candidate-current-fixed-r2` chạy Wine thật và đạt
  **PASS**: Forest12 timeout hòa ở cả hai HUD, stream `196 → 175 → 180`, DB một
  match `complete/timeout`, hai player `draw/present`, ledger mỗi người `50/50`,
  rồi cùng trở về phòng. Package/server SHA `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
  client trong build `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
  DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
  fixture sửa `e3c2a21af791301d5bf2b8f6702a6f269fea63462d6e3a1400e233c9fa09886e`.
  Report SHA-256 `d42ea0594abe7074ac9405e53d85104f2f97b351021aac9e4cd5ec08ae340ef8`;
  settlement `ddb75cc93f6f6fef36f540feb0d3c84814778aa944e6acd892636107ab8c7b73`,
  events `9f26e2c8d6596b6dd273c16bbe6dbf4a69fd1e27244d0feb3ddb9b30df8aa015`.
  Đây là PASS theo đúng fixture đã sửa đường dẫn và oracle; không ghi đè blocker
  r1, không suy rộng sang fixture candidate `cb702136…` cho tới khi baseline được
  cập nhật có chủ đích.

Không có ID mới được đóng PASS và không thay đổi verdict candidate exact
`53 PASS / 14 BLOCKED / 142 NOT TESTED`.

### AI-DUO/AI-REPEAT candidate-next triage · 23/12/2026

Đã dựng fixture QA-only `qa1231-ai-candidate-next-v2.json` (chmod 0600) từ
DB schema-19 `qa1220-rank-f6-lv55-ledger.sqlite`, refs AI `ai501-refs.json`,
client archive `qa1220-f6-stage/LANBoom-Linux.tar.gz` và server archive
`qa1222-tournament-bind-v2.tar.gz` (server hash `a1354ff4…`). Preflight refs và
môi trường đều PASS. Lượt Wine bounded gom `AI-DUO` và `AI-REPEAT` trong một
session kết thúc **FAIL harness/fixture `AI result panel`** ở cả hai ca;
report `local/runs/qa1231-ai-candidate-next-v2-preflight/qa_report.json`, SHA-256
`e62bc71151518afe0f26a7144eea834b3a5b65b26882af2ea0b67806dfd4cdc5`.
Raw events vẫn có các stream `196`, `159`, `175`, `180`, nhưng ảnh cuối đã về
phòng trước khi result golden/award digits được quan sát. Vì vậy không ghi nhận
PASS gameplay, không hạ verdict lịch sử đã PASS trên hash khác, và không nâng
candidate exact; cần xác minh timing/result golden trên đúng package trước khi
retry. Lượt đầu sai đường dẫn DB (`qa1231-ai-candidate-next-r1`) giữ nguyên raw
NOT TESTED và không dùng làm verdict.

`MAP-EARLY` được thử tiếp bằng fixture `qa1223-map-early-current.json` có
`ai_list` và cùng server/client schema-19. r1 bị **BLOCKED** `missed early picker
window` (report SHA `fe61784a877d459d7a2a3876174402617d569b9fd4472c22b49395cbe4d63617`).
Một sửa tạm trong QA runner thử gửi click sớm và giữ 120 ms; unit 53/53 PASS,
nhưng r2 vẫn **FAIL harness** `A: expected ai_list` (SHA
`203853da0e48b7398b80169c14f7a995c89c93623b5488b3e25c7f321aeb6a88`) và r3
lặp có lý do vẫn cùng lỗi (SHA `da77ac0db96da0f4a547de3b6a4eba2ec82188a7569749687bfdf199ab8f0fe1`).
Event log cho thấy `585`/`96` có mặt nhưng UI không mở picker; thay đổi runner
đã được hoàn tác vì chưa chứng minh được thứ tự client. Giữ nguyên raw r1–r3,
không quy lỗi gameplay và chuyển ca này sang BLOCKED cần native desktop/map
picker oracle trước khi retry.

`qa1231-net-m8-vps-preflight-r1` chỉ xác nhận tiến trình server và hash quan sát
`1259e65485f42382d32c4287d559c6b2a5dc45abe3a7578ad6362c4f7bb26249`; binary VPS
khác candidate exact nên không tạo verdict mới.

### P0 Monster/Boss candidate fixture kế tiếp · `qa1231` · 23/12/2026

Kiểm tra lại handoff không tìm thấy file fixture vật lý của hash cũ
`cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e` trong
checkout hiện tại; các report và raw evidence cũ vẫn còn nguyên. Không thay thế
hoặc xóa baseline cũ. Codex dựng fixture QA-only mới từ DB schema 19 đã ghim,
client và refs hiện hành, hash `820187e7021d953db2beca1207f151badf6ef7668c406227b8a17dcf6f9ab954`.
Đây là **candidate fixture kế tiếp**, không kế thừa PASS khác fixture và chưa
đổi bảng candidate exact ở trên.

Lượt Wine thật chạy bounded trong `unshare -Urn` với server archive
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3` và refs
`b95601c6388572ea176d883623691751897360c46f8c29b5116d99e34d55c2ef`.
`CATALOG` PASS trên 373 map/8.165 dòng. Bốn ca P0 cùng họ Monster/Boss đều
PASS trong fixture mới:

- `GOLEM-HOLD`: giữ Space không lặp, nhả và đặt lại thành công. Report
  `qa1231-golem-hold-candidate-next` SHA-256
  `0ee66a7ac6f5063b69315071b68e529918f9af96dd2874fb74f12dedc0ee786a`;
  events `d5793d6994d359f9c87ec443e6270ca2626434d4c016dcdaee4a39af6108a5ae`.
- `GOLEM-LANE`, `BOSS-GOLEM`, `GOLEM-MISS`: lần lượt quan sát 3 Golem hai phía,
  chuyển stage Boss→Golem với relay/lobby/DB, và hai lượt đặt trượt đúng oracle.
  Report gom lô `qa1231-p0-monster-next-r1` SHA-256
  `487b324beddd4f1038e559349dc7aec8ea03c5898100a50a7819aaf4e0ff8619`;
  events lần lượt `acbf75c4bdf9526e44c0c9198a3b07cb2ac933ea3ed4ba3bd034a86d775be151`,
  `212af05cb2b5d32ad573464fb9787cab4d21729dfc3a2fdb5da8201dd78fd088`,
  `8a27e505d3333329346c7e042fa863b2941f382ed6f00d9c92ab6a8c7fb578d6`.

Các ID này đã từng PASS ở hash khác nên coverage lịch sử không tăng (vẫn
`179 PASS / 5 FAIL / 4 BLOCKED / 21 NOT TESTED`, 209 ID). Candidate exact cũ
vẫn `53 PASS / 14 BLOCKED / 142 NOT TESTED`; bốn PASS trên fixture kế tiếp chỉ
được dùng khi chốt candidate mới có chủ đích. Không có regression ID mới và
không có FAIL gameplay trong đợt này.

### BOMB runtime fixture repair · `qa1231` · 23/12/2026

Lượt đầu `qa1231-bomb-candidate-next-preflight` giữ nguyên raw FAIL/BLOCKED:
`bomb562.sqlite` thiếu các migration F6 của schema 19, server dừng ở
`step 2/3 ... Schema` trước khi có client gameplay. Report SHA-256
`21c1dd0a33d962c1d468854a9ab814627679958d6f28d8136128223d1387e1a6`.
Không quy lỗi gameplay. Codex tạo DB copy QA-only từ schema-19
`qa1220-gear-cycle-f6.sqlite`, chép hai inventory SKU Bomb đã được fixture cũ
chứng minh (`kr-item-4100342`, `kr-item-5310033`), pin DB SHA
`b946bea298243c01f5ac43b2032b23c2f6cea013ba4efa81ca2753c326064661` và fixture
JSON SHA `e12d3bee1522ef56c95f9b44f9c14d71d25e151806a2d22629300790344b8352`.

Retry Wine thật `qa1231-bomb-candidate-next-r2` trên cùng server/client/refs
đạt CATALOG và PASS cả `BOMB-COLLIDE` (shared bomb/cancellation/replant,
UI/action/DB) và `BOMB-HOLD` (hold/release/replant, peer state). Report SHA-256
`6e0e4200030bed1c49eabf20764f26942d835d6535cd07a90db37ff13f06009a`;
events `67994372e05ef787b363266ff39b6025cc635867877627a792c50b3e10b5fe0d`,
`4d53c0bab755bf3c26d96d379e64a10f7233513d3e1a65899e3e9bc53d6c4e09`.
Đây là fixture kế tiếp, không nâng candidate exact cũ và không xóa raw r1.

### Monster roster/hit bounded batch · `qa1231` · 23/12/2026

Trên cùng server `a1354ff4…`, client `1cec7ae3…`, DB schema-19 và fixture kế
tiếp `820187e7…`, một lô Wine gom chín ca P0/P1 cùng refs đã chạy. PASS:
`PEN-ROSTER`, `SEAL-ROSTER`, `TURTLE-ROSTER`, `SNOW-ROSTER`, `SNOW-HIT`,
`SNOW-COLUMN`, `TURTLE-HIT`, `PEN-HIT`. Bằng chứng gồm delegation/HUD hai phía,
removal streams và giới hạn rõ không suy ra AI/victory/visual count ngoài
acceptance từng ca. `SEAL-HIT` giữ **BLOCKED** vì route hiện tại làm người chơi
chết trước khi có hit MonSeal01 an toàn; không quy lỗi gameplay và không retry
cho tới khi có placement/route fixture riêng.

Report `qa1231-monster-roster-next-r1` SHA-256
`c5486592862db54af16c173fbed7d90e33c91d4ff204347261d92a9bd139816d`; events
theo từng ID được giữ tại `local/runs/qa1231-monster-roster-next-r1/*/1/`.
Đây là fixture kế tiếp, nên candidate exact cũ vẫn giữ `53 PASS / 14 BLOCKED /
142 NOT TESTED`; các ID đã từng PASS khác hash không cộng lại coverage lịch sử.

### Role mode current fixture follow-up · `qa1231` · 23/12/2026

`ROLE-RESULT`, `ROLE-TIMEOUT` và `GE-BUG-003` được chạy lại bounded trên fixture
schema 19 `820187e7…`. Packet/lifecycle và DB semantic đều đầy đủ: hai stream
nhận `198`, role seed (`212`/`357`), trap hoặc timeout, `175`, `180`;
`round-0.json` ghi hai phía level 55 và ledger thưởng `100/100` với `30/30`
đúng chiều. Tuy nhiên client đã trở về phòng trước khi runner bắt được cả hai
bảng result, nên ba ID giữ **FAIL visual timing**, không quy lỗi gameplay hay
settlement. `ZOMBIE-CLOCK` và `ROLE-MARKER` giữ **BLOCKED** vì cần ROLE-TIMEOUT
visual evidence hoàn chỉnh.

Report `qa1231-role-candidate-next-r1` SHA-256
`df304e856e7f6c7bbefb27e02f321ca1fbae5054bc8598aadfc52a3a32bc3dbb`; raw ảnh,
packet, `round-0.json` và DB snapshot được giữ nguyên. Đây là cùng họ blocker
đã ghi ở `qa1222-role-result-runtime-r1`; không retry thêm cho tới khi có golden
result/portrait và cửa sổ capture riêng, không nâng PASS semantic thành visual
PASS.

### Boss loss fixture follow-up · `qa1231-boss-loss-candidate-next` · 23/12/2026

Đã dùng lại fixture QA-only có outfit Monster và locator `preview_MonWarsBBR`,
không sửa fixture/hash cũ: server archive `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client/player `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`, fixture
`qa1231-monster-loss-outfit-current-r2.json` SHA-256
`7d56b2f05ac70d0f48d49b7080a240ddbae02802256997cd240019516bbbd463`.
Lượt preflight ngoài namespace được giữ nguyên như bằng chứng harness; lượt thật
chạy trong `unshare -Urn` bằng một phiên Wine gom hai chiều. `BOSS-LOSS-HOST`
và `BOSS-LOSS-GUEST` đều **PASS**: host/guest rời đúng lượt, phía còn lại hạ
Boss, chuyển Golem, chủ động thua, nhận reward đối ứng 0/30 hoặc 30/0; UI,
action window, packet/events, settlement và DB khớp hai phía. Report SHA-256
`b1eafcdc98d2c9e4b0171b5d7f4c7f865df1cbdacf87ba14ed9cc79efb6f5183`, events
`7c3b2d7e7ce231c06c4882c15e453807bbc92c9439b0462ca2a9411243f5c8f7` (host)
và `cab21bf227026ca5830a0525854e7418be7e4dee7061b648a405ab3f1c4b2bc8`
(guest). Đây là **0 ID test lần đầu và 0 PASS ID mới** vì cả hai đã PASS trong
coverage lịch sử; chỉ giải quyết blocker fixture của candidate-next. Candidate
exact `cb702136…` không đổi và không kế thừa PASS khác hash. Coverage batch:
Monster/Boss co-op, Boss→Golem, host/guest loss, result/reward/DB lifecycle.

### Boss exit lifecycle regression · `qa1231-boss-exit-candidate-next` · 23/12/2026

Tiếp tục cùng fixture outfit Monster đã dùng cho Boss loss, chạy trong một phiên
`unshare -Urn` với server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3` và fixture
SHA `7d56b2f05ac70d0f48d49b7080a240ddbae02802256997cd240019516bbbd463`.
`BOSS-EXIT-ROSTER` và `BOSS-EXIT-HOST` đều **PASS**: phía rời ở Boss không tái
xuất/chồng sai trên Golem, phía còn lại giữ lifecycle hợp lệ; ảnh hai phía,
action window, packet/events và DB đều khớp. Report SHA-256
`36d7d97c5a9b167aa8970c52d63850fc90cdf385ba0e4e62b60db56602206d07`, events
`d1d851d5de7b2fff447a35730d4af28ec5caf83de539f99b3bb2b6320d4c843d` (roster)
và `f9b65d44ab497d56b5d2c5652136bc7d605e0438df0a5af32e87712af9b7202c`
(host). Đây là regression có lý do sau khi sửa fixture Boss loss; **0 ID mới
test lần đầu, 0 PASS ID mới**, không thay đổi bảng 209 hoặc candidate exact.

### Audit 28 ID chưa có recipe tự động · `registry()` · 23/12/2026

`registry()` hiện có 28 ID chưa có recipe (5 P0, 20 P1, 3 P2); hai recipe
`language-smoke` mới cho `EN-SMOKE` và `KO-SMOKE` không đổi mẫu số 209.
mẫu số 209. Đã đối chiếu từng ID với report/fixture hiện có; thiếu recipe không
được tự động đổi thành PASS hoặc BLOCKED:

| Nhóm | ID | Trạng thái hiện tại | Bước tiếp theo |
|---|---|---|---|
| Mode P0/manual | `RANKED-SUPER`, `TOURNAMENT-BRACKET`, `GE-BUG-007` | đã có probe/manual evidence, verdict giới hạn theo hash | giữ manual probe và chạy lại khi candidate/fixture đúng |
| Môi trường P0 | `WIN10-2K`, `NET-M8` | PASS external | không nâng candidate exact; giữ hash/evidence riêng |
| Item thiếu fixture | `ITEM-OXYGEN-RUNTIME`, `ITEM-NITRO-RUNTIME`, `ITEM-FUEL-RUNTIME`, `ITEM-HOLLOW-BOMB-RUNTIME`, `ITEM-COOKIE-ROLLER-RUNTIME` | NOT TESTED | ghim map/placement/oracle trước khi thêm recipe |
| Plaza/shop manual | `PLAZA-SQUARE`, `SHOP-CATEGORIES`, `SHOP-TEXT` | `PLAZA-SQUARE` và `GE-BUG-016` PASS external; các ID Shop còn BLOCKED/NOT TESTED | giữ manifest Plaza/gear; hoàn thiện category/text oracle rồi tự động hóa bounded |
| Desktop/language | `VISUAL` | NOT TESTED | dùng Windows/desktop thật và golden ngôn ngữ tương ứng |
| Desktop scale | `WINDOW-SCALE` | PASS external | đã có Windows 10 F11/resize evidence; không nâng candidate exact |
| Gear/catalog | `GEAR-OWNER`, `GEAR-HORN`, `GE-BUG-001`, `GE-BUG-002`, `GE-BUG-004`, `GE-BUG-005`, `GE-BUG-006`, `GE-BUG-008`, `GE-BUG-009` | NOT TESTED | ghim SKU, tab, peer oracle rồi thêm recipe chung |
| Bot/PVE/account | `BOT-PREFERENCE`, `PVE-HERO` | NOT TESTED | cần fixture account/map/objective riêng, sau đó chạy probe ngắn |
| Registration | `REGISTER` | PASS external | manifest r48 đã đủ registration, recovery, login/lobby, match và cleanup; không nâng candidate exact |

Các ca trong bảng vẫn được tính trong invariant; không gộp retry và không hạ
priority để cải thiện tỷ lệ. Khi một fixture/oracle đủ chắc chắn, Codex sẽ thêm
recipe và ghi hash trước khi chạy Wine.

### REGISTER · external evidence composition · 23/12/2026

Đã đối chiếu lại evidence được bàn giao tại `local/runs/e4-4g-cgnat-vps-accept/r48/` và không xóa
hoặc dọn raw. Manifest `local/runs/e4-r48-register-manifest-r1/manifest.json`
(hash `37d797a61f791fa982e897dda60db479cd11177897f948df2249970620e3daad`) ghim
Windows 10 Pro 19045 non-admin, Linux Wine 10.20, server source commit
`8c56cfdbcf942ec881f4fc6192f0a6d8bc3ed9d2`, server archive SHA
`4dd4c3f0110f2aeb44923f4df14d593038fba28d6d33954342c165431c00634c`, cùng
ảnh modal/timeout/recovery của hai phía, login/lobby, cleanup và `vps-db-summary.json`.

Acceptance đã được Codex duyệt gồm: modal đăng ký hiển thị trên Windows và Linux;
S1 TLS tạo recovery code một lần và chuỗi timeout/recovery; hai tài khoản đăng nhập,
vào lobby, tạo phòng, hoàn tất trận; kiểm tra process/job/uninstall Windows không cần
admin/UAC. Đây là **PASS external** cho coverage tích lũy; không nâng verdict
candidate exact, không bao phủ mọi nhãn bản địa hóa hoặc biến thể duplicate-account,
và chưa thêm runner recipe.

### EN-SMOKE / KO-SMOKE · bounded language recipe · 23/12/2026

Để xử lý hai ID chưa có recipe mà không suy PASS từ `SHOP-OPEN`, runner đã thêm
recipe dùng chung `language-smoke`: client khởi động đúng ngôn ngữ, đăng nhập,
mở Shop, duyệt tab, quay lại lobby rồi logout; kiểm tra UI anchors, action window,
DB không đổi và process kết thúc sạch. Denominator vẫn là 209; số recipe tăng
179→181 vì đây là recipe cho ID đã đăng ký, không phải ca mới.

`EN-SMOKE` PASS trong `local/runs/qa1231-language-en-smoke-r3/` (report SHA
`b20a7d7bd885bc3cffa4f6d72faede337157778aff4ebaaf03fee8e804e604ee`), với
server `a1354ff4…`, client archive `1cec7ae3…`, DB schema-19
`c2c55f003dc5db65746a38106de1bde6edc5741ed73db4314f802f8e6e3d4c3`, refs
`1539ede00cdbb231fdcf980b0b22a148a3d71f47b0ccbaaada06782728a13525`, fixture
`630088bf0ef63c87b364222929b9d6d0bec41c98f8963e6d1136ea90c4822f24`, language
`en`, package `0226419340…`, client build `33dbcb39…`.

`KO-SMOKE` PASS trong `local/runs/qa1231-language-ko-smoke-r2/` (report SHA
`b0af6c6234ae8bd2c5cca061f79ce4c46531703e598199f7a0b9a2e8ba865668`), cùng
server/client archive/DB, refs `6085f742f9c147209c0a8acebd790b65f62c35d5f7c47283bcbd69bd231d4691`,
fixture `a0cb5ee0e7fb6d5d4fea3151bd885c8bd27f7a2d9ba81f604321c24ae231ccc4`,
language `ko`, package `0226419340…`, client build `4b828836…`.

Lượt EN r1 bị loại do DB fixture cũ làm server báo `Backend(Schema)`; r2 bị loại
do đường dẫn fixture tương đối. Hai raw report vẫn giữ nguyên, sau đó đổi sang
DB schema-19 tuyệt đối và chạy lại r3. KO r1 có đủ UI/lifecycle nhưng runner audit
đã coi EOF sau logout là lỗi; cập nhật teardown filter cho `language-smoke`, chạy
lại r2 PASS. Đây là sửa harness lifecycle, không phải sửa gameplay. Hai ID được
test lần đầu và đóng PASS mới; không có blocker gameplay nào được giải quyết.

### GE-BUG-016 · preserved peer gear evidence composition · 23/12/2026

Đã kiểm tra lại `local/runs/qa1224-gear-peer-runtime-r2-standard/` thay vì
retry route đã chạy. Report của `GEAR-PEER/1` ghi PASS với server
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f`, client
`95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`, DB
`ba68f9ed06f581b2f908eba32e67f55a8a52ae8e5e1957935f7f4fe5beb6e190`, fixture
`be37015ab6e233afe57194ecc464321661dd07a6ceb53ff93a00bf761f834b01` và refs
`4a85d85caf29755fe6c064a6861b347fbc776b87b639cf813713c72026ce773b`. Codex đã
duyệt tám crop ghép A/B (`badge0`–`badge3`) bằng mắt: peer nhìn thấy Badge
`1600033` qua các trạng thái; `badge.json` ghim thêm IDDeco `1601029`, `1601030`,
`1601031` và slot `217/218`; `room-gear.json` ghi chuỗi projection phòng;
`before.json` và `after.json` giống nhau, không đổi ví hoặc túi. Manifest
`local/runs/qa1224-gebug016-manifest-r1/manifest.json` (SHA
`3817663d83603b4134b442b29d974c2ade74333d8f3618a54d9328a0c7294d50`) ghi rõ
mapping acceptance, artifact hash và giới hạn. Đây là **PASS external** cho
đường Badge/IDDeco/room peer đã quan sát; không nâng candidate exact, không
bao phủ mọi SKU, Shop gating, thuê/hết hạn hoặc mọi loại trang trí. `GE-BUG-016`
vẫn không có recipe tự động.

### Coverage tích lũy lịch sử theo ID duy nhất

| Mức | Đăng ký | Có recipe | Đã test | PASS | FAIL | BLOCKED | FLAKY | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 103 | 98 | 103 | 103 | 0 | 0 | 0 | 0 |
| P1 | 95 | 75 | 78 | 74 | 4 | 1 | 0 | 16 |
| P2 | 11 | 9 | 10 | 9 | 1 | 0 | 0 | 1 |
| **Tổng** | **209** | **181** | **190** | **185** | **5** | **2** | **0** | **17** |

### Verdict candidate exact hiện hành

Candidate được lọc đồng thời theo server/client/DB/fixture hash nêu ngay trên. Retry
không tạo thêm ID; PASS khác hash không được kế thừa.

| Mức | Đăng ký | Có recipe | Đã test | PASS | FAIL | BLOCKED | FLAKY | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 103 | 98 | 49 | 49 | 0 | 8 | 0 | 46 |
| P1 | 95 | 73 | 4 | 4 | 0 | 6 | 0 | 85 |
| P2 | 11 | 8 | 0 | 0 | 0 | 0 | 0 | 11 |
| **Tổng** | **209** | **179** | **53** | **53** | **0** | **14** | **0** | **142** |

### Fixture mở rộng cho `PVP-REWARDS` và `ROOM-TEAM-EARLY` · `qa1231` · 23/12/2026

Đã kiểm tra lại fixture cũ trước khi chạy. `PVP-REWARDS` bị dừng đúng ở
oracle `awards` thiếu; không sửa gameplay và không xóa report BLOCKED ban đầu.
Codex quyết định mở rộng fixture bằng `awards=[[30,30],[100,100]]`, giữ nguyên
server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3` và
refs `11a7a88f6678e8f5a93d2c2ee154b11ed0657fc811e0d7457aa961b4ab4a10cf`.
Fixture mới SHA-256 `2d9a572a719a09988ed6cd94b074ffe64039c0344cc607635a227e0149b5f041`;
đây là scope fixture mới, không kế thừa PASS vào candidate exact cũ.

Trong `unshare -Urn`, `PVP-REWARDS` chạy hai ván Forest07 liên tiếp và
`ROOM-TEAM-EARLY` chạy cửa sổ setup sớm; cả hai **PASS** với UI anchors,
action window, result, hai phía trở lại phòng và DB ledger. Bằng chứng:
`local/runs/qa1231-pvp-rewards-awards-current-r1/qa_report.json`
(SHA-256 `0ceec56e669f2cc0a2ba5fe836450d434f12c3fb6fe9afddd8380112665b0562`),
events `79a1987e4a6458dacda0a62ce10b842e97c26715652e1ee065acdca391d67173`;
`local/runs/qa1231-room-team-early-awards-current-r1/qa_report.json`
(SHA-256 `0f741ae28e665417d1a0aa6217466c4ca587504d1a2236f4f89de46cd568c02b`),
events `3e26b7b7dd172b861b8ea2e677f87dd41d09bfd5402f5436cfba2a83570f6be7`.
Lượt đầu thiếu namespace được giữ nguyên; retry `--resume` là lượt runtime hợp lệ.
Candidate exact bảng trên vẫn giữ nguyên 53 PASS/14 BLOCKED/142 NOT TESTED vì
chính sách không trộn fixture hash. Blocker fixture của hai ID đã được giải
quyết trong scope mở rộng; bước kế tiếp là gom chúng vào candidate nghiệm thu
mới chỉ sau khi chạy lại các ca bị ảnh hưởng cùng fixture hash.

### Monster outfit fixture mở rộng · `qa1231` · 23/12/2026

Đối chiếu handoff cũ cho thấy DB đã có đúng ba món `monster456` ở slot 125/130/131
cho player A. Tôi tạo bản sao QA của DB hiện hành, chép ba inventory/equipped row
đó và dùng refs `four782` hiện hành để tránh lỗi visual oracle của refs cũ. DB mới
SHA-256 `94fabc04dc9c45ec724776a93f9956cb20837ab1f8698b13f26cf9eaa0f2a924`,
fixture JSON SHA-256 `7d56b2f05ac70d0f48d49b7080a240ddbae02802256997cd240019516bbbd463`;
server/client/DB nền và refs được pin trong report.

Lượt r1 với refs cũ giữ nguyên raw FAIL harness `A: expected lobby`; không quy lỗi
gameplay. Retry r2 bằng Wine thật trong `unshare -Urn` đạt **PASS** cho cả
`BOSS-EXIT-ROSTER` và `BOSS-LOSS-HOST`: actor roster, Boss → Golem, exit/loss,
result, action window và DB settlement khớp. Report
`local/runs/qa1231-monster-loss-outfit-current-r2/qa_report.json` SHA-256
`f378c2a1d157a633b432e488adacd7059c87ed6ae2d7dc8138454e19af9b5c9f`, events
`459318e727d20d9593ce2457651ccf35ac9452f43dc5b1f7e487bbe7d126dbe7` và
`223c9e50f62afb02568f9cbe22b0d152d777818603426404a5487684258a9121`.
Đây là fixture scope mới; candidate exact cũ không đổi và raw r1 vẫn được giữ.

### ROOM-BADGE-EXIT fixture mở rộng · `qa1231` · 23/12/2026

Đối chiếu report `qa1231-room-badge-exit-candidate-exact-r1` cho thấy blocker chỉ
là fixture thiếu badge `kr-item-1600033` và hai món Captain
`kr-item-1601029`/`kr-item-1601030` đã trang bị. Tôi tạo bản sao DB exact,
chỉ thêm ba inventory row và ba equipped row cho player 2; DB SHA-256
`044ac3454871e8691f55a714d93816ade195ad1d45c8222d64be9739cd731899`, fixture
JSON SHA-256 `7723d11c97abd3643a8365bf6c35443dcc3e1a257d09087a9596626d6e64b56b`.
Server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
refs `11a7a88f6678e8f5a93d2c2ee154b11ed0657fc811e0d7457aa961b4ab4a10cf` được
ghim trong report.

Wine thật trong `unshare -Urn` đạt **PASS**: ba lần vào/rời phòng, mở lại
profile, UI anchors, action window và snapshot DB trước/sau không đổi.
Report `local/runs/qa1231-room-badge-exit-current-r1/qa_report.json` SHA-256
`574c65fa7c09c232a8d2964dfeed96fa7a0a83e3abce79d71bfed3e85d6a420a`, events
SHA-256 `e0e41fc5768096ec0e22dfb5ecea03af578943eb39bedfa1ab5be540dce5ce8d`.
Đây là scope fixture mở rộng, không nâng candidate exact 53/14/142 và không
xóa report BLOCKED cũ; không có ID mới trong mẫu số và không tính retry là
coverage mới.

### MAP-FIRST và MAP-EARLY refs blocker · `qa1231` · 23/12/2026

Exact refs không có `ai_list`; runner gate mới ở commit `26e9f725` dừng cả `MAP-FIRST` và `MAP-EARLY`
trước Wine với BLOCKED `requires ai_list reference for AI map picker`. Report gom lô
`local/runs/qa1231-ai-map-candidate-exact-r1/qa_report.json` SHA-256
`9b74041d9e052024c1d2a3e3897cc5ec5da0abd17112bf5c4f6aebf9060f007e`, coverage
`a71e251fafda02c4869d2cf741de92863a8d623e3a7021cdbccdcc177802e124`. Không có gameplay verdict; cần
refs AI picker phù hợp rồi chạy lại hai ca cùng regression.

### MAP-SWITCH và MONSTER-FIRST candidate exact · `qa1231` · 23/12/2026

`MAP-SWITCH` PASS trên Forest07 → Forest12 với UI anchors, action window và DB lifecycle; report nằm
trong `local/runs/qa1231-map-monster-candidate-exact-r1/qa_report.json` (cùng lô map). `MONSTER-FIRST`
r1 raw FAIL `co-op map list` vì exact refs thiếu `monster_list`; runner gate mới ở commit `cdf6fad1` chuyển
đúng điều kiện này thành BLOCKED trước Wine. Regression r2 report
`local/runs/qa1231-monster-first-candidate-exact-r2/qa_report.json` SHA-256
`28ff921b1721af5455d1492187d15d2c7896369c5f7d828a4a7f0524a4861f02`, coverage
`d12e1d722661673a596515eeb91346f83da11bafa90945b50fbb3a4bb4165440`. `MAP-SWITCH` là 1 ID P1 mới
PASS; `MONSTER-FIRST` hiện BLOCKED refs/oracle, raw FAIL lịch sử được giữ.

### ITEM-SCANNER-RUNTIME và ITEM-BOND-TRAP-RUNTIME triage · `qa1231` · 23/12/2026

Cả hai ca chạy cùng fixture exact nhưng không phát packet pickup `opcode 124`; runner mới phân loại rõ
thiếu pickup fixture thành BLOCKED và lưu `pickup-*-missing.json`. `ITEM-SCANNER-RUNTIME` report
`local/runs/qa1231-item-bond-scanner-candidate-exact-r1/qa_report.json` (cùng lô với Bond) có verdict
BLOCKED `requires scanner pickup fixture`; `ITEM-BOND-TRAP-RUNTIME` BLOCKED `requires bond-trap pickup
fixture`. Không có FAIL gameplay và không suy ra semantic PASS; cần map/fixture đặt đúng item rồi chạy lại
cả hai ca cùng regression item.

Report SHA-256 `24d0d8a943d4f1b2e4ad79f0be5efabdea73e066325bf655e088a03c69cefce2`; coverage
`983c7571cefd5d964a9d6fd89585329f989d2990f84eb72b4e0b355c855c6d26`; proof sheet
`45f5fa001ab651ea4470be7f79dc81bdd640995ab34b49aa2b44f5360d5c8d7b`.

### PVP-RESCUE candidate exact · `qa1231` · 23/12/2026

`PVP-RESCUE` chạy Wine thật trên Forest07: D cứu A, không tạo kill sớm; hai phía giữ room, action window
và DB lifecycle hợp lệ. Verdict candidate exact **PASS**. Đây là 1 ID P1 được test lần đầu và đóng PASS.

Report `local/runs/qa1231-pvp-rescue-candidate-exact-r1/qa_report.json` SHA-256
`3757477b8413ca9a04ffbb201c5b4f76fa74510b578fe08e72b92dc9a3b8c2d4`; coverage
`2817b4f6b00646cfd8ae893db778fb786b9ff0d8791fff0b01ea1b68133daa3d`; proof sheet
`9c4b89f70f142addc448db9211d8e4fd51f00bf11faabf65e6cc6d5a8bbeec31`. Lượt chạy 164,81 giây,
bundle giữ nguyên candidate exact.

### CAPTAIN-TRANSFER và PVP-CONTACT candidate exact · `qa1231` · 23/12/2026

Gom hai ca cùng fixture bốn chỗ. `CAPTAIN-TRANSFER` (177,92 giây) và `PVP-CONTACT` (73,51 giây) đều
PASS UI anchors, action window, transfer/contact packet và DB lifecycle trên Forest07. Đây là 1 ID P0 và
1 ID P1 được test lần đầu trong candidate hiện hành; cả hai đóng PASS.

Report gom lô `local/runs/qa1231-transfer-contact-candidate-exact-r1/qa_report.json` SHA-256
`480fe9052e5edcc8b90b0772f987e7d146a5b811e0fa73d97f54b26a20235039`; coverage
`b39886de52d62307ba8daa81448756eceb2ddb541c5a7bb981e529cd578d392e`; proof sheet
`f2eeaed4fbff347a577804995558863d2efd4964b41991063a4f4d2306f72c29`.

### ITEM-SENSOR-USE candidate exact triage · `qa1231` · 23/12/2026

Lượt r1 tái hiện raw FAIL `native_tls_room_request 124`, nhưng raw events không có packet `opcode 124`
sau route pickup; inventory exact trước đó không có Sensor fixture. Đây là lỗi harness/fixture, không phải
semantic gameplay. QA runner được sửa ở commit `6f39ec9c` để lưu `pickup-sensor-missing.json` và phân loại
thiếu pickup thành BLOCKED; test regression r2 giữ đúng bundle và trả BLOCKED `requires sensor pickup
fixture; no opcode 124 observed`.

Evidence r1 report `local/runs/qa1231-item-sensor-candidate-exact-r1/qa_report.json` SHA-256
`66c8c5f675f20107c4d260cb6ef6ad65c4d79756e9028ccc8756d55202f714c3`; r2 report
`local/runs/qa1231-item-sensor-candidate-exact-r2/qa_report.json`; report r1 FAIL lịch sử không bị xóa.
Inventory exact dùng verdict mới nhất nên ID hiện là **BLOCKED** (P1), không tính FAIL gameplay; cần fixture
đặt Sensor thật rồi chạy lại ca gốc và regression item liên quan.

### Native desktop anchor blocker · `qa1231` · 23/12/2026

`RC2-EXIT` cần native desktop anchors trên exact refs và bị BLOCKED preflight; `S1-STOP` phụ thuộc cùng
chuỗi login nên dừng với `setup failed in RC2-EXIT`. Report giữ tại
`local/runs/qa1231-s1-stop-exit-candidate-exact-r1/qa_report.json`. Không có Wine gameplay verdict và
không retry khi refs exact chưa có anchor; bước xử lý là bổ sung refs/fixture có hash mới rồi chạy lại cả
chuỗi login-exit/server-stop.

### Room setup and RC2 fixture blockers · `qa1231` · 23/12/2026

`ROOM-TEAM-EARLY` dừng trước gameplay vì exact fixture thiếu oracle `awards`; `tools/qa/wine.py:3179`
ném `KeyError: 'awards'`. Report `local/runs/qa1231-room-setup-candidate-exact-r1/qa_report.json` giữ
NOT TESTED/interrupted. `ROOM-BADGE-EXIT` chạy preflight nhưng thiếu captain và badge fixture, nên BLOCKED
với report `local/runs/qa1231-room-badge-exit-candidate-exact-r1/qa_report.json`. `RC2-GUEST` cần native
desktop anchors và `RC2-PET` cần Unlock All fixture; cả hai BLOCKED trong
`local/runs/qa1231-rc2-pet-guest-candidate-exact-r1/qa_report.json`.

Các ca này chưa được tính PASS/FAIL candidate. Đây là thiếu fixture/oracle/môi trường cụ thể, không quy lỗi
gameplay; thêm dữ liệu sẽ đổi fixture hash nên không retry trên exact bundle cho tới khi pin được input mới.
`ROOM-TEAM-EARLY` đã được chạy lại PASS với fixture mở rộng `2d9a572a…`; trạng thái BLOCKED trên exact
fixture cũ và report ban đầu vẫn được giữ nguyên.

### RC2-PET fixture và route audit · `qa1231` · 23/12/2026

Đã tạo hai DB QA copy từ DB exact để kiểm blocker Unlock All: r1 thêm
`player_pets` (DB SHA `2b0fdc1e1370dd2a7ccf1cdf39840a92a89b2fb2876e58377283a39cdd4c0492`),
r2 thêm cả `kr-item-1600281` và `kr-slot-3` (DB SHA
`ad688117de7eaf151802452a892b45562dfc3616c3468b887d58d59d350d1038`).
Preflight và Wine thật đều chạy đúng server archive `a1354ff4…`; profile đã hiện
Mini Bunny trong ảnh r2–r5, nhưng recipe vẫn không thu được tooltip chấp nhận.

Refs exact có ROI `pet_slot` sai (trỏ vào ô trái cây); refs QA r3 sửa bằng golden
độc lập p534, hash `71d74bc91107862725177174374e3aed106d64483dbf54ce899b334f91d6e355`.
Sau khi đối chiếu ảnh, route tooltip của recipe cũng đã lỗi thời so với layout
client hiện hành; r3–r5 đều giữ **FAIL harness/oracle `A: expected pet`**, không có
packet/gameplay failure. Reports raw được giữ tại
`local/runs/qa1231-rc2-pet-current-r1..r5/`; report r5 SHA
`c7f1a801ee21b2e92f75ea8c71d42ce678202b43e4d5475adebf754be297f2d9`.
Không nâng PASS, không sửa gameplay; cần một tooltip golden/route native đã xác
nhận trước khi retry. Candidate exact và mẫu số 209 không đổi.

### RC2-GUEST desktop environment gate · `qa1231` · 23/12/2026

Đã ghim fixture exact DB/server và dùng `rc2-desk-anchors.json` (fixture SHA
`ae491495b60db58ef656a1db4b46a1adfe4e1bcb42d11d97ab0fa934d4b8676e`). Preflight
refs/catalog đạt, nhưng Wine thật dừng trước khi mở client vì host không có
`fluxbox` trên `PATH`: `FileNotFoundError: need fluxbox on PATH`.
Report `local/runs/qa1231-rc2-guest-current-r1/qa_report.json` SHA-256
`22d9a9ed874b3e3e6cefa0929a3f1696190bd4b559cbbc77477fb563d3900495` giữ
**BLOCKED môi trường**, không có verdict gameplay. Cần cài/cấp fluxbox trong
runner image trước khi chạy lại; không retry khi input môi trường chưa đổi.

### RC3-3 desktop anchor gate · `qa1231` · 23/12/2026

`RC3-3` dùng fixture awards hiện hành (cùng server/client/DB exact nền, refs
`four782`) và preflight catalog/refs đạt. Wine namespace dừng trước login với
`need native desktop anchors`; report
`local/runs/qa1231-rc3-3-current-r1/qa_report.json` SHA-256
`add7be89b713efd4e54454c0bc14c2f19148ac4ec699c1cc03ca00adcad5601f` giữ
**BLOCKED harness/environment**. Không có packet hay gameplay verdict; gom ca
login desktop để chạy sau khi fluxbox và bộ anchor native được cung cấp.

### RC3-14 Unlock All purchase oracle audit · `qa1231` · 23/12/2026

Lượt r1 dừng ở confirm do ROI refs cũ; Codex đối chiếu golden độc lập từ
`qa1220-shop-align-r11` và tạo refs r2 SHA `3df48a51117ed7a2724bd9f64b25861530f00f07e31860cef6f3803ec9653e3b`.
Lượt r2 chạy được tới receipt nhưng server trả `item_key=1600180`, trong khi
recipe yêu cầu SKU Unlock All `1602075`; `cash_spent=0`, `lucci_spent=0`,
`unlock_all=true`. Đây là catalog/fixture/anchor mismatch, không phải lỗi giao
dịch gameplay. Giữ raw reports r1 SHA
`451719f9f5fce6eb1033ff4b1dbe59d9088efb4b5d28ab1c7fcc81010893fb76` và r2 SHA
`5beb04dd4d213605f5e65b570b48c8aa038ef1af5520eb8e604dbfc87c6c0576`, verdict
**FAIL harness/fixture**, chưa nâng PASS; cần shop fixture ghim đúng SKU trước
khi chạy lại ca gốc.

### RC2 practice/solo runtime trên fixture mở rộng · `qa1231` · 23/12/2026

Đã dùng lại đúng server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3` và refs
`11a7a88f6678e8f5a93d2c2ee154b11ed0657fc811e0d7457aa961b4ab4a10cf` với fixture
QA có `awards=[[30,30],[100,100]]`, SHA-256
`2d9a572a719a09988ed6cd94b074ffe64039c0344cc607635a227e0149b5f041`.

- `RC2-PRACTICE` PASS: create/ready/play/result/return-room, UI anchors, action
  window và DB lifecycle. Report
  `local/runs/qa1231-rc2-practice-current-r1/qa_report.json` SHA-256
  `97f103d121b7094efd2b4491d09d01c77b7d61360de9737ba2ccc8569d58f37e`, events
  SHA-256 `25d4b62d815e87ca6928f0b8ae460e7c72e46178a1eb114d897663141e5a20ef`.
- `RC2-SOLO` PASS: solo self-trap loss/result/return-room, UI anchors, action
  window và DB lifecycle. Report
  `local/runs/qa1231-rc2-solo-current-r1/qa_report.json` SHA-256
  `f985a90b09ecf7e332680dc8fa1fe763cb8831d0820cac521c8912e0125daa97`, events
  SHA-256 `52df68598732981045b82574f786843041fe79c2a5d3d310004feb40e519f605`.

Đây là PASS trong scope fixture mở rộng; không kế thừa sang candidate exact vì
fixture exact là `cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0`.
Bảng exact 53 PASS/14 BLOCKED/142 NOT TESTED và mẫu số 209 giữ nguyên. Không có
thay đổi gameplay hay release.

### GE-BUG-011 Dragoni fixture/schema follow-up · `qa1231` · 23/12/2026

Lượt đầu `qa1231-gebug011-expanded-r1` dùng fixture Dragoni cũ và dừng trước
Wine vì server archive `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`
từ chối DB ở bước `2/3 (preparing the account database): Schema`. Report SHA-256
`2dacc30f17d8c3fc90be508b087980b02b5dfd5d5210806c7f3b20601a47e972`; giữ raw,
không chấm gameplay.

Để kiểm tra riêng cơ chế mua, Codex tạo bản sao QA schema-19 từ
`qa1220-rank-f6-lv55-ledger.sqlite`, thêm duy nhất `shop_item_overrides` cho
SKU `4100192`, giá `5000`, tiền Xu, enabled; DB SHA-256
`1310bf0fb216b6e272e031ebd5c18c38bd647e569c2a9b1406ae937ee6c10ba0`, fixture
JSON SHA-256 `5aa5b472c7b218f75261d9446dfec706a32865fb478d4a424f542f64f67a3d69`.
Lượt `qa1231-gebug011-expanded-r2` đạt CATALOG nhưng Wine quét đủ Featured,
Nhân vật, Trò chơi, Trang trí và Bộ đồ mà không thấy title Dragoni trong card;
không có `C→S 506`, dialog mua hay delta DB. Verdict giữ **BLOCKED
(package/catalog fixture)**, report SHA-256
`327c09eb6ae0a0598126603d13010cab55a6ef64cb6f37e47c942ed3294aaf1c`,
`pet-scan.json` SHA-256 `995351989c6dbf30e7f01ce4f5cb5706b3470253817e0f6f5f8646a2ea2fa39f`,
events SHA-256 `16c688201b386b640519cab33a1a839520fafd6a46532a017798c246c6fcceaf`.

Không tiếp tục retry mù hoặc patch gameplay. Bước mở là cung cấp package KR có
stock row `4100192` trong đúng tab/nhóm và giá được xác minh; khi có input đó sẽ
chạy lại ca gốc và kiểm receipt, `pet_type=4`, persistence/relogin.

### BAG-OPEN và ROOM-HOST candidate exact · `qa1231` · 23/12/2026

Gom hai ca cùng login/lobby preflight. `BAG-OPEN` (24,93 giây) mở túi và quay lại giữ nguyên wallet/equipment;
`ROOM-HOST` (33,75 giây) chuyển host và rejoin không giữ Ready cũ. Cả hai PASS UI anchors, action window
và DB lifecycle trên candidate exact. Đây là 2 ID P0 được test lần đầu trong candidate hiện hành và đóng PASS.

Report gom lô `local/runs/qa1231-bag-roomhost-candidate-exact-r1/qa_report.json` SHA-256
`0bd272bda4f23887a9c381f31573e4da3c26e22aafc21bd92183d242a8ab19d8`; coverage
`428de0a43ef5a59e7f1bfc0bbcaadadcba18398c3a95999f323149abaf6655e7`; proof sheet
`b314c16ebe5e364104697d192b7c7748efc7329cd862d312f741224d3728720a`.

### Host-drop lifecycle candidate exact · `qa1231` · 23/12/2026

Gom ba ca cùng fixture và một preflight Wine: `ROOM-HOST-DROP` (66,26 giây), `CAPTAIN-HOST-DROP`
(43,32 giây) và `PVP-HOST-DROP` (45,91 giây) đều PASS. Mỗi ca xác nhận host disconnect, login/rejoin,
Ready và DB/lifecycle đúng theo mode; không suy rộng sang các biến thể drop khác. Đây là 3 ID P0 được test
lần đầu trong candidate hiện hành và đóng PASS.

Report gom lô `local/runs/qa1231-host-drops-candidate-exact-r1/qa_report.json` SHA-256
`8632c557603f303b963d5da25dcad640aaff6b640790b90ffd0ad987ff495f73`; coverage
`08b7fee59121eaa7000af16517f89c89ebda404c254342011a12cd0f543c9fdb`; proof sheet
`6f63ff0504a28696661993169d447ca2037879a544ac0d2478a0fe77deb877d0`.

### SHOP-OPEN candidate exact · `qa1231` · 23/12/2026

`SHOP-OPEN` chạy Wine thật với launcher, vào Shop và quay lại đúng lobby; UI anchors, action window và DB
lifecycle đều PASS trên candidate exact. Đây là 1 ID P0 được test lần đầu trong candidate hiện hành và đóng
PASS. Coverage chỉ xác nhận mở/thoát Shop, chưa suy rộng sang catalog mua bán hay item runtime.

Report `local/runs/qa1231-shop-open-candidate-exact-r1/qa_report.json` SHA-256
`4f0b4f72b9c3eabd6e3206b0aa5d1afe59a229f4904d6e940f01aad2ee516148`; coverage
`c0f303087aa04e1393ea7fdd4f530265eff4741ab4e850ac4cf2edcc3691288c`; proof sheet
`d1e47b2367980508a3e21a03e74a574e56f5e97d5e4b6e04a9200e9f724d92cc`. Lượt chạy 26,55 giây,
bundle giữ nguyên server/client/DB/fixture/refs hash candidate exact.

### PVP-REWARDS fixture blocker · `qa1231` · 23/12/2026

`PVP-REWARDS` không tạo verdict candidate: runner dừng trước Wine ở `tools/qa/wine.py:3179` vì fixture exact
không có oracle `awards` (`KeyError: 'awards'`). Report
`local/runs/qa1231-pvp-rewards-candidate-exact-r1/qa_report.json` giữ trạng thái NOT TESTED/interrupted;
đây là thiếu fixture/oracle của harness, không phải FAIL gameplay. Fixture hiện có hash exact
`cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e`; thêm awards sẽ đổi fixture hash nên
chưa tự nâng candidate. Bước kế tiếp là đối chiếu receipt/award oracle từ cùng DB rồi tạo fixture mở rộng có
hash mới, sau đó chạy lại ca gốc; không retry route khi chưa có oracle.
Việc này đã hoàn tất trong scope fixture mở rộng `qa1231-pvp-rewards-awards-current-r1`;
PASS mới và giới hạn hash được ghi ở mục fixture mở rộng phía trên.

### CAPTAIN-COLORS candidate exact · `qa1231` · 23/12/2026

`CAPTAIN-COLORS` chạy Wine thật trên Forest07 với đủ bốn màu; green chỉ thắng sau khi red, blue và yellow
bị loại. UI anchors, action window và DB lifecycle đều hợp lệ. Đây là 1 ID P0 được test lần đầu trong
candidate hiện hành và đóng PASS; không suy rộng sang map màu khác.

Report `local/runs/qa1231-captain-colors-candidate-exact-r1/qa_report.json` SHA-256
`0b314637ce3dda7749ef26a68fda03a630903762220c107154728c9258cc2651`; coverage
`99c60b8bf726a365b2442f22ef5d9e8028768efaad5090844a88c663fa7556c5`; proof sheet
`433b8edfd6e8f3a7a12373298049f32ab41cbf328ddcd05cb3154fea6128eae1`. Lượt chạy 164,44 giây,
bundle giữ nguyên server/client/DB/fixture/refs hash candidate exact.

### PVP-RETEAM và CAPTAIN-RETEAM candidate exact · `qa1231` · 23/12/2026

Gom hai ca reteam cùng fixture và một preflight Wine. `PVP-RETEAM` (169,30 giây) và `CAPTAIN-RETEAM`
(87,09 giây) đều PASS với reset-ready, đổi màu, action window và DB lifecycle trên Forest07. Đây là 2 ID
P0 được test lần đầu trong candidate hiện hành và đóng PASS; không suy rộng sang luật reteam khác map.

Report gom lô `local/runs/qa1231-reteam-candidate-exact-r1/qa_report.json` SHA-256
`d2ad9465a827c2b9a513820ffb8f0fd5b72affc8824ac36e0807c70d57413fde`; coverage
`809fe9ceb23270b5e1d6edfbd6a0745e532b1d75473dd531d0074700b3d6e799`; proof sheet
`3f9843dac07dc04a36f743cf36295fe2c1cf4354611f1c9e1134a0ec75b40e42`.

### CAPTAIN-COLORS-LAST và PVP-COLORS candidate exact · `qa1231` · 23/12/2026

Gom hai ca cùng fixture và một preflight Wine để kiểm tra nhánh kết thúc theo màu. `CAPTAIN-COLORS-LAST`
(153,07 giây) và `PVP-COLORS` (81,27 giây) đều PASS với đủ UI anchors, action window và DB lifecycle
trên Forest07. Đây là 2 ID P0 được test lần đầu trong candidate hiện hành và đóng PASS; không suy rộng
sang map màu khác.

Report gom lô `local/runs/qa1231-colors-last-candidate-exact-r1/qa_report.json` SHA-256
`3bd262af5b2c18bb1d4bf55191400ae7fb6ec367828945862e2b5f0c0f562a3f`; coverage
`0ea5ed4d81b68d4e11d4f3fc791034f7017b618530f166f8b3fb3f8c6b693f88`; proof sheet
`15759d26d91f4841c92472189a0e29972a683deb3f7c222e41152db6a6cfc36c`.

### CAPTAIN-COLORS-FIRST và PVP-COLORS-FIRST candidate exact · `qa1231` · 23/12/2026

Gom hai ca cùng fixture và một preflight Wine để giảm thời gian khởi động. Cả hai chạy trên Forest07
với route bốn màu, đủ UI anchors, action window và DB lifecycle; `CAPTAIN-COLORS-FIRST` và
`PVP-COLORS-FIRST` đều **PASS** trên candidate exact. Đây là 2 ID P0 được test lần đầu trong candidate
hiện hành và đóng PASS; không suy rộng sang map màu khác.

Report gom lô `local/runs/qa1231-colors-first-candidate-exact-r1/qa_report.json` SHA-256
`52a96166d317a91436d717bb93db6d216f2489dedaabbc38bd9a3afdd4731cf3`; coverage
`ee0aa742682696953b16275fceb7e3c77a8f7672b04aedd69bee243113623c4f`; proof sheet
`ef4b0e174062b643692839cea3c69c8bad418eb8e6676d33443d9bde263c8f33`. Thời gian hai ca lần lượt
154,87 giây và 72,54 giây; bundle giữ nguyên server/client/DB/fixture/refs hash candidate exact ở đầu file.

### CAPTAIN-TRANSFER-DROP candidate exact regression · `qa1231` · 23/12/2026

`CAPTAIN-TRANSFER-DROP` chạy lại trên cùng fixture Captain 2P/bot để xác nhận host transfer sau các lượt
Captain sáu người. Wine thật thu đủ UI anchors, action window và DB lifecycle; verdict vẫn **PASS** trên
candidate exact. Đây là regression của một ID đã PASS cùng hash, không cộng thêm coverage ID.

Report `local/runs/qa1231-captain-transfer-drop-candidate-exact-r1/qa_report.json` SHA-256
`73a28caf445c09ce2ebebf73fee90a2edb7574cea262a347e96bf04df0a2c7d3`; coverage
`46c30561645083e5b0dbe7181d30c2c0c7eb3f2db8d38efbbdf9e16fb4bca46e`. Lượt chạy 208,13 giây,
được thực hiện để xác nhận route sau thay đổi harness và giữ regression liên quan P0.

### CAPTAIN-START candidate exact regression · `qa1231` · 23/12/2026

`CAPTAIN-START` được chạy lại trên cùng candidate exact để xác nhận route Captain sau các lượt sáu người.
Lượt r1 bị **BLOCKED harness** trước khi mở Wine vì shell bên ngoài giữ `.kr-wine-runtime.lock`, xung đột
với khóa nonblocking của runner (`[Errno 11] Resource temporarily unavailable`). Report r1 được giữ nguyên;
không quy lỗi gameplay. Sau khi bỏ khóa ngoài và để `tools/qa/wine.py` tự lấy lease, r2 PASS: hai client
đến arena chơi được, thấy đủ hai leader, action window và DB đều hợp lệ.

Report r2 `local/runs/qa1231-captain-start-candidate-exact-r2/qa_report.json` SHA-256
`27e9950da27428ff6f3432603fd264eb81ae67fde156c665dd66586cde01680e`; coverage
`478aba73b7ae308950de643ca595acc6d08fadf7ba8e2358020e5b7435bd5522`. Đây là **1 regression** có lý do
xác nhận bản sửa cách lấy khóa và route P0; không tăng số ID PASS và không thay đổi mẫu số.

### CAPTAIN-SIX-CONTACT candidate exact · `qa1231` · 23/12/2026

`CAPTAIN-SIX-CONTACT` chạy Wine thật đủ sáu client trên Forest07, đúng server/client/DB/fixture
candidate exact và refs đã ghim. D bắt đội trưởng đỏ A; probe đồng đội đỏ E trước khi đội trưởng vàng C bị loại;
runner ghi hai lần captain elimination, sáu result/payment và hủy placement của đội đã thua. Không có retry
được tính thêm ID. Verdict candidate exact **PASS**.

Evidence report `local/runs/qa1231-captain-six-contact-candidate-exact-r1/qa_report.json` SHA-256
`a50033460384863a0d934a79d097e21e0d01f6f543d1306142513254842fab0c`; coverage
`462bbbf316244224ea4fdd0e2088721440b6429d77f841fb4bbc37ad157ee9f3`; proof sheet
`343dc293c31e3fcced8abf1ed9eb8d2996a3336a92eb3275fe79943ce2d219b8`. Lượt chạy 227,04 giây,
head `954c10dc`, runner `cfefa005`, server/client/DB/fixture giữ nguyên hash candidate exact ở đầu file.
Đây là một ID P0 được test lần đầu và đóng PASS; coverage mode/map/lifecycle là Captain 2v2v2,
Forest07, contact/elimination, sáu result và settlement.

### PVE-BOSS và BOSS-WIN candidate exact · `qa1231` · 23/12/2026

Đã khôi phục server archive cũ từ `local/runs/qa1222-tournament-bind-v2.tar.gz`,
SHA-256 `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`;
không có file nào bị xóa. Refs `four782-refs.json` thiếu preview Boss nên Codex
tự duyệt bổ sung locator `preview_MonWarsBBR` từ `monster456-refs.json` (ảnh
`local/runs/qa1129-mon435/MAP-FIRST/1/008-A-interrupted.png`, crop
`[490,350,635,474]`, threshold 10). Quyết định fixture/oracle này được ghi lại
bằng refs SHA-256 `11a7a88f6678e8f5a93d2c2ee154b11ed0657fc811e0d7457aa961b4ab4a10cf`;
hash refs cũ vẫn còn trong các report lịch sử.

`PVE-BOSS` chạy Wine thật hai client trên đúng server/client/DB/fixture candidate,
đủ 10 hit Boss, HP hai phía và chuỗi `205 → 600 → 198` sang Golem; verdict
**PASS**. Report SHA-256 được lấy từ
`local/runs/qa1231-pve-boss-candidate-exact-r1/qa_report.json` là
`43355f7ba51744350ce686463247d0dfef70558959dcda526dbfa5fd5bc85cad`;
`events.json` là `b55b20cfa9729120855955f4eb7a1d0ce8a96c7b1bd15babbe9236d10a2be33b`
và `boss-semantic.json` là `ff1063060f1ad265ab118b71ff93f2514d985c3bc4790a13374605963006f24e`.
Đây là 1 ID P0 mới test và đóng PASS.

`BOSS-WIN` dùng cùng bundle và đã qua Boss transition, nhưng runner `clear_arena`
để người chơi chết khi mới dọn 3/18 Golem. Giữ **BLOCKED harness/route** (không
quy lỗi gameplay); report tại
`local/runs/qa1231-boss-win-candidate-exact-r1/qa_report.json`, raw packet/ảnh/
`actions.jsonl` cùng thư mục (report SHA-256
`690f2000f0d3d84af553728bb69de8ba78b983d2651cf25ad3c3abe4c70bcc2f`). Cần sửa route dọn Golem hoặc fixture map rồi chạy
lại ca gốc; không retry khi chưa có thay đổi harness.

Sau khi thêm cửa sổ chờ một giây sau `205 → 600 → 198` trong `tools/qa/wine.py`
(commit `e0fcfe14`), chạy lại `qa1231-boss-win-candidate-exact-r2` đã dọn đủ
18/18 Golem, thu hai result PERFECT, payout/DB delta và lobby return. Verdict
candidate exact **PASS**. Report SHA-256
`ef64a8882df64929aeb409a8064ec4272a846d0705ec5cd52dca6ee6303237da`, events
`a0cced965344141e9076c90fedc79344a8b261bf347d60ce65c7d895840fcadc`, settlement
`a49ea5cd6b414c540e4efc1142fa8737098eb7b32df3dd7366a585eb60ef83ad`; fixture
refs SHA `11a7a88f6678e8f5a93d2c2ee154b11ed0657fc811e0d7457aa961b4ab4a10cf`.
Lượt r1 BLOCKED vẫn giữ trong lịch sử; verdict ID hiện hành được tính PASS một lần.

`BOSS-DEFEAT` chạy tiếp trên cùng exact bundle/fixture, hai phía hạ Boss rồi tự
đặt bom ở hai đầu Golem. Thu đủ HELP marker, hai bảng THUA, settlement và DB
không nhân đôi thưởng; verdict **PASS**. Report SHA-256
`9796755996fa489d19e9fb95cf0f83cd00ec5b889642da63126fc07dc3d671fd`, events
`18ffc6657a6af85b18f2be9ccda6c08b5bafff5519ecaf8be2218f3f2d6d33a6`, settlement
`e4aaf4ec6f3e4317059246a5aaa7734e1aa4bf977986b5cb7cf940d96875f248` tại
`local/runs/qa1231-boss-defeat-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`SNOW-DEFEAT` chạy Wine thật hai phía trên cùng exact bundle/fixture; cả hai đặt
bom tách nhau, nhận HELP, bảng THUA và settlement đúng một lần. Verdict **PASS**.
Report SHA-256 `13410bc7233b0c9b29e127b3f7643299ff9550bc74f2b57177816b403aafd462`,
events `eacc563447d6eda18841597d0e846d5862eff079b0c0323e789995fea372770d`,
settlement `0dfc700fc8c1afd98a0e003e38945382c331308603ba826735d33f72da381c65` tại
`local/runs/qa1231-snow-defeat-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`BOSS-HOST-QUIT` chạy trên exact candidate với hai client: guest đánh một lần,
host rời, guest đánh tiếp hai lần từ cùng ô; HP relay được giữ đúng, không phát
thưởng và DB/lifecycle hợp lệ. Verdict **PASS**. Report SHA-256
`df2750761c422d48d1628e13a7478c6915587c29e07630ee45372d3ea4753156`, events
`26300f3437d9ee71ccc88fab537641899874caace241166ff6803a9169641a5b` tại
`local/runs/qa1231-boss-host-quit-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`BOSS-GUEST-QUIT` chạy đối xứng trên exact candidate: host đánh trước, guest rời,
host đánh tiếp hai lần; HP/relay và lifecycle không mất đồng bộ, không phát thưởng.
Verdict **PASS**. Report SHA-256
`d340e2cc4b4e0a093ad10692fa3c2f7bf53eb53acc56c7b3573be98ce7f51111`, events
`d33481bcda9f48fc3558f6ddfbe086bc9c0847c29d7c8c26eec5e6432a8879f5` tại
`local/runs/qa1231-boss-guest-quit-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`PVE-MOBS` chạy một phiên bounded 4 phút 42 giây trên exact candidate, gom spawn
AI, hit/damage sync, loss settlement và objective win. Hai phía khớp packet,
ảnh và DB; verdict **PASS**. Report SHA-256
`4887bc98e0b8a969be199d8c34d0edd3f31b19d95cbbc9dce8385cbec2b2d849`, events
`b93e74c46533f8e0fb3ea0075f0f36cc2eecdc8faf3c661e22342f47a716fe75`, semantic
`312c47f60f66d2d5ac8bd575bd92a0d20f7551a5d8bf89e793f1dbfb146201b3` tại
`local/runs/qa1231-pve-mobs-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`PVP-SIX` chạy đủ sáu client thật trên Forest07: ba đội hoàn tất, sáu result
label và sáu khoản thanh toán khớp nhau. Verdict **PASS**. Report SHA-256
`176db2534688243e5cf6f79ac916f3aae210b1993d36fe89039638f190796e12`, events
`009ebe68ab5a8aaf21f4bec4e18785f0b5b06bdad2ec29127ff41bf9872fb078`, settlement
`96cc5969e3ddcd20542761d680af3088e7a939c17423db185081aaa4c05b5b94` tại
`local/runs/qa1231-pvp-six-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`CAPTAIN-SIX` chạy đủ sáu client với ba đội; chỉ hai đội trưởng bị loại, cả sáu
màn hình nhận label và payment đúng. Verdict **PASS**. Report SHA-256
`e6072e2819ecff843dc8d04fe1127480d89bdf46100bbcaaca741ddbe7fac957`, events
`7dfb41f487c0a7174eacdb046a8d549f942071d087a7c0cb3a07e835196d0be6`, settlement
`96cc5969e3ddcd20542761d680af3088e7a939c17423db185081aaa4c05b5b94` tại
`local/runs/qa1231-captain-six-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`CAPTAIN-SIX-IDLE` chạy sáu client với chỉ A và C tự loại, D/F đứng yên; hai
captain elimination, sáu result label và payment đều khớp. Verdict **PASS**.
Report SHA-256 `2fe7e00906920877133081fecb52996c9ff2ffba220f8b3a4906925ed66e3b4d`,
events `12c261229a51bf0d01aa0e8ce5d09a9fc346743b64f36423317e87dadf76f7b4`,
settlement `96cc5969e3ddcd20542761d680af3088e7a939c17423db185081aaa4c05b5b94`
tại `local/runs/qa1231-captain-six-idle-candidate-exact-r1/`. Đây là 1 ID P0 mới đóng PASS.

`BOSS-LOSS-HOST` và `BOSS-EXIT-ROSTER` được thử preflight nhưng BLOCKED cùng
nguyên nhân: fixture exact chưa có ba món `monster456` ở slot 125/130/131 cho
actor A trong oracle màu; report lần lượt tại
`local/runs/qa1231-boss-loss-host-candidate-exact-r1/` và
`local/runs/qa1231-boss-exit-roster-candidate-exact-r1/`. Giữ raw blocker cụ thể,
không quy lỗi gameplay. Fixture đã được mở rộng và hai ca PASS ở mục Monster
outfit phía trên; candidate exact cũ vẫn không đổi vì hash fixture khác.

Đợt này không đăng ký ID mới; `PVE-BOSS`, `BOSS-WIN`, `BOSS-DEFEAT`, `SNOW-DEFEAT`,
`BOSS-HOST-QUIT`, `BOSS-GUEST-QUIT`, `PVE-MOBS`, `PVP-SIX` và `CAPTAIN-SIX` là 9 ID được test lần đầu và
đóng PASS. Đã chạy 1 regression
mới cho matcher map F2 và 22 regression F2 integration, cùng 2 regression candidate
exact cho PVP 2v2; các retry cũ vẫn gộp theo ID, không cộng mẫu số.
Các FAIL/BLOCKED lịch sử khác được giữ nguyên.

`GE-BUG-001` đã sửa ở `room_io.rs`: mọi biến thể `Fm_`, `CaJJ_`, `ExBula` và
`RetroWriggleN` theo đúng họ component được arm F2; kiểm âm Forest07 và
`Fm_AIBtlForest24` vẫn rơi về đường chưa đo. Coverage mode/map/lifecycle của
đợt này là static map-family dispatch và runtime integration guard; chưa tạo
PASS Wine mới vì host thiếu namespace/fixture cho lô tiếp theo.

### WIN10-2K VM thật · `qa-p0-win10-2k-current-r2` · 23/12/2026

Đã giải quyết blocker thiếu `qemu-10-root` bằng cách dùng overlay riêng trên
image chỉ đọc `/home/admin/boom/vm-base/system.qcow2`, isolation `unshare` +
`bwrap --ro-bind / /`, và không dừng tiến trình Wine hiện có. Windows 10 Pro
19045 chạy thật ở 2560×1440, DPI 96. Lô bounded hoàn tất cài package, BoomServer
GUI, S1 connect/login, Shop, MyPage, CustomMap, Plaza, phòng chờ, bot battle,
F11 borderless và resize 4:3; hai phía S1/O1 đều có round start, không có crash
hoặc dump. `WIN10-2K` chuyển **BLOCKED → PASS** lịch sử, không nâng verdict
candidate exact.

Evidence: `local/runs/qa-p0-win10-2k-current-r2/win10_2k_report.json` (SHA-256
`78f35a8487e8096d03f5f6a2a89c1a5b34c5791cf32ce0aceca509ce83191591`),
`qa_report.json` (SHA-256 `d68c9ca9f96c3d7b8d8cb0e68bc41ff924e6491c7f7282dd90f722433ef1e816`),
screens và logs cùng thư mục. Package fixture SHA-256
`0a4987ca8c8e0426b54e3bd80acab5ca9b11d7607604cba0c59fcd8d2ed270b2`; server
manifest `40fb432f68ffdcbca59691567c2ab0f37a761deac9180510b0d380809a5793e8`,
player manifest `01376f9413feb7ec65f6e8e79a3a0e862e9a34cba84e0d26eb33e76205def368`,
DB/admin-state observation digest `2dd5d80fa935ce2992ce32295612227c58d1bcf06e02e5b71ba56b591bb4aaf2`.
VM image SHA-256 `18671d30da42039bb7c8668abbd8bf28254ac192a8d19bbf6dae6696942eacd5`.
Đây là environment gate với lifecycle/UI evidence; không suy rộng thành PASS
candidate exact khi server/client/DB/fixture khác bộ hash nghiệm thu.

### Candidate exact multiplayer · 23/12/2026

Đã tìm lại fixture private `/tmp/qa-captain-candidate.json` (SHA-256
`cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e`) và chạy
bounded trong `unshare -Urn` với đúng server `a1354ff4…`, client
`1cec7ae3…`, DB `c2c55f00…`, refs `f8834726…`. `PVP-FOUR` PASS với bốn client,
đủ kết quả bốn phía, payment/DB delta và packet event; report SHA-256
`9ab5016973b7711dfcaa4b4b5729af8868c18941345f993755af7e526a3de6f9` tại
`local/runs/qa1231-pvp-four-candidate-r1/`. Regression `PVP-FOUR-DROP` PASS
với host drop, ba kết quả và rejoin cùng phòng; report SHA-256
`a6c7eb0a1cfe5ea359711bcef8fd833d35ebb84adfc2859f0c3308c2d93fc556` tại
`local/runs/qa1231-pvp-four-drop-candidate-r1/`. Candidate exact hiện có
**7 PASS, 202 NOT TESTED**; chưa nâng các ca khác bằng hash ngoài candidate.

`PVP-DRAW` PASS với hai phía cùng bị loại, nhãn HÒA và payment mỗi người;
report SHA-256 `e97ea9c68e7530fd282541a404fb3ee555a009eefe195688407b801ee1262c87`
tại `local/runs/qa1231-pvp-draw-candidate-r1/`. Regression `PVP-STALEMATE`
PASS với đồng hồ bounded, hòa và thưởng hai phía; report SHA-256
`96d4ef3d7e0bc10046d7d6bf8f02ad602dc758d0cc0544a11a8f00d2d8afd11c` tại
`local/runs/qa1231-pvp-stalemate-candidate-r1/`. `PVP-QUIT` PASS với hai phía
thoát lần lượt, forfeit, reward và rejoin; report SHA-256
`e428f8699c09bfaf1e483150398ebab9a2a8934f7da184587ec3d84af0eb649c` tại
`local/runs/qa1231-pvp-quit-candidate-r1/`.

Đã thêm regression guard cho lỗi peer MyPage `C→S 69` từng thấy ở probe P499:
`MyPageSelect69` phải chấp nhận `flag=0` không có `local_index`, và service
validator phải tăng budget đúng một lần. `kr-wire` F4/MyPage đạt 13/13; nhóm
`kr-service::ingame_tls` đạt 42 PASS, 1 ignored. Đây là khóa hồi quy parser/
validator, chưa phải verdict Wine mới và không thay đổi bảng coverage.

Lượt kiểm lại `qa1231-ranked-candidate-r1` dùng đúng candidate exact nhưng registry
chưa có recipe tự động cho `RANKED-SUPER`; runner dừng ở preflight/manual plan và ghi
**BLOCKED** (`RANKED-SUPER/1`, report giữ nguyên). Không suy PASS từ probe Rank
human-vs-human khác fixture và không retry route manual khi chưa có oracle/recipe mới.
Tại thời điểm lượt này verdict candidate exact là **7 PASS, 1 BLOCKED, 201 NOT TESTED**;
BLOCKED này không xóa PASS lịch sử ở hash khác.

### CAPTAIN-RESCUE candidate exact · `qa1223-captain-rescue-candidate-exact-r2` · 23/12/2026

`CAPTAIN-RESCUE` là ID P0 được test lần đầu trên đúng candidate exact. Wine thật
đã thu đủ UI anchors, cửa sổ hành động cứu đội trưởng, result/return-room và
delta DB; D cứu captain A (`SAVE 01`), red chỉ thắng sau khi captain B bị hạ.
Verdict **PASS** trong đúng phạm vi Forest07, hai phía và fixture hiện hành.
Report SHA-256 `84dab31c04caf3000b19c00698a73edd577c786874853cd36b96bd0ff4155bed`;
server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
fixture `cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e`,
refs `f8834726af61e698fa910c5f159286f728fc9a3f042577e73595cf3968aa8346`.
Candidate exact được cập nhật thành **8 PASS, 1 BLOCKED, 200 NOT TESTED**;
`CAPTAIN-RESCUE` là 1 ID mới test và đóng PASS, không cộng retry khác hash.

### ROOM-QUIT candidate exact · `qa1223-room-quit-candidate-exact-r1` · 23/12/2026

`ROOM-QUIT` đã qua preflight và mở được lifecycle hai client, nhưng runner dừng
trước thao tác forfeit vì fixture refs `four782-refs.json` thiếu golden
`award_B_xp_lv55`. Đây là **BLOCKED fixture/oracle**, không phải FAIL gameplay;
không tự dùng ảnh level khác hoặc nới oracle. Report SHA-256
`b582cc96b601e6a19082df8d055af4903a79d13d60df0dd3f35bd7b32c40b905` tại
`local/runs/qa1223-room-quit-candidate-exact-r1/qa_report.json`. Cần bổ sung golden
level 55 hoặc quyết định oracle từ chủ dự án trước khi chạy lại; chuyển sang ca
Monster độc lập trong lúc giữ blocker này. Candidate exact tạm thời là **8 PASS,
2 BLOCKED, 199 NOT TESTED**.

### GOLEM-LANE candidate exact · `qa1223-golem-lane-candidate-exact-r1` · 23/12/2026

`GOLEM-LANE` là P0 Monster độc lập chạy ngay sau blocker forfeit. Hai client
Wine thật cùng vào `MonGolem01`, ghi nhận ba lần loại Golem ở lane thấp trên cả
hai stream rồi thoát về lobby; không suy rộng thành stage-clear hay reward.
Verdict **PASS** trong đúng phạm vi lane/fixture này. Report SHA-256
`9ec731415a220cc23e65aee9d8cd6b311726320036916d85c9065596829ff1a6`;
server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
fixture `cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e`,
refs `f8834726af61e698fa910c5f159286f728fc9a3f042577e73595cf3968aa8346`.
Đây là 1 ID P0 mới test và đóng PASS; candidate exact hiện **9 PASS, 2 BLOCKED,
198 NOT TESTED**.

### Oracle `award_B_xp_lv55` và ROOM-QUIT retest · 23/12/2026

Theo quyền tự duyệt oracle mới, Codex đã đối chiếu `new_exp_permille=20` trong
packet/DB của `ROOM-QUIT` với ảnh result cùng candidate từ
`qa1223-captain-rescue-candidate-exact-r2/CAPTAIN-RESCUE/1/054-A-result.png`;
crop `[277,362,326,376]` hiển thị `EXP + 02.0%`, đúng công thức level 55.
Đây là golden cùng server/client/DB/fixture, SHA ảnh
`65bbbde3f6cec35be41454b7a817a550fac1069f574450a60add234bfdf2061a`;
refs sau khi thêm key `award_B_xp_lv55` SHA
`28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Golden tạm dùng ảnh khác hash đã bị loại, không dùng làm oracle nữa.

`qa1223-room-quit-candidate-exact-r3` chạy lại trọn forfeit, reward, result,
return-room và DB delta trên candidate exact; verdict **PASS**. Report SHA-256
`0eea0ac73424f82a004ffc81a573eee5d2e9ea2f35b368609a412ada9ea2f7c2`.
`ROOM-QUIT` là 1 ID mới đóng PASS; ca BLOCKED r1 và FAIL r2 giữ nguyên raw lịch sử,
không làm mất dấu retry. Candidate exact sau retest là **11 PASS, 1 BLOCKED,
197 NOT TESTED**.

### GOLEM-SYNC candidate exact · `qa1223-golem-sync-candidate-exact-r1` · 23/12/2026

Hai client Wine thật trên `MonGolem01` ghi nhận chuyển động arena, relay loss,
lobby return và DB khớp ở cả hai stream; không suy rộng thành stage clear/reward.
`GOLEM-SYNC` PASS trong phạm vi fixture hiện hành. Report SHA-256
`cc219c512bc05d99837abca19c9071d0cbab674ea4932408b8b15315deae3109`.

### CAPTAIN-TRANSFER-DROP candidate exact · `qa1223-captain-transfer-drop-candidate-exact-r1` · 23/12/2026

Ca P0 Captain 2v2 đã kiểm hai vòng: sau khi D hạ captain A, host B bị rớt ở
rematch nhưng round không kết thúc sớm khi D còn sống; rejoin/Ready, result và
DB settlement khớp. Verdict **PASS** trong Forest07 và fixture hiện hành, không
suy rộng sang map Captain khác. Report SHA-256
`8ea28abf2c1d40865026a95a88eae24fb057b7b093921f143e592fff14be198e`;
server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
fixture `cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e`,
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **12 PASS, 1 BLOCKED,
196 NOT TESTED**.

### CAPTAIN-FOUR-DROP candidate exact · `qa1223-captain-four-drop-candidate-exact-r2` · 23/12/2026

Lượt r1 dừng ở harness vì Wine prefix B còn hiện “configuration is being updated”
và không tạo game window; report FAIL được giữ nguyên, không quy gameplay. Sau khi
prefix ổn định, r2 chạy trọn Captain 2v2: captain disconnect kết thúc round đúng,
ba result/receipt và rejoin cùng phòng khớp UI/action/DB. Verdict **PASS** trong
Forest07 và fixture hiện hành. Report SHA-256
`306c780b0bb087673d0690138fabed743f7eddccf4e106aaf0b09de73ec6fd71`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **13 PASS, 1 BLOCKED,
195 NOT TESTED**.

### CAPTAIN-QUIT candidate exact · `qa1223-captain-quit-candidate-exact-r1` · 23/12/2026

Captain host thoát giữa trận với đồng đội còn sống; round kết thúc đúng theo
captain, ba result/receipt, reward và rejoin cùng phòng khớp UI/action/DB.
`CAPTAIN-QUIT` **PASS** trong Forest07 và fixture hiện hành. Report SHA-256
`972206c8c00415d7c818f5f9117088b518858ebeaefa49e54fedc4e26954d5dd`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **14 PASS, 1 BLOCKED,
194 NOT TESTED**.

### PVP-FOREST12 candidate exact · `qa1224-pvp-forest12-candidate-exact-r1` · 23/12/2026

Ca P0 PvP trên Forest12 chạy hai phía với đầy đủ ready, trận, hạ đội thua,
result, reward, return-room và DB delta; bốn result/receipt khớp và không có
duplicate settlement. Verdict **PASS** trong Forest12 và fixture hiện hành,
không suy rộng sang map khác. Report SHA-256
`96ec1ae84d6e39bbad5ad89e950877cc52f11b81de7f326d991b9b1dc02637c5`;
server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
fixture `cb702136f9012e1c5e5a26985109854967f31de1d73f7041deadbc2ca8c17a0e`,
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **15 PASS, 1 BLOCKED,
193 NOT TESTED**.

### CAPTAIN-FOREST12 candidate exact · `qa1224-captain-forest12-candidate-exact-r1` · 23/12/2026

Ca P0 Captain trên Forest12 kiểm ordinary death không kết thúc sớm, captain loss
kết thúc round, result/reward/return-room và DB delta khớp hai phía. Verdict
**PASS** trong Forest12 và fixture hiện hành, không suy rộng sang map khác. Report
SHA-256 `7268b18ce95606f152f48814e5f6c1d43a33ca50f577317eff20a04620c93b5e`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **16 PASS, 1 BLOCKED,
192 NOT TESTED**.

### PVP-FOREST14 candidate exact · `qa1224-pvp-forest14-candidate-exact-r1` · 23/12/2026

Ca P0 PvP trên Forest14 chạy đủ ready, trận, hạ đội thua, result/reward,
return-room và DB delta; bốn result/receipt khớp, không duplicate settlement.
Verdict **PASS** trong Forest14 và fixture hiện hành, không suy rộng sang map khác.
Report SHA-256 `2938d1cfb0c589956facb53b45b28b69cc7d56b71aa60703ac50661a7dee2ca9`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **17 PASS, 1 BLOCKED,
191 NOT TESTED**.

### CAPTAIN-FOREST14 candidate exact · `qa1224-captain-forest14-candidate-exact-r1` · 23/12/2026

Ca P0 Captain trên Forest14 kiểm ordinary death không kết thúc sớm, captain loss
kết thúc round, result/reward/return-room và DB delta khớp hai phía. Verdict
**PASS** trong Forest14 và fixture hiện hành, không suy rộng sang map khác. Report
SHA-256 `268e2f505158b5786a93a996ad3a95aafafa5947f0c90e2e8bbc6050dbeaf27c`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **18 PASS, 1 BLOCKED,
190 NOT TESTED**.

### PVP-FOREST02 candidate exact · `qa1224-pvp-forest02-candidate-exact-r1` · 23/12/2026

Ca P0 PvP trên Forest02 chạy đủ ready, trận, hạ đội thua, result/reward,
return-room và DB delta; bốn result/receipt khớp, không duplicate settlement.
Verdict **PASS** trong Forest02 và fixture hiện hành, không suy rộng sang map khác.
Report SHA-256 `e47070d09c2ce7f1bae6164f08494ef3660c89ef9d84e90a251a17fb884bcc22`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **19 PASS, 1 BLOCKED,
189 NOT TESTED**.

### CAPTAIN-FOREST02 candidate exact · `qa1224-captain-forest02-candidate-exact-r1` · 23/12/2026

Ca P0 Captain trên Forest02 kiểm ordinary death không kết thúc sớm, captain loss
kết thúc round, result/reward/return-room và DB delta khớp hai phía. Verdict
**PASS** trong Forest02 và fixture hiện hành, không suy rộng sang map khác. Report
SHA-256 `5055f0a5995dab97305d89aede631f99eb19529750ded6606131f18196befb8b`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **20 PASS, 1 BLOCKED,
188 NOT TESTED**.

### GOLEM-WIN candidate exact · `qa1224-golem-win-candidate-exact-r1` · 23/12/2026

Ca P0 Monster hoàn tất mục tiêu `MonGolem01`: hai client loại đủ Golem, nhận
PERFECT/result, payout và lobby return; UI/action/DB khớp, không suy rộng sang
Boss chain hoặc map Monster khác. Verdict **PASS** trong fixture hiện hành. Report
SHA-256 `f4e3236e25f4e48247fe584fe41f38f24162aa30958ec52f8585c0c5a72952dc`;
refs `28ed061c6f5f1bc6025533ffbb1cea1d64f5d85a413743870d1a443d0de399f4`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **21 PASS, 1 BLOCKED,
187 NOT TESTED**.

### GOLEM-DEFEAT candidate exact · `qa1224-golem-defeat-candidate-exact-r3` · 23/12/2026

Lượt r1 chỉ `NOT TESTED` vì xdotool timeout, r2 dừng trước gameplay do thiếu
`award_A_xp_lv55`; cả hai raw report được giữ nguyên. Theo quyền tự duyệt, packet/DB
ghi `new_exp_permille=6` ở level55 và ảnh settle cùng candidate
`qa1224-golem-defeat-candidate-exact-r2/GOLEM-DEFEAT/1/023-A-settle0.png` hiển thị
`EXP + 00.6%`; ảnh SHA `5ea9722849c45101a91f74221e7db06145d4b568f4d403865af95e566ff72593`,
refs sau khi thêm key SHA `21298a204064a725f8034b33a519ca148a981d7071550d2d74e8587f653fade5`.
`qa1224-golem-defeat-candidate-exact-r3` chạy trọn hai phía tự hạ, HELP markers,
loss panels, settlement và DB; verdict **PASS** trong `MonGolem01` và fixture hiện
hành. Report SHA-256 `ad3eed6df62bcbdee9d993cb431e25c10390594a426f67c2aebe2e5e3bdfb3ee`.
Candidate exact hiện **22 PASS, 1 BLOCKED, 186 NOT TESTED**.

### PEN-DEFEAT candidate exact · `qa1224-pen-defeat-candidate-exact-r1` · 23/12/2026

Ca P0 Monster `MonPen01` chạy hai phía tự hạ, HELP markers, loss panels,
settlement và DB; không duplicate reward. Verdict **PASS** trong map/fixture hiện
hành, không suy rộng sang Monster khác. Report SHA-256
`907904a1f622036c9734745365038bf4beccda783036f50851554f95f333952a`;
refs `21298a204064a725f8034b33a519ca148a981d7071550d2d74e8587f653fade5`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **23 PASS, 1 BLOCKED,
185 NOT TESTED**.

### SEAL-DEFEAT candidate exact · `qa1224-seal-defeat-candidate-exact-r1` · 23/12/2026

Ca P0 Monster `MonSeal01` chạy hai phía tự hạ, HELP markers, loss panels,
settlement và DB; không duplicate reward. Verdict **PASS** trong map/fixture hiện
hành, không suy rộng sang Monster khác. Report SHA-256
`07cf31ce51149067ee2d82acce9219e84fd170ad1e49a41eade9493c6bb7b7f0`;
refs `21298a204064a725f8034b33a519ca148a981d7071550d2d74e8587f653fade5`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **24 PASS, 1 BLOCKED,
184 NOT TESTED**.

### TURTLE-DEFEAT candidate exact · `qa1224-turtle-defeat-candidate-exact-r1` · 23/12/2026

Ca P0 Monster `MonTurtle01` chạy hai phía tự hạ, HELP markers, loss panels,
settlement và DB; không duplicate reward. Verdict **PASS** trong map/fixture hiện
hành, không suy rộng sang Monster khác. Report SHA-256
`ec5c9f1269d4098e42e46884775e33329005755593421f850c518ea189b78fb9`;
refs `21298a204064a725f8034b33a519ca148a981d7071550d2d74e8587f653fade5`.
Đây là 1 ID P0 mới đóng PASS; candidate exact hiện **25 PASS, 1 BLOCKED,
183 NOT TESTED**.

### Item probes tiếp nhận trên checkout `f736a01f` · 23/12/2026

Ba probe Wine mới đã dùng preflight một lần, cùng fixture/DB trong từng lô và
được dừng bounded khi thiếu oracle. `ITEM-SENSOR-USE` (`qa1231-item-sensor-current-r3`,
fixture `466c37f41fbfc0dee643183c9da0d9e5ca4d4128c7b987c1fd7469deee8eddea`,
server `ccf5c105f6dc065b9613440a569345e97155cf59beb7378fcebaedadb3fe29cc`)
quan sát đủ sáu activation nhưng chưa có KR golden cho duration, expiry và
peer-visible effect, nên giữ **BLOCKED**. `ITEM-BOND-TRAP-RUNTIME`
(`qa1231-item-bond-current-r1`, fixture
`ba8608e7d05054c15f8be6a4d475cc030cda9e32ab34deec85b66f64b8f6dbd7`, server
`ee738f06b3c5331969c8f14ef2a1cfff2737e4a0fa0f71ad67b7f8ee24ae6cf7`) quan sát
được placement nhưng thiếu oracle trigger/effect/expiry/peer/charge, giữ
**BLOCKED**.

`ITEM-POTION-RUNTIME` (`qa1231-item-potion-current-r4`) đã qua package
validation và chạy hai client Wine thật. Pickup `124` có, nhưng archive QA đã
đổi fixed tile `147` thành `146` để sửa tile ngoài phạm vi; client vì vậy phát
`127/sub0 kind=146` (Scanner), không phải Potion `kind=147`. Đây là fixture/
mapping discrepancy, không phải bằng chứng gameplay Potion hỏng; giữ
**BLOCKED**, không đổi policy hoặc thêm handler. Evidence:
`local/runs/qa1231-item-potion-current-r4/ITEM-POTION-RUNTIME/1/potion-observation.json`,
`pickup-potion.json`, `events.json`, `rust-events.jsonl`; fixture hash
`466c37f41fbfc0dee643183c9da0d9e5ca4d4128c7b987c1fd7469deee8eddea` và server
hash `24d7671d5f77582368382d7ebf885d048c5c6c39c75fcba2fb9668b7c8355273`.
Bước tiếp theo là xác nhận một mode/fixture KR hợp lệ cho `kind=147`; nếu chưa
đủ chắc chắn phải hỏi chủ dự án trước khi đổi oracle hoặc luật chơi.

### ITEM-POTION-RUNTIME repaired-v3 follow-up · `qa1231-item-potion-repaired-v3-r1` · 23/12/2026

Đã kiểm tra lại package và fixture đã sửa trước khi chạy bounded Wine thật.
Package QA-only `BoomServer-Linux-potion-qa-only-r10-repaired-v3.tar.gz` có
SHA-256 `24d7671d5f77582368382d7ebf885d048c5c6c39c75fcba2fb9668b7c8355273`;
fixture `qa1231-item-potion-fixture-repaired-v3.json` có SHA-256
`805ddbb5353271277652b8420a20b211dcd8096b2f19d7e21642a344aa790321`.
CATALOG PASS và pickup request `opcode 124` đã được quan sát. Tuy nhiên event
dùng item vẫn phát `127/sub0 kind=146` (Scanner), trong khi oracle Potion cần
`kind=147`; `potion-observation.json` không có report state/duration/expiry,
peer effect hoặc reset. Vì vậy `ITEM-POTION-RUNTIME` tiếp tục **BLOCKED
(fixture/mapping/oracle)**, không phải gameplay FAIL và không được thêm handler
để ép PASS. Report `qa_report.json` SHA-256
`e10e44d2ad56a54bb3721f5da5d27123d110617780b67882176569e1f4ecd3fb`; evidence
chính ở `local/runs/qa1231-item-potion-repaired-v3-r1/ITEM-POTION-RUNTIME/1/`
(`potion-observation.json`, `pickup-potion.json`, `events.json`,
`rust-events.jsonl`). Không retry lại cho đến khi có fixture/map package phát
đúng `kind=147` và oracle cho duration, expiry, peer effect và reset; các
report FAIL/BLOCKED cũ vẫn giữ nguyên.

### CAPTAIN-START candidate retest · `a1354ff4` · 23/12/2026

Sau một lượt bị chặn ngoài namespace và một lượt dùng DB không tương thích,
runner đã đổi sang fixture `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
giữ server archive `local/runs/qa1222-tournament-bind-v2.tar.gz` và chạy Wine
thật trong `unshare -Urn`. `qa1231-captain-current-r5` đạt **PASS**:
hai client vào Forest07, thấy HUD Captain hai phía, hoàn tất lifecycle và DB
delta. Build ghi server `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
fixture/DB như trên; report SHA-256
`5746340ad6645395cb451fb58285acca727a7133e836db33976db45eeae38cd0` và
evidence `local/runs/qa1231-captain-current-r5/CAPTAIN-START/1/`.
Đây là PASS candidate theo đúng hash, không tăng số ID đã test lần đầu và
không thay thế các FAIL/BLOCKED lịch sử.

Ngay sau đó `qa1231-captain-duo-current-r1` chạy cùng server/client/DB và
fixture, đạt **PASS** cho hai chiều Captain vào phòng, ready, playable arena,
result và DB lifecycle. Report SHA-256
`1c697d6eacad3e85c1482ed7d19f3bad6e7c91ee13fbd7d58c4589b04b3553b6`; raw
evidence nằm tại `local/runs/qa1231-captain-duo-current-r1/CAPTAIN-DUO/1/`.
Đây là regression có lý do trên cùng candidate để mở rộng mode Captain, không
cộng retry hay thay đổi mẫu số 209.

### Tournament direct-room probe và tối ưu route · 23/12/2026

Hai probe bounded `qa1231-tournament-direct-current-r1/r2` đã sửa lỗi harness
của lô r18: sau `C→S 695`, runner giữ nguyên phòng bot được trả qua `S→C 519`
thay vì rời sang phòng PvP thường. Cả hai lượt thu đủ hai stream
`196 → 175 → 180`, sidecar chuyển `round_stage=0 → 1`, chứng minh đường
settlement Tournament thật đã được nối đúng. Người chơi `pipiz` bị loại ở QF
trong cả hai lượt (`eliminated=true`, `champion_name=NULL`, `rewarded=0`), nên
đây là evidence **PASS round-0 / LOSS**, chưa phải thắng nhánh và không nâng
`TOURNAMENT-BRACKET`. Không quy lỗi gameplay từ kết quả thua; cần fixture/oracle
thắng có kiểm soát trước khi chạy QF→SF→Final.

Hai lượt dùng chung server archive `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
pack `0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`, refs
`3fe81c59918c27c9cc1a3971c35b1dda6f488b4e7ae7ffeda2421d64f1215c10`. Report
SHA lần lượt `1f9f29ab465e1633ef2e49a26179a378fbd2e4afca5f95e554c83e2b331f0e33`
và `f1b2b2a6897aaec763d0a7c418013495469684420cecfc62f5dc91ad6c75734c` tại
`local/runs/qa1231-tournament-direct-current-r1/r2/result.json`. Đây là retry
có lý do để xác nhận route và oracle, không tăng mẫu số, không cộng retry và
không thay đổi verdict lịch sử.

Lượt thử route biên trái `qa1231-tournament-direct-current-r3` không nhận được
`175` trong cửa sổ bounded và dừng ở `round_stage=0`; giữ raw timeout như lỗi
harness/fixture, không dùng làm FAIL gameplay và không chạy lặp route này.

`tools/qa/inventory.py` hiện xuất thêm metric ID-level `first_tested` và
`pass_ids_count`. Với external evidence đã xác minh, hai metric hiện là
**182 ID đã test lần đầu** và **177 ID có PASS**, khớp invariant
`PASS+FAIL+FLAKY=182`; retry vẫn chỉ tăng `runs`, không tăng mẫu số hay số ID.
Receipt candidate mới nhất được ghim đủ server `a1354ff4…`, client
`1cec7ae3…`, DB `c2c55f00…` và fixture `cb702136…`; lọc exact từ report hiện
cho **6 PASS, 0 FAIL, 0 BLOCKED, 203 NOT TESTED**. Snapshot broad `8 PASS /
4 BLOCKED` trước đó không được dùng để nghiệm thu vì thiếu cùng bộ DB/fixture.
Đây là lớp nghiệm thu theo hash, tách biệt coverage tích lũy.

### Tối ưu batch item và kiểm kê theo ba lớp · 23/12/2026

`tools/qa/inventory.py` nay xuất đồng thời mẫu số registry, coverage lịch sử,
verdict candidate theo bộ hash và hàng đợi ID mở; retry được gộp theo ID nên
không làm phình tỷ lệ. Regression QA tooling đạt **48/48 PASS**. Lệnh
`--audit` đã kiểm đủ 209 ID và nêu bước tiếp theo riêng cho recipe, fixture,
oracle hoặc môi trường.
Hàng đợi `--audit` được xếp P0 trước, sau đó FAIL cần triage, BLOCKED có thể
gỡ và cuối cùng mới tới ID chưa có recipe; điều này giảm thời gian chọn ca mà
không thay đổi verdict hoặc mẫu số.

Để ưu tiên tốc độ và độ chính xác, `tools/qa/preflight.py` nay kiểm tra
`unshare -Urn true` trước khi tạo Wine client (kể cả khi người gọi quên cờ
`--preflight`). Host thiếu user namespace sẽ bị chặn ngay với một chẩn đoán
BLOCKED duy nhất, không lặp boot Wine cho từng ca; kiểm tra này không thay đổi
verdict gameplay hay cộng thêm lượt test.

Đã chạy một batch preflight ngắn trên candidate hiện hành: server archive
`qa1222-tournament-bind-v2.tar.gz` SHA-256
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`, refs
`0095350b3ad7bb1b4090437ada74823c0032c9b58a8471e9464db56f0563208f`.

Đã chạy lại bounded `TOURNAMENT-BRACKET` trong namespace thật bằng cùng
fixture/server/client hiện hành (`qa1230-tournament-full-current-r8`). Round-0
vẫn thu đủ `196 → 175 → 180` và record bracket tám seed, nhưng sau result
client A không mở lại được `choose` (`TimeoutError: A: expected choose`), nên
không có QF/SF/final, champion, reward hoặc relogin. Report/result SHA-256 là
`a0a7e8493f198735c7d43696f0d842e1333b0740bbd8c9b04c69961a2458b30d` tại
`local/runs/qa1230-tournament-full-current-r8/result.json`. Giữ
`TOURNAMENT-BRACKET` **BLOCKED fixture/lifecycle**, không suy PASS từ round-0;
bước kế tiếp là sửa đường chuyển result → choose hoặc cung cấp route fixture
được chứng minh, rồi chạy lại full bracket một lần.
`ITEM-SENSOR-USE`, `ITEM-BOND-TRAP-RUNTIME` và `ITEM-POTION-RUNTIME` đều
dừng trước khi mở Wine vì môi trường hiện tại thiếu `unshare -Urn`; đây là
**BLOCKED harness/environment**, không phải lỗi gameplay và không đổi verdict
lịch sử. Report SHA lần lượt
`7fd0f97c6b13c24a689ee749195ad2d458995d5f0ee7836786e928601b2e92b5`,
`ebd1b473c6057276c963aaf6c7bb5868f2ad7ae9b16b34ff6de5438bbcb7a23e`,
`c72653082546495aafed537ce80dcbb69a0825c7fbdcc3e09583970be1cb9baf`.
Không có ID mới được đóng PASS; blocker này cần chuyển sang host/VM có user
namespace trước khi retry cùng fixture.

`MAP-EARLY` cũng được preflight trên cùng server/client; runner kiểm đủ
`login/lobby/choose` rồi dừng trước Wine vì thiếu `unshare -Urn`. DB fixture
riêng của ca là `ec329ee21157893c2708f9d32b72ac376689eabb02791903296fab9f1b064eed`,
refs `5c4131990f5b987195071098bae826f67bda0f04c7782c48e7e7a3d5c49ca8ac`,
report SHA `0c430ac9300be10a07fe37598aa79ab2e9c0d20ee3ab8a36368bc7637f86544d`.
Giữ nguyên FAIL/BLOCKED lịch sử của `MAP-EARLY`; bước kế tiếp là chạy lại trên
host có namespace trước khi triage thao tác early-picker.

Đối chiếu lại toàn bộ 24 ID được bàn giao bằng `inventory --focus`: 
`CAPTAIN-START` đã có PASS lịch sử nên không còn là NOT TESTED; 23 ID còn lại
được giữ trong hàng đợi audit với phân loại `NOT TESTED` hoặc `BLOCKED`, không
đổi priority và không gộp retry. Năm item Oxygen/Nitro/Fuel/HollowBomb/
CookieRoller chưa có recipe hoặc fixture; các ca còn lại đã được đánh dấu rõ
manual/fixture/oracle cần bổ sung trong output audit.
Lọc verdict candidate exact theo server `a1354f…`, client `1cec7a…`, DB
`c2c55f00…` và fixture `cb702136…` hiện cho **6 PASS, 0 FAIL, 0 BLOCKED, 203
NOT TESTED** trên 209 ID; đây là lớp nghiệm thu theo hash, không thay thế
coverage lịch sử 179/5/4/21. Các PASS gồm `CAPTAIN-START`, `CAPTAIN-DUO`,
`PVP-FOUR`, `PVP-FOUR-DROP`, `PVP-DRAW` và `PVP-STALEMATE`; mọi ID khác vẫn
mở trên candidate này.
Đã chạy ba bounded retry Tournament `qa1224-tournament-full-current-r4/r5/r7`
trên server archive SHA-256 `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
pack `0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`,
DB fixture `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
refs `3fe81c59918c27c9cc1a3971c35b1dda6f488b4e7ae7ffeda2421d64f1215c10`.
Round-0 thu đủ `196 → 175 → 180` trên hai stream và `match_players`; sidecar
vẫn `round_stage=0`, `champion_name=NULL`, `rewarded=0`. Các retry r4/r5/r7
dừng ở fixture/lifecycle: r4 thiếu anchor `find`, r5/r7 sau khi return result
không mở được `choose` cho vòng kế tiếp. Đây là **BLOCKED harness/fixture**;
không nâng PASS và không quy lỗi gameplay. Evidence result SHA lần lượt
`7fcd7313e70cac9eff1d0143436cc889cedfd9befeaeaa7325764c9800c222e2`,
`490404059f614081d71e33c5ca5e9c5c71acab5d1a67def97e7e0a7a71e946ad`,
`6ac024f44f2a14b81798b33d86b8c20db239074c717338c5176450f419ca8a69`.

Để giảm thời gian chết và tăng độ chính xác, runner có `--preflight --plan`:
kiểm tra manifest golden và đường dẫn ảnh trước khi mở Wine, regression mới
đạt **45/45**. Không chạy regression hàng loạt ca đã PASS; đợt kế tiếp quay lại
Rank human-vs-human hoặc P0 chưa test độc lập sau khi có fixture lifecycle mới.

### GE-BUG-007 monster roster trên candidate hiện hành · 23/12/2026

Đã gom coverage vào ba batch Wine dùng cùng server archive
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
binary `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
DB fixture `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`.
`qa1230-gebug007-roster-r1` ghi packet `204` và HUD hai phía đúng roster
`MonPen01=10`, `MonSeal01=8`, `MonTurtle01=28`, `MonSnowBear07=21` mỗi stream;
`qa1230-gebug007-golem-r1` đạt hit/clear MonGolem và settlement; batch
`qa1230-gebug007-hit-r1` đạt hit MonSeal và MonTurtle trên cả hai stream.
Catalog cùng candidate `373` map / `8.165` stock PASS. Ba report SHA lần lượt
`e572bbe26fc9dd4441e7ff7989a9ab64fbfbcdc5aeb951acb42ccf2626e7fb68`,
`b359c734a5735352e1074169f1e22defb7b7c59c9065f3c5962570d0855484b4`,
`d13b83e7fe81854350c611fdd45988a02a16d1d431dfa7f5a6ee63989e23c3ea`.
Đủ bằng chứng spawn map-specific năm map và hit đại diện theo golden, nên
`GE-BUG-007` được nâng **PASS** trong phạm vi candidate này. Không suy rộng
sang stage chain hoặc các map Monster ngoài năm map đã kiểm.

### RANKED-SUPER human-vs-human trên candidate hiện hành · 23/12/2026

`qa1224-rankpair-current-r1` chạy hai client thật trên cùng candidate trên,
không kế thừa PASS khác hash. Build runtime ghi client binary
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, pack
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`, server
archive `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`,
DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3` và
refs `3bef5230b5c7468edebca16b0856a3f7b402c484ae64d1de931b330ba623e027`.
Hai người nhận `519`, cùng phòng gửi/nhận `175→180`, một người thắng và một
người thua; sidecar ghi đúng hai dòng `cajjang_672`, rating `1000→1016/984`,
ledger không nhân đôi. Hai result panel được lấy mẫu ổn định, sau relogin cả
hai mở lại Rank và snapshot settlement/relogin cùng SHA
`8e610dba2b3cfa19bf8ae089d1966ec9142036bcc02b26626e4c16385ce609e3`.
Events SHA `3fded17f06719a28246d983bd5541acb6d67e9c168a5bfbc02b5618d4ae2f213`,
report SHA `c66ad7c5d363fa3760030fc0f7bd490614783c61dc724539b52d47df49c20460`.
`RANKED-SUPER` đạt **PASS candidate hiện hành** trong đúng phạm vi hai người
VI, một map/queue và một chiều thắng-thua; mùa, promotion, bot receipt và map
khác vẫn chưa được suy rộng. Candidate inventory lọc đúng cả `identity.fixture`
(regression 46/46); coverage tích lũy không đổi vì ID này đã có PASS external.

### Follow-up ghi nhận sau lô F6 order-fix · 21/12/2026

Hai ca chạy trên HEAD `f2b419b0` với server hash
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd`, client
100 ms `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`,
DB schema 19 và catalog `373` map / `8.165` stock. Các verdict dưới đây chỉ áp
dụng cho đúng bundle này; không thay thế hoặc xóa các FAIL/BLOCKED lịch sử.

`qa1227-captain-duo-followup-r1` đạt settlement semantic nhưng runner không
thu được ảnh result của ghế D (`semantic settlement passed but result visual
unavailable: D`). Ca `CAPTAIN-DUO` giữ **BLOCKED visual/lifecycle**, không quy
thành lỗi luật đội trưởng. Report SHA-256 lấy từ
`local/runs/qa1227-captain-duo-followup-r1/qa_report.json`; cần sửa cơ chế chụp
result trước khi chạy lại, không lặp cùng recipe mù.

`qa1227-item-dart-followup-r1` giữ **FAIL harness/fixture-route**, không phải
FAIL gameplay Dart: client dừng ở `native_tls_room_request 124`; kiểm tra
Forest07 của bundle cho thấy dữ liệu drop Dart có nhưng `placements` rỗng và
không phát pickup opcode `124`. Report tại
`local/runs/qa1227-item-dart-followup-r1/qa_report.json`. PASS Dart lịch sử
(`qa1221-item-dart-current-r7`) vẫn giữ nguyên trong fixture/hash cũ; ca hiện
tại chỉ được nâng lại sau khi có fixture placement khớp package và chứng minh
được route pickup.

Đã thử fixture package-matched `qa1227-item-dart-cookie07-r1/r2/r3` vì
`Cookie07` của chính archive hiện tại có hai placement Dart (`x=5,9; y=4`).
r1 bị chặn do thiếu `unshare -Urn`, r2 do đường dẫn fixture tương đối; cả hai
được giữ làm lỗi harness. Sau khi sửa đúng namespace và dùng đường dẫn tuyệt
đối, r3 vẫn **BLOCKED map-selector/fixture reachability** trước gameplay:
client chọn `Forest07` và không expose `Cookie07` trong picker recipe phòng
thường (`item fixture requires Cookie07 room`). Không sửa runner để bấm tọa độ
ngoài danh sách map; cần một fixture/map-mode được client hiện tại công khai
hoặc route map được chứng minh trước khi đánh pickup Dart.

Tiếp theo chuyển sang một ca multiplayer độc lập trên bundle hiện tại. Không
lặp Needle (đã xác định mismatch CAhero/client) hoặc PVP-SIX (đang thiếu capture
result ghế A) cho tới khi runner/oracle được cải thiện.

### Current multiplayer priority follow-up · 21/12/2026

`qa1227-ranked-r4/runtime` chạy trên bundle order-fix SHA-256
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd` với DB
rank schema 19 fixture SHA-256 `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`.
Đấu Rank/Siêu cấp đã kiểm queue → bot room → Ready → trận thật → `175/180`,
sidecar ELO cập nhật `1000 → 983`, logout/relogin giữ rating và history.
Đây là **PASS_CANDIDATE** cho lifecycle một người + bot; chưa thay thế yêu
cầu full multiplayer rank thắng/thua nhiều người.

`qa1227-tournament-r4-schema19/runtime` đã kiểm mở `TournamentElim695`, nhận
`S→C 519`, bot room, `196`, bomb/action packets, `175/180`, result UI trên
bundle hiện tại. Đây là **PASS_CORE_CANDIDATE round-0**; chưa đóng full bracket
QF/SF/Final hoặc champion persistence trên hash hiện tại.

`qa1227-shop-open-r4` và `qa1227-bag-open-r4` đều chạy Wine thật trên cùng
bundle, DB schema 19 và CATALOG `373` map / `8.165` stock. `SHOP-OPEN` và
`BAG-OPEN` **PASS** trong phạm vi hash hiện tại; report lần lượt có SHA-256
`2f6061d3563d3b7181cc7c0392d54387d570ea736a603d90847bc3dcbacc75cd` và
`3a7936f3b33b128c2c4f1fd4fc39a0b8cc57256f73824980757095bec814943d`.

### Runtime follow-up sau lỗi thiếu result panel · 22/12/2026

Runner `tools/qa/four.py` đã đổi cách chụp bảng kết quả: các client được lấy
mẫu đồng thời, giữ ảnh trong bộ nhớ, chờ chữ số ổn định rồi mới ghi file. Điều
này sửa lỗi harness làm mất ảnh ghế D ở lượt trước; không thay đổi protocol,
gameplay hay oracle. Unit runner đạt `38/38 PASS`.

Trên bundle server `qa1227-f6-orderfix-package-r2.tar.gz`, client 100 ms và
fixture schema 19 hiện hành:

* `qa1222-panels-r1` đạt **CAPTAIN-DUO PASS** với UI, action window và DB.
  Report SHA-256 `4943d0a26e3a33920b47af1c9f73e5884cb0d580bbd753cfde079362687d7d72`.
* Cùng lô, `PVP-SIX` **FAIL harness** trước gameplay ở `D: expected room` khi
  vào phòng. Không dùng lượt này để kết luận panel sáu người; giữ FAIL riêng,
  cần sửa lifecycle vào phòng trước khi chạy lại.
* `qa1222-boss-loss-r1` đạt **BOSS-LOSS-HOST PASS** và
  **BOSS-LOSS-GUEST PASS**: chuyển Boss → Golem, người còn lại thua thật,
  HELP/result/DB settlement đúng một lần. Report SHA-256
  `ee319ecd3812ad7e30c85c2fc55ee22b6cd5ad17228c9bb9092f0eed06f96f17`.

Các verdict chỉ áp dụng cho đúng hash bundle/client/fixture trên; không ghi đè
FAIL/BLOCKED lịch sử hoặc suy rộng sang sáu ghế.

### PVP-FOUR full F6 result-settle rerun · 21/12/2026

`qa1227-pvp-four-orderfix-r4-settle4` chạy bốn client Wine thật trên bundle
LuckyCard order-fix SHA-256 `6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd`,
DB schema 19 fixture SHA-256 `ec329ee21157893c2708f9d32b72ac376689eabb02791903296fab9f1b064eed`.
Forest07 hoàn tất hai thắng `100/100`, hai thua `30/30`; bốn stream nhận
`175 → 180`, ảnh result đọc đủ chữ số và DB ghi đúng một settlement. `PVP-FOUR`
**PASS** trong phạm vi hash này. Report SHA-256
`8abc0226cb6bcf88daf39803e5b2d0ac730bb58d7d967442b8f036518df11970` tại
`local/runs/qa1227-pvp-four-orderfix-r4-settle4/qa_report.json`.

Runner `tools/qa/four.py` đã bổ sung giải mã digit 0–9 và chờ ba mẫu result
liên tiếp ổn định trước khi chốt ảnh; unit runner vẫn `38/38 PASS`. Hai lượt
r4 dùng fixture schema 13 dừng ở preflight `Error::Schema`, được giữ riêng và
không tính là FAIL gameplay.

### Chính sách coverage item hiện hành · HEAD `0fd7f453` · 21/12/2026

Đối với item dùng trong trận, không chạy runtime thủ công từng SKU. Trước mỗi
lô Wine, catalog/static scan phải bao phủ **100%** ID, tên, giá, loại tiền, nhóm,
slot, điều kiện sở hữu, hạn thuê, sprite/mapping, charge và opcode. Runtime phải
bao phủ **100% cơ chế xử lý khác nhau** bằng mẫu đại diện theo mode, map, người
dùng và trạng thái phòng. Item có opcode, timing/charge, expiry, giới hạn nhân
vật, hiệu ứng nhìn từ peer, giao dịch, lịch sử crash/disconnect hoặc logic riêng
phải có ca runtime riêng; PASS của mẫu không lan sang SKU khác.

Chuỗi tối thiểu của mẫu là `pickup → use → effect → charge/stack → peer view →
result → relogin/reset`, kèm đường dùng sai hoặc dùng đúp khi phù hợp. Hiện các
mẫu Needle/self-rescue, Shield, Vehicle, Dart, Spring, Drill, RemoteBomb và
Scanner (reveal cục bộ, một charge, không peer effect) đã PASS trong fixture và
phạm vi hash đã ghim. Sensor, Bond/Trap và Potion vẫn **BLOCKED** vì thiếu
oracle/fixture hiệu ứng; Oxygen, Nitro, Fuel/Oil, HollowBomb và CookieRoller còn
**NOT TESTED** do thiếu fixture hợp lệ. Không dùng catalog PASS hoặc một sprite
để suy ra runtime PASS cho toàn bộ danh mục.

### PVE-BOSS runtime regression trên candidate 100 ms · HEAD `278603fa` · 21/12/2026

Lượt đầu `qa1221-pve-boss-current-codex-r1` dùng nhầm bundle đóng gói
`qa1220-f6-stage/BoomServer-Linux.tar.gz` (SHA-256
`f914b6211f3235c1395381b7507534f302dd97b9aa429952c95440388e1613ed`). Bundle
này không chứa `MonWarsBBR`, `MonGolem01` hay các map Monster; runner dừng ở
oracle preview trước khi có trận. Đây là **FAIL harness/package**, không phải
FAIL gameplay. Report SHA-256 `756aa8b7cbb6827afba46b7bf9ffa42885f7ed5e255a8a453669ce759f18ead4`.

Lượt sạch `qa1221-pve-boss-current-codex-r2` dùng candidate có đủ map Monster
SHA-256 `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8` và
fixture `815114c2666480dabe9eaa0b320bc066d748707c5b1da9cbd65765c67d90d7d4`.
CATALOG đạt `373` map / `8.165` stock; hai client chơi thật, ghi nhận 10 hit
Boss, HP/result và chuyển sang Golem khớp hai phía. `PVE-BOSS` **PASS** trong
phạm vi hash này. Report SHA-256
`33a086408ffe1efb59532808bf47ec9adc1add09e49f1521a9e966987aac7b26`.

### PVE-MOBS core runtime regression · current HEAD `b17ce957` · 21/12/2026

Lượt `qa1227-pve-mobs-core-no-luckycard-r2` chạy Wine thật với fixture F6 hợp
lệ, hai client, server candidate SHA-256
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8` và fixture
`815114c2666480dabe9eaa0b320bc066d748707c5b1da9cbd65765c67d90d7d4`. CATALOG
đạt `373` map / `8.165` stock. Trận Monster ghi nhận spawn/AI, đồng bộ sát
thương giữa hai client, nhánh thua và nhánh thắng, sau đó về sảnh; ca
`PVE-MOBS` đạt **PASS core** trong phạm vi hash này.

Lượt này đặt `BOOM_F6_DISABLED=luckycard` để cô lập gameplay lõi khỏi blocker
LuckyCard/result-panel đã ghi ở các ca F6 đầy đủ. Vì vậy đây chưa phải nghiệm
thu `PVE-MOBS` khi toàn bộ F6 bật; không thay thế các verdict `BLOCKED` lịch sử
về LuckyCard hoặc visual result. Report SHA-256
`49ae4e7716faaa83d0b54d1cb977a840ef2593ffc8b91ddfe634c197ed727e14` tại
`local/runs/qa1227-pve-mobs-core-no-luckycard-r2/qa_report.json`. Lượt r1 chỉ
dừng ở preflight do thiếu `unshare -Urn` và được giữ riêng, không tính là lỗi
gameplay.

### PVE-MOBS full F6 follow-up · current HEAD `b17ce957` · 21/12/2026

Lượt `qa1227-pve-mobs-full-f6-r1` chạy lại cùng server/client/DB/fixture và
LuckyCard bật. Trận đã hoàn tất semantic settlement: cả hai stream nhận
`S→C 175` rồi `180`, DB ghi kết quả thắng `100/100`, và LuckyCard phát
`S→C 584`, nhận `C→S 216`, ghi hai ledger `+1500`. Tuy nhiên runner lấy ảnh
result quá muộn, sau khi client đã trở về sảnh; `panel-times.json` không có
khung result hợp lệ nên `PVE-MOBS` giữ **BLOCKED visual/lifecycle** với lý do
`late sampling missed PvE result`.

Đây là bằng chứng semantic bổ sung, không phải PASS UI và không phải FAIL
gameplay. Report SHA-256
`1179d8c625b2f3353953e2b968b0aeeb1033910863a5586f5a4e892f6cbfb7b5` tại
`local/runs/qa1227-pve-mobs-full-f6-r1/qa_report.json`; raw
`settlement.json`, `f6-lucky-card.json` và `panel-times.json` được giữ nguyên.

Lượt `qa1227-pve-mobs-full-f6-r2-settle` chạy lại trên bundle order-fix SHA-256
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd` và DB
schema 19 fixture SHA-256 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`.
Runner mới lấy được các khung result trong cả chuỗi Monster; hai client ghi nhận
spawn/AI, damage sync, nhánh thắng/thua, `175 → 180`, settlement và trở về sảnh.
`PVE-MOBS` **PASS** trong phạm vi hash này. Report SHA-256
`1ae000dcf4e24c16aef73e9e1d15263fbbca5671463e0d472547184666d6e6fd` tại
`local/runs/qa1227-pve-mobs-full-f6-r2-settle/qa_report.json`. Bằng chứng LuckyCard
không phát sinh ledger trong lượt này, vì vậy verdict này không thay thế các ca
LuckyCard riêng.

### PVE-BOSS full F6 runtime regression · current HEAD `b17ce957` · 21/12/2026

Lượt `qa1227-pve-boss-full-f6-r1` chạy Wine thật trên cùng candidate F6,
fixture hai client và catalog `373` map / `8.165` stock. Hai client ghi nhận
10 hit Boss, HP giảm đồng bộ, packet kết quả khớp và chuyển sang Golem đúng
trình tự; `PVE-BOSS` đạt **PASS** trong phạm vi hash hiện tại. Report SHA-256
`8defa6c95df189949ea1b773b5f93bf9012ffeeb32b678bb8222c30f9e6c80f5` tại
`local/runs/qa1227-pve-boss-full-f6-r1/qa_report.json`.

### PVP-FOUR full F6 follow-up · current HEAD `b17ce957` · 21/12/2026

Lượt `qa1227-pvp-four-full-f6-r1` chạy bốn client trên cùng candidate F6 và
fixture `four782`. Trận Forest07 hoàn tất semantic settlement: hai người thắng
`100/100`, hai người thua `30/30`, cả bốn stream nhận kết quả và DB ghi đúng
một trận. LuckyCard cũng ghi nhận một claim `+1500` có idempotency key hợp lệ.
Tuy nhiên bảng result của B/C/D bị LuckyCard/transition che trước khi runner
đọc được golden UI; ca giữ **BLOCKED visual/lifecycle**, không phải FAIL PvP
lõi. Report SHA-256
`379f570368da108582e50fc0df2ffb62feb3ca55c2c066da728a5fae814ecd4d` tại
`local/runs/qa1227-pvp-four-full-f6-r1/qa_report.json`. Đây là cùng họ blocker
với `PVE-MOBS` full F6; các PASS core chạy với LuckyCard tắt vẫn được giữ riêng.

### T1 hiện trạng sau item runtime probes · HEAD `4bacf2ec` · 21/12/2026

Lượt `qa1221-item-t1-current-codex-r2` chạy lại trên archive RC4
`release-bundle-v1.0.2-rc4/BoomServer-Linux.tar.gz`: CATALOG **PASS** với 21
map geometries và 8.165 stock rows, L10N **PASS**, Rust **PASS 46/46**.
Report JSON nằm tại `local/runs/qa1221-item-t1-current-codex-r2/qa_report.json`;
đây chỉ là xác nhận T1 trên HEAD hiện tại, không nâng các ca runtime
`BLOCKED`/`NOT TESTED` và không kế thừa PASS từ build lịch sử.

### Item Shield runtime regression · HEAD `4bacf2ec` · 21/12/2026

`qa1221-item-shield-regression-r2` chạy lại trên Wine thật bằng server archive
SHA-256 `1c07cf784e7cc55655f0403dda1493bb6520b1dfac6c3c6376dc5b2d0adb1d88`
và fixture SHA-256
`bf73b4e6a798f7ec4f2695958cdc91ca83da130eb77fc600a09bb688eb2424ca`.
`ITEM-SHIELD-BLOCK` **PASS**: Khiên chặn stream đầu khi đang armed; stream thứ
hai sau hết hạn đi theo đường chết/settlement bình thường, không disconnect.
Report SHA-256 `05d7236e7f6ee9dfdf756de1174c50e39d9594988750e84a96282e9fabda572c`.
Đây là PASS cho cơ chế Khiên và fixture đã ghim, không suy rộng sang Sensor,
Scanner hoặc các item khác.

### Scanner semantic runtime regression · HEAD `b58b9781` · 21/12/2026

Runner đã chuyển Scanner sang oracle KR phù hợp: đây là hiệu ứng dò cục bộ
trong bán kính hai ô, một charge, không phát hiệu ứng item sang peer. Offline
checks đạt `38/38 PASS`. Lượt Wine thật
`qa1221-item-scanner-semantic-r9-codex` đạt **PASS** trên fixture negative
control: ô cách hai tile đổi (`target_delta_mean=8.016`), ô cách ba tile giữ
nguyên (`1.076`), lần dùng thứ hai không phát lại `kind=146`, và không có
peer Scanner packet. Report SHA-256
`f3b391fb0de720c2bc2a2a2bd7c28d78a8a01f35c0b1bdef994ce7fdfa04199e`;
server archive SHA-256
`39b79e4622afa02797253ce5b26b6633c6a83faed51e30338eb4be658e3ba3be`;
fixture SHA-256
`f59053d92dc57560062a327bd272515082e26d704d424d43946d99d7d4073823`.
PASS chỉ áp dụng cho Scanner local-reveal fixture này; round reset riêng chưa
được kiểm và Sensor/Bond/Trap không kế thừa verdict.

### Scanner/Sensor IDA static follow-up · KR 00967 · 21/12/2026

Đã ghi bằng chứng tĩnh tự sở hữu tại
[`evidence/item-families/scanner-sensor-ida-static.json`](../evidence/item-families/scanner-sensor-ida-static.json).
IDA xác nhận asset `Item/ItemScanner`, `Item/ItemSensor`, `Game/Sensor`,
`Game/Sensor_Alien`, cờ `kCPlayMap_IsShowSensorEffect` và constructor
`sub_EB2110` khởi tạo vùng render Sensor 300×300. Bằng chứng này củng cố
identity/asset mapping nhưng không chứng minh duration, expiry, charge, peer
visibility hay server authority; `ITEM-SENSOR-USE` và `ITEM-SCANNER-RUNTIME`
vẫn giữ **BLOCKED** cho đến khi runtime đo được các thuộc tính đó.

### Item/catalog static regression · current HEAD `c6452771` · 21/12/2026

Lượt `qa1221-item-static-current-codex-r1` chạy T1 trên archive
`release-bundle-v1.0.2-rc4/BoomServer-Linux.tar.gz` (SHA-256
`d053004ae14ef5cc1968b7c57b01f3d3a634a482562172a17e7ad23d970fa4c0`). CATALOG
đạt **PASS** với `21` map geometries và `8.165` stock rows. Đây là bằng chứng
dữ liệu/static trên HEAD hiện tại; không nâng các ca runtime item đang
`BLOCKED` hoặc `NOT TESTED` thành PASS. Report SHA-256
`cb3a46632bc08f8eaa06df9cb7761077e432d11acae861a449bcfb2a50c9974c`.

### Item runtime follow-up · HEAD `65869215` · 21/12/2026

Ba ca runtime được chạy lại bằng Wine thật trong namespace bắt buộc, mỗi ca
giữ archive và fixture riêng. CATALOG đạt `373` map / `8.165` stock ở cả ba
lô. Kết quả hiện tại:

| Run | Ca | Kết quả | Giới hạn / bằng chứng |
|---|---|---|---|
| `qa1221-item-sensor-head-codex-r4` | `ITEM-SENSOR-USE` | **BLOCKED** | Sáu lần kích hoạt Sensor quan sát được; chưa có golden KR cho duration, expiry và hiệu ứng nhìn từ peer. Report `0cc0f151dfb3284b99d9c0caf480a03f0c47a48ca2d501d67c0846b85f864f6`. |
| `qa1221-item-scanner-head-codex-r1` | `ITEM-SCANNER-RUNTIME` | **BLOCKED** | Dùng Scanner quan sát được; chưa đủ oracle cho reveal/range/duration/peer/reset. Report `56cd37cc15d5a371f012996582d1a323e51299f1be744582ee565426460736a8`. |
| `qa1221-item-trap-head-codex-r1` | `ITEM-BOND-TRAP-RUNTIME` | **BLOCKED** | Placement Bond/Trap quan sát được; chưa đủ oracle cho trigger/effect/expiry/peer/charge. Report `e52b2e4f153629d4b41a583654f60ccc444ae3d8c4e907e99fd69f9c9abb17e8`. |

Lô `qa1221-item-bondtrap-head-codex-r1` dùng Bond archive cho ca kết hợp và
dừng ở **FAIL harness** (`no game window`); giữ riêng, không dùng để kết luận
gameplay và không ghi đè các BLOCKED trước đó.

### Bond/Trap trigger route probe · HEAD `de7f2b44` · 21/12/2026

Runner `tools/qa/wine.py` được bổ sung route semantic giới hạn: khi fixture
khai báo đường đi, peer thật đi qua ô Bond/Trap đã đặt và runner lưu ảnh cùng
packet trigger. Hai lượt Wine mới dùng server archive riêng và fixture không
đụng dữ liệu nguồn:

* `qa1221-item-bond-trigger-r1`: pickup `kind=224`, placement `139`, route
  hoàn tất, quan sát một `S→C 170/departure170-19`; report SHA-256
  `148ea76cf47a4b61adc094d61063cd1697028b737b4ea20600bf4d553c61c937`,
  observation `6ee39e002290a06387ad193c7e96c315d55f62cce829b81c842a0567a8b8fa6d`.
* `qa1221-item-trap-trigger-r1`: pickup `kind=225`, placement `139`, route
  hoàn tất, cùng packet `170/departure170-19`; report SHA-256
  `7148fabe73153fa48b735f899ee95722575d3670e806afe7f7a05902c3091dde`,
  observation `da78a19b2edc5fd6e05e2d2fff9d5979b5fcbb553c69c8eb740e90b54fe7ca40`.

Đây là bằng chứng peer đã đi qua route và server phát packet rời trạng thái,
nhưng chưa chứng minh chắc chắn hiệu ứng Bond/Trap, thời hạn, số charge hoặc
đồng bộ hình ảnh. Cả hai ca tiếp tục **BLOCKED**; không nâng PASS từ packet
`170` hoặc ảnh đơn lẻ.

### PVP-FOUR LuckyCard control · current HEAD `e13db427` · 21/12/2026

Lượt `qa1221-pvp-four-current-r3-core` chạy trên cùng candidate 100 ms với
LuckyCard tắt bằng `BOOM_F6_DISABLED=luckycard`, để tách lỗi overlay khỏi lõi
trận. CATALOG đạt **PASS** (`373` map geometries, `8.165` stock rows); bốn
client chơi Forest07, nhận đủ `S→C 175` và `180`, action window/UI anchors,
settlement và ledger DB đúng, không thưởng kép. Ca `PVP-FOUR` đạt **PASS**
trong phạm vi core gameplay này. Client/pack/server/companion hashes lần lượt
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`,
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`,
`420d8768d8c13341be7e73b9a4a1d6f020f1bc57bd5c1a77983f26b72f54cf62`;
report SHA-256 `c43f9235ce24b5921dcff0471573b2dff8a3b57a46a06c13eb56233bc87c0229`.

Lượt đầy đủ `qa1221-pvp-four-current-r2` tái hiện blocker visual: settlement
vẫn đúng nhưng LuckyCard che result panel của B/C/D. Giữ nguyên verdict
**BLOCKED** lịch sử cho full F6; control PASS này không thay thế nghiệm thu
LuckyCard/result integration.

### PVP-FOUR LuckyCard timing probe · candidate F6 · 21/12/2026

Lượt `qa1226-pvp-four-lucky-autopick-r1` chạy lại cùng server/fixture F6 để
kiểm giả thuyết driver bấm sớm. `CATALOG` đạt **PASS** và settlement PvP
được ghi đủ `100/30/100/30`, nhưng sau khi chờ cửa sổ auto-pick, cả bốn ảnh
result vẫn không đọc được; lượt này không ghi `C→S 216` hay grant LuckyCard.
Report SHA-256 `82b14b88487a2a60d55adef97e3fda01a591b0587579bb90faafaaf3522081b3`
tại `local/runs/qa1226-pvp-four-lucky-autopick-r1/`.

Đây là **BLOCKED harness/timing**, không phải PASS hay FAIL gameplay mới.
Thử nghiệm driver không được giữ lại trong source; các run LuckyCard cũ,
semantic settlement và blocker visual lịch sử vẫn bất biến. Cần một ca riêng
đo thời điểm result banner hoàn tất trước khi chấm lại overlay.

### Item/catalog static regression · HEAD `c8934c2a` · 21/12/2026

Lượt `qa1221-item-full-static-r1` chạy T1 trên candidate server archive
`local/runs/qa1220-f6-candidate/BoomServer-Linux.tar.gz`. CATALOG đạt **PASS**
với `373` map geometries và `8.165` stock rows; L10N đạt **PASS** giới hạn
giao diện tĩnh; Rust đạt **PASS 46/46** regression được runner chọn. Report
SHA-256 `89e17bd0fc68aeb58b3ffe3aa3a9ead3f23f29f17e813d4ba457b6936ddbbe72`.
Kiểm tra bộ công cụ sau đó đạt `test_kr_pack_items 10/10`,
`tools.test_run_qa 36/36`, và `check_docs.py OK`.
Đây là bằng chứng dữ liệu/lint/server, không nâng các ca runtime item đang
`BLOCKED` hoặc `NOT TESTED` thành PASS.

### Item runtime regression sau merge QA automation · HEAD `9fe3f723` · 21/12/2026

`qa1221-item-vehicle-current-r2` chạy lại Vehicle trên Wine thật bằng archive
`qa1221-item-vehicle-bspawn.tar.gz` (SHA-256
`4ba0ab85c841367d053351fdba9599561d4b756062acbe2cc9ba9c1e8298c403`) và fixture
SHA-256 `2da6233705dd780450ee27b2afc4fda298a8bdf357c078c848ed2cde1fa81bc5`.
CATALOG đạt `373` map / `8.165` stock; pickup, di chuyển, mất vehicle sau hit
đầu, chết theo hit kế và settlement đều **PASS**. Report SHA-256
`d87ebdb1c34c933322daff201cb6c5e0d6e7e58872b4cc837e4eb7400052971f`.

Lượt `qa1221-item-vehicle-current-r1` giữ **BLOCKED harness** do lần chạy đầu
đã giữ trùng lease Wine bên ngoài runner; không dùng để chấm gameplay. Archive
Dart/Spring B-spawn cũ cũng được giữ nguyên với các lượt preflight lỗi
`qa1221-item-dart-current-r1/r2/r3` và `qa1221-item-spring-current-r1/r2/r3`.
Sau khi tái đóng gói bản sao QA với manifest/mode đúng, hai lượt hiện tại đạt:

| Run | Ca | Kết quả | Bằng chứng |
|---|---|---|---|
| `qa1221-item-dart-current-r4` | `ITEM-DART-RUNTIME` | **PASS** — pickup, `127/sub0 kind=143`, `138`, peer `172` | Report `e216a4ec02fb5d0be266192d40907de0a8a0b11291373eb03240b32eb6df8b3c`; archive `2c43e2baf05efd5261aa0784aa6e242fc7e938a07476e2ce553e723fa65e7436` |
| `qa1221-item-spring-current-r4` | `ITEM-SPRING-RUNTIME` | **PASS** — pickup, `127/sub2`, peer `spring170` | Report `4eac6b50e6dfb01f3e3bfc8d7f09e446cfea9620ed16d99a749e25a5a954894a`; archive `c57ee77ff4f7b568c0d693e42d4dcdcdebfb5e521f2db09ad5ebc7a72fa38c96` |

Các archive mới chỉ là bản sao fixture QA và không thay đổi client/server nguồn.

### Sensor runtime regression trên main `cccbfa49` · 21/12/2026

`qa1221-main-sensor-r1` chạy bằng hai client Wine và fixture Sensor cô lập.
`CATALOG` đạt `373` map / `8.165` stock. Runtime quan sát đủ sáu lần
`127/sub0 kind=152`, charge cạn đúng sau lần thứ sáu, không disconnect; ảnh
board trước/sau, peer capture và trạng thái sau 30 giây được giữ trong evidence.
Chưa có golden KR xác nhận duration, expiry hoặc hiệu ứng nhìn từ peer nên giữ
**BLOCKED**, không suy PASS từ việc packet và charge đã đúng. Report SHA-256
`f6dd5c1a76936a0af5bcd7df7301aab9c7934a606b2a053e538b4f48c73cb966`.

### Item runtime probes trên main `cccbfa49` · 21/12/2026

`qa1221-main-scanner-r1` chạy lại bằng Wine thật với namespace đúng và fixture
Scanner có ô ẩn cách hai ô. `CATALOG` đạt `373` map / `8.165` stock; Scanner
phát `127/sub0 kind=146` và ô mục tiêu đổi ảnh cục bộ (`target_delta_mean=8.016`),
nhưng không có packet peer, chưa đo được duration/reset, và control lân cận có
delta tới `13.624`. Giữ **BLOCKED**, không chấm PASS theo một ảnh đổi màu.
Report SHA-256 `0d1b160aa1d7e9388cdd8bffdec914bb3366b698962033da8e459b222c7a73a6`.

`qa1221-main-bond-route-r1` dùng fixture Bond/Trap có route host giới hạn. Lượt
đã chứng minh pickup `124→165`, placement `139`, dùng Bond `127/sub0 kind=224`,
và ghi peer `159/170` cùng kết quả `175/180`; host bị kết thúc trong chuỗi dọn
đường trước khi trigger lên peer được xác nhận. Giữ **BLOCKED** vì chưa chứng
minh effect, expiry, charge và trạng thái peer; không quy kết lỗi gameplay.
Report SHA-256 `b6dc8e59250f25de0dcde674a9448eb16830d87f29c42b9f834b9635a3d856ba`.

### Multiplayer runtime priority · candidate 100 ms · 21/12/2026

Lô này chạy trên các bundle ghi trong từng report và không thay thế verdict lịch sử
khác hash. `CATALOG` được kiểm trước mỗi ca; trạng thái dưới đây tách rõ hành vi
gameplay khỏi lỗi oracle/harness.

| Run | Ca | Kết quả hiện tại | Giới hạn / bằng chứng |
|---|---|---|---|
| `qa1221-multiplayer-pvp-r1` | `PVP-FOUR` | **FAIL harness-oracle** | Hai stream nhận `175/180`, ledger `30/30` và `100/100`; lỗi `both result panels` chưa có golden kết quả khớp bundle. Report `038c1f7172ebe63dbb484f0942e48bfe952e1be6e5fe5513b560bace90f10fe6`. |
| `qa1219-pvp-rewards-result-fix` | `PVP-REWARDS` | **PASS** | Hai ván liên tiếp, receipt/thưởng và DB đúng một lần. Candidate package: client `a94eb884…`, pack `4b24d062…`, companion `c4d77fdea…`; report `ff7c8e78cb6cc09aeaa09beb805ac3cc37ea6c419b4647c152ef6d1d7f7d869d`. |
| `qa1219-pvp-four-after-chardeco` | `PVP-FOUR` | **PASS** | PvP 2v2 hoàn tất, bốn kết quả/thanh toán và DB khớp. Cùng candidate package ở trên; report `74ffa860fe0e462eecc29b4c3067bb27d5bd76a63e9669c3f4157c9aafc51a7a`. |
| `qa1219-pvp-four-drop-after-chardeco` | `PVP-FOUR-DROP` | **PASS** | Host rớt, ba client còn lại tiếp tục, settlement và rejoin đúng. Cùng candidate package ở trên; report `7f230efe7795308638bb71bd35f4f4610970d7adb5ac3ed5d17b763b12c94385`. |
| `qa1219-pvp-quit-result-fix` | `PVP-QUIT` | **PASS** | Host thoát khi đồng đội còn sống, trận chốt đúng sau loại cuối, DB không thưởng lặp. Cùng candidate package ở trên; report `9b202f7d759c6bc2ea2786a68e00f910f898ac03209134d7661870c831d7c5a0`. |
| `qa1219-pvp-six-result-fix-r2` | `PVP-SIX` | **PASS** | Ba đội 2v2v2, sáu bảng kết quả, nhãn và thanh toán khớp. Cùng candidate package ở trên; report `267ccdfccf04fdc66f9fe351a546ce631eca57145b6ecfa8d3a1bfa9581c328b`. |
| `qa1219-pvp-draw-after-chardeco` | `PVP-DRAW` | **PASS** | Hai phía bị loại đồng thời, bốn nhãn hòa và settlement đúng một lần. Cùng candidate package ở trên; report `01fc841b73895708dfe1e54777b372f8738dd264754a85fb8975e4f5e8e0e1bd`. |
| `qa1221-multiplayer-monster-picker-r2` | `PVE-MOBS` picker | **PASS** | Full candidate, `373` map / `8.165` stock; `MONSTER-FIRST` đạt. Report `a58daf1a89054d23a99b754a294ec3a549e641b0c515b7a0c0df635cc3e1896f`. |
| `qa1221-multiplayer-monster-runtime-r1` | `PVE-MOBS` runtime | **BLOCKED** | Trận thật chạy nhưng hai người bị loại trước mục tiêu; chỉ hạ `8/18` Golem. Report `946e0ee6bd2ef64bdaf08bb7d1fe425d31bbb83515aa405b286d8f52ffe4128f`. |
| `qa1222-pve-mobs-runtime-r2-client95d` | `PVE-MOBS` semantic chain | **PASS** | Cùng package/server/DB hash với candidate 100 ms: MonGolem01 thắng, roster/AI MonPen01, hit sync và defeat settlement đều PASS. Report `77f1b6f9f95b2e3b68a9fe75c0892dacb657a270a09ddbdc63d7afaa0f69444a`. |
| `qa1221-multiplayer-golem-sync-r9` | `GOLEM-SYNC` | **BLOCKED** | Relay `5450` nhận, `0` reject/expire, 22 authority messages/client; control `wrong_time` `0.35–0.44` vượt ngưỡng nên không PASS. Report `bc0cfec3dca8aaa825969ff9494af5d86fd0b264dd198063bc185659ab027a9e`. |
| `qa1221-golem-sync-r12` | `GOLEM-SYNC` | **PASS** | Sau khi loại false gate do frame animation và đợi room render, 5.520 relay packets, `0` reject/expire, 22 authority messages/client; `outside` tối đa `0.0629`, control `wrong_time` `0.3245–0.3943`, lobby/DB hoàn tất. Report `b7a5e0b49436ba7ce00fa8f77898039020023e3209863ba6c876f97d077addb0`. |
| `qa1221-multiplayer-boss-runtime-r2` | `PVE-BOSS` | **PASS** | 10 hit Boss, HP/result packet và chuyển sang Golem khớp hai client. Report `59cf0abe583eeb3453553831134a5d84e80eb48c7c5a1127e6e064832a47e44a`. |

R1 của `PVE-MOBS` vẫn giữ BLOCKED lịch sử; R2 đã PASS đủ chuỗi semantic trên đúng
package/server/DB hash 100 ms. `GOLEM-SYNC` không được bỏ qua ngưỡng ảnh; R9/R10
giữ nguyên BLOCKED lịch sử và R12 chỉ PASS trên đúng package/hash nêu trên.
Trong lô candidate này, Ranked, Tournament, Plaza/Fishing và Custom Map chưa chạy
lại; chỉ dùng các PASS lịch sử khi package/hash của ca đó khớp, không kế thừa chéo.

### Item semantic follow-up · current main `fbb27f8c` · 21/12/2026

Đã chạy lại bốn ca T2 bằng fixture đúng, mỗi ca là một run độc lập và không ghi đè
evidence lịch sử. CATALOG đều đạt `373` map / `8.165` stock; không ca nào mất kết
nối hoặc văng trong đường pickup/use/placement. Các verdict vẫn **BLOCKED** vì
chưa chứng minh được mệnh đề gameplay từ golden Namu bằng hành vi runtime:

| Run | Ca | Quan sát mới | Report SHA-256 |
|---|---|---|---|
| `qa1221-item-sensor-followup-r2` | `ITEM-SENSOR-USE` | `6/6` lần `127/sub0 kind=152`, lần 7 không phát; chưa chứng minh ô nước sắp nổ, expiry và peer view | `f580be60a007b10f1ec014f693eca96873093c3629f546d33c4326a8ed7c90d9` |
| `qa1221-item-scanner-followup-r1` | `ITEM-SCANNER-RUNTIME` | dùng `kind=146`; chưa chứng minh đồ ẩn trong phạm vi 2 ô, reset và peer view | `d39d0409b02e80508b77b35deee45abdf0a9a9f80794b5a9dd2c2f4270a3e365` |
| `qa1221-item-scanner-codex-r2` | `ITEM-SCANNER-RUNTIME` | **BLOCKED** — Wine thật với fixture semantic đã chứng minh ô ẩn cách 2 ô đổi trạng thái cục bộ (`target_delta_mean=8.016`), nhưng chưa đủ bằng chứng duration, reset vòng và hiệu ứng ở peer; report `99e02c6b8accca458aa6e09a14894963a496251113bbe7826dfaefdaae28e3a9`. |
| `qa1221-item-bond-followup-r1` | `ITEM-BOND-TRAP-RUNTIME` | đặt/dùng Bond `kind=224`; chưa chứng minh slow, nước/Potion gỡ và đồng bộ peer | `2df93e56049453e28d1393f4c017012c43e40eadcd4af39955606c773ed9e17a` |
| `qa1221-item-bond-codex-r1` | `ITEM-BOND-TRAP-RUNTIME` | **BLOCKED** — Wine thật đã ghi placement `139` và dùng Bond `kind=224`; chưa chứng minh trigger, slow/gỡ, expiry, charge hoặc peer view | `24d36dcfc7d2cdfb94fc19ff2ed0dbe8ab52829121da51d3bdafdbe93629194b` |
| `qa1221-item-potion-codex-r1` | `ITEM-POTION-RUNTIME` | **FAIL hạ tầng fixture** — BoomServer từ chối archive trước Wine vì `Floor F1 có ô hoặc item ngoài phạm vi`; chưa chấm gameplay Potion. Report `8fa503c94e6490b507484419666cfaadb5fbbc58eb7cfc62d0456bcfc51ecb5e`. |
| `qa1221-item-trap-followup-r1` | `ITEM-BOND-TRAP-RUNTIME` | đặt/dùng Trap `kind=225`; chưa chứng minh người đi qua bị nhốt, bom không gỡ, hai charge và cứu hộ | `8f9466079dbddb129162e351345c45e1c3086f34c144de5229026167ce3cea88` |
| `qa1221-item-trap-codex-r1` | `ITEM-BOND-TRAP-RUNTIME` | **BLOCKED** — Wine thật đã ghi placement `139` và dùng Trap `kind=225`; chưa chứng minh người đi qua bị nhốt, bom không gỡ, hai charge, expiry hoặc peer view | `0d3b9cc2e575f0cfee9fd8ee559dc21ac9e2266bef71edd89a2bef3875028385` |

Các lượt này chỉ đóng phần **đường packet và lifecycle không crash**. Bước tiếp theo
là bổ sung route semantic trên fixture map có ô hộp/bẫy cố định, rồi chạy lại hai
client để đo trạng thái trước/sau, peer và reset vòng; không nâng PASS chỉ vì packet
đã xuất hiện.

### Item QA policy/tooling validation · current main · 21/12/2026

Trên HEAD `5b0c3a71`, quy tắc item hiện hành là kiểm `100%` catalog/static
(ID, tên, giá, currency, group, sprite/mapping, điều kiện, charge, expiry, slot
và opcode), sau đó kiểm runtime theo equivalence class. Không suy PASS cho toàn bộ
SKU từ một món đại diện; item có opcode, timing, mode, hiệu ứng peer, expiry/charge
hoặc lịch sử crash riêng phải có ca runtime riêng. `tools/run_qa.py --help` xác nhận
runner T1/T2/T3 và `--resume`; `PYTHONPATH=tools python3 -m unittest
tools.test_run_qa -q` đạt **36/36**, `tools.test_kr_pack_items` đạt **10/10**,
`tools/check_docs.py` đạt **OK**. Đây là kiểm công cụ/tài liệu, không thay đổi các
verdict Wine hiện có.

### Item runtime Potion · current main · 21/12/2026

Đã đăng ký recipe dùng chung `ITEM-POTION-RUNTIME` để kiểm Potion theo cùng
chuỗi pickup → kích hoạt → peer → kết thúc trận, nhưng không suy PASS từ việc
client phát một packet. Fixture QA-only `qa1221-item-potion-current.json` ghim
server archive mới với SHA-256 `7f15c4094dc23d6303f0d6a9a244306fabf191090b00e4e826d830097cbe4617`
và fixture SHA-256 `eba4fbd320926f401f56d32d47b25a913013a5217ef94044e5990f2e0c2b7d6f`.
Verifier gói đạt `834/834` file ở cả hai chế độ; catalog đạt `373 map / 8.165
stock`.

Lượt `qa1221-item-potion-current-r1` giữ **FAIL hạ tầng fixture** vì manifest
cấp ngoài thiếu `pack-data/manifest.json` (report SHA-256
`c89660bbc9285cfae4f18ad6290d533afa5d2e65857d28d43018185015da03f2`). Sau khi
sửa metadata và tái tạo archive, `qa1221-item-potion-current-r2` đạt catalog
PASS nhưng BoomServer dừng ở preflight: `Floor F1 có ô hoặc item ngoài phạm vi`
với kind `147` (`Item/ItemPotion`). Report SHA-256
`5cbc2d127dc23d62531a8ff100b3bee646d50457b28631b0003b9da70f8e9233`.

Kết luận hiện tại: `ITEM-POTION-RUNTIME` **BLOCKED (server chưa có đường xử lý
kind 147)**. `ItemUseKind`, pickup policy và handler runtime hiện không khai báo
Potion; không tự thêm kind vào F1 hoặc đổi hiệu ứng để vượt preflight. Đây là
blocker sản phẩm cần xác minh luật/hiệu ứng KR và triển khai riêng trước khi có
thể chạy trận thật. Các ca khác không kế thừa trạng thái này; tiếp tục kiểm những
nhóm đã có policy/handler và giữ raw evidence của cả hai lượt.

### Item runtime batch trên current main · 21/12/2026

Lô `qa1221-item-runtime-current` chạy T2 trên HEAD `6f403140` bằng namespace
`unshare -Urn`, archive Scanner/Bond/Trap SHA-256
`c6d1d167ae9b61daaed722e13a61f2bc4eb3c1b7acdbc31a2c30615b524ef393`, fixture
Scanner SHA-256 `d93d3630e8607064a3f7850387c422bef015dc7f3770fa010bc34fa325b3391b`
và report SHA-256 `42857d0173a4453167649656c11ff6ba73dd3b21b885aa8d23919250787e0bdd`.
Lần đầu bị BLOCKED do thiếu namespace (`use unshare -Urn`), được giữ nguyên trong
report; lần chạy lại không ghi đè bằng chứng đó.

`ITEM-SCANNER-RUNTIME` vẫn **BLOCKED**: pickup `124→165`, client phát
`127/sub0 kind=146`, không có packet peer; chưa có oracle KR cho reveal vật ẩn,
phạm vi, thời lượng, góc nhìn peer và reset vòng. `ITEM-BOND-TRAP-RUNTIME` vẫn
**BLOCKED** vì fixture được gắn nhãn Bond/Trap nhưng thực tế cũng phát
`127/sub0 kind=146` (Sensor), không phát `kind=224–227`; không dùng lượt này để
kết luận Bond/Trap hỏng. Cả hai ca không được nâng PASS.

### Item policy static/T1 regression · current HEAD · 21/12/2026

Lượt `qa1221-item-policy-t1-r2` chạy trên HEAD `35390ad6` với archive
`qa1220-f6-candidate/BoomServer-Linux.tar.gz`. `CATALOG` đạt **PASS** với
`373` map geometry và `8.165` stock rows; `L10N` static đạt **PASS** (không
phải bằng chứng runtime UI); `RUST` đạt **PASS 46/46** regression server/wire.
Report SHA-256 `c71be55852a73b2e00d0e08429c37f14da41131a11d12235b580ef553c09da42`.
Lượt này xác nhận catalog/static và server baseline, không nâng các ca item
runtime `NOT TESTED` hoặc `BLOCKED` thành PASS.

### Bond/Trap runtime với fixture đúng · current main · 21/12/2026

Đã chạy tách riêng để loại bỏ lỗi dùng nhầm fixture ở lô chung.
`qa1221-item-bond-runtime-r2` dùng archive Bond và fixture SHA-256
`1c4ebacc71482faee3a5f0eafc77341b08665a3197f5721f8a373de2ef04fa8f`, phát
`139` rồi `127/sub0 kind=224`; report SHA-256
`c595bc4e26a60e4a344f6895bdf52f20e3f82ceba6b8e0da42cf63e6867a89a0`.
`qa1221-item-trap-runtime-r2` dùng archive Trap và fixture SHA-256
`4f91e49a13e441bfa27926655efaaed788796062e5d0787d01866013d5479aeb`, phát
`139` rồi `127/sub0 kind=225`; report SHA-256
`74f8413d8c56ba08b509a66509a04f8161b60b19fb57da288e4b7352012913b0`.

Hai ca đều **BLOCKED** đúng quy tắc: đã chứng minh placement/use path không
disconnect, nhưng chưa có golden KR cho trigger, hiệu ứng, expiry, góc nhìn peer
và charge/reset. Không suy PASS từ packet `127` đơn lẻ.

### Sensor runtime trên current main · 21/12/2026

`qa1221-item-sensor-runtime-current` chạy T2 trên HEAD `2c2f6300`, archive
`qa1221-item-sensor-bspawn.tar.gz` và fixture `qa1221-item-sensor-current.json`.
CATALOG đạt `373` map / `8.165` stock. Runtime quan sát đủ **6/6** lần
`127/sub0 kind=152`, charge cạn đúng sau lần thứ sáu, ảnh trước/sau và peer
check được lưu; không disconnect. Report SHA-256
`e76112b715b3f35dcd944d6923a40319ae98ea20121d3561a7690b31fd394f83`.
Verdict vẫn **BLOCKED**: chưa có golden KR xác nhận duration, expiry và hiệu ứng
nhìn từ peer. Đây là bằng chứng đường dùng/charge hiện hoạt động, không phải PASS
gameplay.

### Item runtime hồi quy Khiên · current HEAD · 21/12/2026

`qa1221-item-shield-current-r1` chạy T2 trên HEAD `f658661d`, archive fixture
B-spawn SHA-256 `1c07cf784e7cc55655f0403dda1493bb6520b1dfac6c3c6376dc5b2d0adb1d88`,
client/DB cô lập và hai client Wine. `CATALOG` vẫn **PASS** (`373` map /
`8.165` stock). `ITEM-SHIELD-BLOCK` **PASS**: pickup, kích hoạt trong cửa sổ
đã đo, chặn hit đầu, đúng một lần tiêu hao, peer nhận `shield170`, hết hạn rồi
đi theo đường chết/kết quả bình thường. Report SHA-256
`deeab2a8d7ffb9ec990202a48b1d37f0621a7b11ad8dacf22154c09bf63a9a23`.
PASS này chỉ áp dụng cho cơ chế Shield group 29 trên fixture hiện tại; không
suy rộng sang Sensor, Scanner, Bond/Trap hoặc các biến thể item khác.

`qa1221-item-sensor-current-r1` tiếp tục kiểm La bàn/Sensor trên HEAD
`946200e5`, archive B-spawn SHA-256
`0b9a4bcfd83300a3fdeece542d23e8d23a4abb90ce7410c0aa218791251a3f49`.
`CATALOG` PASS; runtime quan sát đủ sáu lần `127/sub0 kind=152`, ảnh trước/sau
và hai client không mất kết nối, nhưng verdict vẫn **BLOCKED** vì chưa có
golden KR chốt duration, expiry và hiệu ứng nhìn từ peer. Report SHA-256
`82d4d7cf5b5db736705205d4909107c25f3cbc1fcba622d29f1ae76ea7a7ab73`.

Các ca current khác cũng đã chạy lại cùng HEAD `52b4e5eb` và CATALOG PASS:

| Ca | Fixture SHA-256 | Verdict | Report SHA-256 |
|---|---|---|---|
| `ITEM-SCANNER-RUNTIME` | `c6d1d167ae9b61daaed722e13a61f2bc4eb3c1b7acdbc31a2c30615b524ef393` | **BLOCKED** — đã thấy pickup/use, thiếu oracle reveal/range/duration/peer/reset | `36f89eede0a1e04e0bf56acffae8736c8892c3a94b9ac358304fa85acb063f6c` |
| `ITEM-BOND-TRAP-RUNTIME` (Bond) | `1c4ebacc71482faee3a5f0eafc77341b08665a3197f5721f8a373de2ef04fa8f` | **BLOCKED** — đã thấy đặt/dùng, thiếu oracle trigger/effect/expiry/peer/charge | `23f301c36a7d5a5db6dfeb5414d303822c70b51579aac25864aecb08b31c1d0e` |
| `ITEM-BOND-TRAP-RUNTIME` (Trap) | `4f91e49a13e441bfa27926655efaaed788796062e5d0787d01866013d5479aeb` | **BLOCKED** — đã thấy đặt/dùng, thiếu oracle trigger/effect/expiry/peer/charge | `2b1510bfa49fb63bef81cf15975be4ab1c406540bdcef62739044f18c263d752` |

Các lượt này xác nhận đường packet và vòng đời không văng trên build hiện tại;
không dùng packet đơn lẻ để đóng PASS gameplay.

### Scanner/Bond/Trap runtime với fixture đã sửa mapping · 21/12/2026

Đã loại bỏ blocker mapping của ba ca bằng cách dựng ba archive QA riêng từ
`qa1221-item-sensor-bspawn.tar.gz`. Chỉ `Forest07.json`, `Forest07.rules.json`
và các manifest hash trong bản sao archive thay đổi; client nguồn, server
production và schema không thay đổi. Cả ba archive đều qua
`rust_package_runtime.verify(check_modes=True)` và CATALOG `373` map / `8.165`
stock **PASS**.

| Ca | Fixture/runtime đã quan sát | Verdict hiện tại | Bằng chứng |
|---|---|---|---|
| `ITEM-SCANNER-RUNTIME` | Pickup `124/165`, dùng `127/sub0 kind=146`, không disconnect | **BLOCKED** | `qa1221-item-scanner-bspawn-r1`; report SHA-256 `64ac402997e45de01c61a96f60266e9e2ffe94e21e9c0a6c288d2e9f8a20afe3` |
| `ITEM-BOND-TRAP-RUNTIME` (Bond) | Đặt `139`, dùng `127/sub0 kind=224`, không disconnect | **BLOCKED** | `qa1221-item-bond-bspawn-r1`; report SHA-256 `3f7f0ef06b83c3e3932f4c608490b5981fc6fd0790044356ec24ae6b43ae701d` |
| `ITEM-BOND-TRAP-RUNTIME` (Trap) | Đặt `139`, dùng `127/sub0 kind=225`, không disconnect | **BLOCKED** | `qa1221-item-trap-bspawn-r1`; report SHA-256 `f688248e37892c8a942e433cc20ca50288f5da3a6a6a4134058174f2079a1d61` |

Các verdict vẫn giữ `BLOCKED` vì runner chưa có oracle KR đủ để chấm hiệu ứng
thực tế, phạm vi/thời hạn, góc nhìn peer, tiêu hao và reset vòng. Đây là đã
tháo blocker **fixture**, không phải đã đóng blocker **gameplay**. Archive và
fixture hash lần lượt là Scanner `c6d1d167…` / `d93d3630…`, Bond
`1c4ebacc…` / `ffe42ca5…`, Trap `4f91e49a…` / `9c68af71…`; raw lịch sử
`qa1221-item-scanner-head-r1` và `qa1221-item-bondtrap-head-r1` vẫn giữ nguyên.

### RemoteBomb sentinel follow-up · 21/12/2026 (lịch sử)

Các bundle r14 trước đó đã vượt qua blocker pickup cho Drill và RemoteBomb.
Drill hiện **PASS** trên `qa1221-item-drill-f6-r14-forest07-fixed-v3` với
`124 → 165`, `127/sub3`, metadata `kind=149`, peer `170/sub3` và không
disconnect. RemoteBomb hiện **FAIL runtime** trên các lượt authoritative
`qa1221-item-remotebomb-f6-r14-forest07-fixed-v2` và các candidate r15
(`...-sentinel-v2`, `...-v3`, `...-v4`): client gửi `124`, `165`,
`127/sub0 kind=150`, `118`, `159`, `122`, nhưng không nhận `158`.

Đã thử bản vá QA riêng cho C2S `122` khi `bomb_id=0xffffffff`, có regression
Rust cho một ứng viên duy nhất, owner/slot sai, nhiều ứng viên và bom thường;
test cô lập đạt, nhưng Wine thật vẫn FAIL. Bản vá chưa được giữ lại trong
source/main và không thay đổi verdict lịch sử. Đây là verdict của bundle cũ,
không phải verdict hiện hành.

### RemoteBomb verdict hiện hành sau telemetry fix · 21/12/2026

Lượt authoritative `qa1221-item-remotebomb-f6-r15-route122-158` đã chứng minh
toàn chuỗi trên Wine thật: `124/165` pickup, `118/159` đặt bom, `122` kích nổ,
`158` tới cả hai peer, observation `accepted=true`, không disconnect. Verdict
hiện hành là **PASS** trên bundle `bcfc771d3e11d1cfb17ed3585f080eac28fbe256605a1651c5f9ff7e1bfb3f80`;
report SHA-256 `99d4582a616ceedc904b4496b08f3100c344e0e7f5cd8dd36c9355cab8c187bf`.
Nguyên nhân FAIL trước đó là allowlist QA thiếu opcode `158`; lịch sử không bị
xoá hay đổi trạng thái.
Regression hiện hành sau thay đổi: `cargo test --locked -p kr-service
room_io_f1b --lib -- --nocapture` đạt **9/9 PASS**.

### T1 item coverage baseline · 21/12/2026

Lượt `qa1221-item-coverage-t1-r1` trên archive RC4 đã đạt `CATALOG PASS`
(21 map geometries, 8.165 stock rows), `L10N PASS` và `RUST PASS` (46 test).
Report SHA-256 `4990dab3f6e096191c97b68db0ffdaa65d653424b6aacc6d4847fffca62137c1`.
Đây là kiểm static/server hiện hành; không thay thế các verdict runtime Scanner,
Sensor hoặc những nhóm item chưa có fixture.

### T1 regression trên main sau item runtime probes · 21/12/2026

Lượt `qa1221-main-t1-r1` chạy trên HEAD `8167f0360e848324351cc3e9741842bf3f2d103e`,
server candidate F6 `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`
và bộ `fxstock0..3` đã ghim hash trong report. `CATALOG` **PASS** với 373 map
geometries và 8.165 stock rows; `L10N` **PASS** giới hạn UI; `RUST` **PASS**
46 regression tests cho `kr-service`, `kr-wire` và `kr-tunnel`. Report SHA-256
`a6cda7caa5b25aad03c4bd09599bcee5df8497878f70001b93829f6ae0914bdf` tại
`local/runs/qa1221-main-t1-r1/qa_report.json`.

Đây là bằng chứng T1 tĩnh/server trên build hiện tại. Nó không đóng các ca Wine,
visual, peer sync hoặc blocker La bàn; các verdict runtime và lịch sử
FAIL/BLOCKED vẫn giữ nguyên.

Sau khi cập nhật recipe Sensor, `qa1221-main-t1-r2` chạy trên HEAD
`77c6ff123ddd9daa4d104989b75a73f62d0f8d4e` vẫn đạt `CATALOG PASS` (373 map,
8.165 stock), `L10N PASS` và `RUST PASS` 46/46. Report SHA-256
`57adcf16e8dc254c8517ef4afe222375207dcacccdf34d0f26650000a22a707a`.

Lượt `qa1221-item-t1-r2` trên bundle `qa1226-bomb295-fix` cũng đạt
`CATALOG PASS` (373 map, 8.165 stock), `L10N PASS` và `RUST PASS` 46/46.
Report SHA-256 `ce40e0e74ad7e60817858382bed7883d50c0b9bfe268188aa77b4ed53afb6c88`.
Offline replay Scanner xác minh hash capture và 49 packet `C→S opcode 127`
CRC verified; verdict gameplay vẫn **BLOCKED** vì chưa chứng minh vật ẩn,
phạm vi/thời lượng, góc nhìn peer và reset vòng.

### Sensor retest on current main · 21/12/2026

Đã thử lại `ITEM-SENSOR-USE` trên bundle hiện hành với namespace Wine riêng.
Run `qa1221-item-sensor-head-r1` bị **BLOCKED** trước Wine vì thiếu `unshare
-Urn` (report `3d8be30ed4f1d12db8c13c4bec6fcb7635716eca0677ca3bc941d81fb6180f5e`).
Run `qa1221-item-sensor-head-r2` vào được phòng và Ready nhưng không phát
pickup `124/165`, chỉ có movement `127/sub39`; đây là **FAIL fixture/bundle**,
không phải bằng chứng Sensor hỏng (report
`151ee17573990931274c795635265ea81e39473b06ada2dd77a8f8a795e66212`).
Run `qa1221-item-sensor-head-r3` dùng archive Sensor B-spawn dừng ở bước chuẩn
bị DB do schema không khớp fixture (report
`598d7f0a385d8f43284271b4dc85bae47088950a40e40c88a9c42eda36845f64`).
Sensor vẫn giữ **BLOCKED**; cần ghép đúng DB schema với archive B-spawn rồi mới
đánh giá pickup và hiệu ứng gameplay.

Đã ghép lại đúng bộ input cũ bằng các hash đã pin: DB `62215e…`, client
`1cec7a…`, refs `009535…` và archive Sensor B-spawn `0b9a4b…`. Lượt
`qa1221-item-sensor-head-r4` chạy được trọn chuỗi hai client trên Wine, pickup,
6 lần activation, ảnh trước/sau, peer check và cleanup; report SHA-256
`c4f275d75b75b24e80e3ed67743e0e95ef74e03dc58d19437cff68f8059b5b50`.
Kết quả vẫn **BLOCKED** vì archive này chưa có golden runtime KR đủ để kết luận
duration, expiry và peer-visible effect. Đây là bằng chứng recipe/fixture hoạt
động, không phải PASS cho server bundle mới `qa1226-bomb295-fix`.

### Item dùng trong trận · đăng ký coverage trước Open Beta · 21/12/2026

`GE-GP-TRAP-NEEDLE-RESCUE` và `GE-GP-VEHICLES-F1D` là golden/static reference;
runtime dùng các fixture QA riêng, không sửa client nguồn hay server production.
Các ca dưới đây là coverage hành vi bắt buộc vì item ảnh hưởng trực tiếp đến
sống/chết, timing, peer sync và nguy cơ văng:

| ID | Mức | Trạng thái build hiện tại | Bằng chứng còn thiếu |
|---|---|---|---|
| `ITEM-NEEDLE-SELF-RESCUE` | P0 | **PASS** | Đã đủ trên `qa1220-item-needle-r20` |
| `ITEM-SHIELD-BLOCK` | P0 | **PASS** | `qa1221-item-shield-r21`: chặn tia đầu, đúng một lần tiêu hao, peer `shield170`, hết hạn rồi chết/settlement |
| `ITEM-SCANNER-RUNTIME` | P1 | **PASS** | `qa1221-item-scanner-semantic-r9-codex`: reveal local ở 2 ô, negative control ở 3 ô, một charge, không peer effect; round reset riêng chưa kiểm |
| `ITEM-SENSOR-USE` | P1 | **BLOCKED** | `qa1221-item-sensor-r9`: đủ 6 lần `127/sub0 kind=152`, lần thứ 7 không phát và không có packet peer; ảnh sau 30 giây vẫn chưa đủ golden KR để kết luận duration/expiry/ý nghĩa hiệu ứng. Raw r6 vẫn giữ nguyên |
| `ITEM-VEHICLE-HIT` | P1 | **PASS** | Đã đủ pickup, di chuyển, dismount một đòn, chết đòn kế và settlement |
| `ITEM-DART-RUNTIME` | P1 | **PASS** | `qa1221-item-dart-r7`: pickup, `127/sub0 kind=143`, `138`, peer `172`, không văng |
| `ITEM-SPRING-RUNTIME` | P1 | **PASS** | `qa1221-item-spring-r4`: Ctrl thẳng không đủ ở ô hiện tại; Ctrl+Right phát `127/sub2`, `127/sub0 kind=148`, peer `spring170`; report SHA-256 `96a8e8fd7c49f3281705cde49bbc906b44482f269dada839cdf3307e2d05f9e5` |
| `ITEM-DRILL-RUNTIME` | P1 | **PASS** | `qa1221-item-drill-f6-r14-forest07-fixed-v3`: `124/165`, `127/sub3`, xóa thùng, peer `170/sub3`, không disconnect |
| `ITEM-REMOTE-BOMB-RUNTIME` | P1 | **PASS** | `qa1221-item-remotebomb-f6-r15-route122-158`: `118/159 → 122 → 158`, owner/slot routing và peer đã kiểm |

Static catalog rà toàn bộ SKU theo lớp cơ chế; runtime dùng mẫu đại diện cho từng
lớp và mở thêm ca khi item có opcode/timing/logic riêng. PASS của Vehicle không
được suy rộng cho Shield/Sensor; Sensor và Bond/Trap vẫn là blocker Open Beta của nhóm item
dùng trong trận. Scanner đã PASS trong phạm vi local-reveal fixture nêu trên.
R9 đã sửa recipe để giữ ván sống qua mốc 30 giây; r6 bị giữ
nguyên vì đặt bom làm kết thúc ván trước khi đo hết hạn.

### Ma trận cơ chế item trong trận

Bảng phân loại static-to-runtime hiện hành được ghim tại [`golden/item-support-audit.json`](golden/item-support-audit.json).

Đây là mẫu số hiện hành cho Open Beta. `PASS` chỉ áp dụng cho cơ chế và biến thể
đã chạy; các SKU cùng nhóm không tự kế thừa PASS nếu có opcode, mode, timing,
charge, expiry hoặc hiệu ứng peer khác.

Các ca chưa hoàn tất runtime vẫn đã được đăng ký trong `tools/qa/cases.py` với trạng
thái theo dõi riêng: `ITEM-BOND-TRAP-RUNTIME`,
`ITEM-OXYGEN-RUNTIME`, `ITEM-POTION-RUNTIME`, `ITEM-NITRO-RUNTIME`,
`ITEM-FUEL-RUNTIME`, `ITEM-HOLLOW-BOMB-RUNTIME` và `ITEM-COOKIE-ROLLER-RUNTIME`.
Runner sẽ giữ chúng `NOT TESTED`/`BLOCKED` cho đến khi có fixture và thao tác dùng
chung; không coi việc đăng ký ca là bằng chứng đã chạy.

Scanner đã dùng handler Wine chung trong `tools/qa/wine.py` và đạt PASS theo
local-reveal oracle; Bond/Trap vẫn dùng handler chung nhưng tự giữ `BLOCKED`
khi thiếu oracle trigger/effect.
Oxygen và HollowBomb chỉ có dòng drop trong dữ liệu pack thô; policy hiện hành trong
`rust/data/g1-item-drops.json` đặt trọng số hiệu lực của các dòng này về `0`, nên
chưa phải fixture runtime hợp lệ. Factory07/NXCL_Factory07 và Tomb01/NXCL_Camp08
được giữ làm nguồn đối chiếu có hash, không dùng để chấm PASS. Potion cũng không có
drop hợp lệ trong gói F1 này; không được bơm item vào Forest07 hoặc nới policy chỉ
để vượt preflight. Cả ba nhóm cần xác minh luật KR và policy server trước khi test.
Nitro, Fuel và CookieRoller vẫn cần mode/fixture riêng trước khi mở handler tương ứng.
Kiểm hồi quy policy sau khi ghim bằng chứng: `cargo test --manifest-path
rust/Cargo.toml --locked -p kr-service item_scope --lib -- --nocapture` đạt **1/1
PASS** trên HEAD `418ea8a6`; đây chỉ là xác nhận các dòng chưa được đo vẫn bị
vô hiệu hóa, không phải bằng chứng runtime cho Oxygen/HollowBomb/Potion.

Lượt `qa1221-item-scanner-head-r1` đã chạy end-to-end trên Wine và phát hiện
fixture đặt nhầm item: packet dùng là `127/sub0 kind=152` (Sensor), không phải
`kind=146` (Scanner). Runner trả **BLOCKED** với report SHA-256
`643f97c79de0c2aff135f86ead47b8db2988d3222d11306234f3d57289961941`, giữ đây
là bằng chứng mapping/fixture sai chứ không kết luận Scanner hỏng.
Lượt `qa1221-item-bondtrap-head-r1` cũng ghi nhận cùng mapping nhầm `kind=152`
và không có kind `224–227`; report SHA-256
`9c20e237a27454c260ffbc283ab8a7e9455a1495cb92c98e675030c9aada3c5c` giữ
Bond/Trap ở **BLOCKED**.

| Group | Cơ chế đại diện | SKU/kind KR | Runtime hiện tại | Ghi chú |
|---:|---|---|---|---|
| 11 | Ô đặt / bẫy (Bond, Trap, Pin, Banana) | 224–230 | **BLOCKED** | Có pickup và report một phần trong `f1b-next-items-wine`; chưa xác nhận trigger, hiệu ứng và peer |
| 21 | Dart / đạn điều khiển | 143 | **PASS** | `127/sub0` + `138` + peer `172` |
| 22 | Oxygen / bình khí | 144 | **NOT TESTED** | Cần map/mode có hazard và oracle hết khí |
| 23 | Needle / cứu hộ | 145 | **PASS** | Ca P0 Kim tự cứu; biến thể mode riêng chưa suy rộng |
| 24 | Scanner / kính dò | 146 | **PASS** | Reveal local ở 2 ô, negative control ở 3 ô, một charge, không peer effect; round reset riêng chưa kiểm |
| 25 | Potion / thuốc | 147 | **BLOCKED** | Preflight từ chối kind 147; chưa có mode/fixture hợp lệ và chưa kiểm thay đổi trạng thái/thời hạn |
| 26 | Spring / lò xo | 148 | **PASS** | Hướng bắt buộc và peer đã kiểm |
| 27 | Drill / khoan | 149 | **PASS** | Xóa thùng thật và relay peer |
| 28 | RemoteBomb / bom điều khiển | 150 | **PASS** | Đã sửa false FAIL telemetry; giữ FAIL lịch sử |
| 29 | Shield / khiên | 151 | **PASS** | Chặn hit, charge, expiry và settlement |
| 30 | Sensor / La bàn | 152 | **BLOCKED** | Đủ 6 charge; thiếu oracle KR về duration/expiry/peer |
| 31 | Nitro | 153 | **NOT TESTED** | Chỉ thấy ở một số map/đường xe |
| 32 | Fuel / năng lượng | 154 | **NOT TESTED** | Cần kiểm xe, tiêu hao và hết nhiên liệu |
| 33 | HollowBomb | 155 | **NOT TESTED** | Cơ chế bom đặc biệt, không suy từ RemoteBomb |
| 34 | CookieRoller | 157 | **NOT TESTED** | Không có placement phổ biến trong catalog hiện tại |

Scanner có bằng chứng runtime cũ tại `local/runs/f1b-next-items-wine/` nhưng chỉ
đóng được pickup/consumption, không đóng ý nghĩa gameplay. Hash và giới hạn được
ghi tại [`docs/qa/golden/item-runtime-evidence.json`](golden/item-runtime-evidence.json).
Các nhóm
`G/C/SP/FD/Winning/PCRoom/RPG/Plus` được kiểm catalog tĩnh nhưng chưa
được coi là runtime PASS nếu chưa có fixture và mode tương ứng. Nguồn KR độc lập
hiện xác nhận Sensor là một **Ctrl item** (bài tổng hợp Naver, URL
`https://blog.naver.com/dolcott/224353199607`, kiểm tra 21/12/2026); nguồn này
không nêu duration/expiry nên không đủ để tháo BLOCKED. Metadata và hash nguồn
được ghim tại [`docs/qa/golden/item-runtime-sources.json`](golden/item-runtime-sources.json)
(`page_sha256=c5ad6ece0fbdfaf0d8ca055c1a3e604c106afb67fcd02527419ef612b0156c6b`).

Đã đối chiếu thêm bản crawl tiếng Hàn được chủ dự án phê duyệt của Namu Wiki:
`/home/admin/boom/kr-namu-wiki/text/크레이지_아케이드아이템.txt`, SHA-256
`eb84d2197c43ed7fcaf9c23f8c4c1beef681190f98d210669ae47d496bbebd80`, các đoạn
193–199, 214–215, 307–311 và 351–366. Nguồn này đủ để đưa vào oracle hành vi
ứng viên: Trap bắt người và không bị bom xóa (mỗi pickup 2 trap), Bond làm chậm và
bị nước/Potion gỡ, Oxygen kéo dài thời gian trong bóng, Sensor báo ô sắp có nước,
Scanner thấy đồ ẩn trong bán kính 2 ô, Nitro tăng tốc xe, Oil nạp nhiên liệu và
Potion gỡ hiệu ứng. Đây vẫn là nguồn luật tham chiếu, không phải bằng chứng packet,
duration chính xác hay peer sync; runner chỉ dùng các mệnh đề này làm assertion để
kiểm runtime. Hash, locator và giới hạn đã được thêm vào `item-runtime-sources.json`.

Regression Rust F1 auxiliary trên build hiện tại đạt **13/13** khi lọc `f1b`;
trong đó có Dart (143), Spring (148), Shield (151), Sensor (152), Drill (149)
và RemoteBomb (150), bao gồm relay peer, charge/reset và policy gate. Đây chỉ là
bằng chứng wire/server, không thay thế ca Wine thật. Dart đã có PASS runtime; Spring
đã PASS runtime r4 với điều kiện hướng; Sensor vẫn cần golden KR cho duration/expiry
và peer visibility trước Open Beta.

Kiểm dữ liệu hiện tại đạt `Content census OK: 1.151 maps, 335 items`; bộ kiểm pack
`tools.test_kr_pack_items` và `tools.test_kr_pack_install` đạt 15/15, còn các test
server Kim/pickup/rescue/claim đạt 44/44. Đây là bằng chứng static/server-model
trên HEAD `57624d47`, không chứng minh client Wine đã nhặt và dùng item trong trận;
không được cộng vào sáu verdict runtime ở trên.

### Locale login control · F6 candidate · 20/12/2026

Ca kiểm soát tối giản `qa-login-vi-strict`, `qa-login-en-strict` và
`qa-login-ko-strict` dùng cùng server F6 `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`,
client archive `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`,
DB fixture `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`
và golden login/lobby theo từng ngôn ngữ. Cả VI, EN và KO đều đạt
`native_local_lobby_ready`; result SHA-256 lần lượt là
`a3fd3638f2ac12f2c01c17dfca91887b6ce08077fb9e862c595d570d693be97f`,
`33164128773223e4c87c51480cb62553e24c6808bc3b7a6538388fff7ff05f46` và
`a2a2c4e1cdb8547411983a466fd38fe631b3438263095b99143e647b2b1fa4b7`.
Đây là **PASS login/lobby đa ngôn ngữ**, chưa phải PASS gameplay Rank EN/KO.

### RANKED-SUPER locale probe · F6 candidate · 20/12/2026

Hai lượt độc lập `qa1220-ranked-f6-en-controlled-r2` và
`qa1220-ranked-f6-ko-controlled-r2` dùng server F6
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client
archive `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`
và cùng fixture Rank level 55. Cả hai client khởi động được nhưng sau thao tác
đăng nhập vẫn giữ ở form login; không có `native_local_lobby_ready`, trận thật,
`S→C 175`, settlement hoặc relogin. Ảnh form/lobby, `actions.jsonl` và runtime
state được giữ trong các thư mục run tương ứng. Đây là **BLOCKED lịch sử do
harness dùng golden ngưỡng quá rộng và bấm trước khi UI render xong**, không phải
bằng chứng lỗi locale/server. Ca raw vẫn bất biến; kiểm soát strict ở trên đã
loại trừ blocker login. Rank EN/KO vẫn chưa có trận/settlement nên không kế thừa
PASS VI và không thay đổi các BLOCKED/FAIL lịch sử.

### RANKED-SUPER EN/KO controlled runtime · F6 candidate · 20/12/2026

Sau khi sửa timing của probe (chờ matchmaking chuyển sang room trước khi Ready),
`qa1220-ranked-f6-en-controlled-r4` và `qa1220-ranked-f6-ko-controlled-r3`
đều hoàn tất trận Rank thật trên server
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23` với DB
fixture level 55 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`.
EN client hash `33dbcb39dea0c427ff709056d04287e3e75939346a8753f68904a3d20d2a39b1`;
KO client hash `4b8288365e83db982cfde22ca94e6daa85e533581053671c104501eb44814015`.
Cả hai stream nhận `S→C 175`, sidecar ghi rating `1000→983`, một history
`cajjang_672` với `-17`, và relogin giữ nguyên rating/history không nhân bản.
Evidence EN: `result.json` `4e4a73b8bdd79cbf8f67cd1e9af68ac92723665edbf4a266f931d3166f9aac4c`,
`relogin.json` `d79d215e33b4457e7617264d46227c9875334bf25b7da121b6cb0905575b6213`;
KO: `result.json` `4e4a73b8bdd79cbf8f67cd1e9af68ac92723665edbf4a266f931d3166f9aac4c`,
`relogin.json` `24972c003cfc0bd71d5144594e6ec8acfb77b39b5606f6aa0aedd386a752e5fa8`.
Verdict: **PASS hành vi/lifecycle Rank EN và KO** trên fixture này. Golden pixel
riêng cho rank panel/result EN/KO, Windows, nhiều trận liên tiếp và Tournament
bracket vẫn chưa được nghiệm thu; các raw BLOCKED/FAIL lịch sử giữ nguyên.

### Tournament QF đa ngôn ngữ · F6 candidate · 20/12/2026

Ba ca bounded `qa1220-tournament-f6-r10-codex` (VI),
`qa1220-tournament-f6-en-r3-codex` (EN) và
`qa1220-tournament-f6-ko-r3-codex` (KO) đã vào bracket, ghép một bot, Ready,
chơi trận thật và nhận `S→C 175` trên cả hai stream. EN và KO chạy trên server
candidate sau LuckyCard fix (`c5ae8cf177c3…`) với client archive F6
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`; VI giữ
raw trên server F6 archive `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`.
Mỗi ca quan sát được `S→C 180` trên cả hai stream sau kết quả. Evidence event
hash: VI `6cad4df9a4c14a48697add022ee8287bb4c4f7b0ed1ddc554ede9f1ad1914a1c`,
EN `9c0200870650da430a560f830162cf5da9cca8f70e8c92fe4867c84dd17b1946`, KO
`26db7062068843c3f50947720eeff842c11c2ccfdd29eafb4a50b5b7c93b697b`.

Verdict hiện tại là **PASS hành vi QF VI/EN/KO**, chưa phải PASS toàn nhánh:
chưa kiểm SF → Final → champion, thưởng champion hoặc relogin Tournament trên
bundle này. LuckyCard overlay vẫn chưa tạo được `C→S 216` trong ba ca; ảnh EN
cho thấy câu hướng dẫn tiếng Anh nhưng sprite tiêu đề vẫn tiếng Việt, còn ảnh KO
không đủ để đóng visual golden. Vì vậy `TOURNAMENT-BRACKET` giữ
**PARTIAL / BLOCKED visual-event claim**, không suy PASS từ packet-only và không
xóa các raw FAIL/BLOCKED lịch sử.

### RANKED-SUPER controlled runtime · F6 candidate · 20/12/2026

Lượt `qa1220-ranked-f6-r11-controlled-relogin` đã chạy một trận Rank thật trên
bundle F6 VI với server `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`,
client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8` và
fixture Rank level 55. Sau khi ghép phòng, runner thực hiện tuyến di chuyển và
đặt bom có giới hạn; cả hai stream nhận `S→C 175`, ảnh
`016-A-rank-result-observed.png` ghi bảng kết quả, và sidecar SQLite ghi đúng
một history `cajjang_672`, người chơi `pipiz` thua `-17` điểm, rating
`1000→983` và các bộ đếm trận/thua được cập nhật theo schema hiện tại. Sau đó client logout,
khởi động lại và đọc lại cùng DB; `relogin.json` xác nhận rating `983` và
history vẫn còn, không có bản ghi trùng. Evidence giữ tại
`local/runs/qa1220-ranked-f6-r11-controlled-relogin/runtime/`:
`result.json` SHA-256 `93ba28991014f9a0244b92b6f6c1d83c7e478b83b922a6421d7fdb2a7a2e264`,
`relogin.json` SHA-256 `eed136343a34f596dd6ecd5793c4e1f6f1ed01650b91f95ff947f8f21f6a9953`,
`rank-sidecar-after.json` SHA-256
`c83319af212895c540aabbfd1df16c5a30ee92ff07e0b7742aeebee0b15b2f0e`.
Verdict: **PASS** cho hành vi Rank VI trên bundle/fixture này. Các giới hạn còn
giữ nguyên: chưa nghiệm thu EN/KO, Windows, nhiều trận liên tiếp, hoặc toàn bộ
Tournament bracket; các BLOCKED/FAIL lịch sử không bị ghi đè.

### LuckyCard Tournament settlement fix · F6 candidate · 20/12/2026

Lượt `qa1220-luckycard-fix-r3` chạy trên client F6 VI và server candidate được
build từ HEAD hiện tại, với fixture Rank level 55. Ca thật đã vào Tournament,
nhận `175`, mở hộp phần thưởng, chọn thẻ thứ nhất và xác nhận. Trước chọn,
`f6_lucky_card_offers.id=1` có `claimed_idx=NULL` và Lucci của người chơi là
`1.840.230`; sau chọn là `claimed_idx=0`, `claimed_at` được ghi và Lucci là
`1.841.730` (+1.500). Inventory không tăng kép, overlay đóng và client trở về
lobby; event log ghi `native_tls_live_fullgame_dispatched` opcode `216`, sau đó
`180`/room return. Evidence giữ tại
`local/runs/qa1220-luckycard-fix-r3/runtime/` (snapshot trước/sau, ảnh
`011-A-gift-selected.png` và `012-A-after-gift.png`).

Nguyên nhân là bộ lọc ingress chỉ cho LuckyCard `216` khi `lane.in_lobby()`;
client gửi lựa chọn trong lúc room còn `Phase::Ending` hoặc ngay trước
handshake `180`. Bản sửa thêm kiểm tra membership hiện tại và cho phép riêng
opcode `216` trong `Ending`; các opcode F6 khác vẫn giữ hàng rào cũ. Unit
`f6_11_luckycard_camarble_bingo_atomic_and_relogin_persist` PASS và package
tests `38/38` PASS. Ca Tournament hiện đóng PASS cho QF loss → LuckyCard claim
và return lobby; SF/Final/champion/relogin và EN/KO vẫn chưa được suy rộng.

### RANKED-SUPER runtime probe trên bundle F6 · 20/12/2026 (lịch sử trước ca kiểm soát)

Ca hiện tại dùng server archive F6 `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client archive `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8` và fixture Schema 19 level 55 được tạo riêng từ `festa.sqlite`, DB SHA-256 `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`. `qa1220-ranked-f6-r6`/`r8` đã mở bảng Rank, ghép bot room và vào arena thật; ảnh `012-A-rank-match-live.png` chứng minh trận đã bắt đầu. Lượt `qa1220-ranked-f6-r9` chạy lại trên server candidate sau LuckyCard fix, vẫn không quan sát được `S→C 175/result` trong cửa sổ bounded sau thao tác đặt bom; raw giữ tại `local/runs/qa1220-ranked-f6-r9/`. Không có settlement hoặc relogin giữ điểm để kết luận. Ca này giữ **BLOCKED lịch sử** vì không có settlement; không kế thừa PASS của candidate 100 ms khác hash. Lượt kiểm soát `qa1220-ranked-f6-r11-controlled-relogin` ở đầu báo cáo đã thay thế verdict hiện tại; raw BLOCKED vẫn được giữ nguyên.

### Cập nhật runtime sau F6 · PVE Boss/Golem · 20/12/2026

Bundle F6 đang dùng không đổi: server `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, fixture Schema 19 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`.

`PVE-BOSS` đạt **PASS** trên hai client ở `local/runs/qa1220-pve-boss-f6-r1/`: 10 hit Boss, HP/result packets và chuyển sang Golem khớp hai phía. Report SHA-256 `59189ec66d2fce8299aef3af0e979db666a60238184f2de557c24072dfd7553f`.

`PVE-MOBS` chạy lại sau khi bổ sung xử lý LuckyCard tại `local/runs/qa1220-pve-mobs-f6-r5-lucky-dismiss/` vẫn **BLOCKED**: chưa hạ đủ 18 Golem trong giới hạn lượt. Đây là giới hạn gameplay/recipe cần điều tra tiếp; không nâng PASS từ việc vào trận hoặc log server. Report SHA-256 `b27201bdbaec41f24352a186bbfa0d24d02615000fa15553292932777eb86fc5`.

QA harness `tools/qa/wine.py` hiện tách grant LuckyCard `f6-lc-*` khỏi invariant phần thưởng trận, yêu cầu opcode pick `C→S 216`, lưu `f6-lucky-card.json` và tự đóng overlay trong cửa sổ hành động giới hạn. Thay đổi chỉ ảnh hưởng công cụ QA; bộ kiểm Python liên quan chạy `37/37 PASS`, đã commit tại `7437fea2` và đẩy lên `origin/main`.

`PVP-FOUR` tái kiểm với fixture hợp lệ ở `local/runs/qa1220-pvp-four-f6-r4-lucky-dismiss/` chưa chấm hành vi vì thiếu golden UI `normal_hud`; trạng thái **BLOCKED**, report SHA-256 `fd27c84183413379bec5500a9f4121a801558c36821ce7fe10d0ff721d817ecc`. Không dùng ca này để kết luận PvP hỏng hay PASS; cần bổ sung reference đã ghim rồi chạy lại một lượt.

Sau khi dùng đúng fixture PvP `four782-refs`, lượt `qa1220-pvp-four-f6-r9-lucky-dismiss` đã vào trận và nhận settlement nhưng vẫn **BLOCKED** ở ảnh kết quả: LuckyCard phủ hoặc làm mất bảng kết quả của B/C/D trước khi golden label được đọc. Report SHA-256 `d22bbc3cf005a3ed1d90358576ba70f6573267b96e7be40d83aac2c73dfcfa44`; không suy PASS từ packet/DB.

Runner đã được sửa để ghi semantic evidence trước visual verdict. Lượt `qa1220-pvp-four-f6-r11-semantic-luckycard` xác nhận trận Forest07 hoàn tất, bốn player có settlement `100/30/100/30`, LuckyCard grant `+1500` có `C→S 216`, và cả bốn stream nhận `S→C 180`; `visual-status.json` ghi B/C/D không đọc được golden result. Vì vậy ca vẫn **BLOCKED cho visual**, nhưng phần gameplay/transaction đã có bằng chứng trực tiếp trong `settlement.json` và `f6-lucky-card-pvp.json`. Report SHA-256 `3c97f5290e908dea1fd904a8251419974472ee835d9cfe4344d6e3c270c70e50`.

Recipe `PVE-MOBS` retry có giới hạn 18 vòng tại `qa1220-pve-mobs-f6-r7-retry18` đã hạ đủ 18 object Golem (`4..21`) trước opcode 175, nhưng toàn ca vẫn **BLOCKED** ở nhánh MonPen defeat vì late sampling bỏ lỡ result panel. Report SHA-256 `9537bae75e1323bf3bb5baada9b95bd066934c6eda398bb032764ba30268bd4d`. Đây là cơ sở để giữ retry recipe và điều tra lifecycle/overlay riêng, không đóng PVE-MOBS PASS.

Lượt kiểm độc lập `qa1220-pve-mobs-f6-r12-codex` trên cùng hash đã tái hiện
được toàn bộ trận thắng Golem: hai stream đều nhận `205×18 → 175 → 180`, DB
ghi một match `complete/elimination`, hai người chơi `win/present` và thưởng
`100/100`. `settlement.json` SHA-256
`1289f429a8a884644be5e8c708e218bcb7c9cc94a594e77f1f2bd22a05c8`; ảnh A có
bảng `PERFECT`, nhưng overlay LuckyCard che kết quả ở thời điểm lấy ảnh B nên
runner vẫn giữ **BLOCKED (visual/lifecycle)**. Đây là bằng chứng hành vi thắng
đã có, không được nâng thành PASS toàn ca hoặc suy rộng sang nhánh thua.

`PVP-FOUR-DROP` trên cùng fixture F6 (`qa1220-pvp-four-drop-f6-r2`) cũng vào được chuỗi host drop/rejoin nhưng bị **BLOCKED** khi LuckyCard che result của A/C/D trước khi golden đọc được. Report SHA-256 `8652bd1c160e5feabe4db58ec185e2a0d472261d68d712f90383801e8231178d`; không suy kết luận đồng bộ/settlement từ ca chưa đủ ảnh.

Để tách lớp gameplay khỏi overlay sự kiện, hai ca được chạy lại với `BOOM_F6_DISABLED=luckycard` (server/client/fixture vẫn cùng hash F6): `PVP-FOUR` đạt **PASS** (`qa1220-pvp-four-f6-r10-core-no-luckycard`, report `cc4d0d689fc29bcb59b4fc7751c41199e4280e04c50f54aa184365b23b5a60a8`) và `PVP-FOUR-DROP` đạt **PASS** (`qa1220-pvp-four-drop-f6-r3-core-no-luckycard`, report `a85b56f2e158ce7fe75a6cdde58cca8a43f5f193a3b028878c197ef3a739aefc`). Đây là PASS core gameplay/lifecycle với LuckyCard tắt, không thay thế nghiệm thu build đầy đủ F6; blocker còn lại được khoanh vào tương tác LuckyCard với result panel.

`CAPTAIN-DUO` cũng đạt **PASS** trong cùng biến thể core (`qa1220-captain-duo-f6-r1-core-no-luckycard`, report `b43c7adeabf0bc56ee71bed550ad0456d452741bce6e4399fd5fab1dcb3f91fe`): luật đội trưởng, UI, action window và DB đều khớp. Chưa suy rộng sang 4/6 đội, Rank hoặc Tournament trên F6 bundle.

`CAPTAIN-SIX` đạt **PASS core** với fixture F6 dẫn xuất và `BOOM_F6_DISABLED=luckycard` (`qa1220-captain-six-f6-r1-core-no-luckycard`, report `b09c0ff17408af5c8dab7ce1e51fc209a704bc3e4b234d6176bc2548fbf1aafd`): hai đội trưởng bị loại đúng, sáu màn hình nhận nhãn và tất cả thanh toán khớp. Đây chưa phải nghiệm thu Captain-Six khi LuckyCard bật.

`PVP-SIX` đạt **PASS core** trên cùng fixture/biến thể (`qa1220-pvp-six-f6-r1-core-no-luckycard`, report `a32da790443efadf294ee650f4650325b069018a240ec9044d69a61c3ee79a02`): ba đội, sáu kết quả, nhãn và thanh toán đều khớp. LuckyCard bật vẫn cần ca riêng vì tương tác result panel đã được khoanh là blocker.

`PVP-COLORS` đạt **PASS core** (`qa1220-pvp-colors-f6-r1-core-no-luckycard`, report `2f4e9c3dd75253a5c9b2e8cbdcec42656788f44f06498a7a2e153bcbe75711fe`): bốn màu/đội, loại từng đội, UI anchors, action window và DB đều khớp.

`CAPTAIN-COLORS` đạt **PASS core** (`qa1220-captain-colors-f6-r1-core-no-luckycard`, report `5e80c0ef2e1620e9959e3fc369abcf463235cbdd1f895a6cce5c00e6d0b28a1c`): luật đội trưởng nhiều màu, UI anchors, action window và DB đều khớp.

`PVP-RETEAM` đạt **PASS core** (`qa1220-pvp-reteam-f6-r2-core-no-luckycard`, report `19c4adf7216ae0fa23c9a87a93e5a33efc43e9ac6c562fc6b9e630ab2eefff2e`): đổi đội, reset Ready, bắt đầu lại và settlement đều khớp.

`CAPTAIN-RETEAM` đạt **PASS core** (`qa1220-captain-reteam-f6-r1-core-no-luckycard`, report `506fce2d565989d24747fbf4e431c0c453ff26be5da13d159636c6baaf1bf8b7`): đổi đội trưởng, reset Ready, bắt đầu lại và settlement đều khớp.

`PVP-RESCUE` đạt **PASS core** (`qa1220-pvp-rescue-f6-r1-core-no-luckycard`, report `42a3321b78b7235ebb00a6f9a075cec96193e9e09f753f5c6e2b4e23f8a754d9`): contact/rescue, điều kiện chưa kết thúc sớm, UI và DB đều khớp.

`CAPTAIN-RESCUE` đạt **PASS core** (`qa1220-captain-rescue-f6-r2-core-no-luckycard`, report `a90eda46a4ec7d30840e55d9a9b640ef32ae28f5743c75c615a84c7083c8e30a`): rescue đội trưởng, điều kiện kết thúc và settlement đều khớp.

`PVP-QUIT` đạt **PASS core** (`qa1220-pvp-quit-f6-r1-core-no-luckycard`, report `5f306a3b404dc5106410ca222e038ba42f7a0d8973b69ba33e15c648660ad46b`): host rời trận, trận tiếp tục đến điều kiện kết thúc, UI và DB đều khớp.

`CAPTAIN-QUIT` đạt **PASS core** (`qa1220-captain-quit-f6-r2-core-no-luckycard`, report `dd1dbf2aa88fd29186016a9eb99dfc50a55fe55e51349857147e2f079c79a63d`): đội trưởng rời trận, luật kết thúc và settlement đều khớp.

### Main post-F6 T1 và candidate VI/EN/KO · 20/12/2026

Sau khi `e940e213` đã nằm trong `main` qua merge `fb948cf7`, lượt
`qa1220-main-postf6-t1-r1` chạy trên HEAD `68761863` đạt **PASS** cho
`CATALOG` (373 map geometries, 8.165 stock rows), `L10N` (giới hạn UI, không
runtime claim) và `RUST` (46 test server/wire/tunnel). Report SHA-256
`51c546a890b29172b60788fd0dd72b8719408ad323c86cdd966fbbfbd8f8e13e`.
Đây là baseline tĩnh mới, không thay thế kiểm Wine.

Đợt đóng gói candidate VI/EN/KO `qa1220-pack-main-vi-en-ko-r2` đã chạy qua
kiểm catalog/l10n và sprite, nhưng dừng **BLOCKED (hạ tầng đóng gói)** ở
preflight vì file Wine đầu vào được ghim `e9bb476652a5f428c3bbf2f4e20587bc8eeffca5d6bee7d2d58f7823cf089cef`
không còn có trong host-local checkout. Không tự đổi pin, không thay binary
nguồn và không chấm runtime từ candidate chưa đóng gói; log/manifest được giữ
ở `local/runs/qa1220-pack-main-vi-en-ko-r2/`.

Để tiếp tục độc lập trong khi block đóng gói còn mở, lô EN trên archive F6
đã ghim `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`
được chạy với server `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`
và DB fixture riêng. `qa1220-shop-en-f6-current-r5` giữ **FAIL_RUNTIME**
`S1 exited before ready (code 1)`; `SHOP-OPEN` kéo theo **BLOCKED**. Report
SHA-256 `34f1f8fc98fa775ca96197a805d8db13a0b80ed6f1f7cd0a19266672163479e7`.
Các lượt r3/r4 giữ nguyên raw do lần lượt lỗi refs tương đối và cùng lỗi S1;
không quy kết cho Shop/locale. Bước kế tiếp là tái lập S1 bằng fixture tối
giản hoặc dùng candidate đóng gói có pin hợp lệ, sau đó mới chạy lại RC3-18
EN và KO; không lặp lượt Wine hiện tại vô hạn.


### F6 localization override routing on main · 20/12/2026

T1 sau khi tích hợp catalog Shop phát hiện linter báo 109 khóa F6 bị đặt trong
nhóm override catalog, trong khi `catalog.csv`/`catalog_en.csv` không có các hàng
này. Đối chiếu bản sửa đã kiểm chứng `ff64a137`, chuyển các khóa F6 sang
`extra_keys` trong `tools/l10n_v5_overrides.json`. Linter hiện **PASS**: 226
giới hạn UI, không overflow/Hangul/mid-word wrap và 4.670 `extra_keys` hợp lệ;
`tools.test_pha_d_build_l10n_pack` đạt 17/17. Lượt T1 trước (`qa1220-main-postshop-t1`)
giữ nguyên FAIL lịch sử và không bị ghi đè; bản sửa này chỉ xử lý pipeline l10n,
không tự suy ra PASS runtime UI.

Lượt tái kiểm `qa1220-main-postshop-t1-r2` trên `main` `71cd8db2` đạt
`CATALOG`, `L10N` và `RUST` **PASS**; report SHA-256
`88771ed3add304814a266e49a209c402971267a49fe5c7eb699ef9d7d9f1bec0`.
`RUST` chạy đủ 46 test server/wire/tunnel. Đây là baseline tĩnh mới sau bản sửa
l10n; không thay thế bằng chứng runtime theo từng mode hoặc từng ngôn ngữ.

### Shop catalog alignment on F6 candidate · 20/12/2026

`SHOP-FULL` được chạy lại sau khi đồng bộ `server/shop-ssi1/fxstock0.ini` và
`fxstock1.ini` với các file VI đã đóng gói trong client F6. Hai file lệch trước đó
làm checksum Stage20 không khớp, buộc client tải lại stock qua `521→64` nhưng vẫn
không dựng danh sách Shop. Bản thử server riêng có SHA-256
`da63aacac742593a5122d52bd9fc898cb370cece11d82c8294af2151c06a2c36`; không sửa
archive hay bằng chứng lịch sử.

Trên cùng client F6 (`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`)
và DB Schema 19 (`b128debed432d8f859f62ab01c12c0df042eef8fad242151a0af1d104f2900ff`),
`SHOP-OPEN` đạt PASS (run `qa1220-shop-align-r7`, report SHA-256
`1db333657df547a80173cdaef9b4e917ddde99b891e0ce2e6018ed17517a407d`). Sau khi
thay golden dialog VI đúng bản render F6, `SHOP-FULL` đạt **PASS** (run
`qa1220-shop-align-r11`, report SHA-256
`987f303a415b1e96f3bc8ae1b43b57001405bfcf1d88a8250ad64a0e4535572a`; evidence
`local/runs/qa1220-shop-align-r11/SHOP-FULL/1/`). Ca kiểm đủ UI, cửa sổ hành động,
từ chối túi đầy và không mutation DB; các raw FAIL trước đó vẫn giữ nguyên.

### GEAR-CYCLE runtime trên F6 candidate · 20/12/2026

Lượt `qa1220-gear-cycle-f6-r2` chạy trên main merge commit `1ebdd2eb` với server F6
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client F6
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8` và fixture
Schema 19 riêng (`62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`).
`CATALOG` đạt 373 map geometries / 8.165 stock rows. `GEAR-CYCLE` đạt **PASS**:
Kính `1600437`, Cánh `1600161` và MotionBlur `1600014` lần lượt gắn, hiện ở
trận trên cả hai client, tháo ra và khôi phục inventory/equipment; ví không đổi.
Golden crop KR-00967 và native slot đều được kiểm, không có giao dịch thừa.
Report SHA-256 `e80d6ac8eec9f451986fcf297006a6f345f75bb7cbc37842ef86cfb8e9c9d4bf`,
evidence tại `local/runs/qa1220-gear-cycle-f6-r2/GEAR-CYCLE/1/`.

Lượt r1 giữ **BLOCKED** riêng do worktree thiếu golden crop host-local; không phải lỗi
game và không ghi đè raw. PASS này chỉ đóng ba lớp CharDeco trong fixture; mũ, áo, boom,
EN/KO, Windows và toàn bộ catalog vẫn chưa được suy rộng. Vì bundle F6 thay đổi hash
server/client so với aggregate 19/12, không cộng chéo các PASS lịch sử; các nhóm ảnh hưởng
khác phải chạy lại khi dùng F6 làm baseline.

### BAG-EXPAND runtime trên F6 candidate · 20/12/2026

Lượt `qa1220-bag-expand-f6` chạy trên cùng server/client F6 và DB Schema 19 riêng
(`eac8ab4ba67bf27017f7c5cdd4a1d86a3232f506c0a4ca1e717fe7cc63f66179`).
`CATALOG` đạt 373 map geometries / 8.165 stock rows. `BAG-EXPAND` đạt **PASS**:
Shop native mua +1/+5/+10 trang (`1600017`, `1601690`, `1601684`), túi đi từ
20 → 21 → 26 → 36 trang, Xu bị trừ đúng `900/4.050/8.100`, item được cấp đúng
một lần; thử vượt trần bị client từ chối trước `506`, không đổi ví hoặc kho.
Report SHA-256 `7d2e2fc07dfbe5d3bc563da94c56437c945b593c2d7da657eabeca7332cafc73`,
evidence tại `local/runs/qa1220-bag-expand-f6/BAG-EXPAND/1/`.

Đây là PASS hành vi trên VI/F6 với fixture đủ tiền; chưa suy rộng EN/KO, Windows hoặc
đường mở rộng trong Unlock All (đã có giới hạn 40 trang).

### SHOP-FULL trên F6 candidate · 20/12/2026

Các lượt `qa1220-shop-full-f6-short*` và `qa1220-shop-full-f6-full*` giữ raw riêng.
Lượt đầu thiếu tiền dừng `S1 exited before ready`; lượt đầy túi ban đầu bị chặn vì
fixture có item thuê hết hạn. Sau khi tạo fixture Schema 19 sạch với 160 item vĩnh viễn,
server trả đủ `SHOP-OPEN` packets (`521/746/523`) nhưng client F6 vẫn hiện
`ĐANG CẬP NHẬT`, không dựng tab/danh sách hàng (`011-A-shop.png`,
`012-A-shop.png`); runner dừng ở anchor `characters`. Đây là **FAIL_RUNTIME/P1
(Shop render/package)** cần điều tra l10n/sprite packaging, chưa phải kết luận debit
hoặc “túi đầy”. Report SHA-256 `c745309e372df01b5e88821370944dfbdc2e531c3fe31dd927013e5da85366d0`,
evidence `local/runs/qa1220-shop-full-f6-full-r4/SHOP-FULL/1/`.

Runner đã sửa điều kiện full-bag từ `==160` thành `>=160` để không báo sai khi F6 cấp
thêm vé `991020`; unit runner **35/35 PASS**. Bản sửa chỉ thuộc tools QA, không đổi
server/client. Cần đóng gói lại `fx.idx`/Shop l10n-sprite từ pipeline F6 rồi chạy lại
SHOP-FULL; giữ nguyên mọi raw FAIL/BLOCKED trước đó.

### F6-12 và Shop KO · cập nhật sau checkpoint F6 · 20/12/2026

F6-12 CCFesta đã được kế thừa từ commit `e940e213` và giữ **PASS WINE THẬT
(offline adapter)**. Bằng chứng chu kỳ này nằm ở `/mnt/m2sata/lanboom-f6/
local/f6-festa-vote-step2f/`: `C→S 268 sub 16`, `S→C 666 sub 37`, SQLite ghi
`f6_ccfesta_votes(map_id=900001)`, vé `kr-item-991020` giảm `2→1` và relogin
giữ vote. Không có thay đổi nào vào client nguồn hoặc server production; giới
hạn còn lại là chưa xác nhận client KR nguyên bản không patch.

Merge đã hoàn tất qua `fb948cf7`; `e940e213` là ancestor của `main`/`origin/main`
(HEAD `93b361a9`). Regression hiện tại trên HEAD chạy
`cargo test --manifest-path rust/Cargo.toml -p kr-service f6_12_ccfesta -- --nocapture`
đạt **1/1 PASS**. Kết quả này xác nhận codec, transaction và persistence phía
server; không nâng giới hạn offline-adapter thành xác nhận client KR nguyên bản.

Lượt `qa1220-shop-open-ko-current-r2` chạy độc lập trên cùng archive hiện tại,
client KO và DB thử riêng: `CATALOG` và `SHOP-OPEN` đạt **PASS** với action
window, UI và DB, report SHA-256
`f89f0653f48ff5130f5467540478cd9e710380cbcc9a9e097bc63e9a09f69b1f`, evidence
tại `local/runs/qa1220-shop-open-ko-current-r2/`. Anchor `characters` dùng crop
đã kiểm mắt từ render KO cùng build để tháo blocker oracle; vì vậy đây là PASS
runtime của mở Shop, chưa đóng nghiệm thu đầy đủ sprite/danh mục KO. Các lượt
`qa1220-shop-open-ko-current-r1` và EN purchase trước đó vẫn giữ nguyên raw
BLOCKED/fixture, không bị ghi đè.

Ảnh EN `qa1220-shop-purchase-en-current-r1/RC3-18/1/007-A-characters.png`
cho thấy hàng lọc thứ hai đang là `Featured/New/Hot/...`, trong khi cùng thao
tác trên VI/KR là `T.cả/Boom/Nón/...`; runner vì thế bấm vào nhóm khác và chưa
chứng minh được SKU `kr-item-1602075` có xuất hiện ở vị trí mua. `RC3-18` EN
tiếp tục giữ **BLOCKED (locale/category fixture)**, không quy kết lỗi debit/grant
cho server.

### GEAR-RENT expiry · current F6 candidate · 20/12/2026

`qa1220-gear-rent-expire-current-r7` đạt **GEAR-RENT PASS** trên server
candidate `qa1220-f6-candidate/BoomServer-Linux.tar.gz` SHA-256
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client VI
và fixture Schema 19 riêng. Lượt chạy kiểm tra runtime trước/sau: item thuê
`kr-item-1602075` có mặt trước khi đặt TTL ngắn, sau relogin không còn trong
usable projection, item vĩnh viễn `kr-item-1602076` vẫn còn, DB/account và
client B vẫn hoạt động. Report SHA-256
`aec0883642e7af36d782d2d6c3a0c1eeb0c639ed72e25f10e9006b617fb8220a`, raw
evidence tại `local/runs/qa1220-gear-rent-expire-current-r7/`.

Giới hạn lifecycle được ghi riêng trong `GEAR-RENT/1/lifecycle.json` và
`logout-forced-client.txt`: sau dialog thoát, `CA.exe` không tự kết thúc nên
runner phải đóng cưỡng bức client A để tiếp tục relogin. Đây là một dấu hiệu
lifecycle cần theo dõi, không được dùng để suy rộng thành PASS cho launcher
thoát tự nhiên hoặc Windows. Các lượt r1–r6 lỗi fixture/cleanup/audit vẫn giữ
nguyên làm lịch sử, không cộng vào PASS hiện tại.

### PLAZA-FISHING runtime · current F6 candidate · 20/12/2026

`qa1220-plaza-fishing-f6-current-r2` đạt **PLAZA-FISHING PASS** trên server
candidate `qa1220-f6-candidate/BoomServer-Linux.tar.gz` SHA-256
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`, client
VI từ gói F6 và fixture Schema 19 riêng. Runtime đã kiểm vào Pond1, cast,
bite, catch, cộng đúng `+500` Lucci, kéo thêm không tạo thưởng kép, trở về
lobby và relogin cùng DB vẫn giữ số dư. Report SHA-256
`866ddf6acea8ea52f6015f9cfc1fa06aed6f381b753d57cfcbf094613b369d81`, raw
evidence tại `local/runs/qa1220-plaza-fishing-f6-current-r2/`.

`lifecycle.json` ghi `forced_client_close=true`: CA.exe không tự kết thúc sau
exit dialog nên runner đóng client tạm thời để kiểm relogin. PASS này xác nhận
logic câu cá và persistence; chưa suy rộng sang peer view, hết hạn vật phẩm
câu cá hoặc launcher/Windows lifecycle.

### CUSTOM-MAP runtime · current F6 candidate · 20/12/2026

`qa1220-custom-map-f6-current-r3` đạt **CUSTOM-MAP PASS** trên server
candidate F6 (`qa1220-f6-candidate/BoomServer-Linux.tar.gz`, SHA-256
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`) và gói
client F6. Lượt chuẩn chạy với `KR_HEADLESS_NO_CEF=1`: tạo/sửa/lưu map, upload
và lưu store, mở lại map, đồng bộ hai client, vào trận, nhận đủ kết quả
`175/180` và quay về phòng. Report SHA-256
`4b29c019bc8829388a4ed86f81980b5df5bf3c03608b956f97c41a14a5bce977`, evidence
`custom-map-evidence.json` tại `local/runs/qa1220-custom-map-f6-current-r3/`.

Lượt r1 bị **FAIL_RUNTIME** do thiếu biến môi trường headless, khiến CEF làm
CA.exe crash trước publish; r2 đã upload được nhưng recipe cũ bỏ sót chuyển
`175→180` quá nhanh. Hai raw run vẫn giữ nguyên lịch sử, không cộng vào PASS.
Giới hạn còn lại: chưa kiểm EN/KO hoặc Windows; CEF headless phải tiếp tục dùng
cờ trên trong Wine/Xvfb.

### Monster/Boss multiplayer lifecycle regression · current archive · 20/12/2026

`qa1220-boss-guest-quit-current-r1` đạt **BOSS-GUEST-QUIT PASS**: khách rời
giữa Boss→Golem, chủ tiếp tục và nhận kết quả đúng, không roster chồng lấn hay
thưởng kép. Report SHA-256
`9e574d7ba84bc123ec400fedf35b00addb59c8ec21544a248d69b0e3696d3a60`, evidence
tại `local/runs/qa1220-boss-guest-quit-current-r1/`.

`qa1220-boss-host-quit-current-r1` đạt **BOSS-HOST-QUIT PASS**: chủ rời sau
chuỗi đánh Boss, khách tiếp tục xử lý Golem và nhận kết quả đúng; không có
roster chồng lấn hoặc thưởng kép. Report SHA-256
`ba67f33d5efefb1b3afb9ad29ff704da4bd7f29fd7e06d50b2bd479270e6e649`, evidence
tại `local/runs/qa1220-boss-host-quit-current-r1/`.

`qa1220-golem-guest-quit-current-r1` đạt **GOLEM-GUEST-QUIT PASS**: khi khách
rời MonGolem01, chủ vẫn đặt bom, nhận kết quả thua và settlement đúng một lần;
không có victory/reward sai. Report SHA-256
`3681f1c8f649cb1b8d0944324c1bfa983a8c1d233c345e5dc87d295b2b4fae1e`, evidence
tại `local/runs/qa1220-golem-guest-quit-current-r1/`.

`qa1220-golem-host-quit-current-r1` đạt **GOLEM-HOST-QUIT PASS**: sau khi chủ
phòng rời MonGolem01, khách vẫn đặt bom và nhận kết quả thua bình thường; không
có PvP victory hoặc thưởng sai. Report SHA-256
`40cbc19c098a67655515dcedd802e5b5cff21a0778e06c3f709510f55c1a05fe`, evidence
tại `local/runs/qa1220-golem-host-quit-current-r1/`.

`qa1220-boss-defeat-current-r1` đạt **BOSS-DEFEAT PASS**: hai client dọn
Boss, chuyển sang Golem, đặt bom tách nhau, nhận HELP marker/bảng thua và
settlement một lần không thưởng kép. Report SHA-256
`14e2f282069dd057c57c77a1dd405863599dd97a064286f82350651cf2646e61`, evidence
tại `local/runs/qa1220-boss-defeat-current-r1/`.

`qa1220-boss-timeout-current-r1` đạt **BOSS-TIMEOUT PASS**: hai client chạy
hết đồng hồ Boss, nhận kết quả thua và một settlement mỗi phía, rồi trở về
sảnh. Report SHA-256
`658a91853027f172ea5bbff473f7b2948ae6074c727ea677afb9293d87bdb7bd`, evidence
tại `local/runs/qa1220-boss-timeout-current-r1/`.

`qa1220-monster-timeout-snow-current-r1` đạt **SNOW-TIMEOUT PASS**: hai HUD
hết giờ, cả hai client nhận kết quả thua một lần, settlement/DB khớp và trở về
sảnh. Report SHA-256
`020a28d885505166e593a96bf1e54a63f4d45cb23415526230e8f10d271ec7d7`, evidence
tại `local/runs/qa1220-monster-timeout-snow-current-r1/`.

Lô `qa1220-monster-defeat-seal-turtle-current-r1` đạt **SEAL-DEFEAT PASS** và
**TURTLE-DEFEAT PASS**. Cả hai map đều kiểm hai phía đặt bom tách nhau, chết,
hiện bảng thua và settlement một lần không thưởng kép. Report SHA-256
`f533a4dedde6a082e9e320be5eb1a3e1caa61232dbcd1a15eb3bb7c1b4a83a59`, evidence
tại `local/runs/qa1220-monster-defeat-seal-turtle-current-r1/`.

`qa1220-monster-defeat-pen-current-r1` đạt **PEN-DEFEAT PASS**: hai client
chết do bom riêng, nhận bảng thua và settlement một lần trên MonPen01, không
phát sinh thưởng kép. Report SHA-256
`f363eb21707e885bf109dd54aaf63df0f287ef9ec8b37141ecb415d78bc03561`, evidence
tại `local/runs/qa1220-monster-defeat-pen-current-r1/`.

`qa1220-monster-defeat-snow-current-r1` đạt **SNOW-DEFEAT PASS**: hai phía
đặt bom tách nhau, nhận HELP marker, chết và hiện bảng thua; settlement/DB
chạy một lần không thưởng kép. Report SHA-256
`d2829d65e6f9161200d62b3385b3d4b4c313d0730f96b4a58ae9726396fb191b`, evidence
tại `local/runs/qa1220-monster-defeat-snow-current-r1/`.

`qa1220-monster-hit-snow-current-r1` đạt **SNOW-HIT PASS**: hai client thực
hiện đủ các hit thứ ba trên MonSnowBear07, số lần loại bỏ khớp packet `205`,
không tuyên bố thắng hay kiểm ảnh đếm quái. Report SHA-256
`c8ab7302b1fb3cb0707998c27b248c887595cf3415d800842db0c94b9aba3c02`, evidence
tại `local/runs/qa1220-monster-hit-snow-current-r1/`. Các ca Snow timeout,
defeat và column vẫn là các biến thể riêng chưa đóng.

Lượt retry `qa1220-monster-hit-turtle-current-r2` đạt **TURTLE-HIT PASS**:
hai MonTurtle01 bị loại trên cả hai stream, không phát sinh tuyên bố thắng hay
thưởng ngoài ca. Report SHA-256
`f15f1028eee5cb46afe083c27c58c4a9eabb87d3665cf54c919b941bc1fe781c`, evidence
tại `local/runs/qa1220-monster-hit-turtle-current-r2/`. Lượt r1 có một hit
nhưng người chơi chết trước khi hoàn tất và được giữ BLOCKED như bằng chứng
lịch sử; retry xác nhận chuỗi hợp lệ.

Lượt `qa1220-monster-hit-pen-seal-current-r2` chạy trong `unshare -Urn` với
server archive hiện tại, client VI và fixture Monster KR. `PEN-HIT` **PASS**:
đánh và loại bỏ bốn quái MonPen01 trên cả hai stream, không tuyên bố thắng và
không đổi thưởng ngoài ca. `SEAL-HIT` giữ **BLOCKED** vì ba lần đặt bom không
tạo được hit MonSeal01 khi cả hai người còn sống; bằng chứng cho thấy đặt bom
đã relay đúng nhưng `hits=[]`, không đủ để kết luận lỗi server hay luật quái.
Report SHA-256 `6fd176143679745a413fd2d30d5ebb5a9ebc88c460bfaa6d79fd9c0c8aefbff0`,
evidence tại `local/runs/qa1220-monster-hit-pen-seal-current-r2/`. Lượt r1 lỗi
fixture đường dẫn được giữ riêng.

### Forest02 / Forest14 multiplayer runtime · current archive · 20/12/2026

EN `qa1220-pvp-quit-en-current-r1` đạt **PVP-QUIT PASS** trên cùng archive:
host rời giữa trận, các phía còn lại nhận settlement/DB đúng và quay về sảnh;
UI/action window không có lỗi EN quan sát được. Report SHA-256
`f19d8e1c9ce324d28a78986faa3d5c8204357684b7acacfa7eee3c975f431714`, evidence
tại `local/runs/qa1220-pvp-quit-en-current-r1/`. Đây chỉ đóng biến thể quit
EN, không suy rộng sang drop/reconnect, Rank, Boss hoặc Windows.

KO `qa1220-pvp-quit-ko-current-r1` cũng đạt **PVP-QUIT PASS**: host rời giữa
trận, các client còn lại settlement/DB đúng và về sảnh. Report SHA-256
`268efde7d94933411968ae28e984ac71a7878c0adc86f34745933f4756233663`, evidence
tại `local/runs/qa1220-pvp-quit-ko-current-r1/`. Chỉ đóng quit KO; drop,
reconnect, Rank, Boss và Windows vẫn mở.

EN `PVP-FOUR-DROP` hiện **BLOCKED (oracle)**, không phải gameplay PASS/FAIL:
`qa1220-pvp-four-drop-en-current-r1` đã quan sát trận, host disconnect,
settlement và rejoin nhưng raw FAIL vì thiếu `host1`; các retry r2/r3/r4 lần
lượt thiếu `idle0`, `ready0`, `empty0`. Không dùng crop tự sinh để chấm PASS.
Các report raw được giữ tại `local/runs/qa1220-pvp-four-drop-en-current-r1..r4/`
(r4 SHA-256 `14fa36df240b06ef8cebe7cbc9746e009074ad72d7031258f222bf8e672f1b94`).
Cần bộ golden EN đầy đủ trước khi đóng nhánh drop EN; ca VI tương ứng đã PASS
ở các run độc lập trước.

Lượt `qa1220-pvp-forest02-14-current-r2` chạy trong `unshare -Urn` trên
server archive `qa1219-chardeco-server-patched.tar.gz` SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`, client
VI và fixture `four782-refs.json`. `PVP-FOREST02` và `CAPTAIN-FOREST14` đều
**PASS**: bốn client vào trận thật, action window, kết quả/settlement và DB
đều khớp, rồi trở về sảnh. Report SHA-256
`689b4928e63b1d4c5c085e49a365fb1d3a38cb9a6c52a1177d39c92bde2d1a3b`, evidence
tại `local/runs/qa1220-pvp-forest02-14-current-r2/`. Lượt r1 bị BLOCKED do
thiếu `unshare -Urn` được giữ nguyên; EN/KO, timeout, reconnect và Windows của
hai map vẫn chưa được suy rộng từ PASS VI này.

### Shop localized smoke · current archive · 20/12/2026

`qa1220-shop-open-en-current-r4` đạt **SHOP-OPEN PASS** trên server archive
hiện tại, client EN và fixture Shop EN có golden phù hợp: mở Shop, duyệt,
thoát và trở lại sảnh với UI/action window và DB hợp lệ. Report SHA-256
`a4cb8846190d6c1a639393a234def8c9a131646e85fc8f133862c985be782cc4`, evidence
tại `local/runs/qa1220-shop-open-en-current-r4/`. Các lượt r1/r3 dùng nhầm
refs Monster/pack refs và giữ raw FAIL; không cộng vào PASS. Đây chỉ là smoke
EN, chưa đóng danh mục, giá, sprite, mua–trang bị hay KO/Windows.

KO `qa1220-shop-open-ko-current-r1` giữ **BLOCKED (oracle)**: archive/gameplay
đã khởi động và CATALOG PASS nhưng golden KO hiện có không khớp vùng
`characters`, nên không chấm mù UI Shop. Report raw SHA-256
`c28433dc35e1749567ba3b7f117733835db4203d00fcf895719d32c128d87bae`, evidence
tại `local/runs/qa1220-shop-open-ko-current-r1/`; cần golden Shop KO đúng
build trước khi kết luận.

EN `RC3-18` chưa đóng được: `qa1220-shop-purchase-en-current-r1` quan sát Shop
và debit/giao diện nhưng dừng ở `boom_row`; retry r2 dùng refs khác lại dừng ở
`lobby`. Đây là fixture/golden không khớp SKU và layout hiện tại, chưa đủ bằng
chứng để gọi lỗi mua hàng. Raw report SHA-256 lần đầu
`8bab89bdbadfad02107d4f29299a416524a5073cea306cbaffac8b6521b6c652`, retry
`1e53b68ee12193d4759bd952ffa4756c29f95bbd937afcd10f82e1c5a95dc3b3`, evidence
tại `local/runs/qa1220-shop-purchase-en-current-r1/` và `...-r2/`.

### KO multiplayer PvP runtime · current gameplay archive · 20/12/2026

Lượt `qa1220-pvp-four-ko-current-r1` đã hoàn tất **PVP-FOUR PASS** trên
`qa1219-chardeco-server-patched.tar.gz` (server SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`) với
client KO và oracle KO candidate. Hai đội 2v2 trên Forest07 vào trận thật,
kiểm action window, kết quả/settlement và DB của bốn phía rồi trở về sảnh.
Report SHA-256 `365babb43c3042e631892ce0a6d084f18694dca698fe0f70d9902a498ede4f79`,
evidence tại `local/runs/qa1220-pvp-four-ko-current-r1/`. Đây là PASS hành vi
runtime KO; oracle `choose`/ảnh KO vẫn là candidate từ render KR, nên chưa đóng
nghiệm thu ảnh đa ngôn ngữ KO hoặc các biến thể drop, quit, timeout, Rank và
Windows.

### Independent multiplayer PvP regression · current gameplay archive · 20/12/2026

Lượt `qa1220-pvp-independent-r2` hoàn tất độc lập trong khi phiên F6 vẫn chạy,
trên server archive `qa1219-chardeco-server-patched.tar.gz` SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`, fixture
`qa1216-pvp-mp.json` SHA-256 `d8f4ea610e211f72540cd129fef0727b8cb53d81c11466d2ccbe197b94eba6c3`,
client VI `72da8be5ee640d50e4dfd737b6a8c7c050085d83d53d79387a1bb4d3e21e5790` và
pack `e2cd8ea55db6c5294132f6ab7c14f5adbc312e5ce4d6e635656a777c5756a4c6`.
`CATALOG`, `PVP-FOUR` và `PVP-REWARDS` đều **PASS**; hai ca PvP xác nhận
UI/action window và settlement/DB trên chuỗi multiplayer được fixture yêu cầu.
Report SHA-256 `bf174ec96d5273e077b9190da6aefac850dd058e796288faae37c6e18596a8ee`,
evidence tại `local/runs/qa1220-pvp-independent-r2/`. Đây là bằng chứng VI
trên archive hiện tại; chưa suy rộng sang draw/quit/drop, 6 ghế, Captain,
Rank, EN/KO, Windows hoặc toàn bộ map.

Lượt tiếp theo `qa1220-captain-independent-r1` dùng cùng archive/client và
fixture, chạy hai map đại diện cho Săn thủ lĩnh: `CAPTAIN-FOREST02` và
`CAPTAIN-FOREST14` đều **PASS** với UI/action window và settlement/DB khớp.
Report SHA-256 `2b3240fe1f2b732f14a3fa65c6a48c4540e9e5204110239f1f61a3828b05460f`,
evidence tại `local/runs/qa1220-captain-independent-r1/`. Đây là PASS runtime
VI cho hai map; các biến thể timeout, quit/drop, 6 ghế, chuyển đội trưởng,
EN/KO và Windows vẫn chưa được đóng.

`qa1220-pvp-draw-independent-r1` cũng **PASS** ca hòa PvP trên cùng archive,
fixture và client VI: UI/action window, hai phía và settlement/DB được runner
kiểm chứng. Report SHA-256 `8af543faa9740dc05bc29fd837c28746fdd0ee35f2a4902daaf52b5da6660281`,
evidence tại `local/runs/qa1220-pvp-draw-independent-r1/`. Đây chỉ đóng biến
thể hòa Forest07; timeout 120 giây, quit/drop, 6 ghế, Rank, EN/KO và Windows
vẫn chưa được đóng.

### Independent Monster/Boss runtime regression · current gameplay archive · 20/12/2026

Không chờ phiên F6 vote, lô gameplay độc lập đã chạy trên archive server `qa1219-chardeco-server-patched.tar.gz` SHA-256 `b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`, fixture `monster456.json`, client VI. Catalog đạt `373 map / 8.165 stock`.

- `qa1220-monster-independent-r2`: `BOMB-COLLIDE`, `BOMB-HOLD`, `GOLEM-MISS` **PASS**. Report SHA-256 `151b86424f46d3233d76eb25d0366dc9350a08008b07d3a75aa3a8b44c40fcee`; evidence tại `local/runs/qa1220-monster-independent-r2/`.
- `qa1220-boss-independent-r3`: `BOSS-WIN` và `PVE-BOSS` **PASS**. PVE-BOSS xác nhận 10 hit Boss, HP/result packet và chuyển sang Golem trên hai client. Report SHA-256 `e5c9a0c1abc0533eca34a94afe858304b8d2e429d23bf857509644f11e824cb3`; evidence tại `local/runs/qa1220-boss-independent-r3/`.

Lượt `qa1220-monster-independent-r1` bị BLOCKED do archive F6 tối giản thiếu `MonWarsBBR/MonGolem01`; lượt `qa1220-pve-boss-independent-r1/r2` giữ FAIL/BLOCKED S1 exit trước Ready. Các raw run được giữ riêng, không cộng vào verdict mới. `BOSS-GOLEM`, các roster Monster khác, timeout/quit/drop và EN/KO vẫn chưa kiểm trong lô này.

### Monster/PVE đa ngôn ngữ · candidate hiện tại · 20/12/2026

Lượt `qa1220-pve-mobs-en-current-r1` chạy trên server archive SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`, client EN
`533eb886fa64f1b2d6cb0c9d585601e61aadde6776e310545fa9aae1118aabc3`, đạt
**PVE-MOBS PASS**: hai client vào trận thật, spawn/AI, hit/removal hai phía,
đường thua có settlement và đường thắng đủ mục tiêu, thưởng và về sảnh. Report
SHA-256 `cb63540276a5b6ad15f0e97f6efe5161608302e8e3b958d2a4374e2d1ca75582`,
evidence tại `local/runs/qa1220-pve-mobs-en-current-r1/`.

KO lượt đầu `qa1220-pve-mobs-ko-current-r1` và retry `r2` giữ raw FAIL do
fixture trỏ golden `choose` tiếng Việt và crop toàn desktop, không phải lỗi game.
Sau khi tạo fixture oracle riêng, crop từ render KR 00967 trong run (`r3`),
`qa1220-pve-mobs-ko-current-r3` đạt **PVE-MOBS PASS** cùng chuỗi semantic trên;
report SHA-256 `c9bf497d62d7429e989afbaf636b33f862e6d7d600d0131e2c74c53e508c6c9b`,
evidence tại `local/runs/qa1220-pve-mobs-ko-current-r3/`. Golden `choose` KO
này là candidate lấy từ client KR để tháo blocker harness, chưa phải bộ golden
KO độc lập đầy đủ; vì vậy PASS này đóng hành vi gameplay KO, còn nghiệm thu ảnh
toàn màn hình KO và các mode khác vẫn mở.

Lượt `qa1220-pve-boss-en-current-r1` đạt **PVE-BOSS PASS** trên cùng server
archive và client EN: 10 lần đánh Boss, các mốc HP, packet kết quả và chuyển
Boss → Golem khớp ở cả hai client, sau đó settlement/lobby hoàn tất. Report
SHA-256 `dfb049d9c52105d2b023a0585a8b853ea21ea6b36bfb6bb77415ddaa148e3606`,
evidence tại `local/runs/qa1220-pve-boss-en-current-r1/`.

`qa1220-pve-boss-ko-current-r1` chạy cùng chuỗi trên KO oracle candidate và
cũng đạt **PVE-BOSS PASS**; 10 hit, HP/result và chuyển stage khớp hai phía.
Report SHA-256 `9151df28355a748b39790e22bc57db312d1ac51b5034ef8722161722178feaf7`,
evidence tại `local/runs/qa1220-pve-boss-ko-current-r1/`. Giới hạn golden KO
candidate và các mode/lifecycle khác vẫn giữ nguyên như mục trên.

### Independent Shop smoke · current gameplay archive · 20/12/2026

Lượt `qa1220-shop-independent-r1` dùng archive hiện tại và fixture Shop
`qa1218-shop-exact-current.json`, client VI. `CATALOG`, `SHOP-OPEN` và `RC3-18`
(mua một món, kiểm debit/grant và mở lại túi) đều **PASS** với UI/action window
và DB. Report SHA-256
`a889b79e31ca8813b364e065ac7ab78c9f780633066ce555d50f5e69415652fb`, evidence
tại `local/runs/qa1220-shop-independent-r1/`. `GEAR-CYCLE` giữ **BLOCKED** vì
fixture private chưa khai báo SKU/slot/crop golden cho chuỗi đeo–chơi–tháo;
không suy PASS từ hai ca Shop.

Hai ca Shop/túi bổ sung trên archive hiện tại cũng đạt **PASS**:
`qa1220-shop-full-independent-r1` kiểm từ chối khi túi đầy/thiếu Xu, không
phát sinh mutation (report SHA-256
`f323b8ab76a2c7d546ff8d17175e1939eaae1cf720d2d01085f9c9f762df3783`), còn
`qa1220-bag-expand-independent-r1` kiểm mở rộng 1/5/10 trang và giới hạn 40
trang (report SHA-256
`06c89e1200e06e3c6bdf7f9d12add2351b903b2656684c46d900b6c0b0fad36a`).
Evidence tương ứng nằm trong hai thư mục `local/runs/` cùng tên; đây vẫn là
kiểm runtime VI trên archive này, chưa suy rộng toàn bộ catalog hay EN/KO.

`qa1220-level-expired-independent-r1` đạt **LEVEL-EXPIRED PASS**: vật phẩm
1600040 hết hạn không còn làm lệch huy hiệu phòng trên cả hai client. Report
SHA-256 `68323a9c1396031127c3142dc9e94a9e75f2a3c345f15224deb41cdf53693836`,
evidence tại `local/runs/qa1220-level-expired-independent-r1/`. `GE-BUG-015`
trong cùng run vẫn **BLOCKED** vì cần fixture kiểm soát riêng cho mốc level
16/31 và thời điểm +15; raw verdict được giữ nguyên, không suy từ ca hết hạn.

Đã gỡ blocker fixture của `GEAR-CYCLE`: `qa1220-gear-cycle-independent-r1`
chạy ba lớp CharDeco (`glasses`, `wing`, `motionblur`) trên archive hiện tại,
đối chiếu golden KR-00967 và góc nhìn peer. Cả đeo, tháo, khôi phục inventory /
equipment, không đổi cash và điểm ảnh đều **PASS** (scores `1.0`, `1.0`,
`0.992`). Report SHA-256
`1cfa74026d6125b40347fdc6347dde96904224764f4fdb14c49d460f15e43d69`, fixture
SHA-256 `91b2e030c45741215e1f5da89241404154275f8f8c91397f00df3d6ea50aecae`,
evidence tại `local/runs/qa1220-gear-cycle-independent-r1/`. PASS này đóng ba
lớp CharDeco đã có golden; nón, áo, boom, thuê và toàn bộ catalog vẫn cần ca
riêng.

Lô sáu người đã mở rộng coverage multiplayer trên cùng archive/client VI:
`qa1220-pvp-six-independent-r1` **PASS** ba đội, sáu kết quả, nhãn và khoản
thưởng khớp (report SHA-256
`7d1dc24c541eb263a62ced7dcd4ea1695ceddc98b62442d58a08621441888267`), và
`qa1220-captain-six-independent-r1` **PASS** sau khi hai đội trưởng bị loại,
sáu màn hình và toàn bộ khoản thưởng khớp (report SHA-256
`238a07b477fefea5f70f5f14447ada0a868a9fdc736b8bcaecb2064519213c8c`).
Evidence nằm trong hai thư mục `local/runs/` tương ứng. Các biến thể idle,
contact, timeout, quit/drop, EN/KO và Windows vẫn chưa được suy PASS.

Hai biến thể edge của Săn thủ lĩnh 6 ghế cũng đạt **PASS** trong
`qa1220-captain-six-edge-independent-r1`: `CAPTAIN-SIX-IDLE` giữ đúng sáu nhãn
và khoản thưởng khi chỉ hai đội trưởng bị loại; `CAPTAIN-SIX-CONTACT` hủy đúng
placement của đội trưởng đã bị loại và settlement chỉ chạy một lần. Report
SHA-256 `272ea3ecb10db34a5e8df4a892bcacdb0b2bff56742b7cb39594194149e9c211`,
evidence tại `local/runs/qa1220-captain-six-edge-independent-r1/`. Timeout,
quit/drop, reconnect, EN/KO và Windows vẫn chưa được đóng.

Lifecycle rời trận đã được kiểm thêm trong `qa1220-quit-independent-r1`:
`PVP-QUIT` và `CAPTAIN-QUIT` đều **PASS**, xác nhận UI/action window và
settlement/DB khi host rời giữa trận. Report SHA-256
`434215a6c80de8d7fbe7271b300e4b1efe5f8ac09f90b3e0143f9eda6feb0b13`, evidence
tại `local/runs/qa1220-quit-independent-r1/`. Đây chưa đóng các nhánh
host-drop, guest-drop, reconnect hoặc timeout.

Lượt `qa1220-drop-independent-r1` đã đóng thêm hai nhánh host-drop 2v2:
`PVP-FOUR-DROP` và `CAPTAIN-FOUR-DROP` đều **PASS**, gồm action window,
settlement/DB và same-room rejoin theo recipe. Report SHA-256
`565d183f981b10923f7c60848b5f6b0b1930e340edf8b49ed147195a25002472`, evidence
tại `local/runs/qa1220-drop-independent-r1/`. Guest-drop, reconnect Internet,
timeout, EN/KO và Windows vẫn chưa được đóng.

Lượt `qa1220-room-drop-timeout-independent-r1` đạt **PASS** cho
`ROOM-HOST-DROP`, `PVP-STALEMATE` và `CAPTAIN-STALEMATE`: host rời phòng sau
Ready được xử lý sạch, hai chế độ hòa hết giờ giữ đúng nhãn/khoản thưởng và
DB. Report SHA-256 `b877306bb38f6a707b66c1d1099b267bc07063d01cb125a326ffa05ff01d297b`,
evidence tại `local/runs/qa1220-room-drop-timeout-independent-r1/`. Đây là
runtime VI trên archive hiện tại; guest-drop, reconnect Internet, timeout các
map khác, EN/KO và Windows vẫn chưa được đóng.


### F6-12 CCFesta runtime + KR promotion boundary · current candidate · 20/12/2026

Lượt hồi quy độc lập `qa1220-priority-contract-current-r1` trên HEAD
`ff64a137` chạy sau khi tích hợp F6-12 và đạt **8/8 PASS** cho
`f6_matchmaking_tournament` (Rank/Siêu cấp, settlement, ELO, nhánh Giải đấu,
sidecar persistence và phân tách opcode). Đây là kiểm server/Rust tĩnh có khóa
Cargo; không thay thế trận Wine hai phía, UI, EN/KO hoặc reconnect runtime.
Không có tiến trình F6 nào giữ khóa trong checkout này, nên QA runtime chính có
thể tiếp tục song song mà không chờ session F6. Các bằng chứng runtime khác hash
vẫn giữ nguyên trạng thái và không được cộng chéo.

Runtime r2/r4 trên gói VI `0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1` và server r15 đã chứng minh một trận thật: cả host/bot có `121 → 196 → 159 → 175 → 180`, map `CustomMap15x13`, DB 85→100 điểm, +1 vé, relogin giữ dữ liệu. r4 giữ bằng chứng FAIL vì client hiển thị hạng 8→7 nhưng server cũ trả mã 1→2; `qa1220-festa-promotion-r5` đã PASS trên candidate sửa, report SHA-256 `69ef945a3626b69f0df1be4b493a6560faba6cc0401b7b6c8213964796bdcfee`.

IDA KR 00967 SHA `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b` xác nhận mốc điểm bắt đầu `0,2,10,100,250,450,720,1050,1500,2250`, nên 85→100 phải mã 3→4. Bản sửa `06527e3f` sửa bảng mốc, tự hiệu chỉnh grade cũ từ points và thêm unit regression. `F6-12` đã PASS cho chuỗi trận thua, hạng 3→4, vé và relogin trên VI; vote đã PASS ở runtime offline adapter theo CP484. Thắng, EN/KO, client KR nguyên bản không patch và toàn bộ danh mục vẫn chưa kiểm; các giới hạn này không chặn đường wire/DB đã chứng minh.

F6 branch commit `e940e213` (bao gồm `a5719b2c` và CP484) đã được merge vào
nhánh QA hiện tại (`d1b9cdcf`). Commit mới hoãn launcher/web vote cộng đồng sau
Open Beta, không mở thêm scope trong giai đoạn nghiệm thu hiện tại.
Regression Rust trên nhánh QA hiện tại cũng đạt `f6_12_ccfesta…` **1/1 PASS**
(`qa1220-f6-rust-regression-r1`); test xác nhận schedule, vote/change và
persist điểm qua reopen.
Checkpoint `CP484` và run `local/f6-festa-vote-step2f` cung cấp **PASS giao dịch
offline có kiểm soát**: bản sao CA.exe phát `268/16`, nhận `666/37`, ghi
`f6_ccfesta_votes(map_id=900001)`, trừ vé `kr-item-991020` `2→1` và relogin
giữ vote. Adapter có hash/byte rollback riêng và không sửa client nguồn hay
server production. PASS này đóng đường wire/DB trên bản sao adapter; việc xác
nhận client KR nguyên bản không patch, Windows và các biến thể vote khác là
phạm vi chưa kiểm, không phải blocker của F6-12 offline.

T1 cuối `qa1220-t1-final-r2` đạt **PASS toàn bộ**: `CATALOG` 373 map / 8.165
stock, `L10N` UI limits và `RUST` 46 test server. Report SHA-256
`47ff6fca1500f2bebf88f46eef00665902480ed6d8d9760a2b8a5b172841a66c`.
Lượt r1 giữ FAIL L10N vì 58 key F6 mới bị đặt nhầm ở override catalog và một
chuỗi EN chứa `&`; đã chuyển các key vào `extra_keys` theo pipeline đóng gói,
đổi câu thành “and”, rồi chạy lại linter và unit `test_pha_d_build_l10n_pack`
17/17 PASS. Đây là sửa pipeline localization, không suy ra PASS runtime UI.

Lượt `qa1220-transfer-independent-r2` đạt **PASS** cho `CAPTAIN-TRANSFER`,
`PVP-RETEAM` và `CAPTAIN-RETEAM`, xác nhận chuyển đội/đội trưởng, reset Ready,
chơi lại và settlement/DB đúng một lần. Report SHA-256
`c3817045c5c461632daba457648a818de53354f92fddcec531efe045e88bc658`, evidence
tại `local/runs/qa1220-transfer-independent-r2/`. Lượt r1 bị lỗi tham số đường
dẫn fixture và được giữ riêng, không tính vào verdict.

Lượt `qa1220-transfer-drop-independent-r1` đạt **PASS** cho
`CAPTAIN-TRANSFER-DROP`, `CAPTAIN-HOST-DROP` và `PVP-HOST-DROP`: transfer sau
disconnect, host rời trận, thắng một lần, rejoin cùng phòng và không thưởng kép
đều được kiểm trên DB/UI. Report SHA-256
`99cbe69e3582ba3e43023620c9ddc850d3f56c6bb97e1eed27d9a3955cd27fe1`, evidence
tại `local/runs/qa1220-transfer-drop-independent-r1/`. Đây là runtime VI trên
archive hiện tại; guest-drop Internet thật, timeout map khác, EN/KO và Windows
vẫn chưa được đóng.

`qa1220-forest12-time-independent-r1` đạt **PASS** cho
`PVP-TIME-FOREST12` và `CAPTAIN-TIME-FOREST12`: hai mode hòa hết giờ trên
Forest12, UI/action window và khoản thưởng/DB khớp. Report SHA-256
`8f4be5b321a329b9db24995da5863fd3574013a263e1b60a5c78812a9d9c1a78`, evidence
tại `local/runs/qa1220-forest12-time-independent-r1/`. Các biến thể thắng/thua,
drop/reconnect, EN/KO và Windows của Forest12 vẫn chưa được đóng.

### GE-BUG-012 Bomb295/Bomb310 runtime regression · candidate mới · 20/12/2026

Sau bản sửa `0697645c`, đã build candidate riêng
`local/runs/qa1226-bomb295-fix/BoomServer-Linux.tar.gz` (SHA-256
`4f7dc39bc5c0bb57b7cbcb39ed60b5b7d19816a8a2079042199aa3c5a4b6c8d8`, manifest
`385425bc53f671b6ad0e33e004bb8e2b4e71450d48a7990e7a716351668dc631`). Lượt
`qa1226-bomb295-runtime-r3` chạy Wine dưới `unshare -Urn`, fixture
`bomb562.json`, client VI và CharTE KR 00967: **CATALOG PASS**, **GE-BUG-012
PASS** trong 78,66 giây. Cả Bomb295 và Bomb310 đều được nhận đúng icon,
đăng ký, gắn/tháo, đặt trong `MonGolem01`, rồi relaunch/kiểm lại; điểm ảnh
đặt bom lần lượt chọn đúng mẫu (295: `0.346` so `310: 0.015`; 310: `0.392`
so `295: 0.019`). DB sau lượt trở về đúng cash, inventory và `equipped=[]`.
Bằng chứng đầy đủ ở `local/runs/qa1226-bomb295-runtime-r3/GE-BUG-012/1/`.
Ca trước `qa1226-bomb295-runtime` vẫn giữ `BLOCKED` do thiếu namespace và
không được cộng vào PASS mới.

### GE-BUG-012 Bomb index mapping · code fix verified · 19/12/2026

Đã sửa `kr-wire::kr00967::f4_shop_mypage::stock_bomb_index`: icon số
`Item/BombNNN` và `Icon/BombNNN` nay giữ suffix `1..=737`, theo danh mục
`CharTE` KR 00967 (594 icon, lớn nhất 737). Vì vậy các mã có bằng chứng thật
như Bomb295 và Bomb310 không còn rơi về fallback `item_id % 60`. Test đơn vị
`stock_bomb_index_requires_known_art_and_a_numeric_suffix` và toàn bộ nhóm
`f4_shop_mypage` đạt **21/21 PASS**; kiểm tra service
`loaded_shop_ssi1_catalog_builds_sys_item_51_and_skips_stubs` đạt **1/1 PASS**.
Đây là PASS code/static trên HEAD, chưa thay thế lượt Wine mua → trang bị →
đặt bom cho mọi SKU và chưa suy rộng sang các alias `Item/Bomb` không có số.

### RANKED-SUPER runtime regression · candidate 100 ms · 19/12/2026

Lượt `qa1225-ranked-lifecycle-current-r1` chạy lại trên server archive
`qa1219-chardeco-server-patched.tar.gz` (SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`), client
VI 100 ms `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`
và fixture Rank `rank-candidate-100-rank55.sqlite` (SHA-256
`f170da22d9fdaa525e5e1ff41654e4656de68f4440cfead0605f0b525feb036d`). Ca đã
mở đúng bảng `Cao thủ Boom`, tạo phòng ghép, Ready, vào trận thật, nhận
`S→C 175` ở cả hai stream, kết thúc một vòng, đóng kết quả sớm và nhận
`S→C 180` trở lại sảnh. Sidecar ghi đúng một lịch sử và cập nhật rating một
lần; không có stream đóng bất thường, văng client hoặc thưởng kép. Ảnh,
actions, packet events và sidecar ở
`local/runs/qa1225-ranked-lifecycle-current-r1/runtime-early-exit/`.

`RANKED-SUPER` được nâng lên **PASS_CORE** cho lifecycle thắng/thua một vòng
trên candidate 100 ms. Chưa suy rộng sang promotion/champion/mùa, ghép nhiều
người thật, EN/KO hoặc Windows. Lượt thử trước dùng tọa độ mở Rank sai nên
timeout ở danh sách phòng; raw run được giữ riêng và không tính vào verdict.

### Shop/item static regression trên HEAD · 19/12/2026

Đã chạy lại `kr-service::loaded_shop_ssi1_catalog_builds_sys_item_51_and_skips_stubs`
**1/1 PASS** và nhóm `kr-wire::f4_shop_mypage` **21/21 PASS**. Bằng chứng xác
nhận selector Nền/Cờ/Sàn `[1,4,6,7]`, mapping Dragoni `150151 → PetType 4`,
Áo/Nón, CharDeco và ba mã mở rộng túi trên HEAD hiện tại. Đây là kiểm dữ
liệu/wire và không thay thế kiểm ảnh hoặc mua–trang bị runtime. `GE-BUG-011`
vẫn BLOCKED đúng theo hành vi KR: card Dragoni ở Featured/Draw không có offer
hay giá để phát sinh giao dịch.

### GE-BUG-013 CharDeco golden KR và hồi quy · 19/12/2026

Đã tạo golden độc lập từ asset nguyên bản `CharTE` của client `KR-00967`, không
dùng ảnh LANBoom: `Icon/CharDeco_A0126icon` (kính),
`Icon/CharDeco_E0001icon` (cánh) và `Icon/CharDeco_I0004Icon` (MotionBlur; SSI1 `field_80=4`, không dùng I0003).
Manifest có hash `CharTE.idx/idd`, hash từng PNG, kích thước và nguồn tại
`docs/evidence/content/ge-bug-013-golden.json`; crop runtime chỉ nằm trong
`local/golden-evidence/ge-bug-013/`.

`qa1225-chardeco-cycle-r23` chạy trên server archive
`qa1219-chardeco-server-patched.tar.gz` (SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`), client
100 ms VI `95d41156…`, fixture package-matched và đúng `--kr` directory:
CATALOG PASS; equip/remove cả ba lớp, packet commit sau đóng MyPage, DB khôi
phục, local/peer capture và golden manifest đều PASS. Đối chiếu pixel bag icon đạt kính `1.0`, cánh `1.0`, MotionBlur `0.992`;
lượt r22 dùng nhầm golden I0003 và giữ FAIL lịch sử, sau đó sửa theo SSI1
`field_80=4` sang I0004 rồi r23 PASS. Đây là PASS hiện tại của
`GE-BUG-013` trên candidate 100 ms; không xóa hoặc cộng thay thế các raw FAIL/
BLOCKED `r1`–`r20`, cũng không suy rộng sang EN/KO/Windows.

Runner hiện ghim manifest vào asset KR và ghi `exception.txt` khi một ca bị
BLOCKED do hạ tầng để chẩn đoán không nhầm với lỗi game. Blocker Shop còn lại
là `GE-BUG-011` (Dragoni chưa có offer/giá trong Featured/Draw); `GEAR-RENT`
đã đạt PASS_CORE cho projection/equip hết hạn, còn visual badge/countdown và
peer view cần bằng chứng riêng.

### PLAZA-FISHING runtime hoàn tất · 19/12/2026

Lượt regression cuối `qa1225-plaza-fishing-regression-r12` đạt **PASS** trên server archive
`qa1219-chardeco-server-patched.tar.gz` (SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`), client
VI SHA-256 `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`.
Wine đã vào Pond1, cast 664, nhận bite 651, bắt cá và cộng đúng `+500 Lucci`;
pull lặp không tạo reward thứ hai. Sau đó client quay sảnh, logout, relaunch
và login lại cùng DB; Lucci vẫn `1840700`. Event dùng trong archive là
`native_tls_plaza_fishing_*` (legacy telemetry); telemetry C4 mới trong source
đã có unit check nhưng chưa được đóng gói vào archive này, nên không suy ra
đây là bằng chứng C4 telemetry mới. Ảnh, log, DB snapshot và report giữ tại
`local/runs/qa1225-plaza-fishing-regression-r12/` (lượt r11 trước đó cũng PASS
với cùng chuỗi và được giữ nguyên).

Các lượt r1–r10 vẫn giữ nguyên provenance (harness/config FAIL, BLOCKED hoặc
relogin flaky), không cộng trùng và không xóa khỏi lịch sử. `PLAZA-FISHING`
được nâng từ `PASS_CORE / PERSISTENCE_BLOCKED` lên PASS chỉ trên build/archive
nêu trên. Nhóm ưu tiên kế tiếp: multiplayer PvP, Monster, Boss, Rank/Super,
Tournament, Plaza/Creative Map; Shop/item chỉ mở sau khi lô gameplay này ổn.

### Shop/item handoff sau lô gameplay · 19/12/2026

Các ca Shop đã có bằng chứng runtime candidate hiện hành: `SHOP-OPEN`,
`BAG-OPEN`, `RC3-18` mua/equip, `SHOP-FULL`, `BAG-EXPAND`, `GE-BUG-010`,
`GE-BUG-014`, `GEAR-PEER` và `RC3-16-17` visual VI. Regression mới
`qa1225-shop-visual-regression-r1` đạt `CATALOG PASS` và `RC3-16-17 PASS` trên
cùng archive/hash với fishing; ảnh Shop, item, tooltip và account invariant giữ
tại run. Chưa suy rộng PASS cho toàn bộ 8.165 stock.

Ca còn mở: `GE-BUG-011` (`Dragoni`) bị BLOCKED vì Featured/Draw không có
offer/giá nên client không phát purchase dialog; cần fixture/offer đúng luật
trước khi sửa. `GE-BUG-013` còn FAIL harness ở thao tác tháo MotionBlur/Cánh,
trong khi regression Rust và các lượt gắn đã xác nhận native slot; cần fixture
tọa độ/golden ba lớp. Thuê/hết hạn và ID/Cờ/Nền/Sàn phía peer vẫn cần lô riêng.

T1 hiện tại `qa1225-t1-current-r2` đạt `CATALOG PASS` (373 map, 8.165 stock),
`L10N PASS` và `RUST PASS` 46 test trên cùng archive; lượt r1 thiếu `--server`
được giữ như lỗi tham số, không tính vào baseline.

### Priority-mode focused regression · 19/12/2026

Trên HEAD `82ba4f62`, bộ hồi quy state/packet đạt `RANKED-SUPER` và
`TOURNAMENT-BRACKET` **8/8 PASS**, Monster/Boss stage-clear **5/5 PASS**, và
Fishing state/idempotency **1/1 PASS**. Đây là kiểm server/Rust hiện tại;
không thay thế bằng chứng Wine trận thật, visual hoặc relogin và không nâng
coverage runtime còn mở.

### QA runner integrity follow-up · 19/12/2026

`PLAZA-FISHING` vẫn giữ `PASS_CORE / PERSISTENCE_BLOCKED`: các lượt hiện tại
đã chứng minh cast → bite → catch, cộng đúng 500 Lucci và không thưởng kép;
chưa có logout/relogin thành công sau khi rời Pond. Runner Wine hiện chủ động
trả `BLOCKED` cho recipe này thay vì dùng generic lobby walk, để không tạo
`PASS` giả khi chưa quan sát opcode 664/651 và relogin trên cùng DB. Bằng chứng
runtime hiện tại nằm ở `local/runs/qa1219-plaza-fishing-persistence-r1/`;
không thay đổi hay kế thừa các kết quả lịch sử.

### Regression Rust cho nhóm mode ưu tiên · 19/12/2026

Sau lô runtime candidate, chạy lại regression theo nhóm nghiệp vụ với Cargo
cache dùng chung và khóa build: `f6_matchmaking_tournament::tests::` đạt **7/7**
(ghép rank, settlement, ELO và toàn bộ QF/SF/Final tournament);
`room_io::stage_clear_tests::` đạt **5/5** (roster Monster, chuyển stage, chết,
Boss kill và `175 → 180`); probe Custom Map `268 → F7` đạt **1/1**. Đây là
bằng chứng state/packet/unit trên build hiện tại, không thay thế các trận Wine
đã ghim và không nâng các ca runtime còn `PASS_CORE`, `OBSERVED` hoặc
`BLOCKED`.

Invariant câu cá được bổ sung vào
`plaza_fishing::tests::plaza_fishing_cast_bite_and_pull_earns_lucci` và đạt
**PASS**: sau `tag 8` thành công, `PullRod` lặp trả `tag 2`, không tạo catch
mới và không cộng Lucci. Đây chỉ đóng chống thưởng kép ở state machine;
`PLAZA-FISHING` vẫn `PASS_CORE / PERSISTENCE_BLOCKED` vì chưa có lượt relogin
thành công sau khi rời Pond.

### GOLEM-LANE-HOST regression sau CharDeco · candidate 100 ms · 19/12/2026

Lượt `qa1219-golem-lane-host-after-chardeco-r2` chạy lại bằng server archive
`local/runs/qa1219-chardeco-server-patched.tar.gz` (SHA-256
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`) và fixture
`qa1218-golem-100-current.json`. `CATALOG` đạt PASS (373 map, 8.165 stock);
`GOLEM-LANE-HOST` đạt PASS sau 105,63 giây: một Golem bị loại, chỉ survivor
được handover sang client B, B đặt bom và settlement kết thúc đúng. Evidence,
`qa_report.json` và `proof_sheet.png` nằm tại
`local/runs/qa1219-golem-lane-host-after-chardeco-r2/`; không thay thế hay cộng
chéo các FAIL/BLOCKED lịch sử hoặc baseline RC2/RC3/RC4.

### GOLEM-SYNC P0 · candidate 100 ms · 19/12/2026

Lượt `qa1219-golem-sync-after-chardeco` chạy bằng server archive
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076` và client
100 ms fixture package-matched. Hai client vào `MonGolem01`, kiểm chuyển động
Golem, relay hai phía, mất relay trong ca điều khiển, quay sảnh và DB; kết quả
`CATALOG PASS`, `GOLEM-SYNC PASS` (72.07 giây). Evidence/report nằm tại
`local/runs/qa1219-golem-sync-after-chardeco/`; đây là bằng chứng runtime P0 mới,
không cộng chéo baseline RC2/RC3/RC4.

Lượt kế tiếp `qa1219-boss-golem-after-chardeco` dùng cùng server/client và đạt
`CATALOG PASS`, `BOSS-GOLEM PASS` trong 131.89 giây: mười hit trên
`MonWarsBBR`, Golem chuyển stage và relay trên hai client, rồi quay sảnh/DB
đúng. Evidence/report nằm tại `local/runs/qa1219-boss-golem-after-chardeco/`.
Đây là pass P0 cho chuỗi Boss-Golem cụ thể; các ca thắng/thua, quit/drop và
map boss khác vẫn phải kiểm riêng.

Lượt `qa1219-pve-mobs-after-chardeco` đạt `CATALOG PASS`, `PVE-MOBS PASS` sau
288.36 giây: spawn/AI, sát thương đồng bộ, nhánh thắng và thua của
`MonGolem01`/monster được kiểm trên hai client, kết quả và về sảnh đúng.
Evidence/report nằm tại `local/runs/qa1219-pve-mobs-after-chardeco/`. Đây là
ca Monster P0 cụ thể; các roster Snow/Pen/Seal/Turtle và timeout/quit vẫn mở.

Ca `qa1219-pve-boss-after-chardeco` lần đầu bị BLOCKED vì fixture cũ thiếu
`preview_MonWarsBBR`; lượt raw đó được giữ nguyên. Sau khi gắn bộ refs
`monster456` package-matched, `qa1219-pve-boss-after-chardeco-r2` đạt
`CATALOG PASS`, `PVE-BOSS PASS`: mười hit Boss, HP/result packets và chuyển
Golem khớp trên hai client. Evidence/report nằm tại
`local/runs/qa1219-pve-boss-after-chardeco-r2/`. Các nhánh Boss defeat/quit/drop
và map Boss khác chưa được đóng.

Lượt `qa1219-pvp-forest02-after-chardeco` đạt `CATALOG PASS`,
`PVP-FOREST02 PASS`: hai client chọn đúng Forest02, action window, UI map và
settlement/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-forest02-after-chardeco/`; các biến thể PvP draw, quit,
drop, 4/6 ghế, Forest07/12/14 và Rank vẫn phải kiểm riêng.

Lượt `qa1219-captain-forest02-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-FOREST02 PASS`: Săn thủ lĩnh Forest02 xử lý loại đội trưởng, action
window, settlement và DB đúng trên hai client. Evidence/report nằm tại
`local/runs/qa1219-captain-forest02-after-chardeco/`; Captain timeout, transfer,
drop, 6 ghế và EN/KO vẫn mở.

Lượt `qa1219-pvp-forest14-after-chardeco` đạt `CATALOG PASS`,
`PVP-FOREST14 PASS`: bốn client chọn đúng Forest14, hoàn tất loại đội, action
window và settlement/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-forest14-after-chardeco/`; Captain Forest14, timeout,
drop và EN/KO vẫn mở.

Lượt `qa1219-captain-forest14-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-FOREST14 PASS`: Săn thủ lĩnh Forest14 xử lý loại đội, action window và
settlement/DB khớp trên hai client. Evidence/report nằm tại
`local/runs/qa1219-captain-forest14-after-chardeco/`; timeout, transfer/drop,
6 ghế và EN/KO vẫn mở.

Lượt `qa1219-pvp-forest12-after-chardeco` đạt `CATALOG PASS`,
`PVP-FOREST12 PASS`: hai client chọn đúng Forest12, action window, UI map và
settlement/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-forest12-after-chardeco/`; draw, quit/drop, 4/6 ghế và
EN/KO vẫn mở.

Lượt `qa1219-captain-forest12-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-FOREST12 PASS`: Săn thủ lĩnh Forest12 kiểm loại thành viên/đội trưởng,
action window và settlement/DB đúng trên hai client. Evidence/report nằm tại
`local/runs/qa1219-captain-forest12-after-chardeco/`; timeout, transfer/drop,
6 ghế và EN/KO vẫn mở.

Lượt `qa1219-pvp-quit-after-chardeco` đạt `CATALOG PASS`, `PVP-QUIT PASS`:
PvP 2v2 xử lý host thoát khi đồng đội còn sống, chỉ chốt round sau loại cuối,
action window, settlement và DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-quit-after-chardeco/`; quit Captain, host/guest drop,
rejoin và các biến thể 4/6 ghế vẫn mở.

Lượt `qa1219-captain-quit-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-QUIT PASS`: Captain 2v2 rời trận khi đồng đội còn sống, ba kết quả và
thanh toán được phát đúng một lần, action window/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-captain-quit-after-chardeco/`; Captain drop, rejoin và 6 ghế
vẫn mở.

Lượt `qa1219-pvp-draw-after-chardeco` đạt `CATALOG PASS`, `PVP-DRAW PASS`:
hai phía bị loại cùng lúc, hai lượt hòa, bốn nhãn HÒA và settlement đúng một
lần trên UI/action window/DB. Evidence/report nằm tại
`local/runs/qa1219-pvp-draw-after-chardeco/`; draw đa map, Captain draw và
disconnect trong lúc hòa vẫn mở.

Lượt `qa1219-pvp-host-drop-after-chardeco` đạt `CATALOG PASS`,
`PVP-HOST-DROP PASS`: host mất kết nối trong PvP, khách thắng đúng một lần,
host vào lại cùng phòng nhưng không nhận Ready/reward lần hai; UI/action
window/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-host-drop-after-chardeco/`; guest drop, 2v2/4v4/6 ghế
và reconnect giữa các pha vẫn mở.

Lượt `qa1219-captain-host-drop-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-HOST-DROP PASS`: Captain 1v1 mất host, khách thắng đúng một lần,
host đăng nhập lại cùng phòng nhưng không nhận Ready/reward; UI/action
window/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-captain-host-drop-after-chardeco/`; Captain transfer-drop,
4/6 ghế và reconnect giữa pha vẫn mở.

Lượt `qa1219-pvp-four-drop-after-chardeco` đạt `CATALOG PASS`,
`PVP-FOUR-DROP PASS`: PvP 2v2 giữ round hoạt động sau host disconnect, phát ba
kết quả và settlement đúng, rồi cho rejoin cùng phòng; UI/action window/DB khớp.
Evidence/report nằm tại `local/runs/qa1219-pvp-four-drop-after-chardeco/`;
Captain transfer-drop và các biến thể 6 ghế vẫn mở.

Lượt `qa1219-captain-transfer-drop-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-TRANSFER-DROP PASS`: sau khi hạ Captain và host rớt kết nối, credit
chuyển đúng, rematch không kết thúc sai khi đồng đội còn sống, rejoin và
settlement/UI/action window/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-captain-transfer-drop-after-chardeco/`; Captain host-drop
6 ghế và EN/KO vẫn mở.

Lượt `qa1219-pvp-rewards-after-chardeco` đạt `CATALOG PASS`,
`PVP-REWARDS PASS`: hai ván PvP liên tiếp, mỗi kết quả đối chiếu cùng receipt,
thưởng/UI/DB đúng một lần và không mutation chéo. Evidence/report nằm tại
`local/runs/qa1219-pvp-rewards-after-chardeco/`; các nhánh thua/hòa/quit và
thưởng Captain/PvE vẫn phải kiểm riêng.

Lượt `qa1219-pvp-six-after-chardeco` đạt `CATALOG PASS`, `PVP-SIX PASS`: ba
đội 2v2v2 hoàn tất trên Forest07, sáu bảng kết quả/nhãn và thanh toán khớp.
Evidence/report nằm tại `local/runs/qa1219-pvp-six-after-chardeco/`; Captain
SIX, contact/idle, màu đội và EN/KO vẫn mở.

`qa1219-captain-six-after-chardeco` và `qa1219-captain-six-idle-after-chardeco`
đều giữ raw **FAIL** do harness `no game window` trước khi vào trận; không có
bằng chứng để kết luận luật Captain-SIX sai và không nâng các ca thành PASS.
Evidence/report lần lượt nằm tại `local/runs/qa1219-captain-six-after-chardeco/`
và `...-idle-after-chardeco/`; cần phiên sáu client sạch để chạy lại.

Lượt `qa1219-pvp-colors-after-chardeco` đạt `CATALOG PASS`, `PVP-COLORS PASS`:
bốn đội màu, loại lần lượt đỏ/xanh dương/vàng rồi xanh lá thắng đúng mục tiêu;
kết quả, settlement, UI/action window và DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-colors-after-chardeco/`; các nhánh màu Captain, quit theo
thứ tự và EN/KO vẫn mở.

Lượt `qa1219-captain-colors-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-COLORS PASS`: bốn đội Captain, các đội đỏ/xanh dương/vàng bị loại
đúng thứ tự trước khi xanh lá thắng; UI/action window, settlement và DB khớp.
Evidence/report nằm tại `local/runs/qa1219-captain-colors-after-chardeco/`;
Captain quit theo thứ tự, transfer/drop và EN/KO vẫn mở.

Lượt `qa1219-pvp-reteam-after-chardeco` đạt `CATALOG PASS`, `PVP-RETEAM PASS`:
host đổi màu/đội với ba khách, Ready được reset đúng, trận mới chạy trọn và
settlement/UI/action window/DB khớp. Evidence/report nằm tại
`local/runs/qa1219-pvp-reteam-after-chardeco/`; Captain reteam, disconnect trong
đổi đội và EN/KO vẫn mở.

Lượt `qa1219-captain-reteam-after-chardeco` đạt `CATALOG PASS`,
`CAPTAIN-RETEAM PASS`: host đổi màu/đội với ba khách, Ready reset đúng theo
luật Captain, trận và settlement/UI/action window/DB khớp. Evidence/report nằm
tại `local/runs/qa1219-captain-reteam-after-chardeco/`; disconnect trong đổi đội
và EN/KO vẫn mở.

Lượt `qa1219-pvp-four-after-chardeco` đạt `CATALOG PASS`, `PVP-FOUR PASS`:
PvP 2v2 loại đủ hai người đội đỏ, bốn kết quả/thanh toán, UI/action window và
DB khớp. Evidence/report nằm tại `local/runs/qa1219-pvp-four-after-chardeco/`;
các biến thể màu, quit/drop và EN/KO vẫn mở.

Lượt `qa1219-snow-roster-after-chardeco` đạt `CATALOG PASS`, `SNOW-ROSTER PASS`:
`MonSnowBear07` phát đúng 21 delegations trên mỗi client, HUD hai phía khớp;
đây là kiểm roster/đối tượng ban đầu, chưa suy ra AI, hit hay thắng. Evidence/
report nằm tại `local/runs/qa1219-snow-roster-after-chardeco/`.

Lượt `qa1219-snow-hit-after-chardeco-r2` đạt `CATALOG PASS`, `SNOW-HIT PASS`:
ba hit thứ ba trên mỗi mục tiêu được relay đúng, bộ đếm `205` khớp hai phía;
ca chỉ kiểm hit/removal, không tuyên bố thắng hay visual count. Evidence/report
nằm tại `local/runs/qa1219-snow-hit-after-chardeco-r2/`. Lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng.

`qa1219-snow-column-after-chardeco-r2` đã vào runtime nhưng giữ **BLOCKED** vì
chỉ quan sát được 1/5 removals của cột giữa; không suy ra lỗi wave/server. Raw
report nằm tại `local/runs/qa1219-snow-column-after-chardeco-r2/`.

Lượt `qa1219-pen-roster-after-chardeco-r2` đạt `CATALOG PASS`, `PEN-ROSTER PASS`:
`MonPen01` phát đúng 10 delegations trên mỗi client và HUD hai phía khớp; đây
chỉ là kiểm roster ban đầu, chưa chấm AI/hit/thắng. Evidence/report nằm tại
`local/runs/qa1219-pen-roster-after-chardeco-r2/`.

`qa1219-pen-hit-after-chardeco` giữ **BLOCKED** vì fixture không tạo được hit
MonPen01 mà không làm người chơi chết; raw report nằm tại
`local/runs/qa1219-pen-hit-after-chardeco/`.

Lượt `qa1219-seal-roster-after-chardeco-r2` đạt `CATALOG PASS`,
`SEAL-ROSTER PASS`: `MonSeal01` phát đúng 8 delegations trên mỗi client và HUD
hai phía khớp; chưa chấm AI/hit/thắng. Evidence/report nằm tại
`local/runs/qa1219-seal-roster-after-chardeco-r2/`.

Lượt `qa1219-turtle-roster-after-chardeco` đạt `CATALOG PASS`,
`TURTLE-ROSTER PASS`: bốn ô tím ban đầu của `MonTurtle01` được vacate đúng trên
hai client; chưa chấm wave hoặc thắng. Evidence/report nằm tại
`local/runs/qa1219-turtle-roster-after-chardeco/`.

Lượt `qa1219-seal-hit-after-chardeco` đạt `CATALOG PASS`, `SEAL-HIT PASS`: một
MonSeal01 bị remove đúng trên cả hai stream; ca không tuyên bố visual count hay
thắng trận. Evidence/report nằm tại `local/runs/qa1219-seal-hit-after-chardeco/`.

Lượt `qa1219-turtle-hit-after-chardeco` đạt `CATALOG PASS`, `TURTLE-HIT PASS`:
hai MonTurtle01 removals được relay đúng trên cả hai stream; chưa chấm visual
count hay thắng. Evidence/report nằm tại
`local/runs/qa1219-turtle-hit-after-chardeco/`.

Lượt `qa1219-boss-defeat-after-chardeco-r2` đạt `CATALOG PASS`,
`BOSS-DEFEAT PASS`: hai client nhận HELP markers, bảng thua và settlement đúng
trên Boss; evidence/report nằm tại
`local/runs/qa1219-boss-defeat-after-chardeco-r2/`. Lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng; các nhánh quit/drop và map Boss
khác vẫn mở.

Lượt `qa1219-golem-win-after-chardeco` đạt `CATALOG PASS`, `GOLEM-WIN PASS`:
chuỗi thắng Golem, action window, payout/DB và quay sảnh khớp trên hai client.
Evidence/report nằm tại `local/runs/qa1219-golem-win-after-chardeco/`; defeat,
quit/drop và biến thể map Golem khác vẫn mở.

Lượt `qa1219-golem-defeat-after-chardeco-r2` đạt `CATALOG PASS`,
`GOLEM-DEFEAT PASS`: hai client nhận HELP markers, bảng thua và settlement Golem
đúng. Evidence/report nằm tại `local/runs/qa1219-golem-defeat-after-chardeco-r2/`;
lượt r1 lỗi đường dẫn fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-snow-defeat-after-chardeco-r2` đạt `CATALOG PASS`,
`SNOW-DEFEAT PASS`: hai client nhận HELP markers, bảng thua và settlement Snow
đúng. Evidence/report nằm tại `local/runs/qa1219-snow-defeat-after-chardeco-r2/`;
lượt r1 lỗi đường dẫn fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-seal-defeat-after-chardeco-r2` đạt `CATALOG PASS`,
`SEAL-DEFEAT PASS`: hai client nhận HELP markers, bảng thua và settlement Seal
đúng. Evidence/report nằm tại `local/runs/qa1219-seal-defeat-after-chardeco-r2/`;
lượt r1 lỗi đường dẫn fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-turtle-defeat-after-chardeco` đạt `CATALOG PASS`,
`TURTLE-DEFEAT PASS`: hai client nhận HELP markers, bảng thua và settlement
Turtle đúng. Evidence/report nằm tại
`local/runs/qa1219-turtle-defeat-after-chardeco/`.

Lượt `qa1219-boss-host-quit-after-chardeco-r2` đạt `CATALOG PASS`,
`BOSS-HOST-QUIT PASS`: host rời Boss, kết quả/settlement, action window và DB
khớp trên hai phía. Evidence/report nằm tại
`local/runs/qa1219-boss-host-quit-after-chardeco-r2/`; lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-boss-guest-quit-after-chardeco-r2` đạt `CATALOG PASS`,
`BOSS-GUEST-QUIT PASS`: guest rời Boss, kết quả/settlement, action window và DB
khớp trên hai phía. Evidence/report nằm tại
`local/runs/qa1219-boss-guest-quit-after-chardeco-r2/`; lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-golem-host-quit-after-chardeco` đạt `CATALOG PASS`,
`GOLEM-HOST-QUIT PASS`: host rời Golem, kết quả/settlement, action window và DB
khớp trên hai client. Evidence/report nằm tại
`local/runs/qa1219-golem-host-quit-after-chardeco/`.

Lượt `qa1219-golem-guest-quit-after-chardeco-r2` đạt `CATALOG PASS`,
`GOLEM-GUEST-QUIT PASS`: guest rời Golem, kết quả/settlement, action window và
DB khớp trên hai client. Evidence/report nằm tại
`local/runs/qa1219-golem-guest-quit-after-chardeco-r2/`; lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-boss-timeout-after-chardeco-r2` đạt `CATALOG PASS`,
`BOSS-TIMEOUT PASS`: timeout Boss, bảng hòa/settlement, action window và DB
khớp trên hai client. Evidence/report nằm tại
`local/runs/qa1219-boss-timeout-after-chardeco-r2/`; lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-snow-timeout-after-chardeco-r2` đạt `CATALOG PASS`,
`SNOW-TIMEOUT PASS`: hết giờ Snow cho kết quả hòa/settlement, action window và
DB khớp trên hai client. Evidence/report nằm tại
`local/runs/qa1219-snow-timeout-after-chardeco-r2/`; lượt r1 lỗi đường dẫn
fixture trước khi khởi chạy và được giữ riêng.

Lượt `qa1219-golem-lane-after-chardeco` đạt `CATALOG PASS`, `GOLEM-LANE PASS`:
ba Golem ở lower-left lane được remove và relay khớp trên hai client trước khi
quay sảnh. Evidence/report nằm tại
`local/runs/qa1219-golem-lane-after-chardeco/`; các nhánh lane host/guest,
hold/miss và quit/drop vẫn mở.

### GE-BUG-013 CharDeco native-slot persistence · 19/12/2026

Đã sửa lỗi server trong `persist_f4_changes`: gói đóng MyPage của CharDeco dùng
marker wire chung `248/249`, nên slot native phải lấy từ `CSysItem.field_68`
(Kính `0`, Cánh `4`, MotionBlur `8`) thay vì ghi marker vào DB. Runner cũng đã
được sửa để đóng MyPage trước khi đọc DB; nếu đọc sớm sẽ tạo false FAIL vì client
chỉ gửi `C→S 512/770` lúc đóng cửa sổ. Regression Rust mở rộng cho cả ba layer và
đạt **PASS**; binary release dùng để kiểm runtime có hash
`c9c6d3bd2173b004f182cde85725d86f1c3a5629a0d22d714903c9cb92f6c688`, archive
`b58e86f838ce7af71b077ce411b0cb53a4399b5fd2c87f44110362d668091076`.

Runtime `qa1219-gebug013-fixed-r3` chứng minh MotionBlur được persist vào
`kr-slot-t12-8`; lượt `qa1219-gebug013-fixed-r6` chứng minh Cánh vào
`kr-slot-t12-4`. Cả hai lượt vẫn giữ verdict **FAIL** cho ca đầy đủ vì fixture
điều khiển thứ tự ô túi/ô tháo chưa ổn định (r3 bấm nhầm ô sau khi túi compact,
r6 chưa tháo được Cánh), không quy lỗi này thành FAIL gameplay mới. Kính chưa có
packet độc lập trong lượt hiện tại. Các raw report và ảnh vẫn được giữ nguyên tại
`local/runs/qa1219-gebug013-fixed-r3/` và `...-fixed-r6/`; không cộng chúng vào
PASS aggregate cho đến khi có lượt gắn–tháo ba lớp với tọa độ/fixture được xác
nhận. Visual golden KR cho ba lớp vẫn chưa đủ nên ca vẫn mở phần kiểm ảnh.
Lượt thử `qa1219-gebug013-fixed-r7` đổi tọa độ tháo sang ô túi nhưng vẫn không
phát thao tác tháo đúng; raw FAIL được giữ như bằng chứng harness, không dùng để
đánh giá ngược bản vá server.

Ba retry tiếp theo vẫn giữ FAIL harness và không hạ verdict bản vá: `r8-perm3`
gắn đúng Cánh nhưng bấm nhầm khi tháo; `r9b-perm4` dùng sai thứ tự ô túi nên
MotionBlur không được gắn; `r10-perm5` gắn được Cánh và MotionBlur nhưng click
tháo MotionBlur phát `slot_idx=0` thay vì native slot 8. Events và ảnh tại các
thư mục `local/runs/qa1219-gebug013-fixed-r{8-perm3,9b-perm4,10-perm5}/` cho
thấy nguyên nhân hiện tại là mapping tọa độ/ô hiển thị của harness, không phải
server không persist (cả hai lần gắn đều có `native_tls_f4_equip_770_persisted`
đúng slot). Ca đầy đủ ba lớp và golden ảnh KR độc lập tiếp tục mở.

Regression Rust mới trong
`unlock_all_bag_only_contains_owned_items_after_purchase_and_mode_changes` đã
giải mã trực tiếp `S→C 224` sau mỗi lần equip và đạt **PASS** cho cả ba lớp:
sys item `10008 → b=0`, `10009 → b=4` và `10007 → b=8`. Payload server đã
chiếu đúng native slot, nên các FAIL tháo MotionBlur/Cánh còn lại không được
quy thành lỗi projection hoặc persistence server; tiếp tục điều tra client/UI
và harness theo raw evidence. Test này không xoá hoặc nâng verdict các lượt
runtime FAIL lịch sử.

### Đã nối recipe runtime cho hai blocker Shop/gear · 19/12/2026

Runner dùng chung hiện đã có `GEAR-CYCLE` (`gear-cycle`) và `GE-BUG-013`
(`chardeco-layers`). Cả hai recipe đều dùng hai client, đọc fixture private có
SKU, slot native, vị trí ô túi và tọa độ tháo được ghim rõ ràng; chạy chuỗi gắn →
chụp local/peer → tháo → kiểm DB/inventory khôi phục. Recipe từ chối fixture
thiếu lớp Cánh, MotionBlur hoặc Kính và chỉ trả `PASS` khi có crop golden KR
độc lập cho từng lớp. Chưa chạy trên candidate hiện tại vì chưa có fixture
private package-matched chứa đủ SKU CharDeco cùng golden crop độc lập; do đó
aggregate vẫn giữ `GEAR-CYCLE` và `GE-BUG-013` ở **BLOCKED**, không suy PASS từ
packet hoặc test tĩnh. Plan kiểm tra recipe: `local/runs/qa1219-gear-recipes-plan/`.
Kiểm offline sau thay đổi: `tools/test_run_qa.py` **33/33 PASS**, Python compile
runner PASS, `cargo test -p kr-wire reviewed_` **3/3 PASS**.

### BAG-EXPAND candidate hiện tại · 19/12/2026

Lượt `qa1219-bag-expand-current-r6` chạy trên đúng candidate đang dùng:
server SHA-256 `6dc62b268e7463fa3dc8996fa68da53a86acd74d665849522b3982d4548bf40a`,
client 100 ms SHA-256 `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`.
Recipe Wine dùng fixture chuẩn 20 trang và số dư đủ cho chuỗi giao dịch. Ba
giao dịch native `1600017` (+1), `1601690` (+5), `1601684` (+10) xác nhận
20 → 21 → 26 → 36 trang, trừ Xu/grant đúng một lần; lần thử vượt trần bị client
chặn trước `C→S 506`, ví và inventory không đổi. `BAG-EXPAND` **PASS** với
UI/action window/DB khớp. Evidence và report ở
`local/runs/qa1219-bag-expand-current-r6/BAG-EXPAND/1/` (report SHA-256
`5927d633ab17720483e6b2350d8b44a72f12d3543a2bf67e86476d8cd1d88de2`).

Các lượt r1/r4 giữ raw FAIL do fixture thiếu Xu; r2/r3/r5 giữ raw harness FAIL
S1 trước Ready. Chúng không được dùng để hạ verdict hiện tại hay xóa lịch sử.

### GE-BUG-010 Shop sprite regression · candidate VI · 19/12/2026

Đã nối recipe `shop-visual-extended` vào runner dùng chung thay vì giữ ca này ở
manual. Lượt `qa1219-gebug010-current-r1` chạy trên cùng server/client candidate
và fixture Shop VI package-matched. Trong một phiên, runner mở tab Nón và Áo,
đối chiếu bảy sprite mỗi tab với golden KR đã ghim, đồng thời kiểm tooltip Pet,
hai sprite Boom và invariant tài khoản không đổi. Tất cả 17 kiểm ảnh đều PASS;
`GE-BUG-010` **PASS**. Evidence ở
`local/runs/qa1219-gebug010-current-r1/GE-BUG-010/1/`, report SHA-256
`ef28e1cc42b5a4fdcf0b4c7889cb586a4480e8df39c30a15838f5c6f444f522a`.
Đây là kiểm đại diện cho tab Áo/Nón VI, chưa ngoại suy toàn bộ 8.165 stock,
EN/KO hoặc nhóm category khác.

### GE-BUG-014 SlotDeco và binding nhân vật · candidate VI · 19/12/2026

Ca `GE-BUG-014` trước đây chỉ manual. Recipe được nối vào `decor-switch` đã có
regression: fixture Unlock All chứa bốn SlotDeco, runner mở túi, kiểm ảnh ô
trống/đã lưu/đang đeo, chuyển nhân vật, tháo-gắn từng ô, rồi về sảnh và đối
chiếu DB/inventory. `qa1219-gebug014-current-r1` đạt **PASS** trên server/client
candidate hiện tại; không đổi ví hoặc item ngoài thao tác dự kiến. Evidence ở
`local/runs/qa1219-gebug014-current-r1/GE-BUG-014/1/`, report SHA-256
`6c6f843177d70a3d8a47bc59e3de43e6799348e10eaadd5945cb3f5d786a82c3`.
Đây là bằng chứng binding và lifecycle SlotDeco, chưa thay thế kiểm sprite
toàn bộ danh mục hay peer projection riêng.

### Bổ sung runtime mode ưu tiên · 19/12/2026

Lô Shop `qa1219-shop-current-r4` trên cùng server/client đạt `CATALOG`,
`SHOP-OPEN`, `RC3-18` (mua, trừ/grant đúng một lần) và `BOOM-EQUIP` **PASS**.
Hai ca cần fixture riêng được chạy lại: `qa1219-shop-full-current-r5b`
`SHOP-FULL PASS` (túi đầy/thiếu Xu, thông báo từ chối và không mutation) và
`qa1219-shop-visual-current-r4` `RC3-16-17 PASS` (tooltip Pet, hai Boom và bảy
mẫu Nón khớp refs VI). Lượt r5 trước bị guard permission `0600`, r4 visual
chưa chạy được vì thiếu `pet_target`; cả hai raw đều giữ riêng. Các nhóm
category/text, CharDeco và character-exclusive còn cần fixture/oracle riêng.

P0 Boss đã được chạy lại bằng recipe semantic thật trên candidate hiện tại:
`qa1219-pve-boss-current-r3b` **PVE-BOSS PASS** (10 hit, HP/transition
`205→600→198` trên hai stream), tiếp đó `qa1219-boss-win-current-r3`
**BOSS-WIN PASS** (Boss → 18 Golem → result, payout, DB và lobby). Các probe
idle/BLOCKED lịch sử vẫn giữ nguyên raw; kết quả mới không suy rộng sang các
biến thể timeout/quit/drop.

`qa1219-tournament-win-chain-current-r8` trên cùng server candidate
`6dc62b268e7463fa3dc8996fa68da53a86acd74d665849522b3982d4548bf40a`
(client package input `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`)
đạt **TOURNAMENT-BRACKET PASS**: mở bracket `TournamentElim695`, ba vòng QF/SF/F
đều có `196 → 175 → 180` trên hai stream, DB chuyển `round_stage 1→2→3`,
champion `pipiz`, `rewarded=1`, và relogin giữ nguyên record/DB hash
`f170da22d9fdaa525e5e1ff41654e4656de68f4440cfead0605f0b525feb036d`. Evidence
ở `local/runs/qa1219-tournament-win-chain-current-r8/result.json`; không kế thừa
chain r7 cũ.

`qa1219-custom-map-runtime-r16v` trên candidate hiện tại (server input
`6dc62b268e7463fa3dc8996fa68da53a86acd74d665849522b3982d4548bf40a`, client
100 ms `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`)
đạt **CUSTOM-MAP PASS**: hai client tạo Stage 23, lưu map 15×13, upload
`268/2`, persist store, mở lại thẻ MyPC, vào phòng, đồng bộ, chơi, nhận kết quả
và về phòng/lobby. `CATALOG` cũng PASS. Evidence ở
`local/runs/qa1219-custom-map-runtime-r16v/` (report SHA-256
`59f2e86f6302181f76b663ee883dcc8e24361b632388add42a890ef00ec4c8a9`). Các
probe BLOCKED/FAIL cũ và r16t/r16u được giữ nguyên; r16t là lỗi timeout harness,
r16u là invariant settlement chưa khai báo. Chưa suy rộng EN/KO/Win10.

`qa1219-ranked-lifecycle-current-r3b` trên cùng server/client đạt **PASS_CORE**
cho Rank result-close: trận thật, `175 → 202 → 86 → 180`, không có
`native_tls_owned_stream_ended`, sidecar ghi một history/ELO duy nhất. Evidence
ở `local/runs/qa1219-ranked-lifecycle-current-r3/runtime-early-exit/`; r3a chỉ
lỗi `PYTHONPATH`. `RANKED-SUPER` tổng thể vẫn BLOCKED cho panel kết quả,
relogin đầy đủ và biến thể ghép trận.

Plaza đã có `PASS_CORE` cho vào Quảng trường, input hai phía, cổng, mở Shop và
relogin (`qa1219-plaza-square-current-r1`, `qa1219-plaza-peer-current`,
`qa1219-plaza-peer-relogin-r1`, `qa1219-plaza-shop-peer-r1`). Lượt
`qa1219-plaza-fishing-persistence-r1` có ảnh thật pond → hộp câu → armed → bite
→ dialog “Cá lớn” và DB tăng `lucci` người câu `+500`, nhưng probe không ghi
packet/event bắt cá; giữ **OBSERVED**, chưa nâng `PLAZA-FISHING` thành PASS đầy đủ.

### GE-BUG-011 Dragoni purchase probe · 19/12/2026

Lượt `qa1219-gebug011-pet-purchase-r2` đã quét sai phạm vi (bỏ qua tab Đề xuất),
nên giữ nguyên **BLOCKED** lịch sử. Harness đã được sửa để đi đúng danh mục KR
`[0,7] = Đề xuất/Quay`; r3 xác nhận card Dragoni được render ở đúng đó. Lượt r4
đã lưu ảnh card nhưng cũng phân loại thành FAIL do chờ dialog mua. Retry sạch
`qa1219-gebug011-pet-purchase-r5` trên server
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f` và client
`533eb886fa64f1b2d6cb0c9d585601e61aadde6776e310545fa9aae1118aabc3` ghi
**BLOCKED** có nguyên nhân cụ thể: client KR 00967 hiển thị Dragoni trong nhóm
Draw nhưng không có giá, nút `MUA` bị vô hiệu, không phát `C→S 506` và không mở
dialog. Vì vậy chưa có bằng chứng giao dịch `4100192` là món mua Xu; không patch
server theo giả định. Mapping tĩnh `150151 → PetType 4` vẫn **PASS** và Pet đã sở
hữu vẫn có ca `PET-SWAP PASS`; phần mua trực tiếp cần nguồn KR/fixture semantics
khác trước khi đóng. Evidence runtime ở
`local/runs/qa1219-gebug011-pet-purchase-r5/GE-BUG-011/1/`.

### Ưu tiên mode nhiều người chơi và mode đặc biệt · 19/12/2026

Kiểm T1 sau đợt này đạt: matching/rank/tournament `2/2` test `kr-wire`, Plaza
F5 `6/6` test liên quan codec, F6 event/trigger `10/10`, và Custom Map F7
`14/14`. Đây chỉ là gate wire/invariant; chưa cộng thành PASS trận thật cho
`RANKED-SUPER`, `TOURNAMENT-BRACKET`, `PLAZA-SQUARE`, `PLAZA-FISHING` hoặc
`CUSTOM-MAP`. Các mode này vẫn nằm trong hàng đợi runtime ưu tiên sau P0
multiplayer đang mở.

Hồi quy service bổ sung cùng ngày: Plaza/F5 `7/7`, Custom Map full-game bridge
`1/1`, và F6 event runtime `13/13` đều PASS. Đây là bằng chứng state/packet/DB
offline; không thay cho người chơi hai phía đi vào Quảng trường, câu cá, rank,
giải đấu hoặc map sáng tạo trên Wine.

### Shop/gear blocker audit · 19/12/2026

Lô `qa1219-shop-unresolved-r3` chạy trên server hiện hành và fixture Shop VI
package-matched: `CATALOG` **PASS** (373 map, 8.165 stock). Các ca
`GEAR-CYCLE`, `GE-BUG-010`, `GE-BUG-011`, `GE-BUG-013`, `GE-BUG-014` và
`GE-BUG-016` đều được runner ghi **BLOCKED/manual** vì chưa có recipe runtime
theo danh mục/fixture tương ứng; không có ca nào rơi vào đường generic rồi báo
PASS sau khi chỉ mở/đóng Shop. Evidence và plan giữ tại
`local/runs/qa1219-shop-unresolved-r3/`. Đây là xác nhận lại giới hạn công cụ,
không thay đổi các FAIL/BLOCKED lịch sử hay kết luận gameplay.

Hồi quy tĩnh F4 `kr-wire` đạt **21/21** (`f4_shop_mypage`), gồm ánh xạ Dragoni
`150151 → PetType 4`, CharDeco cánh/MotionBlur/kính, Boom và mở rộng túi.
Đây chỉ là bằng chứng codec/catalog; giao dịch mua Dragoni và chu kỳ trang bị
đầy đủ vẫn chưa được đóng runtime.

Full unit suite `kr-service` trên cùng checkout đạt **715 passed, 0 failed,
1 ignored** (`cargo test --manifest-path rust/Cargo.toml --locked -p kr-service
--lib`, 668,96 giây). Đây là hồi quy server/invariant; không thay thế kiểm UI
hoặc trận Wine thực tế.

### Monster source-200 ms isolation follow-up · 19/12/2026

Hai lô `qa1219-pve-pen-source200-r1` và
`qa1219-pve-roster-source200-r1` chạy trên cùng server hiện hành
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f` và client
nguồn 200 ms `533eb886fa64f1b2d6cb0c9d585601e61aadde6776e310545fa9aae1118aabc3`.
`PEN-HIT`, `PEN-DEFEAT` và `SNOW-HIT` đều **PASS**: relay hai phía, loại quái,
HELP/loss và settlement không nhân đôi đúng. `SEAL-HIT` **BLOCKED** vì harness
để cả hai người chơi chết trước khi tạo được hit hợp lệ; không có bằng chứng
lỗi luật Seal, raw ảnh/log giữ tại `local/runs/qa1219-pve-roster-source200-r1/`.
Kết quả này khoanh FAIL `qa1222-pve-mobs-runtime-r1` vào đường direct-start
`MonGolem01` hoặc sequence/fixture riêng, không phải lỗi chung của Monster trên
client 200 ms. Không cộng chéo PASS của client 100 ms và không xóa FAIL lịch sử.

Kiểm tĩnh sau lô runtime đạt **21/21**: F6 Rank/Giải đấu 8/8, câu cá 1/1 và
CustomMap/F7 12/12 (`cargo test --lib` với khóa build chung). Đây chỉ là bằng
chứng contract/server và không nâng các phần UI, packet client hoặc trận thật
đang `BLOCKED`.

Retry sạch `qa1219-pve-seal-source200-r2` đạt **SEAL-HIT PASS** trên đúng cặp
hash source 200 ms; lần r1 chỉ là timing/harness miss. Monster Pen, Seal và Snow
hiện đều có hit PASS trên client nguồn. `PVE-MOBS` direct-start Golem vẫn giữ
FAIL riêng, còn các ca hit/defeat Monster không cho thấy lỗi chung của roster.

### BOSS-WIN runtime regression · current package / CA source 200 ms · 19/12/2026

Lượt `qa1222-boss-win-runtime-r1` chạy trên server archive
`qa1218-shop-l10n-v13-r4/BoomServer-current.tar.gz` (SHA-256
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f`) và
client `LANBoom-Linux.tar.gz` (SHA-256
`533eb886fa64f1b2d6cb0c9d585601e61aadde6776e310545fa9aae1118aabc3`; bản này
có VI `CA.exe` hash `72da8be5…`, là binary nguồn 200 ms được giữ làm baseline.
`CATALOG` đạt 373 map/8.165 stock. Chuỗi Boss thật `MonWarsBBR → MonGolem01`
được hai client hoàn tất, hạ đủ 18 Golem, kết quả thắng và settlement hai phía
khớp; `BOSS-WIN` **PASS**. Raw report và ảnh giữ tại
`local/runs/qa1222-boss-win-runtime-r1/`; đây là bằng chứng candidate hiện tại,
không thay thế các FAIL/BLOCKED lịch sử hoặc baseline RC2/RC3/RC4.

### PVE-MOBS direct-start regression · current package / CA source 200 ms · 19/12/2026

Lượt `qa1222-pve-mobs-runtime-r1` dùng cùng archive/fixture và source-200 ms CA, đạt `CATALOG`
PASS, nhưng `PVE-MOBS` **FAIL** ở `round start`: client A chuyển sang màn đen,
client B còn ở đấu trường trong khi server giữ `loading_round` hơn 90 giây.
Raw ảnh `020-A-interrupted.png`/`021-B-interrupted.png`, events và log giữ tại
`local/runs/qa1222-pve-mobs-runtime-r1/PVE-MOBS/1/`. Đây là lỗi runtime cần điều
tra (không hạ thành BLOCKED hay xóa bằng chứng); `BOSS-WIN` vẫn PASS vì đi qua
đường Boss→Golem khác. Bước tiếp theo là tái hiện một map Monster thường (PEN)
để tách lỗi direct Golem-start khỏi lỗi chung của mode.

Lượt tách `qa1222-pen-hit-runtime-r1` trên cùng package đạt `CATALOG` PASS và
`PEN-HIT` **PASS**: MonPen01 nhận một lần loại quái hợp lệ trên cả hai stream,
không có disconnect hoặc kết quả giả. Đây chỉ là bằng chứng hit/removal, không
đóng toàn bộ `PVE-MOBS` (thắng/thua, các roster khác và direct Golem-start vẫn
đang mở). Evidence ở `local/runs/qa1222-pen-hit-runtime-r1/`.

Lượt `qa1222-pen-defeat-runtime-r1` tiếp tục đạt `CATALOG` PASS và
`PEN-DEFEAT` **PASS**: hai client tự thua MonPen01, HELP marker/bảng thua,
settlement và trạng thái về phòng khớp, không ghi thưởng kép. Evidence ở
`local/runs/qa1222-pen-defeat-runtime-r1/`. Đối chứng cùng server/fixture nhưng
client 100 ms `95d411…` (`qa1222-pve-mobs-runtime-r2-client95d`) đạt toàn bộ
`PVE-MOBS` PASS; client `533eb…` hiện hành vẫn FAIL direct Golem-start như trên.
Không cộng chéo hai hash và không dùng PASS đối chứng để che FAIL hiện tại.

Lô roster `qa1222-monster-roster-hit-runtime-r1` bổ sung `SEAL-HIT` **PASS**
(một lần loại MonSeal01 trên hai stream) và `TURTLE-HIT` **PASS** (hai lần loại
MonTurtle01 trên hai stream), cùng fixture/server hiện hành. `SNOW-HIT` giữ
**FAIL harness** vì client B không tạo được game window sau khi listener/TLS đã
khởi động; ảnh đen và `B-startup-failed.log` được giữ ở
`local/runs/qa1222-monster-roster-hit-runtime-r1/SNOW-HIT/1/`, chưa quy thành
lỗi luật Snow. Cần một lượt sạch riêng cho Snow trước khi kết luận roster này.

Retry sạch `qa1222-snow-hit-runtime-r2-clean` đã đạt `CATALOG` PASS và
`SNOW-HIT` **PASS**: ba hit/loại mục tiêu MonSnowBear07 được relay đúng hai
phía, không disconnect; đây là kiểm hit, chưa phải kiểm hết giờ hay thắng/thua.
Lỗi cửa sổ ở r1 được phân loại harness flaky, giữ raw nguyên vẹn và không cộng
làm FAIL gameplay hiện tại.

Lượt Shop smoke `qa1222-shop-bag-smoke-r1` trên cùng package đạt `CATALOG`
PASS, `SHOP-OPEN` **PASS** và `BAG-OPEN` **PASS**: mở Shop, đóng về đúng lobby,
mở túi và giữ nguyên ví/trang bị, không disconnect. Evidence ở
`local/runs/qa1222-shop-bag-smoke-r1/`. Đây chỉ đóng smoke/lifecycle; các ca
category/sprite/tooltip, mua–trang bị trong trận và peer projection vẫn cần
fixture/golden riêng.

Lượt P0 `qa1222-role-result-runtime-r1` đạt `CATALOG` PASS nhưng `ROLE-RESULT`
**FAIL visual timing** ở bước `both result panels`. Events vẫn ghi `198`, seed
role `212`, trap `159`, rank `175` và `return180` trên cả hai stream; ảnh cuối đã
về phòng nên chưa thể xác nhận bằng mắt hai bảng thưởng/portrait. Giữ raw ở
`local/runs/qa1222-role-result-runtime-r1/ROLE-RESULT/1/`, không suy thành lỗi
settlement server; cần retry với golden result/timing riêng cho Zombie04/Gumiho01
trước khi đóng mode role.

Lượt `qa1222-role-timeout-runtime-r1` lặp lại cùng hiện tượng `both result panels`
trên nhánh timeout. Tuy vậy `round-0.json` ghi đúng kết quả hòa theo luật role
timeout (một phía +100, phía còn lại +30), ledger không trùng, và ảnh cuối đã về
phòng. Vì vậy role mode hiện có **PASS_CORE semantic/DB**, nhưng vẫn **FAIL
visual result capture** trên cả hai recipe; không nâng thành PASS hoàn chỉnh cho
Open Beta cho tới khi có ảnh bảng kết quả/portrait được chụp ổn định.

Lượt `qa1222-pvp-draw-runtime-r1` ban đầu bị `BLOCKED` chỉ vì fixture
`monster456-refs.json` thiếu bốn vùng ảnh hòa. Sau khi thay bằng bộ ref VI đã có
sẵn `draw590-refs.json`, lượt `qa1222-pvp-draw-runtime-r2-refs` đạt
`CATALOG` PASS và `PVP-DRAW` **PASS**: hai bảng đều hiện HÒA, settlement một lần
mỗi người và quay về phòng/lobby đúng. Raw cả hai lượt được giữ; đây là sửa
fixture/oracle, không sửa gameplay.

Lô `qa1222-monster-defeat-runtime-r1` đạt `CATALOG` PASS và cả ba ca
`SNOW-DEFEAT`, `SEAL-DEFEAT`, `TURTLE-DEFEAT` **PASS** trên package hiện hành:
hai client tự loại, HELP marker/bảng thua/settlement khớp, không hòa và không
ghi thưởng kép. Evidence giữ theo từng ca dưới
`local/runs/qa1222-monster-defeat-runtime-r1/`.

Lượt Shop visual `qa1222-shop-visual-runtime-r1` đạt `CATALOG` PASS và
`RC3-16-17` **PASS** trên package hiện hành: tooltip Pet không còn literal định
dạng, vùng icon Boom và bảy mẫu Nón khớp refs VI `icons76-rc4`, tài khoản và DB
không đổi. Đây là bằng chứng ảnh cho nhóm đại diện, không suy rộng toàn bộ
8.165 stock hoặc đóng các category chưa có golden.

Lượt multiplayer `qa1222-pvp-six-runtime-r1` đạt `CATALOG` PASS và `PVP-SIX`
**PASS**: ba đội/sáu client hoàn tất trận Forest07, sáu bảng kết quả và thanh
 toán khớp nhãn, không ghi kép. Evidence ở
 `local/runs/qa1222-pvp-six-runtime-r1/`; đây là regression candidate hiện hành,
không thay thế các FAIL/BLOCKED lịch sử của Captain/drop/quit.

Lượt `qa1222-captain-six-runtime-r1` đạt `CATALOG` PASS và `CAPTAIN-SIX`
**PASS**: hai captain bị loại theo đúng thứ tự, sáu client cùng hiển thị kết quả,
nhãn và thanh toán một lần. Evidence ở
`local/runs/qa1222-captain-six-runtime-r1/`; các biến thể idle/contact/drop/quit
vẫn là ca riêng và không được suy PASS từ lượt này.

Lượt lifecycle `qa1222-pvp-four-drop-runtime-r1` đạt `CATALOG` PASS và
`PVP-FOUR-DROP` **PASS**: host rời giữa trận, ba client còn lại tiếp tục đúng,
kết quả/settlement và rejoin cùng phòng khớp; không có lỗi stream. Evidence ở
`local/runs/qa1222-pvp-four-drop-runtime-r1/`.

Lượt `qa1222-pvp-quit-runtime-r1` đạt `CATALOG` PASS và `PVP-QUIT` **PASS**:
thoát chủ động trong Forest07 kết thúc đúng điều kiện, settlement/ảnh hai phía
khớp và phiên về lobby không báo lỗi mở game. Evidence ở
`local/runs/qa1222-pvp-quit-runtime-r1/`.

Lượt P0 `qa1223-boss-golem-100-runtime-r1` dùng server hash hiện hành và client
100 ms `95d411…`, đạt `CATALOG` PASS và `BOSS-GOLEM` **PASS**: paired Golem
motion, relay hai phía, trở về lobby và DB đều khớp. Đây là bằng chứng mới trên
đúng cặp hash hiện tại; FAIL `BOSS-GOLEM/GOLEM-SYNC` của client nguồn 200 ms
vẫn giữ nguyên lịch sử và không bị che bởi candidate 100 ms.

Localization retry `qa1223-map-locale-en-runtime-r2-correct-refs` đạt `CATALOG`
PASS và `MAP-LOCALE` **PASS**: picker EN khớp golden tên map KR đã duyệt.
Lượt KO `qa1223-map-locale-ko-runtime-r1-correct-refs` vẫn **FAIL harness/anchor**
ở `A: expected choose` dù dùng fixture KO đúng; ảnh dừng ở form tạo phòng nên
chưa có bằng chứng tên map KO. Giữ raw FAIL và không suy thành lỗi l10n server.

Retry KO với fixture host-golden đã ghim (`qa1224-map-locale-ko-runtime-r2-host-golden`)
đạt `CATALOG` PASS và `MAP-LOCALE` **PASS**: picker KO khớp golden tên map KR.
Lượt r1 được phân loại fixture/anchor mismatch và giữ nguyên raw; EN/KO hiện đều
có bằng chứng runtime locale trên package hiện hành.

Lượt `qa1224-gear-peer-runtime-r2-standard` đạt `CATALOG` PASS và `GEAR-PEER`
**PASS** với fixture S1 chuẩn: bật/tắt slot +15 qua bốn trạng thái, peer nhìn
đúng badge/golden độc lập, không đổi ví hoặc inventory ngoài thao tác. Lượt r1
giữ `BLOCKED` vì dùng fixture Unlock All; không cộng chéo hai fixture.

Lượt `qa1224-profile-218-runtime-r2-unlock` đạt `CATALOG` PASS và
`PROFILE-218` **PASS**: tháo rồi gắn lại slot 218 qua nhiều lần mở hồ sơ, ảnh
tham chiếu và DB/lobby khớp, không làm đổi slot 217 hay ví. Lượt r1 bị
`BLOCKED` do fixture không bật Unlock All; raw vẫn giữ riêng.

### BAG-EXPAND runtime automation · candidate VI · 19/12/2026

`qa1221-bag-expand-runtime-r7` đã tự động hóa ca BAG-EXPAND trong một phiên
Wine (fixture standard 20 trang) trên server archive
`qa1218-shop-l10n-v13-r4/BoomServer-current.tar.gz` SHA-256
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f` và client
SHA-256 `533eb886fa64f1b2d6cb0c9d585601e61aadde6776e310545fa9aae1118aabc3`.
Ba giao dịch native `C→S 506` khớp alias KR và giá: `1600017` (+1 trang,
900 Xu), `1601690` (+5, 4.050 Xu), `1601684` (+10, 8.100 Xu); invariant runtime
20 → 21 → 26 → 36 trang, mỗi lần trừ Xu/grant đúng một lần. Khi thử mua +5
ở 36 trang, client tự chặn trước `C→S 506` bằng thông báo giới hạn; snapshot
wallet/inventory không đổi. Ca **BAG-EXPAND PASS**; evidence ở
`local/runs/qa1221-bag-expand-runtime-r7/BAG-EXPAND/1/` và report tự động.
Unit regression `native_bag_capacity_rolls_back_whole_cart_and_ignores_replay`
đạt 1/1. Các FAIL/BLOCKED lịch sử không bị thay thế; phần mở rộng túi đã rời
trạng thái manual blocker.

Lượt `qa1222-pve-boss-runtime-r5` đã thay probe idle bằng chuỗi gameplay Boss
thật trên cùng candidate 100 ms: hai client đặt 10 bom, nhận đủ 10 hit lên
`MonWarsBBR`, chuyển qua `205 → 600 → 198` trên cả hai stream và vào Golem;
runner chờ render đích rồi thoát sạch về lobby. Ca **PVE-BOSS PASS_CORE** cho
hit, HP/result packet và chuyển stage. Evidence `boss-semantic.json`, ảnh và log ở
`local/runs/qa1222-pve-boss-runtime-r5/PVE-BOSS/1/`. Lượt idle r1 vẫn giữ
BLOCKED lịch sử, không bị xóa hoặc cộng chéo. Chưa coi đây là nghiệm thu đầy
đủ AI tự chủ/sát thương hai chiều của Boss; phần đó vẫn cần oracle hình ảnh hoặc
packet AI riêng trước Open Beta.

### Plaza peer projection and relogin · candidate 100 ms · 19/12/2026

Lượt `qa1219-plaza-peer-relogin-r1` dùng cùng candidate VI (client
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, manifest
`4b24d062ea5ef5ba40632d9f3e0330fd5134bd8279a84cb70d10d6bd2cf21d98`, server
archive `qa1218-tournament-fix-server-r10.tar.gz`, SHA-256
`5259b13b21b15d4a1adef3f392e23222f1c0a8b44aad67d5646ecbded1e29bd1`). Hai
client cùng vào Quảng trường; A mở/đóng Shop, A qua portal sang Caffe rồi B
qua cùng portal và chụp ảnh hai phía. A back về lobby, logout, relaunch và
đăng nhập lại bằng cùng DB thành công. Đây là **PASS_CORE** cho peer zone
projection bounded và lifecycle relogin trong Plaza; không suy ra persistence
câu cá hoặc mọi portal khác. Bằng chứng ảnh và `probe.json` nằm trong
`local/runs/qa1219-plaza-peer-relogin-r1/`.

### Rank lifecycle re-login · candidate result-close 100 ms · 19/12/2026

Lượt `qa1219-ranked-lifecycle-candidate-100-r8` chạy lại trên đúng cặp
server candidate `f791ce9f4c8e76c2701b7765f48d9f496530f25ff89cd44d0f673a7f52e579e0`
và client `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`.
Chuỗi queue → bot room → Ready → trận → `175` → đóng sớm `86` đạt: hai stream
nhận đúng một `return180`, không `errorcode=10`/đóng stream bất thường; logout,
relaunch và mở lại bảng Rank thành công. Sidecar giữ một lịch sử thua và ELO
`1000 → 983`, không ghi kép. Đây là **RANKED-SUPER PASS_CORE / LIFECYCLE_PASS**
cho result-close và re-login trên candidate này. Chuỗi thắng liên tiếp,
promotion/champion/reward mùa vẫn chưa chạy; các FAIL/BLOCKED lịch sử của build
khác được giữ nguyên.

### Tournament full win chain · candidate 100 ms · 19/12/2026

Lượt `qa1219-tournament-win-chain-r6` dùng cùng server candidate
`f791ce9f4c8e76c2701b7765f48d9f496530f25ff89cd44d0f673a7f52e579e0` và client
`95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`. Sau khi
`TournamentElim695` tạo nhánh 8 hạt, người chơi thắng thật ba trận liên tiếp
trong cùng phiên hai client. Sidecar xác nhận `round_stage 0 → 1 → 2 → 3`,
`state=2`, `champion_name=pipiz`, `rewarded=1`, `round_wins=3`; mỗi vòng có hai
`175` và hai `return180`, không lỗi đóng kết quả. Số dư Lucci của player 2 tăng
từ `1.840.200` lên `1.855.500` (`+15.300`: ba phần thưởng trận và +15.000
champion). Đây là **TOURNAMENT-BRACKET FULL_PROGRESSION_PASS** cho
QF/SF/Final/champion/settlement trên candidate này.
Lượt tiếp `qa1219-tournament-win-chain-r7` logout/relaunch rồi mở lại Tournament;
sidecar trước/sau giống hệt (`state=2`, champion `pipiz`, `rewarded=1`), không
thưởng kép. Đây là **TOURNAMENT-BRACKET FULL_PROGRESSION_PASS / RECONNECT_PASS**
trên VI candidate. Kiểm đa ngôn ngữ vẫn chưa chạy; các FAIL/BLOCKED build khác
được giữ nguyên.

### Candidate result-close 100 ms · 19/12/2026

Bản sửa Rank/result-close `fb9fb8f8` đã được build và đóng gói riêng trên candidate 100 ms:
archive `local/runs/qa1219-ranked-lifecycle-candidate-100-r2/BoomServer-Linux.tar.gz`
(SHA-256 `f791ce9f4c8e76c2701b7765f48d9f496530f25ff89cd44d0f673a7f52e579e0`),
manifest `843479062e1b117086ec0675b7171b3182a6072c9d0586c936abdbabe72c0c2e`.
Build này không thay thế baseline RC2/RC3/RC4 và không cộng chéo vào aggregate lịch sử.

`qa1219-ranked-lifecycle-candidate-100-r5/runtime-early-exit` chạy lại Rank bằng
fixture level 55, bot `PéKẹo9x`: trận thật phát `175` trên cả hai stream; đóng bảng
kết quả gửi `86`; server giữ membership Ending, phát đúng một `return180` mỗi stream,
client gửi refresh `585` và không có stream close/errorcode=10. Sidecar ghi đúng một
lịch sử thua `-17`, ELO `1000 → 983`, không có bản ghi trùng. Ảnh sau thoát quay về
Rank panel như lượt timing trước; relogin/rejoin và chuỗi thắng liên tiếp chưa chạy.
Ca result-close/early-exit được nâng **PASS_CORE** trên candidate này; `RANKED-SUPER`
tổng thể giữ **RELOGIN_BLOCKED** và không xóa các FAIL/BLOCKED lịch sử.

Hồi quy `qa1219-rank-candidate-pvp-rewards` trên cùng archive đạt **PVP-REWARDS PASS**
(hai ván, settlement/UI/DB đúng). Unit `p532_crash_hunter` đạt **6/6** và
`elimination_tournament` đạt **2/2** sau bản sửa. Candidate chưa được merge hoặc phát hành.

### Rental expiry bounded verification · candidate VI · 19/12/2026

Hai lượt `qa1220-gear-rent-expire-r2` và `qa1220-gear-rent-expire-r7` dùng fixture
`rent56` với `kr-item-1602075` hết hạn trong phiên, package client SHA-256
`72da8be5ee640d50e4dfd737b6a8c7c050085d83d53d79387a1bb4d3e21e5790` và server
`qa1218-shop-l10n-v13-r4/BoomServer-current.tar.gz`. Lượt r2 xác nhận row hết hạn
vẫn được lưu trong `player_inventory` sau refresh/relogin; đây là trạng thái
`active=false`, không phải bằng chứng item còn được sử dụng. Lượt r7 kiểm lại
ảnh và thao tác thật: S→C 224 chỉ đồng bộ một item còn hiệu lực (`emitted=1`),
item hết hạn không xuất hiện như một mục sử dụng được; thử mở đăng ký bomb sau
expiry chỉ cho phép bomb vĩnh viễn còn lại (`sys_item_id=153199`), không ghi
được item `1602075`. Unit `equip_requires_owned_active_item_in_its_catalog_slot_and_replaces_slot`
đạt **PASS** (1/1), bao gồm điều kiện `expires_at == now` bị từ chối và
`list_inventory.active=false`. Vì vậy phần server projection/equip của `GEAR-RENT`
được nâng **PASS_CORE** trên build này; row DB giữ lại để audit. Visual badge/countdown
KR đầy đủ và peer view sau expiry vẫn chưa có golden độc lập, tiếp tục ghi
`BLOCKED` riêng cho phần đó. Raw evidence giữ nguyên tại
`local/runs/qa1220-gear-rent-expire-r2/` và `local/runs/qa1220-gear-rent-expire-r7/`;
probe r7 có nhãn harness cũ `FAIL_EXPIRED_USABLE`, nhưng event và ảnh cho thấy
đó là nhầm lẫn của verdict khi bomb vĩnh viễn `1602076` được chọn, không phải
đường dùng item hết hạn.

Kiểm dữ liệu Shop bổ sung bằng `qa.catalog.inspect` trên cùng archive server
SHA-256 `a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f`
và client KR 00967: 373 map, 8.165 dòng Shop, `errors=[]`, toàn bộ 8.165/8.165
record có ID, nhóm, giá, loại tiền, số lượng và icon bytes trùng bảng `fxstock`
KR. Đây là **PASS dữ liệu**, không khẳng định sprite render hay tooltip từng món;
runtime Shop vẫn phải kiểm theo nhóm đại diện và ca GE-BUG còn mở.

Phần mở rộng túi đã chạy lại hai regression `native_bag_capacity_rolls_back_whole_cart_and_ignores_replay`
và `native_rental_renews_from_expiry_and_does_not_revive_expired_slots` (**2/2
PASS**): cộng đúng 1/5/10 trang, chặn vượt trần 40, rollback nguyên cart khi
tràn và không hồi sinh slot hết hạn. Đây là bằng chứng transaction/server; ca
Wine bấm item mở rộng, kiểm số ô hiển thị và tiêu hao từng món vẫn **BLOCKED**
vì runner chưa có recipe UI ổn định.

Lượt runtime `qa1220-shop-visual-current-r3` dùng chính client/server candidate
hiện tại (client SHA-256 `72da8be5ee640d50e4dfd737b6a8c7c050085d83d53d79387a1bb4d3e21e5790`),
fixture `visual65.sqlite3` và bộ ảnh `icons76-rc4-refs.json`: tooltip Pet không
còn literal định dạng, hai mẫu Boom và bảy mẫu Nón khớp vùng ảnh VI, tài khoản
không đổi, **RC3-16-17 PASS**. Hai lượt r1/r2 trước đó chỉ `NOT TESTED/BLOCKED`
do fixture ảnh thiếu `pet_target` hoặc client không tương thích; giữ nguyên raw
evidence, không tính vào PASS mới.

Lượt `qa1220-gear-peer-current-r1` trên cùng candidate chạy hai client, gắn/tháo
ô 217 và +15 qua bốn trạng thái, vào phòng và đối chiếu ảnh peer với golden KR;
không đổi inventory/số dư ngoài thao tác, **GEAR-PEER PASS** (121,55 giây).
Điều này đóng projection peer cho hai slot đã kiểm, không suy rộng sang toàn bộ
nhóm CharDeco, Nón/Áo hoặc hiệu ứng hết hạn.

Hồi quy gameplay `qa1220-pvp-four-current-r1` trên cùng package/server đạt
**PVP-FOUR PASS**: trận 2v2, UI/action window và settlement DB đều khớp; không
có lỗi stream sau khi nhóm Shop/gear được kiểm. Đây chỉ là hồi quy một biến thể
Forest07, không thay thế các lô PVP/Captain sáu người, quit/drop và mode đặc biệt.

### Follow-up runtime hiện tại · 19/12/2026

Lượt `qa1219-custom-map-runtime-r16v` đã đóng ca runtime `CUSTOM-MAP` trên
candidate hiện tại (`head=2a126c3a`, server input SHA-256
`6dc62b268e7463fa3dc8996fa68da53a86acd74d665849522b3982d4548bf40a`, client
`95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`). Hai
client thật tạo Stage 23, lưu map 15×13, phát upload `268/2`, tạo file và
server store record, mở lại thẻ MyPC, vào phòng, đồng bộ peer, chơi trọn trận,
nhận kết quả và trở về phòng/lobby. `CATALOG` và `CUSTOM-MAP` đều **PASS**;
evidence chính ở `local/runs/qa1219-custom-map-runtime-r16v/` (report SHA-256
`59f2e86f6302181f76b663ee883dcc8e24361b632388add42a890ef00ec4c8a9`).
Các raw BLOCKED/FAIL author probe và r14/r15 map-load được giữ nguyên; r16t là
lỗi timeout tham số của harness, r16u là invariant settlement chưa khai báo,
đều đã được phân loại và không dùng để chấm lỗi game. Đây là PASS VI runtime
trên candidate, chưa suy rộng sang EN/KO hoặc Windows 10 VM.

Các lượt này chạy sau checkpoint 18/12 trên cùng candidate/package đã ghim; chúng
kiểm tra lại các nhóm Shop/profile nhưng không cộng trùng vào aggregate 93 ID ở
dưới. `qa1219-shop-item-current` dùng package server
`qa1218-shop-l10n-v13-r4/BoomServer-current.tar.gz`, fixture standard và Wine VI:
`CATALOG`, `SHOP-OPEN`, `RC3-18` (mua, trừ Xu một lần, grant vào túi) và
`BOOM-EQUIP` (đăng ký/tháo Boom, DB) **PASS**. `SHOP-SELL`/`SHOP-SELL-NAME`,
`SHOP-FULL` bị **BLOCKED** vì fixture không có medal chưa trang bị hoặc trạng thái
đầy túi/Xu thiếu; `SHOP-CATEGORIES`, `SHOP-TEXT`, `GE-BUG-010/013/014` cần
oracle ảnh/manual recipe nên không suy PASS.

`qa1219-unlock-empty-regression` dùng fixture Unlock All sạch: `BAG-EMPTY`,
`RC3-14` (Xu 999999 và mua không trừ tiền), `RC3-4` (vàng profile/shop) và
`RC3-5` (level 585) **PASS**. Đây xác nhận Unlock All không tự bơm 14 trang vật
phẩm vào túi trên bản chạy hiện tại.

`qa1219-profile-decor-current` dùng fixture bốn SlotDeco: `PROFILE-REMOVE`,
`PROFILE-218` và `PROFILE-DECOR-SWITCH` **PASS**; `PROFILE-SWITCH` **BLOCKED**
vì fixture đã có slot 218 đang mặc nên không thỏa tiền điều kiện ca. Không có
thay đổi gameplay hay DB nguồn từ các lượt này; raw reports nằm trong
`local/runs/qa1219-*`.

Các probe placeholder cũ của `CUSTOM-MAP` ở `p502a-verify` và r14/r15 vẫn giữ
BLOCKED lịch sử, nhưng đã được thay thế cho **ca hiện tại** bằng r16v PASS ở
trên; không xóa hay sửa verdict raw cũ.

Lượt `qa1219-pet-swap-current` dùng fixture Pet hiện hành đạt **PET-SWAP PASS**:
đổi Bunny → Dragoni/Bé Bông, dùng thức ăn, tooltip, inventory, số dư và DB khớp.
`qa1219-rent-pet-current-r2` giữ **GEAR-RENT BLOCKED** vì runner chưa có recipe
để làm hết hạn trong phiên và kiểm lại góc nhìn peer; không coi việc fixture có
`expires_at` là bằng chứng runtime hết hạn.

`qa1219-shop-full-current` chạy lại `SHOP-FULL` trên package hiện tại với fixture
đầy túi/thiếu Xu và đạt **PASS**: thông báo từ chối đúng, không gửi giao dịch và
không làm thay đổi inventory/số dư. Đây là bằng chứng mới theo hash hiện tại,
không thay thế các lượt denial lịch sử.

`qa1219-ranked-lifecycle-fix` chạy lại Rank trên package sửa result-close
`qa1219-room-result-fix-server.tar.gz` (manifest
`933b7b1ac3f1a16afb29a2e0a9e8e058f302eb78f52bc24aeb1a6e2970fbff1c`, archive
SHA-256 `6204e0318ea7cb352633b68ff186603708ec5a8cd66fe4915cc4e6f26cfd74ba`).
Sau `175 → 202 → 86`, cả hai client nhận `return180` và
`native_tls_room_return_refreshed`; room chuyển `ending → idle`, không có
`native_tls_owned_stream_ended` và không tái hiện `errorcode=10`. Ca này đóng
**PASS_CORE** cho result-close/return batches. Harness vẫn timeout khi nhận diện
panel cuối và chưa xác nhận relogin đầy đủ, nên `RANKED-SUPER` lifecycle tổng thể
tiếp tục **BLOCKED**. Bằng chứng không thay thế FAIL/BLOCKED lịch sử.

Lượt kiểm tra tiếp `qa1219-ranked-lifecycle-fix-v4` trên archive thử nghiệm
`qa1219-room-result-fix-server-v3.tar.gz` (manifest SHA-256
`c6bd74768b8bad3dc06007024d9209c22f9f3e0c5b5746b72f09c7152f29b86a`, archive
SHA-256 `05ca9240fcd30fdf219706ea58efe36c71c3c4e1c48aa3f248e63553e192dc4`) vẫn
nhận đủ `175 → 202 → 86 → 180` và refresh, không có `errorcode=10` hay stream bị
đóng, nhưng ảnh sau kết quả vẫn giữ overlay Rank và harness không xác nhận được
lobby/relogin. Thử nghiệm gửi trễ `return241/return91` đã bị loại bỏ: guard lobby
chỉ hợp lệ sau khi membership đã rời phòng, trong khi nhánh `86` đang ở
`Ending`; không ghi nhận đây là bản sửa. Giữ `RANKED-SUPER` tổng thể
**BLOCKED**, không đổi verdict lịch sử và không đóng gói candidate v3 làm nền QA.

Probe timing `qa1219-ranked-lifecycle-timing-r1b` trên candidate có bản sửa
đóng kết quả cho thấy chuỗi phụ thuộc thời điểm: nếu chờ 7 giây sau `175` rồi
bấm thoát, hai phía nhận đủ `return180`, room chuyển `ending → idle` và không
có stream close; lượt bấm ngay sau bảng kết quả trước đó không nhận `180` và
đã đóng stream. Đây là bằng chứng **FLAKY/BLOCKED** cho timing của Rank, không
được nâng thành lifecycle PASS; cần một bản sửa hoặc kiểm chứng bounded cho
thao tác thoát sớm trước khi đóng `RANKED-SUPER`.

Lô runtime `qa1219-tournament-full-runtime-r4` trên archive cũ `qa1218-tournament-fix-server-r10.tar.gz`
đã tái hiện lỗi P0: sau QF có `175`, bấm thoát bảng kết quả hiện thông báo
`errorcode=10`/mất kết nối, không có `return180` hoặc refresh. Đây là raw FAIL
được giữ tại `local/runs/qa1219-tournament-full-runtime-r4/`.
Chạy lại cùng chuỗi trên archive đã sửa `qa1219-room-result-fix-server.tar.gz`
ở `qa1219-tournament-full-runtime-r5` đạt **QF result-close PASS**: hai stream
nhận `175 → 180`, refresh hoàn tất, ảnh sau thoát về danh sách phòng không còn
`errorcode=10` hay dialog lỗi. Tuy nhiên không phát sinh target `519`/bảng nhánh
mới sau QF, nên SF/Final/champion/reward runtime vẫn **BLOCKED**; không suy từ
QF PASS hoặc unit test thành nghiệm thu Giải đấu trọn chuỗi.

Lượt `qa1219-tournament-loss-verify-r2` trên bản sửa bổ sung xử lý thua Tứ kết,
server archive `qa1219-tournament-loss-server-r3.tar.gz` (SHA-256
`585726df24fcb0d0525dd9f8cd3d375fbbeed42900afb448cf31d1a0d74a54ff`, manifest
`a953fba65d52c571b90f2786d8307bb8d2c553bfc4530ece482d0c5d921a9d37`). Runtime
đã nhận `175 → 180`, trở về danh sách phòng không có `errorcode=10`; sidecar
`before.sqlite`/`after.sqlite` xác nhận người chơi `player_id=2` chuyển
`eliminated=false → true`, `round_stage=0 → 1`, `state=1`, `champion_name=null`
và `rewarded=0`. Nhánh xử lý mới không phát `135` thưởng vô cớ; `loss_recorded`
và DB persistence đều đúng. Unit regression `elimination_tournament` đạt 2/2.
Ca này đóng **TOURNAMENT-LOSS-BOOKKEEPING PASS** và phần result-close cho
QF thua; SF/Final/champion/reward thắng thật/reconnect runtime vẫn **BLOCKED**
vì chưa có lượt người chơi thắng liên tiếp qua các vòng. Evidence gốc giữ tại
`local/runs/qa1219-tournament-loss-verify-r2/`, không thay thế FAIL r4 hoặc
giới hạn QF r5.

Lượt bounded `qa1219-tournament-win-chain-r1` thử cùng recipe thao tác thắng
qua QF nhưng runtime vẫn settle nhánh thua (`eliminated=true`, không có `519`
mới sau thoát); không tính là ca thắng hoặc lỗi mới. Vì vậy vẫn giữ
`SF/Final/champion/reward` runtime ở **BLOCKED** cho đến khi có recipe thắng
người thật hoặc hai người hợp lệ.

Regression `room_io::p532_crash_hunter_tests` đạt **6/6** (bao gồm
`full_game_result_close_86_keeps_ending_membership_for_return_batches`).

Hồi quy PvP `qa1219-pvp-quit-result-fix` trên cùng archive sửa đạt
`PVP-QUIT PASS` (lane C, UI/action window/DB; 235,57 giây). Bằng chứng gồm
trận 2v2, các màn hình kết quả và lobby trở lại tại
`local/runs/qa1219-pvp-quit-result-fix/`; report ghim archive SHA-256
`6204e0318ea7cb352633b68ff186603708ec5a8cd66fe4915cc4e6f26cfd74ba`. Ca này
xác nhận nhánh đóng kết quả không làm hỏng PvP quit trên build hiện tại.

Lô nhiều người `qa1219-pvp-six-result-fix-r2` đạt `PVP-SIX PASS`: ba đội, sáu
kết quả, nhãn và thanh toán khớp trên cùng archive. Report ghim server SHA-256
`6204e0318ea7cb352633b68ff186603708ec5a8cd66fe4915cc4e6f26cfd74ba`; bằng chứng
ảnh, settlement và log ở `local/runs/qa1219-pvp-six-result-fix-r2/`. Đây là
kiểm hồi quy sáu phía cho nhánh result-close, không thay thế các ca Captain,
Rank hoặc Tournament chưa hoàn tất.

`qa1219-captain-six-result-fix` đạt `CAPTAIN-SIX PASS`: hai captain bị loại,
 sáu nhãn kết quả trên mỗi màn hình và toàn bộ thanh toán được kiểm trên archive
SHA-256 `6204e0318ea7cb352633b68ff186603708ec5a8cd66fe4915cc4e6f26cfd74ba`.
Evidence tại `local/runs/qa1219-captain-six-result-fix/`; các biến thể transfer,
drop và idle của Captain vẫn là ca riêng chưa được đóng.

`qa1219-tournament-qf-win-room-fix` trên archive sửa đạt **PASS_CORE/QF**:
hiển thị bracket, vào trận, 10 sự kiện đặt bom, hai stream `196` và hai kết
quả `175` với panel kết quả trên cả hai phía; snapshot DB giữ settlement sau
trận. Evidence ở `local/runs/qa1219-tournament-qf-win-room-fix/`. Chưa quan sát
được SF/Final, champion, phần thưởng nhánh và reconnect nên
`TOURNAMENT-BRACKET` tổng thể vẫn **BLOCKED**.

`qa1219-golem-win-result-fix` đạt **GOLEM-WIN PASS** trên cùng archive: hai
client hoàn tất MonGolem01, kiểm UI, action window, PERFECT/result, payout và
DB/lobby return. Evidence ở `local/runs/qa1219-golem-win-result-fix/`. Đây là
đường Monster thắng đầy đủ; các ca Boss hai giai đoạn và semantic AI vẫn giữ
verdict riêng (`PVE-BOSS`/`BOSS-*` chưa được suy PASS).

Sau khi bổ sung fixture `monster456-refs.json`,
`qa1219-boss-golem-result-fix-r3` đạt **BOSS-GOLEM PASS**: hai phía quan sát
đủ chuyển Boss → Golem, chuyển động Golem, relay, lobby return và DB trên
archive SHA-256 `6204e0318ea7cb352633b68ff186603708ec5a8cd66fe4915cc4e6f26cfd74ba`.
Evidence ở `local/runs/qa1219-boss-golem-result-fix-r3/`. Lượt r1 bị BLOCKED
do fixture thiếu preview, không phải lỗi gameplay; các ca Boss thắng/thua,
timeout và semantic PVE-BOSS vẫn chưa đóng.

`qa1219-boss-gauge-result-fix` đạt **BOSS-GAUGE PASS**: hai thanh HP đồng bộ
qua 9 hit, chuyển cam ở hit 5 và xử lý defeat ở hit 10; runner không tuyên bố
AI semantic. Evidence ở `local/runs/qa1219-boss-gauge-result-fix/`; ca này bổ
sung kiểm UI/relay cho Boss, không đóng `PVE-BOSS` hoặc các ca phase/timeout.

`qa1219-captain-six-idle-result-fix` đạt **CAPTAIN-SIX-IDLE PASS** trên archive
sửa: chỉ hai captain bị loại, đồng đội còn lại giữ trạng thái idle, sáu nhãn
kết quả và toàn bộ thanh toán đều khớp. Evidence ở
`local/runs/qa1219-captain-six-idle-result-fix/`; các ca Captain contact/transfer
và drop vẫn chưa được thay thế bằng kết quả này.

Hai probe Boss mới trên archive sửa giữ giới hạn rõ ràng: `qa1219-boss-win-result-fix`
**BLOCKED** vì người chơi bị loại khi mới dọn 11/18 Golem, chưa đủ điều kiện
thắng; `qa1219-pve-boss-semantic-fix` **BLOCKED** vì 8 giây idle không cho thấy
action/damage Boss có thể quy attribution. Evidence tương ứng nằm trong mỗi
thư mục run; không nâng PASS từ các ca `BOSS-GOLEM`/`BOSS-GAUGE` sang thắng Boss
hoặc AI semantic.

`qa1219-pve-mobs-result-fix` đạt **PVE-MOBS PASS**: chuỗi Monster thường kiểm
spawn/AI, damage đồng bộ hai phía, loss và win semantics trong cùng lượt Wine;
report và ảnh ở `local/runs/qa1219-pve-mobs-result-fix/`. Kết quả này đóng
phần Monster thường, không suy rộng sang Boss hai phase hoặc mode đặc biệt.

`qa1219-pvp-rewards-result-fix` đạt **PVP-REWARDS PASS**: hai trận liên tiếp,
đối chiếu receipt/UI/DB và invariant thưởng không nhân đôi trên archive sửa.
Evidence ở `local/runs/qa1219-pvp-rewards-result-fix/`; đây là kiểm settlement
đa vòng bổ sung cho các ca PvP 2P/6P đã ghi ở trên.

`qa1219-captain-six-contact-result-fix` đạt **CAPTAIN-SIX-CONTACT PASS**:
placement của đội trưởng bị loại được hủy đúng, hai captain eliminations được
settle một lần và sáu phía nhận kết quả/thanh toán phù hợp. Evidence tại
`local/runs/qa1219-captain-six-contact-result-fix/`; đây là kiểm contact riêng,
không thay thế các ca transfer/drop còn mở.

### CustomMap author probe · 19/12/2026

Các lượt bounded `qa1219-custom-author-probe-r1..r5` đã mở được hộp **MÁY TÍNH**,
Stage 23 và danh sách template bằng client thật; ảnh editor/template được giữ
trong run. Tuy nhiên cả năm lượt đều chỉ ghi `C→S 268` sub 9 và sub 1, không
ghi được `268` sub 2 (upload), không có `S→C 666`, và thư mục native
`accounts.sqlite.custom-maps` vẫn rỗng. Vì vậy `CUSTOM-MAP` tiếp tục
**BLOCKED** ở đường author/upload/store; không quy thành lỗi server hoặc PASS
chơi trận. Cần recipe điều khiển đúng nút LƯU/đường upload và fixture store
được tạo thành công trước khi kiểm chọn map, đồng bộ peer và trận 2P.

Lượt `qa1219-custom-map-fixture-r1` đã nạp một record normalized hợp lệ vào
store thử trước khi khởi động package chuẩn. Client vẫn chỉ phát `C→S 268`
sub 9/sub 1, không nhận `S→C 666` và không hiển thị card map; store file tồn
tại nhưng đường list/upload native chưa được nối vào UI. Đây là bằng chứng
**BLOCKED** bổ sung cho thiếu route/recipe runtime, không phải bằng chứng map
fixture được client chấp nhận. Ảnh, packet và `probe.json` nằm trong
`local/runs/qa1219-custom-map-fixture-r1/`.

### CustomMap author-to-room runtime · 19/12/2026 · candidate 100 ms

Runner dùng chung `tools/qa/custom_map.py` đã được nối vào `CUSTOM-MAP` và
chạy các lượt `qa1219-custom-map-runtime-r7..r15`. Từ r7 trở đi, client thật
đã tạo Stage 23, lưu map 15×13, phát `C→S 268 subtype=2`, tạo file
`CustomMap_*` và record trong store server, rồi quay lại lobby. Đây là
**PASS quan sát được cho author/upload/storage**, không kế thừa PASS trận.

Wine không thể mở lại danh sách có thumbnail: khi server trả ít nhất một entry
cho `268 subtype=9`, `CA.exe` mở `libcef` thumbnail rồi hiện `Program Error`;
ảnh `A-display.png` và cây cửa sổ giữ tại `qa1219-custom-map-runtime-r10`.
Đây là giới hạn đã được ghi trong hồ sơ F7 Wine, không quy thành lỗi gameplay.
Chạy với `KR_HEADLESS_NO_CEF=1` dùng đường MyPC native: r11–r15 nhận
`268 subtype=13`, hiển thị card map đã upload, tạo phòng, peer vào phòng và
thumbnail CustomMap ở cả phòng. Vì vậy phần **chọn map + vào phòng 2P = PASS
core** trên Wine headless.

Khi bấm `BẮT ĐẦU`, cả hai phía vẫn dừng ở thông báo “Đang tải bản đồ sáng tạo”;
không phát `C→S 104`/`S→C 196`, không có HUD, kết quả hoặc settlement. Lượt
r14/r15 giữ **BLOCKED (map-load/start lifecycle)**, không gọi là FAIL luật
gameplay vì chưa vào trận. Raw `rust-events.jsonl`, ảnh và actions nằm ở
`local/runs/qa1219-custom-map-runtime-r15/CUSTOM-MAP/1/`; r7–r6 và các FAIL
cũ vẫn giữ nguyên. Bước tiếp theo là khoanh packet `666 subtype=24`/điều kiện
load trước khi sửa server, sau đó chạy lại trận thật; nếu Wine tiếp tục không
đủ CEF thì nghiệm thu map gameplay trên Windows 10 VM theo M8.

#### P0 runtime follow-up · candidate 100 ms · 19/12/2026

- `qa1219-pve-boss-current-r2` chạy đúng recipe `PVE-BOSS` trên server package r10, client 100 ms và fixture Monster hiện tại. Hai client vào `MonWarsBBR`, nhưng probe idle 8 giây không ghi placement, death hoặc action stream quy được cho boss; giữ **BLOCKED** ở oracle/AI semantic, không suy ra boss không hoạt động và không sửa gameplay. Bằng chứng: `local/runs/qa1219-pve-boss-current-r2/PVE-BOSS/1/boss-ai-probe.json`. Lượt r1 chỉ lỗi khóa runner `Errno 11`, không tính kết quả.
- `qa1219-ranked-super-lifecycle-current` đã hoàn tất queue → bot room → Ready → trận → `S→C 175` và chụp bảng kết quả; sidecar trước lifecycle giữ ELO/history. Khi bấm rời bảng kết quả, client không về room trong thời hạn (`TimeoutError`), nên lifecycle/relogin vẫn **BLOCKED**. Raw evidence giữ tại `local/runs/qa1219-ranked-super-lifecycle-current/`; không nâng hoặc hạ PASS_CORE lịch sử.
- `qa1219-tournament-followup-current` trên package r10 đạt QF entry/gameplay/result và hai stream `196/175`, người chơi thua bot như dự kiến; snapshot sidecar vẫn chưa có chuyển nhánh. Đây là **PASS_EXPECTED_LOSS** cho QF, không đóng SF/Final/champion/reward/reconnect. Evidence: `local/runs/qa1219-tournament-followup-current/`. Contract `f6_matchmaking_tournament` đạt 7/7 riêng, không thay thế runtime.
- `qa1219-plaza-peer-current` dùng hai client cùng package và vào Quảng trường đồng thời; cả hai stream nhận `653` input, ảnh hai phía được lưu trước/sau khi A di chuyển. Đây là **PASS_CORE** cho đồng bộ input cơ bản; cổng/Shop, relogin và persistence vẫn chưa kiểm. Evidence: `local/runs/qa1219-plaza-peer-current/probe.json`.

Các lượt trên không cộng trùng vào aggregate 93 ID; các ca P0 còn thiếu vẫn giữ trạng thái lịch sử.

## Tổng hợp trực tiếp candidate hiện tại · 19/12/2026

Tổng hợp tự động từ các `qa1218-*/qa_report.json`, `qa1219-*/qa_report.json`
mới nhất theo từng ID và các follow-up runtime cùng candidate (93 ca, không cộng
trùng giữa các lượt):
**92 PASS, 0 FAIL, 2 BLOCKED, 0 NOT TESTED,
0 FLAKY**. Theo mức: P0 **62/62 PASS, 0 FAIL, 0 BLOCKED**;
P1 **28/29 PASS, 1 BLOCKED**;
P2 **2/2 PASS**. `PVP-SIX` và `CAPTAIN-SIX` đã PASS sau retry có kiểm soát;
`CAPTAIN-SIX-CONTACT` vẫn giữ kiểm riêng cho placement hậu captain.
Blocker đồng bộ
`GOLEM-SYNC` của client nguồn 200 ms vẫn được giữ riêng trong lịch sử, còn candidate
100 ms đã PASS.
Sau khi đóng `BAG-EXPAND`, hai BLOCKED ID runtime còn lại trong aggregate là
`GEAR-CYCLE` và `GE-BUG-013`; các FAIL/BLOCKED fixture hoặc harness lịch sử
khác vẫn được giữ riêng. `GE-BUG-010` và `GE-BUG-014` đã có recipe và PASS trên
candidate hiện tại, nhưng không được suy rộng sang toàn bộ catalog. `PVE-BOSS`, `BOSS-GOLEM` và `MAP-LOCALE` đã có
bằng chứng candidate hiện tại ở các mục trên; FAIL/BLOCKED cũ của client hoặc
harness khác hash vẫn giữ nguyên. `BOSS-GOLEM` đã PASS trên candidate 100 ms hiện tại, còn FAIL lịch sử của client
nguồn 200 ms vẫn được giữ như blocker riêng. Các số này chỉ áp dụng cho
đúng candidate VI đã ghim trong các run; không thay thế baseline RC2/RC3/RC4
hay kế thừa PASS lịch sử khi đổi hash.

Lượt `qa1218-map-ko-current-r2` bị chặn trước khi tạo build manifest vì Wine
không chạy trong namespace mạng; lượt `qa1218-map-ko-current-r3` đã chạy với
`unshare -Urn` nhưng client dừng ở bước chọn phòng (`GOLEM-SYNC FAIL: expected
choose`), nên không có ảnh Monster picker hợp lệ để chấm `MAP-LOCALE`. KO vẫn
giữ **BLOCKED**, không suy PASS từ ảnh phòng. Đây là giới hạn harness/chuỗi thao
tác hiện tại, chưa phải kết luận bản dịch sai.

Đợt kiểm tĩnh mới thêm hồi quy cho các SKU golden của GE-BUG-010 và GE-BUG-013,
cùng ba mã mở rộng túi 1/5/10 trang và trần 40 trang:
áo Tab 0/6/255 giữ layer outfit, còn MotionBlur, cánh và kính giữ đúng lớp
CharDeco. Bảy test `stock_items` PASS; đây chỉ là kiểm ánh xạ dữ liệu, không
đóng phần Shop runtime hoặc `GEAR-CYCLE`.

Lượt T1 `qa1218-t1-final` trên cùng server candidate đạt `CATALOG PASS`
(373 map geometries, 8.165 stock rows), `L10N PASS` và `RUST PASS` (46 test).
Evidence/nhật ký ở `local/runs/qa1218-t1-final/`; đây chỉ là kiểm dữ liệu,
linter và regression Rust, không thay thế các ca Wine hành vi ở dưới.

### Chẩn đoán Rank/Bot và kiểm wire · 18/12/2026

Lượt `qa1218-ranked-super-runtime-botroom-single-final` xác nhận một người
được ghép vào phòng có bot (`bot_match_room_hosted`) và server phát `S→C 519`;
ảnh cuối vẫn ở bảng **CAO THỦ BOOM**, chưa có Ready, trận hoặc settlement nên
`RANKED-SUPER` vẫn **FAIL_RUNTIME**. Đây là bằng chứng đường tạo phòng/relay,
không phải PASS gameplay. Trong khi rà evidence, logger diagnostic đã được sửa
để giải mã body 519 bằng mặt nạ số nguyên KR (`read_uint`), thay vì đọc
little-endian thô khiến session/room hiển thị sai. Payload và thứ tự packet
không đổi; regression `diagnostic_target519_decoder_matches_obfuscated_wire_scalars`
đã được thêm vào bộ test Rust. Không nâng hoặc xóa các FAIL/BLOCKED lịch sử.

Lượt đóng gói lại với binary release mới `c46b7d1ea5f905325c5cabc1717c4161cfc85c74cdf874aef8da5299b6c1d436`
(`qa1218-ranked-super-runtime-botroom-single-decoder-r4`) dừng trước
readiness với mã S1 `1`; không có ảnh hoặc packet runtime hợp lệ và không được
dùng để thay đổi verdict. Cần tạo package từ manifest/config hiện tại trước
lượt xác minh decoder tiếp theo.

Package đã được tạo lại đúng sidecar (`manifest.sha256`), binary giữ hash
`c46b7d1e…`, archive tạm `5097995d…`. Lượt
`qa1218-ranked-super-runtime-botroom-single-decoder-r5` khởi động S1 thành
công và ghi `bot_match_room_hosted (session=1, room=1)` cùng delivery `519`
được giải mã đúng `(session=1, room=1)`. Client vẫn ở panel Rank sau 18 giây,
không Ready/trận/settlement; vì vậy `RANKED-SUPER` tiếp tục **FAIL_RUNTIME**.
Đây là bằng chứng đã loại trừ lỗi target tuple/logger, khoanh phần còn lại vào
client state hoặc payload/sequence sau `519`.

Lượt `qa1218-ranked-super-sidecar-r3` trên cùng candidate 100 ms đã vượt qua
đường client đầy đủ: Rank queue → bot room → Ready → trận → đặt bom → bảng kết
quả. Ảnh `010-A-match.png`, `013-A-result.png`, sự kiện `519/196/175/202` và
sidecar `sidecar-before-close.f6_ranked.sqlite` là bằng chứng runtime. Settlement
được ghi thật cho player 2: `ELO 1000 → 983`, `losses +1`, history
`queue_kind=cajjang_672`, không có bracket giả. Lượt `r7` lặp lại cùng settlement
và bảo toàn sidecar trước cleanup. Vì chưa hoàn tất được đường UI rời bảng kết
quả về lobby rồi relogin (client giữ room/result transition), `RANKED-SUPER` được
hạ thành **PASS_CORE / LIFECYCLE_BLOCKED**, không nâng thành PASS hoàn chỉnh; các
FAIL lịch sử và yêu cầu rejoin vẫn giữ nguyên. Evidence: `local/runs/qa1218-ranked-
super-sidecar-r3/` và `...-r7/`.

Lượt `qa1218-tournament-room-probe-r2` kiểm UI/runtime bằng client thật trên
package có bot và decoder mới: tạo phòng → `.giaidau` → hiện bảng đấu loại 8 vị
trí (1 người + 7 bot), server ghi `TournamentElim695`, tạo bot room và phát
`S→C 519` với tuple đã giải mã `(session=2, room=2)`. Đây là **PASS_CORE** cho
đường mở bảng/seed/room target; chưa quan sát được QF → SF → Final, champion
reward hoặc reconnect nên các phần đó vẫn **NOT TESTED**. Evidence:
`local/runs/qa1218-tournament-room-probe-r2/`.

### Hàng đợi mode ưu tiên hiện hành · 18/12/2026

Theo chỉ đạo mới nhất, mọi lô runtime trước Shop phải ưu tiên theo thứ tự:
`PVP-FOUR`/`PVP-SIX` (P0), `RANKED-SUPER` (P0), `PVE-MOBS`/Monster (P0),
`PVE-BOSS`/`BOSS-*`/`CAPTAIN-*` (P0), `TOURNAMENT-BRACKET` (P0), rồi
`PLAZA-SQUARE` (P1), `PLAZA-FISHING` (P1) và `CUSTOM-MAP` (P1). Năm ca
cuối được đăng ký thêm trong đợt này. Lô gate có giới hạn
`local/runs/qa1218-priority-modes-runtime-gate-r1/` giữ nguyên BLOCKED lịch sử.
Đã mở probe runtime trên đúng candidate 100 ms: `TOURNAMENT-BRACKET` đạt
**PASS_CORE** khi mở nhánh 8 hạt (1 người level 55 + 7 bot), `PLAZA-FISHING`
đạt **PASS_CORE** cho Pond1 → cast → bite → catch, thưởng +500 Lucci đúng một
lần; `RANKED-SUPER` **FAIL_RUNTIME** vì hai tài khoản level 55 đều vẫn ở panel
sau `BẮT ĐẦU`, không có waiting/countdown/room; `CUSTOM-MAP` tiếp tục
**BLOCKED** vì danh sách chỉ có placeholder và chưa có map store fixture.
`PLAZA-SQUARE` mới xác nhận vào Pond1, đồng bộ stage/actors và nền Quảng trường;
Shop, cổng, peer và quay lại sảnh vẫn mở. Các kết quả này chưa cộng vào aggregate
93 ca cho đến khi có report chuẩn của runner; không kế thừa PASS lịch sử khác hash.

Lượt `qa1219-plaza-square-current-r1` trên candidate 100 ms đã đóng thêm chuỗi
runtime ngắn: `!plaza` → nhận `native_tls_c4_square_staged/loaded`, ảnh render
Quảng trường thật (`004-A-plaza.png`), gửi input di chuyển (`647/648/653`), bấm
Back và nhận `native_tls_c4_plaza_returned`, rồi trở lại lobby; server còn ghi
`690/549` cho luồng rời khu. Đây là **PASS_CORE** cho stage, input cục bộ và
back-lifecycle. Peer movement, Shop/cổng trong Plaza và relogin vẫn chưa kiểm,
nên tổng ca `PLAZA-SQUARE` giữ **PARTIAL**.

Bản đóng gói lại sau sửa Tournament — 18/12

`qa1218-tournament-fix-server-r5.tar.gz` được tạo lại bằng `tools/rust_service_package.py` từ toàn bộ binary release, manifest được kiểm tra thành công (SHA-256 archive `18b18452671bf12f77694202684bb9e7e1e7f2f57b3af0be172ff91ee3490aa4, manifest `a1d547a56613b61ff5de86d7a8b5a93a678870432a1f76355e68565c038056bf). Runtime smoke `qa1218-tournament-fix-runtime-r2` dùng package này đã mở được launcher/lobby và gửi request global `C→S 695` với `tournament_id=0xFFFF`; ảnh cuối vẫn là phòng/lobby, không quan sát được `S→C 519`, bracket QF, trận loại trực tiếp hoặc champion settlement. Vì vậy bản sửa route target được kiểm static/unit nhưng chưa đóng runtime; `TOURNAMENT-BRACKET` giữ `PASS_CORE`, phần QF/SF/final/reconnect/reward giữ **NOT TESTED**. Lượt r2 kết thúc với lỗi harness khi probe đọc DB tạm sau khi Batch dọn prefix; không dùng lỗi harness làm lỗi gameplay.


Lượt kiểm lại Plaza/Fishing trên package đã đóng gói r5 — 18/12

`qa1218-priority-plaza-probe-r2` xác nhận chuỗi lobby → chuyển kênh → Quảng trường (`495`) và nhận actors (`496`), sau đó dừng ở bước quan sát; chưa kiểm Shop/cổng, peer movement, back-lobby hoặc relogin nên Plaza giữ **PARTIAL**. `qa1218-plaza-fishing-runtime-r4` chạy Pond1 → mở hộp → chọn cần/mồi → cast → bite → catch; event `664` ghi `fish_caught=true`, thưởng `500`, số dư tăng đúng một lần. Lượt `r5` chụp thêm thao tác sau catch nhưng không tạo thêm event catch và số dư không tăng thêm; giữ invariant không nhân đôi ở mức quan sát được. Persistence sau relogin, góc nhìn peer và hết phiên vẫn **NOT TESTED**. Hai run dùng server archive `qa1218-tournament-fix-server-r5.tar.gz` (SHA-256 `18b18452671bf12f77694202684bb9e7e1e7f2f57b3af0be172ff91ee3490aa4).

Lượt `qa1219-plaza-fishing-persistence-r1` chạy lại Pond1 với fixture 55: nhận
`native_tls_plaza_fishing_bite_651` và một `664 fish_caught=true, lucci_earned=500`,
số dư `1840200 → 1840700`; một lần nhấn Space sau khi bắt không tạo catch mới.
Đây là **PASS** cho bắt cá và invariant không nhân đôi trong phiên. Cố gắng thoát
để relogin bị kẹt ở transition Pond, nên persistence sau đăng nhập lại vẫn
**BLOCKED**, không suy PASS từ DB cùng phiên.

Lượt `qa1219-plaza-shop-peer-r1` dùng cùng client candidate (`CA.exe`
`a94eb884…`, manifest `4b24d062…`, VI) và server archive r10
(`5259b13b…`). Client A mở Shop từ Quảng trường, nhận
`native_tls_c4_square_shop_573_ack` và catalog thật có sprite/giá; đóng Shop về
Square rồi đi qua portal tọa độ KR đến `LobbyCaffe01`, nhận zone snapshot/
`square_loaded` và ảnh `011-A-cafe.png`. Đây là **PASS_CORE** cho Shop-entry/exit
và cổng Square → Caffe trên một client; chưa thay thế kiểm peer projection sau
đổi zone hoặc relogin.

Lượt Tournament runtime `qa1218-tournament-fix-runtime-r6` đã ghi riêng ảnh trước/sau khi nhập `.tournament`: client hiển thị thông báo `ID bạn nhập không hợp lệ` và không phát sinh event `695`; đây là đường shortcut chat không được client chấp nhận trong trạng thái lobby, không đủ để kết luận server route hỏng. Không cộng lượt này vào PASS/FAIL gameplay; đường vào Tournament bằng UI/packet thực vẫn cần recipe riêng.

`qa1218-plaza-fishing-explore-r5` mở rộng bằng chứng Plaza: shortcut → stage → actors → ảnh render Pond1 hợp lệ, di chuyển sang phải, rồi rời Plaza và trở lại lobby (`native_tls_c4_plaza_returned`). Shop/cổng và góc nhìn peer chưa được kiểm, nên giữ **PARTIAL**; ảnh `probe-plaza.png` và `probe.json` là bằng chứng render/runtime riêng.

Repo có bằng chứng runtime lịch sử: rank ở `local/runs/p501a-verify/`, Plaza ở
`local/runs/p501b-verify/` và `p496-plaza-verify/`, câu cá ở
`local/runs/p502b-verify/`, map sáng tạo ở `local/runs/p502a-verify/`, và nhánh
giải đấu ở `local/runs/p517-bot-matchmaking-proof/`. Các run này dùng hash/build
cũ, nên chỉ làm hướng dẫn thao tác và golden candidate; không kế thừa PASS cho
candidate 100 ms hiện tại. Kiểm tĩnh Rust hiện tại sẽ được lưu riêng, còn runtime
phải kiểm ghép trận/luật/kết quả/DB/lifecycle thật trên gói hiện tại.

Lô contract hiện tại `local/runs/qa1218-priority-modes-static-r1/` trên HEAD
`ed62fac3` đạt **97/97 test Rust**, gồm Plaza/social, CustomMap store/admin/wire,
F6 event runtime, policy kinh tế và mode wire; `test_run_qa` **33/33** và
`check_docs` **PASS**. Đây là bằng chứng tĩnh/contract, không thay thế các ca
runtime. Các ca đã mở recipe được ghi ở bảng follow-up bên dưới; những phần chưa
có fixture hoặc chưa chơi đủ trận vẫn giữ `BLOCKED`/giới hạn riêng.

Lô contract bổ sung `local/runs/qa1218-priority-modes-contract-r2/` trên HEAD
`3511c124` đạt **6/6** test `f6_matchmaking_tournament`, bao gồm ghép Rank,
settlement ELO và tiến nhánh Giải đấu. Đây chỉ là bằng chứng Rust/server; không
đóng kiểm UI, packet thực, trận Wine hoặc khôi phục phiên của hai ca P0.

Lô contract `local/runs/qa1218-priority-modes-contract-r4/` trên HEAD
`87adab51` đạt **36/36** test: CustomMap store 16, Plaza/social 7, F6 runtime
13. Lô này xác nhận policy, quota, relay/portal, fishing/event invariants và
idempotency ở server; vẫn không thay thế kiểm client Wine, sprite, thao tác
chuột, packet thực hoặc trận/lifecycle hai phía.

### Follow-up runtime priority modes · candidate 100 ms · 18/12/2026

Các probe dùng cùng cặp gói candidate (`client CA.exe` SHA-256
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, manifest
`4b24d062ea5ef5ba40632d9f3e0330fd5134bd8279a84cb70d10d6bd2cf21d98`, server
archive `a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f`).

| Ca | Trạng thái hiện tại | Bằng chứng | Giới hạn còn mở |
|---|---|---|---|
| `RANKED-SUPER` | **PASS_CORE / LIFECYCLE_PASS** | `qa1219-ranked-lifecycle-candidate-100-r8/`; queue → bot room → Ready → trận → result → đóng sớm → logout/relogin, `return180` hai stream, sidecar ELO/history | Chuỗi thắng liên tiếp, promotion/champion/reward mùa chưa kiểm; giữ FAIL lịch sử build khác |
| `TOURNAMENT-BRACKET` | **FULL_PROGRESSION_PASS / RECONNECT_PASS** | `qa1219-tournament-win-chain-r7/`; 8 hạt → QF → SF → Final, champion `pipiz`, `rewarded=1`, sidecar giữ nguyên sau logout/relogin | EN/KO chưa kiểm; giữ FAIL/BLOCKED lịch sử build khác |
| `PLAZA-SQUARE` | **PASS external / PASS_CORE probes** | `local/runs/qa1219-plaza-square-manifest-r1/manifest.json` ghép bốn probe cùng hash: entry/render, peer movement, Shop roundtrip, Square→Caffe portal, lobby exit và relogin | Chỉ LobbySquare và portal Square→Caffe; các portal khác, persistence câu cá và candidate exact vẫn chưa đóng |
| `PLAZA-FISHING` | **PASS** | `qa1225-plaza-fishing-regression-r12/`; Pond1 → cast/bite/catch, +500 Lucci, không thưởng kép, logout/relogin cùng DB vẫn giữ số dư | Peer view và hết phiên chưa kiểm; giữ các FAIL/BLOCKED lịch sử riêng |
| `CUSTOM-MAP` | **PASS** | `qa1219-custom-map-runtime-r16v/`; author/upload/store, hai client đồng bộ, vào trận, kết quả và lifecycle phòng khớp | EN/KO và biến thể map khác chưa kiểm; giữ các FAIL/BLOCKED lịch sử r1–r16u |

`RANKED-SUPER` đã vượt blocker gameplay cốt lõi trên candidate 100 ms; blocker còn
lại là lifecycle/rejoin. Chỉ chuyển trọng tâm Shop/item sau khi hoàn tất các nhánh
Tournament và Plaza còn mở ở bảng trên.
Không sửa hoặc xóa các run FAIL/BLOCKED cũ; raw probe và fixture giữ trong
`local/runs/qa1218-priority-fixtures/` để lặp lại.

Lượt chẩn đoán `qa1218-ranked-super-runtime-trace-r5/` đã chạy trên bản sao tạm
của server candidate sau khi sửa đúng pin `manifest.json` (archive candidate gốc
không bị thay đổi). Trace cho thấy hai client nhận đủ delivery `S→C 716, 680,
685, 691` sau ghép, rồi tiếp tục nhận các gói ladder `690/695/696/701/702/678/676`,
nhưng ảnh cuối vẫn ở panel `CAO THỦ BOOM`; vì vậy lỗi hiện được khoanh vào
wire/body hoặc khả năng tương thích UI client, không còn là thiếu queue dispatch.
Body hex chỉ phục vụ phân tích và nằm ở `local/runs/qa1218-ranked-super-runtime-
trace-r5/f6_delivery_trace.json`; bản trace chưa phải candidate nghiệm thu và
không nâng trạng thái `RANKED-SUPER` khỏi **FAIL_RUNTIME**. Bản vá ghi trace trong
worktree `qa/priority-runtime-1218` vẫn là diagnostic chưa commit.
Lượt `cargo test --manifest-path rust/Cargo.toml -p kr-service
f6_matchmaking_tournament --locked` sau chẩn đoán đạt **7/7**, nhưng đây chỉ là
contract/engine evidence; không thay thế lỗi client Wine ở trên.
Probe bổ sung `qa1218-ranked-super-runtime-botroom-r1/` dùng bản sao tạm bật
bot-room/room target cũng giữ cả hai client ở panel sau `BẮT ĐẦU`; không được
dùng kết quả này để thay đổi candidate chính thức. Giả thuyết “chỉ thiếu room
đích” vì vậy chưa đủ giải thích, tiếp tục giữ **FAIL_RUNTIME** và tách kiểm
payload/client state khỏi kiểm matchmaking server.

Bản sửa `9c8a6ae4` sửa lỗi đường vào Giải đấu: khi mở bracket bằng `C→S 695`
với `tournament_id=0xFFFF`, server trước đây chỉ gửi bảng `527/706` mà bỏ
`S→C 519` tới phòng bot; client vì vậy có thể đứng ở bracket dù đã seed đủ 8
người. Nhánh mới phát `519` cho cả lượt mở bracket toàn cục khi bot filler trả
về phòng hợp lệ. Regression `f6_matchmaking_tournament` đạt **7/7** và test
bracket kiểm cả `session=7, room=7007`; đây là bằng chứng server/packet, chưa
đóng runtime Wine. Cần build candidate riêng, kiểm lại mở bracket → trận →
chuyển đủ Tứ kết/Bán kết/Chung kết, thưởng champion và reconnect; nếu không có
phòng bot hợp lệ thì giữ nguyên BLOCKED/FAIL, không suy PASS từ unit test.


### Tournament QF follow-up · candidate 100 ms · 19/12/2026

Hai lượt có giới hạn `local/runs/qa1218-tournament-followup-r2/` và
`qa1218-tournament-qf-win-r1/` chạy đúng chuỗi UI: mở `.giaidau` → bảng 8 hạt
(1 người + 7 bot) → đóng bảng → Ready → Start → di chuyển/đặt bom. Client vào trận
thật, nhận `S→C 196`, nhiều `159`, rồi `S→C 175` trên cả hai stream và hiện bảng
kết quả (`010-A-result.png`/`008-A-result.png`). Cả hai lượt đều cho người chơi
`pipiz` **THUA**, bot thắng PERFECT; đây là **PASS** cho QF entry/gameplay/result
và **PASS_EXPECTED_LOSS** cho nhánh thua.

Bằng chứng sidecar được sao chép trước cleanup và hash trong `followup.json`:
bracket vẫn `round_stage=0,state=1,champion_name=null,rewarded=0`, đúng với việc
người duy nhất bị loại; không dùng kết quả này để chấm nhánh thắng. Chuyển
QF→SF, champion, phần thưởng và reconnect vẫn **NOT TESTED**; cần đúng một lượt
thắng có oracle kết quả trước khi nâng verdict, không lặp trận vô hạn.

### 100 ms candidate on current server · 18/12/2026

Lượt `qa1218-golem-100-current-r1` dùng client 100 ms đã pin trong
`qa1217-v13-package/LANBoom-Linux.tar.gz` (SHA-256
`95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`) với
server candidate hiện tại `BoomServer-current.tar.gz` (SHA-256
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f`).
`GOLEM-SYNC`, `BOSS-GOLEM`, `BOSS-GAUGE` và `BOSS-CLOCK` đều **PASS**; relay,
hai phía, lobby và DB khớp. Lượt `qa1218-pvp-four-100-current-r1` tiếp tục
`PVP-FOUR PASS` và `PVP-REWARDS PASS`. Đây là bằng chứng candidate 100 ms trên
server hiện tại, không thay thế FAIL/BLOCKED của client nguồn 200 ms; pipeline
100 ms đã có trong main từ `f365054a`.

Sau khi lô này PASS, commit `cae80d92` đổi mặc định builder phát hành VI/EN/KO
sang 100 ms; rollback vẫn tường minh bằng `--golem-interval-ms 200`. Bộ kiểm
`tools.test_player_package` và `tools.test_rust_service_package` đạt 62/62,
docs checker đạt. Đây là thay đổi pipeline/candidate, chưa phải phát hành hay
GitHub Release; các ca nguồn 200 ms FAIL/BLOCKED vẫn được giữ nguyên lịch sử.

Lượt `qa1218-boss-defeat-100-current-r1` bổ sung `BOSS-DEFEAT PASS` trên
cùng cặp 100 ms/server hiện tại: chuỗi Boss → Golem, HELP/loss panels và
settlement khớp hai phía. Candidate 100 ms hiện đã có bằng chứng đồng bộ,
Boss outcome và PvP reward trên server hiện tại; các mode sáu ghế và EN/KO
vẫn giữ coverage riêng.

Lượt `qa1218-decor-set-100-current-r1` chạy lại `BAG-DECOR-SET` trên cùng
candidate 100 ms/server hiện tại: bốn SlotDeco 220/223/225/226 được gắn và tháo
độc lập, UI/action window và snapshot DB khớp, không thay đổi số dư ngoài thao
tác kiểm soát. Evidence ở `local/runs/qa1218-decor-set-100-current-r1/`;
đây là bằng chứng hành vi cho đồ đã sở hữu, không suy rộng sang sprite Shop,
giá/mua hoặc hiệu ứng nhìn từ peer.

Lượt `qa1218-bomb-collide-100-current-r1` đạt `BOMB-COLLIDE PASS` trên cùng
candidate: hai người chơi đặt bom cùng ô, relay chỉ giữ một bom và hủy placement
trùng, cả hai đặt lại rồi bị loại đúng, hai receipt/DB settlement khớp và không
phát sinh thay đổi ngoài trận. Evidence ở
`local/runs/qa1218-bomb-collide-100-current-r1/BOMB-COLLIDE/1/`; ca nguồn
200 ms và các FAIL/BLOCKED lịch sử vẫn giữ nguyên.

Lượt đầu `qa1218-bomb-hold-100-current-r1` giữ trạng thái **FAIL** trong raw
evidence vì runner cũ đòi auto-repeat khi giữ Space. Đối chiếu bằng chứng KR và
lượt `qa1216-bomb-hold-oracle` xác nhận giữ phím chỉ yêu cầu một placement được
cả hai phía nhận, sau đó đặt lại thành công khi nhả. Sau khi sửa oracle (không
đụng gameplay), `qa1218-bomb-hold-100-oracle-r2` đạt **PASS** với cùng hash
client/server; evidence ở `local/runs/qa1218-bomb-hold-100-oracle-r2/` và raw
FAIL vẫn được giữ nguyên.

Lượt `qa1218-shop-bag-open-100-current-r1` đạt `SHOP-OPEN PASS` và
`BAG-OPEN PASS`: mở Shop rồi quay lại đúng lobby, mở túi rồi đóng lại, UI/action
window, số dư, trang bị và DB đều không đổi ngoài thao tác kiểm soát. Evidence
nằm tại `local/runs/qa1218-shop-bag-open-100-current-r1/`.

Lượt `qa1218-pvp-lifecycle-100-current-r1` đạt `PVP-HOST-DROP PASS`: host mất
kết nối trong trận, khách nhận kết quả một lần, host đăng nhập lại đúng phòng
không nhận Ready/reward sai; UI/action window và DB khớp. Cùng lượt,
`PVP-QUIT` lần đầu là **NOT TESTED** vì client B khởi động chậm và `xdotool`
timeout trước khi vào trận. Retry một lần trong phiên sạch
`qa1218-pvp-quit-100-current-r2` đạt **PASS**: host thoát, chỉ lượt loại cuối
kết thúc trận, kết quả/settlement và DB khớp. Raw timeout ban đầu vẫn giữ tại
`local/runs/qa1218-pvp-lifecycle-100-current-r1/`, evidence PASS ở
`local/runs/qa1218-pvp-quit-100-current-r2/PVP-QUIT/1/`.

Lô `qa1218-profile-remove-switch-100-current-r1` trên fixture Unlock All đúng
điều kiện đạt `PROFILE-REMOVE PASS`: tháo 217/218, đổi hồ sơ, mở lại và khôi
phục đúng DB. `PROFILE-SWITCH` trong cùng lô bị BLOCKED vì ca trước đã gắn
+15; sau khi tạo bản sao fixture cô lập với +15 nằm trong túi,
`qa1218-profile-switch-100-current-r1` đạt `PROFILE-SWITCH PASS`, giữ 217 và
khôi phục 218 đúng sau đổi nhân vật. Evidence lần lượt ở
`local/runs/qa1218-profile-remove-switch-100-current-r1/` và
`local/runs/qa1218-profile-switch-100-current-r1/`; fixture gốc không bị sửa.

Lượt `qa1218-backdrop-100-current-r1` đạt `BAG-BACKDROP PASS` với fixture cô
lập chỉ còn 1600140: vật phẩm vào đúng ô 220, tháo ra được, tiêu đề hồ sơ,
số dư và DB giữ nguyên ngoài thao tác kiểm soát. Evidence ở
`local/runs/qa1218-backdrop-100-current-r1/BAG-BACKDROP/1/`; không suy rộng
sang sprite hoặc các món trang trí khác.

Lượt `qa1218-backdrop-legacy-100-current-r1` đạt `BAG-BACKDROP-OLD PASS`
trên DB copy với fixture legacy slot 219. Vật phẩm nền cũ được hiển thị đúng,
gắn/tháo không làm thay đổi số dư ngoài thao tác kiểm soát, và trạng thái DB
khớp sau khi quay lại sảnh. Evidence ở
`local/runs/qa1218-backdrop-legacy-100-current-r1/BAG-BACKDROP-OLD/1/`.
Đây là ca runtime bổ sung cho nhánh dữ liệu legacy; không suy rộng sang toàn bộ
danh mục nền/cờ/sàn hoặc hiệu ứng nhìn từ peer.

### RC3-16-17 l10n + Shop sprite runtime regression · 18/12/2026

Lượt `qa1218-shop-l10n-v13-r7` đã chạy lại đầy đủ trên Wine với client VI
candidate `local/runs/qa1218-shop-l10n-v13-r4/LANBoom-Linux.tar.gz` (archive
SHA-256 `533eb886fa64f1b2d6cb0c9d585601e61aadde6776e310545fa9aae1118aabc3`,
manifest pack `8d1592357d6f050ce8d0e1cb55da0c72a54602dabbdfb15826857ce4e699c9c5`).
Server là candidate build từ main sau `dbd19ad8`, binary SHA-256
`8ced94b6f47bb1f45f1903d8be5f913a0a211cd5a4bddbe4758989f669afba7d`, archive
`local/runs/qa1218-shop-l10n-v13-r4/BoomServer-current.tar.gz` SHA-256
`a61033c310f218713e78989fecf9d5384fc3b5cadab0030fe53a19458d64093f`.
`CATALOG PASS` (373 map geometries, 8.165 stock rows) và `RC3-16-17 PASS`:
tooltip Pet không còn literal, hai boom và bảy nón đều khớp sprite tham chiếu;
tài khoản, số dư và kho không đổi ngoài giao dịch kiểm soát. Evidence nằm tại
`local/runs/qa1218-shop-l10n-v13-r7/RC3-16-17/1/`.

Các lượt r2–r6 chỉ là lỗi đóng gói/layout hoặc server candidate cũ, giữ nguyên
raw evidence và không cộng vào kết quả. PASS này chỉ áp dụng cho cặp hash candidate
trên; không nâng các FAIL/BLOCKED lịch sử của RC2/RC3/RC4.

Lượt `qa1218-shop-gift-r2` đạt `RC3-19b PASS`: A tặng một vật phẩm cho B,
người nhận thấy đúng món sau đăng nhập lại, số dư người gửi bị trừ đúng một
lần và DB/biên nhận không có giao dịch kép. Evidence ở
`local/runs/qa1218-shop-gift-r2/RC3-19b/1/`; đây là kiểm hành vi tặng quà
trên VI candidate, không suy rộng sang mọi SKU hoặc giao diện EN/KO.

Lượt `qa1218-gear-peer-r4` đạt `GEAR-PEER PASS`: bốn trạng thái gắn/tháo
217 và +15 được kiểm trên hai client, projection huy hiệu và slot độc lập khớp
golden KR, sau đó khôi phục DB đúng. Evidence ở
`local/runs/qa1218-gear-peer-r4/GEAR-PEER/1/`; fixture copy chuẩn S1 dùng
candidate 100 ms, không thay đổi fixture gốc và chưa đóng kiểm toàn bộ nhóm
CharDeco/IDDeco/hiệu ứng peer.

Lô `qa1218-level-medals-r2` đạt `GE-BUG-015 PASS` trên fixture level 16/31:
hai client thấy đúng huy hiệu cấp trong room và DB/ảnh khớp. Lượt
`qa1218-level-expired-r2` đạt `LEVEL-EXPIRED PASS` với fixture hết hạn riêng:
vật phẩm 1600040 không còn nâng huy hiệu sau expiry trên cả hai client. Evidence
ở `local/runs/qa1218-level-medals-r2/GE-BUG-015/1/` và
`local/runs/qa1218-level-expired-r2/LEVEL-EXPIRED/1/`. Lượt cùng batch ghi
BLOCKED do dùng nhầm fixture được giữ lịch sử, không cộng vào aggregate PASS.

Lượt `qa1218-shop-sell-name-r3` chạy `SHOP-SELL` trên fixture có huy hiệu chưa
trang bị và đạt PASS; ca phụ thuộc `SHOP-SELL-NAME` cũng **PASS**, xác nhận tên
huy hiệu trong hộp xác nhận và biên nhận sau bán giống nhau. Evidence ở
`local/runs/qa1218-shop-sell-name-r3/SHOP-SELL/1/` và
`local/runs/qa1218-shop-sell-name-r3/SHOP-SELL-NAME/1/`. `SHOP-SELL` không cộng
trùng aggregate; `SHOP-SELL-NAME` là ID mới được bổ sung.

### PVP-SIX runtime regression · 18/12/2026

Lượt `qa1218-pvp-six-current-r1` dùng đúng cặp candidate trên và server build từ
main đã dừng ở `PVP-SIX FAIL: no game window` khi khởi tạo client B. Evidence gốc
(`B-startup-failed.log`, `B-startup.png`, `A-display.png`) nằm tại
`local/runs/qa1218-pvp-six-current-r1/PVP-SIX/1/`; health của server vẫn ổn
trong thời điểm lỗi. Đây là lỗi/giới hạn harness Wine chưa chứng minh lỗi gameplay,
giữ trạng thái FAIL lịch sử và không chạy lặp vô hạn; cần sửa cửa sổ khởi động hoặc
điều kiện client sáu máy trước lượt PVP-SIX tiếp theo.

Lượt `qa1218-captain-six-100-current-r1` chạy lại `CAPTAIN-SIX` trên đúng candidate
100 ms hiện tại (server `a61033c3…`, client `95d41156…`, fixture sáu ghế
`c1e5eccb…`). Cả sáu client vào phòng, Ready và vào trận; relay ghi nhận `2.560`
gói, `0` reject, một active round và sáu kết nối còn sống. Sau khi B và D tự đặt
bom, runner không quan sát được chuỗi oracle “một placement đỏ rồi sáu delivery”
trong thời hạn nên ghi **FAIL** tại `CAPTAIN-SIX/1`; raw `events.json`,
`actions.jsonl` và ảnh match/interrupted được giữ ở
`local/runs/qa1218-captain-six-100-current-r1/`. Đây là FAIL của harness/sequence
oracle (fixture chỉ thực hiện hai self-trap, chưa tạo đủ thao tác giao bom), không
đủ bằng chứng kết luận luật Captain hoặc lỗi 100 ms. Không cộng thêm một ID mới,
không thay thế `CAPTAIN-SIX-IDLE` PASS và không lặp sáu ghế vô hạn; lượt tiếp theo
cần fixture thao tác giao bom được kiểm chứng hoặc đánh dấu manual trước khi chạy.

Sau khi cập nhật harness, `qa1218-captain-six-oracle-r2` chạy cùng cặp hash với
đủ sáu client vào trận, hai đội trưởng bị loại, settlement và về phòng hoàn tất;
ca được ghi **BLOCKED** (không còn FAIL) vì không thực hiện probe placement hậu đội
trưởng trong kịch bản tổng quát. Lượt `qa1218-captain-six-contact-100-current-r1`
đã kiểm đúng probe này trên candidate hiện tại: request `118` bị hủy bằng `160`,
không phát `159`, hai captain còn lại bị loại và sáu receipt/DB khớp (**PASS**).
Evidence tương ứng nằm tại `local/runs/qa1218-captain-six-oracle-r2/` và
`local/runs/qa1218-captain-six-contact-100-current-r1/`; raw FAIL cũ vẫn giữ nguyên.

Lượt `qa1218-captain-six-minimal-r3` chạy lại `CAPTAIN-SIX` với đúng acceptance
của ID: sáu client vào trận, chỉ hai đội trưởng đỏ/vàng bị loại, bốn người còn
lại đứng yên, sáu màn hình kết quả và thanh toán/DB khớp. Ca đạt **PASS** trên
server package `656bd91f23004f328debdee831dbc8d7268c3e3162fdb00eccd4a6ec6bf2ced0`,
client `95d41156…`, fixture sáu ghế `c1e5eccba15bd303d86ba465c7946970eee86acca2d38bdb16c908795c83a147`.
Evidence tại `local/runs/qa1218-captain-six-minimal-r3/CAPTAIN-SIX/1/`.
`CAPTAIN-SIX-CONTACT` vẫn là ca riêng để kiểm request hậu captain bị hủy bằng
160 và không phát 159.

Lượt `qa1218-pvp-six-current-r2` retry bằng `unshare -Urn` trên cùng candidate đã
khởi động đủ sáu client và đạt **PVP-SIX PASS**: ba đội, bốn lượt tự loại, sáu
panel/khoản thanh toán, DB settlement một lần và toàn bộ client về sảnh. Evidence
ở `local/runs/qa1218-pvp-six-current-r2/PVP-SIX/1/`. Lượt r1 `no game window` vẫn
giữ raw FAIL lịch sử; retry này thay thế trạng thái hiện hành của cùng ID, không
được hiểu là thay đổi gameplay ngoài bằng chứng đã quan sát.

Lượt kế tiếp `qa1218-pvp-four-current-r1` đã đạt **PVP-FOUR PASS** trên cùng
server/client candidate: bốn client vào trận, UI/action anchors, kết quả và DB
đều khớp; evidence tại `local/runs/qa1218-pvp-four-current-r1/PVP-FOUR/1/`.
Đây là PASS runtime mới cho 2v2, không suy rộng cho sáu người hoặc các mode PvE.

### GOLEM-SYNC runtime regression · 18/12/2026

Lượt `qa1218-golem-sync-current-r2` trên cùng server/client candidate tái hiện
**GOLEM-SYNC FAIL** sau khi hai client vào MonGolem01. Relay nhận 3.590 gói,
không reject; tuy nhiên bằng chứng `local/runs/qa1218-golem-sync-current-r2/GOLEM-SYNC/1/golem.json`
ghi `apart` 16.115–23.529 pixel và `wrong_time` tới 0,5591. Đây là tái hiện
blocker đồng bộ client 200 ms đã biết, chưa phải bằng chứng lỗi relay mới; giữ
FAIL và không nâng bằng PASS lịch sử `qa1217-v13-golem`.

### Boss/Golem runtime regression · 18/12/2026

Lô `qa1218-boss-current-r3` trên đúng candidate server/client hiện tại đạt
`CATALOG PASS`, `BOSS-GAUGE PASS` và `BOSS-CLOCK PASS`. Mười hit trên
`MonWarsBBR` được relay đầy đủ (1.966/0 reject), thanh máu đổi màu ở hit 5 và
chuyển stage; hai đồng hồ đếm và reset đúng. `BOSS-GOLEM` giữ **BLOCKED** vì
ảnh chuyển động Golem hai phía vẫn lệch lớn (apart tối đa 20.397 pixel,
wrong_time 0,6489), cùng họ blocker đồng bộ 200 ms đã ghi ở trên; không quy
thành lỗi relay mới và không kế thừa PASS từ client-copy 100 ms.

`PVE-BOSS` vẫn là ca semantic P0 còn mở vì chưa có chuỗi tự động đủ để kết
luận AI, sát thương hai chiều, HP, chuyển pha và co-op trên Boss. Đây không
phải PASS suy ra từ `BOSS-GAUGE/CLOCK`.

Lượt probe mới `qa1218-pve-boss-probe-r2` đã chạy trên server package
`656bd91f23004f328debdee831dbc8d7268c3e3162fdb00eccd4a6ec6bf2ced0`, client
100 ms `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`,
fixture `eead54a8e045139f8c1bedda3658fec22bd65ce57465dc299a782363a7119a98`.
Hai client vào `MonWarsBBR`, di chuyển vào lane rồi đứng yên 8 giây; không có
đặt bom, death event hoặc stream action boss đủ để quy kết AI damage. Ca giữ
**BLOCKED** một cách có chủ đích, bằng chứng `PVE-BOSS/1/boss-ai-probe.json`
và ảnh `019–022-*-ai-{before,after}.png`. Không nâng PASS từ tín hiệu
`C→S 133`/delegation hoặc từ các ca Boss thắng; cần capture/fixture có hành vi
boss thật trước khi sửa luật server.

Lượt `qa1218-pve-mobs-semantic-100-current-r1` đến `r6` đã thử recipe semantic
mới trên cùng server `a61033c3…`, client candidate 100 ms `95d41156…` và
fixture `eead54a8…`. Các bằng chứng thành phần đều đạt khi cô lập đúng trạng
thái: MonPen01 spawn/di chuyển, hit/removal hai stream và deliberate loss ở
`r1`; MonGolem01 hạ đủ 18 mục tiêu, hai panel thắng, payout và về sảnh ở
`r2`. Manifest composite giữ tại
`local/runs/qa1218-pve-mobs-semantic-composite-r1/manifest.json`.
Tuy nhiên, khi gom thắng và thua vào một Wine Batch, lần `r1` chết ở 9/18
Golem sau loss còn `r2` settle trước hit sống sau khi clear Golem. Vì vậy
Lượt `qa1218-pve-mobs-semantic-100-current-r7` đạt **PVE-MOBS PASS** trên
cùng hash: reset hai client giữa objective, MonGolem01 thắng trọn 18 mục tiêu
và payout, MonPen01 spawn/AI, hit/removal hai stream, deliberate loss, hai
panel và settlement. Evidence ở `local/runs/qa1218-pve-mobs-semantic-100-current-r7/`;
đây là semantic runtime có reset client có kiểm soát, không phải soak test.
Các raw FAIL/BLOCKED r1–r6 vẫn giữ nguyên để truy vết flakiness.

Lượt `qa1218-golem-win-100-current-r1` trên server `a61033c3…` với client
100 ms archive `95d41156…` đã đạt **GOLEM-WIN PASS**: hai phía hạ đủ 18 Golem,
panel PERFECT, payout và DB/lobby khớp. Đây là bằng chứng riêng cho cặp hash này;
`GOLEM-WIN BLOCKED` trên client archive `533eb886…` vẫn được giữ nguyên và không
được thay thế chéo hash. `PVE-BOSS` vẫn cần semantic runtime riêng.

Lượt Shop `qa1218-pet-swap-100-current-r1` dùng cùng candidate 100 ms và fixture
Pet đã sở hữu: đổi Bunny → Dragoni → Bé Bông, mua thức ăn, dùng lên Pet, kiểm
tooltip/ảnh, loại Pet, affection, kho, số dư và DB sau khi mở lại hồ sơ đều **PASS**.
Evidence nằm tại `local/runs/qa1218-pet-swap-100-current-r1/PET-SWAP/1/`.
Đây là kiểm hành vi Pet đã sở hữu và không thay thế các ca mua SKU Pet mới,
Sprite/category Shop hoặc giao dịch quà tặng còn mở.

Lượt `qa1218-shop-visual-100-current-r1` trên cùng candidate đạt
`RC3-16-17 PASS`: vùng tooltip Pet không còn literal định dạng, hai Boom và bảy
mẫu nón khớp sprite refs VI, tài khoản/số dư/kho không đổi ngoài kiểm tra. Evidence
ở `local/runs/qa1218-shop-visual-100-current-r1/RC3-16-17/1/`; kết quả chỉ bao phủ
những SKU/mẫu đã đối chiếu, không suy rộng cho toàn bộ 8.165 dòng Shop.

`qa1218-ready-early-100-current-r1` đã thử đúng một lượt trên candidate 100 ms;
catalog PASS nhưng thao tác Ready không rơi vào cửa sổ timing được yêu cầu nên
giữ **READY-EARLY BLOCKED** (`local/runs/qa1218-ready-early-100-current-r1/`).
Đây là thiếu bằng chứng timing, không phải kết luận server sai luật.

Lượt `qa1218-ready-early-oracle-r2` đã sửa thứ tự probe để không gửi `team()`
trước guest Ready: host tạo phòng pre-setup, guest join rồi gửi 95 ngay sau 585.
Runtime vẫn ghi `room_setup_written` trước Ready và giữ **BLOCKED**; evidence
`local/runs/qa1218-ready-early-oracle-r2/READY-EARLY/1/events.json` cho thấy
setup được server phát ngay khi guest 585 hoàn tất. Cần một capture native điều
khiển thời điểm gửi 95 để phân biệt giới hạn GUI với luật server; không lặp vô hạn.

Lượt `qa1218-rent-100-current-r1` đạt `RC3-7 PASS`: tooltip món thuê và món vĩnh
viễn phân biệt đúng, thời hạn fixture 53 giờ được kiểm, account/DB không phát sinh
delta ngoài kiểm tra. Evidence ở `local/runs/qa1218-rent-100-current-r1/RC3-7/1/`;
ca hết hạn thực tế (`GEAR-RENT`) vẫn cần một fixture chờ hết hạn và kiểm lại peer.

Lượt `qa1218-bomb-art-100-current-r1` đạt `GE-BUG-012 PASS`: hai Boom đã sở hữu
được đối chiếu icon, gắn/tháo, đặt trong `MonGolem01`, kiểm lại số dư và DB trên
candidate 100 ms. Evidence ở `local/runs/qa1218-bomb-art-100-current-r1/GE-BUG-012/1/`;
đây chưa đóng các nhóm áo/nón/CharDeco/SlotDeco hoặc mua SKU mới.

Lượt `qa1218-boss-win-100-current-r1` đạt `BOSS-WIN PASS`: hai client hoàn tất
10 hit Boss, chuyển sang Golem, hạ đủ 18 mục tiêu, nhận panel thắng và payout,
DB/lobby khớp trên candidate 100 ms. Evidence ở
`local/runs/qa1218-boss-win-100-current-r1/BOSS-WIN/1/`. Đây là kiểm trọn chuỗi
Boss → Golem thắng; `PVE-BOSS` vẫn BLOCKED vì oracle semantic còn yêu cầu AI,
damage hai chiều và respawn riêng.

### Golem lane và miss regression · 18/12/2026

Lô `qa1218-golem-lanes-r2` trên cùng cặp candidate 100 ms đạt
`GOLEM-LANE PASS` (2 Golem bị loại ở lower-left lane trên cả hai client),
`GOLEM-LANE-GUEST PASS` (3 mục tiêu, survivor lane, handover và settlement),
và `GOLEM-MISS PASS` (hai bom trượt, không phát sinh kết quả ngoài trận; UI,
action window và DB khớp). Evidence lần lượt ở
`local/runs/qa1218-golem-lanes-r2/GOLEM-LANE/1/`,
`local/runs/qa1218-golem-lanes-r2/GOLEM-LANE-GUEST/1/` và
`local/runs/qa1218-golem-lanes-r2/GOLEM-MISS/1/`.
`GOLEM-LANE-HOST` ở lượt cũ giữ **BLOCKED** vì vùng Golem sau removal không đủ
rõ để chấm handover; evidence cũ ở
`local/runs/qa1218-golem-lanes-r2/GOLEM-LANE-HOST/1/`.

Lượt `qa1218-golem-lane-host-oracle-r2` đạt **PASS** trên cùng hash candidate:
1 Golem bị loại, sau host rời có đúng 21 lần chuyển quyền live-object 204,
survivor đặt bom và kết thúc loss/settlement đúng một lần. Crop resident được
giữ làm ảnh chẩn đoán vì Golem tiếp tục di chuyển khỏi vùng lower-left sau
handover; không dùng crop này để suy FAIL. Evidence tại
`local/runs/qa1218-golem-lane-host-oracle-r2/GOLEM-LANE-HOST/1/`.
Không suy rộng các ca này thành nghiệm thu toàn bộ PVE; `PVE-BOSS` vẫn cần
chuỗi semantic riêng, còn `PVE-MOBS` chỉ PASS trong phạm vi hai map đã chạy.

### Boss loss và quit lifecycle · 18/12/2026

Lô `qa1218-boss-lifecycle-r2` đạt **PASS** cho cả bốn nhánh:
`BOSS-LOSS-HOST`, `BOSS-LOSS-GUEST`, `BOSS-HOST-QUIT` và
`BOSS-GUEST-QUIT`. Mỗi ca kiểm host/guest rời ở đúng giai đoạn Boss → Golem,
phần còn lại hoàn tất hoặc kết thúc theo luật, không có reward/settlement kép;
UI, action window và DB khớp. Evidence lần lượt nằm trong
`local/runs/qa1218-boss-lifecycle-r2/BOSS-LOSS-HOST/1/`,
`local/runs/qa1218-boss-lifecycle-r2/BOSS-LOSS-GUEST/1/`,
`local/runs/qa1218-boss-lifecycle-r2/BOSS-HOST-QUIT/1/` và
`local/runs/qa1218-boss-lifecycle-r2/BOSS-GUEST-QUIT/1/`.
Các ca này đóng lifecycle trên candidate 100 ms; không thay thế các blocker
`BOSS-GOLEM`/`PVE-BOSS` yêu cầu kiểm đồng bộ chuyển động, AI và damage semantic.

### Boss exit và timeout · 18/12/2026

Lô `qa1218-boss-exit-r2` đạt **PASS** cho `BOSS-EXIT-ROSTER` và
`BOSS-EXIT-HOST`: client rời ở stage Boss không tái xuất sai hoặc chồng lên
client còn sống ở stage Golem; UI/action window và DB khớp. `BOSS-TIMEOUT`
cũng **PASS**: hai đồng hồ hết hạn, hai panel thua và settlement đúng một lần.
Evidence lần lượt ở `local/runs/qa1218-boss-exit-r2/BOSS-EXIT-ROSTER/1/`,
`local/runs/qa1218-boss-exit-r2/BOSS-EXIT-HOST/1/` và
`local/runs/qa1218-boss-exit-r2/BOSS-TIMEOUT/1/`. Đây là lifecycle runtime
candidate 100 ms; không thay thế kiểm AI/damage semantic của `PVE-BOSS`.

### Monster quit và timeout · 18/12/2026

Lô `qa1218-monster-lifecycle-r2` đạt **PASS** cho `GOLEM-HOST-QUIT`,
`GOLEM-GUEST-QUIT` và `SNOW-TIMEOUT`. Mỗi ca xác nhận client còn lại tiếp tục
đúng nhánh kết thúc, hai đồng hồ/settlement không nhân đôi, UI/action window và
DB khớp. Evidence ở
`local/runs/qa1218-monster-lifecycle-r2/GOLEM-HOST-QUIT/1/`,
`local/runs/qa1218-monster-lifecycle-r2/GOLEM-GUEST-QUIT/1/` và
`local/runs/qa1218-monster-lifecycle-r2/SNOW-TIMEOUT/1/`. Đây là lifecycle
runtime của candidate 100 ms; không suy ra toàn bộ AI hoặc các map khác.

### Monster roster runtime · 18/12/2026

Lô `qa1218-monster-roster-current-r1` trên cùng candidate đạt **PASS** cho cả
`PEN-ROSTER`, `SEAL-ROSTER`, `TURTLE-ROSTER` và `SNOW-ROSTER`. Hai client vào
đúng map, HUD và số delegation khớp (Pen 10, Seal 8, Snow 21 mỗi phía; Turtle
đã xác nhận bốn ô tím ban đầu rời đúng). Đây chỉ là kiểm khởi tạo/hiển thị,
chưa đóng AI, sát thương, thắng/thua hay chuyển wave; các ca hit/defeat và
`PVE-MOBS` đã có semantic runtime PASS trên candidate 100 ms; các map khác vẫn
được giới hạn theo phạm vi bằng chứng của từng ca.

Lô tiếp theo `qa1218-monster-hit-current-r1` đạt **PASS** cho `PEN-HIT`,
`SEAL-HIT`, `TURTLE-HIT` và `SNOW-HIT`: mỗi map ghi hit/removal hợp lệ trên
hai stream, không có kết quả sớm; Snow xác nhận một mục tiêu đủ ba đòn và
Turtle xác nhận hai removal. Đây là bằng chứng packet/hành vi hit với người
chơi còn sống, chưa đóng AI đầy đủ, sprite, wave sau hoặc điều kiện thắng/thua.

Lô `qa1218-boss-outcomes-current-r1` đạt **PASS** cho `BOSS-DEFEAT`: hai phía
đi qua chuỗi Boss rồi Golem, nhận HELP/loss panel và settlement đúng một lần.
Lượt cũ `qa1218-boss-outcomes-current-r1` giữ `GOLEM-WIN BLOCKED` vì lượt điều
khiển kết thúc khi người chơi bị loại ở 5/18 Golem; trạng thái đó không bị xóa.
Ca này đã được kiểm lại độc lập trên client 100 ms mới hơn trong
`qa1218-golem-win-100-current-r1` (xem mục trên), đạt PASS cho đúng cặp hash đó.

### Shop/item runtime follow-up · 18/12/2026

Trên candidate server/client cùng hash, `qa1218-bomb-current-r1` đạt
`GE-BUG-012 PASS`: hai boom được kiểm qua icon, equip, đặt trong MonGolem01,
tháo và đối chiếu DB/balance. `qa1218-decor-current-r1` đạt
`BAG-DECOR-SET PASS` cho bốn SlotDeco gắn/tháo độc lập; `PROFILE-DECOR-SWITCH`
giữ `BLOCKED` vì fixture này không phải Unlock All. `qa1218-pet-current-r1`
đạt `PET-SWAP PASS` (Bunny → Dragoni → Bé Bông, thao tác Pet và DB). Đây là
kiểm hành vi món đã sở hữu; `GE-BUG-010/013/014`, sprite Shop, giá/mua và
projection peer vẫn chưa được đóng bởi các ca manual/static tương ứng.

`qa1218-shop-purchase-current-r1` xác nhận `BOOM-EQUIP PASS` trên candidate;
`RC3-18` bị `BLOCKED` vì fixture visual65 không còn món chưa sở hữu và đủ Xu,
không phải lỗi giao dịch. Sau đó thay đúng đường dẫn client candidate vào
fixture thiếu điều kiện và chạy `qa1218-shop-denial-current-r1`: `SHOP-FULL
PASS`, thông báo từ chối và DB không đổi khi thiếu tiền/túi đầy. Ca mua hợp lệ
được chạy lại bằng fixture sạch ở lô tiếp theo như dưới đây.

Đã tạo fixture candidate sạch từ `exact428.db` (chủ tài khoản có đúng 9.900
Xu và chưa sở hữu SKU mua) và chạy lại `qa1218-shop-purchase-current-r2`:
`RC3-18 PASS` và `BOOM-EQUIP PASS`, UI/action window, debit/grant đúng một lần
và DB khớp. `qa1218-rental-current-r1` cũng đạt `RC3-7 PASS` với món thuê
53 giờ và món vĩnh viễn. Lượt cũ `BAG-EXPAND` manual được thay bằng ca runtime
`qa1221-bag-expand-runtime-r7` (xem mục đầu báo cáo); không suy PASS từ các ca
giao dịch khác.

Với fixture Unlock All đúng chế độ, `qa1218-unlock-profile-current-r1` đạt
`PROFILE-218 PASS` và `PROFILE-DECOR-SWITCH PASS`; `qa1218-empty-bag-current-r1`
đạt `BAG-EMPTY PASS`, xác nhận túi người chơi mới không bị server bơm đồ và
vẫn giữ cấp cấu hình. Đây là runtime evidence cho candidate hiện tại; mở rộng
thêm ca xóa/đổi nhân vật vẫn theo dõi riêng.

Multiplayer lifecycle trên candidate tiếp tục đạt `PVP-QUIT PASS` trong
`qa1218-pvp-quit-current-r1` và `CAPTAIN-HOST-DROP PASS` trong
`qa1218-captain-host-drop-current-r2`: thoát/mất host kết thúc đúng luật,
khách nhận kết quả một lần và host vào lại cùng phòng không nhận Ready/reward
sai. Lượt đầu Captain bị lỗi do đường dẫn fixture sai được giữ riêng, không
tính vào kết quả runtime.

`qa1218-pvp-rewards-current-r2` đạt `PVP-REWARDS PASS`: hai ván liên tiếp,
settlement và phần thưởng của từng người khớp từng match receipt, không nhân
đôi sau rematch.

`qa1218-ai-duo-current-r2` đạt `AI-DUO PASS` sau khi dùng đúng bộ golden AI
`ai501-refs` và thay đường dẫn client/server candidate: hai người cùng bot vào
Forest24, hoàn tất action window, kết quả và DB reward khớp. Lượt r1 chỉ
`BLOCKED` vì dùng nhầm fixture PvP thiếu vùng `ai_opponents`; không tính là lỗi
runtime.

Trên cùng candidate, `qa1218-ai-repeat-current-r1` đạt `AI-REPEAT PASS` cho
hai ván AI liên tiếp; `qa1218-bot-replace-current-r1` đạt `BOT-REPLACE PASS`
qua kick/provision lại bot, retry cùng host và settlement cuối. Đây là bằng
chứng AI/bot runtime mới, không suy rộng sang các map AI Desert/Patrit/Tomb.

Map-specific multiplayer coverage bổ sung trong `qa1218-forest12-modes-current-r2`:
`PVP-FOREST12 PASS` và `CAPTAIN-FOREST12 PASS`, gồm chọn map, trận, kết quả và
DB settlement trên candidate. Forest02/14 và EN/KO vẫn cần kiểm riêng, không
suy rộng từ Forest07/12.

Lô `qa1218-draw-time-current-r2` đạt `PVP-DRAW`, `PVP-STALEMATE` và
`CAPTAIN-STALEMATE` **PASS**: hòa do loại đồng thời hoặc hết giờ hiển thị
đúng trên hai phía, settlement một lần và về sảnh. Lượt r1 chỉ lỗi đường dẫn
fixture trước khi khởi chạy, không tính vào runtime.

Localization smoke trên candidate: `qa1218-monster-en-current-r1` đạt
`MAP-LOCALE PASS` cho EN (picker khớp golden KR đã ghim), còn `GOLEM-SYNC`
tiếp tục BLOCKED do cùng lệch chuyển động. Lượt KO `qa1218-monster-ko-current-r1`
giữ `MAP-LOCALE BLOCKED` vì anchor picker không khớp bộ ảnh hiện tại và
`GOLEM-SYNC FAIL` ngay ở bước `choose`; đây là bằng chứng package/reference
không đủ để kết luận gameplay KO, không nâng hoặc xóa blocker lịch sử.

Lô `qa1218-forest02-14-modes-current-r1` đạt **PASS** cho cả
`PVP-FOREST02`, `CAPTAIN-FOREST02`, `PVP-FOREST14` và `CAPTAIN-FOREST14`.
Như vậy candidate đã có runtime map-specific cho PvP và Săn thủ lĩnh ở
Forest02/07/12/14; các ngôn ngữ EN/KO và sáu ghế vẫn là coverage riêng.

Lô `qa1218-monster-defeat-current-r1` đạt **PASS** cho `SNOW-DEFEAT`,
`PEN-DEFEAT`, `SEAL-DEFEAT`, `TURTLE-DEFEAT` và `GOLEM-DEFEAT`: hai phía
đều nhận HELP/loss panel, settlement đúng một lần và kết thúc về sảnh. Đây
đóng hành vi thua do tự nổ cho năm map trên candidate; không mở rộng kết luận
sang AI hoặc thắng boss, và không thay thế blocker `BOSS-GOLEM`/`GOLEM-SYNC`.

### Captain six-seat idle regression · 18/12/2026

Lượt `qa1218-captain-six-idle-r1` chạy trên candidate server archive
`qa1217-captain-fixed-package.tar.gz` (server SHA-256
`656bd91f23004f328debdee831dbc8d7268c3e3162fdb00eccd4a6ec6bf2ced0`), client
VI SHA-256 `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`,
fixture sáu ghế `four782` và runner tại commit `214d7512`.
`CATALOG PASS`, `CAPTAIN-SIX-IDLE PASS`: chỉ hai đội trưởng bị loại, bốn người
không tham chiến vẫn giữ trạng thái hợp lệ, đội xanh thắng trên cả sáu màn hình;
result/settlement và mỗi khoản thanh toán được kiểm đúng một lần. Evidence nằm tại
`local/runs/qa1218-captain-six-idle-r1/CAPTAIN-SIX-IDLE/1/`. Đây là PASS runtime
candidate VI mới, không cộng chéo baseline RC2/RC3/RC4 và không thay thế raw FAIL/
BLOCKED lịch sử.

### L10n Pet tooltip candidate · 18/12/2026

Đã xác định `RC3-16-17` FAIL literal là do gói `pha-d-l10n-pack-v9` cũ được dựng
trước khi thêm `Pet_AbilityDesc_Pet010` vào `tools/l10n_v5_overrides.json`. Bản
`pha-d-l10n-pack-v13` hiện đã có khóa này trong cả VI (`Chưa có mô tả kỹ năng.`)
và EN (`Skill info unavailable.`); linter đạt 4.630 extra keys. Đây ban đầu chỉ là
bằng chứng tĩnh của pack; runtime đã được kiểm chứng sau đó trong
`qa1218-shop-l10n-v13-r7` (xem mục regression ở đầu báo cáo).

### Shop equipment follow-up · 18/12/2026

Trên candidate server archive `qa1217-captain-fixed-package.tar.gz` (manifest
`85bf4f4a1303755ba2592267d03fc4c2177e12c327c554c9494740d29a67f4a9`) với client VI
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, lượt
`qa1218-bomb-art-r3` đạt **CATALOG PASS** và **GE-BUG-012 PASS**. Hai boom
Bomb295/Bomb310 được kiểm icon, đăng ký, đặt trong MonGolem01, tháo ra; số dư,
trạng thái túi và DB khớp sau khi hoàn tất. Bằng chứng runtime nằm tại
`local/runs/qa1218-bomb-art-r3/GE-BUG-012/1/`.
Đây là lần kiểm trên candidate mới và không cộng trùng vào aggregate 100 ms lịch sử.

`GEAR-CYCLE` vẫn **BLOCKED/manual** vì runner chưa có recipe cho chuỗi đầy đủ
boom–nón–áo–kính–cánh; hai lượt trước chỉ xác nhận giới hạn harness/thiếu thao tác,
không phải lỗi game. Không tự nâng PASS. Ca tiếp theo là mở runtime cho các danh mục
Shop còn lại (`GE-BUG-010/011/013/014/016`) bằng fixture và ảnh tham chiếu tương ứng,
sau đó kiểm chu kỳ trang bị đầy đủ khi có recipe hoặc phiên thao tác thủ công được ghi
bằng chứng.

`GE-BUG-013` cũng được kiểm tra lại với fixture lớp CharDeco có sẵn trên candidate;
runner xác nhận CATALOG nhưng giữ **BLOCKED/manual** vì registry hiện chưa có recipe
thao tác cho cánh, MotionBlur và kính. Hai ca `PROFILE-REMOVE`/`PROFILE-218` ở lượt
`qa1218-decor-reg-r1` giữ **BLOCKED** do fixture đó là bản thường, trong khi các ca
Unlock All yêu cầu dữ liệu riêng; đây là giới hạn fixture, không phải kết luận gameplay.
Ca `BAG-BACKDROP` `qa1218-backdrop-r1` cũng giữ **BLOCKED** vì fixture không cô lập
đúng bộ SlotDeco legacy. Các trạng thái này không thay thế các PASS lịch sử và không
được cộng chéo build.

Trong cùng candidate, `qa1218-shop-full-r1` đạt **SHOP-FULL PASS**: túi đầy hoặc
thiếu Xu đều bị từ chối đúng thông báo, không ghi giao dịch và không làm đổi kho/số
dư. `qa1218-pet-swap-r1` đạt **PET-SWAP PASS**: đổi Bunny → Dragoni → Bé Bông,
thao tác và mở lại hồ sơ giữ đúng loại Pet, chỉ số 583, kho và số dư. Hai lượt đều
CATALOG PASS; đây là bằng chứng runtime mới, không cộng trùng aggregate cũ. Evidence
nằm tại `local/runs/qa1218-shop-full-r1/SHOP-FULL/1/` và
`local/runs/qa1218-pet-swap-r1/PET-SWAP/1/`.

Quay lại P0 multiplayer, `qa1218-pvp-draw-r1` đạt **PVP-DRAW PASS** trên cùng
candidate: hai phía hết giờ cùng hiển thị hòa, settlement được ghi đúng một lần
và trạng thái phòng trở về đúng. Evidence tại
`local/runs/qa1218-pvp-draw-r1/PVP-DRAW/1/`; không cộng trùng các lượt hòa lịch sử.

`qa1218-pvp-colors-r1` tiếp tục đạt **PVP-COLORS PASS**: bốn đội bị loại theo
đúng thứ tự, đội còn lại chỉ thắng sau khi đủ điều kiện, cả bốn client nhận kết quả
và settlement/DB một lần. Evidence tại `local/runs/qa1218-pvp-colors-r1/PVP-COLORS/1/`.

Biến thể Săn thủ lĩnh `qa1218-captain-colors-r1` cũng đạt **CAPTAIN-COLORS PASS**:
điều kiện thắng chỉ đóng sau khi các thủ lĩnh đối phương bị hạ, bốn client và DB
nhận cùng kết quả một lần. Evidence tại
`local/runs/qa1218-captain-colors-r1/CAPTAIN-COLORS/1/`.

Lượt `qa1218-captain-six-r1` giữ raw **FAIL** vì oracle cũ đòi 159 placement sau
khi đội trưởng đỏ đã bị hạ; evidence thực tế là request 118 bị server trả 160
cancel. Đây là ca lịch sử giữ nguyên, không quy thành lỗi mới. Sau khi sửa oracle
runner và thêm unit regression (32/32 PASS), `qa1218-captain-six-contact-r2` đạt
**CAPTAIN-SIX-CONTACT PASS**: placement hậu đội trưởng bị hủy, không phát 159,
hai captain còn lại bị loại đúng, sáu client nhận kết quả và settlement một lần.
Evidence tại `local/runs/qa1218-captain-six-contact-r2/CAPTAIN-SIX-CONTACT/1/`.

Đối chứng luật thường `qa1218-pvp-six-r1` đạt **PVP-SIX PASS**: ba đội, sáu
client, loại đủ mục tiêu, sáu bảng kết quả và thanh toán khớp. Evidence tại
`local/runs/qa1218-pvp-six-r1/PVP-SIX/1/`.

`qa1218-captain-rescue-r1` đạt **CAPTAIN-RESCUE PASS** trên cùng candidate:
cứu đội trưởng không ghi kill sớm, điều kiện thắng chỉ chốt khi đội trưởng đối
phương bị hạ, bốn client và settlement/DB khớp một lần. Evidence tại
`local/runs/qa1218-captain-rescue-r1/CAPTAIN-RESCUE/1/`.

`qa1218-pvp-rewards-r1` đạt **PVP-REWARDS PASS**: hai ván liên tiếp dùng cùng
phòng, Ready/Start được reset đúng, mỗi ván có đúng một receipt và EXP/Vàng khớp
DB trên các client. Evidence tại `local/runs/qa1218-pvp-rewards-r1/PVP-REWARDS/1/`.

`qa1218-pvp-quit-r1` đạt **PVP-QUIT PASS**: người chơi thoát giữa trận, forfeit,
chuyển trạng thái phòng và settlement đúng một lần; phía còn lại không nhận thưởng
trùng. Evidence tại `local/runs/qa1218-pvp-quit-r1/PVP-QUIT/1/`.

`qa1218-bot-replace-r1` giữ **BLOCKED** trước khi mở client vì fixture thiếu ảnh
bot-failure đã kiểm soát; không suy ra lỗi bot từ lượt này.

### Shop sprite regression · 18/12/2026

Đã truy nguyên lỗi các ô Nón hiển thị gift-box/ảnh sai: `char_hint` trong
`S→C 51` là nhóm hàng, không phải ID avatar `CharTE`; các giá trị 4/5/20/21/23
không có asset `Icon/Axx_*` tương ứng. Bản sửa chỉ chiếu hàng generic về ba
set avatar đã có asset KR (`A02`, `A06`, `A08`), còn các SKU đã đo riêng vẫn
giữ ánh xạ cũ. Regression Rust `kr-wire` đạt **18/18**, kiểm toàn bộ 4
`fxstock*.ini` không còn generic row trỏ tới set không có asset.

Runtime trên candidate server manifest
`692944b20352721d9be910808bed45f2a12831dc16c066a1370672f3ce63e3b4`
(archive `25fe27f3939c525767a82e5062abe8fc276e2b062be7262edccd80dd3723a20f`)
với client P535: `hat_icon_1..7` đều **PASS**; `boom_icon_1..2` **PASS**.
`RC3-16-17` vẫn **FAIL** ở riêng vùng `description`: client hiện render literal
`Pet_AbilityDesc_Pet010` thay vì chuỗi VI đã duyệt `Chưa có mô tả kỹ năng.`.
Đây là lỗi l10n/client-pack độc lập với ánh xạ sprite; giữ FAIL riêng, không
dùng nó để quy lỗi nón. Chưa chấm toàn bộ Shop; cần đóng gói lại bộ l10n có
khóa này rồi chạy lại vùng text.

`SHOP-SELL` trên cùng candidate và fixture đã **PASS**: hủy bán không đổi
trạng thái, sau đó bán đúng một lần, nhận +20.000 Vàng, kho/DB và đăng nhập
lại khớp. Evidence: `local/runs/qa1218-shop-sell-r1/SHOP-SELL/1/`.

`RC3-7` thuê/vĩnh viễn cũng **PASS** trên cùng candidate: món 1602075 còn
53 giờ hiển thị đúng bộ đếm, món 1602076 vĩnh viễn không hiện đếm ngược; ảnh,
DB và phiên đăng nhập thử khớp. Evidence:
`local/runs/qa1218-rental-r1/RC3-7/1/`.

`BAG-DECOR-SET` **PASS**: bốn SlotDeco (Nền, Cờ, Sàn và Hiệu ứng) cùng tồn
tại, tháo độc lập, tiêu đề/trạng thái DB và số dư không đổi. Evidence:
`local/runs/qa1218-decor-set-r2/BAG-DECOR-SET/1/`.

**Quyền điều hành:** theo chỉ đạo chủ dự án ngày 17/12/2026, Codex là trưởng dự án
và được toàn quyền quyết định, triển khai, sửa lỗi, tạo PR và merge trong repo. Chỉ
chủ dự án có thể thay đổi hoặc thu hồi chỉ đạo này. Quyền này không bao gồm tự phát
hành Open Beta; mọi FAIL/BLOCKED lịch sử vẫn giữ nguyên và không được cộng điểm chéo build.

Chỉ thị được ghi bền vững tại
[`codex-project-lead-20261217.json`](../evidence/owner-directives/codex-project-lead-20261217.json).

### Tự duyệt golden MAP-LOCALE · 17/12

Đối chiếu trực tiếp ảnh picker EN và KO với client KR local: năm hàng map đều khớp hash golden đã ghi trong `tools/qa/golem.py`. Offline replay `qa1217-map-locale-en-golden-replay` đạt `MAP-LOCALE PASS`; raw BLOCKED cũ vẫn giữ nguyên lịch sử.

### Cập nhật map locale S1 · 17/12/2026

Lỗi `MAP-LOCALE` trên `qa1217-map-locale-en-final3` được truy nguyên thành hai
đường chạy độc lập: S1 cũ không chuyển `BOOM_SHOP_LANG` vào `prepare-s1`, và
runner Wine luôn sao chép `data/game/vi` cho mọi ngôn ngữ. Đã sửa self-host để
chấp nhận `vi|en|ko` và truyền `--shop-lang`, đồng thời runner sao chép
`data/game/<language>`. Không sửa client nguồn.

Gói candidate mới: `qa1217-map-locale-server-mapfix-r2.tar.gz`, manifest
`64d644765bf5abb6b0de979ba2f15f62e531bd51845efd15eb2c1f9d728a07d4`, archive
SHA-256 `3ae2e3de99af7dce738f30b0ba1039e247230f085b40e09009223228d9ebe752`.
Gói tự xác minh khớp manifest; `kr-service` là
`89c4a61e347a5bcba4629ddaea07f6b045e88703cb253092cca40b630792a6b3`.

Runtime candidate với biến locale rõ ràng: EN `GOLEM-SYNC PASS`,
`MAP-LOCALE BLOCKED` (không còn hàng VI đã biết); lượt KO đầu bị
`GOLEM-SYNC FAIL` ở anchor `choose` do fixture dùng ảnh tham chiếu cũ. Đã
chạy lại bằng ảnh `choose` KO đã có, đạt `GOLEM-SYNC PASS` và
`MAP-LOCALE BLOCKED` vì chưa có golden KO được duyệt. Các FAIL/BLOCKED lịch sử
của `qa1217-map-locale-en-final3` và các lượt 200 ms vẫn giữ nguyên, không cộng
điểm chéo build. Ca P1 vẫn mở cho đến khi có nguồn golden KO được duyệt.

**Chưa đạt Open Beta.** [CP483](../evidence/checkpoints/records/CP483.json) · Wine 10 VI, KR 00967.
S1 checked881 sau #1275: sáu trận Forest07 bốn máy, đủ 24 khoản,
110 ô vàng đúng trên 22 ảnh. Hai đường thắng Golem đều đạt nhưng
**P0 đồng bộ vị trí vẫn mở**. Hai gói client tính riêng.
[Chi tiết](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

Lô tiếp theo trên cùng S1 `44ac0c…` + LANBoom `c84a77…`: roster Pen/Seal/Turtle/Snow
đạt 4/4; hit Snow/Turtle/Pen đạt 3/4 (Seal **BLOCKED** vì kịch bản không tạo được
hit khi người chơi còn sống); Golem thắng đạt, chuỗi Boss → Golem **BLOCKED** vì
thiếu ảnh preview `MonWarsBBR`. Lượt role RC4 bị loại khỏi bảng do fixture ảnh
không khớp gói client. Đã sửa ánh xạ Pet Dragoni `150151 → GreenDragon type 4`
trong commit `f20b67f9`, Rust/kr-wire 143/143 đạt. Đợt Shop tiếp theo đã sửa
ánh xạ lớp CharDeco generic theo tab, char_hint 4/27/28, ưu tiên bản ghi Pet
Dragoni thật và projection LevelChanger category 29; nhóm hồi quy hiện tại
đạt `kr-wire 144/144` và `f4a_economy_wire_tests 5/5`.

<!-- counts -->

**Kiểm kê đủ 209 ID đăng ký** (tính tự động từ `tools/qa/cases.py::registry()` và
`tools/qa/inventory.py`). Recipe hiện tại 179 sau khi thêm `CAPTAIN-START`; mẫu
số ID không đổi. Không dùng aggregate 54/61/93 của candidate cũ.
Report đã quét: 1.893 `qa_report.json`; retry được gộp theo ID. Hai bằng chứng
ngoài report đủ điều kiện được thêm ở lớp lịch sử: `RANKED-SUPER`
(`qa1222-rankpair-v2-r1/r2`, semantic + result + relogin) và
`TOURNAMENT-BRACKET` (`qa1219-tournament-win-chain-current-r8`, full chain +
reconnect trên candidate lịch sử). Evidence mới không thay thế verdict hash khác.

### Tối ưu kiểm kê theo candidate hash · 23/12/2026

`tools/qa/inventory.py` hỗ trợ `--candidate candidate.json` để lọc report theo
đúng `server`, `client`/`player`, `db` và `fixture` trước khi tính verdict. Bộ
lọc dùng alias schema cũ nhưng so sánh giá trị tuyệt đối; evidence external chỉ
được cộng vào coverage tích lũy, không được lọt vào verdict candidate. Vì vậy
retry khác build không thể kế thừa PASS, và ca chưa xuất hiện trên candidate
sẽ hiện `NOT TESTED` thay vì bị che bởi lịch sử. Regression `tools/test_run_qa.py`
đã nâng lên 44/44 PASS. Lệnh kiểm nhanh:

```text
PYTHONPATH=tools python3 -m qa.inventory local/runs --candidate candidate.json --json candidate-inventory.json
```

Kiểm kê tích lũy vẫn giữ nguyên 209 ID, 179 recipe, 176 PASS, 5 FAIL,
7 BLOCKED, 21 NOT TESTED (đã test 181); bảng trên không đổi mẫu số và không
xóa verdict lịch sử.

Đối chiếu lại 24 ID từng được liệt kê là chưa test: `CAPTAIN-START` đã PASS
trên Wine thật; `WIN10-2K` và `NET-M8` đã chạy probe môi trường và chuyển
BLOCKED có bằng chứng (không tính là đã test gameplay). Mười chín ID P1 còn
`NOT TESTED` là `ITEM-OXYGEN-RUNTIME`, `ITEM-NITRO-RUNTIME`,
`ITEM-FUEL-RUNTIME`, `ITEM-HOLLOW-BOMB-RUNTIME`, `WINDOW-SCALE`, `GEAR-OWNER`,
`GEAR-HORN`, `GE-BUG-001`, `GE-BUG-002`, `GE-BUG-004`, `GE-BUG-005`,
`GE-BUG-006`, `GE-BUG-008`, `GE-BUG-009`, `PVE-HERO`,
`EN-SMOKE`, `KO-SMOKE`, `VISUAL`; P2 còn `ITEM-COOKIE-ROLLER-RUNTIME` và
`REGISTER`. Tổng hiện hành là 21 NOT TESTED, không mất ID nào; các ca thiếu
recipe vẫn được giữ riêng để bổ sung fixture/oracle thay vì tự động coi là
BLOCKED.

`MAP-EARLY` đã retry trên bundle hiện hành qua `qa1223-map-early-current-r1..r8`.
Các lượt r1–r4 dừng ở cửa sổ early do runner chờ room golden; r5–r8 đã sửa
runner để pre-position con trỏ, chờ `585` không chụp ảnh và bấm picker ngay.
Lượt r8 dùng refs AI đầy đủ, thu được `585` rồi `96`, nhưng `room_setup_written`
vẫn đến trước marker click; ca giữ **BLOCKED (client/server transition không
cho mở picker trước setup)**, không biến thành PASS từ ảnh picker sau đó.
Report r8 SHA-256 `036bec4361580ddcf66497966bddc8cf57874b9c253dba33a38b720cb0b2f49a`,
events SHA-256 `48f095fa94429efaf6a64ede1f699c8116fcffabfdae6fce25b2456f6e4eee7c`.

| Mức | Đăng ký | Có recipe | Đã test | PASS | FAIL | BLOCKED | FLAKY | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 103 | 98 | 100 | 100 | 0 | 3 | 0 | 0 |
| P1 | 95 | 73 | 73 | 69 | 4 | 3 | 0 | 19 |
| P2 | 11 | 8 | 8 | 7 | 1 | 1 | 0 | 2 |
| **Tổng** | **209** | **179** | **181** | **176** | **5** | **7** | **0** | **21** |

Invariant: `103+95+11=209`; `PASS+FAIL+BLOCKED+FLAKY+NOT TESTED=209`;
`Đã test=PASS+FAIL+FLAKY=181`. Coverage tích lũy theo ID duy nhất, gồm
evidence external đã xác minh, là 176 PASS, 5 FAIL, 7 BLOCKED, 21 NOT TESTED.
Năm FAIL chưa từng PASS:
`ITEM-SENSOR-USE`, `ITEM-BOND-TRAP-RUNTIME`, `MAP-EARLY`, `GE-BUG-011`,
`ITEM-POTION-RUNTIME`. Bảy ID đang mở mà chưa có PASS lịch sử hợp lệ:
`ITEM-BOND-TRAP-RUNTIME` đã có FAIL nên được tính FAIL ở lịch sử; các ID
BLOCKED thuần hiện còn `GE-BUG-007`, `PLAZA-SQUARE`, `SHOP-CATEGORIES`, `GE-BUG-016`,
`SHOP-TEXT`, `WIN10-2K`, `NET-M8`. Hai ca môi trường đã chạy probe ngắn
`qa1223-env-gates-r1c` và giữ BLOCKED vì thiếu Windows 10 VM / Internet thật;
không biến thành PASS từ Wine/Xvfb. Danh sách mở đầy đủ còn 35 ID và được xuất bởi
`python3 -m qa.inventory local/runs --external local/runs/qa-inventory-external.json`;
21 ID NOT TESTED được giữ nguyên, không biến “thiếu recipe” thành blocker tự động.

**Verdict candidate hiện hành:** server Ranked v2 `d4bb140f279fcd72d8c5f5987188c7d7cda2ffb714b708eeea79f921c65b850a`,
client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
pack `0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`,
DB fixture `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`.
`RANKED-SUPER` PASS cho hai người thật Tomb12, cả hai chiều thắng/thua và
relogin; semantic tool `f68089bf`, evidence r1/r2 trong
`local/runs/qa1222-rankpair-v2-*/runtime/`. `TOURNAMENT-BRACKET` trên hash
hiện hành chưa đóng: full-chain PASS chỉ áp dụng candidate lịch sử
`qa1219-tournament-win-chain-current-r8`; probe Cup v2 không nhận `519` và
được giữ BLOCKED harness. Các ca P0 khác không được suy rộng từ Rank.

**Thay đổi đợt này:** `CAPTAIN-START` được đóng PASS lần đầu trên Wine thật sau
khi sửa chuỗi Captain host-team/guest-Ready/host-start và teardown mode-specific;
report `local/runs/qa1223-captain-start-opt6/qa_report.json`, server
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, DB
`ec329ee21157893c2708f9d32b72ac376689eabb02791903296fab9f1b064eed`, fixture
`471bb6b791c2d674d2b5b6937198f8785ad89df4052c9a08a471d53e4b5f78d4`. Ba lượt
raw trước sửa vẫn giữ nguyên. Runner regression `40/40 PASS`; 21 ID NOT TESTED vẫn cần môi trường/fixture/oracle
riêng. `WIN10-2K` và `NET-M8` đã có probe BLOCKED với điều kiện cụ thể; ưu tiên
tiếp theo chuyển sang fixture/runtime độc lập `ITEM-OXYGEN-RUNTIME`,
`ITEM-NITRO-RUNTIME`, `ITEM-FUEL-RUNTIME`.

`CAPTAIN-START` vẫn giữ recipe tự động `captain-start` (mẫu số ID không đổi,
179 recipe). Các lượt r3/r4/r5 và opt2–opt5 giữ raw FAIL/BLOCKED harness; opt6
đã PASS sau bản sửa runner. Không suy rộng verdict này sang map hoặc ngôn ngữ khác.

`qa1223-tournament-role-probe-r2` là bounded probe một vòng trên archive room-binding `a1354ff4…`. Lượt đầu dừng trước gameplay vì refs thiếu ảnh `find`; lượt route trực tiếp vào room đã tạo match đang chạy nhưng chưa có `175/180`, `match_players` còn outcome `NULL`, và không có snapshot `f6_tournament_records` đủ để xác định vai trò thắng/thua. Giữ `TOURNAMENT-BRACKET` **BLOCKED harness/fixture role mapping**; không nâng từ packet `196` hoặc match đang chạy. Evidence `local/runs/qa1223-tournament-role-probe-r2/runtime/` (events SHA-256 `125f8e2def8604c71160277b0d4c5085506c9dac2a3269304bc31cc2820a4cf1`, after SHA-256 `33f9664fd3c13145e5832a05e7fbfd3c49c4351315b74d56f6066ac8fd8809f1`). Bước kế tiếp là fixture có oracle `find` và mapping bot/role trước khi full bracket.

`dbcd7a97` sửa lỗi gameplay: khi bot Tournament settle qua queue thường, engine giờ gọi
`advance_round_for_winner` hoặc `record_loss_for_player` và gửi lại packet bracket; regression
`tournament_bot_queue_settlement_advances_the_bracket` cùng nhóm Tournament đạt `8/8` Rust PASS.
Bundle QA được build từ source này, manifest SHA-256 `64b16f00dcb1c718fbfaaac64b97f4232300c28c8a8f3f65084afe068fa9d17a`,
archive SHA-256 `8031ccb0c8caf011f374efe21cc7068c31fcd6ea178e0df6be8561589e475fd8`, client
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, pack
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`, fixture DB
`84340ae31100b301b6b0218c08b1c5a3d6ef40a1d71e419db084ea3e9e7c287d`. Wine thật
`qa1223-tournament-fix-runtime-r1` chạy đủ ba round và thu `196→175→180` trên stream `4/8/10`,
nhưng player 2 thua cả ba trận nên record giữ `round_stage=1`, `champion_name=NULL`,
`rewarded=0`; chưa đủ điều kiện nâng `TOURNAMENT-BRACKET`. Report SHA-256
`3bfd2029114e6c5e970f4177651c8306b8cc915f33fe7dc60f123312674d8c44`; evidence chính
`runtime/before-relogin.json` SHA-256 `0e79c9280bfc5e849f04aafa0ccc0149727595f3e94cd5ac1420666a845a18f1`.
Lỗi relogin cuối là prelogin port collision sau teardown, giữ ở lớp harness. Bước kế tiếp là
fixture thắng có kiểm soát hoặc oracle thắng trực tiếp, chạy một round rồi full bracket và relogin.

Probe route tiếp theo `qa1223-tournament-bomb-win-r3c` được tối ưu để dừng ở
một round bounded, chụp khung result ngay khi nhận `175`, và luôn lưu sidecar
trước teardown. Trên cùng archive `8031ccb0c8caf011f374efe21cc7068c31fcd6ea178e0df6be8561589e475fd8`,
client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, pack
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1` và fixture
`84340ae31100b301b6b0218c08b1c5a3d6ef40a1d71e419db084ea3e9e7c287d`, trận thật
hoàn tất `196→175→180` trên stream `4/6`; `matches` ghi `complete/elimination`
và `match_players` xác định `player_id=2 (pipiz)` bị loại ở round 1. Sidecar
`accounts.sqlite.f6_ranked.sqlite` vẫn có `round_stage=1`, `champion_name=NULL`,
`rewarded=0`; ảnh `023-A-result-on-175.png` là khung đen nên chưa có visual
winner oracle. Ca `TOURNAMENT-BRACKET` tiếp tục **BLOCKED (thiếu fixture thắng /
result oracle)**, không quy lỗi server và không nâng PASS từ packet/lifecycle.
Report SHA-256 `a3599c73e515612bcc3c7f3dab65b02265ff930b1d013eb1f44f6d4996d403e1`;
sidecar `after-result.json` SHA-256 `88ecd86fc3771b8f1d640f4ac5465ae2ef1f38da6cdb17a44e1120d9e12a17d3`,
events `events-finally.json` SHA-256 `0e42fd93b1e3c6b5b8f05920c229cc298ed934478cd05c387d02ca0199565454`.
Đây là retry có lý do để sửa oracle, không tăng mẫu số và không thay đổi bảng
coverage 209 ID.

Hai P0 môi trường được chạy probe ngắn `qa1223-env-gates-r1c` trên client
VI SHA-256 `73dca293b7268acd575f2784c657b437396765dbdba9441854a1af0fe9574c1e`,
Wine `10.0-20260425 (CachyOS)`, Xvfb `2560x1440x24`. `run.json` SHA-256
`d40b4d3f62b08fd1aa15f0974432b63ae66003ef0229aff56f5d8e6b062c3840` ghi
loopback-only, không route IPv4, không TCP event và `CA.exe launcher_returncode=53`;
`windows-00.txt` chỉ có root X window. `WIN10-2K` và `NET-M8` vì vậy là
**BLOCKED (thiếu Windows 10 VM/DPI và Internet/room directory thật)**, không
phải PASS Wine và không suy rộng sang candidate phát hành. Report SHA-256
`a7bbf81908cc4183d40a86de20574890e0ae3333a271626b3730fb3a05b34804`.

<details><summary>Nguyên tắc đếm</summary>

Mỗi ID chỉ tính một lần. Retry cùng ID không tăng mẫu số. PASS lịch sử không
được dùng làm PASS candidate khi đổi server/client/DB/fixture; FAIL/BLOCKED
lịch sử không bị xóa. `qa-inventory-209-with-external.json` là artifact local
để tái lập số liệu, không chứa credential.

</details>

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP | Forest07, 2v2 ngắt chủ, đổi đội xóa Ready, cứu đồng đội; P0 four-seat và six-seat `PVP-SIX` trên candidate 100 ms. | Hòa, map khác; lifecycle sáu ghế còn lại. |
| Săn thủ lĩnh | Forest07, ngắt chủ chốt trận, đổi đội và cứu A trước khi hạ C rồi B; contact sáu ghế đã chứng minh `118→160` sau khi captain mất, settlement một lần. | CAPTAIN-SIX tổng quát, cờ, hồi sinh, luật ở các biến thể và đa ngôn ngữ. |
| Multiplayer, lifecycle | Ngắt chủ/khách, đổi chủ, kết quả và trở lại phòng trên VI candidate. | Ready sớm, Internet, tray/DPI, EN/KO hành vi đầy đủ. |
| Monster, AI | Roster và hit mẫu; Golem/Boss outcomes; BOMB-COLLIDE, GOLEM-LANE host/guest và GOLEM-MISS PASS; AI Battle 6/6. | BOMB-HOLD FAIL theo oracle tự lặp; hit Seal, lệch vị trí, đợt sau và full mode coverage. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map; static catalog và wire regression đạt. | Ảnh và hành vi; GE-BUG-010…016 runtime còn BLOCKED. |

### P0 follow-up sau Captain contact — 18/12

`qa1218-ready-early-fixed` đạt `CATALOG PASS` nhưng `READY-EARLY BLOCKED` vì
Wine trượt cửa sổ thao tác sớm; không có cơ sở kết luận server sai. Lô
`qa1217-captain-fixed-six-regression` giữ `CAPTAIN-SIX` và
`CAPTAIN-SIX-IDLE` là raw `FAIL no game window` (harness), không cộng vào lỗi
gameplay. CI cho main `9db6ecd6` đã PASS Rust, Windows service và pack-install.

**Cùng S1, player403** `700793f0bc10`, mon883, không cộng vào bảng:
hai người hạ đủ 18 Golem trực tiếp và sau boss, cả hai thấy PERFECT,
tổng mỗi người +200 EXP và +200 vàng. Vào thẳng lệch 12,86% trung vị
và 23,62% đỉnh; qua boss 9,38% và 16,22%. **P0: 2 PASS, 2 BLOCKED**
(đồng bộ ở cả hai đường). **P1: 2 PASS** (máu và giờ boss). Còn 178 NOT TESTED.

**Lịch sử, không chuyển điểm.** [CP481–482](../evidence/checkpoints/records/CP482.json)
fast829 `d26cb6f39918`: player813 chín trận Forest07, 36 khoản,
170 ô vàng, thử ba đội và chặn 2–1–1. Khi A mất vai thủ lĩnh,
D vẫn đặt được boom, chưa xác minh luật KR. Player403: 7/7 phòng,
thua sáu map, đổi chủ sau khi hạ quái, máu và giờ boss đạt. Golem
lệch 17,86% khi vào thẳng (FAIL). Snow tối đa 4/5 cột, Pen 4/10,
Seal chưa hạ khi còn sống, Rùa đạt sao cầu và sao bắt buộc.

[CP470–480](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md):
đã kiểm riêng các bản cũ về đổi chủ, ba đội, bốn đội, chuyển vai,
chốt giờ Forest02/12/14. Một lượt cảnh báo PvP FLAKY do máy C không lên.
[CP461–469](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md):
đã kiểm lại #77–80 (xử thua khi đội trưởng rời, đặt boom một người,
quyền quái, người rời xuất hiện lại). Từng kiểm lên cấp, tray,
Guest → Account, tặng/bán/xóa, hai boom, Pet và thuê. Chưa xác nhận
hết map, danh mục hay hiệu ứng hai phía.

**Sổ lỗi từ CP413:** 85 phát hiện, 72 có sửa, 70 kiểm lại đạt, 15 còn mở.
#85 đã kiểm lại cả PvP, Monster và AI; cảnh báo lệch đội đã gọn.
Còn cờ, rớt chủ khi thay bot, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, nhãn nhận quà,
ngắt chữ ở mô tả cờ.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), cờ và hồi sinh Săn thủ lĩnh,
rớt chủ khi thay bot (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).

**[QOL đã duyệt](README.md#qol-đã-duyệt-trước-open-beta) · 4/12 PASS runtime, 4/12 PARTIAL runtime, 4/12 static/not tested**, tối đa 15% sau P0.
Trên branch `feat/qol-pack`, mã Q01–Q05 và Q11–Q12 đã có route server/unit;
Q06 có cảnh báo focus launcher đa ngôn ngữ; Q07 có chuỗi lỗi có hướng xử lý;
Q08 xuất `support-summary.txt` đã lọc bí mật; Q09 giữ trạng thái launcher/Server
nhất quán; Q10 có baseline/golden sprite hiện hành. Commit mới `e21be12c` bổ
sung Q06 và tách số kết nối/Bot cho `!online` và `!room`. Ở thời điểm
 checkpoint này, đây chỉ là bằng chứng code/static/unit; các verdict runtime mới
 được ghi ở mục Wine phía dưới.
Commit `ffb98c11` tinh chỉnh câu trả lời thành số **người** và số **Bot** riêng,
không để người chơi phải tự trừ tổng kết nối.

### QOL implementation checkpoint · `feat/qol-pack` · 26/12/2026

- Q01–Q03: `!help`, `!online`, `!room`, `!ping`; lệnh được chặn trước broadcast,
  trả riêng opcode 28, và `!online`/`!room` tách số kết nối với Bot.
- Q04–Q05: sidecar riêng theo `player_id + mode` nhớ map gần nhất và No-Item;
  tùy chọn Bot launcher vẫn được lưu riêng, không ghi vào DB gameplay.
- Q06: `window::Event::{Focused,Unfocused}` chỉ cảnh báo một lần khi launcher
  lấy lại focus trong lúc session còn chạy; không gọi `gain_focus` từ cảnh báo.
- Q07–Q09: chuỗi VI/EN/KO cho lỗi launcher, báo cáo hỗ trợ lọc secret/invite/path,
  và trạng thái Server/launcher có chỉ báo Checking/Ready/Offline hoặc Starting/
  Running/Stopped rõ ràng.
- Q10–Q12: giữ ánh xạ sprite/golden hiện hành, hint lý do Shop theo mã an toàn,
  cùng `!stats`/`!last` đọc match history giới hạn 20 trận.

Kiểm tra tại checkpoint: `cargo test -p kr-service --lib qol --locked` 4/4,
`cargo test -p kr-player --bin kr-player --locked` 44/44, và `cargo check`
cho cả hai crate đều PASS. Đây là snapshot trước khi có gói Wine r2–r4; không dùng
đoạn này thay cho verdict runtime hiện hành.

### QOL quick audit lịch sử · 26/12/2026

Mục này giữ snapshot trước lượt Wine r2–r4. Verdict hiện hành nằm ở mục
`QOL Wine runtime QA` ngay bên dưới; không dùng bảng lịch sử này để suy ra trạng
thái hiện tại của Q10/Q11.

Lô kiểm bounded không mở soak: `kr-service` QOL **5/5 PASS**, `kr-player`
**44/44 PASS**, `kr-server-gui` **2/2 PASS**, `tools/check_docs.py` **PASS**.
`tools/l10n_ui_linter.py` vẫn **FAIL 27 lỗi nền** (1 thanh category và 26 tên
Shop VI vượt 126 px); `tools/shop_l10n_audit.py` vẫn **FAIL** ở parity icon
Rust hiện hành, trong khi icon hỏng trực tiếp, tên Hangul/raw key, pet ability
và bundle rỗng đều bằng 0. Hai lỗi static này không được chuyển thành PASS Q10/Q11
và không sửa hàng loạt trong lô QOL ngắn.

| QOL | Verdict lô nhanh | Bằng chứng |
|---|---|---|
| Q01 | STATIC PASS / runtime NOT TESTED | parser, reply riêng và help filter |
| Q02 | STATIC PASS / runtime NOT TESTED | lobby/room formatter, tách người/Bot |
| Q03 | STATIC PASS / runtime NOT TESTED | ping route và notice bounded |
| Q04 | STATIC PASS / runtime NOT TESTED | map sidecar theo player + mode |
| Q05 | STATIC PASS / runtime NOT TESTED | No-Item preset và BotOptions persistence |
| Q06 | STATIC PASS / runtime NOT TESTED | focus transition helper + VI/EN/KO |
| Q07 | STATIC PASS / runtime NOT TESTED | actionable error strings và mapping |
| Q08 | STATIC PASS / runtime NOT TESTED | redacted support summary test |
| Q09 | STATIC PASS / runtime NOT TESTED | launcher/server GUI state tests |
| Q10 | BLOCKED static | linter/audit còn lỗi nền, chưa có ảnh golden mới |
| Q11 | STATIC PASS / runtime NOT TESTED | denial mapping an toàn; Shop audit còn parity gap |
| Q12 | STATIC PASS / runtime NOT TESTED | bounded match-history formatter |

Không nâng mục nào thành runtime PASS từ lô này; đây là điểm dừng bounded theo
yêu cầu kiểm nhanh và chính xác.

### QOL Wine runtime QA · `qa1226-qol-runtime-r2..r4` · 26/12/2026

Gói kiểm mới nhất (đã rebuild sau `f0c663bd` + vá 3 bug thật bắt trực tiếp trong
Wine):
- Server: `local/runs/qa1226-merged-server-pack/BoomServer-Linux.tar.gz` (`sha256: b4c657afdf6ec423b981a93e51c5c01d8d500f84af0c86d37c0cbe2e6d433039`)
- Player: `local/runs/qa1226-qol-pack/LANBoom-Linux.tar.gz` (`sha256: 8e927561e35fc3c3c868cffc269e908a704cb14ed1d7934d4b6266f6b736e444`, gồm 26 tên shop VI + `Bom`/`Cảm` + 53 mô tả map đã wrap, `verify_player_release_pack.py` `"ok": true`)

**3 lỗi thật phát hiện & đã vá sạch khi chạy Wine live:**
1. **Q10 (`shop.rs:817,823`):** `data/payload/languages/vi/shop_categories.ini` đã có `Bom`/`Cảm`, nhưng server `kr-service` gửi opcode `675` từ hằng dự phòng `DEFAULT_VI949X_SHOP_CATEGORIES` vẫn là `Boom`/`B.cảm` → đã sửa thành `Bom`/`Cảm`, ảnh live `08_shop_cat2_bom_cam_bar.png` xác nhận hiển thị `T.cả | Bom | NV | Nón | Áo | Mặt | Cánh | Cảm | H.ứng`.
2. **Q03 (`qol.rs:75`):** câu trả lời `!ping` dài bị ngắt giữa từ `giả l / ập` → rút gọn thành `[QOL] Pong từ server. Server không giả lập số ping; xem RTT tại client.` (1 dòng sạch).
3. **Q04/Q05 (`room.rs`, `room_io.rs`, `session_packets.rs`, `session_lifecycle.rs`):** khi vừa tạo phòng (`opcode == 81`), `host_select_map_by_name` / `host_set_no_items` bị fail âm thầm do `host_utility` bắt buộc `member.setup == true`; đồng thời GUI map-select (`observation.selected_map_info`) chưa gọi `remember_map`, và gói map ngẫu nhiên tự động (`code = 0xFFFF`) lúc mở phòng ghi đè map đã lưu. Đã thêm `apply_initial_map_by_code`, gọi `set_initial_no_items(true)` và lọc `!selected_map_is_random`; lượt `r4` xác nhận sidecar `maps=[(2,0,1127,'Xmas03')]`, `rooms=[(2,0,1)]`, `native_tls_qol_last_map_applied`, `native_tls_qol_no_items_applied`, và phòng `S03` tự hiện `Noel 03`.

| QOL | Verdict sau `r2..r4` | Bằng chứng & phần còn mở |
|---|---|---|
| Q01 | **PASS runtime (1 máy)** | `r2`: lobby ẩn `!room`, phòng hiện `!room` + `!bot help`, `!room` ngoài phòng báo riêng, chat thường không bị nuốt. |
| Q02 | **PARTIAL runtime** | `r2`: lobby/room tách người & Bot đúng ở ca 1 máy (`1 người, 0 Bot`); chưa chạy soak nhiều máy (vào/rời/đổi chủ/mất kết nối). |
| Q03 | **PARTIAL runtime** | `r2`: trả lời pong 1 dòng sạch không ngắt từ (`03_lobby_ping.png`); HEAD hiện tại đã trả RTT thật dạng ngắn `Pong · N ms.` và native TLS test PASS, cần chụp lại client để nâng runtime. |
| Q04 | **PASS runtime (tạo lại cùng mode)** | `r4`: `!map Xmas03` → rời phòng → tạo lại `S03` tự khôi phục `Noel 03` (`19_room_recreated_q04_q05.png`, `native_tls_qol_last_map_applied`, random `Factory19` không ghi đè). Đổi mode/tài khoản/map bị gỡ: mới có unit test. |
| Q05 | **PARTIAL runtime** | `r4`: `!noitem on` lưu `qol_room_preferences=(2,0,1)` và phát `native_tls_qol_no_items_applied` khi tạo lại `S03`. BotOptions/đổi chủ: chưa test live. |
| Q06 | STATIC PASS / runtime NOT TESTED | `kr-player` unit tests **44/44 + 4/4 + 7/7 PASS**; chưa test Alt+Tab Wine/Windows live. |
| Q07 | STATIC PASS / runtime NOT TESTED | `kr-player` unit tests PASS; chưa tiêm ma trận lỗi kết nối/phiên/tx VI/EN/KO live. |
| Q08 | STATIC PASS / runtime NOT TESTED | `kr-player` `diag.rs` redaction unit tests PASS; chưa bấm xuất file GUI live. |
| Q09 | STATIC PASS / runtime NOT TESTED | `kr-server-gui` **2/2 PASS**; chưa test tray thu/hiện GUI live. |
| Q10 | **PASS runtime (`cat=2` `Bom`/`Cảm` + linter/audit)** | `r2`/`r4`: `08_shop_cat2_bom_cam_bar.png` hiện đúng `Bom`/`Cảm`, `l10n_ui_linter.py` 0 lỗi, `shop_l10n_audit.py` `"ok": true`. Chưa chụp cuộn riêng từng thẻ của cả 26 món đổi tên. |
| Q11 | **PARTIAL runtime** | `r3`: mua hợp lệ live PASS (`Tim bùm bùm plus`, `487,200 → 475,200` Xu, `15b_shop_after_buy.png`, `native_tls_f4_shop_506_replied`); unit test hiện bao phủ toàn bộ reason denial an toàn, chưa chạy ma trận thiếu tiền/đầy túi/món trùng live. |
| Q12 | **PASS runtime (sổ thắng)** | `r2`: `07_lobby_normal_chat.png` khớp sổ (`2 trận: thắng 2, thua 0, hòa 0, hủy 0`; `MonGolem01 · map 501 · kết quả win`). Unit test hiện bao phủ empty-history và thắng/thua/hòa/hủy; chưa chạy trận runtime mới cho các kết quả còn lại. |

Static checks đi kèm: `kr-service --lib qol` **7/7 PASS**, native TLS exact QOL **1/1 PASS**, `kr-player` **44/44 + 4/4 + 7/7 PASS**, `kr-server-gui` **2/2 PASS**, `shop_l10n_audit.py` **`"ok": true`**, `l10n_ui_linter.py` **0 lỗi**, `check_docs.py` **OK**.

## Cập nhật phiên QA 16/12/2026

- T1 `qa1216-t1-qol` trên HEAD `889034c7`: `RUST` **PASS** 46 hồi quy Rust;
  `L10N` **PASS** (giới hạn UI, không phải bằng chứng runtime); `CATALOG`
  **BLOCKED** vì lượt này không được cấp archive BoomServer. Không suy PASS
  Shop hoặc gameplay từ lượt T1.
- Lượt T1 tiếp theo `qa1216-t1-qol-catalog` đã cấp đúng gói
  `BoomServer-Monster-current.tar.gz`: `CATALOG` **PASS** (373 map, 8.165
  stock), `L10N` **PASS**, `RUST` **PASS** 46 test. Đây là kiểm dữ liệu/static;
  chưa thay thế các ca Shop runtime GE-BUG-010…016.
- Các kiểm gần nhất trên build runtime trước đó vẫn giữ nguyên provenance:
  PvP/Monster đã có nhiều lượt PASS, nhưng đồng bộ vị trí Golem và các ca
  Boss → Golem còn mở; xem các run được ghim trong CP483 và mục GOLEM-SYNC.
  Không chạy lại hoặc cộng điểm khi hash gói thay đổi.
- Bước tiếp theo: hoàn tất lô multiplayer P0 đang dở (đặc biệt BOSS-GOLEM,
  GOLEM-SYNC, mất chủ và kết quả thua), sau đó dùng cùng phiên Wine tương thích
  để chấm Q01–Q05 theo nhóm chat/sảnh/phòng. QOL vẫn chưa có PASS runtime.

### Kết quả runtime vừa thu được

- `qa1129-pvp905` **PASS**: bốn ca rơi chủ/đổi đội và hai ca cứu đồng đội;
  dữ liệu tiền và trạng thái phòng khớp bằng chứng của lượt chạy.
- `qa1129-check908` **PASS**: chuyển chủ, Forest12 ở cả hai mode, chọn nhân vật
  sớm và muộn; hai phía và DB đều khớp trong phạm vi ca.
- `qa1129-coop906` **FAIL** `GOLEM-SYNC`; `BOSS-GOLEM` **BLOCKED** vì lệch
  vị trí Golem. Thanh máu và đồng hồ boss đạt, nhưng không đóng P0 đồng bộ.
- `qa1129-snow907` **BLOCKED**: cột giữa mới dọn được 4/5; phía chủ còn giữ
  mask đá sau khi rời. Giữ nguyên bằng chứng, không đổi thành FAIL hay PASS.

### GOLEM-SYNC client-copy probe

`qa-golem-ab100g` (16/12) chạy riêng `BOSS-GOLEM`, `BOSS-GAUGE` và
`BOSS-CLOCK` trên gói queue 64, client copy đã giảm chu kỳ 200 → 100 ms:

- client copy SHA-256 `38939114cd7591c93ee5e9fa9595e5bd73112cde30e8f2e5702db32f1f5fe9a4`;
  client gốc điều khiển `72da8be5ee640d50e4dfd737b6a8c7c050085d83d53d79387a1bb4d3e21e5790`;
  companion `c4d77fdea63103e844637f7125d49424ca781aefecbf93d50b85e7e8d43bc416`.
- `BOSS-GOLEM`, `BOSS-GAUGE`, `BOSS-CLOCK`: **PASS**; relay, hai phía,
  lobby và DB settlement đều được kiểm trong cùng lượt. Catalog: 373 map,
  8.165 dòng stock **PASS**.
- Đây là bản copy offline để chẩn đoán, không thay oracle, protocol, DB hay
  client nguồn. Vì client nguồn 200 ms vẫn `GOLEM-SYNC BLOCKED` ở
  `qa-golem-ab200f`, P0 đồng bộ vẫn là blocker Open Beta. Không cộng PASS của
  bản copy vào tổng hợp build phát hành và không có binary phát hành.

### Lô runtime cùng ngày trên server hiện tại

Các run `qa1216-pvp-mp` và `qa1216-monster-current` dùng HEAD trước khi chỉ
ghi tài liệu QOL; phần code gameplay không đổi giữa hai HEAD.

- PvP: `PVP-DRAW`, `PVP-FOUR`, `PVP-SIX` **PASS**; thưởng và nhãn sáu người
  khớp trong `qa1216-pvp-mp`. Một lượt `PVP-DRAW` khác **BLOCKED** do thiếu
  ảnh UI tham chiếu, không được tính là FAIL.
- Monster: `GOLEM-WIN`, `BOSS-WIN`, `BOSS-GAUGE`, `BOSS-CLOCK` **PASS**;
  `GOLEM-SYNC` **BLOCKED** và `BOSS-GOLEM` **FAIL** ở relay/motion trên client
  nguồn 200 ms. Đây là blocker P0 còn mở dù client copy 100 ms có probe PASS.
- Shop: catalog hiện tại **PASS** 373 map và 8.165 dòng stock. Các ca hành vi
  GE-BUG-010…016 vẫn `BLOCKED` vì cần hai client/fixture đúng map; không suy
  sprite, giá hoặc khả năng mua từ catalog tĩnh.

### Điều kiện chạy Wine

Lượt `qa1216-captain-followup-wine` (CAPTAIN-SIX, CAPTAIN-RESCUE) bị
**BLOCKED trước khi mở client** vì `/home` còn 149 GB, thấp hơn ngưỡng 150 GB
của quy trình dọn local. Không có kết luận gameplay từ lượt này. Kế hoạch dọn
dry-run đã tạo tại
`local/retention/qa-capacity-20261216/plan-20261216T020502Z.json` với hash
`d5b034486deb0267d9186f854867f2d0c155658ba9d999ae1dfd3c7606576781`; thao tác
xoá chưa thực hiện, chờ phê duyệt theo quy định retention.

### Vệ sinh dung lượng phiên 16/12

Hai lượt Cargo test trùng nhau đã bị dừng trước khi chạy ca mới; nguyên nhân là
link toàn workspace đồng thời, không phải dữ liệu gameplay. Cache `rust/target`
(khoảng 37 GiB) đã chuyển nguyên vẹn sang `/mnt/m2sata/boom-kr-server-target`
và giữ symlink tại checkout, nâng `/home` từ 140 lên 157 GiB. Không xóa run,
evidence, cache hoặc retention plan. Từ đây chỉ chạy một Cargo build/test lớn,
kiểm tra process và `df` trước mỗi lô; quy tắc đã ghi trong `AGENTS.md` và
`docs/qa/README.md`. Việc này không thay đổi trạng thái ca QA nào.

### Retention cache Cargo đã được duyệt và áp dụng

Kế hoạch `local/retention/qa-cargo-1216/plan-20261216T052943Z.json` có
SHA-256 `53e0a6da70b27e70bbe790c829b8945dfdf2d0c5fc1067a1a4b26ea712dcea35`
đã được chủ dự án duyệt. Công cụ retention xóa đúng 12 thư mục `debug/deps`
và `debug/incremental` của bảy target Cargo cũ; không chạm log, ảnh, DB,
binary chính hoặc hai target perf314. Kiểm sau dọn xác nhận các đường dẫn đã
biến mất và test retention 37/37 đạt. `/home` còn khoảng 203 GiB trống.
Cache mới tiếp tục dùng ổ phụ và symlink `rust/target`; trước mỗi lượt Wine
phải kiểm `df`, chỉ chạy một build lớn và dọn theo plan có hash được duyệt.

### Chẩn đoán relay BOSS-GOLEM và bản sửa chuẩn bị runtime

Lượt `qa1216-monster-current` và `qa1216-boss-golem-retry` **FAIL** trên
archive cũ có `authenticated_relay.queue_messages = 32`: lần lượt ghi
`2932/252` và `2711/222` nhận/từ chối. Đây là lỗi cấu hình của runtime
full-game, không phải bằng chứng tách riêng chu kỳ client 200 ms, vì burst
MonGolem01 có thể chứa 22 cập nhật mỗi nhịp. Probe `qa-golem-ab100g` dùng
queue 64 và client copy 100 ms đạt `3724/0`.

Đã sửa `tools/rust_package_runtime.py` để `prepare(..., scope="full-game")`
đồng bộ queue 32 lên 64 như builder, đồng thời thêm regression assertion vào
`tools/test_rust_service_package.py`. Kiểm đã chạy: package tests `38/38`,
test riêng full-game `1/1`, và `kr-tunnel` router `4/4` PASS. Chưa nâng
`BOSS-GOLEM`/`GOLEM-SYNC` thành PASS: cần chạy lại trên archive full-game mới
và client nguồn 200 ms sau khi đủ dung lượng Wine; các FAIL/BLOCKED lịch sử
được giữ nguyên.

### Q01 static/unit evidence

`bot_ai` unit regression: **14/14 PASS**, gồm nhận dạng lệnh `!bot`/`/bot`,
quyền host, tuỳ chọn SQLite và vòng đời bot. Hai chat integration test cũng
**PASS** (prefix chủ đã xác thực, hàng đợi chat bị chặn đúng khi revoke/expiry/
disconnect). Đây là bằng chứng server/packet; Q01 vẫn **chưa nghiệm thu runtime**
vì chưa kiểm `!help`, trả lời trên client và khả năng hiển thị theo locale.

`live_writer_backup_restore_two_tls_players_and_shutdown_recovery` **PASS**
cho health lifecycle: hai người online, room/round counters cập nhật, rồi
drain về 0 sau shutdown/relogin. Đây là unit/integration evidence cho Q02,
chưa phải kiểm lệnh `!online`/`!room` trên client Wine.

Rà mã Q03–Q05: chưa có route runtime riêng cho `!ping`, chưa có store nhớ map
gần nhất theo mode; Q05 chỉ có store tuỳ chọn bot theo tài khoản và kiểm unit
`tier3_tier2_tier1_bot_commands...` **PASS**. Vì vậy Q03/Q04 giữ
`NOT TESTED`, còn Q05 mới là bằng chứng static một phần, không tự nâng trạng
thái nghiệm thu QOL.

Rerun `cargo test --lib preferences` đạt **4/4 PASS** (bot preference,
settings persistence và stale-write guards). Phạm vi vẫn là persistence nội
bộ; chưa chứng minh client nhớ preset phòng/map sau relogin.

### Rerun full-game queue64 trên client nguồn — 16/12

Archive mới sau sửa cấu hình relay có manifest `db0fc2480f07968d8632e327469dd13bd1d51f4ccb25615b8813447ae8aaf5c5` và tarball `eb49b0b7dd207f61e7749a42ee1daa94d0a632c6133619faa640eebdde1c4007`; `queue_messages=64`. Lô `qa1216-golem-q64-source` giữ client nguồn 200 ms và oracle cũ: `GOLEM-SYNC` **FAIL** (relay 3.680/0, lệch tới 24.357 pixel, sai thời điểm tới 0,4833), `BOSS-GOLEM` **FAIL** (2.214/0, lệch tới 24.810 pixel, sai thời điểm tới 0,625), `BOSS-GAUGE` và `BOSS-CLOCK` **PASS**. Queue mới loại bỏ reject cấu hình cũ nhưng chưa sửa đồng bộ Golem của client nguồn; giữ blocker P0 và không dùng probe client copy 100 ms thay thế. /home còn khoảng 203 GiB trống.

### Monster roster queue64 — 16/12

Lô Wine `qa1216-monster-q64-roster` trên archive full-game queue64 mới,
client nguồn 200 ms và fixture `qa1216-monster-current` đạt 4/4 ca khởi tạo:
`PEN-ROSTER`, `SEAL-ROSTER`, `TURTLE-ROSTER`, `SNOW-ROSTER` đều **PASS** trên
hai phía. Bằng chứng chỉ xác nhận roster/HUD và relay của ca khởi tạo; chưa
suy ra AI, hit, đợt sau hoặc thắng. Catalog cùng lô: 373 map, 8.165 stock.

### Monster hit queue64 — 16/12

Lô `qa1216-monster-q64-hit` trên cùng archive/client nguồn đạt:
`SNOW-HIT` **PASS** (2 hit lần ba, 205 khớp), `SNOW-COLUMN` **PASS**
(5 hit lần ba, 205 khớp), `TURTLE-HIT` **PASS** (1 loại ở hai luồng),
`PEN-HIT` **PASS** (3 loại ở hai luồng). `SEAL-HIT` **BLOCKED** vì người
chơi chết trước khi có một hit MonSeal01 hợp lệ. Các ca chỉ xác nhận hit/
removal và đồng bộ packet, không suy AI, hình đếm hoặc thắng toàn màn.

### Seal hit follow-up — 17/12

Lượt `qa1217-seal-hit-v13-r3` trên đúng archive candidate/server/player và
fixture đã ghim, sau khi giới hạn còn ba lần thử để tránh roaming path làm chết
người chơi, vẫn **BLOCKED**: không quan sát được hit MonSeal01 hợp lệ trong khi
hai người còn sống. `CATALOG` vẫn **PASS** (373 map geometries, 8.165 stock).
Đây là giới hạn chiến lược di chuyển/fixture, chưa phải bằng chứng luật Seal
sai; giữ raw screenshots/logs và không sửa relay hoặc nâng PASS từ packet đặt
bom đơn lẻ.

### Monster defeat/lifecycle queue64 — 16/12

Lô `qa1216-monster-q64-defeat` đạt **PASS 6/6** cho
`SNOW-DEFEAT`, `PEN-DEFEAT`, `SEAL-DEFEAT`, `TURTLE-DEFEAT`, `GOLEM-DEFEAT`
và `BOSS-DEFEAT`: HELP, bảng thua, settlement và trạng thái hai phía khớp.
`BOSS-EXIT-ROSTER` **BLOCKED** vì ảnh sau chuyển màn không xác định chắc màu
nhân vật; không suy đây là lỗi gameplay. Cùng lô catalog 373 map/8.165 stock.

### Shop cơ bản queue64 — 16/12

Lô `qa1216-shop-q64-basic` đạt `SHOP-OPEN`, `BAG-OPEN`, `RC3-18` (mua
boom, giao dịch và số dư) và `BOOM-EQUIP` **PASS**; catalog 373 map/8.165
stock. `BAG-EMPTY` **BLOCKED** vì fixture không bật Unlock All, nên chưa dùng
làm bằng chứng túi rỗng của người dùng mới.

### BAG-EMPTY Unlock All queue64 — 16/12

Lô `qa1216-shop-q64-empty` dùng fixture Unlock All `clean63.json` và archive
queue64 mới đạt **PASS**: túi người dùng mới rỗng, level tối đa/reference khớp
và về lobby không lỗi. Lượt BLOCKED trước do fixture thường được đóng riêng,
không cộng trùng.

### Decor/profile queue64 tiếp nối — 16/12

Các fixture được tách theo đúng trạng thái dữ liệu, không dùng BAG-EMPTY để
đánh giá đồ đã sở hữu. Trên cùng archive queue64: `BAG-DECOR-SET` **PASS**
(bốn ô SlotDeco cùng tồn tại và tháo độc lập), `PROFILE-DECOR-SWITCH`
**PASS**, `PROFILE-REMOVE` **PASS**, `BAG-BACKDROP` **PASS**. `BAG-BACKDROP-OLD`
vẫn **BLOCKED** vì thiếu bộ decor legacy cố định tương ứng; đây là giới hạn
fixture, không phải lỗi gameplay. Các lượt này xác nhận DB/action/UI anchors,
chưa phải bằng chứng toàn bộ sprite hoặc hiệu ứng nhìn từ máy thứ hai.

Kiểm hồi quy dữ liệu sau lô Shop: `f4a_economy_wire_tests` 5/5 PASS,
`test_rust_service_package.py` 38/38 PASS. Các assertion mới bao phủ alias
boom `153457`, `153552`, đồng thời giữ kiểm Dragoni/Pet và lớp cosmetic.
GE-BUG-010…016 vẫn chỉ được đóng khi có ca runtime đúng danh mục; không suy
PASS từ catalog tĩnh hoặc từ một vài sprite mẫu.

### Map locale candidate `mapfix-r2` — 17/12

Candidate server `qa1217-map-locale-server-mapfix-r2.tar.gz` (SHA-256
`3ae2e3de99af7dce738f30b0ba1039e247230f085b40e09009223228d9ebe752`) đã được
chạy lại cùng `GOLEM-SYNC` và `MAP-LOCALE` trên client KO. Lượt
`qa1217-map-locale-ko-mapfix` đạt `GOLEM-SYNC PASS` (paired Golem motion,
relay, lobby và DB) và `MAP-LOCALE BLOCKED`: không phát hiện hàng VI đã biết,
nhưng chưa có golden KO được duyệt nên không được suy PASS. `CATALOG PASS`
với 373 map và 8.165 dòng stock. Lượt này dùng riêng ảnh màn chọn chế độ KO
đã có trong `qa1217-v13-ko/GOLEM-SYNC/1/008-A-choose.png` để tránh lỗi fixture
`expected choose`; không thay đổi logic gameplay. Các lượt KO FAIL/BLOCKED cũ
vẫn giữ nguyên lịch sử và không cộng trùng.

### Golem 100 ms candidate — 17/12

Candidate client 100 ms đã được kiểm chứng theo từng ngôn ngữ và tích hợp
pipeline đóng gói tại merge `1e30e7a6` (giữ mặc định 200 ms để rollback). Hash
`CA.exe` đã pin: VI `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
EN `33dbcb39dea0c427ff709056d04287e3e75939346a8753f68904a3d20d2a39b1`, KO
`4b8288365e83db982cfde22ca94e6daa85e533581053671c104501eb44814015`. Bộ đóng
gói `tools/test_player_package.py` đạt 24/24.

Runtime trên server queue64/mapfix archive `3ae2e3de99af7dce738f30b0ba1039e247230f085b40e09009223228d9ebe752`:
VI `qa1217-v13-golem` đạt `GOLEM-SYNC`, `BOSS-GOLEM`, `BOSS-GAUGE`,
`BOSS-CLOCK`, `BOMB-COLLIDE`; EN `qa1217-boss-100-en-final` đạt
`BOSS-GOLEM`; KO `qa1217-boss-100-ko-final` đạt `BOSS-GOLEM`, còn
`qa1217-map-locale-ko-mapfix` đạt `GOLEM-SYNC`. Đây là bằng chứng runtime
100 ms cho các ca đã chạy, không phải nghiệm thu toàn bộ mode. Các FAIL/BLOCKED
200 ms lịch sử vẫn giữ nguyên; không dùng candidate 100 ms để thay thế chúng.
Candidate chưa được phát hành. Lô tiếp theo dùng 100 ms làm nền QA, đồng thời
phải chạy lại các nhóm multiplayer/mode chịu ảnh hưởng và giữ đường quay về
200 ms nếu phát hiện sai lệch.

### PvP four-seat regression trên candidate 100 ms — 17/12

Lượt `qa1217-pvp-four-100-en-final2` đã khởi động đủ bốn client EN 100 ms,
vào phòng, chia đội, Ready, bắt đầu Forest07, đặt bom và đi tới bảng kết quả.
Ca bị `BLOCKED` ở bước đọc nhãn thắng/thua (`048-A-result.png` nhận
`['win', None, 'win', None]`): bộ chấm hiện mã hóa mẫu chữ VI, không phải lỗi
đồng bộ trận. Hai lượt trước được giữ riêng: một lượt FAIL do Wine prefix chưa
khởi tạo, một lượt dùng ROI refs cũ và FAIL ở `expected match`. Không tính các
lượt đó là lỗi gameplay hoặc PASS; cần bổ sung golden result EN/KO trước khi
đóng coverage PvP đa ngôn ngữ.

Sau khi thêm mask `LOSE!!` EN vào QA oracle (`bebb013e`, đã merge vào `main`),
chấm lại cùng bằng chứng bằng `run:case` cho `qa1217-pvp-four-100-en-final2`
đạt `PVP-FOUR PASS`: bốn client vào trận, đặt bom, kết quả thắng/thua và
phần thưởng khớp. Đây là PASS của đúng build 100 ms và bộ refs cùng package;
ca KO vẫn `BLOCKED` vì chưa có golden nhãn KO được duyệt.

Lượt bổ sung `qa1217-pvp-four-100-ko-oracle` đã đạt `PVP-FOUR PASS` trên
candidate 100 ms: bốn client KO vào phòng, chia đội, Ready, đặt bom, kết quả
và phần thưởng khớp UI/action window/DB. Vì vậy blocker KO của PvP bốn chỗ đã
được đóng; blocker golden KO còn lại chỉ áp dụng cho `MAP-LOCALE`.

### Recheck Shop candidate 100 ms — 17/12

Lượt `qa1217-shop-100-en-open-recheck` dùng archive `3ae2e3de99af7dce738f30b0ba1039e247230f085b40e09009223228d9ebe752`, client EN 100 ms và oracle ảnh được chụp trong cùng package: `CATALOG PASS` (373 map, 8.165 stock), `SHOP-OPEN PASS`. Lượt `qa1217-shop-100-en-bag2-recheck` tiếp tục với ảnh My Items cùng package và đạt `BAG-OPEN PASS`; đây là bằng chứng UI/action/DB, chưa phải kiểm mua.

Các lượt `qa1217-shop-100-en-recheck-r2` và `qa1217-shop-100-en-purchase*` dừng ở `expected characters`, `expected boom_row` hoặc `expected offer` vì các anchor/tọa độ Shop EN hiện vẫn theo bố cục VI; giữ raw FAIL để sửa runner, không quy thành lỗi gameplay. Lượt VI `qa1217-shop-100-vi-proper` đạt `CATALOG PASS`, `SHOP-OPEN PASS`, `BAG-OPEN PASS`; chuỗi mua/trang bị vẫn chưa có oracle package-matched đủ để chấm. Không cộng các ca này vào PASS Shop hành vi GE-BUG-010…016.

Đã thử điều chỉnh runner theo Shop đa ngôn ngữ nhưng chưa xác minh được ánh xạ tab EN/KO; thay đổi tọa độ được giữ ngoài build QA hiện tại. Runner vẫn dùng kịch bản VI đã được kiểm chứng. Với oracle
ảnh khớp đúng package, lượt `qa1217-shop-100-vi-exact` trên candidate 100 ms đạt
`CATALOG PASS`, `SHOP-OPEN PASS`, `BAG-OPEN PASS`, `RC3-18 PASS` và
`BOOM-EQUIP PASS`: giao dịch trừ đúng Xu, cấp đúng item, gắn/tháo boom và giữ
đúng ví/DB. Đây là bằng chứng hành vi Shop cơ bản trên VI; chưa đóng các ca
sprite/category GE-BUG-010…016 hoặc hành vi đa ngôn ngữ.

### Shop/item static regression trên `main` — 17/12

Lượt `qa1217-shop-static-current` dùng cache Cargo chung trên `/mnt/m2sata` và khóa build: `kr-service` 33 test F4 và `kr-wire` 25 test F4 đều PASS (58/58). Các test bao phủ catalog gate, mua/tặng/idempotency, projection item/pet/deco, LevelChanger category 29, bomb index, packet Shop 506/675 và SSI1 rewrite. Đây là bằng chứng static/wire; chưa thay thế runtime hai client cho sprite, thuê/hết hạn hoặc projection thực tế.

### Shop/item runtime tiếp theo — 17/12

Lượt `qa1217-level-plus-100` trên candidate server `3ae2e3de…` đạt `CATALOG PASS` nhưng `GE-BUG-015 BLOCKED`: fixture hiện có medal/LevelChanger nhưng không có trạng thái kiểm soát đúng cấp 16/31 và thời hạn +15 cần cho phép so sánh hai client. Không suy PASS hoặc FAIL từ ca FAIL lịch sử `qa1217-level-plus`; raw lịch sử được giữ nguyên. Static regression 58/58 vẫn PASS. Lượt `qa1217-gear-peer-100` cũng đạt `CATALOG PASS` nhưng `GE-BUG-016 BLOCKED` vì đây là ca hai client cần thao tác trực tiếp với IDDeco/Nền-Cờ-Sàn; runner không tự suy kết quả từ catalog. Bước kế tiếp là nạp đúng fixture private đã dùng ở CP414/GE-BUG-015 hoặc chuyển sang ca runtime Shop độc lập có dữ liệu sở hữu sẵn.

Lượt `qa1217-level-plus-controlled-run` thử tái tạo fixture CP414 bằng bản sao `exact414.db` và điều chỉnh cấp 16/31; bản copy cũ khiến S1 thoát trước ready trên candidate (`FAIL`, không có phiên gameplay). Lượt r2 giữ raw evidence, không nâng thành lỗi gameplay. Cần DB fixture được migrate bằng cùng schema/package trước khi chạy lại.

Lượt `qa1218-shop-fixed-regression-r3` dùng candidate server package sau bản sửa Captain (`85bf4f4a…`), fixture VI đã ghim refs tuyệt đối cùng package và DB `r34`: `CATALOG PASS` (373 map, 8.165 stock), `RC3-18 PASS` (mở Shop, mua đúng một lần, trừ đúng Xu, cấp item và kiểm UI/DB). Lượt `qa1218-shop-fixed-regression-r2` giữ nguyên `BLOCKED` vì runner còn đọc refs tương đối của run cũ; r3 chỉ sửa fixture, không thay thế lịch sử. Đây là bằng chứng hành vi mua Shop cơ bản trên VI; các ca sprite/category, thuê/hết hạn, tặng quà và peer projection vẫn chưa đóng.

Lượt `qa1217-gear-rent-100` dùng fixture thuê `rent574` đạt `CATALOG PASS` nhưng `GEAR-RENT BLOCKED`: ca hiện chỉ là manual B trong registry, chưa có recipe tự động để đợi hết hạn rồi kiểm lại túi/trang cá nhân/góc nhìn peer. Không suy từ thời gian fixture thành PASS.

### Shop smoke trên candidate 100 ms EN — 17/12

Lô `qa1217-shop-100-en` dùng cùng archive mapfix và client EN 100 ms đã mở
được Shop thật (`SHOP-OPEN/1/007-A-shop.png`) và hiển thị số dư, khu chọn nhân
vật, lưới sản phẩm. Bộ chấm cũ dựa trên ảnh VI/độ phân giải khác nên
`SHOP-OPEN` và `BAG-OPEN` dừng ở anchor `characters/profile`; đây là giới hạn
fixture cần thay refs theo package, không kết luận client hỏng. `BOOM-EQUIP`
được `BLOCKED` đúng vì lô không chạy dependency mua `RC3-18`. Ca Shop 200 ms
đã PASS trước đó vẫn giữ riêng; chưa nâng coverage Shop 100 ms cho đến khi có
refs EN/KO cùng package và chuỗi mua–đeo hoàn chỉnh.

### Multiplayer/PvE candidate 100 ms — 17/12

Đã chạy lại các ca P0 trên candidate server
`3ae2e3de99af7dce738f30b0ba1039e247230f085b40e09009223228d9ebe752` và player archive
`95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3` (VI, relay queue 64):

- `qa1217-monster-100-outcomes`: `CATALOG PASS`, `GOLEM-WIN PASS`, `BOSS-WIN PASS`.
  Cả hai ca kiểm đủ UI anchors, action window và DB settlement/lobby return; đây là
  bằng chứng candidate 100 ms, không thay thế các FAIL/BLOCKED 200 ms lịch sử.
- `qa1217-ai-100-v2`: `CATALOG PASS`, `AI-DUO PASS` với fixture/oracle `ai501`;
  hai người đấu bot, kết quả và settlement khớp. Lượt `qa1217-ai-100` trước đó
  bị `BLOCKED` vì refs thiếu `ai_ready`, được giữ riêng và không tính lỗi runtime.
- `qa1217-mp-100-followup-r2`: `GOLEM-WIN FAIL` ở `expected room` trước khi vào
  trận; bằng chứng cho thấy runner dừng tại bước chọn phòng, không có trận để
  kết luận gameplay. `BOSS-WIN`, `PVE-BOSS`, `PVE-MOBS` bị kéo theo `BLOCKED`.
  Lượt `qa1217-mp-100-followup` ban đầu bị `BLOCKED` do gọi thiếu `unshare -Urn`.

Coverage candidate hiện đã có trận thắng Monster/Boss và AI Battle hai người trên
VI. Còn phải kiểm các ca mất kết nối, chuyển chủ, thua/hòa, các map Monster khác,
`GE-BUG-007/008/009` sâu hơn và hai phía EN/KO trước khi đóng P0 multiplayer.

### PvP host-drop candidate 100 ms — 17/12

`qa1217-pvp-drop-100` trên cùng candidate server/player, fixture `four606` và VI refs:
`CATALOG PASS`, `PVP-FOUR-DROP PASS`. Ca đã kiểm 2v2 rớt chủ trong trận, khách
hoàn tất ván một lần, chủ đăng nhập lại vào cùng phòng mà không nhận Ready/phần
thưởng trùng; UI anchors, action window và DB đều khớp. Đây là coverage lifecycle
candidate mới, không cộng thay cho các lượt host-drop lịch sử ở build khác.

### Monster defeat candidate 100 ms — 17/12

`qa1217-golem-defeat-100` dùng cùng candidate và fixture Monster đạt `CATALOG PASS`,
`GOLEM-DEFEAT PASS`: hai phía tự đặt bom và thua, HELP marker/bảng thua khớp,
settlement không trùng. Ca này bổ sung nhánh thua cho Monster sau `GOLEM-WIN`;
chưa suy ra các map quái khác hoặc chuỗi chuyển màn Boss.

### Monster map defeat candidate 100 ms — 17/12

`qa1217-monster-defeat-others-100` trên candidate server 100 ms, fixture Monster VI:
`CATALOG PASS`, `SEAL-DEFEAT PASS`, `TURTLE-DEFEAT PASS`, `SNOW-DEFEAT PASS`.
Mỗi ca kiểm hai phía tự đặt bom và thua trên map tương ứng, HELP marker/bảng thua,
DB settlement và không trả thưởng trùng. Coverage thua Monster hiện có Golem,
Seal, Turtle và Snow; vẫn cần kiểm Pen thắng/thua trên candidate và các ca AI,
chuyển màn, mất kết nối trước khi đóng nhóm P0.

`qa1217-pen-defeat-100` cũng đạt `CATALOG PASS`, `PEN-DEFEAT PASS` trên candidate
100 ms. Bốn map Monster chính hiện đã có ca thua hai phía PASS trên cùng build;
đây chỉ là lifecycle/settlement, chưa đóng các ca hit, AI hoặc chuyển màn.

### Monster host quit candidate 100 ms — 17/12

`qa1217-golem-host-quit-100` đạt `CATALOG PASS`, `GOLEM-HOST-QUIT PASS`: sau khi
chủ rời trận, khách tiếp tục đúng lifecycle, kết quả/DB không ghi PvP victory và
không tạo settlement trùng. Đây là bằng chứng candidate cho nhánh host quit;
chưa đóng các biến thể guest quit, Boss-stage quit hoặc reconnect Internet.

### Monster guest quit candidate 100 ms — 17/12

`qa1217-golem-guest-quit-100` đạt `CATALOG PASS`, `GOLEM-GUEST-QUIT PASS`: khách
rời trận đúng lifecycle, chủ còn lại tiếp tục và kết quả/DB không ghi thắng PvP
hay thưởng trùng. Cặp host/guest quit của MonGolem01 hiện đều PASS trên candidate;
Boss-stage quit và reconnect vẫn còn mở.

### Boss-stage quit candidate 100 ms — 17/12

`qa1217-boss-host-quit-100` và `qa1217-boss-guest-quit-100` đều đạt
`CATALOG PASS` và ca tương ứng `BOSS-HOST-QUIT PASS` / `BOSS-GUEST-QUIT PASS`.
Mỗi ca kiểm rời trận sau khi vào chuỗi Boss, phần còn lại giữ đúng lifecycle,
UI/action window và DB không tạo thắng hoặc thưởng trùng. Các biến thể Boss
thua sau rời, timeout và reconnect vẫn chưa đóng.

### PvP draw candidate 100 ms — 17/12

`qa1217-pvp-draw-100` đạt `CATALOG PASS`, `PVP-DRAW PASS`: hai đội cùng bị loại,
client hiển thị hòa, mỗi người nhận settlement đúng một lần và không có nhãn thắng
sai. Đây là coverage nhánh hòa candidate; các map PvP khác và timeout dài vẫn mở.

### PvP repeated rewards candidate 100 ms — 17/12

`qa1217-pvp-rewards-100` đạt `CATALOG PASS`, `PVP-REWARDS PASS`: hai trận liên tiếp
trên cùng phiên được hoàn tất, mỗi trận ghi đúng receipt/settlement và số dư/DB
khớp sau vòng thứ hai. Không thay thế các ca đổi map hoặc multiplayer đa ngôn ngữ.

### Boss timeout candidate 100 ms — 17/12

Lượt `qa1217-boss-timeout-100` đầu tiên giữ `FAIL` do client B không khởi động
(`B-startup-failed.log`), chưa vào gameplay. Lượt kiểm soát mới
`qa1217-boss-timeout-100-r2` đạt `CATALOG PASS`, `BOSS-TIMEOUT PASS`: hai HUD hết
giờ, bảng thua và settlement/DB khớp, không thưởng trùng. Raw FAIL harness vẫn
giữ nguyên và không cộng vào lỗi gameplay.

### PvP timeout Forest12 candidate 100 ms — 17/12

`qa1217-pvp-time-forest12-100` đạt `CATALOG PASS`, `PVP-TIME-FOREST12 PASS`:
trận 2v2 trên Forest12 hết giờ, cả hai client cùng hiển thị hòa/thua theo oracle,
return-room và settlement/DB khớp. Coverage timeout hiện có Boss và PvP Forest12;
Forest07/Forest14 và reconnect Internet vẫn còn mở.

### Room host-drop candidate 100 ms — 17/12

`qa1217-room-host-drop-100` đạt `CATALOG PASS`, `ROOM-HOST-DROP PASS`: chủ bị
ngắt kết nối, khách giữ đúng phòng/trạng thái, chủ đăng nhập lại cùng S1 mà không
nhận Ready hoặc phần thưởng trùng; UI/action window/DB khớp. Đây là lifecycle
ngoài trận bổ sung cho `PVP-FOUR-DROP`; reconnect Internet thật vẫn chưa nghiệm thu.

### Room host migration candidate 100 ms — 17/12

`qa1217-room-host-migration-100` đạt `CATALOG PASS`, `ROOM-HOST PASS`: chuyển chủ
phòng trước trận và khách vào lại không giữ Ready cũ hoặc trạng thái phòng lỗi;
UI/action window/DB khớp. Đây là coverage lobby lifecycle bổ sung cho host-drop,
không thay thế kiểm reconnect Internet thật.

### PvP quit/forfeit candidate 100 ms — 17/12

`qa1217-pvp-quit-100` đạt `CATALOG PASS`, `PVP-QUIT PASS`: người chơi thoát giữa
trận, forfeit/return-room và phần thưởng được ghi đúng một lần; người còn lại
không nhận kết quả kép. Đây là coverage khác với rớt kết nối host; reconnect
Internet thật và các tổ hợp đội khác vẫn mở.

### PvP contact credit candidate 100 ms — 17/12

`qa1217-pvp-contact-100` đạt `CATALOG PASS`, `PVP-CONTACT PASS`: va chạm ghi đúng
người hạ đối thủ, trận không kết thúc sớm trước khi người còn lại bị loại,
và UI/action window/DB settlement khớp. Ca rescue và các đội/mode khác vẫn mở.

### PvP rescue candidate 100 ms — 17/12

`qa1217-pvp-rescue-100` đạt `CATALOG PASS`, `PVP-RESCUE PASS`: cứu đồng đội xóa
đúng trạng thái bẫy, không ghi kill sai; đội tiếp tục đến kết quả và UI/action
window/DB settlement khớp. Coverage PvP contact/rescue hiện có trên candidate;
đổi đội, captain và các map khác vẫn mở.

### Captain reteam candidate 100 ms — 17/12

`qa1217-captain-reteam-100` đạt `CATALOG PASS`, `CAPTAIN-RETEAM PASS`: chủ đổi
màu/đội trưởng trong phòng Săn thủ lĩnh, Ready cũ được reset đúng và sau đó
phòng bắt đầu với đội hình mới; UI/action window/DB khớp. Các ca captain thắng,
đổi map và mất đội trưởng trong trận vẫn cần mở rộng.

### Captain rescue candidate 100 ms — 17/12

`qa1217-captain-rescue-100` đạt `CATALOG PASS`, `CAPTAIN-RESCUE PASS`: cứu đội
trưởng không ghi kill sớm, điều kiện thắng của Săn thủ lĩnh được giữ đến khi
đội trưởng đối phương bị hạ; UI/action window/DB settlement khớp. Captain đổi
map, timeout và mất đội trưởng giữa trận vẫn còn mở.

### Captain four-colour candidate 100 ms — 17/12

`qa1217-captain-colors-100` đạt `CATALOG PASS`, `CAPTAIN-COLORS PASS`: bốn đội
trưởng được loại theo đúng thứ tự, đội xanh chỉ thắng sau khi các đội còn lại
bị hạ; UI/action window/DB settlement khớp. Captain-SIX và các map ngoài Forest07
vẫn chưa đóng trên candidate.

### Captain six-seat candidate 100 ms — 17/12

`qa1217-captain-six-100` đạt `CATALOG PASS` nhưng `CAPTAIN-SIX BLOCKED`: runner
quan sát được hành động đội đỏ sau khi đội trưởng bị loại, song chưa có golden
KR được duyệt cho luật tiếp tục/dừng của đội đó. Không nâng PASS hay FAIL từ
quan sát này; raw ảnh/log được giữ để đối chiếu nguồn luật trước khi chạy lại.

### Captain six contact enforcement — 17/12

Đối chiếu luật KR từ Namu Wiki mục 2.4.3 (bản cào nội bộ, SHA-256
`af5415521969363e6ec4f1fe602f5c2c8e71c33de3da6dafce890bd870b7d8c3`) và câu
nhắc client VI/KO đã ghim: đội mất đội trưởng bị loại ngay. Bản sửa candidate
`qa1217-captain-fixed-package` (server manifest
`85bf4f4a1303755ba2592267d03fc4c2177e12c327c554c9494740d29a67f4a9`) chặn
mọi placement tiếp theo của thành viên đội đó bằng `160 cancel`, không phát
`159` tới các máy.

Lượt Wine `qa1217-captain-fixed-contact-r6` đã chạy trọn trận sáu máy: hai lần
loại đội trưởng, sáu bảng kết quả, một settlement và `red-action.json` ghi
`118 → 160` (không có `159`). Raw report vẫn ghi `BLOCKED` vì dùng oracle cũ;
chấm lại cùng raw events bằng oracle mới đạt **PASS** và kiểm offline payment/
stream đạt. Các lượt r4/r7 `no game window` được giữ riêng như lỗi harness,
không dùng làm bằng chứng gameplay. `CAPTAIN-SIX` tổng quát vẫn mở cho ca
regression riêng.

### PvP Forest14 candidate 100 ms — 17/12

`qa1217-pvp-forest14-100` đạt `CATALOG PASS`, `PVP-FOREST14 PASS`: bốn client
chọn đúng Forest14, vào trận, hoàn tất loại đội và settlement; UI map preview,
action window và DB khớp. Đây là map PvP mới ngoài Forest07/12; Captain Forest14,
timeout và EN/KO vẫn cần kiểm.

### Captain Forest14 candidate 100 ms — 17/12

`qa1217-captain-forest14-100` đạt `CATALOG PASS`, `CAPTAIN-FOREST14 PASS`: chế độ
Săn thủ lĩnh chọn đúng Forest14, xử lý loại đội và settlement khớp UI/action
window/DB. Đây là bằng chứng map-specific độc lập với PvP thường; Captain timeout,
Forest02 và EN/KO vẫn mở.

### PvP Forest02 candidate 100 ms — 17/12

`qa1217-pvp-forest02-100` đạt `CATALOG PASS`, `PVP-FOREST02 PASS`: bốn client
chọn đúng Forest02, hoàn tất trận và settlement; map preview, action window và
DB khớp. Đây là coverage map-specific ngoài Forest07/12/14; Captain Forest02,
timeout và EN/KO vẫn mở.

### Captain Forest02 candidate 100 ms — 17/12

`qa1217-captain-forest02-100` đạt `CATALOG PASS`, `CAPTAIN-FOREST02 PASS`: Săn
thủ lĩnh chọn đúng Forest02, xử lý đội trưởng/loại đội và settlement khớp
UI/action window/DB. Coverage map-specific hiện có Forest02 và Forest14; timeout,
Captain-SIX và EN/KO vẫn mở.

### Captain stalemate candidate 100 ms — 17/12

`qa1217-captain-stalemate-100` đạt `CATALOG PASS`, `CAPTAIN-STALEMATE PASS`:
Săn thủ lĩnh Forest07 hết 120 giây, hai phía cùng hiển thị hòa, bốn nhãn HÒA,
return-room và mỗi người nhận đúng một settlement. Đây là timeout Captain đầu
tiên trên candidate; Forest12/14 và EN/KO vẫn mở.

### Captain timeout Forest12 candidate 100 ms — 17/12

`qa1217-captain-time-forest12-100` đạt `CATALOG PASS`, `CAPTAIN-TIME-FOREST12 PASS`:
Săn thủ lĩnh Forest12 hết giờ, hai phía cùng nhận kết quả hòa/settlement đúng
một lần; UI/action window/DB khớp. Timeout Captain hiện đã có Forest07 và 12;
Forest14 và EN/KO vẫn mở.

### Captain Forest12 outcome candidate 100 ms — 17/12

`qa1217-captain-forest12-100` đạt `CATALOG PASS`, `CAPTAIN-FOREST12 PASS`: thành
viên thường bị loại không kết thúc round, nhưng mất captain mới kết thúc; cả bốn
client/settlement UI/action window/DB khớp. Captain mode hiện có kết quả thật ở
Forest02, Forest07, Forest12 và Forest14; EN/KO và Captain-SIX vẫn mở.

### Captain duo candidate 100 ms — 17/12

`qa1217-captain-duo-100` đạt `CATALOG PASS`, `CAPTAIN-DUO PASS`: loại thành viên
thường không kết thúc trận 2v2, mất captain mới chốt kết quả; bốn ghế, UI/action
window và DB settlement khớp. Đây là hồi quy độc lập cho luật Captain; các ca
transfer/drop và EN/KO vẫn mở.

### Captain transfer candidate 100 ms — 17/12

`qa1217-captain-transfer-100` đạt `CATALOG PASS`, `CAPTAIN-TRANSFER PASS`: sau
khi hạ captain đối phương, credit chuyển đúng thành viên thắng; rematch reset
counter/Ready đúng và kết quả/DB không lệch. Đây là P0 transfer hồi quy trên
candidate; transfer-drop, Captain-Forest14 và EN/KO vẫn mở.

### Captain transfer-drop candidate 100 ms — 17/12

`qa1217-captain-transfer-drop-100` đạt `CATALOG PASS`, `CAPTAIN-TRANSFER-DROP PASS`:
sau khi hạ captain và rớt kết nối host, rematch không kết thúc sai khi đồng đội
còn sống; khách hoàn tất vòng, rejoin và settlement/UI/action window/DB khớp.
Đây là hồi quy P0 transfer + disconnect; Captain host-drop riêng và EN/KO vẫn mở.

### Captain four-seat drop candidate 100 ms — 17/12

`qa1217-captain-four-drop-100` đạt `CATALOG PASS`, `CAPTAIN-FOUR-DROP PASS`:
captain disconnect kết thúc round đúng luật, ba ghế còn lại nhận kết quả/settlement
một lần và rejoin cùng phòng; UI/action window/DB khớp. P0 captain disconnect
coverage đã có transfer-drop và four-drop; EN/KO vẫn mở.

### Captain host-drop candidate 100 ms — 17/12

`qa1217-captain-host-drop-100` đạt `CATALOG PASS`, `CAPTAIN-HOST-DROP PASS`:
Captain 1v1 mất host, khách thắng đúng một lần, host đăng nhập lại cùng phòng
không nhận Ready hoặc reward; UI/action window/DB khớp. Captain disconnect coverage
candidate hiện có 1v1, 2v2 và transfer-drop; EN/KO vẫn mở.

### Shop Bomb295/310 và EN PvP candidate 100 ms — 17/12

`qa1217-bomb-art-100` với fixture `bomb562` đạt `CATALOG PASS`, `GE-BUG-012 PASS`:
hai boom Bomb295/Bomb310 có icon, equip, đặt trong MonGolem01, tháo ra và kiểm
balance/DB đúng. Đây là bằng chứng runtime đóng ca `GE-BUG-012` cho candidate
VI, không suy ra toàn bộ Shop.

Hai lượt EN `qa1217-pvp-forest02-100-en` và `qa1217-pvp-forest02-100-en-r2` giữ
`BLOCKED`/`FAIL` do bộ refs thiếu `normal_hud` hoặc anchor `choose` không khớp.
Không quy lỗi gameplay và chưa nâng coverage EN Forest02 cho đến khi có bộ ảnh
tham chiếu thống nhất cùng package.

### Tiếp nhận nhóm Shop/item sau candidate 100 ms — 17/12

Bộ ánh xạ F4 hiện tại đã có regression tĩnh cho các họ đang mở: `GE-BUG-010`
(áo/nón theo tab), `GE-BUG-011` (Dragoni `150151 → pet_type=4`),
`GE-BUG-012` (Bomb295/310), `GE-BUG-013` (CharDeco theo icon/tab) và
`GE-BUG-014` (character/SlotDeco). Lệnh `cargo test --locked -p kr-wire --lib
f4_shop_mypage` đạt **17/17**, còn nhóm gate Shop của `kr-service` đạt **7/7**;
đây chỉ là bằng chứng static/wire, không đóng kiểm ảnh hoặc hành vi runtime.

Lượt `qa1217-shop-static-current2` chạy lại qua `tools/run_qa.py T1` trên
candidate server `3ae2e3de…`: `CATALOG PASS` (373 map, 8.165 stock), `RUST
PASS` (46 test). `L10N` giữ `FAIL` hạ tầng vì thiếu nguồn host-local
`/home/admin/boom/work/l10n-polish-95/l10n/catalog.csv`; không quy thành lỗi
gameplay và không thay thế các ca runtime. Không có fixture package-matched
để mở lại `GE-BUG-010/011/013/014`; các ca này vẫn `BLOCKED` theo raw run cũ.
`GE-BUG-012` vẫn là runtime PASS riêng của `qa1217-bomb-art-100` (VI, candidate
100 ms). `GE-BUG-015/016` và `GEAR-RENT` tiếp tục BLOCKED vì thiếu fixture cấp,
thuê/hết hạn và hai client; không suy PASS từ static mapping.

Lượt `qa1217-pet-swap-100-r3` chạy đúng trong `unshare -Urn` trên cùng candidate
server/player, dùng fixture `swap573` và refs đã ghim: `CATALOG PASS`,
`PET-SWAP PASS` (đổi Bunny → Dragoni → Bé Bông, thao tác Pet 583, UI/action
window và DB khớp). Đây xác nhận hành vi Pet/Dragoni đã sở hữu trên candidate;
chưa xác nhận giao dịch mua riêng SKU `4100192`, nên `GE-BUG-011` vẫn mở cho
ca Shop purchase và không được nâng từ PASS này.

Hai ca đồ trang trí dùng fixture `siblings248` và `switch281`, thay client bằng
candidate 100 ms và chạy trong `unshare -Urn`: `qa1217-decor-set-100-r2`
`BAG-DECOR-SET PASS` (bốn SlotDeco 220/223/225/226 gắn, tháo độc lập, UI/action
window/DB khớp) và `qa1217-decor-switch-100` `PROFILE-DECOR-SWITCH PASS`
(đổi nhân vật, giữ các ô, tháo–gắn lại và về sảnh đúng). Đây là kiểm hành vi
đồ đã sở hữu; chưa xác minh sprite Shop `cat=10`, giá/mua hoặc projection sang
peer, nên `GE-BUG-014` và `GE-BUG-016` vẫn còn phần runtime tương ứng mở.

**Bảng candidate 100 ms (không cộng chéo vào baseline RC2/RC3/RC4):** trên server
archive `3ae2e3de…`, đã quan sát 61 ID ca khác nhau; giữ nguyên bằng chứng theo
ngôn ngữ/fixture có 48 PASS, 5 FAIL và 8 BLOCKED. Phân theo mức:

| Mức | ID đã chạy | PASS | FAIL | BLOCKED |
|---|---:|---:|---:|---:|
| P0 | 37 | 31 | 2 | 4 |
| P1 | 17 | 11 | 2 | 4 |
| P2 | 0 | 0 | 0 | 0 |

Các FAIL/BLOCKED gồm lỗi anchor/ref EN, thiếu fixture và ca chưa đủ golden;
không diễn giải thành lỗi gameplay nếu chưa vào trận. Coverage runtime candidate
hiện có PvP/Monster/Boss/AI/Captain, Pet và SlotDeco; Shop sprite theo danh mục,
thuê/hết hạn, ID/Cờ/Nền/Sàn phía peer và Windows 10 VM vẫn chưa đủ bằng chứng
Open Beta.

Lượt `qa1217-level-expired-100-r2` đã thử lại `LEVEL-EXPIRED` trên đúng archive
candidate và fixture kiểm soát: `CATALOG PASS`, nhưng client S1 thoát trước Ready
(`FAIL`, không có phiên gameplay). Đây là lỗi hoặc không tương thích fixture khởi
động, không phải bằng chứng luật hết hạn sai; giữ raw FAIL và chưa đóng
`GE-BUG-015`.

T1 bổ sung test `localized_stock_preserves_kr_cosmetic_layers_across_aliases`
trên candidate hiện tại đạt **PASS**. Test xác nhận các ánh xạ tĩnh Pet Dragoni,
Bomb295/310, áo, cánh, MotionBlur và LevelIcon category 29; đây là bằng chứng
catalog/projection, không thay thế kiểm hai client cho hiệu ứng hết hạn hoặc
nhìn từ peer.

Lượt `qa1217-l10n-recheck-r2` chạy lại sau khi nguồn host-local xuất hiện đạt
`CATALOG PASS` và `L10N PASS` (UI limits, không có runtime claim). Vì vậy FAIL
L10N hạ tầng của `qa1217-shop-static-current2` chỉ là trạng thái lịch sử, không
còn là blocker hiện tại.


### CharDeco removal triage — candidate 100 ms · 19/12/2026

Lượt `qa1225-chardeco-cycle-r1` giữ nguyên raw **FAIL** tại
`local/runs/qa1225-chardeco-cycle-r1/GE-BUG-013/1/`. Ảnh và event cho thấy
runner bấm tọa độ `(691,236)` vào ô `Đặc hiệu` khi đang tháo MotionBlur; không
có `C→S 512` removal cho `sys_item_id=10007`. Không dùng FAIL này làm bằng
chứng server lỗi và không xóa raw evidence.

Đối chứng bounded `qa1225-chardeco-cycle-r2c` sửa tọa độ MotionBlur về giữa ô
`Vụt vút` `(548,320)`: server nhận `512` với `sys_item_id=10007`,
`equip_flag=0`, DB trở về trạng thái ban đầu. MotionBlur đã qua gắn/tháo ở
runtime; ca dừng sau đó vì fixture gán `kr-item-1600310` là kính, trong khi
catalog KR parse được `sys_item_id=150383`, `field_68=4` (layer Cánh).

Đã đọc trực tiếp SSI1 KR bằng parser `parse_fxstock_sysitems_with_tabs`:
`10007` là MotionBlur (`field_68=8`), còn item kính có `field_68=0` là key
`35075` (`Item/CharDeco_A0126`). Các lượt `r2c`, `r3`, `r4`, `r5` được giữ
nguyên trong `local/runs/`; các lần thử thay fixture không được nâng thành
PASS vì thứ tự tile/fixture chưa ổn định và chưa có golden ảnh peer độc lập.

**Kết luận hiện tại:** chưa có bằng chứng server map sai thao tác tháo
CharDeco. `GE-BUG-013` vẫn mở ở trạng thái **BLOCKED/fixture-oracle** cho ca
đầy đủ cánh → MotionBlur → kính; raw FAIL `r1` được giữ lịch sử và không cộng
trùng vào aggregate PASS. Bước tiếp theo là tạo fixture package-matched có item
kính `35075`, khóa thứ tự tile bằng ảnh/packet, rồi chạy lại một ca hai phía;
chỉ sửa `ingame_tls.rs` nếu packet tháo hợp lệ vẫn không xóa đúng slot.


### Shop Dragoni purchase follow-up — candidate 100 ms · 19/12/2026

`qa1225-gebug011-current-r1` đã chạy trên candidate server `b58e86f8…`, client
VI `a94eb884…` và fixture `visual65.sqlite3`. CATALOG bị BLOCKED vì thiếu
oracle KR trong gói, nhưng runtime đã mở Shop và tìm đúng dòng Dragoni. Client
hiển thị Dragoni ở Featured/Draw không có giá/offer và không mở purchase dialog,
nên `GE-BUG-011` giữ **BLOCKED** với lý do cụ thể này; không suy thành lỗi mua,
không tự gán giá, không cộng PASS từ ca PET-SWAP đã có. Raw evidence:
`local/runs/qa1225-gebug011-current-r1/GE-BUG-011/1/`.


`qa1225-rent-current-r1` cũng đã chạy bounded trên cùng candidate với fixture
`rent56.sqlite3`; runner dừng có chủ ý ở **BLOCKED/manual B** vì chưa có thao tác
hết hạn trong phiên, refresh túi/hồ sơ và kiểm peer. Đây là thiếu recipe/fixture
timing, không phải PASS hay FAIL về hạn thuê. Evidence/plan giữ tại
`local/runs/qa1225-rent-current-r1/`; không lặp lại cho tới khi có fixture hết
hạn và oracle ảnh tương ứng.

### CharDeco commit-boundary follow-up — candidate 100 ms · 19/12/2026

Lượt chẩn đoán `qa1225-chardeco-cycle-r10` giữ nguyên raw **FAIL** tại
`local/runs/qa1225-chardeco-cycle-r10/`: runner tạm dùng một click cho CharDeco,
nhưng click đầu chỉ đổi preview và không phát `C→S 512/770`; kính không thể
được dùng để kết luận lỗi persistence. Runner đã được khôi phục sau lượt này.

Lượt `qa1225-chardeco-cycle-r12` (sau commit runner `56fd4e1f`) dùng đúng
double-click và polling, nhưng tham số `--kr` trỏ nhầm vào archive Linux nên
`CATALOG` bị BLOCKED do lỗi tham số; raw run được giữ nguyên.

Lượt authoritative `qa1225-chardeco-cycle-r13` dùng `/home/admin/boom/clients/kr-00967`
và đạt `CATALOG PASS` (373 map, 8.165 stock). Cả ba lớp CharDeco (kính
`sys_item_id=35075`, cánh `702`, MotionBlur `10007`) đều phát equip/remove
`native_tls_f4_equip_770_persisted`, gắn đúng slot `0/4/8`, ảnh local/peer và DB
trở về trạng thái ban đầu. Vì chưa có crop KR độc lập cho ba lớp, verdict đúng là
`GE-BUG-013 BLOCKED` vì thiếu visual golden, không phải lỗi server. Evidence mới
ở `local/runs/qa1225-chardeco-cycle-r13/GE-BUG-013/1/`; r11/r12 là lượt kiểm
chứng trước hoặc lỗi tham số và raw r1–r12 vẫn giữ nguyên, không cộng trùng.

Runner giữ polling commit-boundary trong `tools/qa/wine.py` để tránh false FAIL
khi packet đã được server ghi nhưng snapshot tức thời đến sớm; đây là thay đổi
harness, không thay đổi gameplay/protocol. Cần dùng crop KR đã ghim để đóng phần
visual, sau đó chạy lại đúng ca này trên build mới nếu có thay đổi ảnh hưởng Shop
hoặc MyPage.

### T1 baseline sau CharDeco runner · candidate 100 ms · 19/12/2026

`qa1225-t1-post-chardeco` dùng server archive `b58e86f8…` và KR oracle thật
`/home/admin/boom/clients/kr-00967`: `CATALOG PASS` (373 map, 8.165 stock),
`L10N PASS` và `RUST PASS` (46 test). Đây là baseline static/wire mới trên HEAD
`f034b6ca`; không thay thế các verdict runtime và không cộng chéo baseline RC2/
RC3/RC4.

### F6-12 CCFesta và Shop follow-up sau merge `e940e213` — 20/12/2026

F6-12 CCFesta đã được merge vào `main` qua `fb948cf7` (HEAD hiện tại
`14a60ae7`, đã bao gồm `e940e213` và checkpoint `CP484`). Theo
bằng chứng runtime `local/f6-festa-vote-step2f/`, ca được đóng `PASS WINE thật
(offline adapter)`: C→S `268/sub 16`, S→C `666/sub 37`, SQLite ghi
`f6_ccfesta_votes(map_id=900001)`, vé `kr-item-991020` giảm `2→1`, relogin giữ
vote. Binary patch chỉ nằm trên bản sao CA.exe QA; chưa xác nhận client KR nguyên
bản không patch, nhưng đây không còn là blocker F6-12 trong phạm vi offline QA.

Trên bundle F6 hiện tại (client SHA-256
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, server SHA-256
`6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`), fixture
`qa1220-gear-cycle-f6.sqlite` đã chạy `SHOP-OPEN` bằng Wine thật trong
`unshare -Urn`: **PASS** UI anchors, action window và DB. Report SHA-256
`ab7298c7555308be1d3030c720285411644065389bfdbcccfad9d55b8278cd87` tại
`local/runs/qa1220-shop-en-runtime-r4-open/qa_report.json`.

Các fixture Shop cũ `qa1220-shop-full-f6-short-r2.sqlite` và bản sao chứa hàng
short đều có `player_cash=9899`, khiến account worker dừng `Backend(Schema)`;
đây là lỗi fixture, không phải lỗi server. Fixture mới giữ dữ liệu inventory cần
kiểm và số dư hợp lệ đã được tạo trong `local/runs/qa-fixtures/`.

`RC3-18` trên cùng bundle/fixture giữ **FAIL harness-oracle** tại
`local/runs/qa1220-shop-en-runtime-r5-purchase/`: client vào Featured thay vì
vùng `boom_row`, nên runner không thể chứng minh giao dịch đúng và dừng với
`expected boom_row`. Report SHA-256
`ca43ea6eaa175f9ca184a3ba299ac2df847ac660a2c2ce44ada7d5d55ceb2c5d`.
Không quy kết FAIL này thành lỗi Shop/server; cần fixture/anchor package-matched
cho SKU `kr-item-1602075` trước khi chạy lại purchase.

Phân loại hiện tại: F6-12 **PASS** (offline adapter); `SHOP-OPEN` **PASS**;
`RC3-18` **NOT CLOSED / FAIL harness-oracle**. Không thay thế hoặc xóa các FAIL /
BLOCKED lịch sử. Bước tiếp theo là tiếp tục gameplay multiplayer ưu tiên trên
build F6, sau đó tạo anchor/fixture Shop package-matched rồi kiểm purchase,
equip, use-in-match và relogin.

Regression sau khi nhận bundle F6 mới nhất: `cargo test -p kr-service
f6_12_ccfesta -- --nocapture` đạt **1/1 PASS** trên HEAD `14a60ae7`. Đây là
bằng chứng server/Rust; chưa thay thế giới hạn client KR nguyên bản không patch.

### Ranked F6 bounded follow-up sau merge — 20/12/2026

`qa1220-ranked-f6-r11-controlled-relogin` chạy trên cùng candidate F6 100 ms,
fixture `qa1220-rank-f6-lv55-ledger.sqlite`, VI, trong `unshare -Urn`. Một
phiên ranked thật vào trận, đặt bom theo chuỗi có giới hạn và nhận `S→C 175`
ở cả hai stream; sau đóng kết quả nhận `S→C 180` và relogin cùng DB thành công.
SQLite giữ lịch sử `cajjang_672`, người chơi `pipizich` còn rating `983`,
thắng `1`, thua `1`; đây là **PASS candidate cho ranked settlement/relogin**,
không cộng chéo baseline RC2/RC3/RC4. Evidence:
`local/runs/qa1220-ranked-f6-r11-controlled-relogin/runtime/` (hash
`result.json` `93ba2899…`, `relogin.json` `70b70571…`).

Trong cùng phiên, overlay LuckyCard hiển thị nhưng event `S→C 584` và
`C→S 216` không xuất hiện; vì vậy LuckyCard claim vẫn **BLOCKED điều tra UI /
offer**, không nâng PASS từ `175/180`. Tournament vẫn chưa đủ SF → Final →
champion reward.

### Item runtime policy and corrected fixtures — 21/12/2026

Đã chốt kiểm item theo hai lớp: **100% catalog/static** (SKU, giá, tên,
sprite, loại tiền, điều kiện sở hữu, hạn dùng, Shop mapping và túi đồ), còn
runtime kiểm theo lớp hành vi. Các item có opcode/timing/expiry/peer-sync,
crash risk hoặc từng gây lỗi phải có ca riêng; không suy runtime PASS cho cả
catalog từ vài SKU đại diện.

Golden client KR cho hai ca này được ghim tại
`docs/evidence/item-families/f1bc-shield-sensor-golden.json` (CA.exe SHA-256
`a52545c14b1fea423de655c3163d6360b628d61c1cd472b46fdbc8a9ffe15f4e`,
`FxDesktop.idd` SHA-256 `fcc57c2cacc9f037ad6dda913d9ae7a2934f7a039d797bee5058c262b3334ccb`).
`ItemDesc_029` xác nhận Khiên tạo lá chắn ngắn hạn để chặn tia nước; `ItemDesc_030`
xác nhận La bàn hiển thị trước nơi tia nước sẽ chạm. Golden này tháo blocker
oracle tĩnh, nhưng không tự nâng verdict runtime khi chưa đo đủ thời lượng,
tiêu hao và góc nhìn peer.

`ITEM-NEEDLE-SELF-RESCUE` giữ **PASS** trên `qa1220-item-needle-r20` với pickup,
trap, một lần tự cứu, peer clear, hết charge và settlement.

Ba fixture đặt item mục tiêu cạnh spawn B để loại bỏ lỗi reachability của lượt
thử cũ, và đều khớp manifest:

* Shield `qa1221-item-shield-bspawn.tar.gz`, SHA-256
  `1c07cf784e7cc55655f0403dda1493bb6520b1dfac6c3c6376dc5b2d0adb1d88`.
  Các run `qa1221-item-shield-r16/r17/r18/r19` được giữ nguyên lịch sử;
  r16 vẫn là **BLOCKED** theo recipe cũ. Sau khi sửa recipe để đặt bom trước
  rồi bật khiên trong cửa sổ 2 giây, `qa1221-item-shield-r20` và lượt hồi quy
  `qa1221-item-shield-r21` đều đạt **PASS**. Report mới nhất SHA-256
  `8d033c6306ff06c63cb215c7c6810d4b4b0c4e1848c76b49638301b9cee8283d`.
  Runtime cùng lượt chứng minh pickup `124/165`, `127/sub5`, `127/sub0
  kind=151`, peer `shield170`, tia đầu tiên không tạo `departure170-19` hoặc
  `175` và HUD vẫn còn, sau khi chờ quá hạn thì tia thứ hai tạo `life170-17`,
  `life170-19`, `175/180` và settlement đúng. Đây là PASS runtime trên
  candidate timing `[2000,1000]` từ golden KR; r21 còn xác nhận đúng một lần
  tiêu hao và peer `shield170`; không ngoại suy cho các biến thể
  Shield khác group 29.
* Sensor `qa1221-item-sensor-bspawn.tar.gz`, SHA-256
  `0b9a4bcfd83300a3fdeece542d23e8d23a4abb90ce7410c0aa218791251a3f49`;
  run lịch sử `qa1221-item-sensor-r4` được giữ nguyên. Lượt mới
  `qa1221-item-sensor-r6` có report SHA-256
  `b950504855070c5d2db7002989abef7f1b75d0154db5dcaafa242aa97f6e3d26` và
  observation SHA-256
  `3523f5275e28804c904b58a263b008748a86618d1052af27180bdaf9042a6770`.
  Runtime chứng minh pickup `124/165`, lần dùng đầu `127/sub0 kind=152`, ảnh
  local trước/sau, ảnh peer sau khi đặt bom, rồi `175/180` và settlement. Sau
  thời điểm ứng viên 30 giây, lần dùng kế tiếp không phát lại activation; điều
  này chỉ cho thấy quy tắc charge/timer chưa rõ, không chứng minh đã hết charge.
  Verdict vẫn **BLOCKED** vì chưa có golden KR đủ để chấm duration, expiry và
  peer visibility.
* Vehicle `qa1221-item-vehicle-bspawn.tar.gz`, SHA-256
  `4ba0ab85c841367d053351fdba9599561d4b756062acbe2cc9ba9c1e8298c403`;
  run `qa1221-item-vehicle-r4`, report SHA-256
  `f4791e02369372f6e67be058dd8cf0ff2fe5e2e1e90a26191c35d4ef41f56498`.
  Runtime đã chứng minh pickup, movement, `127/sub16` dismount, peer `170`,
  quả bom thứ hai, `127/sub19`, `175/180` và invariant settlement; **PASS**.

Các run raw cũ `qa1221-item-core-r2/r3`, `qa1221-item-shield-r12/r14/r15`,
`qa1221-item-sensor-r1/r3` và `qa1221-item-vehicle-r3` vẫn giữ nguyên lịch sử,
không bị ghi đè hay cộng trùng. Bước tiếp theo của nhóm item là tìm golden độc
lập cho Sensor, rồi chạy các lớp tăng chỉ số, cứu hộ, Monster/Boss;
không suy PASS cho SKU khác từ bốn ca này.

### Scanner semantic fixture follow-up — 21/12/2026

Đã giữ nguyên hai lượt fixture lỗi trước đó: r3/r4 đều không được dùng để
đóng verdict. R4 có nội dung/map đúng nhưng bị preflight từ chối vì metadata
`qa_semantic_fixture` không thuộc schema `full-game`; đây là lỗi fixture, không
phải lỗi Scanner. Bản r5 chỉ bỏ metadata ngoài schema, giữ `floor.fixed`
Scanner `146` và `floor.hidden` item `69` tại `[row=11,col=3]`, cập nhật hash
manifest và qua `release_bundle.extract_archive` + `rust_package_runtime.verify`
với mode Linux. `CATALOG` vẫn **PASS** (373 map, 8.165 stock).

Runner `tools/qa/wine.py` nay chụp cùng client trước/sau kích hoạt và kiểm ô
semantic đã ghim, không dùng OCR toàn màn hình. `qa1221-item-scanner-semantic-r6`
ghi `ITEM-SCANNER-RUNTIME` **BLOCKED** có bằng chứng mạnh hơn: pickup/use
`127/sub0 kind=146` và ô hidden thay đổi sau kích hoạt ở khoảng cách Manhattan
2 (`target_delta_mean=8.016`). Bằng chứng: report SHA-256
`49abac2be7818c96129776ea7f125892131be35d4ada5c4f643e4ee09de15593`,
observation SHA-256
`e1b32ac584e8562909df87e2b1abe536f0c65afd550757a8b8f441ccdf0500e9` tại
`local/runs/qa1221-item-scanner-semantic-r6/`. Chưa nâng PASS vì chưa đo được
range đầy đủ, duration/expiry, charge consumption, peer view và round reset.
R3/r4/r5 và toàn bộ FAIL/BLOCKED lịch sử vẫn được giữ nguyên, không cộng trùng.

### Item runtime mở rộng: Drill và RemoteBomb — 21/12/2026

Đã thêm hai ca hồi quy dùng chung `ITEM-DRILL-RUNTIME` và
`ITEM-REMOTE-BOMB-RUNTIME` vào `tools/qa/cases.py`/`tools/qa/wine.py`. Cả hai
đều yêu cầu pickup `124/165` trước khi chấm hành vi dùng item; runner không tự
đổi việc thiếu pickup thành FAIL gameplay.

Các bundle QA riêng đã được verify bằng `kr-package.py verify`: Drill
`a6c050121aa4453d2b0d2b59f4c2affe93dd4c4c4e713571b6bbbf010c50c7bc`,
RemoteBomb `c4b0c8ea145d9094a2c2278222b04d6d998b122317da9ada50e00b88206b3beb`.
Trên Wine thật, `qa1221-item-drill-f6-r11` và
`qa1221-item-remotebomb-f6-r11` đều khởi động được server và vào Forest07,
nhưng client chỉ phát movement `127/sub39`, không phát pickup `124`; vì vậy
hai ca hiện **BLOCKED**, chưa kết luận logic Drill/RemoteBomb hỏng và chưa
nâng PASS từ Rust-only evidence. Evidence giữ tại hai thư mục run tương ứng.

Việc tiếp theo là đối chiếu input/client KR hoặc fixture floor `582` nguyên
bản để xác định điều kiện client cần trước pickup; sau khi có `124/165` mới
đo tiếp `127/sub3 → 170/sub3` và `118/159 → 122 → 158`.

### Item runtime pickup follow-up — 21/12/2026

Hai bundle group-1 mới đặt Drill `149` và RemoteBomb `150` vào ô ẩn
`(row=1,col=4)` để kiểm tra giả thuyết pickup cần semantics hidden/group-1.
Cả hai chạy Wine thật trên commit `cbee0c65606fa1143482af52e65a246ec7b5744b`,
CATALOG vẫn PASS (373 map, 8.165 stock), nhưng client vẫn chỉ phát movement
`127/sub39`, không phát pickup `124/165`. `ITEM-DRILL-RUNTIME` và
`ITEM-REMOTE-BOMB-RUNTIME` tiếp tục **BLOCKED**; không kết luận logic item hỏng.

Evidence mới: `local/runs/qa1221-item-drill-f6-r11-hidden-v3/qa_report.json`
(SHA-256 `8645968bd0939b5a80758d784affdd8d30fa477c444ac75921656d7295612075`)
và `local/runs/qa1221-item-remotebomb-f6-r11-hidden-v3/qa_report.json`
(SHA-256 `c48c374b096bb0ec5b074833afaea31f3f81738a6bc83e43be01fd8aadc0461b`).
Bước tiếp theo là đối chiếu input/client KR và floor `582` nguyên bản để xác định
điều kiện reveal/pickup; giữ nguyên mọi run BLOCKED trước đó.

### RemoteBomb runtime telemetry correction — 21/12/2026

Lượt authoritative `local/runs/qa1221-item-remotebomb-f6-r15-route122-158/` đã
chạy lại trên bundle có routing opcode `122` theo slot và ghi opcode peer `158`.
Kết quả **PASS**: pickup `124/165`, đặt bom `118/159`, kích nổ `122`, peer nhận
`158` trên cả hai stream, server observation `accepted=true`, không disconnect.
QA report SHA-256 `99d4582a616ceedc904b4496b08f3100c344e0e7f5cd8dd36c9355cab8c187bf`;
runtime events SHA-256 `31af50952c87e7bab810208b858d49986f0fccd8d477d4580beb535da4d4ae17`;
server bundle SHA-256 `bcfc771d3e11d1cfb17ed3585f080eac28fbe256605a1651c5f9ff7e1bfb3f80`.
Các FAIL lịch sử vẫn được giữ nguyên: nguyên nhân của lượt đó là allowlist telemetry
thiếu opcode `158`, không phải lỗi gameplay đã được chứng minh trên build này.

### Item runner guard · 21/12/2026

Đã sửa runner để năm ca chưa có recipe/fixture (`ITEM-OXYGEN-RUNTIME`,
`ITEM-NITRO-RUNTIME`, `ITEM-FUEL-RUNTIME`, `ITEM-HOLLOW-BOMB-RUNTIME` và
`ITEM-COOKIE-ROLLER-RUNTIME`) dừng ở **NOT TESTED** trước khi mở Wine. Trước
đây chúng có thể rơi vào chuỗi phòng chung và tạo PASS giả chỉ vì vào trận được.
Không thay đổi verdict lịch sử; cần bổ sung fixture và recipe semantic riêng
trước khi chạy runtime.

### Item runtime rerun after QA automation merge · 21/12/2026

Sau khi hợp nhất `main` vào nhánh F6 tại commit `6dc63b3f`, các recipe item
dùng chung được chạy lại trên Wine thật trong `unshare -Urn`. `CATALOG` đạt
PASS ở cả ba lượt (373 map, 8.165 stock rows).

* `qa1221-item-sensor-main-r2`: **BLOCKED**, sáu lần `127/sub0 kind=152`,
  không disconnect; chưa có golden KR đủ để kết luận duration, expiry và
  hiệu ứng peer. Report SHA-256 `ef72f58cefb57091fedfbbaccd49cff0467b194fcc727e35297c30de58ab1818`.
* `qa1221-item-scanner-main-r1`: **BLOCKED**, pickup/use `kind=146` và ảnh
  semantic đã được ghi; range, duration, peer view và reset chưa có oracle.
  Report SHA-256 `d6b9437154942b96c3a1ae942dc5da810c57307f1d7cadb844e560a57d7a7ef5`.
* `qa1221-item-bond-main-r2`: **BLOCKED**, placement Bond/Trap được quan sát;
  trigger, effect, expiry, peer view và charge chưa được chứng minh. Report
  nằm trong `local/runs/qa1221-item-bond-main-r2/qa_report.json`.

Lượt `qa1221-item-bond-main-r1` giữ nguyên **FAIL harness** do `AddrInUse`
trước khi Ready; không tính là lỗi gameplay và không bị ghi đè. Rust item
policy regression sau merge đạt **9/9 PASS**; bằng chứng server này không
được dùng để nâng các verdict runtime trên.

`qa1221-item-shield-main-r1` tiếp tục regression P0 trên cùng bundle sau merge:
**PASS**. Khiên chặn đúng stream đầu khi đang armed, stream thứ hai sau thời
gian ứng viên đi theo đường chết/kết quả thông thường và settlement hoàn tất.
Report SHA-256 `dd631368932e187e88a5b2b191726be00c431600199f6a08376b51efd3744b4a`.

### PvP four-seat rerun và phạm vi item runtime · HEAD `abb22df9` · 21/12/2026

`qa1221-priority-pvp-four-current-r1` chạy trên candidate 100 ms với server
SHA-256 `6edac8b39bdb9cbd4d59ea52d4378e250d5d519481ed5f43a0dec04ea245bb23`
và fixture SHA-256
`a298b29a56363a11ef69b29a04057f22aea2f3dc317e508da1bc80c16cfa19d`. Hai đội
đã chơi đủ chuỗi loại người chơi, nhận `175/180`, settlement, ledger `30/30`
và `100/100` đều đúng. Tuy nhiên chỉ client A còn ảnh bảng kết quả; B, C, D
đã ở lobby khi runner chụp (`049-A-result.png`, `051-B-overlay.png`,
`052-C-overlay.png`, `053-D-overlay.png`). Verdict giữ **BLOCKED** với lý do
`semantic settlement passed but result visual unavailable: B, C, D`. Chưa kết
luận đây là lỗi client hay tương tác LuckyCard; cần một lượt kiểm soát có mốc
chụp sớm hơn/không LuckyCard trước khi sửa runner hoặc code game.

Phạm vi item trước Open Beta được khóa như sau: quét tĩnh **100%** catalog và
drop data; runtime kiểm **mọi cơ chế khác nhau**, không chạy thủ công mọi SKU.
SKU riêng phải chạy riêng nếu có opcode, timing, expiry, map/nhân vật, sprite,
crash history hoặc điều kiện giao dịch khác. Mỗi cơ chế dùng chuỗi
`pickup → use → effect → charge/stack → peer view → result → relogin/reset`.
PASS của một SKU chỉ áp dụng cho fixture và cơ chế đã ghim, không lan sang toàn
bộ catalog. Sensor và Bond/Trap vẫn **BLOCKED** vì thiếu oracle runtime về
hiệu ứng/thời hạn/peer; Scanner đã được đóng PASS giới hạn bởi r9 ở phần trên.
Potion vẫn **BLOCKED** ở preflight kind `147`, còn
Drill và RemoteBomb chỉ dùng verdict PASS của các run đã ghim hash riêng.

### Scanner negative-range control · 21/12/2026

Runner `tools/qa/wine.py` nay hỗ trợ `semantic_oracle.negative_hidden_item_cell`
để kiểm một ô ẩn ngoài bán kính công bố, dùng cùng ngưỡng RGB mean `5.0` để
tránh coi animation nhỏ là reveal. Unit test runner đạt **38/38 PASS**.

`qa1221-item-scanner-semantic-r8-negative2` giữ nguyên **FAIL** lịch sử do
ngưỡng cũ quá nhạy (`delta_mean=1.076` ở ô âm). Lượt sạch
`qa1221-item-scanner-semantic-r8-negative3` trên archive có hash
`39b79e4622afa02797253ce5b26b6633c6a83faed51e30338eb4be658e3ba3be` đạt
CATALOG `373` map / `8.165` stock và ghi nhận: ô cách 2 đổi
`target_delta_mean=8.016`, ô cách 3 chỉ `1.076` (`unchanged=true`). Đây là
bằng chứng **PASS cho reveal cục bộ/range âm**, không đóng toàn bộ ca:
duration, charge/expiry, peer view và round reset vẫn **BLOCKED**.
Report SHA-256 `0dd3f5fb8d6c39f948a36e42268a39c26ca4b4e4aedfde782416c02ce43f1002`;
observation SHA-256 `c8fcefe578cac8344e7a2a4073b55e101919bc864485cbbe9f295664f5447dc9`.

### Scanner/Sensor KR static oracle · HEAD `ffa63cf6` · 21/12/2026

Đã ghim thêm bằng chứng tĩnh độc lập cho hai cơ chế còn mở tại
`docs/evidence/item-families/scanner-sensor-kr-static.json`. IDA trên client KR
00967 xác nhận các asset `Item/ItemScanner`, `Item/ItemSensor`,
`Game/Sensor`/`Game/Sensor_Alien` và cờ map `kCPlayMap_IsShowSensorEffect`;
Namu Wiki xác nhận Scanner có bán kính hai ô và Sensor hiển thị vùng tia nước.
Đây là oracle **static/semantic candidate**, không thay thế runtime.

Lượt r8 negative-control của `ITEM-SCANNER-RUNTIME` là bằng chứng lịch sử trước
recipe r9; r9 ở phần trên đã đóng Scanner trong phạm vi local reveal, một charge
và không peer effect. `ITEM-SENSOR-USE` vẫn **BLOCKED**: đã quan sát activation
và ảnh local/peer, nhưng chưa có phép đo
duration/expiry và peer-visible effect đủ chắc. Không nâng verdict chỉ vì đã có
golden tĩnh; round reset Scanner vẫn là ca riêng chưa chạy.

### Item reachability/policy audit · HEAD `4f6d91df` · 21/12/2026

Đã kiểm tra lại đường rơi item trên build hiện hành. `rust/data/g1-item-drops.json`
giữ nguyên các dòng nguồn nhưng đặt `weight=0` cho mọi nhóm chưa có runtime oracle;
`item_scope::apply` và `pickups::Policy` không cho các kind này vào floor/catalog
được phục vụ. Vì vậy Oxygen (144), Nitro (153), Fuel (154), HollowBomb (155),
CookieRoller (157) và Potion (147) không được coi là item chơi được trong Open Beta
chỉ vì còn dòng dữ liệu lịch sử. Các item đã bật đều thuộc nhóm đã có handler/policy
và verdict runtime riêng; không có SKU chưa kiểm nào được suy PASS.

Kiểm chứng hiện hành:

* `cargo test --manifest-path rust/Cargo.toml --locked -p kr-service item_scope --lib -- --nocapture`: **1/1 PASS**;
* `PYTHONPATH=tools python3 -m unittest -q test_run_qa test_kr_pack_items`: **48/48 PASS**.

Kết luận này chỉ xác nhận reachability/policy, không thay thế runtime semantic cho
Sensor, Bond/Trap hoặc các item đang `NOT TESTED`. Nếu mở lại bất kỳ nhóm nào, phải
thêm fixture, oracle và ca runtime trước khi đưa weight khác 0.

### GE-BUG-015 runtime probe · current QA branch `667383a4` · 21/12/2026

`qa1221-gebug015-runtime-codex-r1` đã dùng fixture kiểm soát level 16/31
`local/runs/qa1217-level-plus-controlled-fixture.json` và catalog đạt PASS
(373 map, 8.165 stock), nhưng BoomServer dừng trước khi S1 Ready với
`account worker startup: Backend(Schema)`. Runner giữ raw verdict `FAIL`
(`local/runs/qa1221-gebug015-runtime-codex-r1/qa_report.json`); QA phân loại
lượt này là **BLOCKED / fixture-schema**, chưa có gameplay evidence để kết luận
level/medal. Không lặp lại cùng DB cho đến khi fixture được migrate đúng schema.

### GE-BUG-015 runtime regression after fixture repair · candidate current · 21/12/2026

Đã tạo fixture mới từ `r34/test.sqlite`, chỉ chỉnh level player A/B thành `16/31`
(vẫn giữ ledger/economy hợp lệ; DB SHA-256
`5487dd15c19f87c9e9a549a24f28c264b74c5ea87d6122b20069401a21ca0e57`). Lượt
`qa1221-gebug015-runtime-codex-r2` đạt `CATALOG PASS` và **GE-BUG-015 PASS**:
hai client hiển thị room medal level 16 và item `1600040` level 31 khớp nhau,
không văng hoặc mất đồng bộ. Report SHA-256
`1e5e9a62a6a92215ef6d8025cdec7d20774d1aab17a2e401aa539e9ec2fbd515` tại
`local/runs/qa1221-gebug015-runtime-codex-r2/`. Lượt r1 giữ nguyên raw
`FAIL`/fixture-schema và không bị ghi đè.

### PROFILE-SWITCH runtime regression · candidate current · 21/12/2026

Fixture v2 giữ item `1600040` trong túi và tháo riêng slot 218 trước ca
(DB SHA-256 `18632c7ac179e2b4e55f605b341792fd88c265f2f4005a1ab35a7ccc6d95e5a7`).
`qa1221-profile-switch-codex-r3` đạt **PROFILE-SWITCH PASS**: chọn nhân vật 8,
gắn lại slot 218, giữ slot 217, tháo/khôi phục, đóng-mở MyPage và về lobby đúng.
Report SHA-256 `c2b955dc3ad1166acb8d7ebf96d3b833c5b54b7d4af1c1ab316af171c8bc6b1d`
tại `local/runs/qa1221-profile-switch-codex-r3/`. Lượt r2 giữ BLOCKED do
fixture item +15 đang đeo sẵn.

### SHOP-SELL runtime regression · candidate current · 21/12/2026

Fixture `visual65.sqlite3` giữ huy hiệu `1600033` trong túi ở trạng thái
standard S1 (DB SHA-256 `f2167bbcf075925e8a0fbb70b57e9deb14c0d0914165c9e026ab76b299836454`)
và dùng golden resale VI đã ghim. Lượt
`qa1221-shop-sell-codex-r4` đạt **SHOP-SELL PASS** và
**SHOP-SELL-NAME PASS**: hủy bán không mutation, bán đúng một lần hoàn
`20.000` Lucci, relogin giữ trạng thái và tên huy hiệu trong receipt khớp
prompt. Report SHA-256 `882db26468e79330a3c7897934935792ca4d7f1c1c31a5dc1b210083ed9a60f3`.
Các lượt r1–r3 giữ nguyên raw fixture/harness FAIL/BLOCKED.

### Needle runtime rerun on orderfix bundle · 21/12/2026

Trên bundle hiện tại `local/runs/qa1227-f6-orderfix-package-r2.tar.gz` (SHA-256
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd`),
`ITEM-NEEDLE-SELF-RESCUE` chạy `qa1227-item-needle-r4` **FAIL** tại
`native_tls_room_request 124`. Kiểm tra trực tiếp floor582 của bundle cho thấy
Forest07 chỉ có hai item kind `0/1`, không có kind `145`; client không phát
pickup `124`, nên đây là lỗi fixture/route và không phải bằng chứng server từ chối
Kim. Report tại `local/runs/qa1227-item-needle-r4/qa_report.json`; hash chưa ghim vì report là bằng chứng local chưa commit.

Đã thử ba candidate fixture QA riêng trên ổ phụ, lần lượt ghim floor Kim ở các ô
Forest07 có thể tiếp cận; cả ba vẫn không phát `124`, nên chưa nâng ca thành
PASS và không sửa gameplay mù. Các candidate không thay baseline và không được
đưa vào release. Regression Rust cho life-action chạy `5/5 PASS` với bộ lọc
`needle`; phần server không tái hiện lỗi trong unit/integration. Bước tiếp theo
là tạo fixture map/profile có đường đi được chứng minh bằng packet/client capture,
rồi chạy lại ca gốc; giữ nguyên mọi FAIL/BLOCKED lịch sử.

### Needle CAhero fixture follow-up · 21/12/2026

Đã đối chiếu lại oracle runtime F1-b bằng packet và ảnh lịch sử. Candidate
`/mnt/m2sata/qa1227-f6-orderfix-needle-cahero-r6.tar.gz` (manifest
`243f62fc0d265fd626dcc94c51c26ad4d0432704f2afd67e237ca9e0099cf019`) khởi động
được và qua bước kiểm gói. Tuy nhiên client VI không có dòng `CAhero119` trong
map picker; nó gửi code `164`, hiển thị `CaJJ_RetroForest07`. Các lượt r7/r8
giữ **BLOCKED** ở điều kiện chọn map, không suy PASS từ alias tên.

Candidate alias QA riêng
`/mnt/m2sata/qa1227-f6-orderfix-needle-cahero-alias-r1.tar.gz` (SHA-256
`2be191a983457ff7cd507da5af131f2191f9909173732f612809c5ba4a1ab3de`) ánh xạ
code 164 vào table/start/floor CAhero để kiểm tra cơ chế, không sửa client nguồn
hoặc server production. Lượt `qa1227-item-needle-cahero-alias-r3` đã vào trận,
nhận `196/153`, nhưng route đã chứng minh không phát `124`; ảnh cho thấy hình học
client alias khác route CAhero lịch sử. Kết luận vẫn **BLOCKED (client/map
fixture mismatch)**, không đóng PASS và không ghi đè các FAIL/BLOCKED cũ.

### GOLEM-SYNC follow-up sau sửa fixture schema · 21/12/2026

Lượt `qa1227-golem-sync-followup-r1` giữ nguyên hai kết quả chẩn đoán: lần
đầu **BLOCKED** vì thiếu `unshare -Urn`, lần retry **FAIL** trước Ready vì
fixture `r34/test.sqlite` còn `user_version=13` trong khi bundle F6 yêu cầu
schema 19. Không dùng hai kết quả này để kết luận gameplay.

Đã tạo fixture riêng từ DB schema 19 hiện có
`local/runs/qa-fixtures/qa1227-monster-full-r4.sqlite` và chạy lại trên cùng
bundle F6. `qa1227-golem-sync-followup-r2` đạt **GOLEM-SYNC PASS**: hai client
vào `MonGolem01`, paired Golem motion qua sáu mốc ảnh, relay không mất gói,
thoát về lobby và DB hoàn tất. CATALOG cùng lượt đạt `373` map / `8.165` stock.
Build: client `a94eb884…`, pack `4b24d062…`, VI; report SHA-256
`2f0117793b6cc7ab1eeb904b6cc9cdab783a385027fded890f885a303758da05` tại
`local/runs/qa1227-golem-sync-followup-r2/`. Kết quả chỉ áp dụng cho bundle,
fixture và client hash này; các FAIL/BLOCKED lịch sử vẫn giữ nguyên.

`qa1227-golem-defeat-followup-r1` kiểm tiếp nhánh thua thật trên cùng bundle
và fixture schema 19, đạt **GOLEM-DEFEAT PASS**: hai phía đặt bom tách nhau,
đều nhận HELP marker và bảng thua, settlement ghi đúng một lần, không phát
sinh draw hay thưởng kép rồi cùng về lobby. Report SHA-256
`dcb8e5a02cb5a9cac9f03980a8210c1156a61b072faa1f7ccfe11005ad2f3551` tại
`local/runs/qa1227-golem-defeat-followup-r1/`; verdict chỉ áp dụng cho hash
hiện tại.

`qa1227-golem-host-quit-followup-r1` kiểm host rời trận trong Golem và đạt
**GOLEM-HOST-QUIT PASS**: guest còn lại vẫn đặt bom, nhận kết quả thua đúng
luật, không phát PvP victory hay thưởng kép, rồi về lobby; UI anchors và DB
đều khớp. CATALOG vẫn `373` map / `8.165` stock. Report SHA-256
`24baafb25a8130841fed4476c33bd8afaa83f16dc75ed8bf117b151eaaa0481a` tại
`local/runs/qa1227-golem-host-quit-followup-r1/`.

`qa1227-golem-guest-quit-followup-r1` kiểm chiều guest rời trận và đạt
**GOLEM-GUEST-QUIT PASS**: host còn lại vẫn đặt bom, nhận kết quả thua đúng
luật, không phát PvP victory hay thưởng kép, rồi về lobby; UI anchors và DB
đều khớp. CATALOG vẫn `373` map / `8.165` stock. Report SHA-256
`747e01ede9b0944dbd2ba8920533ac5bc7b503f78c5067e113ac62edf4660748` tại
`local/runs/qa1227-golem-guest-quit-followup-r1/`.

`qa1227-boss-host-quit-followup-r1` đạt **BOSS-HOST-QUIT PASS**: guest tạo
hit Boss trước khi host rời, tiếp tục hai hit từ cùng vị trí, HP được giữ đúng,
không settlement thưởng sai và hai phía về lobby. CATALOG vẫn `373` map /
`8.165` stock. Report SHA-256
`8bd744a96bf8012a1748abd95e4c8b0494bf7d4429a8322617c0b7ef3f847e79` tại
`local/runs/qa1227-boss-host-quit-followup-r1/`.

`qa1227-boss-guest-quit-followup-r1` đạt **BOSS-GUEST-QUIT PASS**: host tạo
hit Boss trước khi guest rời, tiếp tục hai hit từ cùng vị trí, HP được giữ đúng,
không settlement thưởng sai và hai phía về lobby. CATALOG vẫn `373` map /
`8.165` stock. Report SHA-256
`63b13dfa8eb01bd3a1449e65e75659a9a97fdc7c1fe25feae6b5f42703aee075` tại
`local/runs/qa1227-boss-guest-quit-followup-r1/`.

Ba ca lifecycle tiếp theo được giữ nguyên kết quả chặn để không báo PASS giả:

* `qa1227-boss-loss-host-followup-r1`: **BLOCKED** trước gameplay vì fixture
  thiếu stage actor outfits (`monster456` cho A và default cho B). Report hash
  `87c9349daf05c9499d28cc6684e254a0fd995829d917c9d88efa3d99bc7bbedd`.
* `qa1227-pvp-draw-followup-r1`: **BLOCKED** vì thiếu golden UI `draw_A_0`;
  report hash `d53dc858506ae9f66fe8ca3d105beb5144e037a0ebdedab40180b8f069540277`.
* `qa1227-pvp-quit-followup-r1`: **BLOCKED** vì thiếu golden `normal_hud`;
  report hash `6b367193c768016f200c8b5505a71d22345681eafde49d503fdca31037b68ce4`.

Ba lượt này không mở trận hoặc không đủ oracle để chấm hành vi; không quy kết
thành lỗi gameplay và không ghi đè các FAIL/BLOCKED lịch sử.

Sau khi dùng golden `local/runs/qa-fixtures/four782-refs.json` đã có sẵn,
`qa1227-pvp-quit-followup-r2` đạt **PVP-QUIT PASS**: host rời trận, vòng chỉ
kết thúc khi điều kiện loại cuối xảy ra, bốn stream/UI và DB khớp. Report SHA-256
`840281b8a6ed76cec83c8c447123b65cf7d038dd686237e6093caa52a4730490`.

`qa1227-pvp-draw-followup-r2` đạt **PVP-DRAW PASS**: hai phía bị loại, hai
lượt hòa, mỗi người nhận đúng một payment và bốn nhãn `HÒA` khớp golden. Report
SHA-256 `1a55fdf91ad9afe7fc029bddbdb445eb5f0e14258086399824fba260a4edeba6`.
Hai report nằm tương ứng trong `local/runs/qa1227-pvp-quit-followup-r2/` và
`local/runs/qa1227-pvp-draw-followup-r2/`; các lượt r1 thiếu golden vẫn giữ
nguyên lịch sử BLOCKED.

`qa1227-pvp-rewards-followup-r1` đạt **PVP-REWARDS PASS**: hai trận Forest07
liên tiếp dùng cùng receipt, mỗi trận cập nhật kết quả/thưởng đúng một lần,
không nhân đôi mutation sau khi trở lại phòng. CATALOG vẫn `373` map / `8.165`
stock. Report SHA-256
`2105e92aed2fa2043a8efe180b3a8ac0fe94dafafdae4d5d7e6de97e90156ed6` tại
`local/runs/qa1227-pvp-rewards-followup-r1/`.

`PVP-SIX` được chạy lại hai lượt trên bundle hiện tại
(`qa1227-pvp-six-followup-r1/r2`). Cả hai đều **BLOCKED** ở cùng điểm quan
sát: runner thiếu ảnh result của seat A ở round 1. Raw evidence cho thấy trận
đã `complete` và DB có đủ sáu ledger (`100/30` đúng theo đội), nên không quy
thành lỗi settlement; vẫn chưa đủ bằng chứng hình ảnh để đóng PASS toàn ca.
Report hashes lần lượt `b62a759c1f9c508be3f6da87d7016c38ce91f7d69b254a820c862243999b850c`
và `f5386da4e45a350df284f3be266d61a85f0702d9ffbbd2b74ed3ed428c2720e6`.
Không lặp lượt thứ ba cho đến khi có cách chụp result seat A khác.

`qa1227-boss-defeat-followup-r1` kiểm nhánh thua sau chuyển Boss → Golem và
đạt **BOSS-DEFEAT PASS**: hai client cùng hoàn tất mười hit Boss, chuyển sang
Golem, đặt bom tách nhau, nhận HELP marker/bảng thua và settlement đúng một
lần. CATALOG vẫn `373` map / `8.165` stock. Report SHA-256
`20336a7a7d8526c0834d3a0f1d3f7ea4c1104ec133d3f7ebebf3f30ae84c1f6f` tại
`local/runs/qa1227-boss-defeat-followup-r1/`; verdict chỉ áp dụng cho hash
hiện tại.

`qa1227-boss-golem-followup-r1` tiếp tục ngay sau đó trên cùng bundle và
fixture schema 19, đạt **BOSS-GOLEM PASS**: mười hit, HP/phase và Golem
transition được hai client nhận đồng bộ, relay không mất gói, về lobby và DB
hoàn tất. CATALOG vẫn `373` map / `8.165` stock. Report SHA-256
`eccab8373b586844f9cc94aaaa2b894eba653c205e389f66644ca3b193c2f083` tại
`local/runs/qa1227-boss-golem-followup-r1/`; verdict chỉ áp dụng cho hash hiện
tại và không ghi đè các FAIL/BLOCKED lịch sử.


### PLAZA-FISHING / CAMarble logout follow-up · 21/12/2026

Trên bundle hiện tại, gameplay câu cá vẫn đạt: vào Pond1, cast → bite → catch,
`+500 Lucci`, lần kéo thứ hai không nhân đôi thưởng. Khi CAMarble bật, logout
hiện modal `CAMarble2.luc` và game không thoát: `qa1227-plaza-fishing-current-r1`
và candidate gửi sync một lần đều **FAIL**. Control `BOOM_F6_DISABLED=camarble`
đạt đầy đủ câu cá + logout/relogin.

Candidate `qa1227-f6-camarble-order-r1.tar.gz` (server binary
`boom-server` SHA-256 `b0371dd336f8cea76cc193e77f9a9a0131ff34b0f6f6efd2c0bdb74d95c4ed1c`,
archive SHA-256 `931744e23711bc87d042a9f953ffbe813f535b35f1a6256d06b30cc966ef7df8`)
đã trì hoãn `S→C 273` tới sau HTTP `/camarble2.pak`; log xác nhận thứ tự đã
đúng, nhưng `qa1227-plaza-fishing-camarble-order-r4` vẫn **FAIL** với cùng
modal. Điều này loại trừ replay/ordering đơn thuần; còn nghi vấn format hoặc
script stub `.luc` không được client thực thi. Không nâng PASS, không ghi đè
FAIL lịch sử. Evidence tại `local/runs/qa1227-plaza-fishing-camarble-order-r4/`.

Follow-up `qa1227-plaza-fishing-camarble-preload-r1` giữ **FAIL**. Ảnh
`012-A-exit-unreferenced.png` chỉ chụp ngay sau lần bấm đầu nên còn là dialog
thoát; không được dùng làm bằng chứng hết lỗi. Probe logout riêng
`qa1227-plaza-fishing-logout-probe-r1` chờ render rồi bấm lại và tái hiện rõ
modal `CAMarble2.luc` trong `007-A-after-center-repeat.png`; process vẫn còn
sống. Việc này xác nhận lỗi không phải timeout của runner.

Candidate alias WDA `qa1227-f6-camarble-alias-r1.tar.gz` (archive SHA-256
`2f792a8b1f8b95ea305e68e8e3610afbc022d4959f91ca5997376b1a59aaa0ab`) vẫn
**FAIL** trong probe `qa1227-plaza-fishing-logout-probe-alias-r2`: thêm các
entry ngắn `CAMarble2(.luc/.lua)` không làm client mount được script.

IDA static trên `boomkr-re/out/kr-full.exe.i64` (instance `9c422b746991`)
ghim rằng `OpenErrCAMarble` được gọi từ `sub_72BBF0` và `sub_BCB0B0` khi
`sub_D7D480`/`sub_D7DCB0` kiểm tra resource thất bại; `sub_BE9EA0` và
`sub_D7FF40` cũng dùng chuỗi `CAMarble2.luc`/`CAMarble3.luc`/`CAMarble4.luc`.
Kết luận hiện tại: WDA HTTP đã trả `/camarble2.pak`, nhưng resource chưa được
client nhận dạng hoặc format pack chưa đúng. Không merge các patch `flag=0`
hoặc alias; source đã trả về baseline. Control `BOOM_F6_DISABLED=camarble`
vẫn PASS câu cá + logout/relogin và là đường chạy ổn định tạm thời.

Probe `qa1227-plaza-fishing-logout-probe-bytecode-r1` đã thử cùng pack với
Lua 5.0.3 bytecode (`e4cdeb4dd642ee2fb307b16ea5f9e630074df2d9820d9c8075db74ec63c42fd9`);
modal vẫn tái hiện. Candidate tiếp theo bổ sung entry root canonical
`CAMarble2(.luc/.lua)` (`qa1227-plaza-fishing-logout-probe-root-r1`, archive
`e8ff7f01ff31aafe60cdb240dc1a6ba7bf370e16867a0f0af100161bd1926b29`) cũng
giữ process sống và vẫn hiện modal. IDA xác nhận client đăng ký tên
`CAMarble2.luc` tại WDA list `0x1A7CA40`; hai candidate này chỉ là thử nghiệm,
không merge và không thay đổi verdict FAIL/BLOCKED.

Follow-up bytecode contract probe `qa1227-plaza-fishing-logout-probe-bytecode-contract-r1` thử PAK chứa Lua 5.0.3 bytecode đã strip (SHA-256 bytecode `635ce13b95900eba4a3208144e3f2365294cba283b03c0311f6ff611bbd24d73`; server binary `adb18e128215e9ef0e71e4fbb1b2ad9ecf2c8c59ebb66e8fa121554804aff532`; archive `5822f8a11a7d093cf485cb45ba6eaca29951be1cc25eb0c5f7eab2ba09f3b1a4`). Client vẫn tải `/camarble2.pak`, nhưng modal `CAMarble2.luc` còn nguyên, process không thoát sau Back/Enter (`final_returncode=null`). Vì vậy loại trừ thêm giả thuyết source-vs-bytecode; không merge candidate và đã khôi phục `build_camarble2_pak_bytes()` về baseline stub. Blocker vẫn là client-side resource acceptance/pack contract hoặc state/asset phụ chưa tái dựng; control `BOOM_F6_DISABLED=camarble` giữ nguyên đường chạy ổn định.

Control probe `qa1227-plaza-fishing-logout-probe-attendance-control-r1` reused the exact known-good `AttendanceKing` Lua payload under `Quest/cCAMarble2*` names (server binary `46aee7487a0f95a7472d0df924918e4764533bb852c389bdec9dd3f3fc7ce189`, archive `f7b64925207838c32b8f5248503cc4f4b4249063b6cdcff4137c305d83bae04c`). `/camarble2.pak` was served and the client still showed `CAMarble2.luc`; `final_returncode=null`. This rejects the Lua script body/bytecode contract as the primary cause. The candidate was not merged and `build_camarble2_pak_bytes()` is back at the baseline stub. Remaining investigation must target CAMarble-specific WDA metadata/assets or client state, with no further script variants until such evidence exists.

Follow-up `qa1227-plaza-fishing-logout-probe-multi-entry-r1` thử PAK CAMarble chứa đồng thời bốn nhóm canonical mà IDA đăng ký (`CAMarble2`, `CAMarble3`, `CAMarble4`, `CAMarbleLobby2`, mỗi nhóm `.luc/.lua` và root). Package manifest verification PASS; archive SHA-256 `79e8228f40c00cee31a7927cd6229858a2d028f0509e9ea9b05a87c16fff85aa`. Runtime vẫn chỉ nhận `/camarble2.pak`, modal `CAMarble2.luc` còn nguyên và process không thoát (`final_returncode=null`). Candidate không merge; source đã khôi phục baseline. Bằng chứng này loại trừ giả thuyết thiếu sibling entries trong cùng PAK. Không tiếp tục tạo thêm biến thể PAK nếu chưa có asset/metadata nguyên bản mới.

IDA follow-up trên cùng `kr-full.exe.i64` (instance `9c422b746991`) xác nhận client đăng ký `CAMarble2.luc` qua `sub_436FD0` và `CAMarbleLobby2` qua `sub_437060`; `sub_D7D480` chỉ mở luồng CAMarble khi registry tìm thấy đúng resource, còn `sub_72BBF0`/`sub_BCB0B0` hiển thị `OpenErrCAMarble` khi kiểm tra đó thất bại. `sub_13B6900`/`sub_13B5750` xác nhận đường WDA phải nhận dạng gói `PACK0001` rồi mount cặp `.idx`/`.idd`; đây là contract tĩnh, chưa phải oracle runtime cho candidate. Vì vậy các probe trước đã đi đúng hướng điều tra resource acceptance, nhưng chưa có căn cứ để tạo fixture hoặc nâng PASS. Giữ `FAIL/BLOCKED`, không thêm biến thể script/Pак cho đến khi có bằng chứng metadata/asset hoặc ghi nhận chính xác response write của HTTP listener.

Hai candidate lifecycle tiếp theo thử hủy `S→C 273` đang chờ khi nhận các biến thể exit `79/86`. Candidate archive `qa1227-camarble-cancel-r1` (SHA-256 `5f574ff0f9fb9f55251131c55cd18a4d8ff1db1e48f05149df35dd5021be1674`) và `qa1227-camarble-cancel-r2` (SHA-256 `bd6d82f528b8c228141e112d5da66e075925dc574ca674708968aefdc0fcec10`) đều chạy Wine thật nhưng vẫn tái hiện `CAMarble2.luc`, `final_returncode=null`; log không ghi nhận nhánh hủy trước khi modal xuất hiện. Regression `kr-service` sau bản vá thử nghiệm đạt `48 passed, 1 ignored`, nhưng vì runtime không cải thiện nên toàn bộ hunks lifecycle đã revert khỏi source. Không merge candidate; blocker vẫn là resource/asset contract của CAMarble hoặc trạng thái client, không phải bằng chứng đủ để sửa thứ tự logout.

Control package follow-up `qa1227-plaza-fishing-package-f6-r1` đã chạy một lần có giới hạn với gói F6 `qa1220-f6-stage/LANBoom-Linux.tar.gz` (SHA-256 `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`) thay cho gói cũ `qa1217-v13-package` (SHA-256 `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`). Gói F6 ghép hoàn chỉnh có ba entry tĩnh `Quest/cCAMarble2`, `.luc`, `.lua`, mỗi entry là stub `function Init() return 0 end` và manifest/build hash `0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1` / client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`. Runtime vẫn hiện modal `CAMarble2.luc`; ba lần xác nhận và `Return` đều giữ process sống (`final_returncode=null`). Report SHA-256 `c473f9b785be4d48730cabed87d056e84338bf19e4512c2462861576e79bd190` tại `local/runs/qa1227-plaza-fishing-package-f6-r1/PLAZA-FISHING/1/logout-probe.json`. Bằng chứng này loại trừ riêng giả thuyết “chỉ thiếu entry tĩnh trong gói F6”, nhưng chưa xác định byte-level WDA acceptance; giữ `FAIL`, không merge và không suy ra lỗi của các mode khác.

### PVP-SIX room-entry retry · 22/12/2026

Lượt `qa1222-pvp-six-r1` vẫn giữ **FAIL harness/lifecycle** ở `D: expected
room`; ảnh cuối cho thấy D vào phòng muộn, nhưng lượt đó dừng trước gameplay.
Không dùng nó để kết luận PVP-SIX.

Retry giới hạn `qa1222-pvp-six-r2` dùng cùng bundle
`qa1227-f6-orderfix-package-r2.tar.gz` (server SHA-256
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd`), client
100 ms, fixture schema 19 hiện hành. Cả sáu client vào phòng và chơi Forest07
2v2v2 thật; bốn lần tự loại theo thứ tự, sáu stream nhận result, ảnh nhãn/tiền
đọc được, DB ghi một match `complete/elimination` và sáu ledger đúng
`100/30`, sau đó tất cả về sảnh. `PVP-SIX` **PASS** trong phạm vi hash này.
Report SHA-256 `b34f667129a11d228b900f87f7aa0e2c25ebaaf0d776f729ef643e82a490ecb0`
tại `local/runs/qa1222-pvp-six-r2/qa_report.json`.

Kết quả này chỉ sửa kết luận của lượt retry hiện tại; FAIL r1 và mọi
FAIL/BLOCKED lịch sử vẫn được giữ nguyên. Tiếp theo ưu tiên kiểm lại Rank và
Tournament trên đúng bundle hiện tại, rồi mới mở rộng các ca Shop/item.

### Current bundle multiplayer retry · 22/12/2026

Sau khi `PVP-SIX` retry đạt PASS, đã chạy lại Rank và Tournament trên cùng
bundle server `qa1227-f6-orderfix-package-r2.tar.gz` (SHA-256
`6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`), client
100 ms `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
VI, DB schema 19.

* `qa1222-ranked-current-r1`: Rank queue → bot room → Ready → trận thật →
  `175/180`, kết quả UI, logout/relaunch và sidecar giữ ELO `1000 → 983`,
  một history, không thưởng kép. Đây là **PASS_CORE / RELOGIN_PASS** cho một
  người chơi với bot trên hash hiện tại; chưa thay thế yêu cầu full multiplayer
  Rank thắng/thua nhiều người hoặc mùa/promotion.
* `qa1222-tournament-current-r1`: mở `TournamentElim695`, nhận `519`, vào
  trận hai stream, đặt bom, `175/180`, kết quả và thoát sạch. Đây là
  **PASS_CORE round-0** trên hash hiện tại; chưa đóng full QF/SF/Final,
  champion, reward và reconnect trên chính hash này.

Các kết quả trước ở hash khác không được kế thừa PASS; FAIL/BLOCKED lịch sử
vẫn giữ nguyên. Evidence mới nằm tại `local/runs/qa1222-ranked-current-r1/`
và `local/runs/qa1227-tournament-r4-schema19/runtime/` (events SHA-256
`72012fc5a592fd7b9ff19572192d9eb64b0ce75de029457b2bd91dcb117b2a5c`).

### CAPTAIN-SIX current bundle retry · 22/12/2026

`qa1222-captain-six-current-r1` chạy sáu client Wine thật trên cùng bundle
order-fix và fixture schema 19 hiện hành. Forest07 Captain 2v2v2 hoàn tất đúng
mục tiêu: hai đội trưởng bị loại, đội xanh thắng; sáu stream nhận result/panel,
DB ghi một match `complete/elimination`, sáu ledger đúng `100/30`, không thưởng
kép và toàn bộ client về sảnh. `CAPTAIN-SIX` **PASS** trong phạm vi hash này.
Report SHA-256 `10c956866c8c5016e26b729dfa4a75877fc969845bcdc5d2481383a6ccb67c23`
tại `local/runs/qa1222-captain-six-current-r1/qa_report.json`.

FAIL/BLOCKED lịch sử của Captain-SIX vẫn được giữ; kết quả này không suy rộng
sang Captain-SIX-CONTACT, Ready sớm, map khác hoặc client EN/KO.

### CAPTAIN-SIX-CONTACT current bundle retry · 22/12/2026

Lượt setup đầu `qa1222-captain-six-contact-current-r1` chỉ lỗi đường dẫn
fixture trước khi mở Wine và được giữ riêng. Retry `qa1222-captain-six-contact-current-r2`
chạy Forest07 Captain 2v2v2 thật trên cùng bundle/fixture: D bắt đội trưởng A,
thành viên đội đỏ E thử đặt sau khi đội trưởng đã mất và bị hủy đúng
`118 → 160`, không phát placement `159`; sau đó đội vàng mất đội trưởng,
hai captain death settle một lần, sáu result/receipt và payment khớp. Ca
`CAPTAIN-SIX-CONTACT` **PASS** trong phạm vi hash hiện tại.

Report SHA-256 `b5eb71b8bce4dd4225d00b8cbb5efdf73186bfdb18f5eeb74baa1dcf5dd515b9`
tại `local/runs/qa1222-captain-six-contact-current-r2/qa_report.json`. Giữ
raw setup error r1 và mọi FAIL/BLOCKED lịch sử; chưa suy rộng sang map khác,
EN/KO hoặc Ready sớm.

### CAPTAIN-SIX-IDLE current bundle retry · 22/12/2026

Setup r1 chỉ lỗi đường dẫn fixture trước runtime và được giữ riêng. Retry
`qa1222-captain-six-idle-current-r2` chạy Captain Forest07 sáu client thật;
chỉ hai captain bị loại, các ghế còn lại đứng yên, nhưng cả sáu client vẫn nhận
nhãn kết quả/thanh toán đúng và DB chỉ ghi một settlement. Ca
`CAPTAIN-SIX-IDLE` **PASS** trong phạm vi bundle hiện tại.

Report SHA-256 `26c012c8da60d86f618697f49b3afb25c25aa816d34f0020ee376099c3b9fb61`
tại `local/runs/qa1222-captain-six-idle-current-r2/qa_report.json`. Giữ raw
setup error r1 và các verdict lịch sử; chưa suy rộng sang map khác hoặc EN/KO.

### PVP-COLORS current bundle retry · 22/12/2026

`qa1222-pvp-colors-current-r1` chỉ lỗi fixture path trước runtime và được giữ
riêng. Retry `qa1222-pvp-colors-current-r2` chạy Forest07 PvP bốn màu trên
bundle hiện tại; thứ tự loại màu, UI anchors, action window, result/DB và
thanh toán đều khớp. `PVP-COLORS` **PASS** trong phạm vi hash này.

Report SHA-256 `169f074e13ba85e6a17e2ae039773a4b4d6ba5167984504a5cc5f6a305178fc0` tại
`local/runs/qa1222-pvp-colors-current-r2/qa_report.json`; raw r1 và các
FAIL/BLOCKED lịch sử vẫn giữ nguyên.

### CAPTAIN-COLORS current bundle retry · 22/12/2026

`qa1222-captain-colors-current-r1` chạy Captain Forest07 bốn màu trên bundle
hiện tại; đội xanh chỉ thắng sau khi đỏ, xanh dương và vàng bị loại. UI anchors,
action window, result và DB đều khớp. `CAPTAIN-COLORS` **PASS** trong phạm vi
hash hiện tại. Report SHA-256 `5776fa639b891bf5d5fc197f9f2d67fb97f02b899afa3919e778b11d6168d869` tại
`local/runs/qa1222-captain-colors-current-r1/qa_report.json`. Không suy rộng
sang các ca quit/drop hoặc map khác; FAIL/BLOCKED lịch sử vẫn giữ nguyên.

- 22/12/2026 — `qa1228-pvp-reteam-current-r1` và `qa1228-captain-reteam-current-r1` chạy trên cùng bundle order-fix hiện tại (server `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client 100 ms `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`, fixture schema 19 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`). `PVP-RETEAM` **PASS**: bốn client đổi màu khi đã Ready, reset Ready, chơi trọn trận và settlement/UI/DB khớp; report SHA-256 `a5d8ffb16258feaafb06167306fb42626f513d351715625b6192fe2767d145c2`. `CAPTAIN-RETEAM` **PASS** với cùng chuỗi và thêm Captain initialization; bốn result/receipt, đội thắng và DB khớp; report SHA-256 `8813c557648e7c2255c9239a49c81365a9a228ded21ab4c8791fb319e8955e2f`. Verdict chỉ áp dụng cho đúng hash này, không thay thế FAIL/BLOCKED lịch sử hoặc suy rộng sang map/ngôn ngữ khác.

- 22/12/2026 — `qa1228-pvp-rewards-current-r1` PASS trên bundle order-fix hiện tại (server `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`, fixture schema 19 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`). Hai trận Forest07 liên tiếp hoàn tất, mỗi trận có kết quả/receipt/thưởng đúng một lần, reset Ready và trở lại sảnh đúng; report SHA-256 `812671c23810ef7b9053c5f6bde39ef7227ed30a43dd1b7c4734447e7c6a2249`. Chỉ đóng ca PVP-REWARDS trên đúng hash, không suy rộng sang Rank hoặc mode khác.

- 22/12/2026 — `qa1228-boss-loss-host-current-r1` dùng bundle order-fix hiện tại và fixture `qa1222-result.json`; CATALOG PASS nhưng `BOSS-LOSS-HOST` **BLOCKED trước Wine** vì refs thiếu `preview_MonWarsBBR` (`need preview_MonWarsBBR; see monster456 in docs/qa/runner.md`). Đây là thiếu fixture/oracle, không phải FAIL gameplay; report SHA-256 `60db724858497237d8e3e812e554e1ba9c31a4ddecdbdcfe6cf9cf2d055cd13c`. Giữ BLOCKED lịch sử và chuyển sang ca độc lập.

- 22/12/2026 — `qa1228-pvp-four-drop-current-r1` **PASS** trên bundle order-fix hiện tại (server `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`, fixture schema 19 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`). Host drop giữa trận không kết thúc sớm; đồng đội còn lại hoàn tất, ba result/receipt và rejoin cùng phòng đúng; UI/action/DB khớp. Report SHA-256 `b86dfd393b1a0cde594e7657e3c34fba03f470f17b84c79d10a6c5cee3116e7c`.

- 22/12/2026 — `qa1228-captain-four-drop-current-r1` **PASS** trên bundle order-fix hiện tại (server `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`, fixture schema 19 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`). Captain rời giữa trận làm round kết thúc đúng, ba result/receipt và rejoin cùng phòng đúng; UI/action/DB khớp. Report SHA-256 `2ff078f9f5e212edf302da8243bf230d6b8fdb7b1f99c0bbe0146b3f2a8521a0`.

- 22/12/2026 — `qa1228-captain-transfer-drop-current-r1` **PASS** trên bundle order-fix hiện tại. Sau khi D hạ Captain A, host B rời ở rematch nhưng trận không kết thúc sớm khi D còn sống; rematch reset counter, kết quả/receipt và rejoin cùng phòng đúng. Report SHA-256 `ffeb1d8221e5727b2bdbdc96de1316b41473b57392d39d5ccfb46a631650e343` tại `local/runs/qa1228-captain-transfer-drop-current-r1/qa_report.json`.

- 22/12/2026 — `qa1228-captain-quit-current-r1` **PASS** trên bundle order-fix hiện tại. Captain host rời giữa trận trong khi đồng đội còn sống; round kết thúc đúng, ba result/receipt và trạng thái các client khớp. Report SHA-256 `271bed3fccf1fa6b8d1a5c3b49fca545cb148b096ed3e8d34afee771446144e8`.

- 22/12/2026 — `qa1228-item-shield-current-r1` trên bundle order-fix hiện tại đạt CATALOG nhưng dừng **FAIL harness/fixture-route** ở `native_tls_room_request 124` ngay sau khi vào trận; không có placement/pickup Khiên hợp lệ trong bundle nên chưa quan sát effect/charge/peer. Đây không phải FAIL gameplay và không kế thừa PASS Khiên ở hash khác. Report SHA-256 `3cb8de6a4b01b5ee3812944283ff7fcb7c5b9ec5407a56d4529341b023cec996`; giữ raw evidence và chuyển item có route đã được chứng minh.

- 22/12/2026 — `qa1228-item-scanner-current-r1` chạy trên bundle order-fix hiện tại: CATALOG PASS, nhưng **BLOCKED** vì client không phát pickup opcode 124 cho Scanner; không thể đánh giá local reveal/charge/peer. Đây là thiếu route/fixture, không phải PASS hay FAIL gameplay; report SHA-256 `7d123ee263ed1d9d8aac6f56401029ec76dc28039f1fed00a2c11516e8f5dc9d`. Giữ nguyên BLOCKED lịch sử và không tạo thêm biến thể item khi chưa có placement hợp lệ.

### Item fixture route closure on current order-fix bundle · 22/12/2026

Hai ca route item trước đó bị chặn/FAIL vì `Forest07.json` của bundle hiện tại có
`placements: []`; các report lịch sử vẫn giữ nguyên. Tôi tạo candidate QA-only từ
server archive hiện tại, không sửa source server/client: mỗi archive chỉ thay bản
sao `Forest07.json` và `Forest07.rules.json`, ghim placement tại `(x=1,y=11)` và
fixed floor đúng kind. Catalog của cả hai candidate vẫn PASS `373` map / `8.165`
stock; package verifier PASS.

* `qa1228-item-scanner-fixture-r5`: **ITEM-SCANNER-RUNTIME PASS** trên Wine thật.
  Scanner pickup `124`, use `kind=146`, ô mục tiêu cách hai tile đổi cục bộ,
  negative control cách ba tile không đổi, một charge và không có peer Scanner
  packet. Server bundle nguồn SHA-256
  `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, client
  `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, candidate
  archive SHA-256 `38b5cc90d0c8da35223ea41f548c8e7d6a0a88c885947a1b507862748701b72a`,
  report SHA-256 `42baa69fa44ed24204f2509c8a035311e609045a42cdb31c97968334010bc96a`.
* `qa1228-item-shield-fixture-r2`: **ITEM-SHIELD-BLOCK PASS** trên Wine thật.
  Fixed Shield kind `151` được nhặt, stream đầu bị chặn khi armed; sau expiry,
  stream thứ hai chết/settle bình thường, không disconnect. Candidate archive
  SHA-256 `0dc99c6953a4141fd9bc899e93d1ab90ffea363e73ef4f6e2db93f11e7a68f02`,
  report SHA-256 `50c2fe21098c4087d4c93fa3ec2dbebef1ed80e5ced6eee031611f7aff446a51`.

Candidate metadata nằm trong `local/runs/qa1228-item-forest07-fixtures-r3/` và
`...-r4/`; đây là bằng chứng fixture QA, không phải bundle phát hành và không
được suy rộng PASS sang SKU khác. Các lượt `qa1228-item-scanner-fixture-r1/r2`
(harness mode/pickup route) và `qa1228-item-shield-fixture-r1` (nhầm fixed kind
146) giữ nguyên raw FAIL/BLOCKED, không cộng vào verdict gameplay.

- 22/12/2026 — `qa1228-item-sensor-fixture-r1` chạy Sensor/La bàn trên candidate QA-only từ bundle order-fix hiện tại. Catalog `373/8.165` PASS; fixed kind `152` được nhặt và sáu activation `127/sub0` quan sát được. Ca giữ **BLOCKED** vì duration, expiry và peer-visible effect chưa có KR golden đủ để kết luận; không suy PASS từ packet. Report SHA-256 `884915a47a386cb369b7e2995cb90e2767382e615b67e615dbd0bf5db3f0186f`. Candidate archive SHA-256 `ccf5c105f6dc065b9613440a569345e97155cf59beb7378fcebaedadb3fe29cc`; metadata `local/runs/qa1228-item-forest07-fixtures-r5/sensor-metadata.json`. Giữ raw BLOCKED và chuyển ca cơ chế item độc lập.

- 22/12/2026 — `qa1228-item-bond-fixture-r1` chạy Bond/Trap trên candidate QA-only hiện tại, fixed kind `224` tại Forest07. Pickup/placement và activation được quan sát, nhưng trigger/effect/expiry/peer view/charge chưa có KR oracle đủ mạnh; ca giữ **BLOCKED**, không suy PASS từ packet. Report SHA-256 `284224cc3ed220b5d2c06f636a9700c84c1f56716b4afad5384bf2821ebb6d90`; archive candidate SHA-256 `ee738f06b3c5331969c8f14ef2a1cfff2737e4a0fa0f71ad67b7f8ee24ae6cf7`.
- 22/12/2026 — Item runtime follow-up (current Wine batch): `ITEM-DART-RUNTIME` **PASS** on archive `2c43e2baf05efd5261aa0784aa6e242fc7e938a07476e2ce553e723fa65e7436` (pickup, `127/sub0 kind=143`, projectile `138`, peer `172`), report `aed9598c434a2a74822a74b7506effbe14efc9868c15340b19938c1f65bd85c9`; `ITEM-SPRING-RUNTIME` **PASS** on archive `c57ee77ff4f7b568c0d693e42d4dcdcdebfb5e521f2db09ad5ebc7a72fa38c96` (pickup, `127/sub2`, peer `170`), report `0b09b30ad3bc5a65e6472a424f03df12e05e4817f582fe908d04d8d7c9c303b2`. `ITEM-DRILL-RUNTIME` **BLOCKED** because the client emitted no pickup `124` on the supplied r11 route, report `ba4461a5a398c79c817b20e028014c48f5d35eef579abc8e363ea8bd0e84d9fd`; `ITEM-REMOTE-BOMB-RUNTIME` **BLOCKED** for the same missing pickup route, report `dc1ec020a4b87eb89a5d8e527b4337df88464dc00a476f18a89899c48fb68ed8`. `ITEM-POTION-RUNTIME` r10 remains **FAIL infrastructure** before Wine: candidate archive `184d26f7004187927fe04fb7d3ce206afb76844779f9f78e7eb4ae903a9894b5` is F1-A and preflight rejects fixed kind `147`; report `70de23f10badf2396bbdd025709723c21997b643251f316699d61131bce454e9`. No gameplay verdict is inferred from Potion/Drill/RemoteBomb, historical FAIL/BLOCKED evidence is preserved, and the next queue moves to an independent route rather than repeating these fixtures blindly.
- 22/12/2026 — `qa1228-item-vehicle-r1` **PASS** trên Wine thật với archive `4ba0ab85c841367d053351fdba9599561d4b756062acbe2cc9ba9c1e8298c403` và DB schema 19 `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`: pickup Airship kind `40`, di chuyển/boost, hit đầu chỉ tháo xe, hit thứ hai chết theo luật thường, settlement và về sảnh. Report SHA-256 `2892da8e4d421cbe47df8b848eaef5d018b2fb4db5fae1163fadf8c86cc306d0`. Kết quả chỉ áp dụng cho cơ chế Vehicle và hash này; Nitro/Fuel vẫn là ca độc lập chưa kiểm.
- 22/12/2026 — `qa1228-item-needle-cookie07` giữ `ITEM-NEEDLE-SELF-RESCUE` **BLOCKED harness**: bundle hiện tại có fixed `Item/ItemNiddle` kind `145` trên Cookie07, nhưng runner item-start chỉ hỗ trợ map Forest07/CAhero119 và dừng với `item fixture requires Cookie07 room` trước gameplay. Report SHA-256 `73d3eda1da97e9886336d48b9dce92e4f8b9fbadb9de0f8e72744613d16917fa`. Không suy ra lỗi Needle và không đổi map/packet để ép ca chạy; cần bổ sung đường chọn Cookie07 có kiểm chứng trước khi retry.
- 22/12/2026 — `qa1228-boss-loss-host-r3` **PASS** trên bundle order-fix hiện tại, Wine hai client thật: host rời trong MonWarsBBR, guest tiếp tục hạ Boss → chuyển Golem → thua đúng, UI/action window và DB reward `0/30` khớp. Fixture DB riêng `qa1228-monster-loss-outfit-r1.sqlite` thêm đúng ba outfit monster456 cho player A; DB lịch sử không đổi. Server SHA-256 `6e9490c730df437b643dfd870c9a49218e99f58247195ef3fbee338c63972bd`, DB SHA-256 `be1cd651674f0c4ee572d91524c85e8b7864c0e4cf60f35b45648063ebad2087`, refs SHA-256 `b95601c6388572ea176d883623691751897360c46f8c29b5116d99e34d55c2ef`, report `6018b3f2a3b162e0d900171139e9bee466d873f10724fb9cbd3764335ac8fbd7`.
- 22/12/2026 — Đối xứng `qa1228-boss-loss-guest-r1` **PASS** trên cùng bundle/fixture: guest rời, host tiếp tục hạ Boss → Golem và thua đúng; UI/action window, chuyển stream và DB reward `30/0` khớp. Report SHA-256 `2b17df10c69f6f88f515d76e2903c37b42e5cb6b1b2ba940cd8b5ade34380821`.
- 22/12/2026 — `qa1222-boss-quit-current-r2` chạy hai client Wine thật trên cùng bundle order-fix 100 ms và fixture `qa1228-monster-loss-outfit-r1`: `BOSS-HOST-QUIT` và `BOSS-GUEST-QUIT` đều **PASS**. Mỗi hướng thoát được kiểm sau một hit Boss, hai hit tiếp theo từ cùng vị trí, HP/stream/action window không lệch và không phát thưởng sai; CATALOG `373/8.165` PASS. Report SHA-256 `3d63f9e682ed5e302c68cff730f20ab8ed0e78e05cd9dff2cbfd165c1a40bd96`. Lượt r1 bị BLOCKED do khóa harness lồng nhau được giữ nguyên; verdict mới chỉ áp dụng cho đúng hash bundle/client/fixture, không thay thế FAIL/BLOCKED lịch sử.
- 22/12/2026 — `qa1222-golem-quit-current-r2` chạy hai client Wine thật với cùng bundle/fixture: `GOLEM-HOST-QUIT` và `GOLEM-GUEST-QUIT` đều **PASS**. Mỗi hướng thoát vẫn cho người còn lại đặt bom và thua đúng, không biến thành PvP victory, không thưởng trùng; UI/action window và DB khớp. Report SHA-256 `9e7e86f6e4ca67ef0836e6be880368ada24410fb57775c58d46e2db6b34ca038`. Lượt r1 chỉ lỗi đường dẫn fixture trước Wine và được giữ riêng.
- 22/12/2026 — `qa1222-boss-exit-current-r1` đóng `BOSS-EXIT-ROSTER` **PASS**: guest đã rời ở Boss không tái xuất trên MonGolem01; stream, UI và DB khớp. `BOSS-EXIT-HOST` giữ **BLOCKED harness** vì host không trở về đúng control position trước bước xác nhận; không quy thành lỗi gameplay. Report SHA-256 `d48f6dcb75f7a27294ed8d3f9bc08914016f1ecc4abbb2a0c67661216494a909`; raw evidence vẫn giữ tại run.
- 22/12/2026 — `qa1222-boss-defeat-current-r1` **PASS** trên Wine hai client: cả hai hạ xong Boss, chuyển sang Golem, đặt bom tách vị trí, nhận HELP/loss panel và settlement đúng một lần. Report SHA-256 `6b7c917b4a4c9a89a0bef0b389e0f4ec0a39e29973da7ddea5e79084146e521c`.
- 22/12/2026 — `qa1222-golem-defeat-current-r1` **PASS** trên Wine hai client: cả hai đặt bom tách vị trí ở MonGolem01, tự thua đúng, không tạo PvP draw hay thưởng trùng; HELP/loss panel, settlement và về sảnh khớp. Report SHA-256 `4f72f9fade8b8372aa825fe4b198805a2d4482e2358dd647fd0673aa49e8badd`.
- 22/12/2026 — `qa1222-golem-lane-current-r1` **PASS** cho cả `GOLEM-LANE-HOST` và `GOLEM-LANE-GUEST`: sau một lần loại bỏ, chỉ Golem còn sống được chuyển đúng phía; mỗi hướng rời vẫn cho người còn lại đặt bom và thua, handover/settlement khớp. Report SHA-256 `8d1521af420eb488d6e95480be1838ea452501a94bf4312ba10e747ffb8c55f8`.
- 22/12/2026 — `qa1222-monster-defeat-current-r1` **PASS** cho `PEN-DEFEAT` và `SEAL-DEFEAT`: hai client chơi trọn nhánh thua trên MonPen01/MonSeal01, HELP/loss panel, settlement một lần và về sảnh khớp; không có draw hay thưởng trùng. Report SHA-256 `528ccd9614bad153550b909902201bfb0e9c91ab4ce98c86fa57578d6acf5672`.
- 22/12/2026 — `qa1222-turtle-defeat-current-r1` **PASS**: hai client MonTurtle01 cùng đặt bom tách vị trí, nhận HELP/loss panel, settlement một lần và về sảnh đúng; không draw/thưởng trùng. Report SHA-256 `969532556d54277bcb9640bde6b0e7e02cd5a0256bcd953c540369eca356cda5`.
- 22/12/2026 — `qa1222-boss-timeout-current-r1` **PASS**: hai client để hết đồng hồ Boss, nhận loss/result, settlement đúng một lần và về sảnh; UI/action window/DB khớp. Report SHA-256 `af608713b83889bd8368530be41fb2c82bea1839e545ee3d66f246be7e66a1f7`.
- 22/12/2026 — `qa1222-monster-first-current-r1` **PASS**: picker Monster mở đúng danh sách và hiển thị Pen cùng Seal khi chọn lần lượt; UI/action window/DB khớp trên bundle hiện tại. Report SHA-256 `b6b35403e691f3b8f936446a88cc33c5d101e9a7cf2561a9161f7c3efdfd43ce`.
- 22/12/2026 — `qa1222-monster-win-current-r1` **PASS** cho cả `GOLEM-WIN` và `BOSS-WIN`: hai client hoàn tất mục tiêu MonGolem01, và chuỗi MonWarsBBR → MonGolem01; PERFECT/victory panels, payout/DB và lobby return đều khớp. Report SHA-256 `83a5b6326032b4c6a36956fcf902cec9cc1b7697855abdab055fe5c6e3b4b7d0`.
- 22/12/2026 — `qa1222-golem-sync-current-r1` **PASS**: hai client đồng bộ chuyển động Golem, relay state, lobby return và DB; không có lệch stream trong phiên. Report SHA-256 `8d4b6d5297a92e86d2fd7835b44df98bf9fc3bb8213ffbee4a732422b930dd0a`.
- 22/12/2026 — `qa1222-pve-boss-current-r1` **PASS**: PvE Boss ghi nhận đủ 10 hit, HP/phase packets `205→600→198`, chuyển Golem và đồng bộ hai client; report SHA-256 `7d411ed8bc3b8c7c7c0e49a2baaa73fa2a7680c2e04e1176ed3231abc5b5b938`.
- 22/12/2026 — `qa1222-pve-mobs-current-r1` giữ **BLOCKED/route** vì người chơi bị loại khi còn 12/18 Golem; raw report `3f1e0dad670fccc7e5c6f4f797a6a1c1f8750512a37784bfd235cd6298b22f45` không dùng để chấm gameplay. Retry giới hạn `qa1222-pve-mobs-current-r2` **PASS**: spawn/AI, damage sync, nhánh loss và win semantics đều hoàn tất trên hai client; report SHA-256 `d3e0dbf215673c2bc2bb8117b61aac5c8ca20a995dc39bc2b1a17ff077735cb5`.
- 22/12/2026 — Bounded Rank/Tournament probes dùng recipe hiện hữu trên client VI `a94eb884…`, pack `0226419340…`, server order-fix `6e9490c7…`: Rank ghi nhận queue/room/trận, `175`, sidecar rating/history và relogin (`local/runs/qa1227-ranked-r4/runtime/`), nhưng giữ **PASS_CANDIDATE** vì chỉ một người + bot, chưa chứng minh `180`, full multiplayer hoặc season. Tournament round-0 ghi nhận room → `175` → `180`, result UI và return (`local/runs/qa1227-tournament-r4-schema19/runtime/`, events SHA-256 `b301eb704a7482a40974b54029da75c6d67c855caa1697f8d2b73c8fae3ddf4a`); giữ **PASS_CORE_CANDIDATE**, chưa đóng full bracket/reward/reconnect.
- 22/12/2026 — `qa1222-rescue-current-r1` giữ `PVP-RESCUE` **BLOCKED** vì fixture thiếu `normal_hud` và `CAPTAIN-RESCUE` **BLOCKED** vì thiếu `captain_hud`; cả hai dừng trước gameplay, không suy lỗi cứu đồng đội. Report SHA-256 `1efda5eefd64b6ba0835e797d0e3855064acdebe5338554f9d61609de8de7b51`; cần bổ sung refs package-matched trước khi retry.
- 22/12/2026 — `qa1222-pvp-contact-current-r1` cũng **BLOCKED trước gameplay** do thiếu `normal_hud`; không kết luận luật credit KILL. Report SHA-256 `329beae1dc9c7c190fdcccc39201a5ea6590f7ab4ab91f6fc72d4a50699874bc`; gộp việc bổ sung ref với nhóm rescue, không tạo thêm retry mù.
- 22/12/2026 — `qa1222-rescue-current-r3` dùng fixture refs package-matched `four782-refs.json` (fixture SHA-256 `dc8987a024e0c82b08d033e602f4606636458f8d0f765572aa03d4056b662c29`) và đóng cả `PVP-CONTACT`, `PVP-RESCUE`, `CAPTAIN-RESCUE` **PASS** trên Wine thật. KILL/SAVE credit, điều kiện round tiếp tục, captain rescue, result/receipt/payment và DB khớp; report SHA-256 `12074520e9bbcab67e95f758dc32552210afba846ad90970fff9b9aeb956ddbb`. Giữ raw blocker r1 và preflight r2, không cộng trùng.
- 22/12/2026 — `qa1222-pvp-draw-current-r1` **PASS** trên Wine thật: hai phía cùng bị loại, panel HÒA và settlement/payment mỗi người đúng một lần, sau đó về sảnh. Report SHA-256 `ec52d949f8ecdff711c2930512a625e7b24df05bce2cf709bb9deafec45be115`.

### QA handoff checkpoint · 22/12/2026 20:15 JST

Đã đối chiếu checkout và evidence hiện tại. Verdict QA mới nhất được ghi trong
file này là `qa1222-pvp-draw-current-r1`, commit `87ac2bb2` (15:26 JST). Sau
commit đó chưa có verdict runtime mới được ghi nhận. Branch đang kiểm tra là
`qa/f6-festa-runtime-1220`; worktree còn thay đổi chưa commit tại
`rust/crates/kr-service/src/ingame_tls.rs`,
`rust/crates/kr-service/src/ingame_tls/tests.rs`, `tools/qa/four.py`,
`tools/qa/wine.py`, cùng các thư mục chưa theo dõi `9/` và `research/`.
Session tiếp theo phải giữ nguyên các thay đổi này, kiểm tra job/Wine đang chạy
trước khi chỉnh sửa và không dùng chúng làm PASS khi chưa có report/hash.

F6-12 CCFesta vẫn là **PASS (offline adapter)** theo commit `e940e213` đã được
ghi nhận ở phần F6-12; evidence vote/relogin và giới hạn client KR nguyên bản
được giữ nguyên. Ưu tiên tiếp theo vẫn là runtime multiplayer còn thiếu trên
bundle order-fix/100 ms hiện hành (full Rank, Tournament bracket/reward/
reconnect, mode/map/lifecycle còn mở), sau đó mới mở rộng Shop/item. Các
FAIL/BLOCKED lịch sử không bị xóa hoặc kế thừa PASS. Đây là checkpoint trạng
thái, không thay đổi chính sách coverage hay tạo verdict mới.

### Ranked full multiplayer follow-up · 22/12/2026

Build QA cho ba mục sau và Forest02: HEAD `db8d467006e186fed0837fc8300591252b15c65a`,
server `6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd`,
client archive `1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`.
Ranked r5 DB `c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`,
fixture nhúng trong probe SHA `05f9c38362987b08ea487ff7ca9f9cf2b646e3cffd2595777c15a8f1d0e05c7e`,
refs `3bef5230b5c7468edebca16b0856a3f7b402c484ae64d1de931b330ba623e027`.

Giữ nguyên `PASS_CORE / RELOGIN_PASS` của `qa1222-ranked-current-r1` cho một người
với bot. Các probe `qa1222-ranked-multiplayer-current-r1..r3` chỉ mở chi tiết hoặc
chọn ô nhưng chưa bấm đúng nút bắt đầu; raw evidence không bị xóa. `r4` đã chọn ô
và bấm sai vùng nút, được giữ riêng như harness probe. Retry `qa1222-ranked-multiplayer-current-r5`
chạy hai Wine client A/B thật trên cùng fixture schema 19 và bundle order-fix hiện
hành: client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
pack `0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`.

Hai client chọn ô 1 và bấm Start. Log ghi 4 dispatch `672` (subtype `4294967295`,
bao gồm thao tác mở bảng; không xác định số Start riêng),
nhưng không có `native_tls_f6_target519_delivery`/room setup; ảnh cuối A trở lại bảng Rank, DB sidecar vẫn `ELO=1000`, history rỗng. Ca giữ **BLOCKED
(P0 integration)**: queue/packet start đã vào server nhưng human pair chưa có room
host/`S→C 519`; chưa đánh giá thắng/thua, result, settlement hay relogin của trận
multiplayer và không được nâng PASS từ đây. Evidence raw tại
`local/runs/qa1222-ranked-multiplayer-current-r5/runtime/` (events SHA-256
`0fce660367d6e2a7ada66532b84cb823ee85e28926aecd83fe1ad4cfdbdc9352`, probe
`96ee942eb7ac33e2c1ac5bdb4b259c865d5e356cb3b958e143614b7ba00fb78c`). Bước kế
tiếp là bổ sung đường host/target room cho human pair, rồi chạy lại đúng ca gốc và
regression thắng/thua; trong lúc đó tiếp tục Tournament bracket hoặc P0 runtime độc lập.

### CAPTAIN-STALEMATE current bundle retry · 22/12/2026

`qa1222-captain-stalemate-current-r1` chạy hai client Wine thật trên bundle
order-fix hiện hành, client `a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`,
fixture schema 19 `dc8987a024e0c82b08d033e602f4606636458f8d0f765572aa03d4056b662c29`.
DB `be1cd651674f0c4ee572d91524c85e8b7864c0e4cf60f35b45648063ebad2087`.
Forest07 Captain giữ clock 120 giây ở cả hai HUD, clock-final xuất hiện trước timeout,
cả hai phía nhận nhãn HÒA, stream `196 → 175 → 180`, DB ghi một match
`complete/timeout` và hai ledger `50/50`, rồi cùng trở về phòng. Ca
`CAPTAIN-STALEMATE` **PASS** trong phạm vi hash này.

Report SHA-256 `329347f9c0b9138af3ada46978ed0b269eef7d71340300682bc611acfe25b938`
tại `local/runs/qa1222-captain-stalemate-current-r1/qa_report.json`; events SHA-256
`533a90604b90e9ab405715114377a2e7dde90704f3d9eaf5c5ead77377f3d6aa`. Các
FAIL/BLOCKED lịch sử vẫn giữ nguyên và kết quả không suy rộng sang map hoặc ngôn
ngữ khác. Tiếp theo chạy P0 `PVP-FOREST12` và `CAPTAIN-FOREST12` trên cùng
bundle/fixture hiện hành.

### Forest12 multiplayer current bundle retry · 22/12/2026

`qa1228-forest12-current-r1` chạy bốn client Wine thật trên bundle order-fix hiện
hành `6e9490c730df437b643dfd870c9a49218e99f58247195ef3f5bee338c63972bd`, client
`1cec7ae31b8e40b11196de24a505eea39c5ba334fe06794ba9aaa361e98970a8`, fixture
DB `ec329ee21157893c2708f9d32b72ac376689eabb02791903296fab9f1b064eed`,
schema 19 `471bb6b791c2d674d2b5b6937198f8785ad89df4052c9a08a471d53e4b5f78d4`.

- `PVP-FOREST12` **PASS**: Forest12 2v2 loại đúng hai người đỏ; một match
  `complete/elimination`, bốn result/receipt, DB ledger thắng `100/100` và thua
  `30/30`, visual result anchors đầy đủ. Settlement SHA-256
  `28615c273853acced72ae21974f9b2b7dabb67a40c1d9b816eeb0a00965bd7da`.
- `CAPTAIN-FOREST12` **PASS**: Captain HUD đủ bốn phía, đội đỏ (0) thắng,
  đội xanh (5) thua; một match `complete/elimination`, bốn result/receipt
  và ledger `100/100` đối với đỏ, `30/30` đối với xanh, visual anchors đầy đủ.
  Settlement SHA-256 `785e4f3fc103d34d50deca57ca6b8398cd57f1eb4cdddf33bbf58ca234009931`.

Report SHA-256 `7a7f5b55fd5a413ecc58d27862f787becaf856a8b023bdf16cbe313151f45cbb`
tại `local/runs/qa1228-forest12-current-r1/qa_report.json`; events lần lượt
`8b59675e457bc67bedd714cb15eb668d8220af914f249bf13c2c539de95b20b2` và
`3861aded1e6adaa0a25c11e50e1e5fbae922c629db0ed56ae05662887d2399e5`. Verdict
chỉ áp dụng cho đúng hash này; FAIL/BLOCKED lịch sử không bị ghi đè và không suy
rộng sang map/ngôn ngữ khác.

### Forest02 multiplayer current bundle retry · 22/12/2026

Cùng build, client, DB và fixture như Forest12. Hai ca tự động P0 đã chạy
trong `local/runs/qa1228-forest02-current-r1/`, report SHA-256
`d028b262d3c9ccb8f28ae51665cdd83a0b43708a5b9f7f3ff79de01764daaad1`.
Cả bốn client có result, receipt và về lobby. DB: hai match
`complete/elimination`, mỗi trận bốn dòng ledger thắng `100/100`, thua `30/30`.

- `PVP-FOREST02` **PASS**: xanh thắng (match 3), settlement
  `3061fbc767a5570f958d6ea35131f315f628cb26acd88a518136e033ca5b6580`.
- `CAPTAIN-FOREST02` **PASS**: đỏ thắng (match 4), settlement
  `1a89bcaa3a5a6dbc33f1e3516dfaca82729128664b33432519aa071f6b68afd4`.

Đợt này: P0 tự động 4 PASS (Forest02/12), 1 probe Ranked BLOCKED; P1
tự động 1 PASS (Captain hòa); không chạy P2. Không suy rộng sang relogin
hoặc bản sửa Ranked. Kế tiếp: retry cặp Ranked, rồi Tournament full bracket.

### RANKED-SUPER · hai người thật, Tomb12 · 22/12/2026

Cùng client VI, pack, DB schema 19 và refs với r5 ở trên. Gói QA dựng
từ `db8d4670` trong worktree riêng, thay hai binary server và kiểm manifest;
không kế thừa verdict của order-fix. Thư mục bằng chứng:
`local/runs/qa1222-rankpair-<lượt>/runtime/`; fixture nằm trong probe riêng
`local/runs/qa1222-rankpair-<lượt>.py` (SHA bên dưới). Ảnh, packet,
snapshot trước/sau và log gắn từng lượt, không cộng dồn giữa hai gói.

- v1 server `0d48ac959dbefc6f00c3a5fcfcd5541d479e200e9541e5f24233d0758e588a33`.
  `v1-r1` (probe `7aaedee7a1caf4d329f22dabc1b306ac4a0de762ae5e0b169c5e150cf2351ad2`):
  đã có hai `519 → 82 → setup` cùng phòng nhưng hai bên đều đỏ, client
  đổi map sang Forest07 qua `96`. **FAIL** setup đội/map; events-closed
  `6a14e07ba4dd9e3f19f1224739563221a96c986bf0554cc0369685c99ad03858`.
- `v1-r2` (probe `5abf4a1b4093bb2f150742b50e802081c7bf37d7f2426309392dba52a4b7fc16`):
  B đổi đội thủ công, Forest07 có hai chuỗi `196 → 175 → 180`, ELO
  1016/984. **BLOCKED** ảnh result/relogin: ảnh overlay sau panel, tìm
  cửa sổ X quá 4 giây. Settlement
  `2b542c824ac0f376e72d4907619b3ab99d69dbe1f1e6c1a0d2c138f9b544117e`.
  Runner thử lại riêng thao tác tìm cửa sổ trong deadline cũ và lấy mẫu
  hai panel đồng thời sau `175`.
- v2 server `d4bb140f279fcd72d8c5f5987188c7d7cda2ffb714b708eeea79f921c65b850a`.
  CATALOG `qa1222-rankpair-catalog-v2` PASS 373 hình học/8.165 dòng.
  Phòng riêng gắn hai kết nối; người vào trước làm host, khách xanh.
  Giữ map của queue, không lấy kết quả phòng khác để tính ELO cặp này.

**P0 PASS giới hạn hai người thật Tomb12 trên v2**, hai chiều độc lập,
mỗi lượt DB mới từ cùng fixture. Hai đích `519` cùng (1,1), hai `82`,
setup, ready, `121`, mỗi luồng `196 → 175 → 180` và return. Ảnh
`*-panel-6-*.png` hai phía: PERFECT!!/THUA!! khớp slot và vàng 100/30.
DB match 3 `complete/elimination`, EXP/vàng 100/100 và 30/30, thêm
500/150 Lucci Ranked, đúng hai dòng `cajjang_672` cùng match 1000. Sau
relaunch hai client mở lại bảng Rank; snapshot settlement và relogin trùng
SHA. Không suy ra ELO hiển thị bằng số trên UI, promotion, mùa hay map khác.

| Lượt | SHA-256 probe | SHA-256 events-closed | SHA-256 settlement = relogin |
|---|---|---|---|
| v2-r1 host A thắng 1016/984 | `5b95a52fbc5e2a4449a367171171c12083d2475496362918d6f6bb433c6b0070` | `65dc427cdf391ffb77874fe41deda26ed448985f5f8ce1b57d5e756ccc58c240` | `7753cb9ec55a2289a5b7447c9013be8d597d6e33187ff119d40d2f29fec64f2d` |
| v2-r2 guest B thắng 984/1016 | `cec96bc607d4157af4b2bdcf35591c3985f0cc825816e44c3af3686dcb0f3aa6` | `c7fcfc7e23ab41ba314c31b6f80d0e3d4d67664ca7aea81ac1a3152cf8148454` | `889c0b475d67c87b2d6eff35f0693368e1b5440d42098484a9e7d74ad6c05a67` |

Replay semantic: `PYTHONPATH=tools python3 -m qa.ranked local/runs/qa1222-rankpair-v2-r1/runtime Tomb12`
(cũng chạy r2). Hai probe tự động riêng, chưa chuyển registry manual thành
PASS tự động. Kiểm âm sai phòng, trùng history, thiếu 180, thiếu thưởng,
đổi số dư khi relogin đều bị từ chối. Công cụ `f68089bf`; không đổi P1/P2.

Source Ranked v2 `17a2d80e` trên `fix/rank-pair-1222`. Regression
`qa1222-rankbot-v2-r1` trên cùng gói/client/DB/refs: probe
`c751d5d7f4304d9a9d8e6454de7d983979e3a5f68a4a8fc8f4fb0f077f62d49e`.
**PASS core + relogin phía người chơi**, không nâng visual/bot receipt:
hai `175`, một `180` ở luồng người chơi; mở lại lobby, sidecar một dòng
thua `1000 → 983`. Events-closed
`c79361bb19e9b500451898993d250fe1415b0642c10a063b1fdbf14c1bbae3a0`,
rank-sidecar-after `f1a180fa2ab05d02efa03650aee2beacdfc666db4697d522dc76bf2e46c2e675`.

### Tournament room-binding regression · 22/12/2026

Control trước sửa đã tái hiện lỗi: mở Cup nhận `519` ở room `(1,1)`, rời
phòng, chơi PvP thường ở room `(2,2)`, nhưng `round_stage` đổi `0→1` do
`175` được gửi vào bracket cũ. Raw control giữ tại
`local/runs/qa1222-cup-control-v2-r2/runtime/`.

Bản sửa branch `fix/rank-pair-1222` commits `b256158b` và `87bbabbd` lưu
`(player,tournament,round,public room key)` cho mỗi bot round và truyền
`Session::public_room_key()` vào settlement. Regression Rust
`tournament_result_from_unrelated_room_does_not_advance_bracket` PASS.
Control Wine sau sửa trên server archive SHA
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`:
Cup room `(1,1)` nhận `519`; PvP thường room `(2,2)` hoàn tất
`175/180`; `round_stage` giữ `0`, không advance. Evidence
`local/runs/qa1222-cup-control-v4-r1/runtime/`, `before-leave.json` và
`after-pvp.json` cùng chứng minh. Đây là blocker sai-room đã giải quyết,
chưa phải full-bracket PASS trên candidate mới; cần chạy lại QF/SF/Final và
champion/reconnect trên archive này.

### Tournament room-binding full-chain follow-up · 23/12/2026

`qa1223-tournament-bind-r1` chạy Wine thật trên archive room-binding `local/runs/qa1222-tournament-bind-v2.tar.gz` (SHA-256 `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`), client/package/DB/refs được ghim trong `runtime/build.json` và `qa_report.json`. Hai client thật cùng room Cup, ba lượt đã thu đủ `196 → 175 → 180` trên ba stream (hai người + bot), cùng `matches` `complete/elimination` và snapshot relaunch không đổi. Tuy nhiên sidecar `accounts.sqlite.f6_ranked.sqlite` kết thúc `round_stage=1`, `player_id=2 eliminated=true`, `champion_name=NULL`, `rewarded=0`; ảnh result/oracle hiện chưa xác định đúng quan hệ thắng/thua giữa người thật và bot. Ca `TOURNAMENT-BRACKET` giữ **BLOCKED (harness/fixture role mapping)**, không quy lỗi gameplay và không nâng PASS từ packet/room riêng lẻ. Evidence: `local/runs/qa1223-tournament-bind-r1/runtime/result.json` (SHA-256 `9e86f18c11d68b32ca91a4e929b677b73fe631d99ca0ddc14662b53488be9086`), `events.json` (SHA-256 `97f917b9e9099aadb7f3a64d6dc7bf12b33bf9616e061ac4cea42a8ae2aca3a7`), report (SHA-256 `66b7eeea799244b57d34c4523ac41c5dd25819a93967af1e01490572be36d462`). Bước kế tiếp là probe bounded một vòng với `match_players` và sidecar snapshot trước/sau để xác định role mapping, rồi mới chạy lại full bracket; các FAIL/BLOCKED lịch sử vẫn giữ nguyên.


### GOLEM-HOLD current bundle · 23/12/2026

`qa1223-golem-hold-current-r1` chạy `GOLEM-HOLD` lần đầu trên server archive `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client `95d411566146a026d1d81bda3ef3a657be222588f985b1a276f79a55bbabf9b3`, DB `62215e10ea7d4597159f6e30cdd2ee84d0919933735e60ed2d30c24cdf5c80e8`, fixture `8abcf528b4e36d60423e89d25a2ba004f15718db9abb9230736fa0c6e67ab1ab`, refs `b95601c6388572ea176d883623691751897360c46f8c29b5116d99e34d55c2ef`. Wine thật ghi placement dùng chung khi giữ Space, không lặp packet ngoài oracle; nhả Space rồi đặt lại thành công, DB/match lifecycle hợp lệ. `GOLEM-HOLD` nâng **PASS** trong đúng hash này. Report SHA-256 `22c240d1e4b751d0c08f5e45f9dfd7dfd26f3dfdd3c39c16b5d540d31a23304c`, events SHA-256 `30231f22fe3bcca95dcbcbab67510c289883fc085a59bfe1e453c30b73c1cd06`. Lịch sử FAIL khác hash vẫn giữ nguyên; chưa suy rộng sang map/ngôn ngữ khác.

### Tournament role mapping bounded probe · 23/12/2026

`qa1223-tournament-role-probe-r3` dùng lại archive `a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, pack
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`, DB
`c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`, refs
`3bef5230b5c7468edebca16b0856a3f7b402c484ae64d1de931b330ba623e027`. Wine thật
thu đủ `196 → 175 → 180` trên stream `4/8/10`; `match_players` xác định người
2 và 3 thua trận cuối, bot 4 thắng. Fixture không có bảng
`f6_tournament_records`, nên chưa thể xác minh `round_stage`, champion và
thưởng idempotent. Giữ `TOURNAMENT-BRACKET` **BLOCKED (oracle/schema)**, không
quy lỗi gameplay. Evidence: `runtime/after.json` SHA-256
`c54b64837b01f003534220cfcbae0370baac3353ad9de3b6ae995f2eac5d9fe3`,
`runtime/events.json` SHA-256
`7730629668833e3add643c29678e50157dbe4005323acc4dfe3658252418de65`, report
SHA-256 `a04dcdc9b458af97491f270477f8d849770239e488d4699cd017bbd7417d2503`.
Không chạy lại bounded route nếu chưa có schema/oracle mới; bước tiếp theo là
bổ sung fixture record rồi chạy full bracket. Kiểm kê vẫn 209 ID, 179 recipe,
176 PASS, 5 FAIL, 7 BLOCKED, 21 NOT TESTED, đã test 181.

### Tournament relaunch control r18 · 23/12/2026

`qa1230-tournament-full-current-r18` chạy lại bằng Wine thật trong namespace
`unshare -Urn`, server archive SHA-256
`a1354ff4f75aabce1cb9fc371f9316e996b82bd053175d4d879685aed4bc1f16`, client
`a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3`, pack
`0226419340b7c897a71cb329dde9d0794bffc0523c79c86290ff2a3a7589afd1`, DB
`c2c55f003dc5db65746a38106de1bde6edc5741ed73dbb4314f802f8e6e3d4c3`.
Sau khi relaunch cả hai client giữa mỗi vòng, ba vòng control đều thu
`196 → 175 → 180`, nhưng sidecar kết thúc `round_stage=1`,
`champion_name=NULL`, `rewarded=0`; route này thực tế quay vào phòng PvP
thường và không được tournament record nhận. Giữ `TOURNAMENT-BRACKET`
**BLOCKED fixture/route**, không nâng PASS từ packet hoặc ảnh result của phòng
thường. Evidence `result.json` SHA-256
`5610002ffdbb9e36918801251704612e0ace58537fb6dd85245b567181517ec2`,
`build.json` SHA-256 `64d3b56bdba729e7e4abcb928f8a9471ed90fad0d40e1714fc5be45ecead4290`,
raw tại `local/runs/qa1230-tournament-full-current-r18/`. Không lặp route này
cho tới khi có fixture/oracle tournament thật; chuyển công sức sang P0 độc lập
để tránh đốt thời gian vào retry không tăng coverage.

### WIN10-2K environment gate retry · 23/12/2026

Đã thử chạy lại `WIN10-2K` bằng VM thật qua `bg-run`
`qa-p0-win10-2k-current-r1` trên HEAD `39573487b8c185d601b2357e88c7039f23ef3f3c`.
Host có `/dev/kvm` và `/home/admin/boom/vm-base`, nhưng script dừng trước khi
khởi động VM vì thiếu base root
`local/research/codex/l1-release-preflight-r1/qemu-10-root`. Đây là
BLOCKED môi trường xác định, không phải lỗi client/gameplay; không tạo verdict
PASS từ artefact P529 có package hash lệch receipt. Report SHA-256
`6c5607897edcee8490aa7a986e322416b90e0114a6dd570fdc35cd589c16928d`, log
SHA-256 `bbc0c300a7279beaa1076ba04f9ad05c553a7ae57021ffabccab43d7a996889e`,
raw tại `local/runs/qa-p0-win10-2k-current-r1/`. Bước tiếp theo là cung cấp
đúng Windows base image rồi chạy lại một lượt; không lặp khi thiếu input này.
### Result rank death-state fix · 31/12/2026

Sửa lỗi kết quả `PERFECT` khi đồng đội bot hoặc người thật đã chết. Snapshot
`participants` chỉ giữ roster lúc bắt đầu trận, nên không được dùng để đọc trạng
thái chết; `Room::team_result_perfect` hiện đọc `members` hiện tại và coi bot như
người chơi bình thường. Các đường PvP/captain/F2 đều dùng cùng policy. PvE boss
co-op cũng truyền cờ này vào rank175: hạ boss khi có đồng đội chết là `WIN`, chỉ
`PERFECT` khi toàn đội còn sống. Test unit và serializer cho cả hai nhánh đã PASS;
chưa chạy Wine runtime mới.
