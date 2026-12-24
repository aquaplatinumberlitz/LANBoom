"""Stable regression IDs. A test of the server never closes a client case."""

from dataclasses import dataclass


@dataclass(frozen=True)
class Case:
    id: str
    priority: str
    lane: str
    steps: str
    expect: str
    recipe: str = ""


AI_OPENINGS = {
    "ai-desert": "Fm_AIBtlDesert05",
    "ai-patrit": "Fm_AIBtlPatrit14",
    "ai-tomb": "Fm_AIBtlTomb22",
}

FOREST_ROWS = {"Forest02": 367, "Forest12": 381, "Forest14": 395}

DRAW_CASES = {
    "pvp-draw", "pvp-stalemate", "captain-stalemate",
    *(f"{mode}-time-{name.lower()}" for name in FOREST_ROWS for mode in ("pvp", "captain")),
}

UNEVEN = {"pvp-uneven", "captain-uneven"}
SIX_SEATS = {"pvp-six", "captain-six", "captain-six-idle", "captain-six-contact"}

FOUR_SEATS = {
    "pvp-reteam-colors", "captain-reteam-colors",
    "captain-colors-first-quit", "captain-colors-last-quit", "pvp-colors-first-quit",
    "pvp-colors", "captain-colors",
    "captain-four-drop", "pvp-four-drop",
    "captain-transfer-four-drop",
    *(f"{mode}-{name.lower()}" for name in FOREST_ROWS for mode in ("pvp", "captain")),
    "captain-duo", "captain-transfer", "captain-quit", "captain-rescue",
    "pvp-quit", "pvp-four", "pvp-contact", "pvp-rescue",
}

PVP_MAPS = {recipe: next((name for name in FOREST_ROWS if recipe.endswith("-" + name.lower())), "Forest07")
            for recipe in FOUR_SEATS | SIX_SEATS | DRAW_CASES}

WAVE_HITS = {"pen-hit": ("MonPen01", 10), "seal-hit": ("MonSeal01", 8),
             "turtle-hit": ("MonTurtle01", 28), "turtle-bridge": ("MonTurtle01", 28)}

BATTLE_DROPS = {"battle-drop", "captain-drop"}

STAGE_LOSS = {"boss-host-loss", "boss-guest-loss"}
STAGE_EXIT = {"boss-host-stage", "boss-guest-stage", *STAGE_LOSS}
EXIT_BOSS = {"boss-host-quit", "boss-guest-quit", *STAGE_EXIT}

DEFEAT_MAPS = {
    "golem-lane-host": "MonGolem01",
    "golem-lane-guest": "MonGolem01",
    "golem-host-quit": "MonGolem01",
    "golem-guest-quit": "MonGolem01",
    "snow-defeat": "MonSnowBear07",
    "pen-defeat": "MonPen01",
    "seal-defeat": "MonSeal01",
    "turtle-defeat": "MonTurtle01",
    "golem-defeat": "MonGolem01",
    "boss-defeat": "MonWarsBBR",
}


