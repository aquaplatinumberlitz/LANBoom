# Chạy lô QA LANBoom

Đọc [quy trình chuẩn](README.md) trước. Chạy từ gốc worktree. Đầu ra ở
`local/runs/<run>` của **checkout chính**, kể cả khi chạy từ worktree.

```bash
python3 -m unittest discover -s tools -p test_run_qa.py
python3 tools/run_qa.py T1 --run build-a --server "$QA_SERVER"
unshare -Urn python3 tools/run_qa.py T2 --run shop-a --server "$QA_SERVER" --fixture "$QA_FIXTURE" --case RC3-18 --case RC3-19b --case BAG-OPEN
unshare -Urn python3 tools/run_qa.py T2 --run shop-a --server "$QA_SERVER" --fixture "$QA_FIXTURE" --case RC3-18 --case RC3-19b --case BAG-OPEN --resume
python3 tools/run_qa.py T3 --run candidate-plan --plan
```

- T1: Rust theo ca (`kr-service`, `kr-wire`, `kr-tunnel`), linter và dữ liệu KR 00967. Chỉ chấp nhận
  test Rust khớp và đạt. `QA_SERVER` là đường dẫn tuyệt đối tới BoomServer-Linux.tar.gz;
  chỉ định **thư mục client** chứa `fxstock0.ini`–`fxstock3.ini` bằng `--kr` khi cần;
  không truyền archive vào tùy chọn này. Geometry chỉ kiểm mã duy nhất,
  hash manifest, kích thước và số điểm sinh; stock bỏ qua tên dịch. Không chứng minh sprite.
- T2: bắt buộc quét gói, rồi chọn `--lane A|B|C` hoặc nhiều `--case`.
  T3 dùng toàn bộ danh sách, không lọc; `--plan` chỉ lập đề. Dùng đúng tham số đầu vào
  của lượt thật khi lập đề để chạy tiếp với `--resume`. Trần mỗi lượt 180/900/3600 giây,
  có thể rút bằng `--seconds`. Chạy nền lô dài theo quy ước máy. Không mở hai lô Wine.
- `qa_report.json` lưu từng lượt, `qa_summary.md` chỉ tới bằng chứng và ca tiếp theo,
  `coverage.json` phân biệt dữ liệu, hình, hành vi. `proof_sheet.png` chỉ lấy tối đa
  48 ảnh cuối theo thứ tự đường dẫn; đọc ảnh gốc trong từng ca. `plan.json` liệt kê ca
  và tổ hợp **dự kiến**, không phải thành tích. `PAIRWISE-BROWSE` thực chạy cặp thứ tự,
  tab Shop và túi; `SMART-MONKEY` đi tối đa 8 bước chỉ đọc, phát lại bằng `--seed`.
  Các ca đọc lại ảnh hóa đơn, HUD và dấu người chơi chỉ chấm hiển thị. Lấy bằng chứng
  đăng nhập, mua bán và thi đấu từ ca chạy client. Trong `maps`, `map-first` và
  `map-early` chỉ chấm chọn và xem trước Pen/Seal, không chấm kết quả trận.
- `F6-12` (T2, S1 thường, VI) dùng DB thử schema 19. Đặt hồ sơ A ở 85 điểm,
  mã hạng cũ 1, chưa cấp vé, chưa có giao dịch cấp vé đầu tiên. Sau login phải có
  đúng một vé và server phải sửa mã thành 3. Thêm refs `bot_host` (nút Start)
  và `festa_ready` (ô bot sẵn sàng). Chạy riêng với `--case F6-12`; máy thử có
  `local/runs/qa1220-f6-stage/fixture2.json`. Kiểm hai luồng host/bot,
  một trận thật, hạng 3→4, +1 vé và trạng thái sau relogin trong `festa.json`.
  Đọc ảnh trước/sau và mở lại: cấp 8→7, mốc 100→250. Không tính là hai người thật,
  không suy PASS bình chọn hoặc toàn bộ bản đồ.
- `CUSTOM-MAP` dùng recipe chung `tools/qa/custom_map.py`. Trên Wine/Xvfb phải
  đặt `KR_HEADLESS_NO_CEF=1` để danh sách New/Best không tạo thumbnail `libcef`
  rồi làm `CA.exe` crash; tab MÁY TÍNH và Load vẫn chạy native. Lệnh mẫu:
  `KR_HEADLESS_NO_CEF=1 unshare -Urn python3 tools/run_qa.py T2 --run custom-map-rN --case CUSTOM-MAP ...`.
  Đây chỉ là giới hạn môi trường, không làm rỗng danh sách trên build phát hành.
  Mỗi lượt Wine còn giữ `rust-events.jsonl` thô để phân tích `start_rejection`,
  `map_rejection` và các packet lifecycle ngoài projection ngắn.
- Tiếp tục với cùng HEAD, diff, công cụ, gói, ảnh, fixture, seed và danh sách ca;
  bỏ qua PASS, FLAKY và FAIL đã ghi. Muốn thử lại FAIL thì thêm `--retry-failed`.
  PASS sau FAIL là FLAKY. Có `pending`: kiểm biên nhận, ảnh, số dư và túi trước,
  ghi kết luận rồi lưu cờ sang tên khác. Không phát lại giao dịch vào DB người chơi.
  Đổi đầu vào thì mở run mới chỉ chạy phần ảnh hưởng. Mã ra 0 chỉ nói lô được chọn
  đạt hoặc tạo đề thành công; không có quyền tự phát hành.


## Dữ liệu thử cục bộ

Trong `catalog.json`, `relay_queue_messages` là sức chứa theo mẫu cấu hình
của archive, không phải số gói đã giao. Các ca Hợp sức kiểm map cần dùng
trước khi mở Wine, kể cả MonGolem01 sau MonWarsBBR. Thiếu map là BLOCKED
cho đúng ca phụ thuộc, không suy lỗi gameplay từ một gói rút gọn.

T2 `--case GE-BUG-012` dùng `bomb562.json` trên S1 thường (như monster456,
túi thử chỉ có một món 4100342 và một món 5310033 không hết hạn, không
trang bị sẵn). Cần NumPy, codec i16 dùng khi đóng gói và CharTE gốc ở
`--kr`. Mỗi mẫu: gắn → đặt tại vị trí xuất phát MonGolem01 → về sảnh →
Nhân vật → Bom nước → tháo. Kiểm DB sau từng lần và đối chiếu icon KR.
Trong trận, so cả hai mẫu trong cùng vùng ảnh: điểm mẫu đúng >0,25 và
mẫu kia <0,10, vì ảnh động bị che một phần. Xem `icons.json` và ảnh
`placed` nếu không phân biệt được. Không tính là mua được hàng ẩn.

Linux, Python 3.12+, Pillow có XCB, Xvfb, xdotool, iproute2, user/network namespaces,
Cargo theo pin repo. Một worker, loopback riêng, một DB sao lưu bằng SQLite, hai
prefix và màn hình khi cần. Không trỏ đến DB vận hành. `QA_FIXTURE` là JSON riêng
quyền 0600, đường dẫn tuyệt đối, không commit hoặc in ra console:

- `player`: LANBoom-Linux.tar.gz cùng đợt; `db`: SQLite thử đã đóng sạch;
  `accounts`: A và B mỗi bên là mảng [ID, mật khẩu] chỉ chữ/số ASCII;
  `players`: hai player_id tương ứng. `awards`: [[30,30],[100,100]] cho A thua,
  B thắng Forest07, mỗi hàng [EXP, vàng]. `purchase`: sku kr-item-1602075, price 9900.
- `refs`: tệp JSON mỗi tên mốc → [ảnh chuẩn tuyệt đối, [trái,trên,phải,dưới]
  trên khung 800×600, ngưỡng sai khác RGB trung bình]. Đối chiếu mẫu số cố định,
  không nhận diện số bất kỳ. Giữ nguồn ảnh và hash. Không lấy chính ảnh cần chấm
  làm đáp án. Nếu khác mẫu phải kiểm tra UI, vị trí và trạng thái thật trước khi quy lỗi.
- Máy dự án: `local/runs/qa-fixtures/rc5-s1-base.json` và `rc5-all-base.json`
  dùng gói thử nội bộ `qa-rewards-1115/linux` (tên fixture không phải số phiên bản).
  Có các cặp tương ứng rc2/rc3/rc4. Tạo fixture mới khi đổi gói; không sửa dữ liệu
  cũ trong khi chạy. Tách lô `unlock: true` cho RC3-1/4/5/8/9/10/14 và RC2-PET.
  S1 thường cần A chưa có boom 1602075, B chưa có 1602076 và offline khi nhận,
  A đủ Xu. Huy hiệu cần 1600033 + 1601029/30 đang đeo. Dùng DB sạch trước ca độc lập.
- B/C chạy thẳng kr-prelogin. Các thao tác chưa có recipe, máy
  ảo Windows, Internet thật và chấm cảm quan vẫn cần nghiệm thu riêng. Các mục
  đó không thể xanh nhờ chạy test server, T3 chỉ là sổ kiểm và bộ chạy các ca có sẵn.
  Không suy từ nhãn PASS của một lô sang toàn bộ Open Beta.

## Shop · biên số dư và sức chứa

S1 VI thường, mua boom 1602075 (9.900 Xu), mỗi lượt một bản sao DB chưa có món.
Chạy riêng hai lần `--case SHOP-FULL`: `short433.json` (9.899 Xu, còn ô) và
`full433.json` (đủ tiền, mở túi trước để xác nhận trạng thái 160 ô đã dùng).
Giữ số dư khớp sổ giao dịch khi tạo dữ liệu thử. Sau xác nhận, kiểm vùng chữ
`short_cash` hoặc `bag_full` theo ảnh 015-A-low-3 của short427 và 022-A-low-3
của bag426. Đóng hoặc hủy, về sảnh, không có 506 và không đổi ví hay đồ.
Chạy đối chứng `exact428.json` (9.900 Xu) với `--case RC3-18 --case BOOM-EQUIP`.
Hai lượt từ chối tính một ID; không suy đã kiểm đường từ chối phía server.

## Trang cá nhân · VI 800×600

