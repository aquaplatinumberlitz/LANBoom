# BoomServer admin guide

**English** · [Tiếng Việt](admin.vi.md) · [한국어](admin.ko.md)

This guide is for **owners of a self-hosted server** (BoomServer, `SV-…` invite). Private rooms (`PR-…` / `LAN-…`) have no admin: everyone in a room already has 100% of characters, Pets, outfits and the Shop unlocked.

The admin web page is in Vietnamese. Its labels are quoted below as they appear, with the English meaning in parentheses where the label has none.

## Open the GM Admin page

Every BoomServer includes a **GM Admin** page that opens in a browser. It only listens on the server machine itself (`127.0.0.1`), so nobody else can reach it.

- **Windows & Linux desktop (`BoomServer`):** while the server is running, click **GM Admin** in the BoomServer window. The browser opens and signs in automatically.
- **Linux headless (`systemd`):** run `sudo -u boom-server boom-server admin-url` to get a link like `http://127.0.0.1:<port>/admin#token=…`. If the server is on a VPS, open an SSH tunnel from your computer, then open that link in your browser:

  ```sh
  ssh -L <port>:127.0.0.1:<port> operator@example.invalid
  ```

- **Linux (Docker):** get the link with `docker compose -f deploy/compose.yaml exec boom /opt/boom/bin/boom-server admin-url`.

The link contains the admin token: anyone who has it has full control of the server, so **never share it**. If the page asks for a token, paste the 64-character code from the `admin.token` file in the server's data folder (BoomServer window: **Settings → Open data folder**; Linux `systemd`: `/var/lib/boom-server`). **Đổi Token** (Change token) signs in with a different token.

The top bar has an **Actor** box (who is acting, `owner` by default) and a **Lý do (Reason)** box. Every change to data **requires a reason** and is recorded in the **Nhật ký (Audit Log)**.

## Admin page tabs

| Tab | Use it to |
|---|---|
| **1. Người chơi (Users)** | Find players, create accounts, grant or revoke GM, disable accounts, kick, rename, reset passwords, view match history |
| **2. Kho đồ, Lucci & Xu** (Inventory, Lucci & XU) | View inventory and ledgers, add or remove Gold (Lucci) and XU (Cash), give items |
| **3. Sự kiện & LiveOps** (Events & LiveOps) | Live Unlock All 100% toggle, create and manage Voucher / Gift Coupon codes, grant event rewards, upgrade items, erase records |
| **4. Kiểm duyệt & Bang hội** (Moderation & Guilds) | Timed chat mutes, the chat abuse log, create, edit and disband guilds |
| **5. Phòng chơi (Rooms)** | View and close open rooms |
| **6. Nhật ký (Audit Log)** | Review who did what, when and why |
| **7. Giá Shop & Khuyến mãi** (Shop Pricing & Sales) | Override prices and switch **Gold ↔ XU** across 8,165 Shop items, schedule timed `%` sales, and manage **Time Shop** Flash Sales |

Most actions need a **Player ID**. In tab **1**, type a login, display name or ID and click **Tìm kiếm / Làm mới** (Search / Refresh). Select the player, then click **Mở Kho đồ, Lucci & Xu** (Open Inventory, Lucci & XU) to jump to tab 2 with the Player ID filled in.

## Give rewards to players

| To give | On the GM Admin page | In game chat (GM account) |
|---|---|---|
| **Gold (Lucci)** | Tab 2 → **Cộng / Trừ Lucci** → **Thực hiện Lucci** | `/gm grant <name> lucci <amount>` |
| **XU (Cash)** | Tab 2 → **Cộng / Trừ Xu / Cash** → **Thực hiện Xu (Cash)** | `/gm grant <name> xu <amount>` (or `cash`) |
| **Items, characters, Pets, outfits** | Tab 2 → **Tặng Vật phẩm** → **Tặng vật phẩm** | `/gm grant <name> <SKU> [quantity]` |
| **Voucher** | Tab 3 → **Tạo & Quản lý Mã Voucher / Giftcode** → **Tạo Voucher mới** | `/gm voucher create <code> <lucci> <xu> [SKU[:qty] ...]` |

