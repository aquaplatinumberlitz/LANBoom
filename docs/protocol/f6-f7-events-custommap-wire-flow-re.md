# P283 B4 — F6 event và F7 CustomMap wire-flow (KR 00967)

## Phạm vi và nguồn

Phân tích tĩnh dùng bản sao IDA headless của `kr-full.exe.i64`, image base `0x400000`, SHA-256
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Bản sao được chạy tại
`/tmp/ida-p283/kr-full.exe.i64`; IDB nguồn không bị sửa. Không có runtime/capture trong lượt này.
Đối chiếu trực tiếp: `docs/protocol/f5-f6-f7-ingame-wire-re.md` (#821),
`rust/crates/kr-wire/src/kr00967/f6_events.rs` (#837), và
`rust/crates/kr-wire/src/kr00967/custom_map.rs` (#835).

Mọi địa chỉ và thứ tự đọc/ghi dưới đây là `kr_static/confirmed` đối với client. Chúng không xác
nhận framing, server acceptance, authority, hay ý nghĩa nghiệp vụ của trường. Các mục cần capture
được giữ `unknown` cho đến lượt Wine cô lập `wine-f6-f7-b4`.

## F6 — `CGameStage` 553 và lobby 418

`CGameStage::OnPacket` tại `0xE5D3A0` dispatch qua các bảng `0xE5DF9C` và `0xE5E0DC`.
Nhánh `553` đi `0xE69D80` và đọc đúng ba trường theo thứ tự `u8`, `u16`, `u8` (body tĩnh 4 byte);
IDA không gán được nghĩa cho chúng và không thấy nhánh C→S trực tiếp trong handler này.
Các nhánh event liên quan đã nối được: `321 -> 0xE6AA90`, `322/323 -> 0xE6AEB0`,
`548 -> 0xE69440`, `549 -> 0xE69D30`, `566 -> 0xE6D830`, `568 -> 0xE75C90`,
`569 -> 0xE76ED0`, `574 -> 0xE75CB0`, `576 -> 0xE763A0`, `577 -> 0xE760B0`.

Handler `321` đọc event id `u16`, giới hạn id `<= 0x14E`, đọc một kết quả phụ có giới hạn
`<= 24`, rồi duyệt entity. Chỉ khi entity chấp nhận event client mới dựng C→S opcode `174`
qua `0x1164C10`, ghi event id, hai tọa độ `u16` và ba giá trị dẫn xuất `u32`. Đây là trigger/claim
được xác nhận tĩnh; opcode 174, framing và server acceptance vẫn phải bắt sống.

Dispatcher sảnh liên quan dùng `0xD7B2B0` cho `408/413` (status `0..5` chọn UI MagicBox),
`0xD7B5D0` cho `409` (prefix `u8` phải khác 0 rồi đọc block opaque và sáu bảng lặp),
`0xD7C2C0` cho `414` (đọc guard và chỉ tiếp tục khi mode `11`, `14` hoặc `21`), và
`0xD852C0` cho `418/419`. Handler `418`/`419` đọc prefix `u8`, `u16`, `u32`, sau đó rẽ nhánh
đọc thêm `u32`/chuỗi tùy nhánh. Không thấy C→S event opcode trực tiếp trong các handler này.

Các guard UI là điều kiện client: mode/state được lấy qua context/stage helpers và được dùng để
hiển thị event/reward/error hoặc chuyển stage. Chúng không phải chính sách server. `CFxContext`
được giữ như dependency cần đối chiếu runtime; lượt này không đủ để đặt tên từng offset context
cho 418. `PCRoomBenefit` bị loại khỏi phạm vi theo policy hiện hành và không được suy ra từ các
event handler này.

## F7 — CustomMap type `666`, subtype `19..38`

Dispatcher `0x5A3BF0` xác nhận packet type `666`. Switch có các subtype:
`19->0x5A5590`, `20->0x5A5710`, `21->0x5A5E50`, `22->0x5A6130`, `23->0x5A5860`,
`24->0x5A5900`, `25->0x5A5A10`, `26->0x5A5C20`, `27->0x5A5B30`, `28->0x5A5D60`,
`29->0x5A5F40`, `30->0x5A5FF0`, `32->0x5A6280`, `33->0x5A6FE0`, `34->0x5A7090`,
`35->0x5A6F30`, `36->0x5A7130`, `37->0x5A6970`, `38->0x5A6E30`. Subtype `31` rơi vào
nhánh mặc định; không có handler riêng.

Các reader/writer packet class có layout tĩnh rõ nhất:

| class | writer / reader | trường theo thứ tự client |
|---|---|---|
| `P_REQ_CHECK_HASH_VALUE` | `0x4D68F0` / `0x4D6980` | writer `u32@+1`, `u32@+2`, field `+3`, hai `u32` toàn cục; reader `u64`, field helper, hai `u32` |
| `P_REQ_PUBLISH` | `0x4D6B80` / `0x4D6C10` | writer `u32@+4`, `u32@+8`, field `+12`, `u8@+36`, `u32@+37`, collection; reader `u64`, field, `u8`, `u32`, collection |
| `P_REQ_LOAD` | `0x4D6E60` / `0x4D6EC0` | writer field `+4`, `u8@+28`, `u32@+29`; reader cùng thứ tự |
| `P_REQ_LOAD_SEARCH` | `0x4D6FC0` / `0x4D7080` | field `+4`, `u8@+28`, `u32@+29`, collection, `u32@+33`, `u32@+37`, field `+41`; reader cùng thứ tự |
| `P_REQ_GOOD` | `0x4D7350` / `0x4D73E0` | writer `u8@+4`, field `+5`, `u8@+29`, `u32@+30`, collection; reader cùng thứ tự |

Đây là layout object/serializer phía client, chưa phải numeric subtype mapping hay outer wire.
RTTI xác nhận thêm các lớp load-new/best/good-list/Festa/report/MyPC/remove, nhưng không nối
được từng lớp vào numeric subtype bằng dispatch đủ tin cậy.

Một số field/side effect của các subtype đã đọc được nhưng helper blob vẫn opaque: `19` đọc một
preamble rồi hai nhóm slot lặp và đặt cờ local; `20` đọc preamble, một byte trạng thái và ba
nhóm dữ liệu, có thể gọi `0x5A47C0`; `21` chỉ đọc byte thành công và dựng UI; `22` rẽ theo cờ
và đọc bốn nhóm metadata; `23` chỉ xác nhận preamble/UI; `24` đọc header 29 byte, blob khoảng
335 byte và ghi state; `25` đọc cờ, slot và metadata; `26` đọc map state và nhánh save; `27/28`
đọc hai giá trị metadata cùng ba byte; `29` đọc một metadata block; `30` đọc collection record
9 byte (`u8` + hai `u32`) lặp; `31` không đọc; `32` đọc status và chỉ dựng error UI theo các mã
3, 7–17; `33/34` đọc metadata rồi gọi local search/result helpers; `35` đọc `u8` và blob bảy
`u32`; `36` là wrapper; `37` kiểm Festa grade/đã vote và `38` dựng thông báo. Không gán tên
nghiệp vụ hoặc độ dài wire cho helper khi IDA chỉ cho thấy lời gọi opaque.

### Upload, hash, select và load phòng

`CCustomMapUpload` có constructor/state `0x9BFC80`, handler UI `0x5B11D0`, cleanup `0x9BFDB0`.
Handler phân biệt upload/config/fail UI và gọi state upload; `CustomMap` XML/table reader/writer
`0x508370`/`0x5091F0` xác nhận các field local `description`, `name`, `url name`, `is map new`,
`map size`, `map slot`, `multiserver number`, `user level`, `user nickname`. Đây là metadata editor,
không phải chứng cứ blob tile wire.

Helper `0x5A47C0` dựng builder `0x1164D10(268)` với subcommand `7`; hai nhánh Festa ở
`0x5A6780` và `0x5A6C30` dựng cùng builder với subcommand `15` và `16`. IDA không nối chắc
helper đầu tiên vào một numeric subtype duy nhất. Đây là C→S/client command-builder evidence
tĩnh cho đường kiểm/vote hoặc map action; class, framing và server acceptance vẫn `unknown`. Không có bằng chứng tĩnh đủ để gọi
`117` hoặc `238` là CustomMap transfer opcode. Không nối được transfer trực tiếp vào
`CPrepareStage` hay `CGameStage` handler `121`; `CUserMap`/room metadata reader `0xD72FD0` chỉ
được nối từ stage opcode `273` và vẫn cần capture để biết semantics.

`CCustomMapStage` constructor/vtable (`0x98C340`, vtable `0x1731620`) khởi tạo editor grid theo
13 hàng × 15 cột (195 cell; stride helper 178/712 bytes). Đây là giới hạn cấu trúc UI/editor đã
quan sát, không phải giới hạn payload mạng. Trong các reader/handlers F7 không thấy max byte, max
collection, hash length, hay tile/blob-size check độc lập. `MAX_CUSTOM_MAP_BYTES = 8192`, ba grid,
và spawn rules trong `custom_map.rs` là policy normalized server-side/design, không được nâng thành
client KR contract.

## Phân tách bằng chứng và phép đo tiếp

- `kr_static/confirmed`: dispatch VA, subtype set/gap, reader/writer order, `553` body, F6 guard,
  F6 C→S `174`, upload UI anchors, local editor fields, và command-builder calls `268/7,15,16`.
- `unknown`: outer framing, numeric wire mapping của từng RTTI class, hash/upload acceptance,
  map tile/blob encoding và limits, `CheckHashValue`/`SearchMaps`/`GoodVote`/`Ready` semantics,
  room-load handoff, `117/238` transfer claim, server event/reward policy, và authority.
- Runtime tối thiểu `wine-f6-f7-b4`: mở CustomMap UI; upload map mới; hash hit/miss; search/new/best/good;
  Festa vote/report; MyPC load; chọn map trong room; start tới prepare/game; capture hai chiều và
  đối chiếu từng reader/writer. Với F6, phát event id hợp lệ/biên và kiểm claim `174`, status/mode
  418/419, cùng các nhánh reject. Chỉ capture khớp mới có thể đổi `unknown` thành runtime evidence.
