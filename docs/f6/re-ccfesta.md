# Hồ sơ RE F6-12: `CCFesta` — Lễ Hội Sáng Tạo (`크크 페스타` / Creator Festa)

> Dịch ngược trực tiếp từ `kr-full.exe` (`KR 00967`) qua IDA Pro MCP (`121` symbol Festa) · Nhánh: `feat/f6-full`.

**Mốc lên hạng (20/12/2026, KR static):** SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`.
`0x40BFC7..0x40C230` tạo 19 cặp mã hạng và trần điểm (tính cả trần) ở
`0x19D8884`. Phòng `0xDE48F0` chọn trần đầu tiên ≥ điểm và hiện trần + 1,
trừ mã 110 là hạng cuối. Điểm **bắt đầu** của các mã 1–10 lần lượt là
0, 2, 10, 100, 250, 450, 720, 1.050, 1.500, 2.250; các mã 101–110 là
3.500, 5.000, 7.000, 9.500, 12.500, 16.000, 20.000, 25.000, 30.000, 40.000.
`0x5DD1C0` đổi mã 3→4 thành cấp 8→7. Wine VI `qa1220-festa-promotion-r4`
xác nhận mẫu số 100→250, đồng thời bắt lỗi server cũ gửi mã 1→2 khi điểm 85→100.
Thưởng +15/+30 là chính sách LANBoom, không suy luật thưởng KR từ bảng hiển thị.

## 1. Tổng quan & Cơ chế hoạt động trong Client gốc (`KR 00967`)

`CCFesta` (`크크 페스타` — **Lễ Hội Sáng Tạo**) là chế độ sự kiện định kỳ gắn với hệ thống **Map Sáng Tạo** (`CustomMap`). Trong `KR 00967`, Nexon giữ nguyên toàn bộ 100% logic UI, âm thanh, màn hình chờ `Prepare/CAStage_CCFesta` và bộ khung gói tin trong `CCustomMapMgr` + `CCustomMapFestaMgr` + `CFestaGradeMgr` — **mở cổng nguyên bản 0 byte vá `.exe`** chỉ bằng cách gửi đủ gói lịch trình & danh sách map từ server.

- **Nút vào ở Sảnh (`CLobbySquareLeftSideUI::UpdateBtnFesta` @ `0x00823480`):**
  - Hiển thị `fx:CustomMap/Btn_Festa` (`161×190`, 5 trạng thái `38px`) và phủ hoạt ảnh lướt sáng `fx:CustomMap/Btn_Festa_anim` (`161×304`, 8 khung `38px`) ngay khi thời gian hiện tại nằm trong một khung giờ của `P_RES_FESTA_SCHEDULE` (`S→C 666 sub 36`).
  - Khi ngoài giờ mở, nút chuyển sang trạng thái khóa (hàng 2 có khung đếm ngược).
- **Luồng bấm nút `LỄ HỘI SÁNG TẠO / VÀO NGAY` (`BtnCCFestaOpen`, cmd `2211` @ `0x00823140 -> 0x008245F0`):**
  1. Client đặt cờ nội bộ `IsEnteringFesta` (`*(this + 750) = 1`) và gửi **`C→S 84` (`QuickJoin84`)** với đúng `words == [49, 178, 1]`.
  2. Nếu chưa có phòng Lễ Hội đang mở, server trả **`S→C 87` mã `15`** (`FESTA_NO_ROOM_CREATE_CODE` @ `0x00818575 -> sub_1248870`).
  3. `sub_1248870` gọi `sub_5A4720` để bốc ngẫu nhiên 1 `map_id` từ danh sách `P_RES_FESTA_MAP_IDX_LIST` (`S→C 666 sub 34`), sau đó gọi `sub_D7FD30(map_id, 1, 1)` để tải map (`C→S 268 Load`) và tạo phòng Lễ Hội (`C→S 81`, theme `178`).
  4. Khi `S→C 666 sub 24` (`CustomMapLoad`) trả về `is_kind_1 = true` (`0x005A596A` gán `[CCustomMapMgr + 0x588] = 1`), `CRoomStage` tự chuyển nền sang **`FxMap:Prepare/CAStage_CCFesta`** (`0x00DD660D`) và hiển thị bảng **Hạng Lễ Hội / Điểm / Số trận / Thời gian** trực tiếp từ `CFestaGradeMgr` (`0x00DE48F0`).

## 2. Giao thức nhị phân (`mode = 200`, `C→S 268` / `S→C 666`)

Mọi gói tin CCFesta đi qua `CCustomMapMgr::OnPacket` (`0x005A3BF0`):

| Hướng | Opcode / Subtype | Hàm IDA (`kr-full.exe`) | Cấu trúc payload |
|---|---|---|---|
| `S→C` | `666` / `sub 36` | `0x005A7130` (`P_RES_FESTA_SCHEDULE::Read` `0x005A1A40`) | `masked u8 count` + `count × (start: 8×masked u16 SYSTEMTIME, end: 8×masked u16 SYSTEMTIME)`. Gọi `CCustomMapFestaMgr::UpdateSchedule` (`0x0059FA40`). |
| `S→C` | `666` / `sub 34` | `0x005A7090` (`P_RES_FESTA_MAP_IDX_LIST::Read` `0x004D89F0`) | `masked u16 count` + `count × masked u32 map_id`. Danh sách ID bản đồ Lễ Hội dùng cho auto-create (`sub_5A4720`). |
| `S→C` | `666` / `sub 35` | `0x005A6F30 -> 0x005DD200 -> 0x005DD500` (`CFestaGradeMgr`) | `masked u8 slot (0=1P, 1=2P)` + `masked u32 stream_len` + `masked_bytes(CISmartStream 0x18([grade: u8, points: u32_le, wins: u32_le, plays: u32_le, play_time_sec: u32_le]))`. Thang hạng (`sub_5DD190`/`sub_5DD1C0`): `1..=10` = Hạng sơ cấp `10..1`, `101..=110` = Đẳng `1..10`. |
| `C→S` | `268` / `sub 14` | `P_REQ_LOAD_FESTA` (0B) | Yêu cầu tải danh sách map Lễ Hội & trạng thái bình chọn (`Tab_Festa`). |
| `S→C` | `666` / `sub 33` | `P_RES_LOAD_FESTA::Read` (`0x004D8830`) | `masked u16 map_count` + `map_count × CustomMapListEntry` (`0x004E4290`) + `masked u16 vote_count` + `vote_count × (masked u32 map_id, masked u8 vote_type)`. |
| `C→S` / `S→C` | `268 sub 16` / `666 sub 37` | `0x005A6970 -> sub_5A6C30 / sub_5A6780` (`P_FESTA_VOTE`) | Luồng 2 bước: `step=1` kiểm tra (`can_vote=1, prev_account_sn=0` cho phiếu mới hoặc `prev_account_sn=1, prev_map_id=old` để hỏi đổi phiếu); `step=2` ghi phiếu & gọi `sub_11D1070(0, 87)` tiêu 1 vật phẩm `item_type = 87` (`sub_11CFEC0(0)` kiểm tra `item_type = 87` trong `CInvenMgr` trước khi gửi `step=2`). |
| `C→S` / `S→C` | `268 sub 15` / `666 sub 38` | `0x005A6E30` (`P_REQ_FESTA_CHANGE_VOTE`) | Đổi bình chọn sang `map_id` mới và hiện `CCFesta_VoteChangeSuccess`. |

## 3. Kiến trúc triển khai LANBoom (`feat/f6-full`)

- **Wire codecs (`rust/crates/kr-wire/src/kr00967/custom_map.rs`):** `FestaScheduleWindow`, `encode_festa_schedule_res`, `encode_festa_map_idx_list_res`, `encode_festa_grade_res`, `encode_load_festa_res`, `FestaVotePacket`, `FestaChangeVotePacket`.
- **SQLite migration (`0019_f6_ccfesta.sql`, `SCHEMA_VERSION = 19`):**
  - `f6_ccfesta_profiles(player_id, grade, points, wins, play_count, play_time_sec, vote_tickets, updated_at_utc)`
  - `f6_ccfesta_votes(player_id, map_id, vote_type, voted_at_utc)`
- **Vật phẩm Phiếu bình chọn (`item_type = 87`):** Đăng ký `FESTA_VOTE_TICKET_SYS_ID = 991_020` (`Phiếu bình chọn Lễ hội`) vào `S→C 51` (`account_serving.rs`), tự tặng 1 phiếu khởi đầu (idempotent) khi vào Sảnh + 1 phiếu sau mỗi trận Lễ Hội hoàn thành và trừ nguyên tử trong `player_inventory` khi bình chọn `step = 2`.
- **3 Bản đồ Lễ Hội chính thức (`900_001..=900_003`):** Tự động nạp sẵn 3 đấu trường 15×13 đối xứng (`Le Hoi Bong Nuoc`, `Dau Truong Sang Tao`, `Me Cung Le Hoi`) vào `CustomMapStore` khi khởi động server để bấm `LỄ HỘI SÁNG TẠO / VÀO NGAY` vào chơi ngay không cần tạo map trước.
- **Công tắc bật/tắt từ Server:** Tích hợp cờ `F6FeatureFlags::ccfesta` (`BOOM_F6_DISABLED=ccfesta` hoặc `f6-12` tắt sạch lịch trình & chặn gói `268 sub 14/15/16`).
- **Tài nguyên đồ họa & L10n (`tools/f6_l10n_polish.py`):**
  - `fx:CustomMap/Btn_Festa` (`161×190`, 5 trạng thái) & `fx:CustomMap/Btn_Festa_anim` (`161×304`, 8 khung lướt sáng): Dựng từ artwork **Nano Banana** độ phân giải cao (`tools/assets/f6_cleanplates/btn_festa_{vi,en}.png` — `LỄ HỘI SÁNG TẠO / VÀO NGAY` & `CREATOR FESTA / ENTER`).
  - `fx:CustomMap/Btn_FestaMap` (`MAP LỄ HỘI` / `FESTA MAPS`), `fx:CustomMap/Tab_Festa` (`LỄ HỘI` / `FESTA`), và `FxMap:Prepare/CAStage_CCFesta` (`CHỌN ĐỘI`, `BẢN ĐỒ`, `TỰ / SẴN`).

## 4. Đối chứng Wine 10.20 ngày 20/12/2026 · các run local r15/cards5

- Bản VI offline cũ, `cards1` và `cards3`: sau 268/14 → 666/33 (3 thẻ), màn
  chờ không đóng. Wine báo lỗi lệnh tại `0x022638C4`, thuộc CA.exe. Hàm vẽ ảnh
  `0x005B7210` gọi trình xem tại `0x00806B50`; lời gọi ở `0x00806C29` qua ô
  `0x016EA4E4` trỏ tới đúng vị trí dừng. Chưa có bằng chứng lỗi do mạng.
- `emu_choice`: chỉ với bản sao offline có đúng hàm đã đối chiếu, đi nhánh không
  vẽ ảnh thu nhỏ. `cards4/5` mở được 3 thẻ, rê chuột và bấm CHƠI gửi 268/6.
  Đây là hàm dùng chung cho thẻ CustomMap; các thẻ khác cũng không tải ảnh ngoài.
  Khôi phục bằng cách dựng lại từ bản sao đầu vào. Không sửa client nguồn.
- Nền và vật cản lấy từ [CustomTileIndexList](../content/client-tables/custom-tile-index-list.json)
  KR 00967: Grass01/Grass00 (8/7), BoxOrange (1). Giữ layer 0; server dùng layer 1
  để dựng vật cản. Ba bản đồ chính thức được cập nhật khi khác nội dung lúc khởi động.
- Server lấy bản đồ phòng và thời gian từ lúc vào chơi. Kho là nguồn số vé, trừ vé
  cùng giao dịch ghi phiếu; thưởng trận cùng giao dịch ghi điểm. Quy tắc +15/+30
  là chính sách LANBoom. Chưa suy ra luật máy chủ gốc hoặc xác nhận Windows.

## 5. Runtime vote bằng adapter offline có kiểm soát (20/12/2026)

Block Wine của F6-12 đã được gỡ trong phạm vi offline. Bản sao `CA.exe` dùng cho
kiểm định được điều khiển qua một adapter binary tối thiểu để đi qua gate native
NexonSN/ticket và gọi serializer step 2 đã có sẵn; source client gốc và server
production không bị sửa. Adapter chỉ chạy trong thư mục tạm của run, có hash trong `local/f6-festa-vote-step2f/pins.json`, byte trước/sau và rollback
metadata trong `local/f6-festa-vote-step2f/patch-metadata.json`. Runner được lưu cùng
run tại `local/f6-festa-vote-step2f/adapter-run.py`.

Run `local/f6-festa-vote-step2f` (Wine cô lập, 1P, cùng SQLite cho hai phiên) có
đủ bằng chứng liên kết:

- phiên 1 phát `C→S 268 sub 16` và nhận `S→C 666 sub 37`;
- SQLite ghi `f6_ccfesta_votes(player_id=2, map_id=900001, vote_type=1)`;
- kho `kr-item-991020` giảm từ 2 xuống 1 trong cùng transaction;
- phiên 2 đăng nhập lại cùng DB và vẫn đọc `vote=(900001, 1)` cùng `ticket_qty=1`.

Bản tóm tắt máy đọc được nằm ở
[local/f6-festa-vote-step2f/vote-evidence.json](/mnt/m2sata/lanboom-f6/local/f6-festa-vote-step2f/vote-evidence.json).
Đây là PASS runtime offline có kiểm soát; việc xác nhận client Windows không
patch vẫn là một phạm vi riêng.


## 6. Quyết định phạm vi sản phẩm sau CP484

F6-12 dừng nghiệm thu ở runtime offline bằng adapter có kiểm soát trong commit
`a5719b2c`. Không mở thêm launcher/web vote trong nhánh này và không coi đó là
blocker của main QA.

Launcher vote cộng đồng được ghi vào backlog **sau Open Beta**, chỉ kích hoạt khi
lượng người chơi đủ lớn để cần catalog map cộng đồng và hệ thống moderation riêng.
Khi mở lại scope, launcher sẽ dùng API LANBoom và cùng transaction vote hiện có;
nó không mô phỏng Nexon và không thay đổi client KR nguyên bản. Các hạng mục khi
đó gồm catalog động, publish/review map, vote/đổi vote, chống abuse và đồng bộ
trạng thái với `666/33`.
