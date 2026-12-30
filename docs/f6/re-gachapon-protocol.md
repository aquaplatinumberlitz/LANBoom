# Hồ sơ RE Giao thức Gachapon thống nhất (`CGachaponSingleton` — `KR 00967`)

> Nguồn đối chứng: `kr-full.exe` (unpacked `KR 00967`, ImageBase `0x400000`) + pack `.idx`/`.idd` gốc của `/home/admin/boom/clients/kr-00967`.

## 1. Kết luận quan trọng về F6-01 Quay BingBing (`럭키빙빙`) so với các máy quay còn sống

Tất cả các hộp thoại quay thưởng/đập trứng/mở rương trong `KR 00967` đều dùng chung một động cơ mạng duy nhất là **`CGachaponSingleton`** (`0x12a9800..0x12ab600`) thông qua giao diện **`IGachaponHandler`** (vtable gốc `0x1748c58`), nhưng trạng thái bật/tắt trong mã máy `CA.exe 00967` khác nhau rõ rệt:

| Chức năng | Lớp UI | Hàm mở | Hàm kiểm tra bật | Nút `S→C 719` (`cat=0`) | Tình trạng trong `CA.exe 00967` gốc |
|---|---|---|---|---|---|
| **Quay BingBing (`럭키빙빙`)** | `CBingBingDlg` (`0x12a2080`) | `0x12a9870` | **`0x4960a0`** = `xor al, al; ret` (đã mở khóa 2 byte `32 c0 → b0 01` bởi `tools/f6_bingbing_assets.py`) | `(0, 5)` `GlobalUI/BtBingBing` + `Shop/S_BtLucky` | **Hồi sinh thành công 100%!** Toàn bộ 10 hoạt ảnh `Gachapon/*` (`DaoLotCard..KephiLotCard`, `LotShutter`, `ChoiceItem`), khung `S_DlgLot01..04`, nút `S_BtLucky`/`S_BtLotReset` và âm thanh `Wave/Ui_Gachapon*` đều còn nguyên trong `KR 00967`. Chỉ cần vá 2 byte `0x4960a7` + bổ sung `GlobalUI/BtBingBing` (lấy nguyên bản từ Boom VN `vn-116/fx.idx -> GlobalUI/BtGachapon`) + `Shop/S_BtLotGetFive` (đóng theo thứ tự chỉ mục `.idx` tăng dần không phân biệt hoa thường). |
| **Đập trứng may mắn (`알쏭달쏭 쾅쾅`)** | `CBasketDlg` (`0x1293430`) | `0x12a99f0` | **`0x4960b0`** = `!IsDisabled(5)` (**BẬT SẴN**) | `(0, 0)` `GlobalUI/BtBasket` + `Shop/S_BtLuckyBasket` | **Sống 100%, đủ 52 ảnh**, hoạt động ngay trên `CA.exe` chưa vá. |
| **Ngọc Phép / Hũ Ngọc (`매직마블`)** | `MarbleCoin` (`0xc02130`) | `0x12a9b00` | **`0xbfab30`** = `!IsDisabled(0x28)` (**BẬT SẴN**) | `(0, 1)` `BtMMarble` / `(0, 2)` `BtMarbleCoin` | **Sống 100%, đủ 118 ảnh**, hoạt động ngay trên `CA.exe` chưa vá. |
| **Rương Siêu May Mắn (`빅럭박스`)** | `CBigLuckBoxDlg` (`0xbb41e0`) | `0x12a9cb0` | *(Không chặn)* (**BẬT SẴN**) | `(0, 3)` `GlobalUI/BtBigLuckBox` + `Shop/S_BtBigLuckbox` | **Sống 100%, đủ 42 ảnh**, hoạt động ngay trên `CA.exe` chưa vá. |
| **Rương Kho Báu (`TreasureBox`)** | `CTreasureBoxDlg` (`0x1334200`) | `0x12a9d90` | **`0x12ab580`** = `xor al, al; ret` (**LUÔN FALSE**) | — | **Bị Nexon biên dịch tắt cứng.** |

