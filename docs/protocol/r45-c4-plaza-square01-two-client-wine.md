# Pha C (`C4`): Wine `r45` — Plaza `Square01`, xã hội và trận kế tiếp

Tài liệu này ghi bằng chứng `kr_runtime` cho hai client KR `00967` chạy Wine qua Plaza `Square01`, sau `#1045` (`p471`), `#1050` (`p474`), `#1051` (`p476a`) và `#1053` (`p476c`, [CP406](../evidence/checkpoints/records/CP406.json)). JSON chi tiết ở [evidence r45](../evidence/content/r45-c4-plaza-square01-two-client-wine.json).

## Lượt Wine

`r45-c4-plaza-v17` chạy 35 giây, mở Plaza bằng `!square`, theo dõi hai client, rồi tạo và hoàn tất `Tomb12`. Batch ghi `339` TCP frames, `339` normalized events, `status=ok`, `unexpected_disconnects=0`, `namespace_exit=0`, `scratch_removed=true` và `deleted_bytes=4627361412`.

Chuỗi vào Plaza là `535 -> 6 -> 103(20) -> 649/647/495/496/503/648/498`, sau đó `653 -> 500` đồng bộ vị trí (`54× C→S 653` và `9× S→C 500` sau khi bỏ cập nhật trùng), một lượt chat qua `C→S 18` với `S→C 28` và `S→C 421` gửi đến cả hai client, rồi `79/690/499/103(11) -> 86 -> 241 + 91`. Cả hai client trở về sảnh và vào trận `Tomb12`; trận kết thúc bằng loại trừ với cả hai người chơi còn hiện diện.

Đây là `kr_runtime/confirmed` cho vào, di chuyển, chat, rời Plaza và nối lại vòng đấu. Từ lượt này không quan sát được `654`; vì vậy không nâng kết luận về vai trò writer `654` hoặc thứ tự server gốc phát các gói.

## Phạm vi xã hội và kiểm mã

`#1045` (`fcddb21f`) thêm codec và router Plaza, Guild, Couple, Friends và Notes. `#1050` (`2ef2ca91`) nối các handler vào đường TLS trong game. `#1051` (`e0ec32fb`) sửa shortcut `!square`, map `Square01` và cổng. `#1053` (`2fd8077d`) bổ sung relay `653`, đường về sảnh và checkpoint CP406.

`c4_plaza_guild_couple_tests` kiểm cấp slot Plaza, codec actor/chuyển động và subtype chat Guild. `c1_c5_ingame_tls_fullgame_tests` kiểm thư mời Guild, chuyển động và trở về sảnh qua TLS. Kiểm tại `f5_choco_bridge.rs` bao phủ quyền gửi lời mời kết bạn và phát thư offline đúng người nhận. `p471` thêm router Couple; hai bộ kiểm nêu trên không xác nhận vòng đời Couple. Lượt Wine r45 chỉ xác nhận Plaza và trận kế tiếp.

SHA-256 bundle `f2f3-f4-probe-r47c`:

* `kr-service`: `2fb457cef1fb905ca521a4d35c514d340985bafed60e99bf849f7aa6d80cc286`
* `kr-admin`: `6a74b566aa5b33a326e212918572a1031b5269fcfc6ed9ff17606dc4550a1bb9`
* `kr-prelogin`: `b31d94a58a1f70d8b31dcee7545df64a2e8a3b6b5cb4aa32f29142757805cb4d`
* `kr-launch-identity`: `dab3690848740c802c498e728fe256ea98f5dc01aa40028c020d7e885cd26273`

## Giới hạn

Bản sao Wine tắt minimap do lỗi đọc con trỏ null tại `0x112BCC4`. Theo CP406, `C4-PLAZA-ASSETS` vẫn theo dõi dữ liệu minimap của bản `00967` và điều kiện gọi writer `654`. LAN giả lập và Wine là môi trường được chấp nhận; không suy ra Internet thật hoặc thẩm quyền server KR gốc.
