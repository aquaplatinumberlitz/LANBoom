# F2: Static PE RE — Cổng `0x00E06860` (`game_type ↔ room_mode`), Team97 Đảo Ngược `0x00DD9E48` & Độ Sẵn Sàng 18 Họ (`KR 00967`)

Ghi nhận phân tích tĩnh (`static_re`) trên binary client `KR 00967` đã giải nén
(PE SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x00400000`)
và bảng pack `f2_terrain_rules`. Kết quả giải thích trực tiếp nguyên nhân gốc của
lỗi `TimeoutError: r1-start` trên `SuperFighter16` (`game_type=109`) ở [record Wine r16](r16-b4-lobbychat-clover148-and-f2-rabbit-superfighter-wine.md).
Record JSON tại [f2-checkstart-e06860-superfighter-room-mode-re.json](../evidence/content/f2-checkstart-e06860-superfighter-room-mode-re.json).

---

## 1. Root Cause `SuperFighter16:109`: Bộ Khớp `0x00E06860(map_idx, room_mode)`

Trong `CPrepareStage::CheckStart` (`0x00DCAD80`):
* Ngoài cổng `0x00DCB198 → 0x00E02F60 → 0x013899F0` (ép `room_mode=0` cho 28 `game_type` PvP), client còn đi tới `0x00DCB5E4 → 0x00E00540 → 0x00E06F80 → 0x00E07229 → 0x00E06860(map_idx, room_mode)` và trả mã lỗi `2` tại `0x00DCB5ED` nếu `0x00E06860` trả `0`.
* Các nhánh `game_type ↔ room_mode` cố định trong `0x00E06860`:

| VA kiểm tra | `game_type` | Họ / Mode | Điều kiện feature | `room_mode` hợp lệ | Ghi chú |
| --- | ---: | --- | --- | ---: | --- |
| `0x00E068BB` | `109` (`0x6d`) | `SuperFighter` (`CGOSuperFighterFantastic`) | `0x00703830()` | **`18` (`0x12`)** (hoặc `21`/`25` khi `0x1244AB0 == 1`) | Với `room_mode = 0`, `0x00E06860` trả `0` và client không gửi `C→S 104`. |
| `0x00E06935` | `112` (`0x70`) | `SuperFighter` phụ | `0x00703830()` | **`21` (`0x15`)** (hoặc `18`/`25`) | Nhánh anh em của `109`. |
| `0x00E06A21` | `137` (`0x89`) | `IamBoss` | `0x00703930()` | **`27` (`0x1b`)** | Khớp factory `0x00EEF020` (`27`). |
| `0x00E06A86` | `159` (`0x9f`) | `IamWriggle` | `0x007039C0()` | **`43` (`0x2b`)** | Khớp factory `0x00EEF020` (`43`). |

Vì `COOP_DIAGNOSTIC_ROOM_MODES` hiện chưa có `18, 21, 27, 43`, nên không thể truyền `--room-mode 18` cho `SuperFighter16` ở `r16`.

---

## 2. Ánh Xạ Nút `C→S 97` Đảo Ngược Cho `game_type 109 / 112` (`0x00DD9E48`)

* Tại `0x00DD9E48`, trước khi vào nhánh 2 đội chuẩn (`0 → 0, !=0 → 5`), hàm kiểm tra riêng `game_type == 0x6d (109)` hoặc `0x70 (112)`:
  * `button 0` (`[Xanh dương]` bên trái, `x=635`) → **`team = 5`** (`0x5f` trên wire).
  * `button != 0` (`[Đỏ]` bên phải, `x=705`) → **`team = 0`** (`0x5a` trên wire).
* Điều này giải thích chính xác vì sao trên UI `SuperFighter16`, nút `[Xanh dương]` nằm bên trái nút `[Đỏ]`.

---

## 3. Ngưỡng `CheckStart` Bổ Sung & Kiểm Toán Terrain 18 Họ F2

* **Ngưỡng theo `game_type` trong `CheckStart`:**
  * `0x00DCB2C2` (`game_type = 0x6b` / `107`, `Zzolman01`, `room_mode = 19`): tối đa `4` người/đội (`[ebp - 0x88] = 4`).
  * `0x00DCB437` (`game_type = 0x9c` / `156`, `Fm_RescueET01` / `CatchTail`, `room_mode = 0`): tối đa `2` người/đội và đồng thời kiểm team hợp lệ tại `0x00DCB4EC`.
* **Kiểm toán `f2_terrain_rules` trên 18 họ F2 (`tools/kr_pack_export.py`):**
  * **15/18 họ đạt sẵn terrain export:** `CAPong01` (`192`), `Clover01` (`204`), `Coloring01` (`213`), `Gumiho01` (`344`), `Hamster01` (`355`), `PopcadeA01`/`B01`/`C01` (`905`/`910`/`915`), `Rabbit01` (`920`), `RescueET01`/`Fm_RescueET01` (`926`/`318`), `SnowyFields01` (`1045`), `SuperFighter16` (`1075`), `Wriggle01` (`1115`), `Zombie01` (`1140`), `Zzolman01` (`1146`).
  * **3/18 họ còn blocker tile/parser:** `Baseball01` (`Tile70_Ground/Tile...`), `Kart02` (`Tile12_Ground/Race13`), và `Bula00` (`map parser không đọc hết payload`).
