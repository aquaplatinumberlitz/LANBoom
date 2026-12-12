# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `qa/launcher-session` · `73be5427`.
[CP425](../evidence/checkpoints/records/CP425.json): sửa báo lỗi khi rời sảnh
[#1139](https://github.com/aquaplatinumberlitz/LANBoom/issues/1139). Còn lỗi tìm địa chỉ
[#1140](https://github.com/aquaplatinumberlitz/LANBoom/issues/1140): `qa1139-all`
hỏng trước đăng nhập, cùng gói mở lại được. Tính FLAKY cho S1-INVITE, không quy cho nhớ ID.

<!-- counts -->

S1 `74cb450ea875` · LANBoom `ae3406ae34e3` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 33 | 23 | 7 | 6 | 0 | 1 | 0 | 26 |
| P1 | 46 | 12 | 2 | 2 | 0 | 0 | 0 | 44 |
| P2 | 7 | 1 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 86 | 36 | 9 | 8 | 0 | 1 | 0 | 77 |

Lô: `qa1139-red`, `qa1139-all2`.
FAIL bổ sung: S1-INVITE.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, ca lặp hoặc PASS cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 hình học, Guest tạo và rời phòng. | Trận thật mọi mode, quái, boss, lây và biến hình. |
| Shop, Pet, trang bị | 8.165 dòng dữ liệu; Guest và Account vào và rời Shop. | Giá, sprite, giao dịch, thuê, mở túi, Pet và hiệu ứng 217. |
| Multiplayer | Chưa chạy hai máy trên cặp gói này. | Đồng bộ, đổi chủ, reconnect, restart DB. |
| Lifecycle | Guest → Account, đăng nhập chỉ gõ mật khẩu, hai nút ở sảnh, Thoát lúc login, tray Fluxbox, hủy đóng, dừng S1 có cảnh báo. | Mã mời, chiều ngược, resize, EN/KO, Windows. |

RC3-3 và RC2-GUEST dùng chung hành trình, **2/16** ca RC3 đạt trên bản này.
Nút xanh cần bấm Chơi lại. Ẩn khoảng 20 giây: 80 nhịp, khoảng lớn nhất 345 ms,
vào Shop được; chưa tái hiện sự cố dài. Đã tách ảnh lỗi công cụ `qa1139-flow*`.

**Từ CP413:** 28 phát hiện, 19 sửa và kiểm lại (11 cũ + 5 Pet + 2 cấp + launcher), 9 mở.
Còn mã mời, đồng hồ Zombie, giờ và HP boss, vị trí quái, giữ Space, gọi lại bot
[#1133](https://github.com/aquaplatinumberlitz/LANBoom/issues/1133), khóa mô tả Pet và menu tháo bị cắt.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
có ảnh RC4. CP408–419 có trang bị, mở túi, thuê, mạng, giao dịch. [CP420](../evidence/checkpoints/records/CP420.json)
S1 `4704f72188ad`: 21 ca chạy, 18 PASS, 3 FAIL; RC3 8/16 (7 PASS, 1 FAIL).
Baseline RC2 2/5; RC3 và RC4 cùng 5/16 (1, 4, 5, 8, 14). RC3 đầy túi, RC4
sai mốc ô đầu, chưa kết luận 14. RC4 còn đối chứng Practice/Pet. RC3 lưu ID dài 5 thay vì 8 trong `qa1139-rc3`.
[CP422](../evidence/checkpoints/records/CP422.json) S1 `8f2361b50b9a`: 20 PASS,
2 FAIL (Zombie 01:46, HP boss đầy sau ba đòn), 2 FLAKY. Kami sau đó qua riêng
`qa1131-tooltip` với DB khớp. `008f2af75dfe`: hai máy thấy Dragoni trong phòng.

[CP423](../evidence/checkpoints/records/CP423.json) S1 `1d707336b3cf`: 17 PASS,
1 FLAKY do tooltip che tên. Mua Mong, Bunny, Bé Bông, cho ăn, tháo, đăng nhập lại; Dragoni có sẵn;
mua/xóa boom và tặng offline. Không kế thừa PASS.

[CP424](../evidence/checkpoints/records/CP424.json) S1 hiện tại với LANBoom `a72ca56db4ef`:
13 PASS, 4/16 RC3, hai máy xác nhận huy chương, ngụy trang +15 và hết hạn.

**Tiếp theo:** #1140, #1133, [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129)
đồng bộ quái và HP, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127),
baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành. [Quy trình](README.md).
