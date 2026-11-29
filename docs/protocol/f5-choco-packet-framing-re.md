# P268 — RE `B4` `CHOCOPacket` framing, auth và reader layout

Nguồn là IDA database KR 00967, image base `0x400000`, SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Phân tích headless IDA 9.4/Hex-Rays trên bản sao; không chạy client và chưa có live Wine capture.

## Kết luận framing và kết nối

### Outer frame tĩnh của transport dùng bởi `CSendPacket`

IDA xác nhận parser/writer chung có dạng **một byte packet/header type + 36 byte header + body**: reader `0x14EB510` từ chối khi còn dưới 37 byte, copy 36 byte header ở `input+1`, tính tổng theo `37 + body_length`, rồi chỉ đọc body khi đủ. Writer `0x14EC1E0` ghi cùng một byte type, 36 byte header và body ở offset `+37`. Header chứa trường độ dài dùng để tính tổng; helper parse này không đặt tên/locator chính xác cho slot độ dài trong 36 byte header. Mapping `u32 little-endian` ở offset `13..16`, magic/prefix cố định và trailer cụ thể hiện vẫn cần capture CHOCO để xác nhận, không suy từ một encoder tự sinh.

Body crypto/check tĩnh đã xác nhận ở `0x14ED2B0`: mỗi block 4 byte dùng `key = sequence ^ 0x53351D9C`, block kế tiếp trừ `0x63CAACE3`, rồi XOR với block trước; phần đuôi XOR từng byte với các byte thấp của block cuối/key. Reader/writer chọn một trong hai checksum mode: bảng 8-bit (`0x14A5860`) hoặc bảng 32-bit (`0x14A5810`), và reader so giá trị tính với trailer ở cuối frame; endian helper 32-bit là big-endian (`0x14A58D0`), còn writer checksum 32-bit ghi big-endian (`0x14A5BB0`). Các hằng số này là transport codec chung; việc CHOCO dùng chính mode/sequence nào chưa có live capture.

`CChattingStage::OnResConnectToSvr` (`0xD58760`) đọc đúng `u8 ok`, `u8`, `u32`, `u32 ip`, `u16 port`. Khi `ok != 0` và cả địa chỉ/cổng khác 0, nó gọi `sub_13AD4D0` (`0x13AD4D0`), ghi lần lượt vào object kết nối `+0x10:u8`, `+0x14:u32`, `+0x18:u32` (giá trị suy ra từ `sub_13A2C10`), `+0x1C:u32`, `+0x20:u16`. Sau đó đường này khởi tạo socket qua `0x115B840`, đặt notification `102/192/231`, timeout/đọc `40/40/3`, và chạy WCP poll `0x13AD820`/parser `0x13AEFE0`. Đây là bằng chứng client nối endpoint chat riêng; chưa chứng minh auth server-side hay credentials.

`CCHOCOMan` (`0x98A430`/vtable `0x1731430`) nhận packet type `730` tại dispatcher `0x98A4E0` (bản đối chiếu header `mode = 200` đầy đủ ở [F5 CHOCO `730`/`763`/`259` object-mode](f5-choco-730-763-object-mode-and-f7-tabs-re.md)). Subtype `0..7` đi tới các handler. Các handler tạo `CSendPacket` type `763` (chat, guild chat, shout, whisper) hoặc type `259` (team chat), rồi gọi serializer/reader chung và `0x1164C80`; event subtype chỉ cập nhật state từ reader, không có send constructor trong handler `0x98A620`. Vì vậy đã xác nhận một packet-type/subtype layer, nhưng **chưa tìm thấy magic, length field, endian, CRC, XOR/cipher riêng của CHOCO**. Các hàm transport chung (`CClientSocket` vtable `0x178D800`, parser `0x14EF300`) thuộc codec/WCP đã biết trong tài liệu bootstrap; không được gán tự động cho CHOCO nếu chưa capture cùng socket.

