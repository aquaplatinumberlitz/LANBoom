# Pha D: kiểm trực quan và tương thích chéo ngôn ngữ trên Wine (`r46`)

**Pha D (`D1..D3`) — ĐÃ HOÀN TẤT 100% trong phạm vi `p485b`.**
[Hồ sơ JSON](../evidence/content/r46-pha-d-cross-lang-vi-en-ko-wine.json)
pin bản dựng, capture, ảnh và kết quả từng lượt. D1 dùng
[`pha-d-l10n-pack-v3`](pha-d-d1-d2-l10n-pack-integration.md).

## Cách đo

`r46c-pha-d-vi-en-v6` và `r46d-pha-d-vi-ko-v4` dùng chung tám `.idd`,
`.idx` theo từng ngôn ngữ và font Gulim `949x`. Bản `vi/en` dùng dữ liệu
chuỗi, cấu hình và phim từ v3; bản `ko` dùng dữ liệu rời của nền Hàn.
Hai client chạy qua companion TLS và DB cục bộ trong LAN giả lập cô lập.
Server là release Linux khóa lockfile `f2f3-f4-probe-r48`, có nhận
`67` với body 2 byte trên luồng phụ Plaza.

Harness chỉ chép `CA.exe` từ bộ v3. SHA-256 của bản chép trước và sau mỗi
lượt đều khớp `TRIAL_EXE_PINS`. Đăng nhập tay, chờ hữu hạn và tắt minimap đã
có từ lúc dựng; harness không vá binary. Giới hạn minimap giữ theo
[CP406](../evidence/checkpoints/records/CP406.json). Lệnh phát lại và hash
harness nằm trong hồ sơ JSON. Lease được giữ khi chạy; game, prefix và scratch
đã xóa, tiến trình Wine được bảo vệ giữ nguyên.

## Kết quả mạng và vòng đấu

- Cả hai lượt bật `enable_b4_live_probe = true`. Mỗi client nhận
  `S→C 69` chứa đủ hai người chơi `[1, 2]`.
- Cả hai phía đi vào `Square01`: `649 → 647 → 67 (2 byte) → 648`,
  gửi di chuyển `653` và nhận `500`. Chat hai chiều `18 → 28 + 421`
  khớp nguyên văn câu Việt có dấu, Anh và Hàn ở các đầu nhận. Cả hai phía
  chủ động thoát Plaza qua `79/690/86 → 241 + 91`. Không có client tự về sảnh
  khi nạp Plaza hoặc ngắt kết nối bất thường.
- Whisper hai chiều `22 → 25` đến người nhận và echo lại cho người gửi.
  Client tạo/vào phòng qua `81 → 86` và `82 → 87`; `91` chứa tiêu đề phòng
  Việt có dấu. Hai ván `Tomb12` kết thúc `complete/elimination`, cả hai người
  vẫn `present`; client nhận `175`, xử lý `180/110` và trở về phòng.

## Soi trực quan

Pillow mở PNG gốc và cắt vùng bảng kết quả để soi ở tỷ lệ 4×. Hai ảnh
liên tiếp của `r46c` hiện đúng **`THUA!!`** ở `vi` và **`LOSE!!`** ở `en`,
không dính `HÒA` hoặc `DR`. Ảnh `r46d` xác nhận cùng dòng `THUA!!`
và dòng `LOSE!!` của bản `ko`. Không thấy chữ tràn hoặc rác biên ở các ô
đã soi. Kiểm tĩnh sau khi đóng pack xác nhận giữ bảng frame và biên alpha
trong suốt của các ô vẽ lại.

Các lượt `r46a/r46b` trước đó giữ vai trò đối chứng. Bản cũ hiển thị
`THUA! HÒA` hoặc `LOSE! DR`, và khi bật B4 thì luồng phụ bị đóng sau
`67`. Hai lượt tắt B4 đi hết Plaza và trận. Hồ sơ JSON lưu riêng các đầu
vào, bản vá scratch và raw của đối chứng.

Kết luận áp dụng cho bộ v3 trên Wine và các thao tác đã đo. Bang hội, thư
`쪽지`, nghiệm thu lại trên Windows 10/11 và Internet thật nằm ngoài lượt này.
