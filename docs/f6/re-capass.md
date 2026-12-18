# F6-09 Reverse Engineering: Battle Pass (`CAPass` / `CCAPassMgr` / `CCAPassMain`)

> **Binary:** `kr-full.exe` (`CA.exe` KR `00967`), IDA DB `/home/admin/boom/repos/boomkr-re/out/kr-full.exe.i64`
> **Trạng thái `.exe` patch:** **KHÔNG CẦN VÁ `.exe` (0 byte)** — `0x00496150` trả `sub_456AD0() == 0` (`true`), mở nút `GlobalUI/CAPass_GlobalBar_Bt` (`BOOM PASS`) hoàn toàn nguyên bản qua `S→C 17 ch[35] = 1` + `S→C 719 (1, 9, true)`.

---

## 1. Cổng mở UI & Tài nguyên

- **Toolbar:** `S→C 17` (`channel.rs` byte `35` -> `CGameApp + 0xbb0`) + `S→C 719 (1, 9, true)` hiển thị nút `GlobalUI/CAPass_GlobalBar_Bt` (`BOOM PASS`) trên thanh công cụ Sảnh, **không** bật popup tự động khi vào Sảnh (chỉ gửi `S→C 661` khi người chơi bấm mở `C→S 668 tag 0`).
- **Assets có sẵn trong client L10n v14:**
  - `FxDesktop.idx`: `GlobalUI/CAPass_GlobalBar_Bt` (`BOOM PASS`)
  - `FxContents.idx` (9 mục): `CAPass/CAPassHome_Back`, `CAPass/CAPassPointShop_back` (JPG đã Việt hóa `PHẦN THƯỞNG DUO PASS`), `CAPass/CAPassShop_Back` (JPG 8 ô cửa hàng xu), `CAPass/CAPassQuest_Back`, `CAPass/CAPassQuestBtn`, ...
  - `fx.idx` (27 mục): `CAMission/BT_Close`, `BT_GetItem`, `BT_Tap`, `CAPass`, `CAPassPlus`, `Img_Gauge`, `Stamp_Completion`, `Item/CAPassFree`, `Item/CAPassPlus`, `Item/CAPassPoint`, `Item/CApassCoin`.
- **WDA UI script:** `CAPassUIData.pak` (`Quest/cCAPassUIData.luc`) và `CAPassGameStart.pak` đã được cấp qua WDA bootstrap.

## 2. Giao thức Wire (`C→S 668` & `S→C 661`)

Cả 2 chiều đều đóng gói `u32 tag + blob32(CISmartStream 0x18)`.

### `C→S 668` (`CCAPassMgr::SendPacket` @ `0x00959850`)

| `tag` | Caller | Nội dung `CISmartStream` | Phản hồi kỳ vọng (`S→C 661`) |
|---:|---|---|---|
| `0` | `0x00958770` | `u8 player_idx` | Mở `CCAPassMain`: gửi `tag 1 → 2 → 3 → 4 → 5 → 6 → 7 → 0` |
| `1` | `0x00958900` | `u8 player_idx` | Đóng `CCAPassMain` (no-op) |
| `2` | `0x0094F280` (`sub_500CB0`) | `u8 player_idx, u32 shop_uid` | Mua món trong **Cửa Hàng Xu** → `tag 8` (`pending_req_tag == 2`) |
| `3` | `0x00941350` / `0x00941480` (`sub_500D10`) | `u8 player_idx, u32 point_item_sn` | Nhận thưởng **Mốc điểm Battle Pass** (`Basic`/`Plus`) → `tag 9` (`pending_req_tag == 3`) |

> **4 lỗi lớn ở stub cũ trên `main` đã phát hiện qua RE:**
> 1. Stub cũ gửi bảng mốc điểm (PointStore) bằng `tag 3` (thực tế `tag 3` là `Store` 108B!) thay vì `tag 4` (`__OnUpdateCAPassPointStore`, 68B) và truyền chuỗi mô tả thay vì khóa nhánh `"Basic"`/`"Plus"`.
> 2. Stub cũ thiếu hoàn toàn `tag 6` (`__OnUpdateCAPassPointShopHistory`) nên không bao giờ đồng bộ mốc đã nhận khi đăng nhập lại.
> 3. Stub cũ đảo ngược `C→S 668 tag 2` (Mua cửa hàng xu) và `tag 3` (Nhận mốc điểm).
> 4. Stub cũ gửi `S→C 661 tag 9` sai bố cục (không truyền `reward_sys_id, qty, period, point_item_sn, desc` cho `sub_95ADD0`).

