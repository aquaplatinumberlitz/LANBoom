# F6-10 Binary RE — Exchange (`CExchangeStage`) & MagicBookMarket (`CMagicBookMarketStage`)

Target binary: `kr-full.exe` (`KR 00967`, IDA database `kr-full.exe.i64`).
Zero `.exe` byte patches required for both systems.

---

## 1. Chợ Sách Phép (`CMagicBookMarketStage`, Stage `21` / `0x15`)

### 1.1 Feature Gate & Toolbar Entry (`0` bytes `.exe` patch)
- Gate `sub_844690()` returns `sub_456AD0() == 0` (`true` natively).
- `S→C 17` (`sub_840470` → `sub_D82020`): byte `ch[21]` (`a2 + 21` = `v6`) calls `sub_13A5BE0(v6)` on `sub_844EF0()`, which unlocks **`GlobalUI/BtMagicBookMarket`** (button ID `6023` = `0x1787`, `sub_BEF7F0`) on Lobby (Stage `11`) and Shop (Stage `14`) toolbars.
- Lobby enter config broadcasts:
  - `S→C 410` (`sub_D7B940` → `sub_11D1760`): player's MagicBook bag (`CISmartStream`: **`16-byte SYSTEMTIME`** via `sub_14E9DA0`, then `u8 player_idx`, `u32 count`, `count × MagicBookItem`).
  - `S→C 411` (`sub_D7B9C0` → `sub_13A5F00` → `sub_13A5F80`): `CISmartStream`: `u32 count`, `count × u32 allowed_price_cash` (5 or 6 price buttons in `CRegisterMagicBookDlg` @ `0x11595F0`).
  - `S→C 412` (`sub_D7BA40` → `sub_13A5C20`): `CISmartStream`: `u32 count`, `count × (u32 result_item_sys_id, u32 cat_id)`.
  - `S→C 413` (`sub_D7BAC0` → `sub_13A5FA0`): `CISmartStream`: `u32 count`, `count × u32 result_item_sys_id`.
- Dynamic toolbar allowlist: `S→C 719` `dynamic_names` must include `"GlobalUI/BtMagicMarket"` (preloaded before `S→C 17` so the book icon renders on the very first Lobby frame).
- Stage 21 background: `CMagicBookMarketStage::vtable+0x12C` (`sub_1154950` → `sub_D82410` + `vtable+0x224 = "MagicBookMarket"`) loads unencrypted JPEG (`ekey=0`) `MagicBookMarket/Stage` from `FxStage.idx`.

### 1.2 Shared Wire Structs (`CISmartStream`)
- **`MagicBookKey`** (`sub_D96EA0`):
  - `u32 mat1_item_id` (offset `+0`)
  - `u32 mat2_item_id` (offset `+4`)
  - `u32 result_item_id` (offset `+8`, rendered icon/name via `sub_11E0E40` / `sub_11E16F0`!)
  - `u8 extra` (offset `+12`)
- **`MagicBookItem`** (`sub_D96BA0`, 36 bytes in memory):
  - `MagicBookKey` (written first on wire, stored at `this + 4..17`)
  - `u32 uid` (stored at `this + 0` — sent in `C→S 609` and removed by `S→C 452`!)
  - `u8 tradable_flag` (offset `+20`: `1` = listable in `CRegisterMagicBookDlg` @ `sub_11D1390(_, _, 1)`; `0` = already owned/bound in `sub_11D12C0`)
  - `u32 level_or_qty` (offset `+24`)
  - `[u8; 8]` FILETIME (`dword_16EA510`)
- **`MagicBookListing`** (`sub_1153D60`, inside `S→C 450`/`451` `CISmartStream`):
  - `u32 listing_uid`
  - `u32 qty_or_level`
  - `u32 price_cash`
  - `CISmartStream str` `seller_name`
  - `MagicBookKey` (`mat1`, `mat2`, `result_item_id`, `extra`)

### 1.3 Opcodes
| Dir | Opcode | Handler | Wire Layout |
|---|---|---|---|
| `C→S` | `606` | `sub_D76320` | `u8 player_idx` (open Stage 21) |
| `C→S` | `504` | `sub_D76320` | `u8 flag` (aux sync) |
| `C→S` | `505` | `sub_D76320` | `u8 player_idx` (request `S→C 410` MagicBook bag) |
| `S→C` | `449` | `sub_D76FA0` | `u8 ok` (`1` → `SetStage(21)`), `str notice` |
| `C→S` | `576` | `sub_1154F50` | `u8 player_idx`, `u8 flag` (initial market load) |
| `S→C` | `450` | `sub_1155DD0` | `u8 ok=1` + `CISmartStream` (`u32 count + count × MagicBookListing`) |
| `C→S` | `607` | `sub_1150AE0` | `u16 cat_id`, `u8 page` |
| `C→S` | `608` | `sub_1150180` | `str query`, `u16 page`, `u8 flag`, `u32 id_count`, `id_count × u32 item_id` |
| `S→C` | `451` | `sub_1155EF0` | `u8 ok=1` + `CISmartStream` (`u32 count + count × MagicBookListing`) |
| `C→S` | `609` | `sub_1157F50` | `u8 player_idx`, `u32 book_uid`, `u32 price_cash` (register/sell) |
| `S→C` | `452` | `sub_D7C5C0` | `u8 player_idx`, `u8 ok=1`, `u8 remove_from_bag=1`, `u32 book_uid` |
| `C→S` | `610` | `sub_1157510` | `u32 mat1`, `u32 mat2`, `u32 result_item_id`, `u32 listing_uid` (buy) |
| `S→C` | `453` | `sub_1156010` | `u8 ok=1`, `u32 err` (`0`=success + `CISmartStream(MagicBookItem)`; `1`=AlreadyHave, `2`=Processing, `3`=PurchaseFailed) |
| `S→C` | `454` | `sub_1156590` | `u8 flag` + `CISmartStream` (`u32 count + count × (u32 result_item_id, u32 price_cash, str buyer_name)`) |