| subtype | RTTI | writer / reader | chuỗi reader tĩnh | trạng thái |
|---:|---|---|---|---|
| 0,3,4 | `P_CHOCO_CHATMSG` | `0x4D5EF0` / `0x4D5F20` | gate subtype; một field qua reader `+0x4C` | candidate |
| 1,4,5 | `P_CHOCO_GUILDCHATMSG` | `0x4D6040` / `0x4D6090` | một field `+0x4C`, một `u32` `+0x44` | candidate |
| 2,5,6 | `P_CHOCO_SHOUTMSG` | `0x4D61E0` / `0x4D62D0` | bốn `u8`, count `u8 <= 3`, count phần tử | candidate |
| 3,6,7 | `P_CHOCO_WHISPERMSG` | `0x4D64B0` / `0x4D6500` | hai field qua reader `+0x4C` | candidate |
| — | `P_CHOCO_TEAMCHATMSG` | `0x4D6670` / `0x4D66A0` | một field qua reader `+0x4C` | candidate |
| type 0 | `P_RES_CHOCO_EVENT` | `0x4D6750` / `0x4D67A0` | hai `u8`, mỗi giá trị `<=1` | candidate |

`0x1164C10` là constructor `CSendPacket`, chỉ ghi packet type vào object và gọi `0x14EAD00`; nó không tự cho biết byte framing. `CCHOCOMan` nhận packet type `730` tại `0x98A4E0`, các handler gửi type `763` (chat/guild/shout/whisper) hoặc `259` (team chat); event subtype không tạo send packet tại `0x98A620`. Đây là numeric packet layer đã xác nhận tĩnh; subtype-to-wire mapping và việc type 730/763 chạy trên socket vừa nêu vẫn là candidate.

## Friend, request, note và guild reader

- `CNMFriendList` RTTI/vtable `0x19C0574`/`0x17379EC`. Reader/writer dispatch là `0xA3E060`/`0xA3E110` (và nhánh `0xA3E290`); `0xA3E110` duyệt collection qua `0xABFDF0`/`0xAC1830`, gọi virtual `+8` cho từng entry. Kiểu entry có `CNMRealFriendInfo` (`0x17378DC`), `CNMVirtualFriendInfo` (`0x1737900`), `CNMFriendInfo` (`0x1737924`) và category info. Số lượng, ID, tên và trạng thái chưa được nối chắc thành wire field.
- `CNMGetFriendListFunc` vtable `0x17388B0`, callback reader/writer `0xA52120`/`0xA521D0`: hai collection tại object `+13` và `+16`, mỗi collection được duyệt và gọi entry `virtual +8`. `CNMRequestNewFriendFunc` ctor `0xA529A0` đặt system id `16387` (`0x4003`) và payload object `CNMRequestNewFriendData` (`0xA465E0`). Đây là Messenger subsystem, không phải CHOCO subtype.
- `CNMGuildMemberInfo` vtable `0x1737C50`, reader `0xA42C10`/`0xA42CC0`, writer `0xA42D80`/`0xA42E60`. Layout client-side đã thấy: `+16:u64`, `+24` và `+88` chuỗi tối đa 64 byte, object `+152`, `+164:u8`, `+168:u8`, `+172:u32`, `+176:u32`; ý nghĩa từng giá trị chưa xác nhận. `CNMGetMyGuildListExFunc` ctor `0xA57FD0` dùng system id `28675` (`0x7003`).
- Reader `CNMRequestNewFriendData` (`0xA46970`, vtable `0x1737E00`) đọc `u32`, chuỗi tối đa 64 byte, năm `u32`, hai chuỗi 64 byte, một `u32`, chuỗi 256 byte và `u8`; constructor `0xA529A0` gắn system id `16387` (`0x4003`). Các giá trị là layout client-side, chưa gán nghĩa ID/level/status.
- Reader `CNMNoteInfo` (`0xA3F7D0`, vtable `0x1737AA0`) đọc năm `u32`, `u8`, `u16`, năm byte cờ, rồi các blob/chuỗi tối đa `1024,64,64,2048,256,256` byte và một object. `CNMNoteInfoEx` (`0xA403A0`, vtable `0x1737AC4`) đọc ba `u32`, một `u16`, sáu byte, chuỗi `2048,256,256`, một object và một collection. `CNMNoteInfo2` (`0xA403A0` family, vtable `0x1737AE8`) và event `CNMNoteInfoEvent` (`0x173B228`) có RTTI nhưng chưa nối được full reader.
- Note/memo chỉ có symbol và constructor evidence: `CNMGetNoteBoxFunc` `0xAB8717`, `CNMGetNoteBox2Func` `0xAB8707`; send systems `CNMSendNoteMsgFunc` `0xAB8B87`, accuse `0xAB8B57`, extended `0xAB8B67`, info `0xAB8B77`. `CNMSendNoteMsgFunc` ctor `0xA56040` dùng id `24578` (`0x6002`); overload `0xA560B0`/`0xA56210` giữ hai ID/flags và bốn blob chuỗi ở offset `+100` (1024), `+1252` (2048), `+3300` (256), `+3556` (256). Đây là object layout, chưa phải length-prefix wire hay inbox response layout.

