# F7 CustomMap room-load và guest sync (p303/B4)

## Phạm vi và provenance

Đây là RE tĩnh `kr_static/confirmed` trên KR client 00967 bằng IDA 9.4 headless + Hex-Rays.
IDB được sao chép vào `/tmp/ida-p303/kr-full.exe.i64`, image base `0x400000`. File nguồn tại thời điểm chạy có SHA-256 `ab960c78a366845a117d1f3abfbe6e9e0e92fbf3a3ce14fb103794e02a355e27`; hash giao trong brief là `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`, nên kết quả này không được gán cho hash brief cho tới khi IDB đúng được cung cấp.

Đối chiếu trực tiếp: `docs/protocol/f6-f7-events-custommap-wire-flow-re.md` và `rust/crates/kr-wire/src/kr00967/custom_map.rs`. Reader/writer chỉ chứng minh thứ tự trường phía client; chưa chứng minh framing, numeric opcode ngoài dispatch thấy được, server authority, acceptance hoặc hành vi live. `PCRoomBenefit is excluded by policy.`

## Type 666 dispatcher và subtype

`0x5A3BF0` gọi virtual type getter, chỉ tiếp tục khi type `666`, rồi gọi:

| subtype | handler VA | subtype | handler VA |
|---:|---:|---:|---:|
| 19 | `0x5A5590` | 20 | `0x5A5710` |
| 21 | `0x5A5E50` | 22 | `0x5A6130` |
| 23 | `0x5A5860` | 24 | `0x5A5900` |
| 25 | `0x5A5A10` | 26 | `0x5A5C20` |
| 27 | `0x5A5B30` | 28 | `0x5A5D60` |
| 29 | `0x5A5F40` | 30 | `0x5A5FF0` |
| 32 | `0x5A6280` | 33 | `0x5A6FE0` |
| 34 | `0x5A7090` | 35 | `0x5A6F30` |
| 36 | `0x5A7130` | 37 | `0x5A6970` |
| 38 | `0x5A6E30` | | |

Subtype `31` rơi vào default; không có handler riêng. Outer framing và mapping từng RTTI class vào numeric subtype vẫn là `unknown`. Quan sát handler-level (helper blob chưa giải mã) là: `19` preamble và hai nhóm slot; `20` preamble, status byte và ba nhóm; `21` success byte rồi dựng UI; `22` flag và bốn nhóm metadata; `23` preamble/UI; `24` header 29-byte và blob khoảng 335 byte; `25` cờ, slot và metadata; `26` map state/save branch; `27/28` hai metadata cùng ba byte; `29` một metadata block; `30` collection record 9-byte (`u8` + hai `u32`) lặp; `32` status/error; `33/34` metadata và search/result helper; `35` `u8` + bảy `u32`; `36` wrapper; `37` Festa grade/vote gate; `38` notification. Các độ dài blob/collection này là quan sát code helper, chưa phải độ dài wire độc lập.

## Serializer/reader layouts

Các offset là offset object client, không phải offset wire sau framing.

| class | writer / reader | thứ tự trường quan sát được |
|---|---|---|
| `P_REQ_CHECK_HASH_VALUE` | `0x4D68F0` / `0x4D6980` | writer `u32 +1`, `u32 +2`, field `+3`, hai `u32` global; reader `u64`, field helper, hai `u32` |
| `P_REQ_PUBLISH` | `0x4D6B80` / `0x4D6C10` | `u32 +4`, `u32 +8`, field `+12`, `u8 +36`, `u32 +37`, collection; reader `u64`, field, `u8`, `u32`, collection |
| `P_REQ_LOAD` | `0x4D6E60` / `0x4D6EC0` | field `+4`, `u8 +28`, `u32 +29` |
| `P_REQ_LOAD_SEARCH` | `0x4D6FC0` / `0x4D7080` | field `+4`, `u8 +28`, `u32 +29`, collection, `u32 +33`, `u32 +37`, field `+41` |
| `P_REQ_GOOD` | `0x4D7350` / `0x4D73E0` | `u8 +4`, field `+5`, `u8 +29`, `u32 +30`, collection |

