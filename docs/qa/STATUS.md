# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** S1 VI P535, KR 00967, Wine 10, nhánh `fix/hold-1131`, mã
`736ea4b8`. [CP422](../evidence/checkpoints/records/CP422.json): hai người
tranh ô đặt boom không còn bị kẹt. [#1133](https://github.com/aquaplatinumberlitz/LANBoom/issues/1133):
[PR #1134](https://github.com/aquaplatinumberlitz/LANBoom/pull/1134)
riêng `7c50bd2e`, 12 test bot đạt sau sửa lỗi tạo bot và lưu tùy chọn.
Chưa kiểm Wine trên bản ghép; khóa toàn DB vẫn có thể làm kiểm phiên thất bại.

<!-- counts -->

S1 `8f2361b50b9a` · LANBoom `a72ca56db4ef` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 30 | 16 | 15 | 14 | 0 | 1 | 1 | 14 |
| P1 | 43 | 6 | 8 | 5 | 2 | 1 | 0 | 35 |
| P2 | 7 | 1 | 1 | 1 | 0 | 0 | 0 | 6 |
| Tổng | 80 | 23 | 24 | 20 | 2 | 2 | 1 | 55 |

Lô: `qa1131-final`, `qa1131-life`, `qa1131-roles`, `qa1131-recheck`, `qa1131-hold`, `qa1131-cycle`, `qa1131-all`, `qa1131-pet`, `qa1131-bunny`.
FAIL bổ sung: GE-BUG-008, ZOMBIE-CLOCK.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, ca lặp hoặc PASS cũ.
[CP421](../evidence/checkpoints/records/CP421.json): ba FAIL cũ trên S1
`fc30326ac098` (boss, quái, giữ phím). `ROLE-RESULT` FLAKY: lần đầu hụt ảnh B, sau khi lấy ảnh cả
hai trước khi ghi, 6 ván khớp thưởng và sổ. FAIL hình: `qa1131-recheck`
ảnh 076/077 đồng hồ Zombie 01:46 > 90 s; `qa1131-hold` ảnh 045/047 thanh HP
đầy sau ba 129. `RC3-1` FLAKY do mẫu trống RC4; hai nút cũ đều vắng ở ảnh mới.
`RC2-PET` BLOCKED: thấy Mini Bunny nhưng chưa thấy ô quà Kami để rê chuột.

| Nhóm | Bằng chứng bản này | Chưa đạt / chưa kiểm |
|---|---|---|
| Gameplay, mode, map | 373 hình học, đổi Forest07 → Forest12, luyện tập, solo, chọn đội sớm. | Chưa xác nhận lây, biến hình, mọi mode công khai. |
| Boss, quái | MonWarsBBR: tranh ô 2/2, giữ Space 10,5 s rồi đặt lại 1/1. MonGolem01: hai boom trượt không thắng, thoát về sảnh. | Chưa thấy từ chối do giữ phím; còn HP, giờ boss, vị trí quái và dọn đủ 18. |
| Shop, trang bị | 8.165 dòng dữ liệu. Mua, gắn/tháo, hủy/xóa boom, đăng nhập lại, tặng offline, Xu, vàng, Lv585, thoát khi đeo Huy hiệu. | Chưa kiểm lại thuê, mở túi, bán, 217–218 trên máy khác, toàn bộ sprite. |
| Multiplayer, lifecycle | 2 máy chơi PvP, Hợp sức và về sảnh. | Guest ↔ Account, đổi chủ, reconnect, restart DB, tray, resize, EN/KO. |

**Lỗi có mã và bằng chứng từ CP413:** 17 phát hiện, 10 đã sửa và kiểm lại,
7 mở: đồng hồ Zombie, thời lượng boss, thanh HP, vị trí quái, giữ phím, gọi lại bot, lưu tùy chọn bot.
Lỗi tranh ô có đối chứng trước/sau; chưa kết luận cùng nguyên nhân với giữ phím.
Không suy số lỗi từ số ca FAIL hoặc 20 hạng mục RC4.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
có ảnh RC4. CP408–419 có trang bị, mở túi, thuê, mạng, giao dịch. [CP420](../evidence/checkpoints/records/CP420.json)
S1 `4704f72188ad`: 21 ca chạy, 18 PASS, 3 FAIL; RC3 8/16 (7 PASS, 1 FAIL).
Baseline RC2 2/5; RC3 và RC4 cùng 5/16 (1, 4, 5, 8, 14). RC3 đầy túi, RC4
sai mốc ô đầu, chưa kết luận 14. RC4 còn đối chứng Practice/Pet. Bản này chạy 8/16: 7 PASS, 1 FLAKY.

**Tiếp theo:** #1133, [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129)
đồng bộ quái và HP, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127),
P0 Guest/tray, baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành. [Quy trình](README.md).
