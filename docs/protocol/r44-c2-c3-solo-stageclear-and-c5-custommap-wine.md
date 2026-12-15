# Pha C (`C2`, `C3`, `C5`): Wine `r44` — Solo, StageClear và CustomMap

Hồ sơ này đối chiếu mã đã hợp nhất tại `2fd8077d` với ba lượt chạy `CA.exe` KR `00967` trên Wine. [JSON r44](../evidence/content/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.json) lưu số đo và hash tệp nguồn.

## Contract và kiểm tự động

| PR | Thay đổi đã hợp nhất |
|---|---|
| `#1046` (`p473`, `e8b32b3a`) | Bật cấu hình `full-game` cho `self_host` và thêm thông báo server theo ngôn ngữ. |
| `#1047` (`p472`, `c894c6ff`) | Thêm nghiệp vụ túi đồ F4, sự kiện F6 và codec, kho lưu, bộ xử lý CustomMap F7. |
| `#1048` (`p470`, `0733e399`) | Thêm tiện ích phòng C2, tạo phòng theo chế độ đã chọn, Solo 1P và chuyển màn StageClear. |
| `#1049` (`p475`, `cabb7ce4`) | Bật C2/C3 và luật phòng Solo trong cấu hình gói `full-game`. |
| `#1050` (`p474`, `2ef2ca91`) | Nối các handler C1–C5 vào đường TLS trong game. |
| `#1051` (`p476a`, `e0ec32fb`) | Nối F7 `268` trong phòng chờ, sửa Plaza và phát `Play196` khi chuyển màn. |
| `#1052` (`p476b`, `40bd6902`) | Cho phép roster Solo một người khi xử lý bom, kim và báo cáo mạng sống. |
| `#1053` (`p476c`, `2fd8077d`) | Sửa roster, map/token `Play196`, trạng thái bom và đồng hồ ở màn hai. |

Bộ kiểm của `p472` (`c1_c5_deep_f4_f6_tests` trong brief, tệp `c1_c5_deep_f4_f6_f7_tests.rs` trong repo) kiểm tra CustomMap từ chối công bố khi thiếu bộ xác thực native. `c1_c5_ingame_tls_fullgame_tests` kiểm tra thư mời Guild, Plaza, vòng khứ hồi CustomMap và bắt đầu trận PvE một người qua TLS. `c2_c3_room_solo_stageclear_tests` kiểm tra mật khẩu, tùy chọn phòng, điều kiện Solo, hàng kết quả một người và các gói StageClear. Đây là bằng chứng cho hành vi của mã Rust.

## C3 — Solo một người

Lượt `r44a-c3-solo-1p-v6` chạy `MonWarsBBR` trong 70 giây với một client. Batch ghi `235` TCP frames, `268` normalized events, `status=ok`, `namespace_exit=0`, `scratch_removed=true`, `deleted_bytes=4627360906`. Capture ghi năm lần đặt bom và năm báo cáo đánh boss của người chơi duy nhất, sau đó là chuỗi kết quả `205 → 175 → 180 → 110`.

Đây là bằng chứng `kr_runtime/confirmed` cho điều kiện bắt đầu Solo 1P và vòng đời trận trên map boss đã đo. Không suy ra toàn bộ AI Bot, Tutorial hoặc mọi map PvE chưa chạy trong lượt này.

## C3 — StageClear hai màn

Lượt `r44b-c3-stageclear-v4` chạy hai client qua `MonWarsBBR -> MonGolem01` trong 105 giây. Batch ghi `336` TCP frames, `394` normalized events, `status=ok`, `namespace_exit=0`, `scratch_removed=true`, `deleted_bytes=4627362180`. Chuỗi quan sát là `205 -> 600/196 -> 147 -> 582/197 -> 196(12601,501)/198 -> 204/132 -> 127/19 -> 170/19 -> 175 -> 180 -> 110`.

Chuỗi này xác nhận chuyển màn và trở về phòng chờ sau khi cả đội hết mạng; dữ liệu trận ghi `complete/all_dead`. Đây là `kr_runtime/confirmed` cho hai màn đã nêu; không mở rộng kết luận sang toàn bộ StageClear catalog.

## C5 — F7 CustomMap và chat

Lượt `r44c-c5-live-f7-v2` chạy hai client trên `Tomb12` trong 35 giây. Batch ghi `159` TCP frames, `168` normalized events, `status=ok`, `namespace_exit=0`, `scratch_removed=true`, `deleted_bytes=4627355803`. F7 quan sát `4x C->S 268 -> 4x S->C 666`, với các tên `새로운맵`, `페스타`, `베스트`, `좋아요`, `내컴퓨터`, `검색`; tiếp theo là `C->S 18 -> 2x S->C 28`, rồi cả hai vào chơi `Tomb12`.

Đây là `kr_runtime/confirmed` cho các truy vấn danh sách CustomMap từ phòng chờ, chat và vào chơi `Tomb12`. Lượt này không chứng minh công bố map, chơi trên map tự tạo hoặc kết trận: dữ liệu trận ghi `cancelled/no_players`. Tên hiển thị là dữ liệu client KR; chính sách tương thích giữ các dịch vụ riêng của Nexon ngoài phạm vi.

## Provenance và giới hạn

Đối chiếu `batch-summary.json` và `cleanup.json` cho mỗi mã lượt; dùng `tcp-decoded.jsonl` và `service.log` để kiểm chuỗi gói và kết thúc phiên. Batch r44 không có trường `unexpected_disconnects`: không thấy ngắt bất ngờ trước khi về phòng ở r44a/r44b; r44c có lỗi transport khi các phiên kết thúc, chưa đủ dữ liệu để phân loại số ngắt bất ngờ. Các lượt đo không xác lập luật của server KR gốc.

## CP420 · Giới hạn bản S1 P535

