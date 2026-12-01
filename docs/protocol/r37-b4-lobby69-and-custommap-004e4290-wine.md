# B4 (`F5`/`F6`/`F7`): Wine `r36–r37` — Encoder `CustomMap` `0x004E4290` (`libcef` thumbnail) & Nghiệm thu sống `S→C 69` Lobby User List (`0x00D2F670`) + `730` + `553` + `666` (`KR 00967`)

Tài liệu này tổng hợp bằng chứng tĩnh và `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r36–r37` (`PR #1019` / `p445`, `PR #1020` / `p446`, `PR #1021` / `p447`):
1. **B4 `F7` CustomMap `0x004E4290` / `0x004E4180` (`p445`–`p446`, `PR #1019`–`#1020`):**
   * Giải mã tĩnh đầy đủ 7 trường của 1 phần tử `P_RES_LOAD_NEW_MAP` (`666 sub=27`) / `P_RES_LOAD_BEST` (`666 sub=28`) (`u32 id, str name, str creator, str summary, u32 likes, u32 metric_b, str thumbnail_key`, struct `108B`) và cài đặt `CustomMapListEntry` + `encode_load_list_res` trong `kr-wire`.
   * Thử nghiệm sống `r36a` xác định khi `count >= 1`, `CA.exe` đi qua `0x005B3E70 → 0x005B96B0 → 0x005B7210 → 0x00806B50` để tạo view `libcef` `150×130` tải `<base><thumbnail_key>.png`; do đó giữ `encode_load_list_res` trong `kr-wire` cho Windows có `libcef`, còn probe Wine không mạng giữ `count = 0` (`9B`) an toàn.
2. **B4 `F5` Lobby User List `S→C 69` (`0x00D2F670`, `p447`, `PR #1021`):**
   * Giải mã `CUserMap::OnUserList` (`0x00D2F670`): `u16 total_users`, `u8 normal_count (<= 11)`, `normal_count × UserSimpleInfo blob` (tái dùng `user_simple_info_blob` chung với `S→C 291`), `u8 group2_count = 0`, `u8 group3_count = 0`.
   * Cài đặt `lobby_user_list69` trong `kr-wire` và phát opt-in `emit_b4_lobby_user_list_69` (`enable_b4_live_probe`) ngay khi vào sảnh.
3. **Nghiệm thu sống đồng bộ toàn bộ B4 (`wine-r37a-b4-lobby69-whisper`):**
   * `159` TCP frames, `165` sự kiện chuẩn hóa, `exit = 0`, `scratch_removed = true`, **`0` ngắt kết nối**, phát & tiếp nhận sạch đồng thời **`2× S→C 69`**, **`2× S→C 730` (`sub=0`)**, **`2× S→C 553` (`4B`)**, **`4× S→C 666` (`27/33/28/29`)**, **`4× S→C 28`** (Chat Sảnh/Phòng) cùng trận `Tomb12`.

Record JSON ở [r37-b4-lobby69-and-custommap-004e4290-wine.json](../evidence/content/r37-b4-lobby69-and-custommap-004e4290-wine.json).

---

## 1. Thay đổi mã nguồn (`p445`–`p447`)

* **`p445` (`PR #1019`, `60a326f0`) & `p446` (`PR #1020`, `019daa4f`):**
  * `rust/crates/kr-wire/src/kr00967/custom_map.rs`: thêm `CustomMapListEntry` và `encode_load_list_res` (`0x004E4290` / `0x004E4180`).
  * `docs/protocol/f7-custommap-268-666-envelope-and-subtypes-re.md`: ghi chú chi tiết layout 7 trường và nhánh `libcef` `0x00806B50`.
* **`p447` (`PR #1021`, `1a8e1c75`):**
  * `rust/crates/kr-wire/src/kr00967/account.rs`: tách `user_simple_info_blob` và thêm `lobby_user_list69` (`0x00D2F670`).
  * `rust/crates/kr-service/src/ingame_tls.rs`: phát opt-in `emit_b4_lobby_user_list_69` dưới `enable_b4_live_probe`.

---

## 2. Kết quả Wine live `r37a` (`f2f3-f4-probe-r37`)

* **Bundle:** `f2f3-f4-probe-r37`, `git_head` `1a8e1c75585f91f7e26bdcca2f5937df26829a5d`, SHA-256 `kr-service`: `00198620fe7f7875c7e6722230a6857b6ef460932abfcd638c63f96558c5a9ad`.
* **`wine-r37a-b4-lobby69-whisper` (`Tomb12`, `15s`, `B4_CHOCO_WHISPER_PROBE=1 --enable-b4-live-probe --b4-room-probe --diagnostic-identity-strings`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,355,851` byte), **`0` ngắt kết nối**.
  * **Lưu lượng B4:** `2× S→C 69`, `2× S→C 730 (sub=0)`, `2× S→C 553`, `4× C→S 268 → 4× S→C 666 (27/33/28/29)`, `2× C→S 18 → 4× S→C 28`.
  * **Ghi chú UI `일반` (`r38a`–`r39a`, `p449`/`p451` / `PR #1023`/`#1025`, `d237b5cc`):** Phân tích `CUserListUIWnd::OnDraw` (`0x00901390 → 0x00D2F1F0`) xác định tab `일반` mặc định (`sub_122A3D0(23) == 0`) đọc bucket thứ 3 tại `CUserMap + 11980` (`v33[2995]`).
    * Sau `p449`, lượt **`wine-r38a-b4-lobby69-allgroups`** (`817d281e`, `159` TCP frames, `0` ngắt) hiển thị rõ `CookieA` và `CookieB` trong `일반`.
    * Sau **`p451`** (`PR #1025`, `d237b5cc`: nạp danh sách user sảnh động từ `room_service::Hub` + cấp thật từ `AccountService`, tự động đẩy cập nhật khi có người mới vào sảnh), lượt **`wine-r39a-b4-dynamic-lobby69`** (`f2f3-f4-probe-r39`, `kr-service` SHA-256 `9869747cb7f51a57e2f081a3e6b3457d3c65360206192c14289e6c4d9537b4d8`, `161` TCP frames, `167` sự kiện chuẩn hóa, `exit = 0`, `scratch_removed = true`, **`0` ngắt kết nối**) xác nhận **3 lần phát `S→C 69` động**: `CookieA` nhận `362B` lúc chỉ mình vào sảnh → tự động nhận lại `719B` ngay khi `CookieB` đăng nhập → `CookieB` nhận `719B`; cả 2 client (`r1-lobby-A.png` & `r1-lobby-B.png`) đều hiển thị đầy đủ `CookieA` & `CookieB` trong `일반` cùng `2× 730`, `2× 553`, `4× 666`, `4× 28`.
