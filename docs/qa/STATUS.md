# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · [CP459](../evidence/checkpoints/records/CP459.json).
Bot đã phá thùng ở hai map từng kẹt. Hết giờ Forest24: thưởng hòa nhưng cả hai hiện THUA.

<!-- counts -->

S1 `96dd4e6b977c` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 56 | 51 | 8 | 6 | 2 | 0 | 0 | 48 |
| P1 | 67 | 42 | 6 | 6 | 0 | 0 | 1 | 60 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 130 | 98 | 14 | 12 | 2 | 0 | 1 | 115 |

Lô: `qa1129-ai525`, `qa1129-bot527`, `qa1129-hold526:GOLEM-HOLD`, `qa1129-hold526:GOLEM-MISS`, `qa1129-hold532`, `qa1123-peer533`, `qa1123-medal535`, `qa1123-exp536`, `qa1123-max537`, `qa1123-room538`.
FAIL bổ sung: không.

<!-- end counts -->

S1 `qa1129-ai524` (refactor/room-bomb-1129, c8d0c597 → ac83e4fa, cùng cây nguồn).
[Đối chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md#cp459).
Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

| Nhóm | Trên gói này | Còn thiếu |
|---|---|---|
| Gameplay, map | Dữ liệu 373 map. Forest24 hai ván đơn, mỗi ván thua +30 EXP và +30 vàng. Desert05, Patrit14, Tomb22 tự đặt boom. | Thắng máy, các mode/map còn lại. |
| Multiplayer | Forest24 2v2 cùng kết quả và thưởng. Forest07 thay bot và trả phòng. | Chuyển chủ, reconnect, lệch quái và boss. |
| Shop, đồ | 8.165 dòng dữ liệu. +15 cấp 16 → 31, hết hạn về 16, cả hai máy. Cấp trần và 3 lượt ra phòng có Huy hiệu. | Giao dịch, giá, hình, thuê, mở túi, GE016 máy khác. |
| Lifecycle | Về phòng, chơi lại và thoát sớm về sảnh. Sau thay bot: 1 người, 0 phòng. | Launcher, hai lỗi 10 cũ, resize, EN/KO, restart. |

**Hai FAIL:** giữ Space ở boss và Golem chỉ đặt một lần, bấm lại được.
Chưa có chuẩn KR tự lặp. hold532 thay hai ca boss thiếu ảnh ở hold526.
GEAR-PEER BLOCKED: riêng 217 không đổi điểm ảnh ổn định, 218 đổi 71 trên cả hai máy.

**Sổ lỗi game từ CP413:** 63 phát hiện, 52 sửa và kiểm lại, 11 mở.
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