### `S→C 661` (`CCAPassMgr::OnPacket` @ `0x009599C0`)

| `tag` | Handler | Deserializer | Bố cục `CISmartStream` |
|---:|---|---|---|
| `0` | `0x0095A050` | `0x00502A90` | `u8 player_idx, u8 err_code` (`0` = mở `CCAPassMain` tại `0x00959B30`) |
| `1` | `0x0095A1F0` | `0x00502220` | `u8 count`, mỗi dòng: `u32 season_id, u32 max_tier, CTimestamp16 start, CTimestamp16 end` |
| `2` | `0x0095A340` | `0x005027F0` | `u8 count`, mỗi dòng: `u32 menu_id, str32 menu_name, u32 order, CTimestamp16 start, CTimestamp16 end` |
| `3` | `0x0095A430` | `0x005025C0` | `u32 count`, mỗi dòng (108B): `u32 shop_uid, str32 menu_name, u32 reward_sys_id, u32 qty, u32 period_days, u32 limit_type, u32 limit_count, u32 coin_sys_id, u32 coin_price, u32 req_points, str32 desc1, str32 desc2` |
| `4` | `0x0095A5C0` | `0x00502430` | `u8 count`, mỗi dòng (68B): `u32 point_item_sn, u32 req_points, str32 track("basic"\|"plus"), u32 reward_sys_id, u32 qty, u32 period_days, str32 desc` |
| `5` | `0x0095A770` | `0x00502940` | `u8 player_idx, u32 count`, mỗi dòng: `u32 shop_uid, u32 bought_count, CTimestamp16 last_bought` |
| `6` | `0x0095A8A0` | `0x00502310` | `u8 player_idx, u32 count`, mỗi dòng: `str32 key, u32 point_item_sn, CTimestamp16 claimed_at` |
| `7` | `0x0095AA10` | `0x00502A20` | `u32 pass_points, u8 has_plus` |
| `8` | `0x0095AAC0` | `0x00502B90` | `u8 player_idx, u8 err_code, u32 reward_sys_id, u32 qty, u32 period, str32 desc, u32 coin_sys_id, u32 coin_spent, u32 shop_uid, CTimestamp16 bought_at` |
| `9` | `0x0095ADD0` | `0x00502AF0` | `u8 player_idx, u8 err_code, u32 reward_sys_id, u32 qty, u32 period, u32 point_item_sn, str32 desc` |

- `sub_94A820`: nếu `coin_sys_id` có `item_type == 100` (`700_200` `Vàng (Lucci)`), client tự đọc số dư Lucci của người chơi; ngược lại (`700_201` `Xu Boom Pass`), client đọc số lượng trong túi đồ (`sub_11CFF80`).

## 3. Chính sách F2P & Lưu trữ SQLite (`0016_f6_capass.sql`)

- **Cộng điểm tự động:** `+100 điểm Pass` mỗi trận hoàn thành (`accounts/matches.rs` `finish_tx`) và `+50 điểm Pass` mỗi lần nhận thưởng Nhiệm vụ ngày (`f6_daily_claim_mission`), bền vững qua `f6_capass_state`.
- **10 mốc Basic (`1..=10`) + 10 mốc Plus (`101..=110`):** kiểm tra nguyên tử `pass_points >= req_points`, `has_plus` (với nhánh Plus), và khóa chống nhận trùng qua bảng `f6_capass_claims`.
- **Cửa Hàng Xu Boom Pass:** trao đổi `Xu Boom Pass (700_201)` (và mở khóa Pass Plus miễn phí bằng Vàng `700_200` / `3_000 Lucci`) có kiểm tra giới hạn mua (`f6_capass_shop_purchases`) nguyên tử trong SQLite, kèm đồng bộ túi sống `S→C 224` và `S→C 135`.
