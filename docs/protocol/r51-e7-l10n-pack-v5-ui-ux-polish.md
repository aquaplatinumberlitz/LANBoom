# Nghiệm thu E7: Gói `pha-d-l10n-pack-v5`, hoàn thiện UI/UX đa ngôn ngữ và bộ 3 archive `v1.0.0-e7` (`r51`)

## Phạm vi và 3 archive phát hành (`kre-release-bundle-v2`, phiên bản `v1.0.0-e7`)

Tiếp nối [`r49`](r49-pha-d-l10n-pack-v4.md) và [`r50`](r50-e6-gui-installer-3-archives.md), đợt `E7` (`p492`) tích hợp trọn gói chỉnh sửa hiển thị UI/UX và bản địa hóa **`pha-d-l10n-pack-v5`** cùng sửa lỗi Siêu thị / quay về Sảnh của Phòng riêng `O1`, đóng mới bộ **3 archive phát hành cuối** (`release-bundle-v3`, manifest gói người chơi `0d6b7012d9015535f797f54096b869d10ce63213030a34f3dde295b23abebf4a`):

| File | Nền tảng | Vai trò | Kích thước (bytes) | SHA-256 |
|---|---|---|---|---|
| `LANBoom-Windows-Setup.zip` | Windows | Client + tùy chọn `BoomServer` | `1195023645` | `93f99ce5f0cf9d2726e5f42a4d8ac2ac69601166444efb66984382d8b889a74b` |
| `LANBoom-Linux.tar.gz` | Linux | Client portable (kèm Wine 10.20) | `1214411639` | `977582a174a5a621f3097b52cfbc206e747485d7ec73528170de6a4ccceb6a49` |
| `BoomServer-Linux.tar.gz` | Linux | Server S1 độc lập | `35556179` | `41a27645ca1788592752c9a801208c19a5a741059655f3ea175032af0b3276cc` |

- `release-manifest.json`: `756` bytes (`6787086bea6b38fc69e25c44be30f07a1c64456fa476b95aeb5e821800263504`).
- `SHA256SUMS.txt`: `269` bytes (`516f56350e236195d125e4ad6f46818185ec98ec7f7b9b8da18fd046593c2888`).
- `tools/release_bundle.py --verify-dir`, `tools/verify_e4_clean_delivery.py --verify-release-dir` và `--dry-fixture` đều trả `status = passed` (kiểm giải nén đường dẫn Unicode tiếng Việt, quyền `0400` của `friends-economy.json`, `0755` của Wine portable 10.20, đầy đủ icon/desktop template và `LANBoom-Setup.exe` `20597910` bytes `c62789c0...`).

## Các hạng mục sửa lỗi UI/UX & Bản địa hóa trong `pha-d-l10n-pack-v5`

1. **Chuẩn hóa chuỗi hiển thị & cổng kiểm tự động (`tools/l10n_v5_overrides.json`, `tools/l10n_ui_linter.py`):**
   - Loại bỏ toàn bộ chuỗi tiếng Việt bị giãn khoảng trắng kiểu Hàn (`C  ấp`, `V ÀNG`, `Đ ộ khó`…) và thu gọn nhãn dài tràn khung tại Phòng thường, Phòng Quái vật (`02-room-monster`), Phòng Hiệp lực (`02-room-coop`: `Cấp`, `Độ khó`, `Phổ biến`), Hộp chọn Map (`Map gốc` / `Map sáng tạo`), Trang Cá nhân (`Giới thiệu`, `Thắng`, `Cao thủ`), Sảnh chờ (`[Tất cả]`) và bộ lọc Siêu thị.
   - Bổ sung khóa thiếu `ThemeDefault` và họ thoại thú cưng `Pet_Say_*`; cổng `l10n_ui_linter.py` chạy bắt buộc trong bước dựng pack với `0` nhãn giãn chữ và `0` tràn khung trên `27` ô UI trọng yếu (`vi` + `en`).
