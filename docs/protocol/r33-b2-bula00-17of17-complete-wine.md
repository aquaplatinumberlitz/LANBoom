# F2/B2: Wine `r33` — Nghiệm thu sống họ F2 thứ **17/17 (`Bula`, `Bula00`)** — Hoàn tất 100% họ F2 nhiều người chơi (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r33` (`PR #1012` / `p438`), hoàn tất nghiệm thu sống họ F2 cuối cùng **`Bula`** (`Bula00`, `map_code = 87`, `8` spawn, `group_record_tail` đã pin SHA-256 P228) trọn trận 2 client tới bảng kết quả **`S→C 175` (`PERFECT!!` / `LOSE!!`)** với **`0` ngắt kết nối**.

Với `r33b`, toàn bộ **17/17 họ F2 nhiều người chơi** (`Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`, `RescueET`, `Hamster`, `SnowyFields`, `SuperFighter`, `CAPong`, `CAhero`, `Zzolman`, `PopcadeB`, `PopcadeC`, `Baseball`, `Kart`, `Bula`) đều đã chạy sống trong `CA.exe` Wine với `0` ngắt kết nối (cùng họ solo 1-spawn `PopcadeA` đã xác nhận fail-closed ở `r29`).
Record JSON ở [r33-b2-bula00-17of17-complete-wine.json](../evidence/content/r33-b2-bula00-17of17-complete-wine.json).

---

## 1. Mở khóa họ F2 cuối cùng `Bula` (`p438`, `PR #1012`)

* **`p438` (`PR #1012`, `a80e476f`):**
  * Thêm `'Bula': BULA_MAPS` (`Bula00`–`Bula04`, `Bula15`, `Bula16`) vào `_F2_FAMILIES` (`tools/kr_pack_export.py`), sử dụng bộ giải mã đã pin `validate_bula_tail(raw, name)` cho `layout == 'group_record_tail'`, nối `_REMAIN_GROUND_D15`, `_TYPE1_BULA_OFFSET36` và `Tile15_Static/Rock*` vào `_f2_ground`/`_f2_object` (giữ nguyên byte-identical `214` F1-a + `96` F1-e + `45` F2 nền).
  * Cập nhật `docs/evidence/content/f2-f3-tile-grid-census.json` và thêm `(87, "Bula00")` (`scripted = false`, `8` spawn) vào `supported_f2f3_probe` trong `rust/crates/kr-service/src/map_profile.rs`.

---

## 2. Kết quả Wine live `r33b` (`f2f3-f4-probe-r33`)

* **Bundle:** `f2f3-f4-probe-r33`, `git_head` `a80e476fbff5ed26ce250d350b8f86c5434a5c60`, SHA-256 `kr-service`: `8b455b9aabae217b8e3037bd99b7a7e7510cccf5a20f1e8af1b9eec69fd98e9b`.
* **`wine-r33b-f2-bula00-2` (`Bula00`, `25s`, `--active-keys`, `--enable-f2-special-mode-authority`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,356,324` byte), **`0` ngắt kết nối**, **`0` opcode lạ bị giữ**.
  * **Lưu lượng wire:** **`170` frame TCP**, **`182` sự kiện chuẩn hóa**, `3× C→S 118 → 6× S→C 159 + 6× S→C 158`, `4× S→C 170` (bẫy `HELP!` & hạ `CookieB`), và **`2× S→C 175`** (kết thúc trận).
  * **Ảnh chụp thật (`r1-mid-A`, `r1-end-A`):** Đấu trường phế tích `Bula00` hiển thị sạch gạch trắng, tường đá cổ, bẫy bóng nước `HELP!` ở `TIMER 01:37`, và bảng kết quả `1 PERFECT!! CookieA` / `2 LOSE!! CookieB` ở `TIMER 01:28`.
* **Đối chứng B3 (`r33a-f3-mongolem01-direct-hit`):** `MonGolem01` (`35s`, `215` TCP frames, `15× C→S 132 → S→C 132`, `0` ngắt) xác nhận 12 Golem có va chạm gây sát thương trực tiếp lên người chơi (`CookieA` chạm vào Golem `(3, 11)` và bị hạ).

---

## 3. Bước kế tiếp (`r34`)

* Cả **B1 (`F4` in-game)** lẫn **B2 (`17/17` họ F2)** đều đã hoàn tất nghiệm thu sống!
* Tập trung toàn lực vào hai cụm còn lại của Pha B: **B3** (hạ quái/boss & kết thúc màn PvE `S→C 175`) và **B4** (danh sách user sảnh / CHOCO `730`/`763` + CustomMap vào phòng + F6 event sống).