RTTI còn có `P_REQ/RES_LOAD_NEW_MAP`, `LOAD_BEST`, `LOAD_GOOD_LIST`, `LOAD_SEARCH`, `LOAD_FESTA`, `LOAD_MYPC`, `REPORT`, `GOOD`, `REMOVE`, `ERROR`, nhưng không có dispatch đủ tin cậy để gán chúng vào subtype số cụ thể.

## Host upload/select và UI

`CCustomMapUpload` constructor/state ở `0x9BFC80`, UI action handler `0x5B11D0`, cleanup `0x9BFDB0`. Handler `0x5B11D0` nhận action `10/14` (gọi kiểm upload, lỗi `CustomMap_Fail`), `11` (xác nhận rồi gọi helper `0x5A47C0`), `12` (mở upload), và default. Metadata XML/table reader-writer `0x508370`/`0x5091F0` đọc `description`, `name`, `url name`, cờ map mới, map size/slot, multiserver number, user level và nickname; đây không phải tile/blob wire.

Lobby constructor `0xA1B1E0` tạo nút CustomMap resource ID `6005`; asset strings xác nhận tab `Newmap`, `Festa`, `Best`, `Good`, `MyPC`, `Search`, nút upload/edit/delete và `Button CustomMap HashCheck` (`0x17369AC`). Các xref UI này không nối được trực tiếp tới `CPrepareStage` room packet.

Helper `0x5A47C0` dựng builder `0x1164D10` với subcommand `7`. Festa vote/change-vote helpers `0x5A6780` và `0x5A6C30` dùng cùng builder với subcommand `15` và `16`. Builder call là bằng chứng C→S tĩnh; numeric wire opcode, framing và server acceptance vẫn `unknown`.

## Hash/error và guest path

Subtype handler `0x5A6970` kiểm các trường object `+37` và `+41`; khi khác nhau gọi builder subcommand `15`, khi trùng hiển thị already-voted. Đây là hash/grade gate phía UI, chưa phải chứng cứ thuật toán hash hay server verification.

Subtype `32` (`0x5A6280`) ánh xạ mã lỗi UI:

- `3`: `CustomMap_ErrAlreadyRemoved`;
- `7..10`: `CustomMap_ErrUploadFailed`;
- `11..13`: `CustomMap_ErrRemoveFailed`;
- `14`: `CCFesta_NotInHappy`;
- `15`: `CCFesta_VoteFailGradeLow`;
- `16`: `CCFesta_InvalidVoteMyPCSlot`;
- `17`: `CCFesta_NotExistTicket`.

`0x5A6E30` hiển thị vote-changed; `0x5A6F30` chuyển một record qua virtual getters và `0x5DD200`, nhưng blob semantics chưa giải mã được. `0x5A7130` chỉ là wrapper vào `0x59FF60`.

`CUserMap`/room metadata reader `0xD72FD0` được nối từ opcode `273`, không phải chứng cứ transfer CustomMap. Không nối được Type 666 trực tiếp vào `CPrepareStage` hay `CGameStage`. S→C `121`, `153` và map-data transfer/injection vào `CGameStage` vì vậy vẫn `unknown`; không được gọi `117/238` là CustomMap opcode. Chưa thấy static hash length, tile/blob limit hoặc checksum algorithm độc lập.

## Grid, giới hạn và bước đo

`CCustomMapStage` constructor/vtable (`0x98C340`, vtable `0x1731620`) dựng editor 13×15 (195 cell); đây là giới hạn UI/editor, không phải wire payload. Các giới hạn `MAX_CUSTOM_MAP_BYTES = 8192`, grid 15×13/21×21/31×13 và spawn rules trong `custom_map.rs` là policy normalized server-side/design, không phải KR wire contract.

Cần Wine F7 capture cô lập: host upload map mới và map hash hit/miss; guest load/check hash; chọn map trong room; start qua prepare/game; capture hai chiều và đối chiếu Type 666, S→C `121/153`, mọi map-data buffer, reject/error và transfer. Chỉ capture khớp mới nâng các mục `unknown` thành `kr_runtime`.
