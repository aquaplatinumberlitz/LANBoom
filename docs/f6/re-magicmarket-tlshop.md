# F6-03 Binary RE: MagicMarket (`CMagicMarketService`) & TLShop (`CTLShopMgr`)

Target binary: `CA.exe` (KR `00967`, flat `.image` VA, `file_offset = VA - 0x400000`).

---

## 1. MagicMarket (`Chợ Ma Thuật` — `C→S 667` / `S→C 672`)

### 1.1 Transport Framing
- **C→S `667` (`0x29b`)**: `u32_le tag + blob32(CISmartStream 0x18)` — sent by `CMagicMarketService::SendRequest667` (`0x007BC6B0`).
- **S→C `672` (`0x2a0`)**: `u32_le tag + blob32(CISmartStream 0x18)` — dispatched by `0x007BC2F1` via 18-entry jump table at `0x007BC45C` (`tag 0..=17`).

### 1.2 Client Requests (`C→S 667`)
| Tag | Purpose | Caller VA | Serializer VA | `CISmartStream` Inner Layout |
| --- | --- | --- | --- | --- |
| `0` | Open MagicMarket | `0x007B9866` | `0x007C3960` | `u8 tab_mode` (`0` = default) |
| `1` | Close MagicMarket | `0x007B992D` | — | empty |
| `2` | Disassemble (`Resolution`) | `0x007BBC90` (`<- 0x007B3E12`) | `0x007C39C0` | `u8 tab_mode, u8 count, count * (u32 sys_item_id, u32 qty, u32 item_sn)` |
| `3` | Craft (`Production`) | `0x007BBD20` (`<- 0x007AD555 <- 0x007AC106`) | `0x007C3980` | `u8 tab_mode, u32 prod_id, u32 stuff_group_id` |
| `4` | Synthesis | `0x007BBDB0` (`<- 0x007E16BB`) | `0x007C3A80` | `u8 tab_mode, u8 count, count * (u32, u32, u32, u32_bool, u32_bool, u32, u32_bool)` |

### 1.3 Server Replies (`S→C 672`, Jump Table `0x007BC45C`)

> **CRITICAL ORDERING INVARIANT:** Every catalog handler (`tag 1, 2, 3, 4, 5, 6, 14, 17`) starts with `if (this->m_pDlg != nullptr) return;` (`[this + 0x7c] != 0`). Therefore the server **MUST** transmit all catalog tables **BEFORE** `tag 0` (Open Dialog).

