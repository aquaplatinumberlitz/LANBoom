# RE Hồ sơ F6-07: Ngọc Phép (`MMarble` / `CBasketDlg(mode=1)`) & Hũ Ngọc (`MarbleCoin` / `CBbokkiDlg`)

> Bản mục tiêu: `CA.exe` (`KR 00967` / `kr-full.exe`) · Kiểm chứng trực tiếp bằng IDA Pro trên `kr-full.exe.i64`.

## 1. Cổng mở khóa (KHÔNG cần vá `.exe`)
- `sub_491090` (`GlobalUI` Group `0`):
  - `case 0` (`BtBasket`), `case 1` (`BtMMarble`), `case 2` (`BtMarbleCoin`) đều gọi `sub_4960B0` — **trả về `1` nguyên bản**.
  - `sub_BEC400 case 2` kiểm tra thêm `sub_BFAB30` (`sub_456AD0() == 0`) — **trả về `1` nguyên bản**.
- Bật trực tiếp trong `S→C 719`: `(0, 1, true)` (`BtMMarble`) và `(0, 2, true)` (`BtMarbleCoin`).

## 2. Ngọc Phép (`MMarble` — `CBasketDlg` chế độ `mode = 1`)
- `sub_BEC400 case 1` gọi trực tiếp `sub_12A99F0(player_idx, 1, 0)` → khởi tạo `CBasketDlg` (`sub_1293430`) với `mode = 1` (tự chuyển giao diện sang `Shop/S_DlgMMarble01..03`, `S_DlgMMarbleBtLeft/Right`, `S_DlgMMarbleThrowAway`).
- Dùng chung bộ opcode Gachapon:
  - `C→S 569` (`0x129491a`): gửi `basket_type = *(this + 244) = 1` (khác `0` của Đập trứng).
  - `S→C 292` + `S→C 293`: trả 3 viên ngọc ma thuật (`egg_id >= 2000`, template `"Egg/Basic"`, màu `1..5`) dùng vật phẩm tiêu hao xác thực từ `fxstock2.ini`:
    - `151108` (`Đập ma thuật`, `Icon/ItemHammer14`)
    - `151109` (`Đập ma thuật nâng cao`, `Icon/ItemHammer15`)
    - `150443` (`Búa đập trứng`, `ItemHammer11`)
  - `C→S 572` (`0x129aa58`): thông báo đổi/dùng hết viên ngọc (`egg_id >= 2000` xoay `mmarble_seq` độc lập với `egg_seq`, không trả `292/293` để giữ nguyên quà trúng và loại búa đang chọn).
  - `C→S 568` (`0x1299442`): đập ngọc nguyên tử SQLite → `S→C 290` với bảng quà riêng cho `MMarble`.

## 3. Hũ Ngọc (`MarbleCoin` — `CBbokkiDlg` tại `0xc01b70..0xc16510`)
- Vật phẩm chìa khóa xác thực trong `fxstock1..2.ini` (`type = 34`):
  - `150565` (`Chìa khóa báu thú`, `Icon/ItemBbokkiKey00`)
  - `150583` (`Chìa khóa báu thú+`, `Icon/ItemBbokkiKey01`)
  - `150946` (`Chìa khóa rồng thần`, `Icon/ItemBbokkiKey05`)
- Luồng gói tin đầy đủ:
  1. **Mở hộp thoại (`C→S 586` → `S→C 328`):**
     - `C→S 586` (`0xbec5c0`): `u8 player_idx`.
     - `S→C 328` (`sub_D85AF0` → `sub_12A9B00` → `CBbokkiDlg`): `u8 player_idx`, `u32 preferred_coin_sys_id`, `u8 bonus_flag`.
  2. **Tải danh sách chìa & số lượng (`C→S 587` → `S→C 329`):**
     - `C→S 587` (`0xc06ed0`): `u8 player_idx`.
     - `S→C 329` (`sub_C07FF0`): `u8 reset_idx`, `u32 count`, lặp `count` lần:
       - `u32 coin_sys_item_id` (lưu vào vector `this + 0x83BC`, đọc qua `sub_C075F0`)
       - `u32 owned_coin_count` (lưu vào vector `this + 0x83C8`, đọc qua `sub_C07640`, hiển thị bằng `sub_C07B50` và trừ sống bởi `sub_C03220`)
  3. **Đập Hũ Ngọc (`C→S 588` → `S→C 290` + `S→C 331`):**
     - `C→S 588` (`0xc04120`): `u8 player_idx`, `u8 jar_slot_idx (0..11)`, `u8 use_count (1..3)`, `u8 is_bonus`, `u8 is_blood`, `u32 coin_sys_item_id`.
     - Server trừ nguyên tử `use_count` chìa `kr-sysitem-{coin_sys_id}` trong SQLite, quay bảng thưởng riêng theo loại chìa, cộng quà nguyên tử trong SQLite và trả `S→C 290` (`CBbokkiDlg::sub_C03220` mở nắp hũ, hiện quà, trừ số chìa sống) + `S→C 331` (`sub_C083E0`: `u8 ok, u8 player_idx, u32 coin_sys_id, u8 is_bonus, u8 trigger_bonus_anim, u32 gauge_add`).
  4. **Làm mới / Thử lại / Chế độ Máu / Chế độ Bonus:**
     - `C→S 589` (`0xc06ff7`): `u8 player_idx, u32 coin_sys_id, u8 flag` → `S→C 331` + `S→C 329`.
     - `C→S 590` (`0xc07096`): `u8 player_idx, u8 is_blood, u8 is_bonus, u8 flag` → `S→C 331` + `S→C 329` (làm mới 12 hũ).
     - `C→S 591` (`0xc086cf`/`0xc09394`/`0xc096c2`): chuyển/thoát Blood mode → `S→C 332 (u8 flag)` + `S→C 329`.
     - `C→S 592` (`0xc098d4`/`0xc09a6b`): `u8 player_idx, u32 coin_sys_id, u8 enter_bonus, u8 flag` → `S→C 330` (bảng 12 ô thưởng Bonus: `u32 count`, lặp 6×`u32`: `slot_idx, field_b, reward_sys_id, qty, field_e, field_f`) + `S→C 331`.
     - `C→S 564` (`0xc08801`): đóng hộp thoại (no-op sạch).