---

## 2. Phòng Giao Dịch (`CExchangeStage`, Stage `17` / `0x11`)

### 2.1 Channel & Room Entry (`0` bytes `.exe` patch)
- `CChannelSelectStage` (`sub_56BCB0` case `2`) maps channel tab index `2` natively to `channel_kind = 128` (`0x80`).
- `CLobbyStage` (`sub_DAE310`): when `sub_1220030() == 128`, installs `CExchangeLobbyStrategy` (`sub_DAE430`).
- `CExchangeLobbyStrategy::SendCreateRoom` (`C→S 81` @ `0x00DAF2E0`): `u8 room_type` (`0` = `Phòng trao đổi` / 2-seat `CExchangeStage`, `1` = `Phòng chat` / 12-seat `CChattingStage`), `str title`, `u32 char0`, `u32 char1`, `str password`, `u8 flag`.
- `S→C 86` (`sub_815740` → `sub_DAEB30`): `u8 err=0`, `u8 room_kind` (`0` → `SetStage(17)` `CExchangeStage`, `1` → `SetStage(16)` `CChattingStage`), `u16 room_session`, `u32 room_id`.
- `S→C 87` (`sub_8169C0` → `sub_DAEC80` → `sub_817820`): `u8 err=0`, `u8 room_kind` (`0` → `SetStage(17)`, `1` → `SetStage(16)`), `u16 room_session`, `u8 mode`, `u8 sel`, `u8 is_sq`.
- `CExchangeStage` does not emit `C→S 585` on entry; it emits `C→S 703`, which triggers synthesized `zero585` (`S→C 106` player avatars) + `S→C 147(1)` + `S→C 143` (`state=0` solo, `state=2` when both seats join, unlocking `TÚI ĐỒ` automatically).
- On first lock (`C→S 111 action=3`): send `S→C 145` to both, `S→C 143(state=3, WaitToConfirm)` ONLY to the locker (keeping the unlocked partner in `state=2`), and `S→C 144(PartnerReady)` to the partner. Once both lock, emit `S→C 143(state=4)` to both so `TRAO ĐỔI` activates.
- `sub_110A5C0` enforces 1P-only entry for `channel_kind == 128`.

### 2.2 Trade State Machine (`CExchangeStage::OnPacket` @ `0x10E1160`)
- **`ExchangeOffer`** (`sub_10E94B0` read / `sub_10E9580` write):
  - `u32 lucci`
  - `u8 item_count`
  - `item_count × ExchangeOfferItem` (`sub_1377790` / `sub_13778A0`):
    - `u32 item_sys_id`
    - `[u8; 16]` expire `SYSTEMTIME`
    - `u8 qty`
- **`C→S 111`** (`sub_10E5B60`):
  - `u8 action`:
    - `3`: Lock/Submit offer (followed by `ExchangeOffer`; client requires `lucci >= 10000 || item_count > 0`)
    - `2`: Cancel / Unlock (from state `3` or `4`)
    - `5`: Final Execute (from state `4`, after `CExchangeConfirmDlg` OK)
- **`S→C 143`** (`sub_10E2680`): `u8 new_state` (`0`=waiting partner, `1`=partner joined/locked, `2`=open/selecting, `3`=one locked, `4`=both locked) immediately followed by `S→C 144` body!
- **`S→C 144`** (`sub_10E26C0`): `u8 event_id` + args:
  - `1`: `ExUnlocked(str)` | `4`: `partner_ready(str)` | `5`: `ExWaitToConfirm` | `6`: `ExCanceled(str)` | `7`: `ExReset(str)` | `8`: `ExExchangePressed(str)` | `9`: `ExWaitExchange`
  - `10`: **TRADE COMPLETE** (`Offer` received by seat 0 + `Offer` received by seat 1 → opens `CExchangeResultDlg` & resets UI to state `2`)
  - `11`: `ExLeaved` | `12`: `ExJoined` | `13`: `ExResetOnError` | `14`: `ExLucciTax(str, u32 gross, u32 tax)` | `15..18`: limit/already-have/illegal-lucci/bag-full.
- **`S→C 145`** (`sub_10E3340`): `u8 seat` (`0|1`) + `ExchangeOffer` (syncs partner's offer preview).
- **`S→C 146`** (`sub_10E3380`): Refresh 2-seat avatar equip slots.
- **`S→C 147`** (`sub_10E3420`): `u8 ssn_ok` (`1` = pass).
