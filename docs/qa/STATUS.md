# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP463](../evidence/checkpoints/records/CP463.json) · Wine 10 VI, KR 00967.
S1 `qa1129-next630` (#1239, `b4409886` → main `eed14cfa`), LANBoom `player372`.
Bốn máy: kết quả và thưởng 2v2 đúng. Còn thiếu cờ và số KILL.
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `9b2f88c53099` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 62 | 56 | 3 | 3 | 0 | 0 | 0 | 59 |
| P1 | 69 | 45 | 0 | 0 | 0 | 0 | 0 | 69 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 138 | 106 | 3 | 3 | 0 | 0 | 0 | 135 |

Lô: `qa1129-fours632:CAPTAIN-DUO`, `qa1129-fours632:PVP-FOUR`, `qa1129-retry635`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest07 2v2: A bị loại vẫn chơi, D bị loại thì đỏ thua. | Hòa, bỏ cuộc, map khác chưa kiểm lại. |
| Săn thủ lĩnh | 2v2: mất đội trưởng thì thua. D chạm vỡ bóng của A thì nhận vai ván sau; tự vỡ thì không. | Cờ, hồi sinh, KILL vẫn 00. |
| Multiplayer | 64/64 nhãn thắng thua, 16 giao dịch, về phòng và sảnh. | Đổi chủ, reconnect, restart. |
| Monster | Gói 403: thắng trực tiếp, qua boss, thua Golem. | Đồng bộ, đợt sau, thắng các map ngoài Golem. |
| Shop và trang bị | Kiểm dữ liệu 8.165 dòng, 373 map. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Account và Guest cùng phòng. | Chuyển tài khoản, resize, tray, EN/KO. |

Chuyển vai bị BLOCKED tại fours632 do D đi sớm; bảng dùng retry635 sau khi chờ tia nước tan.

**Cùng S1, client 403** `700793f0bc10` (low633, ngoài bảng): mỗi ván thắng
cộng đúng 100 EXP và 100 vàng mỗi người, thua +30/+30. Hai máy cùng đổi màu máu
ở đòn 5 và đặt lại đồng hồ sau đòn 10. Golem trực tiếp lệch 11,68% (BLOCKED),
sau boss 11,56%, đỉnh 25,66% (FAIL).

**Lịch sử, không chuyển điểm.** [CP462](../evidence/checkpoints/records/CP462.json)
S1 `b98b57f689c9`, player372: 5/5 gồm hòa cùng chết, hết giờ 122 giây hai mode,
2v2. back639 tái hiện lỗi không chuyển vai. Với player403, 8 P0 đạt gồm
dữ liệu, đòn trúng trên Snow/Turtle/Pen/Seal, thua Golem và thắng trực tiếp
hoặc qua boss. sync625 FAIL cả hai đường: lệch 17,75% và 13,45% (ngưỡng 8%).
[CP461](../evidence/checkpoints/records/CP461.json) trên `b584633e84cb`:
60 đã chạy, 56 PASS, 4 FAIL và 3 BLOCKED riêng. Đã thử tray, Guest → Account,
tặng, bán, xóa, gắn/tháo hai boom, Pet và thuê.

**Sổ lỗi từ CP413:** 75 phát hiện, 60 có sửa, 58 kiểm lại đạt, 17 còn mở.
Còn cờ và KILL, rớt chủ, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, nhãn nhận quà,
ngắt chữ ở mô tả cờ và cảnh báo lệch đội.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), Săn thủ lĩnh 2v2 (phân biệt thành viên
và đội trưởng), rớt chủ (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
