# F3/B4/B1: Wine r12 — Giao tranh F3 sống (MonGolem01 & MonSnowBear07), C→S 268 CustomMap và Shop B1 trên KR 00967

Lượt `r12` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với bundle
`f2f3-f4-probe-r12`. Bundle build từ `4de3c421ded976c7feaa0096afdbbe75c6d66afc`
(đã merge `PR #952`–`#954`); SHA-256 `kr-service` là
`0f623559c9e0e27d29ded1a347070148c10123ce8fcf4c89d7d61e4141d3893b`.
Record chi tiết ở [r12-wine-probe.json](../evidence/content/r12-wine-probe.json)
và đối chiếu RE tĩnh ở [f2f3f7-mode-gametype-and-team97-re.md](f2f3f7-mode-gametype-and-team97-re.md).
Quan sát chỉ ghi nhận hành vi runtime của client trên bundle local; không suy ra
authority hay chấp nhận giao dịch của server KR gốc.

## Run 1: `r12-f3-mongolem-combat` (`MonGolem01`, B3 Active Combat 25s Zero-Disconnect)

Cờ chính: `allow_coop_single_team_start=true`, `emit_f3_spawn_203_204=true`,
`diagnostic_coop_room_mode=14`, `table_game_type=108`, `--pass-c2s-132`, `--active-keys`.
Kết quả: `261` TCP frames (`273` normalized events), `namespace_exit: 0`,
`scratch_removed: true`, `tools/kr_f3_coop_probe_report.py --check` đạt.

* Sau sửa `p379` (`PR #954`), khi CookieA đặt bom (`C→S 118`) và dính bóng nước (`HELP!`),
  `CA.exe` phát `C→S 122` (`1` frame từ A) và **không còn ngắt stream hay rơi vào `tick()`**.
* Suốt cửa sổ `25s`, A phát `11` frame `C→S 132` (`room_io` relay sạch `12` `S→C 132` sang B
  và `1` tới A), kèm `S→C 203` (`1` mỗi bên), `S→C 204` (`1` mỗi bên) và `S→C 582` (`1` mỗi bên);
  toàn bộ kết thúc stream đều là `native_stream_eof` sạch.

## Run 2: `r12-b4-custommap-chat` (`Tomb12`, B4 F7 UI `크리에이터 맵 리스트` & `C→S 268`)

Cờ chính: `enable_b4_live_probe=true` (mặc định `Tomb12`).
Kết quả: container thoát sạch (`namespace_exit: 0`, `scratch_removed: true`).

* Click `Btn_CustomMap` tại `(795, 502)` (`1024x768`) mở đúng hộp thoại
  **`크리에이터 맵 리스트`** (`CCustomMapDlg` với 6 tab `새로운맵/페스타/베스트/좋아요/내컴퓨터/검색`).
* Host A phát `C→S 266` (`12B`: `96ca539596ca539596ca5395`, được xử lý sạch) rồi ngay sau đó phát
  **`C→S 268` (`5B`: `96ca53955a`)**, chạm `native_stage_guard opcode=268` nên ngắt stream A
  trước khi chuỗi Escape/chat chạy tiếp.

## Run 3: `f4-b1-shop-r12` (`Tomb12` → Sảnh → MyPage A / Shop B, `F4_SHOP_BROWSE_PROBE=1`)

Cờ chính: `F4A_ENABLE_ECONOMY=1`, `F4_ENABLE_SHOP_20_REPLY=1`,
`F4_ALLOW_SHOP_521_746=1`, `F4_ENABLE_B4_LIVE_PROBE=1`, `F4_SHOP_BROWSE_PROBE=1`.
Kết quả: `namespace_exit: 0`, `scratch_removed: true`, `O13_WINE_RUN_DONE`.

* Đóng popup Tùy chọn ở `(556, 608)` để lộ toàn cảnh Shop sạch với `루찌 80` và danh sách
  `"상품준비중"`; bấm biểu tượng ngôi sao `(556, 174)` chuyển sang tab `관심상품 : 0/40개`,
  bấm tiếp `(565, 206)` mở thông báo không có mục chọn.
* Chuỗi packet Shop/MyPage ghi nhận đầy đủ: `573 → 20 → 521 → 746 → 501 → 523 → 505`,
  `mypage 69` (`1`), `ui 38/548` (`1`), `lucci_135` (`4`), `544` (`9`), `549` (`6`),
  `744` (`9`), `745` (`9`), không có lỗi guard.

## Run 4: `r12-f3-snowbear-combat` (`MonSnowBear07`, B3 Active Combat 25s Zero-Disconnect)

Cờ chính: `allow_coop_single_team_start=true`, `emit_f3_spawn_203_204=true`,
`diagnostic_coop_room_mode=14`, `table_game_type=146`, `--pass-c2s-132`, `--active-keys`.
Kết quả: `258` TCP frames (`271` normalized events), `namespace_exit: 0`,
`scratch_removed: true`, `tools/kr_f3_coop_probe_report.py --check` đạt.

* Trên map render sống **4 quái chim cánh cụt đen (`MonSnowBear07`)**; cả CookieA và CookieB
  đều dính bóng tuyết (`HELP!`) trong giao tranh và **sống hết cửa sổ `25s` không ngắt**.
* Host A phát `5` frame `C→S 132` (`room_io` relay `6` `S→C 132` sang B và `1` tới A), cùng
  `S→C 203`/`204`/`582` (`1` mỗi bên) và `118`/`142`/`167`/`190` hai chiều sạch.
