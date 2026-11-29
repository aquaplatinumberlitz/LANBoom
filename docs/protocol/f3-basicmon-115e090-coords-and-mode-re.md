# F3/B3 — `0x115E090`, registry, mode và selector (KR 00967)

## Phạm vi và nguồn

Đây là RE tĩnh chỉ đọc trên KR 00967 unpacked, image base `0x400000`, SHA-256
`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`. Các VA dưới đây là
VA trong image này. Không dùng executable packed. Kết luận có trạng thái riêng; runtime r9
chỉ là fixture đã nêu trong yêu cầu và không thay thế bằng chứng tĩnh.

## 1. Stage và tọa độ BasicMon

`0x115CBF0` gọi `0x60A400→0xE703E0→0xE150F0`; `0xE150F0` trả dword tại
`[stage_context+0x1DF110]`. Tại `0x115CC25` packet `stage` được so sánh trực tiếp với dword
này và chỉ bằng nhau mới đi tiếp. Vì vậy `stage=0` là hợp lệ về mặt reader khi state động đang
là 0; không có hằng số nào loại stage 0. Việc một match single-world thực sự giữ state 0 là
`kr_runtime/unknown` nếu chưa có capture tương ứng.

Trong `0x115E090`, `raw+0` và `raw+2` được đọc sign-extend như `i16`, mỗi giá trị bị so với
`-1` (`0x115E100–0x115E112`), rồi chép nguyên vào hai ô tạm tại `[ebp-0x10c]` và
`[ebp-0x108]` (`0x115E114–0x115E127`). Sau đó factory gọi vtable offset `+0x104` của object (`0x115E132–0x115E158`); với vptr
`0x17712D4`, entry này là `0xF29CC0`, một initializer sao chép các field definition vào
object (`this+0xb8`, `+0x438`, `+0x444`, ...), không nhận hai local tọa độ. Đường BasicMon
này không nhân 40, không cộng offset và không gọi position writer; vì vậy hai giá trị chỉ được
đọc và giữ ở local rồi không được áp dụng, nên không thể gán tile hay pixel cho BasicMon từ
đường này. Một đường parser khác tại
`0x115DFBD–0x115DFD6` có phép `*0x28` và `+0x27`, nhưng đó là nhánh khác (`0x115DF50`),
không chứng minh đơn vị của BasicMon.

`raw+0x14` là dword khóa definition. `0x73C650` duyệt registry và so khóa với bản ghi
`+0x3c`; không thấy bản ghi thì `0x115E090` thoát trước init. `raw+4..+0x13` và `raw+0x18..+0x1b` không được đọc trong đường này. Nhánh
`0x115DF50` của class khác có `i16*0x28` và `+0x27`, cho thấy quy ước tile-to-pixel 40 px
ở nhánh đó; không được dùng làm bằng chứng rằng BasicMon áp dụng raw x/y.

## 2. Registry và `room_mode`

`0x73C650(this, key, out)` thực tế dùng container toàn cục tại `0x19DA51C`: lấy size, duyệt
phần tử và khi `entry[+0x3c]==key` sao chép entry qua `0x752BA0`. Vì vậy “this” ở call site
không phải manager riêng giữ bảng; registry được sở hữu bởi singleton/container toàn cục này.

Loader map là `0xEA1EE0→0xEBA2D0→0x1013C00→0xF17BD0→0x73C4D0`. `0x73C4D0` dọn
trạng thái rồi gọi `0x73C790`; `0x73C790` duyệt XML/template, gọi `0x1165A10` theo type
selector, tạo object và đăng ký definition/owner. Đây là object/vtable path trực tiếp làm
registry có dữ liệu; `0x73C650` chỉ lookup/copy.

`0xEEF020` là factory `switch(mode)`. Bảng jump tĩnh cho thấy mode 14 rơi `0xEEF968`
(`CStageClearComponent`), mode 22 rơi `0xEEF9C6` (`CMonSeason2Component`), và mode 19
rơi case Popcade (`0xEEFCBF`-family trong cùng switch). `table_game_type=107` không phải
mode 14/19/22 và không tự chọn component. Với `room_mode=0`, factory không đi các case
component script này; vì vậy không có bằng chứng registry được nạp hoặc script tick được giữ
sống. Đây giải thích fixture `room_mode=0, table_game_type=107` không spawn dù packet 203/204
đã tới. Mapping “107 phải tương ứng component nào” vẫn `unknown`.

## 3. Selector và XML `type`

`0x1165A10` trừ selector đi 1, yêu cầu chỉ số `0..0x58`, rồi nhảy bảng `0x1167504`;
selector 0 underflow/fallback tại `0x11674A8` trả 0. Các case đã xác nhận:

| selector | case/constructor | XML type tương ứng |
|---:|---|---|
| 4 | `0x1165B4F` → `0xF295F0`, object size `0x588`, vptr `0x17712D4` | `CGONpcBasicMon` |
| 24 | `0x1166281` | `bossgolem` |
| 26 | `0x11652D` → `0xF389A0` | `minigolem` |
| 33 | `0x1166800` → `0xF40D30` | `zzolman` |

`0x73C790` lấy selector từ field type của parsed template (`[entry]`), gọi factory, rồi gọi
object vtable `+0x104`; XML `class` vẫn là khóa definition được `0x73C650` tra. Vì vậy
`class_selector=4` tạo BasicMon nhưng không biến definition `class=201` thành zzolman.
Đối với `Zzolman01`/`PopcadeB01`, selector 4 chỉ đúng nếu template type thực sự là
`basicmon`; zzolman cần selector 33 (hoặc template/object type phù hợp), không có static proof
rằng selector 4 sẽ render zzolman. Việc map registry chứa khóa 201 vẫn cần runtime/capture.

## 4. `MonGolem01`, tick và 132/180

Static path của `MonGolem01` là component mode 14 → loader `0x73C4D0` → `0x73C790` →
type selector 26 (`minigolem`) → vtable init. Sau S→C 203, `0x115E090` khởi tạo object;
S→C 204 đi qua `0x115D2E0` để bind owner/slot. Tick tại `0xB91F60` chỉ gọi action path
(`0x1017890`) khi object vtable `+0x18` khác 0 và `0x11656A0(object-0xB8)==0`
(local). `0x1017890` chuyển tiếp vào action/list writer; static không chứng minh thời điểm
writer phát C→S 132 (`MonActionStep`) hay C→S 180.

Do đó r10 nên giữ `room_mode=14`, dùng map/template `MonGolem01`, selector 26 cho
`minigolem`, stage bằng state hiện hành, class key đúng registry và 204 với slot local. Không
có cơ sở đổi tọa độ sang pixel hoặc gửi giả 132/180. “Mode 14 + MonGolem01 đã đủ để phát
132/180” là `unknown` cho tới capture; phần đã `confirmed` chỉ là chuỗi factory/registry,
selector, guard local và điều kiện tick nêu trên.

## Trạng thái bằng chứng

Địa chỉ, độ rộng, branch, registry container, switch mode và selector là
`kr_static/confirmed`. Đơn vị tọa độ BasicMon, state 0 trong active single-world, ánh xạ
`table_game_type=107`, owner/slot thực tế và thời điểm/payload C→S 132/180 là
`kr_static/unknown` hoặc `kr_runtime/unknown`; cần capture KR tương ứng để nâng trạng thái.
