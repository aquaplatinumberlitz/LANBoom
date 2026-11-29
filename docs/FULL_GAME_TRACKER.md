# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **Đã merge tới `PR #919` (`05270711`).** Live Wine `r5e-coop-pve` (`#907`) vào arena sống `3/5` map co-op; live Wine `f4-b1-profile23-v2` (`#910`, `#911`) mở `+0xF8` và hoàn tất bắt tay `Shop 573→297(1)→38→109` + `MyPage 548+69`. Các codec `kr-wire` (`#904`, `#913`, `#914`, `#915`, `#918`, `#919`), `f3_monaction_relay` (`#908`) và RE `S→C 20`/`69`/`0xDA2DD0` (`#916`) đã vào `main`. Hàng đợi `kr-service` (`p346`, `p353`, `11` nhánh queue) và `r7` Wine probe đang chạy.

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + RE `20/69`:** `#857`/`#867`/`#876`/`#880`/`#885`, [RE `S→C 20` & MyPage `#916`](protocol/f4-shop20-and-mypage-reply-re.md), `kr-wire` Shop/MyPage (`#904`) & equip/pet `428` (`#919`). | `p295`/`#886` + `p344`/`#910` + [Wine v2 `#911`](protocol/f4-b1-shop-mypage-wine-v2.md) đã mở `+0xF8`, MyPage phát `548+69`, Shop hoàn tất `573→297→38→109`. | Nối `emit_f4_shop_20_reply` (`p353`/`p354`) cho `r7`, rồi `535/229/519/235/428` và nghiệm thu 2 client. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + `f2_inround`:** `#852`, `#868`, `#875`, `#884`, audit `#893`, `f2_modes` `#901`, `kr-wire` `f2_inround` (`#913`), `175/180` (`#917`) chờ re-verify. | [Wine `r3`/`r4` `#830`](protocol/f2-wine-probe-r3-r4.md) và `r5c`/`r5d` chứng minh start/load ở 7 mode; chưa nối in-round/win authority sống. | Merge `kr-service` evaluators/settlement (`p324`, `p341`, `p348`) rồi đo đủ ván tới `175`/`180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction`:** `#864`, `#870`, `#881`, `#883`, audit `#891`, `kr-wire` `203/204/205/306/132/180` (`#914`). | `p301`/`#892` + [Wine `r5e` `#907`](protocol/f3-wine-probe-r5e.md) vào arena sống `3/5` map (`PopcadeB01`, `MonSnowBear07`, `Zzolman01`); `f3_monaction_relay` (`#908`) đã merge. | Merge `p346` (`emit_f3_monhost_132`) + `p337`, đo `r7` spawn `132/180/204`, boss và chuyển màn. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `kr-wire`:** `#866`, `#858`, `#877`, `#889`, `#896`, audit `#898`–`#900`, `kr-wire` F6 `321/174/553/418/419` (`#915`) và `CHOCOPacket` (`#918`). | Chưa có live Wine capture cho socket CHOCO, event hoặc CustomMap; các neo vẫn `kr_static`/candidate. | Merge `kr-service` router/dispatcher (`p326`, `p331`, `p332`, `p347`) rồi đo Wine CHOCO/event/CustomMap. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#904`–`#919`):** Live Wine [r5e-coop-pve `#907`](protocol/f3-wine-probe-r5e.md) vào arena `3/5` map; [f4-b1-profile23-v2 `#911`](protocol/f4-b1-shop-mypage-wine-v2.md) mở `+0xF8` và hoàn tất bắt tay `Shop 573→297→38→109` + `MyPage 548/69`. Đã merge `kr-wire` (`#904`, `#913`, `#914`, `#915`, `#918`, `#919`), `f3_monaction_relay` (`#908`), Lobby `585/573→297/201` (`#910`), RE `S→C 20`/`69`/`0xDA2DD0` (`#916`), sửa flake test `RateLimited` (`#912`), và bộ công cụ `#906`/`#909`.
- **Đang chạy:** `verify-p346-2` (`emit_f3_monhost_132`), `p353` (`emit_f4_shop_20_reply`, xong code chờ `p354`), `p354` (RE `0x9C8DF0`/`0xDA2DD0`/`0x125E5AD`), và `PR #917` (`p335` `f2_result175`, đã rebase chờ re-verify).
- **Còn lại kế tiếp:** Hàng đợi `11` nhánh `kr-service` (`p324`–`p326`, `p331`–`p332`, `p336`–`p337`, `p341`–`p342`, `p347`–`p348`) -> build `f2f3-f4-probe-r7` -> chạy live Wine đo `MonHost 132` Co-op/PvE và `S→C 20(14)` Shop stage entry, sau đó đo B2 win-rules và B4 CHOCO/F6/F7.
