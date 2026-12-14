# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP481](../evidence/checkpoints/records/CP481.json) · Wine 10 VI, KR 00967.
S1 fast829 + player403: thắng Golem trực tiếp và sau boss, kiểm cả
bốn hướng rời trận. **FAIL đồng bộ Golem**, 5 ca BLOCKED. Đang kiểm
PvP và Săn thủ lĩnh bốn máy với player813 trên cùng S1.
[Chi tiết](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `d26cb6f39918` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 94 | 88 | 18 | 17 | 1 | 0 | 4 | 72 |
| P1 | 78 | 54 | 2 | 2 | 0 | 0 | 1 | 75 |
| P2 | 9 | 7 | 0 | 0 | 0 | 0 | 0 | 9 |
| Tổng | 181 | 149 | 20 | 19 | 1 | 0 | 5 | 156 |

Lô: `qa1129-play832`, `qa1129-win839`, `qa1129-ice842`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| Monster, AI | 7/7 ảnh phòng đúng. Hai đường thắng Golem, năm màn thua, máu và giờ boss, Pen hạ 4. | Lệch Golem trực tiếp 17,86% trung vị, sau boss đỉnh 24,55%. Snow tối đa 4/5 cột; Rùa, Seal chưa đạt còn sống; Seal thua thiếu ảnh HELP. |
| Multiplayer, lifecycle | Rời Golem và boss cả hai chiều, kiểm giao quyền và 8 khoản. | Ready sớm, reconnect, Internet, tray, DPI, EN/KO. |
| PvP, Săn thủ lĩnh | Xem player813 bên dưới. | Cờ, hồi sinh, luật mất thủ lĩnh khi còn đồng đội. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Ảnh và hành vi sau multiplayer. |

**Cùng S1, player813** `c84a77cc3c69`: [CP480](../evidence/checkpoints/records/CP480.json)
group836 3 PASS, 1 BLOCKED. Forest07 ba đội 2–2–2 đủ 36 nhãn và
sáu khoản mỗi mode. Săn thủ lĩnh: D vẫn đặt sau khi A bị loại, chưa rõ
luật KR. Chặn lệch đội 2–1–1 cả hai mode, cảnh báo một dòng. Không cộng vào bảng.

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

[CP470–477](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md):
từng xác nhận hai chiều rời và ngắt, cứu đồng đội, thắng và thua
Golem, qua cầu Đấu Rùa, chốt trận đúng giờ ở Forest02/12/14, bốn đội
Forest07. Không dùng các lượt đạt cũ để xóa lỗi hoặc BLOCKED hiện tại.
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
