# Hướng dẫn quản trị BoomServer

[English](admin.en.md) · **Tiếng Việt** · [한국어](admin.ko.md)

Bài này dành cho **chủ Server tự dựng** (BoomServer, mã mời `SV-…`). Phòng riêng (`PR-…` / `LAN-…`) không có quản trị viên: mọi người vào phòng đã được mở khóa 100% nhân vật, Pet, trang phục và Siêu thị.

## Mở trang Quản trị GM

Mỗi BoomServer có sẵn trang **Quản trị GM** trên trình duyệt. Trang này chỉ mở trên chính máy chạy Server (`127.0.0.1`), người ngoài không truy cập được.

- **Windows & Linux desktop (`BoomServer`):** khi Server đang chạy, bấm nút **Quản trị GM** ngay trên cửa sổ BoomServer. Trình duyệt tự mở và tự đăng nhập.
- **Linux không màn hình (`systemd`):** chạy `sudo -u boom-server boom-server admin-url` để lấy link dạng `http://127.0.0.1:<port>/admin#token=…`. Nếu Server đặt trên VPS, mở đường hầm SSH từ máy của bạn rồi mở link đó trên trình duyệt:

  ```sh
  ssh -L <port>:127.0.0.1:<port> operator@example.invalid
  ```

- **Linux (Docker):** lấy link bằng `docker compose -f deploy/compose.yaml exec boom /opt/boom/bin/boom-server admin-url`.

Link có chứa mã quản trị (token), ai có link là có toàn quyền trên Server, nên **đừng gửi link cho người khác**. Nếu trang hỏi token, dán mã 64 ký tự trong tệp `admin.token` ở thư mục dữ liệu Server (cửa sổ BoomServer: **Cài đặt → Mở thư mục dữ liệu**; Linux `systemd`: `/var/lib/boom-server`). Nút **Đổi Token** để đăng nhập lại bằng token khác.

Trên thanh trên cùng có ô **Actor** (tên người thao tác, mặc định `owner`) và ô **Lý do (Reason)**. Mọi thao tác thay đổi dữ liệu đều **bắt buộc ghi lý do** và được lưu vào **Nhật ký (Audit Log)**.

## Các tab của trang Quản trị

| Tab | Dùng để |
|---|---|
| **1. Người chơi (Users)** | Tìm người chơi, tạo tài khoản, bật/tắt quyền GM, khóa tài khoản, kick, đổi tên, đặt lại mật khẩu, xem lịch sử trận |
| **2. Kho đồ, Lucci & Xu** | Xem kho đồ và sổ cái, tặng hoặc trừ Vàng (Lucci) và Xu (Cash), tặng vật phẩm |
| **3. Sự kiện & LiveOps** | Bật/tắt Unlock All 100%, tạo và quản lý mã Voucher / Giftcode (Event Coupon), trao thưởng sự kiện, nâng cấp vật phẩm, xóa thành tích |
| **4. Kiểm duyệt & Bang hội** | Cấm chat có thời hạn, xem nhật ký vi phạm chat, tạo, sửa và giải tán Bang |
| **5. Phòng chơi (Rooms)** | Xem và đóng các phòng đang mở |
| **6. Nhật ký (Audit Log)** | Xem lại ai đã làm gì, lúc nào, vì lý do gì |
| **7. Giá Shop & Khuyến mãi** | Sửa giá bán, đổi tiền tệ **Vàng ↔ Xu** cho 8.165 món Siêu thị, tạo chiến dịch giảm giá `%` theo giờ và kệ Flash Sale **Cửa Hàng Thời Gian** |

Hầu hết thao tác cần **Player ID**. Vào tab **1. Người chơi**, gõ login, tên hiển thị hoặc ID rồi bấm **Tìm kiếm / Làm mới**. Chọn người chơi trong danh sách, rồi bấm **Mở Kho đồ, Lucci & Xu** để sang tab 2 với Player ID đã điền sẵn.