> **Quyết định kỹ thuật:** Nhánh cô lập `feat/f6-full` đã hồi sinh **cả F6-01 Quay BingBing (`CBingBingDlg`) và F6-02 Đập trứng may mắn (`CBasketDlg`)** dùng chung động cơ `CGachaponSingleton` (`S→C 290` với ngày giờ Windows OLE `DATE` thật + giao dịch SQLite nguyên tử). Công cụ tái lập asset & mở khóa 2 byte client nằm tại `tools/f6_bingbing_assets.py`.

## 2. Bảng Opcode đã xác nhận từ `kr-full.exe`

### Đường `C→S` (Client gửi lên Server)

| Opcode | Hex | Nguồn gọi (VA) | Payload theo thứ tự byte | Ý nghĩa |
|---|---|---|---|---|
| **562** | `0x232` | `CBingBingDlg` (`0x12a4c1e`) | `u8 card_or_mode`, `u32 coupon_sn`, `u32 count` (`1` hoặc `5`) | Quay/lật thẻ BingBing |
| **563** | `0x233` | `CBigLuckBoxDlg` (`0xbb5d91`) | `u8 box_type`, `u32 item_sn` | Mở Rương Siêu May Mắn |
| **564** | `0x234` | `CBingBingDlg` (`0x12a46ea`), `CBasketDlg` (`0x129980f`) | *(rỗng)* | Đóng hộp thoại / hủy trứng đang đập |
| **568** | `0x238` | `CBasketDlg` (`0x1299442`) | `u8 slot_mode`, `u32 field_a`, `u32 sys_item_id`, `u32 egg_id`, `u32 hammer_sn`, `u32 extra`, `u8 flag1`, `u8 flag2` | Đập trứng may mắn bằng búa |
| **569** | `0x239` | `CBasketDlg` (`0x129491a`) | `u8 basket_type` (`0` = thường, `1` = sự kiện) | Xin danh sách giỏ trứng khi mở bảng → `S→C 292` |
| **570** | `0x23a` | `CBasketDlg` (`0x12949a1`) | `u8 slot_mode` (`0` = thường, `1` = sự kiện) | Xin số lượng trứng tồn kho theo `egg_id` → `S→C 293` |
| **571** | `0x23b` | `GlobalUI/BtBasket` & `Shop/S_BtLuckyBasket` (`0x1076adb`) | `u8 mode` (`0` = thường, `1` = sự kiện) | Yêu cầu mở hộp thoại Đập trứng → Server trả `S→C 294` |
| **572** | `0x23c` | `CBasketDlg` (`0x129aa58`, gọi tự động từ `0x12965fa` khi nhận `S→C 290` và từ nút `TRỨNG MỚI` `0x1298e3b`) | `u32 egg_id`, `u8 slot_mode` | Thông báo bỏ/dùng hết khay trứng hiện tại (server xoay `egg_seq` và **không** trả `S→C 292/293`, tránh gọi `0x1294e20` xóa mất quà trúng và tự nhảy sang loại búa nhiều nhất) |
| **591** | `0x24f` | `MarbleCoin` (`0xc096c2`) | `u8 tab`, `u8 mode` | Mở/tráo Hũ Ngọc |
| **592** | `0x250` | `MarbleCoin` (`0xc098d4`, `0xc09a6b`) | `u8 tab`, ... | Đập Bi Ngọc |

### Đường `S→C` (Server trả về Client)

Điểm phân phối chính tại `CStage::OnPacket` (`0xd68c90`, bảng nhảy `0xd6bcfc` / `0xd6b974`). Mọi opcode không nằm trong nhánh chính đi qua `0xd6b64c → 0xd6b81d` gọi `CGachaponSingleton::OnPacket` (`0x12a9ec0`):

