# Pha D — Ghép gói ngôn ngữ và kiểm tĩnh

`p482` hoàn tất đóng gói D1 và kiểm tĩnh D2 cho client KR `00967` đã vá.
[Hồ sơ đo](../evidence/content/pha-d-d1-d2-l10n-pack-integration.json) lưu số dòng catalog,
số sprite từng pack, giới hạn byte và SHA-256 của các đầu ra.

Nguồn Việt và Anh là `l10n-polish-95@4de7394`. Catalog Việt qua kiểm với 0 lỗi,
còn hai dòng ở trạng thái `review`. Catalog Anh không có bản dịch máy.
Công cụ dựng lớp ảnh dự phòng từ `boom-re-l10n@9b9b068`, gồm atlas đăng nhập
theo từng ngôn ngữ và các ảnh UI mà renderer có sẵn. Nếu bản bàn giao đã có
một entry, công cụ giữ nguyên bộ ảnh của entry đó, kể cả khi lớp dự phòng có thêm frame.
Banner `FxContents/CharacterSelect/S_Cha00` đã có ở cả hai bản bàn giao.
Bốn entry UI thiếu ở bản Việt dùng ảnh dự phòng của renderer Anh. Các ảnh nguồn
bị bộ dựng từ chối vì sai định dạng vẫn dùng entry KR.

Mỗi pack chung chứa nguyên tiền tố KR, tiếp theo là đuôi Việt rồi đuôi Anh.
Có tám pack chung, vì bản bàn giao có sprite thay ở cả `EmoTE` và `fx`
ngoài sáu pack còn lại. Index Hàn giữ nguyên từng byte. Index Việt và Anh được
dịch offset vào đúng đuôi; phần kiểm đọc lại đối chiếu entry nối với pack riêng,
giải mã và kiểm định dạng ảnh. `ClientData/ClientString` trong `FxDesktop`
là dữ liệu chữ, nên không được tính là sprite.

`UI_TEXT_LIMITS` đạt cho cả ba ngôn ngữ ở `csysstr.ssd` và `ClientString`:
sáu tên phòng không quá 22 byte và hai nhãn chat không quá 14 byte sau khi đọc
giá trị hiển thị. `OneClick_Back` trong gói chung giữ nguyên kích thước,
frame và alpha của KR. Bước đóng gói người chơi ghép thêm đúng ảnh Việt và Anh
đã duyệt theo pin hiện có; chỉ index của hai ngôn ngữ này trỏ vào đuôi thêm.

Bản `kr-full.exe` dùng làm tham chiếu có SHA-256 khác đầu vào của
`patch_wine_compare.py`. Bộ dựng dùng bản sao `CA-r2-stage-social.exe`
đã đo và khớp pin đầu vào để tạo `CA-r2-stage-social-cmp.exe`, rồi áp bản vá
`949x`. Bản Việt và Anh vá 39 chuỗi cứng qua 44 operand mỗi bản; bản Hàn
giữ chuỗi cứng KR. Cả ba bản `CA.exe` đều khớp pin phát hành mới.

Đã chạy qua hai lệnh build và preflight của `player_package.py` với
`--require-release-assets`, trên layout Linux và payload thật của lượt dựng.
Ba ảnh hướng dẫn O1 khớp từng byte với ảnh từng được lưu trong repo trước
`f04d367b`; bộ dựng vẫn kiểm cả kích thước và SHA-256 của từng ảnh.
Lượt này kiểm file, manifest và cấu hình offline; chưa mở launcher hay client.

Tái lập bằng `python3 tools/pha_d_build_l10n_pack.py --out "$PHAD_OUTPUT"`
với một thư mục mới dưới `local/runs` của checkout chung. Dùng `--dry-check`
để kiểm codec trên máy không có game. Đầu ra bàn giao giữ `shared/`, dữ liệu
rời ở `949x-vi/` và `949x-en/`, ba `CA.exe` và `summary.json`.
Các pack riêng, lớp ảnh tạm và gói preflight đã được dọn sau khi đo.

D3 thuộc `p483`: kiểm trực quan giao diện, sprite và chữ, rồi kiểm chéo
tiếng Việt, tiếng Anh và tiếng Hàn trên Wine.
