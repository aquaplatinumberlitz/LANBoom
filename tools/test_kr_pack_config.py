"""Kiểm cấu hình pack và giải mã lại fixture floor582 đã xuất."""
import copy
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

from kr_pack_config import configure, enable_floor_policies, floor582
from kr_pack_export import (F2_ADAPTER, F3_ADAPTER, PACK_SHA256, SCHEMA, cache_identity,
                            load_f2_maps, load_f3_maps, sha)
from rust_map_profile import blob, raw_blob, table_row
from server import probe_codec as codec
from tools.test_kr_pack_install import HEADER, MAPS, fake_recipe


def read_floor(body):
    raw, end, _ = blob(body)
    if end != len(body):
        raise ValueError('Dữ liệu thừa sau blob floor')
    groups, at = [], 0
    for _ in range(3):
        count = struct.unpack_from('<H', raw, at)[0]
        at += 2
        end = at + count * 10
        groups.append(list(struct.iter_unpack('<IBBI', raw[at:end])))
        at = end
    if at != len(raw):
        raise ValueError('Dữ liệu thừa hoặc thiếu trong floor')
    return groups


class FullFloorTests(unittest.TestCase):
    def test_bigbattle_bounds_and_wire_rows(self):
        floor = dict(fixed=[[16, 18, 331]], hidden=[[15, 17, 150]])
        self.assertEqual(read_floor(floor582(floor, width=19, height=17, scope='f1-full')),
                         [[(0, 16, 18, 331)], [(1, 15, 17, 150)], []])
        for row, column in ((13, 14), (12, 15)):
            old_floor = dict(fixed=[[row, column, 1]], hidden=[])
            for options in ({}, {'scope': 'f1-full'}, {'width': 19, 'height': 17}):
                with self.subTest(row=row, column=column, options=options):
                    with self.assertRaises(ValueError):
                        floor582(old_floor, **options)
        for row, column in ((17, 18), (16, 19), (-1, 0), (0, -1)):
            with self.subTest(row=row, column=column):
                with self.assertRaises(ValueError):
                    floor582(dict(fixed=[], hidden=[[row, column, 149]]),
                             width=19, height=17, scope='f1-full')

    def test_full_floor_keeps_vehicles_ships_and_needle_visible_only(self):
        for kind in (40, 44, 45, 66, 331, 145):
            with self.subTest(kind=kind):
                self.assertEqual(read_floor(floor582(dict(fixed=[[1, 2, kind]], hidden=[]),
                                                     scope='f1-full'))[0], [(0, 1, 2, kind)])
                with self.assertRaises(ValueError):
                    floor582(dict(fixed=[], hidden=[[1, 2, kind]]), scope='f1-full')
        for kind in (6, 39, 73, 153, 231, 332):
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                floor582(dict(fixed=[[1, 2, kind]], hidden=[]), scope='f1-full')
        with self.assertRaises(ValueError):
            floor582(dict(fixed=[[1, 2, 145], [1, 3, 145]], hidden=[]), scope='f1-full')

    def test_minimal_policy_for_every_admitted_kind(self):
        cases = (
            ('basic', (0, 1, 2, 5)),
            ('shoe_punch', (3, 4)),
            ('f1b_extended', (67, 68, 69, 70, 71, 72, 77, 143)),
            ('f1b_aux', (146, 148, 224, 225, 226, 227, 228, 229, 230)),
            ('f1b_remote_sensor', (151, 152)),
            ('f1b_remote_drill', (149, 150)),
            ('f1d_vehicles', tuple(range(40, 45))),
            ('f1d_all_ships', (*range(45, 67), 331)),
        )
        for policy, admitted in cases:
            for kind in admitted:
                with self.subTest(kind=kind):
                    room = {}
                    enable_floor_policies(room, {0, 5, kind}, scope='f1-full')
                    self.assertEqual(room, {'item_policy': 'report_derived_' + policy})
                    if not policy.startswith('f1d_'):
                        body = floor582(dict(fixed=[[1, 1, kind]], hidden=[[1, 2, kind]]),
                                        scope='f1-full')
                        self.assertEqual(read_floor(body), [[(0, 1, 1, kind)], [(1, 1, 2, kind)], []])

    def test_policy_combinations_and_separate_needle_actions(self):
        room = {'life_actions': 'rescue'}
        enable_floor_policies(room, {3, 44, 143, 145}, scope='f1-full')
        self.assertEqual(room, dict(item_policy='report_derived_f1d_vehicles', life_actions='needle_rescue'))
        room = {}
        enable_floor_policies(room, {3, 143, 145, 148, 149, 152}, scope='f1-full')
        self.assertEqual(room, dict(item_policy='report_derived_f1b_remote_drill', life_actions='needle'))
        room = {}
        enable_floor_policies(room, {145}, scope='f1-full')
        self.assertEqual(room, {'life_actions': 'needle'})
        for kinds in ({40, 149}, {44, 152}, {331, 148}):
            room = {'life_actions': 'rescue'}
            with self.subTest(kinds=kinds), self.assertRaisesRegex(ValueError, 'F1-b.*F1-d'):
                enable_floor_policies(room, kinds | {145}, scope='f1-full')
            self.assertEqual(room, {'life_actions': 'rescue'})
        with self.assertRaisesRegex(ValueError, '153'):
            enable_floor_policies({}, {153}, scope='f1-full')


class ConfigureTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = root = Path(temp.name)
        self.bundle, self.cache, self.out = root / 'bundle', root / 'cache', root / 'out'
        self.recipe = fake_recipe(self.bundle)
        self.recipe['diagnostic_two_lobby']['fixed_room']['map_choices'] = []
        self.cache.mkdir()
        self.out.mkdir()
        self.stats = {'0': {'maximum_power': 7}, '1': {'maximum_power': 9},
                      '3001': {'maximum_power': 8}, '3002': {'maximum_power': 10}}
        self.write_json('tables.json', {'characters': self.stats})

    def write_json(self, name, value):
        (self.cache / name).write_text(json.dumps(value), encoding='utf-8')

    def write_map(self, name, *, width=15, height=13, code=20, scripted=False,
                  fixed=(), hidden=(), terrain=False, spawns=None):
        if spawns is None:
            spawns = [[1, 1], [2, 2]]
        self.write_json(name + '.json', dict(name=name, map_code=code, spawns=spawns,
                                             width=width, height=height, scripted=scripted))
        rules = dict(floor=dict(fixed=fixed, hidden=hidden))
        if terrain:
            rules['terrain'] = dict(width=width, height=height, kinds=[0] * (width * height))
        self.write_json(name + '.rules.json', rules)

    def configure(self, maps, scope, **kwargs):
        config = copy.deepcopy(self.recipe)
        configure(config, self.bundle, self.cache, self.out, maps, scope, **kwargs)
        two = config['diagnostic_two_lobby']
        return two['fixed_room'], two['managed_rooms']

    def test_coop_room_mode_is_omitted_by_default(self):
        self.recipe['diagnostic_two_lobby']['fixed_room']['diagnostic_coop_room_mode'] = 19
        self.prepare_legacy_scopes()
        room, _ = self.configure(MAPS[:1], 'g1')
        self.assertNotIn('diagnostic_coop_room_mode', room)

    def test_coop_room_mode_injects_supported_modes(self):
        self.prepare_legacy_scopes()
        for mode in (6, 14, 18, 19, 21, 27, 36, 43):
            with self.subTest(mode=mode):
                room, _ = self.configure(MAPS[:1], 'g1', coop_room_mode=mode)
                self.assertEqual(room['diagnostic_coop_room_mode'], mode)

    def test_coop_room_mode_rejects_unsupported_modes_and_bools(self):
        for mode in (0, 1, 99, True, False):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                self.configure((), 'g1', coop_room_mode=mode)

    def test_coop_single_team_start_is_omitted_by_default(self):
        self.recipe['diagnostic_two_lobby']['fixed_room']['allow_coop_single_team_start'] = True
        self.prepare_legacy_scopes()
        room, _ = self.configure(MAPS[:1], 'g1')
        self.assertNotIn('allow_coop_single_team_start', room)

    def test_coop_single_team_start_is_emitted_when_opted_in(self):
        self.prepare_legacy_scopes()
        room, _ = self.configure(MAPS[:1], 'g1', allow_coop_single_team_start=True)
        self.assertIs(room['allow_coop_single_team_start'], True)

    def read_choice_floor(self, choice):
        return read_floor(self.read_packet(choice['packets']['floor']))

    def read_packet(self, pin):
        frame = Path(pin['fixture']['path']).read_bytes()
        self.assertEqual(sha(frame), pin['fixture']['sha256'])
        self.assertEqual(len(frame), pin['fixture']['bytes'])
        return codec.frame_body(frame, pin['sequence'])

    def output_digest(self, config, out):
        encoded = json.dumps(config, ensure_ascii=False, separators=(',', ':'))
        data = encoded.replace(json.dumps(str(self.root))[1:-1], '<temp>').encode()
        digests = {'config.json': sha(data), **{p.name: sha(p.read_bytes()) for p in out.iterdir()}}
        return sha(json.dumps(digests, sort_keys=True).encode())

    def prepare_legacy_scopes(self):
        two = self.recipe['diagnostic_two_lobby']
        two['managed_rooms']['capacity'] = 4
        packets = two['fixed_room']['packets']
        pin = packets['floor']
        path = self.bundle / 'original-floor'
        body = raw_blob(struct.pack('<HIBBIHH', 1, 0, 2, 3, 1, 0, 0))[0]
        frame = codec.encode(HEADER, 582, body, pin['sequence'])
        path.write_bytes(frame)
        pin['fixture'] = dict(path=str(path), bytes=len(frame), sha256=sha(frame))
        self.write_map(MAPS[0], scripted=True, fixed=[[5, 6, 3], [5, 7, 145]], terrain=True)

    def test_legacy_scopes_keep_their_source_floor_and_opt_ins(self):
        self.prepare_legacy_scopes()
        cases = (
            ('g1', 4, True, 'report_derived_basic', [[(0, 2, 3, 1)], [], []]),
            ('f1', 2, False, 'report_derived_basic', [[], [], []]),
            ('f1-a', 2, True, 'report_derived_shoe_punch', [[(0, 5, 6, 3), (1, 5, 7, 145)], [], []]),
        )
        for scope, capacity, terrain, policy, expected_floor in cases:
            with self.subTest(scope=scope):
                room, managed = self.configure(MAPS[:1], scope, allow_class_c=True)
                self.assertEqual(self.read_choice_floor(room), expected_floor)
                self.assertEqual('terrain' in room, terrain)
                self.assertEqual(room['item_policy'], policy)
                self.assertEqual(room.get('life_actions'), 'needle' if scope == 'f1-a' else None)
                self.assertNotIn('allow_f1e_dynamic_scripts', room)
                self.assertNotIn('allow_class_c_characters', room)
                self.assertEqual(managed['capacity'], capacity)
                self.assertEqual(managed['player_round'], dict(characters=[0, 1],
                                                               pack_stats={k: self.stats[k] for k in ('0', '1')}))

    def test_full_config_combines_bigbattle_rules_and_terrain_limited_roster(self):
        self.write_map(MAPS[0], fixed=[[12, 14, 143]])
        self.write_map('BigBattle', width=19, height=17, code=21, scripted=True, terrain=True,
                       fixed=[[16, 18, 149]], hidden=[[16, 17, 152]])
        # Exported stats do not govern Class C admission or terrain filtering.
        self.write_json('tables.json', {'characters': dict(self.stats, **{
            '4000': {'maximum_power': 10}, '4006': {'maximum_power': 1}, '4019': {'maximum_power': 7},
        })})
        room, managed = self.configure((MAPS[0], 'BigBattle'), 'f1-full', unlock_all=True, allow_class_c=True)
        self.assertIs(room['allow_f1e_dynamic_scripts'], True)
        self.assertIs(room['allow_class_c_characters'], True)
        self.assertEqual(room['item_policy'], 'report_derived_f1b_remote_drill')
        first, big = room['map_choices']
        self.assertEqual(self.read_choice_floor(first), [[(0, 12, 14, 143)], [], []])
        self.assertEqual(self.read_choice_floor(big), [[(0, 16, 18, 149)], [(1, 16, 17, 152)], []])
        self.assertNotIn('floor', big)
        self.assertEqual((big['terrain']['width'], big['terrain']['height']), (19, 17))
        self.assertEqual(big['terrain']['fixtures'],
                         {key: big['packets'][key]['fixture']['sha256'] for key in ('map', 'start')})
        ordinary = [0, 1, 3001]
        class_c = sorted(set(range(4000, 4031)) - {4006, 4018, 4019, 4025, 4026, 4029, 4030})
        selected = managed['player_round']
        self.assertEqual(selected['characters'], ordinary + class_c + list(range(5000, 5005)))
        self.assertEqual(selected['pack_stats'], {str(key): self.stats[str(key)] for key in ordinary})

    def test_class_c_is_optional_and_power_ten_is_allowed_without_terrain(self):
        self.write_map(MAPS[0], scripted=1)
        room, managed = self.configure(MAPS[:1], 'f1-full')
        self.assertNotIn('allow_f1e_dynamic_scripts', room)
        self.assertNotIn('allow_class_c_characters', room)
        self.assertEqual(managed['player_round']['characters'], [0, 1])
        room, managed = self.configure(MAPS[:1], 'f1-full', allow_class_c=True)
        self.assertIs(room['allow_class_c_characters'], True)
        class_c = sorted(set(range(4000, 4031)) - {4019, 4025, 4026}) + list(range(5000, 5005))
        self.assertEqual(managed['player_round']['characters'], [0, 1] + class_c)
        self.assertEqual(managed['player_round']['pack_stats'], {k: self.stats[k] for k in ('0', '1')})

    def test_full_game_inherits_large_floor_and_enables_class_c_without_unlock_all(self):
        self.write_map(MAPS[0], fixed=[[12, 14, 143]])
        self.write_map('BSBigVillage10', width=19, height=17, code=83,
                       fixed=[[16, 18, 149]], hidden=[[16, 17, 152]], terrain=True)
        room, managed = self.configure((MAPS[0], 'BSBigVillage10'), 'full-game')
        self.assertIs(room['allow_f1e_dynamic_scripts'], True)
        self.assertIs(room['allow_class_c_characters'], True)
        self.assertEqual(room['c2_c3'], dict(selected_mode=True, utilities=True, solo_start=True,
                                           free_multi_team=True))
        self.assertEqual(managed['capacity'], 8)
        self.assertIs(room['allow_coop_single_team_start'], True)
        self.assertEqual(room['item_policy'], 'report_derived_f1b_remote_drill')
        big = room['map_choices'][1]
        self.assertEqual(self.read_choice_floor(big), [[(0, 16, 18, 149)], [(1, 16, 17, 152)], []])
        self.assertEqual(set(big), {'map_profile', 'packets', 'terrain'})
        roster = managed['player_round']
        self.assertEqual(roster['characters'][:2], [0, 1])
        self.assertIn(4000, roster['characters'])
        self.assertNotIn(4006, roster['characters'])
        self.assertNotIn(3001, roster['characters'])
        self.assertEqual(roster['pack_stats'], {k: self.stats[k] for k in ('0', '1')})

    def test_full_game_emits_only_pinned_stage_clear_route(self):
        self.write_map('MonWarsBBR', code=774, scripted=True)
        self.write_map('MonGolem01', code=501, scripted=True)
        room, _ = self.configure(('MonWarsBBR', 'MonGolem01'), 'full-game')
        self.assertEqual(room['stage_clear_maps'], [
            {'map_code': 774, 'boss_object_id': 0, 'boss_hp': 10},
            {'map_code': 501, 'boss_object_id': 0, 'boss_hp': 1},
        ])

    def test_full_game_does_not_infer_stage_clear_route_from_names(self):
        self.write_map('MonWarsBBR', code=774, scripted=True)
        self.write_map('MonGolem01', code=999, scripted=True)
        room, _ = self.configure(('MonWarsBBR', 'MonGolem01'), 'full-game')
        self.assertNotIn('stage_clear_maps', room)

    def test_full_game_respects_coop_single_team_start_overrides(self):
        self.write_map(MAPS[0])
        key = 'allow_coop_single_team_start'
        room, _ = self.configure(MAPS[:1], 'full-game', allow_coop_single_team_start=False)
        self.assertIs(room[key], False)
        self.recipe['diagnostic_two_lobby']['fixed_room'][key] = False
        room, _ = self.configure(MAPS[:1], 'full-game')
        self.assertIs(room[key], False)
        room, _ = self.configure(MAPS[:1], 'full-game', allow_coop_single_team_start=True)
        self.assertIs(room[key], True)

    def test_incompatible_map_choices_fail_with_one_room_policy(self):
        self.write_map(MAPS[0], fixed=[[1, 2, 149]])
        self.write_map(MAPS[1], code=21, fixed=[[1, 2, 40]])
        with self.assertRaisesRegex(ValueError, 'F1-b.*F1-d'):
            self.configure(MAPS, 'f1-full')

    def test_all_legacy_config_and_wire_bytes_match_baseline(self):
        self.prepare_legacy_scopes()
        self.write_map(MAPS[1], code=21, hidden=[[4, 5, 1]], terrain=True)
        self.write_map('BigBattle', width=19, height=17, code=22, fixed=[[16, 18, 149]], terrain=True)
        # Hash config in insertion order and every generated file at 6a5a67a.
        cases = (
            ('g1', 'a3be94da358a2726031bf9f1749bc03622d788498e957b05a3a68a95e08b1572'),
            ('f1', '1309ce03050705691af713a7e0b2f77933ae5a48053c2b5479bd5d936a5b363b'),
            ('f1-a', '08ed591eeac2db48d4880288a42078fe84b468fdf7900787ce711f79a103c19e'),
            ('f1-full', '9f4d7b2d5f39d143d5f59a6f2a3980b828918c83a1723e69c7d80be7e4bb952f'),
        )
        for scope, expected in cases:
            with self.subTest(scope=scope):
                out = self.out / scope
                out.mkdir()
                cfg = copy.deepcopy(self.recipe)
                maps = (*MAPS, 'BigBattle') if scope == 'f1-full' else MAPS
                configure(cfg, self.bundle, self.cache, out, maps, scope, unlock_all=True, allow_class_c=True)
                room = cfg['diagnostic_two_lobby']['fixed_room']
                self.assertNotIn('c2_c3', room)
                self.assertNotIn('allow_coop_single_team_start', room)
                self.assertEqual(self.output_digest(cfg, out), expected)

    def write_f2_cache(self, *names):
        evidence = load_f2_maps(names)
        for i, (name, row) in enumerate(evidence.items()):
            profile = dict(name=name, map_code=1143 if name == 'Zombie04' else 40 + i,
                           adapter=F2_ADAPTER, f2_family=row['family'],
                           payload_sha256=row['payload_sha256'], version=row['version'],
                           scripted=row['scripted'], width=15, height=13, rectangles=[],
                           spawns=[[x, 1] for x in range(8 if name == 'Zombie04' else 4)],
                           drops=[['Item/ItemFire', 100]], placements=[])
            kinds = [0] * 195
            kinds[30 + i] = 2
            terrain = dict(width=15, height=13, kinds=kinds, map_sha256=row['payload_sha256'],
                           seed_sha256=sha(bytes(kinds)), ray_ports=[10] + [15] * 194)
            self.write_json(name + '.json', profile)
            self.write_json(name + '.rules.json', {'terrain': terrain})
        self.pin_f2_cache(names, evidence)

    def pin_f2_cache(self, names, evidence=None):
        if evidence is None:
            evidence = load_f2_maps(names)
        self.pin_cache(names, f2_maps=evidence)

    def pin_cache(self, names, **evidence):
        members = ['tables.json', *(name + ext for name in names for ext in ('.json', '.rules.json'))]
        self.write_json('manifest.json', dict(
            schema=SCHEMA, identity=cache_identity(PACK_SHA256, names, True, **evidence),
            packs=PACK_SHA256, files={name: sha((self.cache / name).read_bytes()) for name in members}))

    def test_f2_static_maps_bind_their_terrain_and_keep_an_empty_floor(self):
        names = ('CAPong02', 'CAPong01')
        self.write_f2_cache(*names)
        recipe_room = self.recipe['diagnostic_two_lobby']['fixed_room']
        operator_policy = {'runtime_overrides': {'free': 'timebomb', 'manner': 'timebomb'}}
        recipe_room.update(f2_modes=operator_policy, allow_f1e_dynamic_scripts=True,
                           item_policy='report_derived_f1d_vehicles', life_actions='needle_rescue')
        config = copy.deepcopy(self.recipe)
        configure(config, self.bundle, self.cache, self.out, names, 'f2-optin')
        two = config['diagnostic_two_lobby']
        room = two['fixed_room']
        self.assertEqual(room['f2_modes'], operator_policy)
        self.assertIs(room['allow_f1e_dynamic_scripts'], False)
        self.assertEqual(room['item_policy'], 'report_derived_basic')
        self.assertEqual(room['life_actions'], 'disabled')
        self.assertEqual(room['map_profile'], room['map_choices'][0]['map_profile'])
        self.assertEqual(room['terrain'], room['map_choices'][0]['terrain'])
        self.assertEqual(len(room['map_choices']), 2)
        for i, (name, choice) in enumerate(zip(names, room['map_choices'], strict=True)):
            with self.subTest(name=name):
                code = 40 + i
                pin = choice['map_profile']
                profile = Path(pin['path']).read_bytes()
                self.assertEqual((len(profile), sha(profile)), (pin['bytes'], pin['sha256']))
                serving = json.loads(profile)
                self.assertEqual((serving['name'], serving['map_code'], serving['scripted']), (name, code, False))
                self.assertNotIn('adapter', serving)
                self.assertNotIn('drops', serving)
                terrain = choice['terrain']
                self.assertEqual(terrain['map_sha256'], serving['payload_sha256'])
                self.assertEqual(terrain['seed_sha256'], sha(bytes(terrain['kinds'])))
                self.assertEqual(terrain['kinds'][30 + i], 2)
                self.assertEqual(terrain['ray_ports'][0], 10)
                self.assertEqual(terrain['maximum_power'], 9)
                packets = choice['packets']
                self.assertEqual(terrain['fixtures'],
                                 {key: packets[key]['fixture']['sha256'] for key in ('map', 'start')})
                self.assertEqual(codec.read_fields(self.read_packet(packets['map']), [2, 2, 4]), [0, code, i])
                self.assertEqual(codec.read_fields(self.read_packet(packets['play']), [1, 4, 2])[-1], code)
                start, _, _ = blob(self.read_packet(packets['start']), 1)
                self.assertEqual(struct.unpack_from('<HI', start, 20), (code, len(name)))
                self.assertEqual(start[26:26 + len(name)], name.encode())
                self.assertEqual(struct.unpack_from('<IB', start, 26 + len(name)), (i, 0))
                self.assertEqual(self.read_choice_floor(choice), [[], [], []])
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        self.assertEqual(struct.unpack_from('<H', table), (2,))
        size = (len(table) - 2) // 2
        for i, name in enumerate(names):
            row = b'\x01\x00' + table[2 + i * size:2 + (i + 1) * size]
            strings, code_at = table_row(row)
            self.assertEqual(strings[1][2], name.encode())
            self.assertEqual(struct.unpack_from('<H', row, code_at), (40 + i,))
        for actor in two['actors']:
            ready = self.read_packet(actor['profile']['packets']['ready'])
            _, end, _ = blob(ready)
            self.assertEqual(codec.read_fields(ready[end:], [4, 4, 1, 4])[0], raw_blob(table)[1])

    def test_f2_zombie_single_map_retains_client_script_marker_without_f1_hooks(self):
        self.write_f2_cache('Zombie04')
        self.recipe['diagnostic_two_lobby']['fixed_room']['f2_modes'] = {
            'runtime_overrides': {'free': 'revive'}}
        room, _ = self.configure(('Zombie04',), 'f2-optin')
        profile = json.loads(Path(room['map_profile']['path']).read_bytes())
        self.assertEqual((profile['adapter'], profile['map_code'], len(profile['spawns'])),
                         ('f2f3-probe-r1', 1143, 8))
        self.assertEqual(room['map_choices'], [])
        self.assertTrue(profile['scripted'])
        self.assertIs(room['allow_f1e_dynamic_scripts'], False)
        self.assertEqual(room['f2_modes'], {'runtime_overrides': {'free': 'revive'}})
        self.assertEqual(self.read_choice_floor(room), [[], [], []])

    def test_f2_rejects_unknown_unsupported_and_mixed_maps(self):
        cases = (
            (('NeverExported',), 'NeverExported'),
            (('Baseball01',), 'Baseball01'),
            (('CAPong01', 'CAPong01'), '1–16'),
            (('CAPong01', 'SnowyFields04'), 'không trộn họ map'),
        )
        for names, message in cases:
            with self.subTest(names=names), self.assertRaisesRegex(ValueError, message):
                self.configure(names, 'f2-optin')
        self.assertEqual(list(self.out.iterdir()), [])

    def test_f2_rejects_unverified_cache_and_invalid_profile_or_rules(self):
        name = 'Zombie04'
        cases = (
            ('.json', {'width': 19, 'height': 17}, True, '15x13'),
            ('.json', {'adapter': 'f1e-adapter-r1'}, True, 'bằng chứng F2'),
            ('.json', {'payload_sha256': '0' * 64}, True, 'bằng chứng F2'),
            ('.json', {'scripted': False}, True, 'bằng chứng F2'),
            ('.json', {'map_code': 1142}, True, 'probe Rust'),
            ('.json', {'spawns': [[1, 1], [1, 1]]}, True, 'Spawn F2'),
            ('.rules.json', {'floor': {'fixed': [[1, 1, 1]], 'hidden': []}}, True, 'địa hình tĩnh'),
            ('.rules.json', {'terrain': {'width': 15, 'height': 13, 'kinds': [0] * 194}},
             True, 'không khớp profile'),
            ('.json', {'map_code': 1142}, False, 'sai hash'),
        )
        for suffix, update, repin, message in cases:
            with self.subTest(update=update.keys(), repin=repin):
                self.write_f2_cache(name)
                member = name + suffix
                original = json.loads((self.cache / member).read_bytes())
                self.write_json(member, dict(original, **update))
                if repin:
                    self.pin_f2_cache((name,))
                with self.assertRaisesRegex(ValueError, message):
                    self.configure((name,), 'f2-optin')
        (self.cache / 'manifest.json').unlink()
        with self.assertRaisesRegex(ValueError, 'manifest'):
            self.configure((name,), 'f2-optin')
        self.assertEqual(list(self.out.iterdir()), [])

    def test_f2_rejects_native_or_mixed_runtime_presets(self):
        self.write_f2_cache('CAPong01')
        room = self.recipe['diagnostic_two_lobby']['fixed_room']
        for policy, message in (
            ({'create_overrides': {'free': 'revive'}}, 'runtime_overrides'),
            ({'runtime_overrides': {'free': 'snowy_fields'}}, 'chưa hỗ trợ'),
            ({'runtime_overrides': {'free': 'revive', 'manner': 'timebomb'}}, 'cùng preset'),
        ):
            with self.subTest(policy=policy), self.assertRaisesRegex(ValueError, message):
                room['f2_modes'] = policy
                self.configure(('CAPong01',), 'f2-optin')
        self.assertEqual(list(self.out.iterdir()), [])

    def test_f2_cli_accepts_opt_in_and_fails_cleanly_for_an_unknown_map(self):
        self.write_f2_cache('SnowyFields04')
        (self.bundle / 'config.template.json').write_text(json.dumps(self.recipe), encoding='utf-8')
        command = [sys.executable, str(TOOLS / 'kr_pack_config.py'), '--bundle', str(self.bundle),
                   '--cache', str(self.cache), '--scope', 'f2-optin']
        dest = self.root / 'cli'
        result = subprocess.run([*command, '--out', str(dest), '--map', 'SnowyFields04'],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        config = json.loads((dest / 'config.json').read_bytes())
        room = config['diagnostic_two_lobby']['fixed_room']
        self.assertNotIn('f2_modes', room)
        profile = json.loads(Path(room['map_profile']['path']).read_bytes())
        self.assertEqual(profile['name'], 'SnowyFields04')
        failed = self.root / 'unknown'
        result = subprocess.run([*command, '--out', str(failed), '--map', 'UnknownMap'],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('UnknownMap', result.stderr)
        self.assertNotIn('Traceback', result.stderr)
        self.assertFalse((failed / 'config.json').exists())

    def test_cli_accepts_coop_room_mode(self):
        self.write_f2_cache('SnowyFields04')
        (self.bundle / 'config.template.json').write_text(json.dumps(self.recipe), encoding='utf-8')
        command = [sys.executable, str(TOOLS / 'kr_pack_config.py'), '--bundle', str(self.bundle),
                   '--cache', str(self.cache), '--scope', 'f2-optin', '--map', 'SnowyFields04',
                   '--coop-room-mode', '19', '--out', str(self.root / 'cli')]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        config = json.loads((self.root / 'cli' / 'config.json').read_bytes())
        self.assertEqual(config['diagnostic_two_lobby']['fixed_room']['diagnostic_coop_room_mode'], 19)

    def test_cli_allows_coop_single_team_start_only_when_opted_in(self):
        self.write_f2_cache('SnowyFields04')
        self.recipe['diagnostic_two_lobby']['fixed_room']['allow_coop_single_team_start'] = True
        (self.bundle / 'config.template.json').write_text(json.dumps(self.recipe), encoding='utf-8')
        command = [sys.executable, str(TOOLS / 'kr_pack_config.py'), '--bundle', str(self.bundle),
                   '--cache', str(self.cache), '--scope', 'f2-optin', '--map', 'SnowyFields04']

        default_dest = self.root / 'cli-default'
        result = subprocess.run([*command, '--out', str(default_dest)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        default_config = json.loads((default_dest / 'config.json').read_bytes())
        self.assertNotIn('allow_coop_single_team_start',
                         default_config['diagnostic_two_lobby']['fixed_room'])

        opt_in_dest = self.root / 'cli-opt-in'
        result = subprocess.run([*command, '--allow-coop-single-team-start', '--out', str(opt_in_dest)],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        opt_in_config = json.loads((opt_in_dest / 'config.json').read_bytes())
        self.assertIs(opt_in_config['diagnostic_two_lobby']['fixed_room']
                      ['allow_coop_single_team_start'], True)

    def test_f2_config_and_wire_bytes_match_pre_f3_baseline(self):
        # Hashes from configure at ba8d186, for selectable and standalone profiles.
        cases = (
            (('CAPong02', 'CAPong01'), 'db6a66d9dee626a1cdf0e2fd66af40d13ae8e8f2a298d184e32bf23d1262f076'),
            (('Zombie04',), '237e9a2ff285aa8bf14773704a13f921fb54c12dc7e0a6bcc371741461138c2a'),
        )
        self.recipe['diagnostic_two_lobby']['fixed_room']['f2_modes'] = {
            'runtime_overrides': {'free': 'revive'}}
        # The baseline includes fixture paths. Use the same paths for each case.
        for names, expected in cases:
            with self.subTest(names=names):
                self.write_f2_cache(*names)
                config = copy.deepcopy(self.recipe)
                configure(config, self.bundle, self.cache, self.out, names, 'f2-optin',
                          unlock_all=True, allow_class_c=True)
                self.assertEqual(self.output_digest(config, self.out), expected)
                for path in self.out.iterdir():
                    path.unlink()
                for name in names:
                    (self.cache / (name + '.json')).unlink()
                    (self.cache / (name + '.rules.json')).unlink()

    def write_f3_cache(self, *names):
        evidence = load_f3_maps(names)
        for i, (name, row) in enumerate(evidence.items()):
            profile = dict(name=name, map_code=60 + i, adapter=F3_ADAPTER, f3_family=row['family'],
                           payload_sha256=row['payload_sha256'], version=row['version'],
                           scripted=row['scripted'], width=15, height=13, rectangles=[],
                           spawns=[[x, 1] for x in range(4)], drops=[['Item/ItemFire', 100]],
                           placements=[{'name': 'Item/ItemFire', 'x': 5, 'y': 3, 'probability': 100}])
            kinds = [0] * 195
            kinds[30 + i] = 2
            terrain = dict(width=15, height=13, kinds=kinds, map_sha256=row['payload_sha256'],
                           seed_sha256=sha(bytes(kinds)), ray_ports=[10] + [15] * 194)
            self.write_json(name + '.json', profile)
            self.write_json(name + '.rules.json', dict(terrain=terrain, bomb_cancellation={
                'map_sha256': row['payload_sha256'], 'cells': [[3, 5]]}))
        self.pin_cache(names, f3_maps=evidence)

    def test_f3_projects_static_terrain_without_enabling_runtime_modes(self):
        names = ('Tutorial01', 'CAPong01')
        self.write_f3_cache(*names)
        self.assertTrue(json.loads((self.cache / 'Tutorial01.json').read_bytes())['scripted'])
        self.recipe['diagnostic_two_lobby']['fixed_room'].update(
            f2_modes={'runtime_overrides': {'free': 'revive'}}, allow_f1e_dynamic_scripts=True,
            life_actions='needle_rescue', item_policy='report_derived_f1d_vehicles')
        room, managed = self.configure(names, 'f3-optin', unlock_all=True)
        self.assertNotIn('f2_modes', room)
        self.assertNotIn('f3_pve_policy', room)
        self.assertIs(room['allow_f1e_dynamic_scripts'], False)
        self.assertEqual(room['life_actions'], 'disabled')
        self.assertEqual(room['item_policy'], 'report_derived_basic')
        self.assertEqual(managed['player_round']['characters'], [0, 1, 3001])
        self.assertEqual(room['map_profile'], room['map_choices'][0]['map_profile'])
        self.assertEqual(room['terrain'], room['map_choices'][0]['terrain'])
        for i, (name, choice) in enumerate(zip(names, room['map_choices'], strict=True)):
            with self.subTest(name=name):
                source = json.loads((self.cache / (name + '.json')).read_bytes())
                pin = choice['map_profile']
                data = Path(pin['path']).read_bytes()
                self.assertEqual((len(data), sha(data)), (pin['bytes'], pin['sha256']))
                self.assertEqual(json.loads(data), dict(name=name, map_code=60 + i, width=15, height=13,
                                                       spawns=source['spawns'], scripted=False,
                                                       payload_sha256=source['payload_sha256']))
                self.assertEqual(set(choice), {'packets', 'map_profile', 'terrain'})
                terrain = choice['terrain']
                self.assertEqual(terrain['map_sha256'], source['payload_sha256'])
                self.assertEqual(terrain['kinds'][30 + i], 2)
                self.assertEqual(terrain['ray_ports'][0], 10)
                self.assertEqual(terrain['maximum_power'], 9)
                packets = choice['packets']
                self.assertEqual(terrain['fixtures'],
                                 {key: packets[key]['fixture']['sha256'] for key in ('map', 'start')})
                start, _, _ = blob(self.read_packet(packets['start']), 1)
                self.assertEqual(struct.unpack_from('<HI', start, 20), (60 + i, len(name)))
                self.assertEqual(start[26:26 + len(name)], name.encode())
                self.assertEqual(struct.unpack_from('<IB', start, 26 + len(name)), (i, 0))
                self.assertEqual(self.read_choice_floor(choice), [[], [], []])

    def test_f3_rejects_wrong_cache_scope_or_selection_before_writing(self):
        self.write_f2_cache('CAPong01', 'CAPong02')
        with self.assertRaisesRegex(ValueError, 'Manifest cache'):
            self.configure(('CAPong01', 'CAPong02'), 'f3-optin')
        self.write_f3_cache('CAPong01', 'CAPong02')
        for names, message in (
            (('CAPong02', 'CAPong01'), 'Manifest cache'), (('CAPong01',), 'Manifest cache'),
            (('CAPong01', 'CAPong01'), '1–16'), ((), '1–16'),
            (('Zombie04',), 'Zombie04'), (('../CAPong01',), '1–16'),
        ):
            with self.subTest(names=names), self.assertRaisesRegex(ValueError, message):
                self.configure(names, 'f3-optin')
        self.assertEqual(list(self.out.iterdir()), [])

    def test_f3_rejects_invalid_profile_or_terrain_even_with_updated_file_hash(self):
        name = 'Tutorial01'
        for suffix, update, repin, message in (
            ('.json', {'adapter': F2_ADAPTER}, True, 'bằng chứng F3'),
            ('.json', {'width': 15.0}, True, '15x13'),
            ('.json', {'height': 17}, True, '15x13'),
            ('.json', {'f3_family': 'Clover'}, True, 'bằng chứng F3'),
            ('.json', {'version': 1000.0}, True, 'bằng chứng F3'),
            ('.json', {'payload_sha256': '0' * 64}, True, 'bằng chứng F3'),
            ('.json', {'spawns': [[15, 1], [2, 2]]}, True, 'Spawn F3'),
            ('.json', {'spawns': [[0, 2], [2, 2]]}, True, 'không khớp profile'),
            ('.json', {'map_code': 999}, False, 'sai hash'),
            ('.rules.json', {'terrain': {'width': 19, 'height': 13}}, True, '15x13'),
            ('.rules.json', {'terrain': {'seed_sha256': '0' * 64}}, True, 'không khớp profile'),
            ('.rules.json', {'terrain': {'ray_ports': [16] * 195}}, True, 'Lớp địa hình'),
            ('.rules.json', {'floor': {'fixed': [[1, 1, 1]]}}, True, 'địa hình tĩnh'),
        ):
            with self.subTest(update=update):
                self.write_f3_cache(name)
                member = name + suffix
                original = json.loads((self.cache / member).read_bytes())
                if 'terrain' in update:
                    original['terrain'].update(update['terrain'])
                else:
                    original.update(update)
                self.write_json(member, original)
                if repin:
                    self.pin_cache((name,), f3_maps=load_f3_maps((name,)))
                with self.assertRaisesRegex(ValueError, message):
                    self.configure((name,), 'f3-optin')
        self.assertEqual(list(self.out.iterdir()), [])

    def test_f3_cli_accepts_standalone_map_and_rejects_a_mismatched_cache(self):
        (self.bundle / 'config.template.json').write_text(json.dumps(self.recipe), encoding='utf-8')
        command = [sys.executable, str(TOOLS / 'kr_pack_config.py'), '--bundle', str(self.bundle),
                   '--cache', str(self.cache), '--scope', 'f3-optin', '--map', 'CAPong01']
        self.write_f2_cache('CAPong01')
        failed = self.root / 'mismatch'
        result = subprocess.run([*command, '--out', str(failed)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn('Manifest cache', result.stderr)
        self.assertNotIn('Traceback', result.stderr)
        self.assertFalse((failed / 'config.json').exists())

        self.write_f3_cache('CAPong01')
        dest = self.root / 'cli'
        result = subprocess.run([*command, '--out', str(dest)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        config = json.loads((dest / 'config.json').read_bytes())
        self.assertNotIn('f3_pve_policy', config)
        room = config['diagnostic_two_lobby']['fixed_room']
        self.assertEqual(room['map_choices'], [])
        self.assertEqual(json.loads(Path(room['map_profile']['path']).read_bytes())['name'], 'CAPong01')

    def test_full_game_allows_union_item_policy_and_pve_alias_rows(self):
        from kr_pack_config import enable_floor_policies, _pack_table238_row
        room = {'life_actions': 'rescue'}
        enable_floor_policies(room, {40, 149, 145}, scope='full-game')
        self.assertEqual(room['item_policy'], 'report_derived_full_game')
        self.assertEqual(room['life_actions'], 'needle_rescue')
        encoded = _pack_table238_row(
            7, 501, b'MonGolem01', b'Golem 01', b'\x00\x6c',
            b'MonGolem', b'M_G2_NormalStage', b'\x01\x01',
            b'\xff\xff\xff\x00\x00\x00\x07', b'\x01\x00\x00\x00\x00',
        )
        self.assertEqual(struct.unpack_from('<I', encoded, 0)[0], 7)
        self.assertEqual(struct.unpack_from('<H', encoded, len(encoded) - 7)[0], 501)

    def test_full_game_start_expands_to_eight_spawns_and_preserves_four(self):
        eight = [[x, 1] for x in range(8)]
        self.write_map('Forest07', code=426, spawns=eight)
        room, _ = self.configure(('Forest07',), 'full-game')
        start, _, _ = blob(self.read_packet(room['packets']['start']), 1)
        size = struct.unpack_from('<I', start, 22)[0]
        rows_at = 37 + size
        self.assertEqual(start[rows_at - 5], 8)
        self.assertEqual(len(start), rows_at + 8 * 26)
        for index in range(8):
            row = start[rows_at + index * 26:rows_at + (index + 1) * 26]
            self.assertEqual((row[0], row[2], row[3] | (row[4] << 8), row[5]),
                             (index, index, index, index % 2))

        self.write_map('Kart02', code=427, spawns=[[x, 1] for x in range(4)])
        room, _ = self.configure(('Kart02',), 'full-game')
        start, _, _ = blob(self.read_packet(room['packets']['start']), 1)
        size = struct.unpack_from('<I', start, 22)[0]
        rows_at = 37 + size
        self.assertEqual(start[rows_at - 5], 4)
        self.assertEqual(len(start), rows_at + 4 * 26)

    def test_coop_fallback_table_separates_load_keys_from_room_labels(self):
        from l10n_949x import decode
        maps = ['MonSnowBear07', 'MonPen01', 'MonSeal01', 'MonTurtle01', 'MonGolem01', 'MonWarsBBR']
        for i, name in enumerate(maps):
            self.write_map(name, code=666 + i)
        room, _ = self.configure(maps, 'full-game')
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        at = 2
        for i, name in enumerate(maps):
            key = name.encode('ascii')
            self.assertEqual(table[at:at + 9], struct.pack('<IBI', i, 0, len(key)))
            at += 9
            self.assertEqual(table[at:at + len(key)], key)
            at += len(key)
            length, = struct.unpack_from('<I', table, at)
            raw = table[at + 4:at + 4 + length]
            self.assertLessEqual(len(raw.removesuffix(b'-1')), 12)
            label = decode(raw)
            self.assertNotEqual(label, name)
            if name == 'MonSnowBear07':
                self.assertEqual(label, 'Tuyết 03-1')
            at += 4 + length + 2
            for _ in range(2):
                at += 4 + struct.unpack_from('<I', table, at)[0]
            self.assertEqual(struct.unpack_from('<H', table, at + 9)[0], 666 + i)
            at += 16

    def test_monster_coop_synthetic_and_pack_rows_enable_cMapTable_filter_mode_3(self):
        from kr_pack_config import _FAMILY_THEME_META, _PVE_MONSTER_COOP_MAPS
        hero_rows = [meta for prefix, meta in _FAMILY_THEME_META if prefix == 'CAhero']
        self.assertTrue(hero_rows)
        for meta in hero_rows:
            self.assertEqual(meta[2], b'\x00\x68')
        self.assertIn('MonGolem01', _PVE_MONSTER_COOP_MAPS)
        self.assertIn('MonSnowBear07', _PVE_MONSTER_COOP_MAPS)
        self.write_map('MonGolem01', code=501)
        self.write_map('CAhero01', code=502)
        room, _ = self.configure(('MonGolem01', 'CAhero01'), 'full-game')
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        self.assertEqual(struct.unpack_from('<H', table, 0)[0], 2)
        at = 2
        for expected_name, expected_gt in ((b'MonGolem01', b'\x00\x6c'), (b'CAhero01', b'\x00\x68')):
            at += 5
            n0 = struct.unpack_from('<I', table, at)[0]; s0 = table[at + 4:at + 4 + n0]; at += 4 + n0
            n1 = struct.unpack_from('<I', table, at)[0]; at += 4 + n1
            gt = table[at:at + 2]; at += 2
            n2 = struct.unpack_from('<I', table, at)[0]; at += 4 + n2
            n3 = struct.unpack_from('<I', table, at)[0]; at += 4 + n3
            f2 = table[at:at + 2]; at += 2
            mid = table[at:at + 7]; at += 7
            at += 7  # code (2) + tail (5)
            self.assertEqual(s0, expected_name)
            self.assertEqual(gt, expected_gt)
            self.assertEqual(f2, b'\x00\x01')
            self.assertEqual(mid[4:6], b'\x00\x00')

    def test_fxdynmapinfo_localizes_s1_only_without_lockout_metadata(self):
        from l10n_949x import decode
        ssd = Path(__file__).resolve().parents[1] / 'server' / 'map-names' / 'fxdynmapinfo.vi.ssd'
        self.assertTrue(ssd.is_file())
        maps = ['Village10', 'Factory07', 'Mine00', 'CaJJ_Camp08', 'MonPen01', 'Clover01', 'RetroFactoryN01']
        for i, name in enumerate(maps):
            self.write_map(name, code=100 + i)
        room, _ = self.configure(maps, 'full-game', fxdynmapinfo=ssd, map_lang='vi')
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        at = 2
        got = {}
        for _ in range(struct.unpack_from('<H', table, 0)[0]):
            at += 5
            n0 = struct.unpack_from('<I', table, at)[0]; s0 = table[at + 4:at + 4 + n0].decode('ascii'); at += 4 + n0
            n1 = struct.unpack_from('<I', table, at)[0]; s1 = decode(table[at + 4:at + 4 + n1]); at += 4 + n1
            gt = table[at:at + 2]; at += 2
            n2 = struct.unpack_from('<I', table, at)[0]; at += 4 + n2
            n3 = struct.unpack_from('<I', table, at)[0]; at += 4 + n3
            f2 = table[at:at + 2]; at += 2
            mid = table[at:at + 7]; at += 7
            at += 7
            got[s0] = (s1, gt, f2, mid)
        self.assertEqual(got['Village10'][0], 'Làng 10')
        self.assertEqual(got['Factory07'][0], 'Nhà máy 07')
        self.assertEqual(got['Mine00'][0], 'Mỏ 00')
        self.assertEqual(got['CaJJ_Camp08'][0], 'Pro Trại 08')
        self.assertEqual(got['Clover01'][0], 'Cỏ 4 lá 01')
        # Keep non-truncated _COOP_LABELS and localize maps absent from KR fxdynmapinfo.ssd
        self.assertEqual(got['MonPen01'][0], 'Cánh cụt 1-1')
        self.assertEqual(got['RetroFactoryN01'][0], 'Cổ Máy 01')
        # Verify ALL 373 entries never split a 2-byte 949x char at the 12-byte room-card clip boundary
        from l10n_949x import encode as encode_949x
        all_disp = json.loads((Path(__file__).resolve().parents[1] / 'server' / 'map-names' / 'map_display_names.json').read_text(encoding='utf-8'))
        self.assertEqual(len(all_disp), 373)
        for mname, entry in all_disp.items():
            raw_vi = encode_949x(entry['vi'])
            if len(raw_vi) > 12:
                i = 0
                while i < len(raw_vi):
                    if raw_vi[i] >= 0x81 and i + 1 < len(raw_vi):
                        self.assertNotEqual(i, 11, f'{mname} ({entry["vi"]!r}) splits 949x char at byte 12')
                        i += 2
                    else:
                        i += 1
        # No lockout f2=0100 or mid[5]=01 leaked from fxdynmapinfo.ssd
        for name in maps:
            self.assertEqual(got[name][2], b'\x00\x01', f'{name} f2')
            self.assertEqual(got[name][3][4:6], b'\x00\x00', f'{name} mid[4:6]')

        # Also verify English localization via map_display_names.json
        en_ssd = Path(__file__).resolve().parents[1] / 'server' / 'map-names' / 'fxdynmapinfo.en.ssd'
        room_en, _ = self.configure(maps, 'full-game', fxdynmapinfo=en_ssd, map_lang='en')
        table_en, _, _ = blob(self.read_packet(room_en['packets']['table']))
        at = 2
        got_en = {}
        for _ in range(struct.unpack_from('<H', table_en, 0)[0]):
            at += 5
            n0 = struct.unpack_from('<I', table_en, at)[0]; s0 = table_en[at + 4:at + 4 + n0].decode('ascii'); at += 4 + n0
            n1 = struct.unpack_from('<I', table_en, at)[0]; s1 = decode(table_en[at + 4:at + 4 + n1]); at += 4 + n1
            at += 2
            n2 = struct.unpack_from('<I', table_en, at)[0]; at += 4 + n2
            n3 = struct.unpack_from('<I', table_en, at)[0]; at += 4 + n3
            at += 16
            got_en[s0] = s1
        self.assertEqual(got_en['RetroFactoryN01'], 'Retro Factory 01')
        self.assertEqual(got_en['CaJJ_Camp08'], 'Pro Camp 08')
        self.assertEqual(got_en['MonPen01'], 'Penguin 01-1')

    def test_separated_themes_and_real_hot_stars(self):
        from kr_pack_config import _THEME_RANDOM_GROUPS, _infer_family_meta
        hdr_ids = {gt1 for gt1, _ in _THEME_RANDOM_GROUPS}
        for name, expected_gt1, expected_theme in (
            ('Xmas06', 0xab, b'Xmas'),
            ('Ice07', 0xaa, b'Ice'),
            ('Island01', 0xd3, b'Island'),
            ('Ocean04', 0xd2, b'Ocean'),
            ('LovelyRoom02', 0xa1, b'LovelyRoom'),
            ('Gumiho01', 0xa4, b'Gumiho'),
            ('CAPong01', 0xa3, b'CAPong'),
            ('RescueET01', 0xa3, b'RescueAliens'),
            ('Zombie04', 0xf3, b'Zombie'),
            ('Rabbit01', 0xf5, b'Rabbit'),
            ('SuperFighter16', 0xa5, b'SuperFighter'),
            ('Hdn_DarkCastle01', 0x8a, b'Hidden'),
            ('BSBigCamp08', 0xa6, b'BigBattle'),
            ('Forest07', 0xa0, b'Forest'),
        ):
            self.assertIn(expected_gt1, hdr_ids, f'missing header for {name}')
            theme, _img, gt, _tail = _infer_family_meta(name)
            self.assertEqual((gt[1], theme), (expected_gt1, expected_theme), name)
        # Verify real KR Hot stars (tail[0] == 5 for Village10/Forest07) are preserved in Table238
        ssd = Path(__file__).resolve().parents[1] / 'server' / 'map-names' / 'fxdynmapinfo.vi.ssd'
        maps = ['Village10', 'Forest07', 'Xmas06', 'Island01']
        for i, name in enumerate(maps):
            self.write_map(name, code=200 + i)
        room, _ = self.configure(maps, 'full-game', fxdynmapinfo=ssd, map_lang='vi')
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        at = 2
        tails = {}
        for _ in range(struct.unpack_from('<H', table, 0)[0]):
            at += 5
            n0 = struct.unpack_from('<I', table, at)[0]; s0 = table[at + 4:at + 4 + n0].decode('ascii'); at += 4 + n0
            n1 = struct.unpack_from('<I', table, at)[0]; at += 4 + n1 + 2
            n2 = struct.unpack_from('<I', table, at)[0]; at += 4 + n2
            n3 = struct.unpack_from('<I', table, at)[0]; at += 4 + n3
            at += 11  # f2 (2) + mid (7) + code (2)
            tails[s0] = table[at:at + 5]; at += 5
        self.assertEqual(tails['Village10'][0], 5)
        self.assertEqual(tails['Forest07'][0], 5)

    def test_monster_boss_maps_have_table238_group_headers(self):
        from kr_pack_config import _THEME_HEADER_GT0, _THEME_RANDOM_GROUPS, _infer_family_meta
        hdr_ids = [gt1 for gt1, _ in _THEME_RANDOM_GROUPS]
        expected_order = [0xfe, 0xfc, 0xf8, 0xfb, 0x6c, 0x92, 0xfd, 0x98, 0x71, 0x73, 0x68]
        positions = [hdr_ids.index(g) for g in expected_order]
        self.assertEqual(positions, sorted(positions), 'Monster headers out of canonical KR order')
        ssd = Path(__file__).resolve().parents[1] / 'server' / 'map-names' / 'fxdynmapinfo.vi.ssd'
        pve_maps = (
            'Monster01', 'MonNoviceTako01',
            'MonPen01', 'MonPen02', 'MonPen10', 'MonPen99',
            'MonSeal01', 'MonTurtle01', 'MonGolem01', 'MonSnowBear07',
            'MonRobot01', 'MonWarsBBR', 'CAhero01',
        )
        # Need >= 32 maps to trigger full theme header interleaving in Table238.
        maps = list(pve_maps) + [f'Village{i:02d}' for i in range(1, 21)]
        for i, name in enumerate(maps):
            self.write_map(name, code=500 + i)
        room, _ = self.configure(maps, 'full-game', fxdynmapinfo=ssd, map_lang='vi')
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        at = 2
        headers = {}
        concrete = {}
        wire_order = []
        for _ in range(struct.unpack_from('<H', table, 0)[0]):
            at += 5
            n0 = struct.unpack_from('<I', table, at)[0]
            s0 = table[at + 4:at + 4 + n0].decode('ascii')
            at += 4 + n0
            n1 = struct.unpack_from('<I', table, at)[0]; at += 4 + n1
            gt = table[at:at + 2]; at += 2
            n2 = struct.unpack_from('<I', table, at)[0]; at += 4 + n2
            n3 = struct.unpack_from('<I', table, at)[0]; at += 4 + n3
            at += 9  # f2 (2) + mid (7)
            code = struct.unpack_from('<H', table, at)[0]
            at += 7  # code (2) + tail (5)
            wire_order.append(s0)
            if code == 0xFFFF:
                headers[gt[1]] = (gt[0], s0)
            else:
                concrete[s0] = gt
        for name in pve_maps:
            _theme, _img, gt, _tail = _infer_family_meta(name)
            self.assertIn(gt[1], hdr_ids, f'missing header id for {name}')
            self.assertIn(name, concrete, f'missing concrete row for {name}')
            self.assertIn(concrete[name][1], headers, f'missing Table238 header for {name}')
            self.assertEqual(headers[concrete[name][1]][0], _THEME_HEADER_GT0[concrete[name][1]])
        # MonWarsBBR must have its own 0x98 folder separate from MonGolem01 (0x6c).
        self.assertEqual(concrete['MonWarsBBR'][1], 0x98)
        self.assertEqual(concrete['MonGolem01'][1], 0x6c)
        # Natural numeric order within MonPen folder.
        pen_seq = [wire_order.index(m) for m in ('MonPen01', 'MonPen02', 'MonPen10', 'MonPen99')]
        self.assertEqual(pen_seq, sorted(pen_seq))
        # MonNoviceTako01 grouped under Monster (0xfe), after Monster01.
        self.assertEqual(concrete['MonNoviceTako01'][1], 0xfe)
        self.assertLess(wire_order.index('Monster01'), wire_order.index('MonNoviceTako01'))

    def test_monster_maps_preserve_kr_f2_img_and_unified_labels(self):
        ssd = Path(__file__).resolve().parents[1] / 'server' / 'map-names' / 'fxdynmapinfo.vi.ssd'
        maps = ['MonPen01', 'MonPen02', 'MonPen03', 'MonPen04', 'MonGolem01', 'MonGolem03', 'MonSeal01', 'MonSeal02']
        for i, name in enumerate(maps):
            self.write_map(name, code=600 + i)
        room, _ = self.configure(maps, 'full-game', fxdynmapinfo=ssd, map_lang='vi')
        table, _, _ = blob(self.read_packet(room['packets']['table']))
        from l10n_949x import decode as decode_label
        at = 2
        parsed = {}
        for _ in range(struct.unpack_from('<H', table, 0)[0]):
            at += 5
            n0 = struct.unpack_from('<I', table, at)[0]
            s0 = table[at + 4:at + 4 + n0].decode('ascii')
            at += 4 + n0
            n1 = struct.unpack_from('<I', table, at)[0]
            s1 = decode_label(table[at + 4:at + 4 + n1])
            at += 4 + n1 + 2
            n2 = struct.unpack_from('<I', table, at)[0]; at += 4 + n2
            n3 = struct.unpack_from('<I', table, at)[0]
            img = table[at + 4:at + 4 + n3].decode('ascii')
            at += 4 + n3
            f2 = table[at:at + 2]
            at += 2 + 7 + 2 + 5
            parsed[s0] = (s1, img, f2)
        # Entry stages have f2 == b'\x00\x01'; sub-stages have f2 == b'\x00\x00' (hidden in picker).
        self.assertEqual(parsed['MonPen01'][2], b'\x00\x01')
        self.assertEqual(parsed['MonPen02'][2], b'\x00\x00')
        self.assertEqual(parsed['MonPen03'][2], b'\x00\x00')
        self.assertEqual(parsed['MonPen04'][2], b'\x00\x01')
        self.assertEqual(parsed['MonGolem03'][2], b'\x00\x00')
        # Stock KR BossStage images must be preserved.
        self.assertEqual(parsed['MonPen01'][1], 'M_P_NormalStage')
        self.assertEqual(parsed['MonPen03'][1], 'M_P_BossStage')
        self.assertEqual(parsed['MonGolem03'][1], 'M_G2_BossStage')
        # Unified Vietnamese names within the 12-byte room limit (zero `..` truncation).
        self.assertEqual(parsed['MonPen01'][0], 'Cánh cụt 1-1')
        self.assertEqual(parsed['MonPen04'][0], 'Cánh cụt 2-1')
        self.assertEqual(parsed['MonSeal01'][0], 'Hải cẩu 1-1')
        self.assertEqual(parsed['MonSeal02'][0], 'H.Cẩu 1-2')



if __name__ == '__main__':
    unittest.main()
