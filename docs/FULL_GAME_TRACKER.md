# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 01/12 — **`origin/main` ở `e4d642e4`; đã merge `PR #942`–`#1001`**. Live Wine r28b–r28f (`f2f3-f4-probe-r28e`) ghi ở [record r28](protocol/r28-b1-mypage-inventory224-wine.md).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + `CShopStageNew`, `64/65/231/406`, `675`, `564`, `S→C 70`, `S→C 51`, `S→C 23`, `506→229+135`, `S→C 224`/`313` (`equip_slot=255`):** `#937`, `#943`, `#944`, `#977`–`#1001`. | **Live r22–r28f Shop + MyPage + Mua Lucci + Túi đồ ĐẠT (`0` ngắt):** Mua thật `기본 낚싯대` (`1`) & `계급장효과1` (`40,000`), Shop→MyPage (`79→69`), **`S→C 224` hiển thị `계급장효과1` (`365일 이상`) ngay ô số 1 lưới `내아이템`**. | Trang bị/tháo (`519`/`566 → 235`) & hiển thị trên nhân vật trong phòng. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + factory `0xEEF020` / `0x00E06860` / `0x013899f0` / `0x00DD9DA0` / `0x00DC8852`:** `#940`, `#953`, `#956`, `#959`, `#961`, `#964`, `#965`, `#967`, `#968`, `#970`, `#971`, `#973`, `#974`. | **Live r13–r20 qua 14 họ sống (hết nhóm sẵn terrain):** `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`, `RescueET`, `Hamster`, `SnowyFields`, `SuperFighter`, `CAPong`, `CAhero`, **`Zzolman01:107` (`238` TCP)** & **`PopcadeB01`/`C01` (`220`/`223`)**. | Dỡ blocker tile/parser cho `Baseball01`, `Kart02`, `Bula00` (`3` họ cuối) + `PopcadeA01`/`Larva01`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction` + `122`/co-op `tick()`:** `#938`, `#945`, `#946`, `#954`. | **Live r12–r21 qua 5 họ quái (`25s`, `0` ngắt):** `MonGolem01:108`, `MonSnowBear07:146`, `MonPen01:252`, `MonTurtle01:251`, **`MonSeal01:248` (`255` TCP, `132`×14)** với `203`/`204`/`122`/`170`/`582`. | Tương tác quái (`C→S 180`), boss và kết thúc màn PvE. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `mode=200` CHOCO (`#961`), `CustomMap` `268/666` (`#958`, `#961`, `#964`) & Search `Return` (`#973`):** `#939`, `#947`, `#953`, `#956`, `#958`, `#959`, `#961`, `#962`, `#964`, `#973`. | **Live r14–r19:** Chat Sảnh **`18→28`**, chat Phòng `18→28`, và **đủ 4 cặp CustomMap `268→666` (`sub 9→27`, `14→33`, `10→28`, `11→29`)**. | F5 CHOCO (`730`/`763`), tải map CustomMap (`sub` tiếp theo) và F6 event sống. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`PR #1001` + Wine r28b–r28f):** `origin/main` ở `e4d642e4`. `f4-b1-inventory-r28e-3` & `f4-b1-equip-r28f` khép kín mua **`계급장효과1`** (`40,000 Lucci`), chuyển Shop→MyPage (`C→S 79 → 69`), nạp `S→C 224` (`equip_slot=255`) và hiển thị trực tiếp biểu tượng + tooltip `"계급장효과1 / 365일 이상"` tại ô số 1 `내아이템` (`0` ngắt).
- **Còn lại kế tiếp (r29):** Trang bị/tháo (`519`/`566 → 235`), F5 CHOCO (`730`/`763`) + CustomMap vào phòng + F6 event, B3 `C→S 180` / kết thúc màn PvE, và `Baseball`/`Kart`/`Bula`.
