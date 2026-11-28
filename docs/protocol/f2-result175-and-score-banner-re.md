# P299 — B2: S→C 175 result screen và S→C 180 return branches

## Phạm vi và nguồn

Lượt này đọc tĩnh IDA trên build KR `00967`, image base `0x400000`, IDB SHA-256
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`. Bản sao IDB được mở
headless trong scratch `/tmp/ida-p299/kr-full.exe.i64` và không ghi IDB nguồn. Đây là
`kr_static/confirmed`; không chạy client và không dùng capture mới.

Đã đối chiếu [P277/#852](f2-bula-kart-baseball-win-rules-re.md), [P228/#810](f2-bula-tail-and-mode-wire-re.md),
[P272](f2-f3-room-mode-setter-and-team-ui-re.md), [P264](f2-f3-create-room-mode-wire-re.md),
[F3 anchor](f3-pve-start121-and-spawn-re.md) và các trường 175 trong
[live-results](life-results.md#f4a-w8-exp-and-175-fields). Không tìm thấy file riêng mang tên
`f2-core-modes-win-rules-re.md`/`p290`; các nhãn mode dùng ở đây chỉ là đối chiếu #852 và
bảng `GameType`, không phải contract wire.

## S→C 175: đường đọc và kết quả UI

`CGameStage::OnPacket` tại `0xE5D3A0` dùng bảng nhảy `0xE5D409`; case wire `175` nằm tại
`0xE5D67F..0xE5D686` và gọi `sub_E5F610(this, reader)` (`0xE5F610`). Handler:

1. Gọi `sub_E7EAA0`, yêu cầu stage context `this[6921]`, đọc blob qua `reader.vtable+92`,
   rồi `sub_E3EB20` giải lớp bao và lấy result context `v247`.
2. Với từng participant active (`sub_E40170(i)` và state `== 1`), cập nhật các trường
   result/profile của client qua các consumer `0x13E2380`, `0x13E2440`, `0x13E25A0`,
   `0x13E2600`, `0x13E4740`, `0x13E4790`, `0x13E4C40/70/A0`, `0x13E4E00/30` và
   UI projection `0xD2D6B0..0xD2F440`. Các offset hàng được đọc tĩnh gồm `+36,+40,+52,+56,
   +72,+84,+88,+96..+98,+112,+116,+132,+140,+160`; đây là layout client của row/context,
   không phải suy diễn layout wire mới. Bốn trường tiến độ hậu trận `Raw +43/+45/+47/+49`
   và việc `+47` chiếu vào `UserSimpleInfo +0x58` đã được pin ở Wave 8a; phần trăm HUD
   `+0x208` vẫn thuộc S→C 291.
3. Nhánh loại mode dùng `*(_DWORD *)(sub_E40150(v247)+8)` và đã được đọc hết trong
   pseudocode:

| Giá trị category tại context `+8` | Nhánh tĩnh trong 175 | Hiệu ứng quan sát được |
|---:|---|---|
| `0` | Nhánh đầu; cũng được mở bởi feature guard `sub_7036F0` + `E44F20` (category `4`) hoặc `sub_7A0130` + `E46EC0` (category `6`) | Duyệt danh sách callback `vtable+40` |
| `1` | Nhánh riêng | Duyệt callback `vtable+40` |
| `2` | Chỉ khi `sub_703830` cho phép | Duyệt callback `vtable+40` |
| `3` | Nhánh riêng | Duyệt callback `vtable+40` |
| `5` | Nhánh riêng | Duyệt callback `vtable+40` |
| khác | Fallback | `sub_E3EB40` cleanup |

   Đây là category nội bộ của stage, không phải mã wire và không có so sánh chuỗi
   `Zombie`, `Coloring`, `Popcade`, `Mon*`, `Baseball`, `Kart`, `Bula` hay `CAPong` trong
   thân `E5F610`.
4. Outcome ban đầu lấy từ `sub_E401B0(v247)+156`. Khi feature `sub_13E3C20(4)` bật,
   `sub_1243C00(...)` đọc game type tại field `+143`: type `14` hoặc `17` cho outcome `2`
   nếu bộ đếm `+148 < 1`, ngược lại `0`; các type khác cho outcome `3` nếu `+148 < 1`,
   ngược lại `0`. Đây là nhánh client static, không chứng minh server chấm thắng/thua.
5. Bonus `v237` mặc định bằng `0`; nếu feature `sub_60F8D0` tắt, game type `16` và
   outcome không phải `3/4` thì đặt `55`. Nếu result context `+20` khác `0`, giá trị được
   thay bằng `+20 / 30`. `sub_E15170(v239,v237)` lưu outcome/bonus và kích hoạt result UI;
   các player callback sau đó đặt state, điểm hiển thị hoặc cleanup theo outcome.
6. Score/banner branch sau `E15170`:
   - category `4`: hai team slot từ `sub_E46E90(0/1)`, cập nhật `sub_E46140`; nếu object
     score component hợp lệ, lấy bốn giá trị qua object `+1412` và gọi `sub_E45F60`.
   - category `6`: tương tự qua `sub_E47740`, `sub_E48020`, `sub_E47E40`.
   - category `1`: switch không ghi team score.
   - category khác: duyệt participant qua `sub_E12FC0`, gọi `sub_E404F0`; nếu score object
     không có thì fallback `sub_E41290`.

Các nhãn `WinDrawLose`, `Game/Draw`, `ResultTeamZombie`, `ZombieLucciBonusMsg`,
`Game/Coloring_Result*`, `MissionPong/ScoreBoard`, `Game/WriggleResultScore*` và các
asset Baseball/Kart/Bula/CAPong chỉ là string/RTTI tĩnh. Chúng không nối được trực tiếp
vào một nhánh mode trong `E5F610`.

## Kiểm tra từng họ mode được yêu cầu

| Họ | Dấu tĩnh đã thấy | Kết luận về 175 |
|---|---|---|
| `Zombie` | `CZombieComponent`/`CGOGameResultZombie`, asset `ResultTeamZombie`, `ZombieLucciBonusMsg` | Có consumer/result asset; không có mode-name branch hay công thức thắng/bonus riêng trong reader. `unknown` authority. |
| `Coloring` | `CColoringComponent`, tile/bar/result assets | Đi qua category callback/score generic; không chứng minh thanh màu là score wire của 175. `unknown`. |
| `Popcade` | asset `Popcade_*`; candidate UI mode `19` từ #852 | Không có nhánh `19` trong 175; category và score route cần capture. `unknown`. |
| `Mon*` PvE clear/fail | `CStageClearComponent` (`0xF1AD20`), `CMonSeason2Component` (`0x10087B0`), stage-script paths | 175 đọc result chung; không thấy clear/fail decision của quái trong reader. S→C 196–198 và component/script có thể chuẩn bị state nhưng authority/điều kiện clear vẫn `unknown`. |
| `Baseball` | asset mission/baseball và object consumer từ #852 | Không có home-run/base/score branch trong 175. `unknown` pending `wine-f2f3-r5+`. |
| `Kart` | `CKartComponent`, lap/tire/gas static từ #852 | Không có checkpoint/lap/finish branch trong 175; score route chỉ category generic. `unknown`. |
| `Bula` | `CBulaComponent`, `CGOBula`, display/context từ #852 | Không có ownership/capture/score branch trong 175. `unknown`. |
| `CAPong` | `CPongComponent`, event `184/208`, score assets | Không có ball/goal/score reader trong 175. `unknown`; r4 còn dừng trước room setup. |

## S→C 180: return và reset

Dispatcher case `180` tại `0xE5D610` trước hết gọi `sub_1220550()`:

- Nếu trả khác `0`, gọi `sub_E72490(this, 0, 0)`. Nhánh này gọi `sub_E84FF0`, đặt stage state
  qua `sub_123F820(1)`, phát UI code `20` hoặc `11`, reset transition state tại
  `this+0x6B38` (`sub_55FD30`, `sub_54EAF0`, `sub_D1C930`), và nếu `sub_845050` cho phép
  thì mở party/stage bằng `sub_846D20`. Đây là nhánh return/next-stage đặc biệt.
- Nếu trả `0`, lấy vtable stage `+0x2D8` rồi gọi bằng reader; instance thường là
  `sub_E64950`. Trong wrapper này, packet control có policy ở `+1`; **byte `+2` là cờ có
  mode**. Chỉ trên nhánh return thường khi `+2 != 0`, reader đọc `u32` tại `+3` và setter
  `sub_E64BC7 → sub_1243BE0` ghi mode hiện hành. Body control dài 3 byte có `+2 == 0`, nên
  không ghi mode (đã pin ở P272).
- `E64950` sau gate quit/feature (`795960`, `7036F0`, `7A0130`, `E88560`) reset packed
  participant state: mỗi slot mask `0xFFE3`, `sub_1241250(i,-1)`, `sub_1241730(i,-1)`,
  `sub_1241850(i,-1)`, `sub_1248160(i,0)`. Khi reader còn roster, nó đọc các trường slot
  qua vtable `+60/+64/+68/+88/+92`, cập nhật `sub_1240A20`, `sub_1244180`, `sub_1243030`,
  dựng lại entity/accessory blob và gọi `sub_E87C60` để refresh stage/room collections.
  Cuối đường, các UI code `11/12/23` được chọn theo gate và roster state.

Do đó 180 là lệnh rời phòng/chuyển stage và reset scoreboard phía client; nó không chấm lại
kết quả. `+2/+3` chỉ điều khiển việc áp mode khi server gửi cờ tương ứng.

## Phân tách authority và phép đo tiếp

`E5F610`, `E64950`, category switch, field offsets, callback targets và reset hooks là
`kr_static/confirmed`. Wire payload đầy đủ, mapping category→mode family, server-authoritative
winner/loss/draw, EXP/Lucci/bonus formula, Baseball/Kart/Bula/CAPong objective và Mon* clear/fail
remain `unknown`. Không nâng các nhánh UI/RTTI/string thành luật server. Cần `wine-f2f3-r5+`
hai client cho từng family, capture raw 175/180, cursor/error, category `+8`, game type `+143`,
score callbacks và state trước/sau return; giữ raw/capture cục bộ và dọn bản sao sau lượt.
