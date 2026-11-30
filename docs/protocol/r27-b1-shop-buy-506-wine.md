# F4/B1: Wine `r27c`–`r27h` — Mua vật phẩm Lucci thật trong `CShopBuyDlg` (`S→C 51` + `S→C 23` + `C→S 506 → S→C 229 + 135`, `KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine qua chuỗi `PR #991`–`#996` (`p417`, `p419`, `p420`, `p421`, `p422`, `p423`), khép kín trọn vòng mua vật phẩm Lucci trong cửa hàng `CShopStageNew` từ lúc mở hộp thoại `구매하기` (`CShopBuyDlg`), vượt hai cửa chặn client (level `>= 1` và sức chứa túi đồ `bag_pages = 5`), gửi gói **`C→S 506`**, trừ Lucci nguyên tử trên SQLite (`ledger_entries` + `player_inventory`), nhận **`S→C 135` + `S→C 229`**, hiện thông báo chính thức **`"기본 낚싯대를(을) 구매하였습니다."`** và cập nhật thanh Lucci HUD từ `00,000,100,030` xuống `00,000,100,029`.
Record JSON ở [r27-b1-shop-buy-wine.json](../evidence/content/r27-b1-shop-buy-wine.json).

---

## 1. Chuỗi mở khóa các cửa chặn mua hàng (`p417`–`p423`)

1. **`p417` (`#991` `2cb6dc6f`) & `p419` (`#992` `503f4ba7`):**
   * Bổ sung giao dịch SQLite nguyên tử `Store::purchase_native_lucci_item` (trừ `player_profiles.lucci`, ghi `ledger_entries` loại `shop_purchase`, cộng `player_inventory`), codec `ShopBuySingle506`, đọc giá từ `fxstock` (`parse_fxstock_prices`) và luồng trả lời `C→S 506 → S→C 135 + S→C 229` trong `ingame_tls.rs`.
2. **`p420` (`#993` `2c000af3`) — Giao danh mục `CSysItem` qua `S→C 51`:**
   * Kiểm chứng tĩnh IDA xác định bản `KR 00967` không kèm file `CSysItem.ssd` cục bộ; client nạp `CUserItemMan` (`0x19D88C8`) qua **`S→C 51`** (`0xD6D7E0 → 0x11E1470 → 0x11E51A0 → 0x11DFAF0`).
   * Bổ sung `parse_fxstock_sysitems` (`4,121` item KR hợp lệ) và `encode_sys_item_catalog_51_packets` (`4` gói = `1` gói đếm `u16` + `3` chunk `CMemoryStream` nén zlib, tổng `47,182` byte), phát một lần trước khi vào Shop/MyPage.
   * **`f4-b1-shop-buy-r27c`:** Client nạp sạch `S→C 51`, bấm `기본 낚싯대` (`item_key = 1600377`, giá `1 Lucci`) mở trọn vẹn hộp thoại `구매하기` (`CShopBuyDlg`, nút `[구매]` tại `(388, 556)`), hiển thị `루찌 1` và `구매후 잔액: 루찌 100029`.
3. **Cửa chặn Level (`r27d` → `r27e`):**
   * **`f4-b1-shop-buy-r27d`:** Bấm `[구매]` bật thông báo `"레벨 1 이상만 살 수 있습니다."` do `F4A_PROJECT_OWN291_LEVEL` chưa bật.
   * **`f4-b1-shop-buy-r27e` (`F4A_PROJECT_OWN291_LEVEL=1`):** Vượt kiểm tra level và chạm cửa chặn cuối `"아이템 가방이 가득 차서 아이템을 구입 할 수 없습니다."` vì `sub_1184490(0) = 8 * bag_pages` (`sub_13E4FB0`) đang bằng `0`.
