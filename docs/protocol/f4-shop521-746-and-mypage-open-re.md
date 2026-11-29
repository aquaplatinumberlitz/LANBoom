# F4 B1: Shop 521/746 và điều kiện mở MyPage (p358)

Nguồn `kr_static/confirmed`: KR 00967, image base `0x400000`, PE `kr-full.exe`, đối chiếu
record p354 và `f4_shop_mypage.rs`. IDB provenance ghim là
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`; không có runtime mới.

## Shop 521 và 746

`C→S 521` được dựng tại `0x119C8F0`: `0x119C965 push 0x209`, sau đó
`0x119C917 → 0x119CFD0 → 0x11C16E0 → 0x11C0E00` chỉ kiểm/chuẩn bị state client.
Sau ctor packet `0x1164C10`, site `0x119C988 → 0x1257E40` không gọi writer field nào;
thân payload **rỗng** (opcode/framing nằm ngoài thân). Không có capture chứng minh điều
kiện thực tế khi vào Shop.

`C→S 746` được dựng tại `0x119CC90`: `0x119CCF7 push 0x2EA`, packet chuyển qua
`0x1257E40` tại `0x119CD1A`; không có writer field nào trước lời gọi send. Vì vậy thân
payload tĩnh là rỗng (opcode/framing nằm ngoài thân); các guard `0x9C8DF0` và state
`+0x108/+0x104` chỉ quyết định có gửi.

Dispatcher `CShopStageNew` `0x1072B10` trừ `0x4C`. Với opcode 521, second jump table
`0x1073054` index `0x8D` là `0x04`, rơi `0x1072F29` rồi gọi vtable `+0x14`
(`0x1072F2F`), không có handler Shop riêng. Dispatcher Lobby `0xD68C90` cũng không có
case riêng cho 521; response opcode/layout giữ **unknown**.

Với opcode 746, Lobby table index `744` tại `0xD6BCFC` là `0xDF`, đích
`0xD6B5F5`. Handler kiểm guard `0xBE0C10` (`0xD6B5F8`), đọc một `u32` bằng reader
`+0x44` (`0xD6B60F`), gọi `0x122B7A0` tại `0xD6B62F`, rồi refresh `0xD89CA0` tại
`0xD6B637`. Minimum thân S→C 746 là **một u32**; ý nghĩa vẫn unknown. Đây là handler
Lobby chung, chưa chứng minh là ACK riêng của `CShopStageNew`.

## MyPage sau 548 + 69

Nút `GlobalUI/BtMyItem` command `6017` (`0xBEEDB1 → 0xBE5C7E`) đi
`0xD73C50(-1,-1,1)`. Đường thường chọn slot rồi gửi `C→S 548` rỗng tại `0xD740FD`
và `C→S 69` tại `0xD7418A` với `str name[index], u8 1, u8 index`.

`S→C 69` vào `0xD2F670` từ dispatcher `0xD68EB1/0xD68EC6`: đọc `u16` qua `+0x40`
(`0xD6F69C`), ba nhóm count `u8` (`0xD6F6AF`, `0xD6F7E7`, `0xD6F90A`) và blob qua
`+0x5C` (`0xD6F743`, `0xD6F876`, `0xD6F997`). Payload rỗng các nhóm là
`u16,u8(0),u8(0),u8(0)`, nhưng handler này chỉ cập nhật kho hồ sơ; không gọi dialog.

Consumer mở panel vẫn là `0xDA2DD0 → 0xD3C260` (`0xDA2E0B`) → `0xD6BFF0`
(`0xD3C32D`). `D6BFF0` yêu cầu `record+0x1C==1`, loại `record+0x24` bằng 1/2,
và hai guard `0x6C97C0`/`0x850D20` trả 0, rồi ctor `CMyPageDialog` `0x1093680`
(vtable `0x178475C`) và `CMyPageWnd` `0x13186E0`. Không có incoming edge tĩnh từ
69/548/201/702 tới `DA2DD0`; opcode ACK, payload record và cờ/result mở dialog vẫn
**unknown**. Do đó không được dùng `S→C 69` một byte, `20`, `702` hoặc payload tự sinh
làm điều kiện mở MyPage.

Giới hạn: static PE không xác nhận server chấp nhận 521/746, thứ tự runtime sau ctor Shop,
hoặc producer record MyPage. Không sửa IDB; không có capture/golden mới.
