# F4 B1: Cổng sẵn sàng catalog Shop (`0x0119D9B0`), `S→C 64/65/231/406` và `CMemoryStream` cache `fxstock0..3.ini` / `packagemap.ini` (`p403`)

Ghi nhận phân tích tĩnh (`static_re`) trên binary client `KR 00967` đã giải nén (PE SHA-256 `cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`, image base `0x00400000`). Hồ sơ JSON đồng bộ ở [f4-shop-catalog-readiness-re.json](../evidence/content/f4-shop-catalog-readiness-re.json). Không có runtime capture trong lượt này.

---

## 1. Cổng sẵn sàng hiển thị Shop `0x0119D9B0`

Hàm refresh hiển thị Shop của `CShopStageNew` tại `0x0104DE20` (được gọi từ case `S→C 380` ở `0x01072EA2` và đường cập nhật stage) lấy singleton quản lý Shop tại `0x0054BDB0` (`[0x019D8A54]`) và gọi cổng sẵn sàng `0x0119D9B0` tại `0x0104DE68`:

* `0x0119D9B0` trả `1` **khi và chỉ khi** cả ba cờ đều khác 0:
  * `[this + 0x18] != 0` — bảng item Shop (`fxstock0..9.ini`),
  * `[this + 0x1C] != 0` — bảng chuỗi Shop (`stringtable.ini`),
  * `[this + 0x20] != 0` — bảng gói Shop (`packagemap.ini`).
* Nếu bất kỳ cờ nào bằng 0, `0x0104DE71..0x0104DE81` gọi `0x010656E0` để xóa danh sách item và trả về `0`, khiến UI Shop giữ nguyên thông báo `"상품준비중"`.

---

## 2. Đường S→C nạp 4 cache Shop trên `CCommonStage::OnPacket` (`0x00D68C90`)

`CShopStageNew::OnPacket` (`0x01072B10`) chuyển các opcode mặc định xuống `CCommonStage::OnPacket` (`0x00D68C90`) tại `0x01072F3D`. Bốn opcode S→C của cache catalog Shop đều đi vào singleton `0x0054BDB0()`:

| Opcode S→C | Dispatcher & wrapper | Handler chính | Framing wire đọc (`CRecvPacket`) | Cờ bật & tệp cache | C→S kích hoạt khi lệch Stage20 |
|---:|---|---|---|---|---|
| `64` (`0x40`) | `0x00D68F23` | `0x0119BEB0` | `u32 total_parts`, `u32 part_index`, `blob (+0x5c)` | `[+0x18] = 1` (`0x0119C08C`) khi `part_index == total_parts - 1`; ghi `fxstock%d.ini` | `521` (`0x0119C8F0`) so với `Stage20` `0xD8CA80` `list32<u32>` |
| `231` (`0xE7`) | `0x00D68F43` → `0x00D6D270` | `0x0119C130` | `blob (+0x5c)` → `u16 count`, `count × (u32, str)` | `[+0x1C] = 1` (`0x0119C24E`); ghi `stringtable.ini` | `523` (`0x0119CAA0`) so với `Stage20.words[0]` |
| `65` (`0x41`) | `0x00D690B9` → `0x00D6D980` | `0x0119C2D0` | `blob (+0x5c)` → `u16 count`, `count × 0x0C` (`0x01198400`) | `[+0x20] = 1` (`0x0119C407`); ghi `packagemap.ini` | `501` (`0x0119C9B0`) so với `Stage20.words[1]` |
| `406` (`0x196`) | `0x00D68F55` → `0x00D6D2F0` | `0x0119C460` | `blob (+0x5c)` → `u64`, `u16 count`, `count × (u32, u8)` | `[+0x24] = 1` (`0x0119C569`); ghi `product.ini` | `581` (`0x0119CB90`) |

Chi tiết `S→C 64` và bộ nạp cục bộ `fxstock`:

* Khi `Stage20` truyền danh sách `0xD8CA80` `list32<u32>` khớp chính xác checksum cục bộ trong `fxstock0..3.ini`, `0x0119C8F0` không phát `C→S 521` và giữ nguyên kết quả của `0x011B35E0`: nạp đủ `8,165` item cục bộ và đặt `[+0x18] = 1` ở `0x011B371D`.
* Ngược lại, nếu bất kỳ phần tử nào trong `list32<u32>` lệch checksum cục bộ, `0x0119C8F0` gọi `0x011A2F40` (xóa item + xóa `[+0x18]`) và phát `C→S 521`.
* Ở nhánh nhận `S→C 64`, `0x0119BEB0` kiểm tra `0 <= part_index <= total_parts - 1` và đọc từng record `0x2A8` qua `0x011B3780` (`u32 item_count`, mỗi phần tử giải mã bằng `0x01198C90`).

---

## 3. Framing `CRecvPacket` `+0x5c` (`CMemoryStream`) và checksum `[+0x14]`

Chuỗi hàm `0x014EB410` → `0x014EB430` → `0x014EAB40` → `0x014E9560` định nghĩa đúng khuôn wire cho mọi trường đọc qua vtable `+0x5c`:

1. **Trên wire (`CRecvPacket`):** `u32 outer_len` (`outer_len > 5`) theo sau bởi `outer_len` byte đã XOR-mask (`decode_bytes` / `encode_bytes`).
2. **Bên trong buffer đã giải mask (`outer_len == 5 + inner_len`):**
   * byte `0`: `0x18` (magic `CMemoryStream`),
   * byte `1..5`: `u32_le(inner_len)`,
   * byte `5..5+inner_len`: `inner`:
     * `inner[0] == 0x00`: theo sau là payload raw không nén (`raw`),
     * `inner[0] == 0x01`: theo sau là `u32_le(ulen)` và luồng `zlib`.
3. **Checksum `[CMemoryStream + 0x14]` (`0x014EA760`):**
   * `0x014E9570..0x014E9577` gọi `0x00405E70(0, inner, inner_len)` tức `adler32(0, inner)` (không phải `adler32(1, ...)` và không phải header `u32_le` tại offset `4` của file `ssi1` trên đĩa).
   * File `ssi1` trên đĩa bắt đầu bằng `b"ssi1" + u32_le(file_crc) + b[8..]`, trong đó `file_crc = adler32(0, b[8..])`, còn giá trị mà `Stage20` phải so sánh qua `0x014EA760` là `adler32(0, inner)` (lưu tại offset `13..13+clen` tức từ byte `inner[0] = 0x01`).

### Đối chiếu trên các tệp `ssi1` của `KR 00967`

| Tệp trong `KR 00967` | Số mục giải nén | Header file `ssi1` (`b[4..8]`) | Checksum `[stream + 0x14]` (`adler32(0, inner)`) |
|---|---:|---:|---:|
| `fxstock0.ini` | `2500` | `0xdfaec020` | `0x0432be8b` |
| `fxstock1.ini` | `2500` | `0xf3009de5` | `0xf57e9cc9` |
| `fxstock2.ini` | `2500` | `0x1442f6f2` | `0xa277f5ea` |
| `fxstock3.ini` | `665` | `0xd4595834` | `0x15f857d9` |
| `packagemap.ini` | `2508` | `0x9d195d81` | `0xfb225c8c` |

Ghi chú giới hạn: phân tích tĩnh chưa chứng minh trạng thái UI trực quan sau khi bật đủ ba cờ `[+0x18]`, `[+0x1C]`, `[+0x20]` bằng `Stage20` checksum + `S→C 231`; việc client dựng lưới item Shop thay `"상품준비중"` cần kiểm chứng bằng Wine live run tiếp theo.
