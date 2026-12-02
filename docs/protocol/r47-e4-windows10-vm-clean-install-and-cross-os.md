# R47 — Cài Windows 10 và kiểm O1 chéo hệ điều hành

[Hồ sơ r47](../evidence/content/r47-e4-windows10-vm-clean-install-and-cross-os.json)
ghi bằng chứng `kr_runtime` với client KR `00967` đã vá `949x`. Các quan sát
dưới đây về `r47-v2` dùng gói cũ và Wine hệ thống.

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

Phạm vi bàn giao yêu cầu Wine Portable đi kèm gói Linux và kiểm chơi chéo
qua 4G/CGNAT vật lý trên hai nhà mạng khác nhau. Lượt đo trong namespace
cô lập không thay cho phép kiểm Internet đó.

<a id="r47-v3"></a>
## R47-v3 — Gói Wine Portable và kiểm lại trên Win10

Bộ năm archive dùng mã Rust từ `a5a00fe7`, lockfile và Rust 1.99.0, cùng
`CA.exe` và sprite Result của [Pha D v3](pha-d-d1-d2-l10n-pack-integration.md).
Gói O1 dùng `full-game` và `friends_unlock_all`. Hai ZIP người chơi và
tarball Linux giữ quyền `0400` của hồ sơ sandbox. Verifier đã giải nén cả
năm archive dưới đường dẫn có dấu cách và tiếng Việt, rồi kiểm hash và tài sản.

Tarball Linux kèm Wine 10.20 WoW64 x86-64 tại `data/wine/`, với hai loader
ELF, thư viện và dữ liệu runtime. Không có symlink. Wine mới mở hộp thoại
tải Mono trong prefix trắng, nên launcher tắt `mscoree` mặc định khi dùng
runtime kèm gói. Bản launcher link trên host cần `GLIBC_2.43`; bản Linux
cuối được link lại trên Debian 13 và chỉ tham chiếu đến `GLIBC_2.39`.

Debian 13 amd64 với Xvfb, thư viện X11 và Python 3 không có Wine hệ thống
hoặc kiến trúc i386. `prepare-friends` chạy bằng `python3 -I -B` trả mã 0,
không lỗi import. Launcher mở host O1, dùng Wine nhúng để tạo prefix
`data/state/wine-en` và khởi động `CA.exe` tiếng Anh. Client hiện
`Cannot open my executable!` dưới đường dẫn Unicode. Một đối chứng ánh xạ
ổ Wine vượt thông báo này, rồi dừng ở `0x022614AC` với lỗi lệnh CPU.
Vị trí đó là `UD2` trong `.repair` của PE đã pin, trùng trap đã thấy
trong [CP340](../evidence/checkpoints/records/CP340.json). Đối chứng đường dẫn
ASCII cũng chưa tới Login; chưa xác định nguyên nhân kích hoạt trap.

Windows 10 Pro `19045` trong KVM cài bằng token thường từ đường dẫn Unicode,
trả mã 0 và không hỏi UAC trong bước cài. Có đủ launcher, script bảo trì,
hai shortcut và mục gỡ cài HKCU. Client Việt hiện intro VNG/Nexon mà không
có UAC riêng, nhưng chưa hiện Login/1P. Lượt cấu hình lab dùng một route host
thử cho phép dò địa chỉ LAN, không thêm default route. Launcher Windows
chép được mã thường và mã trực tiếp. Launcher Linux phát hiện host qua LAN.
Lượt nhập mã trực tiếp chưa xác nhận tới được cùng sảnh hay phòng trong game;
chưa có Ready, Start, Result hoặc trở về phòng.

Trước khi buộc đóng launcher Windows, `IsProcessInJob` xác nhận `CA`,
`kr-prelogin` và `kr-service` đều còn chạy trong JobObject. Sau khi
launcher kết thúc, `Get-Process` cho cả ba tiến trình và `python` đều bằng 0.
Kết quả này xác nhận đóng các tiến trình con còn sống, dù game chưa vào trận.

Biên bản ghi `RUNASINVOKER HIGHDPIAWARE` trong HKCU. `launcher.log` và
`support-summary.txt` không chứa mã mời hoặc tên tài khoản Windows.
Gỡ cài bằng token thường xóa đủ thư mục, hai shortcut và mục HKCU nhưng
vẫn trả mã 1. Đối chứng thay batch cũng trả 1; không đưa bản thử vào gói.

E4 vẫn mở: cần xử lý khởi động tới Login trên gói phát hành, rồi đo lại trận
O1D chéo đến bảng điểm và về phòng, cũng như xác nhận gỡ cài trả mã 0.
4G/CGNAT thật giữa hai nhà mạng là phép
kiểm ngoài lab duy nhất còn lại trong phạm vi bàn giao này.


<a id="r47-v4"></a>
## R47-v4 — Vá launcher và đóng gói phát hành

Bản r47-v4 thêm `apply_wine_env` với `mscoree=d;mshtml=d` (và tắt
`winemenubuilder.exe` ở chế độ tương thích), tạo prefix bằng `wineboot -u` trước
khi chạy game, giữ nhịp heartbeat trong lúc bootstrap, và ánh xạ `dosdevices/g:`
để đường dẫn CA.exe luôn là `G:\CA.exe` dưới thư mục Unicode. Unit test kiểm tra
prefix Unicode, symlink và biến môi trường. Script gỡ cài Windows không tự xóa
file batch đang thực thi nên trả lại đúng mã PowerShell (0).

Năm archive r47-v4 đã được dựng lại với binary launcher mới, Wine Portable 10.20
được nhúng, `full-game` và `friends_unlock_all=true`; `release_bundle.py --verify-dir`
và `verify_e4_clean_delivery.py --verify-release-dir` đều trả `passed` khi giải nén
dưới tên `Thư mục Nguyễn Văn A 2026`. Bộ biên bản verifier nằm trong
`local/runs/e4-win10-vm-accept/r47-v4/`.

Lượt VM Win10/O1D đầy đủ, ảnh hai phía, trận đến bảng điểm và trở về phòng chưa
có raw evidence mới trong workspace này; không nâng kết luận runtime từ gói hoặc
unit test. Phép kiểm ngoài lab còn lại vẫn là 4G/CGNAT vật lý giữa hai nhà mạng
khác nhau, cùng chữ ký gói và SmartScreen.
