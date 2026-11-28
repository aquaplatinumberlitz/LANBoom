# P291 B3 — PvE boss/monster HP, damage và chuyển phase trên KR 00967

Nguồn là IDA 9.4 headless trên bản sao `local/research/dsh1/kr-full.exe.i64`, IDB SHA-256
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`, image base `0x400000`.
Bản sao chạy là `/tmp/ida-p291/kr-full.exe.i64`; IDB nguồn chỉ đọc. Đây là `kr_static`; chưa có
Wine co-op `f2f3-r5+`, nên quyền quyết định của server vẫn `unknown`.

Đối chiếu trực tiếp [#811](f3-pve-monaction-wire-re.md) và [#848](f3-pve-start121-and-spawn-re.md).

## C→S: yêu cầu hành động, trúng bom và damage

`CGameStage::OnPacket`/`0xE5D3A0` dùng bảng `opcode - 20`. Writer action ở `0xF50DD0` và các
hàm `0xF53320..0xF572E0` dùng prefix `u32 session` (`sub_1164C10`/`sub_14EBD90`) rồi `u16
object_id` và `u16 kind`.

| wire | VA | body đã đọc | mức kết luận |
|---:|---|---|---|
| 132, kind 27 | `0xF55560` | Sau `object_id`: hai `u16` từ `0xF56900`. Object phải là `CGONpcBasicMon`, chưa bị guard `sub_1017970(object+184)`, và vtable `+304` khác 0. `0xF56900` chọn điểm trong vùng script/target; không đọc một trường damage riêng. | Writer và width/order `kr_static/confirmed`; nghĩa “hit/damage”, target và server validation `unknown/candidate`. |
| 132, kind 32 | `0xF53640` | Sau kind ghi một `u8` tại `script_object+36`. | Action/event của script, không đủ gọi là damage. `kr_static/confirmed`; nghiệp vụ `unknown`. |
| 132, kind 35 | `0xF539E0` | Sau kind ghi một `u32` tại `script_object[9]`; từ chối khi giá trị `-1`. | Có thể là sequence/target state; không chứng minh damage. `kr_static/confirmed`; nghĩa `unknown`. |
| 132, kind 37 | `0xF572E0` | Sau kind ghi blob `0xF136AF80` (được đóng bằng reader +120). | Action payload; layout nghiệp vụ và relay `unknown`. |
| 132, các kind khác | `0xF50DD0`, `0xF53320` | Kind 0, 1, 9–19, 21, 22 và các kind đã nêu ở trên; tail là `u8`, `u16`, hai `u16`, object-id hoặc blob tùy kind. | Cùng contract MonAction/script của #811; không gán damage nếu chưa có capture. |
| 133 | `0xE705F0`, `0xE706D0`, `0xE707D0`, `0xE708E0`, `0xE732E0` | `u16 object_id`, `u8 sub-action` 1–6, rồi các `u8/u16/u32` tọa độ/trạng thái theo sub-action. | Component/script action; không thấy giá trị HP hay damage. `kr_static/confirmed` về reads/writes. |
| 180 | `0x629940`, `0x6292A0`, `0x627DE0` | `u16 object_id`, kind 0, 3, 4, 5, 6, 8, 9 hoặc 10; tail theo #811. | Kết quả MonAction/rời stage; không phải bằng chứng server chốt sát thương. |
| 186 | `0x6C34A0` | `u16 object_id`, `u8` hướng/trạng thái, sáu `u32` tọa độ/điểm, hai `u8`; phát từ đường RollAttack. | Movement/roll payload candidate; không có damage scalar. |

`RollAttack::MonsterAttackReq` ở `0x6C1BC0` và `0xF3B740` chỉ thực thi state 34–37 khi cờ
host `sub_11656A0(this-46)` khác 0 hoặc `attackSeq` khớp `this+316`. Đây là reader/guard phía
client (`kr_static/confirmed`), không chứng minh host hay server là authority cho HP, damage,
spawn hay reward. Không tìm thấy writer riêng có tên `MonsterAttackReq` để pin rằng một frame
C→S cụ thể là “đánh trúng boss”.

## S→C: object HP, phase, shield và reward

* `S→C 203` (`0x115CBF0`) đọc `u8 stage, u16 object_id, u8 owner_slot, i16 class_selector,
  raw[28]`, rồi `0x115CCB0/0x115E090` tạo/đăng ký synchronized object. `raw[28]` được chuyển
  vào init object; chưa chứng minh byte nào là HP hoặc boss flag. `S→C 204` là `u16 object_id,
  u8 slot` qua `0x115D2E0` (local/remote owner delegation). `S→C 205` là `u16 object_id,
  u32, u32` qua `0x115D130` để tháo object; không được gọi là boss-death nếu thiếu runtime.
* `CMonSeasonBossHP` được tạo ở `0x100E4A0`; nạp bốn asset gauge đỏ/cam/vàng/xanh và nền
  MonsterSeason2. Tick/vẽ ở `0x100EA40`/`0x100E680` lấy object qua `0xF17A10`, rồi đọc
  vtable `+196` (giá trị hiện tại), `+200` (giá trị tối đa) và `+204` (giá trị phase/angry
  được dùng trong tỉ lệ 100×value/max). Các ngưỡng 0/50/75/100 chọn màu; khi current giảm,
  client giảm bộ đếm nội bộ và đặt timer 5/25 frame. Đây là client reader/renderer
  `kr_static/confirmed`, không phải chứng cứ server gửi HP hay client được phép tự quyết định.
* Handler wire 132 ở `0xE610C0` đọc sub-opcode rồi cập nhật các bộ đếm người chơi qua
  `sub_13E4930/0x1240B20`; các case đọc `u16/u8/u32` không chạm trực tiếp getter HP boss.
  Vì vậy không gán S→C 132 là HP sync của boss.
* Cụm PvE của `CGameStage::OnPacket`: 196 (`0xE73760`) đọc `u8 variant,u32,u16` và tail
  variant 0/1/2/4; variant 0 đổi phase nội bộ 2→3, variant 2/4 đổi map context. 197
  (`0xE751F0`) đọc `u32,u8,u32,u32,u8`, nhân hai thời gian với 1000 và reset timer. 198
  (`0xE74410`) đặt clock/map và gọi script hooks. 199 (`0xE72EC0`) đọc `u32,u8,u8,n` và
  các record `(u16,u32,u8,u8)`, đưa vào `0xE15ED0`. Đây là transition/timer/script state;
  variant server dùng cho từng wave, rage threshold và invulnerability window vẫn `unknown`.
* `Item/Shield` được tham chiếu trong 197/198 và các effect handler 155/156, nhưng không có
  branch boss-specific chứng minh “shield frame” hay bất tử. Loot/reward cũng chưa có packet
  được pin: wire 175 (`0xE5F610 → 0xE78AF0`) và wire 180 (`0xE72490`) đi qua result/UI
  (`0xE4DB70`) và stage exit/next-stage; chúng không expose một danh sách reward boss trong
  reads đã đo. Quyền cấp và ghi reward là `unknown`.

## Chuyển wave → boss → victory/defeat

* Selector factory `0xE7F830 → 0xE7FED0 → 0xEEF020` tạo `CStageClearComponent` (case 14,
  ctor `0xF1AD20`) hoặc `CMonSeason2Component` (case 22, ctor `0x10087B0`). Đường XML
  `0x73C790` có thể tạo `CGONpcBasicMon` trong init; không cần một spawn frame riêng.
* `CMonSeason2Component::OnPacket` (`0x100A360`) chỉ có nhánh riêng wire 161 rồi chuyển phần
  còn lại cho base. Init/state ở `0x1008990` đặt state 1 và timer 300000; khi state 1 và
  `sub_EAE8F0` cho phép, `0x1009AD0` reset stage context và gọi `sub_13F1440` ba lần. Đây là
  client transition machinery, chưa phải bằng chứng điều kiện wave clear.
* `CStageClearComponent::0xF1B130` dùng `event_stage` từ 121, đọc script stage-clear và
  parse client data. `0xF1D430` xử lý state 1 rồi gọi `0xF1CF00` và ba lần `sub_13F1440`.
  `0xF1D4C0` nhận wire 359 (`u32,u16,2×u8,3×u32`) để tạo effect qua `0xE9E090`; wire 609
  đọc `u16` và cập nhật counter qua `0xE17C60`. Chưa nối được các callback này với boss death.
* Wire 180 handler `0xE72490` chọn stage 20, 11 hoặc 23 tùy context/flags; `0xE78AF0` áp
  result/object state, gọi result UI và có nhánh `CStageClearComponent` phát C→S 194 với
  một `bool`. Đây là cửa sổ final result/advance đã xác minh tĩnh; thứ tự thực tế
  wave-clear → boss spawn → phase clear → victory/defeat, cũng như server validation, vẫn
  `unknown`.

## Ranh giới bằng chứng và phép đo tiếp

`kr_static/confirmed`: VA, dispatch, reader/writer width/order, object HP getter usage và
client state transitions nêu trên. `candidate`: nhãn action/phase/target suy từ consumer.
`unknown`: server-authoritative hit test, damage amount, HP mutation, rage/invulnerability,
boss identity trong raw spawn, loot/reward, wave-clear condition và final result policy.
Wine r5 tối thiểu cần hai client, raw frame hai chiều và timestamp: đối chiếu C→S 132 kind 27
với object/target, S→C 203/204/205 và getter +196/+200/+204; ghi 196–199/175/180 quanh từng
wave, đổi owner, boss death, clear, advance, win và loss. Không dùng encoder tự sinh để đóng
contract.