- S1 thường, `dialog76-fix.json` + `regions76.json` trong `local/runs/qa-fixtures/`.
  Mỗi lượt dùng bản sao của `visual65.sqlite3`: 1600033 và 1600040 ở hai ô
  đầu, Bunny đang đeo và Bé Bỏng ở ô Pet trái trên. Theo thứ tự:
  `--case RC3-12-13a-19a --case RC3-16-17 --case SHOP-SELL`.
  Trên gói có «Tặng cho», dùng `dialog408.json` + `regions408.json`;
  thay riêng ảnh chuẩn `recipient_label`, giữ ROI và ngưỡng. Mẫu cũ
  `qa1123-vnow69/CHOICE56/1/029-A-gift_form.png` cũng lấn ô nhập.
  Trước khi gõ chữ, kiểm hai khe màu giữa nhãn và ô trắng ở x=309–310
  và 394–395. Trên mỗi cột 16 px, chênh từng kênh tối đa 30. Phép này
  độc lập với so chữ. Đọc `gift-labels.png` và `visual.json` nếu lệch.
  Mở quà không gửi, hủy trước khi điền mật khẩu. Phải vào Shop trước khi
  bán để client có danh mục; xác nhận **ba dòng** rồi mới chọn, vì dòng 2
  có thể là Xóa. Hủy xóa khi mật khẩu còn trống. Bán thử: hủy một lần,
  xác nhận một lần, đối chiếu sự kiện 529, +20.000 Vàng, kho, trang bị và
  đăng nhập lại. Chỉ kiểm số tiền trong biên nhận và DB, chưa chấm tên
  trong thông báo. Chọn thêm SHOP-SELL-NAME để chấm riêng dòng tên.
  Ca này tự chọn SHOP-SELL, dùng lại ảnh xác nhận cuối và ảnh sau bán:
  ở 800×600 VI, so tên Huy hiệu sau “Bán” với cùng tên sau “Đã bán”.
  Không bán lại nếu giao dịch đã PASS; thiếu ảnh là BLOCKED. Đối chứng
  âm: qa1123-visual171, 067-A-sell_prompt và 068-A-sell_result.
  Vùng ảnh Nón lấy bảy ô R37 (CP412); hai boom từ ảnh
  `qa1123-vnow69` là mẫu hồi quy, không phải đối chứng toàn Shop KR.
  Tooltip Pet010 so với ảnh đã đọc từ `qa1123-new75`; thiếu tooltip vẫn
  kiểm hình Shop. Ảnh cũ theo RC dùng `icons76-rc3.json`, `icons76-rc4.json`
  cho điểm nhận diện tab; không thay các vùng chuẩn chấm icon.
- S1 thường, Vật phẩm → Ô đồ: `bg243.json` (BAG-BACKDROP, 1600140 trong túi),
  `bg244.json` (BAG-BACKDROP-OLD, cùng món kẹt ở 219), `siblings248.json`
  (BAG-DECOR-SET, bốn món trong túi). Dùng `bg243-refs.json` từ
  `qa1123-field239`. Gắn Hàng rào gỗ, Thần hộ mệnh, Nền, Lá phong;
  tháo theo thứ tự 226, 223, 225, 220. So từng ô, tiêu đề, túi,
  sự kiện 512 và trạng thái DB sau mỗi lần đóng. Hình hộp quà là mốc
  vị trí, không xác nhận đúng sprite KR, mở bán hoặc hiệu ứng ở phòng.
- Unlock All, `switch281.json` + `refs278.json`: PROFILE-DECOR-SWITCH,
  bốn ô đã gắn và 217/218 còn nguyên. Đổi sang nhân vật 8 trước,
  kiểm không mất món nào. Tháo một ô, đổi nhân vật rồi đóng, kiểm DB và mở
  lại để gắn lại. Lặp từng ô, kiểm số dư và toàn bộ đồ còn lại. Đối chứng
  `qa1123-red281`: xem ảnh, 512 và `wrong-decor.json` lúc đóng.
- Unlock All, `reverse87.json`: PROFILE-REMOVE. Mở hồ sơ với 1600033 và
  1600040 đang đeo, tháo lần lượt 218, 217, cả hai (gắn lại giữa các lượt).
  Mỗi lượt chọn nhân vật 8 **sau khi tháo**, đợi xử lý 512, so SQLite và
  ảnh khi mở lại. Dùng chung phiên với RC3-10, RC3-9 và PROFILE-218.
  Xóa/bán ở S1 thường cần đăng nhập lại: chờ companion cũ nhả cổng như
  launcher. Xem `logout.log` và log khởi động nếu lỗi trước khi vào game.
- Unlock All, `off81.json`: PROFILE-SWITCH, dùng bản sao dữ liệu của
  `now-picker56-63-77.json` nhưng 1600040 ban đầu trong túi thay vì đeo ở
  218. Đổi sang nhân vật 8, gắn +15 trước khi đóng, kiểm SQLite lúc đóng
  và khi mở lại cùng với hình 217/218, tháo và mở lại. Ảnh đúng mà DB
  sai vẫn là FAIL (đối chứng `qa1123-try83-pick`).
- Unlock All, `now-picker56-63.json`: RC3-10 mở Chọn nhân vật từ Trang cá nhân,
  chọn 8–11, bấm Xác nhận và mở lại sau từng lần. So banner, dấu chọn và tên
  không kèm số ngày với ảnh đã đọc thủ công (`qa1123-rc4diag56` cho banner,
  `qa1123-char61-pick` cho tên). RC3-9 kiểm tooltip Tất cả (26/26) ngay tại
  đây. Không suy ra lưu nhân vật mặc định khi tạo phòng. PROFILE-218 tháo
  và gắn lại 1600040, kiểm ô 217, ô 218 và DB sau mỗi lượt đóng.
- Unlock All, `clean63.json`: BAG-EMPTY trước khi mua, RC3-10, RC3-9. So lưới 8 ô
  với ảnh `p535-unlock-bag/patched/screens/03_empty_items.png`, cấp 585
  và kho SQLite rỗng. Không dùng fixture có đồ sẵn cho BAG-EMPTY.
  RC3-1 dùng hai vùng đối chứng có nút ở `qa1123-rc3/RC3-1`, vì
  Chợ ma thuật và Nhiệm vụ clan hiện dùng cùng vị trí.
- S1 thường, `rent63.json`: RC3-7 dùng hai món 1602075 thuê và 1602076
  vĩnh viễn. `rental_53h: true` đặt lại hạn 53 giờ trong bản sao DB tạm
  trước khi chạy server. So dòng 2 ngày 5 giờ và phần tên không có dòng
  thời hạn với mẫu đã đọc từ `qa1123-rent58` và `qa1123-rent61`.
  Chưa kiểm đồng hồ giảm khi giữ mở túi. Kiểm tra đổi gói và hash khi chạy lại.

- PET-SWAP, `pet65.json`: `permanent_pet: true` dịch ROI tên Bé Bông
  xuống 28 px khi không còn dòng thời hạn. Vẫn dùng ảnh cũ và cùng ngưỡng;
  không xác nhận mô tả kỹ năng từ tên.

## Làn A · Linux đóng gói

`MODAL-HOVER` chạy với cùng fixture desktop VI 1456×819. Mở Tạo tài khoản,
Cài đặt và Hướng dẫn từ launcher thật. Mỗi hộp rê vào/ra nút Đóng hai lượt,
lấy 5 ảnh mỗi lần, kiểm màu nút ở ảnh cuối để tránh PASS khi chuột trượt.
`hover.json` ghi [trỏ vào, số pixel thay đổi ngoài nút, chênh màu trung bình
trên nút]. Chỉ so tiêu đề và nền ở mép trên, tránh con trỏ nhập liệu.
Trên 80 pixel lệch từ 12 mức sáng là FAIL; không xác nhận được đổi màu
nút thì BLOCKED. Không chứng minh không có nhấp nháy giữa hai ảnh, không
tính đăng nhập hoặc tạo tài khoản. Đóng bằng Escape và chờ nút Chơi.


Làn này dùng mẫu VI và chọn `LC_MESSAGES=vi_VN.UTF-8` cho tiến trình
con (không đổi locale máy chủ). Không tính là kiểm EN/KO. Dùng Fluxbox trên PATH, wmctrl, xwininfo, dbus-run-session, python-dbus và
PyGObject. Chạy bus riêng **bên trong** namespace mạng trống. Không dùng bus
desktop thật. Tại máy QA có Fluxbox trong `local/runs/qa-boom-1101/flux/usr/bin`.
`QA_DESK`: bản sao `local/runs/qa-fixtures/rc5-back41.json` với gói LANBoom
cần thử, S1 thường cùng bản ở `QA_SERVER`. Tên hiển thị phải khác ID tài khoản A.

```bash
unshare -Urn dbus-run-session -- python3 tools/run_qa.py T2 --run desk-a --server "$QA_SERVER" --fixture "$QA_DESK" --case S1-INVITE --case RC3-3 --case RC2-GUEST --case RC3-2a --case RC3-6 --case O1-20 --case HEARTBEAT-10 --case RC2-EXIT --case TRAY-SERVER --case LOBBY-RELOGIN --case S1-STOP
```

- S1-INVITE kiểm nút Chơi sáng ngay lần mở đầu. Mã mời lấy từ S1 thử chạy bằng GUI, truyền trực tiếp vào launcher. Giao diện
  dùng mốc ảnh kích thước gốc `server_start/online/confirm`, `play_ready`,
  `game_error` (hai vị trí cách nhau 24 px). Game dùng ảnh 800×600 như B/C,
  thêm `account_name`, `login_saved`, `back_prompt` và `attendance_missing`. Đối chiếu mốc trước khi quy lỗi gói cũ.
- RC3-3 và RC2-GUEST dùng chung một chuỗi Guest 1P → Shop → phòng → thoát
  → Account; chỉ một lần quan sát. RC3-6 đọc LastSelectedId00 và chỉ gõ mật khẩu.
  RC3-2a bấm mũi tên Back ở góc trái dưới, kiểm hộp xác nhận rồi bấm Đồng ý.
  Nút đỏ dùng để thoát. LOBBY-RELOGIN kiểm nút xanh, bấm Chơi thủ công;
  không khẳng định tự chuyển về màn hình đăng nhập.
  RC2-EXIT bấm Thoát trước khi đăng nhập. O1-20 đo nhịp rồi vào Shop.
