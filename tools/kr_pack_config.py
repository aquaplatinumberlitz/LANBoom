"""Nối dữ liệu đã xuất với template wire có trong gói Linux."""
import argparse
import json
from pathlib import Path
import struct
import zlib

from kr_pack_export import (F1_CHARACTERS, F1_FIXED_ITEMS, F1_HIDDEN_ITEMS, F1E_ADAPTER, F2_ADAPTER,
                            F3_ADAPTER, G1, PACK_SHA256, cache_identity, checked_cache, encode, f1_floor,
                            load_f2_maps, load_f3_maps, sha)
from rust_map_profile import blob, expand_start_roster, raw_blob, table_row
from server import probe_codec as codec


# Cumulative Policy::allows sets from pickups.rs; numeric ItemUseKind values
# come from kr-wire's battle.rs. Both F1-d policies inherit F1-b extended only.
_BASIC = frozenset({0, 1, 2, 5})
_SHOE_PUNCH = _BASIC | {3, 4}
_EXTENDED = _SHOE_PUNCH | {*range(67, 73), 77, 143}
_AUX = _EXTENDED | {146, 148, 224, 225, 226, 227, 228, 229, 230}
_REMOTE_SENSOR = _AUX | {151, 152}
_REMOTE_DRILL = _REMOTE_SENSOR | {149, 150}
_VEHICLES = _EXTENDED | set(range(40, 45))
_ALL_SHIPS = _VEHICLES | {*range(45, 67), 331}
_EXTRA_ACTIVE = frozenset({144, 147, 153, 154, 155, 157})
_FULL_ITEM_KINDS = _REMOTE_DRILL | _ALL_SHIPS | _EXTRA_ACTIVE
_FULL_ITEM_POLICIES = (
    ('report_derived_basic', _BASIC),
    ('report_derived_shoe_punch', _SHOE_PUNCH),
    ('report_derived_f1b_extended', _EXTENDED),
    ('report_derived_f1b_aux', _AUX),
    ('report_derived_f1b_remote_sensor', _REMOTE_SENSOR),
    ('report_derived_f1b_remote_drill', _REMOTE_DRILL),
    ('report_derived_f1d_vehicles', _VEHICLES),
    ('report_derived_f1d_all_ships', _ALL_SHIPS),
    ('report_derived_full_game', _FULL_ITEM_KINDS),
)

_PVE_MONSTER_COOP_MAPS = frozenset((
    'CAhero01', 'MonGolem01', 'MonPen01', 'MonSeal01', 'MonSnowBear07', 'MonTurtle01', 'MonWarsBBR',
    'Tutorial01', 'Fm_AIBtlDesert05', 'Fm_AIBtlForest24', 'Fm_AIBtlPatrit14', 'Fm_AIBtlTomb22',
    'HiddenCatchTest00',
))

# The only StageClear chain with a pinned runtime route and boss authority in
# this checkout.  Keep this explicit and narrow: adding a map to the catalog
# alone does not prove a transition or boss HP for that map.
_CONFIRMED_STAGE_CLEAR_ROUTE = (
    ('MonWarsBBR', 774, 0, 10),
    ('MonGolem01', 501, 0, 1),
)

# Without a local map table, the room picker otherwise displays the pack
# key and clips the stage number. In the room the client strips the -1
# stage suffix before clipping to 12 bytes (949x), not 12 characters.
_COOP_LABELS = {
    'MonGolem01': ('Golem 01-1', 'Golem 01-1'),
    'MonPen01': ('Cánh cụt 1-1', 'Penguin 01-1'),
    'MonSeal01': ('Hải cẩu 01-1', 'Seal 01-1'),
    'MonSnowBear07': ('Tuyết 03-1', 'Snow Bear 03-1'),
    'MonTurtle01': ('Đấu Rùa', 'Turtle Clash'),
    'MonWarsBBR': ('Đấu Quái', 'Monster Wars'),
}


