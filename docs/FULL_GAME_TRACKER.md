# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 01/12 — **`origin/main` ở `437d5f5f`; đã merge `PR #942`–`#1033`**. Cả 4 cụm Pha B đã khép vòng đời thực chiến sống `0` ngắt: `B1` (`r31d` + `r40b` chiếu phụ kiện `106` `231B`), `B2` 17/17 họ (`r33b`), **`B3` vòng đời Co-op PvE + hạ boss `MonWarsBBR` thắng `PERFECT!!` (`r35h` + `r42c`)**, `B4` danh sách `일반` động (`r39a`) + **whisper hai chiều `22→25` (`r41b`)** + `730` + `553` + `666` + `28`. Ghi ở [record r42](protocol/r42-b3-pve-boss-victory-175-wine.md), [record r41](protocol/r41-b4-live-two-way-whisper-22-25-wine.md), [record r40](protocol/r40-b1-room-cosmetics-106-wine.md) & [record r35](protocol/r35-b3-coop-pve-full-lifecycle-result175-wine.md).

## Nguyên tắc 2 Pha (A + B)

- **Pha A — Khung hệ thống (Backend / DB / WebShop / CLI / `kr-wire` tĩnh / Pack):** Đưa toàn bộ API quản trị, Schema 7–9, kiểm định policy fail-closed, `WebShop` read-only + hành động cục bộ, `kr-admin` ops, và bộ xuất map/table tĩnh lên mức hoàn chỉnh, bảo đảm M0–F1 mặc định luôn byte-identical.
- **Pha B — Chơi thật Full-Game trong `CA.exe` (IDA + Wine capture + `room_io.rs` sống + Nghiệm thu client thật):** Xác minh trên `CA.exe` + Wine capture hai chiều, nối wire sống vào lõi phòng (`room_io.rs` / `kr-wire`) và nghiệm thu client thật cho 4 cụm lớn (`B1..B4`). Mọi neo IDA chưa có Wine capture đều giữ nhãn `candidate`/`unmeasured`.

---

## Pha A — Phần khung (`A1..A7`)

| Hạng mục | Phạm vi | Trạng thái sau Wave AB | Chốt đã merge / Điểm cần lưu ý |
|---|---|---|---|
| **`A1` (`F4`)** | Kinh tế, Schema 7/8, 9 policy mở rộng, WebShop, `kr-admin`, neo shop | **Đạt khung đầy đủ** | Đã merge tóm tắt policy `#859`, kiểm mỹ phẩm `#865`, neo mỹ phẩm/pet `#869` và audit profile `23`/Shop/MyPage `#878`. |
| **`A2` (`F2`)** | Danh mục `122` map/`18` họ, `room_modes*`, pack `f2-optin`, tile | **Đạt khung đầy đủ** | Đã merge neo mode và cổng Start `#874`, bộ phân tích capture `#860` và `#873`. |
| **`A3` (`F3`)** | `699` map/`180` họ, `F3PveRegistry` sống, WebShop, pack `f3-optin` | **Gần hoàn tất khung** | Gate `allow_large_f3_grids` `#856`, audit `#861`; RE loader/boss/MonAction/tables `#864`/`#870`/`#881`/`#883`; `p301`/`#892` đã merge, live co-op còn chờ probe |
| **`A4` (`F5`)** | Schema 9, `account_worker/social`, `choco_chat.rs`, CLI/Web | **Đạt khung đầy đủ** | Plaza/messenger RE `#866`, F5/F7 audit `#882`; capture CHOCO và room còn thiếu |
| **`A5` (`F6`)** | 19 hệ thống core + 25 mở rộng (trừ `PCRoomBenefit`), `f6_runtime` | **Đạt khung đầy đủ** | RE `553`/`418` và CustomMap flow `#858`, validator/audit `#872`/`#879`; event socket capture còn thiếu |
| **`A6` (`F7`)** | Spec `F7`, `kr-wire/custom_map.rs`, `CustomMapStore`, WebShop & CLI | **Đạt khung đầy đủ** | Type `666` flow `#858`, room load/sync `#877`, fail-closed audit `#882`; capture CustomMap vào phòng còn thiếu |
| **`A7` (Pack/DB/UI)** | Bảng dữ liệu `CP404`/`CP405`, `boom-re-l10n`, `kr-admin` | **Đạt nền CI** | `tools/kr_table_decode.py --check` (`PR #783`), `f2-f3-tile-grid-census` [tài liệu](content/f2-f3-tile-grid-census.md), `boom-re` `d41d95d` |

---

## Pha B — Chơi thật Full Game trong `CA.exe` (`B1..B4`)

