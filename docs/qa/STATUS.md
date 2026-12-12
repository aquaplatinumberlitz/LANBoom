# LANBoom · QA trước Open Beta · 12/12/2026

**Chưa đạt.** S1 VI P535, KR 00967, Wine 10, nhánh `fix/coop-1129`, mã
`35bbc25a`. [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129):
đã sửa thắng giả, còn kẹt boom, lệch quái và thanh máu không giảm.

<!-- counts -->

S1 `fc30326ac098` · LANBoom `a72ca56db4ef` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 28 | 14 | 6 | 3 | 3 | 0 | 0 | 22 |
| P1 | 41 | 6 | 0 | 0 | 0 | 0 | 0 | 41 |
| P2 | 7 | 1 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 76 | 21 | 6 | 3 | 3 | 0 | 0 | 70 |

Lô: `qa1129-green`, `qa1129-roles`.
FAIL bổ sung: BOMB-HOLD, PVE-BOSS, PVE-MOBS.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, ca lặp hoặc PASS cũ.
[CP421](../evidence/checkpoints/records/CP421.json): ba FAIL từ `qa1129-coop`.
Không đếm lại dưới GE007/008. Lô `qa1129-chain` thiếu ảnh Lv2; đã dùng bộ `rc5-mode-chain` cho toàn chuỗi thay thế.

| Nhóm | Bằng chứng bản này | Chưa đạt / chưa kiểm |
|---|---|---|
| Gameplay, mode, map | T1: 373 hình học map. 6 trận 2P Forest07, Zombie04, Gumiho01 kiểm UI và sổ thưởng, đảo bên bị loại. | Chưa xác nhận lây, biến hình, mọi mode công khai. |
| Boss | Hết giờ thua, chơi lại, đòn 10 chuyển màn ở cả hai máy. | Thanh HP đầy sau đòn 9. Chưa thấy pha giận. UI 120 giây, dữ liệu 300. |
| Quái | Hai boom trượt không thắng, thoát solo về sảnh. 2P: hạ 5, 19, 4 không trả thưởng sớm; cả đội chết báo thua. | Ảnh 086/087 lệch vị trí. Cần thắng thật khi dọn đủ 18 quái. |
| Shop, trang bị | T1 kiểm 8.165 dòng hàng. | Chưa chạy lại UI, mua, thuê, mở túi, tặng, gắn/tháo, 217–218. |
| Multiplayer, lifecycle | 2 máy, 2 trận Hợp sức, 4 khoản +50 EXP/+50 vàng, về sảnh. | Giữ Space ở boss có thể kẹt boom đến 00:00. Guest ↔ Account, đổi chủ, reconnect, restart DB, tray, resize, EN/KO. |

**Lỗi có mã và bằng chứng từ CP413:** 14 phát hiện, 9 đã sửa và kiểm lại,
5 mở: đồng hồ Zombie, thời lượng boss, thanh HP, vị trí quái, kẹt boom.
Bản này kiểm lại 3 sửa PvE: quá giờ, boss chết sớm, thắng do đặt boom.
Không suy số lỗi từ số ca FAIL hoặc 20 hạng mục RC4.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
có ảnh RC4. CP408–419 có trang bị, mở túi, thuê, mạng, giao dịch. [CP420](../evidence/checkpoints/records/CP420.json)
S1 `4704f72188ad`: 21 ca chạy, 18 PASS, 3 FAIL; RC3 8/16 (7 PASS, 1 FAIL).
Baseline RC2 2/5; RC3 và RC4 cùng 5/16 (1, 4, 5, 8, 14). RC3 đầy túi, RC4
sai mốc ô đầu, chưa kết luận 14. RC4 còn đối chứng Practice/Pet. Bản này chưa chạy RC3.

**Tiếp theo:** [#1131](https://github.com/aquaplatinumberlitz/LANBoom/issues/1131) kiểm từ chối đặt boom liên tiếp, đồng bộ quái và HP, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127),
P0 Guest/tray, baseline, các mode còn lại. Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành. [Quy trình](README.md).
