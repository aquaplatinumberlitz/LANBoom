# F3/F2: Wine r11 — Relay C→S 132 sống, MonSnowBear07 và Coloring01 game_type=149 trên KR 00967

Lượt `r11` là bằng chứng `kr_runtime` từ `CA.exe` KR 00967 chạy Wine với bundle
`f2f3-f4-probe-r11`. Bundle build từ `748268459461dee718f45fab6a8d5ca90a25dbcc`
(đã merge `PR #950`–`#951`); SHA-256 `kr-service` là
`68a64d59164bc9d8bca67ecd16b645cab7cb42d92d3f2872ca96c11ac350dbc1`.
Record chi tiết ở [r11-wine-probe.json](../evidence/content/r11-wine-probe.json).
Quan sát chỉ ghi nhận hành vi runtime của client trên bundle local; không suy ra
authority hay chấp nhận giao dịch của server KR gốc.

## Run 1: `r11-f3-mongolem-relay` (`MonGolem01`, B3 Live 132 Relay & Combat Disconnect)

Cờ chính: `allow_coop_single_team_start=true`, `emit_f3_spawn_203_204=true`,
`diagnostic_coop_room_mode=14`, `table_game_type=108`, `--pass-c2s-132`, `--active-keys`.
Kết quả: `218` TCP frames (`227` normalized events), `namespace_exit: 0`,
`scratch_removed: true`, `tools/kr_f3_coop_probe_report.py --check` đạt.

* **Relay `C→S 132 → S→C 132` sống:** Host A phát `6` frame `C→S 132` (`1` frame `29B`
  `Kind0` và `5` frame `9B` `Kind1(9)`) đi qua proxy vào `kr-service`, và `room_io`
  relay sạch đủ `6` frame `S→C 132` (`29B` + `5x 9B`) sang Guest B mà không crash.
* **Nguyên nhân ngắt khi giao tranh:** Khi `--active-keys` điều khiển CookieA đặt bom
  (`C→S 118`) tại ô `(12, 1)` và dính bóng nước, `CA.exe` gửi `C→S 122` (`17B`,
  hex `6935ac6aa565a56896ca5391a596ca5395`; `BombReport122 { property: u32::MAX, row: 12,
  column: 1, reason: 4, auxiliary: u8::MAX, trailing: 0 }`). Do `MonGolem01` chưa có
  `bomb_cancellation_cells`, `room_io` trả lỗi `"map report122 disabled"` ngắt
  stream A (`stream_id=6`). `8s` sau, `coop_single_team_round_active` trả `false` khi
  `members.len() < 2`, khiến `room_io::tick` rơi vào `rank175_players` (yêu cầu
  `teams.len() >= 2`) và ngắt Guest B với `guard="room_poll", poll_stage="tick"`.

## Run 2: `r11-f3-snowbear-g146` (`MonSnowBear07`, B3 Clean 25s & Penguin Spawn)

Cờ chính: `allow_coop_single_team_start=true`, `emit_f3_spawn_203_204=true`,
`diagnostic_coop_room_mode=14`, `table_game_type=146`, `--pass-c2s-132`.
Kết quả: `177` TCP frames (`187` normalized events), `namespace_exit: 0`,
`scratch_removed: true`, `tools/kr_f3_coop_probe_report.py --check` đạt, **không ngắt
kết nối suốt cửa sổ `25s`**.

* Cả A và B nhận `S→C 203` (`selector=4`, `key=201`, `34B`) và `S→C 204` (`3B`).
* Trên map render sống **4 quái chim cánh cụt đen (`MonSnowBear07`)** (`r1-mid-A`).
* Host A phát `4` frame `C→S 132` mới (`9B`, hex `96ca62aca568a5685b`, `Kind1(1)`
  với `session_or_owner=12601, object_id=1`) và `kr-service` relay sạch `4` frame
  `S→C 132` sang Guest B.

## Run 3: `r11-f2-coloring-g149` (`Coloring01`, B4 F7 UI Discovery & C→S 97)

Cờ chính: `enable_f2_special_mode_authority=true`, `table_game_type=149`,
`--skip-map0-select`, `--active-keys`. Lượt kết thúc sạch container (`namespace_exit: 0`,
`scratch_removed: true`), dừng ở `r1-ready` do `room_request opcode=97`.

* Ảnh `CPrepareStage` (`r1-selected-B`) cho thấy `Coloring01` với `game_type=149` hiển
  thị **chỉ 2 nút chọn đội (Đỏ/Xanh)** và mở hai nút F7 CustomMap trong phòng:
  **`크리에이터 맵`** và **`오리지널 맵`**.
* Khi Guest B bấm nút đội Xanh `(723, 392)`, client gửi `C→S 97` (`1B`) bị `team97`
  từ chối (`!matches!(team, 0 | 3)`), làm đóng `stream_id=8`.
