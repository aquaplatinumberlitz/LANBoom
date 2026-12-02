# Theo dõi tiến độ Full-Game & Bàn giao Player (`Pha A` → `Pha E`)

> Bảng theo dõi tổng quan 5 pha hướng tới **100% Full-Game Parity & Bàn giao sạch cho Player trên Clean Windows / Clean Linux (`Pha A → Pha B → Pha C → Pha D → Pha E`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 01/12 — **`origin/main` ở `2fd8077d`; đã merge tới `PR #1053`**. Đã hoàn tất **Pha A**, cốt lõi **Pha B (`B1..B4`)** và toàn bộ **Pha C (`C0..C6`)**. Hồ sơ Wine gồm `r43c`, `r44a`, `r44b`, `r44c` và `r45`; module Rust `C1..C6` đã có kiểm tự động và live dispatch. Xem [record r44](protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md), [record r45](protocol/r45-c4-plaza-square01-two-client-wine.md), cùng [CP406](evidence/checkpoints/records/CP406.json). Nhịp hiện hành mở **Pha E (`E1..E3`) — bộ cài sạch Clean Windows/Linux cho newbie**; **Pha D** sẵn sàng ghép ngay khi `boom-re-l10n` bàn giao.

## Cấu trúc 5 Pha (`A` → `E`)

- **Pha A — Khung hệ thống (Backend / DB / WebShop / CLI / `kr-wire` tĩnh / Pack):** Hoàn thiện API quản trị, Schema 7–9, kiểm định policy fail-closed, `WebShop`, `kr-admin`, và bộ xuất map/table tĩnh, giữ M0–F1 mặc định byte-identical (**ĐÃ ĐẠT**).
- **Pha B — Vòng đời cốt lõi Full-Game trong `CA.exe` (`B1..B4`):** Nghiệm thu hai chiều trên Wine cho 4 cụm chính `F4`, `F2`, `F3`, `F5/F6/F7` với `0` ngắt kết nối (**ĐÃ ĐẠT ~99% cốt lõi**).
- **Pha C — Đóng 100% tính năng Game gốc & Hợp nhất `full-game` (`C0..C6`):** Kiểm toán toàn bộ giao diện sống của `CA.exe` `00967`, Pet, túi đồ, tiện ích phòng, Solo/StageClear, xã hội Plaza/Guild/Couple và F6/F7 CustomMap. **ĐÃ HOÀN TẤT** qua `r43c` + `r44a`/`r44b`/`r44c` + `r45`; module Rust `C1..C6` đã có mặt.
- **Pha D — Tích hợp Đa ngôn ngữ `vi` / `en` / `ko` + Sprite (`D1..D3`):** Tiếp nhận bộ dịch chuỗi và sprite từ `boom-re-l10n`, đóng gói `l10n_share_pack`, kiểm tràn khung chữ và nghiệm thu Wine chéo 3 ngôn ngữ.
- **Pha E — Bộ cài sạch & Bàn giao Newbie trên Clean Windows / Clean Linux (`E1..E5`):** Tối ưu hiển thị Windowed/High-DPI & chống kẹt IME/UniKey, đóng 4 bộ cài bấm-là-chơi (Windows không cần Admin, Linux tự chứa Wine runtime không cần Terminal, kèm Server `S1` & Phòng riêng `O1` mở khóa tất cả), và vượt qua ma trận kiểm thử Clean OS + 4G/CGNAT trước phát hành.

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

## Pha D — Tích hợp Đa ngôn ngữ `vi` / `en` / `ko` + Sprite (`D1..D3`)

*(Chủ dự án đang hoàn thiện dịch chuỗi & sprite tại `boom-re-l10n`; ghép ngay khi bàn giao sang repo này)*

| Mã | Hạng mục | Nội dung & Kiểm định | Trạng thái |
|---|---|---|---|
| **`D1`** | **Ghép `l10n_share_pack` & Pin SHA-256** | Đóng gói `.idd` chung + `.idx` theo ngôn ngữ (`vi`/`en`/`ko`) đúng chuẩn nối stage byte-prefix của `tools/player_package.py`, cập nhật toàn bộ SHA-256 pins. | Chờ gói dịch hoàn tất |
| **`D2`** | **Kiểm giới hạn khung chữ & Sprite** | Chạy `tools/test_l10n_949x_ui_limits.py` và rà trực quan sprite `vi`/`en` trên Login, Sảnh, Quảng trường, Bang hội, Shop, MyPage, bảng kết quả. | Chờ `D1` |
| **`D3`** | **Nghiệm thu chéo ngôn ngữ (`vi ↔ en ↔ ko`)** | Wine nhiều client khác ngôn ngữ vào chung Quảng trường, Bang hội, Phòng chờ, Trận đấu: kiểm chat, whisper `22→25`, thư `쪽지`, tên phòng `S→C 69` hiển thị chuẩn không vỡ chữ. | Chờ `D2` |

---

## Pha E — Bộ cài sạch & Bàn giao Newbie trên Clean Windows / Clean Linux (`E1..E5`; nhịp mở `E1..E3`)

| Mã | Hạng mục | Nội dung kỹ thuật hướng tới Newbie (Bấm là chơi, `0` cấu hình tay) | Tiêu chí Nghiệm thu Bàn giao (Release Gate) | Trạng thái |
|---|---|---|---|---|
| **`E1`** | **Tối ưu Client cho OS hiện đại & Tân thủ** | Mặc định chế độ **Cửa sổ / Borderless Upscale mượt** + cờ `HIGHDPIAWARE` (không đen màn hình/lệch chuột khi Alt+Tab hoặc màn 125%–200% DPI); tự tắt IME/UniKey khi điều khiển nhân vật và chỉ bật khi bấm `Enter` chat; luồng vào game 1 chạm cho `O1`/Chơi đơn; chặn sạch kết nối thừa của `libcef`. | Mở trên màn hình DPI cao, Alt+Tab liên tục, bật sẵn bộ gõ tiếng Việt vẫn di chuyển mượt và chat có dấu chuẩn, mở Shop/Sảnh tức thì `0` giây chờ. | **Đang mở tiếp** (`C6` đã đạt). |
| **`E2`** | **4 Bộ cài chuẩn Windows & Linux ("Zero-Terminal")** | **(1) `LANBoom-Windows-Setup.exe`** (cài vào `%LOCALAPPDATA%\LANBoom` không đòi Admin, có Uninstaller sạch 100%) + `Portable.zip`; **(2) `LANBoom-Linux`** (`.AppImage` / `.tar.gz` **tự chứa sẵn Wine runtime 32-bit + font**, newbie Linux nhấp đúp chạy ngay không cần Terminal `sudo`); **(3–4) `BoomServer-Windows.zip` & `BoomServer-Linux.tar.gz`**; đa relay dự phòng + fallback LAN/IP cho `O1`. | Cài đặt & gỡ bỏ sạch 100% trên đường dẫn có dấu cách và tiếng Việt có dấu; không phụ thuộc VC++/Python/Wine cài ngoài. | Chờ `E1` |
| **`E3`** | **Tự phục hồi & Chẩn đoán an toàn** | Kiểm nút `Kiểm tra & sửa file` tự khôi phục file hỏng; đóng Launcher/Game dọn sạch 100% tiến trình con (`CA.exe`, `kr-tunnel`, `kr-service`, `wineserver`); gói báo lỗi `diag.rs` che tuyệt đối mật khẩu, token và mã khôi phục. | Giả lập xóa/sửa 1 file pack → sửa lại chạy tốt; đóng/mở 10 lần liên tiếp không kẹt cổng hay tiến trình ngầm. | Chờ `E2` |
| **`E4`** | **Ma trận kiểm thử Clean OS & Mạng thật** | Chạy nghiệm thu từ máy trắng (không repo, không `local/`): **Clean Windows 10/11 VM** & **Clean Linux VM (Ubuntu LTS / Fedora)** qua cả Chơi đơn 1P, LAN, và Internet 4G/CGNAT thật (gồm chơi chéo `Windows ↔ Linux` cho cả `O1` và `S1`, kiểm sao lưu/khôi phục DB). | Vượt qua 100% kịch bản trong biên bản Clean OS với `0` lỗi khởi động, `0` ngắt kết nối. | Chờ `E3` + `D3` |
| **`E5`** | **Tự động hóa Phát hành & Hướng dẫn Tân thủ** | Script release 1 lệnh sinh đủ 4 gói + `manifest.json` + `SHA256SUMS.txt` + kiểm quét AV/SmartScreen; đồng bộ `README.{md,vi.md,ko.md}` và [guide.vi.md](player/guide.vi.md) / [guide.en.md](player/guide.en.md) / [guide.ko.md](player/guide.ko.md). | Sẵn sàng giao link tải trọn gói cho người chơi cuối. | Chờ `E4` |
