# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP464](../evidence/checkpoints/records/CP464.json) · Wine 10 VI, KR 00967.
S1 `qa1129-kill647` (#1242, `d61e3c5e`), LANBoom `player372`.
Bốn máy: kết quả và thưởng 2v2 đúng. KILL đúng, SAVE còn sai.
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `fa1804d1a9b8` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 62 | 56 | 2 | 2 | 0 | 0 | 0 | 60 |
| P1 | 71 | 47 | 2 | 1 | 1 | 0 | 0 | 69 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 140 | 108 | 4 | 3 | 1 | 0 | 0 | 136 |

Lô: `qa1129-touch652`, `qa1129-save650`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest07 2v2: D hạ A, C còn sống nên trận tiếp tục. Bốn máy thấy KILL 01. | D cứu A thành công nhưng SAVE vẫn 00. |
| Săn thủ lĩnh | D hạ A, nhận vai, ván sau D bị loại thì thua dù B còn sống. KILL 01 → 00. | Cờ, chọn ngẫu nhiên, hồi sinh. |
| Multiplayer | Bốn ca, năm trận, 20 khoản thưởng đúng. | Rớt chủ trong trận, đăng nhập lại. |
| Monster | Chưa kiểm trên S1 này. | Đồng bộ, đợt sau, thắng ngoài Golem. |
| Shop và trang bị | Kiểm dữ liệu 8.165 dòng, 373 map. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Account và Guest cùng phòng. | Chuyển tài khoản, resize, tray, EN/KO. |

live649 bị hiệu ứng lên cấp che ảnh B. Dùng touch652: lưu ảnh bị che rồi đọc lại sau hiệu ứng.

**Lịch sử, không chuyển điểm.** [CP463](../evidence/checkpoints/records/CP463.json)
S1 `9b2f88c53099`: player372 đạt 3 P0. Cùng S1, player403 `700793f0bc10`
thắng Golem trực tiếp và qua boss, thua đúng khi cả hai bị loại. low633 lệch
11,68% trực tiếp (BLOCKED), 11,56% sau boss, đỉnh 25,66% (FAIL).
Giảm luồng đồ họa ở soft642 vẫn BLOCKED cả hai: 14,94% và 13,26%.
[CP462](../evidence/checkpoints/records/CP462.json)
S1 `b98b57f689c9`, player372: 5/5 gồm hòa cùng chết, hết giờ 122 giây hai mode,
2v2. back639 tái hiện lỗi không chuyển vai. Với player403, 8 P0 đạt gồm
dữ liệu, đòn trúng trên Snow/Turtle/Pen/Seal, thua Golem và thắng trực tiếp
hoặc qua boss. sync625 FAIL cả hai đường: lệch 17,75% và 13,45% (ngưỡng 8%).
[CP461](../evidence/checkpoints/records/CP461.json) trên `b584633e84cb`:
60 đã chạy, 56 PASS, 4 FAIL và 3 BLOCKED riêng. Đã thử tray, Guest → Account,
tặng, bán, xóa, gắn/tháo hai boom, Pet và thuê.

**Sổ lỗi từ CP413:** 76 phát hiện, 61 có sửa, 59 kiểm lại đạt, 17 còn mở.
Còn cờ và SAVE, rớt chủ, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, nhãn nhận quà,
ngắt chữ ở mô tả cờ và cảnh báo lệch đội.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), Săn thủ lĩnh 2v2 (phân biệt thành viên
và đội trưởng), rớt chủ (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
