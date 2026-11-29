# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **`origin/main` ở `8d3d2cbc`; đã merge `PR #936`–`#941`**, gồm Wine r8 docs (`#936`), Shop `501/523/544` RE (`#937`), NPC `203` RE (`#938`), `enable_b4_live_probe` (`#939`), `enable_f2_special_mode_authority` (`#940`) và nối r9 (`#941`). Live Wine r9 (`f2f3-f4-probe-r9`) ghi ở [record r9](protocol/r9-f3-basicmon203-f4-shop501523-and-f2-special-wine.md).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + RE `20/69/521/746/501/523/544`:** `#857`/`#867`/`#876`/`#880`/`#885`/`#904`/`#919`/`#932`/`#937`. | Live r9 xác nhận đi qua sạch `521 → 746/S→C 746 → 501 → 523 → 544 (10B)` không ngắt; cụm tiếp theo lộ trên wire là `744 (4B) + 745 (0B) + 505 (1B)`. | RE `744/745/505` + CMyPageDialog opener, nối đầy đủ cụm init Shop, transaction/catalog và 2 client. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + `f2_inround` + evaluator/analyzer:** `#852`, `#868`, `#875`, `#884`, `#901`, `#913`, `#923`, `#927`, `#940`. | [Wine `r3`/`r4`](protocol/f2-wine-probe-r3-r4.md) và r9 (`Coloring01`, `CAPong01`, `Zombie04` `enable_f2_special_mode_authority`) vào trận tới `01:48–01:49` không ngắt; r9 chạy passive. | Đo ván có hành động trong trận (`229/231/182`) tới `175/180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction` + template `203`:** `#864`, `#870`, `#881`, `#883`, `#891`, `#914`, `#921`, `#931`, `#938`, `#941`. | Live r9 (`PopcadeB01`/`Zzolman01`) nhận `S→C 203` thật (`stage=0, selector=4 CGONpcBasicMon, raw=(4,4, key=201)`) + `204` không crash tới `01:47`; chưa thấy quái render hay `C→S 132/180`. | RE dispatch gate khiến `203` selector `4` render quái + phát `132/180/205/306`, boss và chuyển màn. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `kr-wire` + opt-in TLS probe:** `#866`, `#858`, `#877`, `#889`, `#896`, `#915`, `#918`, `#933`, `#939`. | Flag `enable_b4_live_probe=true` đã bật ở r9 Run 2 (Tomb12/Shop); chưa có kịch bản kích hoạt CHOCO/F6/F7 nên chưa phát sinh frame B4. | Chạy kịch bản Wine kích hoạt CHOCO, event F6 và CustomMap F7 qua TLS sống. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#936`–`#941`):** `origin/main` ở `8d3d2cbc`. Bundle `f2f3-f4-probe-r9` build từ `8d3d2cbcb0c7d9d026aaff56e4b3e3447ff0f7f2`, SHA-256 `kr-service` `68ffe681ac3b2e9849acd7d4feb63a0422311892c036933561e008488613c1d5`.
- **Đã xác minh trong r9:** B3 `PopcadeB01`/`Zzolman01` qua report check nhận `203` (`selector=4, key=201`)/`204` không crash; B1 Shop vượt sạch `521 → 746 → 501 → 523 → 544` trước khi lộ cụm `744/745/505`; B2 `Coloring01`/`CAPong01`/`Zombie04` giữ phiên sạch với `enable_f2_special_mode_authority`.
- **Còn lại kế tiếp:** RE `744/745/505`, `CMyPageDialog` opener và `203` dispatch gate; sau đó build `r10` để vào Shop trọn vẹn, render NPC/nhận `132/180`, chốt ván `B2` tới `175/180` và kích hoạt capture `B4`.
