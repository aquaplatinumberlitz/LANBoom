# B1 (`F4` mỹ phẩm): Wine `r40` — Chiếu phụ kiện SQLite `player_equipped` vào phòng chờ & trận đấu (`S→C 106` `CSlotAccessoryPacket`, `KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r40` (`PR #1027` / `p453`), nối dữ liệu trang bị từ SQLite `player_equipped` qua `S→C 106` (`CSlotAccessoryPacket` `0x00AE3950`) để **cả chủ thể (`CookieA`) lẫn người chơi cùng phòng (`CookieB`)** hiển thị đồng bộ nền slot, phụ kiện nhân vật và bóng nước tùy chỉnh cả trong phòng chờ lẫn trong trận đấu với **`0` ngắt kết nối**.
Record JSON ở [r40-b1-room-cosmetics-106-wine.json](../evidence/content/r40-b1-room-cosmetics-106-wine.json).

---

## 1. Thay đổi mã nguồn (`p453`, `PR #1027`, `ffbc1d7f`)

* **`rust/crates/kr-wire/src/kr00967/player.rs` (re-export tại `kr00967.rs`, mở guard tại `room.rs::supported_player_body`):**
  * Thêm `SlotAccessoryPacket` (`slot_decos` `Slot/Slot%02d_%04d`, `char_decos` `CharDeco/[C%02d_]CharDeco_%c%04d`, `key/aux`, `bomb_decos` `BombDeco/Bomb%03d`, `avatar_decos` `AvatarDeco/A%02d_%2d_%04d`) bám đúng thứ tự đọc tại `0x00AE3950` và `DEFAULT_EMPTY_ACCESSORY_28` (`28B`).
  * Thêm `SlotAccessoryPacket::from_equipped_skus` phân tích định dạng SKU chuẩn của `kr_f4_catalog_export.py` (an toàn bỏ qua SKU ngoài danh sách).
  * Thêm `PlayerTemplate::project_account_with_accessories` và `is_valid_account_with_accessories`, giữ nguyên **byte-identical** 100% đầu ra `project_account` khi danh sách phụ kiện rỗng.
* **`rust/crates/kr-service/src/room.rs`, `room_io.rs` & `ingame_tls/room.rs`:**
  * Bổ sung `Member.accessories: SlotAccessoryPacket`, `Session::set_accessories`, và chiếu tại `Runtime::player` trong khi vẫn giữ `S→C 110` đúng `6B`.
  * Dưới cờ opt-in `emit_f4_profile_23`, khi nhận phòng (`LocalSelection::Joined`), `ingame_tls/room.rs` đọc `service.equipped_list(player_id)`, chuyển qua `from_equipped_skus`, gán `session.set_accessories` và phát sự kiện audit `native_tls_b1_room_accessories_projected`.

---

## 2. Kết quả Wine live `r40a` & `r40b` (`f2f3-f4-probe-r40`)

* **Bundle:** `f2f3-f4-probe-r40`, `git_head` `ffbc1d7f9784ba3ed80b8711cfa09d5716c83e25`, SHA-256 `kr-service`: `4529917f50f9d279118884669c9f94c8a74a9f7ec784a00f8a032793acd62b4e`.
* **Dữ liệu `player_equipped` trên `CookieA` (`player_id = 1`, `CookieB` để trống làm đối chứng):**
  * `('cosmetic.slot', 'decoration.EmoTE.Slot.Slot01_0001')` (`+3B` trong `vector_a`).
  * `('cosmetic.char', 'decoration.CharTE.CharDeco.CharDeco_A0126')` (`+12B` trong `vector_b`).
  * `('cosmetic.bomb', 'decoration.CharTE.BombDeco.Bomb002')` (`+12B` trong `bomb_decos`).
* **`wine-r40a-b1-room-cosmetics` & `wine-r40b-b1-room-cosmetics` (`Tomb12`, `14s`, `emit_f4_profile_23 = true`):**
  * **Trạng thái:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,354,951` / `4,627,354,978` byte đã dọn sạch), **`0` ngắt kết nối**, **`0` `native_stage_guard`** (`129` / `128` TCP frames).
  * **Wire `S→C 106` & `S→C 110` xác minh trên cả `A` và `B`:**
    * `CookieA` phát `S→C 106` **`231B`** (`204B` nền + `3B` + `12B` + `12B`) tới cả `A` (`own106`) và `B` (`peer106`).
    * `CookieB` giữ nguyên `S→C 106` **`204B`** tới cả hai máy; mọi `S→C 110` giữ nguyên **`6B`**.
    * Server log `native_tls_b1_room_accessories_projected`: `player_id = 1, slot_decos = 1, char_decos = 1, bomb_decos = 1`.
  * **Kiểm tra trực quan ảnh chụp thật trên cả `A` và `B`:**
    * **Phòng chờ (`r1-selected-A.png`, `r1-selected-B.png`):** ô của `CookieA` hiển thị nền slot mây cam `Slot01_0001` và kính xoắn `CharDeco_A0126` đồng bộ trên cả màn hình A và B (ô của `CookieB` giữ mặc định).
    * **Trong trận `Tomb12` (`r1-bomb-A.png`, `r1-bomb-B.png` ở `r40b`):** `CookieA` bước lên `(0, 11)` để lộ nguyên vẹn quả bóng nước xanh dương tùy chỉnh **`Bomb002`** tại `(0, 12)` (`C→S 118` `22B` → `2× S→C 159` `39B`) và đeo kính `CharDeco_A0126` trên cả hai màn hình `A` và `B`.

---

## 3. Bước kế tiếp (`r41`)

* Sang **Wave `r41` (`B4` whisper hai chiều sống):** ghi wire thật trên `CA.exe` cho chuỗi hai bước `/w CookieB` + nội dung trên sảnh và nối route whisper hai chiều giữa các session.
