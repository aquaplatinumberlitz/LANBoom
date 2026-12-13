# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `fix/relay-wake-1129` · `56a32bd4`.
[CP450](../evidence/checkpoints/records/CP450.json): chuyển gói nhanh hơn,
hai đường thắng Golem đạt, vị trí vẫn lệch. T1: 37 Rust, danh mục, giới hạn chữ.

<!-- counts -->

S1 `74232af9ac6e` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 51 | 46 | 12 | 8 | 3 | 1 | 1 | 38 |
| P1 | 62 | 34 | 4 | 4 | 0 | 0 | 0 | 58 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 120 | 85 | 16 | 12 | 3 | 1 | 1 | 103 |

Lô: `qa1129-pair304`, `qa1129-room305`, `qa1133-bot309`, `qa1133-retry319`, `qa1131-hold310:BOMB-COLLIDE`, `qa1131-hold310:BOMB-HOLD`, `qa1131-hold321`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1129-build300` (#1184). Lô 310 thiếu mẫu: giữ hai lỗi chờ đổi
map trong báo cáo gốc, dùng 321 để chấm hành vi Golem. 309 + 319 = FLAKY.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học. Forest07 → Forest12. Tranh ô, đặt hụt; thắng Golem trực tiếp và sau boss, +100 EXP/+100 Vàng mỗi người. Thanh máu và giờ đúng. | Giữ Space không lặp trên 2 map. AI, pha giận, các đợt sau, thắng các map và mode còn lại. |
| Multiplayer | Đổi chủ, chọn đội, Ready sớm/lặp, thưởng PvP. | Golem lệch trung vị/đỉnh 8,17/28,30%; sau boss 9,25/17,74% BLOCKED. Thoát, kết nối lại. |
| Shop, trang bị | 8.165 dòng dữ liệu. Chưa kiểm hình và hành vi trên gói này. | Giá, hình toàn bộ; hiệu ứng 217, bảng tên, trang trí phòng, hết hạn giữa trận. |
| Lifecycle | Thay bot: một lỗi đọc luồng bot sau khi chủ về sảnh, một lượt đạt. | Xác minh #1186, launcher, tray, lỗi 10, resize, EN/KO, restart và chuyển tài khoản. |

**Sổ lỗi từ CP413:** 51 phát hiện, 41 sửa và kiểm lại, 10 mở.
Vẫn tính thay bot một lần, chưa kết luận host rớt. Còn mở lại sau xóa,
Back, giờ theo biến thể, vị trí quái, giữ Space, menu tháo, chữ Hàn Hồ ly,
đứng ở kết quả Zombie và đợt quái sau.

**Lịch sử:** [CP449](../evidence/checkpoints/records/CP449.json)
`f378796e5a0a`: 37 PASS, 2 FAIL, 1 FLAKY (mở lại sau xóa), 1 BLOCKED.
Đã kiểm hình mẫu Nón, boom, Pet; mua, tặng, xóa, bán; gắn/tháo bốn ô,
đổi nhân vật, cứu Nền cũ; cấp +15 và hết hạn trên hai máy.
[CP448](../evidence/checkpoints/records/CP448.json)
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
