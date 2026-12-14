# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP477](../evidence/checkpoints/records/CP477.json) · Wine 10 VI, KR 00967.
S1 `qa1129-pine780` (Rust `f72180d6`, [#1267](https://github.com/aquaplatinumberlitz/LANBoom/pull/1267)), LANBoom `player372`.
**Forest02 và Forest14 đã hết chờ thêm một phút khi hòa.**
Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `30830168353d` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 91 | 85 | 4 | 4 | 0 | 0 | 0 | 87 |
| P1 | 78 | 54 | 2 | 2 | 0 | 0 | 0 | 76 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 176 | 144 | 6 | 6 | 0 | 0 | 0 | 170 |

Lô: `qa1129-new790`, `qa1129-new789:PVP-TIME-FOREST14`, `qa1129-new789:CAPTAIN-TIME-FOREST14`.
FAIL bổ sung: không.

<!-- end counts -->

new789: Forest14 đạt ở 121/122 giây. Forest02 122 giây cả hai mode,
đủ hai khoản +50 nhưng báo FAIL ở chữ HÒA máy A do nền xuyên bảng.
Giữ ảnh và kết quả gốc; cần chấm lại trên Wine sau khi đổi cách so nét chữ.

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest02 và 14: 2v2 đạt, hòa đúng giờ, +50 mỗi người. | Bản đồ khác. |
| Săn thủ lĩnh | Hai bản đồ cùng chốt đúng giờ, 2v2 đúng đội thắng. | Ba màu, cờ, chọn vai đầu, hồi sinh. |
| Multiplayer, lifecycle | 2 Account + 2 Guest, 16 khoản khớp qua 4 ván. 12/12 ảnh khách mới vào sai map, đúng trước trận. | Kiểm #1268, nối lại, Internet, tray, DPI, EN/KO. |
| Monster | Chưa chơi trên cặp gói này. | Lệch quái, đợt sau, thắng đủ map. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Ảnh và hành vi sau multiplayer. |

**Lịch sử, không chuyển điểm.** S1 strong760 `9919b6edc9c3`:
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

**Sổ lỗi từ CP413:** 85 phát hiện, 70 có sửa, 68 kiểm lại đạt, 17 còn mở.
#84 trễ hòa 02/14 đã sửa; #85 ảnh bản đồ ban đầu sai đang thử bản vá.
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
