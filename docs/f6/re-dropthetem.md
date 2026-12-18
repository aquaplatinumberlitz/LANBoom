# RE Specification — F6-05: Drop The Tem (`Săn Đồ Hiếm` / `CDTTDlg` & `CDTTSeasonShopDlg`)

- **Binary Target:** `CA.exe` (`KR 00967`)
- **Opcodes:** `C→S 595` (`0x005d2a90`) / `S→C 613` (`0x005d2b10`)
- **Toolbar Button:** `GlobalUI/BtDropTheTem` — `S→C 719` group `0`, `kind 6` (`0x004910de → 0x00496110`, **natively returns `1`**, zero `.exe` patch required for main board!).
- **Slot Lock Feature Gate:** `0x005cbff0` (`IsSlotLockEnabled`) — **natively enabled** (returns `1` unless disable-flag `0x134` is set).
- **Season Shop Feature Gate:** `0x005cc030` (`IsSeasonShopEnabled`) — disabled in KR 00967 via `0x005cc037: xor al, al` (`32 c0`). Patching 2 bytes `32 c0 → b0 01` at VA `0x005cc037` (file offset `0x001cc037`) unlocks `CDTTSeasonShopDlg` (`DTT_seasonShop/*` sprites are already present in `fx.idx`!) and enables the trailing `u32 season_point` field in `S→C 613 tag 1/2` plus `tag 12` & `tag 13`.
- **Spin/Refresh Currency (`CD Boom`):** `S→C 613 tag 0` specifies `cd_sys_item_id = 700_001` (`fxstock2.ini` `2000001..2000007` → `sys_item_id = 700_001`, `Icon/ItemDTTCD`, `CD Boom`). `CDropTheTemMgr::GetCDCount(player_idx)` (`0x005d1e60`) looks up `CInventoryMgr::FindItem(player_idx, cd_sys_item_id)` (`0x011cff80`).

## Outer Envelope (`C→S 595` & `S→C 613`)

Both directions use the exact same envelope:
1. `u8 tag`
2. `CISmartStream` (`u32_le byte_len` + `raw_bytes[byte_len]`)

Inside `CISmartStream`, strings use `u32_le len + raw_bytes` (`0x014e9c10`) and timestamps use 16-byte `SQL TIMESTAMP_STRUCT` (`6 × u16 + u32`, `0x014e9a40`).

## `C→S 595` Requests (`0x005d2a90`)

| Tag | Handler / Caller | Exact `CISmartStream` Payload | Semantics |
|---:|---|---|---|
| `0` | `0x5d1468` (`0x5d49c0`) | `u8 player_idx` | Open `CDTTDlg` (server replies with `tag 0` + `tag 2` + `tag 3`) |
| `1` | `0x5d1503` (`0x5d4960`) | `u8 player_idx` | Close `CDTTDlg` |
| `2` | `0x5d199d` (`0x5d4a80`) | `u8 player_idx, u8 board_kind` (`0`=Lower, `1`=High) | Spin board (`CD` cost = `spin_cost + lock_extra_cd`) |
| `3` | `0x5d1a82` (`0x5d4a50`) | `u8 player_idx, u8 board_kind` | Refresh 8-slot board using CD (`refresh_cost`) |
| `4` | `0x5d1bc1` (`0x5d49e0`) | `u8 player_idx, u8 reward_kind, u8 reward_idx` (`0..=3`) | Claim Mileage Point Reward `reward_idx` |
| `5` | `0x5d3898` (`0x5d4ab0`) | `u8 player_idx, u8 err` | Ack to `S→C 613 tag 8` |
| `6` | `0x5d1c47` (`0x5d4980`) | `u8 player_idx, u8 board_kind, u8 slot_idx` (`0..=7`) | Toggle slot lock on `(board_kind, slot_idx)` |
| `7` | `0x5d1a82` (`0x5d4a50`) | `u8 player_idx, u8 board_kind` | PC-Room free board refresh |
| `8` | `0x5d22ce` (`0x5d49c0`) | `u8 player_idx` | Open `CDTTSeasonShopDlg` (replies `tag 12`) |
| `9` | `0x5d25e1` (`0x5d4a20`) | `u8 player_idx, u32 shop_item_uid` | Buy Season Shop item (normal tab) |
| `10` | `0x5d2909` (`0x5d4a20`) | `u8 player_idx, u32 shop_item_uid` | Buy Season Shop item (special/collection tab) |

## `S→C 613` Responses (`0x005d2b10`, jump table `0x005d2c70`)

### `tag 0` — Open DTT Response (`0x005d2cb0 → 0x0051a960`)
- `u8 player_idx`
- `u8 err_code` (`0` = OK → constructs and opens `CDTTDlg`; nonzero → shows `DropTheTem_ErrResult%02d`)
- `u32 season_id` (`this+0x0c`)
- `u32 cd_sys_item_id` (`this+0x10`, `700_001` = `CD Boom`)
- `TIMESTAMP16 end_date` (`16` bytes, `DTT_InitDate`)
- `u32 season_point` (copied to `this+0xa88[player_idx]` if `IsSeasonShopEnabled`)
- `[BoardCost; 2]` (board 0 = Lower, board 1 = High; each `4 × u32` = 16 bytes):
  - `u32 spin_cost`
  - `u32 refresh_cost`
  - `u32 pcroom_refresh_free_count_or_cost`
  - `u32 lock_extra_unit_or_reserved`

