# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `fix/repeat-click-1143` `c21510cc`.
[CP429](../evidence/checkpoints/records/CP429.json) · Ready và Start nhận lần bấm đầu
khi chuột đứng yên. P0 còn 20 ca chưa chạy trên cặp gói này.

<!-- counts -->

S1 `7496036381d1` · LANBoom `dd75a2caf9bf` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 33 | 27 | 13 | 13 | 0 | 0 | 0 | 20 |
| P1 | 48 | 16 | 7 | 7 | 0 | 0 | 0 | 41 |
| P2 | 7 | 1 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 88 | 44 | 20 | 20 | 0 | 0 | 0 | 68 |

Lô: `qa1143-fixed`, `qa1143-slots`, `qa1143-life`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
RC3-3 và RC2-GUEST dùng chung hành trình. Không cộng Rust hay PASS cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Mode, map | 373 hình học; hai ván Forest07. | Chơi trọn từng mode, quái, boss, lây và biến hình. |
| Shop, trang bị | 8.165 dòng dữ liệu; mua, gắn/tháo và xóa boom, tặng offline. | Giá, sprite từng nhóm, túi, thuê, Pet, hiệu ứng 217. |
| Multiplayer | Hai ghế, Ready/Start, thưởng và về sảnh. | Đồng bộ quái, đổi chủ, reconnect, restart DB. |
| Lifecycle | Guest → Account, nhớ ID, Back, đăng nhập lại, tray, mất nhịp rồi thử lại, dừng S1. | Chiều ngược, resize, EN/KO và Windows. |

**Sổ lỗi từ CP413:** 31 phát hiện, 22 đã sửa và kiểm lại (21 trước CP429 + #1143), 9 mở.
Ngắt trong hộp Back, đồng hồ Zombie, giờ và HP boss, vị trí quái, giữ Space, thay bot,
khóa mô tả Pet và menu tháo bị cắt. Chưa nghiệm thu lây và biến hình.

**Baseline lịch sử:** RC2 đã chạy 5/5 (Solo rớt khi vào phòng, opcode 81).
RC3 và RC4 đã thử 11/16 (1, 2a, 3, 4, 5, 6, 8, 13b, 14, 18, 19b).
RC3 Back báo AttendanceKing.luc, lưu 5/8 ký tự, bỏ qua xóa 508. Mua và quà đúng
giao dịch nhưng sai hình. RC4 xóa được, gắn báo đầy ô, trang bị đổi sau mua/quà;
Back báo lỗi sau thoát, ca 14 sai mốc. Không cộng vào gói mới.

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
CP426–427 S1 `74cb450ea875`: 40 PASS, 2 FAIL, 26/33 P0, 11/16 RC3.
[CP428](../evidence/checkpoints/records/CP428.json) cùng S1 như bảng nhưng
LANBoom `4e2e38578894`: 6 ván Zombie04 và Gumiho01 ghi đúng lý do kết thúc,
đồng hồ còn 30–31 giây. T1 25 test Rust; workspace 1.372 đạt, 2 bỏ qua.

**Tiếp:** #1127 đồng hồ và đổi vai, #1129 quái/boss, #1133 bot, baseline còn lại.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
