# LANBoom player guide

<!-- overview -->
## Two ways to play

**Server** is for communities that run their own server. You use an account for that server, which saves progress according to its settings.

**Private room** is for private sessions. One friend hosts the room, and nobody needs an account.

<!-- compare -->
## Compare the two modes

| Topic | Server | Private room |
| --- | --- | --- |
| Who hosts? | The community runs a PC or VPS. | The friend who creates the room. |
| Account | A separate account for each server. | No account; just choose a name. |
| Progress | Saved by the server, according to its settings. | Does not carry over to community servers. |
| Content | Depends on the server's settings and supported features. | All supported items unlocked. |
| Connection | A short `SV-XXXX-XXXX-XXXX` invite over the Internet or an offline LAN; no manual port forwarding. | A short `PR-XXXX-XXXX` code over the Internet, a `LAN-XXXX-XXXX-XXXX` code or the LAN list without Internet; no manual port forwarding. |
| How long? | Can stay up long term. | The room closes when the host leaves. |
| Players | Depends on the server and room limits. | Small groups; limits will be published at launch. |

<!-- choose -->
## Which should I choose?

- For a quick game with a few people, choose **Private room** for an account-free game.
- For a regular group that wants to keep items or progress, choose **Server**.
- For a long-running community, consider a VPS or a PC that stays on 24/7.

### Which package should I download?

- **Windows:** Extract the entire **LANBoom-Windows-Setup.zip** archive and run **LANBoom-Setup.exe**. The GUI wizard installs for your Windows account without administrator rights (and lets you optionally install **BoomServer** in a separate folder to host your own server on Windows). Open **LANBoom** from your desktop or Start menu, or click **Play now** when setup finishes. To remove it, close the game and uninstall **LANBoom** from Windows **Installed apps**.
- **Linux:** Extract **LANBoom-Linux.tar.gz** to a folder you can write to and open **LANBoom** in your file manager. Wine is included; no separate Wine installation is needed. Use an x86-64 Linux desktop with Python 3 and X11 or XWayland. See **data/HUONG-DAN-LINUX.txt** for help enabling executable permission or adding the desktop shortcut (**data/LANBoom.desktop.template** and **data/icon.svg**).

To host your own server: on Windows, check **BoomServer** inside **LANBoom-Setup.exe**; on Linux, download **BoomServer-Linux.tar.gz**. See the server instructions at the end of this guide.

<!-- servers -->
## Play on a server

1. Open the launcher, choose **Server**, and select a server. To add one, copy the `SV-XXXX-XXXX-XXXX` invite and click **Paste & Join**, or paste it into **Server invite** and click **Add server** or press Enter. The launcher saves the server and selects it.
2. Need an account? Choose **Create account** and keep the recovery code somewhere safe. The account belongs to the selected server.
3. Press **PLAY**, then sign in on the game's login screen.
4. To get a newer version, use **Download latest** if your bundle has the link. It opens Google Drive, where you can download the full bundle.

The launcher remembers servers you add. Use **Remove** to clear a server from your list.
A server invite works over the Internet and on an offline LAN, and can relay gameplay traffic when direct UDP is unavailable. Full `S1-…` invites from older builds still work.

<!-- friends -->
## Play in a private room

1. Open the launcher, choose **Private room**, and enter a **Character name**. The launcher remembers it for next time.
2. The host clicks **Host room**. When the `PR-XXXX-XXXX` code appears, click **Copy code** and share it privately with friends. To play over LAN or a VPN (Radmin, Tailscale, ZeroTier) without Internet, click **Copy LAN code** and share the `LAN-XXXX-XXXX-XXXX` code instead. The host's game opens automatically.
3. Friends copy the code and click **Paste & Join**; it finds the code even inside a longer chat message and switches to the right tab. They can also paste it into **Room code** and click **Join room**, open a `lanboom://join/<code>` link, or select the room from **Rooms on this LAN**. Older `O1-…` / `O1D-…` codes still work. Keep the launcher open while playing.
4. At the game's login screen, choose **Play trial 1P** for one player or **Play trial 2P** for two players on one PC. Leave the account and password fields blank. On separate PCs, choose 1P to chat under separate names. In the lobby, one player creates a game room and the others join it.
5. If your package differs from the host's, use **Download latest** when the bundle provides a link. If the host closes the game or launcher, friends are told that the room closed.

![Host room in the launcher](o1-create-room.png)

![Join by room code](o1-join-code.png)

![Join from the LAN list](o1-join-lan.png)

Playing across networks needs a bundle with a working room directory. If the room cannot be found, check the code and ask the host whether their game is still open.

<!-- connection -->
## Can't connect

