# F4 B1: Nguồn record MyPage, thứ tự Stage20 và chuyển stage (p354)

Nguồn `kr_static`: KR 00967, image base `0x400000`. VA lấy từ PE `kr-full.exe` đọc chỉ;
[evidence](../evidence/content/f4-mypage-producer-and-stage20-check-re.json) giữ hash PE và digest IDB ghim.
Đối chiếu [p352](f4-shop20-and-mypage-reply-re.md), [cổng UI](f4-shop-mypage-entry-gates-re.md) và
[Start121](load-phase.md#start-reply). Không có capture mới.

## S→C 20: extra word đứng trước chuỗi bắt buộc

Case `0xD68DAC` gọi `0xD6E890` tại `0xD68DB3`. Các địa chỉ dưới đây là VA lệnh gọi reader, theo thứ tự:

| Điều kiện | Slot và VA gọi |
|---|---|
| Prefix | `+0x3C`: `D6E8BF/D6E8CF`; `+0x44`: `D6E8DF/D6E8EF/D6E8FF/D6E90F`. |
| `D95C30` tại `D6E996` | `+0x3C`: `D6E9B1`; `+0x44`: `D6E9C4/D6E9D4/D6E9E4/D6E9F4`; `+0x4C`: `D6EA0E`. |
| `CA4CE0` tại `D6EA9D`; `8C8270` tại `D6EAF6` | Lần lượt `+0x38/+0x44` tại `D6EAB4/D6EAC4` và `+0x3C` tại `D6EB0D`. |
| `844760` tại `D6EB33` | `+0x3C` tại `D6EB4A`; byte khác 0 thì thêm `+0x80` tại `D6EB73`. |
| Tiếp tục | `D6EBDA → D8CA80 → D8CB30 → D8CAB0` đọc count và từng phần tử qua `+0x44` tại `D8CACC/D8CB01`; tiếp theo `+0x44/+0x44/+0x3C/+0x44` tại `D6EC07/D6EC1A/D6EC2D/D6EC43`. |
| Guard `9C8DF0` lần 1 | `D6EC4E call 9C8DF0`, `D6EC56 test eax,eax`, `D6EC58 je D6EC8B`. Khi true: `D6EC62 mov eax,[edx+0x44]`, `D6EC65 call eax`, `D6EC67 mov [ebp-0x94],eax`; setter tại `D6EC85 → 119CC90`. |
| Đuôi bắt buộc | `D6ED10 mov edx,[ecx+0x50]`, gọi chuỗi tại `D6ED23`; blob `+0x5C` tại `D6ED6D`; count `+0x44` tại `D6ED9B`, từng blob `+0x5C` tại `D6EDF6`. |
| Guard `9C8DF0` lần 2 | `D6EE61 call 9C8DF0`, `D6EE6B je D6F013`; khi true, `+0x44` tại `D6EE8B` đọc số nhóm, `D6EEBF/D6EED2` đọc key/count, `D6EF11` đọc từng giá trị. |

`9C8DF0` truyền `0x59` cho `456AD0` tại `9C8E02/9C8E04`; helper trả 0 trong PE này.
Extra `u32` **đứng trước** `E_str`, đúng vị trí `extra_word` của
[`Stage20::decode`](../../rust/crates/kr-wire/src/kr00967/f4_shop_mypage.rs#L427), thiếu trong minimum của p352.
`D6ECC9 → 54BC30` chỉ chặn setter `119CB90` tại `D6ECF6`, không đọc thêm.
Bảng cũng ghi nhận list trước `D6EC07`; kiểm tra vị trí extra word không xác nhận toàn bộ Rust codec.

## MyPage: đã nối vtable phụ và reader của 702

Quét tất cả section PE có dữ liệu file: đích tương đối x86 và DWORD LE trùng VA; đối chiếu lệnh và RTTI.
Chỉ thấy direct call `DA2E0B → D3C260` và `D3C32D → D6BFF0`; không thấy direct call/jump vào
`DA2DD0`, hay direct jump vào hai consumer. PE gộp dữ liệu vtable vào `.priv`, không có `.rdata` riêng.
`1710CBC` và `1766D40` là slot `+0x0C` của vtable phụ `1710CB0` (`CLobbyStageWithSquareUI`)
và `1766D34` (`CLobbyStage`); cả hai có RTTI offset `0xEC`. Các pointer tới hai consumer nằm
trong evidence. Wrapper trừ `0xEC` tại `DA2DDC`, gọi virtual `+0x110` tại `DA2DFB` rồi
truyền nguyên record vào `D3C260`. Các nhánh tại `D3C2A1–D3C31F` hội tụ trước call `D3C32D`.

`D68C90` chọn `702` qua `[D6BFB8]=0xD2` và `[D6BCBC]=D6B470`; `D6B475` tải
`[vtable+0x268]`, `D6B488` gọi với packet. Bảng chính `1766A2C/17109A8/1716740`
(`CLobbyStage/CLobbyStageWithSquareUI/CLobbySquareStage`) cùng trỏ `D83F00`.
`CMyPageDialog` (`178475C`) và `CMyPageWnd` (`179B208`) không có slot code tại offset này.

`D83F09 → 704570` là guard; khi khác 0, `D83F23 → 9F4B20(pkt,1)`.
Nhánh `1` gọi `4C73D0` tại `9F4B94`: đọc count và list `u32` qua `+0x44`
tại `4C73EF/4C7419`, chèn vào container ở `4C742E`, rồi `9F4B9D → 9F4BB0` cập nhật
từ container. Cạnh này chưa nối tới producer MyPage. Case `201/548` của `D68C90`
vào fallback `D6B64C`; `69` vào `D2F670` như p352.

`D6C019/D6C0BB` tách `record+0x24` bằng 1 hoặc 2; `D6C158` bắt buộc `record+0x1C == 1`.
Nếu `6C97C0/850D20` tại `D6C17F/D6C18D` đều trả 0, `D6C1D2` gọi ctor `1093680`.
Caller gián tiếp qua interface phụ, nguồn gán hai trường record và ACK mở dialog vẫn **unknown**.

## S→C 121: vào Prepare; Shop dùng đích riêng

`125DD40` gọi stage virtual `+0xCC` tại `125DE9A`, đặt lại cursor tại `125DEA8`, rồi gọi
`125E540` tại `125DEB1`. Các guard: `125E54C → 7A0180` khác 0; `125E55C → 1220480`
kiểm mã local 72/73/74; reader `+0x40` gọi tại `125E574` và so opcode `0x79` tại `125E579`;
`125E581 → 125D170` đọc stage hiện hành, so 11 tại `125E586`. Không đọc trường thân để chọn đích.

`125E593 push 0xC`, `125E598 call 12562F0`; setter ghi đích vào ô của manager `+0x14`
qua `55FD30` tại `125636A` và đặt `+0x2C=1` tại `1256372`. `125E5A4 → 12562C0`
đọc lại ô `+0x14` qua `57A870` tại `12562CD/12562E1`; kết quả kiểm của `135E870`
ở giữa bị bỏ. `125E5A9 push eax` và `125E5AD call 125D190` do đó chuyển sang **12**.
Switch bỏ qua nếu đích bằng stage hiện hành (`125D1BA`); bảng tại `125DB7C/125DB44`
chọn 12 → `125D6D1 → 125E330` (nhánh tạo Prepare có ctor `DBFC30` tại `125E410`).
Gói được tua lại ở `125E5C9` và chuyển tiếp tại `125E5F2`.
Start121 của phòng đi `DC51F0 → DC5366 → DC7F30`, đọc dữ liệu trận, rồi đặt đích 13
(`DC936E push 0xD`, `DC9376 call 12562F0`). `1257210` truyền đích 1 lúc khởi tạo app.

Đích **14** dùng selector 6 (`[125DB89]=6`, `[125DB5C]=125D705`), gọi ctor Shop `106DF70`
tại `125D725` nếu cấp phát thành công. `D6F042 → 12562F0(14)` chỉ đặt chuyển stage chờ xử lý
khi intent đã là 14; `D6F05B` ghi lại intent, `D6F067` cập nhật manager Shop.
S→C 20 không trực tiếp dựng Shop. Cạnh 121 đã kiểm đặt đích 12, nên không dùng 121 làm ACK Shop.
Vòng lặp app gọi `179234C+0x14 → 1256650` tại `12574F3`; `1256676` so stage hiện hành với
đích chờ. Nếu khác, nhánh `1257505` nhảy tới `2052D0F`, ngoài vùng dữ liệu file của section.
Vòng lặp phát hiện đích 14 mà không đọc thêm gói; việc đi hết từ điểm nhảy đến ctor vẫn **unknown**.
