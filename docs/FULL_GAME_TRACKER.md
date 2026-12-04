# Theo dõi tiến độ Full-Game & Bàn giao Player (`Pha A` → `Pha E`)

> Bảng theo dõi tổng quan 5 pha hướng tới **100% Full-Game Parity & Bàn giao sạch cho Player trên Clean Windows / Clean Linux (`Pha A → Pha B → Pha C → Pha D → Pha E`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất: 04/12.** Đã hoàn tất **Pha A**, cốt lõi **Pha B (`B1..B4`)**, **100% Pha C (`C0..C6`)**, **Pha D (`D1..D5`)** ([r49](protocol/r49-pha-d-l10n-pack-v4.md), [r51](protocol/r51-e7-l10n-pack-v5-ui-ux-polish.md)) và **Pha E (`E1..E7`)** trong phạm vi bàn giao. Bản **`E7` (`v1.0.0-e7`, `release-bundle-v3`)** đã ghép gói hoàn thiện UI/UX & đa ngôn ngữ `pha-d-l10n-pack-v5` (cổng `l10n_ui_linter.py`, đồng bộ sprite `HAPPY` / 4 tab nhân vật / Siêu thị / Cá nhân, hook `MessageBoxW` UTF-16LE, danh mục Siêu thị theo ngôn ngữ trong Phòng riêng và sửa lỗi `C→S 67` quay lại Sảnh) trên nền **3 archive** của `E6` ([r50](protocol/r50-e6-gui-installer-3-archives.md)) và mạng thật 4G/CGNAT → VPS S1 ([r48](protocol/r48-e4-4g-cgnat-vps-cross-isp-match.md)).

## Cấu trúc 5 Pha (`A` → `E`)

- **Pha A — Khung hệ thống (Backend / DB / WebShop / CLI / `kr-wire` tĩnh / Pack):** Hoàn thiện API quản trị, Schema 7–9, kiểm định policy fail-closed, `WebShop`, `kr-admin`, và bộ xuất map/table tĩnh, giữ M0–F1 mặc định byte-identical (**ĐÃ ĐẠT**).
- **Pha B — Vòng đời cốt lõi Full-Game trong `CA.exe` (`B1..B4`):** Nghiệm thu hai chiều trên Wine cho 4 cụm chính `F4`, `F2`, `F3`, `F5/F6/F7` với `0` ngắt kết nối (**ĐÃ ĐẠT ~99% cốt lõi**).
- **Pha C — Đóng 100% tính năng Game gốc & Hợp nhất `full-game` (`C0..C6`):** Kiểm toán toàn bộ giao diện sống của `CA.exe` `00967`, Pet, túi đồ, tiện ích phòng, Solo/StageClear, xã hội Plaza/Guild/Couple và F6/F7 CustomMap. **ĐÃ HOÀN TẤT** qua `r43c` + `r44a`/`r44b`/`r44c` + `r45`; module Rust `C1..C6` đã có mặt.
- **Pha D — Tích hợp Đa ngôn ngữ `vi` / `en` / `ko` + Sprite (`D1..D4`):** Tiếp nhận bộ dịch chuỗi và sprite từ `boom-re-l10n`, đóng gói `l10n_share_pack`, kiểm tràn khung chữ và nghiệm thu Wine chéo 3 ngôn ngữ.
- **Pha E — Bộ cài sạch Windows/Linux (`E1..E6`):** Tối ưu cửa sổ, High-DPI và IME; lịch sử `E1..E5` kiểm đủ 5 archive cho đến `r48` (`v3`), từ `E6` (`03/12`) chốt rút gọn còn **3 archive phát hành cuối** (`LANBoom-Windows-Setup.zip` gồm client + tùy chọn cài thêm `BoomServer` trong trình cài GUI `LANBoom-Setup.exe`, `LANBoom-Linux.tar.gz`, `BoomServer-Linux.tar.gz`). Bộ cài người chơi Windows không cần quyền quản trị; gói Linux phải kèm Wine Portable. Phép kiểm ngoài lab là 4G/CGNAT vật lý giữa hai nhà mạng khác nhau.

---

## Pha A — Phần khung (`A1..A7`) — ĐÃ HOÀN TẤT

| Hạng mục | Phạm vi | Trạng thái | Chốt đã merge |
|---|---|---|---|
| **`A1` (`F4`)** | Kinh tế, Schema 7/8, 9 policy mở rộng, WebShop, `kr-admin` | **Đạt khung đầy đủ** | `#859`, `#865`, `#869`, `#878` |
| **`A2` (`F2`)** | Danh mục `122` map/`18` họ, `room_modes*`, pack `f2-optin` | **Đạt khung đầy đủ** | `#860`, `#873`, `#874` |
| **`A3` (`F3`)** | `699` map/`180` họ, `F3PveRegistry`, pack `f3-optin` | **Đạt khung đầy đủ** | `#856`, `#861`, `#864`, `#870`, `#881`, `#883`, `#892` |
| **`A4` (`F5`)** | Schema 9, `account_worker/social`, `choco_chat.rs`, CLI/Web | **Đạt khung đầy đủ** | `#866`, `#882` |
| **`A5` (`F6`)** | 19 hệ thống core + 25 mở rộng (trừ ưu đãi phòng máy Nexon) | **Đạt khung đầy đủ** | `#858`, `#872`, `#879` |
| **`A6` (`F7`)** | Spec `F7`, `kr-wire/custom_map.rs`, `CustomMapStore`, Web/CLI | **Đạt khung đầy đủ** | `#858`, `#877`, `#882` |
| **`A7` (Pack/DB/UI)** | Bảng dữ liệu `CP404`/`CP405`, `boom-re-l10n`, `kr-admin` | **Đạt nền CI** | `#783`, [f2-f3-tile-grid-census](content/f2-f3-tile-grid-census.md) |

---

## Pha B — Vòng đời cốt lõi trong `CA.exe` (`B1..B4`) — ĐÃ HOÀN TẤT CỐT LÕI

| Cụm | Đã nghiệm thu sống trên Wine (`0` ngắt kết nối) | Chuyển tiếp sang `Pha C` |
|---|---|---|
| **`B1` (`F4` in-game)** | Mua Lucci → `770`+`114` SQLite `player_equipped` → `r40a`/`r40b` chiếu `Slot01_0001` + `CharDeco_A0126` + `Bomb002` qua `S→C 106` (`231B`) trên cả A/B (`#1027`–`#1028`). | Chuyển Pet (`106`/`428`/`121`) và tính năng túi đồ sâu sang **`C1`**. |
| **`B2` (`F2` in-game)** | Đạt `17/17` (`100%`) họ F2 nhiều người chơi (`Coloring`..`Bula00`, `r13`–`r33b`, `#1010`–`#1013`). | Chuyển tiện ích phòng, Random/No-Item và FFA `1v7` sang **`C2`**. |
| **`B3` (`F3` PvE)** | Hoàn tất cả toàn đội chết (`MonGolem01`, `r35h`) lẫn hạ boss `MonWarsBBR` thắng `PERFECT!!` về phòng chờ (`r42c`, `#1031`–`#1034`). | Chuyển chơi đơn 1P, Bot AI, Tutorial, `StageClear` nhiều màn và `CA Hero` sang **`C3`**. |
| **`B4` (`F5`/`F6`/`F7`)** | Đủ danh sách phòng `S→C 69` động (`r39a`), whisper hai chiều `2× 22 → 4× 25` (`r41b`, `#1029`–`#1030`), `730`, `553`, `666`, `28`. | Chuyển Bạn bè/Thư/Bang hội/Quảng trường sang **`C4`** và minigame `F6`/trọn vòng `F7` sang **`C5`**. |

---

## Pha C — Đóng 100% tính năng Game gốc & Hợp nhất `full-game` (`C0..C6`) — ĐÃ HOÀN TẤT

| Mã | Hạng mục | Phạm vi chi tiết | Tiêu chí dự kiến (Wine / CI Gate) | Trạng thái |
|---|---|---|---|---|
| **`C0`** | **Kiểm toán 100% tính năng `CA.exe` `00967`** | Quét toàn diện các stage (`0x125D190`), nút UI và bảng dữ liệu trong client `00967` để lập ma trận kiểm chứng đủ 100% hệ thống còn giao diện hoạt động (tách bạch với tính năng Nexon đã gỡ ở bản gốc). | Công cụ audit tự động + bảng ma trận commit vào `docs/content/`, `0` tính năng sống bị bỏ sót. | **Đã đạt (`#1037`)** |
| **`C1`** | **`F4` đầy đủ: Pet & Túi đồ nâng cao** | Chiếu Pet phòng chờ & trong trận (`S→C 106` + `S→C 428` + `S→C 121` từ `Pet/PetTable`), chăm sóc/nâng cấp Pet, tặng quà (`선물`), hợp thành/cường hóa (`합성`), bộ sưu tập, danh hiệu, vé ưu đãi & mật khẩu cấp 2 an toàn cho newbie. | Wine 2 client thấy Pet + phụ kiện đồng bộ ở phòng và trận, thực hiện thao tác túi đồ nâng cao `0` ngắt kết nối. | **Đã đạt** (`#1047`, `#1050`; [`r43c`](protocol/r43-c1-pet-428-106-121-wine.md)). |
| **`C2`** | **`F2` & Tiện ích phòng đấu đầy đủ** | Chọn Map ngẫu nhiên (`Random Map`), Đấu không vật phẩm (`노템전`), đóng/mở ô slot, đuổi người chơi (Kick / Vote-kick), nhường chủ phòng, mật khẩu phòng, và đấu tự do nhiều phe (`Free FFA` / `1v7`). | Wine kiểm chứng đủ các thao tác chủ phòng, Random/No-Item và ván FFA nhiều phe `0` lỗi. | **Đã đạt** (`#1048`, `#1050`; kiểm tự động trong [r44](protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md)). |
| **`C3`** | **`F3` PvE nâng cao & Chế độ Chơi đơn (Solo / Bot)** | Mở chơi 1 mình (Solo 1P không kẹt điều kiện 2 người) cho PvE/Boss, `AIBattle` (đấu với Bot theo sao), `Tutorial` tân thủ, chuyển tiếp nhiều màn `StageClear`, `CA Hero` (RPG), Monster mùa 2, `PopcadeA`, `Hidden Catch`. | Newbie 1 client tự vào chơi thắng Bot / Tutorial / PvE; 2 client đi trọn chuỗi nhiều màn `StageClear` → `PERFECT!!`. | **Đã đạt** (`#1048`, `#1052`, `#1053`; [`r44a`/`r44b`](protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md)). |
| **`C4`** | **`F5` Xã hội sống đầy đủ (gồm Bang hội & Quảng trường)** | Làm sống trọn vẹn: Bạn bè & trạng thái online, Thư (`쪽지`), **Bang hội (`Guild` — lập/vào/thành viên/chat bang/huy hiệu)**, **Quảng trường (`광장` / `CPlazaStage` — vào sảnh chung, thấy nhau di chuyển/chat/phụ kiện/Pet, rời sảnh)**, Cặp đôi (`Couple`), Loa phóng thanh, Bảng xếp hạng (`Ranking`). | Wine 2 client kết bạn, gửi thư, lập chung Bang hội, cùng vào Quảng trường di chuyển & chat trực tiếp rồi ra đấu ván thường (`0` ngắt). | **Đã đạt** (`#1045`, `#1051`, `#1053`; [r45](protocol/r45-c4-plaza-square01-two-client-wine.md) và [CP406](evidence/checkpoints/records/CP406.json)). |
| **`C5`** | **`F6` Sự kiện sống & `F7` `CustomMap` trọn vòng** | Nối sống các sự kiện/minigame còn UI trong `00967` (`CAPass`, `MagicMarket`, `LuckyCard`/`뽀끼뽀끼`, Điểm danh, Bingo/Xúc xắc/Câu cá); hoàn thiện tạo/lưu/chia sẻ/chơi `CustomMap` (`268`/`666`); khóa an toàn lịch sự cho dịch vụ riêng của Nexon. | Wine 2 client nhận thưởng sự kiện, tạo & chơi trọn 1 ván trên `CustomMap`, quét toàn bộ nút UI sảnh/phòng `0` crash / `0` disconnect. | **Đã đạt** (`#1047`, `#1051`; [`r44c`](protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md)). |
| **`C6`** | **Cấu hình mặc định `pack_scope = "full-game"` & Sandbox `O1`** | Nâng `rust_service_package.py`, `player_package.py`, `kr_pack_config.py`, `self_host.rs` để đóng sẵn toàn bộ `F1..F7` dưới `pack_scope = "full-game"` cho cả `S1` lẫn `O1`, kèm tùy chọn **"Mở khóa tất cả (Full nhân vật/Pet/trang phục/Shop 0 đồng)"** cho Phòng riêng `O1` / Chơi đơn. | Chạy bài nghiệm thu tổng hợp trên binary release với cấu hình mặc định (không cờ probe dev) đi xuyên F1→F7 `0` lỗi. | **Đã đạt** (`#1046`, `#1049`; kiểm gói mặc định và `self_host`). |

Trạng thái Pha C dựa trên mã Rust đã hợp nhất, kiểm tự động và các luồng Wine nêu trong hồ sơ. Các lượt Wine chỉ xác nhận những thao tác đã đo; minimap vẫn theo dõi ở `C4-PLAZA-ASSETS` của CP406.

---

## Pha D — Tích hợp Đa ngôn ngữ `vi` / `en` / `ko` + Sprite (`D1..D4`)

**Đã hoàn tất 100% trong phạm vi `p485b`.** Hai cặp Wine dùng nguyên `CA.exe` v3, qua Quảng trường và trận với B4 bật. Cả hai cặp hiển thị nhãn thua sạch.

| Mã | Hạng mục | Nội dung & Kiểm định | Trạng thái |
|---|---|---|---|
| **`D1`** | **Ghép `l10n_share_pack` & Pin SHA-256** | Đóng gói `.idd` chung + `.idx` theo ngôn ngữ (`vi`/`en`/`ko`) đúng chuẩn nối stage byte-prefix của `tools/player_package.py`, cập nhật toàn bộ SHA-256 pins. | **Đã đạt** với [bộ v3](protocol/pha-d-d1-d2-l10n-pack-integration.md) và preflight Windows/Linux. |
| **`D2`** | **Kiểm giới hạn khung chữ & Sprite** | Kiểm giới hạn byte `949x`, cấu trúc sprite, các màn chính của lượt Wine và atlas bảng kết quả. | **Đã đạt.** `THUA!!` và `LOSE!!` đúng ô, không dính nhãn hòa hoặc rác biên ([r46c/r46d](protocol/r46-pha-d-cross-lang-vi-en-ko-wine.md)). |
| **`D3`** | **Nghiệm thu chéo ngôn ngữ (`vi ↔ en ↔ ko`)** | Wine kiểm chéo ngôn ngữ ở Quảng trường, sảnh, phòng và trận: chat, whisper `22→25`, danh sách người chơi `69` và tiêu đề phòng `91`. Bang hội và thư `쪽지` nằm ngoài lượt này. | **Đã đạt.** B4 bật, `69` đủ hai người ở cả hai đầu, cả hai nạp và rời Plaza; `Tomb12` hoàn tất với 0 ngắt bất thường. |
| **`D4`** | **Đóng gói bổ sung `pha-d-l10n-pack-v4`** | Ghép đợt sprite Việt/Anh vừa hoàn thiện (`88` entry VI + `3` crop `vn-116` + `65` entry EN; `1.069` file `build-vi/` và `1.184` file `build/`) cùng lớp Boom VN & PopTag EN (`--images`, `--en`, `--allow-shape-change`, giữ cờ LAA `CA.exe`), cập nhật pin SHA-256 và kiểm Wine đối chứng. | **Đã đạt** (`r49`; hai cặp Wine `vi↔en`, `vi↔ko`, `0` ngắt bất thường). |
| **`D5`** | **Hoàn thiện UI/UX `pha-d-l10n-pack-v5`** | Cổng `l10n_ui_linter.py` + `121` mục sửa giãn chữ/tràn khung, `70` sprite V5 (`1.287` entry VI, `1.274` entry EN, giảm skip EN còn `2`), literal `0x16f3890`/`0x16f3898`, hook `MessageBoxW` UTF-16LE cho `vi`/`en` và `38` danh mục Siêu thị `shop_categories.ini`. | **Đã đạt** ([r51](protocol/r51-e7-l10n-pack-v5-ui-ux-polish.md); `25` màn hình Wine `vi`/`en` + preflight `pass`). |

---

## Pha E — Bộ cài sạch Windows và Linux (`E1..E6`)

| Mã | Hạng mục | Nội dung kỹ thuật hướng tới Newbie (Bấm là chơi, `0` cấu hình tay) | Tiêu chí Nghiệm thu Bàn giao (Release Gate) | Trạng thái |
|---|---|---|---|---|
| **`E1`** | **Hiển thị và điều khiển** | Launcher hỗ trợ chế độ cửa sổ, chỉnh High-DPI và chặn IME khi điều khiển. | Kiểm thao tác trên máy Windows sạch ở nhiều mức DPI và khi dùng bộ gõ. | **Đã triển khai và qua CI** (`#1057`); đã kiểm chạy cửa sổ High-DPI trên Win10 VM (`r50`). |
| **`E2`** | **Gói phát hành (3 archive cuối từ `E6`) và mã LAN trực tiếp** | Từ `E6`, phát hành đúng **3 archive**: `LANBoom-Windows-Setup.zip` (client + tùy chọn cài thêm `BoomServer` theo người dùng), `LANBoom-Linux.tar.gz` (portable, kèm Wine Portable 10.20 WoW64) và `BoomServer-Linux.tar.gz`. Lịch sử `r47`/`r48` (`#1055`, `#1056`, `#1058`) đã kiểm 5 archive cũ; O1 hỗ trợ mời qua LAN/IP. | Kiểm cài và gỡ trên VM sạch (client và tùy chọn `BoomServer`); kiểm tạo và mở lời mời trực tiếp ở hai máy. | **Đã đạt (`r48`, `r50`).** Bộ 3 archive cuối đã đóng và kiểm cài/gỡ sạch Client + `BoomServer` trên Win10 VM và Debian 13 (`r50`), tiếp nối cross-OS LAN/4G trên `r48`. |
| **`E3`** | **Tự phục hồi và chẩn đoán** | Launcher kiểm tra và sửa file, dọn tiến trình con khi thoát và che dữ liệu nhạy cảm trong chẩn đoán. | Thử file hỏng và lặp đóng/mở trên VM sạch để kiểm tra các tiến trình và cổng. | **Đã triển khai và qua CI** (`#1057`); đã kiểm lặp đóng/mở Job Object `0` tiến trình sót (`r50`). |
| **`E4`** | **Kiểm môi trường sạch và mạng thật** | Kiểm gói qua đường dẫn Unicode, Linux sạch dùng Wine đi kèm và O1D chéo với Windows 10. Hồ sơ S1 offline trong Docker giữ kết quả ván hai người, backup, restore và restart. | Có Login/1P trên Linux sạch, cài và gỡ Windows theo người dùng, chơi O1D/S1 đến bảng điểm và về phòng, kiểm 4G/CGNAT thật tới VPS. | **Đạt trong lab + 4G/CGNAT VPS (`r48`, `r50`).** [r47-v4](protocol/r47-e4-windows10-vm-clean-install-and-cross-os.md#r47-v4) qua O1D trong lab; [r48](protocol/r48-e4-4g-cgnat-vps-cross-isp-match.md) qua `Win10 (vi) ↔ Linux Wine Portable (en)` nối `BoomServer S1` (`aarch64`) trên VPS qua 4G/CGNAT (1 uplink vật lý, trung vị `25.05 ms`): đăng ký S1 TLS, chat tiếng Việt, trọn trận đến bảng điểm + về phòng `241`, reconnect/rejoin, backup/verify-backup (`schema 9`), thu hồi firewall và gỡ cài `exit 0`. |
| **`E5`** | **Tự động hóa và hướng dẫn phát hành** | Verifier kiểm đủ **3 archive** phát hành từ `E6`, `SHA256SUMS.txt` và `release-manifest.json`; đồng bộ ba README và guide cho người chơi. | Kiểm bộ gói có dữ liệu Pha D `v4` và Wine Portable đã pin; công bố link tải sau `E6`. | **Đã đạt (`r50`).** `release_bundle.py --verify-dir` và `verify_e4_clean_delivery.py` (`--verify-release-dir` + `--dry-fixture`) đều `passed` cho bộ `kre-release-bundle-v2` gồm 3 archive và v4. |
| **`E6`** | **GUI Installer Rust `LANBoom-Setup.exe`, 3 archive và icon đồng bộ** | Dùng `icon.svg`/`icon.ico` cho `LANBoom-Setup.exe`, `LANBoom.exe` và launcher Linux; dùng `server-icon.svg`/`server-icon.ico` cho `BoomServer` (Windows & Linux). Trình cài GUI Rust nhỏ dùng `iced` (nhúng `.ico` qua `build.rs`/`windres`, đặt trong `LANBoom-Windows-Setup.zip`, không `cmd.exe`, không Admin/UAC, không ký số) hỗ trợ `vi`/`en`/`ko`, tùy chọn cài thêm `BoomServer` vào `%LocalAppData%\Programs\BoomServer`, kiểm SHA-256 `576` file và gỡ sạch qua HKCU Uninstall. | Đóng đủ **3 archive phát hành cuối** (`LANBoom-Windows-Setup.zip`, `LANBoom-Linux.tar.gz`, `BoomServer-Linux.tar.gz` với Pha D `v4` + `LANBoom-Setup.exe` + icon riêng client/server) và kiểm cài/gỡ sạch trên Windows 10 VM + Linux sạch. | **Đã đạt (`r50`).** Đóng đủ 3 archive cuối `v1.0.0-e6`, kiểm sạch Debian 13 Docker (`DEBIAN13_CLEAN_PASS=1`) và Win10 Pro `19045` VM non-admin (`WIN10_ACCEPT_PASS=1`: cài Unicode, `BoomServer` offline mời `S1`, `CA.exe v4` 1P sảnh Việt, gỡ GUI Client giữ Server và `--uninstall-server --silent --purge-data` `0` sót/`0` crash). |
| **`E7`** | **Bản phát hành `v1.0.0-e7` (`release-bundle-v3`) kèm `pha-d-l10n-pack-v5` & Siêu thị Phòng riêng** | Tích hợp `pha-d-l10n-pack-v5`, truyền `--shop-lang <vi\|en\|ko>` từ `kr-player` sang `prepare-friends` để bật Siêu thị/Cá nhân đã dịch ngay trong Phòng riêng `O1`, và sửa `C→S 67` quay về Sảnh không vướng `errorcode=10`. | Đóng mới bộ **3 archive `v1.0.0-e7`** và qua đủ `release_bundle.py --verify-dir`, `verify_e4_clean_delivery.py` cùng kiểm tra `prepare-friends` 3 ngôn ngữ. | **Đã đạt ([r51](protocol/r51-e7-l10n-pack-v5-ui-ux-polish.md)).** Bộ 3 archive `v1.0.0-e7` (`release-bundle-v3`) qua đủ cổng kiểm tự động và đối chứng trực quan Wine `vi`/`en`. |