## Plaza/square dispatcher

`CLobbySquareStage::OnPacket` `0x82A530`; `OnSquareUserList` `0x82DA60`; `InitGameContext` `0x828460`. Các case đã nối: `496→0x82DA60`, `498→0x82F6B0`, `499→0x830430`, `500→0x830520`, `501→0x830640`, `502→0x8307C0`, `503→0x8308B0`, `504→0x831380`, `505→0x8313D0`, `506→0x831760`, `507→0x831890`, `521→0x831CB0`, `522→0x831B90`, `525→0x82DE80`, `643→0x83C840`, `644→0x82F6F0`. `0x82DA60` đọc count `u16` từ packet virtual `+64`, lặp entry và gọi `0x837E50`; entry fields/movement/chat authority chưa phân biệt được từ static path. Các reader plaza khác cho thấy cùng primitive packet interface: `0x8313D0` đọc `u16` rồi `u32`/blob qua virtual `+68/+76`; `0x831890` đọc `u16`, nhiều `u32`/`u8` và blob; đây là field order quan sát được, chưa có semantics.

## Phân loại bằng chứng và phép đo B4

**`kr_static/confirmed`:** IDB hash/build, địa chỉ và dispatcher; packet type 730/subtype gates; CSendPacket frame geometry (1 + 36 + body), body XOR chain, checksum helpers/modes; connect reply field order; Messenger system IDs và object offsets khi được ghi rõ. **`kr_static/candidate`:** vị trí/endianness của length slot trong header, magic/prefix cố định, subtype↔numeric chat opcode trên wire, sequence/checksum mode của CHOCO, việc CHOCO dùng parser WCP chung, semantics friend/guild/note/plaza. **`kr_runtime/pending`:** chưa có capture Wine cho endpoint chat.

Checklist capture Wine cô lập: (1) stub DNS/endpoint cục bộ, ghi từng TCP stream và timestamp; (2) mở chat stage, lưu response 6-field và bytes trước/sau connect; (3) gửi lần lượt chat, guild chat, shout, whisper, team chat, event; giữ packet boundaries, partial/coalesced reads và reconnect; (4) mở friend list, request/accept/remove friend, guild roster/chat, note inbox/send/accuse/info; (5) vào `LobbySquare`, ghi user-list, join/leave/move, plaza chat và event; (6) đối chiếu từng capture với reader/writer, subtype/type và checksum/cipher candidate; (7) chạy negative tests (bad length, bad CRC, unknown subtype) và control run không mở UI. Chỉ nâng candidate sau khi cùng bytes khớp reader và dispatch; không dùng log emulator làm oracle.
