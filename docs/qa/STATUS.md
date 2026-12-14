# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP462](../evidence/checkpoints/records/CP462.json) · Wine 10 VI, KR 00967.
S1 `qa1129-forest615` (#1236, `317a9625`), LANBoom `player372`.
Forest07 hết chờ một phút sau 00:00. Còn thiếu dấu nhận biết đội trưởng.
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `b98b57f689c9` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 61 | 55 | 3 | 3 | 0 | 0 | 0 | 58 |
| P1 | 69 | 45 | 2 | 2 | 0 | 0 | 0 | 67 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 137 | 105 | 5 | 5 | 0 | 0 | 0 | 132 |

Lô: `qa1129-rematch616`, `qa1129-quad618`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Cùng bị loại: đúng bốn nhãn HÒA sau một ván hụt. Hết giờ: 122 giây, +50 EXP và +50 vàng mỗi người. | Chưa xác nhận hết giờ mọi map. |
| Săn thủ lĩnh | Hết giờ: cả hai HUD còn 8 giây rồi về 0, đúng thưởng và về phòng sau 122 giây. | Cờ, chuyển đội trưởng, hồi sinh. |
| 2v2 | Thường và Săn thủ lĩnh phân biệt đúng thành viên với đội trưởng. 32/32 nhãn kết quả trên bốn máy. | Kiểm chuyển vai giữa hai ván. |
| Monster | Xem gói 403 riêng bên dưới. | Đợt sau, đồng bộ, thắng các map ngoài Golem. |
| Shop và trang bị | Dữ liệu 8.165 dòng. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Mở lại client trong trận chưa kiểm. | Đổi chủ, reconnect, restart, resize, tray, EN/KO. |

**Cùng S1, LANBoom 403** `700793f0bc10` (reseal619, south622, ngoài bảng):
8 P0 riêng đạt gồm dữ liệu 373 map/8.165 dòng, trúng quái trên Snow, Turtle,
Pen, Seal, thua Golem và hai đường thắng Golem (trực tiếp và qua boss).
Seal lần đầu BLOCKED vì người chơi chết; đổi hướng rút rồi kiểm lại đạt.

**Lịch sử, không chuyển điểm** · [CP461](../evidence/checkpoints/records/CP461.json)
trên `b584633e84cb`: 60 ca đã chạy, 56 PASS, 4 FAIL, 3 BLOCKED riêng.
Thua năm map Monster đúng; Golem thắng trực tiếp và qua boss nhưng
lệch vị trí 12,98% và 8,20% (ngưỡng 8%). Đã thử Guest → Account, tray,
ẩn 20 giây, mở lại, tặng, bán, xóa, gắn và tháo hai boom, Pet và đồ thuê.
Nhãn người nhận còn lấn ô nhập. #1233 khắc phục văng Bắt trùm 1v1 và 2v2,
#1234 khắc phục hai dòng THUA khi cùng bị loại. team609 đổi chủ và vào lại
đúng phòng. flags613: hai Guest không thấy khác biệt trên đầu hai đội
trưởng so với PvP thường ở khung hình so sánh.

**Sổ lỗi từ CP413:** 73 phát hiện, 59 có sửa, 57 đã kiểm lại đạt, 16 còn mở
(gồm 2 sửa một phần). Còn rớt chủ, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, chỉ dấu đội trưởng,
ngắt chữ ở mô tả cờ và cảnh báo lệch đội.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), Săn thủ lĩnh 2v2 (phân biệt thành viên
và đội trưởng), rớt chủ (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
