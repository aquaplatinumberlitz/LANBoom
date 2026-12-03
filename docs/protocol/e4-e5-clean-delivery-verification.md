# E4/E5 — Kiểm gói trên máy chủ và Docker

Nguồn: `emu_choice` (kiểm đóng gói và vận hành của dự án).
Bản đo dùng mã nguồn `5c984159` và Rust `1.99.0` với lockfile của repo. Bản này có kết nối O1 LAN/IP
nhưng chưa có nút chép mã trực tiếp của launcher từ `p480`.
[Evidence E4/E5](../evidence/content/e4-e5-clean-delivery-verification.json) giữ SHA-256, kích thước từng gói,
pin binary, số đo Docker và số byte đã dọn.

## Đã xác minh trên host và container (`confirmed`)

- Hai gói BoomServer dùng `full-game`, chế độ tự mở S1 và dữ liệu quy tắc JSON trong `server/pack-data/`.
  Gói Windows dùng Python nhúng 3.13.9 khớp pin. Cả tám binary Linux x86-64 và sáu binary Windows x64
  đều build với `--locked`; `LANBoom.exe` là bản PE64 build từ `kr-player`.
- Đã gom hai gói BoomServer và ba gói LANBoom bằng `release_bundle.py`, rồi chạy `--verify-dir` trên đủ
  năm archive, `SHA256SUMS.txt` và manifest `kre-release-bundle-v1`. Tất cả archive đều được giải nén dưới
  `Thư mục Nguyễn Văn A 2026` để kiểm hash, layout và quyền thực thi Linux. Trên host đã đọc và kiểm
  `Install-LANBoom.cmd` gọi PowerShell qua đường dẫn có dấu ngoặc kép. PowerShell dùng `-LiteralPath`,
  cài vào `%LOCALAPPDATA%\LANBoom` và đăng ký gỡ cài cho người dùng hiện tại; script không gọi `runas`.
- Docker chạy `BoomServer-Linux.tar.gz` đã giải nén với `--network none`, dùng JSON trong gói và không
  gắn cây mã nguồn hay thư mục game. Bài S1 kiểm một ván hai người bằng `kr-load`, backup bằng
  `boom-server backup`, rồi xác minh và khôi phục sang DB riêng bằng `kr-admin`. Sau khi restart, mã mời
  vẫn giữ nguyên. Cả hai lượt dừng đều có exit code 0.
- Verifier xóa staging, archive và các bản giải nén. Container, image và volume thử cũng được kiểm tra
  đã xóa. Tool chỉ dọn tài nguyên do lượt chạy của nó đặt tên.

Lượt đo Player dùng payload game thử, chứng thư thử không có endpoint và một entry giữ chỗ Wine.
Hai launcher và companion đều là binary thật; quy trình này chỉ kiểm hash, bố cục và slot Wine.
Bộ Setup Windows của lượt đo này chỉ được kiểm nội dung script trên Linux.
Lượt S1 là bằng chứng vận hành của server từ gói, với người chơi mô phỏng bằng `kr-load`.

| Archive | Kích thước (byte) | SHA-256 |
|---|---:|---|
| `LANBoom-Windows-Setup.zip` | 55,719,840 | `801c522d9eb6ee9a3360e0fe734c4d952e32ed693835afa2abbbea38fb448043` |
| `LANBooM_client.zip` | 55,716,544 | `9562a10e8447f9d0cc721fbb46a62246fcc1334a39a3030991f30312334ba820` |
| `LANBoom-Linux.tar.gz` | 41,453,509 | `0e8002d116771eadb18683a43eb9d14110bc42b7902e99f950fba2dd20e598be` |
| `BoomServer-Windows.zip` | 120,345,072 | `b40be4a82f5162b3122219c88cfd14dcf08e30e4fd7076dec177b3b5d145fbe5` |
| `BoomServer-Linux.tar.gz` | 59,616,720 | `264990ee1f5b4b58898f9c580bb622d488efe1b586ab2ff9df8101813cb29f9d` |