## Tặng quà cho người chơi

| Muốn tặng | Trên trang Quản trị GM | Gõ trong chat game (tài khoản GM) |
|---|---|---|
| **Vàng (Lucci)** | Tab 2 → **Cộng / Trừ Lucci** → **Thực hiện Lucci** | `/gm grant <tên> lucci <số>` |
| **XU (Cash)** | Tab 2 → **Cộng / Trừ Xu / Cash** → **Thực hiện Xu (Cash)** | `/gm grant <tên> xu <số>` (hoặc `cash`) |
| **Vật phẩm, nhân vật, Pet, trang phục** | Tab 2 → **Tặng Vật phẩm** → **Tặng vật phẩm** | `/gm grant <tên> <SKU> [số lượng]` |
| **Voucher** | Tab 3 → **Tạo & Quản lý Mã Voucher / Giftcode** → **Tạo Voucher mới** | `/gm voucher create <mã> <lucci> <xu> [SKU[:sl] ...]` |

**Vàng và XU:** nhập Player ID, điền số ở ô thay đổi rồi bấm nút thực hiện. Số dương là tặng, số âm là trừ. XU dùng để mua các món giá XU trong Siêu thị (đồ Cash của bản gốc). LANBoom không có nạp tiền thật: XU chỉ có khi quản trị viên tặng hoặc người chơi nhận từ coupon.

**Vật phẩm:**

1. Chọn món trong danh sách **Chọn nhanh từ Shop Catalog**, hoặc gõ mã vào ô **SKU ID**.
2. Chọn **Số lượng** và **Loại hạn dùng (Grant Kind)**:
   - **Vĩnh viễn**: đồ dùng mãi mãi.
   - **Cộng dồn**: đồ tiêu hao, có thêm ô **Max Stack** là số tối đa được giữ.
   - **Có thời hạn**: điền **Thời hạn (giây)**, ví dụ `604800` là 7 ngày.
3. Bấm **Tặng vật phẩm**. Người chơi thấy món đồ trong túi đồ ngay; nếu chưa thấy thì vào lại Siêu thị hoặc đăng nhập lại.

Ô **Idempotency Key** có thể để trống. Trang tự sinh mã này để khi lỡ bấm hai lần, quà vẫn chỉ được trao một lần.

## Voucher (Gift Coupon)

Người chơi nhập mã ở nút **NHẬP EVENT COUPON** trong Siêu thị. Mỗi tài khoản chỉ dùng được mỗi mã một lần, và mã không phân biệt chữ hoa với chữ thường.

**Mã có sẵn trên mọi Server:**

| Mã | Phần thưởng |
|---|---|
| `BOOMWELCOME` | 50.000 Lucci + 2 vật phẩm |
| `BOOMVIP` | 100.000 Lucci + 2 vật phẩm VIP |
| `N7BOOM2026` | 77.000 Lucci + Pet và vật phẩm |

**Tạo mã mới:**

1. Vào tab **3. Sự kiện & LiveOps** → **Tạo & Quản lý Mã Voucher / Giftcode (Event Coupon)**.
2. Đặt **Mã Voucher** (`A-Z`, `0-9`, `-`, `_`, ví dụ `TET2027`) hoặc bấm **🎲 Sinh mã ngẫu nhiên**.
3. Chọn phần thưởng: **Vàng (Lucci) thưởng**, **Xu (Cash) thưởng**, và thêm một hoặc nhiều vật phẩm (**Chọn Vật phẩm thưởng từ Shop Catalog** hoặc nhập SKU + **Số lượng** → **+ Thêm món**).
4. Đặt **Giới hạn lượt nhập** (`0` là không giới hạn) và **Ghi chú sự kiện** nếu cần.
5. Bấm **Tạo Voucher mới** rồi gửi mã cho người chơi qua Discord, nhóm chat…

