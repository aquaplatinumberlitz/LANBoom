# LANBoom · QA trước Open Beta · 14/12/2026

**Chưa đạt Open Beta.** [CP472](../evidence/checkpoints/records/CP472.json) · Wine 10 VI, KR 00967.
S1 `qa1129-combo732` (mã Rust trùng `6fe3c669`, PR #1259), LANBoom `player372`.
**Đã sửa tự thoát bóng sau boss. Forest07 đạt kiểm rớt chủ và vào lại phòng.**
Xem [bằng chứng](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).
**Đề RC3 riêng: 15/16 PASS**, gồm 5/5 P0. P2 còn nhãn người nhận lấn ô nhập.
Không lấy điểm bản khác để bù. Đã chạy = PASS + FAIL + FLAKY, mỗi ID một lần.

<!-- counts -->

S1 `67db7a41972a` · LANBoom `e39517a4dd1c` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 77 | 71 | 4 | 4 | 0 | 0 | 0 | 73 |
| P1 | 73 | 49 | 0 | 0 | 0 | 0 | 0 | 73 |
| P2 | 7 | 5 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 157 | 125 | 4 | 4 | 0 | 0 | 0 | 153 |

Lô: `qa1129-cut735`, `qa1129-cap740`.
FAIL bổ sung: không.

<!-- end counts -->

Hai chiều rời, bốn lần mất kết nối. Năm bản ghi trận, mỗi trận đúng
một người nhận thưởng. PVP-HOST-DROP đạt hai lần, tính một ID.
Vào lại phòng sau trận, chưa nối lại ván đang chơi.

| Nhóm | Trên gói đang kiểm | Còn thiếu |
|---|---|---|
| PvP thường | Forest07: chủ hoặc khách bỏ trận. | 2v2 và đồng hồ. |
| Săn thủ lĩnh | Forest07 1v1: chủ rớt, khách thắng. | 2v2, cờ, chọn vai, hồi sinh. |
| Multiplayer | Chủ rớt ở phòng và giữa trận. | Internet, nối lại ván. |
| Monster | Dùng player403, xem dưới. | Đồng bộ, đợt sau. |
| Shop và trang bị | Kiểm dữ liệu 8.165 dòng, 373 map. | Chưa chấm ảnh và hành vi trên gói này. |
| Lifecycle | Hai Account, mở lại đúng phòng bốn lần. | Guest, resize, tray, EN/KO. |

**Cùng S1, player403 `700793f0bc10` (tách bảng): 5 P0 đạt.**
test736 thắng sau boss, thua hai người và thua khi chủ hoặc khách rời:
4 trận, 8 khoản đúng. reverse739: GOLEM-SYNC đạt. Đảo vai ngoài bộ đề
BLOCKED: đỉnh lệch 21,25%, khách trễ ở cả hai chiều. Chưa rõ nguyên nhân.

**Lịch sử, không chuyển điểm.** [CP471](../evidence/checkpoints/records/CP471.json)
S1 `7d915346d7ac`, player403: 6/9 P0. Ba FAIL cùng lỗi #82: tự thoát
bóng sau boss khi cả hai ở lại hoặc một người rời. clock726 `5c47035e39d8`
cùng client: play727 thua đúng khi còn cả hai và khi khách rời; chủ rời
hết giờ trước chuyển màn, đường thắng bị loại sớm. lag733 vào thẳng Golem
đạt, qua boss BLOCKED (lệch trung vị 10,63%).
[CP470](../evidence/checkpoints/records/CP470.json)
S1 `16f4f8ebe3e1`, player372: #81 Forest12 đã sửa (#1255), PvP 185 → 121 giây,
Săn thủ lĩnh 186 → 122, hai ván hòa đúng thưởng. Trên S1 `86df4772bc8a`
cùng player372, four721 đã kiểm lại chuyển vai Forest07, đủ 8 khoản,
KILL của D 01 → 00 trên bốn máy. Chưa có cờ riêng.
[CP461–469](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md):
đã kiểm riêng từng gói các lỗi #77–80 (xử thua khi đội trưởng rời,
đặt boom một người, quyền quái, người rời xuất hiện lại). Các gói cũ
có ca đạt cho Snow, Pen, Seal, Turtle, Golem, 2v2, KILL/SAVE, lên cấp,
tray, Guest → Account, tặng/bán/xóa, hai boom, Pet và thuê. Chưa xác
nhận hết map, danh mục hay hiệu ứng hai phía.

**Sổ lỗi từ CP413:** 82 phát hiện, 68 có sửa, 66 kiểm lại đạt, 16 còn mở.
Còn cờ, rớt chủ khi thay bot, mở lại sau xóa, Back, giờ theo biến thể,
lệch quái, giữ Space, menu tháo, chữ Hàn Hồ ly, đứng ở kết quả Zombie,
đợt quái sau, nhãn hòa AI, áo và lớp phụ kiện, nhãn nhận quà,
ngắt chữ ở mô tả cờ và cảnh báo lệch đội.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Ưu tiên:** PvP thường, Monster (#1129), cờ và hồi sinh Săn thủ lĩnh,
rớt chủ khi thay bot (#1133), giữ Space (#1131). Chưa nghiệm thu Windows 10 sạch
2K/DPI/D3D9/CEF/IME, M8 và Internet thật. Chưa phát hành. [Quy trình](README.md).
