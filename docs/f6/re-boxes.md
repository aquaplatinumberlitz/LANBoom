# RE Hồ sơ F6-06: `BigLuckBox` (`CBigLuckBoxDlg`) & `SelectionBox` (`CSelectionItemBoxDlg`)

> Bản mục tiêu: `CA.exe` (`KR 00967` / `kr-full.exe`) · Kiểm chứng trực tiếp bằng IDA Pro trên `kr-full.exe.i64`.

## 1. `BigLuckBox` — Rương Siêu May Mắn (`CBigLuckBoxDlg`)

### 1.1 Điểm vào & Cờ mở khóa (KHÔNG cần vá `.exe`)
- Nút thanh công cụ sảnh: `GlobalUI/BtBigLuckBox` (Command ID `6030`, Group `0`, Kind `3`) và nút trong Siêu thị `Shop/S_BtBigLuckbox`.
- Cờ hiển thị `S→C 719`: `(group = 0, kind = 3, enabled = true)`. Hàm cổng `0x004910bd` **trả về `1` nguyên bản** — không cần vá bất kỳ byte nào của `CA.exe`.
- Có sẵn 15 vật phẩm hộp `type = 34` trong `fxstock1..3.ini` với đầy đủ biểu tượng `Icon/ItemBigLuckBox00..15`, nổi bật:
  - `150732` (`Icon/ItemBigLuckBox00` — Hộp quà)
  - `152052` (`Icon/ItemBigLuckBox01` — Hộp quà nhân vật)
  - `152053` (`Icon/ItemBigLuckBox02` — Hộp quà thú cưng)
  - `152054` (`Icon/ItemBigLuckBox03` — Hộp quà bom nước)
  - `153591` (`Icon/ItemBigLuckBox15` — Hộp quà 2019)

### 1.2 Chuỗi gói tin mở & quay `CBigLuckBoxDlg`
1. **Mở hộp thoại (`C→S 575` / `0x23f` → `S→C 295` / `0x127`):**
   - `CGlobalButtonDlg::sub_BEC400` (`case 3:` tại `0xbec645`) và `CShopStage::sub_1076A30` (`0x1076c67`) gửi **`C→S 575`**:
     - `u8 player_idx` (`0` = 1P)
   - Server trả **`S→C 295`** (`sub_D85A30`):
     - `u8 player_idx` (`<= 1`)
     - `u32 preferred_box_sys_item_id` (`0` = tự chọn hộp có số lượng nhiều nhất trong túi, hoặc chỉ định mã hộp cụ thể)
   - `sub_D85A30` gọi `sub_12A9CB0` → khởi tạo `CBigLuckBoxDlg` (`0xbb41e0`) và chạy `DoModal()` (`0x15037f7`).
2. **Tải danh sách hộp (`C→S 753` / `0x2f1` & `C→S 724` / `0x2d4` → `S→C 682` / `0x2aa`):**
   - Trong `CBigLuckBoxDlg::OnInitDialog` (`0xbb4d16`), client gọi `sub_BB6220` gửi **`C→S 753`** (payload rỗng). (`sub_BB61A0` cũng có thể gửi `C→S 724` payload rỗng khi làm mới).
   - Khi hộp thoại modal đang mở, `CBigLuckBoxDlg::sub_BB5670` đón trực tiếp **`S→C 682`** và gọi `sub_BB5750`:
     - `u8 box_count`
     - lặp `box_count` lần: `u32 box_sys_item_id`
   - Client tự đối chiếu từng `box_sys_item_id` với `CSysItemMgr` (`sub_11E0E40`) và `CInventory` (`sub_11CFF80`) để lấy số lượng đang sở hữu, sắp xếp và chọn hộp khớp `preferred_box_sys_item_id` hoặc hộp có số lượng nhiều nhất. Hai nút mũi tên trái/phải (`BtLeft`/`BtRight`) chuyển qua lại giữa các hộp trong danh sách này.
3. **Mở rương (`C→S 563` / `0x233` → `S→C 290` / `0x122`):**
   - Sau khi người chơi bấm mở rương (`0xbb6290` → `sub_BB5EA0(1)` chạy hoạt ảnh xuất hiện), `sub_BB5D10` (`0xbb5d91`) gửi **`C→S 563`**:
     - `u8 player_idx` (`this+252`)
     - `u32 box_sys_item_id` (`this[64]`)
   - Server trừ nguyên tử 1 hộp `kr-sysitem-{box_sys_item_id}` trong SQLite, quay bảng thưởng **riêng theo từng loại hộp** (Tiện ích/Nhân vật/Thú cưng/Bom nước/Đặc biệt), cộng quà nguyên tử trong SQLite (có hoàn Vàng nếu trùng vật phẩm vĩnh viễn) và trả **`S→C 290`** (`encode_gachapon_result_290_ok` / `_err`).
   - `CBigLuckBoxDlg::sub_BB54F0` nhận `S→C 290`, chạy hoạt ảnh vỡ hộp (`Gachapon/BigLuckBox_Break`) & hiệu ứng quà (`Gachapon/BigLuckBox_ItemEffect`), trừ trực tiếp số lượng hộp và thêm quà vào túi sống.
