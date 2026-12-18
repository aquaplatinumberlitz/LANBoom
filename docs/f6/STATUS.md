# Trạng thái triển khai Full F6 (`feat/f6-full`)

> Cập nhật: **18/12/2026** · Nhánh: `feat/f6-full` (rẽ từ `origin/main` `8bb30a2d`) · Kế hoạch chi tiết: [PLAN.md](PLAN.md)

## Quy ước trạng thái

- `CHƯA LÀM` — Chưa bắt đầu RE/code.
- `DEMO/STUB CŨ` — Có code khung/demo từ đợt trước trên `main`, chưa đạt chuẩn chơi thật (không trừ nguyên liệu/không kiểm DB/mới mở bảng trống).
- `ĐANG RE` — Đang dịch ngược opcode & luồng UI từ `kr-full.exe`.
- `ĐANG CODE` — Đang viết Rust/DB + test đơn vị.
- `PASS WINE THẬT` — Đã nghiệm thu đủ: RE doc + `cargo test` xanh + ảnh chụp thao tác thật trên Wine cô lập + xác nhận túi đồ/DB sau relogin.

## Bảng theo dõi tổng quan (3/11 đạt `PASS WINE THẬT`)

| Mã | Tầng | Tính năng | Trạng thái | Hồ sơ RE | Bằng chứng Wine thật | Ghi chú thực tế |
|---|---|---|---|---|---|---|
| **F6-01** | 1 | Quay BingBing (`럭키빙빙`) | `PASS WINE THẬT` | [re-gachapon-protocol.md](re-gachapon-protocol.md) | Wine cô lập 2 phiên bản L10n v14 (`unshare -Urn`, `:91`, `01..07*.png` + SQLite relogin) | Đã hồi sinh hoàn chỉnh: mở khóa 2 byte `0x4960a7` (`32 c0 → b0 01`), nạp nút `GlobalUI/BtBingBing` gốc Boom VN (`vn-116`) + `Shop/S_BtLotGetFive` vào `.idx` đã sắp xếp (`tools/f6_bingbing_assets.py`), tận dụng 10 hoạt ảnh thẻ nhân vật & âm thanh có sẵn trong `KR 00967`, bật cờ `S→C 719 (0,5)`, bán vé `150457` bằng Vàng miễn phí trong `TLShop`. Đã quay thật (`C→S 562 → S→C 290`) trừ vé `7→6` ngay trên màn hình, lật thẻ ra `Lo xo (x10)`, đăng nhập lại kiểm tra Túi đồ giữ đúng cả `Lò xo` và `6` vé. |
| **F6-02** | 1 | Đập trứng may mắn (`알쏭달쏭 쾅쾅`) | `PASS WINE THẬT` | [re-gachapon-protocol.md](re-gachapon-protocol.md) | Wine cô lập 2 phiên (`unshare -Urn`, `:91`, `01..07*.png` + SQLite relogin) | Nút `ĐẬP TRỨNG` (`S→C 719 (0,0)`), mở bảng `571→294`, tải 5 trứng `569/570→292/293` (`"Egg/Basic"`), đổi trứng `572`, đập trứng `568→290` trừ búa `05→04` + cộng quà thật nguyên tử trong SQLite, đăng nhập lại giữ nguyên `04` búa & quà (`cargo test` 13/13 xanh). |
| **F6-03** | 1 | `MagicMarket` & `TLShop` | `PASS WINE THẬT` | [re-magicmarket-tlshop.md](re-magicmarket-tlshop.md) | Wine cô lập 2 phiên bản L10n v14 (`unshare -Urn`, `:91`, `01..07*.png` + SQLite relogin) | Đã thay toàn bộ stub demo cũ của `MagicMarket` (`C→S 667 → S→C 672`) bằng động cơ nguyên tử SQLite (`f6_magic_market.rs` + `Store::f6_exchange_items_atomic`): gửi đủ bảng cấu hình `tag 1,2,3,4,5,6,14,17` trước `tag 0` (`disable_mask=0x04` bật thật `Phân giải` + `Chế tạo`), sửa `stock_items.rs` (`cat 82` subtype `1/2/3`) & `inventory.rs` (`sys_items_by_id` fallback), đồng bộ túi sống `S→C 224` ngay trong phiên. Đã sửa dứt điểm 3 lỗi thật ở `TLShop` (`C→S 594 tag 1` giải mã đúng khung 18B `0x8EDA80`, sửa `S→C 612 tag 1` byte 0 = `tab_idx` hết crash, trừ thật `Đồng hồ cát 151248` khớp bộ đếm client + chặn mua lại ô đã bán + khóa lượt `Thay mới`). Đã kiểm chứng liền mạch 2 phiên Wine thật: mua `Búa đập trứng x5` (`Đồng hồ cát 5→3`) → phân rã `Cần câu x2` (`Vé phân giải 3→1`, nhận `4 Bột trắng + 2 Bột đỏ + 1 Bột vàng`) → chế tạo ngay trong phiên `Búa đập trứng x2` (`Bột trắng 4→2`, `Bột đỏ 2→1`) → đăng nhập lại kiểm tra Túi đồ giữ đúng `7 Búa`, `3 Đồng hồ cát`, `1 Vé phân giải`, `2/1/1 Bột`. |
| **F6-04** | 1 | `Attendance` & `DailyMission` / `Quest` | `DEMO/STUB CŨ` | — | — | Đang ẩn nút; code cũ chỉ lưu RAM, không khóa ngày thật và không nối tiến độ trận. |
| **F6-05** | 2 | Drop The Tem (`DTT`) | `DEMO/STUB CŨ` | — | — | Mới mở bảng trống (`595→613`), chưa có quay/đổi điểm. |
| **F6-06** | 2 | `BigLuckBox` & `SelectionBox` | `CHƯA LÀM` | — | — | Đủ 42 + 10 assets. |
| **F6-07** | 2 | Ngọc Phép & Hũ Ngọc (`MMarble` / `MarbleCoin`) | `CHƯA LÀM` | — | — | Đủ 118 assets. |
| **F6-08** | 2 | Dừng thời gian (`TimeStop`) | `CHƯA LÀM` | — | — | Đủ UI `Shop/S_DlgTimeStop`. |
| **F6-09** | 3 | Battle Pass (`CAPass`) | `DEMO/STUB CŨ` | — | — | Đang ẩn nút; code cũ không kiểm điểm, thưởng hardcode trên RAM. |
| **F6-10** | 3 | Phòng Giao Dịch (`Exchange`) & Chợ Sách Phép | `CHƯA LÀM` | — | — | Cần SQLite transaction + Wine 2 client chống dupe. |
| **F6-11** | 3 | `LuckyCard`, `CAMarble`, `Bingo` | `DEMO/STUB CŨ` | — | — | `LuckyCard` (`216`) mới trả rỗng. |

