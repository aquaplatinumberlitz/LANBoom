# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `qa/bot-replacement` `ec8f10e7`, gói từ CP426 (`main` `4ede91ce`).
[CP427](../evidence/checkpoints/records/CP427.json): 6 ván Forest07, Zombie04 và Gumiho01 khớp
12 dòng thưởng. Hai máy vẫn hiện 01:57 đầu ván Zombie04 (server 90 giây).
[Ready/Start #1143](https://github.com/aquaplatinumberlitz/LANBoom/issues/1143)
mất lần bấm đầu sau trận nếu chuột đứng yên. T2 bắt lại lỗi 95. T1 gói CP426: 24 Rust, linter và catalog đạt.

<!-- counts -->

S1 `74cb450ea875` · LANBoom `4e2e38578894` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 33 | 26 | 26 | 26 | 0 | 0 | 0 | 7 |
| P1 | 46 | 14 | 15 | 13 | 2 | 0 | 0 | 31 |
| P2 | 7 | 1 | 1 | 1 | 0 | 0 | 0 | 6 |
| Tổng | 86 | 41 | 42 | 40 | 2 | 0 | 0 | 44 |

Lô: `qa1140-flow`, `qa1140-arrow`, `qa1140-cycle-base`, `qa1140-equipped`, `qa1140-mode-base`, `qa1140-pet-swap`, `qa1140-medals`, `qa1140-medals-expired`, `qa1133-bot`, `qa1143-coop`, `qa1143-chain`, `qa1143-migration`.
FAIL bổ sung: ZOMBIE-CLOCK.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, ca lặp hoặc PASS cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 hình học. Luyện tập, solo, đổi Forest07 → Forest12. MonWarsBBR tranh ô/giữ Space, MonGolem01 đặt trượt. | Trận thật mọi mode, quái, boss, lây và biến hình. |
| Shop, Pet, trang bị | 8.165 dòng dữ liệu. Xu, vàng, cấp, mua, gắn/tháo, xóa, quà offline, tooltip Kami, đổi và cho Pet ăn. | Giá, sprite, giao dịch, thuê, mở túi, Pet và hiệu ứng 217. |
| Multiplayer | Huy chương, +15 và hết hạn. Đội sớm, Huy hiệu, thay bot, bỏ cuộc cả hai ghế, đổi chủ. | Nhiều người, reconnect, restart DB. |
| Lifecycle | Guest → Account, đăng nhập chỉ gõ mật khẩu, hai nút ở sảnh, Thoát lúc login, tray Fluxbox, hủy đóng, dừng S1 có cảnh báo. | Chiều ngược, resize, EN/KO, Windows. |

RC3-3 và RC2-GUEST dùng chung hành trình, **11/16** ca RC3 đạt (5/5 P0) trên bản này.
Nút xanh cần bấm Chơi lại. Ẩn 20 giây: 80 nhịp, khoảng lớn nhất 347 ms,
vào Shop được; chưa tái hiện sự cố dài. Back và nút nguồn kiểm riêng.

**Từ CP413:** 30 phát hiện, 20 sửa và kiểm lại (11 cũ + 5 Pet + 2 cấp + launcher + chọn địa chỉ), 10 mở.
Còn lần bấm đầu, ngắt từ trong hộp Back, đồng hồ Zombie, giờ và HP boss, vị trí quái, giữ Space, gọi lại bot
[#1133](https://github.com/aquaplatinumberlitz/LANBoom/issues/1133), khóa mô tả Pet và menu tháo bị cắt.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
có ảnh RC4. CP408–419 có trang bị, mở túi, thuê, mạng, giao dịch. [CP420](../evidence/checkpoints/records/CP420.json)
S1 `4704f72188ad`: 21 ca chạy, 18 PASS, 3 FAIL; RC3 8/16 (7 PASS, 1 FAIL).
Baseline đã chạy: RC2 5/5 (Solo rớt khi vào phòng, opcode 81); RC3 và RC4 cùng 8/16
(1, 2a, 3, 4, 5, 6, 8, 14). RC3 Back hiện AttendanceKing.luc, ID lưu 5/8 ký tự.
RC4 Back báo lỗi sau khi thoát; riêng mã 14 sai mốc, chưa kết luận.
[CP422](../evidence/checkpoints/records/CP422.json) S1 `8f2361b50b9a`: 20 PASS,
2 FAIL (Zombie 01:46, HP boss đầy sau ba đòn), 2 FLAKY. Kami sau đó qua riêng
`qa1131-tooltip` với DB khớp. `008f2af75dfe`: hai máy thấy Dragoni trong phòng.

[CP423](../evidence/checkpoints/records/CP423.json) S1 `1d707336b3cf`: 17 PASS,
1 FLAKY do tooltip che tên. Mua Mong, Bunny, Bé Bông, cho ăn, tháo, đăng nhập lại; Dragoni có sẵn;
mua/xóa boom và tặng offline. Không kế thừa PASS.

[CP424](../evidence/checkpoints/records/CP424.json) S1 hiện tại với LANBoom `a72ca56db4ef`:
13 PASS, 4/16 RC3, hai máy xác nhận huy chương, ngụy trang +15 và hết hạn.

[CP425](../evidence/checkpoints/records/CP425.json) LANBoom `ae3406ae34e3`: 8 PASS, 1 FLAKY khi kết nối LAN.

[CP426](../evidence/checkpoints/records/CP426.json): sửa chờ IPv4, 8/8 UDP nội bộ; không suy sang Internet.
Cùng gói: `qa1143-rounds` thiếu ảnh EXP cấp 2, đã chạy đủ trong `qa1143-chain`.

**Tiếp theo:** #1143, #1133, [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129)
đồng bộ quái và HP, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127),
baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành. [Quy trình](README.md).
