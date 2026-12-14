# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP474](../evidence/checkpoints/records/CP474.json) · Wine 10 VI, KR 00967.
S1 `qa1129-combo732` (mã Rust trùng `6fe3c669`, PR #1259), LANBoom `player403`.
**P0: sau boss, hai máy thấy Golem lệch tới 27,34% (ngưỡng 25%).**
Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `67db7a41972a` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 80 | 74 | 22 | 21 | 1 | 0 | 1 | 57 |
| P1 | 74 | 50 | 2 | 2 | 0 | 0 | 1 | 71 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 161 | 129 | 24 | 23 | 1 | 0 | 2 | 135 |

Lô: `qa1129-test736`, `qa1129-reverse739`, `qa1129-lane744`, `qa1129-pen746`, `qa1129-bridge748`, `qa1129-retreat751`, `qa1129-far753`, `qa1129-anchor754`, `qa1129-gap755`.
FAIL bổ sung: không.

<!-- end counts -->

Giữ cả lượt BLOCKED khi cùng ID đã đạt ở lượt khác. Hai ca dò
ngoài bảng: REVERSE-SYNC đổi chủ (đỉnh 21,25%) và PEN-CENTER
(ba lần không dọn đủ sáu chim khi cả đội còn sống).

| Nhóm | Bằng chứng trên S1 này | Còn thiếu |
|---|---|---|
| Monster | Golem thắng và thua trực tiếp lẫn sau boss. Đúng HP, giờ, thưởng; cả hai chiều rời. | Lệch vị trí sau boss; thử thêm các map. |
| Đợt quái | Snow 5 → 4; Pen trúng; Turtle hạ sao phụ và bắt buộc ở far753, bridge748 chỉ sao phụ. Cả 4 map kể cả Seal đã thử thua. | Seal chưa đạt đòn trúng; đợt sau và thắng. |
| PvP thường¹ | Forest07: rời 1v1; rớt chủ 2v2 vẫn chơi. | Đồng hồ, map khác. |
| Săn thủ lĩnh¹ | Forest07 1v1, 2v2 rớt chủ, KILL và chuyển vai. | Cờ, chọn vai đầu, hồi sinh. |
| Multiplayer¹ | Chủ rớt ở phòng và giữa trận, vào lại phòng. | Internet, nối lại ván. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Hai Account; thêm hai Guest¹. | Đổi tài khoản, resize, tray, EN/KO. |

¹ Cùng S1, player372 `e39517a4dd1c`, [CP473](../evidence/checkpoints/records/CP473.json):
9 P0 đạt, tách khỏi bảng. cut735, cap740, four743 (chỉ PVP-FOUR-DROP),
roles745 (6 trận 2v2 đủ 24 khoản). Đã loại báo sai EOF lúc chủ ý ngắt
chủ Săn thủ lĩnh ở four743, kiểm lại bằng roles745.

**Lịch sử, không chuyển điểm.** [CP471](../evidence/checkpoints/records/CP471.json)
S1 `7d915346d7ac`, player403: 6/9 P0. Ba FAIL cùng lỗi #82: tự thoát
bóng sau boss khi cả hai ở lại hoặc một người rời. clock726 `5c47035e39d8`
cùng client: play727 thua đúng khi còn cả hai và khi khách rời; chủ rời
hết giờ trước chuyển màn, đường thắng bị loại sớm. lag733 vào thẳng Golem
đạt, qua boss BLOCKED (lệch trung vị 10,63%).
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

**Sổ lỗi từ CP413:** 82 phát hiện, 68 có sửa, 66 kiểm lại đạt, 16 còn mở.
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
