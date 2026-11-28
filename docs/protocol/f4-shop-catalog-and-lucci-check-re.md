# F4 B1: Catalog Shop, kiểm Lucci và intent `S→C 20` (p298)

Nguồn đo là KR 00967, IDA headless trên IDB `kr-full.exe.i64`, SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`, image base `0x400000`. Bản ghi này mở rộng [#857](f4-shop-mypage-entry-gates-re.md) và [#867](f4-packet23-and-shop-handshake-re.md). Địa chỉ, độ rộng reader, thứ tự đọc và nhánh dưới đây là `kr_static/confirmed`; không có runtime capture trong lượt này.

## `S→C 20`: ví, hồ sơ và intent

Dispatcher `0xD68DAC` gọi `0xD6E890`. Handler đọc theo thứ tự sau từ packet reader (virtual reader offset là API, không phải offset wire đã giải mã):

| Thứ tự | Reader | Đích tĩnh |
|---|---|---|
| 1 | `u8` (`+60`) | `0x13E2380(slot, value_a)` |
| 2 | `u8` (`+60`) | giữ cùng `slot` cho các setter sau |
| 3 | `u32` (`+68`) | `0x13E2440(slot, value_b)` |
| 4 | `u32` (`+68`) | `0x13E4950(slot, remain_lucci)`; helper clamp theo `0..sub_13E5150(slot)` |
| 5 | `u32` (`+68`) | `0x13E4BC0(slot, value_d)` |
| 6 | `u32` (`+68`) | `0x13E4A30(slot, value_e)` |

Nếu `0xD95C30` bật, handler đọc thêm `u8` (`+60`), bốn `u32` (`+68`) và một chuỗi qua reader `+76`, rồi chuyển chúng qua `0x123DE50` và `0x1245CE0`. Sau đó có các đuôi có guard: một `u32` tới `0x119CC90`, hai `u32` tới `0x119C9B0/0x119CAA0`, một `u8` và một `u32` tới `0x119CB90` khi guard đúng, một chuỗi qua `+80`, một blob qua `+92`, một danh sách blob (`u32 count`, mỗi phần tử đọc blob `+92`), và một block danh sách lồng nhau khi guard cuối bật. Layout đầy đủ của các đuôi chưa phải contract wire.

Sau toàn bộ phần reader, `0xD6E890` lấy context hiện hành rồi gọi `0x1243BC0`; hàm này chỉ đọc `CFxContext+0x230` (`this+560`). Nếu giá trị là `14`, gọi `0x12562F0(14)`, sau đó ghi lại intent `14` qua `0x1243BA0(14)` và đặt Shop connection manager về state `1` qua `0x1037EA0` → `0x1037E80(1)`. `0x12562F0(14)` gọi `0x135E870(14)`, thao tác field context `+0x14`, phát side effect `0x55FD30(14)` và đánh dấu field `+0x2C=1`.

Đây là ranh giới quan trọng: trong `0xD6E890`, `+0x230` không được đọc từ packet reader. `0x1037EF0` là handler của `S→C 297`; nó kiểm `u8 ok`, khi thành công reset manager state qua `0x1037E80(0)`, dựng catalog và phát `C→S 38/109`. Nó không ghi `CFxContext+0x230`. Nguồn ghi local đặt intent `+0x230` chưa nối được trong lượt này; vì vậy không gán intent `14` cho một packet field hoặc cho `0x1037EF0`. Việc server phát chuỗi `38 → 20 → CShopStageNew` vẫn cần `wine-f4-b1`.

## Catalog và `C→S 38`

`0x11E2620` không tự đọc file và không tạo các cặp hash/giá gửi trong `38`. Nó khởi tạo một object catalog phụ: xóa hai field đầu (`this[15]`, `this[16]`) rồi reset linked list tại `this+17` qua `0x48EC80`. Các loader của object này là `0x11E2650` (flag `u8`, value `u32`, blob `+92`, rồi `u16 count` cặp `u32,u16`) và `0x11E2B30` (flag `u8`, value `u32`, blob `+92`, rồi `u16 count` cặp `u32,u32`). Đây là record map riêng; semantics file/record server chưa biết.

Đường thực sự dựng `C→S 38` là `0x1037D00`, được gọi sau `0x1037EF0` và sau `0x11E2620`. Nó lấy count từ `0x13B07C0(0x55C7E0())`; mỗi record lấy chuỗi/hash qua `0x13B0A00(i)` (hai record đầu từ context `+24/+40`, fallback record khác ở `+1360`) và dword pair qua `0x13B09C0(i)` (`context[i+80]`). Writer ghi: `u8 mode` (`manager+0x0C`), `u8 count`, lặp `encoded str name/hash` rồi `u32 value`, cuối `u8 localIndex` (`manager+0x20`). Vì vậy các hash/pair của `38` đến từ bảng local `0x13B...`, không phải list reset bởi `0x11E2620`; nguồn nạp bảng local và ý nghĩa hash/value vẫn `unknown`.

## `CShopStageNew::OnPacket` và các handler S→C

Constructor `0x106DF70` (cấp tại `0x125D725`, vtable `0x178337C`) dùng dispatcher `0x1072B10`. Dispatcher đọc opcode `u16` và nhảy qua ba vùng jump table `0x4C..0x159`, `0x17C..0x211`, `0x216..0x2C7`. Các case đã nối trong IDA là:

| Opcode | Case VA | Consumer/đọc chính |
|---:|---|---|
| 76 | `0x1072EED` | hỏi đáp chung; có thể phát `C→S 74` |
| 103 | `0x1072BEA` | prefix `u16`, chọn đường stage; có nhánh `C→S 88` |
| 107 | `0x1072C0E` | `u8` bỏ qua, `u32` so với bảng slot |
| 124 | `0x1072BFC` | `u8`; giá trị 3–5 gọi setter context |
| 215 | `0x1072ECF` | `u8`; giá trị 0 cập nhật state stage |
| 229 | `0x1072C96` | guard `0x850D20`/`0xBFABF0·0xD972B0`, reader kết quả `0x1073160` → `0x11A5450` |
| 232 | `0x1072C20` | `0x11A8F80`; không đủ chứng cứ là purchase |
| 236/237 | `0x1072DDF/0x1072DFD` | coupon/thời hạn và số lượng; layout còn thiếu |
| 264 | `0x1072E1B` | `+4C`, `u32`, `+58(8)` → `0x11A5450` |
| 345 | `0x1072EFC` | thông báo `CrazyPark_ReceiveCouponGift` |
| 380 | `0x1072E7D` | loader `0x11E2650`, record role chưa biết |
| 398 | `0x1072EDE` | stage `+0x110`, chuyển tới `0xD46DA0` |
| 446/447 | `0x1072E2D/0x1072E3F` | record hết hạn/đã bán; đọc `+4C`, loop `u32` |
| 529/534 | `0x1072E51/0x1072E63` | reset/state hoặc loader; layout chưa chốt |
| 675 | `0x1072F0B` | blob `+5C` → `0x119C590` khi guard đúng |
| 708/711 | `0x1072DCD/0x1072F1A` | lỗi/đổi Cash; chỉ một số `u32`/guard đã đo |

Các case trên chứng minh đăng ký handler phía client, không chứng minh server chấp nhận opcode hay subtype. `535/524` là writer client; `229` là reader kết quả có guard, chưa có capture ghép request–reply.

## Kiểm giá, Lucci, level, gender và period

`0x11A95F0` được gọi từ các đường mua trong `0x103D900/0x103E470/0x12B2240`. Nó nhận item/context và các số dư do caller truyền vào. Giá cơ sở là `0x11D10D0(a4,a2,0)`; helper này đi qua `0x11D1140` và có thể áp giá/giảm theo metadata period/flag của item. Trước switch tiền tệ, hàm kiểm giới hạn số lượng tích lũy (`0x1199A80` và record hiện có; ngưỡng `999999`), item/category (`0x1199D00`) và nhóm item đã sở hữu (`0x1199F80`; helper `0x1199AB0` nhận category `11` hoặc `21..26`).

- Category `0` so giá với số dư cash caller truyền (`a5`); thiếu thì báo `Lowcashbalance`, có nhánh thanh toán ADSL nếu guard bật.
- Category `1` so giá với số dư Lucci `a6` (caller lấy qua `0x13E4930`); thiếu thì báo `LowLucci`.
- Category `2` so với `a7` và báo `Lowgcoupon`; category `5` so với `a8` và báo `Lowcapoint`.
- Sau kiểm tiền, hàm kiểm sold-out (`0x1199450`, bit `0x10` trong metadata), category `35` và các guard account/period. `0x11D1140` chỉ cho thấy các flag metadata (`0x1199FE0 & 0x4000`, `0x1199960`, `0x1199A20`) và đường tính giá/giảm; không thấy phép so sánh gender hoặc level cụ thể trong thân `0x11A95F0`. Vì vậy level/gender/period chỉ được xác nhận là đầu vào/metadata được chuyển qua caller/helper, chưa phải wire contract. Không suy rằng gender hoặc period là điều kiện server chỉ từ tên UI/chuỗi.

Kết quả trả về của `0x11A95F0` được caller dùng để quyết định tiếp tục, mở dialog hoặc dừng trước writer `535`/`524`. Đây là kiểm client-side; số dư, level, gender, period và acceptance giao dịch phía server vẫn `unknown` cho tới `wine-f4-b1` với đối chứng đủ Lucci/thiếu Lucci và item cụ thể.
