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

**Giai đoạn 1 & M8 hoàn tất (23/11, PR #595).** Soak13 đạt 15.000 giây với 528 ván hoàn tất, 0 lỗi delivery/DB/owner/authority, 4 backup và restore schema 6 hợp lệ; lượt native-under-load `real-load26` đạt 80 giây liên tục ở tải 50 người/8 phòng (0% rơi gói, `drained=true`) song song 2 ván native Win10 (`vi`) + Wine (`ko`).

**Pha C (`C0..C6`) đã đạt 100% trong phạm vi đã chốt** (`#1051`–`#1054`). Xem [bảng theo dõi](FULL_GAME_TRACKER.md) để phân biệt phần kiểm trên Wine và phần kiểm tự động.

**Pha D (`D1..D3`) đạt 100% trong phạm vi đã chốt.** Bộ [v3](protocol/pha-d-d1-d2-l10n-pack-integration.md) dùng chung recipe `CA.exe` cho Windows và Wine, qua preflight cả hai gói. [r46c/r46d](protocol/r46-pha-d-cross-lang-vi-en-ko-wine.md) chạy nguyên binary v3 trên Wine: cả hai cặp qua Plaza với B4 bật, hoàn tất `Tomb12` và hiện nhãn Result sạch.

**Pha E:** `E1..E3` đã merge và qua CI. [Hồ sơ E4/E5](protocol/e4-e5-clean-delivery-verification.md) ghi kiểm năm archive và bài S1 offline trong Docker. [r47](protocol/r47-e4-windows10-vm-clean-install-and-cross-os.md) xác minh cài Windows 10 bằng token thường từ đường dẫn Unicode và mở launcher Linux ELF. `p485b` cập nhật client, sửa import cô lập Linux và kiểm chuỗi `images`. Batch gỡ cài chuyển sang thư mục tạm trước khi xóa LANBoom và trả mã PowerShell. Còn chạy lại trên Windows với gói v3 để xác nhận mã 0 và trận O1 chéo; các phép kiểm E4/E5 khác theo [Bảng điều hành](PLAN.md#dashboard).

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