| Tag | Handler VA | Reader VA | Purpose | Exact `CISmartStream` Inner Layout |
| --- | --- | --- | --- | --- |
| `0` | `0x007BC780` | `0x0052D830` | Open Dialog (`CMagicMarketDlg`) | `u8 tab_mode, u8 err_code (0=OK), u8 disable_mask` (`0` = enabled, `1` = disabled: `bit0=Resolution, bit1=Production, bit2=Synthesis`; `0x04` enables Resolution + Production) |
| `1` | `0x007BCA30` | `0x0052DDF0` | `__OnUpdateResolutionMenu` (`[this+0x9c]`) | `u8 count, count * (str32 key, u32 val)` — key `"category"` (`0x019DB250`) |
| `2` | `0x007BCC60` | `0x0052DD00` | `__OnUpdateResolutionExceptList` (`[this+0xa4]`) | `u8 count, count * (str32 key, u32 val)` — keys `"period"`, `"category"`, `"itemsn"` (`0x019DB208..0x019DB238`). **MUST be non-empty** or `__UpdateAllResolutionList` (`0x007BEDA4`) returns early! |
| `3` | `0x007BDE00` | `0x0052DB00` | `__OnUpdateProductionStuffList` (`[this+0xb4]`) | `u8 count, count * (u32 stuff_group_id, u32 material_sys_item_id, u32 required_qty)` |
| `4` | `0x007BE030` | `0x0052D9D0` | `__OnUpdateProductionReward` (`[this+0xbc]`) | `u8 count, count * (u32 prod_id, u32 reward_sys_item_id, u32 reward_qty, u32 period_days)` |
| `5` | `0x007BDCA0` | `0x0052D8B0` | `__OnUpdateProductionList` (`[this+0xac]`) | `u8 count, count * (u32 prod_id, u32 stuff_group_id, u32 display_sys_item_id)` |
| `6` | `0x007BE5B0` | `0x0052E440` | `__OnUpdateSynthesisRewardProb` | `u8 count, count * (u32, u32, u32, u32)` |
| `7` | `0x007BCE90` | `0x0052DEE0` | Resolution per-item error (`MagicMarket_ErrResolutionResult`) | `u8 tab_mode, u8 err_code, u32 a, u32 b` |
| `8` | `0x007BD350` | `0x0052DF30` | Resolution total result (`CMagicMarketResolutionItemResultDlg`) | `u8 tab_mode, u8 err_code (0=OK, 4=LuckyOK), u8 count, count * (u32 reward_sys_item_id, u32 reward_qty)` |
| `9` | `0x007BDC00` | `0x0052E070` | Ticker single broadcast | `u8 flag, str32 nick, u32 a, u32 b, u32 c, u8 d` |
| `10` | `0x007BD030` | `0x0052DEE0` | Production per-item error (`MagicMarket_ErrProductionResult`) | `u8 tab_mode, u8 err_code, u32 a, u32 b` |
| `11` | `0x007BD650` | `0x0052DBD0` | Production total result (`CMagicMarketProductionItemResultDlg`) | `u8 tab_mode, u8 err_code (0=OK), u32 reward_sys_item_id, u32 reward_qty, u32 period_days, u32 reserved, str32 msg` |
| `12` | `0x007BE260` | `0x0052E070` | Ticker batch broadcast | `u32 count, count * (tag9 struct)` |
| `13` | `0x007BE320` | — | Close/refresh trigger | `u8 flag` |
| `14` | `0x007BE370` | `0x0052E220` | `__OnUpdateSynthesisExceptList` (`[this+0xc4]`) | `u8 count, count * (str32 key, u32 val)` |
| `15` | `0x007BD1D0` | `0x0052E530` | Synthesis per-item error | `u8 tab_mode, u8 err_code, u32 a, u32 b` |
| `16` | `0x007BD830` | `0x0052E580` | Synthesis total result | `u8 tab_mode, u8 err_code (0=OK), u8 count, count * (u32 reward_sys_item_id, u32 reward_qty)` |
| `17` | `0x007BE7D0` | `0x0052E310` | `__OnUpdateSynthesisPowderMenu` (`[this+0xf8]`) | `u8 count, count * (u32 powder_sys_item_id, u32 grade, u32 bonus, str32 name)` |

### 1.4 Native KR `00967` MagicMarket Tickets & Powders (`fxstock0..3.ini` + `0x007BC010`)
`CMagicMarketResolutionWnd` (`0x007B3E50 -> 0x007B9DE0 -> 0x007BC010`) resolves MagicMarket tickets via `FindItemInfoByTypeAndSubtype(type = 0x52 (82), subtype)`:
- **Resolution Ticket (`Vé phân giải`)**: `sys_item_id = 151887`, `stock_key = 1502178`, `type = 82`, `subtype = 1`, `Icon/ResolutionTicket`
- **Synthesis Ticket (`Vé hợp thành`)**: `sys_item_id = 152056`, `stock_key = 1600736`, `type = 82`, `subtype = 2`, `Icon/SynthesisTicket`
- **Protection Potion (`Bình bảo vệ`)**: `sys_item_id = 152057`, `stock_key = 1600740`, `type = 82`, `subtype = 3`, `Icon/ProtectionPotion`
- **MagicMarket White Powder (`Bột Phép Trắng`)**: `sys_item_id = 151911`, `stock_key = 1600547`, `type = 61`, `Icon/Item_MM_White`
- **MagicMarket Red Powder (`Bột Phép Đỏ`)**: `sys_item_id = 151912`, `stock_key = 1600548`, `type = 61`, `Icon/Item_MM_Red`
- **MagicMarket Gold Powder (`Bột Phép Vàng`)**: `sys_item_id = 151913`, `stock_key = 1600549`, `type = 61`, `Icon/Item_MM_Gold`

