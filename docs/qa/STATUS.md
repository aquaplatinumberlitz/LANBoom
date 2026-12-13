# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `fix/coop-map-labels-1129` · `90d9a4e4`.
[CP454](../evidence/checkpoints/records/CP454.json): sáu tên map Hợp sức
và câu GM hiện đủ. Còn lỗi P0 lệch Golem trên hai máy sau boss.

<!-- counts -->

S1 `8588ba0f0f58` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 52 | 47 | 19 | 18 | 1 | 0 | 2 | 31 |
| P1 | 62 | 34 | 6 | 6 | 0 | 0 | 1 | 55 |
| P2 | 7 | 5 | 1 | 0 | 1 | 0 | 0 | 6 |
| Tổng | 121 | 86 | 26 | 24 | 2 | 0 | 3 | 92 |

Lô: `qa1129-map389`, `qa1129-post390`, `qa1129-picker391`, `qa1129-launch392`, `qa1129-buy393`, `qa1129-bot394`.
FAIL bổ sung: RC3-12-13a-19a.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1129-label388` và `qa1133-player372`, runner `90d9a4e4` và `57293b33`.
Các phép đo riêng không cộng vào số ca.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học. Sáu tên và màn Hợp sức, hai preview, hạ 3 Pen và 1 SnowBear theo hai luồng, thua SnowBear, thắng Golem trực tiếp, HP và đồng hồ boss. | Thắng qua boss, pha giận, đợt sau, solo, Zombie, Hồ ly và các mode khác. |
| Multiplayer | Hai máy +100 EXP/+100 Vàng khi thắng Golem. Thay bot và dọn phòng. | Lệch quái, PvP, chọn đội, Ready, đổi chủ, bỏ cuộc, reconnect. |
| Shop và trang bị | 8.165 dòng dữ liệu. Mua, gắn/tháo, hủy xóa, xóa và tặng boom. | Bán, hình, giá, Pet, thuê, mở túi và hiệu ứng trên máy khác. |
| Lifecycle | Guest → Account, nhớ ID, mở lại, tray Fluxbox, dừng S1. | Back, resize, EN/KO, restart, hai lần lỗi 10 cũ. |

**P0 FAIL:** sau boss, lệch hình Golem trung vị 15,115%, đỉnh 16,22%.
**BLOCKED:** trực tiếp lệch 10,10% (chưa kết luận); khi thử thắng sau
boss bị loại ở 5/18; bấm map sau mốc thiết lập nên chưa chấm bấm sớm.

**Sổ lỗi từ CP413:** 58 phát hiện, 47 sửa và kiểm lại, 11 mở.
P2: «Người nhận» lấn ô nhập ở buy393/RC3-19b/1/078-A-gift_form.png.
Còn host rớt (#1133), mở lại sau xóa, Back, giờ theo biến thể, lệch quái,
giữ Space (chưa xác nhận KR tự lặp), menu tháo, chữ Hàn Hồ ly, đứng ở
kết quả Zombie và đợt quái sau.
GE016: đúng ô DB, chưa thấy thay đổi có thể đảo ngược trên máy khác
với 1600033/1600140/1600053. Chưa quy kết cả nhóm.

**Lịch sử, không chuyển điểm:** [CP453](../evidence/checkpoints/records/CP453.json)
`23f31bddb09a` 16 PASS, 1 FAIL P0. SnowBear ba đòn, cột giữa 5 → 4 → 3.
[CP452](../evidence/checkpoints/records/CP452.json)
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
