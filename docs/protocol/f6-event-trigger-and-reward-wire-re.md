# P316 B4 — F6: trigger sự kiện và thông báo thưởng trên KR 00967

Phân tích dùng `idat` 9.4 và IDAPython trên bản sao `/tmp/ida-p316/kr-full.exe.i64`. SHA-256 của IDB
nguồn và bản sao trước khi mở là `ab960c78a366845a117d1f3abfbe6e9e0e92fbf3a3ce14fb103794e02a355e27`,
khác pin yêu cầu `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Metadata IDA
ghi ảnh đầu vào `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base
`0x400000`. Các kết luận `kr_static/confirmed` dưới đây chỉ áp dụng cho IDB đã đọc; chưa đối chiếu
trực tiếp với IDB đúng pin. [Bản ghi bằng chứng](../evidence/content/f6-event-trigger-and-reward-wire-re.json)
giữ hash, VA và cách kiểm lại. PCRoomBenefit is excluded by policy.

[#858](f6-f7-events-custommap-wire-flow-re.md) và [codec F6](../../rust/crates/kr-wire/src/kr00967/f6_events.rs)
đã ghi thứ tự đọc `553` và prefix `418`. Disassembly tách hai handler sảnh, khớp với
[đối chiếu F4](f4-inventory-cosmetics.md), và cho thấy đuôi `174` là danh sách cặp tọa độ
có bộ đếm. Các offset thân gói dưới đây tính từ trường đầu tiên handler đọc hoặc builder ghi.

| Chiều và opcode | Dispatcher → case (lệnh gọi) → handler |
|---|---|
| S→C `321` (`0x141`) | `0xE5D3A0` → `0xE5D9AE` (`0xE5D9B5`) → `0xE6AA90` |
| S→C `553` (`0x229`) | `0xE5D3A0` → `0xE5D99C` (`0xE5D9A3`) → `0xE69D80` |
| S→C `418` (`0x1A2`) | `0xD68C90` → `0xD6AF22` (`0xD6AF29`) → `0xD847C0` |
| S→C `419` (`0x1A3`) | `0xD68C90` → `0xD6AF34` (`0xD6AF3B`) → `0xD852C0` |

Các vị trí gọi jump table tương ứng với `321`, `553` và cặp `418/419` lần lượt là `0xE5D449`,
`0xE5D473` và `0xD68CF1`. Các selector bên dưới là trường trong thân gói.

## S→C `321` và C→S `174`

Tại `0xE6AAB8`, helper `0x136DB20` đọc hai `u8` ở offset thân `+0/+1` qua vtable reader
`+0x3C` và lưu thành hai dword ở struct tạm `+0/+4`. Tại `0xE6AAC8`, handler đọc
`u16 event_id` ở `+2` qua slot `+0x40`. Cổng tại `0xE6AADA–0xE6AB22` chỉ cho qua byte
đầu `0..=24` và event ID `0..=0x14E` (334). Cả hai phép so sánh auxiliary dùng dword đầu;
handler không kiểm một khoảng riêng cho byte thứ hai. Đây là cổng trước khi hỏi entity,
chưa phải danh sách ID có sự kiện.

Handler duyệt collection ở `CGameStage+0x6C68` và gọi entity vtable `+0x7C` tại `0xE6ABC8`,
truyền struct auxiliary, ID, packet đã đọc prefix, cặp tọa độ tạm (`i32` tại `+0/+4`)
và vector cặp offset. Khi một entity trả khác 0, client dựng `CSendPacket(174)` tại
`0xE6AC00` qua constructor `0x1164C10`; nếu không có entity chấp nhận thì handler không gửi.
Độ dài phần đọc tiếp phụ thuộc entity, chưa đo.

| Offset thân C→S `174` (`0xAE`) | Dữ liệu writer |
|---|---|
| `+0,+1` | Hai `u8` từ struct auxiliary, qua `0x136DB60` → vtable `+0x14`. |
| `+2,+4,+6` | `u16 event_id`, `u16 x`, `u16 y`; tọa độ lấy 16 bit thấp, ghi qua `0x14EBCF0`. |
| `+8` | `u16 pair_count`. `0xE101F0` ghi 0 trước, rồi ghi đè tại vị trí đã lưu nếu có map. |
| `+10` trở đi | `pair_count` cặp, mỗi cặp `u16 y_cell, u16 x_cell` qua vtable `+0x18`. |

`0xE101F0` lấy ô gốc bằng chia tọa độ cho 40, cộng các offset từ vector, lọc theo kích thước
map và ba lượt kiểm ô. Map pointer ở `world+0x1DF06C`; khi rỗng, writer giữ count 0.
`0xE25F60` lấy cursor ở `CSendPacket+0x44` trước khi ghi count. Lệnh `0xE10770` gọi slot
`+0x38` (`0x14EBD10`) để ghi đè count tại cursor cũ. Phần thân ghi `10+4×pair_count` byte;
không thấy ba trường `u32` như mô tả cũ. `0xE6AC9E` gọi helper gửi `0x1164D50`. Literal
`Request EventNpc RewardBox place` (`0x176B1B8`) được truyền vào `nullsub_3` ở `0xE6ACA8`;
đây là dấu vết debug, chưa có dialog hay ACK thưởng qua nhánh này.

## S→C `553`: thông báo LuckyEvent

`0xE69D80` đọc `u8 kind@+0, u16 value@+1, u8 phase@+3`. `phase == 1` chọn nhánh bắt đầu;
mọi giá trị khác chọn nhánh kết thúc. `kind == 1` chọn Lucci, `kind == 2` chọn EXP; các giá
trị khác không chọn khóa trong bảng. `0x50ACB0` dùng `value` để xây thông báo từ khóa.

| `kind` | Bắt đầu | Kết thúc |
|---|---|---|
| `1` | `LuckyEventStartMsg_Lucci` (`0x176B11C`) | `LuckyEventEndMsg_Lucci` (`0x176B188`) |
| `2` | `LuckyEventStartMsg_Exp` (`0x176B138`) | `LuckyEventEndMsg_Exp` (`0x176B1A0`) |

Nhánh bắt đầu gọi `0xBBDA00` tại `0xE69FEC` với `Etc/TreasureEventRainbowClover`
(`0x176B150`) và `Item/ItemRainbowClover` (`0x176B170`). Builder ghi các hằng 26, 500,
16, 71 vào object UI tại `+0x00,+0x04,+0x38,+0x3C`. Nhánh kết thúc chuyển chuỗi qua
`0xD45010` tại `0xE6A141`. Đây là thông báo và asset phía client; không thấy gửi C→S hay
ghi số dư Lucci, EXP hoặc inventory trực tiếp trong handler.

## S→C `418/419`: kết quả PowerUpKit và InstanceReward

Hai handler đều đọc `u8 group@+0, u16 status@+1, u32 key@+3` qua các slot `+0x3C/+0x40/+0x44`.
Cả hai tra catalog bằng `0x11E0E40(key)` trước khi xử lý status; thiếu record thì dừng.
Nhánh đọc đuôi lấy `u32 extra@+7` rồi chuỗi tại `+11`. Slot reader `+0x50` dẫn qua
`0x14EBA70` đến `0x14EBA90`: đọc `u16` độ dài, kiểm còn đủ byte, rồi giải mã đúng số
byte đó bằng helper tùy mode packet. Vì vậy phần nội dung chuỗi bắt đầu ở `+13`;
bảng mã văn bản và mode của frame thực tế chưa đo.

| `status` | `418` → `0xD847C0` | `419` → `0xD852C0` |
|---|---|---|
| `0` | `PowerUpKitFail` (`0x17661E4`) | `InstanceRewardFail` (`0x1766244`) |
| `1` | Đọc đuôi và xử lý record item. | Đọc đuôi và xử lý record item. |
| `2` | `PowerUpKitInvenFull` (`0x17661F4`) | `InstanceRewardInvenFail` (`0x1766258`) |
| `3` | `PowerUpKitUnlimitedFull` (`0x1766208`) | `InstanceRewardUnlimitedFull` (`0x1766270`) |
| `4` | Cùng nhánh đọc đuôi với `1`. | `InstanceRewardFull` (`0x176628C`) |
| `>4` | Cùng nhánh đọc đuôi với `1`. | Không đọc đuôi hay chọn khóa riêng. |

- `418`: Đọc đuôi tại `0xD84ADA/0xD84B0D`. Nhánh đọc đuôi gọi `0x6D7FC0(1)` trên
  `record+0x60`, đặt cờ ở `record+0x84` qua `0x55FD30`, rồi đọc lại `+0x60`. Nếu
  kết quả bằng 0, gọi `0x117E990` tại `0xD84BB6`. `extra` cũng là khóa tra catalog thứ
  hai; chỉ khi lookup này thành công mới đi tiếp tới các nhánh UI. `0xD97490` kiểm stage
  cho UI `0xADB3E0`. Nhánh có điều kiện `0x1184A40(0)` dùng `PurchaseItemBagByLevelUpTreasure`
  (`0x1766220`) với dialog `Etc/Dlg_Notice_Ret` và có lựa chọn mở `ItemBag` (`0x16F4504`).
- `419`: `0xD973A0` kiểm stage trước khi rẽ status. Đọc đuôi tại `0xD856BC/0xD856E8`.
  `0x621A20` đọc và giảm giá trị ở `record+0x60`, rồi handler đặt cờ ở `record+0x84`.
  Nếu kết quả giảm bằng 0, gọi `0x117E990` tại `0xD85785`. `extra` và chuỗi đi tới
  `0xA0F520`, helper lại tra catalog bằng `extra`. Các status `0,2,3,4` dựng
  `Etc/Dlg_Notice` (`Notice Dialog`) qua `0xC1B8F0`; `3,4` dùng thêm chuỗi ở
  `catalog_record+0x5C`.

Trong cả hai nhánh item, `0x11CFC80` chỉ chấp nhận `group ∈ {0,1}` và trả
`inventory_manager+0x24+group×0xEF88`; manager đến từ `0x52A4E0`. Lookup inventory
`0x11CFF80` phải có kết quả trước khi cập nhật record. `0x117E990` xử lý các collection
`+0x14/+0x20` và các slot `+0x2C+0x1260×j+0xC4×k` (`j=3..12, k=0..23`) của
inventory group. Đây là đường cập nhật item sẵn có trên client; không thấy setter Lucci
hoặc ACK C→S trực tiếp trong hai handler.

`unknown`: framing ngoài, giá trị thực của các trường phụ, entity và ID được dùng, văn bản
hiển thị, liên hệ nhân quả giữa `174` và bất kỳ reply thưởng nào, cũng như điều kiện cấp và
lưu thưởng phía server. Bước kiểm tiếp theo là đối chiếu IDB đúng pin, rồi dùng Wine cô lập
để ghi `321/174` với entity chấp nhận/từ chối và biên `0x14E/0x14F`, `24/25`; ghép
`553` start/end và status `418/419` với ảnh UI, thay đổi inventory và số dư quan sát được.