### 1.5 Live Inventory Sync Invariant
Both `OnTag8_ResTotal` (`0x007BD350`) and `OnTag11_ProdTotal` (`0x007BD650`) call `0x007BEA80` (`UpdateAllLists`) which reads `CInvenMgr` directly. Prepending a fresh `S→C 224` (`Inventory224`) right before `S→C 672` (`tag 8` / `tag 11`) ensures consumed tickets/items/powders vanish and granted powders/crafted items appear immediately in-session without requiring relogin.

---

## 2. TLShop (`Cửa Hàng Thời Gian` — `C→S 594` / `S→C 612`)

### 2.1 Framing & Critical Open Order
- **C→S `594` (`0x252`)** / **S→C `612` (`0x264`)**: `u8 tag + blob32(CISmartStream 0x18)`.
- Open (`tag 0`): Server sends `tag 6` (`tlsc.ssd` catalog) → `tag 8` (`tab 0` & `tab 1` 10-card boards, 63B inner) → `tag 0` (`30B` open, instantiates `CTLShopDlg`) → `tag 7` (winner ticker).

### 2.2 Purchase & Refresh Semantics (`0x008EBFB0` / `0x008EDA80` / `0x008EBA70`)
- **`C→S 594 tag 1` (Buy, serializer `0x008EDA80`, 18B inner)**:
  - `offset 0 (1B)`: `u8 tab_idx` (`0` = normal, `1` = PC room)
  - `offset 1 (8B)`: `u64_le refresh_sn` (decimal `YYYYMMDDHHMMSS`)
  - `offset 9 (1B)`: `u8 slot_idx` (`0..9`)
  - `offset 10 (4B)`: `u32_le tl_item_key`
  - `offset 14 (4B)`: `u32_le qty_or_flag`
  - `CTLShopDlg` (`0x008EC066`) uses **Sandglass (`Đồng hồ cát`, `sys_item_id = 151248`, `stock_key = 1501500`, `500 Lucci` in regular Shop)** as its display currency (`entry.grade` = `1/2/3` Sandglasses).
  - Server verifies the slot is NOT already sold out, atomically consumes `entry.grade` Sandglasses (`151248`) via `Store::f6_exchange_items_atomic` and grants `(entry.sys_item_id, entry.qty)`, marks the slot sold out (`sold_out = 1`), emits `S→C 612 tag 1` (`err_code = 0` + reward list), emits updated `S→C 612 tag 8` (`sold_out = 1` on that slot), and prepends `S→C 224` for instant live Bag sync.
  - Note: `TlShopCatalogEntry.badge_text` is rendered inside the post-purchase `BẢNG THÔNG BÁO` modal (`02-tlshop-bought.png`), so it carries a human-readable purchase confirmation message.
  - Re-buying a sold-out slot or buying with insufficient Lucci returns `S→C 612 tag 1` with `err_code = 1` and zero DB mutation.
- **`C→S 594 tag 2 | 5` (Refresh)**:
  - Server MUST enforce `remain_refresh > 0`. When `remain_refresh > 0`, decrement `remain_refresh`, advance `rotation`, clear sold-out bits for the new board, and emit updated `S→C 612 tag 8` + `tag 7`. When `remain_refresh == 0`, emit current unchanged board with `remain_refresh = 0` without rotating.
- **100% Free-to-Play Economy:** All default `TLShop` catalog items (including `150443` Egg Hammer, `150457` BingBing Ticket, `151887` Resolution Ticket, rods & baits) use `currency = 0` (Lucci only).
