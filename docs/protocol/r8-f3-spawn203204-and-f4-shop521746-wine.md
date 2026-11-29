# F3/F4: Wine r8 — spawn 203/204 và Shop 521/746 trên KR 00967

Lượt `r8` là bằng chứng `kr_runtime` từ `CA.exe` KR 00967 chạy Wine với bundle
`f2f3-f4-probe-r8`. Bundle build từ `7f5448aa53674a6ba59465d4f6699586ae876a8d`;
SHA-256 `kr-service` là `0867b73b238c7927830cf5e0e85a996fff99a6f6c131d8ef3e8e6c4d0fcb8804`.
Record chi tiết ở [r8-wine-probe.json](../evidence/content/r8-wine-probe.json).
Quan sát xác nhận hành vi của client trong lượt này; không suy ra authority của server KR gốc.

## Run 1: `r8-coop-spawn203204`

Cờ chính là `emit_f3_spawn_203_204=true`. `tools/kr_f3_coop_probe_report.py --check`
đạt; cả ba map đều có `namespace_exit: 0` và `scratch_removed: true`.

| Map | TCP frame | Kết quả |
|---|---:|---|
| `PopcadeB01` | 171 | Hai role A/B nhận 203 và 204, không crash/disconnect |
| `MonSnowBear07` | — | Timeout ở login lease trước khi vào phòng |
| `Zzolman01` | 170 | Hai role A/B nhận 203 và 204, không crash/disconnect |

Ở `PopcadeB01` và `Zzolman01`, sau chuỗi `121 → 197 → 196 → 153`, cả hai role
nhận `S→C 203` (`34B`, `stage=1, object=1, slot=0, class=0, raw=0`) và
`S→C 204` (`3B`, `object=1, slot=0`). Placeholder `class=0, raw=0` không làm
phát `C→S 132/180`. Đây là lần đầu r8 quan sát spawn/MonHost trên hai map;
`MonSnowBear07` chưa có dữ liệu sau lease login.

## Run 2: `f4-b1-shop521746-r8`

Cờ chính là `allow_f4_shop_521_746=true`. Lượt kết thúc sạch với
`namespace_exit: 0`, `scratch_removed: true` và marker `O13_WINE_RUN_DONE`.

Trong `CShopStageNew`, `CA.exe` live nhận được cả `C→S 521` rỗng
(`native_tls_f4_shop_521_observed` đếm 1) và `C→S 746 → S→C 746` (`4B`,
`native_tls_f4_shop_746_replied` đếm 1). Cùng segment TCP `114B` với `C→S 746`
rỗng, client còn xếp hàng `C→S 501` (`0x1F5`, thân rỗng), chạm
`native_stage_guard (opcode: 501)`, rồi phát `C→S 523` (`0x20B`, thân rỗng)
và `C→S 544` (`10B` thân).

Giới hạn: đây là quan sát runtime của bundle local; chưa xác nhận giao dịch,
catalog, MyPage dialog hoặc authority của server KR gốc.
