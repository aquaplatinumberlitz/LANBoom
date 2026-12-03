# R48 — Kiểm thử 4G/CGNAT qua Internet thật (`Win10 VM ↔ Linux Wine Portable ↔ VPS S1`)

[Hồ sơ r48](../evidence/content/r48-e4-4g-cgnat-vps-cross-isp-match.json) ghi bằng chứng nghiệm thu ngoài lab **E4** của `BoomServer S1` (`full-game`, `aarch64`) trên VPS đám mây (`ap-osaka-1`) với hai client chéo hệ điều hành nối qua tuyến **4G/CGNAT vật lý** thật (`enp2s0f0u3`) vào ngày 03/12/2026.

## Topology mạng và giới hạn đo trung thực

- **Phía server (`BoomServer S1`):** máy chủ Linux ARM64 (`aarch64-unknown-linux-gnu`, tối đa `GLIBC_2.39`, dựng từ `8c56cfdb`) nạp gói phát hành `full-game` đã kiểm `kr-package.py verify`, mở `BOOM_NETWORK=public` trên một cổng UDP chỉ định, kèm gói rule Security List trên cloud và `iptables INPUT` giới hạn đúng `/32` nguồn đang kiểm.
- **Phía client:** Windows 10 Pro build `19045` (KVM từ backing chỉ đọc, 4 vCPU, 4 GiB RAM) và Linux dùng Wine Portable `10.20` đóng gói (giải nén `LANBoom-Linux.tar.gz` dưới thư mục có dấu cách và chữ Việt có dấu). Cả hai chạy trong namespace mạng cô lập nối qua `slirp4netns` (MTU `1400`) và tường lửa egress `nftables` mặc định `drop` (chỉ mở `lo`, DNS `10.0.2.3:53`, HTTPS `443`, STUN/relay UDP `3478`/`7842` và UDP tới cổng game VPS). Cổng thử `8443` bị chặn ngay (`EAGAIN`).
- **Khai báo trung thực về nhà mạng:** tại thời điểm đo trên máy host, chỉ giao diện USB tether **4G/CGNAT vật lý** có default route IPv4 ra Internet (`wlan0` và `enp5s0` không có default gateway). Vì vậy Win10 VM và Linux Wine tuy chạy hai client tách biệt qua KVM SLiRP và `slirp4netns`, cả hai đi chung một đường ra 4G/CGNAT vật lý lên VPS (không phải hai đường truyền vật lý thuộc hai nhà mạng khác nhau như mục tiêu lý tưởng hai ISP độc lập).

## Kết quả vận hành và truyền tải (`iroh` + `pcap`)

- **Độ trễ 4G/CGNAT → Relay châu Á:** 10 lượt TCP connect tới relay `443` đo trong namespace có DNS `10.0.2.3` đạt tối thiểu `19.82 ms`, trung vị **`25.05 ms`**, tối đa `40.24 ms`; kiểm phân giải DNS `iroh` đạt (`iroh_relay_dns_ok=true`).
- **Đường truyền S1 thực tế:** `boom-server` báo sẵn sàng và kết nối relay (`Boom Server ready: true`, `Boom Server relay connected: true`). `traffic.pcap` phía VPS (`11.013 B`) ghi nhận **`111` gói UDP thăm dò từ VPS ra `3` cổng nguồn CGNAT ánh xạ khác nhau (`3.885 B` payload)** và **`0` gói UDP trực tiếp chiều vào** (do client nằm sau nhiều tầng NAT/SLiRP/CGNAT), khẳng định toàn bộ phiên chơi qua Internet thật đi ổn định qua `iroh` HTTPS relay mà không rớt kết nối ngoài ý muốn.

## Diễn biến phiên chơi chéo, sao lưu và thu hồi tài nguyên

