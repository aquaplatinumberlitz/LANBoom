# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **Waves AC–AF (`PR #886`–`#903`) đã merge**, tiếp sau W–AB. `p295`/`#886` (`emit_f4_profile_23`, opt-in `S→C 23`) và `p301`/`#892` (`allow_coop_single_team_start`) đều đã vào `main`. Wine `r5c`/`r5d` đạt `started-ok` trên bảy map; `r5b-type107` ghi nhận `C→S 104` trên năm map trước khi server chặn Start. Hàng đợi live là probe kết hợp `f2f3-f4-probe-r5` (`r5e-coop-pve` + `f4-b1-shop-mypage`).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE tĩnh:** Shop `23`/`573`/`297`/`38`/`109`/`20(14)`/`535`/`524`/`229`/`135`; MyPage `201`/`702`/`548`/`69`/`519`/`235`/`428`. `#897` là audit offline và `#903` là analyzer capture. Xem [cổng vào `#857`](protocol/f4-shop-mypage-entry-gates-re.md), [bắt tay `#867`](protocol/f4-packet23-and-shop-handshake-re.md), [catalog `#876`](protocol/f4-shop-catalog-and-lucci-check-re.md), [trang bị và pet `#880`](protocol/f4-mypage-equip-519-and-pet-428-re.md) và [mua và tặng `#885`](protocol/f4-shop-buy-535-and-gift-wire-re.md). | `p295`/`#886` đã merge opt-in `S→C 23`; chưa có live Wine capture. | Probe `f4-b1-shop-mypage`, rồi nối `566`/`428` và nghiệm thu hai client. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **RE tĩnh/offline parity đã xong**: [luật thắng `#852`](protocol/f2-bula-kart-baseball-win-rules-re.md), [tám họ lõi `#868`](protocol/f2-core-modes-win-rules-re.md), [kết quả `175`/`180` `#875`](protocol/f2-result175-and-score-banner-re.md), [đồng bộ `#884`](protocol/f2-special-mode-inround-wire-re.md), audit `#893` và catalog parity `#901`. | [Wine `r3`/`r4` `#830`](protocol/f2-wine-probe-r3-r4.md) và `r5c`/`r5d` mới chứng minh start/load; chưa có live authority. | Probe `r5e-coop-pve`, rồi đo luật thắng, đồng bộ và kết quả đủ ván. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE tĩnh/offline audit** về [loader FxMap `#864`](protocol/f3-large-grid-client-loader-re.md), [HP, sát thương và chuyển pha boss `#870`](protocol/f3-pve-boss-hp-damage-transition-re.md), [quyền `MonAction 204` cùng `132`/`180`/`203`/`205`/`306` `#881`](protocol/f3-pve-monaction-204-authority-re.md) và [bảng quái, tiến trình qua màn `#883`](protocol/f3-pve-monster-table-and-stage-progression-re.md), audit `#891`. | Đã merge `86`/`87`/`121` (`p278`, `#862`) và `p301`/`#892` cùng `#888`/`#895`; `r5b-type107` vẫn dừng trước khi tải ván. | Probe `r5e-coop-pve`, đo `104→121→153` qua spawn và xác minh quyền cập nhật, boss và lưới lớn. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **IDA/static RE và audit offline đã xong** về [quảng trường/messenger `#866`](protocol/f5-plaza-and-messenger-wire-re.md), [event `553`/`418` và CustomMap `666` `#858`](protocol/f6-f7-events-custommap-wire-flow-re.md), [room load/sync `#877`](protocol/f7-custommap-room-load-and-sync-re.md), CHOCO `#889`, F6 `#896`, audit `#898`/`#899`/`#900`. | Chưa có live Wine capture cho socket CHOCO, event hoặc CustomMap; các neo vẫn `kr_static`/candidate. | Capture các luồng này trên Wine, rồi nối socket/phòng và nghiệm thu `L`/`O1`/`S1`. |

---

## Theo dõi Wave đang chạy

- **Waves AC–AF đã merge (`#886`–`#903`):** `p295`/`#886` và `p301`/`#892` là opt-in Rust đã merge; `#889`, `#896`, `#901` là static/offline parity, còn `#897`–`#900` và `#902`–`#903` là audit/analyzer. [Bảng điều hành](PLAN.md#dashboard) giữ ranh giới evidence và việc còn lại.
- **Wine `r5c`/`r5d` (`p311`):** Bản ghi `docs/protocol/f2-wine-probe-r5.md` ghi nhận `started-ok` ở `Coloring01`, `CAPong01`, `Zombie04`, `RescueET01`, `CAhero01`, `Clover01` và `SnowyFields01`. Phạm vi mới là start, load, peer và mở journal; luật chơi, quyền quyết định và kết quả đủ ván chưa được xác nhận.
- **Wine `r5b-type107` (`p311`):** Trên `PopcadeB01`, `MonSnowBear07`, `MonGolem01`, `MonPen01` và `Zzolman01`, client qua menu, Team A ready và gửi `C→S 104`; cả năm dừng ở cổng một đội phía service trước khi tải vào ván. `p301` đã mở opt-in tương ứng nhưng chưa có capture mới.
- **Hàng đợi verify kế tiếp:** chạy `f2f3-f4-probe-r5` với `r5e-coop-pve` và `f4-b1-shop-mypage`; analyzer `#903` chỉ chuẩn bị đọc capture, không thay thế live Wine evidence.
