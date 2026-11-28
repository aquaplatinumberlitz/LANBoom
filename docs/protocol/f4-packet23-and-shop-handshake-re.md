# F4 B1: S→C 23 và layout packet Shop/MyPage (Wave X, p284)

Metadata và locator IDA nằm trong [evidence](../evidence/content/f4-packet23-and-shop-handshake-re.json). Nguồn `kr_static/confirmed`: KR 00967, IDB `kr-full.exe.i64`, SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`; địa chỉ là VA tại image base `0x400000`. P282 [`f4-shop-mypage-entry-gates-re.md`](f4-shop-mypage-entry-gates-re.md) và evidence `#857` là baseline; không có runtime fixture cho packet 23 trong p282.

## Trace S→C 23 và cờ hồ sơ `+0xF8`

`0xD6903B` gọi virtual `+0xEC`, tới `0xD6F100` và parser `0x13E4100(this, reader)`. Parser đọc `reader+60` hai lần: byte 0 là `flag`, byte 1 là `record_count`. Mỗi record đọc theo thứ tự little-endian:

`u16, u8, u32, u8, u32, u8, u32, u8, u8, u32, u32, u8, u32, u8, u16, u8, fixed20(+0x4C), u8, u8, u32, blob(+0x5C), u8, u8, u32`.

`fixed20` là cấu trúc 5 dword trả qua virtual `+0x4C`. `blob` là `CISmartStream` khởi tạo tại `0x14E90B0`, đọc qua virtual `+0x5C`; stream có `u32 length` trước dữ liệu. Sau blob, `0x5DD200` chỉ chuyển dữ liệu vào record cục bộ và không đọc thêm byte.

Sau vòng lặp, parser **luôn** đọc một common blob `u32 length + bytes` qua `+0x5C`. Tiếp đó:

- `0x703B30` gọi `0x456AD0(12)`. Khi kết quả là 0, đọc thêm `record_count × u32` tại `0x13E5690`; khi khác 0, bỏ qua.
- Với `flag == 0`, mỗi record đọc hai danh sách qua `0x13E5890`: `u16 count` rồi `count × u8`. Với `flag != 0`, mỗi record đọc một danh sách qua `0x13E5970`: `u32 count` rồi từng phần `u8,u32`; phần tử có byte đầu 255 bị bỏ qua.
- `0x703870` gọi `0x456AD0(0x179)`. Khi nhánh đúng, mỗi record đọc thêm một `fixed20` qua `+0x4C`; phần còn lại chỉ giải mã cục bộ bằng `0x4B9D50/0x4B8B80`.

Zero-record tối thiểu an toàn cho parser là `flag:u8, count:u8, common_blob_len:u32=0`, tức `00 00 00 00 00 00` (6 byte). Chỉ gửi `00 00` là thiếu độ dài common blob. Với `count=1`, phần cố định trước blob record dài 62 byte; sau đó là `u32 blob_len + blob` và ba trường `u8,u8,u32` (tổng 68 byte cố định, chưa tính blob), rồi các danh sách hậu tố tùy `flag` và hai guard. Đây là layout parser tối thiểu; chưa chứng minh server gốc chấp nhận frame.

Tại `0x13E46E2–0x13E46ED`, sau khi dọn stream, parser gọi `push 1; this+0xF8; 0x55FD30`. Đây là điểm duy nhất đặt cờ profile; không có nhánh set sớm.

## Layout packet đã xác nhận bằng IDA

| Chiều/opcode | Locator | Layout đã xác nhận | Giới hạn |
|---|---|---|---|
| C→S `573` | `0x1037B90`, site `0x1037BF6` | `u8 localIndex`; manager ghi state `2`, mode `+0x0C`, index `+0x20`, stage nguồn `+0x24`. | Guard `0x1257E00`; server acceptance unknown. |
| S→C `297` | `0xDA5590 → 0xD76890 → 0x1037EF0` | `u8 ok`; 0 hiển thị lỗi và bỏ busy, khác 0 chuẩn bị catalog rồi gọi `38` và `109`. | Chưa có capture reply gốc. |
| C→S `38` | `0x1037D00` | `u8 mode, u8 count, count × (encoded str name, u32 value), u8 localIndex`. | `count` lấy từ catalog cục bộ. |
| C→S `109` | `0xD73AF0` | `u8 1`. | Chỉ ở nhánh `297.ok`. |
| C→S `519` | `0x108F390 → 0x11CF540` | `u8 index, u8 slot, u32 token, encoded str name`; `0x108F390` ghi thêm `u8 catalogValue,u8 derivedValue` khi `0x8750F0` đúng. `0x11CF9C0` dùng token 0 để dọn tham chiếu. | Hai byte phụ là guard-derived; thao tác equip/clear và ACK unknown. |
| S→C `235` | `0xD6D810 → 0x11CE0E0` | `u8 groups`; mỗi group `u8 recordCount`; record: `u8 hasExtended`, nếu khác 0 thì `u32,2 × encoded-string`, sau đó `u32,u8,u32,u32,u32,u8,u8,u16,2 × encoded-string`; block tùy `0x11DC4A0/0x11DC4E0`; cuối handler đọc `u8 tail`. | Semantics item chưa chốt; stage 11/12 dùng tail để gọi `0xD73C50(1,slot,0)` khi tail khác 0 và `0x850D20()==0`. |
| C→S `535` | `0x10723F0` | Header `u32 stageContext (=stage+0xDD60), u32 recordCount`; mỗi record `8 × u32,2 × u8,2 × encoded-string`. | Chỉ khi `0x1043D20(CA7200)!=0`; nhánh phụ `726`, dialog `524`. |
| S→C `229` | `0x1072C96 → 0x1073160 → 0x11A5450` | Dispatcher đọc `u8 result`. Nhánh `0/2/37/47/48` có guard đọc `u8,u32` và blob `+0x80`; nhánh `9` và `6` đọc `u32`; nhánh `4` đọc `u32,2 × encoded-string` và string tùy guard, sau đó có thể phát C→S `524`; các mã 1/5/29/45/50/46/3/70 là nhánh lỗi UI. | Không gán subtype là giao dịch thành công nếu chưa capture. |

`0x1072C96` chỉ gọi reader khi `0x850D20()==0` và không đồng thời thỏa `(0xBFABF0()!=0 && 0xD972B0()!=0)`. Sau `229`, ngoài mã 130 client có thể phát `541(u8 index)` và `512` bắt đầu `u8 2,u8 index`; đó là side effect, không phải payload `229`.

## Phân loại bằng chứng và phép đo tiếp

Các byte-width, thứ tự đọc/ghi, locator, loop và guard ở trên là `kr_static/confirmed` từ IDA headless trên IDB đã pin. Server acceptance, thứ tự runtime `573→297→38/109→20`, dựng `CShopStageNew`, binding equip/unequip của `519/566`, mapping nghiệp vụ các subtype `229`, ACK MyPage và persistence peer vẫn `unknown` và cần `wine-f4-b1` với client cô lập, capture hai chiều và đối chứng thiếu Lucci.
