# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `fix/backdrop-slot-1123` · `bfe1f67e`.
[CP449](../evidence/checkpoints/records/CP449.json): gắn và tháo riêng bốn ô
trang trí. T1: 37 Rust, danh mục, giới hạn chữ. P0 lệch Golem vẫn mở.

<!-- counts -->

S1 `f378796e5a0a` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 51 | 46 | 18 | 15 | 2 | 1 | 1 | 32 |
| P1 | 62 | 34 | 18 | 18 | 0 | 0 | 0 | 44 |
| P2 | 7 | 5 | 4 | 4 | 0 | 0 | 0 | 3 |
| Tổng | 120 | 85 | 40 | 37 | 2 | 1 | 1 | 79 |

Lô: `qa1123-green282`, `qa1123-set283`, `qa1123-bg284`, `qa1123-old285`, `qa1123-sale286`, `qa1123-cart289`, `qa1123-badge287`, `qa1123-switch288`, `qa1123-rent290`, `qa1123-peer291`, `qa1123-expired292`, `qa1129-room294`, `qa1129-boss295`, `qa1129-coop296`, `qa1123-reopen297`, `qa1123-diagnostic298`, `qa1129-boss299`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1123-build280` (#1179). BOSS-WIN: lượt 295 hạ boss nhưng mất người (10/18 Golem);
299 thắng đủ 18, mỗi người +100 EXP, +100 Vàng. Giữ BLOCKED khi tổng hợp.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học. Forest07 → Forest12. Mở map lần đầu. Thua Pen, Seal, Golem, Turtle, SnowBear. Golem: trượt và thắng trực tiếp. Boss: máu và giờ khớp. | AI, pha giận, gói 133 bị bỏ qua, đợt sau, thắng từng map và các mode còn lại. |
| Multiplayer | Đổi chủ, chọn đội sớm, Ready sớm/lặp, 2 trận PvP, thưởng và lên cấp. +15 và hết hạn đúng cả hai máy. | Golem lệch trung vị/đỉnh 24,25/35,26%; sau boss 22,54/30,65%. Thoát và kết nối lại. |
| Shop | 8.165 dòng dữ liệu; mẫu ảnh 7 Nón, 2 boom, tooltip Pet. Mua, tặng, xóa, bán +20.000 Vàng đúng tên. | Giá và hình toàn bộ, hiệu ứng lúc chơi. |
| Trang bị | Gắn/tháo boom, 217/218. Bốn món cùng gắn 220/223/225/226, tháo trước khi đổi nhân vật và cứu Nền cũ. | Vẫn là hình hộp quà. Chưa chấm hiệu ứng 217, bảng tên, trang trí trong phòng hay hết hạn giữa trận. |
| Lifecycle | Vào lại sau bán, nhận quà. RC3-13b FLAKY: 508 và DB đúng; lần 289 thoát trước login, 297 và 298 vào lại được. | Launcher, tray, lỗi 10, resize, EN/KO, restart, chuyển tài khoản. |

**Sổ lỗi từ CP413:** 51 phát hiện, 41 đã sửa và kiểm lại, 10 mở.
Đếm lỗi kẹt ô 219 một lần; tách lỗi tháo trước đổi nhân vật. Còn lỗi mở lại sau xóa, Back, giờ theo biến thể, vị trí quái,
giữ Space, thay bot, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie và
các đợt quái sau.

**Lịch sử:** `f7510d86fc0c` đạt 21 ca đầu nhưng lỗi ở ca thứ 22
vừa bổ sung: tháo Nền rồi đổi nhân vật. [CP448](../evidence/checkpoints/records/CP448.json)
`57f096bc77d2`: 21 PASS, 1 FAIL, 1 BLOCKED. Mở map lần đầu đã sửa;
Golem sau boss lệch đỉnh 25,68%. Bản thử `19bee81c6a53`: 20 PASS,
1 FAIL khi dùng các ô liên tiếp (Hàng rào gỗ che tiêu đề).
CP447 `4d8c431ab6b4` 10/10, gồm Ready sớm và biên nhận.
[CP446](../evidence/checkpoints/records/CP446.json),
S1 `68dfddb4f357`: 73 PASS, 6 FAIL, 1 BLOCKED, không chuyển điểm.
Đã chơi Luyện tập, solo, PvP, Zombie, Hồ ly, thắng Golem trực tiếp và
sau boss, thua trên 5 map Hợp sức, hết giờ SnowBear và boss.
Đã kiểm mua, gắn/tháo, tặng, xóa, Pet, thuê, cấp 585, Guest → Account,
tray, ẩn 20 giây, gây lỗi 10 bằng dừng S1 rồi vào lại. Hai lần rớt cũ chưa rõ nguyên nhân.
Còn lệch hình Golem 12,86% (đỉnh 28,35%), sau boss 6,87% (đỉnh 20,11%).
Giữ Space không tự lặp trên hai map, chưa rõ chuẩn KR. Hai dòng Hồ ly hạng 1,
điểm 0 sau lây: chưa chấm GE-BUG-006.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Các đợt trước:** agy và Codex từ #1094, CP408–445: Shop, Pet, trang bị,
hết hạn, PvP, đổi vai, bot, launcher và PvE. Xem các checkpoint theo build.
Giữ hai ca HOLD trên hai map và đồng bộ Golem trong nhóm chặn.

**Tiếp:** đo lệch quái (#1129), AI và các map còn lại, giữ Space (#1131),
thay bot (#1133), trang bị trên máy khác. Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
