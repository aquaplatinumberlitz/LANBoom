# P264 — Create-Room `game_type`/`room_mode` và S→C 106

IDA KR 00967 trên bản sao `/tmp/ida-p264/kr-full.exe.i64`; IDB SHA-256
`6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`, image
base `0x400000` (VA; RVA = VA − base). Runtime là Wine client cục bộ r3/r4.

## Selector và packet tạo phòng

`sub_1243C00` (`0x1243C00`, RVA `0xE43C00`) trả DWORD tại `this+0x23C`;
`sub_1243BE0` (`0x1243BE0`) ghi DWORD đó. `sub_544520` (`0x544520`) trả
`dword_19D89AC`. `sub_DE1F20` (`0xDE1F20`) truyền
`a3=game_type`, `a4=sub_1243C00(sub_544520())` vào
`sub_138A940` (`0x138A940`; helper `sub_1389AD0`, `0x1389AD0`). Mặc định là
`(min_players,min_teams)=(2,2)`; các nhánh đã xác nhận: game type
`243,175→(2,1)`, `159→(4,1)`, `158→(4,4)`, nhóm
`107,96,116,118,121,127,124,129,131,132,134,136,155,178→(1,1)`;
room-mode `14,16,17,19,22,32,33,39→(1,1)`, `18,20,21,25→(2,2)`.
`sub_C6C080` (`0xC6C080`) gán UI `19=Popcade`, `18/21/25=SuperFighter`.
Không có cạnh tĩnh nối Mon*/Zzolman/Popcade map với enum wire riêng.

`sub_DB35E0` (`0xDB35E0`) gửi C→S opcode **81** qua writer
`sub_8407E0→sub_840350` (`0x840350`). Payload đo dài 107. Với tên CP949 dài
`n`: `0..1=u16` length, `2..1+n` title, `2+n..3+n=u16` password branch,
`4+n..7+n` là DWORD đầu của các carrier, `8+n..11+n` là DWORD thứ hai
đã nối với selector (`0=Free`,`1=Manner`), `12+n..55+n` còn lại là opaque
DWORD/fields, và `56+n..59+n` là opaque bytes. Selector được echo ở S→C 86/87/180; chưa chứng
minh là `game_type` hay Start121 `roomtype`. Writer object offsets `+48,+52`,
`+68..+88`, `+92`, `+96..+99` không được đồng nhất với packet offsets.

## S→C 106/110/117 và Start

Lower dispatcher `sub_D5F5A0` (`0xD5F5A0`) has case `0x6A` (106) at
`0xD5F5BE`, which calls the handler vtable `+0x2B4` and reaches
`D62750→AE4000`. Jump table `sub_DC51F0` (`0xDC51F0`) dispatches 110 at `0xDC52D6→sub_DC6700`
(`0xDC6700`), 117 at `0xDC52C4→sub_DC70D0` (`0xDC70D0`), 121 at
`0xDC5366→sub_DC7F30` (`0xDC7F30`). Correction: opcode 106 does **not** call
`sub_DE28A0`; case 531 at `0xDC5529` calls `sub_DE28A0` (`0xDE28A0`).

Measured 106 path `DC51F0→D5F5A0→D62750→AE4000` has a 204-byte payload;
`sub_D62950` (`0xD62950`) creates `(slot,position,team,player_blob,1)`:
`+0=slot:u8`, `+1..4=identity:u32`, `+5..11=opaque`, `+12..15=packed
state:u32`, `+16..203=profile/accessory opaque`. State bit 0 is active,
bits 2..4 ready/group, bits 5..9 team/color; next word position masks `0x1fff`.
`sub_DCACC0` writes `(word & 0xfc1f)|((team&0x1f)<<5)`. S→C 110 is 6 bytes
`slot:u8,state:u32,tail:u8`; 117 is `result:u16,local_code:u16,dynamic_index:u32`.

`sub_DCAD80` (`0xDCAD80`) counts slots/teams and returns `4` too few players,
`6` too few teams, `5` capacity, `7` balance/roster, `2` filter/policy,
`12` secondary policy; ready/identity checks can return `3`. `sub_DE0310`
only sends C→S 104 when this returns 0 or 1.

## r5 fix

In the stalled runtime, `MonSnowBear07` has team/color zero in both 106/110
words while the control room has team 3; this correlates with Team B/C/D being
gray. Static `sub_DCAD80` also applies map-mode/team-count predicates, so the
capture does not prove whether the UI decision is caused by zero team, the mode
predicate, or both. It is not evidence for an AI enum in the profile blob.
For `wine-f2f3-r5`, preserve team bits in `room_wire.rs`, emit both slots with
nonzero accepted team (control uses team 3), valid identity/slot,
`ready_group=1`, and valid 117 result/code/index. Then verify `104→121→153`.
`room_service.rs` should select mode rules before roster emission; do not use
Free/Manner selector or `capacity()` as a substitute for game type. AI/PvE
profiles and 204/132/180 remain unknown and require r5 capture.

Limits: stalled return from `sub_DCAD80`, map-family wire ID, opposite-team
law, and AI slots were not captured.
