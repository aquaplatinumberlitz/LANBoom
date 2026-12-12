# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `fix/room-medal` · `40479eb2`.
[CP424](../evidence/checkpoints/records/CP424.json): sửa huy chương phòng luôn ở bậc đầu
và Ẩn cấp +15 không tác dụng. [PR #1137](https://github.com/aquaplatinumberlitz/LANBoom/pull/1137)
đã gộp vào `main` tại `7bc3d9ef`.

<!-- counts -->

S1 `74cb450ea875` · LANBoom `a72ca56db4ef` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 30 | 16 | 6 | 6 | 0 | 0 | 0 | 24 |
| P1 | 46 | 10 | 6 | 6 | 0 | 0 | 0 | 40 |
| P2 | 7 | 1 | 1 | 1 | 0 | 0 | 0 | 6 |
| Tổng | 83 | 27 | 13 | 13 | 0 | 0 | 0 | 70 |

Lô: `qa1138-pair`, `qa1138-exp`, `qa1138-final`, `qa1138-retest`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, ca lặp hoặc PASS cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 hình học. Luyện tập, solo và đổi Forest07 → Forest12. | Chưa đủ mode công khai, quái, boss, lây và biến hình. |
| Shop | 8.165 dòng dữ liệu. Xu, vàng, Lv585, email. | Toàn bộ giá và sprite, thuê, mở túi, bán. |
| Pet, trang bị | Kami không văng. 218: cấp 16 giống 31 khi đeo +15, trở về 16 khi hết hạn. | Mua Dragoni, kỹ năng trong trận, hai lỗi chữ, hiệu ứng 217 phía khách. |
| Multiplayer, lifecycle | Chọn đội sớm, hết trận, thoát phòng với Huy hiệu. So 2 ô trên 2 máy ở 3 cấu hình. | Guest ↔ Account, đổi chủ, reconnect, restart DB, tray, resize, EN/KO. |

**Từ CP413:** 26 phát hiện, 18 sửa và kiểm lại (11 cũ + 5 Pet + 2 cấp), 8 mở. Còn đồng hồ Zombie, giờ và HP boss,
vị trí quái, giữ Space, lỗi gọi lại bot, khóa mô tả Pet và menu tháo bị cắt.
5 lỗi Pet: thiếu danh sách sau mua, sai alias Dragoni, đổi mất ô,
mất tooltip sau ăn, lưu sai loài khi ăn sớm. Lưu tùy chọn bot đã kiểm Rust;
[#1133](https://github.com/aquaplatinumberlitz/LANBoom/issues/1133) chưa rõ nguyên nhân ngắt phiên ban đầu.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
có ảnh RC4. CP408–419 có trang bị, mở túi, thuê, mạng, giao dịch. [CP420](../evidence/checkpoints/records/CP420.json)
S1 `4704f72188ad`: 21 ca chạy, 18 PASS, 3 FAIL; RC3 8/16 (7 PASS, 1 FAIL).
Baseline RC2 2/5; RC3 và RC4 cùng 5/16 (1, 4, 5, 8, 14). RC3 đầy túi, RC4
sai mốc ô đầu, chưa kết luận 14. RC4 còn đối chứng Practice/Pet. Bản này: 4/16 PASS.
[CP422](../evidence/checkpoints/records/CP422.json) S1 `8f2361b50b9a`: 20 PASS,
2 FAIL (Zombie 01:46, HP boss đầy sau ba đòn), 2 FLAKY. Kami sau đó qua riêng
`qa1131-tooltip` với DB khớp. `008f2af75dfe`: hai máy thấy Dragoni trong phòng.

[CP423](../evidence/checkpoints/records/CP423.json) S1 `1d707336b3cf`: 17 PASS,
1 FLAKY do tooltip che tên. Mua Mong, Bunny, Bé Bông, cho ăn, tháo, đăng nhập lại; Dragoni có sẵn;
mua/xóa boom và tặng offline. Không kế thừa PASS.

**Tiếp theo:** #1133, [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129)
đồng bộ quái và HP, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127),
P0 Guest/tray, baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành. [Quy trình](README.md).
