# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/space-1131` trên `399e440d`.
[CP441](../evidence/checkpoints/records/CP441.json) · Giữ Space: solo và hai máy. T1 đạt 33 Rust, dữ liệu Shop/map và kiểm giới hạn chữ.

<!-- counts -->

S1 `2a9d4f84c715` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 44 | 39 | 10 | 8 | 2 | 0 | 1 | 33 |
| P1 | 56 | 27 | 0 | 0 | 0 | 0 | 0 | 56 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 107 | 71 | 10 | 8 | 2 | 0 | 1 | 96 |

Lô: `qa1129-ready116`, `qa1129-fast121`, `qa1129-duo126`, `qa1131-hold127`, `qa1131-solo131`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói tối ưu `qa1129-wave-opt116` (Rust `4031ebe8`). Không cộng lượt dò và gói cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | 373 map kiểm hình học. Pen/Seal/Turtle/SnowBear đủ 10/8/28/21 lệnh mỗi máy. Bốn ô sao tím đã trống trên cả hai máy. | PEN-HIT bị chặn (5 lượt không trúng), đợt sau, máu SnowBear, thắng cả bốn map, AI, các mode công khai và hạng SS. |
| Multiplayer | Tranh ô, thua và thưởng đúng khi kiểm lại. Phiên sạch thắng Golem trực tiếp và qua boss, mỗi người +100 EXP/+100 Vàng mỗi trận. | Độ lệch quái, hiệu ứng, đổi chủ, reconnect. |
| Shop và trang bị | 8.165 dòng kiểm dữ liệu. | Kiểm lại hình và giao dịch trên gói mới. |
| Lifecycle | Đăng nhập và đổi map liên tiếp bằng hai client. | Restart, launcher/tray, Guest ⇄ Account, resize, EN/KO. |

**Sổ lỗi từ CP413:** 44 phát hiện, 34 đã sửa và kiểm lại, 10 mở.
Một họ lỗi quái: đã sửa khởi tạo cả bốn map, chưa khép phần đợt sau. Còn tên món sau bán, Back, giờ theo biến thể,
vị trí quái, giữ Space, thay bot, menu tháo, chữ Hàn Hồ ly và một lần đứng
ở kết quả Zombie. Hai FAIL cùng #1131: giữ Space không tự lặp, nhả rồi đặt lại được; chưa xác nhận luật tự lặp KR.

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

CP438 S1 `0c86c6941fa2`: 5 đạt, 2 lỗi khởi tạo Turtle và SnowBear; xác nhận
hai đường thắng Golem. Trên gói mới, lô pen118 bỏ lỡ bảng thua, khoảng
ngắt ghi ảnh 57 giây; DB đúng, giữ ảnh lỗi. Lô panel119 đã đổi cách chụp. Qua boss còn quái khi một người bị loại ở cả hai lô; fast121 đạt trong phiên sạch, chưa suy nguyên nhân từ thứ tự ca.

**Tiếp:** #1129 vị trí Golem, AI và các map quái còn lại, #1131 giữ Space, #1133 bot, tên món và đổi đồ.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
