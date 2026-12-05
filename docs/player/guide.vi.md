# Hướng dẫn chơi LANBoom

<!-- overview -->
## Hai chế độ chơi

**Server** dành cho nhóm chơi thường xuyên. Bạn dùng tài khoản riêng của từng Server để đăng nhập.

**Phòng riêng** dành cho buổi chơi với bạn bè. Một người làm Host, cả nhóm vào bằng mã phòng hoặc qua LAN. Không cần tài khoản.

<!-- compare -->
## So sánh hai chế độ

| Tiêu chí | Server | Phòng riêng |
| --- | --- | --- |
| Ai mở? | Admin mở Server trên PC hoặc VPS. | Host mở phòng từ Launcher. |
| Tài khoản | Mỗi Server dùng tài khoản riêng. | Chỉ cần nhập tên nhân vật. |
| Tiến trình | Lưu theo cài đặt của Server. | Không chuyển sang Server. |
| Nội dung | Theo tính năng Server hỗ trợ. | Dùng các vật phẩm phòng hỗ trợ. |
| Kết nối | Chọn Server mặc định hoặc thêm bằng mã mời S1. | Quét LAN hoặc dùng mã phòng O1. |
| Thời gian | Có thể mở liên tục. | Phòng đóng khi Host dừng game. |
| Số người | Theo giới hạn Server và bàn đấu. | Dành cho nhóm nhỏ. |

<!-- choose -->
## Nên chọn chế độ nào?

- Muốn chơi nhanh với bạn bè: chọn **Phòng riêng**.
- Muốn đăng nhập và chơi tiếp vào lần sau: chọn **Server**.

### Tải gói nào?

- **Windows:** Giải nén toàn bộ **LANBoom-Windows-Setup.zip**, rồi mở **LANBoom-Setup.exe**. Trình cài đặt giao diện đồ họa cài cho tài khoản Windows của bạn, không cần quyền quản trị, và có hộp kiểm tùy chọn cài thêm **BoomServer** vào thư mục riêng nếu bạn muốn tự mở Server S1 trên Windows. Mở **LANBoom** từ màn hình nền, menu Start hoặc nút **Chơi ngay**. Để gỡ, thoát game và chọn **LANBoom** trong danh sách ứng dụng đã cài (**Installed apps**) của Windows.
- **Linux:** Giải nén **LANBoom-Linux.tar.gz** vào một thư mục có quyền ghi rồi mở **LANBoom** từ trình quản lý tệp. Gói đã kèm Wine; không cần cài Wine riêng. Máy cần Linux x86-64, Python 3 và X11 hoặc XWayland. Xem **data/HUONG-DAN-LINUX.txt** để bật quyền chạy hoặc thêm biểu tượng vào menu (**data/LANBoom.desktop.template** và **data/icon.svg**).

Để tự mở Server S1: trên Windows hãy tích thêm **BoomServer** ngay trong **LANBoom-Setup.exe**; trên Linux hãy tải **BoomServer-Linux.tar.gz**. Xem hướng dẫn tự mở Server ở cuối trang.

<!-- servers -->
## Cách chơi qua Server

1. Chọn tab **Server**. Nếu Admin gửi mã S1, dán vào **Mã mời Server** và bấm **Thêm Server** hoặc Enter. Launcher lưu Server và chọn luôn để bạn kết nối.
2. Khi Server sẵn sàng, bấm **Tạo tài khoản** nếu bạn chưa có. Lưu mã khôi phục ra file .txt hoặc sao chép rồi cất ở nơi an toàn. Launcher chỉ hiện mã một lần.
3. Bấm **CHƠI**, rồi đăng nhập trong game. Khi cần dừng, bấm **Dừng game**.
4. Bấm **Xóa** bên cạnh một Server đã thêm để bỏ Server khỏi danh sách. Tài khoản vẫn do Server lưu.
5. Nếu gói có nút **Tải bản mới**, bấm để mở Google Drive và tải gói đầy đủ.

Kết nối bằng mã S1 có thể chuyển tiếp dữ liệu trận đấu qua relay khi không có đường UDP trực tiếp.

<!-- friends -->
## Cách dùng Phòng riêng

1. Chọn **Phòng riêng** và nhập **Tên nhân vật**.
2. Host bấm **Mở phòng riêng**. Khi thấy mã O1, bấm **Sao chép mã** rồi gửi riêng cho bạn bè. Launcher tự mở game.
3. Bạn bè dán mã và bấm **Vào phòng** hoặc Enter. Nếu chung mạng LAN, chọn dòng có tên Host trong danh sách **Phòng trong mạng LAN**. Launcher tự quét khi mở tab; bấm **Quét lại** nếu Host mới mở phòng.
4. Trong game, bấm **Chơi thử 1P** để chơi một người hoặc **Chơi thử 2P** để hai người chơi chung máy. Để trống ID và mật khẩu. Nếu chơi trên hai máy, mỗi người chọn 1P để có tên chat riêng. Vào sảnh rồi tạo bàn đấu để bạn bè vào chung.
5. Giữ Launcher mở trong lúc chơi. Khi Host bấm **Dừng game / Đóng phòng** hoặc thoát Launcher, cả phòng sẽ ngắt kết nối.

![Launcher mở phòng riêng](o1-create-room.png)

![Vào phòng bằng mã](o1-join-code.png)

