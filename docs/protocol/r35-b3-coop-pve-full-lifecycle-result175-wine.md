# B3 (`F3` PvE): Wine `r35` — Nghiệm thu sống toàn bộ vòng đời Co-op PvE (`MonGolem01` → chạm quái `127/19` → `S→C 170` → `S→C 175` → `S→C 180` → `S→C 110` về phòng chờ, `KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r35` (`PR #1016` / `p442` & `PR #1017` / `p443`), hoàn tất vòng đời đầy đủ của một trận Co-op PvE 2 người chơi cùng đội:
1. **Phát `S→C 175` + `S→C 180` + `S→C 110` khi toàn đội Co-op PvE bị hạ (`p442`, `PR #1016`):**
   * Thêm `rank175_coop_all_dead_players` trong `kr-wire` (giữ chặt `rank175_all_dead_players` 2 đội cho PvP) và mở nhánh `Outcome::AllDead` trong `four_results::outcome` + `room_io::Session::tick` khi `coop_single_team_round_active()` đúng và **toàn bộ** người chơi co-op đã bị hạ (vẫn chặn không phát thắng đội khi còn ít nhất 1 người sống).
2. **Chấp nhận tử vong trực tiếp khi chạm quái (`C→S 127 sub=19` không qua bẫy nước `sub=17`) trong Co-op PvE (`p443`, `PR #1017`):**
   * Bật `allow_direct_death = r.rules.allow_f1e_dynamic_scripts || next.coop_single_team_round_active()` tại `room_io.rs`, giải quyết nguyên nhân thực đo từ `r33a`/`r34a` (`MonGolem01`) nơi `CA.exe` gửi thẳng `C→S 127 sub=19` khi chạm boss/quái.
3. **Nghiệm thu sống toàn vòng đời Co-op PvE (`wine-r35h-f3-mongolem01-coop-result175`):**
   * Hai client `CookieA` & `CookieB` vào trận Co-op Team A trên `MonGolem01` (`room_mode = 14`, `table_game_type = 252`), spawn boss `S→C 203` (`34B`) + `S→C 204` (`3B`), đồng bộ `6× C→S 132 → S→C 132`, lần lượt chạm quái/boss gửi **`2× C→S 127 sub=19`** → server tiếp nhận & chuyển tiếp **`2× S→C 170 sub=19`** (trận giữ `Armed` khi mới chết 1 người) → sau 8s grace phát **`2× S→C 175` (`302B`)** → sau 5s phát **`2× S→C 180` (`3B`)** → **`9× S→C 110`** đưa cả hai client trở về phòng chờ `MonGolem01` sạch với **`0` ngắt kết nối**.

Record JSON ở [r35-b3-coop-pve-full-lifecycle-result175-wine.json](../evidence/content/r35-b3-coop-pve-full-lifecycle-result175-wine.json).

---

## 1. Thay đổi mã nguồn (`p442` & `p443`)

* **`p442` (`PR #1016`, `69fb0ecb`):**
  * `rust/crates/kr-wire/src/kr00967/battle.rs`: thêm `rank175_coop_all_dead_players` (`min_teams = 1` khi `allow_single_team && winner.is_none()`).
  * `rust/crates/kr-service/src/four_results.rs` & `room_io.rs`: cho phép `Outcome::AllDead` trong `coop_single_team_round_active()` và phát `S→C 175` + `S→C 180` + `S→C 110` sau grace 8s.
* **`p443` (`PR #1017`, `4822c924`):**
  * `rust/crates/kr-service/src/room_io.rs`: cho phép `C→S 127 sub=19` trực tiếp (không cần `sub=17` trước) khi `next.coop_single_team_round_active()` đúng.

---

## 2. Kết quả Wine live `r35h` (`f2f3-f4-probe-r35b`)

* **Bundle:** `f2f3-f4-probe-r35b`, `git_head` `4822c924959fac8ef7c48f100e8c001d97a6a461`, SHA-256 `kr-service`: `d28c96952ff3bb0fc4cd9fc7a22c34ce0f867fcbab76fe5bcc78bd32f45e4b36`.
* **`wine-r35h-f3-mongolem01-coop-result175` (`MonGolem01`, `44s`, `--room-mode 14 --table-game-type 252 --allow-coop-single-team-start --coop-one-team --emit-f3-spawn-203-204 --pass-c2s-132 --active-keys`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,357,762` byte), **`0` ngắt kết nối**.
  * **Diễn tiến wire (`230` sự kiện chuẩn hóa):**
    * `20.10s` / `21.11s`: `S→C 197` (`14B`) + `S→C 196` (`7B`).
    * `22.10s`: `2× S→C 203` (`34B`) + `2× S→C 204` (`3B`) + `6× C→S 132 → S→C 132`.
    * `27.77s`: `CookieA` gửi `C→S 127 sub=19` (`29B`) → `27.86s` `CookieB` nhận `S→C 170 sub=19` (`21B`) (trận giữ `Armed`).
    * `30.11s`: `CookieB` gửi `C→S 127 sub=19` (`29B`) → `30.20s` `CookieA` nhận `S→C 170 sub=19` (`21B`).
    * `38.17s` / `38.20s` (`+8.0s` grace): **`2× S→C 175` (`302B`)** phát tới cả hai client.
    * `43.20s` / `43.26s` (`+5.0s`): **`2× S→C 180` (`3B`)** + **`9× S→C 110`** đưa cả hai về phòng chờ `MonGolem01` sẵn sàng bấm `시작`.
* **Chạy bổ trợ `r35a`–`r35g` (`MonPen01`, `MonSeal01`, `MonGolem01`):** xác nhận bom tự đặt trong Monster Mode chỉ gây choáng ngắn `17→21` (không tự sát), còn chạm quái/boss gửi thẳng `C→S 127 sub=19` (`r35g`: `23× C→S 132 → S→C 132`, `CookieA` chết `27.29s → 27.39s`, `0` ngắt).

---

## 3. Bước kế tiếp (`r36`)

* Tiếp tục đẩy sâu **B4** (`F7` CustomMap trả 1 entry thật trong `S→C 666 sub=27` để chọn/tải map trong UI & `F5` danh sách user sảnh cho whisper sống).
