# Trạng thái triển khai Full F6 (`feat/f6-full`)

> Cập nhật: **18/12/2026** · Nhánh: `feat/f6-full` (rẽ từ `origin/main` `8bb30a2d`) · Kế hoạch chi tiết: [PLAN.md](PLAN.md)

## Quy ước trạng thái

- `CHƯA LÀM` — Chưa bắt đầu RE/code.
- `DEMO/STUB CŨ` — Có code khung/demo từ đợt trước trên `main`, chưa đạt chuẩn chơi thật (không trừ nguyên liệu/không kiểm DB/mới mở bảng trống).
- `ĐANG RE` — Đang dịch ngược opcode & luồng UI từ `kr-full.exe`.
- `ĐANG CODE` — Đang viết Rust/DB + test đơn vị.
- `PASS WINE THẬT` — Đã nghiệm thu đủ: RE doc + `cargo test` xanh + ảnh chụp thao tác thật trên Wine cô lập + xác nhận túi đồ/DB sau relogin.

## Bảng theo dõi tổng quan (0/11 đạt `PASS WINE THẬT`)

| Mã | Tầng | Tính năng | Trạng thái | Hồ sơ RE | Bằng chứng Wine thật | Ghi chú thực tế |
|---|---|---|---|---|---|---|
| **F6-01** | 1 | Quay BingBing (`럭키빙빙`) | `ĐANG RE` | — | — | Bắt đầu RE `CBingBingDlg` / `CGachaponSingleton` / `S_BtLucky` / `S_DlgLot01..04`. |
| **F6-02** | 1 | Đập trứng may mắn (`알쏭달쏭 쾅쾅`) | `CHƯA LÀM` | — | — | Đủ 52 assets (`BtBasket`, `S_BtLuckyBasket`, `S_DlgBasketBg00..03`). |
| **F6-03** | 1 | `MagicMarket` & `TLShop` | `DEMO/STUB CŨ` | — | — | `TLShop` đã mua/trừ DB thật (~80%); `MagicMarket` đang là demo cộng đồ không trừ nguyên liệu — cần sửa thật. |
| **F6-04** | 1 | `Attendance` & `DailyMission` / `Quest` | `DEMO/STUB CŨ` | — | — | Đang ẩn nút; code cũ chỉ lưu RAM, không khóa ngày thật và không nối tiến độ trận. |
| **F6-05** | 2 | Drop The Tem (`DTT`) | `DEMO/STUB CŨ` | — | — | Mới mở bảng trống (`595→613`), chưa có quay/đổi điểm. |
| **F6-06** | 2 | `BigLuckBox` & `SelectionBox` | `CHƯA LÀM` | — | — | Đủ 42 + 10 assets. |
| **F6-07** | 2 | Ngọc Phép & Hũ Ngọc (`MMarble` / `MarbleCoin`) | `CHƯA LÀM` | — | — | Đủ 118 assets. |
| **F6-08** | 2 | Dừng thời gian (`TimeStop`) | `CHƯA LÀM` | — | — | Đủ UI `Shop/S_DlgTimeStop`. |
| **F6-09** | 3 | Battle Pass (`CAPass`) | `DEMO/STUB CŨ` | — | — | Đang ẩn nút; code cũ không kiểm điểm, thưởng hardcode trên RAM. |
| **F6-10** | 3 | Phòng Giao Dịch (`Exchange`) & Chợ Sách Phép | `CHƯA LÀM` | — | — | Cần SQLite transaction + Wine 2 client chống dupe. |
| **F6-11** | 3 | `LuckyCard`, `CAMarble`, `Bingo` | `DEMO/STUB CŨ` | — | — | `LuckyCard` (`216`) mới trả rỗng. |

## Nhật ký tiến độ

- **18/12/2026:** Khởi tạo worktree độc lập `/mnt/m2sata/lanboom-f6` (nhánh `feat/f6-full`), kiểm kê đầy đủ tài nguyên `KR 00967` + rà soát thực trạng `f6_live_events.rs`, lập [PLAN.md](PLAN.md) và bảng trạng thái này; bắt đầu RE **F6-01 Quay BingBing (`럭키빙빙`)**.
