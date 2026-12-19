# Boom KR Server — tài liệu kỹ thuật

> 🎮 Trang giới thiệu cho người chơi là [README](../README.md) ở gốc repo ([English](../README.md) · [Tiếng Việt](../README.vi.md) · [한국어](../README.ko.md)). File này là tài liệu kỹ thuật cho nhà phát triển và agent, trước đây nằm ở `README.md`.

Server giả lập cho **the lastest client Crazy Arcade KR build00967 before end of service**, dựa trên kiến thức từ client
VN VBNB_116.
**Chú ý:** dự án chứa lượng lớn text và kiến thức RE được viết bằng agents (GPT sol-6.1, claude fable-5.2), không phải con người, nếu đọc không hiểu thì hãy hỏi AI giải thích.
<img width="1024" height="1230" alt="fixed-contact" src="https://github.com/user-attachments/assets/739b9237-b44a-47f0-87a3-97ccd3c9f669" />

**Thư mục làm việc hiện tại trên host:** `/home/admin/boom/repos/boom-kr-server`.
Docs, tools, code và evidence mới đều ở đây. Không cần mở worktree của repo Rust cũ để làm project này.

```text
boom-kr-server/
  AGENTS.md                 quy tắc của project này
  docs/
    PLAN.md                 lộ trình Rust, acceptance và thứ tự hiện hành
    features.json           chỉ mục cơ chế/ID/dependency/trạng thái có nguồn
    COVERAGE.md             bảng/cây/thẻ tra cứu sinh từ catalog
    PROTOCOL.md             mục lục contract; chi tiết theo chủ đề trong protocol/
    RESEARCH.md             câu hỏi mở, owner và điều kiện đóng
    REFERENCES.md           nguồn RE cũ, provenance và bản đồ migration
    evidence/               metadata/hash; không chứa binary hoặc decompile
  tools/                    harness, probe và kiểm tra artifact/docs
  rust/                     kr-wire + kr-service; kr-tunnel companion thử nghiệm
  server/                   Python serving/RE/reference vẫn giữ
  local/                    raw/copy client/DB/capture; git-ignored
```