![Chọn Host từ danh sách phòng LAN](o1-join-lan.png)

Khi chơi khác mạng, cần gói có dịch vụ tra mã đang hoạt động. Nếu không tìm thấy phòng, kiểm tra mã và hỏi Host xem phòng còn mở không.

<!-- connection -->
## Lỗi kết nối?

- Kiểm tra mạng và chọn đúng Server, sau đó bấm **Thử lại**. Nếu vẫn lỗi, hỏi Admin xem Server còn mở không.
- Luôn mở game từ Launcher **LANBoom**. Bấm **?** để xem hướng dẫn ngay trong Launcher.

<!-- version -->
## Sai phiên bản hoặc lỗi file

- Nếu Launcher báo khác phiên bản, tải đúng gói mà Admin hoặc Host đang dùng. Launcher không tự cập nhật.
- Nếu báo lỗi file game, mở **Cài đặt → Kiểm tra & sửa file** rồi thử lại.

<!-- firewall -->
## Cấp quyền Windows Firewall

Lần đầu mở phòng riêng, Windows có thể hỏi quyền để bạn bè cùng mạng LAN tìm được phòng. Chọn **Có** nếu bạn muốn cấp quyền. Nếu đã bỏ qua, mở **Cài đặt → Cấp quyền Windows Firewall** để thử lại. Giữ Windows Firewall bật.

<!-- Standalone guide appendix; the launcher embeds the sections above. -->

Tự dựng Server (S1)
--------------------------

Server S1 lưu tài khoản và kết quả trên máy bạn, nên máy cần bật trong lúc mọi người chơi. Gói server đã có sẵn dữ liệu luật chơi (map, vật phẩm, chỉ số nhân vật), bạn không cần chọn thư mục game.

**Windows**

1. Chạy **LANBoom-Setup.exe** trong **LANBoom-Windows-Setup.zip** và tích chọn **Cài thêm BoomServer**, sau đó mở **BoomServer** từ màn hình nền, menu Start hoặc thư mục cài Server.
2. Đặt **Tên Server**, bấm **Chạy**. Ô thông báo hiện từng bước chuẩn bị; chờ đèn trạng thái chuyển xanh và dòng **Đang chạy**.
3. Bấm **Sao chép** cạnh **Mã mời S1** (nút đổi thành **Đã chép ✓**) rồi gửi mã cho người chơi. Người chơi dùng **Server → Thêm Server** trong LANBoom.
4. Đóng cửa sổ thì Server vẫn chạy nền ở khay hệ thống. Bấm biểu tượng BoomServer để mở lại; chuột phải để **Sao chép mã mời** hoặc **Dừng & Thoát**. Bấm **Dừng** trước khi tắt máy. **Sao lưu** tạo bản sao dữ liệu và hiện tên File cùng giờ sao lưu. **Cài đặt** có chọn ngôn ngữ (Tiếng Việt / English / 한국어), thư mục nhận bản sao lưu, **Mở thư mục dữ liệu** và **Tạo mã mời mới** (mã cũ hết hiệu lực, người đang chơi bị ngắt). Khi có lỗi, nội dung đầy đủ hiện ở ô thông báo để đọc hoặc sao chép; bấm **Mở log** để xem Log.

Khi Windows Firewall hỏi quyền kết nối trực tiếp, bạn có thể cho phép trên mạng **Private**. Nếu từ chối hoặc router không mở được Port, BoomServer vẫn chạy qua relay. Nếu người chơi chưa vào được ngay, chờ dòng trạng thái báo **Đã kết nối relay** rồi thử lại.

![Cửa sổ BoomServer trên Windows 10 gồm bốn khối: trạng thái (Đang chạy · Đã kết nối relay, Online: 2 người · Phòng: 1), tên Server, mã mời S1 và thanh nút Dừng, Sao lưu, Cài đặt, Mở log](images/boomserver-s1.png)

**Linux**

1. Giải nén gói server Linux. Với Docker Compose, mở terminal trong thư mục vừa giải nén rồi chạy:

   ```sh
   export BOOM_NAME="Boom Club"
   docker compose -f deploy/compose.yaml up -d
   docker compose -f deploy/compose.yaml exec boom /opt/boom/bin/boom-server invite
   ```

2. Nếu dùng Linux có systemd và không muốn dùng Docker, chạy `sudo ./deploy/install.sh "Boom Club"`. Khi Server đã chạy, lấy mã bằng `sudo -u boom-server boom-server invite`.
3. Gửi mã mời S1 cho người chơi. Giữ volume dữ liệu Docker hoặc thư mục `/var/lib/boom-server` nếu cài bằng systemd; đó là nơi lưu danh tính Server, tài khoản và kết quả.
4. Để mở trang **Quản trị GM** cục bộ: trên Windows bấm nút **Quản trị GM** khi Server đang chạy; trên Linux lấy địa chỉ bằng `boom-server admin-url` rồi chuyển tiếp cổng cục bộ qua SSH (`ssh -L <port>:127.0.0.1:<port> operator@example.invalid`) trước khi mở trên trình duyệt. Trong game, tài khoản đã bật quyền GM có thể dùng `/gm notice`, `/gm kick`, `/gm mute`, `/gm close` và `/gm grant`.

Xem thêm mã nguồn và tài liệu vận hành ở [repo GitHub](https://github.com/aquaplatinumberlitz/boom-kr-server).
