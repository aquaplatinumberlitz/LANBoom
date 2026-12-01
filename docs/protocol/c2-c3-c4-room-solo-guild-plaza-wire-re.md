# P465 — Hợp đồng gói tin cho phòng chờ, chơi một người, bang hội và quảng trường

Phân tích chỉ đọc trên PE KR 00967 `kr-full.exe`, SHA-256
`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x400000`.
Địa chỉ trong bài là VA. Độ rộng, thứ tự và cạnh gọi được ghi là `kr_static/confirmed`
trừ khi nêu trạng thái khác. Bằng chứng xác nhận phía client; lịch phát gói, quyền và chính
sách của server gốc vẫn là `unknown`. Không có lượt chạy hoặc capture mới.
[Record bằng chứng và công thức tái lập](../evidence/content/c2-c3-c4-room-solo-guild-plaza-wire-re.json).

Đối chiếu [quảng trường P292](f5-plaza-and-messenger-wire-re.md),
[Messenger P307](f5-choco-chat-friend-guild-commands-re.md), [header CHOCO](f5-choco-730-763-object-mode-and-f7-tabs-re.md),
[bảng quái P309](f3-pve-monster-table-and-stage-progression-re.md) và
[mode/game type](f2f3f7-mode-gametype-and-team97-re.md). Nguồn `boomkr-re/docs/kr-content.md`
chỉ dẫn tới `StageClearScript`; nguồn VN `boom-re/docs/lobby.md` và `oc_c-square.md` giúp
phân biệt sảnh có quảng trường với khu quảng trường riêng. Số opcode và địa chỉ VN không
được dùng cho codec KR.

## C4 — Quảng trường riêng

### Nút vào, đổi stage và rời quảng trường

Tên RTTI của lớp riêng là `CSquareStage` (type descriptor `0x19CF060`, vtable `0x178BB08`).
`0x125D190` là bộ dựng stage chung. Bảng `0x125DB7C → 0x125DB44` dùng chỉ số
`stage_id - 1`: ID **20** tới `0x125D895 → 0x1129180` và dựng `CSquareStage`;
ID **11** tới `0x125D497`, chọn một trong các biến thể sảnh theo loại kênh.
`CLobbySquareStage` là biến thể loại 0 của stage 11, dựng ở `0x125D53F` và dispatch
ở `0x82A530`. Bảng P292 áp dụng cho biến thể đó.

| Cạnh | Thân gói và hành vi |
|---|---|
| UI vào quảng trường | Asset nút `GlobalUI/BtSquare` ở `0xBEE39C`. Đường sự kiện thanh chung `6003 → 0xBE5A68 → vtable +0x10C` trên `CLobbyStage` tới `0xDA1C90`. Hàm này có nhánh báo `SquareEnterOnePlayer` khi số người local khác 1; nhánh gửi tại `0xDA1DAF` dựng **C→S 689, thân rỗng**, rồi đặt `stage+0x673C=1`. Cạnh từ widget asset đến mã sự kiện là `candidate`; writer vào quảng trường được xác định độc lập bởi nhánh báo của chính nó. |
| Kết nối khu riêng | `CLobbyStage::OnPacket 0xDA1F30`, bảng dải cao dùng `opcode-535`, nhận **S→C 535** ở `0xDA2025 → 0xDA2910`. Đọc `u8 result`; result 1 đọc tiếp `u8 selector,u32 aux,u32 address,u16 port`. Địa chỉ 0 báo `SquareErrCannotConnect`; đường có địa chỉ gọi `0x13AD9B0` với mã sự kiện `0x402` để mở kết nối. Result 0 báo lỗi kết nối. Thứ tự phát 535 và 103 của server chưa có capture. |
| Chọn đích | Dispatcher chung `0xD68C90` nhận **S→C 103** ở `0xD69381 → 0xD75700`: thân `u16 stage_id`. Giá trị 20 gọi `0x12562F0(20)` và gửi **C→S 649 rỗng** qua `0x1256170`. Giá trị 11 đặt đích 11 rồi gọi `0x1256100` (writer 86, rỗng). Hai giá trị này có cạnh trực tiếp tới bộ chuyển stage; 535 xử lý kết nối. |
| Bắt đầu khu | `CSquareStage` virtual `+0xB0 → 0x11298C0` chuẩn bị UI tải và gửi **C→S 647 rỗng** ở `0x1129A80`. **S→C 495** tạo ngữ cảnh bản đồ và **S→C 496** nạp danh sách actor; cuối đường 496 client gửi **C→S 648 rỗng**. Vì vậy 648 ở đây xác nhận đã nạp danh sách. |
| Rời khu | `CSquareStage+0x144 → 0x112E4F0` gọi `0x1256000(0)`: đóng kết nối phụ, đặt đích 11 và dựng **C→S 690** tại `0x125609C`, thân `u8 selector,u32 local_key_148` (key của local 0 từ `0x13B0D10`). Đường lỗi 535 cũng gọi cùng helper với đối số 1. **649** còn được gửi từ `S→C 16 → 0x112E760` khi chọn khu; không dùng 649 như mã rời khu duy nhất. |

