# P407 — F3 PvE `180` và follow-up Shop B1

## Nguồn và giới hạn

Phân tích chỉ đọc trên PE KR 00967 `kr-full.exe`, image base `0x400000`, SHA-256
`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`. Địa chỉ là VA.
Các địa chỉ, độ rộng đọc/ghi và nhánh dưới đây là `kr_static/confirmed`; ý nghĩa nghiệp vụ,
quyền server và việc chấp nhận request là `unknown` nếu không ghi khác. Lượt runtime r21
chỉ xác nhận các frame đã quan sát, không thay thế bằng chứng server gốc.

## F3 PvE: dispatcher, action và kết thúc màn

`CGameStage::OnPacket` tại `0xE5D3A0` đọc opcode qua vtable `+0`, rồi với opcode `<=306`
trừ `0x14`, kiểm tra `0..0xFE`, đọc byte tại `0xE5DE9C` và nhảy qua bảng địa chỉ
`0xE5DDC4`. Vì vậy chỉ số Hex-Rays không phải wire opcode.

Đối chiếu trực tiếp chỉ số bảng: `132 -> 112`, `153 -> 133`, `175 -> 155`, `180 -> 160`,
`196 -> 176`, `197 -> 177`, `198 -> 178`, `199 -> 179`, `203 -> 183`, `204 -> 184`,
`205 -> 185`. Các entry `183..185` rơi vào fallback `0xE5DCA9`, rồi `0x115CB10` nhận
`203/204/205`; `306` đi nhánh riêng tại `0xE5D966`, không dùng `0xE5DE9C`.

| Wire | Entry/handler | Thân đã xác minh | Kết luận |
|---:|---|---|---|
| `132` | `0xE5D691 -> 0xE610C0`; writer `0xF55560` cho kind 27 | Prefix `u32 session`, `u16 object_id`, `u16 kind=27`, tiếp `2*u16` tại `0xF56900` | Có request MonAction trên object `CGONpcBasicMon`; không có scalar damage. Việc đây là hit server phải kiểm runtime. |
| `180` C→S | writers `0x629940`, `0x6292A0`, `0x627DE0` | `u16 object_id`, `u16 kind`; kind `0` thêm `u8`, kind `3/4/5` thêm `2*u16`, kind `6` thêm selector `u8` (`14/15/16`) và `u8`, kind `8` không có tail, kind `9` có target, kind `10` có target và `2*u32` | Writer kết quả/action đã xác minh; mapping hit/kill/clear vẫn `unknown`. |
| `204` S→C | `0xE5DCA9 -> 0x115CB10 -> 0x115D2E0` | `u16 object_id`, `u8 slot` | Giao owner local/remote theo slot; không tự chứng minh boss chết. Gate tick object tại `0xB91F60` yêu cầu vtable `+24()!=0` và cờ `0x11656A0(object-184)==0`. |
| `203` S→C | `0xE5DCA9 -> 0x115CB10 -> 0x115CBF0` | `u8 stage`, `u16 object_id`, `u8 owner_slot`, `i16 class_selector`, `28` byte raw | Tạo object đồng bộ; template/boss/HP trong raw chưa định danh. |
| `205` S→C | `0xE5DCA9 -> 0x115CB10 -> 0x115D130` | `u16 object_id`, `2*u32` | Tháo object khỏi registry; lý do gameplay vẫn `unknown`. |
| `306` S→C | nhánh riêng `0xE5D966 -> 0xE684E0` | `u8 sub`, `2*u16`, `2*i16`; sub `12` đi đường tạo object qua `0x115CBF0` | Có đường tạo box/object; không gán là boss spawn nếu thiếu template và runtime. |

Các handler chuyển trạng thái nằm trong cùng bảng: `196 -> 0xE73760` đọc `u8 variant,u32,u16`
và tail theo variant; `197 -> 0xE751F0` đọc `u32,u8,2*u32,u8` và có danh sách `u8`; `198 ->
0xE74410` đọc `3*u32,u8`; `199 -> 0xE72EC0` đọc `u32,u8,u8` và các record
`(u16,u32,u8,u8)`. Đây là state/clock/script transition (`kr_static/confirmed`), chưa xác định
variant nào là wave clear hay boss clear.

Wire `175` đi `0xE5D67F -> 0xE5F610 -> 0xE3EB20 -> 0xE78AF0`, đọc result blob và cập nhật
màn kết quả. Wire `180` đi `0xE5D610 -> 0xE72490`: gọi `0xE84FF0`, đặt stage `20` nếu
`0x1220550()!=0`, ngược lại stage `11`, sau đó reset/đổi stage qua `0x12562F0` và hook
result. Nhánh phụ có thể chọn stage `17` khi guard `0x59C730/0x5A53F0` đúng. Đây là đường
rời/tiến màn đã xác minh; chưa có cạnh tĩnh chứng minh điều kiện thắng của riêng
`MonGolem`, `MonSeal` hoặc `MonSnowBear`.

Không tìm thấy writer C→S `86` trong các cạnh F3 đã đo. R21 cũng không có `C→S 86`; vì vậy
vai trò `86` trong kết thúc PvE là `unknown`. R21 `MonSeal01` chỉ chứng minh runtime
`S→C 203` (34B), `S→C 204` (3B), `C→S 132` từ host (14 frame), và relay `S→C 132/159/158/170/582`;
không có clear/boss result `175/180/205/306` trong cửa sổ đó.

### Bước kiểm r23 cho PvE

