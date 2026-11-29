# F4 B1: Wine v2 Shop và MyPage sau cổng profile 23 (p351)

Lượt `p351` là fast-path closeout `kr_runtime` cho `f4-b1-profile23-v2`, trên client KR `00967` chạy Wine và
`kr-service` cục bộ tại pin `f2f3-f4-probe-r6` (`877152a`). [Record JSON](../evidence/content/f4-b1-shop-mypage-wine-v2.json)
giữ hash binary, capture, sự kiện service, analyzer và cleanup. Kết quả xác nhận các request UI live đã đi ra sau
packet profile rỗng; không xác nhận server KR gốc, stage Shop/MyPage đã mở, catalog, dialog, giao dịch hay authority.

## Provenance và settlement

Manifest binary là `local/cache/kr-bin/f2f3-f4-probe-r6/bins.json`, SHA-256
`72f8eda737460b2a975f55a7a9b4b606913783b948a210d8baf4d618fdd91295`; manifest pin git `877152a3f4fc897ad24c36c58565153cd2a14cad`.
Wine là `wine-10.0-20260425 (CachyOS)`. Raw của lượt nằm dưới
`local/runs/w7-f4a-wine/f4-b1-profile23-v2/` và đã dọn scratch.

Một trận `Tomb12` hoàn tất với kết quả bình thường: A nhận `100` Lucci, B nhận `30` Lucci; sổ ledger và profile
đều khớp các khoản thưởng. Sau khi hai client rời trận, service ghi `room_count=0`. Capture có `223/223` TCP frame
CRC verified. Có `4/4` frame `S→C 135` hợp lệ: mỗi client nhận số dư ban đầu `0`, sau settlement A nhận `100` và B
nhận `30`.

## Profile 23 và `+0xF8`

Cả A và B nhận `S→C 23` dài 6 byte, body `5a5a96ca5395`; analyzer giải mã đúng layout
`profile23_empty`, `flag=0`, `record_count=0`, `common_blob_len=0`. Theo cổng tĩnh của KR 00967, parser của
packet này ghi ô profile `CA.exe +0xF8` sau khi đọc xong layout. Trong lượt Wine, packet rỗng đó đủ để hai client
đi qua cổng entry thực tế: cả hai tiếp tục phát request lobby, và không có disconnect.

`p344` hấp thụ sạch `C→S 585` lobby dài 4 byte, body `96ca5395` (giá trị `0u32`), qua event
`native_tls_f4_lobby_585_ignored`. Đây là xử lý của service local, không phải bằng chứng server KR chấp nhận `585`.
Analyzer giữ nguyên cờ `profile_plus_f8_unlocked=false` vì cờ này chỉ được đặt khi thấy một profile 23
**populated**; nó không phủ nhận quan sát live rằng packet rỗng cho phép hai đường click phát request.

## MyPage live trên A

Click trái một lần tại `[770, 678]` phát đúng hai frame live:

| Hướng/opcode | Kích thước | Body |
|---|---:|---|
| `C→S 548` | `0B` | rỗng |
| `C→S 69` | `11B` | `a56efda53cd6c0001b5b5a` |

UI vẫn ở lobby và chờ reply dialog MyPage của server. Không thấy panel MyPage mở; các packet còn thiếu của
chuỗi đầy đủ vẫn là `201`, `702`, `519`, `566`, `235` và `428`. Đây là request/consumer observation của client
Wine và service local, không phải ACK MyPage.

## Shop live trên B

Click trái một lần tại `[290, 678]` phát `C→S 573` dài `1B`, body `5a` (`localIndex=0`). Service local trả
`S→C 297` dài `1B`, body `5b` (`ok=1`). Ngay sau đó client B phát:

| Hướng/opcode | Kích thước | Body |
|---|---:|---|
| `C→S 38` | `16B` | `585ba56efda53cd6c0001896ca53975a` |
| `C→S 109` | `1B` | `5b` (`1`) |

UI vẫn ở lobby, chờ `S→C 20` với intent `14` và chuyển stage Shop. Capture không có `S→C 20`; vì vậy
không có bằng chứng `CShopStageNew`, catalog hoặc browser Shop đã dựng. Analyzer đánh dấu flow Shop active nhưng
`complete=false`, `order_valid=false`, `shop_opened=false`.

## Analyzer, cleanup và tái lập

Analyzer `tools/kr_f4_b1_probe_analyzer.py` (SHA-256
`12375fac35393c79cbf60cfeb6cc4234de9c5ce35a2173fa4d601d32fb84a2a5`) báo schema
`kre.f4_b1_probe_analyzer.v1`, `event_count=223`, `capture_sha256`
`73423d70c75b0ecdcea8ec056972770fcada0384b2af7deb28f44e577b0fa937`, hai packet 23 rỗng, bốn packet 135 hợp lệ,
MyPage active nhưng chưa complete, Shop active nhưng chưa complete, và cảnh báo
`Shop/MyPage packets observed without a valid populated S2C 23 unlock`. Cleanup ghi
`scratch_removed=true`, `deleted_bytes=4632997537`, `namespace_exit=0`.

Từ gốc checkout, tái lập bằng lệnh sau (raw chỉ tham chiếu dưới `local/`):

```bash
python3 tools/kr_f4_b1_probe_analyzer.py \
  --tcp-jsonl local/runs/w7-f4a-wine/f4-b1-profile23-v2/tcp-decoded.jsonl --json
```

Giới hạn còn hiệu lực: đây là một lượt Wine với fixture/service Rust local; không suy ra semantics server KR gốc,
quyền authority, acceptance của Shop/MyPage, payload đầy đủ của `20/235/428`, giá hoặc item, hay việc chuyển stage
chỉ từ các request đã quan sát.
