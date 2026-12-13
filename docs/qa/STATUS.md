# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · [CP458](../evidence/checkpoints/records/CP458.json).
Hợp Sức đã vào trận AI. Còn bot đứng nơi hẹp và một lần máy B trễ đăng nhập.

<!-- counts -->

S1 `e89a945772a8` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 56 | 51 | 3 | 2 | 0 | 1 | 0 | 53 |
| P1 | 64 | 38 | 3 | 3 | 0 | 0 | 1 | 60 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 127 | 94 | 6 | 5 | 0 | 1 | 1 | 120 |

Lô: `qa1129-ai502:MONSTER-FIRST`, `qa1129-ai502:MAP-FIRST`, `qa1129-ai502:AI-ROOM`, `qa1129-ai504`, `qa1129-ai506`, `qa1129-ai507`, `qa1129-ai509`.
FAIL bổ sung: không.

<!-- end counts -->

S1 `qa1129-ai500` (fix/ai-battle-1129, fff1405c, #1218 → 749c205a).
[Đối chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md#cp458).
Tự động = kịch bản client. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

| Nhóm | Trên gói này | Còn thiếu |
|---|---|---|
| Gameplay, map | Dữ liệu 373 map. Quái Vật chọn Pen/Seal; Hợp Sức chọn 4 map AI. Forest24 thua 2 trận đơn, về phòng và +30 EXP/+30 vàng từng lượt. | Thắng, map khác. Desert05, Patrit14 bot đứng yên. Tomb22 có đặt boom. MAP-EARLY trễ cửa sổ. |
| Multiplayer | Forest07 thay bot đạt. Forest24 2v2 cùng kết quả và thưởng, FLAKY vì máy B trễ đăng nhập ở lượt trước. | Chuyển chủ, reconnect, Seal và lệch Golem. |
| Shop, đồ | 8.165 dòng dữ liệu. | Giao dịch, giá, hình, thuê, mở túi, GE016 máy khác. |
| Lifecycle | Đăng nhập, về phòng/sảnh, thoát nhanh Hợp Sức. | Launcher, hai lỗi 10 cũ, resize, EN/KO, restart. |

**Sổ lỗi game từ CP413:** 62 phát hiện, 51 sửa và kiểm lại, 11 mở.
Đã đóng GE009 sai mode và bot đứng sân trống. Mở: bot nơi hẹp, rớt chủ,
mở lại sau xóa, Back, giờ theo biến thể, lệch quái, giữ Space, menu tháo,
chữ Hàn Hồ ly, đứng ở kết quả Zombie và đợt quái sau.
Lỗi runner #1220 không tính vào lỗi game; đã bỏ điểm ảnh thưởng còn chạy.

**Lịch sử, không chuyển điểm:** [CP457](../evidence/checkpoints/records/CP457.json)
`28268e63b0fc` thắng boss/Golem, lệch Golem 9,54% và 9,77% vượt 8%.
[CP456](../evidence/checkpoints/records/CP456.json):
`e672ee20ab5d` đổi và chăm Pet 2/2; `8588ba0f0f58` 41 PASS, 1 FAIL, 2 BLOCKED.
Đã kiểm Zombie/Hồ ly, PvP, mẫu Nón và boom, mua thiếu 1 Xu hoặc đầy 160 ô, gắn/tháo,
bán, xóa, tặng, 11 ca launcher và di chuột ba hộp thoại. CP446–454: Luyện tập,
solo, năm map quái, hết giờ, cấp +15, bốn ô trang bị và đổi nhân vật.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Tiếp:** đo lệch quái (#1129), AI và các map còn lại, giữ Space (#1131),
theo dõi rớt chủ (#1133), trang bị trên máy khác. Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
