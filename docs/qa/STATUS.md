# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · [CP457](../evidence/checkpoints/records/CP457.json).
Đã sửa lần bấm mở map đầu tiên ở Quái Vật. Hợp Sức còn vào nhầm Golem.

<!-- counts -->

S1 `28268e63b0fc` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 54 | 49 | 7 | 7 | 0 | 0 | 3 | 44 |
| P1 | 64 | 38 | 6 | 5 | 1 | 0 | 0 | 58 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 125 | 92 | 13 | 12 | 1 | 0 | 3 | 109 |

Lô: `qa1129-first440`, `qa1129-gate446`, `qa1129-mons451`, `qa1129-dungeon456:BOSS-WIN`, `qa1129-dungeon456:GOLEM-DEFEAT`, `qa1129-tab459`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
S1 `qa1129-picker439` (`fix/monster-picker-1129`, 3e611833, đã gộp #1212).
[Ảnh, đối chứng và giới hạn](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md#cp457).

| Nhóm | Trên gói này | Còn thiếu |
|---|---|---|
| Gameplay, map | Dữ liệu 373 map. Ba đường chọn map đạt. Thắng Golem trực tiếp và sau boss, thua Golem, solo đặt hụt. | Hợp Sức ra Golem (AI-ROOM FAIL), đợt sau, các mode/map còn lại. |
| Multiplayer | Boss 10 đòn, hai đồng hồ, +100 EXP và vàng mỗi máy. Pen/Turtle trúng; SnowBear khởi tạo. | BLOCKED: Seal chết người, Golem lệch trung vị 9,54% và 9,77% sau boss. Rớt chủ, reconnect. |
| Shop, đồ | Dữ liệu 8.165 dòng, chưa chấm giao dịch trên gói này. | Giá, hình, thuê, mở túi, GE016 máy khác. |
| Lifecycle | Đăng nhập, thoát trận và quay lại phòng/sảnh trong các ca trên. | Launcher, hai lỗi 10 cũ, resize, EN/KO, restart. |

**Sổ lỗi từ CP413:** 60 phát hiện, 49 sửa và kiểm lại, 11 mở.
Còn GE009, rớt chủ (#1133), mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie và đợt quái sau.
GE016: chưa thấy thay đổi đảo ngược ở máy khác; chưa kết luận cho cả nhóm.

**Lịch sử, không chuyển điểm:** [CP456](../evidence/checkpoints/records/CP456.json):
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