Hai máy Wine VI trên gói thật chuyển được MonWarsBBR → MonGolem01.
Không suy HP từ cấu hình fallback: khi `stage_clear` hoạt động,
`room_io` ưu tiên `stage_maps` mặc định theo catalog. Đồng hồ ở 00:00
vẫn chấp nhận đòn dẫn tới đổi màn. Ở màn Golem còn quái nhìn thấy khi
hiện PERFECT cả đội; chưa nhận diện từng object nào quyết định thắng.
Xem [CP420](../evidence/checkpoints/records/CP420.json) và
[#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129).

## C3 — điều kiện kết thúc trên S1 ([CP421](../evidence/checkpoints/records/CP421.json))

**KR 00967, Wine VI.** MonWarsBBR và MonGolem01 đã có object trên map. Trao
quyền cho chủ phòng bằng 204, không thêm bản sao 203. Cả khi bắt đầu và
sau StageClear, chỉ nhận dạng trúng đã quan sát: chủ phòng gửi 129 với
`state_a=1, state_b=0`. Đây là báo cáo va chạm, không phải xác minh tia
nổ độc lập. Không chuyển tiếp 129 như gói cùng số chiều ngược lại.

**Lựa chọn server.** Mỗi báo cáo hợp lệ trên object 0 của MonWarsBBR trừ
một trong 10 HP. Trên MonGolem01, ghi nhận từng ID một lần và gửi 205 cho
hai bên khi hạ. Theo thứ tự FxMap, ID 4–21 quyết định thắng, 0–3 không bắt
buộc. Làm mới khi đổi màn hoặc trận. Đặt boom không tính trúng. Dùng hạn
121 giây từ khi arm (196 sau một giây, UI đếm 120); hết hạn khi chưa thắng
thì xử thua. Đòn quyết định trước hạn vẫn được chờ trả kết quả.

**Giới hạn ở CP421.** Chưa xác nhận hết ID và thắng thật khi dọn sạch. Thanh máu
boss chưa giảm theo server, pha giận chưa xác nhận, FxMap ghi 300 giây.
Vị trí Golem khác nhau ở hai máy. Giữ phím đặt boom có thể làm kẹt boom
đến hết trận. Chưa suy ra luật máy chủ KR hoặc các map khác.

## C3 — cập nhật HP của MonWarsBBR

**KR 00967 tĩnh.** Image và definition như [BasicMon](f3-basicmon-115e090-coords-and-mode-re.md).
Nhánh 176 tại `E5D807` gọi `E77D20`, đọc component `u16`, so với trường
+16 rồi gọi hàm ảo +196. `F1AD20 → FC74D0 → EEC850` đặt giá trị 14 của
StageClear vào trường đó. `EEBEB0` chuyển tới add-on +28. Với
`CComponentAddOnMonster` (`177CB00`), `FDA340` đọc `u16` ID rồi tra qua
`E94D50` và chuyển packet cho script object +40. `F2B760` đọc loại `u8`;
loại 2 đọc hai `u32` và một `u8`. Giá trị đầu cập nhật HP hiện tại
(object +1080), hai giá trị sau đi vào nhánh hiển thị khi HP giảm.
`F2DB60` lấy tỷ lệ với HP tối đa (+1092), so ngưỡng +1132 để chọn màu.

**Lựa chọn server.** Chỉ phát 176 cho hai phía khi model MonWarsBBR thật sự
giảm HP và chưa chết. Dùng component 14, object 0, loại 2, HP còn lại,
sát thương 1 và cờ 0. Không nhân đôi báo cáo 129 và không dùng gói này cho
các map có quái một HP. Giữ 205 cho đòn kết thúc.

**Đối chứng CP431.** Trên Wine VI, gửi riêng 176 vẫn thấy đầy máu sau
chín lần trúng. Với 198 trực tiếp, đường chọn biến thể cũ vẫn cho 14/1/0
trên cả hai máy trong lượt chẩn đoán. Nay riêng MonWarsBBR dùng bộ chọn
component từ map ở 121 và 198 sau một giây, không khôi phục bằng 197
khi chưa có màn lưu. Hai máy đều thấy thanh chuyển từ xanh sang cam ở
5/10, sau đó 205 ở đòn 10 và chuyển 600 sang MonGolem01. Màu không chứng
minh AI đã đổi pha.

**Thời gian.** FxMap ghi 300000 ms, nhưng cả khi truyền giá trị đó qua
198 hai máy chỉ hiện 117 giây ở ảnh đầu. 00967: E74410 lưu hai trường
của 198; F1AEA0 đặt mặc định 120000 rồi gọi E13180. Nhánh 300000 cần
E02A60 trả 152 **và** 73C6C0 trả 1. Chưa thấy nhánh này trong cấu hình
đo. Dùng 120000 ở 198 cho cả hai map và hạn server tính từ arm như CP421.
Đây là lựa chọn tương thích với HUD đã đo, không phải kết luận về mọi
biến thể KR hoặc thời lượng trên dịch vụ KR.

**Thua PvE khác hòa PvP.** Trong `qa1129-end54`, hai người còn sống đến
hết giờ, thấy LOSE và hai dòng THUA, nhưng DB lưu all_dead và sổ ghi
+50 EXP/+50 vàng mỗi người theo mức hòa. 175 vẫn dùng rank 2 cho cả hai.
Trên LANBoom, với mục tiêu quái đang theo dõi, journal phân biệt timeout
và all_dead, ghi loss cho cả đội. Chỉ chấp nhận thua đồng loạt nếu danh sách
ban đầu cùng đội. Giữ khả năng đọc và phát lại kết quả hòa cũ. Thưởng theo
chính sách S1: thua +30/+30 khi còn trong trận, giữ luật bỏ cuộc riêng.
Không áp dụng thay đổi này cho hòa PvP hoặc suy ra số thưởng KR gốc.

## C3 — thắng hợp sức trên S1 ([CP437](../evidence/checkpoints/records/CP437.json))

Trên gói CP435, KR 00967 Wine VI, hai người vào thẳng MonGolem01 rồi
tạo phòng mới, hạ MonWarsBBR và cùng dọn MonGolem01. Cả hai đường
đều ghi nhận đủ các ID 4–21. Sau chuyển màn, 129 vẫn có trường stage
bằng 0; phân biệt màn bằng thứ tự loại boss, chuyển và khởi động màn mới.
Mỗi máy thấy cả hai dòng PERFECT và thưởng cá nhân 25% EXP, 100 Vàng.
Mỗi trận lưu complete/elimination, cả hai win/present và mỗi người
nhận đúng một lần +100 EXP, +100 Vàng. EXP tăng 200 → 300 → 400;
DB cả hai lên cấp 2 sau trận sau. Đồ, trang bị và Xu giữ nguyên.

Đây là kiểm điều kiện thắng của LANBoom. Không kết luận AI đã đổi pha,
vị trí quái trùng nhau, hạng SS, hay mức thưởng của dịch vụ KR.

## C3 — quái có sẵn khi bắt đầu ([CP438](../evidence/checkpoints/records/CP438.json))

Trên bản CP435 mỗi máy chỉ nhận một 204 kèm 203 ở MonPen01, MonSeal01,
MonTurtle01 và MonSnowBear07. Ảnh đã có đội hình trên map. Ở Pen và
Seal, phần lớn quái đứng tại chỗ dù vẫn đổi hoạt ảnh.

Theo [FxMap KR 00967](../qa/golden/monsters.json), Pen và Seal có một
đợt, mỗi quái một HP và đều bắt buộc. Nay S1 giao các đối tượng theo thứ tự
map cho chủ phòng bằng 204, không thêm 203. Dùng cùng dạng 129 và cách loại
205 như Golem; mỗi ID chỉ tính một lần. Hai máy thấy chim hai biên và nhóm
ở giữa di chuyển trên Pen, cả hai quái lớn và sáu quái nhỏ di chuyển trên Seal.
Chưa xác nhận tất cả ID trúng đòn, AI, đồng bộ vị trí hay thắng thật hai map.

Không áp dụng quy tắc một đợt cho Turtle và SnowBear. Cả hai vẫn thiếu
điều khiển quái. Số `fromStart` không cho biết client có dành sẵn ID
cho các đối tượng xuất hiện trễ hay không.

## C3 — ID khi có đối tượng trễ ([CP439](../evidence/checkpoints/records/CP439.json))

Trên MonTurtle01, giữ chỗ cho hàng 4–7 chưa xuất hiện trong FxMap
cho đúng số 204 nhưng bốn sao tím ở đầu nhóm không rời ô. Đánh số liền
nhóm có mặt ngay khi vào trận cho thấy cả bốn ô trống ở cả hai máy.
Lựa chọn S1: giao 0–27, bốn sao cầu không bắt buộc và 24 sao tím là
mục tiêu. Trên MonSnowBear07 giao 0–20 cho nhóm ban đầu, không tính
quái ba máu như quái một máu. Chưa xác nhận sinh theo đợt, sát thương
SnowBear, ID phát sinh sau khi vào trận hoặc điều kiện thắng trên KR.

Trên Pen, lượt dò gói CP438 có báo trúng ID 4 và mỗi phía một 205 sau
khi người đặt đã bị loại. Không dùng lượt đó làm bằng chứng sống sót.

## C3 — kiểm lại trên gói CP439 ([CP440](../evidence/checkpoints/records/CP440.json))

Hai máy Wine VI ở cùng phiên sạch `qa1129-fast121` thắng MonGolem01
trực tiếp rồi thắng lại qua MonWarsBBR. Mỗi trận mỗi người nhận đúng
một lần +100 EXP và +100 Vàng, 200 → 300 → 400 EXP; thấy cả hai bảng
PERFECT, ảnh muộn nhất dưới 153 ms so với lịch chụp. Khác với hai lượt
trước có người bị loại khi qua boss, chưa suy ra nguyên nhân từ thứ tự ca.

`qa1129-duo126` tranh ô, cả hai thua và nhận +30/+30 mỗi người, rồi
chơi MonPen01. Cùng với bốn lượt dò `pen122`–`pen125`, lần lượt ghi
4, 2, 5, 4, 2 yêu cầu đặt, mỗi máy nhận đủ từng lượt, không có báo trúng.
Hai lượt có người bị loại. Không đồng nhất số lần nhấn Space với số 118.
Chưa xác nhận hạ được chim khi còn sống.

## C3 — hết giờ SnowBear ([CP442](../evidence/checkpoints/records/CP442.json))

S1 `2a9d4f84c715`, MonSnowBear07, Wine VI: hai máy còn sống, HUD
114 → 7 → 0, không có 175 sau hạn đo (`qa1129-snow128`). Khi giao 21
đối tượng, server chưa lưu mục tiêu trận nên không xét hạn cho map này.
Gói `c5f6d0ddaae4` theo dõi hạn như các map quái khác, không loại
quái ba máu sau một đòn. HUD thực tế khoảng hai phút, không suy ra
đã đạt biến thể 180000 ms theo FxMap.

`qa1129-clock130` và `qa1129-snow134`: cả hai phía nhận 175 → 180,
DB complete/timeout, cả hai loss/present, mỗi người đúng một lần
+30 EXP và +30 Vàng. Lần đầu chấm sai vì đòi banner LOSE!! như
MonWarsBBR. SnowBear dùng hai dòng THUA!! như bố cục bảng Golem,
không có cột RANK của boss. Đối chiếu nét chữ với mẫu trận tranh ô,
kiểm lại bằng lần chơi mới; đối chứng 20 ảnh thắng không nhận nhầm.

Đặt khi đứng cạnh nhau hoặc tách nhau: `snow134`, `snow135`, `snow139`
không có báo chết 127/19, nên chờ bảng 175 ở ba lượt dò này là sai điều
kiện. Ảnh 025/026 của `snow135` cùng mốc 01:26: A thấy mình đứng bình
thường, B thấy A trong bóng HELP! Chưa biết nguyên nhân hay tần suất.
`repeat140` đặt bốn cặp, 8 yêu cầu, đủ 8 cập nhật mỗi máy, 8 báo 127/17,
8 lượt chuyển 170/21, vẫn không có 127/19. Về sảnh không thay số dư.
Không suy ra tự cứu, miễn nhiễm hay thua đúng khi cả đội bị loại.


### CP443 — Hợp sức: tự mắc bẫy, đồng bộ HELP! và kết thúc trận

Wine 10, VI 00967, hai client, fixture qa1129-win106. Các tên lô dưới
đây có tiền tố `qa1129-`. Đối chiếu đúng đường vào thẳng từng map:
hai nhân vật đứng ở hai ô cách xa, không ai cứu, tự đặt boom. Không
sửa quy tắc sống/chết, sát thương hay thanh toán.

* Đối chứng SnowBear trên S1 `c5f6d0ddaae4`: xem CP442. Ảnh 025/026
  snow135 chỉ máy B thấy A mắc kẹt. Cùng bản, pair141 đạt 5/5 gồm
  khởi tạo Pen, Seal, Turtle, thắng trực tiếp Golem và thắng sau boss.
* stage143 đổi cả selector 121 và khởi động đồng hồ 198: đủ 21 lệnh
  204 mỗi máy, hai HELP! ở 053/054, hai bảng thua 059/060, all_dead.
  Runner hụt bảng do thử đặt tiếp, giữ nguyên FAIL. probe146 chỉ đổi
  121, giữ khôi phục 197 → 196: 8 lần đặt, 0 báo chết. probe148 chỉ
  dùng 198, giữ 121: hai HELP! ở 025/026, hai THUA!! mỗi bảng ở
  029/030, mỗi người +30 EXP và +30 Vàng. traps.json ghi sớm 1,
  events.json đủ 2 báo chết. Runner mới chờ 175 trước khi chốt.
* Trên S1 cũ, fam152 kiểm Pen, Seal, Turtle và Golem: mỗi map 4
  yêu cầu 118, 4 lần 159 từng máy, 5 báo 127/17 và không có 127/19.
  Báo cáo gốc BLOCKED. Replay từ 118 đầu bằng check_separate_traps
  nhận ra lỗi lặp ở cả bốn và ở probe146. Không thay báo cáo gốc.
* Bản thử `f7a76bd26fbf` dùng 198 cho các mục tiêu quái đã khởi tạo.
  family154 qua cả bốn: mỗi map 2 lần đặt, 2 báo bẫy, 2 báo chết,
  cả hai máy thấy hai HELP!, nhận 175 → 180, mỗi người một khoản
  +30/+30. win157 đạt cả hai đường thắng Golem; Pen chưa hạ được
  quái trước khi chết. Không suy ra đồng bộ vị trí, AI hay điều kiện
  thắng các map khác. Chuyển màn sau boss vẫn dùng luồng riêng.
* Bản tối ưu SnowBear `43ec79e9b3cb` (6aff3b2d): verify155 qua
  SNOW-ROSTER, SNOW-TIMEOUT (114/114 → 7/6, bảng sau 113,24 giây)
  và SNOW-DEFEAT (2 lần đặt, 2 báo chết và hai bóng trên mỗi máy).
* Bản tối ưu `68dfddb4f357` (e6a87717, cùng cây 1954d1e5), LANBoom
  `c973d3cb0938`: full164 9/9 cùng hai máy trong 7 phút. Khởi tạo
  hai client và về sảnh mất 27,8 giây, tái sử dụng 0,2–0,4 giây mỗi
  ca sau. Pen/Seal/Turtle/SnowBear: 10/8/28/21 lệnh 204 mỗi bên,
  không thêm 203. Turtle còn xác nhận bốn ô sao tím đã trống.
  Tiếp theo SnowBear, Pen, Seal, Turtle, Golem: mỗi máy thấy hai
  HELP!, hai THUA!!, nhận 175 → 180 và về sảnh. DB trận 7–11
  complete/all_dead, 10 bút toán, mỗi người 200 → 350 EXP và +150 Vàng.
  Chỉ xác nhận bị loại ở các vị trí đã thử, không suy ra toàn bộ map.

### CP444 — Hồi quy hai đường thắng và phối hợp ở Pen

* Cùng gói, finish165: thắng Golem trực tiếp và sau boss, cả hai lần
  ghi elimination và đúng +100/+100 mỗi người. Hai thanh máu đổi
  cam ở đòn 5, boss bị hạ ở đòn 10, hai đồng hồ đặt lại. Solo đặt
  hụt không hạ quái. Đồng bộ Golem trực tiếp FAIL (trung vị 12,86%,
  đỉnh 28,35%), sau boss BLOCKED (6,87%, đỉnh 20,11%). Không ghi
  nhận relay từ chối hay hết hạn trong hai cửa sổ đo.
* Pen: finish165 đặt 10 lần không trúng. pen166 sau khi chỉnh theo
  vị trí lùi sau khi phá băng, người trên và dưới thay phiên đặt
  giữa lối. Sáu lần 118, sáu 159 mỗi phía, trúng ID 1,3 ở (6,6)
  và 2,0 ở (5,6); bốn 205 mỗi bên, không báo chết, không thưởng.
  Cũng đạt tranh ô trên boss. Không kết luận số quái hiện trên ảnh.

### CP450 — Độ trễ chuyển gói và vị trí Golem

* S1 #1184 đánh thức relay khi nhận dữ liệu hợp lệ, cách lần bơm ít nhất
  8 ms trên nhánh mới, giữ nhịp chơi 100 ms. Wine VI pair304 thắng cả hai
  đường, mỗi người +100 EXP/+100 Vàng. Khi đo riêng: trực tiếp chuyển
  5.337/5.337, sai khác trung vị/đỉnh 8,17/28,30% (FAIL); sau boss
  2.238/2.238, 9,25/17,74% (BLOCKED). Không đổi ngưỡng.
* Ngoài điểm: với companion đo riêng, before302 → after303, control307 →
  repeat308: trung vị từ gửi A đến nhận B 44,09 → 3,90 và 27,35 → 4,27 ms.
  Ở before302 thiếu 25 gói, ba lượt sau đủ. Tải máy khác nhau.
  fine316 chuyển 4.838/4.838; 128 cặp ảnh cùng lúc lệch trung vị 5,65%;
  so B muộn một ảnh (trung vị 127 ms thực thay vì mục tiêu 41) còn 3,55%.
  Chưa quy phần lệch còn lại cho AI hay giao thức.
* phase315: bốn nhóm 35 cặp trước đòn 1/5/6/8, đổi màu khi còn 5 HP.
  Hai máy nhận 205 → 600 → 198, kịch bản thoát trước khi HUD ổn định.
  forest311: bật/tắt tự lặp X11 vẫn chỉ đặt một lần khi giữ, nhả rồi
  bấm lại được. Không suy ra chuẩn KR cho phím hoặc pha giận từ ảnh.

### CP453 — MonSnowBear07: ba đòn trên cùng mục tiêu

* Wine VI, S1 cũ: snow373, ID 9 trúng bốn lần, không có 205.
  S1 `23f31bddb09a` (#1196), cùng LANBoom `88c367569cf3`: snow377,
  ID 10 trúng lần đặt 3/7/11, mỗi phía một 205. Hai ảnh 081/082 so
  với 109/110 cho thấy 5 → 4 ở cột giữa. Không cộng lượt dò vào bảng.
* LANBoom `e39517a4dd1c`, verify379, SNOW-HIT (#1197): ID 9 ở 3/7/11,
  ID 8 ở 4/8/12. Mỗi máy 12 lần đặt, 2 lần xóa, không mắc bẫy, không
  thắng sớm. Đọc tay các cặp 077/078, 098/099, 103/104: 5 → 4 → 3.
  Không đếm ảnh quái chồng lên nhau. Log 205 ghi luồng, không ghi ID;
  phải đợi cả hai lần ghi. Hai máy về sảnh, DB không đổi.
* Test Rust xen kẽ 15 mục tiêu, 6 đối tượng điều khiển, đòn thứ tư,
  khởi tạo lại. Không suy ra cách sinh 6 quái sau hoặc thắng cả màn.
  next378: Pen 2 mục tiêu, khởi tạo Pen/Seal/Turtle/SnowBear, Forest07
  PvP, Ready, chọn đội và đổi chủ đạt. Tên map bị cắt ở khung phòng
  (SNOW-ROSTER 254-A), đủ mã trong danh sách.
* verify379: Golem trực tiếp 18 lần loại mỗi phía rồi 175 → 180,
  hai PERFECT, mỗi người +100 EXP/+100 Vàng. SnowBear cả hai bị loại,
  hai kết quả thua chứ không hòa, mỗi người +30/+30 đúng một lần.
* MonWarsBBR: hai thanh HP giảm đến đòn 9, đổi cam ở đòn 5, hạ boss
  ở đòn 10, đồng hồ đặt lại. Sau chuyển màn, hai phía có 22 lần giao
  mỗi bên, 2.561/2.561 gói chuyển tới QUIC, 0 từ chối và 0 hết hạn.
  Sáu cặp ảnh: sai khác trung vị 18,85%, đỉnh 22,31% (FAIL).
  Đọc lại focus329/reverse336: 61 đợt × 45 gói mỗi lượt, trung vị
  khoảng cách đầu đợt gửi 210,7/213,6 ms. Độ lệch ảnh không tăng đều
  theo thời gian từ lần nhận gần nhất, chưa xác định nguyên nhân.

### CP454 — Tên map Hợp sức trên gói dựng sẵn

Wine 10 VI, KR 00967, S1 `8588ba0f0f58`, LANBoom `e39517a4dd1c`.

* Khi thiếu bảng tên cục bộ, S1 dùng nhãn gọn thay vì hiện khóa map.
  Không đổi khóa, chỉ số hay tên có sẵn từ bảng. map389: PEN-ROSTER
  011-A hiện danh sách; bốn ảnh trước Start hiện Cánh cụt 1, Hải cẩu 01,
  Đấu Rùa, Tuyết 03. post390: GOLEM-SYNC 142-A hiện Golem 01,
  BOSS-GOLEM 174-A hiện Đấu Quái. Cả sáu vào đúng màn. Đây là tên
  theo ngôn ngữ gói S1, chưa đo phòng nhiều ngôn ngữ.
* picker391: MAP-FIRST mở một lần, ảnh 011-A và 016-A cùng sự kiện
  xác nhận Pen rồi Seal. MAP-EARLY lỡ cửa sổ trước khi ghi xong.
  GOLEM-WIN: 009-A hiện trọn một dòng «GM không hỏi mật khẩu, ID Nexon
  hay thông tin cá nhân.»; hai người thắng, mỗi người +100 EXP/+100 Vàng.
  BOSS-WIN dừng ở 5/18 sau khi một người bị loại.
* post390: vào trực tiếp, 3.221/3.221 gói tới QUIC, sáu cặp ảnh lệch
  trung vị 10,10%, đỉnh 16,71% (BLOCKED). Qua boss, 2.056/2.056,
  trung vị 15,115%, đỉnh 16,22% (FAIL). Không ghi nhận gói bị từ chối
  hoặc hết hạn trong hai cửa sổ. Thanh máu, đồng hồ và thua SnowBear đạt.
* Cùng gói, launch392: 7 ca đạt, Guest và chuyển tài khoản chung một
  chuỗi. bot394 thay bot, chủ +30/+30, về sảnh 1 người 0 phòng 0 ván.
  buy393 đạt bốn ca giao dịch. 078-A-gift_form: «Người nhận» chạm ô
  nhập; tính FAIL riêng cho hình hộp thoại. Số dư 477.300 → 467.400 Xu,
  một quà 1602076 và một bản ghi; B thấy quà sau khi đăng nhập.

### CP455 — Quà VI, hai cấp EXP và đổi vai

* Cùng S1 `8588ba0f0f58`. LANBoom cũ `e39517a4dd1c`: room395
  5/5 (đội, Ready, đổi chủ, bỏ cuộc), life401 4/4 (mã mời, Back,
  ẩn 20,108 giây với 80 nhịp, cách tối đa 350 ms; dừng riêng launcher
  11,5 giây cho lỗi 10 do mất nhịp, vào lại được). Không gán nguyên nhân
  này cho hai lần rớt cũ. return400 đạt PVP-REWARDS, MAP-SWITCH và
  GOLEM-LANE. Bỏ kết quả BOSS-WIN cũ vì dùng mẫu EXP cấp 1 cho cả hai.
* LANBoom `700793f0bc10`: gift404 4/4, ảnh 078-A-gift_form: «Tặng cho»
  không chạm ô nhập; cùng phép đo phát hiện 37 ảnh cũ tràn bên nhận,
  hai ảnh RC3 tràn cả hai ô. Kiểm giao dịch tặng riêng với ảnh.
* roles407: Zombie04, Gumiho01 mỗi map tự loại đổi vai hai lượt,
  một lượt hết giờ (91 giây), một lượt lây (27 và 17 giây). Hai người
  cùng từ 200 lên 720 EXP, 16 dòng thưởng. Ở Hồ ly, sau tự loại và sau
  lây thấy hai dòng hạng 1 và các cột điểm 00; chưa kết luận chuẩn KR.
* xp409: hai ván PvP rồi thắng Golem trực tiếp. 077/078, cấp 1 +25%,
  cấp 2 +16,6%, cùng +100 EXP/+100 vàng. Hai luồng đều 18 × 205 rồi
  175, 180. Khi phát lại return400, đảo hai cấp làm mất cả hai kết quả
  khớp; thiếu mẫu cấp 3 là BLOCKED. Không sửa ngưỡng hay mức thưởng.
  Sau boss, hai máy đổi màn nhưng không chấm thắng:
  một người bị loại khi mới hạ 11/18. SnowBear trên phiên mới
  ghi all_dead, hai kết quả thua +30 EXP/+30 vàng. Không cộng kết quả
  cấp 1 của hai ghế này vào bằng chứng cấp 2.
* Lượt dò Seal trên gói cũ: seal396 vướng cọc; seal406 phá hai
  thùng xanh nhưng người chơi bị loại khi vượt qua lối mở. Chưa hạ quái.
  Trên ảnh focus329 và reverse336, sáu vùng Golem lệch ít hơn khi
  đối chiếu ảnh khách muộn hơn 41–123 ms tùy cột. Không dịch thời gian
  để chấm PASS hoặc suy nguyên nhân từ độ lệch.
* dialog408: 4/4. Ảnh 012 kiểm lại hai khe chữ, 045 kiểm bảy hình
  Nón cùng hai hình boom ở tab khác. Hủy bán rồi bán 1600033, ảnh
  066/067 trùng tên, kho 5 → 4, vàng 1.840.200 → 1.860.200, không
  đổi khi đăng nhập lại. Không ngoại suy sang toàn danh mục.

## CP456

Wine 10 VI 00967, gói S1 8588ba0f0f58 và LANBoom 700793f0bc10.
Lô cho `tools.qa.status` (cùng mã ca chỉ tính một lần):

```text
qa1123-gift404 qa1127-roles407 qa1129-xp409 qa1123-dialog408 qa1129-launch411 qa1129-sync412 qa1123-swap418 qa1123-pet418 qa1129-boss420 qa1123-hover422 qa1123-exact428 qa1123-short433 qa1123-full433 qa1123-ok433 --fail GE-BUG-009
```

* qa1129-ai415: nhấn Hợp Sức Mùa 2, gợi ý đấu AI nhưng vào Golem,
  22 lần 204, thua solo. Đánh FAIL thủ công GE009 từ ảnh 006/008/011/016,
  không đổi trạng thái BLOCKED của công cụ dò. Bản đo 72b4ec0f6925
  (select434) nhận 16 cả hai vị trí Hợp Sức, 14 cả hai vị trí Quái Vật
  và 0 cho Thường. mon435: bấm sớm từ Quái Vật không mở danh sách,
  đợi xong mở được, chọn Pen, cả hai chết +30 mỗi ví. Kịch bản đánh trúng
  báo thay đổi DB, không kết luận trả sai. GOLEM-DEFEAT thiếu cửa sổ.
  Thử riêng c37488be4b43 (ai437): giữ 16, map 288 và bỏ quái thay thế;
  vào sân trống, không phải bản sửa AI.
* qa1129-launch411: ẩn 20,003 giây, 80 cập nhật, khoảng dài nhất 357 ms.
  Resume riêng HEARTBEAT-10 sau hết giờ xdotool. Tạm dừng launcher 11,5 giây
  gây mất nhịp và lỗi 10, vào lại Shop trên cùng S1. Không suy nguyên nhân
  hai lần rớt cũ. hover422: 60 mẫu, ba hộp thoại có phản hồi nút,
  không thấy nháy vùng nền và tiêu đề.
* sync412: Golem trực tiếp 3199/3199, chênh trung vị 5,185%, đỉnh 19,37%.
  Sau boss 2221/2221, trung vị 7,42%, đỉnh 20,18% vượt trần 20%
  (ảnh 342/343 cách nhau 1,79 ms). boss420 đạt 18/18, mỗi người +100/+100;
  giữ BLOCKED của xp409 (11/18). SnowBear ID 8 trúng ở lần 4/8/12,
  một lần 205 mỗi máy. Dò riêng seal431: ID 5, một người chết;
  turtle432: ID 0/1, hai lần 205 mỗi máy, không chết. Chưa thắng hai map.
* short433 và full433: đúng hai thông báo riêng, không gửi 506, DB không đổi;
  ok433 mua boom 9.900 Xu còn 0, thêm một món, gắn và tháo được.
  swap418/pet418 so với swap425/pet425 trên S1 e672ee20ab5d:
  đổi và chăm hai Pet loại 4/10, chế độ 1, tình cảm 7. Dữ liệu trước,
  sau và kết quả Pet khớp; chỉ hai ca này được tính trên gói sau tách.

## CP457

* Wine 10 VI 00967, LANBoom 700793f0bc10. Trước sửa trên S1 e672ee20ab5d,
  before445/MONSTER-FIRST: lần bấm đầu xong trước setup và dialog không mở.
  #1212 gửi ngay thiết lập cho chủ phòng Quái Vật như đường đã dịch sang 14
  và bỏ Forest07 sai mode. S1 28268e63b0fc, first440: setup xong trước
  lần bấm, một phiên đạt MONSTER-FIRST, MAP-FIRST, MAP-SWITCH. Chọn Pen
  và Seal khớp sự kiện và ảnh nhỏ. Không suy đạt MAP-EARLY.
* Cùng gói, mons451: đi qua tab Quái Vật, hai máy nhận 21 lần 204 ở Snow,
  ba đòn hạ Pen và hai sao ở Turtle. Seal hạ hai nhưng có người chết,
  tab459 cũng chết nên BLOCKED. hits442 trước sửa trên 8588ba0f0f58 qua
  Hợp Sức đạt cả ba; không chuyển điểm. dungeon456 qua boss 18/18,
  mỗi người +100 EXP và +100 vàng, thua ván Golem khác. Chỉ lấy GOLEM-MISS
  của tab459 vì đã thêm bước chọn map. tab459 thắng trực tiếp, qua HP và giờ.
  Golem trực tiếp: lệch trung vị/đỉnh 9,535/18,49%, sau boss 9,765/18,57%;
  server nhận và chuyển 3957/3957 và 3048/3048. Cả hai vượt trung vị 8%.
* gate446: Hợp Sức ra Golem, FAIL AI-ROOM. Dò riêng mode 16, mã map 288:
  ai444 thêm 111, thấy Dummy trong phòng. ai448 gửi lại trong trận vẫn trống.
  ai450 dùng component bản đồ thì giờ đầu ảnh 174 thay 114. ai453 thêm
  ô đối thủ trong 121 thì hiện Computer4, ai455 kết hợp cả hai. ai458,
  ai460: sau 16 giây vẫn cùng vị trí. closer463: đặt sát, ảnh 016 nhốt,
  024 biến mất, nhận 127/17 và 19 nhưng không có 175/180 trước khi rời.
  Các lượt này không tính điểm, chưa xác nhận bot tự chơi, không đưa
  cấu hình chẩn đoán lên bản chính.

## CP458

Wine VI, KR 00967. S1 e89a945772a8 (fff1405c, #1218) và LANBoom
700793f0bc10. Lượt qa1129-*; xem [hướng dẫn](../qa/runner.md).

* Đối chứng riêng bot468: 20 mẫu ô 4 cùng (280,519), bot475 có di chuyển
  sau sửa tính điểm #1217. bot479, bot481 thua hai lần, mỗi lượt +30/+30.
  ai485 rời sớm khi bot vào dẫn đến đóng luồng 82; ai486 client không cho
  bắt đầu 2v1. ai491 cả hai thấy cùng vụ nổ và hai bot thắng. ai492 đóng
  luồng bình thường dù bot không vào được phòng đã dẹp. ai494 chọn Tutorial
  làm khóa hai nút, ai497 trả lại bản đồ hiện tại. Hai dòng lạc vẫn hiển thị.
* Gói chính ai502: MONSTER-FIRST, MAP-FIRST, AI-ROOM đạt. Chỉ bốn
  lựa chọn hợp lệ đổi map. ai504 MAP-EARLY không bắt kịp cửa sổ. Không
  tính AI-DUO và AI-REPEAT của ai502: ảnh 082-A còn ở 28 vàng và 06.3%,
  083-B ở 30 và 07.0%, ảnh 106/111 cũng chưa đúng 07.5%. So nét chữ số
  loại cả bốn ảnh, khớp mẫu xong ai501. ai503 lỗi runner so một số dư
  với danh sách, không phải lỗi giao dịch.
* ai506 đấu đơn hai lượt đạt, ai507 thay bot đạt. ai506 máy B chưa
  tới sảnh trong thời hạn, ai509 chạy lại riêng 2v2 đạt nên FLAKY.
  Mỗi ván thua trên Forest24 có 196/159/175/180 đủ các bên, mỗi người
  +30 EXP và +30 vàng trong DB. Không suy ra thắng, thưởng chuẩn KR,
  2P cùng máy, mode 33, bot tắt hoặc đủ mọi mức khó.
* ai505 dò riêng ba map trong một phiên: Desert05, Patrit14 mỗi trận
  chỉ một yêu cầu đặt boom sau khi người chơi bấm. Tomb22 chín yêu cầu.
  Cả ba có kết quả và về phòng nhưng người chơi tự đặt, không suy PASS.
  Bộ Rust 169 đạt với hai luồng, đã thấy hai lần Ready quá hạn khi chạy
  bốn luồng. Chưa có bằng chứng kết luận do tải.

## CP459

KR 00967 VI, Wine 10, LANBoom 700793f0bc10. Lượt qa1129-*, S1 tách theo gói.
Chạy lại theo [hướng dẫn](../qa/runner.md), không gộp điểm giữa các lô.

* ai512: xét đường thoát trước khi chọn nhóm thùng. Trên Desert05
  số yêu cầu 118 tăng từ 1 lên 9 so với ai505. Patrit14 vẫn 1. ai514
  đo riêng: nhân vật 3000 ở cột 13, hàng 5, sức nổ 3. Đường thẳng
  từ hàng 3 tới 6 không có điểm đặt an toàn. Chỉ với Hợp Sức đủ tám
  điểm, giữ vị trí người thật, ưu tiên điểm trống phía bot rồi mới đổi
  chỗ hai bot nếu cả hai đều thoát được. Không đổi chỉ số nhân vật.
* ai518 (9ff910e32f01): một phiên chọn Desert05 → Patrit14 → Tomb22,
  mỗi trận chín yêu cầu 118 (một lần người chơi bấm sau sáu ảnh), 18
  lần gửi 159, hai 175 và về phòng. 033/036/039-A trên Patrit14 thấy
  bot di chuyển và phá thùng. Đây là dò thủ công, không cộng điểm.
* ai519 (e89a945772a8) để người chơi đứng yên: Desert05 và Patrit14
  đều có hai luồng 196 nhưng không 118; Tomb22 có hai lần đặt, cả
  hai bên nhận đủ. ai521 (ad989fbc80c0, 8b49f5d2) 8/8 gồm chọn map
  Quái Vật và Hợp Sức, phòng AI, 2v2, hai ván đơn Forest24 và ba lần
  khai trận. Cả ba map có hai 118, mỗi bên hai 159 trước khi thoát.
  Yêu cầu thứ ba của Patrit14 tới sau mốc thoát, không tính. Đấu 2v2
  mỗi người nhận 30 EXP và 30 vàng, máy A qua hai lượt đơn tăng tiếp
  từ 230 lên 260 rồi 290 EXP. Chưa kiểm thắng máy hay đủ tám người.
* ai521 chỉ đăng nhập A rồi bổ sung B khi cần. Mốc vào ca của runner
  từ 11,22 giây cho A và 15,19 cho lần thêm B còn 0,07–0,20 cho
  sáu ca còn lại. Đây không phải thời gian trọn ca. ai504 ở CP458
  có setup chủ phòng trước thao tác; không lấy MAP-FIRST thay MAP-EARLY.
* ai525 (96dd4e6b977c, c8d0c597): sau tách xử lý đặt và di chuyển
  boom, 5/5 AI. Đối chiếu từng lượt với ai521: hai bên nhận đúng
  hai lần đặt trước thoát trên mỗi map hẹp, đủ 196/159/175/180 và
  +30/+30 cho mỗi người qua từng trận Forest24. Rust ai516 và ai522
  trùng 137 tên đạt, gồm tranh ô, di chuyển và hoàn tác khi đầy hàng đợi.
* T1 qa1129-t1528 cùng mã Rust: biên dịch 112 giây, hết ngân sách
  180 giây. Chạy tiếp qua t1531: 39 Rust, 373 map, 8.165 dòng Shop
  và linter đạt. bot527 thay bot Forest07, lấy lại phòng và kết thúc với
  một người trực tuyến, không còn phòng. hold526 dùng mẫu cũ thiếu
  ảnh boss; BOMB-COLLIDE và BOMB-HOLD BLOCKED, không gộp khi thay
  fixture. GOLEM-MISS đạt còn GOLEM-HOLD chỉ gửi một yêu cầu trong
  lúc giữ; nhả và bấm lại thành công.
* win530 dò riêng: ván đầu hai bên nhận 21 lần đặt, người thua +30/+30.
  Ván hai hết cửa sổ chờ thử nghiệm khi đồng hồ còn 02:02, hai bên nhận
  đủ 27 lần đặt. Không dùng timeout của kịch bản làm lỗi trả kết quả.
* hold532 dùng `monster456.json`: tranh ô, đặt lại, kết quả hai máy đạt.
  BOMB-HOLD cũng chỉ có một 118, cả hai nhận một 159, không có 160,
  ô cũ trống và đặt lại được. Hai ca giữ Space vẫn FAIL tiêu chí tự
  lặp, chưa xác minh client KR phải tự lặp. Không tự phát sinh 118.
* win534: người chơi đặt và chạy vòng, giữ mỗi hướng 0,94 giây rồi
  1,25 giây ở ván kế tiếp. Hai luồng cùng nhận 16 rồi 87 lần đặt,
  không có 160, mỗi ván một 175 và một 180 trên từng luồng. 019-A
  thua +30/+30. 069-A còn hai người khi hết giờ. 070-A hiện THUA
  cả hai hàng nhưng thưởng +50/+50; hồ sơ người chơi 230 → 280 EXP,
  1.840.230 → 1.840.280 vàng. Nhánh PvP không có đội thắng dùng
  rank 2 cho cả hai. Đây là sai khác cần kiểm riêng với PvP, không
  kết luận đã thắng máy hoặc chuyển lượt dò sang PASS.
* qa1123-peer533: S1 thường hai người cấp 1, lần lượt 217+218,
  chỉ 218, tháo cả hai, chỉ 217, gắn lại cả hai. Kiểm túi, mỗi lần
  đóng có đổi đều đợi 512, đối chiếu DB và mở lại phòng. Mỗi phía
  chụp bốn ảnh mỗi trạng thái. Trên vùng ổn định ở ô chủ, số điểm
  đổi qua các cặp kề (kể cả cuối → đầu) đều 0/71/0/71/0.
  Chỉ 218 đổi huy chương. Không thấy hiệu ứng riêng của 217 tại đây;
  GEAR-PEER BLOCKED. ai523 ở cấp trần và peer529 dùng cách chấm thử
  nên không tính. qa1123-medal535 và exp536: cấp thật 16, đối chứng
  31. +15 còn hạn hiện như 31, hết hạn hiện như 16. Bốn vùng so
  ảnh mỗi lượt đều sai khác trung bình 0. Không đổi cấp thật.
  max537: Unlock All, huy chương ở hai ghế khớp cấp tối đa trên cả
  hai máy, DB vẫn ghi cấp 1. Không dùng cấp trần để kết luận về +15.
  room538: Huy hiệu kèm bộ Đội trưởng, ba lần vào và rời phòng
  rồi mở lại Trang cá nhân, về sảnh không văng, DB không đổi.

## CP460 — Shop, Hợp sức và vòng đời

### Đối chứng cũ: PvP

Wine 10 VI, server bundle `qa1129-drawui554` (manifest
`e4bb55595f3783cfb`, archive `5cd072d67fa7`) và fixture
`qa1129-shared378.json`. Đây là lượt chạy mới sau PR #1228; không kế thừa
PASS từ CP459. `PVP-DRAW` bị BLOCKED bởi runner không tạo được hai lần tự
loại đồng thời, nên không dùng để kết luận server hay UI.

### Nhãn hòa PvP

PR #1229 (`fix/draw-ui-1129`, merge `24ae24d4`) tách rank của PvP hòa hết
giờ khỏi rank all-dead. Lượt `qa1129-stalemate555` chạy trên cùng bundle:
Forest07 kết thúc `timeout` sau 186 giây; hai người đều `draw/present`, mỗi
phía nhận đúng `196 → 175 → 180`, ledger +50 EXP/+50 vàng. Ảnh
`023-A-draw.png` và `024-B-draw.png` đều hiện **HÒA!!**. Đây là PASS dữ liệu,
packet và hiển thị của chính ca PVP-STALEMATE; các ca PvP/PvE khác vẫn phải
chạy lại khi bundle thay đổi. PR #1229 đã merge sau khi CI Rust, package-install
và Windows xanh; chưa nghiệm thu Open Beta.

### S1 đầy đủ trên Wine VI

Gói Linux `qa1123-build559` (mã Rust #1230, archive `b584633e84cb`,
LANBoom `e39517a4dd1c`) có 373 map và 8.165 dòng stock. Trước sửa, ảnh túi
`qa1123-shop558` cho thấy hai mã 153457, 153624 trỏ Bomb295 nhưng hiện
Bomb038 và Bomb025. Trong `qa1123-visual560` cả hai khớp Bomb295; ba mẫu
áo đã chuyển lớp. Không xác nhận đúng từng hình thay thế. Trong
`qa1123-bomb567` thử riêng 153457 và 153552 có sẵn, đo cả hình tại chỗ
đặt trên MonGolem01, tháo qua Nhân vật rồi kiểm lại DB. Không mua hàng ẩn.

Hai máy ở `qa1129-wave563` cùng thắng trực tiếp và qua boss, mỗi người
nhận 100 EXP và 100 vàng mỗi trận. Trong `qa1129-sync561` thanh máu đổi
màu ở đòn thứ năm, hạ boss ở đòn thứ mười và đặt lại đồng hồ. Không có
gói bị từ chối hoặc quá hạn trong hai cửa sổ đo 3.222 và 2.650 gói.
Trung vị phần hình quái ngoài vùng dung sai 12 px vẫn là 12,98% và
8,20%, vượt 8%. Không suy đồng bộ chỉ từ bộ đếm relay. Ba lần đổi đường
thử Seal ở sync561, wave563, seal566 không đạt điều kiện trúng khi cả hai
sống. Đối chứng gói 21 map: thiếu map là BLOCKED trước khi mở Wine.

Ở `qa1123-launch569` kiểm riêng ngắt nhịp, báo lỗi 10 và mở lại trên
cùng S1. Ở `qa1123-desk571`, launcher ẩn 20 giây vẫn có 80 cập nhật,
khoảng ngắt tối đa 347 ms và vào được Shop. Không quy nguyên nhân
cho hai lần rớt cũ. Xem [báo cáo chung](../qa/STATUS.md).

## CP461 — Forest07 nhiều máy và đối chứng Monster

Wine 10 VI, KR 00967, LANBoom `e39517a4dd1c`. Trên S1 `b584633e84cb`,
capt581 và capt585 văng sau Start ở Bắt trùm 1v1 và 2v2. Bỏ riêng
khởi tạo 204/205 (compare589) không khắc phục. Khi giữ nhân vật người
chơi trong 121 thay vì thay bằng mã 4000+, base594 và team597 trên
`726b0f9b7e6e` vào trận và về phòng. Đây là bằng chứng trên bản sửa
#1233, không chứng minh cơ chế chọn đội trưởng gốc.

Ở team609, D bị loại nhưng trận tiếp tục; B bị loại thì C còn sống vẫn
thua cùng B. Ván thường kế tiếp, A bị loại chưa kết thúc; D bị loại thì
B và C thắng. Cả bốn luồng có 196, hai 159, 175 và 180; thưởng 100 hoặc
30 EXP và vàng theo kết quả. Khi đóng B trong phòng chờ và mở lại, B
trở về đúng phòng 3 trên luồng 20 thay vì 8. Loại ván thường team603:
ảnh 100–103 và hai cặp 204/205 mỗi luồng cho thấy vẫn là Bắt trùm.
Chưa xác minh cờ trên đầu, chuyển vai, hồi sinh và 219. Lượt này ghi
nhận 127 loại 19 khi chết.

rejoin584: cùng bị loại, hai người nhận 50 EXP và 50 vàng nhưng ảnh 019
và 020 hiện THUA. ko598 trên `98219cf26b96` (#1234) xác nhận bốn nhãn
HÒA khi cùng chết sau một ván hụt thời điểm. mob602 trên cùng gói thắng
Golem trực tiếp và qua boss, thua Snow và Golem. mon587 trên bản trước
sửa kiểm thua cả năm map; seal604 chưa có đòn trúng khi cả hai sống.
kotest595 (thường) và clock605 (Bắt trùm) đều hiển thị 00:00 ở mốc hai
phút nhưng chốt hòa sau 186 giây. Không coi đồng hồ đạt theo ledger.

## CP462 — thời gian trên Forest07 và các đòn trúng Monster

**Phạm vi.** Wine 10 VI, KR 00967, LANBoom `e39517a4dd1c`. Với
Forest07 mã 328 ở chế độ thường và Bắt trùm, HUD thực tế đếm từ hai phút.
Không coi 180 giây trong GE-MODE-000/012 là thời gian đã đo của bản này.
tie608 gửi thêm 198 sau 196 vẫn thấy hai phút. vs612 dùng 198 riêng
cũng vậy; ván thường còn thiếu 127 loại 21 và 175. Không dùng hai bản thử.

**Bản sửa.** S1 `b98b57f689c9` giữ 197 và 196, xử hòa từ giây 121 sau
khi đủ ACK (một giây chờ 196). Trên rematch616 cả hai lần hết giờ:
HUD A/B 114/113 → 8/8 → 0/0, DB chốt sau 122 giây. Hòa do cùng bị
loại và hòa hết giờ có tiêu chí riêng. Ván đầu hụt thời điểm cùng chết,
ván kế tiếp đạt `all_dead`. Mỗi người nhận 50 EXP và 50 vàng mỗi ván hòa.
quad618 qua cả hai mode 2v2 với hai đội thắng khác nhau. rows621 so
32 nhãn trên tám ảnh kết quả với team609: sai khác RGB trung bình tối
đa 0,6 trên thang 255, tối thiểu 75,25 khi đối chiếu nhầm đội thắng.
flags613 so cùng vị trí hai đội trưởng từ C/D trên team609: không có
pixel khác trên 25 mức giữa hai mode ở vùng đầu trong bốn cặp ảnh.
Đây là lỗi thiếu chỉ dấu ở thời điểm lấy mẫu, không phải kiểm mọi khung hình.

**Đối chứng Monster.** Trên gói cũ `b584633e84cb`, seal610 loại quái số
4 qua khe rào khi cả hai còn sống. Cùng lô, Pen có báo 129 sau khi
cả đội chết; server không gửi 205 theo đúng luật. confirm614 có một
đòn trúng Pen khi cả hai sống. Phân biệt với trường hợp chỉ một người
chết, vẫn có thể nhận 205 nhưng không đạt ca sống sót.

**Monster dùng LANBoom riêng** `700793f0bc10` cho cả hai gói S1. Trên
`b98b57f689c9`, reseal619 kiểm đòn trúng Snow, Turtle và Pen, thua Golem,
thắng khi loại 18 quái (4–21) cả trực tiếp lẫn sau 10 đòn vào boss 0
và 600 ở hai máy. Mỗi người nhận đúng một lần 100 EXP và 100 vàng mỗi
ván thắng. Seal bị chặn vì người chơi chết. south622 rút xuống từ lần
đặt thứ ba, hai máy nhận ba lần đặt và một lần loại quái 5 tại (4,3).
Hai người sống, ảnh sau nổ cùng còn năm quả cam và hai cá sấu. Chưa
kiểm thắng Seal hay suy đồng bộ vị trí từ số lượng.

## CP463 — Săn thủ lĩnh, hai ván trong cùng phòng

**Phân biệt nhốt và chạm.** Forest07, bốn máy Wine VI, LANBoom
`e39517a4dd1c`. B (ô 0) và D (3) xanh; A (1) và C (2) đỏ. lead620,
flip623 tự trúng, không kiểm được chuyển vai. clear624 trên S1
`b98b57f689c9`: D mở đường góc trái dưới, nhốt A, thắng; ván sau
D bị loại vẫn chưa kết. Lần này chưa phân biệt chạm với tự vỡ.
touch627 trên gói chẩn đoán `60a895a95634` ghi trực tiếp 127/17 của A
ở tick 3555, 127/19 ở 3584, u32 đầu phần dữ liệu sau giải mã bằng 3.
Ở ván sau báo chết của D ghi 0xffffffff, đội xanh chỉ thua sau khi
B chết. Cột KILL của D hiển thị 00 cả khi A báo chạm bởi D.

**Phạm vi áp dụng.** Đối chiếu lại các báo 19 của CP036 (không chạm),
CP037 (ô 2) và CP038 (ô 1). Chỉ dùng số ô bên thắng đủ điều kiện để
chọn vai ván tới, kiểm lại lượt vào phòng và đội. Báo cáo của người
bị loại không xác thực vị trí, không dùng làm căn cứ thưởng. Chưa thấy
219 Kill ở đây. GE-MODE-012 còn thiếu cờ và kiểm hồi sinh.

**S1 `9b2f88c53099`.** role636 không cho D chạm, giữ đội trưởng B
ở ván sau. fours632 kiểm đội trưởng và PvP 2v2: rows634 so 32 nhãn
với team609, sai khác lớn nhất 0,64, đảo đội thấp nhất 75,25.
Ca chuyển vai bị chặn vì D đi xuống sớm và bị nhốt cùng A.

**Đối chứng bản cũ.** Chờ thêm 0,75 giây cho tia nước tan. back639
trên `b98b57f689c9` thấy một lần nhốt và một lần chết ngay sau chạm.
Ván sau chỉ D tự loại: không có 175 trong 5 giây, bốn ảnh late-result
vẫn trong trận. Không gộp với bản sửa.

**Kiểm lại #1239.** retry635 trên `9b2f88c53099` với cùng thời điểm
chạm như back639: xanh thắng ván đầu. Ván hai chỉ D bị loại, B còn
sống nhưng đỏ thắng trong cửa sổ 5 giây. Cả bốn về phòng hai lần,
tám giao dịch đúng. labels646 gộp hai trận này với hai trận 2v2 của
fours632, so 64/64 nhãn trên 16 ảnh, sai khác tối đa 0,64 so với
ít nhất 75,25 khi đảo đội. Cột KILL vẫn không khác mẫu 00.

**Đồng bộ Monster.** LANBoom `700793f0bc10`, S1 `b98b57f689c9`.
sync625 trực tiếp và qua boss FAIL, phần hình ngoài dung sai 12 px
trung vị 17,75% và 13,445%, đỉnh 28,4% và 25,13%. Relay không báo bỏ
hoặc hết hạn trong 3.773 và 2.651 gói. Không suy nguyên nhân từ số gói.
hud641 phát lại ảnh và sự kiện của BOSS-GOLEM/1 bằng gauge và clock:
hai thanh đổi màu ở đòn 5, hạ ở đòn 10, đồng hồ từ 62/61 lên 116/117
rồi 105/106. Không chấm thời điểm hết giờ từ các ảnh này.

low633 trên S1 `9b2f88c53099`, cùng player403. Một phiên năm ca:
khởi động 26,33 giây rồi dùng lại trong 0,18–0,21 giây mỗi lần. Hai ván
thắng (18 quái trực tiếp hoặc sau 10 đòn boss, 205 → 600 → 198) đều
+100 EXP và +100 vàng mỗi người đúng một lần. Thua khi cả hai bị loại
+30/+30. hud645 phát lại BOSS-GOLEM/1: thanh máu và đặt lại giờ đạt,
chưa chứng minh AI. Vị trí Golem vẫn lệch 11,675%/15,87% trực tiếp
(BLOCKED) và 11,555%/25,66% sau boss (FAIL), 4.140 và 2.061 gói đều
chuyển tiếp. Các số lần lượt là trung vị và đỉnh, không điều chỉnh ngưỡng.

## CP464 — KILL và SAVE trên bốn máy

Wine VI, Forest07, LANBoom `e39517a4dd1c`. scores638 dùng gói chẩn đoán
riêng, ghi 1..6 ở hàng đầu (+6..11) và dãy khác cho các hàng sau.
Cả hai mode hiện KILL 01, SAVE 02 hàng đầu nhưng các hàng khác trống,
không đủ bốn lần trở về phòng. Không dùng gói này để chấm.
replay651 đọc lại ảnh CP463: bắt được KILL 00 sai khi D hạ A ở retry635,
hai trận đối chứng tự loại ở fours632 chỉ có 00.

S1 `fa1804d1a9b8` (#1242): live649 và touch652, D hạ A, bốn máy đều thấy
01 ở hàng D. Chỉ Săn thủ lĩnh kết thúc ngay. D tự loại ván kế thì xanh
thua, điểm cả bốn về 00. PvP thường chỉ kết khi C cũng bị loại. live649
FAIL vì LEVEL UP che bảng máy B. touch652 lưu 143-B-overlay rồi đọc lại
146-B-result, 01/00 đúng. Cả ba trận của touch652 đủ bốn giao dịch mỗi
trận và trở về phòng. Mỗi ca dùng cùng phiên đăng nhập của cả bốn máy.

save650 cùng cặp gói: PvP thường tự loại đủ bốn hàng 00/00 mỗi máy.
Khi D và A cùng đội, D chạm A: có một báo 127/18, ảnh 109 hiện thông báo
cứu, cả hai sống; C và B tự loại, đỏ thắng, đủ thưởng và trở về. SAVE
hàng D vẫn 00 trên cả bốn ảnh 111–114, phải là 01 (FAIL).

Ngoài bảng: soft642 trên S1 `9b2f88c53099`, LANBoom `700793f0bc10`,
LP_NUM_THREADS=2. Golem trực tiếp lệch trung vị/đỉnh 14,935/24,04%,
sau boss 13,255/17,15%, tương ứng 3.174 và 2.472 gói chuyển tiếp đủ.
Cả hai BLOCKED. Không dùng tải máy khác nhau để kết luận quan hệ nhân quả.

## CP465 — Cứu đồng đội và rớt chủ giữa trận

Wine VI, Forest07, LANBoom `e39517a4dd1c`. Trên S1 `b1301402459e`,
rescue656: khi D cứu A thành công, bốn máy hiện KILL 00, SAVE 01 ở
hàng D (trước sửa: save650 hiện 00/00). Điểm chỉ tính sau khi hoàn tất
cứu. Cùng phiên, D hạ A là 01/00 trên cả hai mode. Kiểm chuyển vai,
đặt lại điểm, hai người tự loại, trở về phòng và sảnh: năm trận,
20 ảnh với 80 hàng đúng, 20 giao dịch. Chưa chấm hồi sinh hoặc cờ.

Trên S1 `fa1804d1a9b8`, cut653 kiểm thoát hai chiều, đóng game của chủ
phòng B sau khi A Ready, rồi đóng B giữa trận. Khi chủ rớt giữa trận,
A nhận kết quả, B ghi disconnected, nhưng công cụ không mở lại B lần
thứ hai vì trùng thư mục. recut658 tạo riêng dấu hiệu ready, cancel
và log cho mỗi lần mở, nhưng chấm nhầm 202 sau kết quả thành yêu cầu
thoát. Cả cut653 và recut658: EOF → 170 → 175 → 202 → 180. Khi thoát
chủ động, có thêm một 202 trước 170. cut660 chỉ đếm yêu cầu 202 trước
kết quả. Ba ca trên cùng S1, mỗi lần mở lại phải có
luồng mới, vào đúng phòng cũ, thấy A là chủ và B chưa Ready. Chỉ cho
phép một EOF đúng luồng B trong cửa sổ cố tình ngắt.

cut660 đạt cả ba ca. Trận cuối phòng 3: B rớt trên luồng 12. A nhận
175 và 180 trên luồng 4, nhận 100 EXP và 100 vàng, B nhận 0, đăng
nhập lại trên luồng 16. B vào lại đúng phòng 3 do A làm chủ, phải
Ready lại. Không khôi phục trận đã kết thúc.

Đối chứng Monster, gói riêng `700793f0bc10` trên S1 `b1301402459e`.
pen659 là lượt dò, không tính PASS. Sau khi cả hai bị loại, có thêm
báo trúng ID 4 nhưng mỗi máy chỉ nhận ba 205 cho ba mục tiêu trước đó.
Hai ảnh 061/062 đúng THUA cả hai hàng và đúng thưởng, nhưng so nền
banner LOSE trên map băng với boss lệch 30,5 (ngưỡng 14). Dùng hai
hàng THUA cùng kiểm thưởng như ca thua thông thường. Phát lại cũng
loại đúng 10 ảnh thắng Golem low633 và 4 ảnh PVP-FOUR rescue656.

### CP466 — Rời trận khi đồng đội vẫn sống và kiểm chéo Monster

* S1 save655, player372, four606, Forest07. exit664: B chủ phòng rời.
  PvP thường tiếp tục tới khi C cùng đội bị loại. Săn thủ lĩnh: ba thông
  báo departure170-19, sau 15 giây vẫn không có 175, trận 4 running,
  chưa thưởng, A/C/D còn ở sân, B đã về sảnh. Rust trước sửa không
  chọn được đội thắng dù đã gửi đủ thông báo.
* S1 caps668 (#1246, 24b17e3c), cùng player372 và fixture. check669:
  PVP-QUIT giữ đúng đối chứng. CAPTAIN-QUIT chốt dù C còn sống.
  Mỗi trận ba chuỗi 170 → 175 → 180, ba người về phòng. B bỏ cuộc
  nhận 0, C nhận 30, A và D mỗi người nhận 100, cả EXP lẫn vàng.
  Đây là quy tắc xử lý bỏ trận hai đội của LANBoom. Không khẳng định
  KR xử lý giống vậy, không suy luật nhiều đội hoặc mất hai đội trưởng.
* Tách riêng save655, player403, monster456. coop662: hai máy cùng
  nhận 19 lượt đặt và hai lần hạ ở đòn thứ ba trên SnowBear; Turtle
  2, Seal 1, Pen 2 lần hạ. Đây là số lần loại trên hai luồng, chưa
  phải thắng màn. Golem trực tiếp và sau boss: mỗi đường hạ đủ 18,
  hai bảng PERFECT, mỗi người +100/+100. Thua Pen và Golem khi cả hai
  bị loại, mỗi người +30/+30. Dùng một phiên cho tám ca: mở hai máy
  25,69 giây, dùng lại 0,18–0,24 giây mỗi ca.
* pair666: boss chuyển màu máu sau 5 đòn, hạ ở đòn 10; HUD 117/117 →
  62/62 → 116/116 khi chuyển → 106/105. Golem trực tiếp và qua boss
  BLOCKED, trung vị/đỉnh ngoài dung sai 12 px: 8,06/11,65% và
  10,115/15,78%; relay chuyển 3.796/3.796 và 2.474/2.474. Không
  quy nguyên nhân từ số gói, không đổi ngưỡng.
* check669 còn đạt CAPTAIN-DUO, CAPTAIN-TRANSFER và PVP-FOUR.
  labels671 phát lại 22 ảnh từ 6 trận, 88/88 nhãn THUA/PERFECT
  khớp từng hàng, phát hiện 6/6 lần đảo kết quả. Đối chứng riêng
  fours632, rescue656, exit664: 124 hàng khớp, 8/8 lần đảo bị bắt.
  Đây là đọc lại ảnh sau khi chạy; từ CP466 runner kiểm ngay mỗi ván.

### CP467 — Người cuối cùng sau khi đồng đội rời MonGolem01

* VI, Wine 10, monster456, player403. S1 caps668: lone675, cả hai chiều
  có departure170-19 rồi 118 nhưng không có 159. Client vẽ boom tại chỗ,
  trận vẫn running, sổ trống. Điều kiện số người nhận khi đặt boom đã
  loại luôn người cuối cùng trong Hợp sức. #1248 cho phép một người
  nhận trong trường hợp này; sổ trận vẫn dựa trên danh sách lúc Start.
* S1 bomb677 (854afed7), cùng client. coop678 đạt GOLEM-DEFEAT và
  GOLEM-MISS; ca chủ rời bị quái hạ trước thao tác, ca khách rời không
  thấy cửa sổ thứ hai sau 48 giây. retry680 cho rời sớm hơn. Hai FAIL
  của bộ chấm vì đòi gói 158 ngoài danh sách log TLS. Phát lại thấy
  118 → 159 → 127/17 → 127/19 → 175 → 180 ở cả hai chiều, HELP ở
  ô còn người (489 và 604 điểm viền), hai nhãn THUA. Sổ 0 và 30,
  nhưng dừng trước kiểm ví nên phải chạy lại.
* Dò riêng respawn672, S1 caps668, player372, four606: sau khi D
  thường bị loại ở Săn thủ lĩnh và A ở PvP, thử di chuyển và đặt boom.
  Trong 22,48 và 22,43 giây không thấy tái xuất, 118, 159 hoặc 175.
  Không suy luật hồi sinh KR từ quan sát này.
* S1 bomb677, player372, four606: four682 đạt PVP-QUIT, CAPTAIN-QUIT,
  CAPTAIN-TRANSFER, PVP-CONTACT và PVP-RESCUE trong một phiên. Sáu ván
  Forest07, 24 bút toán. B rời: PvP chỉ chốt khi C bị loại, Captain
  chốt ngay. D hạ A, KILL 01, sang ván sau mất D thì thua dù B sống;
  KILL/SAVE về 00/00. PvP: B và D lên cấp 2 khi thắng, đo sau hiệu ứng.
  Ván cuối D cứu A, hiện 00/01 trên cả bốn máy. Không chấm cờ từ kết quả.
* Cùng S1, player403: verify683 thắng Golem trực tiếp và sau boss.
  Hai máy thấy thanh máu giảm cùng độ dài (69/61/53/45/37/28/20/12/4
  pixel màu ở hàng y=144, x=281..362). Đòn thứ mười rồi 205, 600,
  198. Cả hai đường đều hạ đủ 18 mục tiêu Golem, mỗi người +100 EXP
  và +100 vàng đúng một lần mỗi trận. Không suy đồng bộ di chuyển.
  Cùng phiên verify683, trận 5 chủ rời và trận 6 khách rời: cùng đạt
  chuỗi đặt → bẫy → chết → kết quả → về phòng, HELP và THUA, cả hai
  ghi all_dead, ví và sổ khớp. Người rời nhận 0, người ở lại +30 EXP
  và +30 vàng. Không chuyển thành ván solo hoặc thắng do bỏ cuộc.
* boss681 dò riêng: A rời thì B có 2 lần 118 và 159 từ vị trí xuất phát
  hàng dưới nhưng không có 129 hoặc 176, thanh máu vẫn 78 pixel. B rời
  thì A ở hàng trên nhận đủ hai lần giảm, 78 → 69 → 61. Đây mới là
  nghi vấn vì vị trí khác nhau; cần cùng người đánh trước/sau khi A rời.

### CP468 — Đổi chủ khi boss đã mất máu

* Wine 10 VI KR 00967, player403, monster456. shift684 / owner686:
  B lên hàng A và đánh trúng nhưng sau đổi chủ đứng lệch gần một ô,
  không dùng hai lần đánh hụt để kết luận. Khống chế vị trí bằng mũi
  tên xanh, giữ nguyên người đánh. aim690 (S1 bomb677) x=239 → 239,
  244: cả hai máy có 176 và máu xuống 69 trước khi A rời. Sau 170 có
  hai 118, hai 159 nhưng không có 129 hoặc 176, thanh máu vẫn 69.
* S1 owner685 (#1251, 82075680): khi chủ rời, chuyển quyền các đối
  tượng còn sống sang chủ mới bằng 204 sau 170, không tạo lại quái.
  aim691 và proof694: nhận đủ 118 → 159 → 129 → 176 hai lần trên máy
  còn lại. Cả hai chiều giữ 69 rồi giảm 61, 53. Không thưởng khi thoát.
  Phát lại bằng check_exit_bars phát hiện aim690, đạt cả hai ca aim691.
* Mở rộng MonGolem01. stone692 trước sửa, A rời: B không xác nhận
  được lần loại nào (BLOCKED vì mục tiêu di chuyển). stone693 sau
  sửa: có 22 lệnh 204, B hạ ID 16, nhận 205. Cả hai bản khi B rời,
  A hạ ID 4, 5, 19, không gửi lại 204. Không suy đồng bộ vị trí.
* stage695: B rời, A đánh tiếp 9 đòn, 205 → 600 → 198, 22 lệnh 204,
  sang Golem. Ảnh 044-A-second-stage vẫn có B trên sân dù đã rời:
  đạt luồng chuyển màn nhưng lỗi hiển thị, chưa khẳng định tương tác.
  Chiều A rời, thử B lệch ngang 11 pixel nên không chấm.

### CP469 — Người rời trận hiện lại sau khi qua boss

* Wine 10 VI KR 00967, player403, monster456. Trước sửa (owner685):
  solo698 A rời, B sang Golem nhưng thấy A đứng chồng lên mình.
  ghost700 B rời, A thấy B ở góc trên trái. Bốn ảnh mỗi chiều,
  từ 01:56 tới 01:52. Cả hai probe chuyển màn đều trả PASS, nhưng
  kiểm ảnh sân cho kết quả FAIL. Bảng tên bên phải không xác nhận
  nhân vật còn trên sân.
* clean701 (stale699): cùng đường đánh, 10 đòn kể cả đòn đối chứng,
  205 → 600 → 198, 22 quyền quái, rồi thông báo lại 170/19 đúng ô
  đã rời. Trên cả tám ảnh, nhân vật còn lại đứng một mình phía dưới
  bên trái. Cả hai về sảnh, không đổi ví. Không khẳng định đã kiểm
  điều khiển ở màn hai khi chỉ còn một người.
* Đọc lại ảnh bằng check_stage_actors: viền mũ A ở lượt B còn lại
  giảm từ 41 pixel xuống 0, vẫn có B; màu đỏ B ô trên ở lượt A còn
  lại giảm từ 277 xuống 0, vẫn có A. control705 đủ người, ảnh 037 và
  038 đều có A và B. Cả hai thắng sau 18 lần loại, nhận một lần
  100 EXP và 100 vàng mỗi người, về phòng rồi về sảnh. Chưa xác nhận
  đồng bộ vị trí quái hoặc mọi đường chuyển màn.

### CP470 — Forest12, thường và Săn thủ lĩnh

* Wine 10 VI KR 00967, player372, four606. S1 owner685. forest697:
  rời trận Forest07 hai mode, cứu đồng đội (D có SAVE 01 trên cả
  bốn máy), loại cả đội đỏ Forest12 đạt. Hai lần dừng trước trận:
  hộp chọn map Săn thủ lĩnh nhỏ hơn hộp thường, và phòng hiện muộn.
  Dùng lại nhận diện hộp nhỏ từ Hợp sức, chọn dòng Forest12 (381),
  kiểm preview và đối chiếu bản ghi. captain706: D bị loại không chốt
  trận, B bị loại kết thúc dù C còn sống. Forest12 cả hai mode đều có
  bốn kết quả đồng nhất, bên thắng +100 và thua +30 mỗi người.
* So ảnh bốn máy cùng vị trí xuất phát: hai người đầu không có cờ
  đội trưởng riêng trên đầu. Mũi tên xanh chỉ người chơi cục bộ, không
  tính là cờ. Không suy ra cơ chế chọn vai từ biểu tượng chế độ.
* clocks707: cả hai HUD mỗi ván 114 → 8 → 0 giây. Ảnh late-clock
  vẫn ở trận; DB ghi hết giờ sau 185 giây (thường) và 186 giây (Săn
  thủ lĩnh), HÒA, +50 EXP và vàng một lần mỗi người. Mốc mặc định
  185 giây không khớp màn hình Forest12 (329). Chỉ kiểm trên cặp
  mã/tên khớp, không đổi đồng hồ các map chưa đo.
* confirm713, S1 timer712: hai ván dùng cùng hai phiên. Thường 114/114
  → 8/8 → 0/0 giây, DB 121 giây. Săn thủ lĩnh 114/113 → 8/8 → 0/0,
  DB 122 giây. Mỗi phiên mỗi ván có 196 → 175 → 180, hai nhãn HÒA và
  một khoản +50 EXP, +50 vàng. four708 trên owner685 bị ngắt khi mở
  máy D sau 48 giây; không dùng để chấm chuyển vai.

### CP471 — Săn thủ lĩnh hai ván và mắc bóng sau khi hạ boss

Wine 10 VI, KR 00967, các lô dưới có tiền tố qa1129-.

* four721, S1 owner685, player372. Forest07: hai Account, hai Guest.
  D chạm bóng của A. B và D thắng, KILL của D là 01 ở cả bốn máy.
  Ván sau D tự mắc bóng và bị loại, đội thua dù B còn sống. Bốn bảng
  ghi D 00/00. Hai bản ghi complete/elimination, tám khoản đúng
  +100 EXP và vàng bên thắng, +30 bên thua. Xác nhận chuyển vai bằng
  kết quả trận, không suy ra biểu tượng hoặc lựa chọn ngẫu nhiên.
* S1 stale699, player403. actors715: khách rời, chủ qua Golem một mình.
  Chiều chủ rời bị chặn do lệch ô 10 pixel; retry722 qua đúng ô.
  Bốn ảnh mỗi chiều, không thấy người đã rời ở 01:56 → 01:52.
* late720: tiếp tục chơi sau cùng đường chuyển màn 205 → 600 → 198,
  22 quyền quái, nhắc rời đúng ô. Hai hướng đều có 118 → 159, báo
  mắc 127/17 và HELP ở ảnh 051. Đến 053 nhân vật đứng lại dù không
  còn đồng đội trên sân. Không có 127/19 hay 175, DB sau cửa sổ chờ
  vẫn running, không bút toán. Không kết luận kẹt vô hạn từ 23 giây.
* both724: giữ cùng hai phiên. Vào thẳng Golem, hai người tự đặt,
  cả hai máy thấy hai HELP, hai báo chết 127/19, hai bảng thua,
  all_dead, mỗi người một khoản +30 EXP và vàng. Ván sau cả hai
  hạ boss. Tại Golem vẫn đứng hai đầu sân, đặt hai lần mỗi người:
  mỗi máy nhận bốn 159, tổng năm 127/17, bốn life170-21, không có
  127/19 hay 175 trước khi rời. Mốc tính sau stage-clock198 thứ hai.
  Ba FAIL ở late720 và both724 cùng triệu chứng #82. Không ngoại suy
  luật hồi sinh hay nguyên nhân chỉ từ log.

### CP472 — Thử sửa mắc bóng sau boss và đo lệch chuyển động

* Wine 10 VI, 00967. S1 clock726, player403, play727: giữ 600/196
  khi tải màn, sau 147 chỉ gửi 582 rồi 198 thay vì khôi phục 197/196
  lần nữa trước 198. Tách biệt với gói giới hạn ở Golem. Hai máy
  đặt tách biệt: mỗi máy thấy hai HELP, hai báo chết, 175 → 180,
  complete/all_dead, mỗi người +30 EXP và vàng. B rời từ boss, A hạ
  boss rồi thua trên Golem: một MonWarsBBR, A +30, B +0.
* A rời: bị chặn trước khi đổi màn. Khoảng từ Start tới thao tác
  điều khiển đầu là 66 giây; ảnh 094 ở 00:00 đã hiện bảng kết quả,
  không còn là mũi tên trên sân. Replay kiểm 175 và ảnh: sáu mốc
  trước vẫn chơi, mốc cuối hết giờ. Ca thắng bị chặn riêng: khi
  cả hai phía còn quái, một người bị loại trước 159 đầu ở Golem.
* lag733, cùng cặp gói. Sáu cặp ảnh đúng thời điểm: vào thẳng đạt
  (trung vị 7,035%, đỉnh 10,89%); sau boss BLOCKED (10,63%, đỉnh
  17,56%). Relay báo nhận 5.336 / 3.522, không thấy rejected hoặc
  expired. Sau cửa sổ chấm, ghi thêm 40 cặp mặt nạ quái, so 28 mốc
  giữa với phía kia sớm/muộn 0–6 mẫu. Dùng thời gian đo, không dùng
  chu kỳ yêu cầu. Độ lệch cùng lúc 12,71% / 11,45%; đối chiếu với khách
  muộn một mẫu (+139 / +133 ms) còn 6,22% / 4,72%. Khoảng đọc X11 lớn
  nhất 7,44 / 7,12 ms. Cả hai nửa cùng hướng. Chỉ là dấu hiệu lệch thời
  gian, không chuyển thành PASS hoặc suy ra độ trễ mạng.
* S1 combo732, mã Rust trùng b4d6522b. Player372, cut735. Forest07:
  ROOM-QUIT hai ván liên tiếp cùng phiên phòng 1, khách rồi chủ rời
  tự nguyện, mỗi ván chỉ người còn lại +100 EXP và vàng. Sau Ready,
  đóng client chủ B ở phòng 2: A giữ kết nối 4, B mở lại từ 8 sang
  12. Ngắt B giữa trận phòng 3: một kết quả forfeit, B disconnected
  +0, A từ 300 lên 400 EXP (cấp 2), +100 vàng. B vào lại phòng 3
  từ 12 sang 16, thấy A là chủ và Ready lại. Cả hai về sảnh.
  Không kiểm nối lại ván đang chơi hoặc đường Internet.
* Cùng S1 combo732, player403, test736. #82: chỉ bỏ lần khôi phục
  thừa ở đích 501. Bắt đầu thao tác Golem sau boss ở giây thứ hai.
  Trận 3: mười đòn boss, cả hai thấy PERFECT sau 18 Golem, mỗi người
  +100 EXP và vàng. Trận 4: hai HELP trên cả hai máy, hai người bị
  loại, cùng +30. Trận 5 chủ rời, trận 6 khách rời: như ảnh
  qa-boom-1101/golem-82.png so với late720, nhân vật còn lại mắc bóng
  khi không có người cứu, mỗi trận một complete/all_dead trên MonWarsBBR.
  Người còn lại +30, người rời +0. Bốn trận liền cùng hai client, đủ
  tám khoản, ba cặp snapshot giữa các trận trùng nhau, cuối cùng cả hai
  360 EXP. Chưa suy ra các đích khác.
* Cùng gói test736, reverse739. A chủ: GOLEM-SYNC đạt 7,87%/18,33%;
  đổi B làm chủ trong cùng phiên: lượt chẩn đoán REVERSE-SYNC BLOCKED
  5,60%/21,25%. Ảnh 061–062 đều 01:45 nhưng quái ở các cột lệch vị
  trí. Trung vị và đỉnh tính trên sáu cặp, không dịch ảnh. Relay
  5.224/5.224 và 5.427/5.427, không từ chối hoặc hết hạn tại bơm.
  Sau sáu cặp, lấy thêm 80 cặp mỗi chiều, cùng phép đo lag733 trên
  68 mốc giữa, luôn sắp theo chủ rồi khách. Đọc X11 tối đa 6,94 và
  7,33 ms. So với khách muộn 104 ms thay vì cùng lúc: 3,16 → 1,61%
  và 12,45 → 3,70%. Cả hai nửa mỗi lượt cùng hướng. Khách trễ ở
  cả hai chiều; không kết luận do relay hoặc chấm lại theo ảnh muộn.
* Player372, cap740: Forest07 1v1 Săn thủ lĩnh, rồi thường. Kiểm HUD
  và hai cặp 204/205 mỗi máy trước khi ngắt B ở Săn thủ lĩnh. Cả
  hai trận A thắng, ảnh 022 và 057 có PERFECT, B thua, một forfeit
  mỗi trận, A +100 EXP và vàng, B disconnected +0. A giữ kết nối 4.
  B vào lại đúng phòng 1 (8 → 12), rồi đúng phòng 2 (12 → 16),
  chưa Ready, có thể Ready lại và về sảnh. Đối chứng PVP-HOST-DROP
  trùng ID với cut735, chỉ tính một lần.

### CP473 — Bốn máy mất chủ và đối chiếu quái

Wine VI KR 00967, S1 combo732 như CP472. Các lô có tiền tố qa1129-.

* Player372, four743, Forest07 2v2. PVP-FOUR-DROP: ngắt B sau Start.
  A/C/D còn chơi sau 10 giây. Chỉ khi C chết mới chốt, B mất kết nối
  nhận 0, A và D +100, C +30 EXP và vàng. A giữ phòng 1, B vào lại
  từ 8 sang 20. CAPTAIN-FOUR-DROP bị công cụ báo FAIL nhầm: chỉ
  luồng 8 đóng như yêu cầu, 4/12/16 nhận 170 và 175. Bước chờ gặp
  EOF trước khi kiểm cửa sổ ngắt. Không có bằng chứng thưởng ở lượt
  này, không cộng vào bảng; sửa để chờ ba luồng và kiểm đúng một EOF.
* Player403, lane744, một phiên hai máy. 13 lần đặt trên SnowBear,
  ID 8 trúng lần 4, 8, 12, mỗi máy một 205. Ảnh 033/034 và 110/111:
  cột giữa từ năm còn bốn. Turtle chỉ hạ hai sao cầu 0 và 1, Pen hạ
  hai ID 2 và 0, không có người chết. Seal bị chặn: ba lần đặt, có
  người bị loại trước khi trúng. Ảnh 182 quái đã vào khe.
* Golem trực tiếp: ID 4–21 mỗi con một lần, trận 7 chốt elimination,
  ảnh 275/276 hai PERFECT, hai khoản +100. Ván kế trúng số 4 ở (3,9),
  ảnh 310/311 → 330/331 ba còn hai ở lối dưới trái, không tính là
  thắng. Không sử dụng phép kiểm này để kết luận đồng bộ vị trí.
* Player372, roles745, CAPTAIN-TRANSFER-DROP. Forest07 phòng 1,
  D chạm A, ảnh 051–054: cả bốn máy ghi D KILL 01. Cùng bốn người
  vào ván kế. Khi B mất kết nối, A/C/D vẫn chơi sau 10 giây,
  loại D mới chốt. 080–082: A và C thắng, KILL về 00. Theo thứ
  tự ghế B/A/C/D, hai ván lần lượt +100/30/30/100 và +0/100/100/30
  EXP và vàng. B vào lại phòng 1 qua 20 thay vì 8, có thể Ready.
  Kiểm hành vi sau chuyển vai, không chứng minh có cờ.
* Cùng phiên, phòng 2, CAPTAIN-FOUR-DROP. B rớt lúc vẫn là đội
  trưởng, C chưa chết nhưng bị xử thua cùng B. Sau thông báo rời,
  ba máy nhận 175 rồi 180. Ảnh 145 bị LEVEL UP che, chụp lại 148,
  khớp 146/147: B/C thua, A/D thắng, B/A/C/D nhận 0/100/30/100.
  B vào lại từ 20 sang 24. Phát lại four743: đúng cửa sổ chấp nhận
  EOF của 8, thử gán cho 4,12,16 thì cả ba bị từ chối.
* Cùng phiên, B rớt ở PvP phòng 3, trở lại từ 24 sang 28. Sau đó
  B rời bằng nút thoát ở PvP rồi Captain. PvP chờ C bị loại, Captain
  chốt khi B rời; ghi đúng disconnected hoặc left. Sáu ván 3–8,
  ledger750.py đối chiếu 24 khoản, tổng tăng EXP và vàng theo người
  A/B/C/D là 530/100/250/530. Không đổi Xu, túi hoặc trang bị. Giữ
  A/C/D, chỉ khởi động lại B khi chủ ý ngắt, phiên đầu sẵn sàng sau
  61,05 giây, bốn ca sau mỗi lần dưới 0,47 giây ở bước kiểm sảnh.

### CP474 — Đấu Rùa qua cầu và đồng bộ sau boss

Wine 10 VI, KR 00967. S1 combo732, player403 (CP472). Lô qa1129-.

* pen746: thua SnowBear, Pen, Seal, Turtle ở trận 4–7. Mỗi trận
  all_dead, hai khoản +30 EXP và vàng. Thử dọn sáu chim giữa sân
  Pen: hạ ID 0–4 nhưng có người bị loại. retreat751 hạ 0–3,
  anchor754 cả hai chết trước hai báo trúng, không loại quái, chốt
  thua; ba lượt dò PEN-CENTER đều BLOCKED, không tính thắng.
* bridge748: hai chiều thoát Golem trực tiếp đạt, người rời +0,
  người ở lại thua +30. Turtle cả hai còn sống, 10 lần đặt chỉ
  trúng hai sao cầu; 035/041 đặt ở x5. far753 tiến thêm tới x6:
  6 lần đặt, ID 0/1 rồi 4/5, bốn lần loại mỗi bên. 029/035/039/040
  cho thấy hai sao đỏ ở hai cầu đầu biến mất. Không đếm sao tím
  chồng lên nhau. Chưa xác nhận đợt sau hoặc thắng.
* retreat751: hai thanh máu đổi cam ở đòn 5, hạ boss đòn 10, hai
  đồng hồ reset. Sau chuyển màn, đủ 22 giao quyền mỗi bên, relay
  chuyển 2.340/2.340, không từ chối hoặc hết hạn. BOSS-GOLEM FAIL:
  trung vị 10,655%, đỉnh 27,34% trên sáu cặp ảnh. 095/096 lúc
  01:56 cùng vị trí, 097/098 đã khác rõ (đọc X11 trong 2,69 ms).
  Chưa rõ nguyên nhân. Không chấm lại bằng dịch thời gian.
* anchor754: Golem vào thẳng thua đúng (+30 mỗi người). Sau đòn đầu
  trên WarsBBR, thử khách rời rồi thử chủ rời ở ván khác. Người còn
  lại hạ boss sau chín đòn nữa, sang Golem. Cả hai tệp stage-actors
  đều có bốn mẫu (116, 115, 114, 112 giây): không vẽ lại người rời.
* Hải cẩu: bridge748 ảnh 097/099, đang mắc bóng (127 loại 17), nút
  Thoát mờ. Dừng điều khiển khi mắc, chờ xác nhận bị loại. far753
  đủ 5 lần đặt nhưng không trúng, về sảnh được. gap755 lùi lên sát
  tường mỗi lượt; 3 lần đặt, loại ID 4, cả hai máy nhận 205 nhưng
  một người bị loại. SEAL-HIT vẫn BLOCKED.
* gap755: hai chiều rời sau đòn thứ nhất đều giữ nguyên thanh máu
  WarsBBR (69 pixel xanh trước và sau khi rời, hai đòn sau còn 61
  rồi 53). Chỉ khi chủ rời mới giao quyền lại bằng mon-transfer204.
  Cả hai về sảnh, không thưởng.

### CP475 — Forest07 bốn đội và nhịp đầu của Golem

* Wine 10 VI KR 00967, combo732 + player403 (CP472), early757:
  GOLEM-SYNC BLOCKED; BOSS-GOLEM FAIL 0 → 0,9 → 2,12 → 6,8 →
  16,32 → 27,59%, 2.295/2.295 chuyển, 22 lần giao quyền mỗi máy.
  HP và đồng hồ đạt. Tách khỏi sáu cặp chấm điểm: thêm 66 cặp
  mặt nạ trực tiếp và 56 cặp qua boss trong khoảng tám giây đầu.
  Sau boss, ở mẫu 2.506 ms hai hình còn khớp. Mẫu 2.676 ms chủ
  đổi 719 ô, khách chưa đổi; 2.829 ms cả hai đã đổi. Thời điểm
  lấy mẫu gồm cả truy vấn hình học cửa sổ, không phải giờ render.
  first759.py chỉ phân tích: khi so với khách muộn một mẫu, trung
  vị trực tiếp giảm 12,91 → 3,56% (120 ms), sau boss 8,04 → 3,39%
  (140 ms), nhưng đỉnh đều tăng. Không kết luận đường truyền hay
  dịch mẫu để tính PASS.

* combo732 + player372, three758 (e37b71b7 + teams758.diff):
  khởi động bốn máy 77,23 giây; kiểm sảnh ván sau 0,40 giây.
  037 và 103: cùng B xanh dương, A đỏ, C vàng, D xanh lá trên
  Forest07. PvP thường ván 3: A, B rồi C bị loại; D thắng, các
  khoản theo slot 30/30/30/100 EXP và vàng. 054–057 khớp sổ.
  Săn thủ lĩnh ván 4: chỉ A tự loại. Trận kết thúc với cả B, C,
  D còn sống. 112–115 hiện B PERFECT, A/C/D THUA, sổ giao dịch
  100/30/30/30. Không có snapshot sau lỗi, không suy số dư.
  replay758.py dùng lại ảnh và log: bắt đúng lỗi sau một báo chết
  127 loại 19, nhận đúng ván PvP và hai ván 2v2 cũ ở fours632.
* Sau #1263, strong760 9919b6edc9c3 (Rust 58653ef2 = c1a391a2),
  cùng player372. qa762: chín ván 3–11. Hai trận cuối cùng
  bốn đội: A, B, C lần lượt bị loại. D thắng đúng lúc ở cả
  hai mode, 436–439 và 502/503/505/506 khớp 30/30/30/100.
  Hồi quy 2v2 chuyển vai, rớt chủ trước/sau chuyển và chơi tiếp
  ở PvP đạt. Tổng EXP và vàng theo A/B/C/D: 620/320/410/760.
* exit764: B thoát, D rồi C bị loại (hai mode); đảo B thoát sau
  hai người kia (Săn thủ lĩnh). Cả ba: A thắng, ba máy đều có
  170, 175, 180; tổng A/B/C/D 300/0/90/90. ledger765.py kiểm
  hai lô, 48 khoản đúng, không đổi Xu, trang bị hay túi. flags763.py:
  góc mode khác trên cả bốn máy, vùng đầu không cho thấy cờ
  phân biệt ổn định. Không khẳng định luật gốc hoặc gói 219 từ
  các ván dùng 127 loại 19. Đường 219 kiểm riêng bằng Rust.

### CP476 — Sẵn sàng, đối soát xuyên ván và Hợp sức

* Wine 10 VI KR 00967, S1 strong760 như CP475, LANBoom player372.
  next766: bốn máy, sáu ván 3–8: chủ rời 2v2 và chọn Forest12 ở
  cả hai mode; trên Forest07 thường, bốn bảng cùng thấy D hạ A
  (KILL 01) rồi cứu A ở ván sau (SAVE 01, ảnh 355–358).
  Tổng EXP và vàng A/B/C/D +460/260/250/530. Mở 60,15 giây;
  dùng lại phiên 0,38–0,44 giây. `tools.qa.rounds` đối soát riêng
  qa762, exit764, next766: 18 ván, 72 khoản khớp số dư.
* reteam769 (d8dc8791 + reteam769b.diff), player372, Forest07:
  khởi động 82,79 giây, dùng lại 0,42 giây. PvP và Săn thủ lĩnh
  đều thấy 12 nhãn Sẵn sàng từ 269 → 0 → 0 pixel vàng khi B đổi
  xanh dương → hồng → xanh dương. panels777.py kiểm lại 24 ảnh
  bằng team_panel và thứ tự 97×3 → 95×3 → 97×2 → 95×3 → 104.
  Cả hai: A/B/C lần lượt bị loại, D thắng. Tám khoản đúng,
  A/B/C/D tổng +60/60/60/200 EXP và vàng.
* Tách riêng player403, mon768. Rùa loại ID 0/1 và 4/5, Pen hai
  lượt loại trên hai máy. Seal đủ ba lần đặt mỗi máy, không trúng,
  có người bị loại (075). Golem trực tiếp: trận 6, 18 mục tiêu, hai
  bảng PERFECT và +100 EXP/vàng mỗi người. Sau boss, một người bị
  loại ở 10/18, chưa kiểm được thắng. BOSS-GOLEM: máu cam ở đòn 5,
  hạ ở 10; cả hai đồng hồ 117 → 109 → 62 → 116 → 105 giây.
  GOLEM-SYNC và BOSS-GOLEM: 22 lần giao quyền mỗi bên, relay
  4.140/4.140 và 2.597/2.597, đỉnh lệch 22,92% và 16,49%.
  Sau boss, trung vị số pixel khác 16.574 vượt 15.000. Cả hai
  BLOCKED; không phủ nhận hai lần FAIL trên gói trước.

### CP477 — Forest02/14, giờ chốt hòa và Hợp sức

* Wine 10 VI KR 00967, S1 strong760 + player372. map770, time771
  và replay788 (d8dc8791 + map770.diff). 2v2 Forest02 (327) và
  Forest14 (330) ở cả hai mode: loại đúng đội, thưởng cả bốn và về
  phòng. Khách vừa vào có thể thấy Forest07, nhưng trước khi bắt
  đầu và sau khi về, tên và hình thu nhỏ đều khớp chủ. preview783.py
  kiểm thêm Forest12 (next766); thay lần lượt 037-A và 059-C của
  PvP Forest02 bằng ảnh Forest07 đều bị bắt.
* map770 dừng hai lượt Forest14 ở bước nhận diện HUD. Cây che góc
  trên, không suy lỗi game. icon782.py đối chiếu 80 ảnh 07/12 và
  8 ảnh 14; four782 chỉ đổi vùng nhận diện mode, xem runner. Không
  dùng hai lượt bị dừng để chấm trận. time771, PvP Forest02: hai
  máy 114 → 8 → 0, chưa nhận 175 ở 00:00, DB 186 giây, hòa
  +50 EXP và vàng mỗi người. Rust trước sửa: cả hai tổ hợp mode/mã
  0/327 và 12/330 chưa có kết quả ở giây 121. replay788 Săn thủ lĩnh
  Forest14: 114/113 → 8/8 → 0/0, cũng chốt hòa sau 186 giây.
* first800.py, first801.py: sáu ván 2v2 trên Forest02/12/14 (map770,
  next766, replay788). Trên ảnh phòng đầu tiên của cả 18 khách đều
  là Forest07, tên và hình đều khớp bản đồ mặc định khi chuẩn hóa
  độ sáng lúc hiện cửa sổ. Mất 4,98–5,27 giây từ khi bấm vào phòng
  đến lệnh kế tiếp của runner (gồm chờ setup, không phải độ trễ mạng).
  Không ghi nhận sai bản đồ lúc chơi.
* Đổi S1 sang pine780 (#1267, f72180d6), giữ player372 và four782.
  new789: hai ca Forest02 đều chốt ở giây 122, mỗi luồng 196 → 175
  → 180, hai khoản +50 EXP và vàng. Cả hai báo FAIL ở nhãn đầu A:
  bảng trong suốt làm sai số toàn vùng vượt 15. Không có ảnh chụp DB
  sau ca lỗi. Đọc lại bốn nhãn và hai đồng hồ từ ảnh gốc. replay793.py
  đối chứng từng nét với các ván hòa, nhãn thắng/thua và xóa một
  điểm trên nét. Không nâng điểm hai ca bằng việc chấm lại ảnh.
  Hai ca Forest14 đạt trực tiếp (PvP 121 giây, Săn thủ lĩnh 122),
  mỗi người +50. Với dữ liệu tới hết new789, chấm lại 56 nhãn
  (bao gồm bốn mẫu), phát hiện đủ 56 vùng mất một điểm nét và
  loại 174 nhãn thua, 142 nhãn thắng. Tập âm: qa762, next766,
  reteam769, map770, replay788. Không cộng ảnh vào số trận.
  Chạy lại cả bốn ca với draw797.diff ở lô riêng, không sửa raw.
* new790: bốn ván 2v2 cùng phiên, Forest02 rồi 14; trên mỗi bản đồ
  chơi thường rồi Săn thủ lĩnh. 12/12 ảnh đầu vẫn hiện Forest07,
  từ join đến lệnh tiếp 5,04–5,57 giây. Cả bốn xem đúng bản đồ
  trước trận và sau khi về. `python3 -m tools.qa.rounds` trên lô này:
  trận 3–6, 16 khoản, mỗi người tổng +260 EXP và vàng, không đổi
  Xu, đồ và trang bị. Runner new789/790: 2468229e + joined789.diff.
* Riêng strong760 + player403, seal776: Seal loại ID 4 sau hai lần
  đặt, một 205 mỗi máy, không ai chết. Thắng sau boss, mỗi người
  +100 EXP và vàng. Cả hai tự loại ở Snow, Pen, Seal, Rùa, Golem
  và boss (trận 5–10), mỗi người +30 mỗi trận. Không coi các lượt
  đạt là bằng chứng hết lệch quái hoặc chắc chắn thắng.
* seal776 SNOW-HIT báo FAIL: giữa hai lần thao tác 6 và 7 cách
  77,67 giây, ảnh 068-A còn 76 giây nhưng 070-A còn 2. Hai máy
  nhận 175 ở 0 giây, không có DB cuối lượt. Chưa quy lỗi game.
  snow787: ID 8 trúng ở lần 4/8/12, mỗi máy 13 lượt đặt và một
  lần loại. Kiểm riêng hết giờ 114 → 7, nhận 175 sau 113,18 giây
  đo từ trong trận, cả hai thua +30 EXP và vàng.

### CP478 — So bản đồ lúc vào phòng và lúc sẵn sàng

* Wine 10 VI, KR 00967. S1 pine780, player372 như CP477.
  trio791 (4f3f2591 + trio791.diff): PvP và Săn thủ lĩnh, 2 đỏ,
  1 xanh, 1 vàng. Cả hai báo FAIL khi chờ bắt đầu. Ảnh 037-B và
  038-B: thông báo yêu cầu cân đội cắt giữa chữ “số”. Mỗi ván
  3 yêu cầu 95, không có 104, 196 hoặc 175. Client chặn trước khi
  gửi Start. BLOCKED cho hành vi đồng đội sau khi mất thủ lĩnh.
* Phát lại 10 ván 2v2 (map770, replay788, next766 và new790):
  30/30 ảnh khách đầu tiên vẫn ghi Forest07; trước Start và sau về
  phòng khớp chủ. plate816.py so nét khác 19/46/51 điểm cho các
  bản 02/12/14 so với 07. entry816.py bắt đúng cả 30 ảnh. mask817.py
  trên bản sao ảnh new790: chấp nhận ảnh đúng giảm 6% độ sáng,
  bắt đủ tám lần tráo riêng tên và bốn lần tráo riêng hình thu nhỏ.
  Các biến đổi chỉ kiểm bộ đọc ảnh, không tính thêm ván.
* redraw798: cùng pine780 và player372, runner 2468229e + draw797.diff.
  Bốn ván 3–6, Forest02 rồi 14, mỗi map PvP 121 giây và Săn thủ
  lĩnh 122 giây. Cả hai luồng nhận 196 → 175 → 180, 16/16 nhãn HÒA
  đúng trên bảng kết quả, tám khoản mỗi khoản +50 EXP và vàng.
  Không thay hai kết quả FAIL đọc nhãn của new789 ở CP477.
* S1 dash794 `a12ddb89f675` (46904a8f + quick792.diff, cây Rust
  trùng d1a84ec0), player372 `e39517a4dd1c`. gain795 và switch802
  dùng cùng runner với redraw798. Đã bỏ chờ 2/3/4 giây khi gửi
  ghế, danh sách và bản đồ cho người vào phòng mode 0/12.
  gain795: hai ván đổi đội khi ba khách đã Ready trên Forest07,
  sau đó bốn ván 2v2 trên 02/14. Cùng bốn máy, trận 3–8, 24 khoản.
  A/B/C mỗi người +320, D +460 cho cả EXP và vàng; không đổi Xu,
  đồ hoặc trang bị. Kiểm thêm qua `python3 -m tools.qa.rounds`.
* So đúng bốn ván 02/14 trên mỗi gói: từ thao tác vào đến thao tác
  kế tiếp, trung vị 5,20 giây (5,04–5,57, new790) → 1,77 giây
  (1,57–1,98, gain795). Đây là thời gian cả thao tác QA, không phải
  độ trễ mạng. Phát lại ảnh gain795 với check_map_panels mới:
  12/12 đúng tên và hình thu nhỏ ngay ảnh khách đầu tiên, khớp cả
  lúc Ready và khi về phòng. Không bảo đảm mọi khung hình giữa
  hai lần chụp, chưa kiểm lại Forest12 trên cặp gói này.
* T1 t1819: c77e9505 + quick792, team819, entry819 (diff). Lần đầu
  biên dịch chiếm gần hết 180 giây, Rust NOT TESTED. Resume cùng
  đầu vào đạt 46 bài Rust gồm gửi bản đồ ngay, chọn đội và Ready
  trong lúc tạo phòng. Linter 226 khung, dữ liệu 373 bản đồ và
  8.165 dòng Shop. Không tính vào số ca Wine.
* switch802: chọn đội sớm, 585 → 97 → ghi xong phòng, trận 3
  kết thúc +30/+100. Hai Account giữ lại, thêm hai Guest. Trận 4,
  D chạm hạ A. Trận 5, ngắt chủ B sau khi chuyển vai cho D: ba máy
  vẫn trong trận sau 10 giây; loại D mới chốt. Trận 6 ngắt B khi
  chính B là thủ lĩnh: chốt ngay cả khi C cùng đội vẫn còn.
  B vào lại đúng phòng 2 rồi 3 (kết nối 8 → 20 → 24). Mỗi lần
  về lại, hai phía thấy A giữ chủ và ô B chưa Ready; B Ready lại được.
  PvP thường trận 7: ngắt B, C vẫn chơi sau 10 giây, loại C mới
  chốt. B lại vào đúng phòng 4 (24 → 28), Ready được. Cả ba lần
  ngắt: 4/12/16 đều nhận thông báo 170-19 → 175 → 180; B +0,
  đồng đội +30, hai đối thủ +100 mỗi người. drop824.py kiểm cả
  snapshot liền nhau giữa ba ca. READY-EARLY BLOCKED: 585 ở sự
  kiện 34, setup_written ở 36, 95 ở 38, hai 110 ở 39/40 (đếm từ
  0). 281-B-ready có Ready nhưng không thử được khi đang tải.

### CP479 — Ba đội, cảnh báo và phòng Monster

* Wine 10 VI, KR 00967, cùng S1 dash794 (CP478). six810, player372
  (c77e9505 + six810.diff): hai Account A/B và bốn Guest C–F,
  139,61 giây chuẩn bị, ván sau dùng lại cả sáu (1,15 giây).
  Forest07, B/E xanh, A/D đỏ, C/F vàng. PvP trận 3, A → D → C → F
  tự loại. Mỗi máy một 196, bốn 159, một 175, một 180. Kiểm sáu
  nhãn trên từng máy, B/E mỗi người +100, A/C/D/F mỗi người +30
  cho cả EXP và vàng. Cả sáu về sảnh.
* Trận 4 Săn thủ lĩnh: mỗi máy thêm ba cặp 204/205 lúc bắt đầu.
  A bị loại, D vẫn đặt được boom (118 và sáu 159, ảnh 160–165).
  D bị loại, sau đó C bị loại thì chốt, F vẫn còn. Cùng kết quả
  và số tiền như trận 3. Chưa rõ quyền của D theo luật KR nên
  BLOCKED. Bản thử kiểm số dư trước khi dừng, không lưu after.json.
  Bản chung vẫn kiểm luồng, DB, ảnh và ghi snapshot khi BLOCKED.
* snow806, player403 (8604289e + snow806.diff). Gấu tuyết: hai máy
  nhận 20 lần đặt, loại 7/9/10 sau ba đòn riêng mỗi con. ID 8 hai
  đòn, 11 một đòn; chưa dọn hết cột, chưa kết luận đợt sau. Golem
  hạ ba con ở góc. Vào thẳng: trung vị 15.188 pixel khác, vượt
  15.000, đỉnh lệch hình 17,86%, BLOCKED. Bộ đếm trong cửa sổ:
  3.204 nhận, 3.237 chuyển, không từ chối hoặc hết hạn; không suy
  số gói đầu cuối. Sau boss: 2.187/2.187, đỉnh 11,84% đạt riêng
  lượt này. Cả hai máy đổi máu cam ở đòn 5, hạ ở 10; đồng hồ
  117 → 109 → 62 → 116 → 105 giây.
* Kiểm lại ảnh bằng preview830.py: khách B lúc mới vào
  thấy Forest07 thay cho map của A trong 4/4 lượt snow806,
  7/7 mon768 và AI-DUO của ai525. Ảnh thứ hai có khi vẫn sai.
  So riêng chữ, ảnh và số chỗ với khung chủ sau Ready, bù độ sáng
  trong lúc chuyển cảnh. Không suy lỗi chọn map trong trận.
* fit814 (c77e9505 + uneven814.diff), player813 (769c76bd).
  PVP-UNEVEN FAIL ở khởi động C: không thấy cửa sổ trong 48 giây;
  prelogin ghi mở luồng ở ms=48079 tính từ lúc chạy prelogin,
  khác mốc đo của Wine. Màn hình đen, chưa có sự kiện phòng.
  CAPTAIN-UNEVEN: 2–1–1 hiện cảnh báo 220×12 thay vì 236×25
  ở trio791, không có 104/196/175 hay thay đổi DB; cả bốn về sảnh.
  Chỉ kiểm cảnh báo VI. verify816.py đối chiếu dữ liệu VI/EN:
  tách tám thay đổi VI đã có ở c77e9505 khỏi TeamDoesntMatch.
* scope820 (c77e9505 + quick792.diff, team819.diff, entry819.diff),
  player813. Forest12 PvP và Săn thủ lĩnh, 6/6 ảnh đầu đúng cả
  chữ và hình, 1,80–1,85 giây từ Join đến lệnh sau. Forest07
  chuyển vai hai ván: KILL của D 01 → 00, bị loại ở ván sau
  chốt ngay. PvP thường D hạ A (KILL 01), còn C nên chưa chốt.
  Cứu cùng đội: D cứu A (SAVE 01, KILL 00), B/C bị loại. Đối soát
  tools.qa.rounds qua sáu trận: đủ 24 khoản, tổng EXP và vàng từng
  người 390/390/320/460 theo ID tăng dần, tiền mặt và đồ giữ nguyên.

### CP480 — Ảnh khách Monster và AI, kết quả Hợp sức

Wine 10 VI, KR 00967. S1 fast829 (d605709f + coop828.diff, mã Rust
của 3af90a65, #1272). Đối chứng dash794 của CP479.

* play832 (c77e9505 + phase823.diff), player403. So B vừa Join và
  trước Ready với A sau Ready bằng review838.py và ảnh ghép. Tách
  nét chữ, số chỗ và bù độ sáng lúc chuyển cảnh cho ảnh map. Trước
  sửa sai ngay ảnh đầu ở 12/12 lượt (CP479). Sau sửa 7/7 cặp khớp:
  AI và Đấu Quái 8 chỗ, Cánh cụt, Hải cẩu, Đấu Rùa, Tuyết và Golem
  4 chỗ. Join → Ready 1,31–1,49 giây. Không chấm đúng nội dung map
  chỉ vì hai máy cùng hình.
* Trận AI hai người đạt. Cánh cụt/Hải cẩu 10/8 giao quyền mỗi máy;
  Đấu Rùa rời bốn ô tím, không chấm thắng từ giao quyền. Gấu tuyết:
  20 lượt đặt; loại ID 7, 9, 10, 11 (ba đòn riêng mỗi con), ID 8
  chỉ nhận ở lượt 4 và 8. Ảnh 272-A còn quái đầu cột. Chưa chấm
  đợt sau. Golem vào thẳng: một lần loại trên cả hai luồng.
* Sau 10 đòn ở MonWarsBBR, hai bên đổi thanh máu chín lần, cam
  ở đòn 5. Đồng hồ 117 → 109 → 62 → 116 → 105 ở cả hai bên. Sang
  Golem: 22 giao quyền mỗi máy. Bộ đếm relay tăng cùng 2.911 nhận và
  gửi tới QUIC, không từ chối hoặc hết hạn. Không đo nhận ở đầu cuối.
  Lệch hình sáu cặp: 0 / 24,55 / 21,29 / 6,66 / 10,70 / 9,68%.
  Cặp thứ hai: hai yêu cầu X11 cách nhau 0,13 ms, có dữ liệu trong
  2,82 ms, không phải timestamp render. BLOCKED theo ngưỡng CP450.
* refit834 chạy lại PVP-UNEVEN trên dash794/player813 với cùng
  uneven814.diff: ảnh 035-B cảnh báo 220×12 như CAPTAIN-UNEVEN,
  không 104/196/175, DB không đổi, cả bốn về sảnh. Cùng fit814
  là FLAKY do lần đầu lỗi mở máy C. Không xác định nguyên nhân chỉ
  từ thời gian kết nối. Chỉ xác nhận hiển thị VI (#1270).
* group836 (d605709f + group836.diff), fast829/player813, một phiên.
  Bốn máy sẵn sàng sau 61,30 giây; dùng lại 0,42 giây, thêm E/F mất
  40,18 giây, dùng lại cả sáu mất 0,80 giây. Cả hai mode chặn 2–1–1
  đúng, không ghi trận, không đổi ví. Sau đó chơi 2–2–2 Forest07:
  trận 3 thường, trận 4 Săn thủ lĩnh. Mỗi ván đủ 36 nhãn, B/E mỗi
  người +100, bốn người còn lại +30 EXP và vàng. Snapshot sau từng
  ca trùng snapshot trước ca kế. Cả hai ván D vẫn đặt được sau khi A
  bị loại (118 → 159 trên sáu luồng). Lần này đủ after.json cả hai
  ván. Chưa xác minh quyền của D trong Săn thủ lĩnh nên vẫn BLOCKED.
* T1 t1844 (8b047704), 373 map, 8.165 dòng Shop, giới hạn chữ đạt.
  Rust lần đầu hết 180 giây lúc biên dịch, NOT TESTED. Biên dịch
  trước bằng cargo test --no-run rồi --resume cùng lô: 46 test đạt.
  Bản Rust của #1272 cũng qua fmt, Clippy và workspace (gate831).

### CP481 — Hai đường thắng và giao quyền khi rời Monster

* Wine 10 VI, fast829/player403 như CP480. win839: vào thẳng và sau
  mười đòn boss, đủ ID 4–21, 18 lần 205 rồi 175 và 180 mỗi luồng.
  Cả hai thấy PERFECT và nhận 100 EXP, 100 vàng mỗi ván. Thua do
  all_dead trên năm map đạt (+30 mỗi người). Hải cẩu có hai khoản +30
  nhưng ảnh 265-A còn boom, 266-B chỉ có một HELP, thiếu after.json:
  BLOCKED, không nối số dư qua khoảng trống.
* GOLEM-SYNC **FAIL**: sáu cặp lệch 22,24/11,84/21,40/14,39/21,32/6,10%,
  trung vị 17,855% vượt 15%. Cửa sổ lấy ảnh dài nhất 5,23 ms, không đo
  thời điểm render. Relay nhận và chuyển sang QUIC 3.174, không từ chối
  hoặc hết hạn, chưa chứng minh máy B nhận đủ. Xem align858.png.
* ice842: bốn trận 7–10, người rời nhận 0, người ở lại +30 sau khi
  thua. Trước lần đặt tiếp theo, chuyển quyền đúng luồng còn lại
  22/0 lần ở Golem và 1/0 lần ở boss (chủ/khách rời). Sau boss, 22
  thông báo đầu màn Golem tính riêng. Kiểm lại offline bằng handover860.py.
* Pen hạ 1, 3, 2, 0 trên log đòn, mỗi luồng bốn 205. Rùa hạ 1 và 4
  nhưng có người bị loại. Hải cẩu: hai 118 rồi bị loại, chưa rõ nguyên
  nhân. Snow hạ 3/5 cột giữa, chưa kiểm đợt sau. Không cộng trùng
  SNOW-COLUMN với play832. Xem giới hạn CP480.

### CP482 — Cứu thủ lĩnh, bảng vàng và rời trận sau khi hạ quái

* Wine 10 VI, fast829 như CP481, trước refactor #1275. Với player813
  trên Forest07 (fit814), save846 đạt cả bảy ca. D cứu A ở PvP và
  Săn thủ lĩnh: 127/17 → 18, rồi hai lần mắc bóng và bị loại trước
  175 đầu tiên. C bị loại trước B. D có KILL 00, SAVE 01 cả bốn máy.
  Chạm đối thủ, đổi vai thủ lĩnh, 2v2 và ngắt chủ rồi vào lại đạt.
  Đối soát chín trận, 36 khoản; EXP và vàng tăng lần lượt 690, 420,
  410, 760 theo ID 2–5. 34 ảnh, 170 ô vàng kể cả dòng người đã rời
  và tổng cá nhân khớp. group836 (CP480) kiểm thêm 84 ô trên 12 ảnh,
  không đổi trạng thái luật Săn thủ lĩnh ba đội.
* Cùng S1 với player403 và ai501, marker853 đạt sáu ca thua. Hai HELP
  trên mỗi máy trong cùng cặp ảnh, hai khoản +30 mỗi trận. Tổng +180
  mỗi người. Hải cẩu 266/187 và 277/180 điểm viền ngay cặp đầu.
  win839 thiếu ảnh vẫn giữ BLOCKED. Chưa kiểm nhánh chụp bổ sung
  bằng một lượt cần đủ bốn cặp.
* aim856: Đấu Rùa đủ ID 0, 1, 4, 5, bốn lần 205 mỗi bên, không có
  người bị loại. Gấu tuyết hạ 7, 8, 9, 11; Hải cẩu chưa trúng.
  edge854: bốn ca rời boss đạt theo bộ kiểm lúc chạy; Pen ngoài
  rìa có 205 sau khi đã mất một người, không tính đạt.
* migrate859: hai FAIL do bộ kiểm lấy ID sau Start nên truy vấn
  không thấy trận vừa chơi. Trong repeat868 lấy ID trước Start:
  khi chủ rời sau một lần loại, 21 lần chuyển quyền, góc dưới trái
  vẫn thấy hai con. Trận 3, người rời +0, người ở lại +30. Khi khách
  rời, chưa đủ bằng chứng ban đầu (đỉnh 81/81, cần ít nhất 90).
  guest873 chạy riêng hướng khách rời: đỉnh ban đầu 103/100, sau
  khi loại một con 72/72, sau khi B rời còn 73 trên A. Không giao
  lại quyền, chủ đặt được, thua +30, khách +0. Cả hai hướng đạt
  trên các lượt có đủ bằng chứng, không cộng hai DB khác nhau.

### CP483 — Forest07 và Golem sau khi tách điều khiển phòng

* Wine 10 VI trên KR 00967, S1 checked881 `32a6e109ffc7`, 6b7acf8a
  sau #1275. pvp882 (fit814, player813 `c84a77cc3c69`), bốn máy trên
  Forest07. Chủ B ngắt rồi vào lại: Săn thủ lĩnh chốt dù C còn,
  PvP chờ C bị loại. Cả hai chế độ đổi đội xóa Ready của ba khách,
  thử riêng D cứu A trước khi C rồi B bị loại. SAVE 01, KILL 00 trên
  cả bốn máy. Kiểm lại bằng tools.qa.rounds và panels865.py: sáu trận,
  24 khoản, ID 2–5 tăng lần lượt 460, 120, 180, 600 cho cả vàng và EXP.
  110 ô vàng đúng trên 22 ảnh. Chưa kiểm cờ hay hồi sinh.
* mon883 (ai501, player403 `700793f0bc10`): vào thẳng MonGolem01
  rồi qua MonWarsBBR, hạ 18 Golem mỗi lượt, cả hai thấy PERFECT,
  trận 3 và 4 mỗi người +100 EXP và +100 vàng mỗi trận. GOLEM-SYNC
  BLOCKED: lệch trung vị 12,855%, đỉnh 23,62%, 16.754 pixel khác
  ở trung vị. 135-A và 136-B cùng 01:43 nhưng quái dưới trái đi
  khác vị trí. Cửa sổ đọc X11 tối đa 4,26 ms, relay chuyển vào QUIC
  3.266/3.266. Không chấm đạt đồng bộ từ kết quả trận hay bộ đếm.
  Sau boss cũng BLOCKED: 9,38/16,22%, trung vị 15.726,5 pixel,
  cửa sổ 3,66 ms, chuyển 1.936/1.936. Cả hai thấy thanh máu đổi cam
  ở đòn 5, hạ ở đòn 10; đồng hồ giảm và đặt lại khi chuyển màn.
  BOSS-GAUGE và BOSS-CLOCK dùng cùng lượt chơi, không thêm trận thắng.
* Ngoài điểm: pulse850 trên fast829, thay companion để đo (fine316.py
  và burst221.py, như CP450). A gửi và B nhận đủ 4.141/4.141, trung vị
  3,91 ms, p95 11,97 ms, đỉnh 17,71 ms. compare302.py: 128 cặp đọc
  đồng thời lệch trung vị 14,14%, đọc B muộn một ảnh (100,6 ms)
  còn 3,36% trên 127 cặp. Đây không phải ảnh tại thời điểm render.
* Ngoài điểm: trên 9291ae5b, trace863/ab871/check880 lần lượt dùng
  step862.diff (ghi mốc), slice870.diff (thử gửi khi relay thức),
  flush879.diff (thử 5 ms). timing878.py đo từ hạn của lô 132 tới
  ghi xong, không phải thời gian qua mạng. Vào thẳng, trung vị
  38,241 → 28,955 → 4,476 ms; lệch ảnh trung vị 16,215 → 17,64 →
  14,45%. Sau boss, 48,087 → 24,368 → 5,392 ms; lệch 12,505 →
  8,435 → 10,66%. Sau 600, cả ba có 42 đầu vào 132 nhưng 38 lần
  ghi cho khách. Bốn yêu cầu cuối (ID 0–3) đều nằm **giữa** hai
  yêu cầu 202 rời trận, không phải mất bốn gói khi còn đủ hai máy.
  Chưa đủ căn cứ đổi nhịp server; giữ nguyên cả ba thử nghiệm ở local.
