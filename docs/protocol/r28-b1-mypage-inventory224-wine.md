# F4/B1: Wine `r28b`–`r28f` — Đồng bộ kho đồ đã mua (`S→C 224` + `S→C 313`, `equip_slot = 255`) và hiển thị trực tiếp trong `내아이템` (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine qua chuỗi `PR #998`–`#1001` (`p424`, `p425`, `p426`, `p427`), nối hoàn chỉnh luồng **mua đồ trên Shop → chuyển trực tiếp sang `마이페이지` (`C→S 79 → 69`) → nạp kho đồ SQLite qua `S→C 224` (`ItemRecord11CE930` với `equip_slot = 255`) → hiển thị biểu tượng, viền chọn và tooltip chính thức (`"계급장효과1 / 365일 이상"`) trong ô số 1 của lưới `내아이템`**, không có lỗi `native_stage_guard` hay ngắt kết nối.
Record JSON ở [r28-b1-mypage-inventory224-wine.json](../evidence/content/r28-b1-mypage-inventory224-wine.json).

---

## 1. Chuỗi triển khai & kiểm chứng (`p424`–`p427`)

1. **`p424` (`#998` `67705f3a`):** Bổ sung `parse_fxstock_item_ids` (`item_key → sys_item_id`) trong `f4_shop_mypage.rs` và `LoadedShopSsi1Catalog::sys_item_id`, phát `S→C 313` (`Inventory313`, `sub_D779C0`) ngay sau `C→S 506` và đồng bộ danh sách `player_inventory` khi vào MyPage (`opcode 69`).
2. **`p425` (`#999` `cba9d5fc`):** Khi bấm `마이페이지` trực tiếp từ trong Shop sau khi đã nhận `S→C 23`, `sub_D75D70` phát gói đồng bộ `C→S 79` (2 byte, không cần reply) trước `C→S 69`. Mở `79` trong `ShopProbeCounts` (`room.packet` vẫn xử lý `Loading 79` trong phòng trước).
   * **`f4-b1-inventory-r28b` & `f4-b1-inventory-r28c` (`exit=0`, `0` ngắt):** Mở sạch `마이페이지` ngay trên Shop; mua thành công món thứ 2 là **`계급장효과1`** (`item_key = 1600033`, `sys_item_id = 16`, `40,000 Lucci`), hiện `"계급장효과1를(을) 구매하였습니다."`, HUD và MyPage cùng giảm `100,030 → 60,030`.
3. **`p426` (`#1000` `d5912136`):** Chuyển đồng bộ MyPage sang điền trực tiếp `ItemRecord11CE930` vào `Inventory224` (`S→C 224`, `sub_11CE4C0`) để `sub_11CDE80` nạp cả vector túi (`+123852`) và bảng tra (`+36`).
4. **`p427` (`#1001` `e4d642e4`):** Kiểm chứng tĩnh IDA trên `sub_117E750` xác định trường `equip_slot` (`+0x54`, tức `ItemRecord11CE930.b` và `Inventory313Lookup.e`) phải bằng **`255` (`0xFF`)** để đưa vào túi chưa trang bị (`sub_1184B70` — hiển thị trong lưới 8 ô `내아이템`), còn `0` được xếp vào slot đã trang bị (`sub_1180380`). Sửa `0 → 255` cho cả `S→C 224` và `S→C 313`.

---

## 2. Nghiệm thu toàn phần `f4-b1-inventory-r28e-3` & `f4-b1-equip-r28f`