### Toàn bộ nhánh riêng của CSquareStage

`0x178BB08+0xCC → 0x112C2A0` đọc opcode qua virtual `+0`. Hai bảng là
`0x112C6AC/0x112C698` cho `opcode-16` (0..225), và
`0x112C820/0x112C790` cho `opcode-421` (0..121). Case 297 so riêng tại
`0x112C2C7`. Bảng dưới ghi điểm nhận cuối hoặc điểm dispatch nếu đi qua virtual;
phần thân chưa chốt vẫn phải giữ nguyên là khoảng trống.

| S→C | Điểm nhận và phần thân đã xác minh |
|---|---|
| 16 | `0x112E760`: blob, trong blob có `u16 count,(i16,u32)[count]`; dùng để dựng danh sách chọn khu, có nhánh gửi 649. |
| 86, 87 | `0x1135480`, `0x1135F80`: kết quả tạo/vào phòng từ quảng trường. Bắt đầu bằng `u8 result`; xem thêm [nguồn setter mode](f2-f3-room-mode-setter-and-team-ui-re.md). |
| 241, 297, 421 | `0x112E590`, `0x1131CB0`, `0x1131CF0`; 241 có blob danh sách và các scalar đuôi, 421 chuyển qua reader chung. Chưa tách đủ từng biến thể. |
| 495 | `0x112EAB0`: `str map,str theme,u32 aux`. Tên map và dword tới `0x112A920`; tên theme tới lookup `Theme/` ở `0x112EB86`. |
| 496, 498, 499 | `0x112EC20`, `0x112F080`, `0x112F0C0`. 496 đọc `u16 count` rồi từng entry; 498 gọi cùng reader cho một entry; 499 đọc `u16 square_slot`, gỡ actor và xóa slot qua `0x1240260`. |
| 500 | `0x112F210`: `u16 count`, mỗi entry đọc raw 8 byte trước khi tra actor; layout con chưa chốt. |
| 501 | `0x112F310`: `u16 slot,3*u16,u8`; actor hợp lệ và cờ khác 0 có nhánh đọc thêm `u8` rồi gọi `0xB48220`. |
| 502, 503 | `0x112F440`, `0x112F4F0`. 502 đọc `u16 slot,u8` theo guard actor. 503 cập nhật hình và state; xem bên dưới. |
| 504, 505 | `0x112FED0` đọc `u16 slot,u8 state`, chuyển tới `0x1133960` có thông báo đang trong phòng, cửa hàng, chợ hoặc chế độ quan sát. `0x112FF20` đọc `u16 slot,u32, str` và cập nhật profile. Không dùng 504 làm mã emote. |
| 506, 507 | `0x11300D0`, `0x11301D0`: 506 đọc `u16 count`; mỗi entry là `u16,u8 flag`, nếu cờ bằng 0 đọc thêm `2*u32,u8`. 507 đọc `u16,3*u32,3*u8,u32,2*u16`. Ý nghĩa từng trường sự kiện còn mở. |
| 508–512 | Theo thứ tự: `0x1130410`, `0x1130680`, `0x1130880`, `0x1130A40`, `0x1130BB0`. Các nhánh 511/512 đọc một byte đầu; chưa đặt tên nghiệp vụ. |
| 513–519 | Theo thứ tự: `0x1130D20`, `0x1130D90`, `0x1130E50`, `0x1131100`, `0x1131A60`, `0x11311F0`, `0x1135DE0`. 513 đọc `u32,u8,u8`; 514 đọc `u16,u32,u8`; 519 đọc `u16,u32` và có đường dựng lời mời C→S 82. |
| 521, 522, 525 | `0x11304C0`, `0x1130420`, `0x112EDF0`. 521 đọc danh sách qua `0xE11940` và có writer 683: `2*u8,u16 count,count*(u8,u8)`; 522 đọc `u32,u8,u8`; 525 đọc `u32,u32,u8` rồi tra actor. |
| 536, 537, 538 | `0x112C346 → vtable+0xE8 → 0x112E6B0`, `0x1136700`, `0x1136800`; nhánh 536 gọi các setter hồ sơ và gửi một byte qua `0x13A5BE0`. |
| 539–542 | Theo thứ tự: `0x1136AC0`, `0x1136B00`, `0x1136BA0`, `0x1136C50`. 539 không đọc thân; 540 đọc một `u8` khi qua guard; 541 đọc hai `u8`; 542 đọc `u16 count` rồi các cặp `u16,u16`. |
| Fallback | `0x112C603` rewind cursor rồi gọi `0xD3B6F0`. Sau đó, 67 gọi `0x11323E0`, 69 gọi `0x1132270`; 462 có hook UI `0x1775` nếu `0x7036B0` bật. 643/644 không nằm trong bảng riêng này. |

