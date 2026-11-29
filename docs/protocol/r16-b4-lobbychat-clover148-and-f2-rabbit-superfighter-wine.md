# B4/F2: Wine r16 — Chat Sảnh `18→28`, `Clover01` `148→159/158` Sống, `Rabbit01:245` & Gate `SuperFighter16:109` (`KR 00967`)

Lượt `r16` là bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine với
bundle `f2f3-f4-probe-r16` (`git_head`: `82f9984221314c79d4e633210da767c88a6aed0b`,
đã merge `PR #964`–`#965`; SHA-256 `kr-service`:
`f5c351f522c79ee17fde194ec20679dc07680476395d9552375ec7815d53e20e`), nối tiếp
[phân tích p390](f2-clover-148-sprinkler-and-lobby-chat-identity-gate.md).
Record JSON ở [r16-wine-probe.json](../evidence/content/r16-wine-probe.json).

---

## Run 1: `r16-b4-lobbychat-custommap-2` (`Tomb12`, Chat Sảnh `18→28` Sống + CustomMap `268→666`)

Cờ chính: `--maps Tomb12:25,Cookie07:20 --enable-b4-live-probe --b4-room-probe --diagnostic-identity-strings --skip-map0-select --only-first`.
(Ghi chú: lần thử đầu kèm `--adapter f2f3-probe-r1` fail export do `Tomb12` dùng tile F1; bỏ `--adapter` chạy sạch.)
Kết quả: `140` TCP frames (`150` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* **Chat Sảnh sống `C→S 18 → S→C 28` (`diagnostic_identity_strings`):**
  * Bật `account_admission.diagnostic_identity_strings` cho `CookieA` / `CookieB` (điền `CSelfInfo+0x21C` lúc đăng nhập) gỡ bỏ hoàn toàn cảnh báo `이메일아이디` của client.
  * Khi A click ô chat Sảnh `(550, 630)` gõ `"lobbyhi"` + `Return`: A phát **`C→S 18` (`9B`: `a56ef4a83cf9cd1033`)** và server broadcast **`S→C 28` (`20B`: `a578fda53cd6b68b36fcf9a673affeb331f7335a`)** tới cả A & B.
  * Cả `r1-lobby-A` và `r1-lobby-B` đều hiển thị chữ trắng `CookieA : lobbyhi` trong khung chat Sảnh `전체`.
* **CustomMap `268→666` & Chat Phòng:** Giữ nguyên pass cả 3 tab (`sub 9→27` `9B`, `14→33` `4B`, `10→28` `9B`) và chat Phòng `C→S 18` (`7B`) → `S→C 28` (`18B` tới A & B, `0` ngắt).

---

## Run 2: `r16-f2-clover-148-live` (`Clover01:103`, `--pass-c2s-148`, PASS `148→159/158`)

Cờ chính: `--adapter f2f3-probe-r1 --table-game-type 103 --enable-f2-special-mode-authority --pass-c2s-148 --active-keys --skip-map0-select --only-first`.
Kết quả: `281` TCP frames (`294` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* `Observe relay` cho qua toàn bộ **`12`** frame host **`C→S 148`** (`18B`, `proxy-A passed_c2s_148: 12`, `0` frame `148` bị giữ lại).
* Handler `room_io.rs` (mở ở `PR #965`) phát sống đầy đủ **`S→C 159`×15** và **`S→C 158`×15** tới cả CookieA & CookieB (gồm `3` bom thường `118` + `12` bom vòi phun `148`), `0` lỗi / `0` ngắt.
* Ảnh `r1-mid-A` xác nhận tia nước vòi phun ở cả 4 góc và hiệu ứng `HELP!` ở vùng phun trên.

---

## Run 3: `r16-f2-rabbit-g245` (`Rabbit01:245`, `room_mode=0`, PASS)

Cờ chính: `--adapter f2f3-probe-r1 --table-game-type 245 --enable-f2-special-mode-authority --active-keys --skip-map0-select --only-first`.
Kết quả: `170` TCP frames (`182` normalized events), `namespace_exit: 0`, `scratch_removed: true`.

* Phòng `r1-selected-A` mở 8 slot (`인원: 8`, 4 đội A/B/C/D); B đổi sang đội Xanh lá (`C→S 97 = 0x59`), `Ready → Start 104 → 121` mượt.
* Trên đấu trường `Rabbit01` (`r1-arena-A`, `r1-mid-A`, `r1-end-A`), tượng Thỏ & hang hoạt động bình thường; cả hai di chuyển (`127/167/190`), đặt bom (`118→159/158`×4), dính bóng (`170`, A×3 / B×2), `C→S 266` (`12B`×1), **`0` opcode lạ bị giữ** và **`0` ngắt**.
* Nâng tổng số mode PvP F2 đã xác minh sống lên **5 họ/mode**: `Coloring`, `Zombie`, `Wriggle`, `Clover`, `Rabbit`.

---

## Run 4: Chẩn Đoán `SuperFighter16:109` (`r16-f2-superfighter-g109` / `-2`, Cổng Start Client)

* Quan sát từ `r1-selected-B` (`gt=109`): giao diện `팀선택` của chế độ 2 đội chỉ bật 2 nút `[Xanh dương]` (`x=610..660`, tâm `635`) và `[Đỏ]` (`x=680..730`, mặc định chọn sẵn cho cả A & B), còn 2 nút phải xám/khóa.
* Ở `r16-f2-superfighter-g109-2` với `--team-b-x 635`: CookieB đổi đội thành công (`C→S 97`) và `Ready` (`95 → 110`, `0` ngắt, `0` opcode bị giữ ở proxy). Tuy nhiên khi CookieA click nút `시작` `(720, 615)`, `CA.exe` vẫn không phát `C→S 104` (`TimeoutError: r1-start`). Nguyên nhân gốc (`0x00E06860` yêu cầu `room_mode=18` thay vì `0`) đã được giải mã ở [RE cổng `0x00E06860`](f2-checkstart-e06860-superfighter-room-mode-re.md).
