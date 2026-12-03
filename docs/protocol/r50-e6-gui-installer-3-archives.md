# Nghiệm thu E6: GUI Installer `LANBoom-Setup.exe`, 3 archive cuối và kiểm sạch Debian 13 / Windows 10 (`r50`)

## Phạm vi và 3 archive phát hành (`kre-release-bundle-v2`, phiên bản `v1.0.0-e6`)

Từ `E6`, bộ phát hành được hợp nhất từ 5 archive còn **3 archive**:

| File | Nền tảng | Vai trò | Kích thước (bytes) | SHA-256 |
|---|---|---|---|---|
| `LANBoom-Windows-Setup.zip` | Windows | Client + tùy chọn `BoomServer` | `1190171495` | `9528640efa1204b7135dfdc02ef55b338b20f0a4d37f86906b0d9d527c730d01` |
| `LANBoom-Linux.tar.gz` | Linux | Client portable (kèm Wine 10.20) | `1210669544` | `668c104efac23e75a3d4a9802fbc3d901497886be636c6e3f7d14c35c0ffb4a0` |
| `BoomServer-Linux.tar.gz` | Linux | Server S1 độc lập | `35260616` | `248e3d5d53271b71613575bb7f45abdd235f7c7fdcdddca7a0bd741f2c9ca355` |

- `release-manifest.json`: `756` bytes (`adc94e05dc1d87474b283a54895fcda448f1f5de90c9503e7da0a817d4984c27`).
- `SHA256SUMS.txt`: `269` bytes (`aafeaaf95784a04523f527c1a332ab2ccda614987b9dda012035a0627d7c24c8`).
- `tools/release_bundle.py --verify-dir`, `tools/verify_e4_clean_delivery.py --verify-release-dir` và `--dry-fixture` đều trả `status = passed` (giữ nguyên quyền `0400` cho `friends-economy.json`, `0755` cho Wine portable và asset `icon.svg` / `icon-256.png` / `LANBoom.desktop.template` / `server-icon.svg`).

## Trình cài đặt GUI `LANBoom-Setup.exe` (`kr-setup`)

- Crate `rust/crates/kr-setup` (`iced =0.14.0`): PE GUI (`Subsystem = 2`), manifest `asInvoker` + `PerMonitorV2`, nhúng icon + metadata qua `build.rs`/`windres` (resource types `[3, 14, 16, 24]`), không cần quyền Admin/UAC, không mở cửa sổ `cmd.exe`.
- Chọn ngôn ngữ trực tiếp (`Tiếng Việt`, `English`, `한국어`), chọn thư mục cài Client (`%LocalAppData%\LANBoom`), tạo shortcut Desktop / Start Menu, và hộp kiểm tùy chọn **Cài thêm BoomServer**.
- Tách sạch 3 vị trí cho `BoomServer` trên Windows để không đụng kiểm tra ACL riêng và manifest niêm phong:
  1. Chương trình `BoomServer`: `%LocalAppData%\Programs\BoomServer` (thuần đúng các file trong `manifest.json`).
  2. Trình gỡ + receipt Server: `%LocalAppData%\Programs\BoomServer-Uninstaller` (`.boomserver-install.json` + `LANBoom-Setup.exe`).
  3. Dữ liệu state riêng của `BoomServer.exe`: `%LocalAppData%\BoomServer` (DACL bảo vệ riêng theo user hiện tại).
- Gỡ cài đặt qua `HKCU\...\Uninstall\LANBoom` (`--uninstall`, khung `580x380`, giữ nguyên `BoomServer` nếu có) và `Uninstall\BoomServer` (`--uninstall-server`, hỗ trợ giữ dữ liệu hoặc `--silent --purge-data` xóa sạch mọi thư mục + state). Thoát tiến trình bằng `iced::exit()`.

## Kết quả nghiệm thu môi trường sạch

1. **Debian 13 sạch trong Docker (`DEBIAN13_CLEAN_PASS=1`)**:
   - `BoomServer-Linux.tar.gz`: kiểm định gói S1 offline thoát `0`.
   - `LANBoom-Linux.tar.gz`: giải nén vào thư mục Unicode tiếng Việt, giữ quyền `0400` cho `friends-economy.json`, dùng `wineserver` đi kèm, mở Phòng riêng offline vào `CA.exe` `v4` (`800x600`, `0` tiến trình `winedbg`), bấm `1P` vào thẳng sảnh tiếng Việt (`lobby_ok = 1`).
2. **Windows 10 Pro `10.0.19045` KVM VM (`WIN10_ACCEPT_PASS=1`, tài khoản chuẩn non-admin)**:
   - Giải nén đường dẫn Unicode, chuyển đủ 3 ngôn ngữ `vi`/`en`/`ko` trong `LANBoom-Setup.exe`, bật hộp kiểm `BoomServer`, chép và kiểm SHA-256 đủ `576` file (`LANBoom` + `BoomServer`).
   - Sau cài: `0` thay đổi HKLM, `2` mục gỡ trong HKCU, `4` shortcut có icon, `0` tiến trình `cmd.exe`, thư mục `Programs\BoomServer` thuần manifest.
   - Bấm **Chơi ngay** mở `LANBoom.exe` (`Gói cdc915b5`, Tiếng Việt); mở `BoomServer.exe` chế độ offline tạo khóa `s1-node.key`, sinh và sao chép mã mời `S1-...` (91 ký tự), thoát sạch qua khay hệ thống.
   - Mở lại `LANBoom.exe` -> Mở phòng riêng -> `CA.exe` `v4` (`~ RUNASINVOKER HIGHDPIAWARE`, packet `15`, `800x600`) -> `1P` -> sảnh tiếng Việt -> đóng qua Job Object với `0` tiến trình sót.
   - Gỡ Client qua GUI `--uninstall` (`Đã gỡ cài đặt sạch sẽ. (1173)`) xóa sạch Client mà giữ nguyên `BoomServer` + `BoomServer-Uninstaller` + state; sau đó `--uninstall-server --silent --purge-data` xóa sạch toàn bộ thư mục/state/shortcut/registry HKCU với `0` tiến trình sót và `0` crash event (`Event ID 1000/1001`).

## Giới hạn

- Phép thử VM và Docker kiểm cài đặt, khởi chạy, S1 offline và gỡ sạch trong lab; trận nối mạng thật 4G/CGNAT qua VPS S1 giữ nguyên kết quả [`r48`](r48-e4-4g-cgnat-vps-cross-isp-match.md) và gói dịch `v4` đa ngôn ngữ giữ nguyên kết quả [`r49`](r49-pha-d-l10n-pack-v4.md).
