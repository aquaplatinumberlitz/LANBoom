# Pha C (`C2`, `C3`, `C5`): Wine `r44` — Solo, StageClear và CustomMap

Hồ sơ này đối chiếu mã đã hợp nhất tại `2fd8077d` với ba lượt chạy `CA.exe` KR `00967` trên Wine. [JSON r44](../evidence/content/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.json) lưu số đo và hash tệp nguồn.

## Contract và kiểm tự động

| PR | Thay đổi đã hợp nhất |
|---|---|
| `#1046` (`p473`, `e8b32b3a`) | Bật cấu hình `full-game` cho `self_host` và thêm thông báo server theo ngôn ngữ. |
| `#1047` (`p472`, `c894c6ff`) | Thêm nghiệp vụ túi đồ F4, sự kiện F6 và codec, kho lưu, bộ xử lý CustomMap F7. |
| `#1048` (`p470`, `0733e399`) | Thêm tiện ích phòng C2, tạo phòng theo chế độ đã chọn, Solo 1P và chuyển màn StageClear. |
| `#1049` (`p475`, `cabb7ce4`) | Bật C2/C3 và luật phòng Solo trong cấu hình gói `full-game`. |
| `#1050` (`p474`, `2ef2ca91`) | Nối các handler C1–C5 vào đường TLS trong game. |
| `#1051` (`p476a`, `e0ec32fb`) | Nối F7 `268` trong phòng chờ, sửa Plaza và phát `Play196` khi chuyển màn. |
| `#1052` (`p476b`, `40bd6902`) | Cho phép roster Solo một người khi xử lý bom, kim và báo cáo mạng sống. |
| `#1053` (`p476c`, `2fd8077d`) | Sửa roster, map/token `Play196`, trạng thái bom và đồng hồ ở màn hai. |

Bộ kiểm của `p472` (`c1_c5_deep_f4_f6_tests` trong brief, tệp `c1_c5_deep_f4_f6_f7_tests.rs` trong repo) kiểm tra CustomMap từ chối công bố khi thiếu bộ xác thực native. `c1_c5_ingame_tls_fullgame_tests` kiểm tra thư mời Guild, Plaza, vòng khứ hồi CustomMap và bắt đầu trận PvE một người qua TLS. `c2_c3_room_solo_stageclear_tests` kiểm tra mật khẩu, tùy chọn phòng, điều kiện Solo, hàng kết quả một người và các gói StageClear. Đây là bằng chứng cho hành vi của mã Rust.

## C3 — Solo một người

Lượt `r44a-c3-solo-1p-v6` chạy `MonWarsBBR` trong 70 giây với một client. Batch ghi `235` TCP frames, `268` normalized events, `status=ok`, `namespace_exit=0`, `scratch_removed=true`, `deleted_bytes=4627360906`. Capture ghi năm lần đặt bom và năm báo cáo đánh boss của người chơi duy nhất, sau đó là chuỗi kết quả `205 → 175 → 180 → 110`.

Đây là bằng chứng `kr_runtime/confirmed` cho điều kiện bắt đầu Solo 1P và vòng đời trận trên map boss đã đo. Không suy ra toàn bộ AI Bot, Tutorial hoặc mọi map PvE chưa chạy trong lượt này.

## C3 — StageClear hai màn

Lượt `r44b-c3-stageclear-v4` chạy hai client qua `MonWarsBBR -> MonGolem01` trong 105 giây. Batch ghi `336` TCP frames, `394` normalized events, `status=ok`, `namespace_exit=0`, `scratch_removed=true`, `deleted_bytes=4627362180`. Chuỗi quan sát là `205 -> 600/196 -> 147 -> 582/197 -> 196(12601,501)/198 -> 204/132 -> 127/19 -> 170/19 -> 175 -> 180 -> 110`.

Chuỗi này xác nhận chuyển màn và trở về phòng chờ sau khi cả đội hết mạng; dữ liệu trận ghi `complete/all_dead`. Đây là `kr_runtime/confirmed` cho hai màn đã nêu; không mở rộng kết luận sang toàn bộ StageClear catalog.

