# Kế hoạch server giả lập KR 00967

Nguồn chuẩn của project `boom-kr-server`; bản nhập từ plan đã được dsh1/dsh2 review tại `1eee46d`.

<a id="dashboard"></a>
## Bảng điều hành

**Mỗi phiên chỉ cần đọc mục này.** Tra các mục khác theo anchor; gate K0–K7 và RE cũ ở [PLAN_ARCHIVE](PLAN_ARCHIVE.md).
Các dòng ở đây được **ghi đè**, không nối thêm; lịch sử checkpoint ở manifest, PROTOCOL và [HISTORY](HISTORY.md).
Codex cập nhật bảng trạng thái và danh sách việc khi xong một bước hoặc đổi blocker. Claude cập nhật đích và thứ tự
theo quyết định của chủ dự án. Theo dõi tổng thể 2 pha xem thêm [FULL_GAME_TRACKER.md](FULL_GAME_TRACKER.md); điều phối cục bộ ở `local/runs/codex-orchestrator/STATE.md`. Cập nhật: **29/11, Wave A–V (`PR #704`–`#854`) đã merge (Full 100% F1 ĐÃ ĐẠT; khung `A1`–`A7` hoàn chỉnh qua `#832`–`#846`, `#850`; `F3` lưới lớn `35` kích thước `#839` & spawn `#843`; `RE` `B1` mỹ phẩm/pet `#845`, `B2`/`B3` `86 +8`/`87 +4` & FxMap Team UI `#838`/`#847`/`#851`, win rules `#852`, `F3` `121`/spawn `#848`, `B4` `CHOCOPacket` `#849`; Wine `r3`/`r4` `6` mode `#830` + analyzer `#854`; đang nối co-op `86/87/121` `p278` cho `r5` & Wave W `p279`–`p283`).**

