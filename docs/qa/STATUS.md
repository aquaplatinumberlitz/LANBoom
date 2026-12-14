# LANBoom · QA trước Open Beta · 15/12/2026

**Chưa đạt Open Beta.** [CP482](../evidence/checkpoints/records/CP482.json) · Wine 10 VI, KR 00967.
S1 fast829 + player813: chín trận Forest07 bốn máy, đủ 36 khoản
và 170 ô vàng đúng trên 34 ảnh. **P0 đồng bộ Golem vẫn FAIL** trên
player403. Tách kết quả theo gói; chưa nghiệm thu bản sau refactor #1275.
[Chi tiết](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `d26cb6f39918` · LANBoom `c84a77cc3c69` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 97 | 91 | 6 | 6 | 0 | 0 | 1 | 90 |
| P1 | 78 | 54 | 2 | 2 | 0 | 0 | 0 | 76 |
| P2 | 9 | 7 | 2 | 2 | 0 | 0 | 0 | 7 |
| Tổng | 184 | 152 | 10 | 10 | 0 | 0 | 1 | 173 |

Lô: `qa1129-group836`, `qa1129-save846`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP | 2v2, ba đội 2–2–2, chạm đối thủ và cứu đồng đội; chặn 2–1–1. | Map khác và hòa. |
| Săn thủ lĩnh | 2v2, chuyển vai qua ván, cứu A, D có SAVE 01. Chặn 2–1–1. | Cờ, hồi sinh. Ba đội: D vẫn đặt sau khi mất A, chưa rõ luật KR. |
| Multiplayer, lifecycle | Rớt chủ và vào lại cả hai mode, cả sau đổi vai. | Ready sớm, Internet, tray, DPI, EN/KO. |
| Monster, AI | Xem player403 bên dưới. | Lệch quái, đợt sau và thắng đủ map. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Ảnh và hành vi sau multiplayer. |

**Cùng S1, player403** `700793f0bc10`, không cộng vào bảng:
[CP481](../evidence/checkpoints/records/CP481.json) 7/7 phòng đúng,
thắng Golem cả hai đường, máu và giờ boss, bốn hướng rời. Lệch Golem
17,86% trung vị khi vào thẳng, đỉnh 24,55% sau boss. marker853 thua đủ
sáu map với ảnh HELP đồng thời (win839 thiếu ảnh Hải cẩu). Sau khi
hạ một Golem, chủ rời (repeat868) và khách rời (guest873) đều đạt;
migrate859 lỗi truy vấn của bộ kiểm, repeat868 thiếu ảnh đầu hướng khách.
aim856
hạ sao cầu và sao bắt buộc khi cả hai sống; ice842 có tử vong.
Snow tối đa 4/5 cột, Seal chưa hạ khi còn sống, Pen mới hạ 4/10.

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