- TRAY-SERVER kiểm mock SNI, X11, danh sách cửa sổ Fluxbox và hủy đóng.
  HEARTBEAT-10 phải chạy trước S1-STOP. Chỉ dừng tiến trình LANBoom thử 11,5
  giây sau khi vào Shop rồi về sảnh, không dừng game, companion hay S1. Phải có
  mã 10 mới trong CALog, `stop_requested reason=heartbeat`, companion mã 0,
  launcher hiện lỗi. Bấm Thử lại rồi Chơi, đăng nhập, mở lại Shop và thoát sạch.
  S1-STOP chạy cuối làn: tắt S1 thật khi ở sảnh, đòi launcher báo lỗi,
  timeout trên TLS, companion mã 1 và không có heartbeat expiry.
  Không suy sang Windows, Internet hay kết nối lại. Xem `actions.jsonl`, ảnh,
  `events.json`, `prelogin-*.log` từng ca, giữ riêng dữ liệu tài khoản và log.

## Xóa vật phẩm và kiểm lại sau đăng nhập

Với S1 thường, dùng `local/runs/qa-fixtures/rc5-cycle-base.json` trên máy thử.
Chọn `--case RC3-18 --case BOOM-EQUIP --case RC3-13b --case RC3-19b` để mua, gắn/tháo, hủy xóa,
xóa, đăng nhập lại rồi tặng món khác cho B đang offline. Chọn riêng RC3-13b
thì runner mua trước nếu chưa có. Cần đúng một boom vĩnh viễn 1602075 trên trang đầu,
ảnh `delete_menu`, `delete_prompt`, `delete_password`, `empty_boom` và `exit`.

Đối chiếu túi và toàn bộ số dư trước/sau hủy. Yêu cầu đúng một biên nhận 508 cho
153198, mất đúng một dòng, không hoàn tiền. Nút Đăng nhập lại kết thúc CA.exe;
chạy lại client với cùng prefix, server và DB, kiểm ảnh ô trống cùng dữ liệu sau
đăng nhập. Đây là kiểm S1 qua kr-prelogin, không thay ca khôi phục launcher.

## Zombie04 và Gumiho01: loại người, hết giờ, lây

T2 S1 VI với `--fixture <local/runs/qa-fixtures/qa1127-alt.json> --case ROLE-RESULT --case GE-BUG-003`.
Một cặp 1P cấp 1, B chủ phòng đội xanh ghế 0, A khách đỏ ghế 1. Mỗi ca tạo
phòng mới. Cả hai phải thấy cùng một chân dung vai đặc biệt; không suy ra từ ghế.
Trong cùng phòng không chọn lại người cũ ngay. Ghi từng trận: ảnh kết quả và
thưởng cả hai, `history-*.json` (lý do, giờ, hai ghế), `round-*.json` (cấp, số
dư, EXP và vàng đúng người, hai biên nhận cùng mã trận).

* ROLE-RESULT: mỗi map hai ván. Chỉ người thường đặt boom (118), đứng yên,
  bị loại. Đổi vai và kiểm lại chiều ngược.
* GE-BUG-003 tự chọn ROLE-TIMEOUT: trên mỗi map cả hai đứng yên, kiểm người
  thường thắng khi hết giờ, không ai rời trận. Hai ca chỉ đọc ảnh của lần
  ROLE-TIMEOUT đã đạt: ZOMBIE-CLOCK đọc bốn ô số vàng 10×8 tại y=79,
  x=712/726/744/758, yêu cầu đầu trận 80–90, giảm 9–20, khi hiện kết quả
  còn 0–3 giây và hai bên lệch tối đa 2 giây. ROLE-MARKER kiểm mũi tên
  tại điểm sinh hai lần. Ảnh thiếu, chữ số lạ hay mũi tên chập chờn: BLOCKED.
  Đối chứng lưu sẵn: qa1145-end sai giờ, qa1127-clock mất mũi tên.
* Sau đó GE-BUG-003 chơi thêm hai ván. Đứng riêng khoảng 10 giây, gặp
  trên đường trên Gumiho01 hoặc mở lối bằng boom trên Zombie04. Kiểm đúng
  một 236/0 hoặc 182/0 từ client; mỗi bên nhận 357 hoặc 212 hai lần trước
  175, vai khởi đầu thắng. Kiểm ảnh nếu đi hụt; không gán lỗi game chỉ vì
  không chạm được. Chưa chứng minh 3–8 ghế, hồi phục hay hoạt ảnh đầy đủ.

Mẫu VI 800×600 trong `qa1127-alt` kế thừa `ui43-qa1143-room`. Vùng chân dung
(668,146,698,173) ở ghế 1, dịch y −43 cho ghế 0: ảnh 041-B-idle (Zombie04)
và 022-B-idle (Gumiho01) từ qa1127-both, ngưỡng 24. Tiêu đề bảng kết quả
(389,119,496,138) từ qa1127-contact/026-A-after, ngưỡng 20.

Mẫu ảnh VI: `room` lấy thanh lọc nhân vật (486,214,738,255), tránh nút thay đổi theo
map. `role_bottom` lấy danh sách (340,324,479,428) trên ảnh 009 của qa1127-fixed,
bỏ vùng con trỏ và dòng chọn. `award_A` dành cho người thua, `award_B` người thắng.
Khi chủ phòng thua, bảng vẫn xếp theo ghế: dùng thêm `reverse_A_loss/win` và
`reverse_B_loss/win` từ ảnh đã kiểm thủ công 027, 028 của lượt riêng qa1127-fixed.
EXP cá nhân tính theo cấp trước trận. Cấp 1: 30/400 = 7,5%, 100/400 = 25%.
Cấp 2: 30/600 = 5%, 100/600 hiển thị 16,6%. Dùng `award_A_xp_lv2` từ ảnh
055-B-rank của qa1127-fixed và `award_B_xp_lv2` từ 047-A-g2rank của qa1123-modes
(chỉ vùng XP; lượt cũ sai bên thắng). Cấp khác thiếu mẫu phải ghi BLOCKED.
Không đổi mẫu sau khi bắt đầu lượt. Hash ảnh nằm trong báo cáo.

## GEAR-PEER · Tách Huy hiệu và tăng cấp

T2 VI, S1 thường, `peer529.json`, hai máy cấp 1, B không đeo 217/218.
A đeo 1600033 và 1600040 → chỉ +15 → tháo cả hai → chỉ Huy hiệu → khôi phục.
Mỗi bước mở lại phòng, so toàn bộ DB và ghi bốn khung mỗi phía.
Không dùng Unlock All: trần 585 làm phép đối chứng +15 mất ý nghĩa.

Ở ảnh 800×600 so huy chương A và B (16×14, x=99/205, y=154). Hai hình
phải trùng khi không tăng cấp; khi có +15 cần ít nhất 50 điểm khác trên
30 đơn vị một kênh. Ảnh thử `qa1129-peer529` cho 71 trên cả hai máy.
`room-gear.json` ghi số điểm ổn định và thay đổi trên ô A cho từng cặp
liên tiếp, kể cả khôi phục → đầu. Thiếu mẫu độc lập của Huy hiệu thì
giữ BLOCKED, không coi thay đổi do +15 là hiệu ứng 217.

## Đồng bộ Golem và thanh máu MonWarsBBR

T2 S1 thường VI 800×600 với `monster456.json`, hai người không gắn boom,
`--case GOLEM-SYNC --case BOSS-GAUGE --case BOSS-CLOCK`. Hai ca HUD cùng chọn BOSS-GOLEM, đọc
ảnh gốc và sự kiện từ lượt đó kể cả khi phần Golem sau chuyển màn bị lỗi.
Không thay được bài thắng/thua trọn trận. Không ghép số liệu từ các gói chẩn đoán.

* PEN-ROSTER, SEAL-ROSTER, TURTLE-ROSTER, SNOW-ROSTER: S1, hai
  máy, cùng fixture với GOLEM-WIN. Chọn map từ danh sách hợp sức, đợi
  đúng khung và xác nhận tên trong log. Đối chiếu số 204 mỗi bên với
  `kr_start_objects` của [bảng KR](golden/monsters.json), không chấp nhận
  203 thêm ngoài map. Chụp bốn cặp ảnh, kiểm HUD, thoát về sảnh. Kết quả
  chỉ dành cho khởi tạo: chưa kiểm đúng từng ID, AI, đợt sau hay thắng.
  Với Pen và Seal, `roster_motion(Path(...))` trong `tools/qa/golem.py`
  đọc lại bốn cặp ảnh gốc. `motion.json` ghi số pixel thay đổi lớn nhất
  giữa hai ảnh trong từng vùng. Pen dùng màu tối hai biên và hàng giữa;
  Seal dùng màu cam ở sáu vùng. Cả nhấp nháy khi đứng yên cũng làm đổi
  pixel nên đọc cùng ảnh, không tự chấm PASS chuyển động.
* TURTLE-ROSTER từ CP439 kiểm thêm bốn vị trí tím (7,1), (7,6),
  (7,11), (8,2) ở mỗi máy. Đọc lại ảnh bằng `check_stars(turtle_stars(path))`
  trong `tools/qa/golem.py`. Mỗi ô cần có ít nhất một ảnh dưới 200 pixel
  tím. Nếu cả bốn luôn có từ 600 pixel trên một máy thì FAIL; ở giữa
  là BLOCKED. Không suy ra đồng bộ hay nhận dạng từng quái từ ô trống.
* SNOW-HIT: chủ phòng đặt tối đa 20 lần ở cột giữa MonSnowBear07,
  lùi né, đối chiếu 118/159, đếm 129 theo ID và lần đặt. Cần ba lần
  riêng biệt trúng cùng quái, không mắc bẫy, không kết thúc sớm, số 205
  mỗi luồng bằng số quái nhận đủ ba đòn. Ghi `strikes.json`, ảnh hai bên,
  thoát về sảnh và so DB. Không xác nhận ID trong 205, số quái trên ảnh,
  đợt sau hoặc chiến thắng. Thiếu ba đòn riêng biệt là BLOCKED.
  Khi thao tác bị gián đoạn, nếu cả hai đồng hồ còn tối đa 6 giây sau
  100 giây chơi, dừng đặt và kiểm riêng xử thua hết giờ. Không lấy kết
  quả này thay cho ca ba đòn.
