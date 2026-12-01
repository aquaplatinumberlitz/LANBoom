# C1 và C5: wire F4, F6 và CustomMap trên KR 00967 (p466)

Nguồn chính là PE x86 `kr-full.exe` đã unpack, image base `0x400000`, SHA-256
`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`. Các đường đọc,
ghi và điều kiện được chỉ ra bằng VA là `kr_static/confirmed` trong phạm vi đoạn mã đã
lần. Một cạnh tĩnh không xác nhận máy chủ bật mùa, chấp nhận giao dịch hay lưu thưởng.
Xem [metadata và cách tái lập](../evidence/content/c1-c5-deep-f4-f6-f7-wire-re.json).

Đối chiếu [ma trận C0](../content/c0-full-game-feature-matrix.md#c1--đường-xử-lý-và-phần-còn-thiếu),
[quà cửa hàng](f4-shop-buy-535-and-gift-wire-re.md), [túi đồ](f4-inventory-cosmetics.md),
[thưởng F6](f6-event-trigger-and-reward-wire-re.md), [envelope F7](f7-custommap-268-666-envelope-and-subtypes-re.md)
và [tải map vào phòng](f7-custommap-room-load-and-sync-re.md). Hai hồ sơ cũ về quà và
thưởng có pin IDB riêng. Phần ghi ở đây chốt theo PE, không kế thừa toàn bộ kết luận của
các ảnh đó. Tài liệu KR cũ về MagicMarket và PetTable cho biết nguồn dữ liệu và tên UI;
không có công thức server hay layout thay thế. Tài liệu VN cũ chỉ dùng để đối chiếu phạm
vi hệ thống, không dùng giá trị wire theo build.

Trong bảng, các trường đi từ trái sang phải, không tính header. `str` là độ dài byte
`u16` rồi byte chuỗi; `bool` là một byte, khi đọc được chuẩn hóa thành khác 0.
`buf32` là buffer đếm độ dài theo `u32` trong mode 1/2 (`0x14EC120 → 0x14EC140`,
reader slot `+0x5C`); phần bên trong có serializer riêng. Với writer object của F7,
các slot `+0x10/+0x14/+0x18/+0x1C/+0x20/+0x24` lần lượt là bool, byte, word,
dword, qword và chuỗi. Tên trung tính như `key`, `arg` và `tag` giữ nguyên khi
chưa phân biệt được nghĩa nghiệp vụ.

## C1 — Pet, quà và coupon

| Chiều và opcode | Đường tĩnh | Thân và giới hạn |
|---|---|---|
| C→S `583` | `CPetWnd`, RTTI `0x19D4CCC` → `0x132CD10` → `0x132CF56` → `0x11D1A10`; ghi ở `0x11D25F2..0x11D261F`, gửi ở `0x11D262A). | `u8 group, u32 petKey, u32 materialKey, u32 arg`. Ba dword đến từ `wnd+0x3044`, khóa item qua `0x529C60` và `wnd+0x3050`. Helper tra lại Pet và vật tư; loại vật tư từ `0x529C60` chọn bảng sáu nhánh tại `0x11D2670`. Không có byte opcode con cho mỗi nút. |
| C→S `584` | `0x132D020 → 0x132D21D → 0x132D242`, sau khi qua modal. | `u8 group`, từ `wnd+0x120`. Đây là đường thao tác túi Pet, tách khỏi writer vật tư 583. |
| S→C `428` | Các đường kho và chiếu Pet đã ghi trong [hồ sơ Pet 428](f4-mypage-equip-519-and-pet-428-re.md). | Là cập nhật trạng thái Pet. Chưa xác nhận đây là ACK của một lần cho ăn hay tiến hóa; không dùng gói chiếu Pet làm biên nhận. |
| S→C `333` | Dispatcher màn túi `0x1321020 → 0x13211A8 → 0x1325440`. | `u8 result`; case 2 có `PetBag_AlreadyUserHasPetBag`. Cạnh ghép với `584` còn là `candidate`. |

Nhánh cho ăn ở `0x11D1B0A` kiểm `0x1405C50` với ngưỡng 10 và có lỗi
`Pet_CantFeedMore`; nhánh kế tiếp kiểm `0x1405D00` và có lỗi `Pet_PetNotSealed`.
Ba nút gọi `0x132CD10` với lựa chọn cục bộ 1, 2 và 6 ở
`0x132C820/0x132C83C/0x132C85C`; hai nhãn thiếu vật tư nâng cấp và mở niêm phong
nằm tại `0x132CDD2/0x132CE5E`. Không suy ngưỡng 10 là điểm thân mật. Công thức
thân mật, vật tư cụ thể cho từng cấp, Pet đôi và reply riêng của mỗi tác vụ còn `unknown`.

- **Tặng trực tiếp, C→S 524:** `0x1038870 → 0x103C960` mở và xác nhận modal,
  `0x103D65B` dựng gói, `0x103D848` chuyển cho `0x1257E40`. Thứ tự là
  `u32 itemKey, str người nhận, [u8 nếu 0x1220830], str lời nhắn, [str nếu 0x5705C0 hoặc nhánh 0x905770],
  [str tên, str ngày sinh nếu 0x1041A00], u8(0), [u8 nếu 0x5FE9D0], [u8 nếu 0xCA4CE0]`.
  Byte phụ lấy qua `0x13B23C0`, `0x11A2E50(itemKey)` và `0x1245DD0` theo
  thứ tự các cổng. Nhánh dự phòng của chuỗi dùng `0x138AFF0`. S→C `229` vào
  `0x1073160`, bắt đầu bằng `u8 result`; nhóm `0/2/37/47/48` có block
  `8 × u16` và các trường theo cổng như hồ sơ 524/229. Mã 4 có thể dựng lại 524 sau
  xác nhận lần hai; không phải thông báo cho bên nhận.
- **Nhận quà:** `CPresentReceiveDlg` có vtable `0x17534BC`. Hai lệnh mở modal
  tại `0x12D1710/0x12D1E20` đến `0xC5BBA0/0xC5BD10`, rồi truyền tên vật
  phẩm, người gửi vào UI. Cạnh từ nút nhận đến writer hoặc ACK kho của quà thường
  còn `unknown`. Nhánh riêng `PresentCPDlg` ở `0xC5CE50` gửi C→S `215`
  với `u32(1)` tại `0xC5CF37..0xC5CF53`; không dùng nó làm claim quà thường.
- **Coupon, C→S 526:** `0xC9B1AC/0xC9B213 → 0xC9BE40` gửi ba chuỗi
  `str mã, str rỗng, str rỗng` qua `0x1257E40`; mã đến từ `0xC9B640`.
  `0xC9B1BD → 0xC9C130` mở xác nhận `GiftWithCoupon`, chặn tự tặng, rồi ghi
  `str mã, str người nhận, str lời nhắn` tại `0xC9C3B8..0xC9C425`.
  `CShopCouponPresentDlg` dựng hai ô tại `0xC9CA10`. Trong `0xC9BE40`, cổng
  `0xCA4C20` thật trên PE này; không dùng nhánh khác để định dạng gói mặc định.
- **Coupon, S→C 236:** `0x1072DDF → 0x1074130` đọc `u8 status` trước.
  Nhánh danh sách mở với status `1/15` nếu `0x5B64D0` đúng, hoặc `0/3` nếu
  sai. Nhánh mở đọc `u32 count` ở `0x107427A`, đọc tiếp 8 byte qua slot
  `+0x58` ở `0x107429C` (độ dài cố định, không có prefix), rồi mỗi dòng đọc
  `u32 itemKey, u32 a, u32 b, u32 c` ở `0x10742CF..0x1074322` trước khi dựng
  nội dung `UseItemCoupon`. Đường lỗi khi `0x5B64D0` sai đọc thêm một `u32`
  cho status 9 tại `0x1075510`; đường khi cổng đúng chuyển qua `0x107CE40`.
  Chưa chốt nghĩa từng dword phụ.
- **Coupon, S→C 237 và 345:** `0x1072DFD → 0x1075900` đọc
  `u8 result, u32 arg`; khi result bằng 0 đọc `u8 count` rồi `count × (u32, u32)`.
  `0x1072EFC → 0x107E660` đọc một `str` ở `0x107E691`, bỏ qua chuỗi rỗng,
  chuỗi khác rỗng đưa vào `CrazyPark_ReceiveCouponGift`. Đây là thông báo, không
  đổi quyền sở hữu. `236/237` còn được chuyển qua dispatcher chợ sách phép
  `0x11550C0`. Chưa có bằng chứng để phát đồng thời cả ba gói cho mọi request 526.

## C1 — Hợp thành, sưu tập, danh hiệu và phần thưởng

| Tác vụ | C→S | S→C và điều kiện |
|---|---|---|
| Hợp thành tại MagicMarket | Nút `0x7D995E` được dựng trong `0x7D9780`. Đường xác nhận qua `0x7E16BB → 0x7BBD50 → 0x7BC6B0` ghi `667: u32(4), buf32`. | `672` dùng dispatcher ở phần C5. Tag 14 cập nhật danh sách ngoại lệ qua `0x7BE370`; tag 6 cập nhật xác suất qua `0x7BE5B0`. Chưa chốt serializer đầy đủ của công thức hoặc nâng cấp RPG và dừng hạn. |
| Sưu tập | `0x927E20` là destructor của manager. Writer `0x91462B` ghi `665: u32(0)`; `0x915B89/0x915A8D` ghi `665: u32(1/2), buf32`. | `653 → 0x914580 → 0x915D20`: `u32 tag, buf32`, tag từ 0 đến 12, bảng `0x915E7C`. Cả entry `0x9145C0` và dispatch chung `0xD6B68C` kiểm `0x4960F0`, trả false cố định trên PE. Mã có mặt nhưng tuyến này bị khóa. |
| Danh hiệu | `CTitleWnd` và đường nút `0x8F7B30` gọi `0x8F95E0` (chọn) hoặc `0x8F9740` (xóa). Cả hai ghi `593: u8 profile, u32 a, u32 b`. Đường chọn đọc cặp `+0x28/+0x2C`; đường xóa đọc cặp đang gắn `+0x30/+0x34` sau xác nhận. | Có cập nhật hiển thị cục bộ sau gửi. Chưa khóa opcode ACK hoặc dữ liệu điều kiện và hình chiếu cho peer. Không thay cặp đang gắn bằng hai số 0. |
| Rương lên cấp | `0x1174FC0`, nhánh `0x117549E` sau kiểm cấp và chỗ trống, ghi `707: u8 group, u32 itemKey`, rồi gửi ở `0x11754DD`. | Nhánh UI rương/túi có trong `418`. `419` là consumer InstanceReward riêng. Chưa chứng minh máy chủ luôn trả 418 cho 707. |
| PowerUpKit và InstanceReward | Hai modal gửi lần lượt `719` ở `0xADB570` và `720` ở `0xA0F6F0`; cả hai ghi `u8 group, u32 itemKey`. | `418 → 0xD847C0`, `419 → 0xD852C0`. Cả hai đọc `u8 group, u16 status, u32 key`, tra catalog bằng key. Status 0 là nhánh lỗi có đúng prefix 7 byte, với key hợp lệ. 418 đọc thêm `u32 extra, str` khi status 1 hoặc từ 4 trở lên; 419 chỉ đọc đuôi khi status 1. Các nhánh kho đầy 2/3 và 419/4 không đọc đuôi này. |

Rương lên cấp ở trên khác `S→C 709 → 0x1322ED0`, nhánh hộp cần chìa khóa:
đầu gói là `u8 group, u32 result, str`; result 1000 có đường đọc thêm hai `u32`
ở `0x1323052/0x1323062` sau kiểm kho. Không dùng gói này thay kết quả 418/419.

## C1 — Mật khẩu cấp 2 và khóa túi

| Đường | Bằng chứng |
|---|---|
| Nhập mật khẩu cấp 2 | Vtable `CSecondaryPwdInputDlg` nối `0xC69F20 → 0xC6A5E0`; C→S `64` ghi `u8(0), u8 context, str giá trị đã xử lý` ở `0xC6A674..0xC6A699`, rồi gửi. Đây là dialog riêng; không suy từ 377/378. Chưa khóa gói cấu hình hoặc reply của luồng mật khẩu cấp 2. |
| ItemLock, writer có mã nhưng bị khóa | `0x1174A10/0x1174C70` có C→S `56: u8 action, u8 group, str` với action 2 hoặc 0; `0x1174B10/0x1174E10` có `57: u8 group, str`. Cả bốn đường đều dừng tại cổng `0x7D2DE0`, hàm trả false tại `0x7D2DE7`. |
| S→C 377 | `0xD6ABF3 → 0xD78E10` dừng trước khi đọc vì cùng cổng trên. Đường bị chặn đọc `u8 result, u8 group, u8 state`; result 0 ghi `profile+0x410+4×group` qua `0x13E5B90`. State 0 và 2 chọn thông báo xóa và tắt; không phải mã đăng nhập. |
| S→C 378 | `0xD6AC05 → 0xD791D0` cùng cổng. Reader sau cổng đọc `u8 result`: 0 báo đổi thành công, 7 báo sai mật khẩu, 6/9 báo lỗi khác. |
| S→C 245 | `0xD6AC9C → 0xD7AC20` đọc `u8 group, u8 result`. Result 3 báo sai mật khẩu, 2 đóng bán lại, 1 báo lỗi. Result 0 đọc `u64, u32, u32` và đi vào nhánh xử lý món bán và Lucci. Không gửi result 0 như gói mở khóa. |

Với hồ sơ mới của dịch vụ cục bộ, lựa chọn `design` là khởi tạo không có mật khẩu cấp 2
và không áp khóa kho khi tài khoản chưa bật khóa. Giữ luồng inventory bình thường và không
chủ động mở dialog xác thực hay gửi 245/377/378 để báo trạng thái mặc định. Cách này dựa
trên việc client bỏ qua nhánh ItemLock trong PE đã đo. Chưa có bằng chứng về gói báo
“không cần mật khẩu” hoặc hành vi của nhánh xác thực trên tài khoản đã bật khóa.

## C5 — Các tuyến theo mùa

`Có tuyến` nghĩa là thấy writer hoặc dispatcher nối với UI; chưa xác nhận cờ mùa trên
máy chủ thật. `Bị khóa` nghĩa là có bằng chứng về cổng false trong PE. Các trường hợp
còn lại được ghi `unknown`; tên tài nguyên một mình không chứng minh tính năng đã bị gỡ.

| Hệ thống | Entry, yêu cầu và nhận |
|---|---|
| CAPass | `0xD68B9F → 0x9586A0` nhận S→C `661`; cổng `0x7A0140` qua `0x456AD0` trả đúng. `0x959850` gửi C→S `668: u32 tag, buf32`: tag 0 ở `0x9588CE` (mở), 1 ở `0x9589A2` (đóng), 2 ở `0x94F5F9` (nhận mốc), 3 ở `0x941428/0x941558` (đổi điểm). `661` đọc `u32 tag, buf32` tại `0x9599C0`: 0 kết quả mở; 1 config `0x95A1F0`; 3 cửa hàng `0x95A430`; 4 cửa hàng điểm `0x95A5C0`; 7 UserData `0x95AA10`; 8/9 kết quả thưởng/đổi điểm `0x95AAC0/0x95ADD0`. Chưa chốt các record bên trong config và tiến độ. |
| MagicMarket | `GlobalUI/BtMagicMarket` ở `0xBEFAD9`. `0x7B9720/0x7B98A0` gửi `667` tag 0/1 khi mở/đóng; node `0x7BBC30/0x7BBCC0/0x7BBD50` gửi tag 2/3/4. Tất cả dùng `u32 tag, buf32` qua `0x7BC6B0`. `0xD689E6 → 0x7B9C70` nhận `672: u32 tag, buf32` qua bảng `0x7BC45C` (0 đến 17); `673` đọc chuỗi lỗi riêng. Chưa chốt giá trị và thứ tự toàn bộ record vật tư hoặc quyền thực thi giao dịch. |
| Chợ sách phép | Factory `0x125D943` đi vào stage riêng; `0x11543A0` là constructor, không phải writer. `0x1154F9A` ghi `576: u8 profile, u8 context`; `0x1150B3C` ghi `607: u16 arg, u8 context`; `0x1150373` ghi `608: str tên lọc, u16 arg, u8 context, u32 count, count × u32`. Handler stage `0x11550C0` có `450/451`, đọc `u8 status` rồi `buf32` nếu khác 0; `453/454` dùng reader `0x1156010/0x1156590`. Chưa khóa request đăng bán, mua và thu hồi theo từng nút. |
| LuckyCard | Nhánh ITE/SF được dựng tại `0xE8C540/0xE8C6E0`; event nút trừ 7000 rồi đi qua `0xE913E0/0xE914B0` tới writer `0xE91ECC/0xE91F8C`. Cả hai gửi `216: u8, u8` với hai phép đọc từ cùng ô thấp `wnd+0x1118` trên PE này. Không thay byte thứ hai bằng chỉ số khác dựa vào tên nút. Chưa khóa reply tương ứng hoặc opcode đổi đậu. `553` thuộc LuckyEvent, không phải reply LuckyCard. |
| Daily Mission | Mã writer `759` ghi `u16 tag, u8 arg` với tag 0 tại `0x9D2CB7`, 1 với arg 0 tại `0x9D2D36`, 3 tại `0x9CA9A2`; tag 2 ở `0x9CE53D` ghi thêm `u32 itemKey`. S→C `712` đọc `u16 tag` (0 đến 5) qua `0x9D3420`; tag 0 đọc `bool, u8 profile, buf32`. S→C `713 → 0x9D34D0` đọc hai `u32` cho thông báo. Entry `0xBF3D82` và cổng dispatch `0xD6B64F` gọi `0x496100`, trả false cố định; các tuyến này không vào được trên PE. |
| Fishing | `0x82A9FC → 0x5E1B40` chỉ đọc khi manager bật; S→C `651: u32 tag, …`, tag 0 đến 8 ở bảng `0x5E1C80`. Tag 0 có thông báo đang câu, tag 3 bắt lỗi, tag 8 thông báo bắt được. C→S `664`: `0x5E1FFC` và `0x5E32A6` ghi `u32 tag, u32 actorKey` (tag 1 và 2); `0x5E31A0` ghi tag 0 rồi chín `u32`. Chưa chốt nghĩa của toàn bộ tham số, opcode đổi cá và luật nhận thưởng. |
| Attendance | `0xBC1B40` đăng ký callback `AttendanceKing → 0x72B730`; `0xD7D3C0` gọi `0xD7D0A0`, nhánh dự phòng ở `0xD7D0EF` có C→S `549: u8(1), u8 arg, u8(0)`. Đây là đường fallback mở UI theo cấu hình, chưa chứng minh là claim. Opcode biên nhận điểm danh và quà quay lại còn `unknown`. |
| Bingo | `CLobbySquareStage`, S→C `32 → 0x82A85A →` vtable `+0xF0 → 0x82E1E0`; đọc `u8 tag`. Tag 16 dựng `Dialog/DlgBinGoRewardPopup` sau `u32, str, str, u32, u32, u32`. Có consumer thực trong sân, chưa tìm writer mở bảng hoặc claim. |
| Xúc xắc | `0x890225` cấp tài nguyên `Quest/Marble_dice.bmp` vào bảng UI. Chưa có đường gửi gieo hoặc reader tiến lượt từ dấu này; trạng thái wire `unknown`. |
| TakeCareOfEvent | Widget tại `0xD24920`; các writer ở `0xD26DB5/0xD2795E` ghi lần lượt C→S `712: u32 itemKey` và `713: u32 arg`. Hai số này trùng opcode S→C của Daily Mission ở chiều ngược. Chưa ghép được reply của widget. |

Luồng `321/174` và thông báo `553` giữ theo [hồ sơ F6](f6-event-trigger-and-reward-wire-re.md).
DIYBomb, DTT, Partners và MonWars chỉ được đối chiếu dấu UI trong ma trận C0; chưa có thêm
gói cấu hình, claim hoặc kết quả được xác nhận trong lượt này.

## C5 — CustomMap: chỉnh, lưu, tải, vào phòng và bắt đầu trận

`0x5A3BF0` là dispatcher của manager, không phải phương thức editor `CCustomMapStage`.
Dispatcher chung gọi nó ở `0xD68C72`; case `666` lấy subtype từ header rồi rẽ tại
`0x5A3C44` qua bảng `0x5A3D8C`. Writer `0x14EBFC0` đặt mode 200 và subtype
vào header, rồi gọi vtable đầu của object. Reader `0x14EBBA0` kiểm mode 200 rồi gọi
vtable thứ hai. Hai hướng giữ envelope 37 byte theo hồ sơ F7; subtype không tính vào thân.

| C→S 268, subtype | Site và writer | Thứ tự trường |
|---|---|---|
| 1 | `0x5A4209 → 0x4D68F0`, `P_REQ_CHECK_HASH_VALUE` | `u64, str, u32 hash0, u32 hash1`. Hai dword cuối đi qua vòng đúng hai lần ở `0x4D6937`; chưa chốt thuật toán hash. |
| 2, 3 | `0x5A450C / 0x5A40AC → 0x4D6B80`, cùng `P_REQ_PUBLISH` | `u64, str, u8, u32, buf32`. Với sub 2, đường `0x5A4410` yêu cầu slot có trạng thái 3, điền slot và khóa map rồi chép bản ghi qua `0x5AD660`. Sub 3 được gọi từ editor `0x98E620`; cùng serializer nhưng context lấy từ state editor. `0x4E4710` dựng phần map bên trong buffer. |
| 4, 5 | `0x5A534D → 0x4D8C30` (vote), `0x5A45F0 → 0x4D8A70` (báo cáo). | Sub 4: `u64, u32, u8, str, u64, u8`. Sub 5: `str`. |
| 6 | `0x5A4660 → 0x5A46C3 → 0x4D6E60`, `P_REQ_LOAD`. | `str, u8 is_kind_1, u32 mapKey`. Cờ là `arg1 == 1`; key là arg2, phải khác 0. |
| 7 | `0x5B1460 → 0x5A47C0 → 0x5A4945 → 0x4D71A0`. | `bool, u64, str, u8 slot, u32 key, u32 arg`. Vtable `0x16F3384` là `P_REQ_REMOVE`: nhánh xác nhận xóa, không phải đưa map vào phòng. |
| 8, 9, 10, 11 | `0x5A4AAF/0x5A4A05/0x5A4B65/0x5A4C1B`. | Sub 8 qua `0x4D7BD0`: `u32, u64, str`. Sub 9/10 qua `0x4D76B0/0x4D7750`: `u32 page, u8 sort`. Sub 11 qua `0x4D7E90`: `str, str`. |
| 13, 14 | `0x5B18E1 → 0x4D9280` (MyPC); `0x5A4CC9 → 0x4D86E0`. | Sub 13: `str, u64, u8 count, count × u8`; sub 14 rỗng. |
| 15, 16 | `0x5A6904 → 0x4D8450`; `0x5A4F44/0x5A6DC3 → 0x4D8140`. | Sub 15: `str, u64, u32, u64, u8, str, str, str`. Sub 16: `u8, str, u64, u32, u32, u64, u8, u8, str, str, str`. Chưa gán nghĩa cho từng trường vote. |

Bảng dưới ghi các reader theo subtype. `L` là một record danh sách ở
`0x4E4290`: `u32 id, str tên, str tác giả, str mô tả, u32 likes, u32 metric, str thumbnail`.
Một reply danh sách rỗng chỉ kiểm được đường đọc danh sách; không kiểm được dữ liệu map.

| S→C 666, subtype | Handler → reader | Thứ tự trường |
|---|---|---|
| 19 | `0x5A5590 → 0x4D6AC0` | `str, 2 × (u8, u32, str)`. Đây là kết quả kiểm hash. |
| 20 | `0x5A5710 → 0x4D6D90` | `str, u8 status, L, u32, u32`. Reader vẫn đọc L trước khi xử lý kết quả. |
| 21, 29 | `0x5A5E50 / 0x5A5F40 → 0x4D8040` | `str, u16 count, count × L`. Hai case dùng chung reader tìm kiếm. |
| 22, 23 | `0x5A6130 → 0x4D8CE0`; `0x5A5860 → 0x4D8B50` | Sub 22: `u64, u32, bool, str, u64, u8`. Sub 23: `str`. |
| 24 | `0x5A5900 → 0x4D7080` | `str, bool, u32 mapKey, buf32 map, u32, u32, str`. Reader `0x4E4340` đọc buffer và giao cho `0x4E3B70`. Cờ và khóa được sao vào manager ở `0x5A5970/0x5A5994`. Không lấy kích thước struct của editor làm kích thước wire. |
| 25, 26 | `0x5A5A10 → 0x4D73E0`; `0x5A5C20 → 0x4D7D80` | Sub 25: `bool, str, u8, u32, L`. Sub 26: `u32, str, u16 count, count × L`. |
| 27, 28 | `0x5A5B30 → 0x4D78E0`; `0x5A5D60 → 0x4D7AD0` | `u32 page, u8 sort, bool prev, bool next, u16 count, count × L`. Count 0 cho thân 9 byte. |
| 30, 31, 32 | `0x5A5FF0 → 0x4D9500`; mặc định; `0x5A6280 → 0x4D91F0` | Sub 30: `str, u8 count, count × (u8, u32, u32)`. Sub 31 không có handler riêng. Sub 32: `str, u32 error` (mã 3 đã xóa; 7–10 lỗi upload; 11–13 lỗi xóa). |
| 33, 34 | `0x5A6FE0 → 0x4D8830`; `0x5A7090 → 0x4D89F0` | Sub 33: `u16 n, n × L, u16 m, m × (u32, u8)`. Sub 34: `u16 n, n × u32`. |
| 35, 36 | `0x5A6F30 → 0x5DD200`; `0x5A7130 → 0x59FF60 → 0x5A1A40` | Sub 35: `u8, buf32`; callee `0x5DD500` đọc `u8, 4 × u32` trong buffer. Sub 36 là `P_RES_FESTA_SCHEDULE`: `u8 count` rồi các cặp thời điểm, mỗi cặp đọc hai block `8 × u16` qua `0x5A19B0`; `0x5A2460` kiểm kích thước collection. |
| 37, 38 | `0x5A6970 → 0x4D8270`; `0x5A6E30 → 0x4D8530` | Sub 37: `u8, str, u64, u32, u32, u64, u8, u8, str, str, str`. Sub 38: `str, u64, u32, u64, u8, str, str, str`. |

Hai hướng publish và load dùng cùng đầu format map trong `buf32`: một byte qua
`0x14E98E0`, hai chuỗi nội bộ qua `0x4E3AC0 → 0x14E9C10`, hai byte, rồi một
dword qua `0x14E9950`. Writer đối ứng tại `0x4E4710..0x4E47A9`. Chuỗi nội bộ
dùng độ dài 4 byte, khác `str` của packet ngoài. Các mảng tiếp theo có parser riêng;
chưa khóa đầy đủ record palette, ô và đối tượng.

Đường chọn map trong phòng đã nối tĩnh:

1. `CCustomMapStage` được dựng ở `0x98C340`. Grid editor 13 × 15 là giới
   hạn UI. Writer 268/3 qua `0x98EB47/0x98EC4C` là đường từ editor; 268/1 và
   268/2 là kiểm hash và publish theo slot. Chưa xác nhận lúc nào dữ liệu lưu bền.
2. `CPrepareStage` mở bộ chọn qua `0xDE46D4/0xDE48E4 → 0xDD4410`. Modal
   trả 3 và loại kết quả 9 thì `0xDD4525` gọi writer 268/6. Đường lệnh
   `CCmdPrepareCustomMapLoad` tại `0x12DB950` cũng ghi key cục bộ qua
   `0xDD76B0` rồi gọi cùng writer tại `0x12DB9AC`.
3. `666/24 → 0x5A5900` sao record vào `manager+0x43C`, cờ vào
   `manager+0x588`. `0x5A4DB0` nhận diện nhánh map loại `0xB2`;
   `0x5A4E10` còn kiểm cờ `+0x588`, có call site trong Prepare tại
   `0xDD6601/0xDE7537`. Nếu object preview có sẵn, `0x5A59B8/0x5A59C4`
   chuyển record sang preview và dựng lại hình. `0xDD114E` dùng cùng object để vẽ.
4. Start vẫn theo đường phòng: C→S `104` ở `0xDE046B`, ghi `buf32` cấu hình
   rồi `u32` qua `0xDE0547`; `0x13ADD60` là helper gửi. Trình tự phòng đã
   biết là `104 → 121 → 99 → 153`. Không thấy subtype 268/666 thay thế Start
   trong các cửa vào đã lần. `273 → 0xD72FD0` là metadata phòng/slot, không
   chuyển lưới. Có consumer bản ghi CustomMap trong mã trận: `0xEA22F9` kiểm loại
   map, `0xEA230C → 0x5A4D30` lấy thẳng `manager+0x43C`; các nhánh
   `0xEA23EE/0xEA244C/0xEA246E` dùng con trỏ đó. Chưa chứng minh mỗi khách nhận
   buffer 666/24 đúng thời điểm hoặc nạp cùng lưới với chủ phòng.

Bước kiểm còn thiếu: hoàn tất serializer bên trong các buffer có kiểu riêng; sau đó đo
riêng các biên nhận kinh tế và vòng host/khách cho CustomMap với bản đồ do người chơi tạo.
Cần quan sát key, loại map, trạng thái tải ở mỗi client trước 104 và map thực khi đến
153. Không nâng kết quả đọc header hoặc mở UI thành nghiệm thu trọn trận.
