# F6-04 Binary RE — `CDailyMissionMgr` (`Nhiệm Vụ Bong Bóng` & `Siêu Thị Bong Bóng`)

> Verified from `CA.exe` (KR `00967`, `IMAGE_BASE = 0x00400000`).

## 1. Toolbar Activation (`S→C 719`) & Client Unlock

- Button entry: **`(1, 8)`** → `DailyMission/BtDailyCa` / `DailyMission/BtDailyCa_Global` (`Bong bóng`) inside Group 1 (Mission popup menu alongside `(1, 10)` `N.VỤ CLAN`).
- **Nexon client kill-switch (`0x00491090` case `8` → `0x00496100`):** In `KR 00967`, `0x00496100` was hardcoded to `xor al, al` (`32 c0`, always returning `false`), hiding `BtDailyCa` even when the server sent `(1, 8, true)` in `S→C 719`. Patching 2 bytes at **`0x00496107`** (`32 c0 → b0 01`, `mov al, 1`) in `tools/f6_l10n_polish.py` restores the native `Bong bóng` toolbar button cleanly.
- Clicking `BtDailyCa` calls `CDailyMissionMgr::SendOpen` (`0x009D2C10`), sending **`C→S 759`** (`action = 0, user_idx`).
- Entering a stage triggers `0x009D2D10`, sending **`C→S 759`** (`action = 1, user_idx = 0`) for silent background sync.
  - Replying to `action = 1` with `S→C 712 sub_cmd = 1` (`0x009D39E0`, `show_ui = false`) NEVER calls `CDailyMissionDlg::DoModal()` — guaranteeing **zero popup spam** on Lobby enter or Lobby Back.

## 2. Client → Server (`C→S 759` / `0x02F7`)

| Action (`u16_le`) | VA | Payload | Meaning |
|---:|---|---|---|
| `0` | `0x009D2CAF` | `u16(0), u8(user_idx)` (`3B`) | Explicit open dialog (`BtDailyCa` click) |
| `1` | `0x009D2D2E` | `u16(1), u8(user_idx)` (`3B`) | Silent stage-enter / background sync |
| `2` | `0x009CE535` | `u16(2), u8(user_idx), u32(mission_id)` (`7B`) | Claim completed mission reward (`Nhận thưởng`) |
| `3` | `0x009CA997` | `u16(3), u8(user_idx)` (`3B`) | Midnight/day-rollover mission list refresh while open |
| `4` | `0x009DCC40` | `u16(4), u8(user_idx), u32(stock_id)` (`7B`) | Buy shop item in Tab 2 (`Siêu Thị Bong Bóng`) using DMPoint coins |

## 3. Server → Client (`S→C 712` / `0x02C8` & `S→C 713` / `0x02C9`)

Router `CDailyMissionMgr::OnRecv` at `0x009D2B80` dispatches `0x2C8` → `0x009D3420` (jump table `0x009D34B0`, `u16 sub_cmd` in `0..=5`) and `0x2C9` → `0x009D34D0`.

### `S→C 712` Jump Table (`0x009D34B0`)

