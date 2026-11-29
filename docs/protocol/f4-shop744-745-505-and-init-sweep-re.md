# F4 p370: Shop 744/745/505 và quét init tĩnh

Nguồn là `kr_static/confirmed`, build KR 00967, image base `0x400000`, `CA.exe` SHA-256
`a52545c14b1fea423de655c3163d6360b628d61c1cd472b46fdbc8a9ffe15f4e`. Chỉ đọc PE/disassembly
và cache call-site đã pin; không Wine, không Cargo, không mở IDB nguồn.

## Sender và body

- **C→S 744 (`0x2E8`)**: hàm `0xD665F0`, packet ctor tại `0xD668A8` (`push 0x2E8`),
  send `0xD668C9`. Sau ctor, `0xD668B4` lấy giá trị từ `0x1241550`; `0xD668BE` gọi
  writer `0x14EBD90`, rồi gửi qua `0x1164D50`. Writer `0x14EBD90` chuyển một giá trị
  tới packet virtual `+0x3C` và tăng cursor theo số byte writer trả về: body tĩnh là
  **một `u32` (4B)**. Nguồn/ý nghĩa dword chưa nối; nhánh quanh site kiểm `0x496260`,
  object field `+0x220` và helper `0x7B9670`, nên đó là guard/state client, không phải
  chứng cứ server contract.
- **C→S 745 (`0x2E9`)**: hàm `0xD8AB90`, ctor/push tại `0xD8ABBE`, send
  `0xD8ABCD`; không có writer giữa ctor và send, nên **body rỗng**. Hàm chuẩn bị qua
  `0xD8ABF0`: gọi `0x5725B0`, nếu khác 0 thì gọi `0x1247FB0`. Đây là precondition
  client; semantics và acceptance unknown.
- **C→S 505 (`0x1F9`)**: các sender được quét gồm
  `0x5473E0, 0x5D15F0, 0x7B9960, 0x8EAAC0, 0xBB6A50, 0xBEC400,
  0xCFD780, 0x1076A30, 0x11A40E0`. Mỗi site `push 0x1F9`, ctor
  `0x1164C10`, đẩy một byte (thường từ `[ebp+8]` hoặc `[ebp-0x10]`) qua
  `0x14EBC50`, rồi `0x1164D50`: **body một `u8` (1B)**. Không có sub-opcode
  riêng; giá trị và nghiệp vụ chưa xác định. Site `0x11A4106` nhận byte đối số
  trực tiếp; site `0x1076CD1` là nhánh gần code Shop.

## Reader S→C

`CShopStageNew::OnPacket` tại `0x1072B10` trừ `0x4C`, dùng bảng
`0x1073054`/`0x10730AC`; các opcode không có entry rơi `0x1072F29`, gọi vtable
`+0x14` rồi `CStage::OnPacket` `0xD68C90`.

- **744**: Lobby table `0xD6BCFC` entry `0xDF`, case `0xD6AB75` → `0xD787F0`;
  reader riêng đọc qua packet virtual `+0x44` (ít nhất một dword), sau đó quay
  dispatcher. `CShopStageNew` không có case 744.
- **745**: entry `0xDE`, case `0xD6AB87` → `0xD78990`; handler có reader packet
  riêng nhưng layout/minimum payload không hiện trong đoạn tĩnh đã pin. Không có
  Shop-stage case.
- **505**: Lobby entry dùng fallback `0xD6B64C`; không có case/reader riêng trong
  `CStage::OnPacket` đã quét. Vì vậy minimum payload và ý nghĩa S→C là **unknown**,
  không tự phát ACK.

## Sweep opcode gửi trong Shop

Call-site inventory trong vùng `0x106DF70..0x1075000` và helper UI/Shop cho thấy:
`512, 535, 549, 637, 726, 758`; đường mở Shop từ `0xD6E890` gọi
`521 (0x119C8F0, rỗng)`, `746 (0x119CC90, rỗng)`, `501 (0x119C9B0, rỗng)`,
`523 (0x119CAA0, rỗng)` và `581 (0x119CB90, conditional, body chưa chốt)`.
Các helper nút/manager bổ sung `573 (u8)`, `574`, `548 (rỗng)`, `69
(str,u8,u8)`, `201 (str,u8)`, `702`, và đường item `519/566`; mua/giỏ có
`524/535/726`. `544` được gửi từ `0x13D41E0` (callers `0x13D1180,
0x13D8996`), body encoded-string + `u8(1)`, không nằm trong CShopStageNew ctor.

Do đó allowlist r10 cho chuỗi init cần bao phủ các request đã thấy từ cổng vào
(`573,38,109`), cụm Shop (`521,746,501,523,544`) và cụm mới `744,745,505`;
giữ `581` conditional và mọi body chưa đo ở trạng thái unknown. Static sweep không chứng minh server
acceptance, thứ tự runtime đầy đủ, hay guard `native_stage_guard`.
