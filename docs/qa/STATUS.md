# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/coop-runtime-1129` trên `1954d1e5`.
[CP443](../evidence/checkpoints/records/CP443.json) · Kiểm HELP! và kết quả trận Hợp sức hai máy. T1: 33 Rust, danh mục và giới hạn chữ.

<!-- counts -->

S1 `68dfddb4f357` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 50 | 45 | 9 | 9 | 0 | 0 | 0 | 41 |
| P1 | 56 | 27 | 0 | 0 | 0 | 0 | 0 | 56 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 113 | 77 | 9 | 9 | 0 | 0 | 0 | 104 |

Lô: `qa1129-full164`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói tối ưu `qa1129-next160` (Rust `e6a87717`, cùng cây với `1954d1e5`). Không cộng lượt dò và gói cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | 373 map kiểm hình học. Khởi tạo Pen/Seal/Turtle/SnowBear: 10/8/28/21 đối tượng mỗi máy, bốn ô sao tím đã trống. | Máu, đợt sau, thắng trọn từng map, AI, mọi mode công khai. |
| Multiplayer | HELP!, THUA, sổ và về phòng hai máy. Mỗi người một khoản +30 EXP và +30 Vàng/trận. | Đồng bộ vị trí quái, hiệu ứng, đổi chủ, reconnect. |
| Shop và trang bị | 8.165 dòng kiểm dữ liệu. | Kiểm lại hình và giao dịch trên gói mới. |
| Lifecycle | 9 ca nối tiếp hai client trong 7 phút. | Restart, launcher/tray, Guest ⇄ Account, resize, EN/KO. |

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