**Đích giai đoạn 1** ([chi tiết](#delivery-target)): **ĐÃ ĐẠT** (dịch vụ nội bộ bền vững, Internet thật, 50 người đồng thời, tối thiểu 8 phòng và chế độ thường trên sáu map ladder với tập item G1; đóng gói phát hành qua PR `#597`, `#598` và bản vá WinBoat PR `#602`).
**Đích giai đoạn 2 ([Full 100% F1 Trận thường đầy đủ](#f1-normal-battle)):** **ĐÃ ĐẠT** (`214/214` map `F1-a`, đủ họ item `F1-b`, nhân vật lớp A/B/C `F1-c` với `4000/5000` qua Wine `f1c-v4-chars2`, phương tiện `F1-d` 5 xe Wine + 22 `Ship/*`, và `95/95` map `F1-e` với `PangLand03`/`CaJJ_Space02` hoàn tất ván tới `86->241` và `room_count=0` ở [v2](evidence/item-families/f1-full-wine-accept-v2.json) và [v3](evidence/item-families/f1-full-wine-accept-v3.json)). **Đích kế tiếp: F4 → F2 → F5 → F3 → F6.** F7 map tự tạo đã vào [lộ trình](#full-game-roadmap), hình thức chốt sau.
[Bước 0](content/classification.md) hoàn tất; `F1-a` đạt [214/214 map](protocol/terrain.md#f1a-ida-round5) (`PR #632`, `#636`), `F1-b` đạt Wine `Cookie07` (`CP394`, `CP396`, `Sensor`/`Shield` `PR #637`, `RemoteBomb`/`Drill` `PR #641`/`#652`), `F1-c` đạt Wine `Tomb12` `A:4000,B:5000` (`PR #642`/`#647`/`#655`/`#658`), `F1-d` đạt `CP397` (`40..44`) + `22` `Ship/*` (`PR #627`), `F1-e` xuất đủ `95/95` script (`PR #644`), `BigBattle` `19x17` (`PR #653`), `PangLand03` (`PR #652`) và `CaJJ_Space02` (`PR #655`, `f1e-space-v3`); [F4](#full-game-roadmap) đang triển khai trên nền Schema 7 + `AccountService` + `finish_match_settled` (`PR #604`, `#607`), exporter `8.316` mục (`PR #654`), cụm IDA `F4-0` (`PR #656`, `#657`) và spec `F4-b/c` (`PR #659`).

| Mốc | Trạng thái | Còn lại |
|---|---|---|
| M0–M3 nền tảng, phòng cố định, trận hai người | Đạt trong phạm vi đã ghi | Không |
| M4 bốn và tám người | Đạt phần đội cố định và Manner | Free 1v7 là giới hạn đã biết, không retry |
| M5 tài khoản | [M5b đạt giai đoạn 1](protocol/auth-session.md#rust-db-account-profiles): hồ sơ DB cho account mới, hai ván, native DB/hàng đợi và login KR sau phục hồi | Hồ sơ ban đầu bằng 0; persistence nhân vật/kết quả thuộc M6, mở rộng progression/inventory thuộc giai đoạn sau |
| [N1](#rust-n1) Internet thật | **Đạt phạm vi giai đoạn 1** (CP264 + N1R-b + `PR #595` VPS ARM64 qua 4G) | N1b direct UDP qua hai NAT đổi cổng âm (không retry); kiểm O1 ngoài lab trên 2 mạng Internet độc lập do chủ dự án thử 5 phút |
| [R1](#rust-r1) lõi phòng | Đạt refactor và hồi quy native cho profile 2/4/8 người và account | Không mở rộng tính năng |
| M7 phòng tổng quát | M7a–e đạt phòng, lựa chọn, roster hiện hành và active EOF trong phạm vi đã đo | M5b và N1R-b đã đạt |
| [G1](#rust-g1) sáu map và tập item đã cắt | **Đạt acceptance giai đoạn 1** theo [ma trận tám tiêu chí](evidence/rust-service/g1-acceptance-matrix.json): sáu map/roster trong phạm vi, kim/cứu, item nền/MaxPower, ma trận Shoe/Punch, drop đã cắt, từ chối nhân vật giữ phiên và client Việt hai vòng trên Rust | Giữ giới hạn từng route/native và raw cleanup; mở rộng map/item/nhân vật chuyển sang `F1` |
| M6 lưu kết quả, thưởng 0 | [Đạt acceptance giai đoạn 1](protocol/life-results.md#rust-match-journal-serving): journal, nhân vật, native/relogin, kill/busy và CLI | Inventory, progression và economy thuộc giai đoạn sau |
| L1 UTF-8, Claude phụ trách, Codex thực thi | **Đạt phạm vi giai đoạn 1**. [L1a chọn 949x](content/client-language.md#utf8); Rust lưu tên account UTF-8 và chuyển chat sảnh/phòng. [CP370](evidence/checkpoints/records/CP370.json) xác nhận hai bản vi/ko cùng phòng có dấu, chat có dấu hai chiều và chơi một ván tới kết quả. Hai ảnh `OneClick_Back_{vi,en}` đã ghép sạch vào gói `LANBoom` (PR #598). | Ảnh bổ sung, IME Hàn thật và nghiệm thu `en` đầy đủ để sau giai đoạn 1; start ván hai theo dõi riêng ở `#502`. |
| M8 vận hành | **Đạt acceptance giai đoạn 1 (23/11, PR #595; #523 đã đóng).** Soak13 sạch (4,17 giờ, 528 ván, 0 delivery/DB/owner/authority error, 4 backup/restore) và `real-load26` đạt `80s` liên tục ở đỉnh `50` người / `8` phòng / `290` route (0% rơi gói, `journal complete=16`, `0` lỗi DB, `0` opcode 59) song song 2 ván native Win10 (`vi`) + Wine (`ko`) qua 4G tới VPS ARM64. | Kiểm tra ngoài lab (2 mạng Internet độc lập + SmartScreen trên máy Windows sạch) do chủ dự án thực hiện sau PR #597 / PR #598. |
| [O1 / S1](#full-game-roadmap) & Phát hành | **O1 (`#558`), S1, `BoomServer` (PR #597, đóng `#567`) và `LANBoom` (PR #598, [CP393](evidence/checkpoints/records/CP393.json)) đã merge.** `BoomServer.exe` đóng gói sẵn `pack-data/` (không cần thư mục game), đạt Wine NAT/relay S1 E2E và smoke GUI native trên Windows 10 VM (`Online: 2 người · Phòng: 1`, backup verify schema 6, tray, dừng sạch). `LANBoom.exe` hỗ trợ thêm/xóa S1, tự quét LAN mDNS, hai relay offer O1 2P và cầu relay gameplay S1 trong companion (`relay_tests` đạt). | Follow-up: automation match/chat 2 chiều O1 2P trên Wine, ẩn khung nhập ID/PW của riêng `CA.exe` ở Phòng riêng, và kiểm ngoài lab (2 mạng Internet + SmartScreen). |

**Thứ tự việc hiện hành (sau Giai đoạn 1):**

1. **Giai đoạn 2 — Full 100% F1: ĐÃ ĐẠT ([chi tiết](#f1-normal-battle), [closeout v3](evidence/item-families/f1-full-wine-accept-v3.json)):**
   - `F1-a`: **214/214 map** (100% pack trận thường + `Tent ray_ports` `PR #626` + `Island`/`Soul`/`ExBula` `PR #632`/`#636`); `F1-b`: `Sensor`/`Shield` (`PR #637`), `RemoteBomb`/`Drill` (`PR #641`/`#652`), `Dart`/`Group 11`/`Spring` (`PR #624`); `F1-c`: Class C `4000/5000` qua Wine `f1c-v4-chars2` (`PR #635`/`#642`/`#647`/`#655`/`#658`); `F1-d`: `5/5` xe Wine (`CP397`) + `22` `Ship/*` (`PR #627`); `F1-e`: xuất đủ `95/95` script (`PR #644`), `19x17` `BigBattle` (`PR #653`), `PangLand03` (`PR #652`) và `CaJJ_Space02` (`PR #655`, `f1e-space-v3`).
2. **Đợt hiện hành — `F4` (Hồ sơ, túi đồ, trang trí, cửa hàng & O1 `--unlock-all`):**
   - Đã merge: Schema 7 + `AccountService` (`PR #604`, `#607`), `tools/kr_f4_catalog_export.py` (`8.316` mục, `720` cấp, `O1 --unlock-all`, `PR #654`), spec F4-0/F4-b/c (`PR #656`, `#657`, `#659`), backend & nhúng `web_shop` (`PR #661`, `#666`), wire + Wine `S->C 135` (`PR #662`, `#664`, `#665`), deep-dive IDA Wave 2–6 (`PR #663`, `#667`, `#670`, `#673`, `#677`: `sub_11CE930`/`313..317`/`CShopStageNew`/`sub_125D190`/`S->C 20`/record 544B `sub_AE6330` `Lv.%3d`), probe Wine UI (`PR #668`), `web_shop` UI & `kr-player` (`PR #669`, `#671`, `#674`), đóng gói `web_shop_url` & `--unlock-all` (`PR #672`, `#676`), E2E khép kín `standard` (`PR #675`), O1 `unlock_all` (`PR #678`), và Wave 7 opt-in `project_own291_level` (`PR #679`) + [nghiệm thu Wine `Lv.  2`](protocol/life-results.md#f4a-own291-level-wine-accept).
   - Đang mở (Full-Game `F4 → F2 → F5 → F3 → F6` + bản địa hóa `boom-re-l10n`):
     - **`F4` (Wave 8a/b/c + Extended 9/9):** [runtime Rust](architecture/f4-economy-service.md) Schema 8 & O1 (`PR #684`, `#687`), `own291` `Lv.  2` + `16.6%` (`PR #685`, `#686`), [cosmetics matrix](content/f4-cosmetics-projection-spec.md) & `F4_SHOP_ANCHORS`/`Stage20` (`PR #715`, `#727`, `#805`, `#826`), WebShop & `/api/v1/f4/anchors-status` (`PR #744`, `#771`, `#779`, `#787`, `#794`, `#832`), 9 policies & `f4_security_kits` (`#731`, `#778`, `#788`, `#796`, `#842`), `kr-admin` (`#739`, `#803`, `#808`, `#834`), Config (`#743`–`#780`), [IDA `B1` `#809`/`#845`](protocol/f4-cosmetics-visual-projection-re.md); chờ `p282` + Wine.
     - **`F2` (`F2-0..F2-5`):** [danh mục `122` map / `18` họ](content/f2-mode-catalog.md) (`PR #680`), tile census (`PR #716`, `#836`), `21` họ `F2?` (`PR #717`), `S->C 185` + [adapter `f2-runtime`](protocol/f2-f5-f3-ida-anchors.md#f2-runtime-adapter) (`PR #696`, `#701`), `room_modes` `15` họ/`97` map + evaluators + `Bula` (`PR #728`, `#735`, `#765`, `#785`, `#793`, `#800`, `#806`, `#820`, `#829`, `#846`), `kr_pack_export` (`#818`, `#819`, `#827`, `#836`), WebShop/CLI (`#832`, `#834`), [IDA `B2`](protocol/f2-bula-kart-baseball-win-rules-re.md) (`#810`, `#822`, `#831`, `#838`, `#847`, `#851`, `#852`); [Wine `r3`/`r4` `#830`](protocol/f2-wine-probe-r3-r4.md) + analyzer `#854`; chờ `p278` -> `r5`.
     - **`F5` (`F5-0..F5-7`):** Schema 9 (`PR #694`), wire `474`/`633` + `CHOCOPacket` (`PR #697`, `#770`, `#828`), `F5NoteInbox`/snapshot (`PR #697`, `#774`, `#780`, `#815`, `#840`, `#850`), [`kr-admin`](OPERATIONS.md#social-admin) (`PR #703`, `#766`), `web_shop` & `/api/social/{chat-status,policy-status,choco-anchors-status}` (`PR #714`, `#730`, `#744`, `#787`, `#844`), `choco_chat.rs` (`PR #721`, `#737`, `#850`), Config (`PR #757`, `#762`), `6` họ `LobbySquare*` (`PR #722`), [IDA `B4` `#821`/`#849`](protocol/f5-choco-packet-framing-re.md); chờ capture.
     - **`F3` (`F3-0..F3-3`):** [danh mục `699` map / `180` họ](content/f3-pve-catalog.md) (`PR #690`), [ma trận](content/f3-script-authority-matrix.md) (`PR #693`), [probe Wine](content/f3-pve-authority-design.md) (`PR #699`, `#700`), `8` họ `F3?` (`PR #719`), `f3_pve_policy.rs` (`PR #734`), `kr-admin` (`PR #742`, `#786`), `f3_pve.rs` + `MonAction` (`PR #750`, `#799`, `#824`, `#843`), `terrain` `35` lưới lớn (`#839`), `Owner::open` (`PR #751`–`#817`), [lưới lớn `65` họ `#823`](protocol/f3-pve-large-grid-re.md) & `49` tile (`#807`), [IDA `B3`](protocol/f3-pve-start121-and-spawn-re.md) (`#811`, `#831`, `#838`, `#847`, `#848`, `#851`) + analyzer `#854`; chờ `p278` -> `r5`.
     - **`F6` & `F7`:** [danh mục `19` hệ thống](content/f6-events-catalog.md) (`PR #689`, trừ `PCRoomBenefit`), [validator](content/f6-events-policy.md) (`PR #695`, `#733`), [`25` mở rộng](content/f6-extended-events-spec.md) (`PR #726`), `f6_policy.rs` + `f6_events.rs` + snapshot + `kr-admin` + `/api/v1/{events-status,f6/events-anchors-status}` (`PR #702`, `#729`, `#745`, `#755`, `#759`, `#764`, `#773`, `#777`, `#816`, `#834`, `#837`, `#840`, `#844`, `#853`), [spec `F7`](content/f7-custom-map-spec.md) (`PR #725`), `custom_map.rs` (`PR #736`, `#835`), `CustomMapStore` + WebShop + CLI (`PR #746`–`#786`, `#813`, `#841`, `#844`), [IDA `B4`](protocol/f5-f6-f7-ingame-wire-re.md) (`#821`, `#849`).
     - **Bảng dữ liệu ngoài `Attr/` (`CP404`, `CP405`):** [giải tĩnh 12 nhóm bảng](content/client-data-tables.md) thành JSON có manifest pin SHA-256 pack (`4.959` dòng; `kr_table_decode.py --check` trong CI). IDA tĩnh: chữ thoại `Say` là khoá `csysstr.ssd` (65 khoá dùng thật đã có `vi`/`en` trong catalog l10n), 10/12 bảng có hàm đọc. `MonAction` chạy trên client được server giao quyền đối tượng (gói `204`), kết quả đi `C->S 132`/`180`. Còn `candidate`: slot được giao và cách server chuyển tiếp; cần capture Wine.
     - **`L` (`boom-re` PR `#10`–`#12` `claude/l10n-kr-vi` @ `d41d95d`) & README:** Đã merge `33.486` dòng (`VI`: `33.484` + `2`; `EN`: `0` machine, `DefaultRoomTitle4` `<=22`B `949x`), sửa nền `CAStage.jpg` + vẽ sprite UI EN (`S_Cha00`, `BT01..04`, `PRE_Img`, `GameStageItem[0,2]`, `CAStage_Custom`, `LoginStage`) vào `l10n-pack-vi-en-95-v2`, chụp lại 4 ảnh Wine sạch (`vi-login`, `en-login`, `en-room`, `en-arena`) cập nhật [README](../README.md) (`PR #724`, `#738`). Thứ tự giữ `F4 → F2 → F5 → F3 → F6`.
2. **Tổng kết M8 & phát hành Giai đoạn 1 (đã chốt):**
   - [Nền gói Linux](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/474), [Launcher public & S1/O1](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/476), [Tải/giám sát/soak](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/523) (đã đóng) và [Admin/backup/rollback](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/520) đều đã hoàn tất nghiệm thu Giai đoạn 1 (Soak13, `real-load26`, `PR #597`, `PR #598`, Wine S1 E2E và Windows 10 VM GUI smoke). Riêng gói Linux mới đóng gói/test namespace & S1 Docker trên x86_64; số đo ARM riêng giữ tại evidence cũ.
   - Các giới hạn kỹ thuật dài hạn ([Policy59](protocol/room-membership.md#rust-bounded-diagnostic59), [#403](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/403), quy định dọn `local/` ở [run-cleanup](evidence/owner-directives/run-cleanup.json), và kiểm tra ngoài lab 5 phút) giữ nguyên theo evidence.

Tiêu chí nghiệm thu của M5b, N1R-b, G1, M6 và M8 theo đích giai đoạn 1: [mục riêng](#phase1-acceptance).

**Blocker và việc tồn:**

- Gate local/history đã đạt trên `ffc2ec1`: 580.279 bằng chứng xác minh, 0 unavailable, 6.154 mục prune theo registry,
  lịch sử Git hợp lệ và 0 lỗi. [Receipt kiểm khả thi/parser](evidence/rust-service/m8-login-step1-verification.json) giữ head kiểm và giới hạn; correction giữ lỗi gốc/publication, không sửa record/raw đã khóa. CP342 giữ giới hạn parser/projection cũ ngoài phạm vi Giai đoạn 1.

- [All-dead managed player](protocol/life-results.md#rust-managed-all-dead) đã có đường kết thúc trong scope native
  contiguous 2/4/8 và journal Draw/thưởng 0; native sparse/departed/delayed175 qua revoke/EOF chưa đo. TCP/SQLite
  đã có control departure, DB ticket và old-round. Giữ fixed-team legacy; không suy tie enum server gốc.

- Direct UDP âm ở hai NAT đổi cổng; N1b không retry. Relay xác thực đạt hành vi N1R-b và O1/S1 trên VPS/VM/Wine qua [preset phục vụ và ngân sách cổng](OPERATIONS.md); Internet độc lập giữa hai nhà dân ngoài lab còn bước kiểm 5 phút của chủ dự án. Native59 đã có [policy quan sát design và native positive](evidence/rust-service/g1-native59-observation.json) cho schema đã đo; mã/giá trị record và budget phiên dài vẫn theo dõi ở `#403`.
- M7a selection đã đo bốn profile; M7b lifecycle đã đo tám profile cấu hình và contiguous2/4/8. Occupancy chỉ phục hồi
  current/capacity, 20 byte còn lại giữ opaque. Opt-in M7e đã đo roster3/6/sparse và chosen-character Battle; native
  active EOF tới kết quả và roster kế đã đạt. M5b đã nối profile DB cho account tạo sau readiness; progression và inventory mở ở giai đoạn sau.
- Factory07/Village10 đã có native chọn UI, basic hai ván/reset/ván tiếp và journal map. Các route terrain/item
  đã đo có giới hạn tại contract từng map; Factory07 có route 2/4/8 và Glass control, acceptance G1 theo các route đã đo. Không suy map
  đã mở hoàn chỉnh từ UI/basic hoặc một route. Village10/Tomb12 có 6 spawn; theo [quyết định chủ dự án](evidence/owner-directives/g1-map-roster-limits.json),
  nghiệm thu hai map này cho 2–6 người, bốn map còn lại cho 2–8 người. Mở rộng map, item và nhân vật thực hiện theo thứ tự `F1`.
- Một phép TCP diagnostic rộng có cache positive nhưng timeout ở idle Back/return241 và cleanup wait. Raw/failure
  đã giữ, cause chưa xác định; test cache hẹp có negative/ownership/shutdown riêng đã đạt. Không gọi toàn bộ hồi quy
  diagnostic rộng là pass; một lượt TCP setup cũng timeout trước peer106/117. Cause chưa rõ, theo dõi nếu cản `F1+`. [Bằng chứng và giới hạn](evidence/rust-service/g1-map-adapter.json).
- M6 ở [#391](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/391) đạt phạm vi thu hẹp theo
  [acceptance/evidence](evidence/rust-service/m6-journal-serving.json). Serving bật `persist_matches` và `persist_character`
  cho luồng DB/managed player round; không tự thay hành vi config cũ. Đóng gói/backup/restore đã nghiệm thu xong ở M8; progression/economy thuộc giai đoạn sau.

- `local/` không backup ngoài máy theo [quyết định 12/11](evidence/owner-directives/local-backup.json), không phải blocker.
  Máy cài gói Linux không cần repo/`local/`. Dữ liệu nội dung được xuất từ thư mục game, còn mẫu wire đi trong manifest gói.
- Điều phối Rust ở [#285](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/285); #14 đã được thay thế,
  #369 đã giao. #2, #3 và #9 giữ làm backlog ngoài giai đoạn 1.

**Quy ước:**

- Trước khi merge PR, `gh pr checks <số>` phải đạt. CI đỏ thì sửa, không merge.
- Không thêm dòng trạng thái theo checkpoint vào đầu file này hay vào mục thứ tự cũ; ghi đè bảng trên. [DEVELOPMENT](DEVELOPMENT.md) chỉ giữ
  mốc mới nhất, mốc cũ chuyển sang [HISTORY](HISTORY.md).
- Lát cắt mới không thêm cờ theo sức chứa, alias theo identity hay nhánh `capacity() == N` vào lõi phòng.
- Viết Bảng điều hành cho người chưa theo dõi đọc được: câu đầy đủ, có dấu cách giữa các từ, không dính chữ kiểu
  `actualmatchinput`. Mỗi dòng nói trạng thái và việc còn lại; số lượt chạy, số frame, số PR và diễn biến checkpoint
  để ở record checkpoint. Trước khi mở một mốc mới (M7, G1, M6, M8), viết lại tiêu chí nghiệm thu của mốc đó theo
  đích giai đoạn 1 đã thu hẹp; định nghĩa cũ trong mục milestone viết cho phạm vi rộng hơn.

<!-- dashboard-end -->

### Mục tiêu, baseline và phạm vi

Yêu cầu chủ dự án 26/10/2026: dùng kiến thức RE VN `VBNB_116` để dựng server giả lập cho
**chính `CA.exe` KR `00967`**. Đây là project độc lập `boom-kr-server`; không dùng scope, gate,
registry hoặc tỷ lệ tiến độ V1 của bản viết lại `boom-rs` làm điều kiện của repo này.
Baseline lịch sử **`KR-00967-EMU-1`**: K0–K7 đạt trong từng acceptance; K6c WAN giả lập ghi
**Internet thật chưa kiểm** tại mốc nghiệm thu đó, full game nằm ngoài scope demo. Đích Rust hiện hành ở
[giai đoạn 1](#delivery-target); Internet thật đã có kết luận riêng [N1/N1b](#rust-n1-result).
Các mốc nguồn được phân biệt rõ:

- **Tài liệu tham chiếu lịch sử:** `boom-rs@dae5e1c717ad31b9e8d32a9b20a76d65942807eb`.
- **Plan KRE trước khi tách, đã review:** `boom-rs@1eee46d0ecf5c7f4eeedeadd7e258ef1cd64bf43`.
- **Snapshot khởi tạo repo mới:** `boom-kr-server@a19c8f68af68b01844c92a7870aa2a22eebf5f5f`;
  các sửa sau migration nằm trong lịch sử của chính repo này.
- **Nguồn RE:** `boom-re@9ac2075bbec0c16217741aaedea968cf685e39a9` và
  `boomkr-re@88e11ed30764c753a00f4f23a2f33dafadc4c890`.
Hash client và ma trận tái sử dụng:
[LEGACY_KR_PROTOCOL](PROTOCOL.md).
Đích đầu: bản copy client KR → bootstrap offline → đăng nhập identity cục bộ → một kênh/sảnh →
tạo/vào phòng → ready/start → Battle thường hai client → kết quả → về phòng → trận thứ hai.
Một map thật của KR, ưu tiên Village00 sau khi xác nhận loader/mode cho phép; nhân vật cơ bản theo
ID/Attr KR. Không áp index Village01, roster, drop override hoặc policy ready của V1 Rust lên client gốc.
Mở rộng bốn client chỉ sau khi hai client ổn. Shop, economy, guild, mode phụ và kết nối Nexon thật
để sau. Không dùng client Rust thay bằng chứng nghiệm thu `CA.exe`.

**Quyết định kỹ thuật:** ưu tiên chứng minh tương thích bằng service nhỏ và state machine theo
client; chưa ghép `boom-core` vào đường trận. VN có P2P và client tự tính một phần gameplay;
KR đã có consumer nổ/trap ở client nhưng chưa có bản đồ authority đầy đủ. Một server mới chạy được
với client Rust không chứng minh có thể điều khiển client KR bằng snapshot/command của ADR 0009.

<a id="delivery-target"></a>
### Đích bàn giao giai đoạn 1 cho công ty — chốt 11/11

Nguồn: [chỉ đạo chủ dự án](evidence/owner-directives/delivery-target.json). Mục này chỉ chốt **đích và đường cắt
phạm vi**; không đóng gate hay milestone nào. Trạng thái từng milestone vẫn ở các mục bên dưới.

**Định hướng dài hạn vẫn là gameplay đầy đủ của game gốc.** Thứ tự các đợt sau giai đoạn 1 ở [lộ trình](#full-game-roadmap). Phạm vi dưới đây là giai đoạn 1, được chọn vì giới hạn
thời gian và tài nguyên; các phần chưa làm thuộc giai đoạn sau chứ không bị loại bỏ.

| Câu hỏi | Quyết định của chủ dự án |
|---|---|
| Mức bàn giao | **Dịch vụ nội bộ bền vững** (hàng giữa trong [bảng ba mức](#rust-service-exit-criteria)) |
| Người chơi | Kết nối qua **Internet thật**, khoảng 10–50 người đồng thời, vài phòng cùng lúc |
| Gameplay giai đoạn 1 | Chế độ thường, **nhiều map chọn lọc và các item phổ biến**, kim/cứu, chọn nhân vật, chọn đội |
| Gameplay dài hạn | Đầy đủ như game gốc, làm tiếp sau giai đoạn 1 khi có thời gian và tài nguyên |
| Hạn chót | Không có hạn cứng; theo dõi bằng milestone và cỡ việc tương đối |

**Trong đích giai đoạn 1:** tài khoản thật cho mọi người chơi (không chỉ hai profile cố định), nhiều phòng độc lập trên một kênh,
lưu hồ sơ và kết quả trận, công cụ admin có audit, backup đã thử restore, người chơi sau NAT gia đình hoặc CGNAT.
Mục tiêu tải dùng để nghiệm thu: **50 người chơi đồng thời, tối thiểu 8 phòng độc lập**, một instance Linux.

**Giai đoạn sau (không là dependency của giai đoạn 1):** cửa hàng, tiền tệ, cấp độ/EXP, inventory mua bán, mode phụ,
boss, mission, event, guild, chat/bạn bè, toàn bộ map và item còn lại, nhiều kênh. HA và tiêu chí của mức
"phát hành rộng hơn" chỉ mở khi công ty quyết định phát hành ra ngoài.

**Ràng buộc thiết kế từ định hướng dài hạn:** giai đoạn 1 không được chặn đường mở rộng. Luật phòng, map, item và
mode phải là dữ liệu hoặc chính sách thêm được, không hardcode giả định "chỉ chế độ thường". Schema DB giữ chỗ cho
inventory/ledger đã thiết kế trong [kiến trúc](RUST_SERVICE_ARCHITECTURE.md). Đây là lý do [RUST-R1](#rust-r1) đi
trước các mốc tính năng.

#### Việc còn lại để đạt đích giai đoạn 1

Cỡ việc là **tương đối** (S nhỏ, M vừa, L lớn), không phải cam kết ngày. "Rủi ro RE" là mức phụ thuộc vào phép đo
trên client KR chưa có; rủi ro cao nghĩa là cỡ việc có thể tăng.

| Thứ tự | Mốc | Còn lại để đạt đích | Cỡ | Rủi ro RE |
|---|---|---|---|---|
| Theo dashboard | RUST-M5 | M5b đạt profile DB và native DB/hàng đợi trong phạm vi giai đoạn 1; giới hạn tại contract account | — | Nhánh profile khác chỉ mở theo scope sau |
| Theo dashboard | [N1/N1R](#rust-n1-result) | N1 đạt một phía tới được; N1b âm và hết hai lượt. Relay hai người đã đạt prototype; còn mesh, restart và tải vận hành | L | Cao: mở rộng relay |
| Theo dashboard | [RUST-R1](#rust-r1) | R1a–g và native hồi quy profile 2/4/8/account đã đạt | — | Không còn RE cho refactor; tính năng mới có acceptance riêng |
| 4 | RUST-M7 phòng tổng quát | Danh sách phòng động, tạo/vào/rời, lỗi phòng đầy, chọn nhân vật, chọn đội bằng thao tác trong phòng | L | Cao |
| 5 | [RUST-G1](#rust-g1) gameplay mở rộng | Kim/cứu trên Rust, thêm map, thêm nhóm item phổ biến; terrain/item cho phòng 4 và 8 người | L | Cao: mỗi nhóm item cần consumer và ca runtime riêng |
| 5 | RUST-M6 thu hẹp | Lưu kết quả trận và hồ sơ (nhân vật đã chọn) bền vững, thưởng bằng 0. Ledger tiền tệ và inventory để giai đoạn sau, giữ chỗ trong schema | S–M | Thấp |
| 6 | RUST-M8 vận hành | Nâng trần kết nối, cấu hình, giám sát, admin, backup/restore, kiểm tải 50 người/8 phòng, đóng gói | M–L | Thấp |

RUST-M4 đã đủ cho đích ở phần đội hình cố định 2/4/8 và Manner; Free 1v7 còn kẹt ở lỗi khởi động client chưa rõ
nguyên nhân và đã được chốt là giới hạn đã biết của giai đoạn 1. Thứ tự 5 có hai mốc chạy song song vì không phụ thuộc nhau.
Vì sao thứ tự này: N1 đi sớm vì nếu cần relay thì cách trao đổi địa chỉ peer (packet 153) và kiến trúc mạng đổi theo.
R1 đi trước M7, G1 và M6 vì cả ba đều sửa lõi phòng; làm R1 sau thì phải viết lại phần đã xây trên giả định phòng cố định.

#### Hệ quả từ code sau R1g

- R1g cho cấu hình 1–1024 transport và 1–256 entry allowlist, độc lập số profile. Defaults cũ giữ nguyên;
  khoảng 200 transport cho 50 người vẫn cần headroom và kiểm tải M8, không được suy từ test admission.
- Đường account dùng session-owned PlayerId; IP chỉ là restriction, diagnostic vẫn có legacy IP index.
  M5b đã đo hồ sơ DB và chung nguồn TCP trên client thật; gameplay sau NAT qua relay vẫn cần N1R-b.
- `LegacyDirectPlan` dùng endpoint channel hiện hành với cổng99. N1b đã chứng minh sai cổng sau NAT ở cả hai phía
  trong recipe đã đo; relay opt-in có acceptance riêng, chưa phục hồi tự động NAT discovery.

#### Quyết định đã chốt 11/11

Nguồn: [chỉ đạo chủ dự án](evidence/owner-directives/phase1-scope-decisions.json). Ba quyết định này chỉ chốt phạm vi,
không đóng gate hay milestone nào.
1. **Map và item cho G1.** Sáu map trong `LadderMapGroup` của client: **Camp08, Factory07, Forest07, Village10,
   Tomb12, Patrit14**. Cả sáu không có script. Nhóm item của G1 lấy từ bảng item của chính sáu map này trong
   [kiểm kê](CONTENT.md): phần đã đo (Bomb, Fire, Roller, MaxPower, kim) cộng phần chưa đo (keo, phi tiêu, máy quét,
   cú, bẫy, lò xo và các item còn lại trong bảng). Map và item khác thuộc giai đoạn sau.
2. **RUST-M4 Free 1v7.** Là giới hạn đã biết của bản bàn giao giai đoạn 1, không chặn đích. Không retry; chỉ mở lại
   khi có quan sát mới về lỗi khởi động client. Trạng thái M4 vẫn do checkpoint/audit ghi theo quy trình.
3. **Kết quả trận (M6).** Lưu lịch sử trận bền vững, thưởng bằng 0; kim dùng số lượt cố định mỗi vòng theo policy
   hiện tại. Điểm, bảng xếp hạng, tiền tệ và inventory thuộc giai đoạn sau.

<a id="tiến-độ-hiện-hành-theo-bằng-chứng"></a>
[Bảng gate tại CP212 đã chuyển sang lịch sử](HISTORY.md#tiến-độ-hiện-hành-theo-bằng-chứng);
hiện trạng ở [Bảng điều hành](#dashboard), acceptance K0–K7 ở [PLAN_ARCHIVE](PLAN_ARCHIVE.md).

<a id="current-order"></a>
### Thứ tự công việc hiện hành

Theo [Bảng điều hành](#dashboard), nguồn duy nhất giữ thứ tự và blocker. Milestone/acceptance ở
[mục Rust](#rust-service-milestones); thứ tự cũ chuyển nguyên văn sang [HISTORY](HISTORY.md#plan-order-before-topic-refactor).

<a id="rust-service-milestones"></a>
### Milestone Rust: dependency, đầu ra và nghiệm thu

Các ID dưới giữ milestone design và acceptance; trạng thái từng milestone ở bảng, implementation đã được owner mở.
M0/M1 đạt scope hẹp không suy thành fullservice hoặc mọi milestone đã đạt. Không mở hàng loạt issue trùng;
implementation issue chỉ tách khi bắt đầu milestone, gắn existingfeature/KRE/contract/evidence và baseline.
Owner/selfcheck Codex, independentreviewwaived; PR/exacthead vẫn bắt buộc.

| Milestone / giá trị bàn giao | Dependency thật và việc độc lập |
|---|---|
| RUST-M0 Baseline/reproducibility | Đạt scopeCP231: exactPython784a0d8/archive/server-tools/47fixturepins/CP181recipe/rollback; támWIP loại khỏi baseline. Không standaloneclientbundle |
| RUST-M1 Foundation + wire/connection chạy native | Đạt scopeCP231: Rustmode2/selector3/pinnedhello-WCP/nativeerror1→ordinaryretry→error1/seqreset;5wire+14TCPcases. Chưa login thành công/sảnh/fullcodec; M2 tiếp, M5backend độc lập |
| RUST-M2 Bootstrap→local login/identity→sảnh→fixedroom | CP235đạt scoped:2actualfixedroom/ownslots/hostBack-rejoin/Ready/barrier/clock-spawn+healthyBsessionEOF;negative/profileguard có phương pháp và giới hạn. Khôngaccountauth/generalroom/Battle. Diagnosticidentity không fullauth, tiếp contract đã biết |
| RUST-M3 Hai client native→Battlebasic→result/reset/trận2 | CP242 scopedaccepted: CP237–241 movement/bom/terrain/life/oppositeoutcomes/activehostEOF + native itemreset/contest/exactoldUDP-currentpositive/Start3/queue controls. Không fullgame; M5backendworker/idleTTL/rate CP243–244 đã có; M4 tiếp. M2; account/DB backend không cần đợi M3. GiữUDP trực tiếp, không authoritativeengine rewrite |
| RUST-M4 Bốn rồi tám/đội hình cố định theo contract | CP245 four startup/loading và CP246 four-ownerbom/knownstats/16native159158 đã có, M4partial; CP247fourlife/three170/clear21completion và CP248nativeopposite2v2/rank4-reset-Start3 đã có; CP249scopedguest-hostEOF/unrankedreturn-threeRoom đã có; CP250eightbaselineManner4v4/mesh-statbom8/life-rankreset đã có; CP252native9bridge1KR+8synthetic đã có; Free2nativeoutcomes/selector0persist vẫn startupblocked cảactual32control. M4OPEN/M5bridgeindependentnext. M3; baselinefourmain trước eight; dùng CP213teamdelta sau PR Python delivery riêng, không chờ mọi item/mission |
| RUST-M5 Account/profile/DB và sessionownership | CP236 backend SQLite/Argon2id/identity-profile/session/auditCLI và CP243 boundedworker/handoff/compensation đã có; CP244 thêm idleTTL/rate/schema2; CP253 admission library/worker-time UTC/7ca6DB3bodyreplay đã có; CP254 có native2account positive trên fixedzero-profile/private launcher; native negatives/lifecycle/accountroom-game còn thiếu, chưa fullM5. Backend có thể đi trước M3/M4; binding client phụ thuộc M2 + measuredKRauthbridge. Không khôi phục phiên tài khoản/khôi phục trậnmặcđịnh |
| RUST-M6 Inventory/progression/result-reward durability | Backend M5, actualmatchinput M3; KRwireprojection/effect cần từngconsumer. Không cần full8/mọiitem để làm ledger |
| RUST-M7 General lobby/rooms/selection và userflows cần cho nội bộ | M2 + M5ownership, M3lifecycle; M4 chỉ cần nếu mở8capacity. RE roomlist/member/character/team/equip theo phép đo, không mọi mode |
| RUST-M8 Hardening/admin/backup/restore/package và nghiệm thu service | M1–3/M5–7 cho internalservice; M4 nếu quảng bá4/8 theo scope. Ops/tests phát triển từM1, không chờ cuối mới thêm |
| RUST-N1 Internet thật giữa hai NAT khác nhau | Cần M3 (trận hai client). Độc lập với M5–M8; kết quả là đầu vào của R1 (bước R1f) và M8 |
| RUST-R1 Tái cấu trúc lõi phòng, không thêm tính năng | Cần lát cắt account → phòng → trận của M5 đã merge (cùng file). Phải xong trước M7, G1 và M6 |
| RUST-G1 Gameplay mở rộng: kim/cứu, map, nhóm item phổ biến | Cần R1. Song song được với M6/M7; mỗi map và nhóm item cần phép đo KR riêng |

```mermaid
flowchart LR
  M0["M0 Baseline"] --> M1["M1 Wire / connection"]
  M1 --> M2["M2 Local identity / phòng"]
  M2 --> M3["M3 Battle hai client"]
  M3 --> M4["M4 Bốn / tám client"]
  M1 --> B5["M5 Backend account / DB"]
  M2 --> C5["M5 Client ownership bridge"]
  B5 --> C5
  M3 --> N1["N1 Internet thật"]
  C5 --> R1["R1 Tái cấu trúc lõi phòng"]
  M3 --> R1
  N1 -. "kết quả NAT" .-> R1
  R1 --> M6["M6 Kết quả / hồ sơ bền vững"]
  R1 --> M7["M7 Phòng tổng quát"]
  R1 --> G1["G1 Gameplay mở rộng"]
  G1 --> M8
  N1 --> M8
  M6 --> M8["M8 Nghiệm thu vận hành"]
  M7 --> M8
  M4 -. "nếu công bố hỗ trợ 4/8" .-> M8
  M1 -. "ops / test bắt đầu sớm" .-> M8
```

**RUST-M0 — đóng băng một baseline phục vụ rollback.**
Phạm vi: Pythonmerged/copy4b/47fixture2basic hoặc67filefourbundle đãnative, config/hash policy/recipe/hash raw,
không dùng bảnWIP8teams như code đãmerge. Input CP180/181 codec, CP186–189 basic, CP190/198 package,
CP203–207fourhardening và CP212gate decisions; [limits](PROTOCOL.md#authority).
Implementation khi mở: fixturemanifestloader trong kr-service, runtime/backendselector trong harness qua config
đóng băng **trước** run; không viết packetgrammar mới. RE: không có nếu artifacts đủ; thiếu một input thì lấy từ
existingseal, không regenerateoracle. Acceptance: original/copy/profile/hash source kiểm đầy đủ, backend hiện tại
reproducible command và cleanup tài nguyên thuộc run, source/WIP/failedruns tách rõ. Không phải chạy lặp lại mọi gate cho bước docs.
Rollback: chọn exactPythonbundle/fixture/copy ở thư mục riêng; không mutate prefix/source của run đang chạy.
Chuyển M1 khi provenance/permissions/pins đầy đủ; unknown coldreliability/fullassetprofile không là scopeclaim.

**RUST-M1 — lát cắt đầu tiên nên viết.**
Module: kr-wire primitive/typedfields/crypt-CRC/frame/seq; kr-service config/listener/connection/stage tối thiểu,
boundedread/write/timeout và logbuild/connection. Input KR-B002/B003/CP057/180/181, fixtureunknownheader giữ opaque,
mode0hello và mode2/3 đúng scope; Python vẫn phục vụ mọi tính năng còn lại, harness vẫn nguồn input native.
Implementation: toolchainlock/CI Linuxfmt-clippy-test; bytesexact encode/decode với **retained independent native**
vectors, arbitrarysplit/coalescing/partialEOF/invalidlength/CRC/seqwrap boundary theo boundsđãbiết; không build
toàn codec mode chưa khôi phục. RE chỉ khi actual Rust trace lệch oracle hiện có; giới hạn vào field/caller đó.
Acceptance: synthetic/kernelTCPnegative khôngpanics/unboundedallocation, theo connection/directionseq/reset độc lập;
clientKRcopyWine thật nhận hello/validresult1, cùng processretry/newloginconnection/reset theo CP181 vớiRust
listeners và sealedcursor native/CRC/sockettrace, không TCPacceptonly. Trong lát cắt đầu được dừng ở native
login-error/retry, chưa cần DB/sảnh hoàn chỉnh. No badCRCsuccess/sai stage mutation.
Rollback: route toànrun sangPython saucleanup, khônghot-swap connection. Chuyển M2 khi oracle/parity/đường native
và failurelog đủ; mode/headerunknown không suy toàn bộ codec, vẫn failclosed ngoài profile.

**RUST-M2 — đường xuyên bootstrap→localidentity→sảnh→fixedroom.**
Module KRpacketadapters/bootstrap/login/channel/lobby/room; legacy stage/ports/caches/encoding theo CP186/187/198.
Implementation: chuyển bootstrapreplies/typedredirect/137-291/profile-cache/room81-86-87-106-110/Ready và
loading từ pinnedprofile thành builders nhỏ, fieldopaque giữprovenance. Không nhét dịch vụ hoàn chỉnh trongfixtureblob;
không đổi packetheader đồng thời với token/account design. Python giữ servingBattle và RE/reference; native fullrun
chọn một backend từ đầu, không chia giữa active connection khi chưa có handoffcontract.
RE: cold/missing/warm/profileversion/error đã biết dùng lại; chỉ nếu dynamicidentity/listroom fields chặn mới trace.
Acceptance: actualABWine tên/ID/ownslot khác, sảnh/room/spawn đúngprofile; sai socket/stage/version/identity
negative rõ; hostBack→survivorclear/chief→rejoin/Ready, oneunloadedclient không cho GO sớm. Verifybytes/seq/
cursor native/actor và screenshotsbổsung. No xác thực đầy đủ/passwordsignup/multichannel/multiroomclaim.
Rollback: fullPythonprofile, không trộn transportsRust/Python trong mộtlease. Chuyển M3 sau native2actualbarrier.

**RUST-M3 — Battle hai client và hai trận liên tiếp.**
Module round/policies bomb, claims, basictterrain, life-result, scheduler/fences/peerendpoints; input main
CP188/189/155/171–174 và authoritymatrix. Scope một ExVillage01/basicBomb-Fluid-Roller/current291/profile/copy,
UDP trực tiếp, haiownerbom/contest/56→1/result/room/reset/Start3; kim/cứu optional port riêng sau basic, không tự kèm
mọiitem. Fuse6/drop/rank/reportguards giữD revision, không quyền quyết định thế giới gamerewrite.
Implementation: allocator/reservation/159158/124165/142gatedterrain/keys/tickets/witness-result/175180; no
duplicatecommit/latejob, queueentrytag epoch+recipient. RE: chỉ discrepancy currentcell/life/report đang chặn;
nguồn kim/cứu có sẵn thì chuyển riêng rồi nativepair/depleted/reset, không rediscoverconsumer.
Acceptance: actualKRABRust A↔B peerprogress/PCAPwireSHA→nativeAPI/key/apply; actual118 cảhai→sameIDentity/
explode; mộtwinner/effect mỗiclaimindex, 3basichiệu ứng natives/reset, two normal outcomes/Ready2/Start3.
Selectedmalformed/duplicate/stale/wrongslot/key/deadowner/không cấp ID/state và **exact UDP cũ ởvòngmới + currentpositive**;
lateTCP/sendqueue/EOF/bomchờ đi đúnggeneration. HostEOF peer vềphòng/IDclear/chief/fencepastdue; no deadlock.
NegativekernelTCP và native lifecycle tách nguồn; không spoof packet chứng minh originalauthority.
Rollback: before-runPython pin, restart affectedround không cấp thưởng. Chuyển M4 khi native proof + negatives scoped đủ;
auth/collisionallmaps/low8wrap chưa đo giữ debt, không tuyên bố toàn bộ game.

**RUST-M4 — bốn rồi tám và nhóm đội hình cố định.**
Module sessionbindings/roomcapacity/Readybarrier/roster/peer/ranklist, per-role measuredstats; input
CP202–211 mainfour/eight và CP213teamcontracts/PythonPR322 đã giao riêng. Không mặc định eightclient
acceptance cho K6c/K7 lịch sử. Implementation: loại hardcodeAB thành boundedroster trong model, four2v2 trước
eight; identity vẫn diagnosticnếu M5bridgechưa xong. FixedFree4v4/1v7 và balancedManner4v4, rejectunbalanced.
RE: interactiveC2Steamchange chỉ nếu sản phẩm cần userclickchọnđội; fixedpreset của operator không thay proof đó.
Acceptance: Rust4actualcùng process/opposite2v2/reset/Start3/hostguestEOF-survivors; rồi8actual32TCP/ownslots/
56directedremoteprogress/eightdistinctcap-power/8ownerbom/oppositerank8/reset. Free1v7/Manner4v4 haioutcomes/
selector86-87-180persist; Manner1v7 nativecheck7/no104 theo exactcopyhash/profile, synthetic104guard riêng.
Ninthjoinrejectkhông cấp ID/state cần actualadmissionbridge/consumer; unknownsourceIPnegative khôngnative9fullroom.
Guestthiếu ACK load/lateACK/deadowner/disconnect/backpressure không làmpartialbroadcast→grant. Four/eight native
results không chứng minh items/kim/cứu4/8. Rollback package/profile percapacity, fenceemptyroom trước thay;
chuyển milestone khi từng capacity advertised đủ; không chờ modesphụ.

**RUST-M5 — account/profileDB và ownership; có thể tiến hành độc lập gameplay.**
CP236 đã có [backend](PROTOCOL.md#rust-account-backend)/[CLI](../rust/README.md#account-admin-cli) dùng SQLite thật;
[CP243](PROTOCOL.md#rust-account-worker) có boundedworker/handoff và [CP244](PROTOCOL.md#rust-account-idle-rate) có idleTTL/rate/schema2; CP254 thêm fixed2native account lobby/private launcher, CP255 thêm ba native negative/lifecycle; CP258 đã có freshlogin/replay/account-owned fixedroom-basic end-to-end scope2knownprofiles và lifecycle; generalprofile/nativeDBqueuefault/affectedclientrecovery còn giới hạn nên **không đóng M5**. Production restore thuộc M8, không là dependency M5. Không bắt M3/M4 đợi phần đó.
Module application/accounts/profiles/session/store/sqlite/migrations/adminCLI; architecture định schema/invariants.
Backendimplementation: Argon2id/PHC/CSPRNG/hash-atrest/sessionTTL-revoke/oneactive; account→player→wireidentity,
lease nhiềustage/sockets thay rolearrival/sourceIP, nameencoding/bounds, schema/version/conflict/startupvalidation.
Backendtests realSQLite concurrentlogin/duplicateuser/hashquota/dummyverify/entropyfailure/expiry-clockrollback/
ban-reset-revoke/freshserver/DBbusy-diskfull. Python vẫn diagnosticRE, không là oracleauth backend.
RE riêng **bắt buộc** trước KRbinding: exact credential/token localroute, request→verification→identity/projection,
crosssocketlink/retry/sai account/replay/expired/revoked/unknownprincipal. Không coi auth137success/name291
là ownership. Tối thiểu hai testaccounts hai client native, accountA không được claimplayerB qua channelswap.
Acceptancebackend có thể đạt trước M3/M4; acceptanceclient chỉ khi ca native dương tính/negative/expiry và freshlogin
trênRust cósource. Nếu không có bridge xác thực an toàn khảthi thì clientaccountgateblocked, vẫn deliverCLI backend/tests.
Không tự thêm màn login/register vàoKR hoặc bypassprovider thànhauthproof. Rollback diagnosticisolatedteststore,
không downgrade schema/deleteusers; không fallback successful unauthenticated khiDB/authlỗi.

**RUST-M6 — inventory/progression/result-reward đúng một lần.**
Module itemdefinitions/inventory/equipment/profile/matchresults/ledger/outbox; scope basicnhóm đã biết/explicit
nonredeemablepolicy trước, shop/premium/randommonetizedreward đểsau. DependencybackendM5 và roundresultM3;
full8khôngđiềukiện. Implementation: resultID từserverroundnonce, grantunique/matchplayerpolicy/transaction,
balances-quantityrevision/checks, reservation/refundconsumables/expiry, durablepending/outbox/reconcile.
Idempotency key không đổi theo policy version: pin policy vào match/kết quả, unique(match,player,rewardslot);
replay sau đổi công thức phải không cấp lại thưởng. Durable-success chỉ sau DB commit/outbox.
RE: KRprofileXP/character/equip/inventory-count/use-result/rewarddisplay actualconsumer+negative; wikiEXPtable
chỉ rule/productreference, không tựportoffset/ID hoặc chọn servergốcformula. AccountDB đã có không suy clientUI dùng.
Acceptance: DB thật concurrentduplicatefinalize/replayedreport/spendnegative/twoplayerswrongowner/race,
crashbeforecommit/aftercommit-beforepacket/restart-retry/outboxdup khôngdoublegrant/doubledebit; matchedledger
vàinventory saurestore. NativeRust thực dùngitem/quantityconsume→effect→peer/reset, kếtquả cập nhật đúngprofile
sau freshlogin; dữliệuwireunknown disabled thay vìfakeACK. Persistedresult và economyaward tách low-trustreport.
Rollback disable awarding/spend và giữledger/pendingaudit, không rollbacknativeoutcome thànhreaward.
Chuyển khi durabletruth/nativeprojection reconcile; không chờ toànitem/mode.

**RUST-M7 — phòng tổng quát cho giai đoạn 1.**

Đích của mốc này là một kênh với nhiều phòng độc lập, account sở hữu đúng player và membership, có thao tác tạo,
vào, rời, chọn nhân vật và chọn đội trên client KR thật. R1 đã đạt; account fixed2 và profile 2/4/8 hiện hành là
đầu vào tham chiếu, không tự chứng minh phòng động hoặc hồ sơ tổng quát của M5. M7 không nhận inventory, cửa hàng,
EXP, thưởng hoặc mode phụ làm dependency. Sáu map và item của chúng thuộc G1; nghiệm thu M7 dùng map đã có proof.

| Lát cắt chạy được | Đầu ra và điều kiện nghiệm thu |
|---|---|
| M7a: registry vào serving | Account channel ở sảnh không còn gắn sẵn phòng 1. Tạo phòng cấp RoomKey mới; danh sách 91 phản ánh đúng nhiều hàng; 82 chọn đúng tuple phòng, 86/EOF/revoke rời đúng membership. Native tối thiểu bốn client, hai phòng độc lập: tên/list, slot, chủ phòng, leave/rejoin và phòng biến mất khi hết người; không suy từ unit hoặc TCP. Chưa nhận gameplay phòng động ở lát này. |
| M7b: occupancy và lifecycle trận | Ready/loading/Start, kết quả/reset/trận tiếp theo theo roster hiện hành và RoomRules, độc lập PlayerId với slot; không giả mọi phòng luôn đầy. Hai phòng có trận riêng và không lẫn queue, timer, result hoặc UDP khi reset/disconnect. Số người được hỗ trợ phải có contract và native tương ứng; cấu hình chưa đo phải từ chối rõ ràng. |
| M7c: lựa chọn của người chơi | Đo đúng C2S và S2C cho đổi nhân vật, đổi đội và lỗi phòng đầy; client tự thao tác và peer thấy đúng, Ready phải được cập nhật theo policy công bố. Chỉ nhân vật trong phạm vi đã có stat/profile; không mở shop/equipment. Free 1v7 vẫn là giới hạn đã biết, không retry. |
| M7d: tích hợp ownership | Hai session hoặc transport của cùng account không chiếm hai slot như hai player. Wrong-room/outsider-host/stale membership bị chặn; EOF, expiry, revoke và DB failure không để slot ma hoặc dữ liệu cũ tác động phòng khác. Native tối thiểu một đường account → chọn phòng → trận → reset, cùng các ca âm tính cần cho phần mới. |
| M7e: roster hiện hành và active departure | Current roster2..8, slot thưa, đội theo lựa chọn M7c; Start/stat từ nhân vật đã chọn. Native tối thiểu một trận3 người, một trận5–7 người, một trận sau vacancy ở slot giữa, và từ4 người mất endpoint lúc đang chơi tới kết quả/ván kế; mất hết một đội thì đối phương thắng. Không dùng ACK giả hoặc source/TCP thay native. |

**Kết quả M7e:** đạt các ca native tối thiểu trong phạm vi
[roster và active EOF](protocol/room-membership.md#rust-selected-player-rounds):3/6/sparse, chosen0/1,4→3→2.
Giữ giới hạn Loading/Ending failure, UI exit và active host loss; không suy thành mọi topology hoặc full game.
Hồ sơ account bất kỳ, native DB/hàng đợi và relay nhiều người theo thứ tự ở dashboard.

**Kết quả M7d:** đạt ownership tích hợp cho tập profile hiện hành, theo
[contract và giới hạn](protocol/room-membership.md#rust-managed-account-ownership). Native mới kiểm active revoke
ở một phòng khi phòng khác tiếp tục; expiry/DB-busy mới là SQLite/TCP, không thay native DB-queue fault của M5b.
Client bị revoke vẫn có thể abort; không nhận logout êm, arbitrary profile hoặc survivor continuation.

**Kết quả M7c:** đạt trong phạm vi lựa chọn/phản hồi ô/Ready và full-error của phòng chờ cho nhân vật0/1 và đội UI A0/B3.
M7c tự nó không nhận Battle. Opt-in [M7e](protocol/room-membership.md#rust-selected-player-rounds) đã nối Start/stat
và roster hiện hành; không nâng thành đường chơi với mọi nhân vật.

**Kết quả M7b:** đạt cho tập contiguous2/4/8, known profiles và RoomRules đã cấu hình. Occupancy, hai duel chưa đầy,
[hai phòng bốn người/một phòng tám người và EOF cách ly](protocol/room-membership.md#rust-managed-team-rosters) có
native riêng. Profile cũ giữ giới hạn; M7e đã có roster hiện hành riêng. Relay nhiều người và vận hành giữ
acceptance riêng; không suy mọi layout hoặc mọi failure đã đạt.

**Kết quả M7a:** đã đạt trong phạm vi bốn profile cấu hình trên Wine/LAN giả lập; nguồn chuẩn ở
[contract và giới hạn](protocol/room-membership.md#rust-managed-room-selection). Không đóng toàn M7 từ lát cắt này.
Thứ tự triển khai bắt đầu M7a, sau đó nối lifecycle và lựa chọn theo khoảng trống thực. M5 có thể làm profile
account tổng quát và native DB-queue fault song song về mặt dependency; phần nào thật sự chặn projection/ownership
phải được đo và nối trước khi nhận M7 tích hợp, không gắn account bất kỳ vào profile của người khác. Lát cắt đầu
có thể dùng các profile đã đo để tách lỗi routing khỏi lỗi projection; không được dùng giới hạn đó để đóng toàn M7
hoặc đích dịch vụ nội bộ cho mọi account.
Module giữ một process: lobby, room registry, room owner/recipient queues và account session. Một connection có
owner chọn phòng rõ ràng; registry → room có thứ tự lock cố định, không giữ lock qua DB await hoặc I/O. Mỗi room,
visit, round và callback mang generation; public tuple chưa có epoch trên wire không được tái dùng khi chưa có
chính sách stale kiểm được. Danh sách, occupancy và quyền host phải lấy từ state hiện hành, không từ fixture đếm sẵn.
Trong M7, relay route/resource ownership phải theo room và membership tổng quát, không theo profile hoặc số người.
Không thêm cờ four_*/eight_*, alias theo identity hoặc nhánh `capacity() == N`. Không tự fallback từ relay sang direct.
Nghiệm thu relay nhiều người, reuse/restart và spoof chung IP thuộc **N1R-b sau M7, trước G1** theo dashboard;
M7 không tự tuyên bố đã đạt các ca đó. Tải 50 người/8 phòng có relay thuộc M8, không suy từ trần cấu hình.
RE chỉ mở cho multirow list/create/join/full-error/character/team hoặc lifecycle mới đang chặn lát cắt. Dùng lại
builder và consumer KR đã có; không copy wire VN hoặc mở toàn bộ mode. Hidden/password/private/spectator, chat,
bạn bè, guild và nhiều kênh ngoài scope mốc này. Hành vi chưa được hỗ trợ phải bị vô hiệu hoặc từ chối, không ACK giả.

Acceptance toàn M7 cần đủ các lát cắt trên, source/TCP negative và native Rust trên Wine/LAN giả lập theo recipe
đã chốt, raw/hash/source freeze/cleanup và đối chứng current-positive cho stale/failure. Phân biệt fresh process,
fresh login, reconnect và account resume; không nhận resume/match restore từ leave/rejoin. R1 baseline giữ để
rollback. Khi có lỗi, dừng nhận phòng mới và dùng binary/config baseline tương thích trước khi mở trận mới; không
đổi route giữa vòng, xóa account/DB hoặc bỏ bằng chứng. Không đóng M7 từ registry unit, TCP accept hoặc log server.

**RUST-M8 — vận hành nội bộ, admin và readiness phát hành.**
Module telemetry/config/health/admin/storebackup/deployrunbook; làm xuyên từM1. Scope một Linuxinstance,
projectaccounts/onechannel/measuredmaps/modes, explicit UDP trực tiếp/NATsettings. Implementation configschema/
secretspermission/redactedlogs/build-boot-session-room-round-matchIDs/metrics/healthreadiness, authrate/
boundedIO/deadlines/gracefulshutdown, adminban-unban/reset/revoke/reconcile/audit, migrator/snapshotbackup.
RE chỉ targetedwire/lifecycle/securityexposure chặn acceptance; không quét toànclient vì còn backlog.
Acceptance: fmt/clippy/tests/oracle/native E2E/packagefailbeforelisten/relocation; corruption/futureDBschema/
wrongconfig failclearly. **Backup đã restore** vào freshpath, ledger/integrity/accountprofiles/nativefreshlogin
và newmatch đúng; rehearsal binaryupgrade→badconfig/DBerror→compatible rollback; RPO/RTO ghiđothực.
Actualpeer không đọc/load/rate/ghi một phần/slowDB/diskfull/SIGTERM-SIGKILL kiểm isolation/fence/không cấp thưởng/cleanup tài nguyên thuộc run.
4actualRusttwoopposite2v2/reset/Start3 dướiUDP40±5ms/loss5%/TCPbaseline và freshserver cùng DBidentity; topology/
MTU/reorder/bandwidthcấu hìnhthực côngkhai, K6cWANgiảlập scope táidùng; N1/N1b đã có kết luận riêng tại [kết quả mạng](#rust-n1-result).
Loadacceptance dùng workloadtarget chốt trướcbenchmark (connections/rooms/Hz/p95latency/queue/RAM), không
gán targetproduction từ8Wine/GDB. Không hứa HA hoặc chốngmọicheat khi movementP2P/reportauthoritycònhạn.
Rollback drain/stopadmission/fenceuncommittedround, compatiblebinary+testedDBrestore; không silentgrantloss.

### Mốc bổ sung từ đích bàn giao 11/11

Ba mốc dưới sinh ra từ [đích giai đoạn 1](#delivery-target). Chúng không đổi acceptance của M0–M8 đã ghi ở trên.

<a id="rust-n1"></a>
**RUST-N1 — Internet thật giữa hai NAT khác nhau, đã có kết luận theo phạm vi bên dưới.**
Đoạn acceptance sau giữ thiết kế phép đo ban đầu; hotspot 4G không tự chứng minh phân loại CGNAT.
Mục đích: biết sớm UDP trực tiếp giữa client có dùng được cho người chơi thật hay cần học cổng sau NAT, hole punching
hoặc relay. K6c/K7 đã nghiệm thu bằng WAN giả lập giữ nguyên; N1 là gate của đích bàn giao, không sửa lại gate cũ.
Topology tối thiểu: server trên VPS có IP public; client A ra bằng mạng di động (CGNAT thật); client B ra bằng một IP
public khác (tunnel qua VPS, server trong netns riêng và SNAT để server thấy B bằng IP public). Giữ allowlist outbound
của client theo AGENTS.
Phép đo: chạy recipe hai client hai vòng đã có; bắt PCAP ở cả hai đầu; so **cổng UDP client tự báo trong packet 99**
với **cổng nguồn thật** của gói UDP sau NAT; ghi chiều nào thông, chiều nào không, và client có trả lời về địa chỉ nguồn
quan sát được hay chỉ gửi tới địa chỉ server báo trong 153.
Acceptance: kết luận có bằng chứng cho một trong ba nhánh — (a) trực tiếp dùng được như hiện tại; (b) cần server học
endpoint thật (đầu vào cho R1f); (c) cần relay, khi đó mở mốc thiết kế relay riêng trước M7. Một ca hai người chơi
chung một NAT cũng phải được ghi nhận: baseline lúc mở N1 còn binding theo IP. R1f sau đó đã tách account identity
theo session/PlayerId ở mức source/TCP; native shared-NAT vẫn cần nghiệm thu riêng.
Ngoài phạm vi: mọi loại NAT, IPv6, nhiều ISP. Một nhà mạng di động và một IP public là đủ cho quyết định kiến trúc.

<a id="rust-n1-result"></a>
**Kết luận N1 — chốt 12/11.** Nguồn: [bằng chứng CP261](evidence/rust-service/internet-observation.json) và
[xác nhận của chủ dự án](evidence/owner-directives/n1-uplink-and-result.json). Chủ dự án xác nhận uplink của máy chạy
client trong đợt đo là **hotspot điện thoại 4G**; đây là câu trả lời cho câu hỏi uplink mà CP261 để mở.
Kết quả: hai client KR thật qua đường Internet đã đo chạy trọn account → phòng → hai kết quả đối nghịch → reset →
trận tiếp. Cổng UDP client A tự báo ở packet 99 **khác** cổng thật sau NAT, nhưng client B **trả lời về địa chỉ nguồn nó
quan sát được**, nên UDP vẫn thông hai chiều. **N1 đạt trong phạm vi: ít nhất một phía tới được theo địa chỉ server báo**
(ở đây phía B đi qua NAT do ta kiểm soát). CP264 đã đối chiếu lại1124 pin CP261 và ghi nhận đóng phạm vi này; [quyết định/evidence](evidence/rust-service/n1-acceptance.json).

Khoảng trống khi chốt N1 ban đầu là **cả hai phía sau NAT đổi cổng**. CP266 bên dưới đã đo ca đó; kết quả âm
không mở rộng phạm vi N1 đã đạt.

**N1b — hai phía đều sau NAT đổi cổng.** Giữ nguyên topology N1, đổi NAT phía B sang đổi cổng nguồn ngẫu nhiên và bỏ
ánh xạ cổng tĩnh, để B giống một người chơi sau NAT gia đình. Chạy recipe hai client, tối đa hai lượt native, bắt PCAP
hai đầu. Kết luận cần có: (a) vẫn thông, ghi rõ nhờ cơ chế nào; (b) không thông nhưng client có gửi UDP tới một địa chỉ
mà server học được, khi đó R1f cho server học endpoint thật; (c) không thông và không có đường học, khi đó mở mốc thiết
kế relay trước R1f. Ca hai người chung một NAT không thuộc N1b; nó được sửa ở R1f.

**Kết quả N1b — CP266:** đã dùng đúng hai lượt native trên binary baseline CP261, giữ riêng raw/hash/cleanup.
Cả hai đi hết account/phòng → hai kết quả/reset → Start3, nhưng các cửa sổ native UDP không có ingress/helper ở cả hai
phía. Lượt2 cho phép quan sát gói ở lớp cloud, vẫn không có ánh xạ DNAT public, đã thấy **cả hai cổng nguồn sau NAT
khác packet99**. Native gửi tới cổng153, không có UDP tới service trong capture để học endpoint.
[Contract/đối chiếu](PROTOCOL.md#rust-n1b-dual-nat), [evidence](evidence/rust-service/n1b-dual-nat.json).
Kết luận theo nhánh **(c) cho đúng recipe đã đo**: cần relay/endpoint riêng; thiết kế CP267 đã giao, R1f đã merge. Không retry N1b,
không suy rằng mọi nhánh client đều không thể traversal. Relay mới có acceptance riêng bên dưới. TCP kết quả không chứng minh đồng bộ UDP.
[Thiết kế đã chốt](RUST_SERVICE_ARCHITECTURE.md#relay-endpoint-design) tách endpoint khỏi session identity và giữ direct legacy.
Implementation relay chỉ được nghiệm thu tương thích sau native chứng minh
send→relay capture→peer ingress/key/helper/apply, hai chiều/hai vòng/reset/old packet/EOF; ngoài phạm vi đo CP266.
K6c/K7/N1 acceptance cũ không đổi; shared-IP identity đã sửa source/TCP ở R1f, không tự chứng minh native UDP hai NAT.

<a id="rust-relay"></a>
**RUST-N1R — relay opt-in đã tích hợp, đạt phạm vi prototype hai người.**
[Contract](protocol/udp-peer.md#rust-relay-endpoint-scope), [module và quyết định](RUST_SERVICE_ARCHITECTURE.md#relay-endpoint-design),
[evidence và đối chiếu acceptance](evidence/rust-service/n1r-fixed2.json), [phần còn mở](RESEARCH.md#gap-relay-endpoint).
Source nằm trong nhánh bàn giao; merge qua PR là bước riêng. Không đóng full R1, M5 hoặc đích dịch vụ nội bộ.

| Tiêu chí prototype | Kết luận và giới hạn |
|---|---|
| Tách endpoint khỏi account và membership | Đã tích hợp. Relay chỉ bật khi có account admission, policy phòng và pool mạng rõ ràng. IP không cấp identity. |
| Reserve trước publish, bounded queue/rate/TTL, invalidation | Unit và TCP/UDP tổng hợp đạt. Có đối chứng malformed, tuple lạ, rebind, revoke, exhaustion và stale owner; đây không phải native proof. |
| KR thật gửi và nhận qua relay ở hai NAT đổi cổng | Đạt trên hai bản copy diagnostic chạy Wine: send → capture ingress → reverse socket egress → peer ingress → key/helper → actor thay đổi, cả hai chiều và hai vòng. |
| Kết quả, reset và trận tiếp | Hai kết quả đối nhau, reset và Start3 đã đo trên cùng binary. |
| Gói cũ và đối chứng hiện hành | Exact datagram vòng trước tới đúng cổng đã nghỉ, cùng tuple sau NAT, không chuyển tiếp; input hiện hành sau đó vẫn tới actor vòng mới. |
| EOF khi bom đang chờ và fence | Kill đúng tiến trình B đã định danh; A nhận kết quả, về phòng, xóa ID B, nhận chief và không nổ quá hạn. Có UDP được gửi tới cổng đã nghỉ sau EOF nhưng không còn egress. |
| Giữ direct legacy | Bộ TCP và byte nhận so với baseline đạt. Native cuối R1 vẫn là việc riêng. |

Lượt chứa phép stale có lỗi guard của harness sau kill B; kết quả toàn lượt vẫn là thất bại. Chỉ tái sử dụng phần
stale/current đã kiểm độc lập; một lượt EOF bổ sung duy nhất khép phần thiếu. Chi tiết số lượt, raw/hash và cleanup
ở evidence, không sửa kết quả cũ.

**Giới hạn nghiệm thu:** đường mạng kiểm soát có một chặng Internet UDP; phía còn lại dùng tunnel qua SSH/TCP và
SNAT kiểm soát. Đây không là hai ISP độc lập, CGNAT thực tế hoặc mọi topology Internet. Không suy mọi loại UDP đã đo.
Thông tin topology, endpoint, NAT và tham số cấu hình thực giữ local. K6c/K7/N1 cũ không đổi.

Prototype giữ cổng đã nghỉ đến khi service dừng và không lặp low-byte key của phòng trong instance, kể cả reservation
đã hủy. Hết pool/key thì từ chối Start trước publish. Chưa nhận restart hoặc dùng lại cổng là an toàn; source IP,
CRC và key không xác thực UDP. Spoof first datagram giữa người chung IP còn mở. Relay bốn/tám người và tải 50 người,
8 phòng phải đo riêng, không suy từ số socket lý thuyết.

Rollback bằng policy `LegacyDirect` và binary/config baseline trước Start; không đổi route giữa vòng. Giữ Python,
harness và fixture làm đối chứng. Chỉ mở rộng prototype khi có acceptance cho mesh, tài nguyên và lifecycle tương ứng.

<a id="rust-r1"></a>
**RUST-R1 — đạt tái cấu trúc lõi phòng và hồi quy native trong phạm vi profile hiện hành.**
Không đổi byte trên wire của profile legacy 2/4/8/account. Native của binary sau refactor đã được đo riêng; [đối chiếu acceptance](evidence/rust-service/r1-native-final.json).

| Bước đã merge | Cơ chế hiện có | Giới hạn / nguồn chuẩn |
|---|---|---|
| R1a–R1b | `RoomRules` normalize cấu hình thành Result/Departure/Bomb/Life/TeamPolicy | [Policy](protocol/rust-boundary.md#rust-r1b-policies); JSON compatibility còn cờ cũ |
| R1c | `PlayerId` độc lập slot; `FirstVacant` opt-in, template106 chung | [Slot/profile](protocol/room-membership.md#rust-r1c-player-slots); chưa hồ sơ account tổng quát |
| R1d | Header KR chuẩn, parser/builder theo opcode trong `kr-wire::kr00967` | [Wire](protocol/rust-boundary.md#rust-r1d-wire-builders); một số body vẫn cần template đã pin |
| R1e | Registry có typed RoomKey, listing và recipient queues độc lập | [Registry](protocol/room-membership.md#rust-r1e-registry); serving vẫn chọn phòng cố định, nhiều phòng thuộc M7 |
| R1f | Account profile theo session-owned PlayerId, endpoint theo channel hiện hành; IP chỉ restriction | [Binding](protocol/room-membership.md#rust-r1f-session-binding); native chung NAT còn thiếu; relay prototype hai người có acceptance riêng |
| R1g | Budget transport/allowlist cấu hình độc lập profile; PR348 đã merge | [Admission](protocol/rust-boundary.md#rust-r1g-admission); 65 socket không phải tải 50 người KR |

Acceptance cuối R1: toàn bộ bộ TCP hiện có đạt và **một lượt native hồi quy cho mỗi profile 2, 4, 8 người và đường
account**, không thêm claim mới. Relay có acceptance riêng ở [N1R](#rust-relay), không suy từ hồi quy direct legacy.
R1a/R1b/R1d giữ hành vi; các policy opt-in mới của R1c/e/f/g giữ byte profile cũ. Không thêm cờ theo sức chứa,
alias theo identity hoặc nhánh `capacity() == N`. Rollback từng lát cắt; Python RE/reference giữ nguyên.

Đối chiếu cuối: bộ TCP giữ byte baseline; trên Wine, các profile 2, 4, 8 người và account đều có native hai kết quả
đối nhau, reset và Start3 trên cùng binary. Đường account còn kiểm token, ID/name/echo, transport và profile thuộc
đúng chủ sở hữu. Đây là hồi quy refactor, không đóng full M5 hoặc tính năng phòng tổng quát.

Lượt bốn người đầu mất raw do harness export thiếu import, nên không dùng để nghiệm thu; lượt bổ sung có đủ raw
và kiểm độc lập. Lượt tám người thất bại ở unmount sau khi raw đã copy, được phục hồi nguyên byte và seal với exit 1.
Native kết quả, reset và chuyển động ở từng hướng peer đã kiểm riêng; PCAP UDP kế thừa chỉ nhận bốn IP nên bị thiếu,
không dùng để khẳng định đã capture đủ mọi hướng hoặc mọi loại UDP. Không chạy lại tám người chỉ để đổi exit code.
Các lỗi, phép phục hồi và giới hạn nằm ở evidence; raw và kết quả cũ giữ nguyên.

Điều kiện chuyển việc đã đủ cho refactor R1; tiếp phép thử map theo dashboard. Scope M7/G1/M6/M8, relay mesh và
restart không được suy đạt từ hồi quy này. Không đổi source hoặc policy runtime trong đợt nghiệm thu cuối.

<a id="rust-g1"></a>
**RUST-G1 — gameplay mở rộng cho giai đoạn 1.**
Phạm vi: (1) kim và cứu trên Rust theo contract đã đo ở Python; (2) terrain và item nền cho phòng 4 và 8 người, hiện
bị từ chối ở cấu hình; (3) sáu map ladder đã chốt 11/11 (Camp08, Factory07, Forest07, Village10, Tomb12, Patrit14)
và tập item giữ lại theo [tiêu chí G1 hiện hành](#phase1-acceptance). Mỗi map cần đúng dữ liệu và consumer của nó; mỗi nhóm item cần consumer cùng một ca dùng, một ca
không đủ điều kiện, hết hạn/tiêu thụ, peer thấy đúng và reset — theo đúng yêu cầu đã ghi ở
[kiến trúc](RUST_SERVICE_ARCHITECTURE.md). Luật đặt trong `RoomRules` và dữ liệu map/item, không thêm nhánh theo sức chứa.
Đầu vào để chọn danh sách: [kiểm kê nội dung](CONTENT.md) sinh từ pack (map theo họ, item được map dùng, script).
Kiểm kê là dữ liệu tĩnh; cột "server phải làm gì" điền dần bằng ca chạy thử, mỗi họ map hoặc nhóm item một ca.
Acceptance: native trên Rust cho từng map/nhóm item được công bố, hai vòng liên tiếp, có ca âm tính. Phần chưa đo thì
tắt, không gửi ACK giả. Toàn bộ map/item/mode còn lại thuộc giai đoạn sau theo định hướng dài hạn.

Dữ liệu tĩnh đã chuẩn bị cho G1: `tools/export_map_profile.py` xuất profile từng map từ pack, và
[ngữ nghĩa tile](content/tile-semantics.md) nêu quy tắc ứng viên suy loại ô (trống, chặn, thùng) từ bảng tile của client.
Quy tắc mới chỉ được kiểm trên ExVillage01 (195/195 ô), nên với map khác nó là ứng viên cho tới khi có trận native.
Thứ tự thử map đề xuất theo số ô quy tắc chưa phân loại được: Factory07 (0), Forest07 (1), Patrit14 (1), Village10 (18),
Camp08 (50), Tomb12 (104). Các loại ô chưa đo hành vi (bụi cỏ, thùng cứng, đường kẻ, giếng, cầu…) phải đo riêng trước khi
công bố map chứa chúng; profile tĩnh chưa thay được adapter cho các packet vào trận.

<a id="phase1-acceptance"></a>
### Nghiệm thu giai đoạn 1 cho các mốc sau M7

Mục này là tiêu chí nghiệm thu hiện hành của M5b, N1R-b, G1, M6 và M8. Định nghĩa M5, M6 và M8 ở
[mục milestone](#rust-service-milestones) viết cho phạm vi rộng hơn (inventory, ledger, thưởng) và chỉ còn là đầu vào
cho các đợt sau. Một mốc đạt khi mọi dòng "phải có" đạt trên client thật, trừ dòng ghi rõ cách kiểm khác. Việc ở dòng
"không thuộc mốc" không được kéo vào. Chi tiết wire phải đo, không tự đặt luật rồi ACK giả.

**M5b — account bất kỳ.** Phải có:

- Account do admin tạo bằng CLI, không sửa config và không restart service, đăng nhập được, vào sảnh, tạo hoặc vào
  phòng, chơi hết một trận và ván kế.
- Tên hiển thị và hồ sơ gửi cho client sinh từ DB, không từ fixture theo account.
- Hai account mới đăng nhập từ cùng một IP công khai không lẫn danh tính của nhau.
- Khi DB bận hoặc hàng đợi đầy lúc đang có trận: người đang chơi không bị ảnh hưởng, người đăng nhập mới nhận lỗi rõ
  ràng, DB hồi lại thì đăng nhập được. Đây là ca còn nợ của M5.
- Sai mật khẩu, account bị khóa và đăng nhập trùng chỉ cần chạy lại bộ TCP đã có.

Không thuộc mốc: người chơi tự đăng ký trong client, cấp độ, EXP, tiền, inventory.

**N1R-b — relay cho phòng nhiều người.** Relay là policy mặc định của dịch vụ giai đoạn 1; `LegacyDirect` giữ lại cho
chẩn đoán và hồi quy. Phải có:

- Một trận 4 người và một trận 8 người qua relay, mỗi trận tới kết quả, reset và ván kế.
- Một ván kế sau khi có người rời, để kiểm cấp lại đường cho roster không còn đủ 4 hoặc 8.
- Một người rớt mạng giữa trận: đường của người đó được thu hồi, những người còn lại chơi tiếp.
- Cổng và key dùng lại được: đặt pool nhỏ, chạy số ván vượt kích thước pool trong một instance; gói của ván cũ không
  lọt sang ván mới.
- Sau restart service, phòng mới chơi được và gói client cũ gửi tới cổng cũ bị bỏ.
- Hai người chung IP công khai trong cùng phòng: gói đầu của người này không chiếm được đường của người kia.
- Ghi số cổng cần cho 8 phòng 8 người và luật firewall tương ứng vào tài liệu vận hành.

Không thuộc mốc: tự dò NAT để đi thẳng, relay trên nhiều instance, kiểm tải (thuộc M8).

**G1 — sáu map ladder, item và nhân vật.** Phạm vi và dữ liệu tĩnh ở [RUST-G1](#rust-g1). Shoe/Punch làm theo
ma trận và nghiệm thu theo nhóm theo tiêu chí 6; các checkpoint/PR cũ giữ nguyên lịch sử:

1. **Adapter dữ liệu map.** Tên map, dữ liệu Start và các packet vào trận sinh từ profile xuất từ pack. ExVillage01
   qua adapter phải cho đúng byte của fixture hiện hành; sau đó Factory07 chạy một trận.
2. **Chọn map trong phòng chờ.** Chủ phòng đổi map, người khác thấy map mới, Start dùng đúng map đó. Phạm vi
   Factory07/Village10 đã có [contract/evidence](protocol/load-phase.md#rust-room-map-selection); không suy terrain/roster rộng hơn.
3. **Kim và cứu** trên Rust theo contract đã đo ở Python.
4. **Terrain và item nền cho mọi cỡ phòng**; [lát ExVillage01 roster2/4/8 đã đạt](protocol/terrain.md#rust-player-terrain). Native power1→2 và ba item nền không chứng minh mọi item/tầm nổ/map đã tương thích.
5. **Các map còn lại** theo thứ tự Forest07, Patrit14, Village10, Camp08, Tomb12. Mỗi map một trận hai vòng: spawn
   đúng, thùng vỡ đúng, item rơi và nhặt được. Loại ô chưa đo phải đo trước; chưa đo thì map đó chưa được mở. Không
   yêu cầu chứng minh từng ô của map ngoài các tiêu chí này.
6. **Nhóm item của sáu map.** Theo [quyết định cắt phạm vi item](evidence/owner-directives/g1-item-scope-cut.json),
   G1 chỉ giữ item nền Bomb/Fire/Roller, MaxPower, kim/cứu, Shoe và Punch. Mỗi nhóm giữ có một ca dùng, một ca không
   đủ điều kiện, peer thấy đúng, reset đúng; Shoe/Punch nghiệm thu gộp một ma trận hướng/khoảng cách, một PR mỗi nhóm.
   Mọi nhóm khác trong bảng rơi sáu map có trọng số 0 và chuyển sang sau giai đoạn 1.
7. **Nhân vật.** M7e chỉ có chỉ số cho hai nhân vật đã đo. Nhân vật chưa hỗ trợ bị từ chối rõ ràng, không đóng kết
   nối (issue 457); đo thêm nhân vật từ `BomberAttr`
   không là điều kiện đóng G1.
8. **Client tiếng Việt trên Rust.** Theo [quyết định chủ dự án](evidence/owner-directives/g1-vi-client-smoke.json),
   trước khi đóng G1 chạy một trận native hai vòng bằng client 00967 bản vá L1 `vi` (exe, dữ liệu dịch và font hiện
   hành) trên service Rust: một map G1 và item thuộc nhóm giữ, đăng nhập, phòng, trận, kết quả và reset không lỗi.
   Các phép đo G1 vẫn dùng client KR không vá chữ.

Map được mở từng cái. Theo [quyết định chủ dự án](evidence/owner-directives/g1-map-roster-limits.json), G1 đạt khi
Village10 và Tomb12 chơi được trong phòng **2–6 người**, còn Camp08, Factory07, Forest07 và Patrit14 trong phòng
**2–8 người**, cùng các tiêu chí gameplay, item, hai vòng/reset và ca âm ở trên. Dùng spawn gốc, không ép hoặc dùng
chung tọa độ để nâng sức chứa. Quyết định chỉ đổi phạm vi nghiệm thu của hai map, chưa chứng nhận map nào đạt.
Không thuộc mốc: map và item ngoài sáu map này, mode khác chế độ thường, monster, script.

**M6 — lưu kết quả, thưởng 0.** Phải có:

- Mỗi trận ghi đúng một bản ghi bền vững: phòng, map, thời điểm, lý do kết thúc, và với từng người: account, nhân
  vật, đội, slot, thắng/thua/hòa, có rời hoặc rớt giữa trận hay không.
- Ghi đúng một lần khi report lặp, khi DB bận và khi service bị kill ngay sau kết quả: không mất, không trùng.
- Trận bị hủy ghi là hủy, không ghi thắng thua.
- Nhân vật chọn gần nhất được lưu theo account và hiện lại sau khi đăng nhập lại.
- Client nhận kết quả với thưởng bằng 0; server không cấp gì.
- CLI admin xem được lịch sử trận theo account và theo phòng.

Kiểm bằng DB thật cho các ca lỗi, cộng một trận trên client thật rồi đăng nhập lại. Không thuộc mốc: EXP, cấp độ,
tiền, bảng xếp hạng, inventory. Schema chỉ giữ chỗ cho ledger và inventory.

**M8 — vận hành.** Phải có:

- **Gói server:** binary, config và mẫu wire có manifest hash; máy cài xuất nội dung map, item và nhân vật từ pack. Chạy được
  trên một máy Linux sạch, không có repo và không có `local/`. Dữ liệu trích từ client không commit; gói được dựng
  tại chỗ từ pack bằng một lệnh có tài liệu.
- **Gói cho người chơi:** chạy client trên Wine; thử trên Wine và Windows trong máy ảo theo
  [quyết định 12/11](evidence/owner-directives/player-environments.json). Gói gồm hướng dẫn, phiên bản Wine đã nghiệm thu,
  cách dựng prefix và cấu hình trỏ tới server. Trên mỗi môi trường, từ máy sạch không phải máy phát triển: cài, đăng nhập,
  vào phòng, chơi hết một trận qua server trên VPS Internet thật, client ở ít nhất hai mạng khác nhau, một mạng 4G/CGNAT
  ([quyết định 18/11](evidence/owner-directives/release-real-network.json)); kiểm transport companion trên gói triển khai; lượt Windows làm sớm.
  Theo [quyết định 18/11](evidence/owner-directives/m8-multilang-launcher.json): ba bản đã vá `vi`/`en`/`ko` ở thư mục riêng
  (chữ, ảnh, video `nm.bik` theo ngôn ngữ); launcher đồ họa đẹp, hiện đại, chất arcade, chọn ngôn ngữ; thử hai bản song song cùng phòng. Đăng nhập 1P/2P và chơi thử ở màn đăng nhập có sẵn trong game; launcher chỉ chọn ngôn ngữ, quản lý tài khoản và nút "Vào game"; kiểm khả thi trước ([quyết định 18/11](evidence/owner-directives/m8-ingame-login.json)).
- **Kiểm tải:** 50 người đồng thời và 8 phòng cùng chơi qua relay. Trước khi đo phải có tần suất gói UDP của một
  client thật và ngưỡng CPU, RAM, độ trễ chuyển tiếp, tỉ lệ rơi gói. Tải tổng hợp phát lại traffic đã thu; cùng
  lúc có ít nhất hai phòng client thật để xác nhận client thật không bị ảnh hưởng. Lượt có một cặp native là kiểm thu hẹp.
  Dùng phép đo phát tải nội VPS cho tiêu chí relay (p99 ≤100 ms, rơi ≤0,5%). Qua hotspot 4G, chỉ ghi p99 (mốc tham chiếu 250 ms) và tỷ lệ rơi vì tải dồn chung hotspot không đại diện triển khai.
- **Chạy dài:** 12 giờ trên VPS với tải nền tổng hợp, không cần người trông ([quyết định 21/11](evidence/owner-directives/soak-12h.json)).
  Backup mỗi giờ, đặt TTL phiên 2 giờ để kiểm hết hạn và đăng nhập lại, xoay log nếu có. RAM, FD, listener, phòng và route phải về mức nền sau tải; không còn phòng ma.
- **Giám sát:** log có ID phiên, phòng và trận, không lộ mật khẩu hay token; số người online, số phòng, số trận, số
  cổng relay đang dùng, lỗi DB; có điểm kiểm tra sức khỏe.
- **Admin:** tạo, khóa, mở khóa, đặt lại mật khẩu, ngắt một người chơi, đóng một phòng; mọi thao tác có audit.
- **Backup và restore:** backup khi service đang chạy, restore vào máy sạch, đăng nhập và chơi trận mới được; ghi thời
  gian khôi phục và lượng dữ liệu mất đo thực.
- **Dừng và khởi động lại:** dừng có trật tự không để trận dở mà không ghi; khởi động sau khi bị kill không còn phòng
  ma và DB nhất quán. Diễn tập một lần nâng cấp binary rồi quay lại bản cũ.
- **Lỗi khởi động client** ([#9](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/9)): đếm tỉ lệ trong các
  lượt client thật của kiểm tải và chạy dài; tỉ lệ đáng kể thì mở lại.
- [Tài liệu vận hành tiếng Anh](OPERATIONS.md): cài đặt, giám sát, quản trị, khôi phục và gói người chơi.

Không thuộc mốc: nhiều instance, nhiều kênh, HA, trực sự cố, chống gian lận ngoài phần đã có.

**Đích giai đoạn 1 đạt khi** M7, M5b, N1R-b, G1, M6 và M8 đều đạt theo mục này. Theo [quyết định 12/11](evidence/owner-directives/no-playtest.json),
không cần buổi chơi thử với người chơi thật; nghiệm thu dùng client thật do nhóm tự chạy và tải tổng hợp.

<a id="rust-service-exit-criteria"></a>
### Khi nào đủ demo, dịch vụ nội bộ và phát hành rộng hơn?

| Mức bàn giao | Điều kiện đủ, chưa đạt chỉ từ Pythongate/build |
|---|---|
| Rust demo nội bộ tương thích | M0–3 nativeactual2/twocycles/reset/Start3/basic+negative/lifecycle trênRust, package/limits. Identitydiagnostic phải ghi rõ; M4 nếu quảng bá4/8; không tựgọixác thực đầy đủ/toàn bộ game |
| Dịch vụ nội bộ bền vững | Thêm M5clientbridge có kiểm quyền sở hữu, M6durableprofiles/inventory/resultreward trongphạm vi đã chọn, M7roomflow, M8restore/admin/rate/lỗi DB/monitoring/rollback; native4 nếu quảng bá bốnngười. Explicitproductpolicy/unsupportedactionsdisabled; audit/reconcile |
| Phát hành rộng hơn | Tất cả internalcriteria và kiểm bảo mật/credential bridge/threat model có bằng chứng, giữ owner review waiver, độ tin cậy của report/abuse-validation theo phạm vi công bố, measuredcapacity/soak/SLO/alert/oncall/retention/upgrade-drain/recoverydrill, delivery/provisioning hỗ trợ người dùng. Không khẳng định mạngInternet thực/ISP/CGNAT hoặc mọiNAT nếuchưakiểm; khi quảng bá endpointInternetthực thì đo riêng trênendpointkiểmsoát, không sửa lại K6cWAN/K7đãđạt thànhdependencyngầm |

Chat/social/friends/whisper ưu tiên sau basic/accountstability; roomchat cầnrate/moderation/wireconsumer.
Shop/economymởrộng sauledger/inventory vàproductpolicy; guild/mission/boss/revival/event/modesphụ sau đó
theo nhu cầu, không làblocker bảnchơicơbản. Không hứa ngày/phầntrăm/sốcheckpointcòn lại: authbridge/roomdynamic/
inventoryprojection/authorityvalidation làunknown effort; ước lượng chỉ sau số liệu lát cắt đầu, nêuassumptions.

<a id="full-game-roadmap"></a>
### Lộ trình sau giai đoạn 1: tới gameplay đầy đủ

Lộ trình tới đủ item, map và mode chưa cam kết thời gian. Bước 0 đã hoàn tất; chủ dự án cho mở F1 sớm.
Số liệu từ [kiểm kê pack](CONTENT.md) không chứng minh tính năng còn chạy. Dùng [xếp loại A/B/C](content/classification.md) để chọn phép thử và ước lượng từng đợt.

| Đợt | Nội dung | Số liệu kiểm kê | Phụ thuộc và điều chưa biết |
|---|---|---|---|
| F1 Trận thường đầy đủ | Mọi map đấu theo theme và biến thể; mọi item được map dùng; phương tiện; đủ nhân vật | 169 + 144 map; 105 item; 28 phương tiện; 63 nhân vật | Dựa trên G1 (map và item nạp từ dữ liệu). Giả thuyết phần lớn là loại A/B; map có script phải thử riêng |
| F2 Mode đấu có luật riêng | Các kiểu đấu trên wiki (hồi sinh, nhím, bắt thủ lĩnh, bom hẹn giờ, đánh phối hợp), ConfusedFight, Ladder, ghép trận, giải đấu, kênh theo loại (tân thủ, sự kiện, không item, luyện tập), siêu chủ phòng, đấu loạn 12 người (대난투), xếp hạng 1:1 theo mùa (크아짱), luật phòng (노템전, 노샵, 기샵), phòng ưu tiên S01–S50, bỏ phiếu đuổi, map thưởng ladder, Airplane, BigBattle, SnowyChamp; 21 họ map chưa phân nhóm xếp tạm `F2?` (Smash, UserContest, WinningStreak_Colosseum…); xét lại Free 1v7 | [F2-0](content/f2-mode-catalog.md): 122 map nhiệm vụ và mode riêng thuộc 18 họ | Chưa có mã mode trên wire và luật thắng từng mode; mỗi mode là một bộ `RoomRules` |
| F3 Chơi với máy có script | Monster mode hai mùa, nhiệm vụ, RPG và CA Hero, Hidden Catch, màn thưởng, AIBattle (độ khó theo sao, mở nhân vật ẩn bằng điểm), CA Hero (máu, kỹ năng, trang bị, thuốc, nhiệm vụ), Hidden Catch (thường, thi đấu, chế độ máy xu 100 màn), Monster mùa 2 dạng hành động, 몬스터대작전, chơi một mình, Popcade, SandBox, IamBoss, IamWriggle, hướng dẫn; 8 họ map chạy/thoát màn xếp tạm `F3?` (GolemRun, DragonPalace, EscapeMaze, MineExp…) | 368 + 124 + 37 + 43 map; 770 map có script | Ẩn số lớn nhất: chưa đo bên nào chạy trigger, quái và phần thưởng. Cần RE trước khi định cỡ |
| F4 Hồ sơ, túi đồ, cửa hàng | Cấp và kinh nghiệm, chọn nhân vật, túi đồ, các nhóm trang trí, cảm xúc, bộ sưu tập, cửa hàng, danh hiệu, cường hóa và nâng cấp, tặng quà và phiếu, mật khẩu cấp 2, bộ tăng sức mạnh (파워업 키트), vé ưu đãi (지존권, EXP +50%, VÀNG x2), két VÀNG, quà và rương lên cấp, xóa thành tích; map cửa hàng xếp tạm `F4?` | Trang trí và cảm xúc: khoảng 19.800 mục tài nguyên | Dựa trên M6. Giá không có trong client: lấy wiki/boom-re, thiếu thì tự thiết kế, cấu hình đổi được |
| F5 Xã hội | Chat và thì thầm, loa, thư (쪽지), bạn bè, bang hội (huy hiệu, bang kín), cặp đôi (Kim đôi, thưởng EXP/VÀNG), phòng chat trao đổi, xếp hạng, quảng trường (quà khi ngồi quán cà phê) (광장) với các khu quần áo, trang sức, pet và cà phê xếp tạm `F5?` | Các nhóm Guild, Chatting, Messenger, Ranking | Dựa trên F4 và M8 (lưu bền, chống lạm dụng) |
| F6 Sự kiện và kinh tế theo mùa | CAPass, MagicMarket, chợ sách phép, LuckyCard, bốc thăm và đậu may mắn (뽀끼뽀끼, 알쏭달쏭 쾅쾅, ngọc phép, hộp quà), hợp thành và dừng thời gian, chăm sóc pet (độ thân thiết, niêm phong, nâng cấp, hai pet), điểm danh và quà quay lại, bingo, xúc xắc, câu đố, nhiệm vụ ngày, câu cá, pet, các sự kiện theo mùa (bỏ ưu đãi phòng máy Nexon); map cửa hàng sự kiện xếp tạm `F6?` | Khoảng 25 trong 59 hệ thống của mục "Hệ thống của client" | Nhiều giá trị chỉ server gốc giữ; có thể có hệ thống đã ngừng trong build này. Làm sau cùng, từng cái theo yêu cầu |
| F7 Map tự tạo (CustomMap) | Người chơi tự dựng map và chơi trên map đó; [quyết định 27/11](evidence/owner-directives/custom-map.json) đưa vào lộ trình, hình thức chốt sau | `fx/CustomMap` 158 mục tài nguyên; 5 map ở ba cỡ 15×13, 21×21, 31×13 | Chưa chọn hình thức (trình dựng trong client, công cụ web hay file map chia sẻ); chưa biết upload, kiểm tra hợp lệ và quyền điều khiển |
| O1 Play with friends ("Chơi với bạn bè") | Một nút trong launcher: không tài khoản, không VPS, không cấu hình. Máy người tạo tự chạy server ngầm và hiện mã phòng; bạn bè nhập mã (cùng LAN thì tự thấy). Qua Internet dùng thư viện P2P nhúng (iroh/QUIC, tự xuyên NAT, relay khi cần). Cờ "mở khoá tất cả": đủ nhân vật/item/trang phục, shop miễn phí | [Lõi server Windows](evidence/rust-service/o1-windows-service.json) đã qua Wine: xuất pack, hai client kr-load hoàn tất một ván, backup và dừng sạch; còn tên khách và dữ liệu lưu tại máy người tạo | Dùng chung bước "server đọc dữ liệu từ pack" của M8. Nội dung đầy đủ theo F1/F4 (cùng mã server, khác cấu hình). Launcher một nút và nghiệm thu LAN/Internet còn mở. Người tạo phải mở game suốt buổi |
| S1 Máy chủ tự dựng | [Không có máy chủ chính thức](evidence/owner-directives/distribution.json). Thêm máy, xác minh chứng chỉ từ mã mời, nhớ danh sách và ID theo từng máy. Mã mời S1 và mã phòng O1 dùng chung P2P với tiền tố riêng, tự chuyển mục khi dán nhầm; tách dữ liệu offline. | Phần server có BoomServer.exe, Docker và tarball Linux kèm systemd; xem [hướng dẫn tự dựng](player/guide.vi.md). | Mục Thêm máy chủ làm sau O1; hiện trạng nghiệm thu ở [Bảng điều hành](#dashboard). |
| L Đa ngôn ngữ | Chữ và ảnh có chữ của client bằng tiếng Hàn, Việt và Anh, người chơi chọn khi mở game | 33.486 chuỗi (`vi`: 33.383, còn 2 mục pháp lý; `en`: 32.937 / 98,36%, còn 549 trống); 3.038 ảnh nghi có chữ | Không phụ thuộc F1–F6. Đợt L cốt lõi cho cặp `vi`/`ko` đã qua `CP370`; bản `en` còn lấp nốt `549` chuỗi trống (`1,64%`), rà chất lượng máy dịch và nghiệm thu `en` đầy đủ |

Theo yêu cầu chủ dự án ngày 27/11, mọi họ map, mode và hệ thống của client phải nằm trong một đợt để làm lần lượt, không bỏ sót. [Bảng xếp loại](content/classification.md) không còn dòng "chưa xếp đợt"; đợt có dấu `?` là xếp tạm theo tên, số chỗ xuất phát và script, sẽ chốt khi vào đợt đó. Các hệ thống tìm thấy qua chuỗi client và wiki (giải đấu, kênh, quảng trường, thư, danh hiệu, cường hóa, bốc thăm…) là dòng `roadmap_only` trong bảng xếp loại. Lượt rà Namu Wiki ngày 27/11 (mirror `namu.moe`, 18 trang, đối chiếu chuỗi client) thêm các mục ở F2–F6 trên. Không đưa vào: Tetris, 디지팡 và Bz (gỡ khỏi game năm 2004), Hidden Catch bản cũ (2005), quan sát trận (không có trong client), giải đấu ngoại tuyến và chương trình YouTuber 크아 파트너스. [Quyết định](evidence/owner-directives/full-content-coverage.json) giữ nguồn và giới hạn.

**Thứ tự ([quyết định 20–21/11](evidence/owner-directives/post-phase1-direction.json)):** bước 0 gồm
[bảng xếp loại A/B/C](content/classification.md), ghi/phát lại phiên thật và bộ điều khiển theo trạng thái server.
F1 mở sớm song song với [O1](evidence/owner-directives/offline-friends.json) và S1. Sau F1 tiếp tục F4 → F2 → F5 → F3 → F6. F7 map tự tạo đã vào lộ trình theo [quyết định 27/11](evidence/owner-directives/custom-map.json); hình thức và thứ tự chốt sau. Dựng web phía server cho Dwarf/libcef; bỏ phần riêng Nexon. Phát hành: gói đầy đủ qua link Google Drive, launcher chỉ hiện link, không tự cập nhật.

<a id="f1-normal-battle"></a>
#### F1 — Trận thường đầy đủ

Làm theo thứ tự; nếu một họ cần item hoặc script chưa biết, giữ lớp B/C và tiếp họ độc lập. Mỗi lượt dùng client KR thật trong mạng cô lập.
| Phần | Việc và nghiệm thu native | Ngân sách lượt |
|---|---|---:|
| F1-a Họ map B | Ưu tiên họ có mẫu A: adapter ô đơn trước, tái dùng luật terrain đã pin cho map đối chứng, sau đó nhóm có footprint/cờ đặc biệt đủ bằng chứng. Export pack cho spawn/lưới/drop; kr-load kiểm nhiều map mỗi họ. Hai client chọn map, Load đúng spawn, đặt bom, thử ô/đồ rơi, nhận kết quả và về phòng. Chỉ nâng họ khi đủ mọi map và đối chứng nội dung. | Tối đa 4; ≥16 map/lượt |
| F1-b Item theo map | Ưu tiên hàng placement/drop mà F1-a đã lọc; hai client thấy lộ, nhặt, hiệu ứng và reset; kiểm trường hợp từ chối hoặc hết giới hạn. | Tối đa 2 mỗi nhóm |
| F1-c Nhân vật | Đối chiếu BomberAttr với chọn nhân vật trong phòng/Battle; native đo stat ban đầu, cap và chọn lại sau ván. | Tối đa 2 mỗi nhóm |
| F1-d Phương tiện | Manh mối `local/hy4-vehicle-audit/`: nhặt item → lên phương tiện qua 124/165. Native kiểm hai phía thấy lên, di chuyển, xuống hoặc mất phương tiện và reset. | Tối đa 2 mỗi nhóm |
| F1-e Script map | Tách trigger/quyền thực thi theo họ; native kiểm kích hoạt, tác động hai client, kết quả và reset với đối chứng không kích hoạt. | Tối đa 2 mỗi nhóm |
Không mở lại RE ngoài khoảng trống cụ thể. Chỉ chạy khi còn chỗ host và lấy được lease Wine; không dùng tiến trình soak cho F1.

**Đợt L (đa ngôn ngữ)** là mong muốn chủ dự án nêu ngày 12/11, chưa chốt phạm vi. Nguồn có sẵn nằm ở repo
`boom-re-l10n` (nhánh `claude/l10n-kr-vi` @ `89b1497`, thư mục `l10n/`): `catalog.csv` có **33.486 dòng** với bản dịch
tiếng Việt cho **33.383 chuỗi** (chỉ còn 2 mục điều khoản pháp lý chờ duyệt ở `review_pending.csv`); `catalog_en.csv` có
**32.937 / 33.486 chuỗi (`98,36%`) tiếng Anh** gồm `26.782` dịch từ `tm_en.csv`/`en_review.csv`/`en_override.csv`,
`5.719` ứng viên lấy từ [client PopTag 0.7.8](content/client-language.md#poptag) (`5.522` `candidate` + `197`
`casefold_candidate`), và `441` dòng duyệt tay `en_id.csv` (chỉ còn `549` dòng trống `1,64%`, chủ yếu `csysqstr.ssd`,
`AIBattleSay_*` và chuỗi cứng exe). Về media/ảnh: `images_text.csv` liệt kê `3.038` ảnh nghi có chữ (trong đó
`images_en_candidates.csv` có `1.187` ứng viên PopTag với `576` ảnh khác KR, `images_todo` có 8 ảnh đã xử lý và 681 ảnh
có bản khác ở client VN); nhánh `boom-re-l10n` cũng đã dựng `l10n_share_pack` (gộp `.idd` chung + `.idx` riêng cho `vi`/`en`)
và video mở đầu `nm.bik` bản VN/Bắc Mỹ.

[So tĩnh hai file exe](content/client-language.md) cho thấy client 00967 là build đa vùng bị khóa ở tiếng Hàn: engine
tự giữ bảng mã, có sẵn mã ngôn ngữ cho Hàn, Việt, Anh, và font đã đủ chữ Việt. Theo
[quyết định 13/11](evidence/owner-directives/l10n-utf8.json), đợt L **đưa mọi chữ về UTF-8**: một bản vá chung cho ba
ngôn ngữ, người chơi khác ngôn ngữ đọc được chữ của nhau, server lưu và chuyển chữ UTF-8. Mẫu PopTag thực tế có lớp
949/cache hai byte và wrapper J9 mang UTF-8, chưa là engine UTF-8 thuần. L1 đã chọn 949x trong bộ nhớ và trên wire
cho client đã vá, với UTF-8 ở biên lưu trữ của server. [Tài liệu ngôn ngữ](content/client-language.md#utf8) giữ kết quả
nghiệm thu vi/ko và phạm vi hoãn.

Người chơi chọn ngôn ngữ ở trình mở game (mỗi ngôn ngữ một bộ chuỗi, font và ảnh), không phải trong menu của client.
Giai đoạn 1 vẫn dùng client gốc với bảng mã 949. Mọi thay đổi làm trên bản copy; client và pack gốc giữ nguyên.

Cách vào mỗi đợt, giống nhau cho mọi đợt:

1. **Xếp loại trước khi ước lượng.** Bắt đầu bằng kiểm kê tĩnh, rồi thử ngắn theo họ map, nhóm item hoặc hệ thống
   (mặc định tối đa hai lượt native mỗi đợt). A là đã có hoặc chỉ cần dữ liệu, B cần wire/luật đã hiểu, C còn ẩn số cần RE.
   Ghi kết quả qua tool sinh [bảng xếp loại](content/classification.md).
2. **Chỉ RE cho loại C**, theo từng hệ thống; client KR không có bảng handler tĩnh theo opcode nên không RE trước hàng loạt.
3. **Code theo dữ liệu:** map, item, nhân vật nạp từ file sinh từ pack; mode là bộ luật trong `RoomRules`; không thêm
   nhánh theo từng map hay từng item vào lõi phòng.
4. **Nghiệm thu theo nhóm bằng client thật**, mỗi nhóm một checkpoint; tính năng chưa hỗ trợ phải tắt rõ ràng, không ACK giả.

Phép thử Village10 đã xác nhận mã 1104 lookup đúng tên map trong build đang đo, đồng thời bác bỏ việc chỉ đổi mã
đang chọn là đủ với profile cũ. Xem [phép đo ban đầu](protocol/load-phase.md#village10-map-selection) và
[route G1](evidence/rust-service/g1-acceptance-matrix.json). Kết quả theo route không mở đợt F1.

<a id="issue-order"></a>
### Issue hiện hành và backlog theo nguồn chuẩn

Bảng này chỉ phân công/thứtự; acceptance/PR/bằngchứng ởissue. [Catalog](COVERAGE.md) dẫn featureID→issue,
[reconciliation cóngày](evidence/issue-reconciliation/README.md) giữ lýdođóng/thaythế, khônglàplan thứhai.

| Thứ tự/scope | Issue | Trạng thái/phần còn thiếu |
|---|---|---|
| RE được giữ làm đầu vào | [#14/KRE-005b](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/14) | K5 basic/K6a/K6b giả lập đã đạt trong scope. CP193–196 NAT/UDP delay-loss/EOF có nguồn; CP197incoming opt-in có controls; CP207native4freshrestart/UDPimpairment đã kiểm; K6c WAN giả lập/K7 đạt CP212; CP211 native8relocatedbundle/two4v4 đã merge PR283. CP213 positivevariants copy4b và negativeManner1v7 copy8d đã đo; source CP213 được giao riêng theo provenance team-code-delivery, không sửa raw cũ. Không còn taskactiveemptyretry; tiếp Rustmilestones theo chỉ đạo mới; audit theo nhóm tính năng. N1 đã đạt phạm vi riêng, N1b âm; fullauth/authority/general variants backlog ngoài gate. |
| Control theo trigger/gate | [#1/KRE-001](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/1), [#2/KRE-002](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/2) | CP178 K0 originalWindowscontrol/ownership đã đủ, #1 đã đóng qua PR250; #2 giữ widerWCP/launcherconfig; K1 R2 đã đạt CP179, không lặp cold3. |
| Codec backlog/identity hiện hành | [#3/KRE-003](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/3), [#9/KRE-005a](https://github.com/aquaplatinumberlitz/boom-kr-server/issues/9) | Fullcodec/livebounds vàintermittentmainstartupcause cònthiếu; khônglặpprimitive/auxiliarylocale. |

### Tra theo chức năng

[Cây/coverage/dependency sinh từ catalog](COVERAGE.md) thay bản đồ lặp theo checkpoint tại đây.
Catalog chỉ dẫn về contract/câu hỏi/evidence; không giữ một thứ tự công việc khác.
Lịch sử từng checkpoint bất biến ở [manifest](evidence/checkpoints/manifest.json).

<a id="plan-archive"></a>
### Mục lịch sử đã chuyển sang PLAN_ARCHIVE

Nhánh RE trước chỉ đạo Rust, định nghĩa và nghiệm thu gate K0–K7, phương pháp mở nhánh, kiến trúc Python đề xuất và
danh mục task lịch sử nằm ở [PLAN_ARCHIVE.md](PLAN_ARCHIVE.md). Các anchor dưới đây giữ lại để link cũ (catalog,
evidence bất biến) vẫn hợp lệ; không thêm nội dung vào mục này.

- <a id="k7-evidence-review"></a>[Đối chiếu K7 hardening/demo — đánh giá lại CP212](PLAN_ARCHIVE.md#k7-evidence-review)
- <a id="basic-acceptance-review"></a>[Nghiệm thu K5 basic local và phần thiếu K6a — CP188](PLAN_ARCHIVE.md#basic-acceptance-review)
- <a id="k5-acceptance"></a>[Nghiệm thu K5 basic local và phần thiếu K6a — CP188](PLAN_ARCHIVE.md#k5-acceptance)
- <a id="gates"></a>[Dependency và gate](PLAN_ARCHIVE.md#gates)
- <a id="k0-k2a-acceptance"></a>[Nghiệm thu K0 và bước tĩnh K2a tại CP178](PLAN_ARCHIVE.md#k0-k2a-acceptance)
- <a id="k1-acceptance"></a>[Nghiệm thu K1 recipe offline R2 tại CP179](PLAN_ARCHIVE.md#k1-acceptance)
- <a id="k2-acceptance"></a>[Nghiệm thu K2 codec/hello profile offline tại CP181](PLAN_ARCHIVE.md#k2-acceptance)
- <a id="k3-evidence-review"></a>[Nghiệm thu K3 profile local tại CP186](PLAN_ARCHIVE.md#k3-evidence-review)
- <a id="k3-acceptance"></a>[Nghiệm thu K3 profile local tại CP186](PLAN_ARCHIVE.md#k3-acceptance)
- <a id="k4-evidence-review"></a>[Nghiệm thu K4 phòng/load/start local tại CP187](PLAN_ARCHIVE.md#k4-evidence-review)
- <a id="k4-acceptance"></a>[Nghiệm thu K4 phòng/load/start local tại CP187](PLAN_ARCHIVE.md#k4-acceptance)
- <a id="k6a-acceptance"></a>[K6a hai client cùng host — đạt scope basic local tại CP189](PLAN_ARCHIVE.md#k6a-acceptance)
- <a id="k6b-acceptance"></a>[K6b LAN giả lập — đạt tại CP191 theo điều kiện môi trường mới](PLAN_ARCHIVE.md#k6b-acceptance)
- <a id="k6c-acceptance"></a>[K6c WAN giả lập — đạt tại CP212; Internet thật chưa kiểm](PLAN_ARCHIVE.md#k6c-acceptance)
