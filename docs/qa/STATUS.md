# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `fix/bot-notice-1133` · `e5467056`.
[CP451](../evidence/checkpoints/records/CP451.json): giữ mã đóng kết nối,
kiểm bot, launcher, Shop và PvP. T1: 37 Rust, danh mục, giới hạn chữ.

<!-- counts -->

S1 `452e977dba0d` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 51 | 46 | 21 | 17 | 4 | 0 | 0 | 30 |
| P1 | 62 | 34 | 6 | 6 | 0 | 0 | 0 | 56 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 120 | 85 | 27 | 23 | 4 | 0 | 0 | 93 |

Lô: `qa1133-bot345`, `qa1133-journey346`, `qa1133-shop347`, `qa1133-room348`, `qa1133-pair349`, `qa1133-space350`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói `qa1133-build341`, runner `ebde257c`. Guest và RC3-3 chung một hành trình.
Các phép đo riêng không cộng vào số ca.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học. Forest07 PvP, thắng Golem trực tiếp và sau boss, thanh máu và đồng hồ. | Pha giận, đợt sau, solo, Zombie, Hồ ly và các mode còn lại. |
| Multiplayer | Đội và Ready sớm, đổi chủ, Ready lặp. Thay bot, chủ +30 EXP/+30 Vàng; về sảnh còn 1 người, 0 phòng. | Lệch Golem, bỏ cuộc, reconnect. |
| Shop và trang bị | 8.165 dòng dữ liệu. Mua boom, gắn/tháo, hủy xóa, xóa rồi đăng nhập lại, tặng quà. | Hình, giá, Pet, hạn thuê, mở túi và hiệu ứng trên máy khác. |
| Lifecycle | Guest → Account, thoát từ form, nhớ đủ ID, đăng nhập lại, tray và cảnh báo đóng, launcher báo lỗi khi dừng S1. | Back, resize, EN/KO, restart, nguyên nhân hai lần lỗi 10 cũ. |

**4 FAIL P0:** lệch hình Golem đỉnh 27,01% trực tiếp và 25,93% sau boss.
Giữ Space chỉ đặt một lần trên MonWarsBBR và MonGolem01; nhả bấm lại được.
Chưa xác nhận KR có tự lặp.

**Sổ lỗi từ CP413:** 54 phát hiện, 42 sửa và kiểm lại, 12 mở.
Đã sửa dấu chấm xuống dòng khi khách gọi bot. Còn báo kết đôi sai, ngắt chữ mẹo phòng,
host rớt (#1133), mở lại sau xóa, Back, giờ theo biến thể, lệch quái,
giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie và đợt quái sau.
GE016: đúng ô DB, chưa thấy thay đổi có thể đảo ngược trên máy khác
với 1600033/1600140/1600053. Chưa quy kết cả nhóm.

**Lịch sử, không chuyển điểm:** CP451 `746f1473817c` 15/15 (326 resume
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
thay bot (#1133), trang bị trên máy khác. Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