| Cụm | Nội dung trong `CA.exe` | RE tĩnh (IDA / Pack) | Wine capture & Nối wire sống (`room_io.rs`) | Còn lại để đóng |
|---|---|---|---|---|
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, trang bị `770`/`114`, chiếu `106` | **Đã xong RE + `kr-wire` + `CShopStageNew`, `64/65/231/406`, `506→229+135`, `S→C 224`/`313`, `C→S 770`+`114`, `SlotAccessoryPacket` (`0x00AE3950`):** `#937`–`#1008`, **`#1027`**. | **Live r22–r40b KHÉP KÍN TỪ MUA ĐẾN HIỂN THỊ PHÒNG & TRẬN (`0` ngắt):** Mua Lucci → `770`+`114` SQLite `player_equipped` → **`r40a`/`r40b` chiếu `Slot01_0001` + `CharDeco_A0126` + `Bomb002` qua `S→C 106` (`231B`) hiển thị trên cả 2 máy A/B** (`#1027`). | Chiếu `Pet` (`428`) tùy chọn. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + factory `0xEEF020` / `0x00E06860` / `0x013899f0` / `0x00DD9DA0` / `0x00DC8852`:** `#940`, `#953`, `#956`, `#959`, `#961`, `#964`, `#965`, `#967`, `#968`, `#970`, `#971`, `#973`, `#974`, `#1003`, `#1004`, `#1010`, `#1012`. | **Live r13–r33b ĐẠT 17/17 (100%) HỌ F2 NHIỀU NGƯỜI CHƠI (`0` ngắt):** `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`, `RescueET`, `Hamster`, `SnowyFields`, `SuperFighter`, `CAPong`, `CAhero`, `Zzolman`, `PopcadeB/C`, `Baseball03`, `Kart02`, và **`Bula00` (`170` TCP, `PERFECT!!`/`LOSE!!` `S→C 175`)**. | Đạt 100% B2 nhiều người chơi (`PopcadeA` là chế độ solo 1-spawn). |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction` + `122`/co-op `tick()` + `132`/`180`/`187`/`188` relay + `129`/`130` → `205` boss defeat + `175` win/all-dead + `180`:** `#938`, `#945`, `#946`, `#954`, `#1006`, `#1016`, `#1017`, **`#1031`–`#1033`**. | **Live r12–r42c HOÀN TẤT CẢ THUA & THẮNG BOSS CO-OP PvE (`0` ngắt):** `MonGolem01` (`r35h` toàn đội chết `127/19→170/19→175→180→110`); **`r42c` trên `MonWarsBBR` chứng minh đủ `S→C 204 (0,0)` + `132` + `5× C→S 129` → `2× S→C 205` (xóa boss) → `2× S→C 175` `PERFECT!!` → `2× S→C 180` + `S→C 110`** về lại phòng chờ. | Khép mục tiêu chính B3 (`StageClear` nhiều màn / quái lẻ nối tiếp nếu mở rộng). |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket`, `S→C 69`, whisper `22→25`, sự kiện client, CustomMap `268/666` | **Đã xong RE + `mode=200` CHOCO (`#961`, `#1014`), F6 `553` (`#1014`), `CustomMap` (`#1019`, `#1020`), `S→C 69` động (`#1021`–`#1025`), whisper `22→25` `0x00D42820` (`#1029`):** `#939`–`#1029`. | **Live r14–r41b ĐỦ 3 PHÂN HỆ + `일반` ĐỘNG + WHISPER HAI CHIỀU (`0` ngắt):** **`2× C→S 22 → 4× S→C 25` chữ hồng `CookieA` ↔ `CookieB` trên cả 2 màn hình**, **`3× S→C 69` động (`362B → 719B`)**, `730/sub0`, `553`, `666`, `28` (`#1029`). | Mở rộng bạn bè/bang/quảng trường sâu hơn (tùy chọn). |

---

## Theo dõi Wave đang chạy

- **Đã xong (`PR #1016`–`#1033` + Wine r35h, r39a, r40a/r40b, r41b, r42c):** `origin/main` ở `437d5f5f`. **Cả 4 cụm Pha B đã hoàn tất nghiệm thu sống `0` ngắt:** `B1` (`r31d` + `r40b` chiếu phụ kiện `106` `231B`), `B2` (`r33b` 17/17 họ F2), `B3` (`r35h` toàn đội chết + **`r42c` `MonWarsBBR` `204` + `5× 129` → `205` + `175` `PERFECT!!` + `180` + `110`**), và `B4` (`r39a` `S→C 69` động + **`r41b` whisper hai chiều `2× 22 → 4× 25`** + `730` + `553` + `666` + `28`).
- **Tình trạng sau Wave `r42`:** Hoàn tất mục tiêu trọng tâm Pha B (`B1..B4`); chỉ còn các mở rộng tùy chọn dài hơi (chuyển tiếp nhiều màn `StageClear`, mạng bạn/bang/quảng trường sâu hơn).
