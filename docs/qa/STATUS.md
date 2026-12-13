# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/golem-win-1129` trên `284ecd3e`.
[CP437](../evidence/checkpoints/records/CP437.json) · Hai đường thắng hợp sức. T1 đạt 32 Rust, dữ liệu Shop/map và kiểm giới hạn chữ.

<!-- counts -->

S1 `905fc09179cc` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 38 | 33 | 11 | 10 | 1 | 0 | 1 | 26 |
| P1 | 56 | 27 | 13 | 13 | 0 | 0 | 0 | 43 |
| P2 | 7 | 5 | 5 | 5 | 0 | 0 | 0 | 2 |
| Tổng | 101 | 65 | 29 | 28 | 1 | 0 | 1 | 71 |

Lô: `qa1123-switch92`, `qa1123-suite92`, `qa1123-review92`, `qa1123-shop92`, `qa1123-visual92`, `qa1123-pet92`, `qa1123-rent92`, `qa1129-lane95`, `qa1129-pair96`, `qa1129-pair106`, `qa1129-loss107`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Gói CP435 trước tách module kho; không gán PASS cho gói đóng lại từ main.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | 373 map kiểm hình học. MonWarsBBR 10 đòn, HP và giờ đúng; MonGolem01 trượt 2 lần solo, hạ đủ 18 quái cả vào thẳng và sau boss, có thưởng và lên cấp. | Mọi mode công khai, AI và hạng SS. |
| Shop | 8.165 dòng dữ liệu. 7 Nón khớp R37, 2 boom khớp ảnh chuẩn. Mua, hủy/xóa, quà, bán 1600033 +20.000 Vàng. | Tên trống ở kết quả bán, danh mục còn lại, giá và alias. |
| Trang bị | Túi trống, 26/26, tháo 217/218 rồi đổi nhân vật, chiều gắn +15, boom thuê 53 giờ và vĩnh viễn, Pet010, đổi và cho Pet ăn. | Pet khác, hạn giữa phiên, tháo sạch. |
| Multiplayer | B nhận quà. Hai trận cùng phiên, 4 khoản thưởng. Vị trí lệch 16,69% khi vào thẳng (FAIL), 13,68% sau boss (BLOCKED). | Hiệu ứng, đổi chủ, reconnect. |
| Lifecycle | Prelogin, đăng nhập lại sau xóa và bán, kiểm DB. | Restart server, launcher/tray, Guest ⇄ Account, resize, EN/KO. |

**Sổ lỗi từ CP413:** 43 phát hiện, 34 đã sửa và kiểm lại, 9 mở.
Đã sửa cả gắn +15 sau đổi và tháo trước đổi. Còn tên món sau bán,
Back, giờ theo biến thể, vị trí quái, giữ Space, thay bot, menu tháo, chữ Hàn
Hồ ly và một lần đứng ở kết quả Zombie. Không tính báo sai do script.

**Baseline lịch sử:** đã thử RC2 5/5, RC3 và RC4 mỗi bản 16/16 (không phải số PASS).
RC2 Solo rớt khi vào phòng; RC3 lỗi 4 nhãn bán/xóa/quà và 9 hình, RC4
qua nhãn nhưng sai 7 Nón; cả hai còn lỗi Pet, Back và thời hạn thuê.

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
CP426–427 S1 `74cb450ea875`: 40 PASS, 2 FAIL, 26/33 P0, 11/16 RC3.
CP428–429 S1 `7496036381d1`: kết quả sớm 30–31 giây; 20 PASS gồm Ready/Start,
mua, gắn, xóa, tặng, Guest → Account, tray và đăng nhập lại.

CP430 S1 `0471dd971212`: 8 ca đạt, 8 trận hai vai và 16 dòng thưởng.
CP431 S1 `146db0ef8635`: 10 đạt, 3 lỗi. Tám ván vai có 16 dòng thưởng,
HP boss và thua PvE đúng; Golem lệch 13,5%/25,4%, giữ Space không lặp
nhưng bấm lại được. Không kế thừa PASS, chưa loại trừ Zombie kẹt ván 5.

CP432 S1 `a20cc585e6b6` + LANBoom `678ca54812c8`: 16 PASS gồm túi trống
26/26, chọn nhân vật, giữ ô 217/218, hạn thuê và Pet. Khác gói hiện tại.

CP433 S1 `a20cc585e6b6` + LANBoom `c973d3cb0938`: 8 PASS. Thêm
PROFILE-SWITCH sau đó: lỗi cả hình và DB trên S1 cũ; bản thử 83 chỉ
đúng hình. Không tính các lô này vào số đạt trên bản mới.

CP434 S1 `0a51404278c8`: 20 PASS, nhưng ca bổ sung tháo rồi đổi bị
gắn lại 218. Riêng gói dò `3cd51b8bd8b9`: hai máy không thấy cờ cấp 585
đổi theo ô 217. Chưa đủ căn cứ chấm hiệu ứng (GE016).

**Tiếp:** #1129 vị trí Golem, AI và các map quái còn lại, #1131 giữ Space, #1133 bot, tên món và đổi đồ.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