* SNOW-COLUMN dùng cùng đường đi nhưng đánh tới khi đủ ba đòn riêng
  cho từng ID 7–11, tối đa 26 lần đặt và dừng vòng đặt sau 96 giây.
  Ghi sáu cặp ảnh tiếp theo nếu đã loại cả năm. Tách kết quả cột khỏi
  SNOW-HIT; ảnh và ID mới cần duyệt riêng trước khi kết luận đợt sau.
* PEN-HIT dùng cùng fixture, hai người phối hợp tối đa năm lượt
  đặt và rút ở hai phía lối giữa. Phá băng cùng cột, sau đó luân phiên
  vào giữa. Lùi sát băng trên hàng ngoài nên lần tiếp theo đi ngang
  ngắn hơn, đi dọc xa hơn. So `finish165` (hụt) với `pen166`. Cần báo 129 hợp lệ, 205 tương ứng mỗi phía,
  không ai chết, về sảnh và số dư giữ nguyên. Chết hoặc không trúng
  là BLOCKED nếu không có lỗi khác. Không chấm số quái trên ảnh.
  Phân biệt số lần bấm (`presses`) với số 118 (`placed`) và số 159
  từng máy (`peers`) trong `pen.json`; ảnh ghi ngay sau khi lùi và sau nổ.
* TURTLE-HIT và SEAL-HIT dùng cùng kiểm tra với PEN-HIT (hai máy,
  bản S1 thường, `monster456.json`). Turtle phá vật cản rồi đặt ở đầu
  cầu. Tối đa năm lượt.
  Kiểm ID trong phạm vi 28/8, không trùng, đợt 0, trừ 1 còn 0, đủ 205
  mỗi máy. Nếu cả hai chết, đối soát kết quả thua riêng, không tính đạt.
  Trên Seal, giữ rào bên phải, phá một ô bên trái, đặt ở khe hở rồi
  rút lên sát tường trên để tránh lệch hàng. Giữ ảnh `after-hit` của hai máy.
  Từ lần thứ hai, quan sát vùng (103,80,221,144) tối đa 12 mẫu,
  đợi quái cam rời lối vào trước khi di chuyển nếu kịp. Không chấm
  trúng từ tín hiệu màu này.
  Khi mắc bóng, nút Thoát ra có thể mờ dù vẫn có HUD. Nếu gặp 127/17
  dừng đặt, đợi báo chết và kiểm lại nút trước khi rời. Không chấm đạt
  khi chưa rõ kết quả mắc bóng hoặc chỉ có báo trúng sau khi chết.
  Với cả ba map, chỉ tách báo 129 đến sau hai yêu cầu chết 127/19
  và hai thông báo 170/19 ở hai luồng khác nhau vào `late`. Không cho
  qua nếu thiếu 205 cho đòn trúng trước đó hoặc dư lượt loại sau khi chết.
  Xem `turtle.json` hoặc `seal.json`. Chỉ tính hành vi đòn trúng, không
  suy số lượng trên ảnh, đợt tiếp theo hay thắng toàn bản đồ.
* TURTLE-BRIDGE cùng fixture. Sau hai lượt đầu, tiến thêm tới ô cuối
  cầu ở hai hàng trên (tối đa sáu lượt). Cần ít nhất một ID 0–3 và
  một ID 4–27, đủ 205 mỗi phía, cả hai còn sống. Xem `turtle-bridge.json`.
  Dải ID theo nhóm có mặt lúc Start, không chừa chỗ cho hàng trễ trong
  FxMap. Không suy thắng hoặc sinh đủ đợt từ đòn trúng.
* GOLEM-LANE (`qa1129-hit93.json`, S1 thường) thử hạ quái ở góc dưới
  trái MonGolem01. Giữ người thứ hai ở trên, người thứ nhất đặt tối đa
  8 lần rồi né trái và xuống, dừng sau đòn trúng. So số lệnh đặt 118 với
  159 hai bên, báo trúng 129 với 205 trên mỗi luồng. Mỗi máy đo 6 ảnh
  trước và 6 ảnh sau, xem `lane.json`. Trên mặt nạ màu đá bên dưới,
  lấy diện tích lớn nhất trong vùng (0,65,28,108) vì quái có thể chồng
  lên nhau. Ba con lúc đầu cần 90–120 ô; còn hai, một hoặc hết cần
  60–80, 28–44 hoặc 0–6. Không trúng hoặc ảnh không đủ rõ: BLOCKED.
  Kiểm kho, điểm và về sảnh. Không chứng nhận cả màn, AI hay độ trễ.
  Nếu đã mất HUD, không dùng tọa độ thoát trong trận: cùng vị trí ở phòng
  sẽ mở tin nhắn. Kiểm 175 và 180 trước khi quy lỗi cho game.
* GOLEM-SYNC vào thẳng MonGolem01. BOSS-GOLEM bắt đầu từ MonWarsBBR,
  đặt boom rồi né trái, chờ 118 và báo trúng đối tượng 0, màn 0. Sau mười lần,
  cả hai cần 205, 600 và 198 theo thứ tự, không có 175. BOSS-GAUGE kiểm
  dải 82 px (x=281..362, y=144) trên cả hai máy sau từng đòn 1–9.
  Phần có màu phải tương ứng số HP còn lại trên 10, trừ 4 px biên, sai số
  2 px; xanh chuyển sang cam ở đòn 5, phần xám tăng tương ứng. Đối chiếu
  9 lần 176 trước 205 mỗi luồng. Không dùng màu để suy ra AI đổi pha.
* BOSS-CLOCK đọc số trên hai máy lúc vào, sau đòn 1, 9 và ở Golem đầu/cuối.
  Hai máy sai khác tối đa hai giây. Cần 110–120 giây lúc vào và sau chuyển
  màn, giảm ở cả hai màn. Đây là đồng hồ hiện hành, không phải 300 giây trong
  FxMap (xem [C3](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md)).
* GOLEM-WIN và BOSS-WIN dùng chung hai người chơi S1 cấp 1, xuất phát với
  200 EXP mỗi người (`qa1129-win106.json`, từ `qa1129-hit93.json`). Trên ảnh
  đã đọc tay `qa1129-duo104/DUO99/1/038-A-settle2.png`, lấy `perfect_first`
  (79,151,142,167) và `perfect_second` (79,176,142,192), ngưỡng 7 để cho phép
  đổi nền dòng được chọn. `perfect_xp` (279,363,322,375) và `perfect_gold`
  (474,364,493,374) dùng ngưỡng 4. Cả hai máy phải có đủ bốn vùng khớp trong
  cùng một ảnh của từng máy. Dùng cấp **trước trận** theo tài khoản A/B,
  không theo ghế. Cấp 2 thay riêng EXP bằng `award_B_xp_lv2` khi thắng
  hoặc `award_A_xp_lv2` khi thua (cùng vùng EXP đã kiểm ở Zombie04).
  Nếu thiếu mẫu, vẫn kiểm DB và ghi BLOCKED; xem `award-check.json`.
  Khi đổi nhân vật cần kiểm lại tốc độ.
  Hai đường vào dùng chung tối đa 12 lượt theo hàng trên và dưới. Chỉ dò
  lại nhóm còn thiếu; không dọn đủ thì BLOCKED. Nếu cả hai đường còn
  quái và đã có cả 127/19 lẫn 170 life170-19 trong màn Golem, dừng
  trước lượt đặt tiếp theo: kịch bản không thể sang đường bên kia.
  Nếu một đường đã sạch vẫn tiếp tục vì chưa biết ai bị loại.
  Sau boss, tách lượt bằng
  205 → 600 → 198 trên cả hai máy, không dựa vào trường stage trong 129.
  Đối chiếu 18 ID, 18 lần loại trên mỗi máy, 175 → 180, hai màn hình phòng,
  sảnh, sổ và số dư. Không dùng kết quả này để chấm độ trễ hay AI.
* Khi chấm kết quả hợp sức, lấy năm ảnh mỗi máy trong bộ nhớ rồi ghi
  PNG sau cửa sổ đo. `panel-times.json` ghi thời gian tính từ lúc bắt đầu
  chụp. Thiếu bảng khi trễ hơn lịch trên một giây là BLOCKED, cần đọc
  lại ảnh. Vẫn kiểm chuỗi trả kết quả, DB, sổ và số dư trước khi chấm hình.
* `BOSS-EXIT-HOST` / `BOSS-EXIT-ROSTER` (monster456): chủ / khách rời sau
  đòn đầu. Người còn lại đánh thêm chín lần tới Golem. Ngoài kiểm máu,
  205 → 600 → 198 và 22 quyền quái, kiểm bốn ảnh từ giây 116 đến 112.
  Nhìn sân, không chấm theo danh sách bên phải. Nhận diện riêng viền mũ
  của A sau lưng B và B ở góc trên trái. Thiếu ảnh, mũi tên, màu không
  rõ hay đồng hồ đứng → BLOCKED. Replay `qa.golem.check_stage_actors`
  với thư mục ảnh sao chép và tên máy còn lại. Đối chứng lỗi: solo698 (B),
  ghost700 (A). Không dùng ngưỡng này cho nhân vật / trang bị khác.
  Với cả bốn ca EXIT/LOSS qua Boss, giữ DB của `monster456.json` khi đổi
  gói player: A mặc 1601031/1601029/1601030 ở ô 125/130/131, B mặc định.
  Runner kiểm các ô này trên DB tạm trước khi vào trận. Cùng nhân vật
  nhưng bỏ bộ đồ sẽ mất viền mũ xám; không hạ ngưỡng để bù sai fixture.
  Khi đánh boss, nếu đã nhận 175 trước đòn cuối, dừng di chuyển.
  Có ảnh đồng hồ 00:00 → BLOCKED vì hết giờ. Có kết quả sớm với
  đồng hồ khác 0 → FAIL, đọc lại màn hình và sự kiện cùng cửa sổ.
