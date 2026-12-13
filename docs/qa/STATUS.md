# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10. Lượt hiện tại là gói `qa1129-drawui554`
(manifest `e4bb55595f3783cfb`, server archive `5cd072d67fa7`). Ca hòa PvP hết giờ
đã được sửa và kiểm lại: DB ghi `timeout`, cả hai người nhận `draw`, và hai client
hiển thị **HÒA!!**. Open Beta vẫn bị chặn bởi các nhóm chưa chạy và các blocker lịch sử.

<!-- counts -->

S1 `5cd072d67fa7` · LANBoom `e39517a4dd1c` (12 ký tự đầu của các artifact trong
`qa1129-stalemate555/build.json`; archive đầy đủ nằm trong local/runs).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 58 | 53 | 0 | 0 | 0 | 0 | 1 | 57 |
| P1 | 68 | 43 | 1 | 1 | 0 | 0 | 0 | 67 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 133 | 101 | 1 | 1 | 0 | 0 | 1 | 131 |

Lô hiện tại: `qa1129-drawui554:PVP-DRAW`, `qa1129-stalemate555:PVP-STALEMATE`.
FAIL bổ sung: không.

<!-- end counts -->

S1 `qa1129-drawui554` trên nhánh `fix/draw-ui-1129`, commit `f54996fe` sau rebase
trên `origin/main`; bản sửa UI đang chờ PR #1229. Bằng chứng runtime giữ tại
`local/runs/qa1129-stalemate555/PVP-STALEMATE/1/settlement.json`.
Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

| Nhóm | Trên gói này | Còn thiếu |
|---|---|---|
| Gameplay, map | Gói hiện tại mới chạy CATALOG (8.165 dòng) và không có ca gameplay ngoài PvP hòa. Kết quả lịch sử giữ riêng bên dưới. | Tất cả mode/map và trận thắng/thua thật. |
| Multiplayer | `PVP-STALEMATE` Forest07: hai phía cùng `196→175→180`, `timeout` 186 giây, +50/+50 và **HÒA!!**. | PVP-DRAW đồng thời, chuyển chủ, reconnect, đồng bộ quái/boss. |
| Shop, đồ | Chưa chạy trên bundle UI mới. | Giao dịch, giá, hình, thuê, mở túi, gắn/tháo và máy thứ hai. |
| Lifecycle | Phiên Wine mới khởi động và kết thúc sạch sau ca hòa. | Launcher, hai lỗi 10 cũ, resize, EN/KO, restart. |

**Hai FAIL:** giữ Space ở boss và Golem chỉ đặt một lần, bấm lại được.
Chưa có chuẩn KR tự lặp. hold532 thay hai ca boss thiếu ảnh ở hold526.
GEAR-PEER BLOCKED: riêng 217 không đổi điểm ảnh ổn định, 218 đổi 71 trên cả hai máy.

**Sổ lỗi game từ CP413:** 63 phát hiện, 52 sửa và kiểm lại, 11 mở; PR #1229
đã kiểm lại nhãn hòa PvP trên bundle mới nhưng chưa merge nên không kế thừa PASS
cho các ca khác.
Đã kiểm bot kẹt lối hẹp. Mở: rớt chủ, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie đợt quái sau và nhãn hòa AI.

**Lịch sử, không chuyển điểm:** ai521 `ad989fbc80c0` 8/8 gồm chọn map,
AI đơn và 2v2. ai519 `e89a945772a8` tái hiện bot đứng yên 2/3 map có vật cản.
[CP458](../evidence/checkpoints/records/CP458.json): trên gói cũ 2v2
FLAKY vì một lần B trễ đăng nhập, MAP-EARLY chưa bắt kịp thời điểm.
[CP457](../evidence/checkpoints/records/CP457.json) thắng boss/Golem, lệch
Golem 9,54% và 9,77% vượt 8%. CP446–456 đã kiểm Zombie/Hồ ly, PvP,
Luyện tập, solo, năm map quái, cấp +15, mẫu Nón, boom, Pet, mua thiếu 1 Xu
hoặc đầy 160 ô, gắn/tháo, bán, xóa, tặng, 11 ca launcher và ba hộp thoại.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Tiếp:** đối chứng nhãn hòa PvP và AI, đo lệch quái (#1129), AI và các map còn lại, giữ Space (#1131),
theo dõi rớt chủ (#1133), trang bị trên máy khác. Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