**Đích bàn giao giai đoạn 1 (chốt 11/11):** dịch vụ nội bộ bền vững, người chơi qua Internet thật, khoảng 50 người đồng
thời, chế độ thường với nhiều map và item phổ biến. Dài hạn vẫn hướng tới gameplay đầy đủ.
[Đích, việc còn lại và thứ tự](PLAN.md#delivery-target).

## Tra nhanh và trạng thái hiện tại

### Bàn giao phiên F6-12 (19/12/2026)

Worktree tiếp tục trên nhánh `feat/f6-full` tại `/mnt/m2sata/lanboom-f6`, sau khi phiên
`agy` trước hết quota trước khi viết handoff. Commit nền hiện tại là `96b5b5ef`; phần triển
khai F6-12 của agy vẫn nằm trong working tree. Commit tiếp quản này chỉ ghi chú và thêm
marker chẩn đoán; phần đang tiếp quản là
`CCFesta` / **Lễ Hội Sáng Tạo**: wire codec, migration `0019_f6_ccfesta.sql`,
`f6_ccfesta.rs`, ba map mẫu, cờ `ccfesta`, tích hợp lobby/room/live-fullgame và sprite
VI/EN đã có sẵn. Hồ sơ RE ở [docs/f6/re-ccfesta.md](f6/re-ccfesta.md).

Build `boom-server`, `kr-service` và `kr-admin` đã đạt. Lượt Wine cô lập đã xác nhận nút
Festa, tự tạo phòng, map selector, relogin và persistence DB; bằng chứng ở
`/mnt/m2sata/lanboom-f6-runtime/evidence-f6-ccfesta/`. Lượt đó chưa start được trận thật
(`Festa match started events: 0`), nên F6-12 vẫn là `BLOCKED/CANDIDATE`, chưa được gọi là
`PASS WINE THẬT`. Việc tiếp theo là tái lập lỗi Start sau `C->S 268 sub 14`, xác định vì
sao `native_tls_room_start_written` không xuất hiện, rồi chạy lại một trận Festa thật và
kiểm điểm/hạng/vé trước khi cập nhật trạng thái hoặc tạo checkpoint.

Kiểm bổ sung ngày 19/12: test `f6_12_ccfesta_schedule_vote_change_and_match_points_persist_across_reopen`
đã giải mã chính response `666/33` bằng `CustomMapReply::Festa`, xác nhận ba entry map
`900001..900003` và danh sách vote rỗng. Điều này xác nhận shape rows/indexes của codec ở
server; nó chưa chứng minh client đã tiêu thụ được response trong Wine. Ảnh
`03b_ccfesta_map_selector.png` và `04a_ccfesta_with_bot.png` vẫn cho thấy loading modal
`Bạn chờ chút nha` cùng một native child/browser rectangle ở góc trái. Vì vậy giả thuyết
đang ưu tiên là đường tải UI/CEF hoặc thứ tự nhận packet trên client, không kết luận lỗi
Start cho tới khi selector đóng và các card map hiện đầy đủ.

Sau đó đã khoanh vùng nguyên nhân: mỗi card Festa kích hoạt CEF thumbnail tới host
Nexon hardcode trong client (`0x005B7210 -> 0x00806B50`). Khi chạy offline/headless,
client giữ modal dù server đã gửi `666/33`. Server hiện có fallback khi đặt
`KR_HEADLESS_NO_CEF`: trả danh sách card rỗng nhưng vẫn giữ `666/34` map-index, nên
Quick Join tự chọn map và selector không còn treo. Lượt fallback đã xác nhận nút Festa,
auto-create, mở selector và hai `native_tls_room_start_written`; ảnh và log giữ tại
`/mnt/m2sata/lanboom-f6-runtime/evidence-f6-ccfesta/`.

Settlement trận thật vẫn chưa đạt: các lượt trên client mới vào trận rồi dừng ở
coachmark điều khiển hoặc chưa gửi `175`, nên DB vẫn `play_count=0`, `points=0`,
`ticket_qty=1`. Vì vậy F6-12 tiếp tục `BLOCKED/CANDIDATE`. Test mới
`curated_native_map_keeps_default_floor_walkable` khóa hồi quy native layer0 bắt buộc;
bỏ layer này gây lỗi client 10 khi tải map. Bước tiếp theo là chạy lại ca với coachmark
được đóng trước thao tác gameplay, rồi yêu cầu `175`, điểm/hạng/vé tăng và relogin trước
khi nâng trạng thái.

Audit tiếp quản ngày 19/12 đã chạy `cargo test -p kr-service --lib f6_ -- --test-threads=1`:
55/55 test F6 xanh, gồm 2 test CCFesta. Bổ sung hardening để vote chỉ nhận ba map Festa
đã seed, yêu cầu phiếu vật lý trong túi, và không cho đổi vote khi tài khoản chưa có vote;
đã có regression test cho cả ba trường hợp. Đây là bằng chứng server/SQLite, chưa thay đổi
verdict runtime Wine ở trên.

Audit cũng đóng một đường bypass: `QuickJoin84 [49,178,1]` giờ bị coi là Quick Join thường
khi `ccfesta` bị tắt, nên client cũ không thể tự tạo phòng Festa sau khi server denylist tính năng.
Regression `ingame_tls::tests` đạt 40/40 (một test local semantic được bỏ qua theo quy trình).

**Giai đoạn 1 & M8 hoàn tất (23/11, PR #595).** Soak13 đạt 15.000 giây với 528 ván hoàn tất, 0 lỗi delivery/DB/owner/authority, 4 backup và restore schema 6 hợp lệ; lượt native-under-load `real-load26` đạt 80 giây liên tục ở tải 50 người/8 phòng (0% rơi gói, `drained=true`) song song 2 ván native Win10 (`vi`) + Wine (`ko`).

**Pha C (`C0..C6`) đã đạt 100% trong phạm vi đã chốt** (`#1051`–`#1054`). Xem [bảng theo dõi](FULL_GAME_TRACKER.md) để phân biệt phần kiểm trên Wine và phần kiểm tự động.

**Pha D (`D1..D5`) đạt 100% trong phạm vi đã chốt.** Các bộ [v3](protocol/pha-d-d1-d2-l10n-pack-integration.md), [v4](protocol/r49-pha-d-l10n-pack-v4.md) và [v5](protocol/r51-e7-l10n-pack-v5-ui-ux-polish.md) dùng chung recipe `CA.exe` (`R47-LAA`) cho Windows và Wine, tích hợp cổng `l10n_ui_linter.py`, qua preflight và kiểm Wine đối chứng.

**Pha E:** `E1..E5` đã nghiệm thu qua cả VM trong lab ([r47-v4](protocol/r47-e4-windows10-vm-clean-install-and-cross-os.md#r47-v4)) lẫn Internet thật 4G/CGNAT → VPS S1 ([r48](protocol/r48-e4-4g-cgnat-vps-cross-isp-match.md); [hồ sơ E4/E5 cũ](protocol/e4-e5-clean-delivery-verification.md) ghi lượt kiểm năm archive trước `E6`). Từ `E6`, phát hành hợp nhất còn **3 archive** (`LANBoom-Windows-Setup.zip` dùng GUI `LANBoom-Setup.exe` + tùy chọn cài thêm `BoomServer`, `LANBoom-Linux.tar.gz`, `BoomServer-Linux.tar.gz`); đến `E8` ([r52](protocol/r52-e8-player-ready-fullgame-and-map-catalog.md)), cả `O1` và `S1` đều bật sẵn mặc định Full-Game kèm `333` bản đồ có minimap thật (`v1.0.0-e8`).

## Bắt đầu

Đọc [AGENTS](../AGENTS.md), [PLAN](PLAN.md), rồi [PROTOCOL](PROTOCOL.md) và
[RESEARCH](RESEARCH.md) theo task.

```bash
python3 tools/feature_catalog.py
python3 tools/check_docs.py
python3 tools/check_checkpoints.py --require-local --require-history
python3 tools/artifacts.py verify
```

`artifacts.py verify` dùng manifest **host-local** trong `docs/evidence/artifacts.json`; client/DB
không nằm trong Git nên clone sạch trên máy khác chưa thể chạy lệnh này. Khi chuyển máy, dùng
`--manifest /path/to/local-artifacts.json` với đường dẫn nguồn và hash đã xác nhận tại máy đó.

Client nguồn giữ ở `/home/admin/boom/clients/kr-00967`; không sửa hoặc commit. Artifact và database
đã unpack ở repo RE cũ chỉ là đầu vào tham chiếu; mỗi phép thử dùng bản copy riêng trong `local/`.
Nguồn/commit và giới hạn bằng chứng: [REFERENCES](REFERENCES.md).

## Quản trị GM tích hợp (S1 Web Admin & lệnh `/gm`)

- **Web Admin cục bộ (`127.0.0.1:<port>/admin`):** Khi `BoomServer` đang chạy, bấm nút **Quản trị GM** trên Windows hoặc chạy `boom-server admin-url` trên Linux để lấy URL `http://127.0.0.1:<port>/admin#token=<64hex>`. Trên VPS hoặc Docker, đặt tùy chọn `BOOM_ADMIN_PORT=<port>` nếu cần cổng cố định và chuyển tiếp cổng loopback qua SSH trước khi mở trình duyệt trên máy quản trị:
  `ssh -L <port>:127.0.0.1:<port> operator@example.invalid`
- **Lệnh `/gm` trong game:** Tài khoản được bật quyền `is_gm` trên tab **Người chơi** (hoặc `kr-admin` `{"op":"set-gm"}`) có thể gõ trực tiếp ở Sảnh, Phòng chờ hoặc Quảng trường: `/gm notice <nội dung>`, `/gm kick <tên>`, `/gm mute <tên> <phút>`, `/gm close`, `/gm grant <tên> <lucci|sku> [số lượng]`.
