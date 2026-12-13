# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/ready-sale-1129`.
[CP447](../evidence/checkpoints/records/CP447.json): ghép Ready sớm và tên sau bán.
T1: 36 Rust sau resume, danh mục và giới hạn chữ.

<!-- counts -->

S1 `4d8c431ab6b4` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 51 | 46 | 4 | 4 | 0 | 0 | 0 | 47 |
| P1 | 57 | 29 | 4 | 4 | 0 | 0 | 0 | 53 |
| P2 | 7 | 5 | 2 | 2 | 0 | 0 | 0 | 5 |
| Tổng | 115 | 80 | 10 | 10 | 0 | 0 | 0 | 105 |

Lô: `qa1129-sale202`, `qa1129-mix201`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1129-joined197`: `4bdf7b89` + Rust `591de44a`, `2e2cf907`. Chỉ tính lượt đúng cặp gói.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | Dữ liệu 373 map. Wine: đổi Forest07 → Forest12, kiểm ảnh và map thực chọn. | Các mode khác, PvE, boss, chọn map Hợp sức ngay khi vào. |
| Multiplayer | Chủ thấy Ready sớm, khách rời và hai máy về sảnh. Chọn đội sớm (resume sau timeout khởi động), đổi chủ, Ready lặp, 5 ván PvP. Giao diện và sổ thưởng khớp. | Lệch quái, hiệu ứng 217, thoát trận, reconnect. |
| Shop và trang bị | Dữ liệu 8.165 dòng. Ảnh VI Nón/Boom, Pet. Bán Huy hiệu 1600033: hủy không đổi, bán đúng tên và +20.000 Vàng, vào lại còn 4 dòng. | Chồng nhiều món, bộ đồ, hết hạn giữa trận, giá và hình toàn bộ còn thiếu. |
| Lifecycle | Vào lại sau bán. | Launcher, tray, lỗi 10, resize, EN/KO, restart, chuyển tài khoản. |

**Sổ lỗi từ CP413:** 48 phát hiện, 38 đã sửa và kiểm lại, 10 mở.
Còn mở map sớm, Back, giờ theo biến thể, vị trí quái, giữ Space,
thay bot, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie và các đợt quái sau.

**Lịch sử gần nhất:** [CP446](../evidence/checkpoints/records/CP446.json),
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

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
CP426–434 kiểm bot, PvP, Zombie, Hồ ly, boss, Guest, túi và Pet qua nhiều gói;
còn hiệu ứng 217 chưa xác minh. CP435–437 S1 `905fc09179cc`: 28 PASS, 1 FAIL,
1 BLOCKED. Mua, tặng, xóa, bán, thuê, gắn/tháo 217/218 và đổi nhân vật,
7 Nón, 2 boom, thắng Golem trực tiếp và sau boss, thua khi tranh ô.
Vị trí Golem lệch 16,69% trực tiếp và 13,68% sau boss. Không kế thừa PASS.

CP438 S1 `0c86c6941fa2`: 5 đạt, 2 lỗi khởi tạo. CP439–441 S1
`2a9d4f84c715`: 8 đạt, 2 FAIL giữ Space (nhả bấm lại được), Pen bị
chặn. SnowBear hết giờ không trả kết quả ở `snow128` trên cùng gói.

CP442 S1 `c5f6d0ddaae4` (kể cả pair141): 9 đạt, 1 BLOCKED.
Sửa kẹt 00:00, nhưng SnowBear lệch HELP! và không chết. Đối chứng
CP443: giữ 121, đổi 197 → 196 thành 198 đã sửa nhánh này trên bản
thử; bốn map cùng lỗi ở fam152. Bản thử family154 qua 4/4; win157
thắng Golem hai đường, Pen chưa đánh trúng khi còn sống. Bản trung gian `43ec79e9b3cb` đạt 3 ca SnowBear.

**Tiếp:** chọn map ngay khi phòng hiện, #1129 vị trí Golem, AI và các map quái còn lại, #1131 giữ Space, #1133 bot và đổi đồ.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
