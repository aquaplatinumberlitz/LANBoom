# Theo dõi tiến độ Full-Game (`Pha A` + `Pha B`)

> Bảng theo dõi tổng quan 2 pha hướng tới **Full-Game Parity (`F4 → F2 → F5 → F3 → F6/F7`)** cho `boom-kr-server`, được liên kết trực tiếp từ [PLAN.md#dashboard](PLAN.md#dashboard). Lịch sử PR/SHA chi tiết giữ tại [PLAN.md](PLAN.md) và sổ điều phối cục bộ gitignored `local/runs/codex-orchestrator/STATE.md`.
>
> **Cập nhật gần nhất:** 30/11 — **`origin/main` ở `ff38be7d`; đã merge `PR #942`–`#959`**, gồm F7 `268/666` RE (`#958`) và `COOP_DIAGNOSTIC_ROOM_MODES` `6`/`36` + `S→C 666 sub=27/28` (`#959`). Live Wine r14 (`f2f3-f4-probe-r14`) ghi ở [record r14](protocol/r14-b4-custommap666-chat-and-f2-mode6-36-wine.md).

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
| **`B1` (`F4` in-game)** | Shop, MyPage, túi đồ `219`/`224`/`225`/`313..317`, request `566` và hiển thị trang bị/pet | **Đã xong RE + `kr-wire` + `CShopStageNew::OnPacket` `0x01072b10`:** `#937`, `#943`, `#944`. | Live r10/r12 vượt sạch `521 → 746 → 501 → 523 → 505`, đóng popup thấy Shop sạch (`Lucci 80`, `"상품준비중"`) & tab `관심상품 : 0/40개`, giữ `mypage 69` / `38/548`. | RE/nối danh sách item Shop (`380`/`534`) + phản hồi MyPage `69` và mua/trang bị. |
| **`B2` (`F2` in-game)** | Mã mode, luật thắng và đồng bộ trạng thái trong các mode F2 | **Đã xong RE + factory `0xEEF020` / `CheckStart` `0x013899f0` / `team97`:** `#940`, `#953`, `#956`, `#959`. | **Live r13/r14 chốt `Coloring01:149` & `Zombie04:243` chạy với `S→C 86 room_mode=0`** (`r14` proof âm `mode=36/6` bị `0x013899f0` khóa Start). | Mở thêm `Larva:147`/`BigBattle:151` (`room_mode=0`) và đo kết trận `175/180`. |
| **`B3` (`F3` PvE — nặng nhất)** | Bảng nhảy `0xE5DE9C`, `MonAction`, spawn quái/boss, chuyển màn và lưới lớn | **Đã xong RE + `f3_monaction` + `122`/co-op `tick()`:** `#938`, `#945`, `#946`, `#954`. | **Live r12 (`MonGolem01:108` & `MonSnowBear07:146`) sống hết `25s` giao tranh có `HELP!` + `C→S 122` (`1`) + `132` relay sống + `203/204/582`, `0` ngắt.** | Đo giao tranh sâu hơn (`C→S 180`), đánh quái/boss và kết thúc màn PvE. |
| **`B4` (`F5`/`F6`/`F7` + `L`/`O1`/`S1`)** | `CHOCOPacket` (chat/bạn bè/bang/quảng trường), sự kiện trong client, tải CustomMap vào phòng | **Đã xong RE + envelope `mode=200` `268/666 sub=27/28` (`#958`) + UI trigger:** `#939`, `#947`, `#953`, `#956`, `#958`, `#959`. | **Live r14 nhận `C→S 268 sub=9` (`5B`) và trả `S→C 666 sub=27` (`9B`) tắt sạch `"확인중"` dưới `2s`**, đóng UI về Phòng và chạy chat **`C→S 18 → S→C 28`** (`CookieA : hello`, `135` TCP, `0` ngắt). | Thử tab `베스트` (`sub=10→28`), chụp F5 CHOCO (`730`/`763`), chat sảnh & F6 event sống. |

---

## Theo dõi Wave đang chạy

- **Đã xong (`#957`–`#959`):** `origin/main` ở `ff38be7d`. Bundle `f2f3-f4-probe-r14` (`3145d581...`) chứng minh **`S→C 666 sub=27` tắt sạch `"확인중"` trên `크리에이터 맵 리스트` + chat Phòng `18→28` hai chiều**, đồng thời **chốt hợp đồng `S→C 86 room_mode=0` cho 28 `game_type` F2 PvP qua `0x013899f0`**.
- **Còn lại kế tiếp (r15):** F5 CHOCO (`730`/`763` object-mode) + chat sảnh + `sub=10→28`, RE Shop catalog `.pkg` & MyPage `69`, F2 thêm mode (`Larva`/`BigBattle`, `175/180`), và F3 PvE sâu hơn.
