# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · [CP455](../evidence/checkpoints/records/CP455.json).
Đã sửa nhãn người nhận quà VI. P0 lệch Golem sau boss chưa đóng.

<!-- counts -->

S1 `8588ba0f0f58` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 52 | 47 | 8 | 8 | 0 | 0 | 1 | 43 |
| P1 | 62 | 34 | 6 | 6 | 0 | 0 | 0 | 56 |
| P2 | 7 | 5 | 2 | 2 | 0 | 0 | 0 | 5 |
| Tổng | 121 | 86 | 16 | 16 | 0 | 0 | 1 | 104 |

Lô: `qa1123-gift404`, `qa1127-roles407`, `qa1129-xp409`, `qa1123-dialog408`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói S1 `qa1129-label388` (Rust `886e616f`, map `90d9a4e4`), LANBoom
`qa1123-player403` (`fix/gift-recipient-1123`, `eb43abea`). T2 và phát lại ảnh cục bộ;
các lượt dò riêng không cộng điểm.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | Dữ liệu 373 map. Zombie04, Gumiho01: 8 ván đổi vai, hết giờ và lây. Thắng Golem trực tiếp, thua SnowBear. | Sau boss BLOCKED 11/18. Thiếu điểm vai, solo, AI, các mode và map khác. |
| Multiplayer | 16 khoản thưởng Zombie/Hồ ly, 2 ván PvP, Golem +100 EXP/+100 vàng cả hai cấp. | Lệch quái, Ready, đổi chủ, bỏ cuộc, reconnect. |
| Shop và trang bị | Dữ liệu 8.165 dòng. Mua, gắn/tháo, xóa, tặng boom. Bán huy hiệu, hình 7 Nón và 2 boom. | Các hình và giá còn lại, Pet, thuê, mở túi và hiệu ứng trên máy khác. |
| Lifecycle | Mở lại sau xóa và đăng nhập nhận quà. | Launcher, Back, resize, EN/KO, restart, hai lần lỗi 10 cũ. |

**Sổ lỗi từ CP413:** 58 phát hiện, 48 sửa và kiểm lại, 10 mở.
Còn host rớt (#1133), mở lại sau xóa, Back, giờ theo biến thể, lệch quái,
giữ Space (chưa xác nhận KR tự lặp), menu tháo, chữ Hàn Hồ ly, đứng ở
kết quả Zombie và đợt quái sau.
GE016: đúng ô DB, chưa thấy thay đổi có thể đảo ngược trên máy khác
với 1600033/1600140/1600053. Chưa quy kết cả nhóm.

**Lịch sử, không chuyển điểm:** [CP454](../evidence/checkpoints/records/CP454.json)
`e39517a4dd1c` cùng room395, life401 và 3 ca return400:
36 PASS, 2 FAIL (lệch sau boss trung vị 15,115%, nhãn quà VI), 3 BLOCKED.
Loại BOSS-WIN của return400 vì so EXP sai cấp. [CP453](../evidence/checkpoints/records/CP453.json)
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
