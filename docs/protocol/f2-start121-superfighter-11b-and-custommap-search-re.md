# F2/B4: Static PE RE — Cấu Trúc 11-Byte `SuperFighter` trong `Start121` (`0x00DC8852`) & Cổng Kích Hoạt Tìm Kiếm `CustomMap` (`KR 00967`)

Ghi nhận phân tích tĩnh (`static_re`) trên binary client `KR 00967` đã giải nén
(PE SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x00400000`).
Hai kết quả giải thích trực tiếp:
1. Vì sao `SuperFighter16:109` (`--room-mode 18`) ở [record Wine r17](r17-f2-superfighter-rescueet-gumiho-and-b4-tabs-wine.md) gửi `C→S 86` ngay sau `S→C 121`.
2. Cơ chế kích hoạt `C→S 268 sub=11` trên tab `검색` `CustomMap` ở [record Wine r18](r18-f2-rescueet-hamster-snowy-and-b4-search-wine.md).

Record JSON tại [f2-start121-superfighter-11b-re.json](../evidence/content/f2-start121-superfighter-11b-re.json).

---

## 1. Cấu Trúc 11-Byte Bắt Buộc Trong `Start121` Cho `SuperFighter` (`0x00DC7F30`)

Trong hàm đọc `S→C 121` (`0x00DC7F30`):
* Thứ tự đọc phần đầu inner stream từ byte `roomtype` (`36 + name_size`) tới trước vòng lặp từng người chơi (`0x00DC895D`, vốn ở offset `43 + name_size` trên `room_mode=0`):
  * `0x00DC862B`: `u8 roomtype`
  * `0x00DC865E`: `u8`
  * `0x00DC8681`: `u8 player_count` (`[ebp - 0xbc]`)
  * `0x00DC86AF`, `0x00DC86BD`, `0x00DC86CE`: `3 × u8`
  * `0x00DC8707`: `u8 extra_u32_count` (`0` ở baseline; nếu `> 0` sẽ đọc các `u32` tiếp theo)
* Ngay tại `0x00DC8852..0x00DC88A8` (trước vòng lặp row người chơi ở `0x00DC895D`), nếu `0x00703830()` trả `1` và `0x0135FCB0(roomtype)` trả `1`:
  * Hàm phân loại `0x0135FCB0` (index table `0x0135FCEC` + jump table `0x0135FCE4`) trả `1` cho đúng 5 `room_mode`: **`{18, 21, 25, 26, 39}`**.
  * Client dựng struct mặc định qua `0x013EB950` (`u32 = 80000` / `0x13880`, theo sau bởi 5 dword `0`) rồi đọc đúng **11 byte** qua `0x006FE030 → 0x006FE110 → 0x006FE060`:
    1. `0x004CA120 → 0x014E9950`: `u32` (4 byte, `+0x00`, mặc định `0x13880` = `80000`)
    2. `4 × 0x006FE0D0 → 0x014E98E0`: `4 × u8` (4 byte, `+0x04..+0x10`)
    3. `0x006FE0F0 → 0x014E9910`: `u16` (2 byte, `+0x14`)
    4. `0x006FE0D0 → 0x014E98E0`: `u8` (1 byte, `+0x18`)
  * Vector 11 byte mặc định khớp `0x013EB950`: `[0x80, 0x38, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]`.
* **Root cause `C→S 86` trong `r17-f2-superfighter-m18-g109`:** Khi server ghép `room_mode=18` mà không chèn 11 byte này vào offset `43 + name.len()`, `0x006FE060` đã ăn mất 11 byte đầu của Player Row 0, làm lệch toàn bộ các row người chơi phía sau. Khi đó `0x00DC8E47 → 0x00DD6190` phát hiện slot người chơi thiếu/sai (`-1`) và gọi `0x01256100` (`SendLeaveRoom C→S 86`).
* **Ghi chú nhánh liên quan:** Tại `0x00DC88BB`, riêng `room_mode == 16` (`AIBattle`, khi `0x00703B30()` bật) đọc thêm `u8 flag` (+ 1 `u8` có điều kiện). Ngoài ra `0x00DC84AD` (`InvalidMapReturnToLobby`) cũng gọi `0x01256100`.

---

## 2. Cổng Kích Hoạt Tìm Kiếm `CustomMap` `검색` (`C→S 268 sub=11`)

Kiểm tra chuỗi UI `"CustomMap_Search_Desc"` (`0x016F3A4C`, xref `0x005B5C7E`) và `"CustomMap_Search_Fail"` (`0x016F3A64`, xref `0x005B5FBF`):
* `0x005B57A0` đặt độ dài chuỗi tìm tối thiểu `[ecx + 0x2c] = 1`; hàm `0x005B61B0` kiểm tra `len >= [ecx + 0x2c]` (nên `"a"` dài `1` đạt ngưỡng độ dài).
* Hàm `0x005B5F50` kiểm tra cooldown `5000 ms` (`0x1388`, hiện `"CustomMap_Search_Fail"` nếu lặp quá nhanh) trước khi lấy text (`0x005B61E0`) và gọi `0x005A4BD0` (`push 0x10c`, `push 0xb` → `C→S 268 sub=11`).
* **Hai đường gọi `0x005B5F50`:**
  1. `0x005B5ED0`: xử lý `WM_KEYDOWN (0x100)` với `VK_RETURN (0x0D)` — khi ô nhập focus và nhấn phím `Return` có text hợp lệ (`0x0122DEC0 != 0`), gọi thẳng `0x005B5F50`.
  2. `0x005B5B28`: handler bấm nút ID `0x0F` (nút kính lúp).
