# P308 — B2: đồng bộ trạng thái trong ván F2

## Nguồn và giới hạn

Lượt này phân tích KR 00967, image base `0x400000`, bằng IDA 9.4 headless. SHA-256 của IDB trước
khi mở là `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Đối chiếu
[#868](f2-core-modes-win-rules-re.md), [#852](f2-bula-kart-baseball-win-rules-re.md) và
[#875](f2-result175-and-score-banner-re.md). Tài liệu luật chơi cũ của boomkr-re gợi ý timer Zombie
nhưng không chứng minh wire KR; chỉ mục Zombie của boom-re chỉ dùng để đối chiếu phạm vi. Hash và
cách tái lập nằm trong [evidence P308](../evidence/content/f2-special-mode-inround-wire-re.json).

Các bảng mô tả **thứ tự trường sau opcode** theo code client (`kr_static/confirmed`). C→S là
builder `0x1164C10` và đường gửi `0x1164D50`; S→C là reader tới được qua dispatcher client.
Các hướng này chưa có capture trong ván. Các kích cỡ là primitive đã giải mã; xem
[codec chung](f1-aux-opcodes-and-classc.md#f1-aux-codec). Các vị trí vtable tính bằng byte.

## Dispatch chung

`CGameStage::OnPacket` (`0xE5D3A0`) lấy opcode qua vtable packet **+0** (lệnh gọi tại
`0xE5D3C8`); `+60` đọc trường u8. Khối thấp dùng `opcode−20`, bảng byte `0xE5DE9C`
và bảng nhảy `0xE5DDC4`; các khối cao dùng base 312 và 548. Đường component tại
`0xE5DCA9` gọi packet `+20` trước mỗi lần giao cho component `+64`. Với opcode 182,
đường này tới Hamster hoặc Rabbit theo component đang hoạt động, nên hai layout không được dùng chung.
S→C `110 → 0xE5E2C0` đọc `u8 slot, u32 packed_state` (đọc 4 byte qua `+88`) rồi gọi
`0x1240A20`. S→C `185 → 0xE67470` đọc `u8 slot` và gọi hook `+84` với thông báo
`RebirthToGhost`; chưa đủ để coi đó là cure. Các ID `42`, `62` và `110` truyền vào
`0xD1D790` là lời gọi UI/âm thanh cục bộ, khác với opcode wire cùng số.

## Zombie và Gumiho

`CZombieComponent[0x17781A0]+64 → 0xFB1D00` nhận **S→C 212**; `CGumihoComponent[0x16FB9DC]+64
→ 0x65CE70` nhận **S→C 357**. Cả hai đọc `u8 subtype` trước các trường sau:

| Subtype | 212 Zombie | 357 Gumiho |
|---:|---|---|
| 0 | `u8 slot` → state 3 (`0xFB1FB0`). | `u8 slot` → state 3 (`0x65E610`). |
| 1 | `u8 slot` → state 2 (`0xFB1F70`). | `u8 slot, u8 flag, [u8 slot nếu flag]` → state 2 và callback tùy cờ (`0x65E5A0`). |
| 2 | `u8 slot_a, u8 slot_b` → state 1 cho slot đầu, xử lý hai entity nếu có (`0xFB1FF0`). | Cùng thứ tự trường và state (`0x65E650`). |
| 3 | `u8 slot, u8 flag` → cập nhật đồng hồ theo `30*stage`; nếu flag khác 0, đặt state 0 và xử lý entity (`0xFB2140`). | Cùng thứ tự và nhánh state (`0x65E7A0`). |
| 4/5 | `u32 value, u8, u8` cho hiệu ứng/đối tượng trên lưới (`0xFB2220/0xFB23A0`). | Cùng thứ tự (`0x65E880/0x65EA00`). |
| 6 | `u8 slot`; nếu có entity, đọc `u8 count` rồi `count × (u8 x,u8 y,u32 value)` (`0xFB2400`). | Cùng thứ tự (`0x65EA60`). |
| 7 | `u8 slot` → callback entity (`0xFB21E0`). | Cùng thứ tự (`0x65E840`). |
| 8 | `u8 slot,u32 value`, tiếp theo là cấu trúc bonus đọc bởi `0x136D410` (`0xFB2540`). | Cùng prefix và helper (`0x65EBA0`). |
| 9 | Không có case. | `u8 slot` → `0x65E280(slot,0)`. |

State nội bộ Zombie có guard tại `0xFB5920`; `212/2` và `212/3` là các đường cần đo cho
infection/cure. Chưa gán tên vai trò cho các giá trị 0–3 hoặc coi flag ở subtype 3 là yêu cầu uống thuốc.
`0xFB1790` là hook roster/state tại vtable `+36`, không đọc packet.

| C→S | Kind u8 và các trường tiếp theo | Builder theo thứ tự kind 0, 2, 3, 4, 5 |
|---:|---|---|
| 182 Zombie | `0: u8,u8`; `2/3: u8 slot,u8 table_a,u8 table_b`; `4: u8 slot,u8 count,count × (u8,u8,u32,u16)`; `5: u8 slot`. | `0xFB2B70, 0xFB14F0, 0xFB38B0, 0xFB2700, 0xFB0360`. |
| 236 Gumiho | Cùng kích cỡ theo từng kind. Các trường bảng và phần tử danh sách chưa có tên nghiệp vụ. | `0x65D540, 0x65C690, 0x65E2C0, 0x65D110, 0x65B300`. |

## Coloring

`CColoringComponent[0x16F852C]+64 → 0x638340` nhận S→C `351` với `u16 subtype`
(`0x639280`). S→C `186` đọc `u8,u8,u32` tại `0x639210` rồi gọi `0xDF3960`.

| Subtype 351 | Trường theo thứ tự và tác dụng phía client |
|---:|---|
| 1 | `u16 token`; `0x639350` trả C→S **229**: `u16 1, u16 token, u16 x, u16 y`; vị trí lấy qua `0xE11100`. |
| 2 | `u16 key,u16 x,u16 y,u8 color_a,u8 color_b,u32 value_a,u32 value_b`; `0x639500` cập nhật tile qua `0xEB0A60/0x63E530`. |
| 3 | `u32 a,u32 b,u32 count,count × (u32 x,u32 y)`; `0x6396E0` chuyển danh sách ô tới `0x639C40`. |
| 4 | `u32 count_a,u32 count_b`; `0x639800` lưu hai bộ đếm, cập nhật phía hiển thị qua `0x63B930`. |
| 5 | `u16 count,count × (u16 key,u16 x,u16 y,u8 color_a,u8 color_b)`; `0x639420` áp lô tile. |
| 6 | `u8 slot,u32 value`; `0x6398C0` dựng hiệu ứng tại entity. |
| 7 | `u8 slot,u32 stamp,u32 duration`; `0x639A30` hiệu chỉnh thời lượng theo đồng hồ stage trước callback entity. |

`0x6383F0` cũng dựng C→S **229** kind `u16 2` sau khi so khớp dữ liệu ô; ghi tiếp bốn
`u32` từ record và đối số. Quyền paint, ánh xạ màu↔đội và công thức cộng điểm vẫn unknown.

## Hamster, Rabbit và SuperFighter

- **Hamster**: vtable `0x16FBE20+64 → 0x6619D0`. S→C **182** đọc `u16 slot, u16 a,
  u16 b, u16 key, u16 value`. Helper `0x6624E0` lưu `a` theo slot và dùng `b` để chọn
  hiệu ứng; handler lưu `value` theo key và cập nhật max. **Rabbit** (`0x1775380+64 → 0xF5FC50`)
  đọc cùng năm `u16` rồi thêm **một byte qua +56**; helper `0xF60850` dùng byte đó cùng `b`
  để chọn hiệu ứng. Cả hai có ngưỡng hiển thị và nhận **186** (`u8,u8,u32 → 0xDF3960`,
  qua `0x662560/0xF60B60`). Tick `0x661F70/0xF601F0` có C→S **159** (`u8 slot`) sau
  khi xử lý state 186 và qua guard; chưa nối 159 với điểm bắt/thả. Lượt này không xác nhận builder
  C→S 182 riêng của Rabbit như #868 mô tả.
- **SuperFighter**: cả `0x177B56C+64` và `0x177E0E4+64` trỏ `0xFCE1C0`. S→C **659**
  mở bằng `u32 command`. `2/21100/21200` đọc tiếp một `u32` để lookup entity; `21200`
  gọi `+612(166,0,0)` và state `+32(1)`. `21400` đọc `u32 token` rồi đúng 5 cặp `u8`;
  `21500` đọc `u32 token` và xử lý tối đa 10 entry **cục bộ**, không đọc thêm mười entry từ wire.
  Hai nhánh cuối gọi `0xFCE820/0xFCE950`, có thể phát C→S **256**:
  `u8 kind (1/2), u8 low_byte(token), u32 list_value, (u32,u32)*` từ container client. Ý nghĩa
  cặp trường, thẩm quyền HP/KO và số round thắng chưa biết.

## CAPong

Vtable chính là `0x17006B0` (`0x6A5380` là destructor thunk). Entry `+64 → 0x6A3C40`
nhận **186** (`0x6A4970`: `u8,u8,u32 → 0xDF3960`) và **353** (`0x6A42D0`, `u16 subtype`).

| Subtype 353 | Trường theo thứ tự và tác dụng phía client |
|---:|---|
| 0 | `u16 count,count × u16`; `0x6A43C0` thay danh sách của component. |
| 1 | `u32 score_0,u32 score_1`; `0x6A4450` chỉ áp phía có số tăng, gọi `0xE182E0` và hiển thị `Effect/PongScoreTeam%02d`. Delta 1 và 3 có âm thanh riêng. |
| 2 | `u32 value`; `0x6A46A0` gửi C→S **231**: `u16 2,u32 value,u16 x,u16 y` (tọa độ từ `0xE11100`). |
| 4 | `u16 coord_a,u16 coord_b,u32 a,u32 b`; `0x6A49E0` xử lý box tại tile và nhánh khi cả a, b khác -1. |
| 5 | `u32 object_index,u32 value`; `0x6A4B10 → 0xEA5620` cập nhật object theo index. |
| 6 | `u32 a,u32 b,u8 flag`; `0x6A4760` gửi C→S **231**: `u16 3,u32 a,u32 b,u16 x,u16 y,u8 flag` (tọa độ từ `0x6A4EA0`). |
| 7 | `u32 object_index,u32 coord_a,u32 coord_b,u8 flag`; `0x6A4860 → 0xEA5220 → 0x6D5AD0` đổi vị trí/state object; flag chi phối hiệu ứng box. |
| 8/9 | `u32 x,u32 y` cập nhật tile đích (`0x6A4B70/0xEB13C0`); `u32 value` lưu vào map context (`0x6A4C00/0xEA5680`). |

`353/1` xác nhận đường đồng bộ score, chưa chứng minh goal cộng bao nhiêu hoặc khi nào kết thúc.
`353/5,7,8,9` và phản hồi `231` là các đường cần bắt khi bóng di chuyển/chạm đích. Chưa xác nhận
object index là ID bóng, nguồn điều khiển bóng, điều kiện goal hay vai trò mode-init của 106.

## Authority cho room_io.rs và phép đo tiếp

`room_io.rs::tick` hiện trả sớm khi `f2_armed()`. Đề xuất (`design`): giữ đầu vào theo round,
mode, slot/entity và team đã chốt lúc start; kiểm tra phiên, actor, độ dài và giới hạn danh sách;
áp các chuyển trạng thái đã được xác thực đúng thứ tự và chống áp lặp. Định tuyến theo hướng, opcode,
component và subtype; giữ bytes/cursor cho đo kiểm. Chỉ relay các cập nhật đã xác nhận cho client
cùng round. Không phản chiếu C→S thành S→C theo số opcode, hoặc nhận counter/HUD từ client làm điểm.

- Zombie/Gumiho cần state vai trò theo slot, tác nhân và mục tiêu, hạn infection/cure, thời gian và
  số người mỗi phía. Tách bonus trình bày khỏi kết quả thắng.
- Coloring cần lưới ô hợp lệ, owner/màu mỗi ô và tổng hai đội; đối chiếu paint với snapshot 351/4.
- Hamster/Rabbit cần key↔slot/đội, event bắt/thả đã xác thực và count theo key. SuperFighter cần
  state combat, HP/KO, round hiện tại và số round thắng; 256 chỉ là báo cáo.
- CAPong cần ID/vị trí/trạng thái object, tile đích, goal không lặp và điểm hai đội; 231 là đầu vào
  cần kiểm chứng. Không chép delta âm thanh thành bảng luật.

Sau khi pin luật, `RoomRules` phải quyết định một lần từ snapshot round đã khóa; `room_io.rs`
dùng kết quả đó để chiếu **175** (`0xE5F610`) theo layout/category đã đo, rồi **180** cho
return/reset (`0xE72490` hoặc `0xE64950`, cờ `+2` mới mở `u32 mode` tại `+3`; xem #875).
Giữ đường F2 chưa đủ chứng cứ ở trạng thái chưa chấm; không dùng luật F1 hoặc ban hành 175 giả định.

Cần Wine hai client cục bộ trong `f2f3-r5+`: đo chuyển role và cure/không cure; paint, repaint và điểm
hai đội; catch/escape; transform; KO/đổi round; CAPong bóng đi, hụt và ghi bàn. Mỗi họ cần đường
thắng và control, ghi opcode/bytes/cursor, actor/team/object trước–sau và kết quả 175/180 qua ván kế.
Quyền server, mapping trường chưa đặt tên, ngưỡng thắng/hòa và reset vẫn `unknown`; capture với
server cục bộ chỉ xác nhận tương thích client trong điều kiện đo được.

## CP419 · Đối chứng hai người chơi trên Zombie04 và Gumiho01

[KRE-GE003](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127), KR 00967, VI, Wine 10.0, S1 nội bộ P535. Lỗi xác nhận trước sửa ở Gumiho01:
chủ phòng đứng yên sau khi đặt boom, chỉ chủ phòng bị loại, cả hai màn hình
vẫn ghi chủ phòng thắng 100 vàng. Đổi người đặt boom vẫn cùng người thắng.
Server dùng đội đầu danh sách cho Hồ ly, còn Zombie tìm người chưa nhiễm
kể cả đã chết. Khi còn người sống chưa nhiễm, chỉ chọn trong những người đó.
Nếu người duy nhất còn lại là vai khởi đầu thì đội của vai đó thắng trong ca 2P.
Chưa chứng minh kết quả hòa khi cùng chết hay chia đội 3–8 người.

Test server riêng phát báo cáo bảng kind 2 hợp lệ của người chưa nhiễm:
trước sửa tạo kết quả thắng ngay cho đội khởi đầu. Cả 182 và 236 nay giữ
kiểm tra quyền sở hữu ô và hạn mức báo cáo, không đổi vai vì kind 2.
Chưa quan sát client tự phát kind 2 trong các trận này. Không dùng việc thấy
212/357 trong log gửi làm bằng chứng nhân vật đã biến hình trên máy người chơi.

Các đối chứng riêng không đưa vào cấu hình chính: đặt 121 thành 6/47 đổi giao
diện chọn map sau trận; chưa xác nhận lây khi hai nhân vật đi vào cùng ô. Thử
197, 198 và từng trường thời gian của 153 chưa đưa đồng hồ đầu trận về 90 giây.
Trên Zombie04 vẫn thấy kết quả khi còn 00:30 trên cả hai máy. Tiếp tục giữ mở
đồng hồ, chuyển vai, tiếp xúc và xử lý kết thúc theo luật riêng của mode.

## CP430 · Khởi tạo trực tiếp và chuyển vai trong phòng hai người

Giới hạn: chọn đúng cặp mã/tên 1143/Zombie04 và 344/Gumiho01 trong catalog,
F2 bật, chọn phòng thường (wire 0), không phải solo. Phân tích tĩnh bản sao KR
00967 kết hợp các đối chứng Wine VI; không suy ra chính sách server KR.

* Reader 121 tại `DC7F30` đọc ba byte có dấu sau số người. `E59F30`
  kiểm giá trị đầu qua `1244DE0`. Khác −1 đi nhánh thay thế; dùng bộ
  (−1,−1,−1) như `E575B0`, giữ selector ngoài và toàn bộ roster. Qua
  `AEC920`, 6 → 12 và 47 → 33 chọn actor Zombie và Hồ ly. `EEF020`
  tạo component tương ứng. Không ép kiểu phòng sang 6/47 vì sẽ đổi bộ chọn map.
* Đổi riêng 121 sửa đồng hồ nhưng mất nhân vật. Trên bản chẩn đoán,
  danh sách component có một phần tử trước 197 và rỗng khi nhận 212.
  `E751F0` (197), `E73760` (196/0) qua `E75A50` vào pha khôi phục
  `E78620`, thay danh sách đang có bằng bản lưu chưa có ở lần vào trực tiếp.
  Sau đủ 99, dùng 198 (90.000 ms, `E74410`) ngay trên màn hiện có,
  rồi 153 và 212/357 kind 2. Không áp dụng suy luận này sang chuyển màn PvE.
* Chính sách LAN: bốc một người lúc bắt đầu, loại người vừa giữ vai nếu
  còn lựa chọn. Trong phòng hai người chơi lại thì đổi vai. Quan sát C→S
  182/236 kind 2 và 4, không coi bảng, danh sách hoặc nhịp là tiếp xúc.
  `FB2B70` và `65D540`: kind 0 báo (ô người thường cục bộ, ô mang vai).
  Kiểm kết nối sở hữu, cả hai còn sống và chỉ nhận lần chuyển đầu. Phát
  kind 1 cho cả hai trước 175, dùng cùng điều kiện giao kết quả vì phòng
  đã chuyển sang Ending. Chưa kiểm cứu, hòa hoặc 3–8 người.
* Khi đã bị loại, client còn gửi 127/19 nhiều lần trong lúc hiện kết quả,
  vượt hạn mức 64 và ngắt phiên. Chỉ trong Ending của hai mode đã bắt đầu,
  đếm riêng tối đa 512 lần mỗi ghế đã chết thuộc chính người gửi; không tính
  lại chết, thưởng hay thay đổi kết quả. Không nới giới hạn cho lệnh khác.

Đối chứng `qa1145-end` còn 30–31 giây, `qa1127-clock` đúng giờ nhưng mất
mũi tên. `qa1127-contact` có tiếp xúc nhưng mất cập nhật Hồ ly và Zombie
lặp tiếp xúc. Quy trình kiểm lại không cần sửa client: [runner](../qa/runner.md).

Trên `qa1127-rc` (S1 `0471dd971212`, LANBoom `dd75a2caf9bf`), bốn trận
tự loại ghi 681 lần 127/19 tổng cộng, hai trận hết giờ ghi 90 giây và cả hai
HUD đều 87 → 73 → 1. Mỗi trận tiếp xúc có đúng một kind 0, hai lần gửi
212/357 trên mỗi đường (khởi tạo, thay đổi), rồi 175. Mỗi map còn một
kind 1 dài hai byte sau 175 bị bỏ qua; chưa xác định ý nghĩa, không mở
guard. Tám trận, tám mã khác nhau, 16 dòng thưởng; còn chữ Hàn ở Hồ ly.
