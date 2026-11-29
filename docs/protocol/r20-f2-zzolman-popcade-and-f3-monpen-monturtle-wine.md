# F2/F3: Wine r20 — `Zzolman01:107`, `PopcadeB01`/`C01:107` (14 Họ F2 Sống) & F3 PvE `MonPen01:252`, `MonTurtle01:251` (`KR 00967`)

Lượt `r20` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r19` (`git_head`: `1b6b32930d9cf565fb058c627be21f2af7b9da74`,
đã merge `PR #973`–`#974`; SHA-256 `kr-service`:
`79d0f9dd3f1b503c31a7df0fa9c2faac7040d13f791257099a2520ac6b138dc7`), xác minh sống toàn bộ 3 map co-op 1 đội F2 sẵn sàng địa hình và mở rộng B3 F3 PvE sang 2 họ quái mới.
Record JSON ở [r20-wine-probe.json](../evidence/content/r20-wine-probe.json).

---

## Run 1–3: F2 Co-op 1 Đội (`room_mode=0`, `--table-game-type 107 --allow-coop-single-team-start --coop-one-team`)

Cờ chung: `--adapter f2f3-probe-r1 --table-game-type 107 --allow-coop-single-team-start --coop-one-team --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.

| Run ID | Map | TCP / Norm | `S→C 121` | `159`/`158` | `170` | Cleanup | Kết quả |
| --- | --- | ---: | ---: | ---: | ---: | --- | --- |
| `r20-f2-zzolman01-g107` | `Zzolman01` | `238` / `252` | `127B` | `4` / `4` | `7` / `7` | `exit=0`, `scratch=true` | **PASS — Họ F2 thứ 13** (kèm `142`×3) |
| `r20-f2-popcadeb01-g107` | `PopcadeB01` | `220` / `232` | `128B` | `4` / `4` | `2` / `2` | `exit=0`, `scratch=true` | **PASS — Họ F2 thứ 14 (`Popcade`)** |
| `r20-f2-popcadec01-g107` | `PopcadeC01` | `223` / `235` | `128B` | `4` / `4` | `2` / `2` | `exit=0`, `scratch=true` | **PASS (`PopcadeC`)** |

* Toàn bộ cả 3 lượt cùng đội `[A]` Đỏ vượt `CheckStart → C→S 104 → S→C 121` và giao tranh sống tới `TIMER 01:28` (`r1-arena-A`, `r1-mid-A`, `r1-end-A`), **`0` opcode lạ bị giữ** và **`0` ngắt**.
* Nâng tổng số họ F2 đã xác minh sống lên **14 họ** (`15` map biến thể): `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`, `RescueET`, `Hamster`, `SnowyFields`, `SuperFighter`, `CAPong`, `CAhero`, `Zzolman`, `Popcade` (`PopcadeB01` & `PopcadeC01`).

---

## Run 4–5: B3 F3 PvE (`room_mode=14`, `--emit-f3-spawn-203-204 --pass-c2s-132`)

1. **`r20-f3-monpen01-g252` (`MonPen01`, `table_game_type=252`):**
   * `265` TCP frames (`277` normalized events), `namespace_exit: 0`, `scratch_removed: true`.
   * Vào sân `104 → 121` (`126B`), `S→C 203` (`34B`) & `S→C 204` (`3B`), bầy chim cánh cụt hải tặc hiển thị sống trên đảo băng (`r1-arena-A`, `r1-mid-A`, `r1-end-A`), **`132` relay `6` lần/client**, `159/158`×4, `170` (`4` A / `8` B), `142`×8, **`0` opcode lạ bị giữ** và **`0` ngắt**.
2. **`r20-f3-monturtle01-g251` (`MonTurtle01`, `table_game_type=251`):**
   * `270` TCP frames (`284` normalized events), `namespace_exit: 0`, `scratch_removed: true`.
   * Vào sân `104 → 121` (`129B`), `S→C 203` (`34B`) & `S→C 204` (`3B`), dàn quái `MonTurtle` băng qua cầu gỗ (`r1-arena-A`, `r1-mid-A`, `r1-end-A` tới `TIMER 01:28`), **`132` relay `13` lần/client**, `159/158`×4, `170` (`4` A / `7` B), `142`×6, **`0` opcode lạ bị giữ** và **`0` ngắt**.
* Nâng số map B3 F3 PvE sống qua giao tranh `25s` lên **4 họ quái**: `MonGolem01:108`, `MonSnowBear07:146`, `MonPen01:252`, `MonTurtle01:251`.