2. **Đồ họa Sprite đồng bộ (`tools/l10n_v5_sprites.py`):**
   - Render và ghép tự động `41` file sprite tiếng Việt và `29` file sprite tiếng Anh từ nguồn gốc không phụ thuộc bản dựng cũ; nâng tổng sprite thay thế lên `1.287` entry Việt và `1.274` entry Anh, đồng thời giảm `KNOWN_SKIPS` của tiếng Anh từ `6` xuống còn `2` entry định dạng đặc thù.
   - Nâng độ tương phản nút máy chủ `HAPPY` (`LO_SerHa`), đồng bộ thanh 4 tab nhân vật phòng chờ thành `TẤT CẢ | THƯỜNG | CAO CẤP | SIÊU CẤP` (`ALL | BASIC | PREMIUM | SUPER`), Việt/Anh hóa nền và huy hiệu Siêu thị (`ShopMainBG` giữ nguyên kênh alpha gốc, `S_IcoInfo` bảo toàn dãy chữ số gốc `0..9` kèm nhãn đơn vị pixel-art) cùng khung Trang Cá nhân (`MP_Back*`, `MP_Title`).
3. **Bản vá `CA.exe` `949x` & Hộp thoại hệ thống (`tools/l10n_949x_hook.c`, `tools/l10n_949x_patch.py`):**
   - Vá thêm hai chuỗi cứng trong mã máy tại `0x16f3890` (`모두`) và `0x16f3898` (`신규`), nâng tổng literal trong `CA.exe` `vi`/`en` lên `41` chuỗi / `46` toán hạng.
   - Bổ sung hook `MessageBoxA → MessageBoxW` giải mã `949x` sang UTF-16LE cho `vi` và `en` để hộp thoại Win32 hiển thị đúng dấu tiếng Việt không vỡ chữ; tắt nhánh này ở bản `ko` để giữ `CA.exe` tiếng Hàn trùng khít bit-for-bit với `TRIAL_EXE_PINS` (`1ffc7e04...`). Pin mới: `vi` `87867ac13789ee0085519e18dbc4d2015bdbc5725cd2376a3e91552665d99a07`, `en` `bc453443de4a1f9ad52fd26217ffabe4fc9990c7d80a0e848709b7b816d9af16`.
4. **Danh mục Siêu thị đa ngôn ngữ & Luồng quay lại Sảnh trong `kr-service` / `kr-player`:**
   - `LoadedShopSsi1Catalog` ưu tiên đọc `shop_categories.ini` (`38` danh mục mã hóa `949x` sinh sẵn cho `vi`/`en` kèm `packagemap.ini`) để trả tên danh mục đã dịch qua `S→C 675`.
   - `kr-player` truyền `--shop-lang <vi|en|ko>` vào `kr-package.py prepare-friends`, tự động bật `emit_f4_shop_20_reply`, `allow_f4_shop_521_746` và `f4_shop_ssi1_dir` theo ngôn ngữ đang chọn trong Phòng riêng `O1`.
   - Sửa kiểm tra `social.primary` tại `ingame_tls.rs` khi xử lý `C→S 67` để người chơi từ Siêu thị, Trang Cá nhân, Phòng Quái vật hoặc Hiệp lực bấm quay lại Sảnh không bị từ chối bởi `errorcode=10`.

## Kết quả đối chứng trực quan trên Wine (`p492-v5-visual-verify`)

- Chụp và rà soát trực tiếp `25` màn hình `800x600` (`vi` và `en`) từ gói V5: Đăng nhập (`HAPPY`/`DREAM` sắc nét), Sảnh + menu thả xuống, hộp Tạo phòng, Phòng thường (`TẤT CẢ | THƯỜNG | CAO CẤP | SIÊU CẤP`), Phòng Quái vật & Phòng Hiệp lực (`Cấp`, `Độ khó`, `Phổ biến` gọn trong khung), Map gốc & Map sáng tạo, Siêu thị (`S→C 675` hiển thị đúng danh mục + huy hiệu giá không mất chữ số), Trang Cá nhân + hộp thoại `MessageBoxW` tiếng Việt sạch dấu, và thao tác rời Siêu thị/Cá nhân về lại Sảnh (`0` lỗi kết nối, `0` crash).
- Dọn sạch toàn bộ thư mục build tạm sau đóng gói (`deleted_bytes = 45265830404`).

## Giới hạn

- Kết quả cài sạch trên Windows 10 VM / Debian 13 giữ nguyên theo [`r50`](r50-e6-gui-installer-3-archives.md) và phép đo mạng thật 4G/CGNAT qua VPS S1 giữ nguyên theo [`r48`](r48-e4-4g-cgnat-vps-cross-isp-match.md); hai sprite tiếng Anh và ba sprite tiếng Việt thuộc định dạng `I16` đặc thù vẫn nằm trong danh sách `KNOWN_SKIPS` đã pin.
