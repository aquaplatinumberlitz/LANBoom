# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **`main` đã merge `PR #920`–`#927` tại `35456a33`.** Live Wine r7 (`f2f3-f4-probe-r7`) đo `S→C 132` trên ba map Co-op/PvE và xác nhận `S→C 20(14)` mở `CShopStageNew`; `S→C 69` không mở `CMyPageDialog`. Các chi tiết frame, cleanup và giới hạn nằm trong [record r7](protocol/r7-f3-monhost132-and-f4-shop20-wine.md).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + RE `20/69`:** `#857`/`#867`/`#876`/`#880`/`#885`, [RE `S→C 20` & MyPage `#916`](protocol/f4-shop20-and-mypage-reply-re.md), `kr-wire` Shop/MyPage (`#904`) & equip/pet `428` (`#919`). `p354`/`#922` giữ RE `D8CA80`/`0xDA2DD0`; `p353`/`#924` nối encoder. | Live r7 [record](protocol/r7-f3-monhost132-and-f4-shop20-wine.md) xác nhận `S→C 20(14)` 79 byte mở `CShopStageNew`, sau đó `C→S 521/746` và guard `521`; `S→C 69` 5 byte không mở `CMyPageDialog`. | Nối các reply còn lại `535/229/519/235/428` và nghiệm thu 2 client. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + `f2_inround`:** `#852`, `#868`, `#875`, `#884`, audit `#893`, `f2_modes` `#901`, `kr-wire` `f2_inround` (`#913`). `p324` evaluator (`#923`) và analyzer luật thắng `p355` (`#927`) đã merge. | [Wine `r3`/`r4` `#830`](protocol/f2-wine-probe-r3-r4.md) và `r5c`/`r5d` chứng minh start/load ở 7 mode; chưa có live r7 B2 đủ ván. | Nối service evaluators/settlement (`p341`, `p348`) rồi đo đủ ván tới `175`/`180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction`:** `#864`, `#870`, `#881`, `#883`, audit `#891`, `kr-wire` `203/204/205/306/132/180` (`#914`). `p346`/`#921` đã merge. | Live r7 [record](protocol/r7-f3-monhost132-and-f4-shop20-wine.md) đưa cả ba map vào arena; mỗi map nhận `S→C 132` hai role, không disconnect, nhưng `180/203/204/205/306` chưa phát với `Kind1(0)`. | Thêm trigger spawn/MonHost ban đầu cho `r8`, rồi đo `180/203/204/205/306`, boss và chuyển màn. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `kr-wire`:** `#866`, `#858`, `#877`, `#889`, `#896`, audit `#898`–`#900`, `kr-wire` F6 `321/174/553/418/419` (`#915`) và `CHOCOPacket` (`#918`). | Chưa có live Wine capture cho socket CHOCO, event hoặc CustomMap; các neo vẫn `kr_static`/candidate. | Merge `kr-service` router/dispatcher (`p326`, `p331`, `p332`, `p347`) rồi đo Wine CHOCO/event/CustomMap. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#920`–`#927`):** `main` ở `35456a33`; đã merge p346/`#921`, p354/`#922`, p324/`#923`, p353/`#924`, p356/`#926`, p355/`#927` cùng các PR trong dải. Live Wine [r7](protocol/r7-f3-monhost132-and-f4-shop20-wine.md) hoàn tất hai run: Co-op/PvE nhận `S→C 132` trên ba map; Shop nhận `S→C 20(14)` và render `CShopStageNew`.
- **Đã xác minh trong r7:** Run 1 chưa thấy client `180/203/204/205/306` sau `Kind1(0)`; report check đạt nhưng strict sequence còn báo lệch. Run 2 sau `S→C 20(14)` gặp guard `521`; `S→C 69` không mở MyPage.
- **Còn lại kế tiếp:** Thêm trigger spawn/MonHost ban đầu cho `r8`, nối các reply Shop/MyPage còn lại, rồi đo đủ ván B2 tới `175/180`; B4 CHOCO/F6/F7 vẫn chưa có live Wine capture.
