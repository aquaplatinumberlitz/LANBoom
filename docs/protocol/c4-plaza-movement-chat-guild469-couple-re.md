# P467 — Đuôi gói quảng trường, danh sách bang hội, cặp đôi và xếp hạng

Bổ sung các cạnh còn mở của [P465, C4](c2-c3-c4-room-solo-guild-plaza-wire-re.md#c4--quảng-trường-riêng) trên PE KR 00967 `kr-full.exe`, SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x400000`. Địa chỉ là VA. Sơ đồ đọc, ghi và định tuyến trong client là `kr_static/confirmed` trừ chỗ ghi khác. P467 chỉ dùng phân tích tĩnh; [record P467 lưu nguồn và cách tái lập](../evidence/content/c4-plaza-movement-chat-guild469-couple-re.json).

`str` và `blob` chỉ primitive gói tin; `str32` là chuỗi có độ dài `u32` bên trong blob đã giải mã. Các trường nhiều byte dưới đây theo thứ tự little endian sau giải mã. Xem [codec gói và accessory](f4-cosmetics-visual-projection-re.md#quy-ước-reader) để phân biệt blob với byte thô.

## Quảng trường riêng

### Đuôi actor của 496 và 498

`0x1132C30 → 0x1132C70` đọc một entry theo thứ tự sau. Nếu slot đã có actor, `0x1132CDE–0x1132D6F` hủy actor cũ, dọn slot và tạo actor thay thế rồi **nhập lại cùng reader ở `0x1132D70`**. Không có dạng entry ngắn cho slot trùng. Guard thiếu context ở đầu hàm có thể bỏ cả việc đọc entry.

```text
u16 square_slot, u32 player_id, blob profile,
u8 character, u8 character_variant, u16 x, u16 y, u8 actor_state,
CSlotAccessoryPacket,
blob extra,
u64 lookup_key,
u32 extension_count, blob extensions[extension_count]
```

Hai byte đầu sau profile vào packed appearance qua mask `0x1FFF` và `0x1F`, rồi tới `0x1241250/0x1241730`. Hai word tiếp theo là tọa độ, không phải packed appearance: `0x1133286–0x11332B9` chia từng word cho 40 để dựng actor. Byte cuối vào `0x1133960`.

- `0x113312A` đọc **blob outer**, `0x113315C` mới đọc `u8 present` từ inner. Cờ 0 cần inner `00`; không được bỏ cả blob hay thay bằng một byte outer. Cờ khác 0: `0x1375760 → 0x1376000` đọc tiếp `u8 selector,u8 count`, rồi `count × (i16,u8,u8,u32,u8,i16)` qua `0x13749F0`. Reader xóa bản ghi phụ trước, rồi áp dữ liệu qua `0x1242390`.
- `0x48D8D0` trả 1 trực tiếp trong PE này, nên tại `0x1133366` client luôn đọc `u64 lookup_key`. Hai nửa đi vào `0x13BF590`; đây là khóa tra cứu, chưa xác nhận nguồn cấp khóa hay giá trị mặc định của server. Nhánh lookup bằng tên nằm sau guard trả 0 và không phải layout của PE này.
- `0x11335B4` đọc dword đếm và so bằng nhánh signed `jge`. Mỗi lượt luôn đọc một blob outer tại `0x1133604`. Inner bắt đầu `u8 kind`; kind 1 đọc `u16 value`, nếu value lớn hơn 0 mới đọc thêm `u32`, rồi gọi `0x1126420` và tùy value gọi `0x1125DD0`. Không thấy đọc thêm từ gói sau vòng lặp. Đuôi tối thiểu về cấu trúc là `blob(inner=00), u64 lookup_key, u32(0)`.
- `496/498` **không đọc pet** qua `0x1405920`. Pet nằm ở delta `503`: sau accessory và **cùng** blob extra, nếu `0x703970` bật, đọc `u8 pet_present` qua virtual `+0x38`. Cờ 1 đọc `blob pet` ở `0x112F89B → 0x1405920`; cờ 0 đi nhánh xóa ở `0x112F990`. `0x703970` còn kiểm feature `0x2F`, nên chỉ thêm cờ khi đúng gate client. Dùng [layout inner của pet](f4-mypage-equip-519-and-pet-428-re.md) cho blob này, không gắn blob pet vào cuối entry spawn.

### Kết nối, chuyển động và trạng thái

**535 và 103 làm hai việc khác nhau.** `535` thành công lưu tuyến quảng trường qua `0xDA2A4A → 0x13AEB20` rồi `0xDA2B11 → 0x13AD9B0 → 0x13AED40` dựng đối tượng TCP mới `0x115B840`. Khi vào từ kênh chính, manager giữ kênh chính ở `+0x48` và lưu socket mới ở `+0x4C`, cập nhật con trỏ gửi hiện hành `+0x3C`. Đường mở socket là `vtable+0x14 → 0x115BE00 → 0x14F4870`; socket mặc định dùng tham số `(2,1,0)` tại `0x14F4A0F`. Sau khi thiết lập thành công, `0x13AE740` dựng **C→S 6** tại `0x13AE944` trên tuyến hiện hành. Đây là cạnh xác thực trên kết nối phụ; không suy thân 6 giống một ACK rỗng.

`0x13AED40` gọi `htonl` trên địa chỉ và `htons` trên cổng trước khi mở socket. Giá trị địa chỉ trong trường `u32` của `535` là giá trị số IPv4 theo thứ tự byte mạng, trước lớp mã hóa trường.

`103(20)` đi `0xD68C90 → 0xD69381 → 0xD75700`, đặt đích 20 bằng `0x12562F0` rồi gửi `649` qua con trỏ TCP hiện hành. Hàm nhận 103 không mở socket, không đổi con trỏ tuyến và không kiểm socket phụ. Do đó client có cả đường mở TCP thứ hai và đường chuyển stage tại chỗ; **socket nhận 103 và thứ tự server gốc phát 535/103 vẫn chưa được quan sát**. Đừng suy 103 luôn đến trên kênh chính chỉ vì nó nằm trong dispatcher chung.

Nút Quay lại gọi `0xBEA7C0 → CSquareStage::0x112E4F0`. Handler chỉ gọi `0x1256000(0)` khi cờ tại bộ điều khiển stage `+0x68` đã bật. **S→C 78** qua `0xD68D7D → 0xD6CCB0` bật cờ và gửi **C→S 89** rỗng, có thể kèm **9** (hai `u32`) hoặc **638** rỗng theo cờ client. Reader ở `0x12B36C0` đọc số dòng `u32`, rồi từng dòng `u32,str,u8`. Rust gửi bảng rỗng trên luồng Square sau `103(20)`; đây là lựa chọn tương thích.

Capture Wine trả `89,638,641` rỗng trên Square. Khi nút Quay lại chạy, client khôi phục socket chính, gửi `79` (hai `u8` là 1 và 5) trước `690` với selector 0. Rust chỉ nhận thông báo `79` một lần sau khi cấp endpoint Square thành công. Socket phụ có thể đóng trước `690`; server tương thích vẫn nhận `690` muộn và trả `241` khi socket chính ACK stage 11 bằng `86`.

| Gói | Giá trị và vị trí dùng |
|---|---|
| **C→S 653** | Writer `0x1128C7C` trong `CSquareStage` ghi hai `u32`: `slot | (action << 16)` và `x | (y << 16)`. Wine gửi thông báo này ngay sau ACK `648`, khi đứng yên và khi di chuyển bằng phím. Server tương thích kiểm tra slot của kết nối, bỏ qua bản lặp và chuyển thay đổi qua `S→C 500`. |
| **C→S 654** | Hai hook `CSquareStage` vtable `+0x344/+0x348 → 0x1132560/0x1132740` ghi `u16 slot,u16 action,u16 x,u16 y`. Ba word lấy từ command actor `+0x38/+0x44/+0x50`; lệnh loại 3 dùng chính ba tham số đó để cập nhật actor local qua `0xB48100`. Hook đầu lấy slot qua `0x1240B00`, hook sau ghi slot 0 và có đường lọc lệnh trùng qua `0x1352BB0`. Đây là writer lệnh chuyển động, chưa có căn cứ coi là bộ phát định kỳ. |
| **S→C 500** | `u16 count`, rồi `count × (i16 slot,i16 action,i16 x,i16 y)` dưới dạng từng block raw 8 byte. `0x112F2C4–0x112F2E5` tách có dấu và gọi `0xB4E6F0(action,x,y)`. Consumer cập nhật tọa độ đích `actor+0x7BC/+0x7C8`; `0xB4EC00` còn diễn giải action để chọn hướng cho một số dải giá trị. Entry vẫn được đọc hết nếu không tìm thấy actor; actor local bị bỏ qua bởi guard ở `0x112F2BC`. |
| **S→C 501** | `u16 slot,u16 action,u16 x,u16 y,u8 override`; override khác 0 đọc thêm `u8 actor_state`, thay action bằng giá trị hiện hành của actor và gọi `0xB48220`. Sau đó chuẩn hóa action bằng `0x1352D60` và đưa `action,x,y,0` tới `0xB48100`. Nếu override bằng 0, guard actor local có thể bỏ việc áp lệnh. Không được nối thêm byte khi override bằng 0. |
| **C→S 655 và S→C 502** | Cả hai có thân `u16 slot,u8 state`. Click tại `0x112D213` áp state local qua `0x1133710` rồi đánh dấu chờ; `0x112AE94` chỉ gửi 655 sau hơn 1.500 ms, sau đó xóa cờ chờ. Reader 502 gọi cùng `0x1133710` ở `0x112F4D7` trên actor remote; helper thay 5 bit thấp của packed state rồi áp lại ngoại hình. Đây là đường state, không mang tọa độ. |

`0x112C8A0` chuyển sự kiện phím vào context actor qua virtual `+0x24` ở `0x112CD3D`; `0x112CF50` có nhánh chuột chỉnh state ở trên. Writer 654 và 655 gọi `0x1164D50 → 0x13ADD10 → [manager+0x3C].vtable+0x40 → 0x14EF650`: đây là tuyến TCP hiện hành, không phải UDP. `CLobbySquareStage` cũng có writer 654/655 riêng. Reader 500 ở `0x830520 → 0x825580` dùng cùng bốn word nhưng lưu action và tọa độ vào cơ chế cập nhật riêng; 501 ở `0x830640` dùng cùng primitive và setter. Ghép **654 → 500/501** và **655 → 502** là ứng viên tương thích cho relay; PE client chỉ chứng minh hai đầu, chưa chứng minh server gốc chọn 500 hay 501, gom bao nhiêu dòng hoặc phát lúc nào.

### Dòng chat và bong bóng

`0x112C8A0` dùng đường nhập chat chung `0xD3AE50`. Khi tab công khai có selector 1, submit `0xD39C60 → 0xD4B5B0` ở nhánh game packet dựng **C→S 18, `str text`** tại `0xD4B7B4–0xD4B7CB`, qua TCP tại `0xD4B8C3 → 0x13ADD60`. Có nhánh CHOCO thay thế; không dùng layout flag/count từ VN. Hai Square stage nhận **S→C 28, `str line,u8 style`** qua `0x112C617/0x82AAAD → 0xD3B6F0 → 0xD41DF0`. Style 0 là đường in dòng nguyên văn. Đây cũng là cặp đã có đối chứng [chat sảnh và phòng](lobby-profile.md#rust-patched-room-chat), chưa có đối chứng chạy cho riêng 2 client trong quảng trường.

**S→C 421** là reader bong bóng của cả hai stage: `0x112C5CF → 0x1131CF0` và `0x82A811 → 0x833870`. Thân thường là `str line,u8 tint_flag,u8 aux,u8 force`. Nếu guard `0x54BC90` bật, line đúng bằng `//` và còn thân, reader đọc chuỗi thứ hai ngay sau marker qua virtual `+0x50`, trước ba byte. Byte đầu chọn màu, byte thứ hai được đọc và bỏ, byte thứ ba khác 0 cho phép đi tiếp khi predicate actor `0xB52CD0` trả 0. Với dạng một tên, chuỗi `tên : nội dung` đủ để `0x11350F0` lấy tên trước `" :"` và phần nội dung sau dấu phân cách. Reader tra actor theo tên qua `0xE12E80` và gọi bộ vẽ `0xB6B700` tại `0x1132164/0x833CB3` nếu qua các bộ lọc. Ghép **18 → 421** để hiện bong bóng là `candidate`; chưa có bằng chứng server gốc phát 421 cùng 28 hay thay 28. Cần đối chứng cả khung chữ và bong bóng để chọn cách relay mà không nhân đôi tin.

`0x1134F30` chỉ tra actor và ghi cờ `actor+0x31FC` qua `0x1125F10`; caller ở `0x1134032/0x1134098` thuộc đường UI theo tên, không đọc gói chat. **643/644** của `CLobbySquareStage` đi đường nạp ngữ cảnh khu như P465/P292; chúng không thay các reader chat trên.

**Đo vòng đời Wine r45-c4-plaza-v17.** Hai client vào `Square01` qua `!square`, nhận vị trí người kia và chat, thoát về sảnh qua `79/690/86 → 241/91`, rồi hoàn tất trận `Tomb12`. Lượt này tắt minimap trên bản sao client do lỗi đọc con trỏ null ở `0x112BCC4`; không suy nó chứng minh giao diện minimap. Xem [checkpoint CP406](../evidence/checkpoints/records/CP406.json).

## Bang hội

**618 lập bang.** Tại `0x10C5415–0x10C54CE`, thân chính xác là `str local_name,str guild_name,str password,str reserved_empty,str introduction,u32 minimum_level`. Form lấy tên từ `+0x104`, mật khẩu từ `+0x124`, giới thiệu từ `+0x184`. `0x10C5234` dựng chuỗi rỗng ở local `-0x18C`, và không ghi lại trước lần serialize thứ tư. Trường nhập lại mật khẩu ở `+0x144` chỉ phục vụ kiểm cục bộ, không phải chuỗi thứ tư. Dword lấy bằng parse số từ ô `+0x164`, ép giá trị âm về 0 và chặn trên bằng `0x1396FF0`.

Tên bang phải có độ dài byte ít nhất 6 tại `0x10C493A` và qua `0x1399C80`; giới thiệu qua lọc `0x137B820`. UI có nhãn giới hạn 24 và 150 ký tự, không dùng các nhãn đó như chứng cứ cho độ dài byte tối đa của server. Gate cấu hình `0xBFAA80` và lựa chọn form bằng 4 mới yêu cầu hai ô mật khẩu giống nhau và không rỗng tại `0x10C5028–0x10C521F`. Đường lập bang còn kiểm xác nhận, level bản thân, ngưỡng level cấu hình, và 300.000 Lucci (`0x10C4E2C`) trên nhánh kiểm thông thường. Đây là cổng client, chưa phải chính sách server gốc.

**469 là phiếu chi tiết, không có danh sách dòng.** Cả `0x10C0AA1` và `0xD6A357` gọi `0x10D1F40` khi dialog tồn tại. Thân đầy đủ:

```text
u32 guild_key, str guild_name, str master_name, str introduction,
u8 is_public, u32 member_total, u16 minimum_level, str creation_date_text,
u32 aux_a, u16 guild_grade, u32 aux_b, u32 member_capacity
```

Sau `0x10D2166` không còn read nào. `0x10D28C0` copy record vào dialog; `0x10D1AEB` dùng grade, `0x10D1B92–0x10D1BE3` định dạng số thành viên và sức chứa, `0x10D1C2D` chọn công khai/riêng. Chuỗi giới thiệu vào vùng văn bản tại `0x10D2206`. `aux_a/aux_b` giữ theo đúng thứ tự; chưa có tên nghiệp vụ chắc chắn. `member_total` là số hiển thị, không phải count để đọc thêm byte. Gửi 469 cho cửa sổ chi tiết của 626; không nhét row vào gói này.

**Tab thành viên.** Dispatcher Bang hội `0x10D8510` dùng `opcode-457`, bảng byte `0x10D8894` và bảng nhảy `0x10D885C`. Đường nhận vào đây qua `0x1321256` khi gate `0x7036B0` bật. Khi mở giao diện Bang hội, `0x10D81C0` dựng **C→S 611, `u8 local_index,u32 guild_key`** tại `0x10D8268`. Khóa từ `0x13B0D10` cũng được gắn vào tab thành viên tại `0x10D8320 → 0x10D4441`, nên 620 và 621 lấy cùng khóa. Hai codec của tab thành viên là:

| Tác vụ | Request | Reply |
|---|---|---|
| Tải trang hoặc làm mới | **621**, `u32 guild_key,u32 page_index,u32 page_size`; writer `0x10D6126` luôn ghi size 10. `0x10D6245` ghi chỉ số từ dải nút trang cộng vị trí nút; không phải offset dòng. | **464 → 0x10D85E1 → 0x10D8EC0 → 0x10D5B80**: `u16 count, row[count]`. Không có tổng số sau các row. |
| Tìm tên thành viên | **620**, `u32 guild_key,str query` tại `0x10D6491`; ô tìm phải dài ít nhất 4 theo `0x122DCC0`. | **460 → 0x10D85AB → 0x10D93F0 → 0x10D5DB0**: `i16 count, row[count]` cho count không âm. Count 0 báo `NoSearchResult`. Sau khi xử lý kết quả, client có thể gọi lại đường tải trang `0x10D6190`. |

Hai reader dùng đúng một row: `str name,u32 permission,str aux_text,u32 guild_points,u8 aux_flag,str last_connection_text`. Các điểm đọc của 464 là `0x10D5C07/41/5E/98/A8/C5`; của 460 là `0x10D5ED4,0x10D5F0E/2B/65/78/98`. `0x10D4FBA` dựng cột quyền (giá trị `-1` hiện `BannedUser`; 0..3 tra bảng), `0x10D50FC` định dạng điểm, `0x10D51C1` dùng chuỗi ngày kết nối cuối. Không có guard cắt bớt các trường row khi quyền bằng `-1`. Hai trường `aux` cần serialize đủ; chưa xác nhận ý nghĩa nghiệp vụ. Gói tổng quan tương ứng là `458 → 0x10D8EF0`; nhánh `u32 header,u8 present(0)` là nhánh không có hồ sơ. Với `present != 0` thì tiếp theo là `u32,str,str,u8,str,u32,u16,str,u32,u8,u16,3*u32,str,u32` ở `0x10D8F4F–0x10D91B6`. Đây là record tổng quan của bang đang tham gia; không thay bằng 469. Dword tại `0x10D9065` dùng để tính số trang theo 10 dòng ở `0x10D92E6 → 0x10D6040`. Các trường riêng còn lại của 458 giữ tên theo thứ tự đọc.

**474 lời mời.** Thân `str inviter_name,str guild_name,u32 guild_key,u32 guild_aux_key,str invitee_name`. Hai chuỗi đầu vào câu `ReceiveGuildInvite` ở `0xD76B97`. Ở nhánh nhận, `0xD76C4A` tìm local index theo chuỗi thứ năm bằng `0x13B14C0`; `0xD76C64` chuyển hai dword theo thứ tự vào `0x10D15F0(guild_key,guild_aux_key,local_index)`. Dword thứ hai được lưu `dialog+0xA00` và đi vào lookup ảnh ở `0x10D1763`; chưa khóa enum hoặc định dạng của khóa ảnh. Đường gửi 630 lấy dword thứ hai từ `0x13B0D60` của người mời. Phản hồi 633 ghi `u8 accepted,str invitee_name,str inviter_name`, kể cả khi client tự từ chối. Cần giữ cả hai tên để nối đúng lời mời đang chờ; PE không quy định cách server lưu hay hủy lời mời.

## Cặp đôi

Luồng thường đi qua bộ quản lý từ `0x5957F0`. `local_index` là chỉ số người chơi cục bộ trên một client. Các cờ `bool` dưới đây chiếm một byte.

| Cạnh | Codec phía client và tác dụng |
|---|---|
| **C→S 551**, cầu hôn có vật phẩm | `0x108D60C → 0x128BBE0 → 0x128DB70`; thân `u8 local_index,u32 ring_key,str target,str message,bool has_extra,[str extra]`. Đây là đường xác nhận trong dialog cầu hôn. Writer liền kề **550** ở `0x128DAB0` ghi cùng dạng nhưng thiếu dword ring key; chưa xác nhận caller cho nút thường ở build này. |
| **S→C 280**, lời cầu hôn đến | `0xD6A14E → 0x128CC20`: `u8 local_index,str proposer,str message,u8 ring_selector,bool has_extra,[str extra]`. Lưu hai chuỗi và selector vào record lời mời; `0x128EAB0` mở dialog nếu stage cho phép. |
| **C→S 553**, trả lời | `0x1292900 → 0x128D9D0`: `u8 local_index,u8 accepted,bool has_extra,[str extra]`. Cổng chặn tự gửi từ chối qua cùng writer tại `0x128CD43`. |
| **S→C 281/282**, kết quả | `281 → 0x128CE90`: `u8 local_index,u8 result,str partner,str message`; chỉ result `0x11` đọc thêm `u8 grade`, đặt tier/name/message rồi gọi `0x128EF20`. `282 → 0x128CB00`: `u8 local_index,u8 result,str text`; result 2 gọi `0x1289EF0` xóa trạng thái. Hai reader có nhánh thông báo lỗi; không dùng result 0 làm thành công mặc định. |
| **S→C 279**, ảnh chiếu trạng thái | `0x128C850` đọc `u8 count`, với mỗi local index đọc `u8 state`; nếu khác 0 thêm `u8 grade,str partner`, sau đó **luôn** đọc `u16 notice`, nếu notice > 0 thêm `str notice_text`. State và grade được chiếu qua `0x13E5590/0x13E5550`; grade được kẹp vào 1..30 khi có cặp. Giá trị state 2 gọi đường thông báo rời cặp. Count theo số record local, không phải số người trong phòng. |
| **C→S 559 / S→C 284**, chia tay | `ProposeBreakCoupleConfirm → 0x128B470` gửi `u8 local_index`. `284 → 0x128D120` đọc đúng `u8 local_index`, hiện `LeaveCouple` và xóa partner, state, grade qua `0x1289EF0`. |
| **S→C 257 / C→S 552**, đặt tên nhẫn | `0xD6A19E → 0x128D3C0` đọc `u8 local_index,u8 selector,str text_a,str text_b`; thực hiện dialog đặt hoặc nâng tên nhẫn. Nếu qua `0x128F180`, `0x128DC40` gửi `u8 local_index,u8 selector,str text_a,str ring_name`. Không dùng 257 làm thông báo chấp nhận cầu hôn. |
| **S→C 640 / C→S 556**, vật phẩm cặp đôi | `0xD88830` đọc `u8 local_index,u32 inventory_key,u32 token,str text`. Tra vật phẩm trong inventory local qua `0x12C0630/0x12BB900`; nếu qua lookup và dialog, `0xD88AF0` ghi 556 `u8 local_index,u32 resolved_item_key,u32 token`. Dword cuối phản chiếu dword thứ hai của 640. |
| **S→C 273**, dữ liệu inventory | Bảng chung đưa 273 tới `0xD693E9 → 0xD72FD0`. Prefix `u8,u32`; handler gọi `0x12BB330` cho từng inventory local, với record raw 48 byte trong blob. `0xD87250` được gọi trong đường cập nhật UI sau đó; nó tra `CoupleDays.luc` trong inventory, không tự đọc thân 273. Không dùng opcode này làm ACK của 551/553. |

**Couple Days là sự kiện khác.** Nút mời `0x583530` gửi **670** dạng `u32(0),blob(str32 target)`. Nút trả lời `0x583E80` gửi `u32(1),blob(u8 reserved_zero,u32 answer,str32 peer)`; `0xD0295B` còn gửi `u32(2)` không có blob. **S→C 674** tại `0xD7FA60` đọc `u32 kind`: 3 đọc `blob(str32 inviter)` rồi mở dialog Respond, 4 đọc `blob(u32 result)` rồi dựng thông báo `CoupleDaysResult_`; nhánh ngoài các giá trị đó không đọc blob trong handler này. Vai trò C→S 674 ở các writer sự kiện khác không suy từ S→C 674. Phần client cho phép nối lời mời và kết quả; giá trị ring key, tier, quyền chấp nhận và lịch phát gói cho hai peer vẫn thuộc server.

## Xếp hạng

Đường xác nhận được là xếp hạng của **UXMatching**: `0x9EB687` dựng `UXMatching/Bt_rank` với tên `Button Match WebPage`, mã nút `0x106B`. Bảng `0x9EC298` nối mã đó tới `0x9EC209 → 0x9EF1C0`, lấy chuỗi `UXMatching_WebRankURL`, gọi `0xD7EB70` và mở URL trong trình duyệt. Cạnh mở này không có request/reply trên socket game. Chuỗi `Rank` ở `0x81C90A` được dùng để dựng nhãn của danh sách trong Lobby, không chứng minh có một màn xếp hạng chính trên cùng opcode.

Chưa định danh một nút xếp hạng **chung** ngoài UXMatching và chưa chứng minh cặp C→S/S→C cho nút đó. Bước tối thiểu để chốt là xác định asset và mã sự kiện của đúng nút trong Lobby, rồi lần tới writer hoặc helper mở URL. Các cạnh còn mở của quảng trường cần một lần đối chứng hai client cô lập, phân biệt hai socket, chỉ gửi một thao tác chuyển động, một tin công khai và một lần mở tab thành viên. Không có bằng chứng đó trong P467.
