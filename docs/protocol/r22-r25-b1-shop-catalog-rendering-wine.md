# F4/B1: Wine `r22`–`r25` — Skip `521`, cây danh mục `S→C 675`, đồng bộ thời gian `S→C 564` & hiển thị vật phẩm Shop thật (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine qua chuỗi `PR #980`–`#984` (`p406`–`p410`), khép chuỗi sẵn sàng và hiển thị catalog B1 F4 In-Game Shop trên cả nhánh khớp checksum (`match`) lẫn nhánh stream 4 phần `S→C 64` (`stream`).
Record JSON ở [r22-r25-b1-shop-wine.json](../evidence/content/r22-r25-b1-shop-wine.json).

---

## 1. Tiến trình `r22`–`r24` (`p406`–`p409`)

* **`r22` (`f4-b1-shop-r22-match`, `p406` / `#981` `1c3dc56e`):** Thêm bộ phân tích `ssi1` đọc checksum `fxstock0..3`, `packagemap`, `stringtable` vào `Stage20` (`S→C 20`) và stream `S→C 64` 4 phần có pacing. Khi cấu hình `ssi1` khớp pack cục bộ của client:
  * `C→S 573 (1B)` → `C→S 109` → `S→C 20 (95B)` → **`C→S 501` và `C→S 521` đều được skip hoàn toàn**, client chỉ gửi `746→746 (4B)`, `523→231 (12B)`, `544`, `744`, `745`, `505` (`0` ngắt, `namespace_exit: 0`, `scratch_removed: true`).
* **`r23` (`f4-b1-shop-r23-match-2`, `p408` / `#982` `d9d03f2d`):** Nối cây danh mục Shop **`S→C 675`** (`34` cặp `(cat, sub, CP949)`, `566B`) cho cả `C→S 746` và hậu `C→S 523 → S→C 231` (`namespace_exit: 0`, `scratch_removed: true`).
* **`r24` (`f4-b1-shop-r24-match-2` & `f4-b1-shop-r24-diag`, `p409` / `#983` `448ceabd`):** Mở rộng bảng danh mục mặc định `S→C 675` lên `38` mục (`630B`, bổ sung `(0, 1)` `"추천"` và `(1..3, 1)` `"전체"`). Lượt `r24-match-2` xác nhận UI Shop dựng đúng toàn bộ tab chính (`추천 | 게임 | 캐릭터 | 치장 | 세트`) và sub-tab (`추천 | 신상 | 인기 | 패키지 | 루찌 | 선물 | 뽑기 | 부스터`), nhưng mọi thẻ vật phẩm vẫn trống (`"상품준비중"`).
  * Lượt chẩn đoán bộ nhớ tiến trình **`f4-b1-shop-r24-diag`** chứng minh nguyên nhân gốc: client đã nạp đủ `8.165` mục (`shop_flags_0x14 = [8165, 1, 1, 1]`) và `5` nhóm danh mục (`shop_cat_and_buckets_0xE0[3] = 5`), nhưng **`TimeMgr+0x04` (`time_mgr_systime_0x04`) mang giá trị `[0, 0, 0, 0, 0, 0, 0, 0]`** (năm `0` do bị xóa về `0` khi vào trận trước đó và chưa từng được server đồng bộ lại). Bộ lọc thời gian bán `0x011B2805` loại sạch mọi item có ngày bắt đầu > năm `0`, để `shop_cat_and_buckets_0xE0[8] = 0`.

---

## 2. Sửa gốc bằng `S→C 564` & Nghiệm thu `r25` (`p410` / `#984`)