4. **`p421` (`#994` `a3bdd410`), `p422` (`#995` `07d939de`) & `p423` (`#996` `20fa0efb`):**
   * Bổ sung `encode_profile_23_single_player(level, lucci, bag_pages = 5)` khớp chính xác parser `S→C 23` (`0x13E4100`: `sub_13E4790`, `sub_13E5070`, `sub_13E4950`, `sub_13E4FD0`, `sub_5DD500`, `sub_13E5690`, `sub_13E58C0`), phát ngay trước `S→C 20` (Shop) và `S→C 70` (MyPage) để không ảnh hưởng `C→S 82` ở sảnh, đồng thời mở `C→S 92` trong `ShopProbeCounts` cho bước xem trước nhân vật sau `S→C 23`.

---

## 2. Nghiệm thu toàn phần `f4-b1-shop-buy-r27h`

* **Bundle:** `f2f3-f4-probe-r27h`, `git_head` `20fa0efb8cb1669e142c806c60ae7ffd099dc408`, SHA-256 `kr-service`: `6e08a296d40ae526f44d337b204058e089b99bdf58382968512e2b6336be91e0`.
* **Cờ:** `F4A_ENABLE_ECONOMY=1`, `F4A_PROJECT_OWN291_LEVEL=1`, `F4_ENABLE_SHOP_20_REPLY=1`, `F4_ALLOW_SHOP_521_746=1`, `F4_ENABLE_B4_LIVE_PROBE=1`, `F4_SHOP_BROWSE_PROBE=1`, `F4_SHOP_BUY_PROBE=1`, `F4_SHOP_BUY_CONFIRM_XY=388,556`, `F4_SEED_LUCCI=B:100000`, `P113_DEFAULT_MAP=Tomb12`, `catalog-f1c`, `phase_f4_ui.py`.
* **Kết thúc sạch:** `F4_UI_PROBE_COMPLETED`, `namespace_exit: 0`, `scratch_removed: true` (`4,632,985,805` byte), **`0` lỗi `native_stage_guard`**, **`0` ngắt kết nối bất thường**.
* **Chuỗi wire live trên Client B (`CookieB`, `player_id = 2`):**
  * Vào sảnh: `S→C 135 (lucci = 100000)` → đấu `Tomb12` xong nhận thưởng trận `+30 Lucci` (`S→C 135 lucci = 100030`).
  * Vào Shop (`C→S 573 → 38 → 109`): nhận **`S→C 51` (`4` gói, `47,182B`)**, **`S→C 23` single-player (`level = 1, lucci = 100030, bag_pages = 5`)**, `S→C 564 (29B)`, `S→C 20 (95B)`.
  * Xác nhận mua `기본 낚싯대`: client gửi **`C→S 506` (`item_key = 1600377`, `currency = 1`)** → server trả **`S→C 135` (`lucci = 100029`, `stage = shop_buy_506`)** và **`S→C 229` (`22B`, `ledger_id = 4`, `lucci_spent = 1`, `remain_lucci = 100029`)**.
* **Đối chiếu SQLite & giao diện thật (`s2-shop-buy-confirm-B`):**
  * `player_profiles`: `(player_id = 2, exp = 30, level = 1, lucci = 100029, version = 4)`.
  * `ledger_entries`: dòng `#4` (`kind = shop_purchase`, `lucci_delta = -1`, `sku_id = kr-item-1600377`).
  * `player_inventory`: `(player_id = 2, sku_id = kr-item-1600377, grant_kind = stackable, quantity = 1)`.
  * Ảnh chụp thật: thanh trên cùng hiển thị **`루찌 00,000,100,029`** và hộp thoại xác nhận **`"기본 낚싯대를(을) 구매하였습니다."`**.

---

## 3. Bước kế tiếp (`r28`)

* Nối hiển thị kho đồ đã mua trong `내아이템` và trang bị/tháo (`S→C 219`/`224` + `C→S 519 → S→C 235`), nối tiếp sang B4 (F5 CHOCO `730`/`763` + F6 event sống), B3 (`C→S 180` / kết thúc màn PvE) và B2 (`Baseball01`/`Kart02`/`Bula00`).
