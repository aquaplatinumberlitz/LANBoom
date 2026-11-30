# F4/B1: Wine `r26`–`r26d` — Mở `CMyPageDialog` qua `S→C 70`, khép chuỗi follow-up (`611`/`624`/`613`/`80`) & duyệt đủ 5 tab Shop (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine qua chuỗi `PR #986`–`#989` (`p412`, `p414`, `p415`, `p416`), mở hoàn chỉnh `마이페이지` (`CMyPageDialog`, gồm cả chuyển tab `내정보` → `내아이템`) không còn ngắt kết nối `errorcode=10`, đồng thời duyệt sạch toàn bộ 5 tab Shop và sub-tab `루찌` không bị modal che.
Record JSON ở [r26-b1-mypage-shop-wine.json](../evidence/content/r26-b1-mypage-shop-wine.json).

---

## 1. Đóng nút mở MyPage (`S→C 70` `PUserInfoResult`) và chuỗi follow-up

* **Nguyên nhân `S→C 69` tự nó không mở MyPage (`p412` / `#986` `3e342128`):**
  * Kiểm chứng tĩnh trên `CA.exe` xác định observer mở `CMyPageDialog` là `0x00D6BFF0` (trên `CLobbyStageWithSquareUI`), chỉ mở dialog khi nhận gói **`S→C 70` (`PUserInfoResult`, `0x00ADF740`, đăng ký factory tại `0x19ED0C8 + 0x46*4`)** với `+0x24 = 0`, `+0x1C = 1`, `+0x20 = local_index`.
  * Bổ sung `MYPAGE_USER_INFO_S2C_OPCODE = 70` và `encode_mypage_user_info_70(local_index, name)` (`299 + 2 * name.len()` byte, e.g. `313B` cho `CookieA`), nối phát `S→C 70` ngay sau `S→C 69` trong `ingame_tls.rs` (cùng handler probe `C→S 535 → S→C 229` result `0`).
* **Các lượt thu hẹp follow-up `CMyPageDialog` trong Wine:**
  1. **`f4-b1-mypage-shop-r26` (`f2f3-f4-probe-r26` @ `3e342128`):** `S→C 70 (313B)` **mở trực tiếp `CMyPageDialog` (`마이페이지`)** ngay lần đầu; dialog tự phát `C→S 611` (`0x263`), bị `native_stage_guard` chặn (`errorcode=10`). Trên client B, xóa click nhầm `(556, 608)` giúp 5 tab Shop (`추천`/`루찌`, `게임`, `캐릭터`, `치장`, `세트`) hiển thị sạch toàn bộ thẻ sản phẩm thật (`달빛냥이`, `루찌금고X50`, `무료바늘`, `레이 캐릭터`, `계급장효과1..5` giá `루찌 40000..72000`, `초보자 패키지`) không có modal che.
  2. **`p414` (`#987` `bb000f4a`) → `f4-b1-mypage-shop-r26b`:** Mở `567` (`0B`) và `611` (`5B`) vào `ShopProbeCounts` (kèm retry `Error::Busy` trong `accounts::tests::fresh()`). Client A vượt qua `567` và `611`, sau đó phát `C→S 624`.
  3. **`p415` (`#988` `03bb833a`) → `f4-b1-mypage-shop-r26c-2`:** Mở cụm sub-tab `CMyPageDialog`/`CMyPageWnd` (`535..=537`, `580`, `611..=632`, `640`, `686..=688`). Client A vượt qua `611 (5B)` → `624 (13B)` → `613 (6B)`, sau đó phát **`C→S 80`** (`0x13E3960`).
  4. **`p416` (`#989` `54dbfda1`):** Quét BFS đồ thị gọi độ sâu `3` từ `CMyPageDialog`/`CMyPageWnd`/`CShopStageNew`/`0xD6BFF0` và mở trọn bộ opcode không xung đột (`68`, `80`, `265`, `504`, `512..=514`, `522`, `531`, `551..559`, `638`, `644..645`, `681`, `685`, `703..704`, `750..777`).

---

## 2. Nghiệm thu toàn phần `f4-b1-mypage-shop-r26d`

* **Bundle:** `f2f3-f4-probe-r26d`, `git_head` `54dbfda127876e2ca6dd4aba22e64a687ead6805`, SHA-256 `kr-service`: `4bd94074b6c4ecd7d35f8b4e31c73de47e9c503249627a12ab8af9863e99cc7a`.
* **Cờ:** `F4A_ENABLE_ECONOMY=1`, `F4_ENABLE_SHOP_20_REPLY=1`, `F4_ALLOW_SHOP_521_746=1`, `F4_ENABLE_B4_LIVE_PROBE=1`, `F4_SHOP_BROWSE_PROBE=1`, `P113_DEFAULT_MAP=Tomb12`, `catalog-f1c`, `phase_f4_ui.py`.
* **Kết thúc sạch:** `F4_UI_PROBE_COMPLETED`, `namespace_exit: 0`, `scratch_removed: true` (`4,632,985,354` byte), **`0` lỗi `native_stage_guard`**, **`0` ngắt kết nối bất thường** trên cả client A và B.
* **Client A (`MyPage`):**
  * `C→S 548 (0B)` → `C→S 69` → `S→C 69 (5B)` + **`S→C 70 (313B)`** → **`C→S 611 (5B)`** → **`C→S 624 (13B)`** → **`C→S 613 (6B)`** → **`C→S 80 (2B)`**.
  * Ảnh `s2-after-mypage-A`: mở trọn vẹn bảng **`마이페이지` (`내정보`)**, hiện `CookieA`, `루찌 100` (thưởng thắng trận `Tomb12`), bảng chỉ số, `애정도` pet, **không có hộp thoại `errorcode=10`**.
  * Ảnh `s2-mypage-myitem-A`: chuyển sang tab **`내아이템`** sạch sẽ, hiển thị đầy đủ thanh con (`프리미엄 | 아이템 | 캐릭터 | 이모션 | 슬롯 | 임시보관함`), 6 ô trang bị quanh nhân vật và 8 ô kho (`01..05`).
* **Client B (`Shop`):**
  * `573 (1B)` → `38 (16B)` → `564 (29B)` → `20 (95B)` (`501`/`521` skip) → `746→675 (630B)` → `523→231 (12B) + 675 (630B)`.
  * `shop-mem-B.json`: `time_mgr_systime_0x04 = [2026, 11, 1, 30, 7, 25, 20, 0]`, `shop_flags_0x14 = [8165, 1, 1, 1]`, `shop_cat_and_buckets_0xE0[8] = 24`.

---

## 3. Bước kế tiếp (`r27`)

* Thử nghiệm thực tế **mua vật phẩm Lucci thật (`C→S 535 → S→C 229 + 135`)** trên tab `치장` (ví dụ sau khi tích lũy đủ Lucci hoặc mở item Lucci giá `<= 100`) và **trang bị / tháo (`C→S 519 → 235`)** trong `내아이템`, nối tiếp sang B4 (F5 CHOCO `730`/`763` + F6/F7) và B3 (`C→S 180`).