# Official KR 00967 `b4=0, gt[0]=1, code=0xFFFF` theme group header rows from
# `fxdynmapinfo.ssd`. `cMapTable::BuildMapGroups` (`0x00E04490` -> `0x1389850`)
# only populates `[cMapTable + 0x5E48]` theme folders when these rows are present
# in `Table238`. Keyed by `gt[1]`: (s0, theme, img, vi_label, en_label, mid_56, tail).
_THEME_RANDOM_GROUPS = (
    (0x00, (b'Random', b'Random', b'none', 'Ngẫu nhiên', 'Random', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0x0b, (b'BookMarkRandom', b'BookMarkRandom', b'none', 'Yêu thích', 'Favorites', b'\x01\x11', b'\x01\x00\x00\x00\x00')),
    (0xf0, (b'VillageRandom', b'Village', b'none', 'Làng', 'Village', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xa0, (b'ForestRandom', b'Forest', b'none', 'Rừng', 'Forest', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0x78, (b'CampRandom', b'Camp', b'none', 'Trại', 'Camp', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xaa, (b'IceRandom', b'Ice', b'none', 'Băng', 'Ice', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xab, (b'XmasRandom', b'Xmas', b'none', 'Noel', 'Xmas', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xdc, (b'PatritRandom', b'Patrit', b'none', 'Pháo đài', 'Pirate', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0x8c, (b'DesertRandom', b'Desert', b'none', 'Sa mạc', 'Desert', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0x96, (b'FactoryRandom', b'Factory', b'none', 'Nhà máy', 'Factory', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xc8, (b'MineRandom', b'Mine', b'none', 'Hầm mỏ', 'Mine', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xd2, (b'OceanRandom', b'Ocean', b'none', 'Biển', 'Ocean', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xd3, (b'IslandRandom', b'Island', b'none', 'Đảo', 'Island', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0xe6, (b'TombRandom', b'Tomb', b'none', 'Lăng mộ', 'Tomb', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x94, (b'SpaceRandom', b'space', b'space', 'Vũ trụ', 'Space', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xee, (b'AquaRandom', b'Aqua', b'Aqua', 'Thủy cung', 'Aqua', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x87, (b'CookieRandom', b'Cookie', b'none', 'Bánh quy', 'Cookie', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0x82, (b'CemeteryRandom', b'Cemetery', b'none', 'Nghĩa địa', 'Cemetery', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xbe, (b'KfgRandom', b'KFG', b'none', 'Tiệm gà', 'KFG', b'\x01\x00', b'\x01\x00\x00\x00\x00')),
    (0x64, (b'PangLandRandom', b'PangLand', b'none', 'PangLand', 'PangLand', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xf2, (b'WriggleRandom', b'Wriggle', b'none', 'Sâu', 'Wriggle', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x67, (b'CloverRandom', b'Clover', b'none', 'Cỏ 4 lá', 'Clover', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x6e, (b'BulaRandom', b'Bula', b'none', 'Bula', 'Bula', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x95, (b'ColoringRandom', b'Coloring', b'Coloring', 'Tô màu', 'Coloring', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xf3, (b'ZombieRandom', b'Zombie', b'none', 'Zombie', 'Zombie', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xf5, (b'RabbitRandom', b'Rabbit', b'none', 'Trại thỏ', 'Bunny', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xa5, (b'SuperFighterRandom', b'SuperFighter', b'SuperFighter', 'Võ Sĩ', 'Arena', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xa1, (b'LovelyRoomRandom', b'LovelyRoom', b'none', 'Phòng xinh', 'Lovely Rm', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xa4, (b'GumihoRandom', b'Gumiho', b'none', 'Hồ ly', 'Gumiho', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xa3, (b'MiniGameRandom', b'CAPong', b'none', 'MiniGame', 'MiniGame', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x8a, (b'HiddenRandom', b'Hidden', b'none', 'Tìm điểm', 'Hidden', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xa6, (b'Fm_BigBattleRandom', b'BigBattle', b'none', 'Kho báu', 'BigBattle', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xfe, (b'MonsterRandom', b'Monster', b'npc', 'Bạch Tuộc', 'Octopus', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xfc, (b'MonPenRandom', b'MonPen', b'M_P_NormalStage', 'Cánh cụt', 'Penguin', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xf8, (b'MonSealRandom', b'MonSeal', b'M_S_NormalStage', 'Hải cẩu', 'Seal', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xfb, (b'MonTurtleRandom', b'MonTurtle', b'M_T_NormalStage', 'Đấu Rùa', 'Turtle', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x6c, (b'MonGolemRandom', b'MonGolem', b'M_G2_NormalStage', 'Golem', 'Golem', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x92, (b'MonSnowBearRandom', b'MonBear', b'M_Snow_NormalStage', 'Gấu Tuyết', 'Snow Bear', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0xfd, (b'MonRobotRandom', b'MonRobot', b'M_R_NormalStage', 'Robot', 'Robot', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x98, (b'MonWarsRandom', b'MonWars', b'none', 'Đấu Quái', 'Monster Wars', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x71, (b'MonS2FireRandom', b'MonS2Fire', b'M_M2_NormalStage', 'Chúa tể lửa', 'Fire Lord', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x73, (b'MonS2SandRandom', b'MonS2Sand', b'M2_Sand_Normal', 'Vua Cát', 'Sand King', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
    (0x68, (b'DarkHeroRandom', b'DarkHero', b'boss', 'Siêu anh hùng', 'Dark Hero', b'\x00\x00', b'\x01\x00\x00\x00\x00')),
)

# Stock KR 00967 `fxdynmapinfo.ssd` uses `gt[0]=0x06` (Monster random group) or
# `gt[0]=0x1d` (`monsnowbearrandom`) for PvE headers; both are accepted by
# `cMapTable::BuildMapGroups` (`0x1389850`) without polluting PvP (`gt[0]=0x01`).
_THEME_HEADER_GT0 = {
    0xfe: 0x06,
    0xfc: 0x06,
    0xf8: 0x06,
    0xfb: 0x06,
    0x6c: 0x06,
    0x92: 0x1d,
    0xfd: 0x06,
    0x98: 0x06,
    0x71: 0x06,
    0x73: 0x06,
    0x68: 0x06,
}


def _theme_group_label(vi_lbl, en_lbl, language):
    from l10n_949x import encode as encode_label
    return encode_label(vi_lbl if language == 'vi' else en_lbl)


def _coop_label(name, short, language, meta=None):
    from l10n_949x import encode as encode_label
    if name in _COOP_LABELS and (
        meta is None or not (name.startswith(('Mon', 'Fm_Mon')) and name != 'MonWarsBBR')
    ):
        vi, fallback = _COOP_LABELS[name]
        return encode_label(vi if language == 'vi' else fallback)
    if name == 'MonWarsBBR':
        return encode_label('Đấu Quái' if language == 'vi' else 'Monster Wars')
    if name == 'CAhero01':
        return encode_label('Anh hùng 01' if language == 'vi' else 'Boom Hero 01')
    # Unified short Monster labels matching stock KR stage suffix (`XX-Y`) so
    # the KR picker never truncates names with `..` or mixes two naming styles.
    prefix_labels = (
        ('Fm_MonGolem', ('Golem FM', 'Golem FM')),
        ('Fm_MonTurtle', ('Rùa FM', 'Turtle FM')),
        ('Fm_MonSnowBear', ('Gấu FM', 'Bear FM')),
        ('Fm_Monster', ('Tuộc FM', 'Octo FM')),
        ('MonNoviceGolem', ('Tân Golem', 'Nov Golem')),
        ('MonNoviceTurtle', ('Tân Rùa', 'Nov Turtle')),
        ('MonNoviceSnow', ('Tân Gấu', 'Nov Bear')),
        ('MonNoviceTako', ('Tân Tuộc', 'Nov Octo')),
        ('MonGolem', ('Golem', 'Golem')),
        ('MonPen', ('Cánh cụt', 'Penguin')),
        ('MonSeal', ('Hải cẩu', 'Seal')),
        ('MonSnowBear', ('Tuyết', 'Snow')),
        ('MonTurtle', ('Đấu Rùa', 'Turtle')),
        ('MonRobot', ('Robot', 'Robot')),
        ('Monster', ('Tuộc', 'Octo')),
    )
    short_vi_fallback = {
        'Cánh cụt': 'C.Cụt',
        'Hải cẩu': 'H.Cẩu',
        'Đấu Rùa': 'Rùa',
    }
    for prefix, (vi_p, en_p) in prefix_labels:
        if name.startswith(prefix):
            stage = ''
            if meta is not None and meta.get('s1'):
                import re as _re
                tail_ascii = meta['s1'].decode('ascii', 'ignore').strip()
                m = _re.search(r'(\d{2}-\d)$', tail_ascii)
                if m:
                    ch_s, sub_s = m.group(1).split('-')
                    stage = f' {int(ch_s)}-{sub_s}' if language == 'vi' else f' {m.group(1)}'
            if not stage:
                digits = ''.join(ch for ch in name[len(prefix):] if ch.isdigit())
                if digits:
                    stage = f' {int(digits)}'
            base = vi_p if language == 'vi' else en_p
            enc = encode_label(base + stage)
            if language == 'vi' and len(enc.removesuffix(b'-1')) > 12 and base in short_vi_fallback:
                enc = encode_label(short_vi_fallback[base] + stage)
            return enc
    if name in _COOP_LABELS:
        vi, fallback = _COOP_LABELS[name]
        return encode_label(vi if language == 'vi' else fallback)
    return short


_B2_SPECIAL_MAPS = frozenset((
    'Baseball03', 'Bula00', 'CAPong01', 'Clover01', 'Coloring01', 'Gumiho01', 'Hamster01',
    'Kart02', 'PopcadeB01', 'PopcadeC01', 'Rabbit01', 'RescueET01', 'SnowyFields01',
    'SnowyFields07', 'SuperFighter16', 'Wriggle01', 'Zombie04', 'Zzolman01',
))

# Official theme/image/game_type metadata from KR 00967 fxdynmapinfo.ssd for
# maps not directly listed in fxdynmapinfo.ssd or when running without game_dir.
_FAMILY_THEME_META = (
    ('MonGolem', (b'MonGolem', b'M_G2_NormalStage', b'\x00\x6c', b'\x01\x00\x00\x00\x00')),
    ('MonNoviceGolem', (b'MonGolem', b'M_G2_NormalStage', b'\x00\x6c', b'\x01\x00\x00\x00\x00')),
    ('MonPen', (b'MonPen', b'M_P_NormalStage', b'\x00\xfc', b'\x01\x00\x00\x00\x00')),
    ('MonSeal', (b'MonSeal', b'M_S_NormalStage', b'\x00\xf8', b'\x01\x00\x00\x00\x00')),
    ('MonSnowBear', (b'MonBear', b'M_Snow_NormalStage', b'\x00\x92', b'\x02\x00\x00\x00\x00')),
    ('MonNoviceSnow', (b'MonBear', b'M_Snow_NormalStage', b'\x00\x92', b'\x02\x00\x00\x00\x00')),
    ('MonTurtle', (b'MonTurtle', b'M_T_NormalStage', b'\x00\xfb', b'\x01\x00\x00\x00\x00')),
    ('MonNoviceTurtle', (b'MonTurtle', b'M_T_NormalStage', b'\x00\xfb', b'\x01\x00\x00\x00\x00')),
    ('MonRobot', (b'MonRobot', b'M_R_NormalStage', b'\x00\xfd', b'\x01\x00\x00\x00\x00')),
    ('MonS2Fire', (b'MonS2Fire', b'M_M2_NormalStage', b'\x00\x71', b'\x01\x00\x00\x00\x00')),
    ('MonS2Sand', (b'MonS2Sand', b'M2_Sand_Normal', b'\x00\x73', b'\x01\x00\x00\x00\x00')),
    ('MonWars', (b'MonWars', b'M_T_BossStage', b'\x00\x98', b'\x01\x00\x00\x00\x00')),
    ('Monster', (b'Monster', b'npc', b'\x00\xfe', b'\x01\x00\x00\x00\x00')),
    ('MonNoviceTako', (b'Monster', b'npc', b'\x00\xfe', b'\x01\x00\x00\x00\x00')),
    ('CAhero', (b'DarkHero', b'boss', b'\x00\x68', b'\x02\x00\x00\x00\x00')),
    ('Tutorial', (b'Forest', b'Forest', b'\x00\x6b', b'\x01\x00\x00\x00\x00')),
    ('Fm_AIBtlDesert', (b'Desert', b'Desert', b'\x00\x8c', b'\x03\x00\x00\x00\x00')),
    ('Fm_AIBtlForest', (b'Forest', b'Forest', b'\x00\xa0', b'\x03\x00\x00\x00\x00')),
    ('Fm_AIBtlPatrit', (b'Patrit', b'Patrit', b'\x00\xdc', b'\x04\x00\x00\x00\x00')),
    ('Fm_AIBtlTomb', (b'Tomb', b'Tomb', b'\x00\xe6', b'\x04\x00\x00\x00\x00')),
    ('HiddenCatch', (b'Hidden', b'Hidden', b'\x00\x8a', b'\x02\x00\x00\x00\x00')),
    ('Hdn_', (b'Hidden', b'Hidden', b'\x00\x8a', b'\x02\x00\x00\x00\x00')),
    ('Hidden', (b'Hidden', b'Hidden', b'\x00\x8a', b'\x02\x00\x00\x00\x00')),
    ('BSBig', (b'BigBattle', b'BigBattle', b'\x00\xa6', b'\x03\x00\x00\x00\x00')),
    ('Aqua', (b'Aqua', b'Aqua', b'\x00\xee', b'\x01\x00\x00\x00\x00')),
    ('Space', (b'space', b'space', b'\x00\x94', b'\x02\x00\x00\x00\x00')),
    ('PangLand', (b'PangLand', b'PangLand', b'\x00\x64', b'\x02\x00\x00\x00\x00')),
    ('Pangland', (b'PangLand', b'PangLand', b'\x00\x64', b'\x02\x00\x00\x00\x00')),
    ('Wriggle', (b'Wriggle', b'Wriggle', b'\x00\xf2', b'\x02\x00\x00\x00\x00')),
    ('Coloring', (b'Coloring', b'Coloring', b'\x00\x95', b'\x02\x00\x00\x00\x00')),
    ('Clover', (b'Clover', b'Clover', b'\x00\x67', b'\x02\x00\x00\x00\x00')),
    ('Rabbit', (b'Rabbit', b'Rabbit', b'\x00\xf5', b'\x02\x00\x00\x00\x00')),
    ('SuperFighter', (b'SuperFighter', b'SuperFighter', b'\x00\xa5', b'\x03\x00\x00\x00\x00')),
    ('Zombie', (b'Zombie', b'Zombie', b'\x00\xf3', b'\x02\x00\x00\x00\x00')),
    ('LovelyRoom', (b'LovelyRoom', b'LovelyRoom', b'\x00\xa1', b'\x02\x00\x00\x00\x00')),
    ('Gumiho', (b'Gumiho', b'Gumiho', b'\x00\xa4', b'\x02\x00\x00\x00\x00')),
    ('CAPong', (b'CAPong', b'CAPong', b'\x00\xa3', b'\x02\x00\x00\x00\x00')),
    ('RescueET', (b'RescueAliens', b'RescueAliens', b'\x00\xa3', b'\x02\x00\x00\x00\x00')),
    ('Baseball', (b'Baseball', b'Baseball', b'\x00\xa3', b'\x02\x00\x00\x00\x00')),
    ('Hamster', (b'Hamster', b'Hamster', b'\x00\xa3', b'\x02\x00\x00\x00\x00')),
    ('Zzolman', (b'Zzolman', b'Zzolman', b'\x00\xa3', b'\x02\x00\x00\x00\x00')),
    ('Popcade', (b'Popcade', b'Popcade', b'\x00\xa3', b'\x02\x00\x00\x00\x00')),
    ('EventCamp', (b'EventCamp', b'Camp', b'\x00\x78', b'\x03\x00\x00\x00\x00')),
    ('EventFactory', (b'EventFactory', b'Factory', b'\x00\x96', b'\x03\x00\x00\x00\x00')),
    ('EventForest', (b'EventForest', b'Forest', b'\x00\xa0', b'\x03\x00\x00\x00\x00')),
    ('EventOcean', (b'EventOcean', b'Ocean', b'\x00\xd2', b'\x03\x00\x00\x00\x00')),
    ('EventPatrit', (b'EventPatrit', b'Patrit', b'\x00\xdc', b'\x03\x00\x00\x00\x00')),
    ('ExBula', (b'ExBula', b'Bula', b'\x03\x6e', b'\x03\x00\x00\x00\x00')),
    ('Bula', (b'Bula', b'Bula', b'\x00\x6e', b'\x02\x00\x00\x00\x00')),
    ('ExCamp', (b'ExCamp', b'Camp', b'\x03\x78', b'\x03\x00\x00\x00\x00')),
    ('ExFactory', (b'ExFactory', b'Factory', b'\x03\x96', b'\x03\x00\x00\x00\x00')),
    ('ExForest', (b'ExForest', b'Forest', b'\x03\xa0', b'\x03\x00\x00\x00\x00')),
    ('ExPatrit', (b'ExPatrit', b'Patrit', b'\x03\xdc', b'\x03\x00\x00\x00\x00')),
    ('ExTomb', (b'ExTomb', b'Tomb', b'\x03\xe6', b'\x03\x00\x00\x00\x00')),
    ('ExVillage', (b'ExVillage', b'Village', b'\x03\xf0', b'\x03\x00\x00\x00\x00')),
    ('Camp', (b'Camp', b'Camp', b'\x00\x78', b'\x03\x00\x00\x00\x00')),
    ('Cemetery', (b'Cemetery', b'Cemetery', b'\x00\x82', b'\x03\x00\x00\x00\x00')),
    ('Cookie', (b'Cookie', b'Cookie', b'\x00\x87', b'\x02\x00\x00\x00\x00')),
    ('Desert', (b'Desert', b'Desert', b'\x00\x8c', b'\x03\x00\x00\x00\x00')),
    ('Factory', (b'Factory', b'Factory', b'\x00\x96', b'\x03\x00\x00\x00\x00')),
    ('Forest', (b'Forest', b'Forest', b'\x00\xa0', b'\x03\x00\x00\x00\x00')),
    ('forest', (b'Forest', b'Forest', b'\x00\xa0', b'\x03\x00\x00\x00\x00')),
    ('Ice', (b'Ice', b'Ice', b'\x00\xaa', b'\x03\x00\x00\x00\x00')),
    ('Snowy', (b'SnowyFields', b'Ice', b'\x00\xaa', b'\x02\x00\x00\x00\x00')),
    ('Xmas', (b'Xmas', b'Xmas', b'\x00\xab', b'\x02\x00\x00\x00\x00')),
    ('Island', (b'Island', b'Island', b'\x00\xd3', b'\x03\x00\x00\x00\x00')),
    ('Ocean', (b'Ocean', b'Ocean', b'\x00\xd2', b'\x03\x00\x00\x00\x00')),
    ('Kfg', (b'KFG', b'KFG', b'\x00\xbe', b'\x03\x00\x00\x00\x00')),
    ('kfg', (b'KFG', b'KFG', b'\x00\xbe', b'\x03\x00\x00\x00\x00')),
    ('Mine', (b'Mine', b'Mine', b'\x00\xc8', b'\x03\x00\x00\x00\x00')),
    ('mine', (b'Mine', b'Mine', b'\x00\xc8', b'\x03\x00\x00\x00\x00')),
    ('Patrit', (b'Patrit', b'Patrit', b'\x00\xdc', b'\x04\x00\x00\x00\x00')),
    ('patrit', (b'Patrit', b'Patrit', b'\x00\xdc', b'\x04\x00\x00\x00\x00')),
    ('Tomb', (b'Tomb', b'Tomb', b'\x00\xe6', b'\x04\x00\x00\x00\x00')),
    ('Village', (b'Village', b'Village', b'\x00\xf0', b'\x03\x00\x00\x00\x00')),
)


def _load_fxdynmapinfo(path):
    if path is None:
        return {}
    raw = Path(path).read_bytes()
    if len(raw) < 15 or raw[:4] != b'ssi1':
        raise ValueError('fxdynmapinfo.ssd không đúng định dạng ssi1')
    stream = raw[8:]
    if stream[0] != 24:
        raise ValueError('fxdynmapinfo.ssd sai storage header')
    if stream[5] == 0:
        inner = stream[6:]
    elif stream[5] == 1 and len(stream) >= 10:
        expected = struct.unpack_from('<I', stream, 6)[0]
        inner = zlib.decompress(stream[10:])
        if len(inner) != expected:
            raise ValueError('fxdynmapinfo.ssd sai độ dài giải nén')
    else:
        raise ValueError('fxdynmapinfo.ssd dùng selector không hỗ trợ')
    count = struct.unpack_from('<H', inner, 0)[0]
    at = 2
    by_name = {}
    for _ in range(count):
        b4 = inner[at + 4]
        p = at + 5
        n0 = struct.unpack_from('<I', inner, p)[0]; s0 = inner[p + 4:p + 4 + n0]; p += 4 + n0
        n1 = struct.unpack_from('<I', inner, p)[0]; s1 = inner[p + 4:p + 4 + n1]; p += 4 + n1
        gt = inner[p:p + 2]; p += 2
        n2 = struct.unpack_from('<I', inner, p)[0]; theme = inner[p + 4:p + 4 + n2]; p += 4 + n2
        n3 = struct.unpack_from('<I', inner, p)[0]; img = inner[p + 4:p + 4 + n3]; p += 4 + n3
        f2 = inner[p:p + 2]; p += 2
        mid = inner[p:p + 7]; p += 7
        p += 2  # code in ssd
        tail = inner[p:p + 5]; p += 5
        at = p
        key = s0.decode('ascii', 'ignore').lower()
        if not key:
            continue
        entry = dict(b4=b4, s1=s1, gt=gt, theme=theme, img=img, f2=f2, mid=mid, tail=tail)
        prev = by_name.get(key)
        if prev is None or (prev['b4'] != 0 and b4 == 0):
            by_name[key] = entry
    return by_name


def _pack_table238_row(row_id, code, s0, s1, gt, theme, img, f2, mid, tail, b4=0):
    if len(s1) > 64:
        s1 = s0
    if len(theme) > 64:
        theme = b'Village'
    if len(img) > 64:
        img = b'none'
    return (
        struct.pack('<IBI', row_id, b4, len(s0)) + s0
        + struct.pack('<I', len(s1)) + s1
        + gt
        + struct.pack('<I', len(theme)) + theme
        + struct.pack('<I', len(img)) + img
        + f2 + mid
        + struct.pack('<H', code) + tail
    )


def _infer_family_meta(name):
    for token, meta in _FAMILY_THEME_META:
        if token in name:
            return meta
    return (b'Forest', b'Forest', b'\x00\xa0', b'\x02\x00\x00\x00\x00')

# characters.rs::CLASS_C_ROWS supplies stats internally. Only these four
# rows have maximum_power > 9 and must stay out of terrain rooms.
_CLASS_C_KEYS = frozenset((*range(4000, 4019), *range(4020, 4025),
                           *range(4027, 4031), *range(5000, 5005)))
_CLASS_C_POWER_TEN = frozenset({4006, 4018, 4029, 4030})
_FULL_SCOPES = ('f1-full', 'full-game')
_SCOPES = ('g1', 'f1', 'f1-a', *_FULL_SCOPES, 'f2-optin', 'f3-optin')
# Fail-closed diagnostic room modes supported by kr-wire.
COOP_DIAGNOSTIC_ROOM_MODES = (6, 14, 16, 17, 18, 19, 21, 22, 27, 32, 33, 36, 39, 43)
# Các preset runtime do operator điều khiển trong room_modes/runtime.rs.
# Họ map trong catalog không xác định preset của phòng.
_F2_RUNTIME_MODES = frozenset(('revive', 'timebomb', 'leader_capture',
                              'hedgehog', 'free_1v7', 'co_op'))


def enabled_characters(chars, *, uses_terrain=False):
    """Return the pack roster accepted by the selected service floor."""
    return sorted(
        int(key) for key, stats in chars.items()
        if not uses_terrain or stats['maximum_power'] <= 9
    )


def floor582(floor, *, width=15, height=13, scope='f1-a'):
    if (width, height) != (15, 13) and not (scope in _FULL_SCOPES and (width, height) == (19, 17)):
        raise ValueError('Kích thước lưới floor không được hỗ trợ')
    lists = (floor['fixed'], floor['hidden'], [])
    if sum(map(len, lists)) > 64:
        raise ValueError('Floor vượt giới hạn')
    fixed = set(F1_FIXED_ITEMS.values())
    hidden = set(F1_HIDDEN_ITEMS.values())
    if scope in _FULL_SCOPES:
        # The active F2 handlers (Nitro/Fuel/HollowBomb/CookieRoller and
        # peers) are pinned only for the full-game QA scope.  Keep the older
        # f1-full floor contract byte-for-byte and fail closed there.
        admitted = (_FULL_ITEM_KINDS if scope == 'full-game'
                    else _FULL_ITEM_KINDS - _EXTRA_ACTIVE)
        fixed |= admitted
        # Catalog::from_floor admits vehicles and ships in list0 only.
        hidden |= _REMOTE_DRILL
    inner = bytearray()
    index = 0
    for group, allowed in zip(lists, (fixed, hidden, ())):
        inner.extend(struct.pack('<H', len(group)))
        for y, x, kind in group:
            if not (0 <= y < height and 0 <= x < width and kind in allowed):
                raise ValueError('Floor F1 có ô hoặc item ngoài phạm vi')
            inner.extend(struct.pack('<IBBI', index, y, x, kind))
            index += 1
    if sum(kind == 145 for _, _, kind in floor['fixed']) > 1:
        raise ValueError('Floor F1 chỉ hỗ trợ một Kim cố định')
    return raw_blob(inner)[0]


def enable_floor_policies(room, kinds, *, scope='f1-a'):
    if scope in _FULL_SCOPES:
        item_kinds = kinds - {145}
        admitted = (_FULL_ITEM_KINDS if scope == 'full-game'
                    else _FULL_ITEM_KINDS - _EXTRA_ACTIVE)
        unknown = item_kinds - admitted
        if unknown:
            raise ValueError(f'Floor F1-full có item ngoài phạm vi: {sorted(unknown)}')
        if item_kinds:
            policies = (_FULL_ITEM_POLICIES if scope == 'full-game'
                        else _FULL_ITEM_POLICIES[:-1])
            for policy, allowed in policies:
                if item_kinds <= allowed:
                    room['item_policy'] = policy
                    break
            else:
                raise ValueError('Floor F1-full trộn item F1-b và F1-d không có item_policy chung')
    elif kinds & {3, 4}:
        room['item_policy'] = 'report_derived_shoe_punch'
    if 145 in kinds:
        room['life_actions'] = ('needle_rescue' if room.get('life_actions') in ('rescue', 'needle_rescue')
                                else 'needle')


def _check_f2_room_modes(room):
    policy = room.get('f2_modes', {})
    if not isinstance(policy, dict) or policy.keys() - {'runtime_overrides'}:
        raise ValueError('F2 opt-in chỉ hỗ trợ f2_modes.runtime_overrides')
    overrides = policy.get('runtime_overrides', {})
    if (not isinstance(overrides, dict) or overrides.keys() - {'free', 'manner'}
            or any(not isinstance(mode, str) or mode not in _F2_RUNTIME_MODES
                   for mode in overrides.values())):
        raise ValueError('Preset runtime F2 chưa hỗ trợ')
    if len(set(overrides.values())) > 1:
        raise ValueError('F2 opt-in cần cùng preset runtime cho các selector đã bật')


def _f2_inputs(cache, maps):
    width, height = 15, 13
    cell_count = width * height
    if any(not isinstance(name, str) for name in maps):
        raise ValueError('Tên map F2 phải là chuỗi')
    evidence = load_f2_maps(maps)
    if len({row['family'] for row in evidence.values()}) != 1:
        raise ValueError('F2 opt-in không trộn họ map trong cùng phòng')
    identity = cache_identity(PACK_SHA256, maps, True, f2_maps=evidence)
    # checked_cache dùng cờ f1 để yêu cầu rules cho mọi map của bản xuất.
    manifest = checked_cache(cache, identity, PACK_SHA256, maps, measured=True, f1=True)

    def standard_grid(value):
        return all(type(value.get(key)) is int and value[key] == expected
                   for key, expected in (('width', width), ('height', height)))

    def read(member):
        data = (cache / member).read_bytes()
        if sha(data) != manifest['files'][member]:
            raise ValueError(f'File cache sai hash: {member}')
        return json.loads(data)

    choices, codes = {}, set()
    for name, expected in evidence.items():
        profile = read(name + '.json')
        if not isinstance(profile, dict):
            raise ValueError(f'Profile F2 không hợp lệ: {name}')
        if not standard_grid(profile):
            raise ValueError(f'Lưới F2 phải là 15x13: {name}')
        if (profile.get('name') != name or profile.get('adapter') != F2_ADAPTER
                or profile.get('f2_family') != expected['family']
                or profile.get('payload_sha256') != expected['payload_sha256']
                or profile.get('version') != expected['version']
                or profile.get('scripted') is not expected['scripted']
                or profile.get('rectangles') != []):
            raise ValueError(f'Profile không khớp bằng chứng F2: {name}')
        code, spawns = profile.get('map_code'), profile.get('spawns')
        if type(code) is not int or not 0 <= code <= 65535 or code in codes:
            raise ValueError(f'Mã map F2 không hợp lệ hoặc bị trùng: {name}')
        codes.add(code)
        if (not isinstance(spawns, list) or not 2 <= len(spawns) <= 8
                or any(not isinstance(pair, list) or len(pair) != 2
                       or any(type(v) is not int for v in pair)
                       or not (0 <= pair[0] < width and 0 <= pair[1] < height) for pair in spawns)
                or len(set(map(tuple, spawns))) != len(spawns)):
            raise ValueError(f'Spawn F2 không hợp lệ: {name}')

        rules = read(name + '.rules.json')
        if not isinstance(rules, dict) or rules.keys() != {'terrain'}:
            raise ValueError(f'Bản xuất F2 chỉ hỗ trợ địa hình tĩnh: {name}')
        terrain = rules['terrain']
        if (not isinstance(terrain, dict)
                or terrain.keys() - {'width', 'height', 'kinds', 'map_sha256', 'seed_sha256', 'ray_ports'}
                or not standard_grid(terrain)):
            raise ValueError(f'Địa hình F2 phải là lưới 15x13 đã xuất: {name}')
        kinds, ports = terrain.get('kinds'), terrain.get('ray_ports', [])
        if (not isinstance(kinds, list) or len(kinds) != cell_count
                or any(type(k) is not int or not 0 <= k <= 2 for k in kinds)
                or not isinstance(ports, list) or len(ports) not in (0, cell_count)
                or any(type(p) is not int or not 0 <= p <= 15 for p in ports)
                or terrain.get('map_sha256') != expected['payload_sha256']
                or terrain.get('seed_sha256') != sha(bytes(kinds))
                or any(kinds[y * width + x] for x, y in spawns)):
            raise ValueError(f'Địa hình không khớp profile F2: {name}')

        # Profile Rust hiện chỉ nhận marker probe cho Zombie04. Các profile
        # tĩnh dùng schema chuẩn, không chuyển metadata item/script thành luật.
        serving = dict(name=name, map_code=code, width=width, height=height, spawns=spawns,
                       payload_sha256=expected['payload_sha256'], scripted=expected['scripted'])
        if serving['scripted']:
            if (name, code, len(spawns)) != ('Zombie04', 1143, 8):
                raise ValueError(f'Profile script F2 chưa có trong phạm vi probe Rust: {name}')
            serving['adapter'] = 'f2f3-probe-r1'
        choices[name] = (serving, dict(terrain, maximum_power=9))
    return choices, read('tables.json')['characters']


def _f3_inputs(cache, maps):
    width, height = 15, 13
    if any(not isinstance(name, str) for name in maps):
        raise ValueError('Tên map F3 phải là chuỗi')
    evidence = load_f3_maps(maps)
    identity = cache_identity(PACK_SHA256, maps, True, f3_maps=evidence)
    manifest = checked_cache(cache, identity, PACK_SHA256, maps, measured=True, f1=True)

    def read(member):
        data = (cache / member).read_bytes()
        if sha(data) != manifest['files'][member]:
            raise ValueError(f'File cache sai hash: {member}')
        value = json.loads(data)
        if not isinstance(value, dict):
            raise ValueError(f'File cache F3 không hợp lệ: {member}')
        return value

    def standard_grid(value):
        return all(type(value.get(key)) is int and value[key] == expected
                   for key, expected in (('width', width), ('height', height)))

    def point(pair):
        return (isinstance(pair, list) and len(pair) == 2
                and all(type(v) is int for v in pair)
                and 0 <= pair[0] < width and 0 <= pair[1] < height)

    choices, codes = {}, set()
    layer_limits = dict(ray_ports=15, ray_barriers=1, box_hits=254, exploding_boxes=1)
    for name, expected in evidence.items():
        profile = read(name + '.json')
        if not standard_grid(profile):
            raise ValueError(f'Lưới F3 phải là 15x13: {name}')
        if (profile.get('name') != name or profile.get('adapter') != F3_ADAPTER
                or profile.get('f3_family') != expected['family']
                or profile.get('payload_sha256') != expected['payload_sha256']
                or type(profile.get('version')) is not int
                or profile.get('version') != expected['version']
                or profile.get('scripted') is not expected['scripted']
                or profile.get('rectangles') != []):
            raise ValueError(f'Profile không khớp bằng chứng F3: {name}')
        code, spawns = profile.get('map_code'), profile.get('spawns')
        if type(code) is not int or not 0 <= code <= 65535 or code in codes:
            raise ValueError(f'Mã map F3 không hợp lệ hoặc bị trùng: {name}')
        codes.add(code)
        if (not isinstance(spawns, list) or not 2 <= len(spawns) <= 8
                or not all(map(point, spawns)) or len(set(map(tuple, spawns))) != len(spawns)):
            raise ValueError(f'Spawn F3 không hợp lệ: {name}')

        rules = read(name + '.rules.json')
        terrain = rules.get('terrain')
        if (rules.keys() - {'terrain', 'bomb_cancellation'} or not isinstance(terrain, dict)
                or terrain.keys() - {'width', 'height', 'kinds', 'map_sha256', 'seed_sha256', *layer_limits}
                or not standard_grid(terrain)):
            raise ValueError(f'Bản xuất F3 cần địa hình tĩnh 15x13: {name}')
        kinds = terrain.get('kinds')
        if (not isinstance(kinds, list) or len(kinds) != width * height
                or any(type(kind) is not int or not 0 <= kind <= 2 for kind in kinds)
                or terrain.get('map_sha256') != expected['payload_sha256']
                or terrain.get('seed_sha256') != sha(bytes(kinds))
                or any(kinds[y * width + x] for x, y in spawns)):
            raise ValueError(f'Địa hình không khớp profile F3: {name}')
        for layer in terrain.keys() & layer_limits.keys():
            cells = terrain[layer]
            if (not isinstance(cells, list) or len(cells) != len(kinds)
                    or any(type(v) is not int or not 0 <= v <= layer_limits[layer] for v in cells)
                    or (layer == 'box_hits' and any(bool(v) != (k == 2) for k, v in zip(kinds, cells)))
                    or (layer == 'exploding_boxes' and any(v and k != 2 for k, v in zip(kinds, cells)))):
                raise ValueError(f'Lớp địa hình F3 không hợp lệ: {name} ({layer})')

        # Chỉ xuất profile địa hình cho phòng thường của Rust. Cờ script và
        # metadata PvE vẫn nằm trong cache; không áp dụng drop hay bomb_cancellation.
        serving = dict(name=name, map_code=code, width=width, height=height, spawns=spawns,
                       payload_sha256=expected['payload_sha256'], scripted=False)
        # Giới hạn của phòng thường Rust, không phải metadata map F3.
        choices[name] = (serving, dict(terrain, maximum_power=9))
    chars = read('tables.json').get('characters')
    if not isinstance(chars, dict):
        raise ValueError('Bản xuất F3 thiếu bảng nhân vật')
    return choices, chars


def _load_map_display_names(fxdynmapinfo):
    if fxdynmapinfo is None:
        return {}
    cand = Path(fxdynmapinfo).with_name('map_display_names.json')
    if not cand.is_file():
        return {}
    data = json.loads(cand.read_text(encoding='utf-8'))
    return {str(k).lower(): v for k, v in data.items() if isinstance(v, dict)}


def configure(config, bundle, cache, out, maps, scope, *, unlock_all=False, allow_class_c=False,
              coop_room_mode: int | None = None,
              allow_coop_single_team_start: bool | None = None,
              fxdynmapinfo: Path | None = None, map_lang='vi'):
    """Gắn fixture map; F2 dùng preset từ template, còn F3 chỉ dùng địa hình tĩnh."""
    if scope == 'full-game' and (not 1 <= len(maps) <= 1024 or len(set(maps)) != len(maps)):
        raise ValueError('full-game cần 1–1024 map khác nhau')
    if (coop_room_mode is not None
            and (type(coop_room_mode) is not int
                 or coop_room_mode not in COOP_DIAGNOSTIC_ROOM_MODES)):
        raise ValueError('Mode phòng co-op chẩn đoán chưa hỗ trợ')
    two = config['diagnostic_two_lobby']
    room = two['fixed_room']
    if coop_room_mode is None:
        room.pop('diagnostic_coop_room_mode', None)
    else:
        room['diagnostic_coop_room_mode'] = coop_room_mode
    if scope != 'full-game':
        if allow_coop_single_team_start:
            room['allow_coop_single_team_start'] = True
        else:
            room.pop('allow_coop_single_team_start', None)
    packets = room['packets']
    f2 = scope == 'f2-optin'
    f3 = scope == 'f3-optin'
    full = scope in _FULL_SCOPES
    opt_in = f2 or f3
    if f2:
        _check_f2_room_modes(room)
        pack_maps, chars = _f2_inputs(cache, maps)
    elif f3:
        pack_maps, chars = _f3_inputs(cache, maps)

    def load(pin):
        spec = pin['fixture']
        frame = (bundle / spec['path']).read_bytes()
        if len(frame) != spec['bytes'] or sha(frame) != spec['sha256']:
            raise ValueError('Mẫu wire trong gói không khớp pin')
        return frame, codec.frame_body(frame, pin['sequence'])

    def save(pin, body, stem):
        parent, _ = load(pin)
        frame = codec.encode(parent[:37], pin['opcode'], body, pin['sequence'])
        path = out / (stem + '.bin')
        path.write_bytes(frame)
        return dict(pin, fixture=dict(path=str(path), bytes=len(frame), sha256=sha(frame)))

    def start_parts(pin):
        _, body = load(pin)
        inner, end, _ = blob(body, 1)
        size = struct.unpack_from('<I', inner, 22)[0]
        row_at = 37 + size
        if not 1 <= size <= 64 or row_at > len(inner):
            raise ValueError('Tên map trong Start nguồn không hợp lệ')
        count = inner[row_at - 5]
        if not 2 <= count <= 8 or len(inner) != row_at + count * 26:
            raise ValueError('Roster mẫu Start không hợp lệ')
        return body, inner, end, size, count

    def original_name(pin):
        _, inner, _, size, _ = start_parts(pin)
        return inner[26:26 + size].decode('ascii')

    # Use the first metadata row; the other source rows may have different name lengths.
    _, table_body = load(packets['table'])
    table, end, _ = blob(table_body)
    if end != len(table_body) or not 1 <= int.from_bytes(table[:2], 'little') <= 16:
        raise ValueError('Bảng map mẫu không hợp lệ')
    at = 7
    for _ in range(2):
        for _ in range(2):
            size = struct.unpack_from('<I', table, at)[0]
            if size > 64:
                raise ValueError('Tên trong bảng map mẫu dài quá giới hạn')
            at += 4 + size
        at += 2
    original = b'\x01\x00' + table[2:at + 14]
    names, code_at = table_row(original)
    old_start = packets['start']
    body, inner, end, old_size, count = start_parts(old_start)
    if (names[1][2] != inner[26:26 + old_size]
            or original[code_at:code_at + 2] != inner[20:22]):
        raise ValueError('Bảng map và Start của mẫu wire không khớp')
    if opt_in:
        if inner[30 + old_size] != 0:
            label = 'F2 runtime' if f2 else 'F3'
            raise ValueError(f'{label} cần mẫu Start roomtype 0')
        if len(maps) == 1 and len(pack_maps[maps[0]][0]['spawns']) < count:
            label = 'F2' if f2 else 'F3'
            raise ValueError(f'Map {label} không đủ spawn cho mẫu Start')

    # Floor packets are server policy. Preserve a floor only for its original
    # map and G1 mode; do not copy the CP382 diagnostics into other maps.
    floors = {original_name(old_start): load(packets['floor'])[1]}
    for choice in room['map_choices']:
        floors[original_name(choice['packets']['start'])] = load(choice['packets']['floor'])[1]

    fxdyn_by_name = _load_fxdynmapinfo(fxdynmapinfo) if scope == 'full-game' else {}
    display_by_name = _load_map_display_names(fxdynmapinfo) if scope == 'full-game' else {}
    rows, alias_rows, choices, floor_kinds = [], [], [], set()
    concrete_meta = []
    present_gt1 = set()
    scripted = False
    for index, name in enumerate(maps):
        if opt_in:
            profile, terrain = pack_maps[name]
            path = out / f'map-{index}-profile.json'
            data = encode(profile)
            path.write_bytes(data)
        else:
            path = cache / (name + '.json')
            data = path.read_bytes()
            profile = json.loads(data)
        if full and profile.get('scripted') is True:
            scripted = True
        if scope == 'full-game' and len(maps) == 1 and profile.get('adapter') == F1E_ADAPTER:
            raise ValueError('Profile F1-e cần ít nhất hai lựa chọn map')
        short = name.encode('ascii')
        code = profile['map_code']
        if profile['name'] != name:
            raise ValueError('Tên map không khớp cache')
        if scope == 'full-game':
            meta = fxdyn_by_name.get(name.lower())
            disp = display_by_name.get(name.lower())
            disp_text = disp.get('vi' if map_lang == 'vi' else 'en') if disp else None
            theme, img, gt, tail = _infer_family_meta(name)
            is_pve = name in _PVE_MONSTER_COOP_MAPS or name.startswith(('Mon', 'Fm_Mon', 'CAhero'))
            if meta is not None and meta.get('img'):
                img = meta['img']
            if meta is not None and meta.get('tail'):
                tail = meta['tail']
            f2 = b'\x01\x01'
            mid = b'\xff\xff\xff\x00\x00\x00\x0b' if is_pve else b'\xff\xff\xff\x00\x00\x00\x00'
            is_kr_monster = name.startswith(('Mon', 'Fm_Mon')) and name != 'MonWarsBBR'
            if is_kr_monster:
                s1 = _coop_label(name, short, map_lang, meta=meta)
            elif disp_text:
                from l10n_949x import encode as encode_label
                s1 = encode_label(disp_text)
            elif name in _COOP_LABELS:
                s1 = _coop_label(name, short, map_lang, meta=meta)
            elif meta is not None and meta['s1']:
                s1 = meta['s1']
            else:
                s1 = short
            if 10 <= mid[4] <= 19:
                # In Free channel (IsBeginnerChannel() == 0, IsNoviceChannel() == 0),
                # cMapTable::RebuildFilteredRows (0x00DFEF20..0x00DFEFD8) drops rows with
                # b4 == 0 and [+0x70] == 1 (10 <= mid[4] <= 19), shifting dynamic_index in
                # [cMapTable + 0x2c]. Strip the +10 Novice-channel bit to keep 1:1 indices.
                mid = mid[:4] + bytes((mid[4] % 10,)) + mid[5:]
            if is_pve or name.startswith(('Hdn_', 'Hidden')):
                # Monster Co-op / AI / Tutorial / HiddenCatch stages:
                # set f2[0] = 0 (required_grade = 0 so Lv. 1+ hosts pass 0xE00580) while
                # preserving stock KR `meta['f2'][1]` on `Mon*`/`Fm_Mon*` stages so the 136
                # `XX-2`/`XX-3`/`BossStage` sub-stages stay hidden from CHỌN BẢN ĐỒ just like
                # stock KR 00967 (only the `XX-1` entry missions are selectable directly).
                selectable = meta['f2'][1] if (is_kr_monster and meta is not None) else 1
                f2 = bytes((0x00, selectable))
                mid = mid[:4] + b'\x00\x00' + mid[6:7]
                if name.startswith('CAhero'):
                    gt = b'\x00\x68'
            elif name in _B2_SPECIAL_MAPS:
                # 17 B2 Special Maps load their live component (`CColoringComponent`,
                # `CZombieComponent`, `CCAPongComponent`, `CGumihoComponent`, `CBulaComponent`)
                # directly from `FxMap.idd` (`0xE79988..0xE79A4B`). Keep their family `gt[1]`
                # (for separate theme folders, verified live in `CA.exe`) with `gt[0] = 0`,
                # `f2 = b'\x00\x01'`, and `mid[4:6] = b'\x00\x00'` so they stay selectable.
                if not disp_text and (meta is None or not meta['s1']):
                    s1 = short
                if gt[0] == 1:
                    gt = bytes((0, gt[1]))
                f2 = b'\x00\x01'
                mid = mid[:4] + b'\x00\x00' + mid[6:7]
            else:
                # Ensure every concrete catalog map stays selectable (f2[1]=1, required_grade<=1)
                # and never carries a Random-group gt[0]==0x01 placeholder that triggers
                # "Map này không chọn được" on host Start.
                if gt[0] == 1:
                    gt = bytes((0, gt[1]))
                f2 = b'\x00\x01'
                mid = mid[:4] + b'\x00\x00' + mid[6:7]
            rows.append(_pack_table238_row(
                index, code, short, s1, gt, theme, img, f2, mid, tail
            ))
            present_gt1.add(gt[1])
            if name == 'HiddenCatchTest00':
                # HiddenCatch channel (`0xC8`) filters `[cMapTable + 0x2c]` on `b4 == 9`
                # (`0xDFEFB2`, matching `fxdynmapinfo.ssd` idx 1010). Append a `b4 = 9`
                # alias row at filtered index 0 without shifting `b4 = 0` indices.
                alias_rows.append(_pack_table238_row(
                    len(maps) + len(alias_rows),
                    code, short, s1, b'\x00\x8a', theme, img, b'\x00\x01', mid, tail, b4=9,
                ))
        else:
            row = bytearray(original)
            row[2:6] = struct.pack('<I', index)
            row[code_at:code_at + 2] = struct.pack('<H', code)
            a, b, _ = names[1]
            row[a:b] = struct.pack('<I', len(short)) + short
            rows.append(row[2:])

        row_at = 37 + old_size
        if scope == 'full-game':
            # Full-game profiles can carry more spawn points than the measured
            # four-row template.  This is the only scope where extending the
            # Start roster is pinned by a real fixture/regression.
            adjusted = bytearray(expand_start_roster(inner, row_at, count, len(profile['spawns'])))
        else:
            # Preserve the legacy F1/F2/F3 wire bytes: those adapters only
            # truncate a longer measured roster and never synthesize rows.
            adjusted = bytearray(inner)
            n = min(count, len(profile['spawns']))
            if any(adjusted[row_at + 26 * i] != i or adjusted[row_at + 26 * i + 2] != i
                   for i in range(count)):
                raise ValueError('Mẫu Start cần slot và spawn ordinal liền nhau')
            adjusted[row_at - 5] = n
            del adjusted[row_at + 26 * n:]
        adjusted[26 + old_size:30 + old_size] = struct.pack('<I', index)
        adjusted[20:26 + old_size] = struct.pack('<HI', code, len(short)) + short
        start, _ = raw_blob(adjusted)
        _, play = load(packets['play'])
        value = codec.read_fields(play, [1, 4, 2])
        value[2] = code
        rules = cache / (name + '.rules.json')
        if opt_in:
            applied = dict(terrain=terrain)
        else:
            applied = (json.loads(rules.read_bytes())
                       if full or (scope in ('g1', 'f1-a') and rules.is_file()) else {})
        floor = floors.get(name, raw_blob(bytes(6))[0]) if scope == 'g1' else raw_blob(bytes(6))[0]
        if scope == 'full-game':
            if not isinstance(applied, dict) or applied.keys() - {'terrain', 'bomb_cancellation', 'floor'}:
                raise ValueError(f'Luật map full-game có trường không hỗ trợ: {name}')
            if 'floor' not in applied and name in G1:
                # Bản JSON cũ có đủ profile và terrain G1 để áp dụng cùng luật floor F1.
                applied['floor'] = f1_floor(profile, applied['terrain'])
        if scope == 'f1-a' or full:
            plan = applied.pop('floor')
            if full:
                floor = floor582(plan, width=profile['width'], height=profile['height'], scope=scope)
            else:
                floor = floor582(plan)
            floor_kinds.update(kind for group in ('fixed', 'hidden') for _, _, kind in plan[group])
        new = {}
        for key, payload in [('map', codec.pack_fields([0, code, index], [2, 2, 4])),
                             ('start', body[:1] + start + body[end:]),
                             ('play', codec.pack_fields(value, [1, 4, 2])), ('floor', floor)]:
            new[key] = save(packets[key], payload, f'map-{index}-{key}')
        choice = dict(map_profile=dict(path=str(path), bytes=len(data), sha256=sha(data)), packets=new)
        if applied:
            choice.update(applied)
            if not full or 'terrain' in applied:
                choice['terrain']['fixtures'] = {k: new[k]['fixture']['sha256'] for k in ('map', 'start')}
        choices.append(choice)
        if scope == 'full-game':
            concrete_meta.append((index, name, code, short, s1, gt, theme, img, f2, mid, tail, bytes(adjusted)))

    if scope == 'full-game' and unlock_all and not alias_rows:
        hc_short = b'HiddenCatchTest00'
        hc_theme, hc_img, hc_gt, hc_tail = _infer_family_meta('HiddenCatchTest00')
        alias_rows.append(_pack_table238_row(
            len(maps),
            399, hc_short, hc_short, hc_gt, hc_theme, hc_img,
            b'\x00\x01', b'\xff\xff\xff\x00\x00\x00\x00', hc_tail, b4=9,
        ))
    if scope == 'full-game' and len(maps) >= 32:
        # Interleave official KR `b4=0, gt[0]=1, code=0xFFFF` theme group header rows
        # immediately before each theme's concrete maps (matching KR 00967
        # `fxdynmapinfo.ssd` wire order, because `cMapTable::PopulateList` renders
        # `[cMapTable + 0x2c]` strictly in wire order). Keep `choices` order intact
        # and rewrite each choice's `Map117` / `Start121` `dynamic_index` (and any
        # `b4=9` alias `row.id`) to its exact `Table238` wire index.
        theme_map = {gt1: spec for gt1, spec in _THEME_RANDOM_GROUPS}
        grouped = {}
        ungrouped = []
        for item in concrete_meta:
            gt1 = item[5][1]
            if gt1 in theme_map and gt1 not in (0x00, 0x0b):
                grouped.setdefault(gt1, []).append(item)
            else:
                ungrouped.append(item)
        all_rows = []
        table_idx_by_choice = {}
        def emit_header(gt1):
            g_s0, g_theme, g_img, g_vi, g_en, g_mid56, g_tail = theme_map[gt1]
            g_s1 = _theme_group_label(g_vi, g_en, map_lang)
            g_mid = b'\xff\xff\xff\x00\x00' + g_mid56
            g_gt0 = _THEME_HEADER_GT0.get(gt1, 0x01)
            all_rows.append(_pack_table238_row(
                len(all_rows), 0xFFFF, g_s0, g_s1, bytes((g_gt0, gt1)),
                g_theme, g_img, b'\x00\x01', g_mid, g_tail, b4=0,
            ))
        def emit_concrete(item):
            choice_idx, _name, code, short, s1, gt, theme, img, f2, mid, tail, adjusted = item
            table_idx = len(all_rows)
            all_rows.append(_pack_table238_row(
                table_idx, code, short, s1, gt, theme, img, f2, mid, tail
            ))
            table_idx_by_choice[choice_idx] = table_idx
            adj = bytearray(adjusted)
            adj[26 + len(short):30 + len(short)] = struct.pack('<I', table_idx)
            start_blob, _ = raw_blob(adj)
            ch = choices[choice_idx]
            new_map = save(packets['map'], codec.pack_fields([0, code, table_idx], [2, 2, 4]),
                           f'map-{choice_idx}-map')
            new_start = save(packets['start'], body[:1] + start_blob + body[end:],
                             f'map-{choice_idx}-start')
            ch['packets']['map'] = new_map
            ch['packets']['start'] = new_start
            if 'terrain' in ch and 'fixtures' in ch['terrain']:
                ch['terrain']['fixtures'] = {k: ch['packets'][k]['fixture']['sha256']
                                             for k in ('map', 'start')}
        emit_header(0x00)
        emit_header(0x0b)
        import re
        def _natural_key(item):
            s = item[1]
            # Put Fm_Mon* / MonNovice* after main numbered stages cleanly inside each folder.
            prefix = 2 if s.startswith('Fm_') else (1 if 'Novice' in s else 0)
            parts = [int(p) if p.isdigit() else p for p in re.split(r'(\d+)', s.lower())]
            return (prefix, parts)
        for gt1, _spec in _THEME_RANDOM_GROUPS[2:]:
            bucket = grouped.get(gt1)
            if not bucket:
                continue
            emit_header(gt1)
            for item in sorted(bucket, key=_natural_key):
                emit_concrete(item)
        for item in ungrouped:
            emit_concrete(item)
        # Re-bind any `b4=9` alias rows (e.g. `HiddenCatchTest00`) to the new `table_idx`
        # of their matching concrete `b4=0` row and append them at the end.
        code_to_table_idx = {item[2]: table_idx_by_choice[item[0]] for item in concrete_meta}
        for alias in alias_rows:
            # Parse alias fields cleanly to update only `id` (first 4 bytes).
            p = 5
            n0 = struct.unpack_from('<I', alias, p)[0]; p += 4 + n0
            n1 = struct.unpack_from('<I', alias, p)[0]; p += 4 + n1
            p += 2
            n2 = struct.unpack_from('<I', alias, p)[0]; p += 4 + n2
            n3 = struct.unpack_from('<I', alias, p)[0]; p += 4 + n3
            p += 2 + 7
            alias_code = struct.unpack_from('<H', alias, p)[0]
            base_idx = code_to_table_idx.get(alias_code)
            patched = bytearray(alias)
            if base_idx is not None:
                patched[:4] = struct.pack('<I', base_idx)
            all_rows.append(bytes(patched))
    else:
        all_rows = rows + alias_rows
    table, crc = raw_blob(struct.pack('<H', len(all_rows)) + b''.join(all_rows))
    for i, actor in enumerate(two['actors']):
        ready = actor['profile']['packets']['ready']
        _, payload = load(ready)
        ready_inner, ready_end, _ = blob(payload)
        tail = codec.read_fields(payload[ready_end:], [4, 4, 1, 4])
        tail[0] = crc
        if scope == 'full-game' and len(ready_inner) >= 8:
            # S->C 241 (`0xD6E6E0` -> `0x1244580` `[CPlayerMgr + 0x2C8]`):
            # unlock `Hồi sinh` (10), `Nhím` (11), `Bắt trùm` Captain (12), and `Hẹn giờ` (13)
            # in `CCreateDlgRenew` (`0xC52C2B` -> `0x12445E0`).
            ready_head, _ = raw_blob(ready_inner[:7] + bytes((4, 10, 11, 12, 13)))
        else:
            ready_head = payload[:ready_end]
        actor['profile']['packets']['ready'] = save(
            ready, ready_head + codec.pack_fields(tail, [4, 4, 1, 4]), f'ready-{i}')
    packets['table'] = save(packets['table'], table, 'map-table')
    packets.update(choices[0]['packets'])
    # Rust's selectable catalog requires 2–16 choices. A single opt-in map
    # uses the standalone profile, packet and terrain pins.
    room.update(map_choices=[] if (opt_in or scope == 'full-game') and len(choices) == 1 else choices,
                map_profile=choices[0]['map_profile'])
    if 'terrain' in choices[0]:
        room['terrain'] = choices[0]['terrain']
    if scope == 'f1-a' or full:
        enable_floor_policies(room, floor_kinds, scope=scope)
    if scope == 'full-game':
        # Rust validates every explicit StageClear row against the generated
        # map catalog.  Enable only the route backed by pinned KR/runtime
        # evidence; do not infer chains for the other Monster families.
        room.pop('stage_clear_maps', None)
        by_name = {
            name: json.loads((cache / (name + '.json')).read_bytes())['map_code']
            for name in maps
        }
        if all(by_name.get(name) == code for name, code, *_ in _CONFIRMED_STAGE_CLEAR_ROUTE):
            room['stage_clear_maps'] = [
                dict(map_code=code, boss_object_id=object_id, boss_hp=boss_hp)
                for _, code, object_id, boss_hp in _CONFIRMED_STAGE_CLEAR_ROUTE
            ]
    if scripted or scope == 'full-game':
        room['allow_f1e_dynamic_scripts'] = True
    if opt_in:
        # Giữ floor trống và không bật các route script F1-e của host.
        room.update(item_policy='report_derived_basic', life_actions='disabled',
                    allow_f1e_dynamic_scripts=False)
    if f3:
        room.pop('f2_modes', None)

    # Chế độ thường giữ danh sách đã chọn trong recipe. O1 mở thêm các
    # nhân vật trong pack mà mọi map của phòng có thể dùng.
    if not opt_in:
        chars = json.loads((cache / 'tables.json').read_bytes())['characters']
    round_config = two['managed_rooms']['player_round']
    uses_terrain = 'terrain' in room or any('terrain' in choice for choice in choices)
    if unlock_all:
        # Match the service's measured terrain scope; retain the original
        # stats so a supported character plays with the same stats as the client.
        if full:
            chars = {key: stats for key, stats in chars.items() if int(key) in F1_CHARACTERS}
        round_config['characters'] = (
            sorted(int(key) for key in chars)
            if scope == 'full-game'
            else enabled_characters(chars, uses_terrain=uses_terrain)
        )
    ordinary = round_config['characters']
    if full:
        ordinary = [key for key in ordinary if key not in _CLASS_C_KEYS]
        round_config['characters'] = ordinary
        if allow_class_c or scope == 'full-game':
            room['allow_class_c_characters'] = True
            class_c = (
                _CLASS_C_KEYS
                if (scope == 'full-game' and unlock_all) or not uses_terrain
                else _CLASS_C_KEYS - _CLASS_C_POWER_TEN
            )
            round_config['characters'] = ordinary + sorted(class_c)
    round_config['pack_stats'] = {str(key): chars[str(key)] for key in ordinary}
    if scope == 'full-game':
        room['c2_c3'] = dict(selected_mode=True, utilities=True, solo_start=True,
                             free_multi_team=True)
        room['enable_f2_special_mode_authority'] = True
        two['managed_rooms']['capacity'] = 8
        if allow_coop_single_team_start is None:
            room.setdefault('allow_coop_single_team_start', True)
        else:
            room['allow_coop_single_team_start'] = allow_coop_single_team_start
        if room.get('allow_coop_single_team_start') is True:
            room['emit_f3_spawn_203_204'] = True
    if scope in ('f1', 'f1-a'):
        two['managed_rooms']['capacity'] = 2


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--bundle', required=True, type=Path, help='Thư mục chứa fixture nguồn')
    parser.add_argument('--config', type=Path,
                        help='Template JSON (mặc định: config.template.json trong bundle). '
                             'F2 runtime dùng f2_modes.runtime_overrides trong fixed_room.')
    parser.add_argument('--cache', required=True, type=Path, help='Thư mục cache do exporter trả về')
    parser.add_argument('--out', required=True, type=Path, help='Thư mục mới cho config.json và fixture')
    parser.add_argument('--map', required=True, action='append',
                        help='Tên map; với F2/F3 lặp lại đúng thứ tự --f2-map/--f3-map khi xuất')
    parser.add_argument('--scope', choices=_SCOPES, default='g1')
    parser.add_argument('--unlock-all', action='store_true')
    parser.add_argument('--allow-class-c', action='store_true')
    parser.add_argument('--coop-room-mode', type=int,
                        help='Bật mode phòng co-op chẩn đoán đã được kr-wire cho phép')
    parser.add_argument('--allow-coop-single-team-start', action='store_true', default=None,
                        help='Cho phép bắt đầu phòng co-op chẩn đoán với một đội')
    args = parser.parse_args()
    try:
        source = args.config if args.config is not None else args.bundle / 'config.template.json'
        config = json.loads(source.read_bytes())
        out = args.out.absolute()
        out.mkdir()
        configure(config, args.bundle.resolve(), args.cache.absolute(), out, args.map, args.scope,
                  unlock_all=args.unlock_all, allow_class_c=args.allow_class_c,
                  coop_room_mode=args.coop_room_mode,
                  allow_coop_single_team_start=args.allow_coop_single_team_start)
        (out / 'config.json').write_bytes(
            (json.dumps(config, ensure_ascii=False, separators=(',', ':')) + '\n').encode())
    except (OSError, ValueError, KeyError, TypeError, IndexError, struct.error) as exc:
        parser.exit(1, f'Không thể tạo cấu hình pack KR 00967: {exc}\n')


if __name__ == '__main__':
    main()