| Opcode | Hex | Handler (VA) | Cấu trúc Payload | Ý nghĩa |
|---|---|---|---|---|
| **290** | `0x122` | `0x12aa2c0` | Xem mục 3 bên dưới (`ok=0` lỗi, `ok=1` trúng thưởng + `CISmartStream`) | Kết quả quay/đập chung của toàn bộ `CGachaponSingleton` |
| **292** | `0x124` | `CBasketDlg::0x129ac60` | `u32 count` (`>0`), `CISmartStream` gồm `count` mục: `(u32 egg_id, u32 hammer_sys_item_id, u32 field_c, str32 egg_template_prefix, u8 egg_color)` — trong đó `egg_template_prefix` là tiền tố template trong `fx.idd:ObjectTable/ObjectTable` ghép qua `%s%.2d` (`0x129f8b0`): `"Egg/Basic"` (`Egg/Basic00..05`) cho `CBasketDlg`, `"Egg/Marble"` (`Egg/Marble00..09`, `Egg/MarblePrecious`) cho `MMarble` | Danh sách giỏ trứng, búa tương ứng & tiền tố hoạt ảnh trứng |
| **293** | `0x125` | `CBasketDlg::0x1294c20` | `u32 count`, `count × (u32 egg_id, u32 stock_qty)` | Số lượng trứng còn lại ứng với từng `egg_id` của `S→C 292` (tối đa `9999`) |
| **294** | `0x126` | `0xd85940` | `u8 mode (0..1)`, `u8 flag`, `u32 item_id` | Server chủ động mở `CBasketDlg` |
| **295** | `0x127` | `0xd85a30` | `u8 mode (0..1)`, `u32 item_id` | Server chủ động mở `CBigLuckBoxDlg` |
| **328** | `0x148` | `0xd85af0` | *(mở `MarbleCoin`)* | Server chủ động mở Hũ Ngọc |
| **429** | `0x1ad` | `0x12aade0` | *(kết quả mở rộng khi `0xbb9b30` bật)* | Kết quả mở rộng MarbleCoin / Gachapon |

## 3. Chi tiết byte gói `S→C 290 (0x122)` (`0x12aa2c0`)

- **Nhánh lỗi (`u8 ok == 0`):**
  1. `u8(0)`
  2. `u32 err_a`
  3. `u32 err_b`
  4. `i8 err_code` (nếu `== 3` đọc thêm `u8`, nếu `== 7` đọc thêm `u32`)
  → Chuyển tới `IGachaponHandler::vtable[1]`.

- **Nhánh thành công (`u8 ok != 0`, dùng `1`):**
  1. `u8(1)`
  2. `u8 slot_or_kind` (`0` = thường, `1` = basket)
  3. `u32 consumed_item_sn` (nếu `> 0`, client gọi `0x12aaf50` trừ số lượng vật phẩm búa/phiếu trong túi)
  4. `u32 consumed_qty` (thường `1`)
  5. `u32 bonus_coupon_add` (nếu `> 0`, cộng phiếu thưởng)
  6. `f64 timestamp_date` (8 byte `vt+0x48` — **bắt buộc** là Windows OLE Automation `DATE` hợp lệ `>= 1970`, tức `25569.0 + unix_sec / 86400.0`; truyền `0.0` sẽ làm `ATL::CTime` trong `0x11aece0` ném `CAtlException` và văng client!)
  7. `u8 result_flag`
  8. `u32 param_a`
  9. `u8 is_offline_prize` (`0` = cộng trực tiếp vào túi đồ sống qua `0x11aece0`)
  10. `u8 is_multi_mode` (`0` = gọi `IGachaponHandler::vtable[2]`)
  11. `u8 is_alt_mode` (`0`)
  12. `u32 param_b`
  13. *(Bỏ qua 2 `u32` vì `0x12ab580` trả `false` trong `KR 00967`)*
  14. `CISmartStream` (`[0x18, u32_le(1 + inner.len()), 0, ...inner]`):
      - `u8 reward_count`
      - Lặp `reward_count` lần:
        - `u32 item_sn`
        - `u32 sys_item_id`
        - `u32 term_or_expire` (`0` = vĩnh viễn)
        - `u32 qty`
        - `u32 extra_flag`
        - `str32 prize_label` (`u32_le len` + bytes)
        - `u8 is_offline_prize_popup` (`0x12aa5e7 → [ebp-0xf0] → 0x12aa856`; **phải là `0`** cho lượt quay/đập trực tiếp, khác `0` sẽ hiện `BẢNG THÔNG BÁO` *"Quà nhận được khi bạn vắng mặt: %s"*!)
        - `u8 sub_item_count` (thường `1` để client chèn vật phẩm thật vào túi)
        - Lặp `sub_item_count` lần: `u32 sub_sys_item_id`, `u32 sub_term`, `u32 sub_qty`
      - `u8 extra_display_count` (thường `0`)
      - Lặp `extra_display_count` lần: `u32 sys_item_id`, `u32 qty`

