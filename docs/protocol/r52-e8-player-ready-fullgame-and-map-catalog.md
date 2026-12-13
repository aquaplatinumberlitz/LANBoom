# Nghiệm thu E8: Chuẩn hóa Full-Game cho Player, Danh mục `333` Map có Minimap thật và Bộ 3 Archive `v1.0.0-e8` (`r52`)

## Phạm vi và 3 archive phát hành (`kre-release-bundle-v2`, phiên bản `v1.0.0-e8`)

Tiếp nối [`r50`](r50-e6-gui-installer-3-archives.md) và [`r51`](r51-e7-l10n-pack-v5-ui-ux-polish.md), đợt `E8` (`p493`) rà soát toàn diện quy trình kiểm thử tính năng in-game từ góc nhìn người chơi thực tế, gỡ bỏ các giới hạn phiên dạng probe, bật sẵn toàn bộ hệ thống Full-Game mặc định cho cả Phòng riêng `O1` lẫn Máy chủ độc lập `S1`, mở khóa trọn bộ **`333` bản đồ chơi được kèm ảnh thu nhỏ minimap thật**, và đóng mới bộ **3 archive phát hành cuối `v1.0.0-e8`** (giữ nguyên gói giao diện người chơi `pha-d-l10n-pack-v5` `0d6b7012d9015535f797f54096b869d10ce63213030a34f3dde295b23abebf4a`):

| File | Nền tảng | Vai trò | Kích thước (bytes) | SHA-256 |
|---|---|---|---|---|
| `LANBoom-Windows-Setup.zip` | Windows | Client + tùy chọn `BoomServer` | `1166191606` | `60e55020586d7514181220dd16c28dad94658380df47c83da35d894e798594a8` |
| `LANBoom-Linux.tar.gz` | Linux | Client portable (kèm Wine 10.20) | `1201246968` | `3d1ff41899853d17a431726e8972421ec46aea685bd021788d107a0fb76aed7d` |
| `BoomServer-Linux.tar.gz` | Linux | Server S1 độc lập (`0` file client) | `35879033` | `bdbb6e352b0ed3bfb83429c47fbac6a3a089bfde2b836947a4daab7a9d72d38c` |

- `release-manifest.json`: `756` bytes (`24595d8c372c710b77f14b5571676c21ed27da1c653f8da3ada7956f33a240af`).
- `SHA256SUMS.txt`: `269` bytes (`5162943e11e9e4f421dd4503ed2dc774053c3ed4d78f5d68a15bbab7e3b3888b`).
- `LANBoom-Setup.exe`: `20597910` bytes (`0ca4159d021ab82fa827018901b2e6e1272343d13e9eb58012c2df094a0f7ea9`); manifest S1 Linux `0f20afdfd10f09232187831307d3ae7fb7259c1fa96f0d43bd565dd82f8a1270` và S1 Windows `fad57b5cc7fa3ba48c2e11fc673352ef0b636dac17ddd39d10bbfff394c747b2`.
- `tools/release_bundle.py --verify-dir`, `tools/verify_e4_clean_delivery.py --verify-release-dir` và `--dry-fixture` đều đạt `status = passed`.

## Bốn trụ cột nâng cấp trải nghiệm người chơi & độ bền phiên

1. **Gỡ trần phiên probe, thêm `soft-guard` chống văng kết nối và sửa 8 lỗi luồng giao diện thật (`kr-service`, `kr-wire`):**
   - Trong chế độ `player_full_game_mode`, gỡ bỏ các trần đếm gói probe (`8`/`16`/`32`/`64`/`4096`) và bỏ ngắt kết nối khi gõ chat nhanh `<500ms`; bật cơ chế `soft-guard` ghi nhận nhẹ (`native_tls_soft_guard_ignored`) cho các gói phụ trợ hậu đăng nhập trên mọi pha (Sảnh, Phòng chờ, Nạp trận, Trong trận, Bảng điểm) thay vì cắt TCP.
   - Mở khóa chat Sảnh và sửa tiêu đề phòng qua chuỗi định danh tự động tại `CSelfInfo+0x21C` kết hợp cờ xác thực trong `S→C 23`; hỗ trợ lưới bản đồ lớn `19x17` (`BigBattle`) ngay trong `Catalog` đa bản đồ.
   - Hoàn thiện chu trình rời Siêu thị khứ hồi (`C→S 109(0)` → `S→C 258` + `S→C 103(11)` → `C→S 86` → `S→C 241` + `S→C 258`), chấp nhận `C→S 67(u16)` phân trang/vào lại Sảnh lũy đẳng, mở rộng `join82_with_password` nhận đủ mã nhân vật `0..=255 | 0x1FFF`, bỏ qua thông báo phụ `C→S 79` ngay trước `C→S 86` khi bấm `←` rời Phòng chờ, cho phép xuất phát đơn 1P hoặc một đội trên phòng Quái vật / Hiệp lực tạo từ GUI (`Manner`), và chặn gói `C→S 96(0)` tự động lúc mới mở phòng không ghi đè bản đồ PvE mặc định.
