# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP461](../evidence/checkpoints/records/CP461.json) · Wine 10 VI, KR 00967.
S1 đầy đủ `qa1123-build559` (#1230, `abb79821`), LANBoom `player372`.
**Bảng dưới là mốc trước sửa.** Hai lỗi P0 đã sửa trên main `b72f1caa`; xem kết quả từng gói bên dưới.
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `b584633e84cb` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 61 | 55 | 38 | 35 | 3 | 0 | 3 | 20 |
| P1 | 69 | 45 | 17 | 17 | 0 | 0 | 0 | 52 |
| P2 | 7 | 5 | 5 | 4 | 1 | 0 | 0 | 2 |
| Tổng | 137 | 105 | 60 | 56 | 4 | 0 | 3 | 74 |

Lô: `qa1123-visual560`, `qa1129-sync561`, `qa1129-wave563`, `qa1129-seal566`, `qa1123-bomb567`, `qa1123-shop568`, `qa1123-launch569`, `qa1123-unlock570`, `qa1123-desk571`, `qa1123-pet572`, `qa1123-swap573`, `qa1123-rent574`, `qa1123-visual575`, `qa1129-hits576`, `qa1129-room577:ROOM-TEAM-EARLY`, `qa1129-room577:ROOM-QUIT`, `qa1129-room577:ROOM-HOST`, `qa1129-room577:READY-EARLY`, `qa1129-room577:READY-REPEAT`, `qa1129-pvp580`, `qa1129-rejoin584:ROOM-HOST-DROP`, `qa1129-mon587`.
FAIL bổ sung: CAPTAIN-DUO, CAPTAIN-START, PVP-DRAW.

<!-- end counts -->

| Nhóm | Đã kiểm trên cặp gói trên | Chưa đạt hoặc chưa kiểm |
|---|---|---|
| Gameplay, map | Dữ liệu 373 map. Hai máy thấy đội hình Pen, Seal, Turtle, Snow. Pen có 3 đòn trúng; Turtle và Snow cùng ghi nhận 2 quái bị loại mỗi map. Golem thắng trực tiếp và qua boss, mỗi người +100 EXP/+100 vàng mỗi trận. Thanh máu và đồng hồ chuyển màn đạt. | Seal chưa trúng khi cả hai cùng sống. Chưa xác nhận thắng cả bốn map. Còn các đợt sau, AI và các mode/map công khai. |
| Monster | Cả hai cùng thua đúng trên Snow, Pen, Seal, Turtle, Golem. | Vị trí Golem lệch 12,98% và 8,20% (ngưỡng 8%); cả hai BLOCKED. |
| PvP và phòng | Hai ván Forest07, bỏ cuộc hai chiều, đổi chủ, đăng nhập lại sau đóng chủ phòng, Ready sớm/lặp. | rejoin584: cả hai +50/+50 nhưng ảnh 019/020 đều THUA. Không suy nối lại giữa trận. |
| Săn thủ lĩnh | capt581 và capt585: chọn Bắt trùm, vào phòng, Ready, Start. | CA.exe văng sau Start trên cả hai và cả bốn máy. Không có bằng chứng đã chơi được. |
| Shop | 8.165 dòng dữ liệu; mua 9.900 Xu, bán, hủy/xóa, đăng nhập lại và tặng đúng người. Túi Unlock All trống trước mua, Xu giữ 999.999. | FAIL `visual575`: «Người nhận» chạm ô; bản VI mới có «Tặng cho» (#1204), cần chạy riêng. Không ngoại suy hình toàn Shop. |
| Trang bị | Hai mẫu boom 295/310 cấp sẵn gắn, đặt trong trận, tháo. Đổi Pet, cho ăn, kiểm nhãn thuê. | Mua Dragoni, hết hạn thật, tác dụng 217 trên máy khác, mở túi và hình chi tiết áo/cánh. |
| Lifecycle | Guest → Account, Back, mở lại, tray, dừng S1. Ẩn 20 giây: tối đa 347 ms. Cố ý ngắt nhịp gây lỗi 10, thử lại được. | Chưa xác lập nguyên nhân hai lần rớt cũ. Thiếu restart, resize, EN/KO. |

room577 báo sai khi cố tình đóng chủ; chỉ thay ca đó bằng rejoin584. PVP-DRAW
cũ chỉ kiểm DB và luồng; dùng ảnh để chấm FAIL. Giữ riêng bản thử sửa lỗi.

**Bản sửa, không cộng vào bảng:** nhánh QA `qa/multiplayer-1129-583`.

- #1233 `726b0f9b7e6e`: base594 qua 1v1, team609 Săn thủ lĩnh → PvP thường
  2v2 đúng hai biểu tượng, hai đội thắng khác nhau, bốn lượt về và thưởng mỗi ván.
  Loại kết quả PvP của team603 vì client nhớ Bắt trùm. Còn thiếu cờ, chuyển vai và hồi sinh.
- #1234 `98219cf26b96`: ko598 và kotest595 hiện HÒA cả hai máy,
  trả đúng +50/+50. mob602 qua hai đường thắng Golem, thua Snow và Golem.
  **Lỗi mới:** kotest595 và clock605 về 00:00 sau hai phút nhưng chốt hòa ở giây 186.

**Sổ lỗi từ CP413:** 72 phát hiện, 58 có sửa, 56 đã kiểm lại đạt, 16 còn mở
(gồm 2 sửa một phần). Còn rớt chủ, mở lại sau xóa,
Back, giờ theo biến thể, lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly,
đứng ở kết quả Zombie, đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện,
đồng hồ PvP/Săn thủ lĩnh, ngắt chữ ở mô tả cờ và cảnh báo lệch đội.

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