### Actor, chuyển động và chat

Entry của 496/498 tại `0x1132C30 → 0x1132C70` bắt đầu bằng
`u16 square_slot,u32 player_id`. Đối với slot chưa có actor, đọc tiếp
`blob player_profile,u8 state_a,u8 state_b,u16 appearance_packed,u16 position_packed,u8 aux`,
rồi `CSlotAccessoryPacket` và một blob bổ sung. `0x1132DFC` giải profile qua
`0xD2D310`; `0x1132F05` ghi ID và state; `0x1132F19` gọi đúng accessory reader
`0xAE3950` của [106 trong phòng](f4-cosmetics-visual-projection-re.md).
Các consumer `0x12441F0/0x1211140/0x1211200` áp trang trí; mask của hai word là
`0x1FFF` và `0x1F` tại `0x1132E76–0x1132E9B`. Blob bổ sung bắt đầu bằng `u8 present`;
khác 0 gọi `0x1375760 → 0x1242390`. Nếu slot đã có actor, nhánh từ `0x1132CDE`
xử lý state trên actor hiện có và không đọc lại layout spawn đầy đủ.

503 bắt đầu `u16 slot,u8 flags`, tra actor; nếu có, nó thay phần state thấp,
đọc `CSlotAccessoryPacket` ở `0x112F620` và blob có cờ ở `0x112F7A0`.
`0x703970` mở thêm cờ một byte và, khi có, blob đi qua `0x1405920` ở
`0x112F8BD`, cùng họ reader pet đã thấy ở 106. Đây là bằng chứng có đường pet
trong cập nhật quảng trường. Cách ghép cờ, actor pet và các phần đuôi chưa đủ để dựng
một snapshot đầy đủ từ 496/503; giữ tên phụ cho blob lúc spawn.

C→S 654 có bốn `u16` qua `0x1132684/0x1132845`; ba word sau lấy từ state actor,
và đường gửi gọi `0x1164D50 → 0x13ADD10`. C→S 655 tại `0x112AEDF` gửi
`u16 local_slot,u8 actor_state`, chỉ khi có actor và thời gian từ lần trước vượt
1.500 ms. Các writer tương tác còn thấy: 656 tại `0x1134CB7` ghi `u16,u8,u8`;
658 tại `0x113722F` ghi **hai u32**; 679/680 tại `0x113440B/0x1134A0F` ghi
một/hai `u16`; 681 tại `0x1131C26` ghi `2*u16,u8`; 691/692 tại
`0x112DF9C/0x1132A51` mỗi gói ghi một `u8`. Đã pin thân writer; chưa xác nhận
654 là luồng di chuyển liên tục, cặp re-broadcast đến 500/501, hoặc luồng UDP.
Chưa nối writer bật emote hay chat riêng với hai stage Square; không suy từ opcode
504 hoặc từ contract chat CHOCO ở sảnh. Bước tĩnh tiếp theo là đi ngược từ
`0x112C8A0/0x112CF50` qua input actor và theo nhánh transport sau
`0x13ADD10`, rồi nối consumer `0x1134F30` với opcode chung.

## C4 — Bang hội, bạn bè và thư

`str` trong bảng gói game đi qua writer `0x14EC5E0 → 0x14EC600` và reader
virtual `+0x4C`; xem codec chuỗi trong [ghi chú object mode](f5-choco-730-763-object-mode-and-f7-tabs-re.md).
Hợp đồng của Messenger bên dưới là họ `CNMSerializable` riêng.

