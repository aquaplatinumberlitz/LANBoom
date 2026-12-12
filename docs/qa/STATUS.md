# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `fix/pet-1136` · `efe3318e`.
[CP423](../evidence/checkpoints/records/CP423.json) · [#1136](https://github.com/aquaplatinumberlitz/LANBoom/issues/1136):
mua, đổi, cho ăn và tháo Pet. Bản này đã gồm #1134 và #1135.

<!-- counts -->

S1 `1d707336b3cf` · LANBoom `a72ca56db4ef` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 30 | 16 | 11 | 11 | 0 | 0 | 0 | 19 |
| P1 | 44 | 7 | 6 | 5 | 0 | 1 | 0 | 38 |
| P2 | 7 | 1 | 1 | 1 | 0 | 0 | 0 | 6 |
| Tổng | 81 | 24 | 18 | 17 | 0 | 1 | 0 | 63 |

Lô: `qa1136-swap`, `qa1136-swap2`, `qa1136-tooltip`, `qa1136-regress`, `qa1136-life`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, ca lặp hoặc PASS cũ.

`PET-SWAP` tính FLAKY: ảnh đầu bị tooltip che tên. So vùng không bị che
và kiểm tim sau khi mở lại: PASS, hai 583 và DB khớp. Không tính hai lần.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay, mode, map | 373 hình học. Luyện tập, solo và đổi Forest07 → Forest12. | Chưa đủ mode công khai, quái, boss, lây và biến hình. |
| Shop | 8.165 dòng dữ liệu. Xu, vàng, Lv585, mua/xóa boom, tặng offline, email. | Toàn bộ giá và sprite, thuê, mở túi, bán. |
| Pet, trang bị | Mua Mong, Bunny, Bé Bông; đổi hai chiều, tháo, ăn, đăng nhập lại. Kami không văng. Dragoni có sẵn. | Mua Dragoni, kỹ năng trong trận, hai lỗi chữ, hiệu ứng 217–218 phía khách. |
| Multiplayer, lifecycle | Chọn đội sớm, hết trận, thoát phòng với Huy hiệu, đăng nhập lại. | Guest ↔ Account, đổi chủ, reconnect, restart DB, tray, resize, EN/KO. |

**Từ CP413:** 24 phát hiện, 16 sửa và kiểm lại (11 cũ + 5 Pet), 8 mở. Còn đồng hồ Zombie, giờ và HP boss,
vị trí quái, giữ Space, lỗi gọi lại bot, khóa mô tả Pet và menu tháo bị cắt.
5 lỗi Pet: thiếu danh sách sau mua, sai alias Dragoni, đổi mất ô,
mất tooltip sau ăn, lưu sai loài khi ăn sớm. Lưu tùy chọn bot đã kiểm Rust;
[#1133](https://github.com/aquaplatinumberlitz/LANBoom/issues/1133) chưa rõ nguyên nhân ngắt phiên ban đầu.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
có ảnh RC4. CP408–419 có trang bị, mở túi, thuê, mạng, giao dịch. [CP420](../evidence/checkpoints/records/CP420.json)
S1 `4704f72188ad`: 21 ca chạy, 18 PASS, 3 FAIL; RC3 8/16 (7 PASS, 1 FAIL).
Baseline RC2 2/5; RC3 và RC4 cùng 5/16 (1, 4, 5, 8, 14). RC3 đầy túi, RC4
sai mốc ô đầu, chưa kết luận 14. RC4 còn đối chứng Practice/Pet. Bản này: 7/16 PASS.
[CP422](../evidence/checkpoints/records/CP422.json) S1 `8f2361b50b9a`: 20 PASS,
2 FAIL (Zombie 01:46, HP boss đầy sau ba đòn), 2 FLAKY. Kami sau đó qua riêng
`qa1131-tooltip` với DB khớp. `008f2af75dfe`: hai máy thấy Dragoni trong phòng.

**Tiếp theo:** #1133, [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129)
đồng bộ quái và HP, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127),
P0 Guest/tray, baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành. [Quy trình](README.md).
