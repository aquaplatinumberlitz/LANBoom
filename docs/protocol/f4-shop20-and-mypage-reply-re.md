# F4 B1: Shop `S→C 20` và đường trả lời MyPage (p352)

Nguồn là KR 00967, image base `0x400000`. Các VA và nhánh dưới đây được đối chiếu tĩnh với code KR; digest IDB chuẩn của lane là `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Bản sao scratch hiện có đo được `ab960c78a366845a117d1f3abfbe6e0e9e92fbf3a3ce14fb103794e02a355e27`, vì vậy không dùng digest quan sát này để thay digest chuẩn trong provenance. Không có runtime capture.

## MyPage: dispatcher, consumer và giới hạn

`CLobbyStage::OnPacket` tại `0xD68C90` đọc opcode bằng virtual reader `+0x00`, trừ `2`, kiểm `<=0x2E9`, rồi dùng bảng byte `0xD6BCFC` và bảng đích `0xD6B974`. Các cạnh liên quan là:

| Opcode | Cạnh tĩnh | Kết luận |
|---:|---|---|
| `20` | `0xD68DAC → 0xD6E890` | Handler S→C 20, không phải ACK MyPage. |
| `69` | `0xD68EB1 → 0xD2F670` | Handler S→C 69; đọc dữ liệu hồ sơ. |
| `201` | selector `0xD6B64C` | Không có handler chuyên biệt trong dispatcher này. |
| `548` | selector `0xD6B64C` | Không có handler chuyên biệt trong dispatcher này. |
| `702` | selector `0xD6B470` | Chỉ là một vcall nội bộ tại vtable `+0x268`; không có payload/ACK ổn định để dùng làm contract. |

`0xDA2DD0` chỉ có một call trực tiếp đến `0xD3C260` tại `0xDA2E0B`. Wrapper này cập nhật callback stage qua vtable `+0x110`, sau đó chuyển record vào `0xD3C260`. `0xD3C260` xoá cờ `this+0x3E8C`, loại stage không thuộc khoảng `11..21` (các nhánh `0x125D170`), chặn theo `0x703970`, `0xD545B0`, `0x13BE950` và số phần tử ở `this+0x1558`, rồi gọi `0xD6BFF0(record)` tại `0xD3C32D`.

`0xD6BFF0` là consumer mở panel, không phải packet reader. Nó:

- loại record khi `record+0x24 == 1` hoặc `== 2` (`0xD6C016`, `0xD6C0B8`);
- chỉ đi tiếp khi `record+0x1C == 1` (`0xD6C155`);
- gọi `0x6C97C0` tại `0xD6C17F` và `0x850D20` tại `0xD6C18D`; cả hai phải trả `0`;
- lấy stage hiện hành, slot `record+0x20`, rồi dựng `CMyPageDialog` bằng ctor `0x1093680` tại `0xD6C1CC`; ctor đặt vtable `0x178475C` và dựng `CMyPageWnd` bằng `0x13186E0`;
- tiếp tục qua `0x10940E0/0x10940B0`, modal `0x14FD8C8`, và `0x1093D40`.

`0x6C97C0` chỉ đọc global `0x19D9910`; `0x850D20` chỉ đọc global `0x19DBC70`. Vì vậy điều kiện “bằng 0” là guard runtime, không phải byte có thể chọn trong packet. Không có incoming edge tĩnh từ `0xD68C90` case `201/548/702` đến `0xDA2DD0`; `0xD2F670` cũng không gọi `0xDA2DD0`. Do đó opcode ACK mở dialog và minimum payload trực tiếp làm record `+0x1C==1,+0x24∉{1,2}` vẫn **unknown**. Không được phát gói rỗng hoặc tự gán `69/201/548/702` là ACK mở panel.

### S→C 69

`0xD2F670` đọc theo thứ tự:

1. `u16` qua reader virtual `+0x40` (`0xD2F69C`);
2. `u8 count_a` qua `+0x3C` (`0xD2F6AF`);
3. `count_a` blob, mỗi blob qua `+0x5C` (`0xD2F743`), giới hạn vòng lặp record nội bộ `11`;
4. guard `0x7036F0` tại `0xD2F7CC` là true trong IDB (helper gọi `0x456AD0` trả `0`), nên đọc thêm `u8 count_b` (`0xD2F7E7`) và `count_b` blob qua `+0x5C`;
5. luôn đọc `u8 count_c` qua `+0x3C` (`0xD2F90A`) và `count_c` blob qua `+0x5C`.

Với cả ba count bằng `0`, prefix tối thiểu của **handler 69** là `u16, u8, u8, u8` (cộng mã opcode/framing bên ngoài). Đây chỉ là layout tối thiểu để handler 69 tiêu thụ payload; nó không mở `CMyPageDialog`.

## Shop: S→C 20, intent và stage

`0xD6E890` được gọi từ `0xD68DAC`. Prefix cố định là hai `u8` (`+0x3C`) rồi bốn `u32` (`+0x44`), theo thứ tự setter:

`0x13E2380(slot,value_a)`, `0x13E2440(slot,value_b)`, `0x13E4950(slot,remain_lucci)`, `0x13E4BC0(slot,value_d)`, `0x13E4A30(slot,value_e)`.

Sau prefix, guard `0xD95C30` tại `0xD6E996` là true trong IDB (`0x456AD0(0x4C)==0`), nên đọc `u8`, bốn `u32` và một encoded string (`+0x3C,+0x44,+0x50`). Sau đó các guard tĩnh `0xCA4CE0(0xD8)`, `0x8C8270(0xA5)`, `0x844760(0xCE)` và `0x9C8DF0(0x59)` đều theo cùng mẫu `0x456AD0==0`, nên các nhánh reader sau vẫn tồn tại. `0x844760` đọc một `u8`; chỉ khi byte đó khác `0` mới gọi vtable `+0x80` và sao chép 16 byte. `0x54BC30(0x9E)` chỉ đọc thêm record khi byte guard trước đó khác `0`.

Các đuôi luôn hiện diện trong thân hàm gồm: `u32`/`u32`/`u8`/`u32` guarded setters (`0x119CC90`, `0x119C9B0`, `0x119CAA0`, `0x119CB90`), một encoded string qua `+0x50`, một blob qua `+0x5C`, danh sách `u32 count` blob qua `+0x5C`, rồi block danh sách lồng nhau khi `0x9C8DF0` bật. Vì vậy minimum an toàn chỉ có thể ghi chính xác ở dạng symbolic reader layout; không có một số byte cố định nếu chưa pin encoding string/blob:

`2×E_u8 + 4×E_u32 + E_u8 + 4×E_u32 + E_str + E_u8 + E_u32 + E_u8 + E_u8 + E_u32×2 + E_u8 + E_u32 + E_str + E_blob + E_count(=0) + E_count_nested(=0)`.

Đặt các count bằng `0` và byte điều khiển blob bằng `0` tránh vòng lặp/blob tùy chọn, nhưng không loại bỏ các trường count và string/blob bắt buộc. Đây là payload sau opcode `20`; framing/mask của transport vẫn phải lấy từ reader KR, không tự sinh golden.

Sau toàn bộ reader, `0xD6E890` gọi getter `0x1243BC0` tại `0xD6F021`. Getter chỉ đọc `CFxContext+0x230` (`this+560`). Nếu bằng `14`, gọi `0x12562F0(14)` tại `0xD6F042`; sau đó luôn ghi lại `14` bằng `0x1243BA0` tại `0xD6F05B`, rồi `0x1037EA0 → 0x1037E80(1)` tại `0xD6F067`.

Nguồn ghi local của `+0x230` đã nối được: ctor context `0x123E450` (được cấp tại `0x1231C71`) gọi `0x56E710(14)` cho `this+0x230` tại `0x123E782–0x123E790`. Đây là khởi tạo local, không phải field đọc từ S→C 20. Writer wrapper `0x1243BA0` còn có caller `0xD73865`, là nhánh index âm/cancel của `0xD738F0`; nó ghi intent `14` trước khi trả lỗi. Không có chứng cứ `0x1037EF0` (S→C 297) ghi `+0x230`.

`0x12562F0` chỉ gọi `0x135E870(14)`, cập nhật object con `+0x14/+0x20`, phát `0x55FD30(14)` và đặt `+0x2C=1`; nó không tự gọi ctor Shop. CShopStageNew ctor `0x106DF70` chỉ được gọi tại `0x125D725` trong stage switch `0x125D190`; caller trực tiếp gồm `0x1257210` (đích `1`) và `0x125E5AD` (đường opcode `121`, stage hiện hành `11`, đích được lấy từ `0x12562C0`). Vtable Shop là `0x178337C`, dispatcher là `0x1072B10`. Việc server thực sự phát chuỗi `38/109 → 20 → ctor` vẫn `unknown` nếu không có capture runtime.