| `sub_cmd` | Handler VA | Wire Layout | Client Behavior |
|---:|---|---|---|
| `0` | `0x009D3720` | `u16(0), u8(ok_open), u8(user_idx), blob32(0x18 stock_list), u32(mission_count), mission_count * stDailyMissionUserData` | Populates shop catalog & mission list; if `ok_open != 0` calls `0x009D2D80` (`CDailyMissionDlg::DoModal()`), else shows `DailyMission_MenuDisable` (`0x017336F8`). |
| `1` | `0x009D39E0` | Same payload as `sub_cmd = 0` | Silent refresh: updates in-memory catalog & mission list; only calls open-dialog `vtable+0x18c` if `ok_open != 0`. Never opens modal. |
| `2` | `0x009D3C30` | `u16(2), u8(user_idx), u32(coin_count)` | Sets user's Daily Mission coin (`DMPoint`) balance via `0x013E4C10(user_idx, coin_count)` and refreshes dialog display (`0x009CBCE0`). |
| `3` | `0x009D3CC0` | `u16(3), u8(user_idx), u32(coin_count), stDailyMissionUserData` | Claim result: updates `DMPoint` balance + updates the claimed mission row in `CDailyMissionDlg` (`0x009C9EF0`). |
| `4` | `0x009D3DE0` | `u16(4), u8(user_idx), u32(mission_count), mission_count * stDailyMissionUserData` | Day-rollover refresh: replaces mission list in open dialog (`0x009C9EA0`). |
| `5` | `0x009D3EA0` | `u16(5), u32(result_code), u8(user_idx), u32(stock_id), u32(coin_count)` | Shop buy result: updates `DMPoint`; `result_code == 5` shows `DailyMission_PurchaseSuccess` (`0x01733714`), `1` shows `DailyMission_PurchaseBag` (`0x01733758`), others format `DailyMission_PurchaseResult%02d` (`0x01733774`). |

### `stDailyMissionStock` (`0x009D4BA0`, inside `CISmartStream` `0x18`)

- `+0x04`: `u32 stock_id` (unique shop key sent back in `C→S 759 action = 4`)
- `+0x08`: `u32 sys_item_id` (passed to `FindItemInfoBySysItemId` `0x011E0E40` in `CDailyMissionStock::ctor` `0x009E01F0` to resolve localized item name, icon, category, and avatar preview)
- `+0x0C`: `str32 name`
- `+0x24`: `u32 qty` (`CDailyMissionStock + 0x70`)
- `+0x28`: `u32 period_days` (`CDailyMissionStock + 0x74`)
- `+0x2C`: `u32 cost_coins` (`CDailyMissionStock + 0x78`, getter `0x009E0550`, checked against `GetUserCoins` `0x013E4BF0` at `0x009DC823` and formatted into `DailyMission_PurchaseConfirm` at `0x009DCB50`)
- `+0x30`: `str32 desc`
- `+0x48`: `u32 sort_order`

### `stDailyMissionUserData` (`0x009D4B20`, raw `CPacket` stream)

- `+0x04`: `u32 mission_id` (sent back in `C→S 759 action = 2`)
- `+0x08`: `CPacket::ReadString` (`vtable+0x4C` → `u16` length + chunked bytes) `key_suffix` — formatted by `CDailyMissionListData::SetMission` (`0x009CDC15`) as `DailyMission_Mission_<key>` & `DailyMission_Guide_<key>` (`0x01733660`), looked up in `csysstr.ssd` (`0x0052A500`), e.g. `"Login"`, `"NormalPlay"`, `"NormalWin"`, `"ShopPurchase"`, `"FishingMinnow"`
- `+0x20`: `u8 is_rewarded` (`0` = unclaimed, `1` = claimed/dimmed blue `(4, 146, 230)` at `0x009CD905`)
- `+0x24`: `u32 progress` (`cur`, formatted as `"%d/%d"` at `0x009CDCF8`)
- `+0x28`: `u32 goal` (`max`, formatted into `%d` if guide text has `%d` at `0x009CDC8C`, and into `"%d/%d"` at `0x009CDCEF`)
- `+0x2C`: `u32 reward_coins` (`DMPoint`, formatted as `DailyMission_RewardCount` `"+%d giọt"`)
- `+0x30`: `CPacket::ReadTimestamp` (`vtable+0x80` → `0x14ED9C0`: `6 × u16 + u32` `TIMESTAMP_STRUCT`)

### `S→C 713` (`0x009D34D0`) — Toolbar Tooltip Badge

- Wire: `u32 remaining_uncompleted, u32 claimable_count` (`8B`).
- If `remaining_uncompleted > 0`: sets tooltip to `DailyMission_ToolTip_Play` (`0x017336C0`: `"Còn %d nhiệm vụ"`).
- Else if `claimable_count > 0`: sets tooltip to `DailyMission_ToolTip_Reward` (`0x017336DC`: `"Có quà để nhận"`).
