# B4 (`F5` sảnh): Wine `r41` — Whisper hai chiều sống (`C→S 22` → `S→C 25` `0x00D42820`, `KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r41` (`PR #1029` / `p455`), chứng minh quy trình gửi-nhận tin nhắn riêng hai chiều trên sảnh (`CookieA` ↔ `CookieB`) qua cặp gói thật `C→S 22` → `S→C 25` (`0x00D42820`, chữ hồng `RGB(255, 141, 248)`), cùng đầy đủ `S→C 69` động (`일반`), `730`, `553`, `666`, `28` và vào trận `Tomb12` với **`0` ngắt kết nối**.
Record JSON ở [r41-b4-live-two-way-whisper-22-25-wine.json](../evidence/content/r41-b4-live-two-way-whisper-22-25-wine.json).

---

## 1. Giải mã wire & Thay đổi mã nguồn (`p455`, `PR #1029`, `5bc0a90b`)

* **Phát hiện wire từ capture thật `wine-r41a-b4-whisper-capture` (`sub_D3A1F0` / `sub_D461F0` / `sub_D46F50`):**
  * Trong `CA.exe`, lệnh `/w <tên>` + `Enter` chuyển dropdown mục tiêu ở thanh chat từ `<모두에게>` sang `<tên>`; khi gõ nội dung + `Enter`, client gửi **`C→S 22`** (`0x16`, `subtype = None`) gồm 2 chuỗi liên tiếp (`str target, str message`) — mẫu thực đo `"a56efda53cd6c00018a560e5a33be2feb836e533"` (`20B`) giải mã ra `("CookieB", "whisperhi")`.
  * Phía nhận **`S→C 25`** (`0x19`) đi tới `sub_D42820` (`0x00D42820`), đọc **một** chuỗi (`vtable+0x50`), tách tên bằng `sub_1399310` (`strpbrk(text, ", :\t\n")` tại `0x017A0848`) để tự cập nhật dropdown trả lời nhanh và tô chữ màu hồng `RGB(255, 141, 248)`.
* **Mã nguồn (`p455`):**
  * `rust/crates/kr-wire/src/kr00967/chat.rs` & `kr00967.rs`: thêm `whisper22`, `whisper25_literal`, `whisper25_pair` (`"{sender} : {message}"` cho người nhận, `"{target} << {message}"` cho người gửi).
  * `rust/crates/kr-service/src/ingame_tls/lobby_chat.rs` & `room.rs`: lưu `Entry { display_name, sender }`, định tuyến `C→S 22` dưới `patched_chat` tới đúng cặp gửi/nhận bằng `S→C 25` (`S→C 28` thông báo khi người nhận không có ở sảnh) và phát event `native_tls_b4_lobby_whisper_22_routed`; kèm test E2E TLS 3 client trong `ingame_tls/tests.rs`.

---

## 2. Kết quả Wine live `r41b` (`f2f3-f4-probe-r41`)

* **Bundle:** `f2f3-f4-probe-r41`, `git_head` `5bc0a90be77237deec726827f0da76bde15221c2`, SHA-256 `kr-service`: `3ceef8048829a2944d96be6ba724816633049b7bdeab905366e269d3e543cdcb`.
* **`wine-r41b-b4-whisper-live` (`Tomb12`, `12s`, `enable_b4_live_probe = true`, `patched_chat = true`):**
  * **Trạng thái:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,355,910` byte đã dọn sạch), **`0` ngắt kết nối**, **`0` `native_stage_guard`** (`165` TCP frames, `171` normalized events).
  * **Chuỗi sự kiện server & wire xác minh:**
    * `CookieA` gửi `/w CookieB` + `whisperhi`: `C→S 22` (`20B`) → `native_tls_b4_lobby_whisper_22_routed` (`delivered: true`) → `CookieA` nhận `S→C 25` (`22B`: `CookieB << whisperhi`) & `CookieB` nhận `S→C 25` (`21B`: `CookieA : whisperhi`).
    * `CookieB` trả lời `/w CookieA` + `replyok`: `C→S 22` (`18B`) → `native_tls_b4_lobby_whisper_22_routed` (`delivered: true`) → `CookieA` nhận `S→C 25` (`19B`: `CookieB : replyok`) & `CookieB` nhận `S→C 25` (`20B`: `CookieA << replyok`).
    * Đi kèm đầy đủ `3× S→C 69` động (`362B → 719B` + `719B`), `2× S→C 730/sub0`, `2× S→C 553`, `4× S→C 666`, `4× S→C 28` và vào trận `Tomb12`.
  * **Kiểm tra trực quan (`r1-whisper-A/B.png` & `r1-whisper-reply-A/B.png`):** Cả 2 màn hình `CookieA` và `CookieB` hiển thị rõ chữ hồng thụt lề hai chiều (`CookieB << whisperhi` / `CookieB : replyok` trên A, `CookieA : whisperhi` / `CookieA << replyok` trên B) và dropdown của `CookieB` tự chuyển sang `CookieA` khi trả lời.

---

## 3. Bước kế tiếp (`r42`)

* Sang **Wave `r42` (`B3` thắng boss / chuyển màn PvE):** kiểm tra và nối điều kiện thắng màn khi tiêu diệt boss/quái trong chế độ Monster Mode.