* **Bundle:** `f2f3-f4-probe-r28e`, `git_head` `e4d642e43a4fb957b26cce686200dbc6a4a0bfe4`, SHA-256 `kr-service`: `7a5fde64e6bafbc4fa1c563e6d6c36721a96eb567744ac40e6820e02b63be3e3`.
* **Cờ:** `F4A_ENABLE_ECONOMY=1`, `F4A_PROJECT_OWN291_LEVEL=1`, `F4_ENABLE_SHOP_20_REPLY=1`, `F4_ALLOW_SHOP_521_746=1`, `F4_ENABLE_B4_LIVE_PROBE=1`, `F4_SHOP_BROWSE_PROBE=1`, `F4_SHOP_BUY_PROBE=1`, `F4_SHOP_BUY_TAB=deco`, `F4_SHOP_BUY_CONFIRM_XY=388,556`, `F4_SHOP_BUY_TO_MYPAGE=1`, `F4_MYITEM_EQUIP_SLOT1=1` (ở `r28f`), `F4_SEED_LUCCI=B:100000`, `P113_DEFAULT_MAP=Tomb12`, `catalog-f1c`, `phase_f4_ui.py`.
* **Kết thúc sạch:** `F4_UI_PROBE_COMPLETED`, `namespace_exit: 0`, `scratch_removed: true` (`4,632,986,162` byte ở `r28e-3` và `4,632,986,327` byte ở `r28f`), **`0` lỗi `native_stage_guard`**, **`0` ngắt kết nối bất thường**.
* **Chuỗi wire live trên Client B (`CookieB`, `player_id = 2`):**
  * Mua `계급장효과1` (`tab 치장`): `C→S 506 (item_key = 1600033, currency = 1)` → `S→C 135 (lucci = 60030)` + `S→C 313 (sys_item_id = 16, qty = 1, equip_slot = 255, 16B)` + `S→C 229 (22B, ledger_id = 4, lucci_spent = 40000, remain_lucci = 60030)`.
  * Bấm `마이페이지` trực tiếp trong Shop: `C→S 79 (2B)` → `C→S 69` → `S→C 69 (5B)` + `S→C 23` single-player (`level = 1, lucci = 60030, bag_pages = 5`) + **`S→C 224` (`31B`, `emitted = 1`, `sys_item_id = 16`, `equip_slot = 255`, `d = 2,400,000h`)** + `S→C 70 (313B)`.
* **Kiểm chứng giao diện thật (`s2-shop-buy-myitem-B` & `s2-myitem-after-equip-B`):**
  * Ô số 1 của lưới 8 ô `내아이템` (trang `01..05`) hiển thị đúng biểu tượng **`계급장효과1`**.
  * Khi bấm chọn ô số 1 tại `(589, 505)`, client bật viền vàng và tooltip chính thức **`"계급장효과1 / 365일 이상"`**.

---

## 3. Bước kế tiếp (`r29`)

* Thử thao tác trang bị/tháo (`double-click` thật / `right-click` → `C→S 519`/`566` → `S→C 235`), đồng thời chuyển trọng tâm sang các cụm còn lại của Pha B: **B4** (F5 CHOCO `730`/`763` + CustomMap vào phòng + F6 event), **B3** (F3 PvE `C→S 180` / boss / kết thúc màn) và **B2** (`Baseball01`/`Kart02`/`Bula00`).

## 4. Đối chứng CP432 · Kho và quyền nhân vật

Ở 00967, `11CE930 → 11CB9B0` đọc tám byte trước số giờ. `11CB740`
kiểm năm từ 2100, còn `11CB780` đọc số giờ riêng. Thử thay riêng giờ
bằng 0 hoặc −1 vẫn thấy số giờ sai trong tiêu đề. Mã ngày OLE dạng
double LE (73.051 ngày từ 30/12/1899 cho 01/01/2100) bỏ được thời hạn
trên tên nhân vật và tooltip món vĩnh viễn. Với món thuê, gửi ngày hết hạn
từ DB và số giờ làm tròn lên. Đã thấy 2 ngày 5 giờ cho 53 giờ còn lại,
không suy cách đếm dưới một giờ từ mẫu đó.

224 phục vụ cả lưới túi lẫn chọn nhân vật. Chỉ ở Unlock All, bổ sung quyền
nhân vật còn thiếu trong ô avatar (144, riêng 8–11 tại 152–155), không
đặt ở ô 255. Chặn việc 512/770 ghi ngược quyền tạm thành mua miễn phí.
Trên Wine VI, khi đổi nhân vật từ Trang cá nhân, chuỗi 771 → [770] → 79
→ 114 → 512 (mode 3) có thể tạm tháo toàn bộ đồ. Mở lại thấy 512 mode 9
đảo ngược. Thao tác tháo ô 218 thông thường không có 79 ở giữa.