1. **Cài đặt sạch & danh tính tài khoản:**
   - **Windows 10 (`vi`):** tài khoản chuẩn (không Admin) giải nén và chạy bộ cài trong `LANBoom-Windows-Setup.zip` (`0` lời nhắc UAC, `install_exit=0`), tạo đủ `LANBoom.exe`, `Uninstall-LANBoom.cmd`, `maintenance.ps1`, shortcut Desktop/Start Menu và mục gỡ cài đặt HKCU.
   - **Linux (`en`):** giải nén `LANBoom-Linux.tar.gz` (`1.153.282.199 B`), giữ quyền `0400` cho `friends-economy.json`, dùng đúng `wineserver` đóng gói (`winedbg=0`).
   - Cả hai thêm lời mời S1, thấy trạng thái mở kèm RTT, tự tạo hai tài khoản mới (`win10vi` / `Win10VI` và `linuxen` / `LinuxEN`) qua UI Launcher trên kênh TLS S1, sau đó đăng nhập vào sảnh `CA.exe`.
2. **Ghép phòng, chat tiếng Việt, trọn trận và nối lại kết nối:**
   - Hai client vào cùng phòng trên bản đồ `Forest07`, trao đổi chat tiếng Việt có dấu hai chiều (`"Việt gửi ạ"` và `"Xin chào Việt Nam"`), ảnh chụp xác nhận hiển thị đúng dấu đầy đủ ở cả đầu Win10 (`vi`) lẫn Linux Wine (`en`).
   - Vào trận đánh bom (`opcode 118`/`127`/`202`), ảnh chụp trực quan bắt đúng lớp **bảng điểm kết quả** trên cả hai máy (`1 PERFECT!! Win10VI` / `2 THUA!! LinuxEN` ở Win10; `1 PERFECT!! Win10VI` / `2 LOSE!! LinuxEN` ở Linux), sau đó cả hai tự trở về phòng chờ (`native_tls_room_return_refreshed=2`, DB VPS ghi nhận trận vòng `256` hoàn tất theo `elimination`).
   - Đóng sạch launcher và `wineserver` phía Linux rồi mở lại: launcher tự nhận lại S1 đã lưu, đăng nhập lại sảnh (`native_local_lobby_ready=3`), thấy phòng đang chờ của Win10 và vào lại cùng phòng (`native_tls_room_setup_written=3`).
3. **Chẩn đoán, gỡ cài và dọn sạch VPS:**
   - Mở thư mục log từ Cài đặt Win10 tạo `launcher.log` (`188 B`) và `support-summary.txt` (`277 B`) với **`0` rò rỉ mã mời và `0` rò rỉ tên người dùng Windows**; `JobObject` xác nhận `CA` và `kr-prelogin` nằm trong job và tự tắt sạch (`0` tiến trình sót) khi đóng launcher; `Uninstall-LANBoom.cmd` kết thúc mã `0`, `0` crash `CA.exe`, xóa hết thư mục cài, shortcut và khóa HKCU.
   - Khi gửi tín hiệu dừng VPS: `boom-server backup` kết hợp `kr-admin verify-backup` đạt (`verify_exit=0`, `schema: 9`), `service_exit=0`, `capture_exit=0`; tường lửa host và OCI Security List tự thu hồi sạch rule gắn nhãn phiên (`owned_host_rules_absent=true`, `owned_cloud_rules_absent=true`), xóa sạch thư mục tạm VPS và không ảnh hưởng dịch vụ nền sẵn có; cục bộ đã xóa toàn bộ thư mục nháp, tiến trình bảo vệ giữ nguyên và không sinh `rust/target`.

## Phạm vi ngoài lượt đo và hướng tiếp theo

- Bộ archive người chơi và nhị phân server ARM64 dùng bản đóng gói `r47-v4` (`a4792ad1`) cùng `full-game` `8c56cfdb` (trước khi ghép sprite `D4` `pha-d-l10n-pack-v4` và GUI Installer Rust `E6` `LANBoom-Setup.exe`). Sau PR này, chuỗi bàn giao tiếp tục đóng **`pha-d-l10n-pack-v4`** rồi **`E6`**.
