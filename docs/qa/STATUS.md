# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `fix/snow-enemies-1129` · `886e616f`.
[CP453](../evidence/checkpoints/records/CP453.json): quái SnowBear đầu màn
bị loại sau ba đòn. Hai máy thấy cột giữa giảm 5 → 4 → 3. Chưa thắng cả màn.

<!-- counts -->

S1 `23f31bddb09a` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 52 | 47 | 14 | 13 | 1 | 0 | 0 | 38 |
| P1 | 62 | 34 | 3 | 3 | 0 | 0 | 0 | 59 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 121 | 86 | 17 | 16 | 1 | 0 | 0 | 104 |

Lô: `qa1129-next378`, `qa1129-verify379`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1129-build375` và `qa1133-player372`, runner `886e616f` và `73996aa9`.
Các phép đo riêng không cộng vào số ca.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học. Forest07 PvP, thắng Golem, thua SnowBear, boss chuyển màn, HP và đồng hồ. Đội hình đầu Pen, Seal, Turtle, SnowBear; hạ 2 Pen và 2 SnowBear trên cả hai luồng. | Các màn Hợp sức còn lại, pha giận, đợt sau, solo, Zombie, Hồ ly và các mode còn lại. |
| Multiplayer | Chọn đội và Ready sớm, Ready lặp, đổi chủ, thưởng PvP. | Thay bot, dọn phòng, lệch Golem, bỏ cuộc, reconnect. |
| Shop và trang bị | 8.165 dòng dữ liệu. | Mua, bán, gắn/tháo, xóa, tặng, hình, giá, Pet, thuê, mở túi và hiệu ứng trên máy khác. |
| Lifecycle | Vào trận và về sảnh. | Guest → Account, mở lại, Back, tray, resize, EN/KO, restart, hai lần lỗi 10 cũ. |

**P0 FAIL:** sau boss, lệch hình Golem trung vị 18,85%, đỉnh 22,31%.
CP451 chưa kiểm lại: lệch trực tiếp đỉnh 27,01%.
Giữ Space chỉ đặt một lần trên MonWarsBBR và MonGolem01; nhả bấm lại được.
Chưa xác nhận KR có tự lặp.

**Sổ lỗi từ CP413:** 57 phát hiện, 45 sửa và kiểm lại, 12 mở.
Còn tên SnowBear bị cắt ở phòng, câu GM chờ ảnh, host rớt (#1133), mở lại sau xóa, Back, giờ theo biến thể, lệch quái,
giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie và đợt quái sau.
GE016: đúng ô DB, chưa thấy thay đổi có thể đảo ngược trên máy khác
với 1600033/1600140/1600053. Chưa quy kết cả nhóm.

**Lịch sử, không chuyển điểm:** [CP452](../evidence/checkpoints/records/CP452.json)
`6fc0e95094ea` 11 PASS, sửa báo kết đôi sai và mẹo phòng. T1 37 Rust.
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
