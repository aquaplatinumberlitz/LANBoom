# F6-11 Binary RE — Minigames (`LuckyCard`, `CAMarble`, `Bingo`)

Target binary: `kr-full.exe` (`KR 00967`, IDA database `kr-full.exe.i64`).
Zero `.exe` byte patches required for all three systems.

---

## 1. `LuckyCard` — Thẻ May Mắn Sau Trận (`CLuckyCardSelectDlg<CLuckyCardITE>`)

### 1.1 Gate & Lifecycle (`0` bytes `.exe` patch)
- Gate `sub_E8E9B0()` returns `sub_456AD0() == 0` (`true` natively).
- Constructed in `CGameStage::OnEnter` (`sub_E56B60` @ `0xE574A7` -> `sub_E8C540`, stored at `CGameStage + 28400`).
- All 5 UI sprites exist in `KR 00967` (`FxContents.idx` `LuckyCard/*` and `FxDesktop.idx` `Quest/LuckyCard_*`) and native Vietnamese versions exist in `vn-116/fx.idx`.

### 1.2 Opcodes
| Dir | Opcode | Handler | Wire Layout |
|---|---|---|---|
| `S→C` | `584` (`0x248`) | `sub_E5D3A0` (`548 + 36`) → `sub_E853D0` | `u8 player_idx`, `u8 card_count (3)`, `card_count × (u16 reward_type, u32 item_sys_id, u32 qty_or_amount, u32 period_or_extra)` |
| `C→S` | `216` (`0xD8`) | `sub_E91E90` / `sub_E91F50` | `u8 player_idx`, `u8 card_idx (0..2)` |

### 1.3 `reward_type` Switch (`sub_E8F0E0`)
- `1`: Lucci (`LuckyCard_ReceiveLucci`, `qty_or_amount = lucci`, requires valid `item_sys_id` in `sub_11E0E40`, e.g., `1` or `50001`).
- `2`: Count Item (`LuckyCard_ReceiveCountItem`, `item_sys_id`, `qty_or_amount = qty`).
- `3`: Period Item (`LuckyCard_ReceivePeriodItem`, `item_sys_id`, `period_or_extra = days`).
- `4`: Exp (`LuckyCard_ReceiveExp`, `qty_or_amount = exp`).
- `7`: Permanent/Skill Item (`period_or_extra == 99999 | 100000`).
- `11`: Star/Avatar LuckyBean (`item_sys_id == 151821 | 152111`).

When `S→C 584` arrives during a match (e.g., right before/with `S→C 175`), `CGameStage + 28404` is set to `1`. When the match result banner completes (`sub_E78AF0`), the client automatically displays `CLuckyCardSelectDlg` (5-second countdown); clicking any of the 3 cards (or timeout auto-pick) sends `C→S 216`.

---

## 2. `CAMarble` — Cờ Tỷ Phú Boom (`CCAMarbleGameDlg`)

### 2.1 Gate, Lobby Button & Quest State Transport (`0` bytes `.exe` patch)
- Gate `sub_844720()` returns `sub_456AD0() == 0` (`true` natively).
- `CGlobalUI::sub_BE9EA0`: in Lobby (Stage `11`), checks `sub_12450A0("CAMarble2.luc") > 0 || sub_12450A0("CAMarble3.luc") > 0`. When active in the player's `S→C 273` quest list, it creates toolbar button **`6037`** (`Quest/Marble_GlobalBar_Bt.bmp`).
- `sub_D7FF40` (runs automatically when `S→C 273`/`274`/`276` updates quests) reads the 5 `u32` quest params of `"CAMarble2.luc"` (board `0`), `"CAMarble3.luc"` (board `1`), or `"CAMarble4.luc"` (board `2`) into `sub_1246570(player_idx)`:
  - `param[0]` (`v25[1]`): `last_dice_roll` (`1..6`)
  - `param[1]` (`v25[2]`): `lap_count * 100 + tile_pos` (`tile_pos` in `0..22`, `22` board tiles)
  - `param[2]` (`v25[3]`): `reward_flags` bitmask
  - `param[3]` (`v25[4]`): `dice_left` (remaining dice)
  - `param[4]` (`v25[5]`): `stars_and_extra` (clamped `0..999`)

### 2.2 Opcodes & UI Buttons (`CCAMarbleGameDlg` @ `sub_C473D0` / `sub_C481F0`)
| Dir | Opcode | Handler | Wire Layout |
|---|---|---|---|
| `C→S` | `733` (`0x2DD`) | `sub_C4A230` | `u8 board_id`, `u8 action`, `u8 player_idx` |
| `S→C` | `273` / `274` | `sub_D7FF40` | Standard Quest list/update carrying `"CAMarble2.luc"` 5×`u32` state |

- `action = 0` (Button `8000` @ `(580, 327)`): Roll Dice (`sub_C497B0`).
- `action = 1` (Sent on dialog open @ `0xC47C82`): Sync current board state.
- `action = 2` (Button `8002` @ `(135, 338)`): Claim Milestone Reward 1.
- `action = 3` (Button `8003` @ `(230, 338)`): Claim Milestone Reward 2.
- `action = 4` (Button `8004` @ `(258, 341)` on board 3): Claim Milestone Reward 3.
- Button `8001` @ `(752, 557)`: Exit `CCAMarbleGameDlg`.
- All 22 board tile coordinates are hardcoded in `sub_C473D0` (`tile 1=(109,129)` clockwise around oval to `tile 22=(43,181)`). Because Nexon removed `Quest/Marble_*` WDA images from `KR 00967`, `tools/f6_l10n_polish.py` packs crisp Vietnamese `Quest/Marble_*` sprites aligned to these exact coordinates.

---

## 3. `Bingo` — Bảng Thưởng Bingo (`CBingGoRewarDlgImgBack`)

### 3.1 Native Client Dialog (`0` bytes `.exe` patch)
- All 3 native sprites are shipped in `KR 00967` `fx.idx` (and `vn-116/fx.idx`):
  - `Dialog/DlgBinGoRewardPopup`
  - `Dialog/DlgBinGoRewardNumber`
  - `Dialog/DlgBinGoRewardBtOk`
- Master dispatcher `sub_D68C90` routes **`S→C 32`** (`case 32` → `vtable+240`) to `CLobbyStage::sub_DA4840` and `CRoomStage::sub_82E1E0`.
- Sub-case **`kind == 16`** opens `CBingGoRewarDlgImgBack` (`sub_C23A20` + `sub_C242E0`):
  - `u8 kind = 16`
  - `u32 bingo_num` (displayed via `DlgBinGoRewardNumber`)
  - `str title_text` (`a5`)
  - `str desc_text` (`a6`)
  - `u32 reward_item_1`, `u32 reward_item_2`, `u32 reward_item_3` (each `> 0` renders its item icon inside the popup!)
- Server persists a real 5×5 Bingo board per player (`f6_bingo_state`: `drawn_mask` 25-bit, `completed_lines_mask` 12-bit, `draws_left`, `total_bingos`), triggered via `/bingo` in Lobby or match completion, granting real Lucci/Item rewards atomically in SQLite.