Giữ hai client, capture raw hai chiều và timestamp theo cùng object ID. Đặt breakpoint logic tại
`0x115CBF0`, `0x115D2E0`, `0x115D130`, `0xB91F60`, `0xF55560`, các writer `180`,
`0xE73760/0xE751F0/0xE74410/0xE72EC0`, `0xE78AF0` và `0xE72490`. Đo riêng quái thường,
boss xuất hiện, đổi pha, chết, clear, chuyển màn, thắng và thua; chỉ gán clear khi frame,
template, getter HP và thay đổi stage cùng khớp. Rust chỉ nên relay `132/180` sau khi đã pin
object/owner/kind/tail; không tự tạo damage hoặc victory từ encoder.

## B1 Shop follow-up

Dispatcher lobby `0xD68C90` trừ `2`, dùng bảng `0xD6BCFC` và jump table `0xD6B974`.
Dispatcher `CShopStageNew` `0x1072B10` trừ `0x4C` cho dải Shop; opcode không có case riêng
rơi `0x1072F29`, gọi vtable `+0x14` rồi quay về `0xD68C90`.

| C→S | Writer và thân | S→C handler/ACK tĩnh |
|---:|---|---|
| `544` | `0x13D41E0` (callers `0x13D1180`, `0x13D8996`): encoded string qua `0x14EC5E0`, rồi `u8(1)` qua `0x14EBC50`, gửi `0x1164D50`; runtime r21 là 10B | Lobby case `0xD69113 -> 0xD6D160` đọc `u8` qua packet `+0x3C`, rồi `u32` qua `+0x44`, chuyển vtable `+0xD8`. Không có ACK Shop riêng; reply/ý nghĩa `unknown`. |
| `744` | `0xD665F0`, ctor site `0xD668A8`, opcode `0x2E8`, ghi một `u32` từ `0x1241550` qua `0x14EBD90`, gửi `0xD668C9`; r21 là 4B | Lobby `0xD6AB75 -> 0xD787F0`, đọc tối thiểu `u32` qua reader `+0x44`; không có case `CShopStageNew`. |
| `745` | `0xD8AB90`, ctor `0xD8ABBE`, opcode `0x2E9`, không có writer sau ctor, thân rỗng; r21 là 0B | Lobby `0xD6AB87 -> 0xD78990`; có reader/guard nhưng độ rộng body không pin được. Không có case Shop. |
| `505` | Các writer `0x5473E0`, `0x5D15F0`, `0x7B9960`, `0x8EAAC0`, `0xBB6A50`, `0xBEC400`, `0xCFD780`, `0x1076A30`, `0x11A40E0`; opcode `0x1F9`, thân một `u8` qua `0x14EBC50`; r21 là 1B | Lobby table rơi `0xD6B64C` (fallback), không có reader chuyên biệt và không có ACK Shop tĩnh. |

Chuỗi mở Shop tại `0xD6E890` gọi `0x119C8F0` (`521`, rỗng), `0x119CC90` (`746`, rỗng),
`0x119C9B0` (`501`, rỗng), `0x119CAA0` (`523`, rỗng), và `0x119CB90` (`581`, có guard).
R21 xác nhận `521 -> S→C 64 (22B)`, `746 -> S→C 746 (4B)`, `523 -> S→C 231 (12B)`;
`501` bị bỏ qua do checksum. Đây là runtime của probe, không phải contract server.

### Mua `535`, reply `229`, equip `519`

Writer `C→S 535` tại `0x107105E -> 0x10723F0` chỉ chạy khi `0x1043D20(0xCA7200())!=0`.
Thân: `u32 stage+0xDD60`, `u32 recordCount`, rồi mỗi record `8*u32,2*u8,2 encoded-string`.
Reader `S→C 229` tại `0x1072C96 -> 0x1073160 -> 0x11A5450` bắt đầu bằng `u8 result`.
Các nhánh đã thấy: `0/2/37/47/48` có guard đọc `u8,u32` và blob bắt đầu qua `+0x80`; `4`
đọc `u32` và chuỗi, có thể gửi lại `524`; `6/9/15/24` đọc `u32`; `60` đọc bool.
Các mã chỉ dẫn UI lỗi đã pin gồm `1,3,5,29,45,46,50,70`; nhãn giao dịch thành công/thất bại
vẫn `unknown`. `S→C 135` là đường ví riêng `u8 localIndex + u32 remainLucci` tại
`0xD690CB -> 0xD6CED0`, không phải delta item.

Writer equip/clear `C→S 519` tại `0x108F390/0x11CF540` ghi `u8 index,u8 slot,u32 token,encoded-string`;
nhánh guard có thêm `2*u8`, và dọn ô dùng token `0`. ACK, persistence và đồng bộ peer vẫn
`unknown`; không dùng `566` hoặc `235` làm ACK khi chưa có frame ghép.

### Bước kiểm r23 cho Shop và Rust

Capture lần đủ/thiếu Lucci với một item thật, ghi cặp `535 -> 229 -> 135` và inventory `219/224/225`;
đo từng result byte, cursor, mã UI, ví trước/sau và persistence. Với `544/744/745/505`, giữ
body đúng độ rộng nêu trên và kiểm xem có reply cùng stream hay chỉ side effect. Với `519`, equip
rồi clear cùng slot, đối chiếu `235/291/106/428`. Rust chỉ triển khai codec đã `confirmed`, giữ
mọi subtype/ACK/authority chưa có capture ở trạng thái `unknown`.
