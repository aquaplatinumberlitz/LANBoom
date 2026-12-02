# R47 — Cài Windows 10 và kiểm O1 chéo hệ điều hành

[Hồ sơ r47](../evidence/content/r47-e4-windows10-vm-clean-install-and-cross-os.json)
ghi bằng chứng `kr_runtime` của lượt chạy `r47-v2` với client KR `00967` đã vá `949x`.
E4 đạt phần cài đặt theo người dùng; trận O1 chéo Windows và Linux vẫn bị chặn.

## Đóng gói và cài đặt

- `friends-economy.json` được đặt quyền `0400` ngay sau khi ghi. Hai gói release
  `full-game` với `friends_unlock_all` qua preflight ở staging và sau giải nén
  ngay lần dựng đầu. Tarball Linux giữ quyền `0400` sau giải nén.
- Lần mở Linux đầu tiên bị từ chối vì recipe của lab ghi số lượng sprite dưới
  dạng số ở trường `images`; launcher yêu cầu chuỗi. Preflight chưa bắt lỗi
  kiểu này. Lượt chạy tiếp theo dùng hai archive dựng lại với metadata dạng
  chuỗi, giữ nguyên binary và dữ liệu game. Cả hai qua lại preflight.
- Windows 10 Pro build `19045` chạy KVM từ overlay. Sau khi cấu hình mạng lab,
  token thường giải nén ZIP dưới đường dẫn có dấu cách và tiếng Việt, rồi chạy
  `Install-LANBoom.cmd` với mã thoát 0 và không cần UAC. Đã kiểm `LANBoom.exe`,
  `Uninstall-LANBoom.cmd`, `maintenance.ps1`, `data\launcher.json`, shortcut
  Desktop và Start Menu, cùng mục gỡ cài HKCU.

## O1 và giới hạn của lượt chạy

Launcher Windows mở ở tiếng Việt. Launcher ghi `RUNASINVOKER HIGHDPIAWARE` cho
`CA.exe` trong HKCU. Lần đầu mở O1 hiện một prompt cấp quyền Firewall của
launcher; lượt đo từ chối prompt vì lab đã có rule UDP riêng. Không thấy UAC
riêng của `CA.exe`. Service O1 và companion đã báo sẵn sàng, nhưng client
thoát với `0xC0000005` trước màn 1P. Thử lại khi không còn prompt Firewall,
tắt tùy chọn High DPI và chạy trực tiếp cùng bản client đều gặp lại lỗi.
Windows Event Log ghi module lỗi là `unknown`. Chưa xác định nguyên nhân.

Launcher Linux ELF mở bằng tiếng Anh từ thư mục giải nén có dấu cách và
tiếng Việt, trong Xvfb với prefix Wine cô lập. Quét LAN không thấy phòng khi
host Windows không còn hoạt động. Không có phiên host đủ lâu để kiểm mã mời
`O1-1` và `O1D-1`, vào sảnh, vào cùng phòng, chơi đến bảng điểm hoặc trở về
phòng. Ảnh hai phía, pcap và `rust-events.jsonl` ghi được phần khởi động
và lỗi; chúng không xác nhận một trận hai người.

## Đóng, gỡ cài và tái lập

Sau khi đóng launcher, Windows báo không còn `CA`, `kr-prelogin`, `kr-service`
hay `python`. Client đã thoát trước đó, nên phép kiểm không chứng minh
JobObject đã chấm dứt một trận còn chạy. `launcher.log` và
`support-summary.txt` không có mã mời hay tên người dùng Windows.
Gỡ cài bằng token thường xóa thư mục LANBoom, cả hai shortcut và mục HKCU;
batch gỡ cài trả mã 1 dù cả bốn kiểm tra đều báo đã xóa.

Để tái lập, dựng release khóa lockfile cho Windows GNU và Linux GNU, dùng
`tools/windows_rustc_rlib.sh` cho bản Windows. Lấy bộ Pha D khớp
`TRIAL_EXE_PINS`, giữ `images` là chuỗi, tạo gói nguồn từ `server/pack-data/`
với `full-game`, rồi dựng hai archive người chơi và chạy preflight với
`--require-release-assets`. Chạy lab KVM theo topology của lượt O1 r9:
mount chuỗi backing chỉ đọc, một overlay, cùng namespace cô lập với Linux,
không có default route và chỉ cho phân giải tên game về loopback.
Biên bản giữ kết quả tắt VM, đối chiếu tiến trình bảo vệ và số byte đã dọn.

Linux dùng Wine hệ thống trong lab. Vẫn cần kiểm Linux desktop VM sạch với
Wine đi kèm, Windows 11, các luồng còn lại của E4, Internet qua 4G/CGNAT thật,
chữ ký, SmartScreen và AV.
