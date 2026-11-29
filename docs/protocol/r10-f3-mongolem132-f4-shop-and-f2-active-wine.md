# F3/F4/F2: Wine r10 — Shop 744/745/505 mở màn hình Shop, F2 Active Keys và MonGolem01 C→S 132 trên KR 00967

Lượt `r10` là bằng chứng `kr_runtime` từ `CA.exe` KR 00967 chạy Wine với bundle
`f2f3-f4-probe-r10`. Bundle build từ `410862038dffb92c3a4b86e22a813bb0bd051da1`
(đã merge `PR #946`–`#949`); SHA-256 `kr-service` là
`22ce05d6d20c70e71c71a70972928d62abfdf247d365e0197a48b4f0785831b1`.
Record chi tiết ở [r10-wine-probe.json](../evidence/content/r10-wine-probe.json).
Quan sát chỉ ghi nhận hành vi runtime của client trên bundle local; không suy ra
authority hay chấp nhận giao dịch của server KR gốc.

## Run 1: `f4-b1-shop-r10-2` (B1 Shop + B4 Flag)

Cờ chính: `emit_lucci_135=true`, `emit_f4_profile_23=true`, `emit_f4_shop_20_reply=true`,
`allow_f4_shop_521_746=true`, `enable_b4_live_probe=true` trên `Tomb12`. Lượt kết thúc sạch
(`namespace_exit: 0`, `scratch_removed: true`, `O13_WINE_RUN_DONE`; hậu trận `175` cập nhật
Lucci `100` cho player 1 và `30` cho player 2).

`rust-events.jsonl` xác nhận `B` vào trọn vẹn `CShopStageNew` sau khi nối
`744 (4B)`/`745 (0B)`/`505 (1B)`/`581 (4B)` và allowlist UI `p370`:
`C→S 521` → `C→S 746` / `S→C 746 (4B)` → `C→S 501` → `C→S 523` → `C→S 544 (10B)` →
`C→S 744 (4B)` → `C→S 745 (0B)` → `C→S 505 (1B)` **không còn ngắt `errorcode=10`**.
Ảnh `s2-after-shop-B` xác nhận màn hình Shop đã mở trên client `B` với thanh Lucci `80`;
chưa có lưu lượng B4 (F5/F6/F7) trong phiên này.

## Run 2: `r10-f2-active-modes` (B2 Active Keys)

Cờ chính: `enable_f2_special_mode_authority=true` kết hợp thao tác bàn phím thật trong trận
(`right/space/down/left`) trên ba map (`row+41 = 1`):

| Map | TCP frames | Normalized events | Quan sát |
|---|---:|---:|---|
| `Coloring01` | 189 | 201 | `namespace_exit: 0`, `scratch_removed: true`; đặt bom, nổ ô và hạ `CookieA`; `C→S 142/127`, `S→C 158/159/170` |
| `CAPong01` | 180 | 194 | `namespace_exit: 0`, `scratch_removed: true`; `C→S 127`, `S→C 158/159/170` |
| `Zombie04` | 184 | 198 | `namespace_exit: 0`, `scratch_removed: true`; `C→S 142/127`, `S→C 158/159/170` |

Trong cửa sổ `25s` với `row+41 = 1`, không phát sinh `229/231/182` hay kết thúc trận `175/180`.

## Run 3: `r10-f3-mode14-g108` và đối chứng âm `mode=14, game_type=1` (B3)

* **Đối chứng âm (`mode=14, game_type=1`):** Ở lượt thử trước trên `MonGolem01`, đặt
  `room_mode=14` khi `row+41=1` làm danh sách `"Available Maps"` trống trong menu map
  (`MonSnowBear07`) và chặn cổng Start `r1-start` (`E02F60`) khi bấm Start trên `MonGolem01`,
  dù B đã Ready và nhận `S→C 110`.
* **Run 3 dương (`MonGolem01`, `room_mode=14`, `table_game_type=108`):** `177` TCP frames,
  `196` normalized events, `namespace_exit: 0`, `scratch_removed: true` và
  `tools/kr_f3_coop_probe_report.py --check` đạt. Trên màn chơi render **12 quái MiniGolem sống**
  tới `01:36`; A/B nhận `S→C 203` (`selector=26 minigolem, key=1`, `34B`) và `S→C 204` (`3B`).
  Quan trọng nhất, **Host A tự phát 9 frame `C→S 132` (`MonActionStep`) thật** (bị proxy
  quan sát giữ lại chưa forward): `1` frame `29B` lúc `128.53ms` sau `S→C 153` (`Kind0`,
  `session_or_owner=12601, object_id=1`) và `8` frame `9B` lặp mỗi ~`3.2s` (`Kind1(9)`).

## Run 4: `r10-f3-g107-selectors` (B3 đối chứng `room_mode=0, game_type=107`)

Với `table_game_type=107`, `room_mode=0` và `emit_f3_spawn_203_204=true`, cả hai map đạt
`tools/kr_f3_coop_probe_report.py --check` (`PopcadeB01`: `179` frames/`189` events; `Zzolman01`:
`179` frames/`189` events; đều `namespace_exit: 0`, `scratch_removed: true`), A/B nhận `S→C 203`
(`selector=33 zzolman, key=201`, `34B`) và `S→C 204` (`3B`) không crash, nhưng ở `room_mode=0`
không có quái render hay `C→S 132/180`.
