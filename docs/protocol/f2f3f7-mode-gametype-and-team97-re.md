# F2/F3/F7: Static PE RE — Room Component Modes, `fxdynmapinfo.ssd`, `C→S 97` Team Mapping và `CustomMap` Anchors (`KR 00967`)

Ghi nhận phân tích tĩnh (`static_re`) trên binary client `KR 00967` đã giải nén
(PE SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`)
và bảng bản đồ `fxdynmapinfo.ssd` (`84351` bytes sau giải nén `zlib`, `1090` dòng).
Record JSON chi tiết ở
[f2f3f7-mode-gametype-and-team97-re.json](../evidence/content/f2f3f7-mode-gametype-and-team97-re.json).

## 1. Component Factory `0x00EEF020` (`room_mode 0..51`)

Hàm `0x00E7FED0` gọi `0x00EEF020` tại `0x00E7FEFC` qua jump table `0x00EF03A4` để khởi tạo
component tương ứng với `room_mode` (`0..51`):

* `0`: `CDefaultComponent` (`0x1012810`)
* `1`: `CKartComponent` (`0xF09C70`), `2`: `CBulaComponent` (`0xEFB280`), `4`: `CRabbitCatchComponent` (`0xF5F730`), `5`: `CWriggleComponent` (`0xFA4FC0`)
* `6`: `CZombieComponent` (`0xFB0DE0`), `7`: `CGoldFlagComponent` (`0xFB6920`), `8`: `CCloverComponent` (`0xFB8250`)
* `10`: `CSurvivalComponent` (`0xF0AFB0`), `11`: `CHedgehogComponent` (`0xF06CD0`), `12`: `CCaptainComponent` (`0xF05ED0`), `13`: `CTimebombComponent` (`0xF0E230`)
* `14`: `CStageClearComponent` (`0xF1AD20`) — nhóm co-op stage clear (`MonGolem` `108`, `MonSnowBear` `146`, `MonSeal` `248`, `MonTurtle` `251`, `MonPen` `252`, `MonRobot` `253`)
* `15`: `CTutorialComponent`, `16`/`32`: `CAIBattleComponent`, `17`: `CRPGComponent` (`104`), `18`/`21`: `CGOSuperFighterFantastic` (`109`)
* `19`: `CZzolmanComponent` (`0xFD5A20`) — Popcade / Zzolman (`0x6FA443` kiểm tra `game_type == 0x6b` (`107`))
* `20`: `CSnowBallBonusComponent`, `22`: `CMonSeason2Component` (`0x10087B0`, `113`/`115`), `23`: `CConfusedFightComponent` (`114`)
* `26`: `CFighterOfLegendComponent`, `27`: `CIamBossComponent`, `30`/`41`: `CNpcCaptain[2]Component`, `33`: `CSnowBearComponent` (`0x6BD1E0`)
* `34`: `CLarvaComponent` (`147`), `35`: `CBonusMapLadderWinnerComponent`
* `36`: `CColoringComponent` (`0x637910`, `game_type = 149` / `0x95`)
* `37`: `CBigBattleComponent` (`151`), `38`: `CPongComponent` (`0x6A3670`), `39`: `CSonokongComponent`, `40`: `CCatchTailComponent`
* `42`: `CEscapeMazeComponent`, `43`: `CIamWriggleComponent`, `44`: `CRetroComponent`, `47`: `CGumihoComponent`, `48`: `CHamsterFarmComponent`
* `49`: `CCustomMapComponent` (`0x646BC0`), `50`: `CRepairMinibotComponent`, `51`: `CMagNestComponent`

## 2. Bộ lọc chế độ & `game_type` (`0x00E06F80`, `0x00E02F60`) và `fxdynmapinfo.ssd`

* `fxdynmapinfo.ssd` dùng header `ssi1` (`18B`) + `zlib`, giải nén thành `84351B` bắt đầu bằng `<H` (`1090` dòng).
  Mỗi dòng gồm `(b5, lstr name, lstr disp, b2, lstr s1, lstr s2, b16)`, ánh xạ vào struct bản đồ với
  `b5[4] -> [+0x4]`, `b2[0] -> [+0x28]`, `b2[1] -> [+0x29]` (`game_type`).
* `0x00E04677 -> 0x00E08560` tra cứu `room_mode` theo bộ ba `([+0x4], [+0x66], [+0x29])` nạp bởi `0x00E0B180`.
* Bộ lọc kênh/sảnh `0x00E06F80` xử lý `mode 3..16` (`case = mode - 3`, jump table `0x00E072D4`):
  * `mode 3`: `0xe062d0` (`0xe03650`, `0xe03f30`)
  * `mode 4`: `0xe06440` (`0xe03650`, `0xe03e00`)
  * `mode 5` / `10`: `0xe064b0` / `0xe06640` (`0xe061a0`, ngưỡng `0xe06860(idx, 16)`, `0xe02f60`)
  * `mode 6`: `0xe06350` (`0xe036d0`: `game_type == 0xf1` hoặc `[+0x28] == 0xc`)
  * `mode 7`: `0xe063a0` (`0xe039c0`: `game_type == 0xef` hoặc `[+0x28] == 0xd`)
  * `mode 8`: `0xe065a0` (`0xe03ac0`: `game_type == 0x89` hoặc `[+0x28] == 0x18`)
  * `mode 9`: `0xe065f0` (`0xe03b40`: `game_type == 0x9f` hoặc `[+0x28] == 0x23`)
  * `mode 11`: `0xe063f0` (`0xe03a40`: `game_type == 0x92` (`146`) hoặc `[+0x28] == 0x1d` (`29`))
  * `mode 12`: `0xe06670` (`0xe03bc0`: `game_type == 0x93` (`147`) hoặc `[+0x28] == 0x1e` (`30`), `0xe06860(..., 34)`)
  * `mode 13`: `0xe06830` (`0xe037b0`), `mode 14`: `0xe066e0` (`0xe03c40`: `0x9c`/`0x21`, `0xe06860(..., 40)`)
  * `mode 15`: `0xe067c0` (`0xe03d40`: `0x9e`/`0x22`, `0xe06860(..., 42)`), `mode 16`: `0xe06750` (`0xe03cc0`: `0xb5`/`0x27`, `0xe06860(..., 50)`)
* Hàm cổng `0x00E02F60` gộp `0x13898C0` (`game_type` in `[95, 104, 108, 113, 115, 118, 124, 131, 132, 134, 136, 146, 152, 162, 236, 237, 244, 247, 248, 249, 251, 252, 253, 254]`) và `0x1389850` (`[+0x28]` in `[1, 5, 6, 7, 12, 13, 18, 21, 22, 24, 25, 26, 29, 35, 37]`).
* Thống kê `fxdynmapinfo.ssd` của `KR 00967`: `104` RPG (`119`), `108` MonGolem (`60`), `113` MonS2Fire (`16`), `115` MonS2Sand (`11`), `146` MonSnowBear (`30`), `147` Larva (`12`), `149` Coloring (`6`), `151` Fm_BigBattle (`8`), `243` Zombie (`14`), `248` MonSeal (`65`), `251` MonTurtle (`60`), `252` MonPen (`77`), `253` MonRobot (`37`); trong khi `CAPong`, `Popcade`, `Zzolman` có `0` dòng trong `fxdynmapinfo.ssd` nên client mặc định không hiển thị nếu server không inject qua profile/table.

## 3. Root Cause `C→S 97` (`0x61`) cho `Coloring01:149` và chế độ 2 đội

* Ba điểm build gói `C→S 97` (`0x6F6CE0`, `0xD61890`, `0xDDEE30`) đều nén 1 byte qua `0x678F10(local, team) = ((local & 0xf) << 4) | (team & 0xf)`.
* Hàm ánh xạ nút chọn đội → `team_id` (`0x00DD9DA0`, gọi tại `0xDD9CF5`, `0xDD9D3E`, `0xDE405B`, `0xDE4294`):
  * Mặc định (`0xDD9F15`, jump table `0xDD9F90`): nút `0 → 0`, `1 → 3`, `2 → 5`, `3 → 6`.
  * Nhánh 2 đội đặc biệt dùng `0x1389C80` (`game_type` in `[103, 109, 112, 122, 141, 149, 154, 157, 179, 182]`, bao gồm `149` `Coloring`) khi `room_mode in {2, 3, 4}`: nút `0 → 0`, nút `!= 0 → 5` (`0xDD9E8D`).
* Khớp hoàn toàn với capture Wine `r11` (`Coloring01`, `C→S 97` `seq=112`): byte giải mã trên wire `0x5f` unmask KR `U8` (`0x5f ^ 0x5a`) cho `0x05` (`local=0, team=5`), giải thích vì sao `kr-wire` (`!matches!(team, 0 | 3)`) đã từ chối gói của Guest B ở `r11`.

## 4. `CustomMap` UI Anchors trong `CPrepareStage`

* `CustomMap/Btn_CustomMap` (`0x01768530`, xref `0x00DDC396`): ID nút `0xBBB` (`3003`), tọa độ gốc `x=0x286` (`646`), `y=0x186` (`390`) trong hệ `800x600` (tương ứng `(758, 483)` trên frame `1024x768`).
* `CustomMap/Btn_OriginalMap` (`0x01768B20`, xref `0x00DE7404`).
* Nhánh xử lý opcode CustomMap `666` (`0x29A`) ghi nhận tại `0x005A3C08` (`cmp dword ptr [ebp - 0xc], 0x29a`).
