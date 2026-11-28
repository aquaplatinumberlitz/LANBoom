# P292 — `B4` RE tĩnh `CLobbySquareStage` và `CHOCOPacket`

Bản ghi này dùng IDA 9.4/Hex-Rays headless trên bản sao IDB KR 00967, image base `0x400000`, SHA-256 `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Chỉ đọc tĩnh; chưa chạy Wine và chưa có capture `wine-f5-b4`. Các địa chỉ là VA trong image.

## Dispatcher plaza và các reader S→C

`CLobbySquareStage::OnPacket` ở `0x82A530` đọc opcode qua virtual `+0` rồi dispatch trực tiếp các case sau. Đây là mapping đã đo, nhưng tên nghiệp vụ chỉ là candidate khi không có consumer đủ rõ:

| opcode | handler | chuỗi đọc/hiệu ứng tĩnh |
|---:|---:|---|
| 496 | `0x82DA60` | `u16 count` qua virtual `+64`; lặp gọi `0x837E50`. Entry được giới hạn theo bảng user và đọc nhiều trường user/position; semantics server unknown. |
| 498 | `0x82F6B0` | `u16` rồi `0x837F00`; đường cập nhật user/leave candidate. |
| 499 | `0x830430` | `u16`, resolve object, guard virtual `+472`, rồi `0x83EAF0`/`0x829DD0`; route/status candidate. |
| 500 | `0x830520` | `u16 count`; mỗi entry đọc 8 byte (`u16`/`u32`/hai `u8`) và gọi `0x825580`. |
| 501 | `0x830640` | `u16`, ba `u16`, `u8`; nhánh tiếp đọc `u8` và gọi `0xB48220` hoặc kiểm slot. |
| 502 | `0x8307C0` | `u16`, resolve object và đọc `u8`; có guard slot; semantics unknown. |
| 503 | `0x8308B0` | Player state/position candidate: `u16` id, `u8` flags, `u16` packed position, `u16`/`u8` state fields, tile array count/entries, hai blob/record; gọi `0x123FF70`, `0x12441F0`, `0x1211140`, `0x1211330`, `0x1211200`, `0x1241F50`, `0x1241FF0`. Packed position dùng mask `0x1FFF` và hướng `0x1F`; semantics cần runtime. |
| 504 | `0x831380` | `u16`, `u8`, gọi `0x838D70`; không đủ để gọi là emote. |
| 505 | `0x8313D0` | `u16`, `u32` qua virtual `+68`, blob qua `+76`; có packed state `0xD2D9C0`, sau đó cập nhật user nếu object hợp lệ. |
| 506 | `0x831760` | `u16 count`; mỗi entry `u16`, `u8`, nếu cờ bằng 0 thì thêm `u32`; gọi `0xE14360`. |
| 507 | `0x831890` | `u16`, hai `u32`, ba `u8`, thêm `u32`, `u16`, `u16`; kiểm giới hạn rồi gọi `0xE14600`/`0xE12CA0`. |
| 508–518 | `0x831B80`, `0x831F10`, `0x8321E0`, `0x8323A0`, `0x832510`, `0x832680`, `0x8326F0`, `0x832810`, `0x832B30`, `0x832C20`, `0x833590` | Các reader domino/square-state và interaction. `0x831F10` đọc `u32` + `u8 count`, rồi mỗi entry `u16,u32,u8,u8`; `0x8321E0` đọc group `u32,u8,u8`, count `u16`, entries `u8`, cờ cuối và dword tùy cờ; các hàm còn lại có nhiều state/interaction fields. Không có bằng chứng riêng cho chat/balloon wire. |
| 521 | `0x831CB0` | Tạo payload gửi lại `683`; reader S→C đọc count, tối đa 200 byte của danh sách và mỗi phần tử hai `u8`. |
| 522 | `0x831B90` | `u32` và hai `u8`, gọi `0xE150F0`/`0xE2C660`; semantics unknown. |
| 525 | `0x82DE80` | `u32,u32,u8`, lặp collection và điều kiện so sánh; đường invite/interaction candidate. |
| 643 | `0x83C840` | `u8`; `0` khởi tạo area context, `1` gọi `0x79A5A0`. |
| 644 | `0x82F6F0` | Reader dài cho square context, bắt đầu `u16`/nhiều `u32`/blob và cập nhật bảng user; route join/area candidate, chưa có authority. |

`InitGameContext` được gọi tại `0x828460`. Hàm `0x83CAD0` tạo packet type `647` với payload rỗng; static caller path chưa đủ để gán đây là enter hay leave. Type `648` là writer rỗng thứ hai trên đường `0x82DA60`; cả hai route cần capture để phân biệt request/ACK.

`0x82DA60` gọi `0x837E50`; entry helper kiểm `index < collection_count` rồi `0x837F00`. `0x837F00` đọc user record có `u8,u8,u16,u16,u8`, packed position và các block state/appearance; nó gọi `0xAE3950`, `0x123FF70`, `0x12441F0`, `0x1242340`, `0x1242390` và các consumer entity. Đây là bằng chứng client reader, không phải tên/ý nghĩa server field.

## Plaza C→S writers quan sát được

Các đường gọi `CSendPacket` (`0x1164C10`), serialize rồi `0x1164D50` cho thấy: leave/close area có writer type `648` tại `0x82DA60`; `0x83CAD0` tạo type `647` rỗng, vai trò enter/leave vẫn unknown; position/interaction writers gồm type `654` (`0x834060`/`0x834270`, payload `u16,u16,u16,u16`), type `655` (`0x829780`, `u16` player id + `u8`), type `656` (`0x83A160`, `u16` player id + hai `u8`), type `658` (`0x83C4C0`, hai `u8`), type `679` (`0x8398D0`, `u16` target), type `680` (`0x839E70`, `u16` self + `u16` target), và type `692` (`0x8344A0`, `u8`). Type `681` (`0x833590`) ghi `u32,u16,u8` và type `683` (`0x831CB0`) ghi count rồi các cặp `u8`.

Các số trên chỉ là packet type/field order mà client tạo; chúng chưa chứng minh opcode plaza, join/leave semantics, movement acceptance, emote/balloon meaning hoặc server route. Không thấy static C→S writer riêng đủ để gán `496..644` thành chat/balloon contract. `0x82E4E0` có writer type `82` (room invite path), không gán vào plaza messenger.

## `CHOCOPacket` và Messenger inner payload

`CCHOCOMan::OnPacket` tại `0x98A4E0` chấp nhận outer packet type `730`, đọc subtype virtual `+4`, chỉ nhận `0..7`. Subtype `0..7` đi lần lượt tới `0x98A620`, `0x98A670`, `0x98A6C0`, `0x98A710`, `0x98A7F0`, `0x98A8E0`, `0x98A9D0`, `0x98AAE0`. Các handler tạo type `763` cho chat/guild/shout/whisper và type `259` cho team chat; event subtype `0` chỉ cập nhật state. Framing/header/XOR/checksum vẫn theo giới hạn ở P268; chưa gán mode CHOCO nếu không có capture.

| lớp | writer / reader | inner payload tĩnh |
|---|---|---|
| `P_CHOCO_CHATMSG` | `0x4D5EF0` / `0x4D5F20` | writer một field qua virtual `+36`; reader chỉ nhận subtype `0,3,4`, đọc một field qua `+76`. |
| `P_CHOCO_GUILDCHATMSG` | `0x4D6040` / `0x4D6090` | writer field qua `+36` rồi dword qua `+28`; reader subtype `1,4,5`, một field qua `+76` rồi dword qua `+68`. |
| `P_CHOCO_SHOUTMSG` | `0x4D61E0` / `0x4D62D0` | bốn `u8`, count `u8` phải `1..3`, sau đó count blob/entry qua `+76`. |
| `P_CHOCO_WHISPERMSG` | `0x4D64B0` / `0x4D6500` | hai field qua `+36`/`+76`; reader subtype `3,6,7`. |
| `P_CHOCO_TEAMCHATMSG` | `0x4D6670` / `0x4D66A0` | một field qua `+36`/`+76`; send path type `259`. |
| `P_RES_CHOCO_EVENT` | `0x4D6750` / `0x4D67A0` | type phải `0`; hai `u8`, mỗi giá trị `<=1`. |

Messenger friend/guild/note là hệ `CNM*` riêng chạy qua system-function objects; static reader/writer chỉ chứng minh layout client-side. Friend-list vtable `0x17379EC`, reader/iterator `0xA52120`/`0xA521D0` duyệt hai collection tại object `+13` và `+16`, mỗi entry gọi virtual `+8`. `CNMRequestNewFriendFunc` ctor `0xA529A0` gắn system id `16387` (`0x4003`); data reader `0xA46970` đọc `u32`, chuỗi 64, năm `u32`, hai chuỗi 64, một `u32`, chuỗi 256 và `u8`. Friend add/accept server route và response vẫn unknown.

Guild member reader/writer `0xA42C10`/`0xA42D80` (inner `0xA42CC0`/`0xA42E60`) đọc/ghi `+16:u64`, `+24:string[64]`, `+88:string[64]`, object `+152`, `+164:u8`, `+168:u8`, `+172:u32`, `+176:u32`. `CNMGetMyGuildListExFunc` ctor `0xA57FD0` dùng system id `28675` (`0x7003`); guild chat wire vẫn chỉ có CHOCO layout ở trên.

Note/memo: `CNMNoteInfo` reader `0xA3F7D0` đọc năm `u32`, cờ `u8/u16/5*u8`, rồi blob/string `1024,64,64,2048,256,256` và object; `CNMNoteInfoEx` reader `0xA403A0` đọc ba `u32`, `u16`, sáu `u8`, string `2048,256,256`, object và collection. `CNMSendNoteMsgFunc` ctor `0xA56040` và overload `0xA560B0`/`0xA56210` dùng system id `24578` (`0x6002`), với blob tại offsets `+100` (1024), `+1252` (2048), `+3300` (256), `+3556` (256). Symbols `CNMGetNoteBox*` (`0xAB8707`, `0xAB8717`) và send/accuse/extended/info (`0xAB8B57..0xAB8B87`) xác nhận flow names, nhưng không xác nhận length-prefix, opcode wire, server acceptance hay inbox semantics.

## Phân loại và phép đo tiếp

`kr_static/confirmed` gồm IDB identity, dispatch/VA, virtual reader widths, CHOCO subtype gates, inner serializers, Messenger system IDs và object offsets. `kr_static/candidate` gồm semantics plaza opcode, packed-coordinate meaning, chat/emote/balloon mapping, CHOCO subtype-to-wire opcode, framing association, checksum/sequence, friend/guild/note routes. `unknown`/`kr_runtime/pending` gồm toàn bộ server acceptance và live endpoint behavior.

Phép đo tối thiểu `wine-f5-b4`: capture endpoint chat và square trên stub cục bộ; giữ packet boundaries/partial reads; lần lượt join/leave, move, plaza chat, emote/balloon, friend list/add/accept, whisper, guild chat/roster, note inbox/send/accuse/info; đối chiếu bytes với từng reader/writer rồi mới nâng candidate. Không dùng log emulator hoặc encoder tự sinh làm oracle.
