# F3/F4: Wine r7 — MonHost 132 và Shop 20 trên KR 00967

Lượt `r7` là bằng chứng `kr_runtime` từ client KR `00967` chạy Wine với bundle `f2f3-f4-probe-r7`. Bundle được build từ commit `3274def81c7a5a04ee65ad47550c0312867d081b`; SHA-256 của `kr-service` là `d4872e80bfbda4f1ce48cb73e51b2ae61ae76a71399e382f7f62c926fb51d822`. Record JSON là [r7-wine-probe.json](../evidence/content/r7-wine-probe.json). Các quan sát dưới đây xác nhận hành vi của `CA.exe` trong lượt Wine này, không mở rộng thành authority của server KR gốc.

## Run 1: `r7-coop-monhost132`

Cấu hình là Co-op/PvE với `emit_f3_monhost_132=true`, `--table-game-type 107 --coop-one-team --allow-coop-single-team-start`. Ba map đều vào arena theo chuỗi `121 -> 197 -> 196 -> 153 -> S->C 132`:

| Map | TCP frame | Kết thúc |
|---|---:|---|
| `PopcadeB01` | 169 | `namespace_exit: 0`, `scratch_removed: true` |
| `MonSnowBear07` | 167 | `namespace_exit: 0`, `scratch_removed: true` |
| `Zzolman01` | 167 | `namespace_exit: 0`, `scratch_removed: true` |

Mỗi map nhận `S->C 132` hai lần cho role A và B, mỗi frame có 9 wire bytes và giải mã thành `MonActionStep132Candidate { 0, 1, Kind1(0) }`. Không có disconnect. Với `Kind1(0)` tối thiểu này, `CA.exe` chưa phát các frame client `180/203/204/205/306`; việc spawn quái và gán `MonHost` (`204`) vẫn cần trigger server ban đầu cho `r8`.

`tools/kr_f3_coop_probe_report.py --check` đạt với `cleanup_all_scratch_removed: true`. Trường sequence strict trong report vẫn báo lệch thứ tự: `[121, 153, 104, 99]` so với `[104, 121, 99, 153]`.

## Run 2: `f4-b1-shop20-r7`

Lượt dùng `emit_f4_profile_23=true`, `emit_f4_shop_20_reply=true`, `F4A_ENABLE_ECONOMY=1` trên map `Tomb12`; kết thúc sạch với `namespace_exit: 0`, `scratch_removed: true` và marker `O13_WINE_RUN_DONE`.

`S->C 20(14)` dài 79 bytes được phát qua `Stage20::encode_with_d8ca80(&[])` và **được xác nhận trên `CA.exe` live**. Role B vào và render `CShopStageNew`, sau đó lập tức phát `C->S 521` cùng `C->S 746` rồi gặp `native_stage_guard (opcode: 521)`.

`S->C 69` dài 5 bytes được phát sạch khi xử lý `C->S 69`, không disconnect. Role A vẫn ở Lobby; riêng `S->C 69` không mở `CMyPageDialog`.

## Giới hạn và bước tiếp

Run 1 xác nhận đường giao `132` tới hai role và giữ các frame phản hồi gameplay chưa quan sát ở trạng thái chưa đo. Run 2 xác nhận entry Shop live và guard kế tiếp, nhưng chưa xác nhận giao dịch, catalog, MyPage dialog hay authority gốc. Trigger spawn ban đầu cho `r8` và các frame còn thiếu là bước tiếp theo.