2. **Đồng bộ cấu hình Full-Game mặc định giữa Phòng riêng `O1` và Máy chủ `S1` (`tools/rust_package_runtime.py`):**
   - Cả `prepare-friends` (`O1`) và `prepare-s1` (`S1`) đều kích hoạt sẵn `player_full_game_mode = true`, `enable_b4_live_probe = true`, PvE `F3`, mở rộng `F4` (Siêu thị `S→C 20`/`521`/`746`, Trang Cá nhân `S→C 23`/`69`, Lucci `S→C 135`, thưởng ván `economy_policy`), xã hội `F5` (Quảng trường `Square01`, Bang hội, Cặp đôi, Thì thầm, Thư, Loa), sự kiện `F6` (`19` hệ thống cốt lõi) và bản đồ tự tạo `F7` (`268 → 666`), vẫn bảo đảm `BoomServer` không chứa bất kỳ file `.idx`/`.idd`/`.exe`/`.bik` nào của client.
3. **Mở khóa `333` bản đồ kèm siêu dữ liệu minimap chính thức (`tools/kr_pack_config.py`, `tools/kr_pack_export.py`, `pickups.rs`):**
   - Mở rộng danh sách mặc định `full-game` từ `22` lên trọn bộ **`333` bản đồ** đã kiểm chứng địa hình (`213` `F1-a` + `96` `F1-e` + `17` `F2` + `7` `F3`), kết hợp chính sách vật phẩm hợp nhất `report_derived_full_game` (`56` vật phẩm/thú cưỡi đặt sẵn + `27` vật phẩm rơi từ hộp).
   - Điền trường `s0 = map_name` thật, nhãn bản địa hóa `s1` và bộ tham số `(theme, img, gt, tail)` chuẩn từ `fxdynmapinfo.ssd` vào `Table238` (`S→C 238`), giúp khung Phòng chờ và hộp chọn bản đồ hiển thị đúng **ảnh thu nhỏ minimap thật**, đồng thời bổ sung dòng bí danh `gt = 0x006c` cho chế độ Quái vật `Tự do` (`mode = 14`) và Hiệp lực (`mode = 16`).
4. **Bộ kiểm thử hành trình người chơi E2E 3 lượt liên hoàn trên Wine (`kre-e8-player-journey-e2e-v1`):**
   - **`o1_full_journey` (`829` sự kiện, `0` văng kết nối, `0` lỗi `stage_guard`):** 2 người chơi vào/đi dạo/chat/rời Quảng trường `Square01`, thì thầm hai chiều, mở Nhiệm vụ & Bang hội, vào/thoát Siêu thị **`10` lần liên tiếp**, vào/thoát Trang Cá nhân **`10` lần liên tiếp**, tạo Phòng thường + khách B vào phòng hiển thị minimap `Forest07` thật, đổi bản đồ **`18` lần liên tiếp** trên danh mục `333` map, mở hộp Map sáng tạo (`268 → 666`), gõ chat dồn `<500ms`, đấu trọn ván `PopcadeB01` → `PERFECT!!` → quay về Phòng chờ (`room_return_refreshed = 2`).
   - **`o1_pve_monster_coop` (`194` sự kiện, `0` văng kết nối, `0` lỗi `stage_guard`):** Tạo phòng Hiệp lực tự chọn `MonGolem01` kèm minimap thật + bảng chọn map Hiệp lực → bấm `←` về Sảnh → tạo phòng Quái vật `Tự do` tự chọn `MonWarsBBR` kèm minimap thật → xuất phát đơn 1P hạ Boss thắng trận và quay lại Phòng chờ (`room_return_refreshed = 1`).
   - **`s1_full_smoke` (`238` sự kiện, `0` văng kết nối, `0` lỗi `stage_guard`):** Máy chủ `BoomServer S1` độc lập (`333` map) phục vụ trọn vòng Siêu thị, Trang Cá nhân, Quảng trường `Square01`, Map sáng tạo, trận 2 người `Forest07` về lại phòng và cộng thưởng bền vững vào SQLite `player_profiles` (`100` Lucci / `100` EXP thắng, `30` Lucci / `30` EXP thua).
   - Toàn bộ thư mục build/test tạm đã được xóa sạch sau khi kiểm định (`deleted_bytes = 51839849398`).

## Giới hạn

