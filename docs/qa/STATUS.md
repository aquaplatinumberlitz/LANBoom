# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10. Lượt hiện tại là gói `qa1123-build559`
(server archive `b584633e84cb`, relay queue 64). Ca hòa PvP hết giờ
đã được sửa và kiểm lại: DB ghi `timeout`, cả hai người nhận `draw`, và hai client
hiển thị **HÒA!!**. Open Beta vẫn bị chặn bởi các nhóm chưa chạy và các blocker lịch sử.

<!-- counts -->

S1 `b584633e84cb` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 58 | 53 | 6 | 6 | 0 | 0 | 1 | 51 |
| P1 | 68 | 44 | 2 | 2 | 0 | 0 | 0 | 66 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 133 | 102 | 8 | 8 | 0 | 0 | 1 | 124 |

Lô: `qa1123-visual560`, `qa1123-bomb567`, `qa1129-wave563`, `qa1129-seal566`.
FAIL bổ sung: không.

<!-- end counts -->

S1 `qa1129-drawui554` trên `main` commit `24ae24d4` (PR #1229 đã merge); bản sửa UI
đã tích hợp. Bằng chứng runtime giữ tại
`local/runs/qa1129-stalemate555/PVP-STALEMATE/1/settlement.json`.
Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

| Nhóm | Trên gói này | Còn thiếu |
|---|---|---|
| Gameplay, map | CATALOG 373 map/8.165 dòng; MonGolem01 thắng trực tiếp và qua boss, mỗi người +100/+100; Pen có 3 đòn trúng hai stream. | Seal không có đòn trúng khi cả hai còn sống; đồng bộ hình Golem vẫn BLOCKED; các mode/map còn lại. |
| Shop, đồ | Shop và túi PASS; mua thật, Bomb295/Bomb310 gắn–đặt–tháo PASS, đối chiếu icon KR. | Toàn bộ danh mục, giá, thuê và nhóm trang trí khác. |
| Multiplayer | Hai máy cùng kết quả Golem/Boss và relay không mất gói; PvP hòa giữ bằng chứng bundle cũ. | PVP-DRAW đồng thời, chuyển chủ, reconnect, đồng bộ vị trí Golem. |
| Shop, đồ | Chưa chạy trên bundle UI mới. | Giao dịch, giá, hình, thuê, mở túi, gắn/tháo và máy thứ hai. |
| Lifecycle | Phiên Wine mới khởi động và kết thúc sạch sau ca hòa. | Launcher, hai lỗi 10 cũ, resize, EN/KO, restart. |

**Hai FAIL:** giữ Space ở boss và Golem chỉ đặt một lần, bấm lại được.
Chưa có chuẩn KR tự lặp. hold532 thay hai ca boss thiếu ảnh ở hold526.
GEAR-PEER BLOCKED: riêng 217 không đổi điểm ảnh ổn định, 218 đổi 71 trên cả hai máy.

**Sổ lỗi game từ CP413:** 63 phát hiện, 53 sửa và kiểm lại, 11 mở; PR #1229
đã kiểm lại và tích hợp nhãn hòa PvP. Các ca khác vẫn không kế thừa PASS nếu
bundle, client hoặc logic ảnh hưởng đến chúng thay đổi.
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
