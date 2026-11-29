# F4/F3: Wine r21 — B1 Shop Cache Readiness (`501` Skip, `521→64` / `746` / `523→231`) & B3 F3 PvE `MonSeal01:248` (`KR 00967`)

Lượt `r21` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r21` (`git_head`: `a93d39d6e4ee371a31d8c007be8f3b098f699409`,
đã merge `PR #976`–`#978`; SHA-256 `kr-service`:
`d0e5c81cf87608c5ada89bfef84166bf6d403bd847ab676c73327d09555ed05a`), kiểm chứng đường catalog Shop (`p403`/`p404`) và mở rộng B3 F3 PvE sang họ quái thứ 5 (`MonSeal01:248`).
Record JSON ở [r21-wine-probe.json](../evidence/content/r21-wine-probe.json).

---

## Run 1: `f4-b1-shop-r21` (B1 Shop Catalog Readiness)

Cờ: `F4A_ENABLE_ECONOMY=1`, `F4_ENABLE_SHOP_20_REPLY=1`, `F4_ALLOW_SHOP_521_746=1`, `F4_ENABLE_B4_LIVE_PROBE=1`, `P113_DEFAULT_MAP=Tomb12`, `catalog-f1c`, `phase_f4_ui.py` (không đặt `F4_SHOP_BROWSE_PROBE=1`).

* Kết thúc sạch: `F4_UI_PROBE_COMPLETED`, `namespace_exit: 0`, `scratch_removed: true` (`4,632,817,469` byte), `0` ngắt kết nối.
* Sự kiện Shop trong `rust-events.jsonl` (`client B` nhấn nút Shop sau trận `Tomb12`):
  1. `C→S 573 (1B)` → `S→C 297`, `C→S 109` → `S→C 20 (95B, Lucci 80)` mang `KR00967_FXSTOCK_STREAM_CHECKSUMS` và `KR00967_PACKAGEMAP_STREAM_CHECKSUM = 0xfb225c8c`.
  2. **`C→S 501` đã skip hoàn toàn** nhờ `Stage20.words[1] == 0xfb225c8c` khớp checksum `[CMemoryStream + 0x14]` của `packagemap.ini` cục bộ.
  3. **`C→S 521` vẫn phát 1 lần** → server trả **`S→C 64` (`22B`, rỗng 1 phần)**; **`C→S 746`** → `S→C 746 (4B)`; **`C→S 523`** → **`S→C 231` (`12B`)**; tiếp sau bởi `544 (10B)`, `744 (4B)`, `745 (0B)`, `505 (1B)`.
* Giới hạn quan sát trong lượt này:
  * Vì không truyền `F4_SHOP_BROWSE_PROBE=1`, ảnh `s2-after-shop-B` và `probe-end-B` giữ nguyên hộp thoại `옵션` nổi đè trên màn hình Shop (trước `Shop` vẫn thấy thanh `루찌 80`).
  * Vì `C→S 521` vẫn phát và nhận `S→C 64` rỗng (`0` item), bước kế tiếp (Wave `r22`) cần kiểm nguyên nhân `Stage20` `0xD8CA80` làm `0x0119C8F0` lệch list `fxstock` cục bộ (`4` phần tử vs `10` slot `fxstock0..9.ini` hoặc thứ tự/trường so sánh tại `0x0119CFD0`) đồng thời bật `F4_SHOP_BROWSE_PROBE=1` để đóng popup `옵션` và xác minh lưới item Shop thật.

---

## Run 2: `r21-f3-monseal01-g248` (`MonSeal01`, B3 F3 PvE Họ Thứ 5)

Cờ: `--adapter f2f3-probe-r1 --maps MonSeal01:25,Rabbit01:20 --room-mode 14 --table-game-type 248 --allow-coop-single-team-start --coop-one-team --emit-f3-spawn-203-204 --pass-c2s-132 --active-keys --skip-map0-select --only-first`.

* Kết thúc sạch: **`status: ok`**, **`255` TCP frames** (**`267` normalized events**), `namespace_exit: 0`, `scratch_removed: true` (`4,627,359,278` byte), **`0` opcode lạ bị giữ** (chỉ withheld benign opcode `15`×6 mỗi client), **`0` ngắt kết nối**.
* Gói F3 PvE quan sát:
  * Vào sân `C→S 104 → S→C 121` (`127B`), `S→C 203` (`34B`) và `S→C 204` (`3B`).
  * Relay quái: **`C→S 132`×14 (host `A`) → `S→C 132`×14**, cùng `S→C 159`×8, `158`×8, `170`×4, `582`×2, không có `C→S 86`.
  * Ảnh `r1-arena-A`, `r1-mid-A`, `r1-end-A` (tới `TIMER 01:28`) cho thấy 2 người chơi đội Đỏ (`CookieA`, `CookieB`) cùng quái `MonSeal` hoạt động sống trong đấu trường.
* Nâng tổng số họ quái B3 F3 PvE sống qua `25s` lên **5 họ**: `MonGolem01:108`, `MonSnowBear07:146`, `MonPen01:252`, `MonTurtle01:251`, **`MonSeal01:248`**.