def registry():
    # The RC3 denominator is immutable. The other groups are additive.
    rows = """
S1-INVITE|P0|A||Packaged offline S1 invite enables Play on first launch|invite
RC3-3|P0|A|login shop leave_shop logout login|Launcher visible again, second login without server restart|cycle
RC3-14|P0|B|shop offer buy leave_shop shop leave_shop|Unlock All Xu 999999 before, immediately after purchase and on re-entry|xu
RC3-18|P0|B|shop offer buy leave_shop profile bag close_bag|Purchase accepted with free slots, exactly one debit and grant, item visible|purchase
BOOM-EQUIP|P1|B|profile bag equip unequip close_bag|Register and remove owned boom 153198; verify both slot transitions and unchanged wallet|boom-equip
RC3-13b|P0|B|profile bag cancel_delete delete close_bag logout login profile bag close_bag|Cancel unchanged; confirm removes exactly one owned item and stays removed|delete
RC3-19b|P0|B|shop offer gift leave_shop logout login profile bag close_bag|Sender debited once; correct recipient sees one gift after fresh login|gift
RC3-1|P1|C|profile close_profile|Inactive BoomPass and daily missions hidden in lobby|toolbar
RC3-2a|P1|A|login logout|Back returns cleanly without AttendanceKing.luc|back
RC3-4|P1|B|profile close_profile shop leave_shop|Rendered profile and Shop gold equal wallet|gold
RC3-5|P1|B|profile close_profile|Unlock All displays configured cap 585 on RC4|level
RC3-6|P1|A|login logout login|Remember full login ID, not display name|remember
RC3-10|P1|C|profile close_profile|Confirm characters 8,9,10,11 and reopen the picker after each selection|choices
RC3-7|P2|B|profile bag close_bag|Timed and permanent boom tooltips show distinct correct durations|rental
RC3-8|P2|B|profile close_profile|Three email buttons have consistent font and fit|email
RC3-9|P2|B|profile close_profile|View all tooltip fits in character picker|all-label
RC3-12-13a-19a|P2|B|shop offer cancel leave_shop profile bag cancel_delete close_bag|Sell, password and gift dialogs fit and read clearly|dialogs
RC3-16-17|P2|B|profile close_profile shop browse leave_shop|Pet tooltip has no format literals; Boom and hats match their own sprites|shop-visual
O1-20|P0|A|login logout|Hidden for 20s, max gap below 2000ms, no disconnect and final interaction successful|heartbeat
RC2-GUEST|P0|A|login shop leave_shop create leave logout login|Guest 1P or 2P then existing account, same server|cycle
RC2-PET|P0|B|profile bag close_bag|Pet tooltip does not crash My Page|pet
RC2-PRACTICE|P0|C|create ready play result return_room leave|Practice starts, client plays and exits to lobby without crash|practice
RC2-SOLO|P0|C|create ready play result return_room leave|Solo loss after self-trap reaches result and returns|solo
RC2-EXIT|P0|A|login logout login|Login exit and relaunch without restart|login-exit
ROOM-TEAM-EARLY|P0|C|create team ready play result return_room leave|585 then 97 before setup; both clients show accepted color, play and return|early
ROOM-BADGE-EXIT|P0|C|profile close_profile create leave profile close_profile|Badge 1600033 and captain equipped, three room exits and reopen profile|badge
PVP-DRAW|P0|C|create team start result return_room leave|Forest07 both eliminated: two draws, all_dead, one payment each and four HÒA labels|pvp-draw
PVP-STALEMATE|P1|C|create team start result return_room leave|Forest07 120s HUD on both seats, timeout, two draws, one payment each and four HÒA labels|pvp-stalemate
PVP-TIME-FOREST12|P1|C|create map team start result return_room leave|Forest12 two-minute HUD and draw on both clients, one reward per player|pvp-time-forest12
CAPTAIN-TIME-FOREST12|P1|C|create map team start result return_room leave|Captain Forest12 two-minute HUD and draw on both clients, one reward per player|captain-time-forest12
CAPTAIN-STALEMATE|P1|C|create team start result return_room leave|Captain Forest07 120s HUD on both seats, timeout, two draws, one payment each and four HÒA labels|captain-stalemate
CAPTAIN-START|P0|C|create team ready play quit_match|Captain Forest07: both clients reach a playable arena and see both leaders|captain-start
CAPTAIN-TRANSFER-DROP|P0|C|create team start result return_room start drop_battle login join ready leave_ready|Forest07 Captain 2v2: after D pops A, losing host B must not end the rematch while D survives|captain-transfer-four-drop
CAPTAIN-FOUR-DROP|P0|C|create team start drop_battle login join ready leave_ready|Forest07 Captain 2v2: captain disconnect ends the round despite a teammate, three results and same-room rejoin|captain-four-drop
PVP-FOUR-DROP|P0|C|create team start drop_battle login join ready leave_ready|Forest07 PvP 2v2: host disconnect leaves play active until last teammate dies, three results and same-room rejoin|pvp-four-drop
PVP-QUIT|P0|C|create team ready play result return_room leave|Forest07 2v2: host exits; only the last elimination ends the round|pvp-quit
CAPTAIN-COLORS-FIRST|P0|C|create team ready play result return_room leave|Captain four colors: blue leaves then green and yellow die before red wins|captain-colors-first-quit
CAPTAIN-COLORS-LAST|P0|C|create team ready play result return_room leave|Captain four colors: green and yellow die then blue leaves before red wins|captain-colors-last-quit
PVP-COLORS-FIRST|P0|C|create team ready play result return_room leave|PvP four colors: blue leaves then green and yellow die before red wins|pvp-colors-first-quit
CAPTAIN-QUIT|P0|C|create team ready play result return_room leave|Captain 2v2: host captain leaves with a surviving teammate; three results and payments|captain-quit
PVP-FOREST12|P0|C|create map team ready play result return_room leave|Forest12 2v2: both red players eliminated, four matching results and rewards|pvp-forest12
CAPTAIN-FOREST12|P0|C|create map team ready play result return_room leave|Forest12 2v2: ordinary death does not end the round, captain loss does|captain-forest12
CAPTAIN-DUO|P0|C|create team ready play result return_room leave|Captain 2v2: regular member elimination does not finish the match; captain loss ends it on four seats|captain-duo
CAPTAIN-TRANSFER|P0|C|create team ready play result return_room ready play result return_room leave|Captain 2v2: D pops red captain for KILL 01; losing D alone ends the rematch with counters reset|captain-transfer
PVP-FOUR|P0|C|create team ready play result return_room leave|Forest07 2v2: eliminate both red players, verify four returns and payments|pvp-four
PVP-UNEVEN|P2|C|create team leave|Reject a 2-1-1 room without starting PvP; fit the notice and return to lobby|pvp-uneven
CAPTAIN-UNEVEN|P2|C|create team leave|Reject a 2-1-1 room without starting Captain; fit the notice and return to lobby|captain-uneven
PVP-SIX|P0|C|create team ready play result return_room leave|Forest07 2v2v2: eliminate red and yellow, verify all six payouts and panels|pvp-six
CAPTAIN-SIX|P0|C|create team ready play result return_room leave|Forest07 2v2v2: red captain then yellow captain fall, blue team wins|captain-six
CAPTAIN-SIX-IDLE|P0|C|create team ready play result return_room leave|Forest07 2v2v2: only A and C fall, D and F remain idle, blue wins on all six screens and receipts|captain-six-idle
CAPTAIN-SIX-CONTACT|P0|C|create team ready play result return_room leave|Forest07 2v2v2: D captures red captain A, probe red teammate E before yellow C falls; verify six receipts|captain-six-contact
PVP-COLORS|P0|C|create team ready play result return_room leave|Forest07 four teams: green wins only after red, blue and yellow are eliminated|pvp-colors
PVP-RETEAM|P0|C|create team ready reset_ready ready play result return_room leave|PvP host swaps color with three guests ready, confirm reset then play to completion|pvp-reteam-colors
CAPTAIN-RETEAM|P0|C|create team ready reset_ready ready play result return_room leave|Captain host swaps color with three guests ready, confirm reset then play to completion|captain-reteam-colors
CAPTAIN-COLORS|P0|C|create team ready play result return_room leave|Forest07 Captain four teams: green wins only after red, blue and yellow are eliminated|captain-colors
PVP-CONTACT|P1|C|create team ready play result return_room leave|Forest07: D pops A for KILL 01 without ending PvP until C also dies, verify four returns and payments|pvp-contact
PVP-RESCUE|P1|C|create team ready play result return_room leave|Forest07: D saves A for SAVE 01 and no kill, both survive while C and B die|pvp-rescue
ITEM-NEEDLE-SELF-RESCUE|P0|C|create team ready play result return_room leave|Forest07 2P: trap the player, press Ctrl to use Kim/Needle, verify self-rescue, one use, peer state and continued result|item-needle
ITEM-SHIELD-BLOCK|P0|C|create team ready play result return_room leave|Forest07 2P: collect Khiên, take controlled hits, measure the exact KR protection/consumption/expiry rule, and verify the resulting trap/death state on both clients|item-shield
ITEM-SENSOR-USE|P1|C|create team ready play result return_room leave|Forest07 2P: collect and use Sensor/La bàn, verify activation, duration/expiry, visible effect and peer synchronization|item-sensor
ITEM-SCANNER-RUNTIME|P1|C|create team ready play quit_match|Forest07 2P: collect Scanner, verify one-charge local reveal within two tiles, an unchanged out-of-range control and no peer effect; round reset remains a separate fixture|item-scanner
ITEM-BOND-TRAP-RUNTIME|P1|C|create team ready play quit_match|Forest07 2P: collect Bond/Trap family items, place them, trigger them with the peer, verify effect, expiry and charge consumption|item-bond-trap
ITEM-OXYGEN-RUNTIME|P1|C|create team ready play result return_room leave|Hazard map 2P: collect Oxygen, survive the hazard, verify timer depletion, peer state and post-round reset|item-active-probe
ITEM-POTION-RUNTIME|P2|C|create team ready play result return_room leave|Forest07 2P: collect Potion, apply it, verify state change, duration, consumption and relogin/reset|item-potion
ITEM-VEHICLE-HIT|P1|C|create team ready play result return_room leave|Forest07 QA placement 2P: collect a vehicle, verify movement/boost, take one bomb hit and lose only the vehicle, then verify the next hit follows the normal death rule|item-vehicle
ITEM-DART-RUNTIME|P1|C|create team ready play quit_match|Forest07 QA placement 2P: collect Dart, emit 127/sub0 and 138, verify peer 172 and keep the room alive|item-dart
ITEM-SPRING-RUNTIME|P1|C|create team ready play quit_match|Forest07 QA placement 2P: collect Spring, emit 127/sub2, verify peer spring170 and keep the room alive|item-spring
ITEM-DRILL-RUNTIME|P1|C|create team ready play quit_match|Forest07 QA placement 2P: collect Drill, clear the adjacent box with 127/sub3 and verify peer 170/sub3 without disconnect|item-drill
ITEM-REMOTE-BOMB-RUNTIME|P1|C|create team ready play quit_match|Forest07 QA placement 2P: collect RemoteBomb, place it with the remote flag, detonate with 122 and verify peer 158|item-remote-bomb
ITEM-NITRO-RUNTIME|P1|C|create team ready play result return_room leave|Vehicle map 2P: collect Nitro, verify boost, charge consumption, peer movement and reset|item-active-probe
ITEM-FUEL-RUNTIME|P1|C|create team ready play result return_room leave|Vehicle map 2P: collect Fuel, consume it while mounted, verify fuel state and exhaustion|item-active-probe
ITEM-HOLLOW-BOMB-RUNTIME|P1|C|create team ready play result return_room leave|Forest07 2P: collect HollowBomb, use it, verify its distinct blast/terrain behavior, peer state and charge reset|item-active-probe
ITEM-COOKIE-ROLLER-RUNTIME|P2|C|create team ready play result return_room leave|Map with CookieRoller: collect and use it, verify movement effect, peer state and round reset|item-active-probe
CAPTAIN-RESCUE|P0|C|create team ready play result return_room leave|Forest07: D rescues captain A for SAVE 01; red wins only when captain B falls|captain-rescue
PVP-REWARDS|P0|C|create team ready play result return_room ready play result return_room leave|Forest07 twice; verify each result against the same match receipt|pvp
RANKED-SUPER|P0|C|login create ready play result return_room leave|Đấu rank/Siêu cấp: ghép trận, luật và kết quả đúng, cập nhật hạng/điểm một lần, thoát và vào lại không mất trạng thái|
TOURNAMENT-BRACKET|P0|C|login create ready play result return_room leave|Giải đấu: tạo/ghép nhánh, chơi trọn lượt, thắng/thua và chuyển nhánh đúng, phần thưởng và trạng thái lưu một lần|
SHOP-OPEN|P0|B|shop browse leave_shop|Shop visible and return to same lobby without disconnect|walk
BAG-OPEN|P0|B|profile bag close_bag|Open inventory and return with same wallet and equipment|walk
MAP-SWITCH|P1|C|create map leave|Forest07 to Forest12 preview and selected map change|map
MONSTER-FIRST|P1|C|create map map leave|Monster tab: first click opens map list, Pen and Seal both selected and displayed|monster-first
MAP-FIRST|P1|C|create map map map map map map leave|Open AI picker once on entry, select four AI maps and reject two unrelated rows|map-first
MAP-EARLY|P1|C|create map map map map map map leave|Open AI picker before setup; verify four map previews and two rejected choices|map-early
PLAZA-SQUARE|P1|C|login create leave logout|Quảng trường: vào LobbySquare, đồng bộ người chơi/di chuyển, cổng khu vực, mở Shop rồi quay lại và thoát sạch|
PLAZA-FISHING|P1|C|login create leave logout|Câu cá: vào khu câu, thả cần, nhận tín hiệu cá cắn, bắt cá, thưởng và số dư đúng một lần, quay về sảnh|plaza-fishing
F6-12|P1|C|create ready play result return_room leave logout login create leave|CCFesta: trận thật qua mốc 100 điểm, tăng hạng và vé đúng một lần, giữ sau đăng nhập lại|ccfesta
CUSTOM-MAP|P1|C|login create ready play result return_room leave|Map sáng tạo: tạo/sửa/kiểm tra/lưu/chọn map, đồng bộ hai phía, chơi đúng mục tiêu và lưu kết quả|custom-map
ROOM-QUIT|P0|C|create team ready play result return_room ready play quit_match|Both seats quit Forest07 in turn; check forfeit, rewards, rejoin and host transfer|forfeit
ROOM-HOST-DROP|P0|C|create team drop_host login join ready leave_ready|Close host game after guest Ready; same S1, new login, same room and new host|host-drop
CAPTAIN-HOST-DROP|P0|C|create team start drop_battle login join ready leave_ready|Forest07 Captain 1v1: host disconnects, guest wins once, host logs in and rejoins without Ready or reward|captain-drop
PVP-HOST-DROP|P0|C|create team start drop_battle login join ready leave_ready|Host disconnect during PvP: guest wins once, host rejoins the same room without Ready or reward|battle-drop
ROOM-HOST|P0|C|create leave join leave|Host migration and rejoin without stale Ready|host
HEARTBEAT-10|P0|A|login shop leave_shop logout login shop leave_shop logout|Suspend launcher, identify heartbeat expiry and relaunch on the same server|beat-loss
TRAY-SERVER|P1|A|login logout|Hide and activate launcher and server, single clear status, close warns|tray
WINDOW-SCALE|P1|A|login logout|Intro fills resized viewport and fullscreen, no black or yellow quadrant
MODAL-HOVER|P1|A||Register, settings and help: stable VI modal header and backdrop while hovering Close|modal-hover
REGISTER|P2|A|login logout|Registration path follows configured policy
BAG-EXPAND|P1|B|profile bag close_bag|Expand by 1/5/10 pages, cap 40, no item consumed at cap|bag-expand
BAG-EMPTY|P1|B|profile bag close_bag|New Unlock All user has no injected inventory, max level retained|empty-bag
PROFILE-REMOVE|P1|B|profile bag unequip info close_profile profile bag equip close_bag|Remove 217 or 218 or both before changing character, reopen, check DB and restore|profile-remove
PROFILE-SWITCH|P1|B|profile bag equip close_bag profile bag unequip close_bag profile bag close_bag|Choose character 8 then equip 218 before closing; preserve 217, restore and reopen|profile-switch
PROFILE-218|P1|B|profile bag unequip close_bag profile bag equip close_bag profile bag close_bag|Remove and restore slot 218 without modifying 217 or other gear across profile visits|profile-218
SHOP-SELL|P1|B|shop leave_shop profile bag sell close_bag logout login profile bag close_bag|Cancel then sell medal 1600033 once, +20000 Lucci and no other delta after login|sell
SHOP-SELL-NAME|P1|B|shop leave_shop profile bag sell close_bag logout login profile bag close_bag|VI receipt repeats the same badge name as the confirmation, using the completed SHOP-SELL frames|sell-name
GEAR-CYCLE|P1|B|profile bag equip close_bag create ready play result return_room leave profile bag unequip close_bag|Boom, hat, clothing, glasses, wings visible in game and removable|gear-cycle
GEAR-OWNER|P1|B|shop offer cancel leave_shop|Compare character-exclusive suit before and after character ownership|gear-owner
GEAR-RENT|P1|B|profile bag expire close_bag logout login|Expire during session, refresh open bag, profile and peer view|rental-expire
GEAR-PEER|P1|B|profile bag close_bag create leave profile bag unequip close_bag create leave profile bag unequip close_bag create leave profile bag equip close_bag create leave profile bag equip close_bag create leave|217 and +15 independently visible to peer; four states and restore, require a separate badge reference|peer-gear
GEAR-HORN|P1|C|create leave|Peer sees entry fanfare on/off/on and not after expiry
SHOP-CATEGORIES|P1|B|shop browse leave_shop|Background, flag, floor, effects and ID gated according to verified availability|shop-visual-extended
SHOP-FULL|P1|B|shop offer buy leave_shop|Full inventory or one Xu short: correct VI denial without purchase or mutation|denied
SHOP-TEXT|P2|B|shop browse leave_shop|Names, descriptions, Vietnamese terminology and item tooltips fit|shop-text
GE-BUG-001|P1|C|create map leave|Compare special mode families including Fm and CaJJ|f2-mode-probe
GE-BUG-002|P1|C|create map ready play result return_room leave|Coloring respawn, paint, obstacles and score|f2-mode-probe
ROLE-RESULT|P0|C|create map team ready play result return_room ready play result return_room map ready play result return_room ready play result return_room leave|Zombie04 and Gumiho01: each seat self-traps as human; verify both role portraits, awards and DB|role-result
ROLE-TIMEOUT|P1|C|create map team ready play result return_room map ready play result return_room leave|Zombie04 and Gumiho01: both views agree on carrier, surviving human wins on timeout, verify history and both rewards|role-timeout
ZOMBIE-CLOCK|P1|C|create map team ready play result return_room map ready play result return_room leave|Both Zombie04 and Gumiho01 countdowns reflect the 90 second deadline|role-clock
ROLE-MARKER|P1|C|create map team ready play result return_room map ready play result return_room leave|Local arrow on each seat at both idle spawns on Zombie04 and Gumiho01|role-marker
GE-BUG-003|P0|C|create map team ready play result return_room map ready play result return_room leave|Gumiho01 and Zombie04: 10s idle, contact, sync before rank and both receipts; also require human timeout wins|role-contact
GE-BUG-004|P1|C|create map ready play result return_room leave|Kart laps and Baseball objective distinct from Pong
GE-BUG-005|P1|C|create map ready play result return_room leave|F2 objective, score and win across Rabbit, Hamster, Wriggle and related modes|f2-mode-probe
GE-BUG-006|P1|C|create map ready play result return_room leave|F2 per-player result, EXP and gold match settlement|f2-mode-probe
GE-BUG-007|P0|C|create map ready play result return_room leave|Compare visible, active and required monsters with map-specific roster and hits
GE-BUG-008|P1|C|create map ready play result return_room leave|Boss HP, anger and next-stage script|pve-boss
AI-DUO|P0|C|create start result return_room leave|Forest24 two humans against two bots; both idle losses and both rewards; final 30 gold and 07.5% digits|ai-duo
AI-REPEAT|P0|C|create solo_start result return_room solo_start result return_room leave|AI opponent defeats idle player twice on Forest24; check both settlements and +30 each round; final 30 gold and 07.5% digits|ai-repeat
AI-DESERT|P1|C|create map solo_start quit_match|Desert05: two bot bombs received by both peers with idle human; exit without reward|ai-desert
AI-PATRIT|P1|C|create map solo_start quit_match|Patrit14: two bot bombs received by both peers with idle human; exit without reward|ai-patrit
AI-TOMB|P1|C|create map solo_start quit_match|Tomb22: two bot bombs received by both peers with idle human; exit without reward|ai-tomb
AI-ROOM|P1|C|create leave|Hợp Sức: opposing slot row and Forest24 preview, not Golem; room only|ai-room
GE-BUG-009|P1|C|create map ready play result return_room leave|AI Battle and Monster opponents use their own rules|gebug009
GE-BUG-010|P1|B|shop browse leave_shop|Shirt and hat slot for tabs 0, 6 and 255|shop-visual-extended
ROOM-MEDALS|P1|C|profile close_profile create leave|Both clients see both Lv585 medals matching MyPage|room-medals
PET-SWAP|P1|B|profile close_profile shop browse offer buy leave_shop profile close_profile profile close_profile|Bunny to seeded Dragoni to Bong, feed both and reopen; UI, 583, inventory and balances agree|pet-swap
GE-BUG-011|P1|B|shop browse offer buy leave_shop profile close_profile|Buy Dragoni 4100192, project PetType 4, select it and verify persistence|pet-purchase
GE-BUG-012|P1|B|profile bag equip close_bag create map solo_start quit_match profile bag unequip close_bag profile bag equip close_bag create map solo_start quit_match profile bag unequip close_bag|Seeded Bomb295 and Bomb310: icon, registration, placement in MonGolem01, removal and balance|boom-art
GE-BUG-013|P1|B|profile bag close_bag|CharDeco layers for wings, MotionBlur and glasses|chardeco-layers
BAG-BACKDROP|P1|B|profile bag equip close_bag profile bag unequip close_bag|1600140 goes into tile 220, can be removed, title intact, balances unchanged; no art claim|backdrop
BAG-BACKDROP-OLD|P1|B|profile bag unequip close_bag profile bag equip close_bag profile bag unequip close_bag|Recover legacy 219 via tile 220 then equip and remove 1600140; no art claim|backdrop-legacy
BAG-DECOR-SET|P1|B|profile bag equip close_bag profile bag equip close_bag profile bag equip close_bag profile bag equip close_bag profile bag unequip close_bag profile bag unequip close_bag profile bag unequip close_bag profile bag unequip close_bag|Four SlotDeco tiles 220, 223, 225, 226 coexist and clear independently, no art claim|decor-set
PROFILE-DECOR-SWITCH|P1|B|profile bag unequip info close_profile profile bag equip close_bag|Switch alone retains all four tiles; explicit removals before switching persist individually|decor-switch
GE-BUG-014|P1|B|profile bag close_bag|SlotDeco and avatar character binding|decor-switch
GE-BUG-015|P1|C|profile close_profile create leave|Both see level 16 with 1600040 as level 31 inside the room|level-plus
LEVEL-EXPIRED|P1|C|profile close_profile create leave|Expired 1600040 no longer changes room medal on either client|level-expired
GE-BUG-016|P1|C|create leave|Compare Badge 1600033, IDDeco and room decoration on peer
READY-EARLY|P0|C|join ready leave_ready|Guest Ready 95 after 585 but before setup; host sees Ready and both return to lobby|ready-early
READY-REPEAT|P1|C|create ready play result return_room ready play result return_room leave|Ready and Start with unmoved cursors after previous round; check requests 95 and 104 and peer UI|repeat
BOT-REPLACE|P0|C|create ready play result return_room leave|Kick, fail bot provisioning for add and fill, retry as same host and finish Forest07; final 30 gold and 07.5% digits|bot-replace
BOT-PREFERENCE|P1|C|create leave logout login|Failed bot match preference write preserves current setting across relogin|bot-preference
BOMB-COLLIDE|P0|C|create map ready play result return_room leave|Same tile: one shared bomb, one cancellation, both replant and lose with two receipts|bomb-collide
BOMB-HOLD|P0|C|create map ready play quit_match|Hold space while escaping the first blast then release and replant; compare 118/159 and lingering bombs on both views|bomb-hold
PEN-ROSTER|P0|C|create map ready play quit_match|MonPen01: check initial map monster delegations and both HUDs only|roster-MonPen01
SEAL-ROSTER|P0|C|create map ready play quit_match|MonSeal01: check initial map monster delegations and both HUDs only|roster-MonSeal01
TURTLE-ROSTER|P0|C|create map ready play quit_match|MonTurtle01: 28 delegations and four initial purple cells vacated on both seats|roster-MonTurtle01
SNOW-ROSTER|P0|C|create map ready play quit_match|MonSnowBear07: check initial map monster delegations and both HUDs only|roster-MonSnowBear07
SNOW-HIT|P0|C|create map ready play quit_match|MonSnowBear07: three separate hits per enemy; count removals on both streams, no victory claim|snow-hit
SNOW-COLUMN|P0|C|create map ready play quit_match|MonSnowBear07: remove all five initial middle enemies, inspect next wave separately|snow-hit
TURTLE-HIT|P0|C|create map ready play quit_match|MonTurtle01: paired removal on initial wave with both players alive, no win claim|turtle-hit
TURTLE-BRIDGE|P1|C|create map ready play quit_match|MonTurtle01: remove an optional bridge star and a required star on both streams while alive|turtle-bridge
SEAL-HIT|P0|C|create map ready play quit_match|MonSeal01: paired removal on initial wave with both players alive, no win claim|seal-hit
PEN-HIT|P0|C|create map ready play quit_match|MonPen01: hit a penguin while alive and remove it on both streams|pen-hit
GOLEM-WIN|P0|C|create map ready play result return_room leave|MonGolem01: eliminate all 18, verify both PERFECT panels, payouts and lobby return|golem-win
BOSS-WIN|P0|C|create map ready play result return_room leave|MonWarsBBR to MonGolem01: defeat boss, clear all 18, verify both victories and payouts|boss-win
GOLEM-LANE|P0|C|create map ready play quit_match|Hit in the lower left lane of MonGolem01; count removals on both clients, quit to lobby|golem-lane
GOLEM-LANE-HOST|P0|C|create map ready play result return_room leave|After lower lane removals, transfer only live Golems to B; B can plant and lose|golem-lane-host
GOLEM-LANE-GUEST|P0|C|create map ready play result return_room leave|After lower lane removals, B quits without re-delegation; A can plant and lose|golem-lane-guest
GOLEM-SYNC|P0|C|create map ready play quit_match|MonGolem01: compare moving arena and relay loss on two idle players; no stage or victory claim|golem-sync
MAP-LOCALE|P1|C||EN/KO Monster map picker must not display Vietnamese names from S1|map-locale
BOSS-GOLEM|P0|C|create map ready play quit_match|Ten hits on MonWarsBBR, removal and new stage on both clients; compare Golem motion and relay|boss-golem
BOSS-GAUGE|P1|C|create map ready play quit_match|Verify HP fill, orange at hit five and nine updates on both views of MonWarsBBR|boss-gauge
BOSS-CLOCK|P1|C|create map ready play quit_match|Check both HUDs count down from 120s on current MonWarsBBR variant and reset to 120s on MonGolem01|boss-clock
SNOW-TIMEOUT|P0|C|create map ready play result return_room leave|MonSnowBear07 idle: both clocks expire, both lose once and return to the lobby|snow-timeout
SNOW-DEFEAT|P0|C|create map ready play result return_room leave|MonSnowBear07: both plant apart and die to their own blasts and lose, no draw or duplicate reward|snow-defeat
PEN-DEFEAT|P0|C|create map ready play result return_room leave|MonPen01: both plant apart and die to their own blasts and lose, no draw or duplicate reward|pen-defeat
SEAL-DEFEAT|P0|C|create map ready play result return_room leave|MonSeal01: both plant apart and die to their own blasts and lose, no draw or duplicate reward|seal-defeat
TURTLE-DEFEAT|P0|C|create map ready play result return_room leave|MonTurtle01: both plant apart and die to their own blasts and lose, no draw or duplicate reward|turtle-defeat
GOLEM-HOST-QUIT|P0|C|create map ready play result return_room leave|MonGolem01: host leaves, guest can still plant and lose, no PvP victory|golem-host-quit
GOLEM-GUEST-QUIT|P0|C|create map ready play result return_room leave|MonGolem01: guest leaves, host can still plant and lose, no PvP victory|golem-guest-quit
GOLEM-DEFEAT|P0|C|create map ready play result return_room leave|MonGolem01: both plant apart and die to their own blasts and lose, no draw or duplicate reward|golem-defeat
BOSS-DEFEAT|P0|C|create map ready play result return_room leave|MonWarsBBR: both clear boss, plant apart on Golem, see both traps and lose once|boss-defeat
BOSS-EXIT-ROSTER|P0|C|create map ready play quit_match|MonWarsBBR: guest must not reappear on MonGolem01 after leaving|boss-guest-stage
BOSS-EXIT-HOST|P0|C|create map ready play quit_match|MonWarsBBR: host must not overlap surviving guest on MonGolem01 after leaving|boss-host-stage
BOSS-LOSS-HOST|P0|C|create map ready play result return_room leave|MonWarsBBR: host leaves, guest clears boss, plants on Golem and loses; 0/30 rewards|boss-host-loss
BOSS-LOSS-GUEST|P0|C|create map ready play result return_room leave|MonWarsBBR: guest leaves, host clears boss, plants on Golem and loses; 30/0 rewards|boss-guest-loss
BOSS-HOST-QUIT|P0|C|create map ready play quit_match|MonWarsBBR: guest lands one hit before host leaves, then two from the same tile, HP preserved, no reward|boss-host-quit
BOSS-GUEST-QUIT|P0|C|create map ready play quit_match|MonWarsBBR: host lands one hit before guest leaves, then two from the same tile, HP preserved, no reward|boss-guest-quit
BOSS-TIMEOUT|P1|C|create map ready play result return_room leave|MonWarsBBR idle: run down both HUDs, both lose, return and receive one loss reward each|boss-timeout
GOLEM-HOLD|P0|C|create map solo_start quit_match|MonGolem01 solo: hold Space while dodging and replant after releasing|golem-hold
GOLEM-MISS|P0|C|create map solo_start quit_match|MonGolem01: two missed bombs, no removal, stage clear or reward, exit to lobby|golem-miss
PVE-BOSS|P0|C|create map ready play result return_room leave|MonWarsBBR: AI, two-way damage, HP, phases, next stage, respawn, co-op|pve-boss
PVE-MOBS|P0|C|create map ready play result return_room leave|MonGolem01 and monster maps: spawn, AI, damage, objective win/loss|pve-mobs
PVE-HERO|P1|C|create map ready play result return_room leave|CAhero01 has actual RPG objective and targets
PAIRWISE-BROWSE|P1|B||Both orders of Shop and My Page, category and inventory tabs|pairs
SMART-MONKEY|P1|B||Seeded legal bounded UI transitions and lobby reset|monkey
EN-SMOKE|P1|A|login shop leave_shop logout|English packaged journey|language-smoke
KO-SMOKE|P1|A|login shop leave_shop logout|Korean packaged journey|language-smoke
LOBBY-RELOGIN|P0|A|login logout login|Green re-login permits manual Play and password-only login|relogin
S1-STOP|P0|A|login|Stopping S1 while in lobby restores launcher with an error|stop-server
WIN10-2K|P0|A|login logout|Real 2560x1440 and DPI, package hash, taskbar
NET-M8|P0|A|login logout|Required release connectivity gates and reconnect
VISUAL|P1|A||Owner visual review on this exact build
"""
    cases = [Case(*line.split("|")) for line in rows.strip().splitlines()]
    for name in ("Forest02", "Forest14"):
        for mode in ("pvp", "captain"):
            recipe = f"{mode}-{name.lower()}"
            cases.append(Case(recipe.upper(), "P0", "C", "create map team ready play result return_room leave",
                              f"{mode} {name} 2v2: eliminate the losing team or its captain, four payments and results",
                              recipe))
            recipe = f"{mode}-time-{name.lower()}"
            cases.append(Case(recipe.upper(), "P1", "C", "create map team start result return_room leave",
                              f"{mode} {name}: two-minute HUD and on-time draw with two matching awards", recipe))
    return cases


