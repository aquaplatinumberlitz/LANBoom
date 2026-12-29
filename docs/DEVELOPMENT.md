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

### F6-12 · Lễ Hội Sáng Tạo (20/12/2026)

Trên `feat/f6-full`, **PASS Wine cho Quick Join → chơi → kết quả → về phòng → đăng nhập lại**.
[Chi tiết F6](f6/STATUS.md) · [Đối chứng các run local](evidence/checkpoints/records/các run local.json).
Bản VI Wine 10.20 `r15`, một người + bot: Mê Cung Lễ Hội có nền cỏ, thùng phá được, đặt
bóng và bị nhốt. Cùng stream nhận `121 → 196 → 175 → 180 → refresh`. Ghi đúng một trận,
18 giây, 0→15 điểm, 1→2 vé trong cả hồ sơ và kho. Ảnh phòng sau đăng nhập lại hiện 15/100.
Lượt này dùng `KR_HEADLESS_NO_CEF=1`; các lượt cũ chạy nhầm binary không dùng để nghiệm thu.

Để chọn map bằng thẻ trên bản offline, dựng lại bản sao VI bằng
`tools/f6_l10n_polish.py --apply-game-dir <thư-mục-bản-sao> --lang vi` và bỏ
`KR_HEADLESS_NO_CEF` khi chạy server. Bản cũ dừng ở thao tác dựng ảnh xem trước.
Bản sửa giữ danh sách, bỏ ảnh xem trước; rê chuột lên từng thẻ để xem chi tiết và bấm **CHƠI**. Lượt QA promotion r5 trên bản sửa xác nhận hạng KR 3→4 ở mốc 85→100; cả host và bot nhận đủ 121/196/159/175/180/refresh, vé 1→2 và relogin giữ nguyên.
Vote đã được gỡ block trong Wine offline bằng adapter có kiểm soát: bản sao CA.exe phát `268/16`, nhận `666/37`, ghi vote `900001`, trừ vé `kr-item-991020` `2→1` và relogin giữ vote trên cùng SQLite. Adapter chỉ là bản sao kiểm định; client nguồn không đổi. Cập nhật cả server lẫn gói người chơi; chỉ thay server không sửa giao diện cũ.
`BOOM_F6_DISABLED=ccfesta` tắt sự kiện. Xem [ghi chú kỹ thuật](f6/re-ccfesta.md).
Launcher/web vote cho map cộng đồng được hoãn sau Open Beta; chỉ mở khi lượng người chơi đủ lớn để biện minh cho catalog động và moderation. Đây là kiểm nhánh tính năng, chưa phải kết quả phát hành trên main.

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

## Phân phối item theo trận

`fixed_room.item_layout` mặc định là `kr_compat`, giữ nguyên ma trận item đã pin trong floor582 để
đối chiếu runtime KR. Phòng thường có thể chọn `kr_seeded` và đặt `fixed_room.item_seed` (số nguyên
ổn định). Khi bắt đầu mỗi round, server trộn deterministic chỉ các `hidden` item kind bằng seed kết hợp
round và map revision; vị trí ô, index, item fixed và histogram số lượng từng kind vẫn giữ nguyên. Server
mã hóa lại floor582 gửi cho client và dùng cùng catalog để kiểm tra claim, nên client không quyết định item.

Đây là biến thể an toàn dựa trên catalog đã có, chưa phải weighted pool native KR/BnbEmu. Khi có bằng chứng
pool và trọng số gốc, có thể thay phép trộn bằng weighted draw mà không đổi contract authority.

## Quản trị GM tích hợp (S1 Web Admin & lệnh `/gm`)

- **Web Admin cục bộ (`127.0.0.1:<port>/admin`):** Khi `BoomServer` đang chạy, bấm nút **Quản trị GM** trên Windows hoặc chạy `boom-server admin-url` trên Linux để lấy URL `http://127.0.0.1:<port>/admin#token=<64hex>`. Trên VPS hoặc Docker, đặt tùy chọn `BOOM_ADMIN_PORT=<port>` nếu cần cổng cố định và chuyển tiếp cổng loopback qua SSH trước khi mở trình duyệt trên máy quản trị:
  `ssh -L <port>:127.0.0.1:<port> operator@example.invalid`
- **Lệnh `/gm` trong game:** Tài khoản được bật quyền `is_gm` trên tab **Người chơi** (hoặc `kr-admin` `{"op":"set-gm"}`) có thể gõ trực tiếp ở Sảnh, Phòng chờ hoặc Quảng trường: `/gm notice <nội dung>`, `/gm kick <tên>`, `/gm mute <tên> <phút>`, `/gm close`, `/gm grant <tên> <lucci|sku> [số lượng]`.
