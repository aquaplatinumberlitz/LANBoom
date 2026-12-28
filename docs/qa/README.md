# LANBoom QA — tiếp quản, kiểm lỗi và bàn giao

Đọc [STATUS.md](STATUS.md) trước khi test. Đây là báo cáo tổng hợp duy nhất cho
Codex và các agent/tester, cập nhật khi chuyển nhóm hoặc kết thúc đợt sửa lớn. Chạy từ gốc repo:

```bash
python3 -m tools.qa.status qa1138-pair qa1138-exp qa1138-final qa1138-retest
```

Thay danh sách bằng các lô đã rà đúng build và còn hiệu lực. Có thể
dùng `run:case` (ví dụ `qa1129-clock130:BOSS-TIMEOUT`) khi đổi cách
chấm một ca khác cùng phiên. Ghi lý do và giữ kết quả bị thay thế bên
dưới bảng. Không dùng lọc ca để bỏ qua lỗi hợp lệ. Hai kết quả trái
nhau trên cùng ID thành FLAKY. Chỉ thêm FAIL trực tiếp có bằng chứng cùng bản;
không chuyển FAIL chẩn đoán thành lỗi game. Khi đổi gói, client, oracle hoặc logic,
loại lô bị ảnh hưởng và chạy lại. Lệnh chỉ thay bảng giữa hai mốc; cập nhật
build, lỗi duy nhất, bằng chứng, giới hạn và bước tiếp theo trong phần chữ. Giữ
lịch sử riêng, không lấy PASS từ checkpoint cũ.

