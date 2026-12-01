# B3 (`F3` PvE): Wine `r42` — Hạ Boss & Thắng Màn Co-op PvE (`MonWarsBBR` → `C→S 129` → `S→C 205` → `S→C 175` `PERFECT!!` → `S→C 180` → `S→C 110`, `KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r42` (`p457` / `PR #1031`, `p458` / `PR #1032`, `p459` / `PR #1033`), hoàn tất luồng **hạ boss PvE → xóa boss đồng bộ → bảng thắng `PERFECT!!` → trở về phòng chờ** trên bản đồ `MonWarsBBR` (`map_code = 774`, boss `bossMon1` `object_id = 0`) với **`0` ngắt kết nối**.
Record JSON ở [r42-b3-pve-boss-victory-175-wine.json](../evidence/content/r42-b3-pve-boss-victory-175-wine.json).

---

## 1. Giải mã IDA & Thay đổi mã nguồn (`p457` `#1031` + `p458` `#1032` + `p459` `#1033`)

* **Kiểm chứng IDA (`kr-full.exe.i64`, image base `0x400000`, `CGONpcBasicMon` / `CGONpcAttackMon`):**
  * Bản đồ `MonWarsBBR` (`map_code = 774`) dùng `fromStart="true"` cho `bossMon1` (`class="1"`, `selector = 3`, `pos = (6,6)`, `life="max=10,anger=5,gagebar=1"`), nên `CA.exe` khởi tạo cục bộ ở `0x73C790` với **`object_id = 0`**. Cần gửi **`S→C 204` (`object_id = 0, owner_slot = 0`)** để mở nhánh va chạm nổ bom trên host mà không tạo bản sao `S→C 203`.
  * Va chạm tia nổ bom chuẩn đi qua `0x1311EA0 → vtable+220 → 0xF2C9D0 → 0xF2D130 → 0xF2D8E0` và gửi **`C→S 129` (`MonStateReport129`, 24B)**, còn `C→S 130` (`0xF2CA20 → 0xF2D9F0`, 13B) đi từ nhánh đặc biệt `type = 18`. Vì `S→C 129` (`0xE5D3A0` case `109 → 0xE655B0`) là chat trong trận, server tiêu thụ `C→S 129`/`130` ở phía phòng thay vì relay thô sang peer.
  * Khi boss hết máu, server phát **`S→C 205` (`RemoveSyncObject205`, 10B, `0x115CB10 → 0x115D130`)** để tháo `object_id = 0`, giữ 2s grace rồi phát **`S→C 175` (`rank175_coop_victory_players`, 302B, rank 1 `PERFECT!!` cho mọi người chơi co-op)**, sau 5s phát **`S→C 180` (`3B`)** + **`S→C 110`** đưa cả đội về phòng chờ.
* **Thay đổi mã nguồn đã merge:**
  * **`p457` (`PR #1031`, `728fba46`):** Thêm `rank175_coop_victory_players` (`kr-wire/kr00967/battle.rs`), codec `MonDamageReport130`/`MonStateReport129`/`MonAction187`/`MonAction188`/`RemoveSyncObject205` + `MonActionStep132Payload` kind `20/23/24/30` (`f3_pve.rs`), mở `MonWarsBBR` (`774`) trong `map_profile.rs`, `Outcome::CoopVictory` trong `four_results.rs`, và `f3_boss_hp` / `damage_f3_boss` trong `room.rs` & `room_io.rs`.
  * **`p458` (`PR #1032`, `bf5391b9`):** Thêm `MonActionDelegationCandidate::encode_for_object_id` và cho phép `object_id = 0` trên `129`/`130`/`187`/`188`/`205`; riêng `MonWarsBBR` chỉ phát `S→C 204 (0, 0)` không trùng `203` với `f3_boss_hp = Some(5)`, tiêu thụ cả `C→S 129` và `C→S 130` (bỏ relay thô `129`/`130`).
  * **`p459` (`PR #1033`, `437d5f5f`):** Cập nhật `MatchFinish::normalize` trong `accounts/matches.rs` để trận co-op 1 đội thắng hợp lệ với toàn bộ `MatchOutcome::Win` (vẫn giữ chặt `Win` + `Loss` cho PvP nhiều đội).

---

## 2. Kết quả Wine live `r42c` (`f2f3-f4-probe-r42c`)

* **Bundle:** `f2f3-f4-probe-r42c`, `git_head` `437d5f5fdbda27133417974ab01951067d3cf7a3`, SHA-256 `kr-service`: `e8fe3daf0c16babc3cd0e34df676fbe6b1f3e4d8693171bb7f4045791f1db90d`.
* **`wine-r42c-f3-boss-victory` (`MonWarsBBR`, `72s`, `--adapter f2f3-probe-r1 --room-mode 14 --table-game-type 252 --allow-coop-single-team-start --coop-one-team --emit-f3-spawn-203-204 --pass-c2s-132 --active-keys`):**
  * **Trạng thái:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,364,188` byte đã dọn sạch), **`0` ngắt kết nối**, **`0` `native_stage_guard`**, **`0` lỗi worker** (`error: null`).
  * **Lưu lượng & chuỗi wire (`357` frame TCP, `405` sự kiện chuẩn hóa):**
    * `19.70s` / `20.70s`: `S→C 197` (`14B`) + `S→C 196` (`7B`).
    * `21.70s`: **`2× S→C 204`** (`3B`, `object_id = 0, slot = 0`); AI host chạy đồng bộ `19× C→S 132` (`+1× guest`) → **`13× S→C 132`** (giữ chặn `12× C→S 133` đạn boss ở proxy trước pha kết trận).
    * `32.51s → 56.42s`: **`5× C→S 129`** (`24B`, `object_id = 0`) từ các quả bom thật đặt cạnh boss bởi `CookieA` & `CookieB` (trên tổng `12× S→C 158`/`159`).
    * `56.50s` (hit thứ 5): **`2× S→C 205`** (`10B`, `RemoveSyncObject205(0, 0, 0)`) gửi tới cả A & B.
    * `60.31s` (`+3.8s`): **`2× S→C 175`** (`302B`, Rank 1 `PERFECT!!` cho cả đội Co-op).
    * `65.31s`–`68.42s` (`+5.0s`): **`2× S→C 180`** (`3B`) + **`S→C 110`** đưa cả hai về phòng chờ `MonWarsBBR`.
  * **Kiểm tra trực quan:** `r1-boss-combat-A.png` (`TIMER 01:46`) hiện rõ boss Bạch Tuộc Khổng Lồ với thanh máu đầy; `r1-boss-mid-A.png` (`TIMER 01:22`) boss biến mất hoàn toàn sau `S→C 205` khi cả hai còn sống; `r1-boss-win-A/B.png` (`TIMER 01:18`) hiển thị bảng tổng kết **`1 PERFECT!!` / `2 PERFECT!!`** cho cả `CookieA` & `CookieB`; `r1-returned-A/B.png` cả hai trở về phòng chờ `MonWarsBBR` sạch (`방장`/`시작` trên A, `준비` trên B).
