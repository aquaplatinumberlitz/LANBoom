# C4-PLAZA-ASSETS — audit tĩnh minimap Square01

**Kết luận:** KR 00967 có bản đồ `Square01`, theme và ảnh thu nhỏ của map,
nhưng các sprite giao diện minimap mà `CSquareStage` tra theo tên cố định
không có trong các pack gốc đã quét. Lỗi tại `0x112BCC4` là đọc vtable qua
con trỏ icon **của người chơi** rỗng (`this+0x67DC`, dword 6647). Các dword
6648 và 6649 là hai icon khác, không phải ô gây lỗi đã ghi.

## Nguồn và đường gọi

- **`kr_static/confirmed`:** [metadata và SHA-256](../evidence/content/c4-plaza-minimap-audit.json)
  pin `CA.exe` KR 00967 đóng gói, PE unpacked `kr-full.exe` trùng hash
  [CP406](../evidence/checkpoints/records/CP406.json) và 13 cặp `.idx/.idd`.
  Hai VA không có dữ liệu lệnh trên đĩa trong PE đóng gói. Các VA dưới đây
  thuộc PE unpacked, image base `0x400000`.
- Vtable `CSquareStage` ở `0x178BB08`, slot `+0xB0 → 0x11298C0`, gọi
  hàm khởi tạo minimap `0x112A0A0` tại `0x1129995`. Hàm tra sáu khóa qua
  `0x1219880 →` vtable bộ quản lý sprite `0x17903EC+0x0C → 0x12197A0`,
  rồi ghi thẳng kết quả. Bảng ánh xạ khóa sang đường dẫn nằm tại
  `0x88C0F7–0x88C22C` trong PE; đây là các tham chiếu sprite, không có
  đường dẫn XML cấu hình minimap trong chuỗi khởi tạo này.

| Dword / offset | Sprite `Square/` | Điểm ghi | Pack KR |
|---|---|---|---|
| 6644 / `0x67D0` | `SQ_MiniMap` | `0x112A0DB` | Vắng |
| 6645 / `0x67D4` | `SQ_MiniMapLine` | `0x112A0FB` | Vắng |
| 6646 / `0x67D8` | `SQ_MiniMapUserView` | `0x112A11B` | Vắng |
| 6647 / `0x67DC` | `SQ_MiniMapIconMy` | `0x112A13B` | Vắng |
| 6648 / `0x67E0` | `SQ_MiniMapIconCouple` | `0x112A15B` | Vắng |
| 6649 / `0x67E4` | `SQ_MiniMapIconObject` | `0x112A17B` | Vắng |

Widget `MiniMap` tham chiếu thêm `Square/SQ_BtMiniMap00` tại `0x112A1DF`;
cả biến thể `00` và `01` đều vắng theo tên entry. `FxMap` có
`Map/Square01`, `Etc/Square01_mm` và `Theme/Square`; ảnh thu nhỏ của map
khác với sáu sprite cố định. `LobbySquare01` cũng tồn tại nhưng thuộc đường
sảnh khác, không thay các khóa sprite của `CSquareStage`.

## Vì sao tắt cờ giúp lượt Wine qua được

- **`kr_static/confirmed`:** Reader S→C 495 ở `0x112EAB0` đọc
  `str map, str theme, u32 aux`. Nó gọi `0x112A920` với map và aux, rồi
  tra `Theme/` từ theme. Lệnh `0x112AAB8` đặt cờ hiện minimap
  `this+0x67CC = 1` sau nạp map, không kiểm kết quả tra sprite.
- Vtable stage slot `+0xC0 → 0x112B280` gọi hàm vẽ `0x112B6B0` tại
  `0x112B30D`. Cờ 1 cho phép đi vào nhánh vẽ ở `0x112B6F3`. Hàm
  chuyển 6649 vào bộ vẽ tại `0x112B746` và dùng 6648 cho nhánh icon
  cặp đôi tại `0x112BAB4`. Đường icon của mình đọc 6647 tại
  `0x112BCBE`, lấy vtable tại `0x112BCC4` và hỏi kích thước qua slot
  `+0x24/+0x28`. Không có kiểm tra null trước lần lấy vtable này.
- **`kr_runtime/confirmed`, lượt cũ:** `r45-c4-plaza-v8` ghi read-null
  đúng VA đó dù bản sao đã được chép các sprite `Square/` từ pack VN 116.
  Log và bản kê overlay có hash trong metadata. Bản nền `FxDesktop.idd`
  của overlay khác hash với pack được quét ở đây; lượt này không chứng minh
  bộ nạp KR đã mở và giải mã các entry được chép. `r45-c4-plaza-v17` của
  CP406 đổi giá trị ghi ở `0x112AAB8` thành 0, giữ nguyên tải map.
  Lượt đó đi qua được vì bỏ nhánh vẽ; kết quả không xác nhận minimap hoạt động.
- **`kr_static/confirmed` trong đường gọi đã kiểm:** 495 cung cấp ngữ cảnh
  map/theme, không đặt đường dẫn cho sáu slot. Trong trace v17, 638, 641
  và 647 đều theo chiều **C→S**, không phải ba phản hồi S→C thiếu dữ liệu.
  Không có bằng chứng cần đổi tên `Square01` hay thêm trường vào 495.
- **`unknown`:** Vì sao lookup vẫn trả null sau overlay VN: chưa chốt
  thứ tự tìm pack, định dạng sprite hoặc lỗi giải mã của bản sao đó.
  Thiếu entry trong bộ KR gốc là đã đo; chưa chứng minh chỉ cần thêm entry
  để khôi phục minimap trên Wine.

## Đề xuất cho bộ cài người mới

**`design`:** Giữ contract `kr-service`. Để ngăn lỗi trước khi khôi phục art,
launcher nên kiểm đúng build và chỉ cho hiện minimap khi các handle sprite
cần thiết khả dụng; nếu không xác minh được thì giữ minimap tắt trên bản
sao được quản lý, kể cả đường bật lại bằng nút. Chưa có kiểm nghiệm cho
biện pháp bảo vệ này ngoài lần tải map của CP406. Để mở lại mặc định, cần
nguồn sprite KR tương thích và có quyền dùng, rồi kiểm bộ nạp thực sự mở
các entry và trả handle khác null cho 6644–6649. Sau đó mới nghiệm thu
vẽ và bật/tắt trên client. Không dùng overlay VN cũ làm gói phát hành.

Tái lập phép đo tĩnh: chạy `python3 tools/kr_plaza_minimap_audit.py
--client CLIENT_00967 --unpacked-pe KR_FULL_EXE` với `pefile` và `capstone`.
Thêm `--write` để ghi JSON vào repo. Script chỉ đọc đầu vào và không cần
Wine; audit này không đóng việc kiểm writer 654.