* `BOSS-LOSS-HOST` / `BOSS-LOSS-GUEST`: cùng đường chuyển màn trên,
  nhưng chơi tiếp ở Golem. Người còn lại đặt boom tại ô xuất phát.
  Kiểm HELP, báo mắc và chết, bảng thua, về phòng và sảnh như
  GOLEM-HOST-QUIT. DB phải giữ **một** trận MonWarsBBR, all_dead,
  người rời +0, người ở lại +30 EXP và vàng. Nếu thiếu bảng, giữ
  unsettled.json. Xem cả chuỗi ảnh placed, không suy nhân vật chết từ HELP.
* `BOSS-DEFEAT`: cả hai hạ boss rồi đặt boom ở hai đầu sân Golem.
  So với `GOLEM-DEFEAT` vào thẳng. Bắt đầu đếm bẫy sau 205 → 600 → 198
  trên cả hai máy. Hai lượt liên tiếp đủ bốn báo mắc nhưng không có
  127/19 và không có bảng kết quả là FAIL. Khi cả hai chết phải thấy
  hai HELP trên mỗi máy, hai bảng thua và đúng hai khoản +30.
  Khi replay, trừ số `event` của dòng đầu `actions.jsonl` khỏi mốc thao tác:
  mốc tính từ đầu phiên, còn `events.json` chỉ chứa sự kiện của ca đó.
* `BOSS-HOST-QUIT` / `BOSS-GUEST-QUIT` (monster456) kiểm sát thương sau
  khi đồng đội rời MonWarsBBR. Người ở lại đánh một lần trước khi rời,
  rồi đánh hai lần nữa từ cùng ô. Đọc mũi tên trên đầu để hiệu chỉnh
  bước đi. Lệch ngang ≥10 hoặc dọc ≥16 pixel: BLOCKED, không chấm hụt.
  Hai màn hình phải cùng giảm thanh máu lần đầu, máy còn lại giữ mức
  đó khi đổi chủ rồi giảm tiếp hai lần (69 → 61 → 53). Kiểm hai cặp
  159 → 176 và số dư sau khi cả hai về sảnh. Không tính thắng màn.
* `GOLEM-HOST-QUIT` / `GOLEM-GUEST-QUIT` (monster456): sau khi có HUD
  cả hai máy, cho một người rời sớm. Chờ departure170-19 và sảnh rồi
  người còn lại đặt một boom. Đòi 118 → 159 → 127/17 → 127/19 → 175
  → 180 đúng thứ tự, phản hồi về đúng máy, có HELP ở vị trí tương ứng,
  hai hàng THUA, về phòng rồi về sảnh. Bộ ghi TLS không lấy 158.
  DB phải là một trận all_dead, cả hai thua; người rời nhận 0, người
  còn lại nhận 30 EXP và 30 vàng. Quái hạ trước khi thử: BLOCKED.
  Trên Golem và boss, sau thông báo rời và trước 159 đầu tiên của
  người ở lại, kiểm số 204 chuyển quyền trên đúng luồng: 22 hoặc 1
  khi chủ rời và 0 khi khách rời. Tách riêng 204 đầu màn sau 600.
  Log không có ID từng quái, chỉ kiểm được số lượng và luồng nhận.
* `GOLEM-LANE-HOST` và `GOLEM-LANE-GUEST` dùng cùng phép kiểm sau
  khi đã hạ quái ở góc dưới trái. Lấy mốc ID trước khi tạo trận.
  Kiểm số 204 khi chủ rời bằng 22 trừ số quái đã hạ. Đối chiếu thêm
  sáu ảnh góc dưới trái của người ở lại trước lần đặt tiếp theo.
  Bắt đầu lấy ảnh sau 1 giây khi đã thấy HUD cả hai máy. Kiểm cả
  127/19 và life170-19 từ đầu trận để phát hiện chết trước chuyển quyền.
  Trước khi đánh, lấy 6–12 ảnh mỗi máy nếu ba con còn chồng lên nhau;
  giữ ngưỡng đỉnh diện tích 90–120 ô trên mỗi máy.
* SNOW-TIMEOUT đợi hết giờ. SNOW/PEN/SEAL/TURTLE/GOLEM-DEFEAT
  dùng hai máy cấp 1 (`qa1129-win106.json`). Đứng tách nhau trên hai
  ô riêng, đặt tại chỗ tối đa hai lượt. Chụp hai máy trước và sau nổ,
  chờ tối đa 8 giây sau ảnh bẫy để không đặt tiếp khi đang mắc kẹt.
  Mỗi bên phải nhận đủ 159, không có 160. Đợi 175 rồi đếm đúng hai
  127/19 và ít nhất hai báo mắc bẫy 127/17. Không có báo chết lẫn bảng:
  giữ ảnh, về sảnh và kiểm số dư. Nếu đã có ít nhất bốn lần đặt và bốn
  127/17 trên đường đứng riêng không cứu nhau thì FAIL, còn thiếu bằng
  chứng thì BLOCKED. Chỉ áp quy tắc này cho kịch bản trên.
  Kiểm hai chữ HELP! trên mỗi màn bằng số điểm viền RGB (90,23,20)
  ±2 mỗi kênh, ít nhất 100 điểm tại mỗi vị trí trong cùng cặp ảnh.
  Lấy đồng thời, tối đa bốn cặp cách nhau 250 ms khi chưa thấy đủ
  dấu và chưa có báo chết. Không ghép hai thời điểm khác nhau.
  ROI theo tọa độ trong `role_clock.help_outlines`, chỉ đúng cho
  đường đi trên, VI 800×600. Thiếu ảnh rõ: BLOCKED sau khi kiểm sổ.
  Replay snow135 025/026 thu [0,0] và [462,0], probe148 025/026
  thu [413,682] và [457,443]. Các ca thua cần 175 → 180
  trên mỗi máy, hai dòng THUA!! trên từng bảng, 7,5% và 30 Vàng,
  DB timeout hoặc all_dead, hai loss và sổ +30/+30 mỗi người đúng một
  lần. Nhận chữ bằng nét sáng ít màu (min RGB > 145, max−min < 45)
  tại x=86..135, y=154..161 và 179..186. Mẫu độc lập từ
  `qa1129-duo126/BOMB-COLLIDE/1/033-A-settle3.png`. Không yêu cầu
  banner LOSE!! của boss trên map thường.
* BOSS-TIMEOUT chơi riêng đến hết giờ. Dùng fixture S1 cấp 1
  `qa1129-bars55.json`: thêm `boss_lose` từ chữ LOSE ở ảnh
  `qa1129-end54/BOSS-TIMEOUT/1/060-A-settle3.png`, ROI (182,53,497,94),
  ngưỡng 14. Không lấy số thưởng từ ảnh lỗi. Dùng hai ROI thưởng thua PvP
  (30 vàng, 7,5%) tại đáy bảng. Đối chiếu hai HUD cách 107 giây, thời điểm
  175, hai ảnh có đúng số, 180, về phòng, DB timeout/loss và đúng một lần
  +30 EXP, +30 vàng mỗi người. Kiểm sổ sau khi cả hai nhận refresh.
* BOMB-COLLIDE dùng cùng fixture, hai người tranh ô rồi tách ra và đặt lại.
  Sau hai báo chết 127/19 cần cùng bảng thua, cả đội all_dead, hai khoản
  thưởng thua và cùng về phòng. BOMB-HOLD giữ Space trong lúc né tới
  tường trái, kiểm Space còn xuống trên Xvfb, đi lên và chờ thêm
  tối đa 4 giây nếu chưa có lần đặt thứ hai. Một lần đặt khi giữ phím là
  hợp lệ theo bằng chứng KR; không ép tự lặp. Đợi tan, kiểm ô cũ,
  trở về đúng hàng xuất phát và bấm lại. Ảnh hai bên + `release.json`
  tách placement khi giữ, dự đoán không hủy và placement sau khi nhả. Không
  FAIL chỉ vì thiếu lần đặt thứ hai trong lúc giữ; vẫn FAIL nếu thiếu peer,
  có placement không được trả lời, hoặc không đặt lại được sau khi nhả; chưa có
  chuẩn KR chứng minh tự lặp là bắt buộc. Tránh hàng của khách để không
  nhốt khách bằng lần đặt cuối.
* GOLEM-HOLD dùng cùng đường vào solo như GOLEM-MISS. Giữ Space khi
  đi lên, sau 3,2 giây kiểm phím trên Xvfb và đi xuống, nhả rồi bấm lại.
  Chạy cả hai ca cùng phiên để đối chứng bấm rời. Với cả hai map, thiếu
  lần đặt lại là lỗi riêng, ưu tiên báo trước lỗi không tự lặp. Không
  kết luận client KR phải tự lặp chỉ từ việc phím còn xuống trên Xvfb.
* Cả hai đường đo sáu cặp ảnh cách khoảng 2 giây, sau đó thoát về sảnh.
  Với `python-xlib` trên Xvfb 24 bit, gửi cả hai yêu cầu lấy ảnh trước khi
  chờ trả về. `capture-ms.json` từ CP436 ghi thời điểm gửi và bắt đầu đọc
  được dữ liệu (ms, gốc ở lần gửi A); không phải timestamp render trong game.
  Thiếu Xlib không chấm đồng bộ. File trước đó tính cả đổi màu và co ảnh.
  Xem `golem.json`: 22 lệnh 204 mỗi máy. Trên server so chênh lệch
  hai mẫu health đầu/cuối trong cửa sổ đo, không nhận trên 5% tổng gói bị
  từ chối hoặc hết hạn. Số gửi tới QUIC không chứng minh client đã nhận.
* Đo chuyển động và chênh lệch RGB giữa hai ảnh trên sân (115,85,558,525).
  Để kiểm **vị trí**, tách màu đá nâu trên lưới 4 px, tính phần nằm ngoài
  vùng quái bên kia với dung sai 12 px, lấy chiều xấu hơn. Trung vị tối đa
  8%, không ảnh nào quá 20% cho PASS. Đối chứng ghép lệch thời điểm phải
  sai ít nhất 20% theo trung vị. Biên không rõ hoặc chuyển động yếu thì
  BLOCKED, kiểm lại ảnh. Không suy ra từng ID, toàn bộ AI hay hành vi mạng thật.

