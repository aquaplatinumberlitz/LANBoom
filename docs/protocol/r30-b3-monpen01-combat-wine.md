# F3/B3: Wine `r30` — Tương tác PvE 2 client `MonPen01` & nối relay `C→S 180` (`p432`, `KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ hai lượt Wine co-op PvE `r30-f3-monpen01-combat` và `r30b-f3-monpen01-hit` trên `MonPen01` (`room_mode = 14`, `table_game_type = 252`, `30s`, `F3_PVE_COMBAT_KEYS=1`) cùng thay đổi relay `C→S 180` `MonActionStep180Candidate` trong `PR #1006` (`p432`).
Record JSON ở [r30-b3-monpen01-combat-wine.json](../evidence/content/r30-b3-monpen01-combat-wine.json).

---

## 1. Kết quả Wine co-op PvE `r30` & `r30b` (`f2f3-f4-probe-r29`)

* **Bundle:** `f2f3-f4-probe-r29`, `git_head` `d11fb59d9588022b61400411460bd47591902e4d`, SHA-256 `kr-service`: `afe5b6344770e9829b263872ba3580efcb5446fff73f6ecc9e507fa1169033fa`.
* **`r30-f3-monpen01-combat` (`MonPen01`, `30s`, `F3_PVE_COMBAT_KEYS=1`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,360,450` byte), **`0` ngắt kết nối**.
  * **Lưu lượng wire:** **`269` frame TCP**, **`286` sự kiện chuẩn hóa**, ghi nhận `102× C→S 127`, `10× C→S 142`, `6× C→S 167`, `4× C→S 132` (`mon132_relay` sang guest dưới dạng `S→C 132`), cùng `S→C 170`.
* **`r30b-f3-monpen01-hit` (`MonPen01`, `30s`, `F3_PVE_COMBAT_KEYS=1`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,359,927` byte), **`0` ngắt kết nối**.
  * **Lưu lượng wire:** **`261` frame TCP**, **`279` sự kiện chuẩn hóa**, ghi nhận `104× C→S 127` (`host=46`, `guest=58`), `4× C→S 142`, `2× C→S 167`, `4× C→S 132` (host `kind=1` & `kind=0`, relay `4× S→C 132`), và `8× S→C 170`.
  * **Ảnh chụp thật (`r1-mid-A`/`B`):** `CookieB` đặt bom phá khối gỗ hàng 7 trong khu vực chim cánh cụt, cả hai client giữ đồng bộ vị trí người chơi, quái và đồng hồ `TIMER 01:17`/`01:16` với `0` ngắt kết nối.

---

## 2. Mở rộng relay `MonAction` `C→S 180` (`p432`, `PR #1006`)

* **`p432` (`#1006` `621503ba`):** Trong `rust/crates/kr-service/src/room_io.rs`, nhánh `mon132_relay` được mở rộng để chấp nhận và relay song song `C→S 180` từ host khi payload giải mã hợp lệ theo `MonActionStep180Candidate::decode(body)` (nhãn `mon180_relay`), giữ nguyên fail-closed đối với frame không phải host hoặc không khớp layout.

---

## 3. Bước kế tiếp (`r31`)

* **B1 (hoàn thiện cuối):** Kích hoạt trang bị/tháo thật trên ô 1 `내아이템` (`계급장효과1`) để bắt `C→S 519`/`566 → S→C 235` và lưu `player_equipped`.
* **B3 & B4:** Thử hạ quái/boss và kết thúc màn PvE (`S→C 175`), đồng thời mở lượt Wine B4 cho F5 CHOCO (`730`/`763`), CustomMap vào phòng và F6 event sống.
