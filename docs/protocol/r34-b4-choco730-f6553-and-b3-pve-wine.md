# B4 (`F5`/`F6`/`F7`) & B3 (`F3` PvE): Wine `r34` — Nghiệm thu sống `F5` CHOCO `S→C 730/sub0`, `F6` `S→C 553`, `F7` `268→666` & chiến đấu PvE `MonGolem01`/`MonSeal01` (`KR 00967`)

Tài liệu này tổng hợp bằng chứng `kr_runtime` từ `CA.exe` KR `00967` chạy Wine trong Wave `r34` (`PR #1014` / `p440`):
1. **Cụm B4 (`F5` + `F6` + `F7`) đồng loạt chạy sống trong một lượt (`wine-r34d-b4-choco730-f6553`):**
   * **`F5` CHOCO `S→C 730` (`mode = 200`, `subtype = 0`, `P_RES_CHOCO_EVENT`, `2B`):** Phát sống tới cả hai client (`CookieA` & `CookieB`, `CCHOCOMan::OnPacket` `0x98A4E0`) ngay khi vào sảnh, cùng Chat Sảnh/Phòng `C→S 18 → S→C 28` (`4×`).
   * **`F7` CustomMap `C→S 268 → S→C 666`:** Đủ cả 4 cặp tab (`sub 9→27`, `14→33`, `10→28`, `11→29`).
   * **`F6` Live Event `S→C 553` (`Stage553EventCandidate`, `4B`, `0xE69D80`):** Phát sống tới cả hai client ngay sau `peer153` trong `CGameStage`, tiếp nối bằng giao tranh bom `6× S→C 159/158` & `7× S→C 170` với **`0` ngắt kết nối**.
2. **Cụm B3 (`F3` PvE) trên `MonGolem01` & `MonSeal01` (`r34b`/`r34c`):**
   * `r34b-f3-mongolem01-480ms`: `300` TCP frames, `16× C→S 132 → S→C 132`, `CookieA` đặt bom phá bụi cây/hộp hàng 12 và tương tác trực tiếp với boss tảng đá lăn `CGONpcBasicMon` (`object_id = 1`, `0` ngắt).
   * `r34c-f3-monseal01-combat`: `282` TCP frames, **`18× C→S 132 → S→C 132`**, `4× S→C 159/158`, `6× S→C 170`, 2 boss cá sấu xanh + 6 quái hạt đồng bộ sạch (`TIMER 01:16`, `0` ngắt).

Record JSON ở [r34-b4-choco730-f6553-and-b3-pve-wine.json](../evidence/content/r34-b4-choco730-f6553-and-b3-pve-wine.json).

---

## 1. Mở phát opt-in F5 CHOCO `730/sub0` & F6 `553` (`p440`, `PR #1014`)

* **`p440` (`PR #1014`, `94e7d441`):** Dưới cờ opt-in `enable_b4_live_probe` (mặc định `false`, không đụng đường M0–F1):
  * `emit_b4_choco_730_ready` (`rust/crates/kr-service/src/ingame_tls.rs`): gửi `S→C 730` (`mode = 200`, `subtype = 0`, payload `2B` `[0x5a, 0x5a]`) qua `lobby_object_reply` lúc vào sảnh.
  * `emit_b4_f6_stage_553` (`ingame_tls.rs` + `ingame_tls/room.rs`): gửi `S→C 553` (`Stage553EventCandidate`, `4B`) ngay sau `peer153` trong `CGameStage`.

---

## 2. Kết quả Wine live `r34d` (`f2f3-f4-probe-r34`)

* **Bundle:** `f2f3-f4-probe-r34`, `git_head` `94e7d441ba6ee6bce64ad3389293c63968e22ec6`, SHA-256 `kr-service`: `09eefba6c43a418e2bcecde59c172940eae4fdbb876bf8f9f197ba37f3a907a4`.
* **`wine-r34d-b4-choco730-f6553` (`Tomb12`, `20s`, `--enable-b4-live-probe --b4-room-probe --diagnostic-identity-strings --active-keys`):**
  * **Kết quả:** `status = ok`, `namespace_exit = 0`, `scratch_removed = true` (`4,627,356,625` byte), **`0` ngắt kết nối**, **`0` opcode lạ bị giữ**.
  * **Lưu lượng wire:** **`193` frame TCP**, **`205` sự kiện chuẩn hóa**, xác nhận đầy đủ `2× S→C 730 (sub=0, 2B)`, `4× S→C 666 (sub=27/33/28/29)`, `2× S→C 553 (4B)`, `4× S→C 28` (Chat Sảnh & Phòng), `6× S→C 159/158`, `7× S→C 170`.

---

## 3. Bước kế tiếp (`r35`)

* Tiếp tục đẩy **B3** (hạ quái/boss & kết thúc màn PvE `S→C 175`) và **B4** (tải map CustomMap vào phòng / danh sách user sảnh).