- Select the right bundled server, check your connection, and press **Retry**. If it still fails, ask the server operator whether the service is running.
- Start the game through the launcher so the connection is set up correctly.
- **1080p / 2K / 4K displays:** The game automatically scales cleanly in **4:3** (`1200×900` on 1080p, crisp `1600×1200` 2× on 2K, `2400×1800` 3× on 4K). Change presets in **Settings → Game display size**, **drag any window corner to freely resize in 4:3** (automatically remembered), or press **`Alt+Enter` / `F11`** to toggle **Borderless 4:3 Fullscreen** with pure-black sidebars.

<!-- version -->
## Different version or file errors

- Ask the server operator which version to use. If available, choose **Download latest** and download the full matching bundle. The launcher does not update automatically.
- If the launcher reports a file error, use **Settings → Check & repair files** and try again.

<!-- firewall -->
## Windows Firewall

Allow LAN access when Windows asks the first time you host a private room. To retry, go to **Settings → Allow LAN in Windows Firewall**. Keep Windows Firewall on.

<!-- Standalone guide appendix; the launcher embeds the sections above. -->

Host your own server
--------------------

BoomServer stores accounts and match results on your computer. Keep it running while people play. The server package already includes the game-rule data (maps, items, character stats), so you do not choose a game folder.

**Windows**

1. Run **LANBoom-Setup.exe** from **LANBoom-Windows-Setup.zip**, check **Also install BoomServer**, then open **BoomServer** from the desktop, Start menu, or its install folder.
2. Enter a **Server name** and click **Run**. The message box lists each startup step; wait for the green light and **Running**.
3. When the server is ready, its short **Server invite** `SV-XXXX-XXXX-XXXX` appears. Click **Copy code** (it changes to **Copied ✓**) and send the code to players; in LANBoom they click **Paste & Join**. The code works over the Internet and on an offline LAN. For isolated networks across different subnets with no Internet, use **Settings → Copy full offline code (S1-…)**; **Show full code (S1-…)** displays it in the window.
4. **BoomServer** uses the same modern dark HiDPI window on both Windows and Linux (built-in Tiếng Việt / English / 한국어 switcher, **GM Admin**, **Back up**, **Open log**, and **Settings** with **Unlock All 100% items**, extra backup folder, **Open data folder**, full offline `S1-…` code, and **New invite code**). Click **Stop** before closing the window or shutting down; errors appear in full in the message box where you can copy them.

If Windows Firewall asks to allow direct connections, you can allow them on **Private networks**. BoomServer still runs through the relay if you decline or your router cannot open a port. If players cannot join immediately, wait for **Relay connected** and try again.

![BoomServer window on Windows 10 (Vietnamese UI) with four blocks: status (running and relay connected, 2 online, 1 room), server name, server invite code, and Stop/Back up/Settings/Open log buttons](images/boomserver-s1.png)

**Linux**

1. **Linux desktop (GUI):** Extract **BoomServer-Linux.tar.gz** and launch `./BoomServer` (or `bin/boom-server gui`). The desktop window matches Windows BoomServer feature-for-feature: set **Server name**, click **Run / Stop**, **Copy code** (`SV-…`), **GM Admin**, **Back up**, **Open log**, and **Settings** (language switcher Tiếng Việt / English / 한국어, **Unlock All 100% items**, extra backup folder, **Open data folder**, full offline `S1-…` invite, and **New invite code**). A `BoomServer.desktop.template` file is included for desktop menus.
2. **Headless server / VPS with Docker Compose:** Open a terminal in the extracted directory and run:

   ```sh
   export BOOM_NAME="Boom Club"
   docker compose -f deploy/compose.yaml up -d
   docker compose -f deploy/compose.yaml exec boom /opt/boom/bin/boom-server short-invite
   ```

3. **Linux with systemd:** Run `sudo ./deploy/install.sh "Boom Club"`. Once it starts, get the code with `sudo -u boom-server boom-server short-invite`.
4. Send the `SV-XXXX-XXXX-XXXX` invite to your players. For isolated networks without Internet, use **Settings → Copy full offline code (S1-…)** (or `boom-server invite`). Keep `~/.local/share/BoomServer` (desktop GUI), the Docker state volume, or `/var/lib/boom-server` (systemd) to retain your server identity, accounts and results.
5. To open the loopback **GM Admin** panel: click **GM Admin** directly in the BoomServer window (Windows or Linux desktop) while the server is online, or run `boom-server admin-url` on a headless VPS and tunnel the loopback port over SSH (`ssh -L <port>:127.0.0.1:<port> operator@example.invalid`) before opening it in your browser. Accounts granted GM status can also run `/gm notice`, `/gm kick`, `/gm mute`, `/gm close` and `/gm grant` in game. To give Gold, XU and items, create vouchers or turn on Unlock All server-wide, see the [BoomServer admin guide](https://github.com/aquaplatinumberlitz/LANBoom/blob/main/docs/player/admin.en.md).

Find the source and operations guide in the [GitHub repository](https://github.com/aquaplatinumberlitz/LANBoom).
