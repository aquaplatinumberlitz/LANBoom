# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **`origin/main` ở `7f5448aa`; đã merge `PR #928`–`#935`**, gồm Batch B1, r7 docs, Batch B2+B3, p359 F3 RE, p358 Shop 521/746 RE, Batch B4 F5/F6/F7, p360 và p361. Toàn bộ 10 nhánh `kr-service` đã merge. Live Wine r8 (`f2f3-f4-probe-r8`) ghi ở [record r8](protocol/r8-f3-spawn203204-and-f4-shop521746-wine.md).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + RE `20/69/521/746`:** `#857`/`#867`/`#876`/`#880`/`#885`/`#904`/`#919`/`#932`; p354/`#922`, p353/`#924`. | Live r8 xác nhận `C→S 521` rỗng, `C→S 746 → S→C 746` 4B trong `CShopStageNew`; cùng segment 114B còn `501`, guard 501, `523` và `544` 10B. | Nối các reply còn lại `535/229/519/235/428`, nghiệm thu 2 client và transaction/catalog. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + `f2_inround`:** `#852`, `#868`, `#875`, `#884`, audit `#893`, `f2_modes` `#901`, `kr-wire` `f2_inround` (`#913`). `p324` evaluator (`#923`) và analyzer luật thắng `p355` (`#927`) đã merge. | [Wine `r3`/`r4` `#830`](protocol/f2-wine-probe-r3-r4.md) và `r5c`/`r5d` chứng minh start/load ở 7 mode; chưa có live r7 B2 đủ ván. | Nối service evaluators/settlement (`p341`, `p348`) rồi đo đủ ván tới `175`/`180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction`:** `#864`, `#870`, `#881`, `#883`, audit `#891`, `kr-wire` `203/204/205/306/132/180` (`#914`), p346/`#921`, p359/`#931`. | Live r8: `PopcadeB01` (171 frame) và `Zzolman01` (170) nhận `S→C 203` 34B và `204` 3B cho cả A/B sau `121→197→196→153`, không crash/disconnect; `MonSnowBear07` timeout ở login lease. Placeholder `class=0, raw=0` chưa phát `C→S 132/180`. | Đo trigger gameplay tiếp theo, `180/205/306`, boss và chuyển màn; retry `MonSnowBear07` sau lease blocker. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `kr-wire`:** `#866`, `#858`, `#877`, `#889`, `#896`, audit `#898`–`#900`, `kr-wire` F6 `321/174/553/418/419` (`#915`) và `CHOCOPacket` (`#918`). | Chưa có live Wine capture cho socket CHOCO, event hoặc CustomMap; các neo vẫn `kr_static`/candidate. | Merge `kr-service` router/dispatcher (`p326`, `p331`, `p332`, `p347`) rồi đo Wine CHOCO/event/CustomMap. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#928`–`#935`):** `origin/main` ở `7f5448aa`; toàn bộ 10 nhánh `kr-service` queued đã merge. Bundle `f2f3-f4-probe-r8` build từ `7f5448aa53674a6ba59465d4f6699586ae876a8d`, SHA-256 `kr-service` `0867b73b238c7927830cf5e0e85a996fff99a6f6c131d8ef3e8e6c4d0fcb8804`.
- **Đã xác minh trong r8:** F3 Run 1 report check đạt; `PopcadeB01`/`Zzolman01` nhận `203`/`204` cho A/B, còn `MonSnowBear07` timeout trước phòng. F4 Run 2 sạch; `521`, `746→746`, rồi `501`/guard, `523` và `544` 10B được ghi nhận.
- **Còn lại kế tiếp:** Đo trigger gameplay `132/180/205/306`, boss/chuyển màn và retry map timeout; nối reply Shop/MyPage, transaction/catalog, đủ ván B2 tới `175/180`; B4 CHOCO/F6/F7 vẫn chưa có live Wine capture.
