# F3/B3 p371 — cổng dispatch NPC 203 và script KR 00967

## Phạm vi và identity

Phân tích chỉ đọc PE `CA.exe`, image base `0x400000`, x86, SHA-256
`a52545c14b1fea423de655c3163d6360b628d61c1cd472b46fdbc8a9ffe15f4e`. PE này không trùng
artifact KR đã pin trong các record RE trước (`cf72da...`); REA/IDA trên PE hiện tại chỉ lập
được 4 procedure và không nhận các địa chỉ `0xE5D3A0`, `0x115CBF0` hoặc `0x115CB10` là hàm.
Vì vậy các caller/guard dưới đây là contract tĩnh đã pin cho KR build tham chiếu, không phải
quan sát runtime mới trên PE có SHA khác. Không chạy Wine/Cargo và không mở IDB nguồn.

## Dispatch và nguyên nhân r8

Contract KR: `CGameStage::OnPacket` (`0xE5D3A0`) trừ `0x14`, tra bảng tại `0xE5DE9C`.
Opcode 203/204 có index 183/184; byte table rơi **fallback** (`0xE5DCA9`) nhưng fallback
gọi sync dispatcher `0x115CB10`, không phải bỏ gói. Opcode 306 bypass bảng qua `0xE684E0`.
R8 đã nhận đủ 203/204, do đó lỗi không nằm ở transport/fallback drop; lỗi nằm sau reader.

`0x115CBF0` đọc `stage`, so với `E150F0() == [stage_context+0x1DF110]`; khác giá trị thì
return. Sau đó `115CCB0→115DCF0` chọn factory. Selector được trừ 1 và giới hạn 0..0x58:
selector `0` underflow/fallback trả 0, nên không tạo object và không gọi `0x115E090`.
Selector `4` tạo `CGONpcBasicMon` qua factory (`0xEBA2D0`/`0xF295F0`, vptr
`0x17712D4`). Đây là nguyên nhân gốc phù hợp r8 (`class=0, raw=0`).

## Guard trong BasicMon và 204

`0x115E090` chỉ ghi vị trí khi `raw+0` và `raw+2` đều khác `-1`; chúng là `i16` tọa độ,
nhưng đơn vị tile hay pixel chưa được chứng minh ở đường này. `raw+0x14` là dword khóa
definition; `0x73C650` tra bản ghi rồi gọi init vtable `+0x104`. Khóa `201` đã thấy trong
definition của `PopcadeB01`/`Zzolman01`; các byte raw còn lại chưa có nghĩa pin.

`0x115D2E0` của 204 trước hết đòi `object_id` tồn tại (`0x115DB10`). Nó duyệt roster và so
`slot` với `0x1240B00(i)`. Slot khớp đặt local (`0x11656C0(0)`), reset state và sequence;
không khớp đặt remote. Tick `0xB91F60` chỉ gọi AI khi vtable `+0x18` khác 0 và
`0x11656A0(object-0xB8)==0` (local). Không có guard tĩnh chứng minh `room_mode`, script
factory hay manager pointer cụ thể; chúng phải được giữ sống bởi chuỗi `121→153`.

Đường script/map đã pin là `EA1EE0→EBA2D0→1013C00→F17BD0→73C4D0→73C790`; nó tạo object
XML qua `115D440→115DD30`, nên stage phải giữ script/registry này sống sau `121→153`.

Thứ tự tối thiểu là `153 → 203 → 204`; 204 không tự phát 132/180. Khi BasicMon có selector
đúng, definition và quyền local, tick/action writers mới có thể phát C→S 132/180; static
reader không chứng minh thời điểm hay payload gameplay của hai gói.

## Thay đổi tối thiểu cho r10

1. Giữ stage byte đúng giá trị hiện tại tại `[stage_context+0x1DF110]`, phát 203 sau 153.
2. Dùng `class_selector:i16 = 4`, `raw+0x14 = 201`, và `raw+0/raw+2` là tọa độ hợp lệ
   (không dùng `-1`; không tự nhân 40 khi chưa đo contract map).
3. Cấp `object_id` duy nhất, gửi cùng 203 tới mọi peer, rồi gửi 204 với `slot` đúng giá trị
   roster mà client tra; không dùng slot/player-id suy diễn.
4. Không gửi giả S→C 132/180. Kiểm tra bằng capture r10 rằng object vào `115E090`, một peer
   local, rồi mới kỳ vọng C→S 132/180; nếu thiếu, đo tiếp manager/script gate thay vì đổi wire.

Độ tin cậy: địa chỉ/độ rộng/guard là `kr_static/confirmed` của artifact tham chiếu; identity
PE p371 là `kr_static/confirmed` nhưng khác hash; mode/script-manager, đơn vị tọa độ và thời
điểm 132/180 vẫn `unknown`.
