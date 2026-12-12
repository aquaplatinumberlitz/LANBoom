# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `fix/timed-result-1145` `58fbcfb5`.
[CP428](../evidence/checkpoints/records/CP428.json) · S1 phân biệt thắng do hết giờ với loại đối thủ.
T1: 25 test Rust, linter và catalog đạt. Workspace: 1.372 đạt, 2 bỏ qua.

<!-- counts -->

S1 `7496036381d1` · LANBoom `4e2e38578894` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 33 | 27 | 1 | 1 | 0 | 0 | 0 | 32 |
| P1 | 47 | 15 | 2 | 1 | 1 | 0 | 0 | 45 |
| P2 | 7 | 1 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 87 | 43 | 3 | 2 | 1 | 0 | 0 | 84 |

Lô: `qa1145-end`.
FAIL bổ sung: ZOMBIE-CLOCK.

<!-- end counts -->

Một ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Chỉ tính lô đầy đủ cùng cặp gói. Không cộng test Rust hoặc bản cũ. Lô riêng `qa1145-final` đạt bỏ cuộc, đổi chủ,
nhưng công cụ sai trạng thái ở ván hết giờ thứ hai nên loại lô đó khỏi bảng.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 hình học. Zombie04 và Gumiho01: đổi người bị loại và chờ hết giờ. | Đồng hồ cả hai map vượt 90 giây. Lây, biến hình, chơi trọn từng mode, PvE, boss. |
| Shop, Pet, trang bị | 8.165 dòng dữ liệu. | Giá và sprite từng nhóm, giao dịch, túi, thuê, Pet, hiệu ứng 217. |
| Multiplayer | Hai ghế, thưởng 100/30 cả UI và DB. | Ready/Start, bot, đồng bộ quái, reconnect, restart DB. |
| Lifecycle | Đăng nhập Account trên hai máy. | Guest, tray, heartbeat, dừng S1, resize, ngôn ngữ, Windows. |

**Sổ lỗi từ CP413:** 31 phát hiện, 21 đã sửa và kiểm lại (20 trước CP428 + #1145), 10 mở.
Còn lần bấm đầu, ngắt trong hộp Back, đồng hồ Zombie, giờ và HP boss, vị trí quái,
giữ Space, thay bot, khóa mô tả Pet và menu tháo bị cắt. Các mục chưa đủ bằng chứng
nghiệm thu như lây và biến hình vẫn chặn mở thử.

**Baseline lịch sử, không cộng vào bản này:** RC2 đã chạy 5/5 (Solo rớt khi vào phòng,
opcode 81). RC3 và RC4 cùng 8/16 (1, 2a, 3, 4, 5, 6, 8, 14). RC3 Back báo
AttendanceKing.luc, nhớ 5/8 ký tự; RC4 Back báo lỗi sau thoát, ca 14 sai mốc.

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
[CP426–427](../evidence/checkpoints/records/CP427.json) S1 `74cb450ea875`, cùng LANBoom:
40 PASS, 2 FAIL (Ready, đồng hồ), 26/33 P0, 11/16 RC3. Sau đó `qa1145-retry` tái hiện
mã 10 khi ngừng nhịp, vào lại Shop không cần restart S1. `qa1145-roles` chưa thấy
đổi vai khi chạm, hai máy hiển thị Golem khác vị trí và HP boss còn đầy sau bảy lần đặt.

**Tiếp:** #1143 Ready/Start, #1127 đồng hồ và đổi vai, #1129 quái/boss, #1133 bot,
baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8,
Internet thật. Chưa phát hành. [Quy trình](README.md).
