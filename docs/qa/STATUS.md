# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP460](../evidence/checkpoints/records/CP460.json) · Wine 10 VI, KR 00967.
S1 đầy đủ `qa1123-build559` (#1230, `abb79821`), LANBoom `player372`.
**Đề RC3: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `b584633e84cb` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 58 | 53 | 24 | 24 | 0 | 0 | 3 | 31 |
| P1 | 68 | 44 | 15 | 15 | 0 | 0 | 0 | 53 |
| P2 | 7 | 5 | 5 | 4 | 1 | 0 | 0 | 2 |
| Tổng | 133 | 102 | 44 | 43 | 1 | 0 | 3 | 86 |

Lô: `qa1123-visual560`, `qa1129-sync561`, `qa1129-wave563`, `qa1129-seal566`, `qa1123-bomb567`, `qa1123-shop568`, `qa1123-launch569`, `qa1123-unlock570`, `qa1123-desk571`, `qa1123-pet572`, `qa1123-swap573`, `qa1123-rent574`, `qa1123-visual575`, `qa1129-hits576`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Đã kiểm trên cặp gói trên | Chưa đạt hoặc chưa kiểm |
|---|---|---|
| Gameplay, map | Dữ liệu 373 map. Hai máy thấy đội hình Pen, Seal, Turtle, Snow. Pen có 3 đòn trúng; Turtle và Snow cùng ghi nhận 2 quái bị loại mỗi map. Golem thắng trực tiếp và qua boss, mỗi người +100 EXP/+100 vàng mỗi trận. Thanh máu và đồng hồ chuyển màn đạt. | Seal chưa trúng khi cả hai cùng sống. Chưa xác nhận thắng cả bốn map. Còn các đợt sau, AI và các mode/map công khai. |
| Multiplayer | Hai máy khớp kết quả và thưởng. Relay không từ chối hoặc để quá hạn gói trong hai cửa sổ đo. | Vị trí Golem lệch 12,98% và 8,20% (ngưỡng 8%); cả hai BLOCKED. Đổi chủ, nối lại và PvP cần kiểm riêng. |
| Shop | 8.165 dòng dữ liệu; mua 9.900 Xu, bán, hủy/xóa, đăng nhập lại và tặng đúng người. Túi Unlock All trống trước mua, Xu giữ 999.999. | FAIL `visual575`: «Người nhận» chạm ô; bản VI mới có «Tặng cho» (#1204), cần chạy riêng. Không ngoại suy hình toàn Shop. |
| Trang bị | Hai mẫu boom 295/310 cấp sẵn gắn, đặt trong trận, tháo. Đổi Pet, cho ăn, kiểm nhãn thuê. | Mua Dragoni, hết hạn thật, tác dụng 217 trên máy khác, mở túi và hình chi tiết áo/cánh. |
| Lifecycle | Guest → Account, Back, mở lại, tray, dừng S1. Ẩn 20 giây: tối đa 347 ms. Cố ý ngắt nhịp gây lỗi 10, thử lại được. | Chưa xác lập nguyên nhân hai lần rớt cũ. Thiếu restart, resize, EN/KO. |

**Sổ lỗi từ CP413:** 67 phát hiện, 56 có sửa, 54 đã kiểm lại đạt, 13 còn mở
(gồm 2 sửa một phần). So CP459 thêm nhãn hòa PvP (#1229), boom, áo và lớp
phụ kiện (#1230). Không đếm lại nhãn quà cũ. Còn rớt chủ, mở lại sau xóa,
Back, giờ theo biến thể, lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly,
đứng ở kết quả Zombie, đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện.

**Lịch sử, không chuyển điểm:** stalemate555 `5cd072d67fa7`: hai phía
Forest07 hiện HÒA và nhận +50/+50 khi hết giờ. ai521 `ad989fbc80c0` 8/8 gồm chọn map,
AI đơn và 2v2. ai519 `e89a945772a8` tái hiện bot đứng yên 2/3 map có vật cản.
[CP458](../evidence/checkpoints/records/CP458.json): trên gói cũ 2v2
FLAKY vì một lần B trễ đăng nhập, MAP-EARLY chưa bắt kịp thời điểm.
[CP457](../evidence/checkpoints/records/CP457.json) thắng boss/Golem, lệch
Golem 9,54% và 9,77% vượt 8%. CP446–456 đã kiểm Zombie/Hồ ly, PvP,
Luyện tập, solo, năm map quái, cấp +15, mẫu Nón, boom, Pet, mua thiếu 1 Xu
hoặc đầy 160 ô, gắn/tháo, bán, xóa, tặng, 11 ca launcher và ba hộp thoại.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), Săn thủ lĩnh 2v2 (phân biệt thành viên
và đội trưởng), rớt chủ (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
