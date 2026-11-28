# F3: Wine r5e — PvE co-op arena và F4 B1 trên KR 00967

Lượt `p345` là bằng chứng `kr_runtime` từ client KR `00967` chạy Wine và dịch vụ Rust cục bộ. [Record JSON](../evidence/item-families/f3-wine-probe-r5e.json) giữ hash của manifest, batch, capture, sự kiện service và cleanup. Đây là fast-path closeout cho hai lát `r5e-coop-pve` và `f4-b1-profile23-v1`; không suy ra authority, luật AI, HP, spawn, clear hoặc phần thưởng của server KR gốc.

Manifest binary dùng `local/cache/kr-bin/f2f3-f4-probe-r5/bins.json`, SHA-256 `e2966384d278357ef44393551ef08bb9ba005f2dd9c27ff53cea47cb839ebe5e`, pin git `67f0a5825b62e8297917188cbdd0c5d8abd28026`. Manifest pin các binary `kr-service`, `kr-prelogin`, `kr-admin` và `kr-launch-identity`; Wine là `wine-10.0-20260425 (CachyOS)`. Các lượt dùng namespace/capture cục bộ và đã dọn scratch.

## r5e-coop-pve

Cấu hình catalog ghi `allow_coop_single_team_start: true`; hash config là `1d2bbdfb196863f5159ad852cd1c7aaa14f976e9d44021324971eb79e79469bd`. Ba map đã vào arena và giữ đúng chuỗi quan sát `C→S 104 → S→C 121 → C→S 99 → S→C 153`:

| Map | Kết quả capture | Giới hạn |
|---|---:|---|
| `PopcadeB01` | 166 TCP / 174 chuẩn hóa | Chỉ cửa sổ arena; authority và gameplay còn `unknown`. |
| `MonSnowBear07` | 164 TCP / 172 chuẩn hóa | Chỉ cửa sổ arena; authority và gameplay còn `unknown`. |
| `Zzolman01` | 166 TCP / 174 chuẩn hóa | Chỉ cửa sổ arena; authority và gameplay còn `unknown`. |

`MonGolem01` và `MonPen01` đều dừng trước phòng, vì vậy không có normalized capture. `MonGolem01` gặp timeout khi `import` ảnh `login-ready-A.png`; `MonPen01` ghi `account_owner_stale` rồi `account_worker_queue_expired`. Đây là lỗi môi trường/lifecycle trước room, không phải bằng chứng PvE thất bại. Cả năm map đều có `cleanup.json` với `scratch_removed: true` và namespace kết thúc.

Các frame PvE `203`, `204`, `205`, `306`, `132` và `180` chưa được phát trong cửa sổ này. Service hiện chưa dispatch `MonHost 132` hoặc `MonAction 204`, nên chưa có bằng chứng spawn, action, revoke, clear hay reward. Ba `capture-analyzed.json` giữ mọi câu hỏi authority ở `unknown`; `104/121/99/153` chỉ là đường chạy của service Rust với fixture local.

## f4-b1-profile23-v1

`emit_f4_profile_23: true` (service-config SHA-256 `78ba84337ddab01e01fcd3b5345b40458b0c67a437be39f2c43111f4939eeb29`) ghi tại `lobby_enter` cho cả A và B:

- `S→C 23`: frame 6 byte, body `5a5a96ca5395`, analyzer xác nhận `profile23_empty`, `flag=0`, `record_count=0`, common blob rỗng.
- `S→C 135`: frame body 5 byte, local index 0 và Lucci giải mã là 0; analyzer xác nhận cả hai frame hợp lệ.
- Ngay sau đó mỗi client tự gửi `C→S 585`, body 4 byte `96ca5395` (giá trị `0u32`). `kr-service` kết thúc owner với `native_stage_guard`, `opcode: 585`, trước khi room setup bắt đầu.

Analyzer `tools/kr_f4_b1_probe_analyzer.py` (SHA-256 `12375fac35393c79cbf60cfeb6cc4234de9c5ce35a2173fa4d601d32fb84a2a5`) báo 44 event, packet 23 và 135 hợp lệ, nhưng `mypage_opened=false`, `shop_opened=false`, `profile23_populated=false`; cảnh báo là Shop/MyPage xuất hiện mà chưa có S→C 23 populated. Đây là hành vi client/service local với profile rỗng, không phải contract shop gốc.

Cleanup F4 xác nhận `scratch_removed: true`, namespace kết thúc và đã xóa `4,632,993,165` byte. Không có room setup hoặc gameplay trong lượt này.

## Tái lập và giới hạn

Từ gốc checkout, dùng `python3 tools/kr_f4_b1_probe_analyzer.py --tcp-jsonl local/runs/w7-f4a-wine/f4-b1-profile23-v1/tcp-decoded.jsonl --json` để tái tạo summary B1. Các raw path chỉ được tham chiếu bằng `local/...`; raw giữ ngoài git. Kết quả runtime này không xác nhận server KR gốc, không mở rộng ý nghĩa opcode, và không đóng các câu hỏi PvE còn thiếu.