Các mã đã tạo hiện trong bảng danh sách cùng số lượt đã nhập. Chủ Server có thể bật/tắt hoặc xóa mã ngay trên bảng; người đã nhận quà vẫn giữ quà.

Muốn trao thưởng của một coupon thẳng vào tài khoản mà người chơi không cần tự nhập mã, dùng mục **Đổi Gift Coupon F4** cũng trong tab 3.

## Giá Shop, Đổi tiền tệ & Khuyến mãi (LiveOps)

Tab **7. Giá Shop & Khuyến mãi** cho phép điều chỉnh kinh tế Siêu thị trực tiếp từ Server mà **không cần cập nhật game của người chơi**:

1. **Chỉnh giá & Đổi tiền tệ (`Vàng ↔ Xu`):** Tìm trong toàn bộ **8.165 vật phẩm Siêu thị** theo tên, Item Key hoặc Sys Item ID (có lọc đồ Vàng / đồ Xu / món đã sửa giá). Đổi giá bán mới, chuyển đổi giữa **Vàng (Lucci)** và **Xu (Cash)**, hoặc tắt/mở bán từng món. Khi người chơi mở Siêu thị, game tự tải lại bảng giá mới ngay lập tức.
2. **Chiến dịch Giảm giá `%` theo thời gian (Scheduled Sale):** Đặt tên chiến dịch, mức giảm (`1–100%`), phạm vi áp dụng (**Toàn bộ Shop**, **Chỉ Đồ Vàng**, **Chỉ Đồ Xu**, hoặc **Danh sách Item Key**), chọn khung giờ **Bắt đầu → Kết thúc** (có nút nhanh `+1 giờ`, `+24 giờ`, `+7 ngày`) rồi bấm **Tạo Chiến dịch Sale**. Siêu thị tự hiện giá gạch ngang kèm nhãn `% OFF` và tự trả về giá gốc khi hết giờ.
3. **Kệ Flash Sale — Cửa Hàng Thời Gian (`TLShop`):** Chọn món từ Catalog, đặt **Giá gốc**, **Giá Flash Sale**, **Nhãn Sale** (ví dụ `-80%`, `-85%`), loại tiền (**Vàng** / **Xu**), nhãn **HOT** và giờ kết thúc (tuỳ chọn) rồi bấm **Đưa lên kệ Flash Sale**. Món hàng xuất hiện ngay trong **Cửa Hàng Thời Gian** ở Sảnh chờ kèm đồng hồ đếm ngược.

## Unlock All: mở khóa toàn bộ vật phẩm

| Chế độ | Mặc định |
|---|---|
| **Phòng riêng** (`PR-…` / `LAN-…`) | **Mở 100%**: mọi nhân vật (kể cả nhân vật ẩn), Pet, trang phục, Siêu thị 0 đồng |
| **BoomServer** (`SV-…`) | **Tắt**: người chơi cày Vàng, mua sắm và tích lũy đồ như game gốc |

Bản đồ và chế độ chơi thì cả hai đều mở đủ: hơn 333 bản đồ, mọi chế độ đấu, Boss, Soi, Map sáng tạo, Quảng trường, Câu cá, sự kiện và Bot AI.

**Bật / tắt Unlock All cho cả Server:**

- **Đổi trực tiếp không cần khởi động lại Server:** Bấm **Bật / Tắt Unlock All 100%** ở thanh trên cùng của trang Quản trị GM (hoặc **Đổi chế độ Unlock All** ở Tab 3), hoặc gõ `/gm unlockall on` / `/gm unlockall off` trong chat game. Trạng thái được lưu ngay vào cơ sở dữ liệu.
- **Ứng dụng desktop (`BoomServer` trên Windows & Linux):** **Cài đặt** → tích **Mở khóa 100% vật phẩm (Unlock All)** (tự đồng bộ ngay xuống cơ sở dữ liệu; có thể bấm **Dừng** rồi **Chạy** lại nếu đổi từ lúc tắt).
- **Linux không màn hình (`systemd` / CLI / Docker):** chạy `boom-server serve --unlock-all`, hoặc đặt biến môi trường `BOOM_UNLOCK_ALL=1`:

  ```sh
  echo 'BOOM_UNLOCK_ALL=1' | sudo tee -a /etc/boom-server.env
  sudo systemctl restart boom-server
  ```

  ```sh
  export BOOM_UNLOCK_ALL=1
  docker compose -f deploy/compose.yaml up -d
  ```

