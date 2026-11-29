# B4/F2: Wine r14 — CustomMap `666 sub=27`, Room Chat `18→28` và Proof Khóa `room_mode=0` (`KR 00967`)

Lượt `r14` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r14` (`git_head`: `ff38be7de1bf1f9b6c54f279993b40fafd4f7fcd`,
đã merge `PR #957`–`#959`; SHA-256 `kr-service`:
`3145d581e36bd69f03b88f0759c0873b63b348c751c44f90c309f853ca4914e6`), kết hợp đối chiếu tĩnh
[CustomMap 268/666](f7-custommap-268-666-envelope-and-subtypes-re.md).
Record JSON ở [r14-wine-probe.json](../evidence/content/r14-wine-probe.json).

---

## Run 1: `r14-b4-custommap666-chat-2` (`Tomb12`, B4 CustomMap `666` + Room Chat `18→28` PASS)

Cờ chính: `--maps Tomb12:15,Cookie07:15 --only-first --enable-b4-live-probe --b4-room-probe`.
Kết quả: `135` TCP frames (`141` normalized events), `namespace_exit: 0`,
`scratch_removed: true`.

* **F7 `268 → 666 sub=27`:** Khi Host A mở `크리에이터 맵 리스트`, client gửi `C→S 268`
  (`mode=200, sub=9`, `5B`: `96ca53955a`, event `native_tls_b4_f7_observed`), server opt-in
  trả `S→C 666` (`mode=200, sub=27`, `9B`: `96ca53955a5a5aa569`, event
  `native_tls_b4_f7_replied`). Ảnh `r1-custommap-A` sau `2.0s` xác nhận bảng chờ
  **`"확인중"` đã tắt sạch**, hiện đủ 8 ô trống + phân trang `01..05` và nút `닫 기`.
* **Đóng UI & Chat Phòng trực tiếp:** Click `(796, 645)` đóng sạch bảng về Room, rồi click
  ô nhập chat `(400, 626)` và gõ `"hello"` + `Return` từ A phát `C→S 18` (`7B`:
  `a56cfaa636fd35`) → server phát `S→C 28` (`18B`: `a566fda53cd6b68b36fcf3a273afc905355a`)
  tới cả A lẫn B; hai màn hình Room (`r1-chat-A`, `r1-chat-B`) đều hiển thị rõ dòng
  `CookieA : hello` với `0` ngắt kết nối.

---

## Run 2 & Run 3: Proof Âm Khóa `S→C 86 room_mode` trên `Coloring01:149` (`m=36`) & `Zombie04:243` (`m=6`)

* **`r14-f2-coloring-m36-g149-3` (`Coloring01`, `room_mode=36, gt=149`, `--skip-map0-select`):**
  `namespace_exit: 0`, `scratch_removed: true`. Trước đó ở `-2` (không có
  `--skip-map0-select`), client chọn sẵn `Coloring01` và lọc rỗng danh sách `가능한 맵 보기`
  (`r1-map-menu-A`). Ở `-3`, `S→C 86` gửi `room_mode=36` (`0x24`), B chọn team `C→S 97` (`team=5`)
  và `Ready` (`S→C 110` cho cả 2), nhưng A click Start `(720, 615)` **không phát `C→S 104`**
  (`TimeoutError: r1-start`).
* **`r14-f2-zombie-m6-g243` (`Zombie04`, `room_mode=6, gt=243`, `--skip-map0-select --coop-one-team`):**
  `namespace_exit: 0`, `scratch_removed: true`. UI tự khóa 1 đội `[A]` và hoàn tất `S→C 110`
  Ready cho cả 2, nhưng cũng **không phát `C→S 104`** tại `r1-start`.
* **Nguyên nhân gốc tĩnh (`CPrepareStage::CheckStart` `0x00DCAD80`):**
  Tại `0x00DCB198`, nếu `S→C 86/87 room_mode != 0`, client gọi `0x00E02F60 → 0x013899F0(game_type)`
  và **chặn Start (`return 2`)** cho 28 `game_type` PvP/F2 gồm `[102, 103, 110, 119, 122, 125,
  126, 147, 148, 149, 151, 153, 154, 156, 158, 168, 172, 174, 175, 177, 179, 180, 181, 182,
  242, 243, 245, 246]` — bao gồm cả `149` (`Coloring01`) và `243` (`Zombie04`).
  Chứng minh **`S→C 86/87 room_mode = 0`** mới là wire contract đúng của F2 PvP (giống `r13`/`r13b`);
  vào trận, `CGameStage::InitComponents` (`0x00E7F830 → 0x00E04F00`) tự dựng component `36`/`6` từ `fxdynmapinfo.ssd`, còn `room_mode != 0` chỉ dùng cho các mode co-op/AI như `14/16/17/19/22/32/33/39`.
