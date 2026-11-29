# F2 `Clover01` `C->S 148` Sprinkler Layout, Lobby Chat `NoNexonId` Gate & `Rabbit01` / `SuperFighter16` Readiness (`KR 00967`)

Ghi chép phân tích tĩnh và đối chiếu wire cho chùm chuẩn bị Wave `r16`, kết hợp từ chứng cứ bắt gói Wine `r15` ([r15 Wine evidence](r15-b4-custommap-tabs-and-f2-wriggle-clover-wine.md)), giải mã bảng pack `KR 00967`, và mã nguồn máy chủ hiện có trong repository. Record JSON nằm tại [f2-clover-148-and-lobby-chat-gate.json](../evidence/content/f2-clover-148-and-lobby-chat-gate.json).

---

## 1. `Clover01` (`game_type=103`) `C->S 148` (`18B`×12)

Trong lần chạy `r15-f2-clover-g103`, host `CookieA` phát **12** frame `C->S 148` độ dài `18B` sau mốc `~20s` (trước đó bị proxy chẩn đoán giữ lại vì `CORE_C2S` chưa bao gồm `148`). Giải mã toàn bộ 12 payload theo XOR chuẩn KR (`u32 ^= 0x9553ca96`, `u16 ^= 0x69a5`, `u8 ^= 0x5a`) khớp chính xác với bộ giải mã `kr_wire::kr00967::sprinkler148` đã có trong `rust/crates/kr-wire/src/kr00967/battle.rs`:

| Nhóm | Số gói | Sample hex (`#0` / `#4`) | `script_source` | `count` | `(y, x)` | `power` | `damage` | `state` | Các ô `(row, col)` |
| --- | ---: | --- | --- | ---: | --- | ---: | --- | ---: | --- |
| Vòng ngoài (`#0..#3`) | 4 | `6935ac6a5ba57da57d5f96ca5394a56a5958` | `0xffffffff` | `1` | `(5120, 5120)` / `(62465, 17410)` | `5` | `0x01000000` | `768` | `(3,2), (9,2), (3,12), (9,12)` |
| Lõi & góc (`#4..#11`) | 8 | `6935ac6a5ba57da42b5996ca5394a56d595e` | `0xffffffff` | `1` | `(5120..62465, 5120..17410)` | `3` | `0x01000000` | `1024` | `(3,4), (9,4), (3,10), (9,10), (1,1), (11,1), (1,13), (11,13)` |

* Mỗi gói đều có độ dài `16 + 2 * 1 = 18B`, `row < 13`, `col < 15`, `power ∈ 1..=10`.
* `Clover01` tái sử dụng hoàn toàn định dạng sprinkler `PangLand` (`C->S 148 -> S->C 159` phóng bóng ngay + `S->C 158` nổ sau `2200ms` ở `room_io.rs`).
* Vì vậy có thể mở quyền `148` (kèm hàng đợi `per_session = 256` / `recipient_queue_for`) cho nhánh opt-in `enable_f2_special_mode_authority` mà không thay đổi hành vi mặc định M0–F1 (`allow_f1e_dynamic_scripts = false`, `228 -> 350` và direct death `170` vẫn giữ nguyên chỉ thuộc F1-e).

---

## 2. Cổng Chat Sảnh `NoNexonId` (`CSelfInfo+0x21C`) & Đường `S->C 28` Hiện Có

* Trong `r15-b4-custommap-tabs-2`, khi click ô chat Sảnh `(550, 630)` gõ `"lobbyhi"` + `Return`, client `CA.exe` chặn cục bộ bằng thông báo đỏ:
  `"이메일아이디가 등록되어 있지 않은 경우 전체대화에 참여할 수 없습니다. 이메일아이디는 마이페이지->내정보의 [이메일아이디등록] 버튼을 통해 등록할 수 있습니다."`
* Đối chiếu tĩnh và mã nguồn server hiện tại:
  * Chuỗi này nằm trong `csysstr.ssd` kế cận nhánh lỗi `CannotChangeTitleByNoNexonId`, nơi `CA.exe` kiểm tra chuỗi danh tính (`CSelfInfo+0x21C`) nhận từ phản hồi đăng nhập.
  * `kr-wire` (`rust/crates/kr-wire/src/kr00967/account.rs`) đã có sẵn `with_identity_string`, `account_serving.rs` đã mở tùy chọn `account_admission.diagnostic_identity_strings` (giới hạn `<= 8` mục, mặc định rỗng để bảo toàn byte M0–F1), và `ingame_tls/room.rs` + `ingame_tls/lobby_chat.rs` đã nối đường broadcast `C->S 18 -> S->C 28` ở Sảnh.
  * Lý do `r15` chưa phát `C->S 18` ở Sảnh chỉ vì config chẩn đoán điền tên tài khoản khác (`Việt01` / `한국02`) thay vì `CookieA` / `CookieB`. Wave `r16` sẽ bật cờ opt-in cho `CookieA` / `CookieB` để xác minh trực tiếp chat Sảnh `18 -> 28`.

---

## 3. Sẵn Sàng Cho Hai Mode F2 Tiếp Theo: `Rabbit01` (`gt=245`) & `SuperFighter16` (`gt=109`)

Kiểm tra `fxdynmapinfo.ssd` trong pack `KR 00967` và `tools/kr_pack_export.py` (`load_f2_maps`):

* **`Rabbit01`:** `code=463`, `game_type=245`, `family=Rabbit`. Thuộc danh sách 28 `game_type` tại `0x013899F0` yêu cầu `room_mode=0` khi tạo phòng; `load_f2_maps(['Rabbit01'])` sẵn sàng chạy Wine ngay ở Wave `r16`.
* **`SuperFighter16`:** `code=973`, `game_type=109`, `family=SuperFighter`. `room_mode=0`, và `game_type=109` thuộc `two_team_override_game_types` (hỗ trợ sẵn `C->S 97 team=5` từ `p382`); `load_f2_maps(['SuperFighter16'])` sẵn sàng chạy Wine ngay ở Wave `r16`.
