# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **`origin/main` ở `41086203`; đã merge `PR #942`–`#949`**, gồm Wine r9 (`#942`), MyPage/`581` RE (`#943`), Shop `744/745/505` RE (`#944`), NPC `203` gate RE (`#945`), `115E090`/mode/selector RE (`#946`), B4 UI triggers RE (`#947`), Shop `744/745/505/581` wiring (`#948`) và map selector `203` (`#949`). Live Wine r10 (`f2f3-f4-probe-r10`) ghi ở [record r10](protocol/r10-f3-mongolem132-f4-shop-and-f2-active-wine.md).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + RE `20/69/521/746/501/523/544/744/745/505/581`:** `#937`, `#943`, `#944`. | Live r10 (`f4-b1-shop-r10-2`) vượt sạch `521 → 746 → 501 → 523 → 544 → 744 → 745 → 505`, mở màn hình Shop (`Lucci 80`) không còn `errorcode=10`. | Tương tác tab/mua trong Shop, opener MyPage, transaction/catalog và 2 client. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + `f2_inround` + evaluator/analyzer:** `#852`, `#868`, `#875`, `#884`, `#901`, `#913`, `#923`, `#927`, `#940`. | Live r10 (`r10-f2-active-modes`) với `--active-keys` đặt bom, nổ ô, hạ người (`142/127`, `158/159/170`) trên `Coloring01`/`CAPong01`/`Zombie04`; chưa phát `229/231/182` với `row+41=1`. | Thử `Coloring01` với `game_type=149` và đo ván tới `175/180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction` + gate/selector RE:** `#938`, `#945`, `#946`. | Live r10 (`MonGolem01`, `mode=14, game_type=108`) **render 12 MiniGolem + Host A phát 9 frame `C→S 132` (`29B` + `9B`)**; `PopcadeB01`/`Zzolman01` (`mode=0, 107`) nhận `203(33,201)`/`204`. | Relay `132` tới peer B, thử `MonSnowBear07` (`146`), đo `180`/boss/chuyển màn. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `kr-wire` + UI trigger RE + opt-in TLS:** `#939`, `#947`. | `enable_b4_live_probe=true` đã bật ở r9/r10; RE `p374` đã chỉ rõ trigger UI cho F5 (`763/259`), F6 (`321->174`) và F7 (`666`). | Chạy kịch bản Wine kích hoạt F5 chat (`763/259`), event F6 và CustomMap F7 qua TLS sống. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#942`–`#949`):** `origin/main` ở `41086203`. Bundle `f2f3-f4-probe-r10` build từ `410862038dffb92c3a4b86e22a813bb0bd051da1`, SHA-256 `kr-service` `22ce05d6d20c70e71c71a70972928d62abfdf247d365e0197a48b4f0785831b1`.
- **Đã xác minh trong r10:** B1 mở trọn Shop vượt `744/745/505`; B3 `MonGolem01` (`mode=14, game_type=108`) render 12 MiniGolem + Host A phát 9 gói `C→S 132`; B2 `--active-keys` đặt bom/hạ người; B4 RE `p374` xong UI trigger.
- **Còn lại kế tiếp:** Relay `C→S 132` qua `room_io`, thử `MonSnowBear07:146` và `Coloring01:149`, tương tác bên trong Shop và kích hoạt live F5/F7 B4.