## Thay bot khi tạo tài khoản bot thất bại

T2 S1 thường, chế độ bot đầy đủ, `--fixture <local/runs/qa-fixtures/bot43.json> --case BOT-REPLACE`.
Kiểm không có thông báo từ chối cũ. Khi mẹo phòng ngắn, thông báo đầu
có thể cao hơn một dòng (13 px). Vẫn cần cả hai dòng ở đáy sau lệnh fill.
Gói như CP426. A cấp 1, không đeo boom. Dùng ảnh đã kiểm trong
`qa1133-room`: s4 xác nhận đuổi bot, s5 ô trống, s6 hai dòng báo lỗi
và nhãn chủ phòng, s8 bot mới sẵn sàng. Ảnh 028 cho kết quả thua, 7,5% và 30 vàng.

Gọi một bot Khó trên Forest07, đuổi, từ chối riêng INSERT tài khoản bot
trong **bản sao DB của lô**. Thử lần lượt thêm một bot và lấp phòng.
Sau hai thông báo, bỏ trigger và gọi lại. Xem `bot.json`: hai cặp Ready 110
chỉ chung phiên chủ phòng. Đối chiếu ảnh kết quả, thay đổi EXP/vàng, 196,
175 và 180 trên đúng hai phiên sau thay bot. Không mô phỏng khóa toàn DB,
không coi đây là bằng chứng nguyên nhân duy nhất của #1133.
Sau khi chủ rời, đợi tối đa 12 giây (hai nhịp 5 giây và biên) để thấy
phiên bot đóng sạch, sau đó mẫu S1 khỏe với 0 phòng và đúng số client
người còn mở. Kiểm cả lỗi luồng phát sinh sau khi đã hiện sảnh.
Dùng `qa1129-bot181.json` cho gói VI hiện tại.

## PvP và Săn thủ lĩnh, Forest02/07/12/14

S1 thường, fixture VI `four606.json` (mở rộng `draw590.json`).

Với Forest14 dùng `four782.json`: sao chép fixture four606 và bảng refs
riêng (chmod 600), chỉ đổi vùng của `normal_hud` và `captain_hud` thành
(21,4,34,21), giữ ngưỡng 12. Cây che mép phải vùng cũ trên cả hai mode.
Đối chứng 88 ảnh CP477: sai khác so với mode đúng tối đa 2,54; mode sai
ít nhất 45,84. Dùng được cả cho 02/07/12.

`PVP-FOREST02`, `CAPTAIN-FOREST02`, `PVP-FOREST14`, `CAPTAIN-FOREST14`:
chọn dòng y=367/395 trong hộp nhỏ, +23 ở danh sách lớn. Bốn máy 2v2,
kiểm cùng đường loại và sổ thưởng như Forest12. `four.check_map_panels`
so tên và hình thu nhỏ của từng máy trước Start và sau khi về phòng với
ảnh chủ phòng đã chọn, đối chứng ảnh ban đầu phải khác. Với từng khách
kiểm thêm ảnh `room` đầu tiên lúc vào (trước ảnh Ready). So nét chữ
trên kênh xanh lá ở (644,350,770,366): Forest07 và Forest02 có thể
chỉ lệch 0,91 trên toàn vùng nhưng khác 19 điểm nét. Khi cửa sổ còn
đang sáng dần, chỉ chuẩn hóa độ sáng hình thu nhỏ ở lần vào. Giữ
ngưỡng tuyệt đối cho ảnh đã ổn định. Kiểm tên thực qua log và DB.
Phát lại từ gốc checkout có dữ liệu:
`python3 -c 'from pathlib import Path; from tools.qa.four import check_map_panels; check_map_panels(Path("local/runs/qa1129-new790/PVP-FOREST02/1"))'`
phải bắt ba ảnh sai trên gói trước sửa.
Thêm `-TIME` sau PVP hoặc CAPTAIN để chạy hai người tới hòa hết giờ
(ví dụ `PVP-TIME-FOREST02`); dùng cùng ngưỡng như Forest12.

`PVP-FOREST12` và `CAPTAIN-FOREST12`: cùng luật loại người 2v2
như Forest07 bên dưới. Từ Forest07 đổi sang Forest12 (329) trước khi
chọn đội. Chế độ thường dùng danh sách lớn, Săn thủ lĩnh dùng hộp nhỏ
(dòng y=381). Kiểm preview, lựa chọn phía server và tên bản đồ trong DB.
Không dùng danh sách Forest12 cho các lượt cứu hoặc chuyển vai trên Forest07.

Trên Forest07, dùng cùng cấu hình bốn máy để chạy riêng `PVP-SIX`
và `CAPTAIN-SIX` cùng phiên. Runner mở thêm hai Guest (sáu desktop):
chủ B và E xanh, A và D đỏ, C và F vàng. Sau khi A bị loại, D thử đặt
boom. Đối chiếu sáu ảnh `red-after-captain`, yêu cầu 118 và các 159,
36 nhãn kết quả, sáu khoản thưởng. Ở Săn thủ lĩnh, kiểm thêm ba cặp
204/205 mỗi máy. Vẫn BLOCKED về quyền hành động của D cho tới khi rõ
luật KR. Không gộp vào lô bốn máy để đối soát sổ.

`CAPTAIN-SIX-IDLE` dùng cùng phòng ba đội nhưng chỉ A và C tự loại.
D và F đứng yên. Cần đúng hai lần đặt và hai báo chết, không chốt sau
A, cả sáu máy thấy đội xanh thắng sau C, đủ nhãn và tiền từng người.
Không dùng ca này để chấm quyền hành động của D ở `CAPTAIN-SIX`.

