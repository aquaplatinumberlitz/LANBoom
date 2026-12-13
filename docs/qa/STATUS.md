# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI · Wine 10 · `qa/visual-1123` trên `e7d4a76b`.
[CP433](../evidence/checkpoints/records/CP433.json) · Sửa khóa mô tả Pet và chữ
khi bán. T1 đạt 32 Rust, dữ liệu Shop/map và kiểm giới hạn chữ.

<!-- counts -->

S1 `a20cc585e6b6` · LANBoom `c973d3cb0938` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 35 | 30 | 4 | 4 | 0 | 0 | 0 | 31 |
| P1 | 54 | 25 | 2 | 2 | 0 | 0 | 0 | 52 |
| P2 | 7 | 5 | 2 | 2 | 0 | 0 | 0 | 5 |
| Tổng | 96 | 60 | 8 | 8 | 0 | 0 | 0 | 88 |

Lô: `qa1123-shop77`, `qa1123-visual78`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Không cộng lần dò hoặc lặp lại trên cùng build.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Gameplay | 373 map kiểm hình học; chưa chơi trận trên gói này. | Mọi mode công khai, thắng Golem, AI và hạng SS. |
| Shop | 8.165 dòng dữ liệu. 7 Nón khớp R37, 2 boom khớp ảnh chuẩn. Mua, hủy/xóa, quà, bán 1600033 +20.000 Vàng. | Tên trống ở kết quả bán, danh mục còn lại, giá và alias. |
| Trang bị | Gắn/tháo boom, mở túi, tooltip Pet010 hết lộ khóa. | Pet khác, hạn giữa phiên, đổi nhân vật cùng tháo đồ. |
| Multiplayer | B thấy quà lúc đăng nhập. | Hiệu ứng phía khác, đồng bộ quái, đổi chủ, reconnect. |
| Lifecycle | Prelogin, đăng nhập lại sau xóa và bán, kiểm DB. | Restart server, launcher/tray, Guest ⇄ Account, resize, EN/KO. |

**Sổ lỗi từ CP413:** 41 phát hiện, 32 đã sửa và kiểm lại, 9 mở.
Đã kiểm lại khóa Pet trên Bé Bỏng và ngắt chữ lúc bán. Còn tên món sau bán,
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

**Tiếp:** #1129 vị trí Golem, AI và thắng thật, #1131 giữ Space, #1133 bot, tên món và đổi đồ.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
