# F4/B1: Wine `r31` — Vòng đời khép kín Mua → Trang bị (`C→S 770`) → Lưu SQLite `player_equipped` → Mở lại MyPage (`S→C 224`) (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trên bundle `f2f3-f4-probe-r31` (`PR #1008`, `p434`), khép kín trọn vẹn vòng đời **B1 (`F4` in-game Shop + MyPage + Kho đồ + Trang bị bền vững)**: mua `계급장효과1` bằng Lucci (`40,000 Lucci`), mở `마이페이지` → `내아이템`, `double-click` thật để trang bị vào ô `계급효과`, bấm `창닫기` gửi `C→S 771`/`770`/`79`/`114`/`512` ghi bền vào bảng SQLite `player_equipped`, rồi mở lại `마이페이지` → `내아이템` → `슬롯` xác nhận `S→C 224` chiếu đúng `계급장효과1` ở ô `계급효과` với **`0` ngắt kết nối**.
Record JSON ở [r31-b1-equip-770-roundtrip-wine.json](../evidence/content/r31-b1-equip-770-roundtrip-wine.json).

---

## 1. Giải mã gói commit trang bị `C→S 770` & đồng bộ đóng MyPage `C→S 114` (`r31c` → `p434`)

* Trong lượt đo `r31c` (`f4-b1-equip-r31c`), thao tác `double-click` thật bằng `xdotool` vào ô 1 `내아이템` (`(589, 505)`) chuyển ngay `계급장효과1` sang ô `계급효과` trên tab `슬롯` phía client, và khi bấm `창닫기` (`(410, 610)`), `CA.exe` gửi cụm gói đã xác minh CRC-8 (`init_seq = 40`):
  * **`C→S 771` (`4B`):** `00 01 00 00` (XOR `0x5a`).
  * **`C→S 770` (`10B`):** 6 byte tiền tố XOR `0x5a` (`00 01 00 01 00 01`, trong đó `slot_idx = 1`, `equip_flag = 1`) + `u32` big-endian XOR `0x96ca5395` = **`16`** (`sys_item_id = 16`, khớp chính xác `계급장효과1` `item_key = 1600033`).
  * **`C→S 79` (`2B`):** `01 00` và **`C→S 114` (`2B`):** `00 00` (đồng bộ thoát MyPage về Shop).
  * **`C→S 512` (`12B`):** mang `sys_item_id = 16`.
* **`p434` (`PR #1008`, `067fb017`):**
  * Mở `114` trong `ShopProbeCounts` dưới cờ opt-in `allow_f4_shop_521_746`.
  * Bổ sung `LoadedShopSsi1Catalog::item_key_for_sys_item_id`, `Store::equip_native_item`, `AccountService::equip_native_item`, và handler `handle_f4_equip_770` giải mã `C→S 770` để ghi `player_equipped(player_id, 'kr-slot-<slot_idx>', 'kr-item-<item_key>')` (hoặc tháo bằng `unequip_slot` khi `equip_flag == 0`).
  * Cập nhật `emit_f4_inventory_224` đọc `service.equipped_list(player_id)` để gán `ItemRecord11CE930.b = slot_idx` cho vật phẩm đang trang bị và `255` (`0xFF`) cho vật phẩm trong túi.

---

## 2. Kết quả Wine live `r31d` (`f2f3-f4-probe-r31`)

* **Bundle:** `f2f3-f4-probe-r31`, `git_head` `067fb017a337ab8f83027244ae790aea9f6c9d7f`, SHA-256 `kr-service`: `dc8e087f13a3396f479a5890614c1115b2caa365f00b6da4978d5e521d9f508f`.
* **`wine-r31d-b1-equip-roundtrip` (`f4-b1-equip-r31d`):**
  * **Kết quả:** `exit = 0`, `namespace_exit = 0`, `scratch_removed = true` (`4,632,987,118` byte), **`0` ngắt kết nối**, **`0` `native_stage_guard`**.
  * **Sự kiện server (`rust-events.jsonl`):**
    * `native_tls_f4_equip_770_persisted`: `player_id = 2`, `sys_item_id = 16`, `item_key = 1600033`, `slot_idx = 1`, `equip_flag = 1`, **`persisted = true`**.
    * `C→S 114` (`2B`) và `C→S 512` (`12B`) đi qua sạch, quay về màn hình Shop (`s2-myitem-after-equip-B.png`, `60,030 Lucci`, không có hộp thoại lỗi).
    * Mở lại `마이페이지` lần 2 (`native_tls_f4_mypage_69_emitted` `count = 2` → `S→C 23` + `S→C 224` `emitted = 1` + `S→C 70`).
  * **SQLite (`accounts.sqlite`):** `player_equipped` ghi bền hàng `(player_id = 2, slot = 'kr-slot-1', sku_id = 'kr-item-1600033')` cùng `player_inventory` `(2, 'kr-item-1600033', 'stackable', 1)`.
  * **Ảnh chụp thật (`s2-myitem-reopen-slot-B.png`):** Sau khi đóng và mở lại `마이페이지` → `내아이템` → `슬롯`, biểu tượng **`계급장효과1` hiển thị nguyên vẹn trong ô trang bị `계급효과`**, còn ô 1 của túi đồ trống đúng trạng thái đã trang bị.

---

## 3. Bước kế tiếp (`r32`)

* Cụm **B1 (`F4` in-game)** đã hoàn tất vòng đời cốt lõi (duyệt Shop → mua Lucci → hiển thị kho đồ → trang bị bền SQLite → mở lại MyPage giữ nguyên trang bị).
* Chuyển toàn lực sang **B3 (hạ quái/boss & kết thúc màn PvE `S→C 175`)**, **B4 (F5 CHOCO `730`/`763` + CustomMap vào phòng + F6 event sống)**, và 2 họ F2 cuối (`Kart`, `Bula`).
