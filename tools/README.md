# Tool của server KR

`check_docs.py`: kiểm file đích của link Markdown nội bộ, không gọi network; **không kiểm fragment/anchor**.
`artifacts.py verify`: kiểm SHA/size đầu vào RE theo manifest **host-local**; chỉ đọc source.
Máy khác dùng `--manifest /path/to/local-artifacts.json`; tool không tải hoặc tự tạo binary nguồn.

`verify_primitives.py`: chạy byte helper KR gốc trong Unicorn, kiểm output, guard byte và bounded
return. Chỉ nhận image unpack có SHA đã khóa; không chạy client/bootstrap hoặc network. Cần dependency
RE tùy chọn trong `requirements-re.txt`; kết quả mới phải có output path riêng, không ghi đè raw cũ.

```bash
python3 tools/verify_primitives.py \
  --binary local/research/dsh2/kr-full.exe \
  --out local/research/codex/primitives-run2.json
```

Phạm vi bằng chứng: [writer primitive](../docs/evidence/primitives/README.md). Tool không xác nhận
header/checksum/crypto/seq hoặc mode selection của packet/socket đang chạy.

`build_wine_copy.py`: dựng đúng recipe KR copy đã đo, khóa SHA3 đầu vào và output, ghi before/after
từng patch vào report local. --recipe bootstrap-r1 là mặc định, SHA output giữ nguyên;
--recipe post-bootstrap-r2 là profile riêng đi tới cửa sổ/kết nối thứ hai theo
[evidence R2](../docs/evidence/wine-r2/README.md). Cần `pefile==2024.8.26`; candidate metadata là artifact host-local.
`wine_probe.py`: chạy bounded trong namespace riêng, fresh CALog/window/screenshot/Winsock và accept
TCP loopback mặc định silent; `--bootstrap-reply` gửi fixture local một lần trên connection đầu tiên. Runtime paths chỉ nhận copy dưới `local/`; xem
[recipe Wine](../docs/evidence/wine/README.md) để biết lệnh chạy và giới hạn.

Harness/probe/bootstrap và codec mới đặt tại đây hoặc `server/`; không ghi vào tool repo VN/KR cũ.
Raw output, bản copy client/DB và capture đặt trong `local/`, không commit.

`verify_bootstrap.py`: native length/copy/receive/reader với modO SHA khóa, allocator tổng hợp,
254 ca; không thực thi full ProcessPatch hoặc xác nhận hello game. Lệnh và giới hạn ở
[bootstrap wire](../docs/evidence/bootstrap-wire/README.md).