| Tác vụ | Writer/reader đã nối |
|---|---|
| Kiểm tên bang | **C→S 625** tại `0x6D92AB`: `str local_name,str name_to_check`. **S→C 467** tại `0xD6B2B0 → 0x6D9340`: `u32 reason,u8 failed`. Cờ 0 đi đường thành công; nhánh lỗi chọn `IsExistGuild`, `InvalidGuildName` hoặc thông báo giới hạn đổi tên. 467 là kết quả kiểm tên. |
| Tạo bang | UI `ConfirmMakeNewGuild`/kiểm mật khẩu tại `0x10C4890` dựng **C→S 618** ở `0x10C5415`: năm `str` (đầu là tên user local, bốn chuỗi form theo thứ tự đọc tại `0x10C5489/9B/AD/BF`), rồi `u32` ở `0x10C54CE`. `S→C 459` có consumer `0x10DD0F0`, đọc `u8 result`; 0 báo `GuildCreatFail`, khác 0 đọc tiếp `str guild_name,u32 guild_key` rồi áp hồ sơ bang vào người local. Chưa khóa tên mọi trường form của 618. |
| Mời và trả lời | **C→S 630** tại `0x10DDD30 → 0x10DDF90`, từ `ConfirmInviteToGuild`: `str local_name,str target_name,u32 guild_key,u32 local_key_160` (hai getter `0x13B0D10/0x13B0D60`). **S→C 474** tại `0xD769D0`: `str a,str b,u32 c,u32 d,str e`. Reader dùng khóa `ReceiveGuildInvite`. **C→S 633**: `u8 accepted,str e,str a`; cờ 0 ở nhánh chặn tại `0xD76AB1`, cờ 1 ở hai nhánh nhận lời tại `0xD76C97/0xD76D03`. Hai chuỗi trả lời đến từ lần đọc thứ năm và lần đọc đầu của 474 (locals `-0x60/-0x78`). Chưa gán tên nghiệp vụ cho cả năm trường. |
| Báo từ chối và follow-up | **S→C 478 → 0xD76DA0** đọc `u8 reason,str name`, hiển thị `RefuseGuildInvite` hoặc biến thể Square/Option. **S→C 633 → 0xD6B1DE → virtual +0x248 → 0xD83A30** là reader khác chiều: bắt đầu `u32,u32` rồi mở UI tùy trạng thái. Không tái dùng codec C→S 633. |
| Xin vào và rời | **C→S 616** tại `0x10D253C/0x10DF5B0` sau `ConfirmGuildJoin`: `str local_name,u32 guild_key`. **C→S 617** tại `0x10D66C2` sau `ConfirmQuit`: cùng thứ tự; có nhánh `GuildMasterCannotQuit`. C→S 631 tại `0x10DF711` ghi một `str local_name` sau `WannaCancelGuildJoinWait`. Chưa xác minh ACK của 616/617 theo từng trạng thái. |
| Tải tab và danh sách | **C→S 626** tại `0x10D15F0 → 0x10D163A` ghi `str local_name,u32 guild_key`, gồm caller sau lời mời `0xD76C64`. **S→C 469** có consumer tab `0x10D1F40`, mở đầu `u32,str,str,str,u8,u32,u16` trước phần danh sách. **C→S 621** tại `0x10D6126` ghi `3*u32`, dword cuối cố định 10; caller phân trang `0x10D6190`. **C→S 620** tại `0x10D6491` ghi `u32,str` từ ô nhập. Quan hệ request/response đầy đủ, schema từng dòng thành viên và policy phân trang vẫn `unknown`. |
| Chat bang | `S→C 730` object mode 200, subtype **4** → `0x98A7F0 → 0x14EBBA0 → 0x4D6090`; thân `str text,u32 guild_selector`. Nếu qua predicate chuỗi `0x98ABC0`, client dựng **C→S 763 subtype 5** với cùng thứ tự tại `0x98A875–0x98A8A1`. Subtype nằm ở header, không phải byte đầu thân. Đây là đường đọc rồi gửi; chưa chứng minh server phát lại chat bang tới peer bằng subtype 4. |

**Chiếu tên và huy hiệu.** Trong 106, chuỗi thứ hai sau profile được đọc tại
`0xAE35ED` bất kể nhánh. `0x12206B0` kiểm **context 82** qua `0x1220030`;
chỉ khi đúng mới copy chuỗi qua `0xD2DCD0` vào profile `+0x13C`.
Reader profile `0xD2D310` cũng ghi cell đó từ chuỗi trong blob (call
`0xD2D663`), nên `name_b` là nhãn codec, chưa đủ để gọi là tên bang chung.
291 đi tới `0xAE6330` và đọc chuỗi thứ hai trong blob ở `0xAE6483`; không
đi qua cổng `0x12206B0` của 106. Không có bằng chứng hai trường này mang
huy hiệu. Hệ Messenger có `CNMGetGuildMarkFileFunc` trong RTTI; cần nối
cache ảnh/huy hiệu tới getter UI trước khi gán một dword hoặc blob 106/291.