* **Thay đổi trong `p410` (`#984`, `4fc2b856`):** Bổ sung `SHOP_SERVER_TIME_S2C_OPCODE = 564`, `WireSystemTime::from_unix_secs` và `encode_server_time_564` (`29B`: `8 × u16` chuẩn `Writer::u16` khớp `CRecvPacket::ReadWord` tại `0x014EBBD0` + `local_index = 0xff` + `CMemoryStream` `2B` rỗng để chỉ cập nhật `TimeMgr::SetServerTime` `0x012F9400` mà không ghi hiệu ứng phụ). `ingame_tls.rs` phát `S→C 564` ngay trước `Stage20` (`S→C 20`) khi nhận `C→S 109` lúc bật `allow_f4_shop_521_746`.
* **Bundle kiểm thử `f2f3-f4-probe-r25`:** `git_head` `4fc2b8561d22e496a91d434d483efa77beccff4b`, SHA-256 `kr-service`: `54e7593bfe6b52586c7e94349c02e4e823812f35fb3d1e7f8dcfa502053f02a5`. Cờ: `F4A_ENABLE_ECONOMY=1`, `F4_ENABLE_SHOP_20_REPLY=1`, `F4_ALLOW_SHOP_521_746=1`, `F4_ENABLE_B4_LIVE_PROBE=1`, `F4_SHOP_BROWSE_PROBE=1`, `P113_DEFAULT_MAP=Tomb12`, `catalog-f1c`, `phase_f4_ui.py`.

### Run 1: `f4-b1-shop-r25-match` (nhánh khớp checksum `ssi1`)

* Kết thúc sạch: `F4_UI_PROBE_COMPLETED`, `namespace_exit: 0`, `scratch_removed: true` (`4,632,985,146` byte), `0` ngắt kết nối.
* Chuỗi sự kiện Shop sau `573`: `573 (1B)` → **`564 (29B)`** → **`20 (95B)`** (`501` và `521` đều skip) → `746→675 (630B)` → `523→231 (12B) + 675 (630B)` → `544`/`744`/`745`/`505`.
* Snapshot bộ nhớ tiến trình (`shop-mem-B.json`):
  * `time_mgr_systime_0x04 = [2026, 11, 1, 30, 4, 0, 8, 0]` (`2026-11-30`).
  * `shop_flags_0x14 = [8165, 1, 1, 1]`, **`shop_cat_and_buckets_0xE0[8] = 24`** (tăng từ `0` lên `24` bucket có vật phẩm).
* Kiểm tra ảnh (`s2-shop-dismissed-B`, `s2-shop-tab-game-B`, `s2-shop-tab-char-B`): hiển thị thật các thẻ sản phẩm (`루찌금고X50`, `어린이큰선물...`), icon vật phẩm, nhãn `NEW`/`HOT`, biểu tượng `CP` ★, giá `캐시`, `%` giảm giá, nút `구매`, không còn `"상품준비중"`.

### Run 2: `f4-b1-shop-r25-stream` (nhánh ép stream 4 phần `S→C 64`)

* Kết thúc sạch: `F4_UI_PROBE_COMPLETED`, `namespace_exit: 0`, `scratch_removed: true` (`4,632,985,425` byte), `0` lỗi `byte_bound`, `0` ngắt kết nối.
* Chuỗi sự kiện Shop sau `573`: `573 (1B)` → **`564 (29B)`** → `20 (95B)` → **`521→64` (`167,531` byte, `parts: 4`)** → `746→675 (630B)` → `523→231 (12B) + 675 (630B)` → `544`/`744`/`745`/`505`.
* Snapshot bộ nhớ tiến trình (`shop-mem-B.json`):
  * `time_mgr_systime_0x04 = [2026, 11, 1, 30, 4, 2, 27, 0]`.
  * `shop_flags_0x14 = [8165, 1, 1, 1]`, **`shop_cat_and_buckets_0xE0[8] = 24`**.
* Ảnh `s2-shop-tab-game-B` và `s2-shop-tab-char-B` hiển thị đầy đủ vật phẩm Shop thật đồng nhất với Run 1.

---

## 3. Bước kế tiếp cho `B1` (`r26`)

* Đóng dứt điểm hộp thoại nhắc đăng ký email phụ (click tọa độ nút hủy trên modal thay vì tọa độ cũ) nếu cần duyệt sạch các sub-tab phía sau modal, và chuyển sang **MyPage `69` / trang bị** hoặc **mua vật phẩm (`535→229` / `519`)**.
