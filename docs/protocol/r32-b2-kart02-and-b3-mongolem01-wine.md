# F2/B2 & F3/B3: Wine `r32` — Nghiệm thu sống họ F2 thứ 16 **`Kart`** (`Kart02`) & chiến đấu co-op `MonGolem01` (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r32`:
1. **Họ F2 thứ 16/17 — `Kart` (`Kart02`, `PR #1010` / `p436`):** Mở khóa `33` tile `Tile12_*` đã xác minh trong `f2-baseball-kart-tiles-re.json` cùng `8` map `Kart02`–`Kart17` và chạy sống trọn trận 2 client trên **`Kart02`** (`map_code = 426`, `4` spawn) tới tận bảng kết quả **`S→C 175`** với **`0` ngắt kết nối** — nâng tổng số họ F2 đã nghiệm thu sống lên **16/17 họ**, chỉ còn duy nhất họ `Bula`.
2. **Co-op PvE `MonGolem01` (`r32`/`r32b`):** Chạy 2 client chủ động `40s`/`35s` trên `f2f3-f4-probe-r31` (có `p432` `mon180_relay`) với `17×`/`14× C→S 132 → S→C 132` (vòng lặp AI Golem mỗi `3.2s`) đồng bộ pixel-for-pixel, `0` ngắt.
3. **Thăm dò B4 Sảnh (`r32c`/`r32d`):** Xác nhận `/w CookieB hi` báo `"입력된 유저 아이디는 유효하지 않습니다."` do danh sách user sảnh (`일반`) trống, và mở menu `메뉴` (`상점`/`내아이템`/`내정보`/`길드`/`퀘스트`/`메신저`).

Record JSON ở [r32-b2-kart02-and-b3-mongolem01-wine.json](../evidence/content/r32-b2-kart02-and-b3-mongolem01-wine.json).

---

## 1. Mở khóa họ F2 thứ 16 `Kart` (`p436`, `PR #1010`) & Wine `r32e`

* **`p436` (`PR #1010`, `8000e5ab`):** Bổ sung `33` tuple `Tile12_*` (`Race00..13`, `Start_*`, `LapTile01..04_*`, `GasRight00..01`, `Tire00..04`) vào `BASEBALL_KART_STATIC_TILES` (`tools/kr_pack_export.py`), mở `'Kart'` (`Kart02`–`Kart17`) trong `_F2_FAMILIES` (giữ nguyên byte-identical `214` F1-a + `96` F1-e + `45` F2 nền), cập nhật `f2-f3-tile-grid-census.json`, và thêm `(426, "Kart02")` (`scripted = false`, `4` spawn) vào `supported_f2f3_probe` (`rust/crates/kr-service/src/map_profile.rs`).
* **Bundle:** `f2f3-f4-probe-r32`, `git_head` `8000e5abf834e97d7d72609202f72b4283e9240b`, SHA-256 `kr-service`: `d29b45233575aa80327cd89cc485c6aeafbba40f08ffd163d83a148ab33867f6`.
* **`wine-r32e-f2-kart02` (`Kart02`, `25s`, `--active-keys`, `--enable-f2-special-mode-authority`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,356,230` byte), **`0` ngắt kết nối**, **`0` opcode lạ bị giữ**.
  * **Lưu lượng wire:** **`164` frame TCP**, **`176` sự kiện chuẩn hóa**, `2× C→S 118 → 4× S→C 159 + 4× S→C 158`, `4× S→C 170` (`KO CookieA`/`CookieB`), và **`2× S→C 175`** (kết thúc trận hợp lệ).
  * **Ảnh chụp thật (`r1-mid-A`, `r1-end-A`):** Trường đua Kart hiển thị đầy đủ vạch `START`, mốc vòng `1`/`2`/`3`/`4`, trạm `OIL`, tường lốp xe, hộp vàng, và bảng kết quả `LOSE!!` sạch ở `TIMER 01:28`.

---

## 2. Co-op PvE `MonGolem01` (`r32`/`r32b`) & Thăm dò B4 (`r32c`/`r32d`)

* **Bundle:** `f2f3-f4-probe-r31`, `git_head` `067fb017a337ab8f83027244ae790aea9f6c9d7f`, SHA-256 `kr-service`: `dc8e087f13a3396f479a5890614c1115b2caa365f00b6da4978d5e521d9f508f`.
* **`r32-f3-mongolem01-combat` (`40s`) & `r32b-f3-mongolem01-hit` (`35s`):** `301`/`273` frame TCP, `323`/`289` sự kiện chuẩn hóa, `17×`/`14× C→S 132 → S→C 132` (`object_id=1`, `kind=1`, `value=9` lặp đều mỗi `3.2s`), `4× S→C 159/158`, 12 Golem & 2 người chơi đồng bộ sạch (`TIMER 01:10`/`01:19`, `0` ngắt).
* **`r32c-b4-choco-whisper-menu` & `r32d-b4-menu-guild-quest`:** `149`/`151` frame TCP, `0` ngắt, xác nhận `/w CookieB hi` bị client chặn khi danh sách user sảnh trống (`"입력된 유저 아이디는 유효하지 않습니다."`).

---

## 3. Bước kế tiếp (`r33`)

* Mở khóa họ F2 cuối cùng **`Bula`** (`Bula00`–`Bula16`, hướng tới **17/17 = 100% họ F2**), tiếp tục B3 (hạ quái/boss & `S→C 175` PvE) và B4 (danh sách user sảnh / CHOCO / CustomMap vào phòng).
