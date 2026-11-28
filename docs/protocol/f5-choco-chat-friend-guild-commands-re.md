# P307 — RE tĩnh B4 CHOCOPacket: chat, whisper, friend, guild và note

Nguồn là IDA database KR 00967, image base 0x400000, SHA-256 6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1. Phân tích bằng IDA 9.4 headless/Hex-Rays trên bản sao tạm; không chạy client và chưa có capture live. Đường dẫn IDB đầu vào tại môi trường chạy không khớp hash yêu cầu, nên bản sao đúng hash đã được dùng; không sửa IDB nguồn.

## CHOCOPacket inner commands

CCHOCOMan::OnPacket (0x98A4E0) chỉ nhận outer type 730, đọc subtype tại virtual +4 và chấp nhận 0..7. Các handler tạo outer send type 763 cho chat/guild/shout/whisper và type 259 cho team chat. Đây là số packet/subtype tĩnh, chưa chứng minh route server hay framing CHOCO riêng.

| lớp | VA ctor / writer / reader | footprint client tối thiểu | field order tĩnh |
|---|---|---:|---|
| P_CHOCO_CHATMSG | 0x4D5E80 / 0x4D5EF0 / 0x4D5F20 | 28 B (vptr + std::string tại +4) | một chuỗi ANSI/byte tại +4; reader gate subtype 0,3,4 |
| P_CHOCO_GUILDCHATMSG | 0x4D5FD0 / 0x4D6040 / 0x4D6090 | 32 B | chuỗi ANSI/byte +4, u32 +28; reader gate 1,4,5 |
| P_CHOCO_SHOUTMSG | 0x4D6160 / 0x4D61E0 / 0x4D62D0 | 32 B (4*u8 + vector object) | u8[4], count u8 phải 1..3, rồi count phần tử/chuỗi; reader gate 2,5,6 |
| P_CHOCO_WHISPERMSG | 0x4D6430 / 0x4D64B0 / 0x4D6500 | 52 B (2*std::string) | hai chuỗi ANSI/byte tại +4, +28; reader gate 3,6,7 |
| P_CHOCO_TEAMCHATMSG | 0x4D6600 / 0x4D6670 / 0x4D66A0 | 28 B | một chuỗi ANSI/byte tại +4; send outer type 259 |
| P_RES_CHOCO_EVENT | 0x4D6720 / 0x4D6750 / 0x4D67A0 | 8 B (vptr, u8 +4, u8 +5, 4-byte alignment) | type phải 0, hai cờ u8, mỗi cờ <=1 |

sub_451070 dùng strlen khi khởi tạo các chuỗi CHOCO, nên các field trên là ANSI/byte client-side; chưa có bằng chứng về UTF-16LE trong CHOCO. P_CHOCO_WHISPERMSG có hai chiều tĩnh: UI gửi subtype 3 (0x98A9D0 tạo 763, ghi subtype 7 vào packet) và handler nhận subtype 6 (0x98A8E0); subtype 7 là nhánh reader/consumer khác. Việc gán 3/6/7 thành request/response/ack vẫn là candidate.

## Messenger friend

CNMRequestNewFriendFunc ctor 0xA529A0 đặt system id 0x4003 (16387); reader data 0xA46970 đọc u32, chuỗi 64, năm u32, ba u32, hai chuỗi 64, u32, chuỗi 256 và u8. CNMGetFriendListFunc (0xA52010/0xA52090, id 0x4001) trả hai collection tại object +13 và +16; iterator 0xA521D0 gọi entry virtual +8. CNMGetFriendInfoFunc dùng id 0x4002. CNMConfirmNewFriendFunc ctor 0xA52D60 dùng id 0x4004 và giữ ba scalar; CNMBlockFriendFunc ctor 0xA53050 dùng id 0x4005 và giữ bảy scalar; CNMDeleteFriendFromCategoryFunc ctor 0xA540F0 dùng id 0x4008 và giữ tám scalar. Các trường chuỗi của CNMRequestNewFriendData được serialize UTF-16LE qua CNMSerializableEncoder; bộ đệm client là ANSI/byte. Các ID này xác nhận system commands; ý nghĩa scalar, wire response/ack/error và việc remove friend dùng 0x4005 (block) hay 0x4008 (delete-from-category) chưa được live-verified.