## 4. Vật phẩm búa/vé gốc đã xác nhận trong `fxstock1..2.ini` (`KR 00967`)

> **Lưu ý về bảng quà:** Client `KR 00967` **không** chứa bảng quà hay tỉ lệ rơi của `CBasketDlg` (toàn bộ nằm phía server Nexon gốc). Các bảng quà riêng cho từng búa trong `f6_gachapon.rs` mang nhãn `source=design`, dùng `sys_item_id` thật đã kiểm tra icon có mặt trong pack KR và định hướng theo chủ đề trên Namu Wiki (`크레이지_아케이드아이템.txt`).

- `stock_id = 1500590/1500591` → `sys_item_id = 150443` (`스페셜 쾅쾅망치`, `ItemHammer11`) — Búa đập trứng đặc biệt (`900`/`9,000` Vàng)
- `stock_id = 1500592/1500593` → `sys_item_id = 150444` (`스페셜 쾅쾅망치 플러스`, `ItemHammer12`) — Búa đập trứng Plus (`1,200`/`12,000` Vàng)
- `stock_id = 1501440/1600579` → `sys_item_id = 87002` (`쾅쾅 망치(쿠폰용)`, `Icon/ItemHammer` → `Icon/ItemHammer13`) — Búa đập bùm phiếu (`4,500`/`2,700` Vàng)
- `stock_id = 1601121..1601123/1601130/3700058` → `sys_item_id = 87004` (`블루 쾅쾅`, `Icon/ItemHammer03`) — Búa Xanh ấm áp / mùa hè (`900`/`9,000` Vàng)
- `stock_id = 1601124..1601126` → `sys_item_id = 87005` (`블루 쾅쾅 플러스`, `Icon/ItemHammer04`) — Búa Xanh ấm áp Plus (`1,200`/`12,000` Vàng)
- `stock_id = 1500443..1500445/1600627..1600629` → `sys_item_id = 87007` (`하트 쾅쾅`, `Icon/ItemHammer06`) — Búa Tím bùm bùm / kỷ niệm (`900`/`9,000` Vàng)
- `stock_id = 1500446..1500448/1600630..1600632` → `sys_item_id = 87006` (`하트 쾅쾅 플러스`, `Icon/ItemHammer05`) — Búa Tím bùm bùm Plus (`1,200`/`12,000` Vàng)
- `stock_id = 1600555..1600557/1601500` → `sys_item_id = 87011` (`프리미엄 쾅쾅망치`, `Icon/ItemHammer10`) — Búa đập cao cấp Tết/Trung thu (`1,800`/`18,000` Vàng)
- `stock_id = 1501887..1501888/1600730..1600731` → `sys_item_id = 151619` (`성탄 쾅쾅`, `Icon/ItemHammer16` → `Icon/ItemHammer08`) — Búa Noel Phép (`1,500`/`15,000` Vàng)
- `stock_id = 8000281` → `sys_item_id = 150457` (`럭키빙빙_글로리`, `Icon/ItemLottery26`, category `0x22`) — Vé Lucky BingBing Glory
- `stock_id = 8000140` → `sys_item_id = 153450` (`감마데이 가챠폰`, `Icon/ItemLottery30`) — Vé BingBing Gamma
- `stock_id = 8000141` → `sys_item_id = 153451` (`감마데이 황금 가챠폰`, `Icon/ItemLottery31`) — Vé BingBing Hoàng Kim