`CAPTAIN-SIX-CONTACT` đảo màu D và E. D xanh mở đường và chạm A đỏ
trong hạn 3 giây như ca chuyển vai. Khi A bị loại, E đỏ thử đặt boom
trước khi C vàng tự loại. Kiểm 118 → sáu 159, ảnh, thứ tự, nhãn và
thưởng cả sáu máy. Nếu tiếp xúc trễ thì BLOCKED, không coi tự chết là bị bắt.
Đối chiếu [Namu §2.4.3](https://namu.moe/w/크레이지%20아케이드/게임%20모드)
(bản lưu 06/11/2026, đọc 17/12/2026, dòng 212–214): cả đội bị loại ngay
khi mất thủ lĩnh. Đây là nguồn tham khảo, không tự suy PASS từ tiền thưởng.

`PVP-UNEVEN` và `CAPTAIN-UNEVEN` thử 2–1–1. Thêm mốc `uneven_dialog`
cho tiêu đề bảng thông báo (x=272..518, y=190..228, ngưỡng 6,
ảnh 037-B-interrupted của trio791/PVP-TRIO). Kiểm riêng phần nội dung
không ngắt dòng, không Start, không tạo trận, cả bốn về sảnh, DB giữ
nguyên. Không chấm chữ theo ảnh tiêu đề.

Đối soát lại một hay nhiều lô bốn máy độc lập sau khi kết thúc:
`python3 -m tools.qa.rounds local/runs/qa1129-qa762 local/runs/qa1129-next766`.
Mỗi lô cần cùng một DB, toàn bộ ca bốn máy đạt trong một lần thử.
So từng biên trước/sau, cộng thưởng cả ván chuyển vai, kiểm đủ bốn người,
không lặp trận, không đổi Xu, đồ và trang bị. Công cụ không chấm ảnh
hoặc quyết định lại đội thắng. Chạy từ checkout có dữ liệu local.

`PVP-RETEAM` và `CAPTAIN-RETEAM`: như bốn màu bên dưới nhưng sau khi
ba khách Sẵn sàng, chủ đổi sang hồng rồi trở lại xanh dương. Kiểm trên
cả bốn máy, 3 ô mỗi máy: số pixel vàng của nhãn phải từ ít nhất 50
xuống tối đa 25 và không sáng lại trước khi khách xác nhận lần nữa.
Mốc VI 800×600: qa762 CAPTAIN-COLORS ảnh 475/478/481/484, lần lượt
0/1/2/3 nhãn, mỗi nhãn sáng 269 pixel. Đối chiếu thêm màu nhân vật B
ở ô đầu trên 4 máy (reteam769, 038/042/047) và thứ tự yêu cầu đổi đội,
Sẵn sàng và Bắt đầu: 97×3 → 95×3 → 97×2 → 95×3 → 104.

`PVP-COLORS` và `CAPTAIN-COLORS`: cùng bốn máy Forest07, mỗi người
một màu. B chủ phòng xanh dương, A đỏ, C vàng, D xanh lá. Lần lượt
cho A, B rồi C tự loại. Giữ kết quả nếu trận chốt sớm để đối chiếu
với số người chết. Chỉ D được thắng và nhận 100 EXP/vàng; ba người
còn lại mỗi người 30. Kiểm ba lần đặt trên bốn luồng, bốn cặp
204/205 mỗi máy ở Săn thủ lĩnh, nhãn, KILL/SAVE và sổ giao dịch.
Với `CAPTAIN-COLORS-FIRST` và `PVP-COLORS-FIRST`, B rời đầu ván
rồi D và C tự loại. `CAPTAIN-COLORS-LAST`: B rời sau khi D và C
bị loại. Cả ba ca kiểm A thắng, B nhận 0, D/C mỗi người 30.

`PVP-TIME-FOREST12` và `CAPTAIN-TIME-FOREST12`: hai máy không loại nhau
đến hết giờ. Kiểm HUD, thời gian ghi DB 120–126 giây, bốn nhãn HÒA và
thưởng 50 EXP + 50 vàng mỗi người. Khi trễ, giữ ảnh late-clock và chờ
thêm tối đa 70 giây để lưu kết quả thực, không nới ngưỡng đạt.

Với `--case PVP-QUIT --case CAPTAIN-QUIT`, B là chủ phòng và rời khi
C cùng đội còn sống. PvP phải tiếp tục ít nhất 10 giây cho tới khi C
tự đặt boom và chết. Săn thủ lĩnh phải trả kết quả khi mất đội trưởng
B dù C còn sống. Kiểm HUD mode trước khi rời, ba thông báo rời, ba
kết quả và ba lượt về phòng. B về sảnh, thưởng 0; C thua +30, A và D
thắng +100 mỗi người, kiểm cả EXP và vàng. Chỉ áp dụng cho Forest07
2v2 với vai ván đầu hiện tại. Không dùng để khẳng định luật KR khi
cả hai đội trưởng cùng thoát hoặc có hơn hai đội.

VI 800×600: `four.check_labels` kiểm theo slot trên từng ảnh, gồm cả
hàng người rời. Dùng nét trắng THUA!! và PERFECT!! ở x=86..135, y=154..161
dịch 25 px mỗi hàng. Mẫu thắng: `qa1129-fours632/CAPTAIN-DUO/1/049-A-result.png`
hàng 2, mẫu thua chung với `role_clock.loss_rows`. Hàng không đọc được
là BLOCKED, ngược với kết quả đã kiểm là FAIL.

Chạy liên tiếp `--case CAPTAIN-DUO --case PVP-FOUR --case ROOM-HOST-DROP`.
B tạo phòng; A, C, D vào lần lượt, C và D là hai Guest riêng.
Chọn lại chế độ thường vì client nhớ loại phòng trước. Đối chiếu cả bốn
biểu tượng HUD (21,4,42,23), ngưỡng 12. Lấy `normal_hud` từ duo591 ảnh
041-A và `captain_hud` từ team597 ảnh 042-A. Ván thứ hai team603 từng
báo đạt sai: cả bốn vẫn hiện khiên, lệch mẫu thường ít nhất 36,9.
Kiểm thêm hai cặp 204/205 khởi tạo mỗi luồng ở Săn thủ lĩnh, không có ở PvP.

Săn thủ lĩnh: D tự loại trước, cả bốn còn trong trận. B tự loại sau,
đội xanh thua dù C còn sống. PvP thường: A tự loại trước, D còn sống
thì trận tiếp tục; D bị loại thì đội đỏ thua. Mỗi máy phải nhận
196 → 159 → 159 → 175 → 180 và về phòng. Đối chiếu bốn giao dịch với
số dư thực. Không chấm cờ trên đầu, hồi sinh hoặc chuyển đội trưởng bằng ca này.

Thêm `--case CAPTAIN-TRANSFER` để đánh hai ván cùng phòng. D thay C
vào đội xanh của B. Ở góc trái dưới, D mở đường, nhốt A rồi đi xuống
chọc vỡ bóng. Phải thấy 127/17 trước khi chạm và 127/19 trong cửa sổ
ba giây, không chấm chuyển vai nếu chỉ thấy bóng tự vỡ. Đối chứng
touch627: báo 19 của A ghi đúng ô 3, tự vỡ ở ván kế tiếp ghi 0xffffffff.
Ván đầu xanh thắng, ván sau chỉ D tự loại thì xanh phải thua trong
năm giây sau báo chết, dù B vẫn sống. Ghi `first.json`, `settlement.json`,
so cùng bốn người, hai lần về phòng và tám giao dịch.

Trên cùng fixture, thêm `PVP-CONTACT` để kiểm D chạm A nhưng chỉ thắng
khi C cũng bị loại. `PVP-RESCUE` giữ A và D cùng đội, kiểm báo 18 và
cả hai còn sống sau ba giây rồi loại C và B. `CAPTAIN-RESCUE` lặp
cùng đường đi trong Săn thủ lĩnh: D cứu A, trận tiếp tục sau khi C bị
loại. Cả hai ca phải có báo mắc bóng → cứu, rồi hai lượt mắc bóng →
bị loại, trước 175 đầu tiên. Bốn máy phải về phòng.
Đọc KILL/SAVE theo bảy đoạn của từng chữ số từ bốn hàng ảnh VI 800×600
và lưu `scores.json`. Chạm đối thủ: D 01/00, cứu đồng đội: D 00/01;
ô khác, tự vỡ và ván mới tự loại: 00/00. Chỉ thử chụp lại nếu chưa đọc
được (ví dụ LEVEL UP che bảng); không chọn lại ảnh nếu đã đọc sai điểm.
Không dùng điểm để suy ra vàng, EXP hoặc danh tính người đặt boom.
Trong trận bốn và sáu máy, đọc riêng số vàng từng dòng và tổng cá nhân
ở chân bảng, so với sổ giao dịch. Giữ dòng đầu của B nếu B rời.
Không đọc được thì BLOCKED, đọc được nhưng sai thì FAIL.

Thử mất kết nối sau khi cả bốn máy đã có HUD đúng mode. Dùng cùng
`four606.json` cho ba ca sau, không tắt S1 hoặc A/C/D giữa các ca:

- `CAPTAIN-FOUR-DROP`: ngắt B khi B là đội trưởng. Kết thúc ngay dù
  C vẫn sống. `PVP-FOUR-DROP`: cùng đội hình, sau 10 giây vẫn đang
  chơi, chỉ chốt khi C bị loại.
- `CAPTAIN-TRANSFER-DROP`: ván một như CAPTAIN-TRANSFER, kiểm KILL 01
  của D trên bốn máy. Ván hai B vẫn là chủ nhưng D làm đội trưởng.
  Ngắt B, kiểm ba HUD sau 10 giây rồi mới loại D.

Ba máy còn lại phải nhận 170 → 175 → 180 và thấy đúng bốn nhãn.
Đối chiếu `settlement.json` với ví: B disconnected +0, đồng đội +30,
hai người thắng +100. Mở lại đúng B, kiểm cùng phòng, kết nối mới,
Ready lại. Chỉ cho phép đúng một EOF của B trong khoảng đã đánh dấu.
Không dùng `Batch.event` để chờ 175 trong khoảng này vì sẽ chặn ngay
EOF có chủ ý trước khi `audit_host_drop` kiểm cả lô.

## Hòa PvP, Forest07

S1 thường, hai tài khoản fixture `four606.json` (từ `qa1129-shared378.json`). Chạy
`--case PVP-DRAW --case PVP-STALEMATE --case CAPTAIN-STALEMATE` cùng phiên. Ở PVP-DRAW cả hai tự
đặt boom, đủ hai lần chết và lý do `all_dead`. Ở PVP-STALEMATE chờ đúng
một trận hết giờ, không ai đặt boom hoặc bị loại, lý do `timeout`.
Ca CAPTAIN-STALEMATE làm tương tự với Bắt trùm. KR 00967 trên Forest07
thực tế đếm từ hai phút ở cả hai mode, khác mốc ba phút trong tài liệu
tham khảo. Đọc đồng thời hai HUD khi bắt đầu, sau 105 giây và khi hiện
kết quả: còn 108–120, 1–15 rồi 0 giây, lệch tối đa 2 giây giữa hai máy.
Kiểm thêm DB: từ bắt đầu đến khi xử hòa 120–126 giây. Không dùng ảnh đã
về 0 để bỏ qua một phút chờ như trên gói CP461.
Khi hai người đã đặt mà chỉ một người chết, kiểm cả biên lai thắng/thua
rồi mới thử lại, tối đa ba ván. Giữ `miss-*.json`; không thử lại lỗi dữ liệu.
Kiểm hai luồng 196 → 175 → 180, cả hai `draw/present`, một giao dịch
+50 EXP/+50 vàng mỗi người và số dư sau khi rời phòng. Xem
`settlement.json` và `draw-labels.json`. Bốn vùng `draw_{A,B}_{0,1}` lấy từ
ảnh 023/024 của stalemate555, x=92..128, y=152..165 và 177..190.
Nền bảng trong suốt: trên Forest02 sai số cả vùng có thể vượt 15 dù
chữ đúng. `draw_label` yêu cầu đủ 120–122 điểm nét xanh của mẫu VI,
mỗi kênh lệch tối đa 8 tại **từng điểm**. Mẫu trống hoặc sai kích thước
thì BLOCKED. Kiểm âm với cả THUA, PERFECT và xóa một điểm trên nét.
Giữ ảnh `*-draw.png`, không suy chữ HÒA từ mức thưởng.

## Bỏ cuộc, đổi chủ và Ready lần hai

T2 VI S1 thường với cặp cấp 1 trong `qa1143-room.json`, cùng gói CP426.
Chạy `--case ROOM-QUIT --case ROOM-HOST --case READY-REPEAT`. Thứ tự do
registry quyết định. Tham chiếu từ phiên điều khiển `qa1143-quit`: s1, s4,
s7, s11 và s12 cho hai ghế, 023-B-q3 và 041-A-hostwin cho người bỏ cuộc.
Kiểm cả nhãn **Chủ phòng** và trạng thái Sẵn sàng, không suy quyền từ ghế 0.

- ROOM-QUIT: khách bỏ trước, vào lại cùng phòng, ván sau chủ bỏ. Mỗi lần
  phải về sảnh, máy còn lại nhận 170/175/180, xem đúng bảng, nhận đúng thưởng,
  phòng mất đúng ghế. Xem `forfeit-1.json` và `forfeit-0.json`.
- ROOM-HOST: chủ rời phòng khi khách đã Ready nhưng chưa bắt đầu. Chủ cũ
  quay lại phải Ready từ đầu, chủ mới ở ghế 1.
- ROOM-HOST-DROP: cùng phòng Forest07 trên S1 thường, dùng fixture
  `qa1129-shared378.json`. Đóng đột ngột riêng game B khi A đã Ready.
  A phải thấy ghế trống và huy hiệu chủ phòng. Mở lại B trên cùng S1,
  đăng nhập mới, vẫn vào đúng phòng cũ. Hai máy cùng thấy B chưa Ready,
  kiểm Ready lại, rời từng người và so DB. Không suy ra nối lại trận đang
  chơi, đứt Internet hoặc khởi động lại server. Chỉ chấp nhận EOF có chủ ý
  trên luồng cũ của B trong khoảng từ thao tác đóng tới trước khi mở lại.
- PVP-HOST-DROP: cùng quy tắc nhưng đóng B sau khi vào trận. Với fixture
  `four606.json`, ghép `ROOM-QUIT`, `ROOM-HOST-DROP`, `PVP-HOST-DROP` để
  mở lại B hai lần trong cùng một lô. Không dùng lại dấu hiệu ready/cancel
  của tiến trình cũ. A nhận đúng một 175 → 180 trên luồng đã vào phòng,
  còn quyền chủ và được cộng 100 EXP, 100 vàng. B không gửi yêu cầu thoát
  202 trước kết quả, phải ghi disconnected thay vì left và nhận 0.
  Máy còn lại gửi 202 sau 175 cả khi chủ rớt. Kiểm B vào lại đúng
  phòng với luồng mới, chưa Ready. Không chấm nối lại trận đang chơi.
- `CAPTAIN-HOST-DROP`: cùng đường ngắt chủ giữa trận trên Forest07,
  1v1 Săn thủ lĩnh. Trước khi ngắt phải có HUD đúng chế độ ở cả hai
  máy và hai cặp khởi tạo 204/205 trên mỗi luồng. Sau trận kiểm lại
  quyền chủ và vào lại phòng như `PVP-HOST-DROP`. Không suy ra 2v2.
- READY-REPEAT: giữ chuột trên nút sau trận. Chỉ một lần bấm. Xem yêu cầu 95,
  phản hồi 110 và nhãn ở máy kia. Ca thông thường di chuột ra rồi vào để
  kiểm riêng luồng trận. Với Start, kiểm 104. Trước mỗi lần bấm lặp, kiểm vị trí
  con trỏ từ X11, không yêu cầu xdotool di chuyển kể cả đến cùng điểm.

CP429: dùng `ui43-qa1143-room.json` và `ui43-qa1140-cycle-base.json`.
Chỉ thao tác nếu khớp đúng một hình trên trang 4×2. Kiểm DB toàn bộ ví,
túi, trang bị và hồ sơ sau giao dịch. Gắn/tháo cần ca BOOM-EQUIP riêng
sau mua, trước xóa. Với RC3, ảnh hộp quà không phân biệt các món,
phải kiểm cả tên và DB, xem quy trình đối chứng ở chương E8 CP429.

## Thời điểm thao tác phòng và tên Pet

- MAP-FIRST và MAP-EARLY trên Hợp Sức (16) dùng S1 thường, VI,
  `ai501.json`. Bấm chọn map một lần ngay khi phòng hiện; riêng MAP-EARLY
  phải thả chuột trước ghi xong setup, nếu trễ ghi BLOCKED. Chọn lần lượt
  Desert05, Patrit14, Tomb22, Forest24. Kiểm sự kiện và ảnh nhỏ từng lần.
  Chọn tiếp Tutorial và Hidden Catch: cả hai phải giữ Forest24 và trả nút
  Chọn bản đồ. Các bản trước khi tách Hợp Sức từng kiểm Pen → Seal ở đây;
  không cộng kết quả đó cho map AI.
- Mẫu `ai_list` lấy từ `qa1129-ai491/AI-PROBE/1/027-A-picker.png`
  (341,151,478,175), ngưỡng 8. Còn lại từ `qa1129-ai494/AI-PROBE/1`:
  `ai_four` ảnh 011 (340,192,474,247), `ai_controls` ảnh 025
  (649,431,763,473), ngưỡng 9; ảnh nhỏ 013/017/021/025
  (490,350,635,474), ngưỡng 10. Mẫu Seal khi mở lại tab Quái Vật
  `coop_list_after_pen` vẫn lấy từ `qa1129-map389/PEN-ROSTER/1/011-A-coop-picker.png`
  (341,222,464,275), ngưỡng 10.
- AI-ROOM (`ai446.json`) chỉ kiểm phòng Hợp Sức từ nút bên phải. Dùng mẫu
  Golem để phát hiện sai chế độ, so hàng Đối thủ (29,360,439,380) và bản
  đồ Forest24 (490,350,635,474) với `qa1129-ai437/AI-PROBE/1/008-A-room.png`,
  ngưỡng 10. Đây là ảnh thử nội bộ, không phải chuẩn hành vi KR. Bản đồ AI
  khác phải xem lại. Dù đạt vẫn cần GE-BUG-009 vào trận và đấu máy thật.
- AI-DESERT, AI-PATRIT, AI-TOMB (VI, `ai501.json`): mở đúng map trong
  Hợp Sức, giữ người chơi đứng yên tới khi nhận ít nhất hai lần đặt boom
  của bot. Trong cửa sổ từ Start tới trước thao tác thoát, phải có đúng hai
  luồng 196, mỗi luồng nhận đủ 159 tương ứng số 118, không có 160.
  Lưu `opening.json`, ảnh và kiểm thoát về sảnh không đổi hồ sơ. Chỉ chấm
  khai trận, không suy ra thắng/thua, vị trí chính xác hay thưởng cuối ván.
- AI-REPEAT (S1 thường, VI, `ai485.json`): trong cùng phòng, đứng yên hai
  trận liên tiếp, không gõ lệnh bot. So hàng Đối thủ, Forest24, Sẵn sàng ở ô 5;
  chờ bot đặt boom, hai phía cùng nhận 196/159/175/180, bảng Thua/Perfect và
  +30 EXP, +30 vàng đúng từng lượt trong DB. Mẫu `ai_ready` lấy vùng
  (31,360,116,379) ảnh 009-A-autobot; `ai_lost` (54,148,141,166) và
  `ai_perfect` (51,248,150,268) ảnh 013-A-panel ở
  `qa1129-bot481/AI-PROBE/1`, ngưỡng 8/7/7. Dùng lại `bot_gold`, `bot_xp`
  của BOT-REPLACE. Không suy ra thắng, phối hợp hay thưởng chuẩn KR.
- AI-REPEAT, AI-DUO và BOT-REPLACE: chờ đúng nét vàng của **30** và
  **07.5%** trên cùng khung hình. Không so trung bình cả ô vì bộ đếm
  còn chạy cũng có thể khớp. Đối chứng âm `qa1129-ai502/AI-DUO/1`:
  ảnh 082-A (28 và 06.3%), 083-B (30 và 07.0%); đối chứng dương
  `qa1129-ai501/AI-DUO/1` ảnh 025-A và 026-B. Mẫu chỉ dành cho hồ sơ
  thử có đúng mức thưởng này. Số EXP trong DB kiểm riêng.
- Với AI-DUO và các ca Monster hai máy, sau khi về sảnh kiểm thêm
  `tools.qa.golem.check_pair_preview(path)` trên thư mục lượt chạy.
  So tên, số chỗ và hình của B lúc vừa vào và trước Ready với A sau
  Ready. Sai khác là FAIL, thiếu khung là BLOCKED. Hai bên giống nhau
  chưa chứng minh map đúng với KR. Không dùng kết quả để chấm thắng.
- AI-DUO (`ai501.json`) dùng chung kiểm tra với AI-REPEAT; hai máy, hai
  bot tự vào khi đủ người, một trận. Dùng `qa1129-ai491/AI-PROBE/1`:
  `ai_pair_ready` ảnh 016 (31,359,224,379), `ai_pair_winners` ảnh 023
  (55,247,142,293), `ai_duo_A/B` ảnh 023/024 (56,146,142,194), ngưỡng 8.
  Ảnh tham chiếu là nội bộ, không dùng làm chuẩn gốc KR.
- MONSTER-FIRST vào trực tiếp từ tab Quái Vật (14). Dùng `monster440.json`,
  `monster_list` lấy cùng vùng và ngưỡng trên từ ảnh
  `qa1129-mon435/PEN-HIT/1/011-A-coop-picker.png` (Đấu Quái đang được chọn).
  Không bấm lại lần đầu. Chọn Cánh Cụt rồi Hải Cẩu; kiểm hai sự kiện chọn
  và hai ảnh nhỏ. Chạy kèm MAP-FIRST và MAP-SWITCH để kiểm Hợp Sức và
  phòng thường. Không tính là đã kiểm đúng đối thủ ở chế độ AI.
- Các ca đấu quái dùng tab Quái Vật (14) với `monster456.json`. Kiểm
  `preview_MonWarsBBR` ở phòng mặc định; ảnh mẫu từ mon435/MAP-FIRST,
  008-A-interrupted sau khi phòng tải xong. Golem phải mở danh sách,
  chọn hàng y=199, kiểm sự kiện chọn sau Xác nhận, rồi so ảnh nhỏ nếu có.
  Mẫu `preview_MonGolem01` từ `qa1129-full164/GOLEM-DEFEAT/1/285-A-room.png`,
  cùng vùng và ngưỡng trên. Các fixture cũ thiếu mẫu boss cần bổ sung
  trước khi chạy. Không dùng điểm từ lối Hợp Sức cũ để chấm lại lối mới.
- READY-EARLY dùng phòng thường và hai máy. Khách vào, bấm Ready khi
  thấy phòng và 585, đòi 95 trước setup, phía chủ thấy sẵn sàng, khách
  rời, ô trống, chủ rời. Chụp phòng trước bấm và lưu PNG sau bấm để tránh
  bỏ lỡ cửa sổ do ghi ảnh. Nếu 95 đến muộn nhưng chủ đã thấy Ready,
  về sảnh cả hai, đối soát DB và vẫn báo BLOCKED để dùng lại phiên.
- RC2-PET: với `qa1129-pet187.json` (Unlock All, Kami mini ở ô đầu)
  dùng cùng `permanent_pet: true` như PET-SWAP. Chỉ dịch khung tên
  +28 px khi biết trước không có dòng hạn. Giữ nguyên ngưỡng và ảnh mẫu.

**CP447.** T1 có kiểm Rust bổ trợ READY-EARLY và SHOP-SELL-NAME;
vẫn phải kiểm giao diện ở T2. Tách `CARGO_TARGET_DIR` theo worktree
khi chạy song song. Cargo nhả khóa sau biên dịch: biên dịch nhánh
khác có thể thay tệp mà test đang chạy dùng để tạo tiến trình con.
Khi T1 hết thời gian trong lần build đầu, dùng `--resume` với cùng
đầu vào sau khi máy giảm tải. Không dùng kết quả T1 để chấm Wine.
