# Kế hoạch Full F6 — Hệ thống Sự kiện, Quay thưởng & Kinh tế mở rộng (`feat/f6-full`)

> **Tách biệt hoàn toàn với luồng Open Beta QA của Codex:** Toàn bộ kế hoạch, tiến độ và mã nguồn F6 được phát triển trên nhánh độc lập `feat/f6-full` (worktree riêng `/mnt/m2sata/lanboom-f6`), tuyệt đối không chạm vào `docs/PLAN.md`, `docs/qa/STATUS.md` hay thư mục làm việc của Codex. Chỉ rebase & mở PR gộp vào `main` khi từng tính năng đạt đủ 100% tiêu chí nghiệm thu bên dưới và được chủ dự án duyệt.

## 1. Nguyên tắc bắt buộc (Không lặp lại nợ demo/stub)

1. **100% miễn phí (Free-to-Play LAN/Self-hosted):** Mọi lượt quay/bốc thăm/chế tạo chỉ tiêu **Lucci hoặc vé/chìa khóa rơi miễn phí** trong game (trận đấu, nhiệm vụ, điểm danh, quản trị phòng). Không nạp tiền thật, không mở `PCRoomBenefit`.
2. **Bền vững & chống gian lận trong SQLite:** Mọi lượt trừ tiền/vé/nguyên liệu và cấp phần thưởng phải ghi giao dịch nguyên tử (atomic) kèm khóa chống bấm đúp (`idempotency_key`), giữ nguyên sau khi thoát game hoặc khởi động lại server.
3. **Minh bạch tỉ lệ:** Tỉ lệ rơi đồ của từng máy quay/rương khai báo rõ trong cấu hình Rust/server (chủ server có thể tùy chỉnh), ghi rõ là quyết định thiết kế LANBoom khi không có bảng gốc Nexon.
4. **Tiêu chí `PASS WINE THẬT` (mới được tính là XONG):**
   - **RE:** Bóc rõ opcode `C→S` / `S→C`, cấu trúc payload và VA/RVA từ `kr-full.exe` (KR `00967`), lưu hồ sơ tại `docs/f6/re-*.md`.
   - **Code + Unit/Integration Test:** `cargo test` xanh cho luồng hợp lệ, thiếu tiền/vé, đầy túi đồ, gửi lặp (idempotency), khởi động lại server.
   - **Wine E2E cô lập:** Chạy trên `WINEPREFIX`, `Xvfb DISPLAY`, cổng server và DB riêng hoàn toàn trên `/mnt/m2sata/lanboom-f6-runtime/`: mở UI thật trong game, thao tác thật, chụp ảnh trước/sau, kiểm tra đồ xuất hiện trong túi đồ và vẫn còn sau khi **đăng nhập lại** (`relogin`).

## 2. Danh sách loại trừ (KHÔNG triển khai)

| Hệ thống | Lý do loại trừ |
|---|---|
| `PCRoomBenefit` (Ưu đãi phòng máy Nexon) | Loại trừ bắt buộc theo chính sách LANBoom. |
| `Bbokki` (`뽀끼뽀끼`) | Pack `KR 00967` thiếu hẳn ảnh nền hộp thoại (`S_DlgBbokkiBg`), Nexon đã gỡ dở. |
| `MagicBox` cũ (Hợp thành bản cũ) | Không còn `StageMagicBox` / `BtMixItem` trong `kr-full.exe`; đã được thay bằng `MagicMarket`. |
| Sự kiện ngắn hạn phụ thuộc web cũ Nexon | `LineFriends`, `HoneyButterChip`, `RetroWriggle`, `GrowSprout`, `TakeCareOfEvent` (trừ khi chủ dự án yêu cầu riêng). |

## 3. Lộ trình 3 Tầng (Làm cuốn chiếu từng món độc lập)

### Tầng 1 — Ưu tiên cao nhất (Đậm chất Boom VN & sửa lỗi demo đang bật)

