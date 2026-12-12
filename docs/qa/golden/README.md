# Kho Golden Evidence — Crazy Arcade KR 00967 vs LANBoom

Kho dữ liệu tham chiếu độc lập do `agy` duy trì để hỗ trợ Codex chính làm runtime QA, phát hiện sai lệch ngữ nghĩa (Test Oracle Problem) và khóa hồi quy trên [boom-kr-server](../../../AGENTS.md).

## Phân biệt ba loại bằng chứng

1. **Golden Reference:** Hành vi và dữ liệu độc lập trích trực tiếp từ client gốc KR `00967` (`CA.exe`, `FxMap`, `fxstock0..3.ini`, `CharTE`, `EmoTE`, `Attr/BomberAttr`, `Pet/PetTable`) và nguồn lịch sử KR công khai (Cấp A–E). Không dùng kết quả do LANBoom tự sinh làm bằng chứng Golden Reference.
2. **Golden Baseline:** Hành vi LANBoom đã xác minh thực tế để chống hồi quy (`CP408`–`CP416`, PR `#1094`–`#1122`).
3. **LANBoom Policy:** Khác biệt do chủ dự án chủ động thiết kế khác bản gốc Nexon KR (ví dụ chế độ Unlock All `Lv. 585`, không nạp tiền thật, ẩn BoomPass/Điểm danh cũ, Web Admin 7 tab, scaling 2K/4K 4:3, System Tray).

## Cấu trúc kho

Chỉ mục tổng và SHA-256 nằm ở [`index.json`](index.json). Dữ liệu trích xuất thô và hộp thư bàn giao nóng cho Codex nằm ở thư mục cục bộ (gitignored) `local/golden-evidence/` (gồm `CODEX-INBOX.md`, `RESEARCH-STATE.md` và `reference-data/`).

| Tệp | Mức | Nội dung chính |
|---|---|---|
| [`game-modes.json`](game-modes.json) | P0-A | 18 nhóm mode đối chiếu `CA.exe@0x00EEF020` (`room_mode 0..51`) với `room_io.rs` & `room/f2_special.rs` |
| [`monsters.json`](monsters.json) | P0-B | Kiểm kê 368 map Monster, 30 loại quái và đối chiếu chi tiết 6 map Monster đang đóng gói |
| [`bosses.json`](bosses.json) | P0-B | 106 định nghĩa Boss thật từ XML `FxMap` (`HPMax`, `HPAnger`, `pos`, `playTime`) trên 35 họ |
| [`shop-items.json`](shop-items.json) | P0-C | Kiểm toán tự động toàn bộ 8.165 dòng `fxstock0..3.ini` (1.973 hiển thị) vs `CharTE` / `EmoTE` / `PetTable` |
| [`characters.json`](characters.json) | P0-D | Toàn bộ 67 dòng `FxContents:Attr/BomberAttr` (31 nhân vật người chơi + 36 lớp C) |
| [`equipment.json`](equipment.json) | P0-D | Các lớp trang bị, ô `512`, hạn thuê và projection sang máy khác (`216`/`217`/`218`/`18`/`10`) |
| [`maps.json`](maps.json) | P1 | 1.151 map KR `00967` vs 373 `FULL_GAME_MAPS` và phạm vi `F1-a` 214/214 |
| [`gameplay.json`](gameplay.json) | P1 | Nhịp bom `2900 ms`, kim/khiên/xe `F1-d`, chọn đội sớm (`CP415`) |
| [`economy.json`](economy.json) | P1 | Trần cấp thật `Lv. 585`, chính sách Unlock All, túi `20→40` trang, thuê/mua/tặng |
| [`ui.json`](ui.json) | P2 | Ẩn tính năng phụ thuộc Nexon cũ, đồng bộ sprite `N.VỤ CLAN`, lưu ID đăng nhập, scaling 2K & tray |

## Quy ước trạng thái

- `CONFIRMED`: Có đủ bằng chứng xác nhận trong phạm vi nêu rõ.
- `CANDIDATE`: Có cơ sở nhưng cần xác minh bổ sung trên runtime.
- `CONFLICT`: Các nguồn mâu thuẫn.
- `UNKNOWN`: Chưa xác định được.
- `LANBOOM_POLICY`: Khác biệt có chủ đích của LANBoom.

Xem quy trình tiếp quản QA tại `docs/qa/README.md` và bảng điều hành tại [`docs/PLAN.md`](../../PLAN.md#dashboard).
