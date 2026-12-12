# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `fix/role-selector-1127` trên `d9dc9104`.
[CP430](../evidence/checkpoints/records/CP430.json) · Hai client chơi 8 trận cùng phiên,
đổi vai, tự loại, chạm và hết giờ. 16 dòng thưởng đúng người, không rớt kết nối.
T1 đạt 27 test Rust; workspace 1.374 đạt, 2 bỏ qua.

<!-- counts -->

S1 `0471dd971212` · LANBoom `dd75a2caf9bf` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 33 | 28 | 4 | 4 | 0 | 0 | 0 | 29 |
| P1 | 49 | 18 | 4 | 4 | 0 | 0 | 0 | 45 |
| P2 | 7 | 1 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 89 | 47 | 8 | 8 | 0 | 0 | 0 | 81 |

Lô: `qa1127-rc`, `qa1127-normal`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
RC3-3 và RC2-GUEST dùng chung hành trình. Không cộng Rust hay PASS cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Mode, map | 373 hình học, Forest07 hai ván, Golem đặt hụt; Zombie04, Gumiho01: hai HUD 87 → 73 → 1, DB 90 giây. | Mọi mode công khai, 3–8 ghế, hòa, quái và boss. |
| Shop, trang bị | 8.165 dòng dữ liệu; chưa kiểm hình hoặc mua trên gói này. | Giá, sprite từng nhóm, túi, thuê, Pet, hiệu ứng 217. |
| Multiplayer | Đổi chủ, Ready/Start, hai máy cùng thấy vai, nhận đổi vai trước kết quả, về sảnh. | Đồng bộ quái, reconnect, restart DB. |
| Lifecycle | Vào bằng công cụ prelogin, chưa nghiệm thu launcher. | Guest ⇄ Account, tray, resize, EN/KO, Windows. |

**Sổ lỗi từ CP413:** 34 phát hiện, 25 đã sửa và kiểm lại, 9 mở.
CP430 đóng đồng hồ và hai lỗi mới: lây sai khi chạm, ngắt do báo chết lặp.
Còn hộp Back, giờ và HP boss, vị trí quái, giữ Space, thay bot, mô tả Pet,
menu tháo bị cắt và chữ Hàn ở Hồ ly. Một lệnh muộn mỗi map sau kết quả
bị bỏ qua, chưa kết luận là lỗi.

**Baseline lịch sử:** RC2 đã chạy 5/5 (Solo rớt khi vào phòng, opcode 81).
RC3 và RC4 đã thử 11/16 (1, 2a, 3, 4, 5, 6, 8, 13b, 14, 18, 19b).
RC3 Back báo AttendanceKing.luc, lưu 5/8 ký tự, bỏ qua xóa 508. Mua và quà đúng
giao dịch nhưng sai hình. RC4 xóa được, gắn báo đầy ô, trang bị đổi sau mua/quà;
Back báo lỗi sau thoát, ca 14 sai mốc. Không cộng vào gói mới.

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
CP426–427 S1 `74cb450ea875`: 40 PASS, 2 FAIL, 26/33 P0, 11/16 RC3.
CP428–429 S1 `7496036381d1`: kết quả sớm 30–31 giây; 20 PASS gồm Ready/Start,
mua, gắn, xóa, tặng, Guest → Account, tray và đăng nhập lại.

**Tiếp:** #1129 đo hai máy sau chuyển màn, #1133 bot, baseline còn lại.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
