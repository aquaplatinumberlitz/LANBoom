# F3/B3 — Spawn, MonHost và trigger `MonAction` (p359)

Nguồn là disassembly tĩnh KR 00967, `image_base=0x400000`, đọc read-only bằng
`pefile`/`capstone` trên `CA.exe` (SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`).
Provenance IDB vẫn pin `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`.
Không có capture mới; quan sát r7 trong yêu cầu là `kr_runtime` do chủ dự án cung cấp.

## Vì sao r7 `S→C 132 (Kind1(0))` không chạy AI

`CGameStage::OnPacket` ở `0xE5D3A0` lấy opcode qua packet vtable `+0`, trừ `0x14`,
kiểm tra `0..=0xfe`, đọc byte table `0xE5DE9C`, rồi nhảy qua `0xE5DDC4`.
Wire `132` là case `112`, dispatch `0xE5D4BC`, handler `0xE610C0`.
Wire `153` là case `133`, handler `0xE5E6D0`, gọi `0xE825D0` và cập nhật stage/player state.
Wire `306` bypass table tại `0xE5D8FA → 0xE684E0`; cases `203/204/205` (183/184/185)
đều rơi fallback của bảng, vì chúng dùng sync dispatcher `0x115CB10`.

`0xE610C0` đọc **S→C 132**: `u8 subtype@reader+0x3c`, rồi `subtype--`; chỉ `1..=30`
được tra jump table nội bộ tại `0xE63108`. Body mà opt-in hiện tại tạo là **C→S 132**:
`u32 session, u16 object, u16 kind, tail`. Với `{0,1,Kind1(0)}` là
`00 00 00 00 01 00 01 00 00`; byte đầu bằng 0 nên underflow và đi `0xE630CF` (default).
Handler không đọc object ID ở body này và không gọi owner/AI. Vì vậy 121→153→132 không spawn,
không chọn MonHost, và không tạo `180/203/204/205`.

## Chuỗi tĩnh tối thiểu để có actor và host

1. `S→C 121` (`0xDC51F0→0xDC7F30`) phải nạp map, roomtype và roster hợp lệ; parser có
   nhiều nhánh conditional, không có body ngắn an toàn để tự sinh.
2. `S→C 153` khởi tạo stage qua `0xE5E6D0→0xE825D0`.
3. Spawn actor bằng sync `S→C 203`: `0x115CBF0` đọc `u8 stage@+0x3c`, `u16 object_id@+0x40`,
   `u8 owner/slot@+0x3c`, `i16 class_selector@+0x40`, rồi `raw[28]@+0x58`; stage sai thì return.
   Bảng primitive dùng chung: `+0x3c=u8`, `+0x40=u16/i16`, `+0x44=u32`, `+0x4c/+0x50=string`, `+0x58=raw(n)`, `+0x5c=blob`; các đường F3 này không đọc `+0x38` hoặc `+0x80`.
   `0x115CCB0→0x115DCF0` đăng ký object. Nhánh `0x115E090` cho `CGONpcBasicMon` đọc `raw+20`
   (dword) và đối chiếu definition `+0x3c`; template/HP/boss vẫn unknown.
4. Giao quyền bằng `S→C 204`: `0x115CB10` đọc `u16 object_id@+0x40`, `u8 slot@+0x3c`, gọi
   `0x115D2E0`. Hàm duyệt slot `0..13B07C0(55C7E0)-1`; khi `1240B00(i)==slot`, gọi
   `11656C0(0)`, `1165780(0)`, lưu sequence `1165290()+300` qua `11652B0`; không khớp gọi
   `11656C0(1)`. Đây là cờ local/remote của client; tên `MonHost` là policy server, không phải
   một field wire riêng.
5. Tick MonAction tại `0xB91F60` chỉ gọi `0x1017890` nếu `object->vtable[+0x18]()!=0` và
   `0x11656A0(object-0xb8)==0` (local). 203 tạo object hoặc 204 chuyển local là điều kiện cần;
   205 chỉ đọc `u16 object@+0x40, u32@+0x44, u32@+0x44` rồi gọi vtable `+148`, không spawn.

## Writer và body cần chờ client phát

C→S 132 writers `0xF53320/0xF50DD0` ghi `u32 session/owner, u16 object, u16 kind`;
kind 1/15/17 có một `u8`, kind 9/10/11 có `2*u16`, kind 12 có `selector,u8 value`,
kind 0/21 có `u16 byte_len + encoded bytes`. C→S 180 writers `0x629940/0x6292A0/0x627DE0`
ghi `u16 object,u16 kind`; kind 0 là `u8`, 3/4/5 là `2*u16`, kind 6 là `selector 14/15/16 + u8`,
kind 9 là target bytes, kind 10 là target bytes + `2*u32`. Không được gửi các body này bằng S→C 132.

`S→C 306` (`0xE684E0`) đọc `sub@+0x3c, a@+0x40, b@+0x40`; sub 9 đọc thêm `5*u8@+0x3c,u32@+0x44`
và gọi `0xB9E710`; sub 12 đọc `i16 row,col@+0x40`, gọi `0xE704E0`, rồi gọi lại reader 203.
Nó không tự chứng minh boss/AI.

## Recipe r8 và giới hạn

Body logic tối thiểu (little-endian, trước transport crypt) là `203 = stage:u8, object:u16,
slot:u8, class:i16, raw[28]`; `204 = object:u16, slot:u8`. Ví dụ placeholder 203 `(1,1,0,0,raw=0)`
là 34 byte; 204 `(1,0)` là `01 00 00`. Nếu harness r8 dùng quy ước biểu diễn XOR `0x5a`,
chỉ đổi từng byte `wire_byte = logical_byte ^ 0x5a`; 203 prefix `(1,1,0,0)` thành `5b 5b 5a 5a 5a 5a` rồi `28×5a`, còn 204 thành `5b 5a 5a`; đây là recipe trình bày, chưa phải primitive KR đã capture. `room_io.rs` phải dùng codec candidate và outer
`kr_wire::crypt`, không tự biến body C→S 132 thành S→C. Cần capture hai client để chốt template,
slot server chọn, thời điểm 132/180 và ý nghĩa raw/HP; các kết luận gameplay vẫn pending.
