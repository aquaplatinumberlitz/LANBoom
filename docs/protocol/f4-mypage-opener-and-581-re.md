# F4 B1: MyPage opener và C→S 581 (p368)

Nguồn `kr_static/confirmed`: PE KR 00967, image base `0x400000`, phân tích chỉ đọc bằng
`objdump`/`pefile`/`capstone`; hash `kr-full.exe` là
`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`.
Không chạy Wine/Cargo và không sửa IDB/binary.

## S→C mở MyPage

Tìm cạnh gọi trực tiếp cho ba VA `0xDA2DD0`, `0xD3C260`, `0xD6BFF0` trên toàn vùng mã:
chỉ thấy `0xDA2E0B → 0xD3C260` và `0xD3C32D → 0xD6BFF0`; không có `call` trực tiếp tới
`0xDA2DD0`. `0xD6BFF0` đi nhánh mở khi `record+0x24` khác 1 và 2, rồi yêu cầu `record+0x1C == 1`;
hai guard `0x6C97C0` và `0x850D20` phải trả 0. Đây là state nội bộ, không phải field
S→C đã nối được.

Bảng dispatcher Lobby tại `0xD68C90` không đưa handler opcode nào trực tiếp vào chuỗi
trên. Opcode 69 vẫn vào `0xD2F670` (chỉ nạp cache hồ sơ). Quét handler dispatch và
caller gần cho literal ghi `record+0x1C = 1` không nối được tới một opcode S→C cụ thể.
Kết luận tĩnh: **opcode và minimum payload mở MyPage chưa xác định**; không được suy
ra từ 69/548/201/702 hoặc payload tự tạo.

## `C→S 581` tại `0x119CB90`

Caller vào Shop là `0xD6ECF6 → 0x119CB90`, đẩy opcode `0x245` (581). Hàm gọi
`0x119D050(this)` và so sánh kết quả với tham số `[ebp+8]`:

- khác nhau (kể cả kết quả bằng 0): dựng packet `0x1164C10`, ghi một `u32` kết quả qua
  `0x14EBD90` (cursor `packet+0x44`); mode 0 của packet ctor chọn `0x14A5BB0`, ghi big-endian,
  rồi gửi `0x1257E40` tại `0x119CC02`;
- bằng nhau: không gửi 581; nếu `[this+0x24] == 0` thì chạy nhánh state nội bộ
  `0x119C460`, còn khác 0 thì kết thúc.

Do đó body 581 là **một `u32`**, không rỗng; endian là mode-dependent, và đường ctor mặc định
mode 0 dùng `0x14A5BB0` (big-endian). S→C opcode 581 trong bảng
`0xD6BCFC` có entry `0xE1`, rơi default `0xD6B64C` (`CStage::OnPacket`); không có
reader/handler 581 riêng và không thể chứng minh minimum S→C payload.

Giới hạn: chưa có runtime/capture hoặc server acceptance; producer record MyPage và
ý nghĩa `u32` 581 vẫn unknown.
