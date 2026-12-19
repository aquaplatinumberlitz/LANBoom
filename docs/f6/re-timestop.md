# F6-08 Reverse Engineering: Dừng Thời Gian (`TimeStop` / `CItemPeriodChangerDlg`)

> **Binary:** `kr-full.exe` (`CA.exe` KR `00967`), IDA DB `/home/admin/boom/repos/boomkr-re/out/kr-full.exe.i64`
> **Trạng thái `.exe` patch:** **KHÔNG CẦN VÁ `.exe` (0 byte)** — client `KR 00967` dựng dialog `Shop/S_DlgTimeStop` và xử lý đủ cặp opcode `C→S 722` / `S→C 317` nguyên bản.

---

## 1. Item & Entry Point

- **Item `fxstock1.ini`:** `stock_id = 1_500_474`, `sys_item_id = 77_173`, `item_type = 38`, `icon = Item/ItemTimeStop`, tên Việt: `Ngưng thời gian`.
- **Entry Point (`sub_1174FC0`, `case 38`):** Khi double-click item `kind == 38` trong MyPage (`Cá nhân`), client tự khởi tạo `CItemPeriodChangerDlg` (`sub_C8FD30(player_idx, 77_173)`) với layout `FxStage:Shop/S_DlgTimeStop` và gọi `DoModal()`.

## 2. Bộ lọc vật phẩm hợp lệ (`sub_C91D00` → `sub_11E9790`)

```c
bool sub_C91D00(Item *a1) {
    int days = sub_11CB780(a1) / 24;
    u8 cat = sub_529C20(a1 + 12);
    return sub_11E9790(cat, days) != 0 && sub_11CB780(a1) < 240000;
}
```

- Chỉ hiện vật phẩm **có thời hạn** (`hours < 240_000` và `days < 100_000`) thuộc nhóm trang bị/trang trí hỗ trợ kéo dài hạn (`cat ∈ {3, 4, 5, 10, 12, 14, 18, 19, 28, 29}` — bao gồm Bom nước `14`, Trang phục `19`, Trang trí nhân vật `12`, Khung/nền `10`, Biểu cảm `3`, v.v.).
- Vật phẩm vĩnh viễn (`hours >= 2_400_000` / năm `>= 2100`) và vật phẩm tiêu hao (`stackable`) bị lọc loại khỏi danh sách.

## 3. Giao thức Wire (`C→S 722` & `S→C 317`)

### `C→S 722` (`0x2D2`, `sub_C90D80` @ `0x00C90D80`)

| Offset | Field | Type | Ghi chú |
|---:|---|---|---|
| 0 | `player_idx` | `u8` | `*((u8*)this + 14300)` (0 = 1P, 1 = 2P) |
| 1 | `timestop_sys_item_id` | `u32` | `this[3576]` (`77_173`) |
| 5 | `target_sys_item_id` | `u32` | `sub_C91CE0(this)` = `this[3617]` |

Sau khi gửi `C→S 722`, dialog tự đóng (`vtable+168(this, 3)`).

### `S→C 317` (`0x13D`, `sub_D68C90 case 317` → `sub_D84410` @ `0x00D84410`)

`CRecvPacket` vtable tại `0x017B0D18` (`+60 = sub_14ED6C0 ReadU8`, `+64 = sub_14ED750 ReadU16`, `+68 = sub_14ED7E0 ReadU32`, `+128 = sub_14EE150 ReadSystemTime = 8 * ReadU16`):

| Field | Type | Điều kiện | Ghi chú |
|---|---|---|---|
| `ok` | `u8` | luôn có | `1` = thành công, `0` = thất bại |
| `player_idx` | `u8` | luôn có | `0` hoặc `1` |
| `timestop_sys_item_id` | `u32` | luôn có | `77_173` (dùng tra tên `%1$s`) |
| `target_sys_item_id` | `u32` | luôn có | item mục tiêu (dùng tra tên `%2$s`) |
| `expire_systemtime` | `8 × u16` | `ok != 0` | `SYSTEMTIME` đọc qua 8 lệnh `ReadU16` (`[2100, 1, 0, 1, 0, 0, 0, 0]`) |
| `new_hours` | `u32` | `ok != 0` | `2_400_000` (vĩnh viễn, truyền vào `sub_11CB960`) |

- Khi `ok != 0` và `sub_11CFF80(player_idx, target_sys_item_id)` tồn tại với `*(item + 156) != 4`: client gọi `sub_11CB960(new_hours, st)` cập nhật hạn dùng in-memory thành vĩnh viễn và mở hộp thoại thông báo chuỗi `PeriodChange_Success`.
- Khi `ok == 0`: client mở hộp thoại thông báo chuỗi `PeriodChange_fail`.
- Server gửi kèm `S→C 224` (live bag snapshot) ngay sau `S→C 317 ok=1` để trừ `Ngưng thời gian` (`77_173`) và đồng bộ trạng thái vĩnh viễn ngay lập tức trong MyPage.

## 4. Chính sách F2P LANBoom

- **Bán miễn phí bằng Lucci** trong `TLShop` (`Ngưng thời gian` `77_173`, giá `3_000 Lucci`) để mọi người chơi đều có thể nâng cấp vật phẩm thuê có hạn lên **Vĩnh viễn** mà không cần Nexon Cash.
- **SQLite Atomic (`Store::f6_timestop_make_permanent_atomic`):**
  1. Kiểm tra và trừ `1` `Ngưng thời gian` (`kr-sysitem-77173` / `kr-item-77173` / `kr-item-1500474`).
  2. Tìm vật phẩm mục tiêu đang hoạt động có `expires_at IS NOT NULL AND expires_at > now` và `grant_kind != 'stackable'`.
  3. Cập nhật nguyên tử `grant_kind = 'permanent', expires_at = NULL, updated_at = now` cùng bản ghi nhật ký `economy_transactions`.
  4. Từ chối an toàn (`S→C 317 ok=0`, rollback) nếu hết `Ngưng thời gian`, không sở hữu vật phẩm, hoặc vật phẩm đã vĩnh viễn / tiêu hao.
