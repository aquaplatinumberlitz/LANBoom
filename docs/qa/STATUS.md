# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `qa/choice-1123` trên `40f5c410`.
[CP432](../evidence/checkpoints/records/CP432.json) · Khôi phục quyền chọn nhân vật
Unlock All, giữ trang bị khi đổi nhân vật, sửa thời hạn trong túi. T1 đạt 32 Rust,
hình học và dữ liệu Shop, kiểm giới hạn chữ.

<!-- counts -->

S1 `a20cc585e6b6` · LANBoom `678ca54812c8` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 35 | 30 | 5 | 5 | 0 | 0 | 0 | 30 |
| P1 | 53 | 24 | 8 | 8 | 0 | 0 | 0 | 45 |
| P2 | 7 | 3 | 3 | 3 | 0 | 0 | 0 | 4 |
| Tổng | 95 | 57 | 16 | 16 | 0 | 0 | 0 | 79 |

Lô: `qa1123-gear63`, `qa1123-shop63`, `qa1123-clear63`, `qa1123-rent63`, `qa1123-pet64`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
Thay hai lô lỗi công cụ: `empty63` sai thứ tự mua và ảnh thanh công cụ,
`pet63` sai vị trí tên do bỏ dòng hạn. Giữ bằng chứng cũ trong CP432.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Mode, map | 373 hình học; chưa chơi trận trên gói này. | Mọi mode công khai, thắng Golem, AI và hạng SS. |
| Shop | 8.165 dòng dữ liệu. Mua, hủy/xóa, tặng hai mẫu boom, số dư và đăng nhập lại. | Đúng giá, hình từng nhóm, bán lại. |
| Trang bị | Túi sạch cấp 585, 26/26, chọn lại 8–11, ô 218 tháo/gắn giữ 217. Boom thuê 53 giờ và vĩnh viễn; đổi và cho Pet ăn. | Hết hạn giữa phiên, đổi nhân vật cùng tháo đồ, hiệu ứng phía khác. |
| Multiplayer | B thấy quà khi đăng nhập. | Trận hai máy, vị trí Golem, reconnect, restart DB. |
| Lifecycle | Prelogin, đổi phiên và vào lại sau xóa. | Launcher/tray, Guest ⇄ Account, resize, EN/KO, Windows. |

**Sổ lỗi từ CP413:** 39 phát hiện, 30 đã sửa và kiểm lại, 9 mở. Thêm ba lỗi
quyền nhân vật, tự tháo đồ và hạn giả. Còn Back, giờ theo biến thể, vị trí quái,
giữ Space, thay bot, mô tả Pet, menu tháo, chữ Hàn Hồ ly và một lần đứng ở
kết quả Zombie. Không tính báo sai do script vào lỗi game.

**Baseline lịch sử:** RC2 đã chạy 5/5 (Solo rớt khi vào phòng, opcode 81).
RC3 và RC4 đã thử 14/16; thiếu trọn bộ 12/13a/19a và 16/17. RC3 Back lỗi
AttendanceKing.luc, lưu 5/8 ký tự, bỏ qua xóa 508, bốn ô tối. RC4 chọn được
nhưng mở hồ sơ tăng kho; còn lỗi Back, gắn, mua/quà. Cả hai sai hạn thuê.

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
CP426–427 S1 `74cb450ea875`: 40 PASS, 2 FAIL, 26/33 P0, 11/16 RC3.
CP428–429 S1 `7496036381d1`: kết quả sớm 30–31 giây; 20 PASS gồm Ready/Start,
mua, gắn, xóa, tặng, Guest → Account, tray và đăng nhập lại.

CP430 S1 `0471dd971212`: 8 ca đạt, 8 trận hai vai và 16 dòng thưởng.
CP431 S1 `146db0ef8635`: 10 đạt, 3 lỗi. Tám ván vai có 16 dòng thưởng,
HP boss và thua PvE đúng; Golem lệch 13,5%/25,4%, giữ Space không lặp
nhưng bấm lại được. Không kế thừa PASS, chưa loại trừ Zombie kẹt ván 5.

**Tiếp:** #1129 vị trí Golem, AI và thắng thật, #1131 giữ Space, #1133 bot, baseline còn lại.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
