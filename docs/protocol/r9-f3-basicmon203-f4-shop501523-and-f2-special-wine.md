# F3/F4/F2: Wine r9 — BasicMon 203, Shop 501/523/544 và F2 special modes trên KR 00967

Lượt `r9` là bằng chứng `kr_runtime` từ `CA.exe` KR 00967 chạy Wine với bundle
`f2f3-f4-probe-r9`. Bundle build từ `8d3d2cbcb0c7d9d026aaff56e4b3e3447ff0f7f2`;
SHA-256 `kr-service` là `68ffe681ac3b2e9849acd7d4feb63a0422311892c036933561e008488613c1d5`.
Record chi tiết ở [r9-wine-probe.json](../evidence/content/r9-wine-probe.json).
Quan sát chỉ ghi nhận hành vi runtime của client trên bundle local; không suy ra
authority của server KR gốc.

## Run 1: `r9-coop-basicmon203` (B3)

Cờ chính: `emit_f3_spawn_203_204=true` với `SpawnMonsterCandidate` thật
(`stage=0, object=1, owner_slot=0, class_selector=4 CGONpcBasicMon, raw=(4,4, key=201)`).
`tools/kr_f3_coop_probe_report.py --check` đạt; cả hai map sạch:

| Map | Normalized events | Kết quả |
|---|---:|---|
| `PopcadeB01` | 185 | A/B nhận 203 (34B) và 204 (3B) không crash tới `01:47` |
| `Zzolman01` | 184 | A/B nhận 203 (34B) và 204 (3B) không crash tới `01:47` |

Payload `S→C 203` trên wire là `5aa5685aa56d0400040000000000000000000000000000000000c900000000000000`,
`S→C 204` là `a5685a` cho cả A/B, không disconnect; tuy nhiên ảnh giữa trận
chưa thấy quái render và client chưa phát `C→S 132/180`.

## Run 2: `f4-b1b4-shop501523-r9` (B1 + B4)

Cờ chính: `emit_f4_shop_20_reply=true`, `allow_f4_shop_521_746=true`,
`enable_b4_live_probe=true` trên `Tomb12`. Lượt kết thúc sạch với `namespace_exit: 0`,
`scratch_removed: true` và `O13_WINE_RUN_DONE`.

Chuỗi wire `wire-segments-B.jsonl` cho thấy `CShopStageNew` đi qua sạch
`C→S 521` (rỗng) → `C→S 746` (rỗng) → `S→C 746` (`4B`) → **`C→S 501` (rỗng) →
`C→S 523` (rỗng) → `C→S 544` (`10B`)** không ngắt kết nối, rồi chạm cụm Shop
kế tiếp **`C→S 744` (`4B`) + `C→S 745` (`0B`) + `C→S 505` (`1B`)** trước khi
ngắt (`errorcode=10`). Không phát sinh gói F5/F6/F7 nào trong phiên Shop/Tomb12 này.

## Run 3: `r9-f2-special-modes` (B2)

Cờ chính: `enable_f2_special_mode_authority=true` trên ba map `Coloring01`,
`CAPong01` (`127` TCP frame, `135` events), `Zombie04` (`127` TCP frame, `135` events).
Cả ba map đạt `namespace_exit: 0`, `scratch_removed: true`, render màn chơi tới
`01:48–01:49`, không crash/ngắt kết nối; lượt passive chưa thực hiện thao tác ván
để phát `229/231/182` hoặc `175/180`.