- Kết quả cài đặt/gỡ sạch trên Windows 10 VM / Debian 13 giữ theo [`r50`](r50-e6-gui-installer-3-archives.md), bộ hiển thị `pha-d-l10n-pack-v5` giữ theo [`r51`](r51-e7-l10n-pack-v5-ui-ux-polish.md) và phép đo mạng thật 4G/CGNAT qua VPS S1 giữ theo [`r48`](r48-e4-4g-cgnat-vps-cross-isp-match.md); các hộp thoại phụ chuyên sâu ít dùng khi nhận gói ngoài phạm vi hiện được `soft-guard` hấp thụ an toàn không làm đứt kết nối.

## CP425 · vòng đời LANBoom trên S1 sau E8

KR 00967 VI, Wine 10, hai gói Linux trong [CP425](../evidence/checkpoints/records/CP425.json).
Trong `qa1139-ui2` cả Guest và Account chọn **Đăng nhập lại** ở sảnh:
socket đóng, companion kết thúc mã 1 trước tiến trình game. Launcher hiển thị lỗi
và khóa Chơi. RC3 cũng gặp ở Guest. Khi companion trả 1 trước, launcher tiếp tục
kiểm game tối đa 2 giây; chỉ chấp nhận thành công khi game thoát mã 0. Giữ xử lý
riêng cho phiên hết hạn, phòng đóng, dừng theo lệnh và lỗi thực.

