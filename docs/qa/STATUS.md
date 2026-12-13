# LANBoom · QA trước Open Beta · 13/12/2026

**Chưa đạt.** KR 00967 VI P535 · Wine 10 · `fix/golem-relay-1129` trên `681d86f8`.
[CP431](../evidence/checkpoints/records/CP431.json) · Sửa chuyển cập nhật quái, HP boss
và lỗi tính thưởng hòa khi thua PvE. T1 30 Rust đạt. Riêng bài Web Shop có một
lỗi HTTP khi chạy cả workspace trước sửa thưởng, chạy riêng đạt; chưa rõ nguyên nhân.

<!-- counts -->

S1 `146db0ef8635` · LANBoom `678ca54812c8` (SHA-256 gói Linux).

| Mức | Ca | Tự động | Đã chạy | PASS | FAIL | FLAKY | BLOCKED | NOT TESTED |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| P0 | 35 | 30 | 4 | 2 | 2 | 0 | 0 | 31 |
| P1 | 52 | 21 | 3 | 3 | 0 | 0 | 0 | 49 |
| P2 | 7 | 1 | 0 | 0 | 0 | 0 | 0 | 7 |
| Tổng | 94 | 52 | 7 | 5 | 2 | 0 | 0 | 87 |

Lô: `qa1129-coop55`.
FAIL bổ sung: không.

<!-- end counts -->

Mỗi ID một lần. Tự động = kịch bản client; đã chạy = PASS + FAIL + FLAKY.
RC3-3 và RC2-GUEST dùng chung hành trình. Không cộng Rust hay PASS cũ.

| Nhóm | Bản này | Còn thiếu |
|---|---|---|
| Mode, map | 373 hình học. MonWarsBBR: 9 lần giảm HP, đổi cam ở 5, đòn 10 chuyển màn, đồng hồ đặt lại. | Mọi mode công khai, thắng Golem, AI và hạng SS khi thua. |
| Shop, trang bị | 8.165 dòng dữ liệu; chưa kiểm hình hoặc mua trên gói này. | Giá, sprite từng nhóm, túi, thuê, Pet, hiệu ứng 217. |
| Multiplayer | Tranh ô, đặt lại, thua do bị loại và hết giờ, cùng +30/+30 mỗi ván, về phòng. Golem FAIL cả vào thẳng và chuyển màn (lệch hình trung vị 13,5% và 25,4%). | Vị trí Golem, reconnect, restart DB. |
| Lifecycle | Vào bằng công cụ prelogin, chưa nghiệm thu launcher. | Guest ⇄ Account, tray, resize, EN/KO, Windows. |

**Sổ lỗi từ CP413:** 36 phát hiện, 27 đã sửa và kiểm lại, 9 mở.
Đã kiểm lại HP và thưởng thua. Còn Back, thời lượng theo biến thể KR, vị trí
quái, giữ Space, thay bot, mô tả Pet, menu tháo, chữ Hàn Hồ ly và một lần
đứng ở kết quả Zombie. Chưa tính hạng SS hay lỗi công cụ vào số lỗi game.

**Baseline lịch sử:** RC2 đã chạy 5/5 (Solo rớt khi vào phòng, opcode 81).
RC3 và RC4 đã thử 11/16 (1, 2a, 3, 4, 5, 6, 8, 13b, 14, 18, 19b).
RC3 Back báo AttendanceKing.luc, lưu 5/8 ký tự, bỏ qua xóa 508. Mua và quà đúng
giao dịch nhưng sai hình. RC4 xóa được, gắn báo đầy ô, trang bị đổi sau mua/quà;
Back báo lỗi sau thoát, ca 14 sai mốc. Không cộng vào gói mới.

**Lịch sử agy + Codex:** [#1094](https://github.com/aquaplatinumberlitz/LANBoom/pull/1094)
ảnh RC4; CP408–425 kiểm túi, thuê, Pet, huy chương, giao dịch, PvP, bot và launcher.
CP426–427 S1 `74cb450ea875`: 40 PASS, 2 FAIL, 26/33 P0, 11/16 RC3.
CP428–429 S1 `7496036381d1`: kết quả sớm 30–31 giây; 20 PASS gồm Ready/Start,
mua, gắn, xóa, tặng, Guest → Account, tray và đăng nhập lại.

CP430 S1 `0471dd971212`: 8 ca đạt, 8 trận hai vai và 16 dòng thưởng.
Sau đó S1 `12321f39651f` có một lần A đứng ở kết quả Zombie ván thứ năm.

**Tiếp:** #1129 vị trí Golem, AI và thắng thật, #1131 giữ Space, #1133 bot, baseline còn lại.
Chặn Windows 10 sạch 2K/DPI/D3D9/CEF/IME, M8, Internet thật. Chưa phát hành.
[Quy trình](README.md).
