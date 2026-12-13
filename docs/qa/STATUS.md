# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · [CP456](../evidence/checkpoints/records/CP456.json).
Hợp Sức vào nhầm Golem. Lệch quái sau boss và lần bấm chọn map đầu ở Quái Vật còn mở.

<!-- counts -->

S1 `e672ee20ab5d` · LANBoom `700793f0bc10` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 52 | 47 | 1 | 1 | 0 | 0 | 0 | 51 |
| P1 | 62 | 36 | 1 | 1 | 0 | 0 | 0 | 61 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 121 | 88 | 2 | 2 | 0 | 0 | 0 | 119 |

Lô: `qa1123-swap425`, `qa1123-pet425`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
S1 `qa1123-pets419` (nhánh `refactor/tls-pets-1123`, `94b1e09d`) chỉ kiểm lại đổi
và chăm Pet sau tách mã. Đối chiếu trước/sau: cùng 70 Rust PASS, một bỏ qua mỗi lần.

**Lô rộng trước tách Pet**, S1 `8588ba0f0f58` + cùng LANBoom, không chuyển điểm:
41 PASS (25 P0, 14 P1, 2 P2), 1 FAIL P1, 2 BLOCKED P0. [Nguồn và giới hạn](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md#cp456).

| Nhóm | Lô rộng | Còn thiếu |
|---|---|---|
| Gameplay, map | 373 map dữ liệu. 8 ván Zombie/Hồ ly, thắng Golem, thua SnowBear. Hợp Sức ra Golem (GE009 FAIL). | Đội AI, điểm vai, đợt sau, các mode/map còn lại. |
| Multiplayer | PvP 2 ván, 4 đội hình quái, Pen và Snow trúng. Sau boss: 11/18 rồi 18/18; lệch đỉnh 20,18%. | BOSS-WIN và BOSS-GOLEM vẫn BLOCKED. Rớt chủ, reconnect. |
| Shop, đồ | 8.165 dòng dữ liệu. Hình 7 Nón, 2 boom. Mua, gắn/tháo, xóa, tặng, bán. Đúng lỗi thiếu 1 Xu và đầy 160 ô. | Giá và hình còn lại, thuê, mở túi, GE016 máy khác. |
| Lifecycle | 11 ca launcher, ẩn 20 giây, mất nhịp có chủ đích và vào lại. 3 hộp thoại qua hover. | Hai lỗi 10 cũ chưa rõ nguyên nhân, resize, EN/KO, restart. |

**Sổ lỗi từ CP413:** 60 phát hiện, 48 sửa và kiểm lại, 12 mở.
Còn GE009, mở map sớm từ Quái Vật (bản chẩn đoán), rớt chủ (#1133),
mở lại sau xóa, Back, giờ theo biến thể, lệch quái, giữ Space, menu tháo,
chữ Hàn Hồ ly, đứng ở kết quả Zombie và đợt quái sau.
GE016: chưa thấy thay đổi đảo ngược ở máy khác; chưa kết luận cho cả nhóm.

**Lịch sử:** CP454: lỗi nhãn quà đã sửa, lệch Golem còn mở. CP449–453:
từng kiểm đổi nhân vật, bốn ô trang bị, cứu Nền và cấp +15. CP446–448:
Luyện tập, solo, PvP, thua năm map quái, hết giờ SnowBear và boss.
Không kế thừa PASS.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Tiếp:** đo lệch quái (#1129), AI và các map còn lại, giữ Space (#1131),
theo dõi rớt chủ (#1133), trang bị trên máy khác. Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