RUST = {
    "CAPTAIN-QUIT": "captain_departure_waits_for_notifications_and_does_not_eliminate_normal_teams",
    "GOLEM-HOST-QUIT": "single_bomb_recipient_after_either_coop_exit_keeps_multiplayer_journal",
    "GE-BUG-012": "localized_stock_preserves_kr_cosmetic_layers_across_aliases",
    "SNOW-DEFEAT": "f3_direct_monster_clock_reaches_both_seats",
    "BOSS-TIMEOUT": "coop_defeat_records_losses",
    "PVP-DRAW": "all_dead_persists_only_draws",
    "PVP-CONTACT": "contact_credit_is_per_opponent_and_per_round",
    "PVP-RESCUE": "friendly_rescue_clears_current_trap_after_delivery_without_consuming_needle",
    "CAPTAIN-TRANSFER": "captain_contact_transfers_only_to_the_same_winning_member_for_one_rematch",
    "ROLE-TIMEOUT": "timed_win_survives_history_reload",
    "ROLE-RESULT": "role_round_elimination_prefers_only_survivor",
    "GE-BUG-003": "role_contact_requires_local_human_and_live_carrier_once",
    "ROLE-INIT": "role_table_reports_do_not_infect",
    "ROLE-DEATH-TAIL": "role_death_tail_is_bounded",
    "READY-EARLY": "ready_during_setup_is_published_only_after_final_write",
    "PVP-FOREST02": "catalog_guest_receives_map_with_roster_before_first_ready",
    "SHOP-SELL-NAME": "sale_receipt_preserves_stack_and_special_inventory_paths",
    "ROOM-TEAM-EARLY": "early_team_waits_for_setup",
    "ROOM-BADGE-EXIT": "tls_room_entry_clears_badge_rows",
    "PVP-REWARDS": "enabled_economy_settles_once_then_shop_equip",
    "RC3-18": "native_shop_buy_lucci_debits_balance",
    "BAG-EMPTY": "unlock_all_bag_only_contains_owned_items",
    "BAG-BACKDROP": "loaded_shop_ssi1_catalog_builds_sys_item_51_and_skips_stubs",
    "RC3-7": "inventory_expiry_matches_date",
    "RC3-10": "profile_exit_distinguishes_switch",
    "GEAR-RENT": "timed_items_extend_from_now",
    "GEAR-OWNER": "equip_requires_owned_active_item",
    "RC2-GUEST": "full_game_login_denial_keeps_stream_open",
    "PEN-ROSTER": "monster_active_roster_and_required_objects",
    "GOLEM-SYNC": "monster_bursts_share_the_budget_and_do_not_retry_a_blocked_peer",
    "AI-DESERT": "bot_farms_from_a_safe_end",
    "AI-PATRIT": "ai_spawns_avoid_trapped_corridors",
    "GOLEM-MISS": "golem_objective_counts_each_required_enemy_once",
    "GE-BUG-008": "coop_boss_kill_130_emits_remove205",
    "PVE-BOSS": "boss_phase_and_bomb_thresholds_are_deterministic",
    "PVE-MOBS": "stage_clear_advances_with_visible_roster",
    "GEAR-RENT-PEER": "lookup_peer_profile_projects_stats_guild",
    "GEAR-PEER": "room_accessories_projection_emits_valid_106",
    "NET-REPLAY": "idempotency_rejects_replays_for_buy_and_gift_keys",
    "RC3-19b": "wave2a_cart_gift_coupon_and_sell_back_preserve_ledger_invariants",
    "SHOP-FULL": "native_bag_capacity_rolls_back_whole_cart",
    "RENT-RENEW": "native_rental_renews_from_expiry",
    "GIFT-INVALID": "gift_rejects_self_and_invalid_recipient",
    "RC3-14": "o1_unlock_all_uses_enabled_catalog_without_charging",
    "RESULT-SLOTS": "result_awards_follow_sparse_slots",
    "ROOM-HOST": "cp373_replays_two_rounds",
}
