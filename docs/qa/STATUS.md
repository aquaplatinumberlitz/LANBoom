# LANBoom · QA trước Open Beta · 12/12/2026

**Chưa đạt.** Bản thử S1 VI P535, KR 00967, Wine 10, mã [#1128](https://github.com/aquaplatinumberlitz/LANBoom/pull/1128) `4815455b` → main `5fce9b81`. Ưu tiên [#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129): boss vẫn nhận đòn ở 00:00; màn sau trả thưởng dù còn quái.

<!-- counts -->

S1 `4704f72188ad` · LANBoom `a72ca56db4ef` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 26 | 13 | 14 | 12 | 2 | 0 | 1 | 11 |
| P1 | 41 | 6 | 6 | 5 | 1 | 0 | 0 | 35 |
| P2 | 7 | 1 | 1 | 1 | 0 | 0 | 0 | 6 |
| Tổng | 74 | 20 | 21 | 18 | 3 | 0 | 1 | 52 |

Lô: `qa1127-chain`, `qa1128-cycle`, `qa1128-all`, `qa1128-life`.
FAIL bổ sung: PVE-BOSS, PVE-MOBS.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Không cộng test Rust, dòng dữ liệu, lượt lặp hoặc PASS cũ. [CP420](../evidence/checkpoints/records/CP420.json): hai FAIL PvE từ
`qa1127-pve` (ảnh 029–049, events, db11); không đếm lại dưới GE007/008.

| Nhóm | Bằng chứng bản này | Chưa đạt / chưa kiểm |
|---|---|---|
| Gameplay, mode, map | 373 map kiểm hình học; Practice, Solo, chọn Forest12; 6 trận 2P Forest07, Zombie04, Gumiho01 đổi bên thua, hình và DB khớp | Chưa xác nhận lây/biến hình. Zombie trả kết quả còn 00:30 ở bản chẩn đoán. |
| Boss, quái | MonWarsBBR → MonGolem01: hai máy chuyển màn sau 3 báo cáo trúng; cả hai nhận 100 vàng sau màn 2 | HP gốc 10, giận 5; kiểm hết giờ, điều kiện dọn quái, thắng/thua solo và phối hợp. |
| Shop, trang bị | 8.165 dòng dữ liệu. Mua, gắn/tháo boom 1602075, hủy/xóa, đăng nhập lại, tặng offline 1602076. Vàng, Xu, Lv585, Email đạt | Chưa đủ sprite/giá KR, thuê, mở túi, đồ 217–218 phía bạn. Thiếu Pet ô 1. |
| Multiplayer, lifecycle | 2 client, chọn đội sớm, thoát phòng với Huy hiệu, chơi lại, về sảnh; Account vào lại cùng S1 | Guest ↔ Account, đổi chủ, reconnect, restart DB, launcher/tray, resize, EN/KO. |

**Lỗi có mã và bằng chứng:** 10 phát hiện, 6 đã sửa, 6 đã kiểm lại,
4 còn mở. Theo dõi từ CP413, không suy số lỗi từ số ca FAIL hay 20 hạng mục RC4.
Bản này kiểm lại 4 lỗi trên Wine (Huy hiệu, chọn đội sớm, thưởng PvP, thắng sai khi bị loại), Kind2 đổi vai chỉ Rust. Pháo giấy phía bạn chỉ có kết quả lịch sử.
Mở: đồng hồ Zombie, boss quá giờ, boss chết sớm, Golem thắng sớm.
RC3-1 lệch ảnh thanh công cụ có Chợ ma thuật, chưa xác nhận lỗi game.

**Lịch sử riêng — agy + Codex.** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094) có ảnh RC4 (Pet, Shop, Email, ID). [CP408–419](../PLAN.md#dashboard) có mẫu trang bị, mở túi, thuê, hồi quy mạng và giao dịch.
Baseline runner: RC2 chạy 2/5 (Practice, Pet); RC3 và RC4 cùng 5/16 (1, 4, 5, 8, 14).
RC3 đầy túi trước khi đo Xu; RC4 sai mốc ô đầu. Chưa kết luận 14. RC4 còn có đối chứng Practice/Pet. Bản này chạy 8/16 (7 PASS, 1 FAIL); còn heartbeat riêng.

**Tiếp theo:** sửa và đánh lại #1129, [#1127](https://github.com/aquaplatinumberlitz/LANBoom/issues/1127); khép P0 Guest/tray, baseline và các mode công khai. Còn chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Sau đó mới chơi cảm quan 20–30 phút và xin duyệt phát hành. [Quy trình](README.md).
