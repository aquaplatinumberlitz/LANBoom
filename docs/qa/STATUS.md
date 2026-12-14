# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP475](../evidence/checkpoints/records/CP475.json) · Wine 10 VI, KR 00967.
S1 `qa1129-strong760` (Rust `c1a391a2`, PR #1263), LANBoom `player372`.
**Đã sửa #83: Săn thủ lĩnh không còn trao thắng khi vẫn còn ba đội.**
Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `9919b6edc9c3` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 85 | 79 | 10 | 10 | 0 | 0 | 0 | 75 |
| P1 | 74 | 50 | 0 | 0 | 0 | 0 | 0 | 74 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 166 | 134 | 10 | 10 | 0 | 0 | 0 | 156 |

Lô: `qa1129-qa762`, `qa1129-exit764`.
FAIL bổ sung: không.

<!-- end counts -->

12 ván Forest07 với 48 khoản khớp số dư. Mỗi lô dùng bốn client,
chỉ mở lại chủ khi chủ ý ngắt. Lô trước sửa không tính vào bảng.

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Bốn màu: xanh lá thắng; chủ rời sớm, đỏ thắng. 2v2 rớt chủ. | Cứu, tiếp xúc, map khác. |
| Săn thủ lĩnh | Bốn màu: đúng đội, đúng lúc, kể cả chủ rời đầu/cuối. 2v2 chuyển vai, rớt chủ trước/sau chuyển. | Cờ, chọn vai đầu, hồi sinh. |
| Multiplayer, lifecycle | Hai Account, hai Guest, mở lại vào đúng phòng. | Nối lại ván, Internet, tray, DPI, EN/KO. |
| Monster | Chưa chơi trên gói này. | Lệch quái, đợt sau, thắng đủ map. |
| Shop và trang bị | Dữ liệu 8.165 dòng, 373 map. | Ảnh và hành vi sau multiplayer. |

**Lịch sử, không chuyển điểm.** S1 `67db7a41972a`, player372:
three758 xử sai cả thắng thua và thưởng sau một báo chết (#83).
[CP473](../evidence/checkpoints/records/CP473.json) đã kiểm 9 P0 rời trận và mất chủ.
Cùng S1, player403 `700793f0bc10`:
[CP474](../evidence/checkpoints/records/CP474.json) Golem thắng và thua cả
trực tiếp lẫn sau boss, HP và giờ đúng. Snow 5 → 4, Pen trúng, Turtle
hạ sao phụ và bắt buộc ở far753, Seal chưa đạt khi cả hai sống.
early757: vào thẳng Golem BLOCKED, sau boss vẫn FAIL 27,59% (ngưỡng 25%).

[CP471](../evidence/checkpoints/records/CP471.json)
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

**Sổ lỗi từ CP413:** 83 phát hiện, 69 có sửa, 67 kiểm lại đạt, 16 còn mở.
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