### `tag 1` / `tag 2` — Board Sync (`0x005d2fd0 → 0x0051a590`)
`tag 1` carries `1` board; `tag 2` carries `2` boards (Lower `0` + High `1`):
- `u8 player_idx`
- `u8 reset_locks_flag` (`0` = keep locks, `1` = auto-refresh reset locks)
- `u32 my_point` (player's mileage points)
- `[u32; 4] point_reward_claimed` (`0` = unclaimed, `1` = claimed)
- `N` board entries (`N = 1` for `tag 1`, `N = 2` for `tag 2`), each:
  - `u8 board_kind` (`0` = Lower, `1` = High)
  - `u32 pcroom_free_refresh_left` (`+0x234`)
  - `TIMESTAMP16 next_refresh_time` (`16` bytes)
  - `[SlotEntry; 8]` (fixed 8 slots, NO length prefix), each:
    - `u32 slot_uid` (`+0x00`)
    - `u8 is_s_item` (`+0x40`, `1` = S-rank rare border)
    - `u32 sys_item_id` (`+0x04`, resolved via `CSysItemMgr::Find` `0x011e0e40`)
    - `u32 count` (`+0x08`)
    - `u32 period_days` (`+0x0c`)
    - `str32 label` (`+0x28`)
- If `IsSeasonShopEnabled()` (`0x005cc030` returns `true`): trailing `u32 season_point`.

### `tag 3` — Mileage Point Rewards (`0x005d31d0 → 0x0051ac40`)
- `[MileageReward; 4]` (fixed 4 entries, NO length prefix), each:
  - `u32 reward_uid` (`+0x00`)
  - `u8 reward_kind` (`+0x40`)
  - `u32 required_point` (`+0x44`, e.g. `10, 30, 60, 100`)
  - `u32 sys_item_id` (`+0x04`)
  - `u32 count` (`+0x08`)
  - `u32 period_days` (`+0x0c`)
  - `str32 name` (`+0x10`)
  - `str32 desc` (`+0x28`)
  - `u32 extra` (`+0x48`)

### `tag 4` — Mileage Claim Flags Update (`0x005d3260 → 0x0051a830`)
- `u8 player_idx`
- `[u32; 4] point_reward_claimed`

### `tag 5` — Spin Result (`0x005d3690 → 0x0051ad50 → CDTTDlg::OnSpinResult 0x005c08a0`)
- `u8 player_idx`
- `u8 err_code` (`0` = OK)
- `u32 win_slot_idx` (`0..=7`)
- `u32 new_cd_count` (directly sets client's `CD Boom` inventory stack via `0x0055fd30`!)
- `bool unlocked_slot_on_win`
- Reward item:
  - `u32 item_uid` (`+0x10`)
  - `u8 is_s_item` (`+0x50`)
  - `u32 sys_item_id` (`+0x14`)
  - `u32 count` (`+0x18`)
  - `u32 period_days` (`+0x1c`)
  - `str32 name` (`+0x20`)
- `bool has_lock_update`
- `u32 new_lock_extra_cd_cost`
- `u8 board_kind`
- `u8 unlocked_slot_idx`

Server sends `tag 5` followed by `tag 1` (updated board + updated `my_point` + `season_point`) so `CDTTDlg` animates the spin, updates `CD Boom`, adds the item to client inventory via `0x011aece0`, shows `CDTTResultDlg`, and refreshes the board!

### `tag 6` — Board Refresh Result (`0x005d3710 → 0x0051ac00 → CDTTDlg::OnRefreshResult 0x005c09b0`)
- `u8 player_idx`, `u8 err_code` (`0` = OK), `u32 new_cd_count`
Followed by `tag 1` with the freshly rolled 8-slot board.

### `tag 7` — Mileage Point Reward Claim Result (`0x005d3760 → 0x0051aa80 → CDTTDlg::OnPointRewardResult 0x005c0ab0`)
- `u8 player_idx`, `u8 err_code` (`0` = OK), `u8 reward_idx` (`0..=3`)
- `u32 item_uid`, `u32 sys_item_id`, `u32 count`, `u32 period_days`, `str32 name`, `str32 desc`

### `tag 9` — Slot Lock Toggle Result (`0x005d38c0 → 0x0051a8d0 → CDTTDlg::OnLockResult 0x005c05f0`)
- `u8 player_idx`, `bool ok`, `u8 board_kind`, `u8 slot_idx`, `u8 is_locked`, `u32 total_lock_extra_cd`

### `tag 12` — Season Shop Catalog (`0x005d3a10 → 0x005d4ae0`, requires `0x005cc037` unlock)
- `u8 player_idx`, `u32 season_point`, `u8 count`
- `count` entries: `u32 shop_uid, u32 sys_item_id, u32 count, u32 period_days, str32 name, str32 desc, u32 price, u32 stock_or_limit, u8 is_special, str32 extra_desc, u8 is_owned, u8 category, u32 sort_order`

### `tag 13` — Season Shop Buy Result (`0x005d3950 → 0x0051ab40 → CDTTSeasonShopDlg::OnBuyResult 0x005cdaa0`)
- `u8 player_idx`, `u8 err_code` (`0` = OK), `u32 new_season_point`, `u32 item_uid`, `u32 sys_item_id`, `u32 count`, `u32 period_days`, `str32 name`, `str32 desc`