| Mã | Tính năng (Tên KR) | Tài nguyên `KR 00967` | Phạm vi chơi thật |
|---|---|---|---|
| **F6-01** | **Quay BingBing (`럭키빙빙` / Gachapon)** | `CBingBingDlg`, `CGachaponSingleton`, `S_BtLucky`, `S_DlgLot01..04`, `S_LotCard01..02`, `Ui_Gachapon*` *(bổ sung sprite nút mở nếu cần)* | Mở bảng từ Shop/Sảnh, hiển thị danh sách vật phẩm & số phiếu, lật thẻ/quay tiêu 1 phiếu hoặc Lucci miễn phí, nổ hiệu ứng, nhận đồ vào túi đồ DB, kiểm relogin. |
| **F6-02** | **Đập trứng may mắn (`알쏭달쏭 쾅쾅` / Basket)** | `CBasketDlg`, `GlobalUI/BtBasket`, `Shop/S_BtLuckyBasket`, 52 assets (4 nền + 4 nền event + trứng 5 màu & vàng) | Lấy trứng vào giỏ, đập trứng theo tầng thưởng hoặc đổi trứng mới, cấp đồ thật vào túi DB + ghi lịch sử. |
| **F6-03** | **Sửa thật `MagicMarket` & hoàn thiện `TLShop`** | `CMagicMarketDlg` (61 assets), `CTLShopDlg` (34 assets) | Bỏ demo "in đồ" ở `MagicMarket`: kiểm & trừ đúng nguyên liệu trong túi DB khi phân giải/chế tạo; lưu DB số lượt làm mới & lịch sử mua của `TLShop`. |
| **F6-04** | **Điểm danh (`Attendance`) & Nhiệm vụ ngày (`DailyMission` / `Quest`)** | `CDailyMissionDlg`, `CDailyQuestDlg`, `AttendanceKing` | Khóa điểm danh 1 lần/ngày theo lịch thực tế trong DB (không popup phiền khi vào sảnh); nối tiến độ nhiệm vụ vào kết quả trận đấu thật (PvP/Boss/PvE). |

### Tầng 2 — Mở rộng kho quay thưởng & tiện ích kinh tế

| Mã | Tính năng (Tên KR) | Tài nguyên `KR 00967` | Phạm vi chơi thật |
|---|---|---|---|
| **F6-05** | **Drop The Tem (`DTT` + `DTTSeasonShop`)** | `CDTTDlg`, `CDTTSeasonShopDlg`, `BtDropTheTem`, 49 assets | Nâng từ stub mở bảng trống (`595→613`) thành quay thưởng, khóa ô, tích điểm và đổi quà Shop mùa lưu DB. |
| **F6-06** | **Rương Siêu May Mắn (`BigLuckBox`) & Hộp Chọn Đồ (`SelectionBox`)** | `CBigLuckBoxDlg` (42 assets), `CSelectionItemBoxDlg` (10 assets) | Mở rương ngẫu nhiên và mở hộp tự chọn 1 món đồ từ túi, tiêu hộp & cộng đúng vật phẩm đã chọn vào DB. |
| **F6-07** | **Ngọc Phép & Hũ Ngọc (`MMarble` / `MarbleCoin`)** | `BtMMarble`, `BtMarbleCoin`, `S_BtMarbleJar`, 118 assets | Tráo & đập ngọc 3 màu/đồng xu, tiêu vật phẩm/Lucci miễn phí, nhận thưởng DB. |
| **F6-08** | **Dừng thời gian vật phẩm (`TimeStop`)** | `Shop/S_DlgTimeStop` | Đóng băng/gia hạn đúng vật phẩm thuê trong DB, kiểm lại hạn dùng sau relogin. |

### Tầng 3 — Hệ thống phức tạp & giao dịch 2 người chơi

| Mã | Tính năng (Tên KR) | Tài nguyên `KR 00967` | Phạm vi chơi thật |
|---|---|---|---|
| **F6-09** | **Battle Pass (`CAPass`)** | `CCAPassMain`, `CAPass_GlobalBar_Bt`, 21 assets | Mùa giải sạch LANBoom, cộng điểm từ trận/nhiệm vụ, kiểm điều kiện điểm trước khi nhận mốc thưởng, lưu DB bền vững. |
| **F6-10** | **Phòng Giao Dịch (`Exchange`) & Chợ Sách Phép (`MagicBookMarket`)** | `CExchangeStage` (13 assets), `CMagicBookMarketStage` | Giao dịch/niêm yết/mua giữa 2 tài khoản bằng SQLite transaction chống dupe tuyệt đối, kiểm Wine 2 client song song. |
| **F6-11** | **Lật thẻ sự kiện (`LuckyCard`), Cờ tỷ phú (`CAMarble`), Bảng Bingo** | `CLuckyCardITE/SF` (10 assets), `CCAMarbleGameDlg`, `BingGoGlobalBar` (5 assets) | Thay stub `216` bằng luồng lật thẻ/tung xúc xắc/đánh dấu Bingo thật lưu DB. |

## 4. Cô lập runtime (0% ảnh hưởng Codex)

- **Worktree & Target:** `/mnt/m2sata/lanboom-f6`, `CARGO_TARGET_DIR=/mnt/m2sata/lanboom-f6-runtime/target`.
- **Wine & Xvfb:** `WINEPREFIX=/mnt/m2sata/lanboom-f6-runtime/wine-prefix`, `DISPLAY=:91..:95` (kiểm trống `/tmp/.X<n>-lock`), chỉ tắt đúng `WINEPREFIX`/PID tự sinh.
- **Cổng & DB:** Dải cổng riêng (không trùng `47270–47300` của Codex) và file SQLite tạm trong `/mnt/m2sata/lanboom-f6-runtime/`.