**CP434, gắn đồ trong cùng lần đổi nhân vật.** Gắn +15 từ túi sau khi chọn
nhân vật 8: gói mode 3 chứa (218,99) cùng bốn lần tháo tạm và các ô
quyền. CP432 bỏ cả gói nên lần mở sau mất +15. Chỉ lưu các ô trang bị
mỹ phẩm có mặt trong danh mục, còn sở hữu và đang gắn; bỏ qua tháo tạm,
không cấp món mới. Lần mở tiếp, 224 đã hiện đúng nhưng mode 9 còn gửi
(255,99). Không lưu gói đảo nếu đó là 512 kế tiếp sau chuỗi trên trong
sảnh. Vẫn chuyển gói cho xử lý gameplay. Sau khi mở lại, tháo thật 218
vẫn lưu, 217 còn nguyên. Thứ tự ngược (tháo trước, đổi sau) trên bản
chẩn đoán vẫn gắn lại 218, cần phân biệt với tháo tạm. Chưa xác minh lưu
lựa chọn nhân vật sang phòng hoặc mọi loại trang bị.

**CP435, tháo trước khi đổi.** Ở chuỗi đóng trên, gói 512 vẫn liệt kê
tháo cả khi chỉ đổi nhân vật. Cùng thao tác đổi, 770 trước 79 giữ các mã
12, 16, 150360, 99, 150361 khi không tháo; mất 99 khi tháo +15, mất 16
khi tháo huy hiệu, mất cả hai khi tháo cả hai. Chỉ ghi tháo loại 5/6
nếu 512 báo ô 255, mã vắng trong 770 và hai danh sách có chung ít nhất
một mã trang bị nhận diện được. Chỉ nhận đúng một nhóm 0, một ô 0,
1–16 mã với chiều dài khớp. Gói thiếu, rỗng hoặc khác cấu trúc không
cho phép suy ra tháo. Chưa khẳng định trường hợp tháo sạch mọi ô.

Đo riêng GE-BUG-016, S1 thử `3cd51b8bd8b9`: giữ +15 và Kèn, mở
phòng mới sau mỗi lần đeo → tháo → đeo 217 ở cấp 585. Kho vẫn 7 món;
chỉ ô 217 đổi. Cả hai máy cho cùng ảnh 16×14 ở (107,161) trong 4
khung cuối mỗi lượt. 1600033 là `Item/LevelIcon000` loại 5. Không
suy từ `slot_decos=0` rằng thiếu mọi hiệu ứng: loại này dùng trường
`key` riêng. Chưa xác minh hiệu ứng mong đợi, không chấm PASS.


**CP444, hồi quy trên gói sửa Hợp sức.** S1 `68dfddb4f357`,
LANBoom `c973d3cb0938`, Wine VI. Các lô `qa1123-…171` dùng tài khoản
và dữ liệu riêng theo ca. switch và suite đổi nhân vật, bỏ và gắn lại
217/218, đóng mở lại trang cá nhân. review kiểm Unlock All không bơm
đồ, cấp tối đa, Xu trong cửa hàng và Vàng trang cá nhân. shop kiểm
mua, dùng lại món boom 153198, hủy rồi xóa, tặng quà và đăng nhập lại
để xem ở bên nhận. visual kiểm hộp thoại, bán và các mẫu ảnh đã ghim;
không suy rộng toàn bộ danh mục. pet đổi Bunny → Dragoni → Bong,
cho ăn và kiểm UI, 583, đồ và số dư. rent phân biệt thời hạn boom
thuê với vĩnh viễn. Bảy lô đạt 21 ID riêng; RC3-9 và RC3-10 được
kiểm ở hai cấu hình. Xem các lô tại [STATUS](../qa/STATUS.md).