`qa1139-red`: nút đỏ **Thoát game** sau Guest → Shop → phòng rồi Account.
`qa1139-all2`: nút xanh trả về launcher, bấm Chơi thủ công và nhập lại mật khẩu.
Không xác nhận tự chuyển tới form. Dừng S1 khi đang ở sảnh vẫn báo lỗi.
Một lượt `qa1139-all` không tìm thấy địa chỉ lúc khởi động (#1140), trước bước đăng nhập.
Đây là hành vi sản phẩm trong mạng thử, không xác nhận Windows hay luật máy chủ KR.

## CP426 · tìm máy chủ LAN và mũi tên Back

Với [CP426](../evidence/checkpoints/records/CP426.json), kết quả DNS-SD khớp mã
nhưng chỉ có IPv6 hoặc cổng 0 không được kết thúc lượt tìm IPv4. Vẫn dùng cùng
hạn chờ, kiểm danh tính, ưu tiên địa chỉ LAN và dự phòng loopback. Ca Rust
`lan_server_waits_for_ipv4_after_ipv6_only_resolution` nhận danh sách rỗng trước
sửa, sau sửa chọn đúng IPv4 đến sau. Trong lab, 8/8 lần thử UDP cùng máy nhận được
dữ liệu (4 loopback, 4 card ảo); một lượt dò phụ trước đó không thấy bản tin
trong 2,5 giây. Đây là lỗi có thể gây mất địa chỉ, chưa chứng minh là nguyên nhân
duy nhất của lần lỗi CP425. Không ngoại suy sang hai mạng thật.

Mũi tên Back ở sảnh khác nút nguồn: RC3 hiện `AttendanceKing.luc` ngay khi bấm,
RC4 xác nhận đăng nhập lại rồi khóa Chơi (companion mã 1). Bản mới `qa1140-arrow`
về launcher và Chơi sáng. RC3 cũng có hộp lỗi sau khi Account chọn nút đỏ.
RC2 trong đối chứng riêng: Guest bấm nút đỏ vẫn ở sảnh; Thoát từ form đăng nhập
vẫn ở form sau 20 giây. RC4 qua Guest → Account và nhớ ID. Xem các bước
trong [runner](../qa/runner.md); chỉ gói Linux riêng, Wine 10, VI.

## CP427 · bỏ cuộc, đổi chủ và bấm lại sau trận

[Hai client VI](../evidence/checkpoints/records/CP427.json) trên Wine 10, cùng gói CP426.
Trong `qa1143-quit`, thoát giữa ván Forest07 gửi 202, về sảnh 69.
Máy còn lại nhận 170, 175 và 180, rồi phòng bỏ ghế cũ. Khác với ngắt kết nối.
Hai ván đầu người bỏ cuộc lần lượt ở ghế 1 và 0. DB ghi forfeit, loss/left
0 EXP và 0 vàng, win/present 100 và 100. Ghế 1 thành chủ khi ghế 0 rời.
Chủ cũ vào lại, đổi đội và Ready; ghế 1 mở ván ba và thắng khi ghế 0 bị loại.
Sau khi đổi chủ trong phòng chờ, ván bốn ghế 0 thắng, ván năm ghế 1 bỏ cuộc.
Cả năm chung phiên phòng, mỗi ván hai dòng thưởng.

[Ready/Start](https://github.com/aquaplatinumberlitz/LANBoom/issues/1143):
sau ván ba và bốn, giữ vị trí chuột trên Ready, bấm một lần không có 95,
máy kia chưa đổi nhãn; lần hai thấy 95 và hai 110. Start cũng thiếu 104
lần đầu. Di ra rồi vào trước khi bấm là đối chứng. Chưa tách được Wine
và xử lý input của client. Xem ảnh 061–064, 083–089 và actions.jsonl.
Riêng `qa1143-chain` kiểm 12 dòng thưởng qua sáu ván, không chứng minh
đồng hồ hay lây nhiễm. `qa1133-bot` kiểm lỗi tạo bot có kiểm soát; chưa
tái hiện nguyên nhân mất kết nối ban đầu.

## CP428 · Hết giờ F2 và mất nhịp launcher

KR 00967, Wine VI, LANBoom Linux `4e2e38578894`. Trong `qa1145-roles`
(S1 `74cb450ea875`), Zombie04 và Gumiho01 kết thúc sau 90 giây. Cả hai
người còn ở trong trận, DB lại ghi `elimination`. Hai nhân vật đi qua nhau
và đứng chồng lên nhau nhưng không thấy đổi vai (ảnh 028–029 và 051–052).
Có 212/357 ở log gửi, chưa thấy 182/236. Sau đó, trên MonWarsBBR, bấm
đặt boom mười lần, thấy 118 và 129, hai máy chuyển sang MonGolem01.
Thanh máu còn đầy ở ảnh 093–094. Ở màn kế, cùng thời điểm trên đồng hồ
hai màn hình nhưng Golem ở các vị trí khác nhau (103–106). Chưa xác nhận
mười lần trúng boss, hành vi lây hoặc đồng bộ quái.

[#1145](https://github.com/aquaplatinumberlitz/LANBoom/issues/1145):
quyết định F2 mang theo nguyên nhân. Nếu chỉ do hết giờ, vẫn trả thưởng
cho đội thắng nhưng lưu `complete/timeout`. Nếu đã loại hết đối thủ thì
giữ `elimination`, kể cả khi kiểm đúng hạn. Không đổi 175, mức thưởng
hoặc ghi lại trận cũ. Đọc lịch sử có `timeout` cần bản hỗ trợ giá trị này.
`qa1145-final` (S1 `7496036381d1`): hai lần bỏ cuộc, đổi chủ và bốn
ván loại người đạt. Sau Zombie04 công cụ quên đưa chủ phòng về trạng
thái phòng nên tự dừng ở lần Start tiếp theo; giữ log này riêng.

Sau khi sửa mô hình hai ghế, `qa1145-end` chạy liên tục sáu ván:
bốn ván đổi người bị loại đều `elimination`, hai ván còn đủ người đều
`complete/timeout`, hai dòng `present`. Hiệu hai mốc giây trong DB là 91.
Cả hai màn hình và biên nhận khớp 100/30 vàng và EXP. Ảnh 095–096 và
113–114 vẫn hiện 01:44 trong trận; ở bảng thưởng Zombie04 (099–100)
còn 00:31 và 00:30, Gumiho01 (117–118) cùng còn 00:31. Không dùng
kết quả thanh toán để xác nhận đồng hồ.

`qa1145-retry` trên S1 cũ: giữ LANBoom ngừng hoạt động 11,5 giây sau
khi vào Shop. Prelogin ghi `stop_requested reason=heartbeat`, game báo
mã 10, companion kết thúc bình thường. Thử lại → Chơi → đăng nhập cùng
tài khoản → Shop thành công, không khởi động lại S1. Đối chứng dừng S1
từ GUI cho `tls_close reason=timeout`, kết thúc mã 1. Không quy mọi
lỗi 10 cho heartbeat hoặc cho thao tác thu nhỏ.

## CP429 · Bấm lại sau trận, mua và gắn boom

Wine 10, KR 00967 VI. [#1143](https://github.com/aquaplatinumberlitz/LANBoom/issues/1143)
trên S1 `7496036381d1`. Trong `qa1143-stock` (LANBoom `4e2e38578894`), khách
giữ nguyên chuột từ ván 1, bấm Ready sau khi về phòng nhưng thiếu 95.
Cửa sổ game nay cập nhật vị trí trỏ tại đúng tọa độ cũ trước lần nhấn trái
lặp lại. Không phát thêm lần bấm hoặc thay đổi tọa độ con trỏ.

`qa1143-fixed` (LANBoom `dd75a2caf9bf`): hai màn hình đứng chuột trên
Ready và Start, có đủ hai yêu cầu 95, bốn phản hồi 110 và hai yêu cầu
104 qua hai ván, đủ bảng thưởng và trở về sảnh. Đếm 104 theo sự kiện
yêu cầu phòng, không tính log thống kê nhân vật cùng mã. Hai lượt dựng
VI/EN/KO khớp nhau; chỉ VI đã chơi trong đợt này.

Lô `qa1143-slots` kiểm bấm đúp: mua 1602075, nhận một món, trừ 9.900 Xu,
đăng ký và tháo 153198, DB về đúng trạng thái sau mua. Hủy không xóa,
xác nhận xóa đúng một lần và vào lại túi trống ô đó. Quà 1602076 đến
người nhận offline khi đăng nhập mới. Hai tài khoản thử cục bộ.

Đối chứng RC3/4 dùng cùng bản sao DB ban đầu. Bộ nhận ảnh đầu tiên
đòi boom ở ô 1 nên báo sai. RC4 ở ô 3: `qa1145-rc4slots` mua được,
đăng ký báo hết ô trống dù hiện hai ô không giới hạn, vẫn xóa được.
`qa1145-rc4` tặng được. RC3 ở ô 5, biểu tượng hộp quà giống ô 3 và 4,
tooltip phân biệt đồng phục, nón và boom. `qa1145-scan` kiểm cả năm
trang đầu, vào lại rồi tặng theo tên trong hộp mua. Đúng hai lần trừ
9.900 cho hai giao dịch, một quà trong DB và một boom theo tooltip
máy nhận. Không suy PASS cho sprite RC3.

Trong `qa1145-delete`, khớp tên qua tooltip và kiểm ô 5. Sau hủy,
xác nhận xóa với mật khẩu: server bỏ qua 508, ô vẫn có món. So ảnh sau
giao dịch và DB: RC4 đổi các slot trang bị ngoài ý muốn trong hành trình
mua và tặng (chưa cô lập thời điểm). Phát lại phép kiểm mới với snapshot
bắt cả hai lần đổi, không báo trên `qa1143-slots`.

`qa1143-life`: mời S1, Guest sang Account, Back, đăng nhập lại, thử lỗi
10 và dừng server, tray SNI/X11 qua Fluxbox đạt. Khi ẩn 20 giây có
80 nhịp, cách nhau tối đa 358 ms, vào Shop thành công.


## CP445 · hồi quy launcher VI và heartbeat

Wine 10, Linux Fluxbox và D-Bus riêng. S1 `68dfddb4f357`, LANBoom
`c973d3cb0938`, fixture `qa1129-desk172.json`, lệnh Làn A trong
[runner](../qa/runner.md). desk172 chọn tiếng Anh theo máy thử, nút
Run khác ảnh Chạy. Không kết luận server không khởi động. desk173
chọn tiếng Việt khi gọi runner: 11 ID PASS, trong đó RC2-GUEST
và RC3-3 dùng chung đường Guest → Shop → phòng → thoát → Account.
locale174 không đặt ngôn ngữ bên ngoài, runner chọn VI cho tiến trình
con, xác nhận S1-INVITE và TRAY-SERVER. Có kiểm danh sách cửa sổ,
ẩn thật, đăng ký và kích hoạt SNI, hủy xác nhận đóng.

Back, nhớ đủ ID, đăng nhập lại bằng mật khẩu, thoát từ form, nút xanh
rồi bấm Chơi và cảnh báo khi tắt S1 đều đạt. Trong 20,09 giây ẩn,
80 lần tăng beat, khoảng dài nhất 351 ms, sau đó mở Shop. Dừng riêng
launcher 11,5 giây: log companion chỉ ra hết heartbeat, client báo
lỗi 10, launcher hiện lỗi rồi cho thử lại và vào Shop trên cùng S1.
Đây là đối chứng có chủ đích, không xác định nguyên nhân duy nhất của
lần rớt tự nhiên. Không thay Windows hay Internet thật.

## CP446 · phòng, trang bị và trận sau sửa Hợp sức

S1 `68dfddb4f357`, LANBoom `c973d3cb0938`, KR 00967 VI, Wine 10.
T2 qua kr-prelogin; ID lô trong [QA](../qa/STATUS.md).

- room175, mode176, pvp177: hai lượt bỏ cuộc Forest07 đảo vai,
  mỗi lần người rời nhận 0, người ở lại +100 EXP và +100 Vàng.
  Đổi chủ, vào lại, Ready không di chuột, chọn đội 585 → 97 trước
  setup, ba lượt chơi thường và rời phòng ba lần khi đeo Huy hiệu
  với bộ Đội trưởng. Người thắng +100/+100, thua +30/+30, kể cả
  khi người thắng lên cấp 2. Luyện tập, solo thua, Forest07 →
  Forest12, bốn đường duyệt theo cặp và bảy thao tác Shop đều về sảnh.
- gear178, level179, expired180: huy chương 585, 16 + 15 so với
  31 thật và sau hết hạn về 16 đều khớp hai máy. Ảnh 006 của RC2-PET
  có tên Kami mini, thấp hơn vùng mẫu 28 px. Không chấm đạt khi
  chưa xác nhận thoát tooltip rồi về sảnh.
- bot181: sau lỗi tạo bot, cặp phiên 4/6 thành 4/8, kết quả thua
  +30/+30. Chưa tái hiện nguyên nhân ban đầu của #1133.
- hold182: hai ca chỉ đặt một lần khi giữ Space, nhả bấm lại
  được. Không kết luận game gốc phải lặp. lane183: ba quái bị
  loại ở góc trái trên cả hai màn, không chấm vị trí khi đang chạy.
- time184: SnowBear và boss cùng bắt đầu đo ở 114/114 giây,
  sau 107 giây còn 7/6 và 7/7. Nhận 175 sau 113,16 và 113,23 giây,
  hai kết quả thua +30/+30 mỗi người mỗi trận, 180 và về phòng.
- role185: Zombie04 và Gumiho01 mỗi map hai lượt đổi vai khi
  người thường bị loại. Sau bốn trận mỗi người từ 200 lên 460 EXP.
  Hết giờ cả hai map sau 91 giây: người thường thắng. Khi tiếp xúc
  vai đặc biệt thắng. Tám ván, 16 khoản thưởng. Hai dòng cùng ghi
  số 1 và số điểm 0 sau tiếp xúc; chưa chấm cách tính điểm.
- pet187 đạt sau khi chọn trước vùng tên vĩnh viễn, giữ nguyên
  ngưỡng. visual171 ảnh 067 và 068 có tên ở xác nhận nhưng thiếu
  ở kết quả, chấm lại qua SHOP-SELL-NAME.
- window186: sau yêu cầu 585 của khách, trước setup, bấm Ready
  khiến server đóng luồng tại 95. Cùng lô, mở chọn map Hợp sức
  trước setup không có danh sách sau 3 giây. map193 kéo dài
  quan sát tới 8 giây vẫn không mở dù đã nhận MonGolem01.

### CP447 · Ready khi vào phòng

- CP446, `window186`: khách gửi 95 sau 585 trước khi ghi xong setup,
  bị đóng luồng. Giữ ý định cuối trên đúng lượt vào phòng của khách
  ở Idle, chỉ trong full-game sau khi kiểm hình dạng gói. Không sửa
  trạng thái Ready cho tới khi ghi xong. Start nhanh không áp dụng
  ý định chờ. Hủy, đổi map hoặc đổi đội không giữ Ready cũ.
- Wine 10, KR 00967 VI, `qa1129-verify196`, gói thử `1e480cf8dcf4`:
  585 → 95 → setup → 110 ở hai luồng. 080-B-ready và 083-B-empty1
  ghi nhận trạng thái và ô trống sau khi rời. Hai máy về sảnh.
  Cùng phiên: chọn đội sớm, đối soát hai trận và Ready/Start lặp
  không di chuột. Không nới ngưỡng phát hiện thời điểm.
- Bán Huy hiệu: [F4](f4-inventory-cosmetics.md), kịch bản và giới hạn
  ở [runner](../qa/runner.md).

### CP448 · Lần mở đầu của phòng Hợp sức

- Lô `qa1129-map193` trên S1 `68dfddb4f357`: bấm trước khi ghi xong
  thiết lập, đợi 8 giây vẫn không mở. Bản thử map199 gửi 110 sớm mở
  được hộp rỗng. map204 gửi cả bộ lọc sớm vẫn trống: 96 sau thiết lập
  chọn Forest07 (328), không phải bản đồ Hợp sức.
- S1 `57f096bc77d2`, KR 00967 VI, Wine 10. Chỉ lúc chủ vừa tạo phòng
  mode 16 của full-game, gửi ngay người và bộ lọc, bỏ yêu cầu chọn
  Forest07 sai mode. `first213/MAP-FIRST`: sau 585, ghi xong trước
  lần bấm đầu. 009-A có danh sách, 011-A và 016-A khớp sự kiện
  536 (Pen) và 623 (Seal). Không chấm MAP-EARLY. Giữ trượt ở map208
  do vùng so lần hai chạm vạch chọn và play211 do chờ đổi map dù
  Golem đã mặc định. Xem [mẫu ảnh](../qa/runner.md).
- Cùng gói: hai người thua trên cả năm map, một người đặt hụt Golem.
  `room214` qua đổi map thường, đổi chủ, chọn đội và Ready sớm,
  Ready lặp. Lần đầu PVP-REWARDS hết giờ xdotool khi còn ở phòng;
  resume cùng gói đạt hai ván. `sale215`: bán đúng Huy hiệu 1600033, +20.000 Vàng,
  túi giảm 5 → 4 sau vào lại. Tên trên hai hộp khớp.
- `boss216`: 18 Golem trực tiếp, rồi 10 lần trúng boss và 18 Golem.
  Cả hai trận mỗi người nhận đúng 100 EXP và 100 Vàng. Thanh máu và
  đồng hồ đạt trong ca chuyển màn riêng. Sáu cặp ảnh mỗi đường:
  trực tiếp trung vị 6,89%, đỉnh 13,23%, nhưng 17.233 pixel khác
  (ngưỡng 15.000), BLOCKED. Sau boss 14,87%, đỉnh 25,68% vượt 25%,
  FAIL dù chuyển 2.137/2.137 gói theo bộ đếm. Chưa kết luận nguyên
  nhân hoặc xác nhận AI đổi pha.

## CP451 · đóng phiên khi thu hồi bot

KR 00967 VI, Wine 10, S1 `746f1473817c` (bad4681c), LANBoom
`c973d3cb0938`. #1186 áp lại cùng patch trên main sau tách Shop.
Không chuyển điểm sang gói build khác.

- CP450: ở bot309, lỗi đọc luồng 8 sau khi về phòng, chủ luồng 4
  vẫn về sảnh và nhận +30 EXP/+30 Vàng. retry319 cùng hash đạt.
  Chưa có mã đóng gốc của lượt đó. Test QUIC hai đầu cho thấy nếu
  tác vụ quản lý đóng lại trước khi luồng đọc hoàn tất, Quinn ghi đè
  mã đóng 0 thành LocallyClosed. Giữ nguyên lý do khi đã đóng:
  test giữ đúng cả 0 và 7. Không bỏ qua lỗi đọc trong trình kiểm.
- retest324 và bot328: đuổi bot 6, từ chối tạo tài khoản cho add/fill,
  thêm lại được bot 8. Mỗi lượt chủ 4 về sảnh sau thua, 200 → 230 EXP
  và +30 Vàng, hai sự kiện đóng thành công. Lần lấy mẫu cuối trước
  khi dừng chưa xác nhận phòng đã bị xóa. Không suy đây là nguyên
  nhân duy nhất của #1133 hay lỗi 10.
- cart325: mua, gắn/tháo, hủy rồi xóa, đăng nhập lại, tặng quà.
  room327: đổi chủ, hai ván, bấm Ready lần hai. desk326: lần đầu thiếu
  Fluxbox, resume 7/7. Guest và RC3-3 dùng chung chuỗi Shop → phòng →
  thoát → Account. Thoát từ form, nhớ đủ ID, tray, đăng nhập lại và
  cảnh báo khi dừng S1 đều đạt. Không chấm Back hoặc Windows.
- Ngoài điểm: badge332 gắn/tháo/gắn 217, slot333 và name334 trước/
  đeo/tháo 220, 231. DB chỉ đổi đúng món; máy thứ hai không thấy
  Nền 1600140 hoặc Bảng tên 1600053 đổi trên ô chủ phòng. Chưa xác
  định bề mặt của 1600033; chưa gán ID đồ họa từ số thứ tự trong kho.

- drain337 (#1189) chờ thêm sau khi hiện sảnh. Phiên bot đóng sạch,
  mẫu sau đó có 1 người, 0 phòng, 0 ván. auth338: khách gọi add và fill,
  không thêm tài khoản hay người trong phòng. 014-B và 018-B có thông
  báo chỉ dành cho khách, dấu chấm rơi xuống dòng riêng. Gói #1188
  `452e977dba0d`, auth343: cùng hai lệnh, mỗi thông báo gọn một dòng.
  Đọc ảnh thủ công, không tính PASS tự động. Dòng gợi ý F10 của chủ
  phòng (017-A) còn ngắt giữa từ.
- Chẩn đoán id340 (`ae3896f9ba75`): ghi thử 1 tại tail98[17] cho riêng
  1600053 không làm vùng tên đổi trên hai máy. Không nhập vào bản chính.
- Ngoài điểm, gói CP450 với companion đo riêng: focus329 và reverse336
  mỗi lượt 144 cặp ảnh cách 41 ms, đổi máy tạo phòng. Chuyển đủ 2.745
  gói mỗi chiều thử, trung vị 4,18 và 3,30 ms. Lệch hình Golem cùng lúc
  13,07 và 10,26%; lấy ảnh khách sau chủ 82 ms còn 2,19 và 1,61%.
  Độ lệch đảo theo vai; không chấm bằng ảnh lệch thời gian.

Trên S1 `452e977dba0d` (build341, e5467056), runner ebde257c:

- bot345: thay 6 → 8, chủ 4 từ 200 lên 230 EXP, +30 Vàng.
  Sau khi chủ về sảnh còn 1 người, 0 phòng và 0 trận. journey346 qua
  7 ca launcher. shop347 qua mua, gắn/tháo, xóa và tặng. room348 qua
  chọn đội, Ready sớm, thưởng PvP, đổi chủ và Ready lặp.
- pair349: cả hai đường thắng Golem, mỗi người +100 EXP và +100 Vàng
  mỗi trận. Thanh máu và đồng hồ đạt. Sáu cặp ảnh mỗi đường: lệch
  trung vị 14,10% và 10,45%, đỉnh 27,01% và 25,93%, đều trượt.
  space350: tranh cùng ô và solo đặt hụt đạt, giữ Space chỉ đặt một
  lần trên cả hai map, nhả rồi đặt lại được.
- Ngoài điểm: ảnh room348/ROOM-TEAM-EARLY/016-B và pair349/GOLEM-WIN/014-A
  báo kết đôi sai, kể cả với chính mình. Bảng couples của hai fixture
  đều trống. Đối chiếu lại khi đổi bên tạo phòng.

## CP452 · ghế đối tác trong phòng chờ

KR 00967, SHA-256 `660447c293ce92270cb9b5815331bca976e8f156366e1fe50b217b6c12e60ce3`.
Tài liệu VN cũ (boom-re, docs/lobby.md, CoupleEntrance) chỉ ghi giả thuyết
về 103, không dùng làm layout KR. Trên KR, gói 106 đọc byte đầu tiên
sau blob hồ sơ vào +0x2C (AE3536). 704530 trả về trường đó; D5F810
đi vào nhánh CoupleEntrance nếu giá trị dưới 16 và ghế tương ứng có
người. Ghế 0 có nghĩa, không phải giá trị rỗng. Khi chưa ghép ghế, S1
dùng 255 cho tài khoản thật. Giữ nguyên đường phát lại mẫu thu sẵn.
Chưa kiểm người chơi đã kết đôi thật cùng vào phòng.

LANBoom Linux `88c367569cf3`. Trên S1 `452e977dba0d`, ảnh ở
qa1129-snow353 sau Ready cho thấy cùng một người bị ghép với chính
mình. Hai thời điểm trên Pen, Seal, Turtle và SnowBear: cùng tên và
hình thu nhỏ ở hai máy. Không dùng ảnh trước khi tải xong làm chuẩn.
Bốn dòng VI kiểm bằng ảnh: SuperChiefCanStartDetail (Pen), csysfxmg
24 (Pen-Hit), 29 (Turtle), 30 (SnowBear). EN chỉ kiểm byte và font.

S1 thử `8f13aa761a9b`: duo358 đổi chủ, không còn CoupleEntrance sai,
roster360 cũng vậy. bot359 trượt vì thông báo đầu cao hơn mẫu 13 px,
replay ảnh 013 nhận đúng. retry362 qua cả hai lần từ chối và thay bot.
Không cộng hai lượt thành hai ca. Bản này còn đổi một byte khi chiếu
mẫu tài khoản CP283. S1 `6fc0e95094ea` chỉ thay ghế trên đường tạo
người chơi thật trong phòng. Kiểm native_account_profiles qua cả 7 ca.
Ảnh shared367/ROOM-TEAM-EARLY/016-B: cùng vai với CP451, chỉ còn báo
người chơi vừa vào.

SnowBear, ngoài điểm: snow353 đồng đội mắc kẹt sau lần đặt đầu.
snow361 tách hai phía, chưa trúng. snow363 trúng 10 và 4 ở hai cột
khác nhau; snow364 trúng 8, 9, 10 sau khi có 127/19. Không cộng đòn
của các đối tượng khác nhau hoặc giữa các ván. Chưa chấm thắng.

Gói build366: shared367 qua 10 ca cùng phiên, gồm 4 lần loại Pen ở
mỗi luồng trong PEN-HIT. 170-A ở PEN-ROSTER còn ngắt chữ “nhân” trong
lời nhắc GM (csysfxmg 27). bot368 thay 6 → 8, thưởng +30 EXP, +30 Vàng,
sảnh còn 1 người và 0 phòng. T1 t1370 qua sau resume khi hết giờ build.

snow369, cùng gói, 14 lần đặt được gửi cho cả hai máy. Không có
127/17 hoặc 127/19 trong lần này. Mỗi ID 7, 8, 9 và 11 có hai báo
129 tại cột 7, hàng 10 rồi 9. Không có 205; chưa đủ ba đòn trên một ID.

Ở nhịp nhanh snow373, 18 lần đặt tới cả hai máy, ID 9 báo trúng
ở bốn lượt riêng, không có 205, không có 127/17 hoặc 127/19.
Khác mức 3 HP trong dữ liệu KR. Lượt chẩn đoán không cộng điểm.