## Guild chat, list và notice

Guild chat dùng P_CHOCO_GUILDCHATMSG: chuỗi ANSI/byte + u32, subtype gates 1,4,5, outer send type 763. Các chuỗi CNMGuildInfoEx/member được serialize UTF-16LE qua 0xA3A500/0xA3A440; bộ đệm client vẫn là mảng byte. Guild list CNMGetMyGuildListExFunc ctor 0xA57FD0 dùng id 0x7003. CNMGuildListExInfo reader 0xA42180 đọc count rồi entries; CNMGuildInfoEx entry reader 0xA41DF0 đọc u64 +16, chuỗi 64 +24, chuỗi 32 +88, u32 +120, chuỗi 256 +124, hai u32 +380/+384, hai u8 +388/+392. Member reader/writer 0xA42C10/0xA42D80 giữ layout u64 +16, chuỗi 64 +24/+88, object +152, u8 +164/+168, u32 +172/+176.

Guild notice UI có packet type 614: 0x10D00F0 ghi subcommand 1 và hai u32; 0x10D3790 ghi subcommand 4 (hai u32) hoặc 2 (một u32) rồi hai chuỗi; 0x10D38A0 ghi subcommand 3 và hai u32. Đây là client writer/layout, không chứng minh server ACK, permission hay semantics notice.

## Note send/read/delete

CNMGetNoteBoxFunc id 0x6001 (ctor 0xA55AC0), CNMSendNoteMsgFunc id 0x6002 (ctor 0xA56040, overloads 0xA560B0/0xA56210), CNMProcessNoteFunc id 0x6003 (ctor 0xA56960, giữ hai scalar), CNMSendNoteInfoFunc id 0x6004 (ctor 0xA56C90), CNMGetNoteBox2Func id 0x6005, và CNMSendAccuseNoteMsgFunc id 0x6006. Send overload object fields chứa blob/chuỗi tại +100:1024, +1252:2048, +3300:256, +3556:256; các scalar đầu vào ở +64..+76 chưa có tên nghĩa.

CNMNoteInfo reader 0xA3F7D0/writer 0xA3F580 có 5*u32, u8, u16, năm cờ byte, blob/string 1024,64,64,2048,256,256 và object. CNMNoteInfoEx reader 0xA403A0 có 3*u32, u16, sáu cờ byte, chuỗi 2048,256,256, object và collection. CNMProcessNoteFunc response reader 0xA56AF0 chỉ cho thấy u8 rồi u32; action read/delete chưa thể tách từ static path. Không có static ACK/error payload riêng đủ để gán 0x6003 là delete; giữ candidate/unknown.

## Envelope, lỗi và giới hạn

CNMSerializableDecoder (0xA3B1D0) đọc một u32 header, kiểm tra high-word với serializable type, rồi đọc length; CNMSerializableEncoder (0xA3B080) ghi header u32 và u32 zero để vá length. String serializer 0xA3A440 ghi UTF-16LE (độ dài strlen wide × 2), decoder 0xA3B800 đọc UTF-16LE; vì vậy Messenger strings là UTF-16LE, độc lập với ANSI/byte strings của CHOCO. Length prefix thực tế được vá trong envelope, nhưng byte framing outer, opcode wire, ACK/error values và server acceptance cần capture.

Phân loại: các VA, IDs, subtype gates, footprint/field widths và encoding primitive là kr_static/confirmed; ánh xạ subtype tới request/response, friend remove/accept semantics, note read/delete, guild notice permission và mọi server ACK/error là kr_static/candidate hoặc unknown. Phép đo tối thiểu tiếp theo là wine-f5-b4 trên stub cục bộ, capture từng stream cho whisper hai chiều, friend list/add/accept/remove, guild roster/chat/notice và note box/send/read/delete; giữ boundaries/partial reads và đối chiếu byte với reader/writer trước khi nâng trạng thái.
