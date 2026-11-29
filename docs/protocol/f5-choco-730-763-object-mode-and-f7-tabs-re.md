# F5 CHOCO `730`/`763`/`259` Object-Mode Header & F7 CustomMap Tab Codecs `sub=8/11/14 → 26/29/33` (`KR 00967`)

Ghi nhận phân tích tĩnh (`static_re`) trên binary client `KR 00967` đã giải nén
(PE SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x00400000`)
và bảng `fxdynmapinfo.ssd` (`84351` byte giải nén `zlib`, `1090` dòng).
Record JSON ở
[f5-choco-730-763-object-mode-and-f7-tabs-re.json](../evidence/content/f5-choco-730-763-object-mode-and-f7-tabs-re.json).

---

## 1. F5 CHOCO (`730` / `763` / `259`) dùng chung Header Object-Mode `mode = 200`

Đối chiếu với `0x014EBFC0` (writer `mode = 200`, `[pkt+0x04] = 0xC8`, `[pkt+0x0C] = subtype`) và
`0x014EBBA0` (reader kiểm `[pkt+0x04] == 0xC8`) đã đo trong [hồ sơ CustomMap 268/666](f7-custommap-268-666-envelope-and-subtypes-re.md):

* **Dispatcher nhận (`S→C 730` = `0x2DA`):** `CCHOCOMan::OnPacket` (`0x0098A4E0`) kiểm `[pkt] == 0x2DA`,
  rồi đọc **`subtype` từ `vtable[+4]` của header 37 byte** (`header[9..13]`, `0..7` qua jump table `0x0098A5B4`),
  **không** đọc byte `subtype` ở đầu thân gói:
  * `sub=0` (`0x0098A620`): `P_RES_CHOCO_EVENT` (`0x004D6720` / `vtable 0x016EE320`), gọi `0x014EBBA0` (`mode = 200`), đọc 2 `u8` (`+4`, `+5`).
  * `sub=1` (`0x0098A670`) / `sub=2` (`0x0098A6C0`): nhánh sự kiện UI cục bộ (không gọi `0x014EBBA0`).
  * `sub=3` (`0x0098A710`): `P_CHOCO_CHATMSG` (`0x004D5E80` / `vtable 0x016EE2E4`), đọc via `0x014EBBA0` (`mode = 200`) rồi gửi lại `C→S 763` (`0x2FB`) với `subtype = 4` (`0x0098A7A1`).
  * `sub=4` (`0x0098A7F0`): `P_CHOCO_GUILDCHATMSG` (`0x004D5FD0` / `vtable 0x016EE2F0`), đọc via `0x014EBBA0`, gửi `C→S 763` `subtype = 5` (`0x0098A88A`).
  * `sub=5` (`0x0098A8E0`): `P_CHOCO_SHOUTMSG` (`0x004D6160` / `vtable 0x016EE2FC`), đọc via `0x014EBBA0`, gửi `C→S 763` `subtype = 6` (`0x0098A974`).
  * `sub=6` (`0x0098A9D0`): `P_CHOCO_WHISPERMSG` (`0x004D6430` / `vtable 0x016EE308`), đọc via `0x014EBBA0`, gửi `C→S 763` `subtype = 7` (`0x0098AA70`).
  * `sub=7` (`0x0098AAE0`): `P_CHOCO_TEAMCHATMSG` (`0x004D6600` / `vtable 0x016EE314`), đọc via `0x014EBBA0`, gửi `C→S 259` (`0x103`) qua `0x014EC6E0` (`mode = 200` không ghi subtype ngoài).
* **Hệ quả cho server Rust (`kr-wire` / `f5_choco_bridge`):** Khi quan sát hoặc kiểm tra `C→S 763` / `S→C 730` ở `mode = 200`, `subtype` đã nằm ở trường `subtype` của header 37 byte (`input.subtype()`), không giả định có 1 byte `subtype` dư ở `body[0]`.

---

## 2. Wire layout các tab còn lại của F7 CustomMap (`sub=8/11/14 → 26/29/33`)

Kiểm tra các slot `vtable[0]` (`Write`) và `vtable[4]` (`Read`) của object packet `CustomMap` cùng serializer chuỗi trên `CSendPacket` (`+0x24` `0x014EC5E0` → `+0x44` `0x014EC600`) và reader `0x014EBA90`:

* **Codec chuỗi chuẩn KR trên wire:** `u16` độ dài đã mask (`+0x38` `0x014EBD10` / `+0x64`) nối tiếp `len` byte thân chuỗi XOR-mask (`0x014A5D40` / `0x014A5C30`), khớp `encode_bytes` / `decode_bytes` trong `kr-wire`.

| C→S `268` | RTTI & `Write`/`Read` (VA) | Body C→S `268` | S→C `666` | RTTI & `Read` (VA) | Body S→C `666` (rỗng) |
|---:|---|---|---:|---|---|
| `8` (`0x08`) | `P_REQ_LOAD_GOOD_LIST` (`0x004D7BD0` / `0x004D7C30`) | `u32 + u64 + str` | `26` (`0x1A`) | `P_RES_LOAD_GOOD_LIST` (`0x004D7D80`) | `u32 + str + u16(0)` |
| `9` (`0x09`) | `P_REQ_LOAD_NEW_MAP` (`sub 9`) | `u32 page + u8 sort` (`5B`) | `27` (`0x1B`) | `P_RES_LOAD_NEW_MAP` (`0x004D78E0`) | `u32 + u8 + u8(0) + u8(0) + u16(0)` (`9B`) |
| `10` (`0x0A`) | `P_REQ_LOAD_BEST` (`sub 10`) | `u32 page + u8 sort` (`5B`) | `28` (`0x1C`) | `P_RES_LOAD_BEST` (`0x004D7AD0`) | `u32 + u8 + u8(0) + u8(0) + u16(0)` (`9B`) |
| `11` (`0x0B`) | `P_REQ_LOAD_SEARCH` (`0x004D7E90` / `0x004D7EE0`) | `str + str` | `29` (`0x1D`) | `P_RES_LOAD_SEARCH` (`0x004D8040`) | `str + u16(0)` |
| `14` (`0x0E`) | `P_REQ_LOAD_FESTA` (`0x004D86E0` / `0x004D86F0`) | `rỗng` (`0B`) | `33` (`0x21`) | `P_RES_LOAD_FESTA` (`0x004D8830`) | `u16(0) + u16(0)` (`4B`) |

* Lưu ý `P_RES_LOAD_FESTA::Read` (`0x004D8830`): đọc **hai** vòng lặp `u16` nối tiếp nhau (`[ebp-0x14]` ở `0x004D8859` và `[ebp-0x18]` ở `0x004D88DC`), nên gói danh sách Festa rỗng có thân dài cố định **`4` byte** (`u16(0) + u16(0)`), đều kích hoạt UI event `0xE` tại `0x005A6FE0` để tắt `"확인중"`.

---

## 3. Ánh xạ `game_type` cho các map F2 thử nghiệm Wave `r15` (`fxdynmapinfo.ssd`)

Kiểm tra trực tiếp bảng `fxdynmapinfo.ssd` (`84351B`, `1090` dòng) đối chiếu với `CGameStage::InitComponents` (`0x00EEF020`) và `kr_pack_export.py` (`load_f2_maps`):

| Map thử nghiệm | `game_type` trong `fxdynmapinfo.ssd` | Component (`0x00EEF020`) | Ghi chú `fxdynmapinfo.ssd` & `load_f2_maps` |
|---|---:|---:|---|
| `Wriggle01` | `242` (`0xF2`) | `5` (`CWriggleComponent`) | Có mặt cả trong `fxdynmapinfo.ssd` (`653`, `Wriggle`) và `load_f2_maps`; thuộc nhóm 28 `game_type` yêu cầu `S→C 86 room_mode = 0`. |
| `Clover01` | `103` (`0x67`) | `8` (`CCloverComponent`) | Có mặt cả trong `fxdynmapinfo.ssd` (`56`, `Clover`) và `load_f2_maps`; thuộc nhóm 28 `game_type` yêu cầu `S→C 86 room_mode = 0`. |
| `Larva01` | `147` (`0x93`) | `34` (`CLarvaComponent`) | Có `12` dòng trong `fxdynmapinfo.ssd`; thuộc nhóm PvP `room_mode = 0` (`147` ≠ `Wriggle 242`). |
| `Rabbit01` | `245` (`0xF5`) | `4` (`CRabbitCatchComponent`) | `Alche_Rabbit` dùng `game_type = 245`; `CAPong`/`Gumiho` vắng mặt trong `fxdynmapinfo.ssd`. |
