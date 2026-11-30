# F7 CustomMap `268`/`666`: Object-Mode Envelope, Bảng Subtype RTTI & Layout `P_RES_LOAD_NEW_MAP` (`KR 00967`)

Ghi nhận phân tích tĩnh (`static_re`) trên binary client `KR 00967` đã giải nén
(PE SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x00400000`),
đối chiếu trực tiếp với frame `C→S 268` đã thu trong Wine `r13b`, hồ sơ
[F7 room-load và sync](f7-custommap-room-load-and-sync-re.md) và mở rộng
[F5 CHOCO object-mode & F7 tabs](f5-choco-730-763-object-mode-and-f7-tabs-re.md).
Record JSON ở
[f7-custommap-268-666-envelope-and-subtypes-re.json](../evidence/content/f7-custommap-268-666-envelope-and-subtypes-re.json).

---

## 1. Envelope `object-mode` trong header 37 byte KR (`mode = 200`, `subtype`)

* Các gói `C→S 268` (`0x10C`) và `S→C 666` (`0x29A`) không nhúng `subtype` vào phần thân mã hóa, mà dùng helper:
  * **Writer `0x014EBFC0`**: ghi `[pkt+0x04] = 0xC8` (`200`), `[pkt+0x0C] = subtype`, rồi gọi `obj->vtable[0]` (`Write`) để ghi body.
  * **Reader `0x014EBBA0`**: kiểm tra `[pkt+0x04] == 0xC8` (`200`), sau đó gọi `obj->vtable[4]` (`Read`) để đọc body.
* Trên header 37 byte ngoài wire:
  * `header[1..5]`: `u32 LE` = `200` (`0x000000C8`, object mode)
  * `header[5..9]`: `u32 LE` = `opcode` (`268` cho `C→S`, `666` cho `S→C`)
  * `header[9..13]`: `u32 LE` = `subtype`
  * `header[13..17]`: `u32 LE` = `body_len`
* **Đối chứng capture Wine `r13b` (`r13b-b4-custommap268-chat-2`):** frame `C→S 268` có header byte `1..17` là
  `c8000000 0c010000 09000000 05000000` (`mode=200, opcode=268, subtype=9, body_len=5`) và body `96ca53955a` (`u32(0), u8(0)`).
* **Điểm gọi chính:** tại `0x00D68C72` (ngay trước `CLobbyStage::OnPacket` `0x00D68C90`), dispatcher chính gọi `CCustomMapMgr::OnPacket` (`0x005A3BF0`), xác nhận `S→C 666` đi qua chính kết nối TCP lobby/room hiện tại.

---

## 2. Bảng Subtype `C→S 268` & `S→C 666` theo RTTI

### `C→S 268` (`push 0x10C; call 0x1164D10; call 0x14EBFC0`)

| Subtype | Send VA | UI Event (`0x5ABAE0`) | Ctor | RTTI | Body tĩnh |
|---:|---|---:|---|---|---|
| `1` | `0x005A4209` | `1` | `0x005AEFE0` | `—` | `—` |
| `2` | `0x005A450C` | `2` | `0x005AD660` | `—` | `—` |
| `3` | `0x005A40AC` | `—` | `0x005AD660` | `—` | `—` |
| `4` | `0x005A534D` | `5` | `—` | `—` | `—` |
| `5` | `0x005A45F0` | `4` | `0x005AB2A0` | `P_REQ_REPORT@CustomMap` | `—` |
| `6` | `0x005A46C3` | `—` | `0x005AAF60` | `P_REQ_LOAD@CustomMap` | `—` |
| `7` | `0x005A4945` | `3` | `—` | `—` | `—` |
| `8` | `0x005A4AAF` | `8` | `0x005AB030` | `P_REQ_LOAD_GOOD_LIST@CustomMap` | `—` |
| `9` | `0x005A4A05` | `7` (bật `"확인중"`) | `0x005AB0B0` | `P_REQ_LOAD_NEW_MAP@CustomMap` | `u32 + u8` (`5B`) |
| `10` (`0xA`) | `0x005A4B65` | `6` | `0x005AAFE0` | `P_REQ_LOAD_BEST@CustomMap` | `u32 + u8` (`5B`) |
| `11` (`0xB`) | `0x005A4C1B` | `9` | `0x005AB0E0` | `P_REQ_LOAD_SEARCH@CustomMap` | `—` |
| `13` (`0xD`) | `0x005B18E1` | `—` | `—` | `—` | `—` |
| `14` (`0xE`) | `0x005A4CC9` | `11` | `0x005AB010` | `—` | rỗng |
| `15` (`0xF`) | `0x005A6904` | `—` | `0x005AADE0` | `P_REQ_FESTA_CHANGE_VOTE@CustomMap` | `—` |
| `16` (`0x10`) | `0x005A4F44` / `0x005A6DC3` | `—` | `0x005AAC60` | `P_FESTA_VOTE@CustomMap` | `—` |

### `S→C 666` (`0x005A3D8C`, `subtype 19..38`, trừ `31`)

| Subtype | Handler VA | `Read()` VA | UI Event | RTTI | Vai trò đối ứng |
|---:|---|---|---:|---|---|
| `19` (`0x13`) | `0x005A5590` | `0x004D6AC0` | `0xE` | `P_RES_CHECK_HASH_VALUE` | Trả kết quả check hash (`str + 2 * (u8, u32, str)` qua `0x004E43F0`), **không** phải list map mới |
| `20` (`0x14`) | `0x005A5710` | `0x004D6D90` | `0xE` | `P_RES_PUBLISH` | Publish |
| `21` (`0x15`) | `0x005A5E50` | `0x004D8040` | `0xE` | `P_RES_LOAD_SEARCH` | Tìm kiếm |
| `22` (`0x16`) | `0x005A6130` | `0x004D8CE0` | `0xD` | `P_REQ_GOOD` | Vote tốt |
| `23` (`0x17`) | `0x005A5860` | `0x004D8B50` | `0xA` | `P_RES_REPORT` | Báo cáo |
| `24` (`0x18`) | `0x005A5900` | `0x004D7080` | `0xE` | `P_RES_LOAD` | Tải dữ liệu map |
| `25` (`0x19`) | `0x005A5A10` | `0x004D73E0` | `0xE` | `P_RES_REMOVE` | Xóa |
| `26` (`0x1A`) | `0x005A5C20` | `0x004D7D80` | `0xE` | `P_RES_LOAD_GOOD_LIST` | Đối ứng `268 sub=8` (`u32, str, u16 count, ...`) |
| `27` (`0x1B`) | `0x005A5B30` | `0x004D78E0` | `0xE` | `P_RES_LOAD_NEW_MAP` | **Đối ứng trực tiếp `268 sub=9`** |
| `28` (`0x1C`) | `0x005A5D60` | `0x004D7AD0` | `0xE` | `P_RES_LOAD_BEST` | **Đối ứng trực tiếp `268 sub=10`** |
| `29` (`0x1D`) | `0x005A5F40` | `0x004D8040` | `0xE` | `P_RES_LOAD_SEARCH` | Tìm kiếm |
| `30` (`0x1E`) | `0x005A5FF0` | `0x004D9500` | `—` | `P_RES_LOAD_MYPC` | MyPC |
| `32` (`0x20`) | `0x005A6280` | `0x004D91F0` | `—` | `P_RES_ERROR` | Lỗi UI CustomMap/Festa |
| `33` (`0x21`) | `0x005A6FE0` | `0x004D8830` | `0xE` | `P_RES_LOAD_FESTA` | Danh sách Festa |
| `34` (`0x22`) | `0x005A7090` | `0x004D89F0` | `—` | `P_RES_FESTA_MAP_IDX_LIST` | Index map Festa |
| `35` (`0x23`) | `0x005A6F30` | `—` | `0xE` | `—` | Notification/record |
| `36` (`0x24`) | `0x005A7130` | `—` | `—` | `—` | Wrapper |
| `37` (`0x25`) | `0x005A6970` | `0x004D8270` | `—` | `P_FESTA_VOTE` | Festa vote |
| `38` (`0x26`) | `0x005A6E30` | `0x004D8530` | `—` | `P_REQ_FESTA_CHANGE_VOTE` | Đổi vote |

---

## 3. Wire layout `P_RES_LOAD_NEW_MAP` (`666 sub=27`) & `P_RES_LOAD_BEST` (`666 sub=28`)

Hai reader `0x004D78E0` (`sub=27`) và `0x004D7AD0` (`sub=28`) đọc giống hệt nhau:

1. `u32 page` qua virtual `+0x44` (4 byte đã mask `U32`)
2. `u8 sort` qua virtual `+0x3C` (1 byte đã mask `U8`)
3. `bool has_prev` qua virtual `+0x38` (1 byte đã mask `U8`)
4. `bool has_next` qua virtual `+0x38` (1 byte đã mask `U8`)
5. `u16 count` qua virtual `+0x40` (2 byte đã mask `U16`)
6. Lặp `count` phần tử qua `0x004E4290`.

Với danh sách rỗng (`count = 0`), phần thân sau mã hóa KR có độ dài cố định **9 byte**
(`u32, u8, u8, u8, u16(0)`). Khi nhận xong, `OnResLoadNewMap` (`0x005A5B30`) lưu danh sách qua
`0x005B3320`/`0x005AF390` và phát UI event `0xE` (`0x005ABAE0`/`0x005AF3E0`) để tắt spinner `"확인중"` trên
cửa sổ `크리에이터 맵 리스트`.

**Chi tiết phần tử `0x004E4290` (`0x004E4180`, 108B struct, r36):**
* `0x004E4180`: `u32 id (+0x44)`, `str name (+0x4C)`, `str creator (+0x4C)`, `str summary (+0x4C)`.
* `0x004E4290` đuôi: `u32 likes (+0x44, +0x4C)`, `u32 metric_b (+0x44, +0x50)`, `str thumbnail_key (+0x4C, +0x54)`.
* **Lưu ý render `libcef` (r36a):** Khi `count >= 1`, `0x005B3E70 → 0x005B96B0 → 0x005B7210` gọi `0x005A4FB0` ghép URL `<base><thumbnail_key>.png` và gọi **`0x00806B50` (`libcef` 150×130 thumbnail)**. Do đó encoder `encode_load_list_res` được giữ sẵn trong `kr-wire` cho triển khai Windows có `libcef`, còn probe Wine không mạng giữ `count = 0` (`9B`) để tránh crash `libcef`.

---

## 4. Ghi chú tĩnh về Shop B1 (`380`/`534` và `"상품준비중"`)

* Trong `CShopStageNew::OnPacket` (`0x01072B10`), case `380` đi qua `0x0052A4F0` → loader `0x011E2650`
  (`u8 flag`; nếu `!= 0`: `u32`, blob `+0x5C` mang `u16 count`), còn case `534` đi qua `0x0052A4E0` → `0x011CEB70`.
* Chuỗi `"상품준비중"` (CP949 / UTF-8 / UTF-16LE) không nằm dưới dạng literal trong binary `kr-full.exe` hay các file rời ngoài pack client; thông điệp này nằm trong gói asset/pack UI hoặc nguồn catalog của client (tách sang lane RE pack/asset tiếp theo).
