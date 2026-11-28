# F4 B1: chiếu mỹ phẩm và pet trong phòng và trong trận (Wave R, p257)

[Metadata và locator IDA](../evidence/content/f4-cosmetics-visual-projection-re.json). Nguồn: KR 00967, ảnh `kr-full.exe.i64` có SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Địa chỉ là VA tại base `0x400000`. Các layout, phép ghi và cạnh gọi dưới đây là `kr_static/confirmed` trong nhánh được nêu; chưa có capture Wine mới.

Nền đối chiếu: [#809](f4-shop-ingame-wire-re.md) giữ các route túi đồ; [ma trận F4](../content/f4-cosmetics-projection-spec.md) giữ slot nội bộ và các mục chưa nối token; [F4-b/c](f4-inventory-cosmetics.md) giữ kết quả reader và quy trình đo. [Room](room-membership.md#room-player), [Start](load-phase.md#start-reply) và [own291](lobby-profile.md#own-profile-291) là đối chứng KR cho nhánh đã chạy. `boomkr-re@88e11ed` không bổ sung binding cho phần này; `boom-re@9ac2075`, `docs/lobby.md:695`, chỉ gợi ý tên lớp và mẫu vector VN. Các width, guard, sentinel và opcode bên dưới lấy từ KR.

## Quy ước reader

Offset vtable tính theo **byte**. Tại `CReceivedPacketBase` (`0x17B0BF4`): `+0x38` là bool một byte (chuẩn hóa khác 0); `+0x3C/40/44/48` lần lượt đọc 1/2/4/8 byte. `+0x4C/50` đọc chuỗi outer (mode 2: độ dài byte `u16` rồi dữ liệu mã hóa); `+0x58(dst,n)` đọc đúng `n` byte theo độ dài do caller cấp; `+0x5C(dst)` đọc blob. Mode 2 của blob có `u32` độ dài outer rồi block mã hóa; biểu diễn blob đã giải mã có header, độ dài LE và selector nén. `str32` dưới đây là chuỗi **bên trong blob đã giải mã**, `u32` độ dài byte rồi dữ liệu. Các số nhiều byte là LE sau giải mã KR; `raw4` qua `+0x58` vì vậy không phải bốn byte trần trên TCP.

## Phòng: 106, 110 và cấu trúc accessory

**106.** `CPrepareStage::OnPacket` `0xDC51F0` dùng fallback `0xD5F5A0`; nhánh tại `0xD5F645` gọi vtable `0x1767A80+0x2B4` → `0xD62750` → `0xAE4000`. `CSetPlayerPacket::read(this,pkt)` (`0xAE3360`) đọc `u8 slot, u32 id, 3*u8, u32, raw4 packed, blob profile, 3*u8, str, str, blob`. Byte payload 5 bằng 0 thì dword tại payload 8–11 được lưu thành `-1`; byte thứ hai trong bộ ba ngay sau blob profile lớn hơn 1 bị thay bằng 0. `packed` tại payload 12–15: nhân vật ở bit 16..28, nhóm/đội ở bit 5..9. Profile trong blob đi qua `0xD2D310(profile,id,blob)` vào record 488 byte. Chuỗi thứ hai và blob thứ hai luôn được đọc; lần lượt có consumer thêm nếu `0x12206B0` và `0x1220830` bật. Sau đó các guard đọc theo thứ tự:

| Guard | Reader thêm sau blob thứ hai |
|---|---|
| `0x646A70` | `u8 present`; khác 0 đọc blob pet qua `0x1405920` và đặt theo slot; 0 gọi `0x12455E0` để xóa. |
| `0x905730` | `u8` vào packet `+0x50`. |
| `0x7036F0`, `0x7A0130`, `0xAE4EA0` | Lần lượt `2*u32` vào profile `+0x1C0/+0x1C4`, `u32` vào `+0x1D4`, và `2*u32` vào packet `+0x54/+0x58`. |

`0xAE4000` gọi tiếp `CSlotAccessoryPacket::read(this,pkt,slot)` (`0xAE3950`) với subobject tại packet `+0x5C`. Offset trong bảng sau tính từ **subobject**. Ba cột trong mỗi bộ ba được đọc lần lượt; mỗi vector lưu một cột.

| Thứ tự wire | Cấu trúc đích / điều kiện |
|---|---|
| `u16` bỏ qua, rồi `u8 A` và `A × (u8 index,u16 value)` | Count `+0x08`; vector `+0x0C/+0x18`. |
| `u8 B` và `B × (u32,u32,u32)` | Count `+0x24`; vector `+0x28/+0x34/+0x40`. |
| `u8 key,u8 aux` | `+0x80/+0x84`. Key `0xFF` giữ nguyên; key khác không qua lookup `0x801790` bị đổi thành `0xFF`. |
| Bộ ba `u32,u32,u32` cho bom | Vector record 12 byte tại `+0x8C`, xóa trước khi đọc. Nếu `0x721CB0` bật, đọc `u32 count` rồi `count` bộ ba (count 0 là vector rỗng); nếu tắt, đọc đúng một bộ ba, không có count. |
| `u8 C` và `C × (u32,u32,u32)` | Count `+0x58`; vector `+0x5C/+0x68/+0x74`. Slot chủ thể trong packet `+0x88` là đối số caller, không phải byte đọc ở đây. |
| Nếu `0x844650`: `2*u32`. Nếu `0x826E60`: `bool,u32,u16,str`. | Dword `+0x98/+0x9C`; bool/dword/word/chuỗi `+0xA4/+0xA8/+0xAC/+0xB0`. `+0xA0` được đặt 0 nội bộ. |

`0xD62750` gọi `0xDC5890`, `0xD628E0 → 0xD62950` và `0xD628C0`. Roster nhận cùng layout cho local và remote; `0x123FF70` ghi ID ở `slotRecord+0x0C`, rồi `0x13B1540` so với danh sách identity local. `slotRecord = *(roomManager+0xA8) + 0x318*roomSlot`. Đường local riêng trong `0xDC5890` dùng index tài khoản local để tra `0x11CF450(index,7)` rồi catalog trước `0xDD3260/0xD46610`; chưa gán tên cho ô 7.

- **Trang trí nhân vật.** `0xD61E70` xóa A tại `slotRecord+0x9C+12*i` bằng 0 cho `i=0..8`, rồi áp từng cặp qua `0x1241990` (index ≤ 8). B xóa hai cell `+0x174+12*i` và `+0x108+12*i` bằng `-1`; chỉ áp khi đối số biến thể ≥ −2 và < 8, index ≤ 8, giá trị ≥ 0. `0xCCA140 → 0xB69940` chọn bộ dựng theo index; riêng index 8 có nhánh đối tượng phụ. Khi sinh actor, `0xE18D20` dùng getter ảo `+4/+8` cho chín index rồi gọi `0xB4FD90 → 0xB69940`; bỏ index 0 cho hai mã nhân vật 4017/3002. Tên từng ô và mapping đến `CharDeco/%s` vẫn cần nối.
- **Avatar.** Vector C đi qua `0xD62950 → 0x1211200 → 0xB34ED0 → 0xB35200 → 0xB34230` đến lookup `AvatarDeco/%s`. `0xB35200` cần đối số cuối > 0 và lookup hợp lệ. Viewer phòng có stride `0x1108` từ `*(stage+0x61F4)`; bộ dự trữ avatar của `0x1211280` có stride `0x498`, gọi virtual `+0x90` sau lookup theo slot. Đây là bằng chứng đường dựng asset tĩnh, chưa chốt enum từng cột hay cách renderer trận chọn bộ avatar này.
- **Bom và ID.** Bộ ba bom vào `slotRecord+0x2D8` qua `0x1242070`; `0xD61E70` dùng dword 0 dương để nạp `BombDeco/` qua `0xB36A90`, dword 1 dương để nạp `BombExplosion/` qua `0xB36EE0`. Vai trò dword 2 chưa chốt. Trong trận `0xE18E80` lấy vector qua virtual `+0x74` và chuyển cho đối tượng tại `actor+0x498`; chưa có ảnh quả bom do peer đặt. ID có đường theo profile riêng: `0xDC5890` ở nhánh RPG gọi `0xD2DAA0` (profile `+0xCC`, dword thứ hai trong cụm 4 dword sau trường level) → `0x1276D80` nạp `IDDeco/`. Các nhánh còn lại gọi `0xCCAD10/40/B0/E0` với các trường hồ sơ qua `0xD2D7D0/0xD2DC00/0xD2DB60/0xD2DB80/0xD2DBC0`; chưa chốt vai trò đầy đủ của từng key và bề mặt trong trận.
- **Key phụ và hiệu ứng.** `0xD61E70` ghi key vào cell `slotRecord+0x2B8`, aux vào `+0x2C4`; `0xE18DE0` ở trận chuyển qua `0xB4FEB0/0xB50030` vào `actor+0x24D0/+0x24D4`. Mã 4017/3002 ép key 15; với key 255, nếu `0x7AEB00(character)` tắt thì ép 0. `0xB4FEB0` tra bảng asset và có vòng nạp 12 entry. Đây là một selector đồ họa; chưa có bằng chứng gọi nó là balloon, halo hay wing. `Game/ChatBalloon`, `Game/CatchTailAirBalloon`, `Item/EatAngelWingEffect` và `Etc/WingTooltip_*` là neo asset/UI riêng, chưa nối tới slot equip. Không gán chúng cho nhánh `574/577` chỉ từ tooltip.

**110.** Phòng: `0xDC52D6 → 0xDC6700` đọc `i8 slot, raw4 packed, u8 state`. `0x1240980` nhận byte cuối; 0 là giá trị đối chứng đã đo, không phải sentinel mỹ phẩm. Sau kiểm slot, handler cập nhật viewer qua `0xCC9E30/0xCC9E70`; đổi character/team có thể làm mới hình từ state sẵn có qua `0xD62B00`. Trong trận: `0xE5D498 → 0xE5E2C0` đọc `u8 slot, raw4 packed`, đặt qua `0x1240A20`; không đọc byte thứ sáu của nhánh phòng. Cả hai reader không có trường item hoặc pet mới.

## Hồ sơ bản thân và túi đồ

**291.** `0xD68ED8 → 0xD73BB0 → 0xD2FEB0` duyệt số local user từ `0x13B07C0`. Mỗi `u8 active` khác 0 đọc blob, reset record `store+0x6404+0x220*i` qua virtual `+4`, rồi `+8 → 0xD30BF0 → 0xAE6330`. Active 0 bỏ qua phần còn lại của record. Inner: `str32 name; u8,u8,u32,u8,u32,u16,4*u32,u8,u32,str32,5*u16,6*u32,u8`; sau đó `0x7036F0` đọc `5*u32` vào `+0xEC`, `0x7A0130` đọc `4*u32` vào `+0x100`, `0x48D8D0` đọc `str32`; cuối cùng luôn đọc `u8`. `0xD2D310` đọc cùng thứ tự inner nhưng bố trí record và setter khác. `0xD30BF0` đưa cell tại `+0x64` cho `0x1277C40` và dword `+0x70` cho `0x1276D80`. Sau blob, reader đọc `u32` (EXP tại `+0x208` đã có đối chứng) và `u8` (`+0x214`), thêm `3*u8` nếu `0x6CF9C0` bật. Không có vector tương đương `0xAE3950` hay blob pet trong reader này.

**20.** `0xD68DAC → 0xD6E890` đọc `u8 localIndex,u8,4*u32`; thứ tự setter là `0x13E2380/0x13E2440/0x13E4950/0x13E4BC0/0x13E4A30`. Hai setter đầu giới hạn index 0..1 và được dùng chung ở nhánh xóa cờ của `0x11AECE0`. Sau prefix, `0xD95C30` thêm `u8,4*u32,str`; các guard sau và phần wallet/profile còn lại ghi trong JSON. Chưa có cạnh từ route này tới bảng accessory hoặc renderer pet. `CGameStage::OnPacket` có nhánh riêng cho 20 trả thẳng (`0xE5D8E3`), do đó không thể suy handler chung 20 tự chạy trong trận.

| S→C | Handler và layout sau opcode | Consumer và giới hạn |
|---|---|---|
| `219`, `224` | `0x11CEA10/0x11CE4C0`: `u8 groups`, mỗi nhóm `u8 index,u32 count`, rồi `count` record `0x11CE930`: `u32,u16,u32,str,raw8,u32,u8`. | `raw8` đọc hai cụm LE 4 byte; 224 reset vùng `20*index+123852` và `61320*index+36` trước khi nạp. 219 không reset như 224. |
| `225` | `0x11CE6A0`: `u8 groups`, mỗi nhóm theo vị trí có 8 cặp `u32 token,str`. | `manager+0x1DF3C+0x180*group+0x30*i`, `i=0..7`; trước khi nạp đặt hai cell `+0/+0x0C` về 0 và chuỗi `+0x18` về rỗng. Token 0 hoặc catalog miss giữ ô đã xóa. Wrapper gọi `0x11CE080 → 0x11CF5E0/0x11CF9C0`; đường sau có điều kiện gửi C→S 519 cho ô tham chiếu không còn khớp. Không đồng nhất với chín ô roster. |
| `313` | `0xD779C0`: `u8,u32,u32`; chỉ khi lookup `0x11E0E40` trúng đọc thêm `u32,u16,u8`. | Insert `0x117E750`; dword đầu của nhánh sau lookup: 0 → 100000 rồi nhân 24. |
| `314`, `315` | `0xD77BD0`: `u8,3*u32`. `0xD77D60`: `2*u8,3*u32,u64`. | 314 tra record và tách dword cuối 0/100000; 315 tra catalog rồi gọi `0x11AECE0` với context 27. Action byte và thực gửi C→S 566 chưa đo. |
| `316`, `317` | `0xD77EF0`: `u8,2*u32`, thêm `u64` trên nhánh region/catalog. `0xD84410`: `2*u8,2*u32`, nếu byte đầu khác 0 thêm `8*u16,u32`. | 316 có nhánh trừ cell `+0x60` rồi gỡ record khi cạn; 317 cập nhật period và phát thông báo. Không có binding từ từng opcode sang ô render. |

## Start 121, dữ liệu pet và cập nhật trong trận

**121.** `0xDC5366 → 0xDC7F30` vẫn chạy trong `CPrepareStage`; `0xDC937B` chuyển sang stage 13 sau kiểm tra map/slot. Không có nhánh 121 riêng trong `0xE5D3A0`. Trước blob Start chính, outer `u8 profileList` bằng 0 bỏ qua danh sách. Khi khác 0, reader reset rồi lặp theo sức chứa `*(stage+0x61E8)`, chỉ số vòng lặp là slot. Mỗi `u8 discriminator` khác 0 đọc `raw4 packed` và gọi `0x1240A20/0x1240A90`. Nhánh bằng 0 đọc `u32 id, blob profile, raw4 packed, u8 aux, accessory`; gọi `0xD2D310`, áp theo slot, rồi `0xD61E70` qua virtual `+0x2D4` và `0xD62950(...,1)`. Không mang byte slot riêng trong mỗi entry outer.

Blob Start chính dùng `SYSTEMTIME(16), u32 seed, u16 map, str32 name, u32 dynamicIndex, u8 roomType, u8, u8 rowCount, 3*u8, i8 itemCount` trong nhánh thường. List `itemCount × u32` có consumer trang trí: token > 0, lookup được và loại catalog ở `+0x14` bằng 12; selector từ cell `+0x44` bằng 8 đi `0x1241F50`, còn lại đi `0x1241A40` với cell `+0x38/+0x44/+0x50`. Slot đích là byte đầu của bộ ba ngay trước itemCount. Row trong nhánh đã đo dài 26 byte: `u8 slot,u8 visibility,u8 spawn,u16 position,u8 team,u8, u8 feature138Flag,i8 partner,4*u32,u8 optionalFlag`. Cờ feature có guard `0x7037F0`; optionalFlag khác 0 gọi `0x1375760`. Khóa nhân vật nền đã được nghiệm thu hẹp ở `row[3..5]` (LE), cùng vị trí được reader truyền tới setter `0x1241250`. Dword thứ hai của bốn dword âm thì không chạy `0xD2D690`. Xem [CP020](load-phase.md#start-reply) cho layout baseline và giới hạn các nhánh theo mode.

**Pet.** `0x1405920(petInfo,blob)` đọc `str32,u8,2*u32,str32,u8,4*u32,2*SYSTEMTIME(16),u32`, thêm `u32` nếu `0xB647F0` bật. Record 120 byte: scalar lần lượt tại `+0x18/+0x1C/+0x20`, `+0x3C/+0x40/+0x44/+0x48/+0x4C`, hai time tại `+0x54/+0x64`, dword cuối tại `+0x74`, dword có guard tại `+0x50` (constructor mặc định `-1`). `0x1245590/0x12455E0` đặt/xóa ở vector pet `roomManager+0x378` (entry 8 byte, kiểm index theo kích thước vector). Có ba nguồn ghi đã lần được:

| Nguồn | Đường tới pet state và render |
|---|---|
| `106` | Nhánh `0x646A70` của `0xAE3360`. Refresh phòng `0xD62460 → 0xD62670 → 0xCCAF20` dùng pet key `+0x18`, biến thể `+0x3C` (điều kiện < 4) và kiểm `+0x74 <= 0` qua `0x1405D00`. Thiếu hồ sơ đi `0xCCAED0`; ở nhánh dựng, đối tượng pet nằm tại `viewer+0x10DC`. `0xB932E0` chép record render 60 byte vào `petObject+0x98` và tra `Pet/PetTable` qua helper `0x1407460`. |
| `121` | Sau blob Start và các field thời gian/sự kiện, nếu `0x646A70` bật đọc `u8,u16 count,blob`. Xóa vector pet, lưu byte đầu qua `0x12456A0`, rồi đọc `count × (u32 roomSlot,petInfo)` trong blob. Dựng actor `0xE59F30 → 0xE5A290 → 0xE0F6C0 → 0xE0F770 → 0xE19060` dùng thông tin per-slot qua vtable `+0x20`, chuyển `petInfo+0x18/+0x1C/+0x20/+0x3C` cho `0x80CD80`. `0xE169C0 → 0x1316140 → 0xB932E0` gắn pet với actor nếu không bị cờ chặn. Vòng dựng theo slot, có thể dùng cho cả local và remote. |
| `428` | `0xD5F663 → 0xD60B50` dưới guard `0x646A70`: `u16 roomSlot,u8 present[,blob petInfo]`. 0 xóa; khác 0 đọc và thay hồ sơ. Sau đó virtual `+0x2C8`: phòng `0xDE1F60 → 0xD62FA0` có guard và nhánh local; game `0xD60CB0` rỗng. Game có fallback tới reader nếu các handler trước không tiếp nhận; chưa có bằng chứng 428 tái dựng pet đang hiện trong trận. `0xE16A00 → 0x1316320` là neo so key/biến thể rồi thay đối tượng, chưa nối tới một opcode. |

**153 và các đường lân cận.** Bảng nhảy `0xE5D409` ánh xạ 153 → `0xE5D4CE → 0xE5E6D0 → 0xE825D0`: blob, header clock/peer và 26 cờ slot, với từng slot bật đọc `3 × (u32 IP,u16 port)`; tham chiếu [contract 153](udp-peer.md#kr-peer-entry). Nhánh tắt có thể thay state roster; không gọi reader accessory/pet. Vtable game `+0x2B4` cho 106 trỏ `0xD5F7A0`, chỉ đọc base `0xAE3360`; không dùng constructor kép của phòng. Handler `0xE64950` chứa đường đọc lại roster/accessory/pet ở nhánh 180 về stage phòng/sảnh, không phải delta trang bị giữa ván. `531 → 0xDE28A0` có đường dựng roster và chuyển stage 13 khác; chưa coi là visual delta. Ngoài pet store 428 và cập nhật packed 110, chưa gắn được opcode giữa ván với thay mỹ phẩm đang render. Đây là giới hạn của các cạnh đã kiểm, không phải kết luận không tồn tại handler khác.

## Nghiệm thu Wine còn mở

1. Dùng hai client cô lập outbound, hai account local, cùng map, guard và build. Pin hash client/copy/patch và binary server; ghi baseline mặc định, có slot thưa, rồi thay đúng một asset mỗi lượt. So phòng và trận ở cả A/B cho avatar, char deco, bom khi A đặt, ID, balloon, halo/wing và pet.
2. Thu frame hai chiều và cursor/error tại `0xAE3360/0xAE3950/0xD2D310/0xAE6330/0xDC6700/0xDC7F30/0xE5E2C0/0xE825D0`; ghi nhánh và slot nhận. Đo riêng `121` flag 0 và danh sách bật, từng guard, key 0/255, vector rỗng, và slot có asset hợp lệ. Không dùng fixture 204 byte làm khuôn cho mọi 106.
3. Với pet, bám `0x1405920/0x1245590/0x12455E0` tới `0xD62670/0xE19060/0xB932E0`. So set, thay và clear 428 trong phòng, pet list 121, và đối chứng 428 trong trận để tách store khỏi ảnh; ghi key/biến thể, kết quả lookup và ảnh hai phía.
4. Đo riêng 20/291 và 219/224/225/313–317 theo thao tác thật; dùng 225 ô trống và catalog miss làm đối chứng. Nếu có 519/566, ghi chiều, writer, byte gửi và guard. Thử B vào muộn, tháo/thay, relogin và đảo vai. Chỉ chốt token/route khi cùng khớp frame, cursor, profile hoặc store, lookup và render. Backend/ảnh preview không chứng minh đồng bộ peer. Chưa biết server gốc chấp nhận gì; không kết nối Nexon.
