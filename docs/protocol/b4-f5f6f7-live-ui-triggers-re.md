# B4 — UI trigger và điều kiện phát frame F5/F6/F7 (KR 00967)

## Phạm vi và mức bằng chứng

Lượt này đọc tĩnh trực tiếp PE KR 00967, image base `0x400000`, SHA-256
`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`. Kiểm tra dùng `pefile` và
Capstone trên các section thực thi; không chạy client, không mở hay sửa IDB. Đối chiếu trực tiếp
với `f5_choco_commands.rs`, `custom_map.rs`, `f6_events.rs`, `f6_triggers.rs` và các hồ sơ F5/F6/F7
hiện có. Vì vậy `kr_static/confirmed` chỉ chứng minh code path, reader/writer và điều kiện cục bộ;
không chứng minh server chấp nhận, framing CHOCO, quyền tài khoản hay frame B4 đã phát trong Wine.

## F5 — CHOCO, Plaza và Guild Notice

### Đường đã xác nhận

* `CCHOCOMan::OnPacket` tại `0x98A4E0` chỉ nhận outer type `730`, đọc subtype virtual `+4` và
  cho qua `0..7`. Các nhánh handler là `0x98A620`, `0x98A670`, `0x98A6C0`, `0x98A710`,
  `0x98A7F0`, `0x98A8E0`, `0x98A9D0`, `0x98AAE0`.
* Các handler chat/guild/shout/whisper dựng `CSendPacket` type `763`; team chat dùng type `259`.
  `P_CHOCO_CHATMSG` writer `0x4D5EF0`, guild `0x4D6040`, shout `0x4D61E0`, whisper `0x4D64B0`,
  team `0x4D6670`; reader/subtype gates giữ nguyên như P307. Đây là writer VA chính xác, nhưng
  không phải bằng chứng rằng một nút lobby cụ thể đã gọi nó.
* Guild Notice type `614` có các writer đã ghim: `0x10D00F0` (subcommand 1, hai `u32`),
  `0x10D3790` (subcommand 4 hoặc 2, có thể kèm hai chuỗi) và `0x10D38A0` (subcommand 3,
  hai `u32`). Không thấy từ các writer này một C->S caller UI có tên/điều kiện quyền đủ chắc.
* Messenger dùng system objects riêng: friend list iterator `0xA52120/0xA521D0`, add-friend
  ctor `0xA529A0` với system id `0x4003`, guild list ctor `0xA57FD0` với `0x7003`, note send
  ctor `0xA56040` với `0x6002`. Các id này không phải CHOCO subtype và không tự chứng minh
  guild membership, friend acceptance hoặc note permission.

### UI và precondition

| Tính năng | UI path có thể xác nhận từ PE | Writer/VA | Gate đã xác nhận | Phần còn unknown |
|---|---|---|---|---|
| Chat thường | CHOCO/chat manager path; chưa có resource-to-handler edge đủ chắc | `0x4D5EF0`, outer `763` | subtype nhận `0..7`; text là ANSI/byte ở serializer | nút/khung chat chính xác, chat-server connect/config, route và framing |
| Guild chat | Guild chat object path; guild resource/roster có trong client | `0x4D6040`, outer `763` | layout có chuỗi + `u32`; Messenger guild list `0x7003` là dependency riêng | nút Guild cụ thể, membership flag và S->C enable flag |
| Shout/whisper | CHOCO subtype handlers; whisper send handler `0x98A9D0` và receive `0x98A8E0` | `0x4D61E0`, `0x4D64B0`, outer `763` | shout count `1..3`; whisper có hai byte-string | hotkey/menu, level/currency/rate gate, endpoint connect |
| Team chat | team-room chat path; no Plaza-only caller | `0x4D6670`, outer `259` | team serializer một byte-string | Room/In-Game control và team-state gate |
| Guild Notice | Guild notice UI/object path; writer set above | `0x10D00F0`, `0x10D3790`, `0x10D38A0`, type `614` | subcommand layouts tĩnh | exact button/dialog, guild role, S->C enable/config |
| Plaza/messenger | Plaza stage has independent movement/interaction writers (P292); CHOCO is a separate manager | no confirmed Plaza-specific CHOCO writer | Plaza entry/join is not a CHOCO gate in static code | exact Plaza chat button, friend list availability, chat-server connect |

Không có bằng chứng tĩnh cho một cờ S->C duy nhất bật toàn bộ F5. Vì thế Lobby fixture không thể
được xem là đủ điều kiện chỉ vì đã vào Lobby; cần xác nhận chat endpoint/config, account identity,
guild/friend state và stage UI bằng capture. Không nâng `730/763/259/614` thành live route từ
constructor hoặc encoder tự sinh.

### Bước Wine tối thiểu cho r10/r11

Giữ stub cục bộ trả connect-to-chat thành công và ghi packet boundaries. Trong Lobby, mở chat box,
gửi một dòng text; sau đó vào Room gửi team chat; với tài khoản có guild, mở Guild tab gửi một
message và mở Guild Notice; với hai identity đã kết bạn, mở Friend/Whisper. Mỗi thao tác chạy riêng,
đánh dấu stage và giữ cả request lẫn response. Nếu không có UI, trước tiên xác nhận S->C connect
reply/config rồi mới thử hotkey/menu tương ứng. Frame B4 đầu tiên kỳ vọng là `763` (chat) hoặc `259`
(team); `614` chỉ thử sau khi guild role/config đã được chứng minh.

## F6 — Event System

### Đường đã xác nhận

