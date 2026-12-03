# Pha D4 — gói `pha-d-l10n-pack-v4`

`p488` đã dựng bộ tài nguyên đa ngôn ngữ cho client KR `00967` từ
`l10n-polish-95@bf45c3a` và lớp đồ họa `boom-re-l10n@9b9b068`. Bộ dựng truyền
đồng thời `images_review.csv`, `--en l10n/.cache/poptag-client`,
`--allow-shape-change` và toàn bộ `image-dir` vào `l10n_build.py`.

Kết quả tĩnh đạt: catalog `0 errors`, codec `selftest ok`, kiểm nối index và
entry đạt, giới hạn UI 949x đạt, atlas `FxStage/Game/ResultImg` đạt và preflight
với tài sản phát hành đạt. Sprite thay thế là `1.268` entry Việt và `1.254`
entry Anh; nguồn ảnh lần lượt có `1.068` và `1.184` file. Các skip được pin trong
`KNOWN_SKIPS`, gồm lỗi định dạng I16/alpha và bốn entry EN không có bản Bắc Mỹ.

`CA.exe` vi/en/ko giữ nguyên `TRIAL_EXE_PINS` hiện hành:
`cbef635d…c642c7bf`, `bff5e7c…bb791850`, `1ffc7e0…7bb1d29`. Cờ LAA COFF
`Characteristics` được kiểm trong bước dựng. `summary.json` tại run v4 là bản
ghi số liệu và hash đầy đủ; hai archive preflight chỉ là scratch đã dọn.

Wine đối chứng chạy dưới `.kr-wine-runtime.lock` với hai cặp `vi ↔ en` và
`vi ↔ ko`, dùng staging `shared`, `949x-*`, font và executable của v4. Cả hai
cặp vào Plaza, tạo phòng, hoàn tất trận `Tomb12`, về phòng và thoát sạch; mỗi
cặp ghi `unexpected_disconnects=0`, lỗi tải ảnh ngoài skip bằng `0`, crash bằng
`0`. Ảnh bảng kết quả đã mở kiểm trực quan, hiển thị `PERFECT!!` và `THUA!!`.
Ảnh chọn và summary gọn được giữ tại biên bản cục bộ `p488-wine-v4-verify`.

Giới hạn: lượt này dùng LAN giả lập và Wine được chấp nhận theo chỉ đạo môi
trường; không suy ra kiểm Internet thật hay Windows native mới. E6 và 3 archive
phát hành cuối vẫn thuộc `p489`.
