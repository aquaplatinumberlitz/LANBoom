# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 29/11 — **`origin/main` ở `74826845`; đã merge `PR #942`–`#951`**, gồm Wine r10 docs (`#950`) và `MonActionStep132Candidate` decode/host→peer relay (`#951`). Live Wine r11 (`f2f3-f4-probe-r11`) ghi ở [record r11](protocol/r11-f3-132-relay-snowbear-and-coloring-g149-wine.md).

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
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + `f2_inround` + evaluator/analyzer:** `#852`, `#868`, `#875`, `#884`, `#901`, `#913`, `#923`, `#927`, `#940`. | Live r10 (`r10-f2-active-modes`) đặt bom, nổ ô, hạ người (`142/127`, `158/159/170`); r11 (`Coloring01:149`) lộ `크리에이터 맵`/`오리지널 맵` & 2 đội, dừng ở `C→S 97`. | RE `(room_mode, game_type, team97)` và đo ván F2 tới `175/180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction` + gate/selector RE:** `#938`, `#945`, `#946`. | Live r11 relay sạch `132` (`6` frame trên `MonGolem01:108`, `4` frame `Kind1(1)` + `4` chim cánh cụt trên `MonSnowBear07:146` suốt `25s` không ngắt); `MonGolem01` gặp `C→S 122`/`tick` khi dính bóng nước. | Sửa `122`/co-op `tick` một đội và đo giao tranh sống + `180`/boss/chuyển màn. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + `kr-wire` + UI trigger RE + opt-in TLS:** `#939`, `#947`. | `enable_b4_live_probe=true` đã bật ở r9/r10; r11 xác nhận `Coloring01:149` mở nút `크리에이터 맵`/`오리지널 맵` ngay trong `CPrepareStage`. | Chạy kịch bản Wine bấm `크리에이터 맵`, gửi F5 chat (`763/259`) và event F6 qua TLS sống. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#942`–`#951`):** `origin/main` ở `74826845`. Bundle `f2f3-f4-probe-r11` (`68a64d59...`) xác minh **relay sống `C→S 132 → S→C 132`** (`MonGolem01:108` `6` frame + `MonSnowBear07:146` `4` chim cánh cụt/`4` frame suốt `25s` không ngắt) và phát hiện nút F7 `크리에이터 맵` ở `Coloring01:149`.
- **Còn lại kế tiếp (r12):** Sửa `C→S 122`/`tick` co-op một đội (`p379`), RE ma trận `(mode, game_type, team97, 크리에이터 맵)` (`p380`), và chạy Wine r12 (B3 giao tranh sống, B4 `크리에이터 맵`/chat, B1 duyệt tab Shop).
