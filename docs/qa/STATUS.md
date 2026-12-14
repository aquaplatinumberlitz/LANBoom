# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP471](../evidence/checkpoints/records/CP471.json) · Wine 10 VI, KR 00967.
S1 `qa1129-stale699` (#1253), LANBoom `player403`.
**Monster: sau boss, người chơi mắc bóng rồi tự thoát khi không ai cứu.**
Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `7d915346d7ac` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 76 | 70 | 9 | 6 | 3 | 0 | 0 | 67 |
| P1 | 73 | 49 | 0 | 0 | 0 | 0 | 0 | 73 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 156 | 124 | 9 | 6 | 3 | 0 | 0 | 147 |

Lô: `qa1129-control705`, `qa1129-actors715:BOSS-EXIT-ROSTER`, `qa1129-retry722`, `qa1129-late720`, `qa1129-both724`.
FAIL bổ sung: không.

<!-- end counts -->

Ba FAIL cùng lỗi #82: tự thoát bóng sau boss khi còn hai người hoặc
một người (cả hai hướng rời). Vào thẳng Golem thua đúng.
actors715 chủ rời bị BLOCKED do lệch ô, thay bằng retry722 đúng vị trí.

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Chưa chấm trên cặp gói này. | 2v2, rời trận, hết giờ. |
| Săn thủ lĩnh | Xem lịch sử riêng bên dưới. | Cờ, chọn vai, hồi sinh. |
| Multiplayer | Hai máy, hai hướng rời khi đánh boss. | Mất kết nối, đổi chủ. |
| Monster | MonWarsBBR → MonGolem01. | Đồng bộ, đợt sau, thắng ngoài Golem. |
| Shop và trang bị | Kiểm dữ liệu 8.165 dòng, 373 map. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Hai Account và về sảnh. | Guest, chuyển tài khoản, resize, tray, EN/KO. |

**Lịch sử, không chuyển điểm.** [CP470](../evidence/checkpoints/records/CP470.json)
S1 `16f4f8ebe3e1`, player372: #81 Forest12 đã sửa (#1255), PvP 185 → 121 giây,
Săn thủ lĩnh 186 → 122, hai ván hòa đúng thưởng. Trên S1 `86df4772bc8a`
cùng player372, four721 đã kiểm lại chuyển vai Forest07, đủ 8 khoản,
KILL của D 01 → 00 trên bốn máy. Chưa có cờ riêng.
[CP469](../evidence/checkpoints/records/CP469.json)
S1 `7d915346d7ac`, player403: #80 hết hiện người đã rời khi chuyển màn
hai chiều (clean701, tám ảnh). control705 đạt 3/3 P0, thắng Golem sau
boss, thua khi rời một người. PR #1253 đã gộp. Gói timer712 tách riêng.
[CP468](../evidence/checkpoints/records/CP468.json)
S1 `86df4772bc8a`, player403: 8/9 P0 đạt. #79 đã sửa, khách đánh được boss
khi chủ rời. #80 FAIL cả hai chiều ở solo698 / ghost700 dù qua màn.
Cùng S1, player372: forest697 đạt 4/6, gồm rời trận ở hai mode, cứu
đồng đội và PvP Forest12. Sau sửa công cụ, captain706 đạt 2v2 Forest12.
Chuyển vai bị ngắt trước trận: phòng lên muộn, sau đó four708 hết
48 giây chờ máy D. clocks707 tái hiện #81 ở cả hai mode.
[CP467](../evidence/checkpoints/records/CP467.json)
S1 `7e2d5a87da89`. player403: 6 P0 đạt, #78 đặt được boom khi chỉ
còn một người; aim690 tái hiện #79. player372: four682 5/5 P0 qua
sáu ván 2v2. Rời trận, KILL, SAVE, chuyển vai và lên cấp đạt.
[CP466](../evidence/checkpoints/records/CP466.json)
S1 `eb29c94a5b78`, player372: check669 5/5 qua 6 trận, 24 khoản, 88 nhãn.
#77 đội trưởng rời chốt trận ngay; thường chờ loại đồng đội. Chưa thấy
hồi sinh sau 22 giây. Cùng S1, player403: lone675 tái hiện #78 hai chiều.
[CP465](../evidence/checkpoints/records/CP465.json)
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

**Sổ lỗi từ CP413:** 82 phát hiện, 67 có sửa, 65 kiểm lại đạt, 17 còn mở.
Cần kiểm lại #82 sau khi sửa đường chuyển màn.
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
