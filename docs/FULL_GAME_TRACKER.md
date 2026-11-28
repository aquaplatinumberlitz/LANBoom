# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **Waves L–V (`PR #805`–`#854`) đã merge** (`A1`–`A7` đạt khung cốt lõi, `F3` lưới lớn `35` kích thước `#839`, RE tĩnh `B1`–`B4` `#809`–`#811`/`#821`–`#823`/`#831`/`#838`/`#845`/`#847`–`#849`/`#851`/`#852`, Wine `r3`/`r4` đạt `6` mode F2 `#830` + analyzer `#825`/`#854`); đang verify tuần tự **Wave T–V (`p262`–`p275`, ưu tiên `p278` co-op `86/87/121`)** và chạy **Wave W (`p279`–`p283`)**.

## Nguyên tắc 2 Pha (A + B)

- **Pha A — Khung hệ thống (Backend / DB / WebShop / CLI / `kr-wire` tĩnh / Pack):** Đưa toàn bộ API quản trị, Schema 7–9, kiểm định policy fail-closed, `WebShop` read-only + hành động cục bộ, `kr-admin` ops, và bộ xuất map/table tĩnh lên mức hoàn chỉnh, bảo đảm M0–F1 mặc định luôn byte-identical.
- **Pha B — Chơi thật Full-Game trong `CA.exe` (IDA + Wine capture + `room_io.rs` sống + Nghiệm thu client thật):** Xác minh trên `CA.exe` + Wine capture hai chiều, nối wire sống vào lõi phòng (`room_io.rs` / `kr-wire`) và nghiệm thu client thật cho 4 cụm lớn (`B1..B4`). Mọi neo IDA chưa có Wine capture đều giữ nhãn `candidate`/`unmeasured`.

---

## Pha A — Phần khung (`A1..A7`)

| Hạng mục | Phạm vi | Trạng thái sau Wave V | Chốt đã merge / Điểm cần lưu ý |
|---|---|---|---|
| **`A1` (`F4`)** | Kinh tế, Schema 7/8, 9 policy mở rộng, WebShop, `kr-admin`, neo shop | **Đạt khung đầy đủ** | `kr-wire` `F4_SHOP_ANCHORS`/`Stage20ProfileSetter` (`#805`, `#826`), `F4SecurityKitsRuntime` + `PlayerSecurityKitsStatus` (`#796`, `#842`), `WebShop` `/api/v1/f4/anchors-status` (`#832`), `kr-admin f4-*` (`#803`, `#808`, `#834`), chờ verify `p267`/`p269`/`p280` |
| **`A2` (`F2`)** | Danh mục `122` map/`18` họ, `room_modes*`, pack `f2-optin`, tile | **Đạt khung đầy đủ** | `room_modes` `15` họ/`97` map + evaluators + `F2_MODE_ANCHORS`/`Bula` (`#800`, `#806`, `#820`, `#829`, `#846`), `supported_f2f3_probe` (`#819`), `43` tile an toàn `Baseball`/`Kart` + catalog hashes (`#836`), `WebShop` & CLI (`#832`, `#834`), chờ verify `p265`/`p279` |
| **`A3` (`F3`)** | `699` map/`180` họ, `F3PveRegistry` sống, WebShop, pack `f3-optin` | **Gần hoàn tất khung** | `CP405 MonAction` + `0xE5DE9C`/`204`/`132`/`180` (`#799`, `#824`, `#843`), multi-stage & `Owner::open` (`#801`, `#812`, `#817`), `terrain.rs` opt-in `35` lưới lớn (`#839`), WebShop (`#802`), chờ verify `p266` (`allow_large_f3_grids`) & `p273`/`p275`/`p281` |
| **`A4` (`F5`)** | Schema 9, `account_worker/social`, `choco_chat.rs`, CLI/Web | **Đạt khung đầy đủ** | Khung core sống `#780`/`#787`, `F5NoteInbox` (`#815`, `#850`), `f5_social.rs` `CHOCOPacket` (`#828`), `account_serving` snapshot (`#840`), WebShop `/api/social/choco-anchors-status` (`#844`), chờ verify `p274` (`#849`) |
| **`A5` (`F6`)** | 19 hệ thống core + 25 mở rộng (trừ `PCRoomBenefit`), `f6_runtime` | **Đạt khung đầy đủ** | Core `/api/v1/events-status` & `F6EventStatusSnapshot` (`#759`, `#816`), `kr-wire/f6_events.rs` `553`/`418` (`#837`), `account_serving` snapshot (`#840`), `kr-admin f6-events-summary` (`#834`), WebShop `#844`, `PR #853` (`p260`), chờ verify `p271` |
| **`A6` (`F7`)** | Spec `F7`, `kr-wire/custom_map.rs`, `CustomMapStore`, WebShop & CLI | **Đạt khung đầy đủ** | `Type 666` & subtype `19..38` (`#835`), `CustomMapStore` `check_hash_value`/`search_maps`/`good_vote`/`publish` (`#813`, `#841`), WebShop `#813`/`#844`, chờ verify `p262` (`f7-wire-anchors-status`) |
| **`A7` (Pack/DB/UI)** | Bảng dữ liệu `CP404`/`CP405`, `boom-re-l10n`, `kr-admin` | **Đạt nền CI** | `tools/kr_table_decode.py --check` (`PR #783`), `f2-f3-tile-grid-census` [tài liệu](content/f2-f3-tile-grid-census.md), `boom-re` `d41d95d` |