| Opcode | Chiều | Dispatcher → handler | UI/trigger tĩnh |
|---:|---|---|---|
| `321` | S→C | `0xE5D3A0` → `0xE6AA90` | GameStage event trigger; entity phải nhận event |
| `553` | S→C | `0xE5D3A0` → `0xE69D80` | GameStage LuckyEvent notification, không có C→S writer trong handler |
| `418` | S→C | `0xD68C90` → `0xD847C0` | Lobby reward/PowerUpKit UI |
| `419` | S→C | `0xD68C90` → `0xD852C0` | Lobby reward/InstanceReward UI |

`321` đọc `u8,u8,u16 event_id`; gate `auxiliary_a <= 24`, `event_id <= 0x14E`. Handler duyệt
entity collection (`+0x6C68`) và chỉ dựng C→S `174` tại `0xE6AC00` khi vtable `+0x7C` trả khác
không; gửi ở `0xE6AC9E`. Writer `174` là `u8,u8,u16,u16,u16,u16 count` rồi các cặp ô; phần
đuôi phụ thuộc map/entity. Đây là trigger tự động trong In-Game, không phải nút Lobby/Room.

`553` đọc `kind@+0`, `value@+1`, `phase@+3`; `phase == 1` là start, giá trị khác là end,
`kind 1/2` chọn Lucci/EXP. Handler dựng thông báo/asset (`0xE69FEC`, `0xBBDA00`) và không
thấy C→S send, inventory write hay reward ACK. `418/419` đều đọc prefix `u8,u16,u32`, phải
qua catalog lookup `0x11E0E40`; nhánh item còn cần inventory lookup `0x11CFF80`. UI stage guards
là `0xD97490` (418) và `0xD973A0` (419). Đây là S→C result/config consumption, không phải
control để client tự phát frame.

### Gate và bước Wine

Không tìm thấy S->C event schedule flag nào được đọc trực tiếp để bật một nút. Điều kiện tối thiểu
cho `321/174` là In-Game stage có entity event hợp lệ, event id `0..334`, auxiliary đầu `0..24`,
map có world pointer và entity trả accept. Cho `553` cần server gửi đúng body 4 byte; client chỉ
hiện start/end. Cho `418/419` cần catalog key tồn tại, group `0/1`, inventory record và đúng Lobby
stage; status/tail phải khớp nhánh. r10/r11 nên chạy một map có EventNpc, gửi lần lượt id hợp lệ,
biên `334/335`, rồi đối chiếu có/không có `174`; riêng Lobby gửi 553 start/end và 418/419 status
`0,1,2,3,4` để ghi UI. Không gọi việc S→C này là C→S B4 nếu capture không có frame client.

## F7 — CustomMap

### Đường đã xác nhận

`0x5A3BF0` kiểm packet type `666`, rồi dispatch subtype `19..30` và `32..38`; subtype `31` rơi
default. Các handler chính gồm `0x5A5590`, `0x5A5710`, `0x5A5E50`, `0x5A6130`, `0x5A5860`,
`0x5A5900`, `0x5A5A10`, `0x5A5C20`, `0x5A5B30`, `0x5A5D60`, `0x5A5F40`, `0x5A5FF0`,
`0x5A6280`, `0x5A6FE0`, `0x5A7090`, `0x5A6F30`, `0x5A7130`, `0x5A6970`, `0x5A6E30`.

UI resource strings xác nhận flow người dùng: `Select CustomMap`, tab `Newmap`, `Festa`, `Best`,
`Good`, `MyPC`, `Search`; nút `Slot_Btn_MakeMap`, `Btn_Upload`, `Btn_Edit`, `Btn_Delete`,
`S_BtSearch`. `CCustomMapUpload` constructor `0x9BFC80`, UI handler `0x5B11D0`, cleanup
`0x9BFDB0`; handler action `10/14` đi nhánh check/fail, `11` confirm/helper, `12` mở upload.
Các serializer local XML/table là `0x508370/0x5091F0`; đây là editor metadata, không phải wire
blob. Command builder `0x1164D10` với subcommand `7` (`0x5A47C0`), `15` (`0x5A6780`) và
`16` (`0x5A6C30`) là C→S builder evidence; chưa nối chắc từng builder vào subtype `666`.

Room metadata reader `0xD72FD0` được gọi từ opcode `273`; nó đọc slot/count qua vtable và cập nhật
room state. Không có static proof rằng `273` là upload, map transfer hay permission response.

### Gate và bước Wine

`CustomMap` selector/editor có thể mở từ Lobby qua `Select CustomMap`; thử Newmap → MakeMap →
Upload, rồi Search/Best/Good/MyPC và Edit/Delete. Cần account/session đủ điều kiện custom-map,
map slot hợp lệ, metadata/hash được server trả và room host chọn map trước Prepare. Các lỗi tĩnh
bao gồm upload/remove failure, Festa grade thấp, invalid MyPC slot và thiếu ticket; chúng chỉ là UI
error branches. `custom_map.rs` normalized grid/size/palette là policy server-side, không phải
client wire contract.

r10/r11 nên capture: mở selector; upload map nhỏ; hash hit/miss; host load MyPC; chọn map trong
Room; guest join; Prepare → Game. Giữ riêng C→S builder, S→C type `666`, opcode `273` và bất kỳ
S→C map-data/permission response. Frame đầu có khả năng là request builder; chỉ sau khi capture
reader/handler khớp mới gán subtype hoặc quyền.

## Kết luận vận hành

Lối ngắn nhất để có B4 live frame là F5 chat thường: bật chat-endpoint/config trong stub, vào
Lobby, mở chat box và gửi text; kế tiếp thử Room team chat. F6 và F7 chủ yếu là S→C consumers hoặc
flow nhiều bước nên không thể tạo frame C→S bằng cách chỉ bật một cờ. Nếu F5 vẫn không có frame,
kiểm connect reply và stage/UI focus trước khi thay đổi server codec; giữ mọi mục chưa capture ở
`unknown`.
