# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/snow-runtime-1129` trên `b879bff1`.
[CP442](../evidence/checkpoints/records/CP442.json) · Sửa kẹt 00:00 SnowBear. T1 đạt 33 Rust, dữ liệu Shop/map và kiểm giới hạn chữ.

<!-- counts -->

S1 `c5f6d0ddaae4` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 46 | 41 | 3 | 3 | 0 | 0 | 1 | 42 |
| P1 | 56 | 27 | 1 | 1 | 0 | 0 | 0 | 55 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 109 | 73 | 4 | 4 | 0 | 0 | 1 | 104 |

Lô: `qa1129-clock130:BOSS-TIMEOUT`, `qa1129-snow134:BOMB-COLLIDE`, `qa1129-snow134:SNOW-ROSTER`, `qa1129-snow134:SNOW-TIMEOUT`, `qa1129-repeat140`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói tối ưu `qa1129-opt129` (Rust `9d774227`). Không cộng lượt dò và gói cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | 373 map kiểm hình học. SnowBear đủ 21 lệnh mỗi máy; hết giờ cả SnowBear và boss đều thua. | Loại cả đội trên SnowBear, máu, đợt sau, thắng trọn từng map, AI, mọi mode công khai. |
| Multiplayer | Tranh ô, thua và về sảnh. DB, UI hai máy và sổ +30 EXP/+30 Vàng mỗi người. | Lệch HELP!, đồng bộ quái, hiệu ứng, đổi chủ, reconnect. |
| Shop và trang bị | 8.165 dòng kiểm dữ liệu. | Kiểm lại hình và giao dịch trên gói mới. |
| Lifecycle | Đăng nhập và đổi map liên tiếp bằng hai client. | Restart, launcher/tray, Guest ⇄ Account, resize, EN/KO. |

**Sổ lỗi từ CP413:** 46 phát hiện, 35 đã sửa và kiểm lại, 11 mở.
Đã sửa kẹt giờ SnowBear. Mới: lệch HELP! trên hai máy, chưa rõ nguyên nhân. Họ quái: đã sửa khởi tạo cả bốn map, chưa khép phần đợt sau. Còn tên món sau bán, Back, giờ theo biến thể,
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

**Lượt chẩn đoán trên gói mới:** clock130 dùng nhầm chữ LOSE!! của boss
trên SnowBear; snow134 kiểm lại bằng hai dòng THUA!! đạt. Ca loại cả đội
ở snow134/135/139 chờ bảng khi chưa ai chết; repeat140 xác nhận 8 lượt
đặt, 0 báo chết, BLOCKED. Ảnh snow135 025/026 lệch HELP! sau nổ.
Không cộng lỗi runner vào lỗi game.

**Tiếp:** #1129 vị trí Golem, AI và các map quái còn lại, #1131 giữ Space, #1133 bot, tên món và đổi đồ.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