DB khôi phục ở schema 9 trùng snapshot, có 2 tài khoản thử và 1 ván hoàn tất. Scratch đã xóa 3,387,059,767 byte.

## Tái lập

Dùng các binary Linux và Windows đã build theo [.github/workflows/rust.yml](../../.github/workflows/rust.yml),
thêm `kr-prelogin` và `kr-player` trên hai target; giữ `RUSTC_WRAPPER` cho bản Windows GNU.
Docker cần có sẵn base image `python:3.12-slim-trixie` cho lượt offline. Đặt file kết quả ở ngoài
thư mục tạm của verifier:

```sh
python3 tools/verify_e4_clean_delivery.py \
  --linux-bins "$E4_LINUX_BINS" --windows-bins "$E4_WINDOWS_BINS" \
  --out-summary "$E4_SUMMARY" --run-docker-s1
python3 -m unittest tools/test_verify_e4_clean_delivery.py
```

`--dry-fixture` kiểm pipeline bằng header ELF/PE giả và không chạy Docker. Để kiểm layout với
payload và runtime Wine khác, có thể truyền `--player-recipe` và `--wine-recipe` đã pin. Phép đo
`deleted_bytes` đếm kích thước logic của file còn trong scratch trước khi xóa, không tính layer Docker
dùng chung hay thư mục Cargo, vốn được đo riêng. SHA-256 của archive là kết quả của lượt đo; lần đóng gói khác có thể đổi timestamp.

## Kiểm bộ phát hành sau Pha D

Bộ phát hành phải kèm Wine Portable 10.20 WoW64 trong `LANBoom-Linux.tar.gz`.
Dùng `tools/stage_portable_wine.py TAR_XZ RUNTIME_DIR` để kiểm pin TAR.XZ và tạo
recipe cho runtime Linux. Công cụ giữ hai loader, thư viện và dữ liệu Wine;
không đưa alias hoặc symlink vào gói.

Sau khi gom năm archive, chạy:

```sh
python3 tools/verify_e4_clean_delivery.py \
  --verify-release-dir "$RELEASE_DIR" --out-summary "$E4_SUMMARY"
```

Chế độ này kiểm lại hash cả bộ, giải nén dưới đường dẫn Unicode, chạy preflight
với tài sản phát hành và kiểm runtime ELF64, O1 `full-game` với
`friends_unlock_all`, cùng quyền `0400` của `friends-economy.json`.
Kiểm này không khởi chạy client. Kết quả Linux sạch và Win10 xem tại
[r47](r47-e4-windows10-vm-clean-install-and-cross-os.md).

Phép kiểm ngoài lab còn lại là chơi chéo trên Internet qua 4G/CGNAT vật lý
giữa hai nhà mạng khác nhau. Cần đường mạng thứ hai và VPS theo cấu hình
nghiệm thu. Chỉ công bố link tải sau nghiệm thu gói dành cho người chơi.


## R47-v4 cập nhật

Verifier phát hành Unicode cho năm archive trả `passed` sau khi bật `LARGE_ADDRESS_AWARE` trên ba `CA.exe`, vá `MESA_EXTENSION_OVERRIDE` + `wineboot -u` + `G:\CA.exe` và sửa mã thoát gỡ cài Windows (`exit 0`). Nghiệm thu runtime trong lab trên Debian 13 sạch (zero-Wine, đường dẫn Unicode) và VM Win10 (`vi`) ↔ Linux Wine Portable 10.20 (`en`) qua `O1D` đều đã đạt; xem chi tiết tại [r47-v4](r47-e4-windows10-vm-clean-install-and-cross-os.md#r47-v4). Chữ ký số/SmartScreen không thuộc phạm vi bàn giao; 4G/CGNAT vật lý kết nối VPS vẫn là phép kiểm ngoài lab còn lại.
