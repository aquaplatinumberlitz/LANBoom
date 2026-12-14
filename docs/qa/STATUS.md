# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP478](../evidence/checkpoints/records/CP478.json) · Wine 10 VI, KR 00967.
S1 `qa1129-dash794` (Rust `d1a84ec0`, [#1268](https://github.com/aquaplatinumberlitz/LANBoom/pull/1268)), LANBoom `player372`.
**Forest02/14: 12/12 ảnh khách đầu tiên đúng map**, trước sửa 0/12.
Trung vị từ bấm vào đến lệnh tiếp theo giảm 5,20 → 1,77 giây.
Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `a12ddb89f675` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 91 | 85 | 10 | 10 | 0 | 0 | 1 | 80 |
| P1 | 78 | 54 | 0 | 0 | 0 | 0 | 0 | 78 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 176 | 144 | 10 | 10 | 0 | 0 | 1 | 165 |

Lô: `qa1129-gain795`, `qa1129-switch802`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest02/14 2v2; Forest07 đổi đội xóa Ready, chọn đội sớm đạt. | Hòa trên gói mới, map khác. |
| Săn thủ lĩnh | 02/14 2v2; 07 đổi đội, chuyển vai rồi mất chủ vẫn chơi tới khi thủ lĩnh bị loại. | Ba màu, cờ, chọn vai đầu, hồi sinh. |
| Multiplayer, lifecycle | 2 Account + 2 Guest, 24 khoản khớp qua 6 ván. Mất chủ 3 lần, vào lại đúng phòng. | Ready sớm BLOCKED (phòng tải xong trước khi bấm), Internet, tray, DPI, EN/KO. |
| Monster | Chưa chơi trên cặp gói này. | Lệch quái, đợt sau, thắng đủ map. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Ảnh và hành vi sau multiplayer. |

**Lịch sử, không chuyển điểm.** S1 pine780 `30830168353d`, player372:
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

**Sổ lỗi từ CP413:** 85 phát hiện, 71 có sửa, 69 kiểm lại đạt, 16 còn mở.
#85 ảnh bản đồ ban đầu sai đã sửa và kiểm lại trên 02/14. Cần kiểm thêm 12.
Còn cờ, rớt chủ khi thay bot, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, nhãn nhận quà,
ngắt chữ ở mô tả cờ và cảnh báo lệch đội.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), cờ và hồi sinh Săn thủ lĩnh,
rớt chủ khi thay bot (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
