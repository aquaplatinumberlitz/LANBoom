# P302 B3 — Authority `MonAction` 204 và stage/spawn PvE KR 00967

Nguồn là IDA headless trên IDB KR 00967, image base `0x400000`, SHA-256
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1` theo task. SHA-256 quan sát được của file cung cấp và bản sao là `ab960c78a366845a117d1f3abfbe6e9e0e92fbf3a3ce14fb103794e02a355e27`, nên identity pin bị lệch và được giữ là blocker bằng chứng. Bản sao chạy ở
`/tmp/ida-p302/kr-full.exe.i64`; IDB nguồn chỉ đọc. Kết luận địa chỉ, thứ tự đọc và độ rộng dưới đây là
`source=kr_static`, `status=confirmed`; chưa có capture `wine-f2f3` nên quyền server và ý nghĩa gameplay vẫn
`unknown` khi được ghi rõ.

Đã đối chiếu [P263 Start121/spawn](f3-pve-start121-and-spawn-re.md), [P291 HP/damage/transition](f3-pve-boss-hp-damage-transition-re.md),
[P272 room mode/team](f2-f3-room-mode-setter-and-team-ui-re.md) và [P811 MonAction](f3-pve-monaction-wire-re.md).

## Dispatcher và các reader

`CGameStage::OnPacket` tại `0xE5D3A0` dùng `opcode-20` để tra byte/jump table tại `0xE5DE9C`/`0xE5D409`
cho dải `0..254`; opcode `306` rẽ thẳng tới `0xE684E0`. Các slot reader là virtual `+0x3c` (u8),
`+0x40` (u16 hoặc i16 tùy callsite), `+0x44` (u32) và `+0x58` (đọc blob).

| Wire | Handler | Thứ tự trường logic và điều kiện |
|---|---|---|
| S→C 203 | `0x115CBF0` | `u8 stage` (`+0x3c`), kiểm bằng `E150F0`; `u16 object_id` (`+0x40`); `u8 owner_or_slot` (`+0x3c`); `i16 class_selector` (`+0x40` sign-extend); `raw[28]` qua `+0x58`. Chỉ gọi `115CCB0` khi stage khớp. `115CCB0→115DCF0→115DD30` đăng ký object; raw được đưa vào init vtable `+0x104` của object. `CGONpcBasicMon` là một RTTI nhánh, nhưng template/boss/HP trong raw chưa xác định. |
| S→C 204 | `0x115CB10→0x115D2E0` | `u16 object_id` (`+0x40` dùng `movzx ax`), `u8 slot` (`+0x3c` dùng `movzx al`). Nếu `115DB10(object_id)==0` không đổi state. Duyệt `i=0..sub_13B07C0(sub_55C7E0())-1`, so `sub_1240B00(i)==slot`: khớp thì `sub_11656C0(0)` (local), reset `sub_1165780(0)`, sequence `sub_1165290()+300` qua `sub_11652B0`; không khớp thì `sub_11656C0(1)` (remote) và registry path. Vì vậy byte slot là chỉ số authority/host mà client tra, không phải `player_id` đã chứng minh; các reader này không đọc player ID, còn player ID chỉ xuất hiện ở roster Start121. |
| S→C 205 | `0x115CB10→0x115D130` | `u16 object_id` (`+0x40`), sau đó hai giá trị `u32` (`+0x44` mỗi lần). Object hợp lệ được tra, gọi vtable `+148` với hai tail; semantic remove/death chưa xác nhận. |
| S→C 306 | `0xE684E0` | Luôn đọc `u8 sub`, `u16 a`, `u16 b`. `sub=9` đọc thêm `5×u8`, rồi `u32` (`+0x44`), tính lưới và gọi `B9E710`; `sub=12` đọc thêm `i16 row`, `i16 col`, gọi `E704E0(col,row,1,…)` để destroy box rồi gọi lại reader 203 (`115CBF0`). Các sub khác bỏ qua. Đây là đường CreateBoxMon; không tự chứng minh boss spawn. |

`115CCB0` chuyển `(object_id, class_selector, owner_or_slot, raw[28])` vào các RTTI nhánh
`CGOLarva`, `CGONpcBasicMon`, `CGORabbit`, `CGOWriggleMon`, `CGOTail`, `CGOCatchMon`,
`CGOCatchTailMon`, `CGOEscapeMazeMummy`. `115DD30` đặt object id, truyền trường thứ ba vào object init và
chỉ gán local khi tham số slot khác `-1` và `sub_1241090(slot)` tìm được; nhãn nghiệp vụ của hai trường
203 vẫn giữ nguyên để tránh suy diễn.

## MonAction, owner gate và writers

Gate tick `0xB91F60` chỉ gọi `0x1017890` khi `object->vtable[+24]()!=0` và
`sub_11656A0(this-184)==0`. StageClear tạo object qua `0x73C790→0x115D440→0x115DD30` với owner `-1`;
đây là lý do object có thể tồn tại trước khi nhận delegation 204.

`C→S 132` tại `0xF53320`/`0xF50DD0` luôn ghi prefix `u32 session/owner`, `u16 object_id`, `u16 kind`.
Các callsite đã pin: kind 0 có object/target id; kind 1 có `u8`; kind 9/10/11 có cặp `u16`; kind 12
có `u8 selector,u8 value`; kind 13/14/15/16/17/18/19/22 có tail theo state object (u8/u16 hoặc rỗng).
Nhánh boss-action riêng được pin ở P291: kind 27 có `2×u16`, kind 32 có `u8`, kind 35 có `u32` (từ chối
`-1`), kind 37 có blob reader `0xF136AF80`; guard là RTTI `CGONpcBasicMon`, object `+184` chưa bị chặn
và vtable `+304` khác 0. Không field nào chứng minh damage scalar hoặc HP authority.

Không tìm thấy callsite tĩnh `sub_1164C10(204)` trong toàn bộ các writer MonAction đã quét; các opcode writer
được pin là 132, 129 và 180. Vì vậy hướng **C→S 204** và điều kiện client tự phát nó là `unknown`, không
được tạo frame giả từ IDA. Cần capture hai chiều để phân biệt một writer gián tiếp với việc 204 chỉ là
S→C delegation.

`C→S 180` có ba writer:

* `0x629940`: prefix `u16 object_id,u16 kind`; kind 0→`u8` tại object `+40`; kind 4/3/5→`2×u16`
  tại lần lượt `+44/+48`, `+52/+56`, `+60/+64`; kind 6→`u8 selector` 14/15/16 rồi `u8` tại `+68/+72/+76`;
  kind 8 không tail. Mỗi kind chỉ phát khi sentinel field tương ứng khác `-1` (kind 3/5 còn có guard
  `149AE60`).
* `0x6292A0`: kind 9, object id rồi target id; yêu cầu RTTI `CGONpcObject`, state/local guard và target
  entry hợp lệ.
* `0x627DE0`: kind 10, object id, target/object id rồi `2×u32` từ state object.

S→C 132 tại `0xE610C0` bắt đầu bằng `u8 sub` (`+0x3c`), rồi đọc các tổ hợp `u16` (`+0x40`), `u8`
(`+0x3c`), `u32` (`+0x44`) và blob (`+0x4c`) để cập nhật counter/script người chơi. Không có nhánh
đọc trực tiếp getter HP boss; đây là event/action state, không phải bằng chứng server damage.

S→C 180 là case 160 của dispatcher. Với `sub_1220550()!=0`, `0xE72490(0,0)` chuyển state UI/stage
(11, 20 hoặc 23 tùy context); nhánh còn lại gọi vtable `this+0x2d8` (đã nối tới `0xE64950`). `E64950`
đọc control `u8` và các roster `u32/u8` rồi reset hoặc dựng lại stage. Đây là đường exit/next-stage; mapping
clear/win/loss và body wire đầy đủ vẫn `unknown`.

## Contract relay tối thiểu sau `121 → 153`

1. Khi Start hợp lệ, tạo stage context với `stage:u8`, registry `object_id:u16`, `class_selector:i16`,
   `owner_slot:u8` và `raw[28]` bất biến; giữ map/mode/roster từ 121 và chỉ dùng 153 làm mốc đã vào stage.
2. Với mỗi spawn 203, server cấp `object_id` duy nhất trong stage, relay nguyên thứ tự 203 tới mọi peer,
   không tự gán boss/HP từ raw chưa giải. Object tạo từ XML có owner `-1` vẫn phải vào cùng registry.
3. 204 là lệnh chuyển authority: chỉ server chọn `slot:u8` từ roster hiện tại, kiểm object tồn tại và
   relay cùng `(object_id,slot)` tới host lẫn guest. Client khớp slot sẽ tick local; peer khác giữ remote.
4. Chấp nhận 132/180 từ connection đang sở hữu object, kiểm `stage`, `object_id`, kind và độ dài tail;
   relay payload đã kiểm tra tới peer còn lại. Không tin client tự quyết HP, damage, phase, reward hoặc clear.
5. 205 chỉ được relay khi object tồn tại; giữ hai `u32` opaque cho tới khi capture pin semantic, rồi tháo
   registry đồng nhất trên mọi peer.
6. Khi stage clear/next-stage, phát 180 và các transition 196–199 theo frame server đã quyết định; không
   suy default từ handler UI. Nếu không có capture, đánh dấu pending và không nâng gate tương thích.

State-machine này là `design` tối thiểu để đặt trong `kr-service/room_io.rs`, giữ quái sống và đồng bộ host/guest; thuật toán owner-slot gốc,
đường C→S 204, HP/damage, wave-clear và thứ tự 180/196–199 cần `wine-f2f3` capture.
