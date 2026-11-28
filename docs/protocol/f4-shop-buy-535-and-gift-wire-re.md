# F4 B1: Wire mua giỏ 535, tặng 524, kết quả 229 và Lucci 135 (Wave AB, p306)

Nguồn là KR 00967, IDA headless trên bản sao IDB khớp SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`, image base `0x400000`. Các VA và nhánh bên dưới là `kr_static/confirmed` trong client, trừ chỗ ghi rõ mức khác. Xem [metadata và cách tái lập](../evidence/content/f4-shop-buy-535-and-gift-wire-re.json). Phần này đối chiếu [#876](f4-shop-catalog-and-lucci-check-re.md), [#867](f4-packet23-and-shop-handshake-re.md) và [#857](f4-shop-mypage-entry-gates-re.md); không xác nhận trình tự giao dịch phía server.

## Quy ước wire

Bảng ghi payload sau opcode. Các số là primitive có kiểu của KR: writer `u8` dùng `0x14EBC50` hoặc `0x14EBEE0` (cùng virtual `+0x34`), `u32` dùng `0x14EBD90` (`+0x3C`), và chuỗi `str` dùng `0x14EC5E0 → 0x14EC600`. Reader dùng `+0x3C/+0x40/+0x44/+0x48` cho `u8/u16/u32/u64`, `+0x38` cho bool đọc một `u8` rồi chuẩn hóa thành `!=0`, và `+0x50` cho chuỗi có độ dài.

Ở chế độ mã hóa KR, `u8/u16/u32` dùng XOR lần lượt `0x5A/0xA569/0x96CA5395`, số nhiều byte theo thứ tự big-endian. Chuỗi là độ dài byte `u16` rồi dữ liệu mã hóa theo các khối 4/2/1 byte, không có NUL cuối do writer thêm. Primitive có nhánh không XOR khi mode không phải 1 hoặc 2; `u16/u32` vẫn big-endian ở nhánh đó. Các writer trong lát cắt này dùng API có kiểu, không chép byte thô, struct item hay dữ liệu số dư từ bộ nhớ ra wire. Giá trị literal `0` và `1` dưới đây là giá trị trước encode.

## C→S 535: mua các dòng đã chọn

Command `6105` từ `0x107105E` gọi `0x10723F0`. Writer chỉ dựng `535` khi `0x1043D20(0xCA7200()) != 0` (field `+0x14`). `0x11A4180` gom khóa từ các mục có record khác null và `0x1199A60(record) != 0`. Payload mở đầu bằng `u32 stageContext` lấy từ `stage+0xDD60`, rồi `u32 recordCount` lấy từ danh sách đã gom qua `0x5949A0`; count không lấy trực tiếp từ field dùng làm guard. Mỗi khóa được tra lại qua `0x119D400`; writer ghi một record theo đúng thứ tự:

| # | Kiểu | Getter / ý nghĩa có căn cứ |
|---:|---|---|
| 1 | `u32` | `0x1199CE0`: khóa record catalog đem tra. |
| 2 | `u32` | `0x1199F40` (`item+0xD4`); ý nghĩa trên server chưa biết. |
| 3 | `u32` | `0x1199FE0` (`+0x110`); metadata dạng cờ, gồm bit được helper giá kiểm. |
| 4 | `u32` | `0x1199E00` (`+0x68`): số lượng; UI dùng `ItemPieces`. |
| 5 | `u32` | `0x1199F20` (`+0xC8`): kỳ hạn; UI dùng `ItemDays`. |
| 6 | `u32` | `0x1199E80` (`+0x8C`): giá cơ sở ở đầu `0x11D1140`. |
| 7 | `u32` | `0x1199EA0` (`+0x98`): giá tham chiếu UI, dùng để tính tỷ lệ giảm ở `0x8C15C0`. |
| 8 | `u32` | `0x1199DC0` (`+0x50`); ý nghĩa chưa biết. |
| 9 | `u8` | `0x1199F80`: loại tiền; kiểm giá dùng 0 Cash, 1 Lucci, 2 GCoupon và 5 CAPoint. |
| 10 | `u8` | `0x119A0C0` (`+0x128`); ý nghĩa chưa biết. |
| 11 | `str` | `0x1199D60` (`+0x20`): tên item mà UI dùng. |
| 12 | `str` | `0x119A060` (`+0x38` qua reset `0x119A3B0`); ý nghĩa chưa biết. |

Hai dword đầu được viết tại `0x10725C0/0x10725DA`; record ở `0x1072665..0x1072786`. `0xC95C10` hiển thị kỳ hạn khi lượng bằng 1 và kỳ hạn khác 0, hoặc hiển thị số lượng khi lượng khác 1. `0xC93800` lấy tối đa ba lựa chọn trong dialog này, giữ khóa, kỳ hạn, giá tính và giá tham chiếu của từng lựa chọn; nó đối chiếu khóa đã chọn qua `0x1199DE0`. Writer gửi các giá trị của record, không nối byte chỉ số của nút chọn. Sau mỗi record, client dọn trường lựa chọn cục bộ qua `0x119A3B0`, rồi xóa trạng thái chọn qua `0x1043D00(0)` trước send tại `0x10727CD`. Nếu danh sách phụ qua `0x11A1B80` có mục, `726` đi trước và có payload riêng `u32 context, u32 count, count × (u32, str)`. `637` với hai chuỗi `SC` và `UpdateFxItem` được dựng riêng sau nhánh giỏ.

## C→S 524: tặng trực tiếp và gửi lại sau 229/4

`0x1038870 → 0x103C960` mở `CShopPresentDlg` hoặc `CShopPresentDlgTPA` theo `0x13B2B70`. Phải qua cả dialog nhập và `CPresentConfirmDlg` (mỗi modal trả 3) mới tới writer `0x103D65B`. Reader các ô trong dialog nối tới chuỗi người nhận (`ItemGiftTo`) và lời nhắn (`ItemGiftMsg`). Kiểm cục bộ có `ProcessOther`, `CantPresentPCRoom`, `LowCashBalance`, `LowLucci`, `LowGCoupon`, `CantPresentItemByCAPoint`; form có `CantPresentSelf` và lỗi kiểm thông tin theo loại dialog. Đây là lỗi trước gửi, tách khỏi kết quả `229`.

| Thứ tự | Trực tiếp ở `0x103C960` | Gửi lại trong `0x11A5450`, nhánh `229/4` |
|---:|---|---|
| 1 | `u32 itemKey` từ `0x1199CE0` | `u32` đọc từ reply, chép lại qua writer có kiểu. |
| 2 | `str recipient` | Chuỗi thứ nhất từ reply. |
| 3 | Khi `0x1220830` đúng: `u8` từ `0x13B23C0`. | Cùng guard và nguồn. |
| 4 | `str message` | Chuỗi thứ hai từ reply. |
| 5 | `str` ô `ItemGiftPass` nếu `0x5705C0`; nếu không và `0x905770` đúng thì ghi chuỗi qua `0x138AFF0`. | Nếu `0x5705C0`: ghi chuỗi thứ ba đọc từ reply. |
| 6 | Khi `0x1041A00` đúng: hai `str` cho ô tên và ngày sinh từ form TPA. | Cùng guard; chép lại hai chuỗi tương ứng của reply. |
| 7 | `u8 0`. | `u8 1`. |
| 8 | Khi `0x5FE9D0` đúng: `u8` từ `0x11A2E50(itemKey)`. | Cùng guard, nhưng ghi `u8 0`. |
| 9 | Khi `0xCA4CE0` đúng: `u8` từ `0x1245DD0`. | Cùng guard và nguồn. |

Các ô không có trên biến thể dialog được khởi tạo rỗng trước khi điền; giữ cả các chuỗi rỗng nếu guard writer bật. Trong IDB đã pin, `0x5705C0 = 1`, `0x905770 = 0`, và ba guard `0x1041A00/0x5FE9D0/0xCA4CE0` đúng qua stub `0x456AD0 = 0`. Nhánh `229/4` có lệnh đổi thành opcode `525` dưới `0x54BC80`, nhưng helper này trả 0 trong ảnh. Một writer khác tại `0x12B1770` dùng cùng thứ tự tặng trực tiếp, riêng trường 8 là `u8 0`; không áp giá trị đó cho writer Shop. Cả hai writer trực tiếp chọn kỳ hạn/số lượng gián tiếp qua record và khóa; chúng không ghi các dword kỳ hạn và số lượng riêng như `535`.

## S→C 229: các nhánh kết quả và UI

Case tại `0x1072C96` gọi `0x1073160` khi `0x850D20()==0` và không đồng thời có `0xBFABF0()!=0` với `0xD972B0()!=0`. Byte đầu là `u8 result`. Mã 27 trả sớm; các nhánh còn lại lấy item từ trạng thái local qua `0x1038520(-1)`. Với nhóm `0/2/37/47/48`, lớp Shop có thể xem trước bool và khóa item, đổi item đang xử lý, rồi rewind qua virtual `+0x14`. Consumer `0x11A5450` đọc lại từ `result`, nên prefix xem trước chỉ xuất hiện một lần trên wire.

| Result | Trường sau result và tác động đã thấy |
|---|---|
| 0, 2, 37, 47, 48 | Nếu `0x9C8DF0` đúng: `bool, u32 itemKey`; sau đó luôn đọc `8 × u16` qua virtual `+0x80 → 0x14EBBD0`. Đây là block cố định 16 byte, sửa mô tả “blob” của #867; không có length prefix. Nếu result khác 47 và qua `0x4961E0 && 0x1220830 && 0x11E8F70(itemCategory)`, đường Shop (`a5=0`) đọc thêm `u32 count` rồi `count × (u32, u64)`. Mã 37 báo `CheckRentedItemMyPage`; mã 47 có thể báo `CI_PurchaseToCashInventory`. Nhánh tiền Lucci trừ giá cục bộ với nhóm này trừ 37/48, nếu đi tới nhánh cập nhật ví. |
| 4 | Chỉ sau khi `0x11A22E0(item,1)` đúng và người dùng xác nhận `PresentFor1/2`: `u32, str, str`, thêm một `str` nếu `0x5705C0`, thêm hai `str` nếu `0x1041A00`; sau đó có thể phát lại `524` như bảng trên. Đường khác có `DuplicatedItem`. |
| 6, 9, 15, 24 | Mỗi mã đọc một `u32`. 6: `CantPresentExceed` nếu khác 0, `GiftLimitOver` nếu 0. 9: `CantBuyExceed2`. 15: `CannotPresentFor`. 24: `PresentDependenceFail` hoặc `ErrorBuying`. |
| 60 | Lớp Shop đọc thêm một bool; hiện `NewShop_MultipleBuySuccess` nếu đúng, `NewShop_MultipleBuyFail` nếu sai. Các chuỗi UI chưa xác định opcode mà server dùng cùng mã này trong giao dịch thật. |
| 1, 3, 5, 7, 8, 10–14, 16–23, 25, 26, 29–32, 34–36, 38–43, 45, 46, 49–59, 61, 63–71 | Không có bước đọc trực tiếp payload bổ sung trong các nhánh tương ứng của `0x11A5450`. Ví dụ: 1/5 `ErrorBuying`; 3 `NotRegisteredUser`; 7 `GiftUnderAge`; 29 `ErrorBuying2`; 36 `SoldOut`; 43 `SellCountItemLimit`; 45 `ProcessOther`; 46 `ErrorWrongItem`; 50 `NotRegisteredCashProduct`; 66 `ErrorBuyingLimitCount`; 67 `ErrorUnderRebuyDay`; 70 `RejectLucciPresent`. |
| 27, 28 | `0x11A5450` trả 0 khi gặp các mã này; lớp Shop trả sớm riêng với 27. Không dùng mã thiếu nhánh đã biết làm ACK. |

Nếu `0x1073160` trả khác 1, wrapper chạy `0x107BA70` và `0x11D0070`. Ngoài nhánh mã vùng 130, có `541(u8 index)` và đường dựng `512(u8 2, u8 index, ...)`; chỉ gửi `512` khi `0x1183E60` trả khác 0. Dọn tham chiếu cục bộ qua `0x11CF9C0` cũng có thể phát `519`. Đây là cạnh sau consumer, không phải thành phần payload của reply.

## S→C 135 và inventory

Case mặc định Shop tại `0x1072F29` rewind rồi gọi `CStage::OnPacket` (`0xD68C90`). Case `135` tại `0xD690CB → 0xD6CED0` đọc đúng **`u8 localIndex, u32 remainLucci`**, tổng 5 byte payload. `0x13E4950` đặt giá trị tuyệt đối, chặn giá trị âm theo cách diễn giải có dấu và chặn trên theo `0x13E5150(index)`. Cùng setter có trong `20` và đường trừ giá cục bộ của `229`; `135` không chứa item, không có delta ví và không tự áp inventory.

Các case inventory ở dispatcher chung là `219 → 0xD76860/0x11CEA10` (nạp nhóm), `224 → 0xD6D370/0x11CE4C0` (thay nhóm), `225 → 0xD6D410/0x11CE6A0` (cặp token/chuỗi theo slot) và `313..317` (reader thay đổi item) tại [wire inventory #809](f4-shop-ingame-wire-re.md). [Wine cập nhật Lucci sau trận](f4-web-shop-backend.md) đã có cho riêng `135` do dịch vụ dự án gửi; chưa có capture `135` sau mua hoặc tặng.

`unknown` cho tới `wine-f4-b1`: ghép request, subtype `229`, `135` và opcode inventory thực tế; thứ tự, server acceptance và persistence ví/item của người gửi và người nhận. Dùng client cô lập với một item catalog Lucci đã biết; đo lần đủ Lucci, lần thiếu Lucci, đổi lựa chọn lượng/kỳ hạn và kiểm hủy/xác nhận gift. So capture hai chiều với UI và ví/túi đồ trước/sau. Replay xác nhận consumer của client, còn hành vi server gốc vẫn cần bằng chứng gốc riêng.