**Bạn bè và thư.** Xác minh thêm các call site UI/wrapper của luồng đã định danh ở
[P307](f5-choco-chat-friend-guild-commands-re.md). `0xA8C257 → 0xA529A0` tạo
`CNMRequestNewFriendFunc` ID `0x4003`; `0xA8C33B → 0xA52D60` tạo
`CNMConfirmNewFriendFunc` ID `0x4004`. `0x4001` là fetch danh sách hai
collection qua `0xA52120/0xA521D0`; `0x4002` là info. Danh sách bang phía
Messenger dùng `0xA8D258 → 0xA57FD0`, ID `0x7003`, với reader thành viên
`0xA42C10`. Thư dùng `0x6001/0x6005` để lấy hộp, `0x6002` để gửi và
`0x6003` để xử lý: call site `0xA76F91/0xA76FEF/0xA770A8`, reader trả kết quả
`0xA56AF0` đọc scalar một byte và một dword. Envelope `0xA3B080/0xA3B1D0`
có hai dword header/length; chuỗi CNM dùng UTF-16LE qua `0xA3A440`. Không ghép
các ID này vào 467/474/478/633 hay CHOCO 730/763. Chưa có đường nối transport
với gói game cho trạng thái online, thông báo lời mời bạn, cập nhật đã đọc/xóa
thư hoặc lỗi server; chưa có contract room service cho các thông báo đó.

## C3 — Cổng Start một người và chuyển màn tại chỗ

### Cổng trước khi client gửi 104

