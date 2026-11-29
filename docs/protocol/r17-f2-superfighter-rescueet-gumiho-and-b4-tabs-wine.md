# F2/B4: Wine r17 — `Gumiho01` (F2 Mode Thứ 6), `SuperFighter16:109` (`room_mode=18`), `RescueET01:156` (`97`), `Zzolman01:107` & Tab `검색` (`KR 00967`)

Lượt `r17` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r17` (`git_head`: `a3d906626c0ddab4530de21f11b0239d24ebf2c7`,
đã merge `PR #967`–`#968`; SHA-256 `kr-service`:
`383828816822cbdc940b0733f8cfde438f217a632b5bd3c622c84606f2772426`), kiểm chứng các mục từ
[RE cổng `0x00E06860`](f2-checkstart-e06860-superfighter-room-mode-re.md).
Record JSON ở [r17-wine-probe.json](../evidence/content/r17-wine-probe.json).

---

## Run 1: `r17-f2-gumiho01` (`Gumiho01`, `room_mode=0`, PASS — Họ PvP F2 Thứ 6)

Cờ chính: `--adapter f2f3-probe-r1 --maps Gumiho01:25,Rabbit01:20 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `172` TCP frames (`184` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* Phòng `r1-selected-A`: mở `인원: 8` với bảng 8 màu đội; CookieB đổi đội (`C→S 97 = 0x59`), `Ready 110 → Start 104 → 121` mượt.
* Trên đấu trường đền hoa anh đào `Gumiho01` (`r1-arena-A`, `r1-mid-A`, `r1-end-A`), cả CookieA & CookieB di chuyển (`127/167/190`), đặt bom (`118→159/158`×4), dính bóng `HELP!` và KO (`170`×3 A / ×2 B), `C→S 266` (`12B`), **`0` opcode lạ bị giữ** và **`0` ngắt**.
* Nâng tổng số họ/mode PvP F2 đã xác minh sống lên **6 họ/mode**: `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`, `Gumiho`.

---

## Run 2–4: Chẩn Đoán `SuperFighter16:109`, `RescueET01:156` & `Zzolman01:107`

1. **`r17-f2-superfighter-m18-g109` (`SuperFighter16:109`, `--room-mode 18`, `--team-b-x 635`):**
   * Xác nhận dự đoán `0x00E068BB`: khi chuyển sang `--room-mode 18`, phòng hiện banner `캐릭터모두 최대능력치!!` + biểu tượng song kiếm (`r1-selected-A`), CookieB đổi sang `[Xanh dương]` (`97`), `Ready 110`, và host CookieA **mở khóa phát `C→S 104 → S→C 121`**.
   * Ngay sau khi nhận `S→C 121` (`room_mode=18`), client A ngắt quá trình tải màn và gửi `C→S 86` (`LeaveRoom`) trong `Phase::Loading` khiến stream 6 dừng ở `guard: room_request, opcode: 86` (đã giải mã nguyên nhân thiếu cấu trúc 11 byte trong `Start121` ở [RE `0x00DC8852`](f2-start121-superfighter-11b-and-custommap-search-re.md)).
2. **`r17-f2-rescueet01-g156` (`RescueET01:156`, `room_mode=0`):**
   * (`Fm_RescueET01` chưa nằm trong allowlist `map_profile.rs`, chuyển sang `RescueET01` thuộc allowlist `926`).
   * Phòng `RescueET01` mở `인원: 4`, nút `팀선택` hiển thị `[A]` (Đỏ) + `[B]` (Vàng/Cam) trong `r1-selected-B`; khi B click `(723, 392)` (`[B]`), client phát `C→S 97 = 0x5b` (`team=1`, nhánh `0x01389D10` cho `game_type in {147, 156, 181}`) khiến `kr-wire::team97` (`{0, 3, 5, 6}`) từ chối (`guard: room_request, opcode: 97` — xem [RE `0x01389D10` / `0x01389D50`](f2-team97-01389d10-01389d50-rescueet-re.md)).
3. **`r17-f2-zzolman-m19-g107` (`Zzolman01:107`, `--room-mode 19 --allow-coop-single-team-start --coop-one-team`):**
   * Phòng hiện `인원: 4`, `난이도: ★★★★★`, chỉ bật 1 đội `[A]` (`r1-selected-A`), CookieB `Ready 110` sạch (`0` ngắt), sau đó host click `시작` chưa phát `C→S 104` (`TimeoutError: r1-start`).

---

## Run 5: `r17-b4-custommap-good-search` (`Tomb12`, Chat Sảnh + Tab `검색` UI)

Cờ chính: `--maps Tomb12:25,Cookie07:20 --enable-b4-live-probe --b4-room-probe --diagnostic-identity-strings --skip-map0-select --only-first`.
Kết quả: `143` TCP frames (`153` normalized events), `namespace_exit: 0`, `scratch_removed: true`, `0` ngắt.

* Lặp lại sạch chat Sảnh `18→28`, CustomMap `sub 9→27`/`14→33`/`10→28` và chat Phòng `18→28`.
* Click `(685, 180)` mở sáng tab **`검색`** (`r1-custommap-search-A`), lộ `CustomMap_Search_Desc`, ô nhập chuỗi (`~740, 227`) và nút kính lúp (`~818, 227`) để đo tiếp `C→S 268 sub=11→29` ở Wave `r18`.
