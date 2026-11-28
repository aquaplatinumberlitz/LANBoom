# P277 — B2: luật thắng và packet mode Baseball / Kart / Bula / CAPong

## Phạm vi và tái lập

Phân tích dùng build KR 00967, image base 0x400000, IDA database copy SHA-256
6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1 và source image
kr-full.exe SHA-256 cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b.
Bản copy được mở headless bằng IDA 9.4; không ghi IDB nguồn. Đối chiếu: #810, #836, #830
và neo dispatch F2/F3. Kết luận code/RTTI là kr_static/confirmed. wire opcode, quyền server,
điều kiện thắng và kết quả round là unknown nếu chưa có capture Wine f2f3-r5+.

## Dispatcher và reader

CGameStage::OnPacket tại 0xE5D3A0 đọc opcode qua packet vtable +60; với opcode <306,
nhánh chính trừ 20, đọc byte tại 0xE5DE9C[index] rồi nhảy bảng 0xE5DDC4. Các binding:

| Wire / nguồn | Handler VA | Reader/consumer |
|---|---:|---|
| 110 (index 90) | 0xE5E2C0 | u8 slot (+60), u32 (+88), gọi 0x1240A20(slot,value). |
| 132 (index 112) | 0xE5E640 | component/event reader; field chưa đủ. |
| 153 (index 133) | 0xE5E6D0 | blob/start-state reader; chi tiết ở #811/#830. |
| 155 (index 135) | 0xE67640 | u8 slot (+60), u8 kind (+56), RTTI IEatObject/IAbilityObject, vtable +36. |
| 156 (index 136) | 0xE67770 | u8 slot (+60), u8 kind (+56), RTTI IEatObject/IAbilityObject, vtable +52. |
| 165 (index 145) | 0xE63260 | pickup/object consumer; guard IEatObject/CGOBomber. |
| 170 (index 150) | 0xE85B60 | component callback; field chưa đủ. |
| 185 (index 165) | 0xE67470 | u8 slot (+60), entity vtable +84 (RebirthToGhost). |
| 196 (index 176) | 0xE73760 | component packet; field chưa đủ. |
| 197 (index 177) | 0xE751F0 | hai u32 qua +68, nhân 1000; entity vtable +516. |
| 198 (index 178) | 0xE74410 | component packet; field chưa đủ. |

Opcode 306 đi nhánh trực tiếp 0xE684E0; 547 đi 0xE69090; 312..547 dùng base 312,
548+ dùng base 548. Default thử component vtable +64 rồi fallback 0xD5F5A0. Đây là
quan sát tĩnh, không xác nhận server gửi các opcode.

## Baseball

RTTI/asset có aGameBaseballIm, aGameBaseballti và aBaseballmission; map Baseball01..10
là script map theo #836. Trong 0xE63260 có consumer IEatObject, CGOBomber, event id 168
và timer/score helpers, nhưng không có reader tên home_run, base, bat hoặc công thức thắng
gán chắc cho Baseball. Packet 110, 132, 153, 165, 196..198 là handler chung; chưa có
capture chứng minh Baseball phát/nhận chúng.

Map/script và object consumer là kr_static/confirmed. Home-run, base score, ball/bat trigger,
packet thắng, round termination và authority server đều unknown. Đo tiếp: Wine hai client,
ghi raw opcode/cursor tại 0xE5D3A0, RTTI actor/object lúc bat-hit và score, rồi đối chiếu
packet sau mỗi base và lúc ván kết thúc.

## Kart

RTTI CKartComponent vtable 0xF0AA50; constructor 0xF09BC0 khởi tạo subobjects và 0xF0A310
reset item/race state (16 slot loop, callback id 133). CGOTileLap factory/RTTI ở 0xEB48E0/
0x1747BA0; cờ TileInfo +60 chọn lap object thay ground. Tile tuple, gas và tire fail-closed
đã pin ở #836.

CKartComponent có callback paths 0xF0A000 (dispatch subtype 186/194), 0xF0A190, 0xF0A200
và 0xF0A310; chúng đọc state/component, không đọc packet reader trong các thân đã decompile.
Không thấy handler OnPacket tách tên checkpoint/lap/finish trong bảng 0xE5DE9C. Checkpoint,
lap count, finish line, HUD/score sync, finish packet và thắng đua đều unknown; không suy
chúng từ tên LapTile, Race hoặc TileInfo. Đo tiếp: capture hai client qua một vòng đầy đủ,
breakpoint CGOTileLap/CKartComponent và ghi wire/RTTI tại checkpoint, finish, HUD update.

## Bula

RTTI CBulaComponent vtable 0xEFDD30, CGOBula 0xF00FC0, CBulaContext 0x176D484,
CGOBulaDisplay 0xF02210; map script là CMapScriptBula. Loader chung 0xEA1EE0 gọi slot
map +0x64 và reader Soul 0x115C770, như #810.

0xEFC020 là component init: đọc tile grid, đếm object, gọi CBulaComponent/CGOBula và
đánh dấu object id 10001..10199. 0xF03920 khởi tạo CGOBulaDisplay, map/style index,
sprite GameBulabat, timer mặc định +124=1000000 và +125=70. Đây là state client, không
phải điểm số server.

Beyond S→C 121 tail ở #810, chưa có handler riêng chứng minh capture/score/win. Ứng viên
chung là 110, 153, 155/156, 165, 196..198; 185 chỉ là ghost transition. Ý nghĩa
OuterSoul/InnerSoul, capture ownership, score increments, round winner/termination và
server acceptance đều unknown.

## CAPong (CAPong01, map 192)

RTTI CPongComponent vtable 0x6A5380; constructor 0x6A3670 gọi sub_EEC850(38), reset state,
đặt timer 4000/30000 và khởi tạo bốn giá trị 2,2,8,8. Tick 0x6A3980 gọi 0x6A4C50 và
giảm counter; HUD/event callback 0x6A41A0 gọi event id 208, 0x6A4260 gọi event id 184.
RTTI descriptor là 0x17D30C0. String table có WaveCapongPong, WaveCapongSkill,
WaveCapongGreen, WaveCapongPoint và các biến thể.

Không có thân OnPacket riêng chứng minh ball, goal hoặc score layout; S→C 106 ở #830 là
room setup/roster, không tái gán thành Pong init. Lượt r4/CAPong01 dừng trước host-room-setup,
nên runtime chưa tới mode. Ball/goal/score packets, S→C 106 mode init, win/termination và
authority đều unknown. Đo tiếp: hoàn tất room setup rồi capture CAPong01 tới start, nối packet
với CPongComponent tick, event 184/208, RTTI object và điểm hai phía.

## Giới hạn

IDA static không chứng minh client thực thi mode, server chấp nhận packet, công thức thắng/hòa,
reset round hoặc sync HUD. #830 có sáu mode started-ok nhưng không có Baseball/Kart/Bula/CAPong
full-round capture. Không nâng contract trước wine-f2f3-r5+; giữ raw/capture/hash và dọn bản
copy sau mỗi lượt.