Khi bật, mọi người chơi trên Server dùng được toàn bộ nhân vật, Pet và trang phục, và Siêu thị không mất tiền. Cấp độ, EXP, Vàng, XU, ELO, Bang hội và kết quả trận vẫn lưu bình thường. Khi tắt, mỗi người quay về đúng kho đồ thật đã sở hữu.

## Lệnh GM trong game

Bật quyền GM cho một tài khoản: tab **1. Người chơi** → chọn tài khoản → **Đổi quyền GM**. Bấm lần nữa để thu hồi; quyền GM được kiểm tra lại ở mỗi lệnh, nên thu hồi có hiệu lực ngay.

Gõ lệnh vào ô chat trong game. Lệnh `/gm` không bao giờ hiện ra cho người chơi khác.

| Lệnh | Tác dụng |
|---|---|
| `/gm notice <nội dung>` | Phát thông báo cho toàn Server |
| `/gm kick <tên>` | Ngắt kết nối người chơi |
| `/gm mute <tên> <phút>` | Cấm chat có thời hạn |
| `/gm close` | Đóng phòng bạn đang đứng |
| `/gm grant <tên> lucci <số>` | Tặng hoặc trừ Vàng |
| `/gm grant <tên> xu <số>` | Tặng hoặc trừ XU (có thể dùng `cash`) |
| `/gm grant <tên> <SKU> [số lượng]` | Tặng vật phẩm |
| `/gm unlockall <on\|off>` | Bật hoặc tắt chế độ Unlock All 100% trực tiếp |
| `/gm voucher create <mã> <lucci> <xu> [SKU[:sl] ...]` | Tạo nhanh mã Voucher / Giftcode mới |

`<tên>` là tên hiển thị hoặc login. Nếu hai người trùng tên hiển thị, dùng login. Mọi lệnh thay đổi dữ liệu đều ghi vào **Nhật ký (Audit Log)** với tên GM đã gõ lệnh.

## Quản lý người chơi và kiểm duyệt

- **Tạo tài khoản** cho người chơi: tab 1 → **+ Tạo tài khoản mới** (mật khẩu ít nhất 12 ký tự).
- **Quên mật khẩu:** tab 1 → **Đặt lại mật khẩu**. Phiên đăng nhập cũ của tài khoản đó bị thu hồi.
- **Khóa tài khoản** vi phạm: **Khóa / Mở khóa**. Đá khỏi Server ngay: **Kick ngay (Disconnect)**.
- **Cấm chat:** tab 4 → nhập Player ID và số phút → **Cấm chat**; gỡ bằng **Gỡ cấm chat**. **Nhật ký vi phạm chat** liệt kê tin nhắn bị chặn.
- **Bang hội:** tab 4 có tra cứu, tạo Bang, thêm và xóa thành viên, và **Giải tán Bang**.
- **Phòng đang mở:** tab 5 → **Làm mới Phòng**.

## Sao lưu trước khi thay đổi lớn

Trước khi tặng quà hàng loạt, bật hoặc tắt Unlock All, hãy bấm **Sao lưu** trên BoomServer (Linux: `boom-server backup`). Bản sao lưu chứa toàn bộ tài khoản, kho đồ và kết quả trận. Tab **6. Nhật ký (Audit Log)** lọc được theo **Actor** hoặc **Operation** (ví dụ `admin_grant_lucci`, `set_gm`) để kiểm tra lại các thao tác.