`0xDE0310` kiểm trạng thái yêu cầu đang chờ, hai guard
`0x12201A0/0x12202A0(1)` và kết quả `0xDCAD80`. Trước switch, nếu context
82 và `0x13E3C20(4)` khác 0, `0xDE0415` thay kết quả bằng 0; chưa xác định
nguồn cờ này cho chế độ solo. Chỉ kết quả hiệu lực **0 hoặc 1** đến writer `0xDE0463`: **C→S 104** ghi blob context từ `0x1264220` qua
`0x14EC120`, rồi dword từ `0x137EDC0` tại `0xDE0547) và gửi qua
`0x13ADD60`. Giữa hai lần ghi còn có cổng chọn map `0xE00350/0xE006F0`;
nếu cổng từ chối, client hủy packet đã dựng. S→C 121 chỉ đến sau cổng này.

Trên nhánh thường, `0xDCAD80` duyệt 16 slot. Một slot được đếm nếu có profile
và không bị loại bởi phép thử `0xD2DB00(4)`, hoặc nếu `0x1243200(slot)`
báo bản ghi AI có mặt và game type khác 107. `0xDCAFA3` đếm đội qua
`(packed_low >> 5) & 31`, kể cả bucket 0. Hai phép đếm được so ở
`0xDCB0AD/0xDCB0BF`, trả lần lượt **4** hoặc **6** nếu thiếu. Vòng Ready
cuối tại `0xDCB643` bỏ qua slot local và áp các guard đã ghi trong
[P252](f2-f3-coop-room-start-gate-re.md); việc vượt ngưỡng không bỏ qua
bộ lọc map, sức chứa hoặc giới hạn đội theo game type.

**Nguồn AI trước Start.** `S→C 111 → 0xDC52E8 → 0xDC6AF0` đọc
`i16 ai_slot,u8 present,i16 related_slot,i16 ai_value`. Slot đầu phải thuộc
0..15, và khi present khác 0 thì related slot cũng phải thuộc 0..15.
Nhánh thêm gọi `0x1243030(ai_slot, ai_value, !is_local_slot(related_slot))`;
setter ghi cờ 1 tại `*(manager+0xB0) + 0x24*ai_slot + 0x0C`. Đó là
cùng cell mà `0x1243200` đọc. Present 0 gọi `0x12430C0` để xóa.
Trong trận, `CAIBattleComponent` cũng nhận 111 qua `0xF683F0 → 0xF684E2 → 0xF6B010`,
dùng lại setter và clearer. Cờ trong 111 không tự tạo bucket đội khác: khi
đếm, client vẫn đọc packed team từ `0x1240A50`. Chưa khóa enum `ai_value`, writer cấu hình tương ứng,
hoặc toàn bộ profile của bot ở 121. Không chế profile người giả để thay 111.

`0xDCB0A6 → vtable+0x2FC → 0xDE1F20 → 0x138A940` nhận **ba đầu vào
riêng**: game type của map từ `0xE02A60`, room mode từ `0x1243C00`, và
selector luật phòng từ `0x123FA10`. Thứ tự là nhánh game type trước, nhánh
room mode sau, cuối cùng áp selector. Các tổ hợp dưới đây nói về cổng
thường, với một slot người local hợp lệ và không có bot:

| Họ | Ngưỡng và điều kiện để một người đi qua kiểm 4/6 |
|---|---|
| AIBattle | Mode **16 hoặc 32** khi không bị nhánh game type ưu tiên đổi ngưỡng: `0x138AB83` đặt **1 người, 1 đội**. AI không bắt buộc để qua 4/6 trong trường hợp đó. Nếu game type buộc 2/2, bản ghi 111 phải được đếm và có bucket đội khác mới vượt được cả hai ngưỡng. |
| Tutorial | Factory tạo `CTutorialComponent` ở mode **15**, nhưng entry 15 ở `0x138AC48` rơi thẳng vào mặc định **2/2**. Chỉ đi qua bằng một slot nếu game type hiệu lực đi vào nhánh 1/1, hoặc dùng một đường khởi chạy Tutorial khác với cổng phòng thường; chưa nối nút Tutorial tới gói vào trận. Không gán 1/1 chỉ theo tên component. |
| PopcadeA | Mode **19** có fallback **1/1** tại `0x138ABAB`. Nếu game type **107** (`0x6B`), `0x138A9C2` đặt 1/1 và `0xDCAF3F` bỏ việc đếm AI từ bảng riêng. Với type 107 còn có kiểm đội/sức chứa riêng `0xDCB2B6–0xDCB365`. P309 xác nhận map script PopcadeA; bộ bảng động đối chiếu không có dòng Popcade, nên binding của map cụ thể tới type 107/mode 19 là `candidate`. |
| Monster/PvE | Mode **14** và **22** có fallback **1/1** tại `0x138AB5B`; xác nhận từ factory tương ứng StageClear và MonSeason2. Ví dụ các game type PvE đã ghi 108/146/248/251/252/253 không rơi vào các override 2/1 hoặc 4/1 của helper. Cần đúng room mode **trước** 104, map hợp filter/capacity, thành viên local và một bucket đội; byte mode trong Start121 chỉ chọn logic sau Start, không đổi cổng trước Start. |

Các nhóm game type trả 1/1 trước fallback là 89..99, 107, 116, 118, 121,
124, 127, 129, 131, 132, 134, 136, 155 và 178. Type 96 đã nằm trong
89..99 và còn có nhánh kiểm riêng. Type 243/175/137 trả 2/1, 159 trả 4/1,
158 trả 4/4. `0x597BB0` bật trong PE này: selector **2** ép tối thiểu
một đội và **ít nhất hai người** tại `0x138ABE5–0x138AC22`; type **178**
nhảy qua đoạn ép này. Vì vậy không dùng selector 2 để dựng phòng solo
chỉ vì thấy nó giảm số đội. Selector 1 thêm điều kiện cân bằng ở cổng chính.

Có đường riêng khi `0x1220030()` trả 43..71, 80 hoặc 81: `0xDCADBF`
gọi `0xDCB890`. Đường này kiểm identity local, Ready của profile khách,
map/filter và, nếu `0xE02C50` tắt, điều kiện `2*profile_count <= map_capacity`
ở `0xDCBB1A`. Nó không có phép trả 4/6. Các giá trị này thuộc context
kênh, không phải mode AI/Tutorial.

### Đổi bản đồ khi vẫn ở trong trận

`0xE5D3A0` tra dải thấp với **`opcode-20`** qua byte table
`0xE5DE9C` và jump table `0xE5DDC4`. **196** là index 176, tới
`0xE5D741 → 0xE73760`. **600** ở dải cao, dùng **`opcode-548`**:
index 52 tại `0xE5E150` cho byte 19, tới `0xE5E0DC[19] =
0xE5D753 → 0xE73C40`. Hai reader có các đường đổi cảnh khác nhau.

| S→C | Thân và hành vi đổi cảnh |
|---|---|
| 196 | Prefix `u8 variant,u32 token,u16 next_map_code`. Variant 0 chỉ gọi `0xE75A50(next_map_code)` khi phase ở `stage+0x6C44` bằng 2; hàm đổi code/tên bản đồ, chạy reset và áp context map. Variant 1 đọc thêm đúng `u8[16]`, gọi `0xE75520` và có writer **C→S 146, thân u8(1)** ở `0xE759FA`. Variant 2 đọc tail `u16,u8,u32` và gọi `0xE74990`; variant 4 đọc `u16,u8,u8` và gọi `0xE76630`; cả hai có nhánh dựng lại map và gửi **C→S 147, thân u8(1)**. Variant 3 không có tail riêng hay gọi một trong các helper đổi map trên bảng này. |
| 600 | Outer là một blob qua virtual `+0x5C`. Inner tại `0xE73CBD`: `u8 selector,u32 room_mode,u32 token,u16 next_map_code,u32 aux,u8 row_count,u8 has_options`; nếu cờ khác 0, thêm `i8[4]`. Sau đó `row_count` record: `u8 slot,u8 visibility,u8 spawn,u16 position,u8 team,u8 option_a,u8 option_b,3*u32,u8 has_aux`; khi `has_aux != 0` đọc dữ liệu theo `0x1375760`. Reader áp slot và state lên context hiện tại. **Selector 2** đi `0xE743CC → 0xE75070`: cập nhật map code qua `0x123FBF0`, tra tên qua `0xEDC7D0`, reset map và khởi tạo lại qua `0xE75BE0 → 0xE5A980 / 0xE57C20`. Nhánh thành công dựng **C→S 147, thân u8(1)** ở `0xE751A0`. |

600 selector 2 là đường đổi map và roster có bằng chứng trực tiếp khi
`CGameStage` vẫn tồn tại. 196 có các đường đổi map ngắn hơn. Sau reset,
component và script có thể được khởi tạo lại; dùng reader spawn quái đã ghi ở
[P309](f3-pve-monster-table-and-stage-progression-re.md) để phân biệt quái từ
script với gói 203. Chưa có bằng chứng server gốc chọn 600 hay một variant 196
cho **màn 1 → màn 2** của từng họ Monster, hoặc chọn gửi thêm 198/203 theo
thứ tự nào. Đừng coi một trigger nội bộ `classAllDie` là opcode, hoặc coi
`event_stage` của 121 là số màn chung.

175 (index 155) tới `0xE5D67F → 0xE5F610` để đọc kết quả; 180
(index 160) tới `0xE5D610` để rời trận. Ở context quảng trường, 180 gọi
`0xE72490` trực tiếp; ở context thường gọi virtual `+0x2D8 → 0xE64950`
với packet, là đường xử lý riêng. Đây là phân biệt dispatch cho [vòng PvE
đã đo](r42-b3-pve-boss-victory-175-wine.md); không dùng 180 để giả lập
đổi map tại chỗ. Điểm kiểm tiếp theo là ghép một lần chuyển thật trong stub
cục bộ với trace reader 196/600, ACK 146/147 và init script trước clock
màn kế. Mainline thắng/thua cuối trận vẫn theo evidence riêng của 175/180.

## C2 — Tiện ích phòng chờ và Free FFA

| Hành vi | Cạnh phía client và giới hạn |
|---|---|
| Mở/đóng ô | `0xDE44CD–0xDE4518` đảo bit 0 của packed state rồi gọi `0xDDF100`. Writer **C→S 101** tại `0xDDF206` ghi `u8 slot,u8 enabled`; sau gửi đặt pending 2. **S→C 115 → 0xDC5336 → vtable+0x2E4 → 0xDC6FC0** đọc cùng hai byte, chỉ ghi bit 0 và cập nhật viewer. Một số loại map chặn thao tác ở slot 4..15 trong writer. C→S 94 ở `0x1167BCD` là writer khác: `u8,u32 tick,u8`, không dùng schema đóng/mở ô VN. |
| Đuổi người | `0xDCBB80` hiển thị `SureToBan`. Sau xác nhận, **C→S 102** tại `0xDCBDF0` ghi `u32 target_player_id,u8 local_requester_slot` qua `0x1240370/0x1240D70`. **S→C 107 → 0xD5F675 → 0xDC62D0 → 0xD603A0** đọc `u8 slot,u32 id,u8 flag`; xóa đúng slot và có nhánh báo `BannedByLeader`/ `BannedBySuper`. 107 cũng phục vụ người tự rời phòng; xem [CP034–035](room-membership.md#room-leave). Hành vi thực thi quyền thuộc server. |
| Bỏ phiếu đuổi | **S→C 118 → 0xDC75C0** đọc dword đầu rồi tra slot và mở hộp thoại. **C→S 103** tại `0xDC77C2` ghi `u32 question_key,u8 decision`; `0xDC77D5/0xDC77E5` là hai lượt ghi. Cũng có writer tại `0xD57982` và `0x6E7392`. Chưa xác minh số phiếu, timeout và reader kết quả đủ các biến thể. S→C 103 là reader đổi stage, codec tách theo chiều. |
| Chuyển chủ | Đường server đã được đối chứng: gửi **S→C 110** với packed state của từng slot, và giữ bit chủ mới nhất quán với roster. `0xDC6700 → 0x1240A20` nhận `i8 slot,raw[4] packed,u8 tail`; client tra chủ qua `0x1240CF0`. [Runtime CP034–035/CP107](room-membership.md#room-leave) xác nhận thăng chủ khi host tự rời; chưa nối được UI nhường chủ tự nguyện với writer riêng. Không gửi 107 để nhường quyền nếu host vẫn ở lại. |
| Đổi tên | **C→S 105** tại `0xDD5D59` sau guard `RoomLeaderOnly` và `InvalidRoomName`: một `str title`. **S→C 122 → 0xDC93D0** đọc một chuỗi qua virtual `+0x50` rồi cập nhật tên qua `0x12409E0`. |
| Tùy chọn và mật khẩu | **C→S 90** có hai form: `0xDD6994` ghi `str title,str password,u8 selector,u8 room_mode`; `0xDD6AF4` ghi chỉ hai chuỗi. Caller `0xDDAA83–0xDDAAF7` lấy thông tin phòng hiện tại, giữ giá trị mode/selector và gửi theo context kênh. **S→C 97 → 0xDD6B60** chọn reader hai chuỗi (`0xDD6C10`) hoặc hai chuỗi rồi `u8 selector,u8 room_mode` (`0xDD6DE0`); nhánh này lưu chuỗi thứ hai qua `0x123FA70`, rồi gọi hai setter `0x123F9C0/0x1243BE0`. **S→C 260 → 0xDCAAB0** đọc một byte, 1 báo `PwdChangedSuccess`, còn lại báo lỗi. Chưa pin cặp gửi/ACK riêng của thao tác chỉ đổi mật khẩu, hoặc giá trị nút `노템전` trong hai byte selector. Cạnh `HC_PrepareStage_NoItem` tại `0x6EEA8A` dựng chữ UI, không đủ làm bằng chứng wire. |
| Chọn map và Random Map | **C→S 96** tại `0xDDED96` ghi `u16 local_map_code,u32 dynamic_index`; `0xE01930` tra code từ record map tại `+0x68`, trả 0 nếu index ngoài bảng. **S→C 117 → 0xDC70D0** đọc `u16 result,u16 code,u32 index` khi result 0; result 1 đi nhánh báo lỗi và đọc một `u8`. Kiểm `0xFFFF` trong cổng đội/map chỉ chứng minh một mã record đặc biệt. Chưa thấy writer nút Random Map dùng mã đó, nên không đặt nó làm sentinel ngẫu nhiên trong Rust. |

### Vì sao Free 1v7 có thể qua cổng client

`0xDCB12C–0xDCB191` chỉ kiểm các bucket không rỗng có cùng số người khi
selector luật phòng bằng **1**. Free selector **0** bỏ kiểm cân bằng này.
Cổng thường vẫn cần số bucket đạt ngưỡng và số slot không vượt capacity;
những nhánh theo game type có thể hạn chế thêm. Ví dụ map Battle có capacity
8, tám slot không trùng vị trí và hai bucket hợp lệ có thể xếp **1–7**;
nếu dùng ba đến tám bucket khác nhau, phép đếm tại `0xDCB003` không áp
trần hai đội. `S→C 113 → 0xDC6C90` đọc năm byte, bắt đầu
`u8 slot,u8 team`; team được chép vào bit 5..9 sau mask 31. Vì vậy packet
team, selector Free/Manner và số slot là các đầu vào tách biệt.

[CP147/CP163](multiplayer-team.md) đã có đối chứng hẹp: selector 0 qua cổng
với 1–7; selector 1 trả 7 cho 1–7; roster chín người trên map sức chứa tám
trả 5. Start121 sau đó còn kiểm ID/vị trí trong `0xDD6190` và đọc row với
trường team riêng ([codec 121](f3-pve-start121-and-spawn-re.md)). Chưa có
bằng chứng một trận live có tám đội độc lập. Khi triển khai, xác nhận riêng
ba ca: 1–7 trong Free, tám bucket trong Free, và 1–7 bị chặn trong Manner;
ghi từng team từ 110/113, body 104, roster 121 và peer 153. Trường hợp
mới không nên thay đổi phép đếm team theo capacity của phòng.
