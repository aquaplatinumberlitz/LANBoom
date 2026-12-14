# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP466](../evidence/checkpoints/records/CP466.json) · Wine 10 VI, KR 00967.
S1 `qa1129-caps668` (#1246, `24b17e3c`), LANBoom `player372`.
Đã sửa #77: đội trưởng rời trận 2v2, đội kia thắng ngay.
PvP thường vẫn tiếp tục. Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `eb29c94a5b78` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 65 | 59 | 5 | 5 | 0 | 0 | 0 | 60 |
| P1 | 71 | 47 | 0 | 0 | 0 | 0 | 0 | 71 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 143 | 111 | 5 | 5 | 0 | 0 | 0 | 138 |

Lô: `qa1129-check669`.
FAIL bổ sung: không.

<!-- end counts -->

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest07 2v2: B bỏ cuộc, chỉ chốt khi C bị loại. | Hòa, rớt kết nối, map khác. |
| Săn thủ lĩnh | B bỏ cuộc hoặc bị hạ thì thua. D hạ A, nhận vai ván sau. | Cờ, chọn ngẫu nhiên, hồi sinh. |
| Multiplayer | B về sảnh, ba người còn lại nhận kết quả, thưởng và về phòng. | Rớt chủ giữa trận 2v2, đăng nhập lại. |
| Monster | Chưa chạy lại trên gói này. | Đồng bộ, đợt sau, thắng ngoài Golem. |
| Shop và trang bị | Kiểm dữ liệu 8.165 dòng, 373 map. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Account và Guest cùng phòng. | Chuyển tài khoản, resize, tray, EN/KO. |

check669: 5/5 ca chơi, 6 trận, 24 bút toán, 88 nhãn đúng trên 22 ảnh.
Mở 4 máy mất 62,21 giây, dùng lại 0,38–0,43 giây mỗi ca.

**Lịch sử, không chuyển điểm.** [CP465](../evidence/checkpoints/records/CP465.json)
S1 `b1301402459e`, player372: 4/4, 80 hàng KILL/SAVE đúng. exit664 tái hiện #77.
Cùng S1, player403: coop662 đạt 8/8 runtime, gồm đòn trúng Snow/Turtle/Seal/Pen,
thắng Golem trực tiếp và sau boss, thua Pen/Golem. pair666: máu và đồng hồ
đạt; đồng bộ BLOCKED 8,06%/10,115% (ngưỡng 8%).
[CP464](../evidence/checkpoints/records/CP464.json)
S1 `fa1804d1a9b8`, player372: 3/4 đạt, SAVE 00 dù cứu được đồng đội.
cut660: rời trận, rớt chủ phòng chờ và giữa trận; khách tiếp quản,
chủ vào lại phòng cũ. Không suy ra nối lại trận hoặc Internet thật.
[CP463](../evidence/checkpoints/records/CP463.json)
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

**Sổ lỗi từ CP413:** 77 phát hiện, 63 có sửa, 61 kiểm lại đạt, 16 còn mở.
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
