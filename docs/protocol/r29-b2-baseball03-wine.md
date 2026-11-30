# F2/B2: Wine `r29` — Nghiệm thu sống họ thứ 15 `Baseball` (`Baseball03`) & xác nhận `PopcadeA01` 1-spawn (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine qua `PR #1003` (`p429`) và `PR #1004` (`p430`), đưa họ **`Baseball`** (`Baseball03`, `map_code = 21`, `8` spawn, `scripted = true`) vào chạy sống 2 client 25 giây thao tác đặt bom không ngắt kết nối — nâng tổng số họ F2 đã nghiệm thu sống trong Wine lên **15 họ**, chỉ còn 2 họ chặn cấu trúc riêng (`Kart`, `Bula`).
Record JSON ở [r29-b2-baseball03-wine.json](../evidence/content/r29-b2-baseball03-wine.json).

---

## 1. Mở khóa xuất & allowlist `Baseball03` (`p429`–`p430`)

* **`p429` (`#1003` `19bfe265`):** Trong census KR `00967`, ba map `Baseball03`, `Baseball07`, `Baseball10` vốn đã có `decode = exact`, `unmapped_tiles = {}`, `terrain_constraints = []`. Bổ sung `'Baseball': frozenset(('Baseball03', 'Baseball07', 'Baseball10'))` vào `_F2_FAMILIES` (`tools/kr_pack_export.py`), giữ nguyên byte-identical `214` map `F1-a`, `96` map `F1-e` và `45` map `F2` nền.
* **`p430` (`#1004` `d11fb59d`):** Bổ sung `(21, "Baseball03")` (`scripted = true`, `8` spawn) vào `supported_f2f3_probe` trong `rust/crates/kr-service/src/map_profile.rs`.

---

## 2. Kết quả Wine live `r29` (`f2f3-f4-probe-r29`)

* **Bundle:** `f2f3-f4-probe-r29`, `git_head` `d11fb59d9588022b61400411460bd47591902e4d`, SHA-256 `kr-service`: `afe5b6344770e9829b263872ba3580efcb5446fff73f6ecc9e507fa1169033fa`.
* **`r29-f2-baseball03-2` (`Baseball03`, `25s`, `--active-keys`, `--enable-f2-special-mode-authority`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,357,010` byte), **`0` ngắt kết nối**.
  * **Lưu lượng wire:** **`187` frame TCP**, **`213` sự kiện chuẩn hóa**, ghi nhận **`14× C→S 148`** (`18` byte, từ `t153 = 20,005.9 ms`, script wave/bóng của map) cùng keepalive `C→S 15` (`6×` mỗi client).
  * **Ảnh chụp thật (`r1-mid-A`):** Đấu trường sân bóng chày hiển thị sạch các tượng mũ đỏ/xanh, khối găng bóng chày, viền gạch vàng/trắng, hiệu ứng nổ bom, bẫy bóng nước (`HELP!`) và đồng hồ đếm ngược (`01:37`).
* **Đối chứng `r29-f2-popcadea01-g107` (`PopcadeA01`):**
  * `PopcadeA01` chỉ có **`1` điểm spawn** (`spawn_range = [1, 1]`, chế độ solo 1 người) nên `kr-service` fail-closed từ chối phòng 2 người (`inconsistent or unsupported pack map profile`, `scratch_removed = true`).

---

## 3. Bước kế tiếp (`r30`)

* Chuyển sang **B3 (F3 PvE `C→S 180` sát thương/tương tác quái, boss và kết thúc màn)** và **B4 (F5 CHOCO `730`/`763` + CustomMap vào phòng + F6 event sống)**, đồng thời giữ `Kart`/`Bula` cho đợt giải mã động riêng.
