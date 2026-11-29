# F2/B4: Wine r13/r13b — Coloring01:149, Zombie04:243 và B4 CustomMap C→S 268 trên KR 00967

Lượt `r13` và `r13b` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r13`. Bundle build từ `dde449dbf4bb2e82d8ac0bfb8717f99d880b7828`
(đã merge `PR #955`–`#956`); SHA-256 `kr-service` là
`c195edfe3c72bab466fe0539996367b341112d80aa7108ecfc5a14912d1d9139`.
Record chi tiết ở [r13-wine-probe.json](../evidence/content/r13-wine-probe.json).
Quan sát chỉ ghi nhận hành vi runtime của client trên bundle local; không suy ra
authority hay chấp nhận giao dịch của server KR gốc.

## Run 1: `r13-f2-coloring-g149` (`Coloring01`, B2 Pass `C→S 97 team=5` → Live Arena)

Cờ chính: `--adapter f2f3-probe-r1`, `table_game_type=149`,
`enable_f2_special_mode_authority=true`, `--active-keys`.
Kết quả: `173` TCP frames (`185` normalized events), `namespace_exit: 0`,
`scratch_removed: true`.

* Sau sửa `p382` (`PR #956`), khi Guest B click chọn đội Xanh ở `Coloring01:149`
  (`C→S 97` `team=5`), `kr-wire` và `room::balanced_teams` (`{0, 5}`) chấp nhận sạch
  → phát `S→C 106/110` và khởi động `Start 121`.
* Trên arena (`r1-mid-A`), **CookieA (Đỏ) và CookieB (Xanh)** di chuyển và đặt bom sống
  trên bản đồ `Coloring01` với các gạch `<3>/<5>/<7>` suốt cửa sổ `25s` không ngắt
  (`C→S 118/127/142/167/190`, `S→C 158/159/170/582`, mọi kết thúc đều `native_stream_eof`).

## Run 2: `r13b-f2-zombie-g243` (`Zombie04`, B2 Single-Team `[A]` → Live Arena)

Cờ chính: `--adapter f2f3-probe-r1`, `table_game_type=243`,
`allow_coop_single_team_start=true`, `--coop-one-team`,
`enable_f2_special_mode_authority=true`, `--active-keys` (không gắn `--coop-mode 6` vì
`COOP_DIAGNOSTIC_ROOM_MODES` hiện chỉ cho phép `(14, 16, 17, 19, 22, 32, 33, 39)`).
Kết quả: `227` TCP frames (`239` normalized events), `namespace_exit: 0`,
`scratch_removed: true`.

* Trước đó ở `r13-f2-zombie-g243`, ảnh `r1-selected-A/B` xác nhận **`table_game_type=243` tự
  khóa toàn bộ nút chọn đội về `[A]` (`team=0`)** kèm dòng `[좀비TIP]`.
* Khi bật `--allow-coop-single-team-start --coop-one-team`, cả CookieA và CookieB cùng đội
  Đỏ vào trận `Zombie04` (`S→C 121`), đặt bom (`118`×4), di chuyển/nhặt (`127`×74, `142`×6,
  `158/159`×8, `170`×6, `582`×2) và dính bóng (`HELP!`) suốt `25s` không ngắt.

## Run 3: `r13b-b4-custommap268-chat-2` (`Tomb12`, B4 Opt-in `C→S 268` & Spinner Timing)

Cờ chính: `enable_b4_live_probe=true`, `b4_room_probe=true` (kế tiếp `r13-b4-custommap268-chat`
và `r13b-b4-custommap268-chat`).
Kết quả: `namespace_exit: 0`, `scratch_removed: true` ở cả 3 lượt.

* `p382` chấp nhận sạch `C→S 268` (`native_tls_b4_f7_observed {opcode: 268, bytes: 5}`)
  không còn ngắt `native_stage_guard`, cho phép phòng tiếp tục nhận `C→S 97`/`95` → `S→C 110`.
* Hộp thoại **`크리에이터 맵 리스트`** giữ màn chờ `"확인중"` kéo dài qua mốc `6.8s` khi
  chưa có `S→C 666` trả danh sách (`sub=0x13`, `0x5a5590`), rồi mới mở nút **`닫 기` `(796, 645)`**;
  do đó `Escape`/click trước lúc `"확인중"` tắt chưa đóng được dialog trước timeout `r1-start`.