**Gold and XU:** enter the Player ID, type the amount and click the apply button. A positive amount adds, a negative amount removes. XU buys the XU-priced Shop items (the original game's Cash items). LANBoom has no real-money top-up: players only get XU from an admin or from a coupon.

**Items:**

1. Pick an item from **Chọn nhanh từ Shop Catalog** (Quick pick from Shop Catalog), or type its code in **SKU ID**.
2. Choose **Số lượng** (Quantity) and **Loại hạn dùng (Grant Kind)**:
   - **Vĩnh viễn** (permanent): the item never expires.
   - **Cộng dồn** (stackable): consumables, with a **Max Stack** limit.
   - **Có thời hạn** (timed): set **Thời hạn (giây)** (duration in seconds), for example `604800` for 7 days.
3. Click **Tặng vật phẩm** (Give item). The item appears in the player's bag at once; if not, they reopen the Shop or sign in again.

**Idempotency Key** can stay empty. The page generates one so that a double click still gives the reward only once.

## Vouchers (Gift Coupons)

Players enter codes with the **ENTER EVENT COUPON** button in the Shop. Each account can use each code once, and codes are not case-sensitive.

**Built-in codes on every server:**

| Code | Reward |
|---|---|
| `BOOMWELCOME` | 50,000 Lucci + 2 items |
| `BOOMVIP` | 100,000 Lucci + 2 VIP items |
| `N7BOOM2026` | 77,000 Lucci + a Pet and items |

**Create a new code:**

1. Open tab **3. Sự kiện & LiveOps** → **Tạo & Quản lý Mã Voucher / Giftcode (Event Coupon)**.
2. Set the **Mã Voucher** (`A-Z`, `0-9`, `-`, `_`, for example `NEWYEAR2027`) or click **🎲 Sinh mã ngẫu nhiên** (Generate random code).
3. Choose the rewards: **Vàng (Lucci) thưởng** (Lucci), **Xu (Cash) thưởng** (XU), and one or more items (pick from **Chọn Vật phẩm thưởng từ Shop Catalog** or type an SKU + **Số lượng** → **+ Thêm món**).
4. Set **Giới hạn lượt nhập** (max uses, `0` for unlimited) and **Ghi chú sự kiện** (event note) if needed.
5. Click **Tạo Voucher mới** (Create Voucher) and share the code with players on Discord, group chats and so on.

Created codes appear in the voucher table with their redemption count. You can toggle or delete any code at once; players who already redeemed it keep their rewards.

To give a coupon's rewards straight to an account without the player typing the code, use **Đổi Gift Coupon F4** (Redeem Gift Coupon) in tab 3.

## Shop pricing, currency & sales (LiveOps)

Tab **7. Giá Shop & Khuyến mãi** (Shop Pricing & Sales) lets you manage in-game Shop economics live from the server **with zero client updates**:

1. **Price & Currency Overrides (`Gold ↔ XU`):** Search all **8,165 Shop items** by name, Item Key or Sys Item ID (with Gold / XU / Overridden filters). Change an item's price, switch its currency between **Gold (Lucci)** and **XU (Cash)**, or enable/disable it. Clients automatically reload the updated price table the next time they open the Shop.
2. **Scheduled `%` Discount Campaigns:** Give the campaign a name, discount (`1–100%`), scope (**All Shop**, **Gold only**, **XU only**, or specific **Item Keys**), and **Start → End** schedule (with `+1h`, `+24h`, `+7d` presets), then click **Tạo Chiến dịch Sale** (Create Sale Campaign). The Shop displays struck-through prices and `% OFF` badges automatically and restores original prices when the window ends.
3. **Time Shop (`TLShop`) Flash Sales:** Pick an item from the catalog, set **Original Price**, **Flash Sale Price**, **Sale Badge** (e.g. `-80%`, `-85%`), currency (**Gold** / **XU**), **HOT** badge and optional end time, then click **Đưa lên kệ Flash Sale** (Publish to Flash Sale). The offer appears immediately in the lobby **Time Shop** with a live countdown.

## Unlock All: every item unlocked

| Mode | Default |
|---|---|
| **Private room** (`PR-…` / `LAN-…`) | **100% unlocked**: every character (hidden ones included), Pet and outfit, free Shop |
| **BoomServer** (`SV-…`) | **Off**: players earn Gold, shop and collect items as in the original game |

Maps and modes are fully open in both: 333+ maps, every battle mode, Bosses, Hidden Catch, custom maps, the Plaza, fishing, events and AI bots.

**Turn Unlock All on or off for the whole server:**

- **Live toggle without restarting:** Click **Bật / Tắt Unlock All 100%** in the top banner of GM Admin (or **Đổi chế độ Unlock All** in tab 3), or type `/gm unlockall on` / `/gm unlockall off` in game chat. The setting is saved straight to SQLite.
- **Desktop app (`BoomServer` on Windows & Linux):** **Settings** → check **Unlock All 100% items** (syncs to SQLite right away; click **Stop** and **Run** if needed).
- **Linux headless (`systemd` / CLI / Docker):** run `boom-server serve --unlock-all`, or set `BOOM_UNLOCK_ALL=1`:

  ```sh
  echo 'BOOM_UNLOCK_ALL=1' | sudo tee -a /etc/boom-server.env
  sudo systemctl restart boom-server
  ```

  ```sh
  export BOOM_UNLOCK_ALL=1
  docker compose -f deploy/compose.yaml up -d
  ```

With it on, every player on the server can use all characters, Pets and outfits, and the Shop costs nothing. Level, EXP, Gold, XU, ELO, guilds and match results are still saved as usual. When turned off, each player returns to their own real inventory.

## In-game GM commands

To make an account a GM: tab **1** → select the account → **Đổi quyền GM** (Toggle GM). Click again to revoke. GM rights are checked on every command, so revoking takes effect at once.

Type commands in the game chat box. `/gm` commands are never shown to other players.

| Command | Effect |
|---|---|
| `/gm notice <text>` | Announce to the whole server |
| `/gm kick <name>` | Disconnect a player |
| `/gm mute <name> <minutes>` | Timed chat mute |
| `/gm close` | Close the room you are in |
| `/gm grant <name> lucci <amount>` | Add or remove Gold |
| `/gm grant <name> xu <amount>` | Add or remove XU (`cash` also accepted) |
| `/gm grant <name> <SKU> [quantity]` | Give an item |
| `/gm unlockall <on\|off>` | Toggle server-wide Unlock All 100% live |
| `/gm voucher create <code> <lucci> <xu> [SKU[:qty] ...]` | Quickly create a custom Voucher / Giftcode |

`<name>` is a display name or login. If two players share a display name, use the login. Every command that changes data is recorded in the **Audit Log** under the GM's name.

## Players and moderation

- **Create an account** for a player: tab 1 → **+ Tạo tài khoản mới** (password of at least 12 characters).
- **Forgotten password:** tab 1 → **Đặt lại mật khẩu** (Reset password). The account's old sessions are revoked.
- **Disable** a rule-breaking account: **Khóa / Mở khóa** (Lock / Unlock). Remove them right away: **Kick ngay (Disconnect)**.
- **Chat mute:** tab 4 → enter the Player ID and minutes → **Cấm chat** (Mute); lift it with **Gỡ cấm chat** (Unmute). **Nhật ký vi phạm chat** lists blocked messages.
- **Guilds:** tab 4 can look up guilds, create one, add and remove members, and **Giải tán Bang** (Disband).
- **Open rooms:** tab 5 → **Làm mới Phòng** (Refresh rooms).

## Back up before big changes

Before giving rewards in bulk or switching Unlock All on or off, click **Back up** in BoomServer (Linux: `boom-server backup`). A backup holds every account, inventory and match result. Tab **6. Nhật ký (Audit Log)** filters by **Actor** or **Operation** (for example `admin_grant_lucci`, `set_gm`) so you can review changes.