---

## Pha B — Chơi thật Full Game trong `CA.exe` (`B1..B4`)

| Cụm | Nội dung trong `CA.exe` | RE tĩnh (IDA / Pack) | Wine capture & Nối wire sống (`room_io.rs`) | Còn lại để đóng |
|---|---|---|---|---|
| **`B1` (`F4` in-game)** | Shop trong trận, túi đồ `219`/`224`/`225`/`313..317`, request `566`, hiển thị trang phục/trang trí/pet | **Đã xong RE shop + projection mỹ phẩm/pet** ([shop `#809`](protocol/f4-shop-ingame-wire-re.md), [projection `106`/`291`/`428` `#845`](protocol/f4-cosmetics-visual-projection-re.md)); đang RE gate vào `Shop`/`MyPage` (`p282`) | Đã có `p269` (neo `106`/`428`) chờ verify; chưa capture thao tác mua/đeo/pet trên Wine sau `#668` | Chốt gate `Shop`/`MyPage` (`p282`) -> capture `wine-f4-b1` -> nối `106`/`428`/`566` -> nghiệm thu 2 client |
| **`B2` (`F2` in-game)** | Mã mode & luật thắng thật cho `Zombie`, `Coloring`, `Hamster`, `Popcade`, `Gumiho`, `SuperFighter`, `Baseball`, `Kart`, `Bula` | **Đã xong RE `Bula`, `Baseball`/`Kart` tiles, `86`/`87` mode, Team UI & win rules** (`#810`, `#822`, `#831`, `#838`, `#847`, `#851`, [win rules `#852`](protocol/f2-bula-kart-baseball-win-rules-re.md)) | **Wine `r3`/`r4` (`#830`)** đạt **6 mode** + analyzer `#854`; `p272` giải thích `86 +8`/`87 +4` & FxMap Team count; **`p278`** đang nối `diagnostic_coop_room_mode` vào `room_io` | Merge `p278` -> chạy `wine-f2f3-r5` (`Popcade` mode `19`, `CAPong01`, v.v.) -> nối luật thắng sống |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, giao quyền `MonAction` (`204`/`132`/`180`), spawn quái/boss, chuyển màn và 65 họ map lưới lớn | **Đã xong RE `0xE5DE9C`, `65` họ lưới lớn, `Start 121`/spawn `203`/`205`/`306`, và Team UI** (`#811`, `#823`, `#831`, `#838`, `#847`, [`121`/spawn `#848`](protocol/f3-pve-start121-and-spawn-re.md), [`86/87` mode `#851`](protocol/f2-f3-room-mode-setter-and-team-ui-re.md)) | Đã có `terrain` `35` lưới lớn (`#839`), analyzer `#854`, `p273`/`p275`/`p281`; **`p278`** nối mode `14` cho `86`/`87`/`121` | Merge `p278` -> chạy co-op `wine-f2f3-r5` bắt `104 -> 121 -> 153 -> 203/204/132/180` -> nối `MonAction`/boss/lưới lớn |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, load CustomMap vào phòng | **Đã xong RE nền `B4` & `CHOCOPacket` framing** ([B4 `#821`](protocol/f5-f6-f7-ingame-wire-re.md), [`CHOCOPacket` 1+36B/XOR `#849`](protocol/f5-choco-packet-framing-re.md)); đang RE `F6`/`F7` trigger/load (`p283`) | Đã nối neo tĩnh `F5`/`F6`/`F7` (`#828`, `#835`, `#837`, `#850`) + `p274`; chưa capture socket `CHOCO` hay CustomMap vào phòng | Đóng `p283` -> capture Wine chat/quảng trường/sự kiện/CustomMap -> nối socket/room & nghiệm thu `L`/`O1`/`S1` |

---

## Theo dõi Wave đang chạy

- **Waves L–V (`#805`–`#854`):** Đã merge hoàn chỉnh (`A1`–`A7` khung Pha A + RE tĩnh `B1`–`B4` gồm `#845` `106`/`428`, `#847`/`#851` `86 +8`/`87 +4` + FxMap Team UI, `#848` `121`/spawn, `#849` `CHOCOPacket`, `#852` win rules, và `#854` analyzer `r5`).
- **Hàng đợi verify tuần tự & `PR #853`:** [PR #853](https://github.com/aquaplatinumberlitz/boom-kr-server/pull/853) (`p260` `f6_runtime`) đang chờ CI; `p266` đang verify; kế tiếp `p278` (ưu tiên ngay khi xong) + `p267`, `p269`, `p270`, `p271`, `p265`, `p262`, `p273`, `p274`, `p275`.
- **Đang chạy song song (`p275`, `p278` + Wave W `p279`–`p283`):** `p278` nối `diagnostic_coop_room_mode` (`86`/`87`/`121`), `p279` (`f2_modes`), `p280` (`inventory`), `p281` (`f3_pve_runtime` spawn tracker), `p282` (IDA `Shop`/`MyPage` gates), và `p283` (IDA `F6`/`F7` trigger/load flow).