## Nhật ký tiến độ

- **18/12/2026:** Khởi tạo worktree độc lập `/mnt/m2sata/lanboom-f6` (nhánh `feat/f6-full`), kiểm kê đầy đủ tài nguyên `KR 00967` + rà soát thực trạng `f6_live_events.rs`, lập [PLAN.md](PLAN.md) và bảng trạng thái này.
- **18/12/2026 (F6-01 & F6-02):**
  - Hoàn tất RE giao thức `CGachaponSingleton` ([re-gachapon-protocol.md](re-gachapon-protocol.md)): chứng minh **F6-01 Quay BingBing (`럭키빙빙`)** bị Nexon tắt cứng bằng `0x4960a0 = xor al, al` + gỡ 14 ảnh trong `KR 00967`.
  - Triển khai động cơ Gachapon dùng chung (`kr-wire` + `f6_gachapon.rs` + `Store::f6_gachapon_spin_atomic` SQLite nguyên tử + bán Búa bằng Lucci miễn phí trong `TLShop`).
  - Nghiệm thu **F6-02 Đập trứng may mắn (`TRỨNG BÍ ẨN BÙM BÙM`)** đạt **`PASS WINE THẬT`** trên Wine cô lập 2 phiên: mở bảng, hiện đủ 5 quả trứng màu (`"Egg/Basic"`), bấm `TRỨNG MỚI` (`C→S 572`), bấm đập trứng (`C→S 568 → S→C 290` với Windows OLE `DATE` thật) trừ búa sống `05 → 04` + nhận quà thật trong SQLite, tắt game đăng nhập lại giữ nguyên búa & vật phẩm.
  - Hồi sinh và nghiệm thu **F6-01 Quay BingBing (`BINGBING MAY MẮN`)** đạt **`PASS WINE THẬT`** trên client nâng cấp **L10n v14** (đã có nút `N.VỤ CLAN` sắc nét mới): phát hiện 10 hoạt ảnh thẻ nhân vật `Gachapon/*` & khung `S_DlgLot01..04` + âm thanh vẫn còn nguyên trong `KR 00967`; viết `tools/f6_bingbing_assets.py` nạp nút `GlobalUI/BtBingBing` gốc từ Boom VN `vn-116` + `Shop/S_BtLotGetFive` theo đúng thứ tự binary-search `.idx` và vá 2 byte `0x4960a7`; xác nhận quay thẻ `C→S 562 → S→C 290` lật ra `Lo xo (x10)`, trừ vé `7→6` sống và hiện đủ trong Túi đồ sau đăng nhập lại. Ghi nhận 1 chuỗi L10n nhỏ chưa dịch (`ChoiceGachaponCard0` khi di chuột lên thẻ) để đánh bóng đợt L10n sau.
- **18/12/2026 (F6-03):**
  - Hoàn tất RE nhị phân `CMagicMarketService` (`C→S 667` / `S→C 672` đủ 18 tag) và `CTLShopMgr` (`C→S 594` / `S→C 612`) tại [re-magicmarket-tlshop.md](re-magicmarket-tlshop.md).
  - Thêm giao dịch SQLite nguyên tử `Store::f6_exchange_items_atomic`, triển khai `f6_magic_market.rs` (Phân rã trừ thật Vé phân giải `151887` + vật phẩm → nhận Bột trắng/đỏ/vàng `151911..151913`; Chế tạo trừ thật bột → nhận Kim/Búa/Vé BingBing/Loa/Bom/Cần câu), sửa toàn bộ 3 lỗi thực chiến của `TLShop` (giải mã 18B `0x8EDA80`, sửa crash `tab_idx` ở `S→C 612 tag 1`, trừ thật `Đồng hồ cát 151248`, chặn mua lại ô `SOLD OUT` và giới hạn `Thay mới`).
  - Nghiệm thu **F6-03 `MagicMarket` & `TLShop`** đạt **`PASS WINE THẬT`** trên Wine cô lập 2 phiên L10n v14 (`01..07*.png` + kiểm tra Túi đồ & SQLite sau đăng nhập lại), toàn bộ test hồi quy & `tools/check_docs.py` xanh.
