# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP480](../evidence/checkpoints/records/CP480.json) · Wine 10 VI, KR 00967.
S1 `fast829` (#1272) + LANBoom `player813` (#1270): PvP ba đội đạt,
cảnh báo lệch đội một dòng ở cả hai mode. Cùng S1 với player403:
7/7 phòng Monster và AI hiện đúng map ngay khi vào, trước sửa sai
12/12. Vị trí Golem sau boss còn lệch. [Chi tiết](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `d26cb6f39918` · LANBoom `c84a77cc3c69` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 94 | 88 | 1 | 1 | 0 | 0 | 1 | 92 |
| P1 | 78 | 54 | 0 | 0 | 0 | 0 | 0 | 78 |
| P2 | 9 | 7 | 2 | 2 | 0 | 0 | 0 | 7 |
| Tổng | 181 | 149 | 3 | 3 | 0 | 0 | 1 | 177 |

Lô: `qa1129-group836`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest07 2–2–2 đủ 36 nhãn, sáu khoản. Chặn 2–1–1. | Hòa, đổi đội, map khác. |
| Săn thủ lĩnh | Chặn 2–1–1; 2–2–2 đủ tiền và nhãn, D vẫn đặt sau khi A bị loại. | Quyền đồng đội sau khi mất thủ lĩnh, cờ, hồi sinh. |
| Multiplayer, lifecycle | 2 Account + 4 Guest. | Ready sớm, rớt chủ, Internet, tray, DPI, EN/KO. |
| Monster | Xem cặp gói riêng bên dưới. | Lệch quái, đợt sau, thắng đủ map. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Ảnh và hành vi sau multiplayer. |

**Cùng S1, player403** `700793f0bc10`: play832 7 PASS (AI hai người,
ba đội hình quái, hạ Golem, máu và giờ boss), 2 BLOCKED (Gấu tuyết
4/5 cột giữa, lệch Golem sau boss đỉnh 24,55%). Không cộng vào bảng.

**Lịch sử, không chuyển điểm.** [CP479](../evidence/checkpoints/records/CP479.json)
S1 dash794 `a12ddb89f675`, player813: Forest12 2v2 đúng 6/6 ảnh đầu;
Forest07 đổi vai, hạ và cứu đúng KILL/SAVE, 24 khoản qua sáu trận.
Cảnh báo PvP FLAKY (fit814 máy C không lên cửa sổ, refit834 đạt).
Cùng S1, player372 `e39517a4dd1c`:
six810 PvP Forest07 2–2–2 đủ 36 nhãn, sáu khoản. Săn thủ lĩnh cùng
kết quả nhưng D vẫn đặt được khi A bị loại, chưa rõ luật KR (BLOCKED).
[CP478](../evidence/checkpoints/records/CP478.json) 02/14 đúng 12/12 ảnh
đầu, đổi đội xóa Ready, mất chủ và vào lại đạt. Player403 `700793f0bc10`:
snow806 Golem sau boss, HP và giờ đạt; vào thẳng lệch 15.188 pixel
(BLOCKED), Gấu tuyết hạ 3/5. Ảnh đầu 4/4 sai map trước #1272.

S1 pine780 `30830168353d`, player372:
new790 và redraw798 đạt 8/8 trận Forest02/14 (2v2 và hòa ở 121/122 giây,
16 nhãn HÒA, tám khoản +50). Giữ hai FAIL đọc nhãn cũ của new789.
Lỗi ảnh đầu phát hiện riêng: 12/12 ảnh khách hiện Forest07 trên new790.
S1 strong760 `9919b6edc9c3`:
player372, [CP476](../evidence/checkpoints/records/CP476.json) 20 ván Forest07/12,
80 khoản đúng sau sửa #83 (chốt sớm khi còn ba đội). Forest02/14:
2v2 đạt cả hai mode, khách thấy Forest07 lúc mới vào; PvP 02 và
Săn thủ lĩnh 14 chốt trễ 186 giây. Cùng S1, player403 `700793f0bc10`:
seal776 đạt Seal, thắng sau boss và sáu ca thua. Snow bị gián đoạn 77,67 giây;
snow787 trúng ID 8 ba lần, hết giờ cả hai nhận +30. mon768 lệch Golem
22,92% trực tiếp, 16,49% sau boss (cả hai BLOCKED).

S1 `67db7a41972a`, player372:
[CP473](../evidence/checkpoints/records/CP473.json) đã kiểm 9 P0 rời trận và mất chủ.
Cùng S1, player403 `700793f0bc10`:
[CP474](../evidence/checkpoints/records/CP474.json) Golem thắng và thua cả
trực tiếp lẫn sau boss, HP và giờ đúng. Snow 5 → 4, Pen trúng, Turtle
hạ sao phụ và bắt buộc ở far753, Seal chưa đạt khi cả hai sống.
early757: vào thẳng Golem BLOCKED, sau boss vẫn FAIL 27,59% (ngưỡng 25%).

[CP470](../evidence/checkpoints/records/CP470.json)
S1 `16f4f8ebe3e1`, player372: #81 Forest12 đã sửa (#1255), PvP 185 → 121 giây,
Săn thủ lĩnh 186 → 122, hai ván hòa đúng thưởng. Trên S1 `86df4772bc8a`
cùng player372, four721 đã kiểm lại chuyển vai Forest07, đủ 8 khoản,
KILL của D 01 → 00 trên bốn máy. Chưa có cờ riêng.
[CP461–469](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md):
đã kiểm riêng từng gói các lỗi #77–80 (xử thua khi đội trưởng rời,
đặt boom một người, quyền quái, người rời xuất hiện lại). Các gói cũ
có ca đạt cho Snow, Pen, Seal, Turtle, Golem, 2v2, KILL/SAVE, lên cấp,
tray, Guest → Account, tặng/bán/xóa, hai boom, Pet và thuê. Chưa xác
nhận hết map, danh mục hay hiệu ứng hai phía.

**Sổ lỗi từ CP413:** 85 phát hiện, 72 có sửa, 70 kiểm lại đạt, 15 còn mở.
#85 đã kiểm lại cả PvP, Monster và AI; cảnh báo lệch đội đã gọn.
Còn cờ, rớt chủ khi thay bot, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, nhãn nhận quà,
ngắt chữ ở mô tả cờ.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), cờ và hồi sinh Săn thủ lĩnh,
rớt chủ khi thay bot (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