check_checkpoints.py: kiểm manifest/counter append-only theo Git,required fields,docs-sync links,
evidence hash,closed-task/active-next-step và audit theo nhóm tính năng/policy chuyển tiếp;dùng lại check_docs.py.
Trên host chạy --require-local --require-history;clone thiếu raw báo UNVERIFIED khi không flag.
Pending review hiện WARNING,không thành semantic approval. [Quy trình/giới hạn](../docs/evidence/checkpoints/README.md).
Tests: python3 tools/test_checkpoints.py.
`evidence_lookup.py` tra checkpoint, run và manifest theo path, SHA-256, evidence ID hoặc CP, kiểm hash khi cần và
đọc được danh sách đầy đủ cũ trong Git; `migrate_checkpoint_evidence.py` chuyển record sang run manifest local.
[Cách dùng và giới hạn](../docs/evidence/checkpoints/README.md#lean-evidence).
`local_retention.py` lập kế hoạch dọn `local/` (dry run mặc định, phân lớp giữ/nén/disposable, đo exclusive btrfs);
`--apply` chỉ chạy với hash kế hoạch đã được chủ dự án duyệt. [Quy tắc](../docs/evidence/checkpoints/README.md#local-retention).
Audit có thể ghi một `AGENTS.md` ở đầu trước chuỗi liên tục README→PLAN→PROTOCOL→RESEARCH;
checker vẫn từ chối thiếu/đảo docs lõi hoặc prefix khác. Đây là tương thích metadata AUD057,
giữ nguyên audit/checkpoint complete và không tự xác nhận nội dung đã đọc.

`feature_catalog.py --generate`: sinh [coverage/cây/thẻ cơ chế](../docs/COVERAGE.md) từ
[catalog ID ổn định](../docs/features.json). Không flag: kiểm bản sinh đã đồng bộ, schema/trạng thái,
file/anchor, dependency/parent DAG và ID/key so HEAD. RESEARCH giữ nguồn câu hỏi/phép đo để trích;
PLAN giữ thứ tự. Check này cũng chạy trong `check_docs.py`; kiểm Markdown thường vẫn không kiểm fragment.
External URL không fetch. Tool không suy nghĩa/kết luận, xác nhận runtime hoặc tự đóng gate.
Negative tests: `python3 tools/test_feature_catalog.py`.

`content_census.py --client <thư mục client KR gốc> --generate`: đọc 13 pack của client (chỉ đọc) và sinh
[kiểm kê nội dung](../docs/CONTENT.md) cùng `docs/content/census.json`: map theo họ, bảng item của từng map, item,
phương tiện, nhân vật, thẻ script. Chỉ ghi metadata tĩnh, không ghi asset hay nội dung script; nhóm nội dung và
ghép wiki là suy từ tên. `--check` kiểm CONTENT khớp census mà không cần client.

`export_map_profile.py`: đọc `FxMap` từ client và xuất JSON vào `local/`, gồm lưới đầy đủ,
spawn, item và terrain. Bắt buộc truyền `--terrain-fixture <profile.json CP094>` để so từng ô
ExVillage01 với seed đã pin trước khi ghi. Mặc định `--classification legacy` giữ phân loại cũ;
`--classification rules` đọc thêm `fx`, nối ObjectTable với TileInfoList và kiểm cả hai phân loại.
Ví dụ: `python3 tools/export_map_profile.py --client <thư mục client> --terrain-fixture
<profile.json CP094> --classification rules --map Village10 --out local/research/map-profiles`.
Quy tắc là ứng viên chỉ đối chiếu một map, các ô đặc biệt là `null`; chi tiết ở
[tile semantics](../docs/content/tile-semantics.md). Kiểm thử không cần client:
`PYTHONPATH=tools python3 -m unittest tools.test_export_map_profile`. Không commit JSON trích từ client.

`rust_map_profile.py --base <baseline JSON> --profile <map JSON đã xuất> --out local/<thư mục mới>`:
dựng fixture238/241/117/121/196 cùng tên/mã/checksum. ExVillage01 giữ byte baseline; map mới có floor rỗng và
tắt terrain cũ. `fixed_room.map_profile` pin profile nguồn; dữ liệu pack và fixture chỉ ghi local, không commit.
[Contract/nghiệm thu adapter](../docs/protocol/load-phase.md#rust-map-profile-adapter) phân biệt producer với native.
`test_rust_lobby_map_cache.py --binary <kr-service> --admin <kr-admin> --config <baseline bốn actor> --out local/<mới>`
kiểm cache528/238 qua TCP/account/SQLite thật, ca nonempty, quota, revoke và current positive. Đây là test tổng hợp,
không oracle native. Chạy trong network namespace cô lập như recipe đã pin.

`export_probe_profile.py --source-root local/research/codex --out <local/profile.json>`: chỉ lập index path/size/SHA/sequence của
fixture RE hiện hữu cho [service chẩn đoán](../server/README.md); không nhập binary/asset vào Git.
Profile dùng chính xác bytes/seq đã đo, không là schema auth/cache tổng quát hoặc oracle tự sinh.

CP048: checkpoint checker phân biệt docs hiện hành với snapshot cũ. Khi `.md` repository đã đổi,
chỉ chấp nhận bytes lịch sử khớp size/SHA chính xác từ Git và báo revision; không bỏ qua mismatch.
Code/raw/local/binary vẫn so đúng file hiện tại. Negative test kiểm cả tìm đúng bytes cũ và từ chối
hash không tồn tại; không sửa lịch sử checkpoint để cập nhật canonical docs.

`terrain_shadow.py`: facade offline cho purekernel `server/terrain_model.py`, model candidate cho profile map tường/box/floor rõ ràng và simple
bombpower≤2. Không service/socket/report; dùng API `TerrainShadow`/`Bomb` để so retained native
callbacks/flag snapshots trước khi tích hợp policy. MapSHA là metadata, caller phải kiểm actualbytes.
[Contract/giới hạn](../docs/PROTOCOL.md#terrain-shadow),
[phép so/source](../docs/evidence/terrain-shadow/README.md). Constraints:
`python3 tools/test_terrain_shadow.py`; tests/model output không thay native oracle hoặc đóng gate.


`export_probe_profile.py --host-back-rejoin`: opt-in5fixtureCP035 cho normalAhostBack/Bpromotion/Aguest
rejoin/ReadyA; chỉ thêm index path/size/SHA/sequence vàpolicyname, không phân phối binary hoặc tựchứngnhận
hành vi. [Contract/currentlimits](../docs/PROTOCOL.md#host-normal-back). Kiểm `python3 tools/test_export_host_back.py`.


`check_issue_links.py`: read-only GitHub ↔ currentcatalog/PLAN/taskdeclarations, dùng
[datedsnapshot/review](../docs/evidence/issue-reconciliation/README.md) mặc định; `--live` chỉ đọcGitHub,
`--capture PATH` tạo snapshot mới cóUTC/caplimit. Check open/closed/backlinks/URL/PRexistence/PLANactive
markers vàclosedtask-active-step; không tự đọc hiểu acceptance, đóngtask/gate hoặc sửacompletedhistory.
`check_docs.py` gọi offlinecheck; snapshotcũwarning>24h, output luôn nêuas-of. Kiểmnegative:
`python3 tools/test_issue_links.py`. Thứ tự công việc vẫn chỉ ởPLAN, issue là nguồn workstatus.


`patch_wine_compare.py --input local/.../CA-r2-stage-social.exe --out local/.../CA-compare.exe --report local/.../compare.json`:
tạo copy riêng từ đúngSHAe9, sửa duy nhất reconstructedimport16EA1CC sanglstrcmpiA, outputSHA4b781f…;
chỉ paths dưới local,khôngoverwrite. [Native/control/giới hạn](../docs/PROTOCOL.md#own-profile-result-compare).
Không đổi recipes R1/R2 hoặc binary nguồn; không là general IAT repair.


<a id="portable-bundle"></a>
## Gói service/fixture để chuyển thư mục

Dùng exporter/preset hiện có; output và fixture nguồn phải ở `local/` của checkout khi tạo gói:

```bash
python3 tools/export_probe_profile.py --source-root local/research/codex \
  --preset two-client-basic --own-profile-291 --bundle --out local/lan-bundle
python3 -I local/lan-bundle/run.py --verify-only
```

Sau khi chuyển **nguyên thư mục** sang host/thư mục dự án khác, chạy `python3 -I /path/to/bundle/run.py`
với các option service hiện có: `--out /fresh/run`, `--port ...`, `--bind-ip`, `--channel-ip/--channel-port`,
`--peer-ip A=... --peer-ip B=...`. Không truyền `--profile`; profile đã cố định trong gói. `--out` runtime
nên là absolutepath vì launcher đặt cwd về rootgói. Không ghi đè thư mục export; tạo gói mới khi đổi profile.
Chỉ Python stdlib, không cần PYTHONPATH hay RE dependencies để chạy service. Gói local chứa wirefixtures
đã pin, **không commit gói/fixture binary**. Manifest kiểm drift/size/SHA, không chữ ký hoặc ngữ nghĩa.

[Contract/giới hạn runtime](../docs/PROTOCOL.md#portable-probe-bundle) và [PLAN](../docs/PLAN.md#current-order)
giữ nghiệm thu/recipe. Operator phải thiết lập mạng cô lập trước runtime; bundle không tự đổi mạng/hosts
hoặc liên hệ endpoint. Startup hiện tuần tự A tới channelready rồi mới B; hai namespace không hai máy LAN.
Kiểm packaging: `python3 -m unittest discover -s tools -p 'test_probe_bundle.py'` (real TCP/relocation,
source/destination drift, symlinkescape, overwrite và profileoverride controls).

<a id="incoming-admission"></a>
## Incoming admission A/B theo IP nguồn (opt-in)

Dùng hai host thử có IP TCP nguồn riêng; quảng bá UDP qua NAT vẫn cấu hình độc lập bằng `--peer-ip` và
`--proxy-a/--proxy-b` port đã phục hồi. [Contract/giới hạn](../docs/PROTOCOL.md#operator-incoming-binding),
[phép thử tiếp](../docs/RESEARCH.md#gap-lobby-identity-followup).

```bash
python3 -I /path/to/new-bundle/run.py --out local/run --port 3858   --bind-ip 10.77.0.1 --admission-ip A=10.78.1.2 --admission-ip B=10.78.2.3
```

Thiếu tùy chọn giữ legacy serial/globalordinal. Nếu bật phải đúng A/B, distinctIPv4; unknownsource và
kết nối thứ5 của role bị reject. Count không reset sau EOF, không kết hợp replacement_slot; không
accountauth/resume/nhiều client chung sourceIP. Gói cũ immutable không có tùy chọn mới: export bundle
mới từ source đã kiểm; không sửa file hoặc bundle.json đang chạy. Caller vẫn phải cô lập mạng theo recipe.

<a id="four-session-diagnostic"></a>
## Service bốn session chẩn đoán

[Scope/native/giới hạn CP200](../docs/PROTOCOL.md#four-session-native). Dùng profile47fixture đã export/pin
của hai-client basic; service4 kiểm branch zero-profile/Start121 trước listen và tạo body4riêng trong runtime.
Đây là entrypoint riêng, không đổi launcher/bundle hai người. Phải chạy trong mạng offline cô lập theo recipe.

```bash
python3 -m server.four_player_service --profile /absolute/local/profile.json --out local/run4 \
  --bind-ip 10.77.0.1 --channel-ip 10.77.0.1 --channel-port 3858 --port 3858 \
  --source-ip A=10.77.0.2 --source-ip B=10.77.0.3 --source-ip C=10.77.0.4 --source-ip D=10.77.0.5
```

Bootstrap cần listen đúng các port trong recipe Wine; ví dụ trên chỉ minh họa channel. Identity/sourceIP
là operatorpolicy, bốn transport/role/lifetime; không accountauth/sameNATIP/retry/resume. Mốc này chỉ
room/load/input/peer, reject gameplay/bom/event/result/reset; chưa server4trận hoàn chỉnh hoặc bundle4portable.
Tests: `python3 -m unittest server.test_four_player_service`; nguồn chuẩn thứ tự tiếp ở PLAN.

CP201 thêm opt-in `--bomb-profile /absolute/local/four-bomb.json` cho entrypoint4, cấu hình rõ:

```json
{"mode":"four_current_baseline","capacities":{"A":1,"B":2,"C":1,"D":1},"powers":{"A":1,"B":1,"C":1,"D":1},"fuse_seconds":2.9}
```

[Baseline/giới hạn](../docs/PROTOCOL.md#four-owner-bombs) chỉ profile/char đã đo; capacity/fuse là policy emulator.
Không khai giữ CP200reject118; bật có159/158/reservation/fence, vẫn chưa life/result/reset2v2/fullmatch.
Tests `python3 -m unittest server.test_four_bomb_policy`; không lấy generatedwire làm nativeoracle.

CP202 entrypoint4 hỗ trợ `--battle-outcome` cùng `--bomb-profile`: bounded17/19/21→3peer, report-derived2v2/
rank4/180/reset/Ready2Start2. [Contract/native2cycles/giới hạn](../docs/PROTOCOL.md#four-two-team-cycles).
Không là item/terrain/rescue/needle4playerintegration hoặc hardened/publicservice; rank/economy/settle làdesign.
`python3 -m unittest server.test_four_battle_policy` kiểm policy; native evidence riêng trong CP202.

<a id="four-player-bundle"></a>
### Gói bốn client KR — CP203

```bash
python3 tools/export_probe_profile.py --source-root local/research/codex --out local/four-player-bundle --preset four-client-battle --bundle
python3 -I local/four-player-bundle/run.py --verify-only
```

Preset này dùng đúng47alias đãpin/43fixturefile của profile4 và policy capacity1/2/1/1,power1,fuse2.9.
Gói64file chứaentry4/profile/policy/source, có thể chuyển thư mục; không chứa client/assets/DB và không tự dựng networkisolation.
Launcher gắn sẵn `--battle-outcome`/profile/bombprofile; không truyền overrideprofile/policy. Với topology đã kiểm:

```bash
kr_four_ports=()
for kr_four_port in {3808..3998..10}; do kr_four_ports+=(--port "$kr_four_port"); done
python3 -I /absolute/four-player-bundle/run.py --out /absolute/run-four --bind-ip 10.77.0.1 --channel-ip 10.77.0.1 --channel-port 3858 --source-ip A=10.77.0.2 --source-ip B=10.77.0.3 --source-ip C=10.77.0.4 --source-ip D=10.77.0.5 "${kr_four_ports[@]}"
```

Chạy cùng [recipe cô lập/source/raw](../docs/evidence/peer-endpoints/README.md#cp203), copyWine4b và riêngprefix/IP/netns;
sourceclient giữ nguyên. [Scope/authority/knownstartupfailure](../docs/PROTOCOL.md#four-portable-guards) phân biệt native2v2
đã kiểm với unknownhardening/Internet/K7 và4item/terrain/rescue/needle chưa tíchhợp. Gói hai người hiện hữu giữ entrypoint cũ.

CP204 thêm [recipient-safe transport và giới hạn](../docs/PROTOCOL.md#four-transport-bounds): bound65536wire,
pertransport lifetime1MiBinput/4096chunks,2MiBattemptedoutput/4096sendcalls, chunk/framebucketburst128+32/s;
Battle reset không xóa budgets. Chạmquota đóngconnection/fence room; cần processlifetime mới để cấp lại quota.
CP205 thêm opt-in `--abort-room` vào lệnh bundle bốn người: cần preset đã pin và `--battle-outcome`
(bundle đã cố định). [Contract/giới hạn](../docs/PROTOCOL.md#four-member-abort-room): guest/hostEOF khi loaded
→unranked180/setup585/107/110/ba survivorRoom; khôngrankgiả/late158/Start3người/reconnect.
CP206 gói mới67pins và tự ghi `run-metadata.json`, `service-state.json`, `health.json` vào mỗi `--out` mới.
Healthreader phải match snapshotsequence/hash của state; runmetadata đã tồn tại sẽ từ chối để giữ lịch sử.
Thêm `--identity-store /absolute/identities.json` nếu muốn pin khai báo4identity giữa processrestart; parent phải có sẵn,
existingbytes phải đúng canonicalpin, không accountauth/resume. [Contract/cách đọc/giới hạn](../docs/PROTOCOL.md#four-health-identity).
Tại CP204 gói65pins; launcher từ chối serverPython còn hiện diện mà không cópin trướcimportserver. Khôngsignature,
khôngqueuednonblocking/backpressurebenchmark.335server/16bundle/214nonreader+247guard vànative4positive cónguồn;
Tại CP204 EOF/sendfailure chưa đưa ba nativepeer vềphòng; CP205 opt-in đã kiểm guest/hostEOF,
native sendfailure/quota còn theo gap/PLAN. AUD060qua204/kế208.


<a id="eight-session-preview"></a>
### Gói tám session preview

`python3 tools/export_probe_profile.py --preset eight-client-start --source-root local/research/codex --out local/eight-bundle --bundle`

Chạy `python3 -I local/eight-bundle/run.py --verify-only` trước. Entrypoint tám người nhận
`--source-ip A=IPv4` đến `H=IPv4` riêng, cùng `--out`, `--bind-ip`, `--port` như gói bốn người.
Chỉ phòng/load/peer; không có flag bom/result8. [Contract/bằng chứng/giới hạn](../docs/PROTOCOL.md#eight-session-preview).


EightPlayerService có opt-in `--bomb-profile` cho **đúng** measured`eight_current_baseline` của
[CP209](../docs/PROTOCOL.md#eight-mesh-owner-bombs); default preset/bundle CP208 không tự bật policy đó.
Profile khác bị từ chối; không có flag outcome/reset8. Gói đã xuất không tự cập nhật theo source hiện tại.


Từ [CP210](../docs/PROTOCOL.md#eight-two-team-cycles), chạy EightPlayerService với
`--bomb-profile <measured-eight-baseline.json> --battle-outcome` để bật fixed4v4 report-derived result/reset.
`--battle-outcome` cần measuredprofile; default preview/bomb-only không tự bật. CP210 native chạy source
đã freeze; gói8battle/relocation là bước kế, không coi bundleverify-only cũ đã qua native2cycles.


<a id="eight-battle-bundle"></a>
### Xuất và chạy gói tám người cố định 4v4

```bash
python3 tools/export_probe_profile.py --source-root local/research/codex --preset eight-client-battle --bundle --out local/eight-battle
python3 -I local/eight-battle/run.py --verify-only
python3 -I local/eight-battle/run.py --help
```

Gói mang profile47fixturealiases và`eight-bomb-profile.json`; launcher tự bật measured8baseline vàfixed4v4outcome.
Khi chạy, truyền`--out`, `--bind-ip`, `--channel-ip/--channel-port`, các`--port` và tám`--source-ip A=IPv4`…`H=IPv4`
riêng theo topology cục bộ đã chuẩn bị. `--profile`, `--bomb-profile`, `--battle-outcome` đãpin, khôngoverride.
Thưmục cóthể di chuyển trước chạy; launcher chdir đúngrootgói và kiểm71filepins trướcimport/listen.
Không chứaclient/assets; clientcopy vẫn chạyWine/offlineisolation theo recipe riêng.
[CP211 đã kiểm native8two4v4/reset/Start3 trên góiđãrelocation](../docs/PROTOCOL.md#eight-portable-battle).
Không Internet/1–7actual/fullinventory/auth; source-IPadmission là operatorpolicy. Integrity không signature.

### Fixed operator team layouts cho service tám client — CP213 WIP chưa merge

`server.eight_player_service` thêm `--team-layout 4v4|1v7`; `--allow-manner` chỉ dùng với profile đã có
`room_team_mode=create81_to_86_87`. Default4v4/Free0; opt-in Manner1 từ UI dùng selector echo qua86/87/180.
UnbalancedManner104 bịreject trướcroundallocation. Source CP213 được giao riêng, giữ nguyên bytes runtime: [provenance](../docs/evidence/eight-player/team-code-delivery.json);
planningPR không chứa code này. Layout là operatorpreset, chưa interactiveC2Steamchange.
Gói `eight-client-battle` vẫn khóa4v4/Free và từ chối override hai flags; không phát hành client/guardcopy.
[Nativecases/giới hạn](../docs/PROTOCOL.md#eight-team-variants); thứtự/negativepending chỉ ởPLAN.


`test_rust_account_worker.py --out local/<new-private-dir>`: build locked Rust testbinary, giữ source/testbinary,
chạy5 boundedworker cases trên realSQLite/KDF/current-threadTokio, giữ5 DB và kiểm integrity/FK/schema/audit/active.
Chỉ backend design; expected fault/panic trong test log, không KR/client/native account acceptance.


Từ CP244, `test_rust_account_worker.py` chạy7worker cases/7schema2DBs; mô tả5DB phía trên là scopeCP243.
`test_rust_idle_migration.py --binary <kr-admin> --baseline <sealed-CP243-worker-root> --out <new-private-dir>`
chỉ nâng5DB copies/mở10CLIprocess, so mọi oldbusinessrows/0001checksum/oldidleNULL/schema2. Không sửa baseline,
không backup/restore production hoặc nativeKR auth proof.


`export_rust_profile.py --four-startup-derived-dir <new-local-dir> --four-startup-peer-c <private-IP>
--four-startup-peer-d <private-IP>` mở rộng existing two-lobby/fixed-room inputs thành diagnostic4startup.
[Cách dùng/giới hạn](../rust/README.md#bốn-client-startup--cp245), [contract](../docs/PROTOCOL.md#rust-four-startup).
`test_rust_four_room.py --binary <kr-service> --config <four-config> --out <new-local-dir>` giữ7TCPcases,
preflight/frozen source-binary-fixtures/rawhashes/processcleanup; không thay native acceptance hoặc sinh oracle.


CP246: exporter `--four-owner-bombs` chỉ đi cùng đủfour-startupflags; `test_rust_four_room.py --owner-bombs`
kiểm14syntheticcases/capacityB2-D1/all4writes/known142-167/noeffect. [Contract/nativegiới hạn](../docs/PROTOCOL.md#rust-four-owner-bombs).
Hồi quy rank-enabled hai người dùng `test_rust_life.py` với pinned `--battle-profile` và `--pickup-checks`;
old `test_rust_room.py` immediateEOF107 không là acceptance đúng khi profile đã chọn delayedforfeit.


CP247: exporter `--four-life-reports` yêu cầu `--four-owner-bombs`/four-startup profile;
`test_rust_four_room.py --life-reports` kiểm17syntheticcases/fanout3/clear21once/currentdeath/no2rank.
Harness lưu `pid-observations.json` trướcSIGTERM và khi5s/3sdeadline, không nângtimeout.
[Native/giới hạn](../docs/PROTOCOL.md#rust-four-life); TCPclear21không thay nativeclear/rescueproof.


CP248: exporter `--four-results` cần `--four-life-reports --four-owner-bombs`/four-startup profile;
`test_rust_four_room.py --results` kiểm24syntheticcases/opposite2v2/typedrank4/16refresh/Start3/oldreportnegative.
[Nativefull175180/giới hạn](../docs/PROTOCOL.md#rust-four-results); bytehashCP202 không là nativeoracle hoặc fullauth/gateclosure.


CP249: exporter `--four-abort-room` cần `--four-results`; `test_rust_four_room.py --abort-role A|D` kiểm
scopedhost/guestEOF, đủ3postreturn585 mới cleanup, Ready0/chief/no175/nopending158. Native scope/giới hạn ở
[contract](../docs/PROTOCOL.md#rust-four-abort). Normalcombinedbomb-life test nay drain đúng lastD158 trước quietlife;
không đổi service/timeout. Run lỗi Btrfs giữ, explicittmpfs controls có export/hash; không là durabilityfix.


CP250: `export_rust_profile.py` có fixed8producer riêng và `--eight-battle`; `test_rust_eight_room.py` kiểm16ca TCP
startup8/ACK8/peer205/bom8-statpowers/allrecipientlife7/rank8-reset-Start3/EOFfences. Inputs tự sinh khôngnativeoracle.
[Nativecontract/giới hạn](../docs/PROTOCOL.md#rust-eight-baseline); notnative9admission/fullM4/auth/production.


CP251: `test_rust_eight_room.py --selector 0|1` kiểm actualTCP với fixed `eight_team_layout` trong config;
`--manner-negative` chỉ cho1v7/selector1, kiểm hai104/noBattlewire/transportalive-Back86. Exporter nhận
`--eight-team-layout 4v4|1v7` khi có `--eight-battle`. [Native/failedruns/giới hạn](../docs/PROTOCOL.md#rust-eight-teams).


CP252: `export_rust_profile.py --ninth-admission-probe-peer <private-IP> --ninth-admission-derived-dir <local-dir>`
chỉ dùng sau eight-battle; tạo lobby identity9, không thêm slot phòng. `test_rust_ninth_admission.py --binary ...
--config ... --out ...` kiểm sáu ca realTCP tổng hợp. `rust_ninth_probe.py` có `seed_eight` cho harness cô lập;
tám connection đó là synthetic, phải ghi rõ khi kết hợp client KR thật. [Recipe và giới hạn](../docs/PROTOCOL.md#rust-ninth-admission).

<a id="rust-account-bridge-check"></a>
## Kiểm admission account Rust, CP253

`test_rust_account_bridge.py --out <new-private-dir> --oracle-manifest <pinned-native-manifest>`
đóng băng test binary/source/migrations/oracle, chạy7ca thư viện/6 SQLiteDB thật rồi replay3body native CP217
qua example Rust. Kiểm integrity/FK/schema, absence plaintext password, source unchanged và PIDgone.
Không tạo oracle từ encoder; oracle phải có pin raw và expected từ native evidence độc lập.
[Contract](../docs/PROTOCOL.md#rust-account-bridge), [recipe/hash](../docs/evidence/rust-service/README.md#cp253).
Đây là kiểm library/backend và replay ngoại tuyến, chưa chạy native KR với account backend hoặc đóng M5.

## Account lobby opt-in CP254

[Contract/limits](../docs/PROTOCOL.md#rust-account-serving), [metadata](../docs/evidence/rust-service/account-serving.json).
Rust `account_admission` dùng DB/private Unix socket và hai known zero-profile, session64→frontend32 riêng, không password trênTCP.
82Rust/9library8DB3retainednativebody/16TCP/11startupguards; nativeR5 có haiKR/Wine/copy4b/137-291-render/argv/18exactTCP.
Raw ở `local/research/codex/rust-account-native-r5/native-pair`, 100file/41,852s/cleanup0 và native-verification/UIreview ởparent.
PrivateTMPFS DB/log/raw/exporthash, khôngBtrfsdurabilityfix. NativeR2/R3/R4fail và preparationfail giữ nguồn/raw.
`tools/test_rust_account_serving.py --binary <kr-service> --admin <kr-admin> --config <two-profile> --out <new-private-dir>`
kiểm synthetic TCP, khôngnativeoracle. Accountmode reject room/battle/unknownprofile; native negative/lifecycle/fullM5 còn thiếu.
Python/diagnostic rollback giữ. Internet thật chưa kiểm.

`test_rust_life.py --account-admin <kr-admin>` tái dùng cùng basicTCP suite qua realSQLite/privateUnix launcher;
[rust_account_fixture.py](../tools/rust_account_fixture.py) giữ credentials trongprivate raw, khôngpublicpasswordAPI.
59ca gồm freshowner/free-slot/newchannel/rejoin/currentnextkey và oldchannelcorrelatornegative;16accountlobbyregression riêng.
NativeKRacceptance xem [accountbasic](../docs/PROTOCOL.md#rust-account-basic), không suy từ syntheticencoder/serverlog.


Các harness `test_rust_four_room.py`, `test_rust_eight_room.py` và `test_rust_ninth_admission.py` ghi
`wire-boundary.json` khi scenario đạt: next_sequence thực của receiver trước finally-close. So differential
chỉ claim frame đã được driver đọc; raw vẫn giữ notification đóng cuối không đọc. Explicit EOF và negative
assertions vẫn giữ. Đây là phép đo synthetic TCP, không native KR oracle; [giới hạn R1b](../docs/PROTOCOL.md#rust-r1b-policies).


`test_rust_player_slots.py --binary /path/to/kr-service --config /path/to/local-fixed2-config.json --out /path/to/new-output`
kiểm TCP `first_vacant`: B tạo phòng, A vào slot1, chuyển host, B tái dùng slot0; đối chiếu ID/tên/state ở cả hai view.
Năm guard trước bind dùng pin hợp lệ nhưng thay opaque body/header, một tên, identity hoặc policy không hợp lệ.
Lưu config/raw log/receiver boundary/binary hash và cleanup; đây là synthetic TCP, không native KR acceptance.
[Contract và giới hạn](../docs/PROTOCOL.md#rust-r1c-player-slots).


`test_rust_player_slots.py` bổ sung ca `foreign-common-header`: mọi fixture phòng được đổi cùng byte opaque
header và pin hash mới hợp lệ; phải từ chối trước bind vì ngoài header profile00967. Bộ hiện8 ca gồm6pre-bind
negative và2slot lifecycle; [R1d contract/limits](../docs/PROTOCOL.md#rust-r1d-wire-builders).

`test_rust_persistent_character.py --binary <kr-service> --admin <kr-admin> --config <baseline bốn actor> --out local/<mới>`
kiểm serving account/SQLite/TCP thật: commit preference trước110 dưới writer lock, unsupported/relogin/revoke và
survivor/shutdown. Đây là method=test, không là client KR. [Native và giới hạn](../docs/protocol/auth-session.md#rust-persistent-character).

`test_rust_selected_players.py --database-accounts --persist-matches` thêm writer-lock-before-Start/result,
đối chiếu participant/outcome DB và hủy vòng dở khi cleanup vào suite roster hiện có. Yêu cầu các tham số binary,
admin, config, baseline và out như trước; `--active-departure` kiểm người rớt vẫn có rank/history. Đây là kiểm
TCP/SQLite, không thay native acceptance. [Journal serving](../docs/protocol/life-results.md#rust-match-journal-serving).

`rust_map_catalog.py --base <baseline> --profile <map JSON> --profile <map JSON> --out local/<mới>` dựng metadata
nhiều row, checksum và packet từng map. Profile/bodies đầu là mặc định. Đây là candidate generator, không oracle.
`test_rust_map_selection.py --binary <kr-service> --admin <kr-admin> --config <catalog bốn actor> --out local/<mới>`
kiểm current/reverse map, guest/malformed denial và fresh room, cùng account/DB isolation bằng TCP/SQLite. Relay bind
của suite dùng loopback và budget8offer để các launcher tổng hợp chưa nối companion không cạn budget4 của native.
[Contract, native và giới hạn](../docs/protocol/load-phase.md#rust-room-map-selection). Không chỉnh exporter pack.
