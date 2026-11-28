# B3: IDA RE loader FxMap lưới lớn và bounds viewport (KR 00967)

Phạm vi này nối [#823](f3-pve-large-grid-re.md) với câu hỏi loader/client cho các họ F3 có kích thước khác `15x13`, gồm cả `BigBattle` `19x17`. IDB chỉ đọc được sao sang scratch trước khi mở; SHA-256 là `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`, image base `0x400000`. Kết luận dưới đây là `kr_static/confirmed` trừ nơi ghi rõ `unknown` hoặc `candidate`; chưa có Wine multi-screen PvE probe.

## Loader FxMap và cấp phát theo kích thước

`CGamePlayMap` vtable `0x1769720` được khởi tạo bởi `0xEA1EE0`. Hai trường được đọc lặp lại từ context map là `width = this+11` và `height = this+14` (decompiler tại `0xEA1EE0`); mọi vòng duyệt đều dùng `row < height`, `column < width`. Chỉ số cell là `index = column + row*width`, qua `0xED1150`/`0xED1110` (mỗi phần tử con trỏ 4 byte). Một bảng per-cell khác đi qua `0xED1490(index)` với stride **584 byte**. Đây là stride bộ nhớ của object cell, không phải kích thước map cố định.

Sau header, loader chọn payload cell theo version: `0xEA1EE0` đặt con trỏ vào `2*width*height` hoặc `3*width*height` word-sized units, rồi gọi `0x118FC30(&cells, width*height, ...)`; phần copy/zero động dùng `0x1525420`/`0x1528E60`. Các lớp tile/object/overlay được gắn trong cùng vòng hàng-major; footprint width/height của tile được áp vào các index động, và cờ ray/ground/blocked ghi qua `0xEA4D90`, `0xEA4E40`, `0xEA5080`, `0xEA7C90`. Không có hằng số `195`, `15`, `13`, `19` hoặc nhánh riêng cho `15x13`/`19x17` trong đoạn loader này.

Với mỗi cell, client truyền pixel `(40*column, 40*row+39)` cho virtual tile initializer. Vì vậy map `20x20`, `33x29`, `40x10`, `67x10`, `100x10` và các cặp khác trong census #823 dùng cùng công thức; không có dấu hiệu alias về `STANDARD_SIZE` hay `BIG_BATTLE_SIZE`. Các ví dụ `57x19`, `33x33`, `49x29` trong yêu cầu B3 không có record kích thước tương ứng trong census JSON hiện hành, nên không được gắn nhãn map đã xác nhận; loader vẫn không có nhánh phụ thuộc kích thước. `0xE9F690`/`0xE9F6B0` lấy các container động; `0xEBA910` cũng tính đích dây chuyền bằng `row*width+column`.

`CPlayMap`/`CGamePlayMap` bounds render đã có anchor `0x176BFF0`/`0x1769720`: bốn trường `this[1924..1927]` được dùng làm nửa khoảng `[row_min,row_max)` và `[col_min,col_max)`. Trường `this[83]` và `this[84]` cộng vào vị trí render, là offset scroll/camera. Các đường update loại object ngoài bounds động; không thấy guard giới hạn 15×13 hoặc 19×17. Điều này chứng minh khả năng client-side multi-screen tĩnh, chưa chứng minh server hoặc Wine thực sự chấp nhận mọi họ.

## Coordinate width và các opcode được yêu cầu

* **S→C 582 (floor/terrain):** dispatcher `0xDC51F0→0xDC5378`, record reader `0x11ED590`. Record list đọc `u16 count`, sau đó mỗi record là `u32 index, u8 row, u8 column, u32 kind`. `row`/`column` là byte ở reader; index vẫn là u32. Đây là bằng chứng trực tiếp cho tọa độ ô của 582, không phải suy từ pixel.
* **C→S 118 (đặt bom):** client tạo record theo cell index động và writer `0xE2DF80` phát các trường row/column bằng primitive byte cùng serial/power/flags; object table được index theo `cell + width*row` trong `0xE2C0E0`. Điều này cho thấy đường đặt bom không nhúng `15x13`/`19x17`. Kiểu quyền/validator server và toàn bộ biến thể 118 vẫn cần capture.
* **S→C 159 (tạo bom):** reader `0xE5E8F0` lấy các trường đầu bằng `u8`, `u16`, rồi các trường owner/serial/row/column/power bằng byte/u32 theo packet vtable. Layout serializer đã pin trong `kr-wire`: `row:u8`, `column:u8`, `power:u8`, `id:u16`; body 39 byte cho biến thể thường. Không có hardcoded 15 hoặc 13 trong reader.
* **S→C 158 (nổ bom):** reader `0xE5F450` đọc count/ID và các trường điều khiển bằng byte/word; lookup ID qua `0xE14360`/`0xE1449C`, sau đó `0xE9E660` áp effect lên actor/bomb. Packet không mang width/height và không có check 15×13/19×17; bounds ô thuộc entity đã được tạo từ 159.
* **S→C 165 (pickup):** `0xE5D570→0xE63260` đọc `ok:u8, context:u8, slot:u8, row:u8, column:u8, index:u32, kind:u16, flag:u8`, xóa pending rồi lookup actor/item. Row/column là byte và được so với record item; không có giới hạn 15×13 trong consumer.
* **S→C 203 (monster/object spawn):** `0x115CB10` dispatch tới `0x115CBF0`, đọc `stage:u8`, `object_id:u16`, `owner_slot:u8`, `class_selector:i16`, rồi copy `raw[28]` qua `0x115CCB0`. Tọa độ nếu có nằm trong raw/object constructor; handler không áp `width==15`, `height==13`, `width==19` hoặc `height==17`. Việc selector/template nào là quái/boss và server spawn authority vẫn `unknown`; 203 là đường object chung.

Các byte-width trên phù hợp với census 65 họ/116 map lớn của #823. Chúng **không** đủ để kết luận mọi coordinate field phụ, script payload hoặc route khác luôn là `u8`; static pass không tìm thấy codec đầy đủ cho tất cả biến thể. `u8` vẫn bao phủ các kích thước đã pin (lớn nhất mỗi chiều trong census hiện tại là 100 và 51), nhưng đây là giới hạn suy luận client, không phải acceptance live.

## Tách biệt static client và live acceptance

`kr_static/confirmed`: loader cấp phát theo `width*height`; cell index hàng-major; per-cell stride 4-byte pointer và object stride 584; pixel pitch 40; bounds/camera động; 582/159/165 field row/column là byte; 203 có layout chung và không có check 15×13/19×17.

`unknown`: server có phục vụ toàn bộ 65 họ hay không; 118 admission/owner/capacity; 158 lookup/timeout trên map lớn; 203 template/AI/boss; camera clipping khi viewport đi qua nhiều màn; spawn/placement/drop hợp lệ ở các biên cực lớn; và việc hai client Wine giữ cùng scene. Chưa có probe Wine multi-screen PvE trong checkpoint này, nên không nâng các quan sát tĩnh thành `kr_runtime` hoặc gate tương thích.

Bước kiểm tối thiểu tiếp theo là một fixture hai client với một map lớn đã pin (ưu tiên một kích thước > `19x17`), capture 582 trước Start, 118→159→158, 165 pickup và 203 spawn, đồng thời ghi camera bounds/scroll ở mép trái/phải. Giữ raw/capture ngoài tracked docs; không sửa IDB nguồn.