4. **Đóng hộp thoại (`C→S 564` / `0x234`):** `sub_BB60E0` (`0xbb6115`) gửi `C→S 564` (payload rỗng) → server trả no-op sạch.

## 2. `SelectionBox` — Hộp Chọn Đồ (`CSelectionItemBoxDlg`)

### 2.1 Điểm vào & Đăng ký `CSysItem` (KHÔNG cần vá `.exe`)
- Hàm cổng `0x00d95ae0` (`IsSelectionBoxEnabled`) **trả về `1` nguyên bản**.
- Trong `sub_1174FC0` (`CMyPage` sử dụng vật phẩm trong Túi đồ), nhánh **`case 86:`** (`item_type == 86`, dòng 814) kiểm tra `sub_D95AE0() != 0` rồi gửi **`C→S 774`** (`0x306`).
- `fxstock0..3.ini` gốc không bán trực tiếp vật phẩm `item_type = 86` vì đây là hộp sự kiện; server đăng ký sẵn bản ghi `CSysItem` `item_type = 86` trong `S→C 51` (`account_serving.rs`):
  - `700100`: `Hộp chọn quà LANBoom` (`LANBoom Selection Box`, `Icon/ItemBigLuckBox00`)
  - `700101`: `Hộp chọn bom nước` (`Water Bomb Selection Box`, `Icon/ItemBigLuckBox03`)

### 2.2 Giao thức trọn vẹn (`C→S 774` → `S→C 744` → `C→S 773` → `S→C 745`)
1. **Mở hộp chọn đồ (`C→S 774` / `0x306`, `0x117571e`):**
   - `u8 player_idx`
   - `u32 box_sys_item_id`
2. **Danh sách quà chọn (`S→C 744` / `0x2e8`, `0xd6689d → sub_D787F0`):**
   - `u8 player_idx`
   - `u32 box_sys_item_id`
   - `u32 item_count`
   - `blob32 CISmartStream` (`[0x18, u32_le(1 + inner_len), 0x00, ...inner]`) lặp `item_count` lần:
     - `u32 sys_item_id` (`CItemSlotInfo +4`, `sub_C74830`)
     - `u32 qty` (`CItemSlotInfo +8`, `sub_C74730`, hiển thị `TimeLimitShop_Count` cho vật phẩm cộng dồn)
     - `u32 period_days` (`CItemSlotInfo +12`, `sub_C74850`; `0` hoặc `100000` = vĩnh viễn, ngược lại hiện `TimeLimitShop_Period`)
     - `str32 desc` (`u32_le len` + chuỗi mô tả CP949/949x)
     - `SYSTEMTIME` 16 byte (`sub_14E9DA0` → `sub_1497480`, dùng `encode_systemtime_16`)
   - Client lập tức gọi `CSelectionItemBoxDlg::DoModal()` (`sub_15037F7`).
3. **Xác nhận chọn quà (`C→S 773` / `0x305`, `sub_C708F0` tại `0xc70a61`):**
   - Sau hộp xác nhận `SelectBox_CheckSelect`, client gửi 9 byte:
     - `u8 player_idx`
     - `u32 box_sys_item_id`
     - `u32 selected_idx` (chỉ số 0-based trong danh sách của `S→C 744`)
4. **Kết quả chọn quà (`S→C 745` / `0x2e9`, `sub_D78990 → sub_C70190`):**
   - `u8 ok` (`1` = thành công, `0` = lỗi)
   - Nếu `ok == 1`: `u32 chosen_sys_item_id` → client cập nhật hiệu ứng nhân vật/túi (`sub_C72D50`) và đóng `CSelectionItemBoxDlg` (`sub_C708C0`). Server gửi kèm **`S→C 224`** đồng bộ túi sống để trừ hộp và hiện ngay vật phẩm đã chọn trong Túi đồ.
   - Nếu `ok == 0`: `u8 err_code`:
     - `1`: `SelectBox_InvalidRequest`
     - `2`: `CantUseLucciBox`
     - `3`: `CantBuyExceed`
     - `4`: `SelectBox_InvenFull`
     - `5`: `SelectBox_AlreadyHasItem`
