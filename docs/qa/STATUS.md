# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/ready-sale-1129`.
[CP448](../evidence/checkpoints/records/CP448.json): mở map ngay lần đầu đã sửa;
P0 còn lệch Golem sau boss. T1: 36 Rust, danh mục và giới hạn chữ.

<!-- counts -->

S1 `57f096bc77d2` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 51 | 46 | 13 | 12 | 1 | 0 | 1 | 37 |
| P1 | 58 | 30 | 7 | 7 | 0 | 0 | 0 | 51 |
| P2 | 7 | 5 | 2 | 2 | 0 | 0 | 0 | 5 |
| Tổng | 116 | 81 | 22 | 21 | 1 | 0 | 1 | 93 |

Lô: `qa1129-first213`, `qa1129-room214`, `qa1129-sale215`, `qa1129-boss216`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1129-final213`: Ready, tên sau bán và sửa chọn map (#1174).
Dùng kết quả cấp ca; bằng chứng login trong coverage cũ có thể trỏ tới ca đọc ảnh (#1176).

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Mode và map | 373 map kiểm hình học. Chọn Pen rồi Seal, Forest07 → Forest12. Thua 5 map Hợp sức. Thắng Golem trực tiếp và sau boss; thanh máu, đồng hồ khớp. | AI, pha giận, đợt sau, thắng 4 map khác, solo và các mode còn lại. |
| Multiplayer | Chọn đội, Ready sớm, đổi chủ, Ready lặp. Thưởng PvP 2 ván đạt sau resume. Golem trực tiếp BLOCKED, sau boss FAIL (đỉnh 25,68%). | Lệch quái, thoát trận, reconnect. |
| Shop và trang bị | 8.165 dòng dữ liệu. Mẫu ảnh Nón/Boom, Pet, hộp thoại VI. Huy hiệu bán +20.000 Vàng, đúng tên, kiểm lại khi vào. | Hiệu ứng 217, bảng tên, nền, chồng nhiều món, hết hạn giữa trận, giá và hình toàn bộ. |
| Lifecycle | Vào lại sau bán. | Launcher, tray, lỗi 10, resize, EN/KO, restart, chuyển tài khoản. |

**Sổ lỗi từ CP413:** 49 phát hiện, 39 đã sửa và kiểm lại, 10 mở.
Đã kiểm lần bấm đầu, không tính PASS cho cửa sổ trước setup đã mất.
Còn Back, giờ theo biến thể, vị trí quái, giữ Space, thay bot, menu tháo,
chữ Hàn Hồ ly, đứng ở kết quả Zombie, các đợt quái sau và nền 1600140.

Ngoài điểm: 1600140 đeo vào ô 219, che tiêu đề, không tháo ở ô Nền.
1600053 đeo/tháo được nhưng tên trong phòng không đổi, chưa chốt chuẩn KR.

**Lịch sử:** CP447 `4d8c431ab6b4` 10/10, gồm Ready sớm và biên nhận.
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
