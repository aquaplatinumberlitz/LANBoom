# P309 B3 — Bảng định nghĩa quái và tiến trình PvE trên KR 00967

Đối chiếu [#848: Start121 và spawn](f3-pve-start121-and-spawn-re.md),
[#870: HP và chuyển phase](f3-pve-boss-hp-damage-transition-re.md),
[#864: loader lưới lớn](f3-large-grid-client-loader-re.md) và
[CP405: bảng client](../content/client-data-tables.md#loaders). Tra thêm `boomkr-re/docs/kr-data.md`
cho census KR và `boom-re/docs/map.md` cho đuôi XML VN; không dùng hành vi loader VN cho KR.

IDA 9.4/Hex-Rays chạy trên bản sao scratch. IDB đầu vào có SHA-256
`ab960c78a366845a117d1f3abfbe6e9e0e92fbf3a3ce14fb103794e02a355e27`, khác digest
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1` được giao.
Image base `0x400000`, SHA-256 ảnh input do IDB lưu khớp executable KR đã pin
(`cf72da112308d9f1ca256df8089594c5f787875310933073bf6bd5ba6f70e63b`).
Các kết quả mới là `kr_static/confirmed` trên IDB thực đọc và pack đã kiểm hash; chưa đối chiếu
lại trên IDB có digest được giao. [JSON bằng chứng](../evidence/content/f3-pve-monster-table-and-stage-progression-re.json)
giữ hai digest, hash pack, locator và cách lặp phép đọc.

## Định nghĩa, mã đối tượng và hành vi

Đường StageClear từ #848 là `EA1EE0 → EBA2D0 → 1013C00 → F17BD0 → 73C4D0 → 73C790`.
`73C4D0` xóa registry script rồi dựng lại từ map; `73C790` có nhánh tạo `CGONpcBasicMon`
ban đầu và đăng ký owner −1. Xref `73F981` trong `73F7A0` gọi parser `742360`; đường cập nhật
thuộc tính `7410E0` ghi nhiều trường chung. Offset sau đây tính bằng byte từ bản ghi đầu ra,
không phải offset của packet hay object đang chạy.

| Dữ liệu XML | Nơi đọc hoặc giá trị xác minh |
|---|---|
| `type`, `class` | `742360` gọi `73FAF0 → 1377F90` để phân giải type và ghi tại `+0x00`; `class` ghi tại `+0x3C`. Bảng tên ở `4355D0` có `basicmon=4`, `bossgolem=24`, `minigolem=26`, `aibasicmon=29`, `zzolman=33`, `aizzolman=30`, `mon2ndfiremon=40`, `mon2ndsandking=43`. Type chọn loại đối tượng; class là khóa định nghĩa cục bộ và có thể lặp trong script. |
| `fromStart`, `boss`, `life` | `742360/7410E0` ghi `fromStart` tại `+0x40`, `boss` tại `+0xC8`; `life.max`, `life.anger`, `life.gageBar` tại `+0xD8/+0xDC/+0xE0`. Gauge `100EA40/100E680` lấy giá trị object qua vtable `+196/+200/+204` (#870); chưa nối đủ mọi lớp từ field init đến getter. |
| `defaultSpeed`, `listenClass` | `742360` đọc `defaultSpeed` tùy chọn qua `7400A0` vào `+0x138`; tách `listenClass` thành danh sách số tại `+0x13C`. Đơn vị tốc độ và giá trị mặc định khi thuộc tính vắng chưa pin. |
| Hành vi | `740880` đăng ký mã trigger nội bộ: `selfDie=4`, `bossAnger=9`, `selfDamaged=15`, `lastMonLeft=19`, `classAllDie=26`. `7443E0/7450C0` đọc tham chiếu `monAction` tới template `TriggerTable/ActionList` (CP405). Type, trigger ID, khóa `class` và `object_id` là các miền riêng; chưa thấy một trường wire AI ID dùng chung. |

## Wave khai trong pack

Các hàng sau là dữ liệu XML của từng mẫu `FxMap:Map/*`, không phải danh mục toàn họ. Chuỗi
`listenClass → Trigger → ActionList → CreateObj` mô tả wave bên trong map. Hậu tố `Boss`
có entry map riêng; chưa có bằng chứng quy tắc tự chuyển theo tên hoặc thứ tự entry.

| Mẫu | Định nghĩa và tiến trình khai báo |
|---|---|
| `MonGolem01` | `minigolem` class 1 có `fromStart=true`, `defaultSpeed=0`, `life.max=1`, `listenClass=101` và `noInfluenceGameEnd=true`. `classAllDie` trỏ list 100 có `setState selfDamage=1`, rồi `wait=5000`; kết thúc list không đồng nghĩa kết thúc trận. |
| `MonS2Fire03`, `MonS2Sand01Boss` | Các object điều phối class 1000 dùng `basicMon`, `boss=true`, `life.max=1` và `NoInfluenceGameEnd=1`. Những list `classAllDie` theo `listenClass` riêng tạo các nhóm 101 rồi 102; list nghe 102 có `CreateObj class=20000`. Hai định nghĩa đích lần lượt là `Mon2ndFireMon` và `Mon2ndSandKing`, có `fromStart=false`, `life.max=450`, `life.anger=150`. Sand còn có `Mon2ndSFlower` nghe class 20000, trỏ list tự nhận damage. |
| `Zzolman01`, `PopcadeA01/B01/C01` | Cùng có `ZzolmanScript/MapConfig`, `CustomTriggerTable` với event code 0/1/2/3/10/11, và các lớp `zzolman` 201/202/203 với `fromStart=false`, `life.max=1` (mẫu Zzolman01 và PopcadeB01). Các list `CreateObj` tham chiếu các lớp đó. `DefeatZzolmanNum` là 80 ở Zzolman01, 99 ở ba mẫu Popcade; `WarningZzolmanNum=99` ở cả bốn. Đọc được giá trị trong pack nhưng chưa pin code tiêu thụ hoặc điều kiện xử thua/thắng. |

## Quan hệ giữa packet và tiến trình

| S→C | Đường client và giới hạn |
|---|---|
| 121 | `DC51F0 → DC7F30` đặt mã/tên map, dynamic index và roomtype; sự kiện StageClear có `event_stage` tùy cờ `703AF0` đi qua `1244D20`. #848 nối map context tới factory `E7F830 → EEF020` (case 14 `CStageClearComponent`, 22 `CMonSeason2Component`) và đường XML riêng. Chưa chứng minh roster hay blob đuôi mang bảng quái, hoặc `event_stage` là wave index chung. |
| 153 | `E5E6D0 → E825D0`; sau blob qua `E88790`, reader lấy `4×u32,u8` ở đoạn đầu đã đọc, đặt clock qua `E13490` và nhân hai trường thời gian với 1000. Đây là init trận; chưa xác định lookup định nghĩa quái hoặc điều kiện mở wave trong đoạn này. |
| 198 | `E74410` đọc `3×u32,u8`, đặt clock qua `E13490`, gọi hook script `+204/+172`. 196/197/199 có đường đổi phase/map, reset timer và cập nhật records (#848/#870); chưa pin ánh xạ giữa các hook này, `classAllDie` và các wave cụ thể. |
| 203 | `115CBF0` đọc `u8 stage,u16 object_id,u8 owner_slot,i16 class_selector,raw[28]`. Nhánh `CGONpcBasicMon` ở `115E090` lấy dword `raw+20`; `73C650` tìm bản ghi có `+0x3C` bằng khóa rồi sao bản ghi để init qua vtable `+260`. Hai i16 đầu raw ghi đè vị trí nếu cả hai khác −1. Đây là cạnh trực tiếp đến bảng quái; không suy HP/speed trực tiếp từ raw hoặc đồng nhất `class_selector` với khóa `class`. |
| 180 | `E72490` chọn stage 20/11/23 theo ngữ cảnh và cờ. Đường result blob `175 → E78AF0` là nhánh riêng. Chưa thấy cạnh từ clear của nhóm quái đến lệnh 180 hoặc quan hệ giữa các ID stage này và map kế của ba họ. C→S 180 là writer khác (#811). |

`unknown` ở live: selector và lịch packet thật cho từng họ, owner/relay, thay đổi HP và rage,
đơn vị tốc độ, điều kiện kết thúc trận, thưởng và việc chuyển giữa hai map. Hai client Wine cần ghi
lại một mẫu mỗi họ từ khi qua Start đến clear/exit, đối chiếu khóa `raw+20`, type/class, instance ID,
trigger/list đang chạy và getter HP với 121/153/198/203/180 trên cả hai phía. Fixture local chỉ xác nhận
phản ứng của client với frame đã phát; không xác định chính sách server KR gốc.
