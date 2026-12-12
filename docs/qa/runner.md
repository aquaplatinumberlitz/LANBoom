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

- T1: Rust theo ca (`kr-service`, `kr-wire`), linter và dữ liệu KR 00967. Chỉ chấp nhận
  test Rust khớp và đạt. `QA_SERVER` là đường dẫn tuyệt đối tới BoomServer-Linux.tar.gz;
  chỉ định thư mục fxstock gốc bằng `--kr` khi cần. Geometry chỉ kiểm mã duy nhất,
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
- Tiếp tục với cùng HEAD, diff, công cụ, gói, ảnh, fixture, seed và danh sách ca;
  bỏ qua PASS, FLAKY và FAIL đã ghi. Muốn thử lại FAIL thì thêm `--retry-failed`.
  PASS sau FAIL là FLAKY. Có `pending`: kiểm biên nhận, ảnh, số dư và túi trước,
  ghi kết luận rồi lưu cờ sang tên khác. Không phát lại giao dịch vào DB người chơi.
  Đổi đầu vào thì mở run mới chỉ chạy phần ảnh hưởng. Mã ra 0 chỉ nói lô được chọn
  đạt hoặc tạo đề thành công; không có quyền tự phát hành.


## Dữ liệu thử cục bộ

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
  cũ trong khi chạy. Tách lô `unlock: true` cho RC3-1/4/5/8/14 và RC2-PET.
  S1 thường cần A chưa có boom 1602075, B chưa có 1602076 và offline khi nhận,
  A đủ Xu. Huy hiệu cần 1600033 + 1601029/30 đang đeo. Dùng DB sạch trước ca độc lập.
- Luồng Wine này dùng kr-prelogin. Làn launcher thật, thao tác chưa có recipe, máy
  ảo Windows, Internet thật và chấm cảm quan vẫn cần nghiệm thu riêng. Các mục
  đó không thể xanh nhờ chạy test server, T3 chỉ là sổ kiểm và bộ chạy các ca có sẵn.
  Không suy từ nhãn PASS của một lô sang toàn bộ Open Beta.

## Xóa vật phẩm và kiểm lại sau đăng nhập

Với S1 thường, dùng `local/runs/qa-fixtures/rc5-cycle-base.json` trên máy thử.
Chọn `--case RC3-18 --case RC3-13b --case RC3-19b` để mua, gắn/tháo, hủy xóa,
xóa, đăng nhập lại rồi tặng món khác cho B đang offline. Chọn riêng RC3-13b
thì runner mua trước nếu chưa có. Cần đúng một boom vĩnh viễn 1602075 ở ô đầu,
ảnh `delete_menu`, `delete_prompt`, `delete_password`, `empty_boom` và `exit`.

Đối chiếu túi và toàn bộ số dư trước/sau hủy. Yêu cầu đúng một biên nhận 508 cho
153198, mất đúng một dòng, không hoàn tiền. Nút Đăng nhập lại kết thúc CA.exe;
chạy lại client với cùng prefix, server và DB, kiểm ảnh ô trống cùng dữ liệu sau
đăng nhập. Đây là kiểm S1 qua kr-prelogin, không thay ca khôi phục launcher.
