# F4 B1: MyPage inventory, equip `519` và chiếu phòng/pet `428` (Wave AA, p304)

Nguồn là KR 00967, IDA database có SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`; địa chỉ dưới đây là VA tại image base `0x400000`. Các layout và cạnh gọi là `kr_static/confirmed`. Chấp nhận server, thứ tự frame thật, ý nghĩa nghiệp vụ và đồng bộ peer vẫn `unknown` cho đến `wine-f4-b1`.

## Cổng vào MyPage và các reader

`sub_D73C50` (các call site quanh `0xD73E52`, `0xD7406B`, `0xD740FD`, `0xD7418A`) là writer chung:

- **C→S `201`** chỉ chạy ở nhánh profile đã sẵn sàng, khi đường chọn không tiếp tục ngay. Writer ghi chuỗi tên user local index 0 (encoded string) rồi `u8 1`.
- **C→S `702`** chạy ở stage `11/12/14` khi container pending có index nhỏ hơn số local user. Nó dọn container, chọn index nếu đối số là `-1`, rồi ghi `u8 1`.
- **C→S `548`** là packet rỗng sau khi chọn index; không có field tĩnh khác.
- **C→S `69`** ghi encoded string tên user tại index đã chọn, `u8 1`, rồi `u8 index`. Index cũng được lưu qua `0x1242560`; các helper profile tùy cờ có thể chạy trước writer.

Dispatcher MyPage tại `0xD68C90` nối **S→C `69`** tới `0xD2F670`: đọc `u16`, `u8 groupCount`, rồi mỗi group có tối đa 11 blob record; mỗi record được reset qua virtual `+4` và nạp qua virtual `+8`. Đây là kho hồ sơ nhóm, chưa phải ACK mở panel.

| S→C | Cạnh tĩnh và cấu trúc nạp |
|---|---|
| `219` | `0xD68C90 → 0xD76860 → 0x11CEA10`: `u8 groups`; mỗi group `u8 index, u32 count`, rồi `count` record. `0x11CE930` đọc `u32, u16, u32, encoded string, raw8, u32, u8`; `raw8` là hai cụm LE 4 byte qua reader raw. Không reset nhóm trước khi nạp. |
| `224` | `0xD6D370 → 0x11CE4C0`: cùng record và prefix, nhưng reset `manager+123852+20*index` và `manager+36+61320*index`; đếm record có raw sentinel để cập nhật phụ. |
| `225` | `0xD6D410 → 0x11CE6A0`: `u8 groups`, mỗi group đúng 8 cặp `u32 token, encoded string`. Mỗi ô `manager+0x1DF3C+0x180*group+0x30*i` bị xóa trước; token khác 0 chỉ được giữ khi catalog `0x11E0E40` trúng. Sau reader gọi `0x11CE080`, có thể phát writer `519` để dọn tham chiếu lệch. Đây là 8 ô mỗi group, không phải 9 ô roster. |
| `313` | `0xD779C0`: `u8,u32,u32`; catalog hit mới đọc thêm `u32,u16,u8`, insert qua `0x117E750`. Dword sau lookup bằng 0 được đổi thành `100000` rồi nhân 24. |
| `314` | `0xD77BD0`: `u8,3*u32`; tra record và xử lý dword cuối với các nhánh 0/`100000`. |
| `315` | `0xD77D60`: `2*u8,3*u32,u64`; catalog hit gọi `0x11AECE0` với context nội bộ `27`. |
| `316` | `0xD77EF0`: `u8,2*u32`, thêm `u64` khi guard/catalog cho phép; có nhánh trừ cell `+0x60` và gỡ record khi cạn. |
| `317` | `0xD84410`: `2*u8,2*u32`; nếu byte đầu khác 0 đọc thêm `8*u16,u32`, rồi cập nhật period và thông báo. |

**S→C `235`** đi `0xD6D810 → 0x11CE0E0`. Handler đọc `u8 groups`; mỗi group đọc `u8 recordCount`. Mỗi record bắt đầu `u8 hasExtended`; nếu khác 0 đọc `u32` và 2 encoded string, sau đó luôn đọc `u32,u8,u32,u32,u32,u8,u8,u16` và 2 encoded string. Hai block tùy guard lần lượt dùng `0x11DC4A0` và `0x11DC4E0`; cuối packet đọc `u8 tail`. Sau reader, ở stage `11/12`, `tail != 0` và `0x850D20()==0` gọi `0xD73C50(1, slot, 0)`; nhánh kia refresh qua virtual stage. Đây là consumer được chứng minh của `235`, chưa phải xác nhận ACK equip.

**S→C `291`** nối `0xD73BB0 → 0xD2FEB0 → 0xAE6330`. Với mỗi local user, `u8 active != 0` mới đọc blob; record stride `0x220` tại `store+0x6404+0x220*i` được reset qua virtual `+4` và nạp qua `+8`. Inner blob: `str32,u8,u8,u32,u8,u32,u16,4*u32,u8,u32,str32,5*u16,6*u32,u8`; guard `0x7036F0` đọc thêm `5*u32`, `0x7A0130` thêm `4*u32`, `0x48D8D0` thêm `str32`, rồi luôn một `u8`. Sau blob có `u32` (EXP) và `u8`, thêm `3*u8` khi `0x6CF9C0` bật. Reader này không có vector accessory hoặc blob pet.

## Equip/unequip `519`

`0x108F390` là đường UI đã xác định. Sau các guard, nó gọi `0x11CF540` để cập nhật selector/catalog phụ, rồi gửi **C→S `519`** theo thứ tự:

`u8 index, u8 slot, u32 token, encoded string name`.

Khi guard `0x8750F0` đúng, writer thêm `u8 catalogValue` và `u8 derivedValue`. Sau khi gửi, UI gọi virtual `+0xA8` với đối số `3`. Đường dọn tham chiếu `0x11CF9C0` lặp 8 ô; nếu token hiện tại không còn khớp, gửi `519` với `u8 group, u8 slot, u32 0, encoded string`, kèm hai byte guard-derived. Các token, enum ô, server acceptance, ACK/persistence và nút nào của UI chọn từng loại item vẫn chưa được chứng minh.

## `106`, accessory, pet và chiếu hình

`CPrepareStage::OnPacket` `0xDC51F0` chuyển opcode `106` qua `0xD5F5A0` và virtual `+0x2B4` tới `0xD62750`. `0xD62750` gọi `0xAE4000` để đọc `CSetPlayerPacket` rồi đọc accessory ở subobject `+0x5C` qua `0xAE3950`; sau đó `0xD628E0 → 0xD62950` áp dữ liệu vào viewer.

`CSetPlayerPacket::read` (`0xAE3360`) đọc `u8 slot,u32 id,3*u8,u32,raw4 packed,blob profile,3*u8,2 encoded string,blob`. `packed` dùng character bits `16..28` và team bits `5..9`; byte payload 5 bằng 0 làm dword kế tiếp thành `-1`, byte thứ hai sau profile blob lớn hơn 1 bị chuẩn hóa về 0. Profile đi `0xD2D310` vào record 488 byte. Guard `0x646A70` đọc `u8 present` rồi blob pet qua `0x1405920`; present 0 gọi `0x12455E0` để xóa. Các guard khác đọc lần lượt `u8`, `2*u32`, `u32`, `2*u32`.

`0xAE3950` đọc theo thứ tự: `u16` bỏ qua; `u8 A` và `A*(u8,u16)`; `u8 B` và `B*(3*u32)`; `u8 key,u8 aux` (key miss `0x801790` bị đổi thành `0xFF`); vector bom đúng một bộ ba hoặc `u32 count` rồi `count*(3*u32)` tùy `0x721CB0`; `u8 C` và `C*(3*u32)`; cuối cùng các field tùy `0x844650` (`2*u32`) và `0x826E60` (`bool,u32,u16,string`).

`0xD61E70` xóa 9 ô A tại `slotRecord+0x9C+12*i` rồi áp cặp index/value; xóa hai vùng B tại `+0x174+12*i` và `+0x108+12*i`, chỉ áp biến thể `-2..7`, index `0..8`, value không âm. Avatar đi `0xD62950 → 0x1211200 → 0xB34ED0 → 0xB35200` (lookup `AvatarDeco/%s`). Bom lưu tại `slotRecord+0x2D8`; dword 0/1 lần lượt lookup `BombDeco`/`BombExplosion`. Key/aux lưu tại `+0x2B8/+0x2C4`; ID deco có cạnh profile riêng `0xD2DAA0 → 0x1276D80` (`IDDeco/`). Đây là projection tĩnh, chưa gán tên nghiệp vụ từng ô.

Pet reader `0x1405920` đọc `str32,u8,2*u32,str32,u8,4*u32,2*SYSTEMTIME(16),u32`, thêm `u32` nếu `0xB647F0`; các scalar chính ở `+0x18/+0x1C/+0x20`, `+0x3C..+0x4C`, `+0x54/+0x64`, `+0x74`. Store `0x1245590/0x12455E0` giữ vector tại `roomManager+0x378`, stride 8, có kiểm bounds. Refresh phòng `0xD62460 → 0xD62670` lấy key `+0x18`, variant `+0x3C (<4)`, kiểm `+0x74<=0`, rồi gọi `0xCCAF20`; thiếu record gọi `0xCCAED0`.

**S→C `428`** trong `0xD5F5A0` gọi `0xD60B50` dưới guard `0x646A70`: đọc `u16 roomSlot,u8 present`, present khác 0 thì đọc blob pet và thay store, 0 thì xóa. Sau đó dispatch virtual `+0x2C8`; implementation phòng `0xDE1F60 → 0xD62FA0` làm refresh pet, còn implementation game `0xD60CB0` là rỗng. Vì vậy static RE chứng minh cập nhật store và cạnh refresh phòng, nhưng chưa chứng minh pet đang hiển thị trong trận thay đổi.

## `566` type-35 và giới hạn runtime

Trong `0x11AECE0`, khi catalog record có type `35`, các bit tại catalog `+0x38` lần lượt gọi `0x13E4790(index,1)`, `0x13E2380(index,0)`, `0x13E2440(index,0)` cho bit `1/0x200/0x400`, rồi gửi **C→S `566` chỉ với `u8 index`**. Đây là notification theo catalog; không có cạnh tĩnh trực tiếp từ `566` sang reader `106`, `291` hoặc `428`. Game-stage opcode `106` fallback về base reader `0xAE3360`; reader `110` riêng (`0xE5E2C0`) chỉ đọc `u8 slot,raw4 packed`.

Các điểm còn `unknown`: server có chấp nhận `519/566` và trả `235` thế nào; mapping token/slot; thứ tự refresh `235→291/106/428`; đồng bộ peer; ý nghĩa các subtype `313..317`; và liệu `428` có thay ảnh pet trong trận hay chỉ thay store. Cần `wine-f4-b1` với hai client cô lập, capture hai chiều, slot thưa, equip/clear, đổi pet, relogin và đối chứng catalog miss; không dùng echo server thử làm oracle.