Dành cho Codex và tester mới. Mục tiêu: mở lại được **đúng ca đang dở** mà
không cần lịch sử chat. Đây là hướng dẫn vận hành, không phải báo cáo nghiệm thu.
Quy tắc ở [AGENTS.md](../../AGENTS.md); ưu tiên và blocker ở [PLAN](../PLAN.md#dashboard).

Codex tự quyết định golden, oracle và fixture khi có đủ bằng chứng, nhưng phải ghi
nguồn, hash, acceptance criteria và giới hạn vào STATUS hoặc run record. Trước khi
tạo lô mới phải tìm lại toàn bộ evidence handoff và probe riêng trong `local/`;
không kế thừa PASS khác build/hash, không xóa hoặc dọn raw cũ, và không dùng probe
chỉ có lifecycle/packet để đóng ca semantic. Nếu bất định thực sự về luật chơi,
phạm vi nghiệm thu hoặc cách phân biệt harness với gameplay thì giữ BLOCKED/NOT
TESTED, lưu bằng chứng tối thiểu rồi hỏi chủ dự án.

## Bắt đầu trong 5 phút

1. Đọc hai nguồn trên. Khi bắt đầu và mỗi lần chuyển nhóm QA, dùng STATUS và bằng chứng
   đã ghim, không đọc hoặc chờ inbox. Codex sở hữu toàn bộ việc tìm kiếm, tạo, đối chiếu và tự duyệt
   golden UI/L10n, ảnh, luật KR, video/Wiki/asset và DB fixture. Mọi golden mới phải ghi
   nguồn, URL hoặc locator, ngày/hash, phạm vi và giới hạn; không tự chấm mù. Xác minh sai
   lệch trên client trước khi sửa. Từ gốc repo chạy các lệnh chỉ đọc bên dưới. Nếu đang ở
   worktree, đọc sổ bàn giao tại **checkout chính**. Không có sổ thì dùng
   checkpoint, issue/PR và báo cáo gần nhất. Không mặc định một ca đã đạt.
2. Xác định người đang chạy, worktree, nhánh, HEAD, thay đổi chưa commit, job
   và khóa Wine. Không giành phiên, dừng job hay chỉnh nhánh của agent khác.
   Nếu còn `cargo test`, chờ kết thúc hoặc dùng `CARGO_TARGET_DIR` riêng khi
   build bản sửa. Cargo nhả khóa trước khi chạy hết test; thay tệp chạy lúc
   đó có thể làm ca tự khởi động lại qua `current_exe()` lỗi ENOENT, rồi nhiều
   ca dùng chung khóa báo `PoisonError`. Kiểm lỗi đầu trước khi đếm lỗi game.
   Trước lô mới, kiểm tra `df -h /home /mnt/m2sata`; giữ ít nhất 150 GiB trống
   trên `/home` (khuyến nghị 180 GiB trước Wine). `rust/target` nên dùng cache
   chung trên `/mnt/m2sata` qua symlink, không tạo target đầy đủ cho mỗi worktree.
   Không chạy hai cargo build/test lớn cùng lúc; nếu cần song song, đặt
   `CARGO_TARGET_DIR` riêng trên phân vùng phụ và ghi rõ trong run. Khi chạy lô
   chung, dùng `flock local/runs/codex-orchestrator/.cargo-build.lock` trước
   lệnh Cargo để lượt sau tự chờ thay vì link trùng.
3. Tìm ca chưa xong đầu tiên trong báo cáo cùng build. Thiếu build, lệnh hoặc
   dữ liệu thử thì ghi rõ thứ thiếu và tiếp tục phần độc lập. Không dựng lại từ đầu.

```bash
git worktree list
git status -sb
git rev-parse HEAD
tail -n 25 /home/admin/boom/repos/boom-kr-server/local/runs/codex-orchestrator/STATE.md
python3 tools/checkpoints.py latest
```

Ví dụ tra ca chọn đội sớm và chạy lại kiểm tra server từ worktree chứa bản sửa:

```bash
python3 tools/checkpoints.py show CP415
python3 tools/checkpoints.py evidence CP415 --limit 10
cargo test --manifest-path rust/Cargo.toml --locked -p kr-service --lib early_team_waits_for_setup
```

Kiểm số test thực chạy, không chấp nhận bộ lọc khớp 0 test. Đây chỉ là kiểm server.
Có thể tra các mẫu ở `local/runs/qa-early-1119/`, `qa-fanfare-1117/` và các
lượt gốc trong `local/runs/qa-boom-1101/` trên máy giữ bằng chứng. Script thử
có thể dùng đường dẫn cục bộ, DB đặc biệt hoặc số đánh dấu. Đọc trước khi dùng.
Hai tài liệu lịch sử trên máy dự án: `/home/admin/boom/LANBoom-QA-FINAL-PROPOSAL.md`
và `/home/admin/boom/LANBoom-QA-HANDOFF-TO-CODEX.md`. Dùng yêu cầu mới hơn khi mâu thuẫn.

## Phân bổ và chọn phép kiểm

Dành khoảng **70% QA và sửa lỗi; 15% tự động hóa; 10% refactor Rust; 5% báo cáo và bàn giao**.
Vừa chơi vừa chuẩn hóa. Đọc [cách chạy](runner.md) để tiếp tục ca dở.

### Hàng đợi mode ưu tiên hiện hành

Theo chỉ đạo ngày 18/12, mọi lô gameplay trước Shop phải ưu tiên các mode nhiều
người và hệ thống có rủi ro crash, mất đồng bộ hoặc sai kết quả theo thứ tự sau:

| Mức | Nhóm | Ca chính | Điều kiện đóng nhóm |
|---|---|---|---|
| P0 | PvP thường | `PVP-FOUR`, `PVP-SIX`, hòa, bỏ trận, đổi chủ và thưởng | Chơi trọn trận trên các map đại diện, kết quả/DB/lobby khớp hai phía |
| P0 | Đấu rank / Siêu cấp | `RANKED-SUPER` | Ghép trận, luật thắng/thua, điểm/hạng, mùa và vào lại sau trận không sai |
| P0 | Monster | `PVE-MOBS`, roster/hit/defeat và đồng bộ Golem | Mỗi mục tiêu và đường thắng/thua được kiểm hành vi thật, không chỉ relay |
| P0 | Boss / Săn thủ lĩnh | `PVE-BOSS`, `BOSS-*`, `CAPTAIN-*` | Boss đổi pha, sát thương, mất thủ lĩnh, cứu, rời trận, thưởng và settlement đúng |
| P0 | Giải đấu | `TOURNAMENT-BRACKET` | Nhánh, lượt, chuyển nhánh, loại, thưởng và khôi phục sau reconnect đúng |
| P1 | Quảng trường | `PLAZA-SQUARE` | Đồng bộ cư dân, di chuyển/cổng khu, Shop và quay lại sảnh không mất phiên |
| P1 | Quảng trường & Câu cá | `PLAZA-FISHING` | Cast/bite/catch, vật phẩm và tiền thưởng đúng một lần, hết phiên vẫn lưu |
| P1 | Map sáng tạo | `CUSTOM-MAP` | Validate, quota/quyền, lưu/chọn, đồng bộ map và chơi trọn mục tiêu |

Các ca mới được đăng ký trước khi chạy để không bỏ sót coverage. Ca runtime chưa
có recipe chung phải ghi `NOT TESTED` hoặc `BLOCKED`; không dùng bằng chứng cũ
khác hash để đóng ca hiện tại. Chỉ sau khi nhóm này ổn định mới chuyển trọng tâm
sang Shop, item và trang phục; kiểm tĩnh và hồi quy nhỏ vẫn chạy song song.

### Item dùng trong trận trước Open Beta

Không cần chơi thủ công từng SKU, nhưng cũng không đủ nếu chỉ thử một món. Bộ QA
phải kiểm toàn bộ danh mục bằng catalog/static scan và chọn ít nhất một mẫu runtime
cho từng cơ chế xử lý. Các ca bắt buộc đã đăng ký trong `tools/qa/cases.py`:

| Ca | Mức | Cơ chế phải chứng minh |
|---|---|---|
| `ITEM-NEEDLE-SELF-RESCUE` | P0 | Bị kẹt → Ctrl dùng Kim tự thoát, trừ đúng một lượt, peer thấy trạng thái và trận tiếp tục |
| `ITEM-SHIELD-BLOCK` | P0 | Đo đúng số lần chặn, tiêu hao và hết hiệu lực theo KR; trạng thái trap/death không nhân đôi ở peer |
| `ITEM-SENSOR-USE` | P1 | Nhặt/dùng La bàn hoặc Sensor, hiệu ứng, thời hạn và hết hạn đồng bộ hai phía |
| `ITEM-VEHICLE-HIT` | P1 | Nhặt xe, di chuyển/tăng tốc, một đòn làm mất xe, đòn sau theo quy tắc chết bình thường |
| `ITEM-DART-RUNTIME` | P1 | Dùng Phi tiêu, phát `127/sub0` và `138`, peer nhận `172`, trận không văng |
| `ITEM-SPRING-RUNTIME` | P1 | Dùng Spring, phát `127/sub2`, peer nhận `170/sub2`, trận không văng |

Sau khi các mẫu P0/P1 trên PASS, dùng equivalence partitioning để rà các item còn
lại theo lớp: tăng chỉ số (bom/lửa/giày), hành động (Kim), phòng thủ (Khiên),
cảm biến (Sensor/La bàn), xe/thú cưỡi, cứu hộ và item đặc thù Monster/Boss.
Mỗi lớp cần một mẫu cho spawn trong map, một mẫu dùng thực tế và một kiểm bất biến
trước/sau. SKU cùng cơ chế và cùng mapping sprite được quét static; chỉ item có
logic riêng, timing riêng hoặc opcode riêng mới cần thêm runtime case. Item chưa có
fixture hoặc recipe phải giữ `BLOCKED`/`NOT TESTED`, không suy PASS từ catalog.

- Theo rủi ro, ưu tiên văng, mất kết nối, sai giao dịch và chức năng nhiều phụ thuộc.
  Chia nhóm theo cơ chế xử lý, không chỉ theo tên tab. Kiểm đúng ý nghĩa: thắng vì
  hoàn thành mục tiêu; vật phẩm mua được phải gắn, dùng và tháo được.
- Khi thiếu chuẩn KR, kiểm bất biến và quan hệ trước/sau: hủy không đổi tiền hay đồ,
  gắn rồi tháo phục hồi trạng thái, vào lại giữ dữ liệu, hai bên thấy cùng kết quả.
  So tối đa năm nguồn khi có: UI, packet, server, DB, client thứ hai.
- Từ một lỗi phải tìm **cả họ lỗi**: 97 sớm → đổi nhân vật/map, Ready và Start sớm;
  Huy hiệu → các ô cùng cơ chế; thưởng PvP → PvE, boss, hòa, bỏ cuộc, lên cấp,
  nhiều ván; nón → cả nhóm ánh xạ; Guest → mọi hướng chuyển tài khoản.
- Dùng lại ảnh/log/capture/DB cũ để thử bộ chấm offline. Ghi nguồn chuẩn, build,
  vùng ảnh và độ lệch; tách chính sách LANBoom khỏi luật KR. Ưu tiên Rust và dữ liệu
  trước Wine. Làm một baseline RC3 và RC2 trên bundle có sẵn, đối chiếu RC4 và bản sửa.
  Sau đó chỉ chạy ngược hoặc gây sai có kiểm soát khi cần xác minh cảm biến, nghi
  đạt sai, thay đổi lớn hoặc máy bỏ sót lỗi người chơi phát hiện. Không build lại hàng loạt.
- Không soak dài, không crawler click tự do, OCR toàn màn hình liên tục hay dashboard riêng.
  Ghi rõ mẫu đã đo và tổ hợp chưa chạy, không cam kết tỷ lệ bắt lỗi khi chưa đo.

### Chính sách coverage vật phẩm trong trận

Không cần chạy một trận riêng cho mọi SKU nếu nhiều SKU dùng cùng một cơ chế. Trước
khi mở Wine, phải kiểm **100% catalog**: ID, tên, giá, tiền tệ, nhóm, slot, điều kiện
sở hữu, hạn thuê, sprite/mapping và trạng thái dữ liệu. Khi chạy runtime, kiểm **100%
cơ chế khác nhau** bằng mẫu đại diện pairwise theo mode, map, người dùng và trạng thái
phòng. Mỗi item vẫn có ca riêng nếu có opcode, timing/charge, expiry, giới hạn nhân vật
hoặc mode, hiệu ứng peer, giao dịch, lịch sử crash/disconnect, hay hành vi đặc biệt mà
mẫu khác không bao phủ.

Mỗi mẫu runtime phải kiểm pickup → dùng → kết quả gameplay → góc nhìn peer (nếu có) →
thắng/thua hoặc chết → relogin; thêm đường thất bại khi thiếu điều kiện, hủy hoặc dùng
đúp. Không suy PASS cho toàn bộ SKU từ một sprite hoặc một item đại diện. Item chưa đủ
oracle duration/expiry/peer giữ BLOCKED; thiếu pickup giữ BLOCKED theo harness và không
được ghi thành FAIL gameplay giả.

Các ca đã đăng ký nhưng chưa có recipe runtime hoặc fixture (hiện gồm Oxygen,
Nitro, Fuel, HollowBomb và CookieRoller) phải dừng ở `NOT TESTED` trước khi mở
Wine. Runner không được chạy chuỗi phòng chung rồi suy PASS từ việc vào trận.


### Quyền tự duyệt golden và tháo gỡ BLOCKED

Codex là chủ sở hữu golden trong toàn bộ QA: tự tìm kiếm, tạo mới, đối chiếu và phê duyệt
golden UI/L10n, ảnh tham chiếu, luật chơi KR và DB fixture; không phụ thuộc agy hoặc chờ
`CODEX-INBOX.md`. Golden phải có nguồn độc lập, hash/mask hoặc locator, ngày kiểm tra và
phạm vi áp dụng. Với UI/L10n, mở ảnh render thực tế đối chiếu `clients/kr-00967` hoặc
bảng L10n đã duyệt trước khi ghim vào runner. Với luật chơi, ưu tiên kiểm client qua IDA;
chấp nhận từ hai nguồn độc lập khớp nhau hoặc một nguồn uy tín rõ ràng không mâu thuẫn,
đồng thời ghi mức tin cậy. Với ca thiếu fixture, tạo DB mới đúng schema bằng seed/GM API
hoặc `boom-server`, không giữ BLOCKED chỉ vì fixture cũ lệch schema. Không nâng ca thành
PASS nếu bằng chứng chưa đủ; giữ nguyên mọi FAIL/BLOCKED lịch sử và ghi lý do thay đổi.

Theo chỉ đạo chủ dự án ngày 23/12/2026, Codex được **toàn quyền quyết định oracle,
golden và fixture** mà không cần xin duyệt lại. Mỗi quyết định phải ghi trong
`docs/qa/STATUS.md` hoặc evidence kèm nguồn, hash, locator/crop, ngày, phạm vi và giới hạn;
không dùng quyền này để bỏ qua acceptance criteria hoặc biến thiếu bằng chứng thành PASS.
Nếu sau các probe bounded và đối chiếu độc lập vẫn có điểm quá khó hoặc chưa đủ chắc chắn
để chọn oracle/golden/fixture, Codex phải ghi rõ phần chưa chắc, bằng chứng đã có và câu hỏi
cụ thể rồi hỏi lại chủ dự án; trong lúc chờ chỉ giữ `BLOCKED`/`NOT TESTED` đúng lý do và tiếp
tục các ca độc lập không phụ thuộc quyết định đó.

## Chế độ ưu tiên QA bổ sung theo chỉ đạo chủ dự án (18/12)

Theo chỉ đạo chủ dự án ngày 18/12/2026 ([`ladder-priority-qa-20261218.json`](../evidence/owner-directives/ladder-priority-qa-20261218.json)),
bốn chế độ sau được nâng lên **hàng ưu tiên test kỹ trước Open Beta**, ngang hàng với
**PvP thường**, **Săn quái / Boss hợp sức** và **Săn thủ lĩnh**:

1. **Đấu Rank / Siêu cấp (Ladder):** vào kênh Siêu cấp, kiểm điều kiện kênh & 6 map chuẩn `LadderMapGroup` (`Camp08`, `Factory07`, `Forest07`, `Village10`, `Tomb12`, `Patrit14`), ghép trận / mở phòng 100 ms nhiều máy, kết quả thắng/thua/hòa/rớt mạng và lưu điểm/bậc hạng trong DB sau đăng nhập lại.
2. **Giải đấu (Tournaments):** vào kênh / đóng phí tham gia, chia nhánh 8 đội, diễn biến trận, trao thưởng và lưu DB không cộng trùng.
3. **Quảng trường & Câu cá (Plaza & Fishing):** vào Quảng trường / Hồ cá, đồng bộ di chuyển/tương tác nhiều máy, thả/thu cần câu, phần thưởng và túi đồ/DB sau đăng nhập lại.
4. **Map sáng tạo (Custom Map Creator):** mở Nhà sáng tạo, tạo/lưu/tải map tự vẽ, tạo phòng và thi đấu 100 ms nhiều máy trực tiếp trên map tự tạo.

- **Nguyên tắc:** Thêm ca kiểm có giới hạn vào bộ QA giống các nhóm lõi, không tự chấm PASS từ kiểm tĩnh và không cộng điểm chéo build.

## QOL đã duyệt trước Open Beta

Triển khai và kiểm runtime đủ Q01–Q12 sau P0 gameplay và Shop. QOL chiếm tối đa 15% tổng công sức, nằm trong
ngân sách hiện có. Khi tới nhóm tương ứng, đọc mã và thử tính năng hiện tại
trước khi sửa. Dùng lại thao tác và phiên Wine tương thích, không đổi build
giữa lô. Tách PR QOL khỏi sửa lỗi và refactor. Kiểm ca gốc và ca liền kề,
ghi tiến độ cùng bằng chứng ở [STATUS](STATUS.md), không tự phát hành.

| ID | Nhóm và tính năng | Kiểm hồi quy trong lô tương ứng |
|---|---|---|
| Q01 | Chat: `!help`, lệnh và tính năng ẩn | Chỉ gợi ý lệnh khả dụng theo phòng, quyền và chế độ bot. Kiểm trả riêng, chat thường và `!bot help`. |
| Q02 | Sảnh: `!online`, `!room` | Đối chiếu số người và phòng trước/sau vào, rời, đổi chủ và ngắt kết nối. Tách người với bot. |
| Q03 | Multiplayer: `!ping` cá nhân | Kiểm riêng từng máy, đơn vị ms, thiếu mẫu và kết nối lại. Không lấy độ trễ loopback thay RTT tới server. |
| Q04 | Phòng: nhớ map gần nhất theo mode | Đổi mode rồi quay lại, map bị gỡ và đổi tài khoản. Không chọn map ngoài mode. |
| Q05 | Phòng: nhớ cấu hình và bot | Tạo lại phòng, đổi chủ, tắt bot hoặc giảm số ô. Tôn trọng chính sách server và lựa chọn cá nhân. |
| Q06 | Lifecycle: thông báo khi Alt+Tab | Kiểm mất/lấy lại tiêu điểm, không báo trùng hay giành focus; đối chiếu Wine và Windows. |
| Q07 | Launcher và game: lỗi có hướng xử lý | Kiểm lỗi kết nối, phiên và giao dịch bằng VI/EN/KO. Không gợi ý mua lại khi chưa biết giao dịch đã ghi chưa. |
| Q08 | Hỗ trợ: nút xuất báo cáo lỗi tự động | Kiểm file xuất với dữ liệu mồi, chỉ cho phép trường an toàn; loại tài khoản, bí mật, địa chỉ và đường dẫn riêng. |
| Q09 | Launcher/BoomServer: đơn giản hóa trạng thái | Một chỉ báo nhất quán khi mở, sẵn sàng, mất kết nối, thu về tray và hiện lại. |
| Q10 | UI: sprite lỗi rõ rệt | So từng vùng với nguồn KR do Codex tự thu thập, ảnh render và hash golden; rà các biến thể dùng chung ánh xạ. |
| Q11 | Shop: thông báo đúng lý do không mua được | Thử thiếu tiền, hết ô, chưa sở hữu nhân vật, món trùng và mua hợp lệ. Kiểm thông báo, tiền và kho sau đăng nhập lại. |
| Q12 | Kết quả: `!stats`, `!last` | Đối chiếu sổ trận sau thắng, thua, hòa, thoát, đăng nhập lại và khi chưa chơi. |

## Mỗi lỗi để lại một ca chạy lại được

1. **Chốt kỳ vọng trước khi sửa.** Gán ID ổn định, mức độ, đầu vào, trạng thái
   đầu/cuối, thao tác, tín hiệu chờ, thời hạn, điều kiện đạt và nguồn đối chiếu.
   Ghi rõ luật KR đã xác minh hay lựa chọn của LANBoom.
2. **Tái hiện.** Dùng cùng ca trên bản lỗi sạch và bản sửa. Lưu ảnh, mốc thao tác,
   log hai phía và dữ liệu liên quan. Nếu bản cũ không lỗi, báo số lần quan sát
   và điều kiện đã thử; không tính vào số lỗi đã chứng minh sửa được.
3. **Khoanh vùng.** Phân biệt lỗi của game, bộ điều khiển test, dữ liệu thử và
   máy chạy. Ví dụ mã 10: đối chiếu heartbeat, lý do đóng luồng và thao tác cuối.
   Với `soft_guard_ignored`, chỉ kết luận khi đúng phiên, đúng thao tác và opcode.
4. **Sửa và khóa hồi quy.** Thêm test nhỏ nhất bắt được nguyên nhân. Với lỗi
   giao diện/tương tác, giữ cả kịch bản client và tiêu chí chấm. Dùng chung
   thao tác đăng nhập, mua, vào phòng, chơi, về sảnh; tách dữ liệu ca khỏi mã
   điều khiển. Không tạo bản sao toàn bộ script cho từng lượt.
5. **Kiểm lại.** Chạy ca gốc, ca liền kề và đường thất bại trên gói thật.
   Đóng ca khi đúng cả hành vi và dữ liệu. Ghi riêng tình trạng kiểm local,
   CI, merge và nghiệm thu gói. Không suy ra gói đã đạt từ PR xanh.

## Test Pyramid và quy tắc verdict chuẩn hóa (27/12/2026)

Để chặn lỗi người chơi gặp thật mà không phải chạy full match cho mọi thay đổi nhỏ, QA chia thành **5 tầng rõ ràng** (công cụ: `tools/qa/pyramid.py`, `tools/qa/pvp_smoke.py`, `tools/test_qa_pyramid.py`):

| Tầng | Khi nào chạy | Nội dung & bất biến bắt buộc |
|---|---|---|
| **1. Fast (unit / property)** | Mọi thay đổi code | State machine & bất biến: không đặt bom trước GO (`ROUND_START_FREEZE_MS >= 3000`), chết đồng thời/trap đồng thời không có winner (`Outcome::AllDead`), draw không có `PERFECT`, pending death/trap chặn settlement, pickup không consume hai lần, result phát đúng một lần, `lucci_rate300`, `pickup165_lucci` 32B, `pvp_dart_report122_does_not_hit_f3_guard`, `full_game_duplicate_needle_pickup_does_not_disconnect`, `aqua05_captured_31byte_bomb118`. |
| **2. Integration** | Khi sửa codec/handler/map/item | Packet codec, queue, timeout, reconnect, duplicate/reorder; kiểm `effect/duration/charge/reset`; preflight map/object/drop (`tools/audit_maps_layer1.py` + `tools/qa/pyramid.py`), tách rõ `drops` và `pack_items` (không coi catalog là drop table). |
| **3. Smoke (`PVP-SMOKE-1V1`)** | Bắt buộc mỗi build/PR có tác động runtime | Vòng đời 1v1 ngắn (`<= 90s`, seed cố định): `login → room → ready → countdown → GO → move → bomb → combat → trap/death → result → return room → round 2 → relogin`. Chấm nhanh bằng `python3 -m tools.qa.pvp_smoke --eval-events <rust-events.jsonl>` (tách theo `stream_id`, không tự tuyên bố `no_bomb_before_go` khi thiếu timestamp). |
| **4. Targeted regression** | Theo nhóm bị ảnh hưởng | Combat/result (`win/lose/simultaneous death/timeout draw`), Trap/Bond (place/trigger/bubble/bomb/exhaustion/peer/reset), Items (Bomb, Fire, MaxPower, Needle, Shoe, Roller, Dart, Oxygen, Scanner, Trap, Bond, xe), Maps (`Village10`, `Patrit14`, `Camp08`/`LJ_Camp08`, `Forest07`, `Factory07`, `Xmas06`). |
| **5. Nightly matrix / soak** | Định kỳ / trước phát hành | Đa map/item/client (2/4/6/8 khi cần, human-vs-bot & bot-vs-bot), seed cố định; bắt disconnect, queue expiry, state stuck, missing result, DB mismatch, crash/UD2; lưu seed, hash build, packet trace, ảnh và report. |

- **Visual / client oracle:** Không được kết luận gameplay `PASS` chỉ từ packet/server/DB. Các ô bắt buộc lưu bằng chứng ảnh (và ghi rõ `manual_review` nếu chưa OCR/pixel tự động): `countdown/GO`, `lucci_popup`, `item_icon`, `trap_bubble`, `water_splash`, `result_banner (WIN/LOSE/DRAW/PERFECT)`, `result_panel`, `map_objects`, `return_to_room`. **`PERFECT` chỉ là cách trình bày ở client** (1v1 thắng luôn không có người chết cùng đội → `PERFECT`, 2v2+ có đồng đội chết mới `WIN`), không suy ngữ nghĩa từ rank packet nếu thiếu golden authoritative.
- **Golden & map preflight:**
  - Namu Wiki (`/home/admin/boom/kr-namu-wiki`) là golden cho luật chung; **`Patrit14`** kiểm cứng **138 block = 26 pushable (`Tile04_Box/Box03`) + 112 immutable**.
  - **`Xmas06`** đối chiếu KR `docs/content/census.json`: chỉ rơi vàng (`LucciBronze/Silver/Gold/Pocket*`) là đúng gốc KR-00967, không phải bug.
  - Bộ video/frame golden được ghim ở [`docs/evidence/content/online-pvp-visual-golden.json`](../evidence/content/online-pvp-visual-golden.json): `LwPjLWUm_g8` cho flow/visual 1v1 no-shop và `kBLnuerQ6EQ` cho visual 4 người trên Patrit. Đây chỉ là **observational golden**; **không** dùng làm oracle cho packet/DB, timing nội bộ hoặc luật đẩy hộp `Patrit14`.
- **Quy tắc verdict mới (giữ nguyên toàn bộ lịch sử và mẫu số `207`):** phân biệt rõ `PASS`, `PASS-SCOPED`, `FAIL`, `BLOCKED`, `NOT TESTED`, `FLAKY`. Không nâng `PASS-SCOPED` thành `PASS` khi charge/reset/peer/result chưa đo. Bug code nhỏ có thể đóng bằng unit/integration regression; tính năng combat/result cần targeted full-flow + visual; build/release chỉ gọi **full gameplay PASS** khi `PVP-SMOKE-1V1`, các targeted P0, visual oracle và post-match lifecycle đều `PASS`.

## Chọn lô ngắn nhất đủ phát hiện lỗi

| Tầng | Khi nào | Phạm vi |
|---|---|---|
| T1 · 1–3 phút | Khi sửa | Rust đúng module, bất biến giao dịch, đối chiếu danh mục và dữ liệu gửi, linter chữ. Không mở Wine. |
| T2 · 5–15 phút/lô | Khi có bản thử | Chạy ca liên quan trên client thật. Chọn A, B, C bên dưới và các luồng giao nhau. |
| T3 · 30–45 phút, tối đa 60 phút/lô | Ứng viên Open Beta | T1 đầy đủ, A/B/C, PvP và tặng hai máy, EN/KO, đối chiếu các lô mode, Shop và môi trường phát hành. |

Các mốc là mục tiêu, tách thời gian build, khởi động và chạy ca. Quá hạn thì ghi
`NOT TESTED` cho phần còn lại và mở lô sau. Không chạy soak dài. Các kiểm tra
workspace, CI, Windows và Internet của M8 vẫn theo [quy tắc repo](../../AGENTS.md).
Lệnh và giới hạn tự động hóa: [runner](runner.md).

| Làn | Phải quan sát trực tiếp |
|---|---|
| A · Launcher | Gói LANBoom/BoomServer thật. Guest → Shop → thoát → Account có ID khác tên hiển thị. Tray, khôi phục, cảnh báo đóng, mở lần hai không restart server. Không thay bằng kr-prelogin. |
| B · Shop và túi | Giá và tiền trước/sau đúng một lần, kể cả lúc còn ở Shop. Mua → túi → đeo → dùng trong trận → máy bên kia thấy → tháo → đăng nhập lại. Thử thiếu tiền, hủy, xóa, tặng, hết hạn và túi đầy. |
| C · Phòng và trận | Tạo/vào → đổi đội/map → Ready → chơi → bảng kết quả → về phòng → ván hai → ra sảnh. Thêm đổi chủ, người rời trận, ngắt và vào lại. So kết quả từng người với giao dịch đúng trận. |

`GEAR-CYCLE` và `GE-BUG-013` dùng recipe `gear-cycle` và `chardeco-layers`.
Fixture private phải khai báo từng SKU, slot native, vị trí ô túi, tọa độ tháo,
lớp (`boom`, `hat`, `shirt`, `glasses`, `wing`, hoặc `motionblur`) và crop golden
KR độc lập. Runner luôn kiểm gắn → ảnh local/peer → tháo → khôi phục DB; thiếu
golden hoặc thiếu lớp thì ghi `BLOCKED`, không suy PASS từ packet/catalog.

**Giảm tổ hợp:** giữ các ca từng gây lỗi. Sau đó chọn cặp hợp lệ giữa loại tài
khoản, Unlock All, mode, map, nhân vật và trang bị. Ghi tổ hợp chưa kiểm. Với
mỗi đường chuyển dễ lỗi thử bấm sớm, bấm lặp và thoát giữa chừng bằng chuỗi
ngắn có thể phát lại. Không click ngẫu nhiên. Không thay mục tiêu kiểm từng mode
bằng một số trận đại diện.

### Chính sách kiểm item trong trận trước Open Beta

Không chạy thủ công từng SKU trong một trận. Cách đó tốn nhiều giờ nhưng vẫn
không chứng minh được các SKU dùng chung một đường xử lý. Thay vào đó:

1. **Quét toàn bộ dữ liệu:** `CATALOG` phải kiểm mọi dòng Shop và drop table:
   item ID, loại, giá, tiền tệ, sprite key, slot, điều kiện nhân vật, hạn thuê,
   stack/charge và map xuất hiện. Một SKU không có đường ánh xạ hoặc có cảnh báo
   phải giữ `FAIL`/`BLOCKED` riêng; không suy theo món cùng tab.
2. **Chạy thật toàn bộ cơ chế:** mỗi đường packet/effect khác nhau phải có ít
   nhất một SKU đại diện trên client thật, hai phía khi có đồng bộ, và kiểm
   pickup → dùng → hiệu ứng → charge/stack → kết quả → relogin. Các item từng
   gây crash, disconnect, sai giao dịch, sai sprite hoặc có packet riêng phải
   kiểm **đúng SKU**, không dùng mẫu thay thế.
3. **Bộ P0 bắt buộc:** Kim/Niddle (tự cứu và cứu đồng đội), Khiên/Shield (đủ
   số lần chặn), Sensor/센서 고글 (ứng viên hiển thị vùng nổ và góc nhìn peer),
   Scanner/투시경 (cơ chế riêng, không gộp với Sensor), Bond/Dart/Trap,
   Bomb/Fire/MaxPower, Shoe/Roller/Punch, Vehicle/Airship, RemoteBomb và Drill.
   Chạy các nhánh này trong PvP, Monster và Boss/Săn thủ lĩnh khi mode cho phép;
   item map-specific phải được kiểm trên map sinh ra nó. Provenance ứng viên
   nằm ở `docs/qa/golden/item-runtime-sources.json`; chưa có bằng chứng runtime
   thì giữ `BLOCKED`.
   `ItemPotion` (kind `147`) hiện chỉ có bằng chứng catalog/drop. Nó chưa có
   `ItemUseKind`, parser `127/sub0` hoặc policy charge trong server battle hiện
   tại, nên không được ép vào fixture trận để tạo PASS giả. Giữ kiểm dữ liệu
   Shop/drop và mở ca runtime riêng chỉ khi có bằng chứng client KR về một
   đường packet/effect hợp lệ.
   Với Scanner, fixture semantic có thể thêm `negative_hidden_item_cell` ở
   khoảng cách ngoài bán kính được tuyên bố; runner phải thấy ô trong phạm vi
   đổi và ô âm không đổi trước khi ghi nhận bằng chứng reveal. Kết quả này
   vẫn chỉ là bằng chứng hành vi cục bộ, chưa tự đóng các yêu cầu thời hạn,
   charge, peer và reset vòng.
4. **Biến thể còn lại:** những SKU chỉ khác sprite, tên, màu hoặc thời hạn có
   thể dùng pairwise representative sau khi catalog và ánh xạ sprite đã PASS.
   Mỗi nhóm vẫn phải có một SKU vĩnh viễn, một SKU thuê/hết hạn (nếu có), một
   SKU bị khóa nhân vật và một SKU ở biên giá/stack khi các thuộc tính đó tồn tại.

`PVP-RESCUE` chỉ chứng minh nhánh cứu đồng đội và không tự đóng nhánh Kim tự
cứu. `ITEM-DRILL-RUNTIME` và `ITEM-REMOTE-BOMB-RUNTIME` phải nhận được pickup
`124/165` trước khi chấm hành vi; thiếu pickup là `BLOCKED`, không được đổi thành
`PASS` vì server đã vào trận. Báo cáo phải tách rõ `data`, `display` và
`behavior` cho từng nhóm item.

**Ví dụ `ROOM-TEAM-EARLY`:** sau yêu cầu 585, chọn màu khi nút dùng được nhưng
trước khi ghi xong setup. Xác nhận yêu cầu 97 đến trong khoảng này, cả hai máy
thấy màu cuối server nhận, không văng, chơi được và trở về phòng. Bấm hai lần
mà client chỉ gửi một yêu cầu thì chưa kiểm được hai yêu cầu liên tiếp.

**Chuỗi PvP → Zombie → Gumiho:** dùng `rc5-mode-chain.json` cho sáu ván; `rc5-mode-base.json` thiếu ảnh EXP cấp 2.

**Thanh công cụ:** fixture `rc5-pet.json`, dùng hai vùng `boompass` và
`daily` từ `qa1123-rc3/RC3-1` (226,574–278,593 và 510,575–533,594), kiểm
màn sảnh và sự vắng mặt của từng nút. Mốc trống RC4 không phù hợp khi đã
có Chợ ma thuật và Cửa hàng thời gian. Chưa có đủ hai vùng thì chỉ kiểm
bằng mẫu thanh cũ, cần chấm lại thủ công nếu khác.

**Pet:** T2 `RC2-PET` trên `rc5-equipped.json` (Kami mini, khớp cả kho, Pet và slot).
`PET-SWAP` trên `rc5-pet-swap.json`: S1 thường, Bunny ở slot 3, đã có 1600282, 1600334
và 4100192, chưa có thức ăn. Dùng ảnh tên bên trái x=103 để tránh tooltip. Đổi sang
Dragoni, mua 10 hộp giá 1.000 vàng, cho ăn, kiểm tooltip Bé Bông, gắn và cho ăn ngay
trước 512. Kiểm hai 583, mở lại xem tim, so cả kho và tiền. Không tính là đã mua 4100192.
Ảnh 006–037 trong `qa1136-swap2/PET-SWAP/1`, đối chứng lỗi `qa1136-fixed`.

`GE-BUG-011` purchase probe phải mở `Đề xuất → Quay` vì SKU `4100192` nằm ở
`[0,7]` trong `fxstock` (khác Pet `[1,7]`). Nếu card Dragoni hiện nhưng không có
giá, nút `MUA` bị vô hiệu và không có `C→S 506`, ghi `BLOCKED` kèm ảnh/runtime
log; không tự đổi category hoặc ép server mua khi chưa có golden chứng minh đây
là giao dịch trực tiếp trong client KR.

**Cấp trong phòng:** T2 `ROOM-MEDALS` với `rc5-equipped.json` (Unlock All).
S1 thường: `GE-BUG-015` với `rc5-medals.json`, `LEVEL-EXPIRED` với
`rc5-medals-expired.json`. A cấp 16 đeo 1600040 ở 218, B cấp 31. Bản hết hạn
đặt expires_at=2 trên DB thử và giữ slot. Tạo dữ liệu với EXP khớp sổ giao dịch.
Đọc `medals.json` và hai ảnh phòng: khi đang đeo, cả hai ô khớp B; hết hạn
thì từng ô khớp chủ tài khoản. Xem [CP424](../evidence/checkpoints/records/CP424.json).

**Quái Vật:** T2, fixture S1 thường `monster456.json`, hai tài khoản trống
trang bị boom. Gom `--case BOMB-COLLIDE --case BOMB-HOLD --case GOLEM-MISS`.
Trên MonWarsBBR, kiểm tranh ô (hai 118, một 159 mỗi máy, một 160 duy nhất)
rồi tách ra và đặt lại. Kiểm riêng giữ Space khi đi trái rồi lên,
đối chiếu hai ảnh ô cũ và đặt lại. Xem quy trình giữ phím và đối chứng
solo trong [runner](runner.md). Vùng màu chỉ dành cho boom xanh
mặc định trên nền vàng. Xem ảnh `old-cell` và `replant` của cả hai máy để
chấm hình. Không suy rằng lượt giữ phím có chạm ngưỡng từ chối nếu không
thấy 160. Xem [CP422](../protocol/bombs.md).

Với `GOLEM-MISS`, đặt hai
boom dọc biên trái, đối chiếu 118/159 với 129/130, 205, 600, 175 và DB. Nếu
quái đi vào tia nổ thì không còn đối chứng âm. Kiểm riêng thanh máu, vị trí
quái trên cả hai máy và thắng thật; xem [chương C3](../protocol/r44-c2-c3-solo-stageclear-and-c5-custommap-wine.md).

## Tận dụng phiên game và bằng chứng

### Preflight fixture trước Wine

Để tránh mất một lượt Wine chỉ vì thiếu golden UI, chạy `tools/run_qa.py` với
`--preflight --plan` và cùng `--fixture`, `--case`, `--server` như lượt thật.
Runner sẽ kiểm tra các anchor `login/lobby/choose/find/room/ready/match/result`
được suy ra từ recipe, cùng đường dẫn ảnh trong manifest; nếu thiếu sẽ trả mã 2
trước khi khởi động server hoặc client. Preflight không tạo verdict runtime và
không thay thế acceptance evidence.

- Trước Wine, đối chiếu toàn bộ map và Shop với KR 00967 cùng build. Báo riêng
  số mã đúng dữ liệu, đúng sprite, mua/dùng được. So theo ID, nhóm, giá, tiền,
  ô mặc, nhân vật, thời hạn. Ảnh/clip có nguồn giúp đối chiếu mẫu; không ngoại
  suy cả danh mục. Thiếu nguồn chuẩn thì chặn riêng phần so sánh đó.
- Một worker giữ khóa Wine chung suốt lô; bản sao, prefix, màn hình, tài khoản
  và DB thử riêng. Cô lập mạng theo AGENTS. Một client cho solo, hai khi kiểm
  tương tác. Tái dùng phiên cùng build/cấu hình; giữa hai ca xác nhận lại sảnh,
  tài khoản, tiền, túi, trang bị và phòng. Thử lưu dữ liệu thì giữ DB khi mở lại.
- Chờ UI và sự kiện theo hành động, có timeout. Không dùng thời gian ngủ cố định
  làm điều kiện đạt. Chụp vùng cần so, che con trỏ và hoạt ảnh không liên quan.
  Không đọc được số thì ghi thiếu bằng chứng, không thay bằng 0. Nếu dừng giữa
  giao dịch, kiểm tra trạng thái đã ghi trước khi thử lại.
- Mỗi mode công khai phải được chơi đúng mục tiêu, thắng/thua, xét kết quả và
  quay về. Quái/boss: xuất hiện, AI, sát thương hai chiều, HP, đổi pha, qua màn,
  hồi sinh, solo và phối hợp khi hỗ trợ. Chấm riêng chạy được và đúng luật KR.
- Giữ lần lỗi đầu, số lần thử và bằng chứng trước khi phục hồi. Dọn bản sao và
  prefix sau lô theo AGENTS. Không commit raw, binary, mật khẩu hoặc cấu hình riêng.

## Cổng Open Beta

Giữ nguyên mẫu hồi quy RC3 **16 ca**. Mã dưới đây là mã trong đề RC3, không phải
số issue. Lỗi mới và ca RC2 có danh sách riêng; không thay mẫu số để tăng tỷ lệ đạt.

| Mức | Ca |
|---|---|
| P0 · 5 | 3 launcher trở lại và mở lại; 13b hủy rồi xóa thật và đăng nhập lại; 14 Xu Unlock All không tụt về 0; 18 mua không báo đầy sai; 19b quà đến đúng người sau đăng nhập lại. |
| P1 · 6 | 1 ẩn tính năng chưa chạy; 2a Back không lỗi .luc; 4 vàng hồ sơ khớp Shop; 5 cấp tối đa theo cấu hình (RC4: 585); 6 nhớ ID đăng nhập; 10 chọn và xác nhận bốn nhân vật. |
| P2 · 5 | 7 thời hạn; 8 nút Email; 9 nhãn 1P; nhóm 12/13a/19a bán, mật khẩu, quà; nhóm 16/17 tooltip Pet và icon Boom/Nón. |

Riêng P0 #20: O1 ẩn 20 giây, nhịp liên tục, khoảng cách lớn nhất dưới 2.000 ms,
không rớt và thao tác cuối thành công. Đây là phép kiểm ngắn, không chứng minh
đã tái hiện sự cố dài. D-Bus có icon chưa chứng minh taskbar thật đã ẩn.

Chỉ đề xuất mở khi **mọi P0 bắt buộc đều PASS**, không còn lỗi nghiêm trọng đã
biết, đủ bằng chứng các tính năng công khai, cổng phát hành áp dụng và kiểm cảm
quan **20–30 phút** của chủ dự án. Kiểm cả khởi động lại server, kết nối lại,
bảo toàn giao dịch, bán/xóa/tặng, Pet, thuê, mở túi, nhân vật, sprite và giá.
Wine dùng hằng ngày; trước Open Beta phải có Windows 10 VM 2K, DPI, D3D9,
CEF, IME, gói cài sạch, M8 và Internet thật. Không tự công bố Open Beta hoặc
tạo GitHub Release. Không dùng thành tích cũ thay cho gói đã đổi. Nếu còn thiếu,
nêu rõ ca, chủ sở hữu, lý do và phép kiểm tiếp theo.

## Bàn giao để không chạy lại từ đầu

Lưu trong `local/runs/<run-id>/`: `qa_summary.md`, `qa_report.json` và
`proof_sheet.png` khi cần ảnh. Đây là quy ước đầu ra; nếu công cụ chưa sinh
được thì ghi rõ phần chấm tay. Mỗi ca có một trạng thái: `PASS`, `FAIL`,
`BLOCKED` (thiếu điều kiện), `NOT TESTED` (chưa chạy), `FLAKY` (không ổn định).
Không ghi đè lần lỗi bằng lần chạy lại thành công.

```text
Run / agent / thời điểm / job đang chạy:
Worktree / nhánh / HEAD / diff chưa commit / issue và PR:
SHA256 gói, client, server, pack / cấu hình / môi trường / DB thử:
Case ID / mức / làn / trạng thái đầu / lệnh và đầu vào đã bỏ bí mật:
Mong đợi / thực tế / trạng thái / số lỗi trên số lượt / thời gian:
Ảnh, log theo thao tác, đối chiếu DB / chấm tay hay tự động:
Ca cuối đã xác nhận / giao dịch cần đối soát / việc đã dọn:
Ca tiếp theo / cách chạy / blocker / điều kiện để tiếp tục:
```

Cập nhật `local/runs/codex-orchestrator/STATE.md` ở checkout chính khi đổi mốc,
trỏ đến báo cáo thay vì chép log. Khi tiếp quản, so hash và phạm vi thay đổi.
Chỉ dùng lại kết quả còn hợp lệ; chạy lại phần bị ảnh hưởng và phần chưa xong.
Khi có bằng chứng mới, làm theo [workflow checkpoint](../evidence/checkpoints/README.md).
