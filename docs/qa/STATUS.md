# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `fix/room-couple-1133` · `91644981`.
[CP452](../evidence/checkpoints/records/CP452.json): sửa báo kết đôi sai,
ngắt từ ở 4 lời nhắc và nhận diện thông báo bot. T1: 37 Rust sau resume.

<!-- counts -->

S1 `6fc0e95094ea` · LANBoom `88c367569cf3` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 51 | 46 | 10 | 10 | 0 | 0 | 0 | 41 |
| P1 | 62 | 34 | 1 | 1 | 0 | 0 | 0 | 61 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 120 | 85 | 11 | 11 | 0 | 0 | 0 | 109 |

Lô: `qa1133-shared367`, `qa1133-bot368`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1133-build366` và `qa1133-player352`, runner `f2bffc65`.
Các phép đo riêng không cộng vào số ca.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học. Forest07 PvP. Đội hình đầu Pen, Seal, Turtle, SnowBear; hạ 4 Pen trên cả hai luồng. | Thắng/thua Hợp sức, pha giận, đợt sau, solo, Zombie, Hồ ly và các mode còn lại. |
| Multiplayer | Chọn đội và Ready sớm, Ready lặp, đổi chủ, thưởng PvP, thay bot và dọn phòng. | Lệch Golem, bỏ cuộc, reconnect. |
| Shop và trang bị | 8.165 dòng dữ liệu. | Mua, bán, gắn/tháo, xóa, tặng, hình, giá, Pet, thuê, mở túi và hiệu ứng trên máy khác. |
| Lifecycle | Vào trận và về sảnh. | Guest → Account, mở lại, Back, tray, resize, EN/KO, restart, hai lần lỗi 10 cũ. |

**Chặn từ CP451, chưa kiểm lại trên bản này:** lệch hình Golem đỉnh 27,01% trực tiếp và 25,93% sau boss.
Giữ Space chỉ đặt một lần trên MonWarsBBR và MonGolem01; nhả bấm lại được.
Chưa xác nhận KR có tự lặp.

**Sổ lỗi từ CP413:** 56 phát hiện, 44 sửa và kiểm lại, 12 mở.
Còn quái SnowBear trúng 4 lần không bị loại, câu GM ngắt “nhân”, host rớt (#1133), mở lại sau xóa, Back, giờ theo biến thể, lệch quái,
giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie và đợt quái sau.
GE016: đúng ô DB, chưa thấy thay đổi có thể đảo ngược trên máy khác
với 1600033/1600140/1600053. Chưa quy kết cả nhóm.

**Lịch sử, không chuyển điểm:** `8f13aa761a9b` 10 PASS, 1 FLAKY
(bot: lệch mẫu 13 px, sửa runner rồi qua). Bản thử này làm sai mẫu
hồ sơ gốc; đã thu hẹp sửa đổi sang phòng thật và đối chiếu lại.
[CP451](../evidence/checkpoints/records/CP451.json) `452e977dba0d` 23 PASS,
4 FAIL P0. Qua launcher, mua, gắn/tháo, xóa, tặng, thắng Golem cả
hai đường, thanh máu, đồng hồ. T1 37 Rust. CP451 `746f1473817c` 15/15 (326 resume
sau khi thêm Fluxbox). [CP450](../evidence/checkpoints/records/CP450.json)
`74232af9ac6e`: 12 PASS, 3 FAIL, 1 FLAKY, 1 BLOCKED.
[CP449](../evidence/checkpoints/records/CP449.json) `f378796e5a0a`:
37 PASS, 2 FAIL, 1 FLAKY, 1 BLOCKED. Kiểm mẫu Nón, boom, Pet, bán,
bốn ô trang bị, đổi nhân vật, cứu Nền, cấp +15 và hết hạn trên hai máy.
[CP448](../evidence/checkpoints/records/CP448.json): sửa mở map lần đầu.
[CP446](../evidence/checkpoints/records/CP446.json): đã chơi Luyện tập,
solo, PvP, Zombie, Hồ ly, Golem, thua trên 5 map Hợp sức, hết giờ SnowBear
và boss. Kiểm cấp 585, ẩn 20 giây, hết heartbeat có chủ đích và vào lại.
Hai lần rớt cũ chưa rõ nguyên nhân. Hồ ly hạng 1, điểm 0 sau lây chưa chấm.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Tiếp:** đo lệch quái (#1129), AI và các map còn lại, giữ Space (#1131),
theo dõi rớt chủ (#1133), trang bị trên máy khác. Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
