# F3/B3 — Mẫu S→C 203 và selector lớp (KR 00967)

Phạm vi là disassembly tĩnh PE KR 00967, image base `0x400000`, bằng Capstone/PE
read-only. Executable SHA-256 là `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`;
IDB provenance pin giữ `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`.
Không chạy Wine/Cargo và không sửa IDB nguồn.

## Kết quả chốt

* `0x115CBF0` đọc `stage` qua virtual `+0x3c`, rồi tại `0x115CC0C → 0x60A400 → 0xE703E0 → 0xE150F0` lấy state động. `0xE150F0` trả `[stage_context + 0x1DF110]`; `0x115CC25` so sánh `stage` với giá trị này và `0x115CC28` chỉ đi tiếp khi bằng nhau. Vì vậy stage hợp lệ sau `153` là stage hiện hành của `CGameStage`, không phải hằng số cố định `1` hay `5`. R8 gửi `1` chỉ hợp lệ nếu state tại thời điểm nhận là `1`.
* Handler lưu `object_id` từ `+0x40`, `owner/slot` từ `+0x3c`, `class_selector` sign-extend từ `+0x40`, rồi chuyển `raw[28]` từ `+0x58` vào `0x115CCB0 → 0x115DCF0`.
* `0x115DCF9 → 0x1165A10` là bảng selector: hàm trừ `1`, kiểm tra chỉ số `0..0x58`, rồi nhảy qua bảng `0x1167504`. Selector `0` underflow thành `0xffffffff`, rơi fallback `0x11674A8` và trả `0`; vì vậy không có dynamic object và nhánh `0x115CEA9` không gọi `0x115E090`.
* Selector **`4`** đi vào case `0x1165B4F`, cấp `0x588` byte và gọi `0xF295F0`; constructor đặt vptr `0x17712D4`. Complete-object locator `0x17F9E8C` trỏ type descriptor `0x19B90C8` (`CGONpcBasicMon`). Đây là selector cần cho nhánh `0x115E090`.

## raw[28] và fixture

`0x115E090` chỉ chứng minh các trường sau: `raw+0` là `i16 x`, `raw+2` là `i16 y`; chỉ ghi đè vị trí khi cả hai khác `-1` (`0x115E100–0x115E127`). Dword tại `raw+0x14` (decimal +20, đọc ở `0x115E0AE–0x115E0B1`) là khóa tra bản ghi `+0x3c` qua `0x73C650`; sau đó bản ghi được init bằng vtable `+0x104` (`0x115E132–0x115E158`). Các byte `raw+4..+0x13` và `raw+0x18..+0x1B` không được đọc trong đường BasicMon/factory đã kiểm; không gán chúng là HP, speed hoặc direction.

HP/speed nằm ở bản ghi definition đã parse (`+0xD8` life.max, `+0x138` defaultSpeed; direction chưa pin), không phải trường raw đã chứng minh. Một khóa bảng cụ thể đã pin trong evidence là `201` từ các entry `Zzolman01`/`PopcadeB01` (classes `201/202/203`; pack hashes ở F3 evidence). R9 có thể thử selector `4`, `raw+0x14=201`, tọa độ hợp lệ; phải xác nhận registry của map đang chứa khóa đó.

`0xB91F60` chỉ gọi `0x1017890` khi object vtable `+0x18` khác 0 và `0x11656A0(object-0xB8)==0`; vì vậy sau 203 cần 204 đúng object/slot để giao quyền. R8 nhận 203/204 nhưng dùng selector `0`, giải thích việc không disconnect nhưng không có actor hay C→S 132/180. Quyền owner, thời điểm phát 132/180 và ý nghĩa các byte opaque vẫn unknown.
