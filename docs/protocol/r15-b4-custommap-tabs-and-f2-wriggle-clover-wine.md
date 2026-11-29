# B4/F2: Wine r15 — CustomMap `666 sub=27/28/33`, Lobby Chat Gate & F2 `Wriggle01:242` / `Clover01:103` (`KR 00967`)

Lượt `r15` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r15` (`git_head`: `857bf0d1203a5c77da413e83bae8193e8a8860ef`,
đã merge `PR #961`–`#962`; SHA-256 `kr-service`:
`018a24b87c5285ed34a675ef7bebf58edf946a4660428288947948bf5b56057c`), đối chiếu
[F5 CHOCO object-mode & F7 tabs](f5-choco-730-763-object-mode-and-f7-tabs-re.md).
Record JSON ở [r15-wine-probe.json](../evidence/content/r15-wine-probe.json).

---

## Run 1: `r15-b4-custommap-tabs` & `r15-b4-custommap-tabs-2` (`Tomb12`, CustomMap `268→666 sub=27/33/28` + Gate Chat Sảnh)

Cờ chính: `--maps Tomb12:15,Cookie07:15 --only-first --enable-b4-live-probe --b4-room-probe`.
Kết quả `r15-b4-custommap-tabs-2`: `144` TCP frames (`150` normalized events),
`namespace_exit: 0`, `scratch_removed: true` (`r15-b4-custommap-tabs`: `138` TCP / `144` norm).

* **Cổng chat Sảnh (`C→S 18` bị client khóa theo `이메일아이디`):** Khi A click ô chat Sảnh
  `(550, 630)` gõ `"lobbyhi"` + `Return` (`r1-lobby-A`), client không phát `C→S 18`/`763`
  mà in thông báo đỏ trực tiếp trong hộp chat `전체`:
  `"이메일아이디가 등록되어 있지 않은 경우 전체대화에 참여할 수 없습니다. 이메일아이디는 마이페이지->내정보의 [이메일아이디등록] 버튼을 통해 등록할 수 있습니다."`
* **CustomMap 3 tab sống `sub=27/33/28`:**
  1. Mở `크리에이터 맵 리스트`: `C→S 268` (`5B`: `96ca53955a`, `sub=9`) → `S→C 666` (`9B`: `96ca53955a5a5aa569`, `sub=27`).
  2. Click **`페스타`** `(305, 195)`: `C→S 268` (`0B`, `sub=14`) → **`S→C 666` (`4B`: `a569a569`, `sub=33`)**,
     tắt sạch `"확인중"`, bôi trắng tab `페스타` và hiển thị `CustomMap_Festa_Desc` (`r1-custommap-festa-A`).
  3. Click **`베스트`** `(400, 195)`: `C→S 268` (`5B`: `96ca53945a`, `sub=10`) → **`S→C 666` (`9B`: `96ca53945a5a5aa569`, `sub=28`)**,
     tắt sạch `"확인중"`, bôi trắng tab `베스트` với bộ lọc `최근 인기도(30일) | 최근 플레이(30일)` (`r1-custommap-best-A`).
* Đóng `닫 기` `(796, 645)` và chat Phòng `C→S 18` (`7B`) → `S→C 28` (`18B` tới A & B, `0` ngắt).

---

## Run 2: `r15-f2-wriggle-g242` (`Wriggle01`, `gt=242`, `room_mode=0`, PASS + Hết Trận `175/202`)

Cờ chính: `--adapter f2f3-probe-r1 --table-game-type 242 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `162` TCP frames (`174` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* Ở phòng `r1-selected-A`, `Wriggle01` hiện `인원: 4`, mở đủ chọn đội `[A]`/`[B]`; B đổi đội (`C→S 97 = 0x59`) và `Ready 110` → `Start 104 → 121`.
* Trên đấu trường `Wriggle01` (`r1-arena-A`, `r1-mid-A`), cả CookieA (Đỏ) & CookieB (Xanh) di chuyển, đặt bom sống cùng con sâu trung tâm và hoa ăn thịt (`118`×2, `127`×10, `142`×6, `158/159/170`×4, `266`×1 `12B`).
* Trong cửa sổ `25s`, cả hai nhân vật cùng bị hạ (`S->C 170`×4), dẫn tới **kết thúc trận tự nhiên `C→S 202` (`22B`×2) → `S→C 175` (`302B`×2)** và màn tổng kết `LOSE!!` cho CookieA & CookieB trên `r1-end-A` (`0` ngắt).

---

## Run 3: `r15-f2-clover-g103` (`Clover01`, `gt=103`, `room_mode=0`, PASS + `C→S 148`)

Cờ chính: `--adapter f2f3-probe-r1 --table-game-type 103 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `180` TCP frames (`204` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* Phòng `r1-selected-A` hiện `[클로버TIP]`, B đổi sang đội Xanh (`C→S 97 = 0x5f`), `Ready 110 → Start 104 → 121`.
* Trên đấu trường `Clover01` (`r1-arena-A`, `r1-mid-A`), CookieA & CookieB đặt bom (`118`×3, `127`×26, `158/159`×6, `170`×4, dính bóng `HELP!`).
* Quan sát bổ sung: Host A phát **`C→S 148` (`18B`×12)** sau mốc `~20s` (withheld ở proxy chẩn đoán) và **`C→S 266` (`12B`×1)** — xem phân tích giải mã tại [Clover01 `C->S 148` & cổng chat Sảnh](f2-clover-148-sprinkler-and-lobby-chat-identity-gate.md).
