# Pha D: kiểm trực quan và tương thích chéo ngôn ngữ trên Wine (`r46`)

[hồ sơ JSON](../evidence/content/r46-pha-d-cross-lang-vi-en-ko-wine.json) ghi hash
đầu vào, bản sao, ảnh và kết quả của `p483`. D1 giữ kết luận từ
[p482](pha-d-d1-d2-l10n-pack-integration.md). D2 còn lỗi sprite kết quả; D3
đã đo luồng chơi chéo nhưng còn giới hạn khi bật đồng thời hai probe.

## Cách đo

Hai cặp thật là `vi/en` và `vi/ko`, dùng chung tám `.idd`, mỗi vai dùng
`.idx` đúng ngôn ngữ và hai font Gulim `949x`. Bản `vi/en` còn dùng
các tệp chuỗi, cấu hình và phim của `p482`. Bản `ko` dùng dữ liệu rời
của nền Hàn. Wine chạy trong LAN giả lập cô lập, không có đường ra ngoài.
Server là bundle `f2f3-f4-probe-r47c` đã dùng ở [r45](r45-c4-plaza-square01-two-client-wine.md).

Các file `CA.exe` pin của `p482` được chép vào scratch trước rồi mới áp
các điều kiện tương thích của nền `r45`: UI mật khẩu cục bộ và giới hạn
đã đo, cờ khởi tạo bị lưu trong snapshot, thời gian chờ hữu hạn khi giá
trị gốc bằng 0, và các điều kiện đã biết của hook nhập liệu không có
trong bản offline. Client xác thực mật khẩu với DB qua companion TLS.
Đối chứng dùng nền `r45` đã gửi tiếp `9` và vào sảnh. Bản `p482` trước
khi phục hồi cờ snapshot nhận `4` thành công nhưng không gửi `9`.
Đây là lựa chọn tương thích cho bản sao (`emu_choice`); các file nguồn không đổi.

Minimap tắt theo `C4-PLAZA-ASSETS`: header PE ánh xạ VA `0x112AAB8` tới
file offset `0xD2AAB8` ở cả ba bản. Giữ giới hạn của
[CP406](../evidence/checkpoints/records/CP406.json). Các biên bản `inputs.json`
và `cleanup.json` giữ ảnh băm trước/sau và xác nhận xóa game, prefix, helper
cùng toàn bộ scratch. Lệnh và thư mục phát lại có trong hồ sơ JSON; dùng
hậu tố mới để giữ raw của lượt trước.

## Kết quả mạng và vòng đấu

`r46a-pha-d-vi-en-v5` và `r46b-pha-d-vi-ko-v3` đều đi từ Login qua
`CLobbyStage` và `Square01`, tới trận `Tomb12`, bảng điểm và phòng
sau trận. Mỗi lượt có **0 ngắt kết nối bất thường** trước khi dừng harness.
Kết quả SQLite là `complete/elimination`; hai người chơi đều `present`.

- Ở Plaza, cả hai phía gửi `653` và nhận `500`, chat qua `18 → 28 + 421`
  và rời Plaza qua `79/690/86 → 241 + 91`. Capture đã kiểm CRC và đối chiếu
  nguyên văn câu gửi có dấu Việt, câu Anh và câu Hàn ở các đầu nhận.
- Ở sảnh, chat qua `18 → 28` và whisper qua `22 → 25` đến người nhận cùng
  echo cho người gửi. Client tạo/vào phòng bằng `81 → 86` và `82 → 87`;
  tiêu đề Việt có dấu xuất hiện trên cả hai client. `91` mang tiêu đề
  trong danh sách phòng; `69` là danh sách người chơi.
- Hai client nhận kết quả `175`, chuyển qua `180/110` rồi thấy lại phòng.
  Bấm rời phòng sau đó mới gửi `86` và nhận `241`.

Hai lượt hoàn thành tắt `enable_b4_live_probe` và vẫn kiểm whisper hai
chiều. Hai đối chứng có bật cờ này (`r46a v4`, `r46b v2`) đã nhận
`69` chứa đủ hai người chơi và hiển thị danh sách ở cả hai đầu. Khi vào
Plaza với cờ này, client gửi thêm `67` trên luồng phụ trước `648`; luồng phụ
bị đóng và UI tự về sảnh. Trận tiếp theo vẫn hoàn tất. Chưa xác nhận
nguyên nhân client phát `67` hay nghiệm thu cấu hình bật cả hai probe.

## Soi trực quan

Đã mở bằng Pillow và soi Login, Lobby, Plaza, Room, Arena, Result cùng
ảnh về phòng của cả hai cặp. Login `vi` hiện “CHỌN MÁY CHỦ” và “MẬT KHẨU”;
`en` hiện “SELECT SERVER” và “PASSWORD”; nhãn Hàn và Hangul đọc được.
Nút tạo phòng, banner nhân vật, tên phòng và chữ chat có dấu hiển thị
đúng ở các mẫu đã soi. Không thấy viền alpha hoặc sai màu ở các sprite
Login và banner đã kiểm. Một số nút và ảnh hướng dẫn vẫn dùng chữ KR.

**D2 chưa đạt ở Result.** Hai ảnh cách nhau hai giây cho thấy dòng thua
của `vi` lẫn “HÒA” sau “THUA!”, và `en` cắt nhãn kế bên thành
“LOSE! DR”. Đối chứng `ko` ở cùng bảng điểm chỉ hiện “LOSE!!”.
Giải mã `FxStage/Game/ResultImg` cho thấy phần đầu ảnh con số 12 ở
`vi/en` đặt nhãn hòa sát nhãn thua; biên cắt cũ lấy sang nhãn kế bên.
Cần sửa cách đặt chữ theo ô atlas gốc, giữ kích thước và bảng frame,
rồi dựng lại gói, pin hash mới và soi lại bảng điểm. Không thay pack hoặc
binary phát hành trong `p483`.

Kết luận chỉ áp dụng cho các thao tác và ảnh đã đo trên Wine, không mở
rộng sang bản KR nguồn, bản gói phát hành chưa chỉnh, hoặc Internet thật.