## C5 — F7 CustomMap và chat

Lượt `r44c-c5-live-f7-v2` chạy hai client trên `Tomb12` trong 35 giây. Batch ghi `159` TCP frames, `168` normalized events, `status=ok`, `namespace_exit=0`, `scratch_removed=true`, `deleted_bytes=4627355803`. F7 quan sát `4x C->S 268 -> 4x S->C 666`, với các tên `새로운맵`, `페스타`, `베스트`, `좋아요`, `내컴퓨터`, `검색`; tiếp theo là `C->S 18 -> 2x S->C 28`, rồi cả hai vào chơi `Tomb12`.

Đây là `kr_runtime/confirmed` cho các truy vấn danh sách CustomMap từ phòng chờ, chat và vào chơi `Tomb12`. Lượt này không chứng minh công bố map, chơi trên map tự tạo hoặc kết trận: dữ liệu trận ghi `cancelled/no_players`. Tên hiển thị là dữ liệu client KR; chính sách tương thích giữ các dịch vụ riêng của Nexon ngoài phạm vi.

## Provenance và giới hạn

Đối chiếu `batch-summary.json` và `cleanup.json` cho mỗi mã lượt; dùng `tcp-decoded.jsonl` và `service.log` để kiểm chuỗi gói và kết thúc phiên. Batch r44 không có trường `unexpected_disconnects`: không thấy ngắt bất ngờ trước khi về phòng ở r44a/r44b; r44c có lỗi transport khi các phiên kết thúc, chưa đủ dữ liệu để phân loại số ngắt bất ngờ. Các lượt đo không xác lập luật của server KR gốc.

## CP420 · Giới hạn bản S1 P535

Hai máy Wine VI trên gói thật chuyển được MonWarsBBR → MonGolem01.
Không suy HP từ cấu hình fallback: khi `stage_clear` hoạt động,
`room_io` ưu tiên `stage_maps` mặc định theo catalog. Đồng hồ ở 00:00
vẫn chấp nhận đòn dẫn tới đổi màn. Ở màn Golem còn quái nhìn thấy khi
hiện PERFECT cả đội; chưa nhận diện từng object nào quyết định thắng.
Xem [CP420](../evidence/checkpoints/records/CP420.json) và
[#1129](https://github.com/aquaplatinumberlitz/LANBoom/issues/1129).

## C3 — điều kiện kết thúc trên S1 ([CP421](../evidence/checkpoints/records/CP421.json))

**KR 00967, Wine VI.** MonWarsBBR và MonGolem01 đã có object trên map. Trao
quyền cho chủ phòng bằng 204, không thêm bản sao 203. Cả khi bắt đầu và
sau StageClear, chỉ nhận dạng trúng đã quan sát: chủ phòng gửi 129 với
`state_a=1, state_b=0`. Đây là báo cáo va chạm, không phải xác minh tia
nổ độc lập. Không chuyển tiếp 129 như gói cùng số chiều ngược lại.

**Lựa chọn server.** Mỗi báo cáo hợp lệ trên object 0 của MonWarsBBR trừ
một trong 10 HP. Trên MonGolem01, ghi nhận từng ID một lần và gửi 205 cho
hai bên khi hạ. Theo thứ tự FxMap, ID 4–21 quyết định thắng, 0–3 không bắt
buộc. Làm mới khi đổi màn hoặc trận. Đặt boom không tính trúng. Dùng hạn
121 giây từ khi arm (196 sau một giây, UI đếm 120); hết hạn khi chưa thắng
thì xử thua. Đòn quyết định trước hạn vẫn được chờ trả kết quả.

**Giới hạn.** Chưa xác nhận hết ID và thắng thật khi dọn sạch. Thanh máu
boss chưa giảm theo server, pha giận chưa xác nhận, FxMap ghi 300 giây.
Vị trí Golem khác nhau ở hai máy. Giữ phím đặt boom có thể làm kẹt boom
đến hết trận. Chưa suy ra luật máy chủ KR hoặc các map khác.
