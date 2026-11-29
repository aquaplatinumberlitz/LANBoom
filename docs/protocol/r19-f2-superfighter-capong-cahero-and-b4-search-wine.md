# F2/B4: Wine r19 — `SuperFighter16:109` (`mode=18` 11B `Start121`), `CAPong01`, `CAhero01` (12 Họ F2 Sống) & `CustomMap` Tìm `268 sub=11→29` (`KR 00967`)

Lượt `r19` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r19` (`git_head`: `1b6b32930d9cf565fb058c627be21f2af7b9da74`,
đã merge `PR #973`–`#974`; SHA-256 `kr-service`:
`79d0f9dd3f1b503c31a7df0fa9c2faac7040d13f791257099a2520ac6b138dc7`), kiểm chứng sửa struct 11 byte `Start121` cho `SuperFighter` ([`p399`](f2-start121-superfighter-11b-and-custommap-search-re.md)), hai họ F2 mới (`CAPong01`, `CAhero01`) và kích hoạt tìm kiếm `검색` bằng phím `Return`.
Record JSON ở [r19-wine-probe.json](../evidence/content/r19-wine-probe.json).

---

## Run 1: `r19-f2-superfighter-m18-g109` (`SuperFighter16:109`, `--room-mode 18`, PASS — Họ PvP F2 Thứ 10)

Cờ chính: `--adapter f2f3-probe-r1 --maps SuperFighter16:25,Rabbit01:20 --table-game-type 109 --room-mode 18 --team-b-x 635 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `168` TCP frames (`180` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* CookieB chọn đội `[Xanh dương]` (`C→S 97 = 0x5f`), `Ready 110 → Start 104 → S→C 121` (`143B`, đã chèn đủ 11 byte `SUPERFIGHTER_START121_DEFAULT_EXTRA` sau `PR #974`).
* Cả hai client tải sạch vào sân `CGOSuperFighterFantastic` với HUD bảng điểm Xanh/Đỏ (`r1-arena-A`, `r1-mid-A`, `r1-end-A` tới đồng hồ `08:28`), đánh nhau với `118 → 159/158` (`3` lần/client), `S→C 170` (`KO CookieA`), **`0` opcode lạ bị giữ** và **`0` ngắt** (loại bỏ hoàn toàn lỗi `C→S 86` của `r17`).

---

## Run 2: `r19-f2-capong01` (`CAPong01`, PASS — Họ PvP F2 Thứ 11)

Cờ chính: `--adapter f2f3-probe-r1 --maps CAPong01:25,Rabbit01:20 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `171` TCP frames (`183` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* CookieB chọn đội (`C→S 97 = 0x59`), `104 → 121` (`126B`) vào đấu trường lưới neon Đỏ/Xanh `CAPong01` (`r1-arena-A`, `r1-mid-A`, `r1-end-A` tới `TIMER 01:28`).
* Giao tranh sống với `118 → 159/158` (`3` lần/client), `S→C 170` (`KO CookieA`), `C→S 266` (`12B`), **`0` opcode lạ bị giữ** và **`0` ngắt**.

---

## Run 3: `r19-f2-cahero01` (`CAhero01`, PASS — Họ PvP F2 Thứ 12)

Cờ chính: `--adapter f2f3-probe-r1 --maps CAhero01:25,Rabbit01:20 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `171` TCP frames (`183` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* CookieB chọn đội (`C→S 97 = 0x59`), `104 → 121` (`126B`) vào đấu trường `CAhero01` (`r1-arena-A`, `r1-mid-A` có `HELP!`, `r1-end-A` tới `TIMER 01:28`).
* Giao tranh sống với `118 → 159/158` (`4` lần/client), `S→C 170` (`KO CookieA`), `142` (`1` lần/client), `C→S 266` (`12B`), **`0` opcode lạ bị giữ** và **`0` ngắt**.
* Tổng số họ/mode PvP F2 đã xác minh sống tăng từ `9` lên **12 họ/mode**: `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`, `RescueET`, `Hamster`, `SnowyFields`, `SuperFighter`, `CAPong`, `CAhero`.

---

## Run 4: `r19-b4-custommap-search-return` (`Tomb12`, Gửi Tìm Kiếm Sống `C→S 268 sub=11 → S→C 666 sub=29`)

Cờ chính: `--maps Tomb12:25,Cookie07:20 --enable-b4-live-probe --b4-room-probe --diagnostic-identity-strings --skip-map0-select --only-first`.
Kết quả: `145` TCP frames (`155` normalized events), `namespace_exit: 0`, `scratch_removed: true`, `0` ngắt và `0` opcode lạ bị giữ.

* Sau khi mở tab `검색`, gõ `"a"` + nhấn `Return` (`0x005B5ED0 → 0x005B5F50 → 0x005A4BD0`), `CA.exe` phát sống **`C→S 268` (`mode=200`, `subtype=11`, `5B`, `body_hex=a569a5683b`)**, và `kr-service` trả **`S→C 666` (`subtype=29`, `4B`, `body_hex=a569a569`)** (phần tử thứ 4 trong chuỗi `268/666`: `9→27`, `14→33`, `10→28`, **`11→29`**) cùng Chat Sảnh `18→28` và Chat Phòng `18→28`.
