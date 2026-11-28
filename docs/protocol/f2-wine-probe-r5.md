# F2: probe Wine r5 — type107, CAPong và mode F2

Đợt r5 ghi nhận bảy lượt `started-ok` trên client KR `00967`: `Coloring01`, `CAPong01`, `Zombie04`, `RescueET01`, `CAhero01`, `Clover01` và `SnowyFields01`. Controller đã ghi start, hai client load, peer và journal mở đúng map trong cửa sổ quan sát. Đây là bằng chứng `kr_runtime` cho đường khởi động trên dịch vụ Rust cục bộ; chưa xác nhận luật chơi, quyền quyết định trạng thái, AI, phần thưởng hoặc kết quả đủ ván.

Nguồn binary pin là `local/cache/kr-bin/f2f3-probe-r4/bins.json`: `git_head` `eb1696a84f93e6f40fd779718130599e831dfece`, SHA-256 `kr-service` `59e3e18bee847631146316656f3fa6723072edf1e703952cbfb58031f735e0f3`; bản sao hai client có SHA-256 `5fcb696d0c36c3b5e161c6a63bf03588f62aedf602eeea7b61941b07e9d40b09`. Môi trường là `wine-10.0-20260425 (CachyOS)`. Hash batch, capture chuẩn hóa, analyzer và cleanup được giữ trong [bằng chứng JSON](../evidence/item-families/f2-wine-probe-r5.json).

## r5c-capong

`Coloring01` (map 213) và `CAPong01` (map 192) đều `started-ok`, lần lượt có 135 TCP frame/139 sự kiện chuẩn hóa và 135/143. `capture-analyzed.json` cho thấy C→S `15` lần lượt 23 và 31; observer giữ lại 2 frame mỗi client ở `Coloring01`, 4 frame mỗi client ở `CAPong01`, body dài 31 byte. Các opcode khác và hash chính xác nằm trong JSON. `CAPong01` không còn dừng ở bước thiết lập phòng: cấu hình có từ hai `map_choices`, nên map đã được chọn và chạy qua `r1-start`; điều này chỉ giải thích vì sao blocker thiết lập một lựa chọn được gỡ trong lượt này, không phải contract server gốc.

## r5d-f2modes

Năm map `Zombie04` (1143), `RescueET01` (926), `CAhero01` (94), `Clover01` (204) và `SnowyFields01` (1045) đều `started-ok`. TCP frame lần lượt là 128, 128, 129, 131 và 127; sự kiện chuẩn hóa là 136, 136, 137, 138 và 135. Mỗi lượt có `S2C 238` bốn frame, `S2C 110` mười hai frame và `S2C 121` hai frame; phân bố đầy đủ theo opcode cùng withholding count được ghi trong JSON. `SnowyFields07` (1051) đi tới `r1-ready`, dừng trước `r1-start`, không có `capture-norm.jsonl`; cleanup vẫn ghi `scratch_removed: true` và namespace kết thúc.

## r5b-type107

Năm map `PopcadeB01` (910), `MonSnowBear07` (666), `MonGolem01` (501), `MonPen01` (536) và `Zzolman01` (1146) đều qua map menu; Team A đạt ready. Trong mỗi lượt, quan sát wire ghi `S→C 238` bốn lần với diễn giải đo được `row + 41 = 107`, cấu hình chạy với `COOP_ONE_TEAM=1`, nút Start của client được thấy và service ghi một `C→S 104`. Cả năm lượt sau đó dừng ở gate một team phía service, đang chờ `allow_coop_single_team_start`. Không có normalized capture; đây là quan sát đường chạy của service Rust trong batch này, không phải bằng chứng authority của server gốc. Hash controller, `service/rust-events.jsonl` và cleanup của từng map nằm trong JSON.

## Giới hạn và tái lập

`capture-analyzed.json` dùng analyzer ở chế độ host A; nhãn authority và các câu hỏi gameplay vẫn `unknown`. `started-ok` chỉ bao phủ start/load/peer/journal trong cửa sổ đo. `S→C 238`, `C→S 104`, `row + 41 = 107` và gate single-team được ghi như các quan sát của batch type107; không suy ra ý nghĩa wire rộng hơn.

Từ gốc checkout, các lệnh sau tái lập kiểm tra hash và phân tích bảy capture:

```bash
sha256sum local/cache/kr-bin/f2f3-probe-r4/bins.json
for run in r5c-capong/{Coloring01,CAPong01} r5d-f2modes/{Zombie04,RescueET01,CAhero01,Clover01,SnowyFields01}; do
  python3 tools/kr_f2_f3_capture_analyzer.py --host-a "local/runs/f2f3-wine-probe/$run/capture-norm.jsonl"
done
python3 -c 'import json; json.load(open("docs/evidence/item-families/f2-wine-probe-r5.json"))'
```

Các file raw của lượt chạy nằm dưới `local/runs/f2f3-wine-probe/`; bằng chứng cleanup của mọi lượt liệt kê đều ghi `scratch_removed: true` và `namespace_ended: true.
