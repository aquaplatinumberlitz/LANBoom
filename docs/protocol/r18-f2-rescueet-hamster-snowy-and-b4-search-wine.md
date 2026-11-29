# F2/B4: Wine r18 — `RescueET01:156` (`97 = 0x5b`), `Hamster01`, `SnowyFields01` (9 Họ F2 Sống) & Ô Tìm `검색` (`KR 00967`)

Lượt `r18` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r18` (`git_head`: `ba806d80af226d8a44148b27655851b6d116d652`,
đã merge `PR #970`–`#971`; SHA-256 `kr-service`:
`95f6a2fc94b80529e63e4f16ef3230054aa64ca57bc842c4aca03bd8f152cb1f`), kiểm chứng mở rộng `local_team97` team `1`/`7` ([`p396`](f2-team97-01389d10-01389d50-rescueet-re.md)), hai họ F2 mới sẵn sàng terrain và thao tác nhập chuỗi tìm kiếm `검색` `CustomMap`.
Record JSON ở [r18-wine-probe.json](../evidence/content/r18-wine-probe.json).

---

## Run 1: `r18-f2-rescueet01-g156` (`RescueET01`, `table_game_type=156`, PASS — Họ PvP F2 Thứ 7)

Cờ chính: `--adapter f2f3-probe-r1 --maps RescueET01:25,Rabbit01:20 --table-game-type 156 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `165` TCP frames (`177` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* CookieB chọn đội `[B]` phát **`C→S 97 = 0x5b`** (`team=1`, `bytes=1`), được server chấp nhận sau `PR #971`, mở khóa `Ready 110 → Start 104 → S→C 121` (`128B`) tiến vào đấu trường đài phun nước `RescueET01` (`r1-arena-A`).
* Cả hai client giao tranh hết `25s` (`r1-mid-A`, `r1-end-A` tới `TIMER 01:28`): đặt bom `118 → 159/158` (`3` lần/client), `S→C 170` (`subtype=17/19/21`, CookieA bị KO), `C→S 266` (`12B`), **`0` opcode lạ bị giữ** (chỉ opcode `15` ×6/client) và **`0` ngắt**.

---

## Run 2: `r18-f2-hamster01` (`Hamster01`, PASS — Họ PvP F2 Thứ 8)

Cờ chính: `--adapter f2f3-probe-r1 --maps Hamster01:25,Rabbit01:20 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `180` TCP frames (`192` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* CookieB đổi đội `C→S 97 = 0x59` (`team=3`), vào đấu trường hang chuột hoa anh đào `Hamster01` qua `104 → 121` (`127B`).
* Giao tranh sống với `118 → 159/158` (`3` lần/client), `S→C 170` (`HELP!` + KO `Skull -> CookieB` trong `r1-mid-A`/`r1-end-A` tới `TIMER 01:28`), `142` (`4` lần/client), `C→S 266` (`12B`), **`0` opcode lạ bị giữ** và **`0` ngắt**.

---

## Run 3: `r18-f2-snowyfields01` (`SnowyFields01`, PASS — Họ PvP F2 Thứ 9)

Cờ chính: `--adapter f2f3-probe-r1 --maps SnowyFields01:25,Rabbit01:20 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `167` TCP frames (`180` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* CookieB đổi đội `C→S 97 = 0x59` (`team=3`), vào đấu trường sông băng cầu gỗ `SnowyFields01` qua `104 → 121` (`131B`).
* Giao tranh sống hết `25s` với `118 → 159/158` (`2` lần/client), `S→C 170` (`HELP!` + KO `Skull -> CookieA` trong `r1-mid-A`/`r1-end-A` tới `TIMER 01:28`), `142` (`2` lần/client), `C→S 266` (`12B`), **`0` opcode lạ bị giữ** và **`0` ngắt**.
* Tổng số họ/mode PvP F2 đã xác minh sống tăng từ `6` lên **9 họ/mode**: `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`, `RescueET`, `Hamster`, `SnowyFields`.

---

## Run 4: `r18-b4-custommap-search-sub11` (`Tomb12`, Ô Tìm `검색` CustomMap)

Cờ chính: `--maps Tomb12:25,Cookie07:20 --enable-b4-live-probe --b4-room-probe --diagnostic-identity-strings --skip-map0-select --only-first`.
Kết quả: `142` TCP frames (`152` normalized events), `namespace_exit: 0`, `scratch_removed: true`, `0` ngắt và `0` opcode lạ bị giữ.

* Chat Sảnh `C→S 18 (9B) → S→C 28 (20B)`, 3 cặp tab CustomMap `C→S 268 → S→C 666` (`5B→9B`, `0B→4B`, `5B→9B`) và chat Phòng `18 (7B) → 28 (18B)` chạy sạch.
* Sau khi mở tab `검색` `(685, 180)`, thao tác click `(740, 227)` + gõ `"a"` + click kính lúp `(818, 227)` hiển thị `"a"` trong ô nhập ở `r1-custommap-search-res-A` và đóng hộp thoại an toàn; lần click với chuỗi 1 ký tự `"a"` chưa phát gói `C→S 268` thứ 4 (xem [RE `WM_KEYDOWN VK_RETURN` / nút `0x0F`](f2-start121-superfighter-11b-and-custommap-search-re.md)).
