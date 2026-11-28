# P290 — B2: luật thắng tám họ mode F2 lõi

## Phạm vi và nguồn

Phân tích dùng build KR 00967, image base `0x400000`, IDA 9.4 headless và bản sao IDB có SHA-256
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Bản sao được mở ở
`/tmp/ida-p290/kr-full.exe.i64`; IDB nguồn không bị sửa. Đối chiếu trực tiếp: [#852](f2-bula-kart-baseball-win-rules-re.md),
[#851](f2-f3-room-mode-setter-and-team-ui-re.md), [danh mục F2](../content/f2-mode-catalog.md), và các neo mode
trong [#810](f2-bula-tail-and-mode-wire-re.md). Kết luận dưới đây là `kr_static/confirmed`; không có Wine
`f2f3-r5+` trong lượt này, nên quyền server, công thức thắng, hòa, kết thúc và reset ván là `unknown`.

## Dispatcher chung

`CGameStage::OnPacket` tại `0xE5D3A0` lấy opcode từ packet vtable `+60`, trừ 20 và dùng bảng byte
`0xE5DE9C`/jump table `0xE5DDC4`. Nhánh đã nối được gồm `110→0xE5E2C0` (slot u8 và state u32,
consumer `0x1240A20`), `132→0xE5E640`, `153→0xE5E6D0`, `165→0xE63260`, `170→0xE85B60`,
`185→0xE67470`, `196→0xE73760`, `197→0xE751F0`, và `198→0xE74410`. `185` đọc slot u8 rồi gọi
entity vtable `+84`; thân `0xE67470` dựng thông báo `RebirthToGhost`, duyệt entity và gọi cùng
transition. Đây là đường rebirth client; không chứng minh server chấp nhận infection/cure.

## Các họ và state machine tĩnh

| Họ | RTTI/component và handler đã xác nhận | Điều quan sát được tĩnh | Còn unknown cần `wine-f2f3-r5+` |
|---|---|---|---|
| **Zombie** | `CZombieComponent` vtable `0x17781A0`; `CZombieState`, `CSeedZombieState`, `CZombieBomberState`; `0xFB14F0`, `0xFB1790`, `0xFB1020`. | Init đặt timer `90000`; `0xFB14F0` phát C→S packet `182` với kind `2`, slot và hai byte dữ liệu. `0xFB1790` nhận roster/state, nhận diện `CGOZombieBomber`, gọi entity `+516(1,263)` và refresh `0xE72400`. `0xFB1020` reset bảng 65×75 và gọi entity `+636(0)`. S→C `62` được phát khi entity vtable `+484` báo trạng thái. `185→0xE67470` là rebirth-to-ghost chung. | Infection owner, số lần rebirth, cure, timer authority, điều kiện zombie/human thắng, packet 182/62 field meaning, win banner và server-side validation. |
| **Coloring** | `CColoringComponent` vtable `0x16F852C`, `CGOGameResultColoring` RTTI `0x19B8D70`; packet type `186/351` qua `0x638340→0x639210/0x639280`. | Type 186 đọc `u8,u8,u32` và gọi `0xDF3960`. Type 351 có subtype 1–7: `0x639500` đọc tọa độ tile, hai byte màu và giá trị; `0x6396E0` đọc danh sách ô; `0x639800` lưu hai bộ đếm và chọn phía có `0x63B930`; `0x6398C0/0x639A30` cập nhật HUD/đồng hồ. `0x639350` phát C→S `229` với kind và tọa độ. | Quyền paint/count, công thức điểm và tie, ngưỡng hoàn tất tile, server score, packet S→C win/banner và reset. |
| **Hamster** | `CHamsterFarmComponent` vtable `0x16FBE20`, `CGOHamsterHeadCount`; `0x6619D0`, `0x661F70`, `0x6617B0`. | Packet type `182` đọc năm u16 rồi gọi `0x6624E0`, ghi bộ đếm theo key và cập nhật max. Khi giá trị đạt ngưỡng, client dựng HUD và gọi `D1D790(42,0)`; ngưỡng tiếp theo gọi `0xF61170`. Init `0x6617B0` đặt asset `Game/HamsterCount`, timer `90000`. Packet type 186 dùng `0x662560→0xDF3960`. | Ý nghĩa point/catch, escape, ai phát event thắng, ngưỡng server, packet 42/banner, hòa và reset. |
| **Rabbit** | `CRabbitCatchComponent` vtable `0x1775380`, `CMapScriptRabbitCatch`, `CGORabbitCatchHeadcount`; `0xF5FC50`, `0xF5FF00`, `0xF601F0`. | `0xF5FC50` cũng nhận packet type 182 với năm u16, lưu count per key, cập nhật max và khi đạt ngưỡng gọi S→C UI event `42`; ngưỡng phụ gọi `0xF61170`. Init phát C→S `182` (kind `2`, slot, dữ liệu random từ bảng). `0xF601F0` duyệt entity và phát S→C `62` khi vtable `+484` báo bắt/thoát; timer/state được reset qua `0xF60CA0`. | Điều kiện catch/escape, điểm theo người/đội, quyền script, packet 182/62 layout, win banner, server acceptance và reset. |
| **Wriggle** | `CWriggleComponent` vtable `0x1777880`; `CIamWriggleComponent` vtable `0x16FD7D4`; state RTTI `CIamWriggleState`, `CInfectionStateWriggle`, `CSeedIamWriggleState`, `CIamWriggleBomberState`. | Tick `0x67BC90` xử lý entity chưa active/đã chuyển, gọi entity action `200`, tăng counter và phát C→S `262` (kind `11` hoặc `3`, slot). `0x67B920` báo S→C event `93` khi một entity đạt vtable `+208`. Reset `0x67B9C0` đặt timer `150000`; các đường `0x67BB40/0x67BBF0` xử lý timer/terminate. | Point/catch/escape authority, điều kiện “tất cả” hay một entity, infection/transform semantics, packet 93/262 fields, banner, hòa và reset ván. |
| **Popcade** | UI selector `0xC6C080` gán mode `19=Popcade`; asset `Game/Popcade_Start`, `...HurryUp`, `...ShowTime`, `...Top_UI` tại `0x171B23C..0x171B2C8`; map families PopcadeA/B/C có script tĩnh trong catalog. | IDA không tìm thấy RTTI component hoặc `OnPacket` consumer riêng mang tên Popcade. Catalog xác nhận A/B/C lần lượt có 1/2/4 spawn; room UI candidate là mode 19. | Wave/score/clear state, timer, packet report, S→C win banner, script authority và server acceptance. Không suy luật từ asset/UI hoặc map script. |
| **Gumiho** | `CGumihoComponent` vtable `0x16FB9DC`; `CGumihoState`, `CSeedGumihoState`, `CHumanState`, `CInfecteeState`; `0x65CE70`, `0x65E650`, `0x65E7A0`, `0x65E880`, `0x65EBA0`, result `0x65EFC0`. | Type `357` dispatch subtype 0–9. Subtype 2 (`0x65E650`) đọc hai entity và khi đủ cả hai gọi clear/effect; subtype 3 (`0x65E7A0`) dùng `30*stage` timer; subtype 4 (`0x65E880`) tạo effect/transform; subtype 8 (`0x65EBA0`) tính bonus và hiển thị `GumihoLucciBonusMsg`. `0x65C690` phát C→S `236`; khi bomber state đổi, phát C→S `110`. `0x65EFC0` dựng banner `ResultTeamGumiho` hoặc `ResultTeamHuman` theo team/result context. | Tail capture/transform ownership, infection/cure, point/bonus authority, timer, packet 357/236 field meaning, server win check, banner trigger và reset. |
| **SuperFighter** | `CSuperFighterComponent` vtable `0x177B56C`, `CSuperFighterComponent2`; result RTTI `CGOGameResultSuperFighterRound/End`; `0xFCE1C0`, `0xFCDCB0`, `0xFCDDD0`, `0xFCDAA0`, `0xFCE080`. | Packet type `659` được `0xFCE1C0` tách theo payload `21100`, `21200`, `21400`, `21500`: gọi entity vtable `+612`, `+32`, lặp hit/round operations và làm việc với 5/10 entries. `0xFCDAA0` kẹp HUD counters (3..5 và 0..2). `0xFCDCB0/0xFCDDD0` dựng roster/round display; `0xFCE080` gửi kết quả hiển thị qua `0xE0CD20`; destructor/cleanup dùng `0xFCDA20`. | HP/hit/KO authority, round score, số round, payload 659 semantics, server acceptance, win/lose banner packet, tie và reset. |

## Giới hạn và phép đo tiếp

RTTI, vtable, packet reader và các lời gọi HUD/C→S/S→C ở trên chỉ chứng minh client code tồn tại và đường
đọc/ghi tĩnh; chúng không chứng minh client đã chạy, server gửi packet, hay server kiểm tra điều kiện đó.
Wine `f2f3-r5+` cần chạy hai client cho từng họ: một đường thắng và một control không kích hoạt; lưu raw
opcode/cursor tại `0xE5D3A0`, payload trước/sau từng handler, RTTI entity, C→S report, S→C banner, kết quả
round và reset ván kế. Chỉ sau capture mới có thể chuyển các mục `unknown` thành contract `RoomRules`.
