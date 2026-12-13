# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/desktop-locale-1129` trên `8babd8cd`.
[CP443](../evidence/checkpoints/records/CP443.json), [CP444](../evidence/checkpoints/records/CP444.json), [CP445](../evidence/checkpoints/records/CP445.json) · Hợp sức, Shop và launcher. T1: 33 Rust, danh mục và giới hạn chữ. Workspace 1.381 đạt, 2 bỏ qua.

<!-- counts -->

S1 `68dfddb4f357` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 50 | 45 | 28 | 27 | 1 | 0 | 1 | 21 |
| P1 | 56 | 27 | 16 | 16 | 0 | 0 | 0 | 40 |
| P2 | 7 | 5 | 5 | 5 | 0 | 0 | 0 | 2 |
| Tổng | 113 | 77 | 49 | 48 | 1 | 0 | 1 | 63 |

Lô: `qa1129-full164`, `qa1129-pen166`, `qa1129-finish165:GOLEM-WIN`, `qa1129-finish165:BOSS-WIN`, `qa1129-finish165:GOLEM-SYNC`, `qa1129-finish165:BOSS-GOLEM`, `qa1129-finish165:BOSS-GAUGE`, `qa1129-finish165:BOSS-CLOCK`, `qa1129-finish165:GOLEM-MISS`, `qa1123-switch171`, `qa1123-suite171`, `qa1123-review171`, `qa1123-shop171`, `qa1123-visual171`, `qa1123-pet171`, `qa1123-rent171`, `qa1129-desk173`, `qa1129-locale174`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói tối ưu `qa1129-next160` (Rust `e6a87717`, cùng cây với `1daf9b30`). Không cộng lượt dò và gói cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | 373 map kiểm hình học. Khởi tạo Pen/Seal/Turtle/SnowBear: 10/8/28/21 đối tượng mỗi máy, bốn ô sao tím đã trống. Pen hạ 4 quái. Thắng Golem trực tiếp và sau boss, đúng HP, đồng hồ; solo đặt hụt đạt. | Máu, đợt sau, thắng trọn từng map, AI, mọi mode công khai. |
| Multiplayer | HELP!, THUA, sổ và về phòng hai máy. Mỗi người một khoản +30 EXP và +30 Vàng/trận. | Đồng bộ vị trí quái, hiệu ứng, đổi chủ, reconnect. |
| Shop và trang bị | 8.165 dòng kiểm dữ liệu. Mua, gắn/tháo, bán, xóa, tặng, đổi Pet, ô 217/218, túi trống, mẫu Nón và Boom. | Toàn bộ sprite và giá KR, hiệu ứng từ phía người khác, hết hạn giữa trận. |
| Lifecycle | Guest → Account, Back, nhớ ID, tray, heartbeat, dừng S1. | Restart, Account → Guest, resize, EN/KO. |

**FAIL** Golem trực tiếp: phần hình lệch trung vị 12,86%, đỉnh 28,35%.
**BLOCKED** sau boss: 6,87%, đỉnh 20,11%. Không từ chối hay hết hạn
ở relay trong hai cửa sổ. PEN-HIT bị chặn ở finish165 (10 lần đặt hụt),
đổi đường đi ở pen166, nhận 4 lệnh loại quái mỗi bên, cả hai sống.
Chỉ thay kết quả ca này; chưa xác nhận thắng Pen.

desk172 so nút Run với mẫu Chạy: lỗi chọn ngôn ngữ QA, không cộng
vào lỗi game. desk173 đạt 11 ID (Guest dùng chung phiên); locale174
xác nhận sửa. Ẩn 20 giây: 80 nhịp, cách tối đa 351 ms. Dừng 11,5 giây
gây lỗi 10 có log heartbeat, vào lại được. Chưa rõ hai lần rớt cũ.

**Sổ lỗi từ CP413:** 46 phát hiện, 36 đã sửa và kiểm lại, 10 mở.
Đã sửa kẹt giờ SnowBear. Đã sửa lệch HELP! khi khôi phục màn; tính chung năm map là một lỗi. Họ quái: đã sửa khởi tạo cả bốn map, chưa khép phần đợt sau. Còn tên món sau bán, Back, giờ theo biến thể,
vị trí quái, giữ Space, thay bot, menu tháo, chữ Hàn Hồ ly và một lần đứng
ở kết quả Zombie.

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

**Tiếp:** #1129 vị trí Golem, AI và các map quái còn lại, #1131 giữ Space, #1133 bot, tên món và đổi đồ.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
