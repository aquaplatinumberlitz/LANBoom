"""Đọc pack KR 00967 và tạo cache dữ liệu phục vụ. Chỉ dùng thư viện chuẩn."""
import argparse
from contextlib import contextmanager, ExitStack
import hashlib
import os
import json
from pathlib import Path
import re
import stat
import struct
import tempfile
import xml.etree.ElementTree as ET

from content_census import decrypt_idx, decrypt_entry, parse_idx, parse_item_attr, parse_bomber_attr, parse_map_group, text
from export_map_profile import FIELDS, decode_map, load_tile_table

# SHA-256 của toàn bộ các cặp pack gốc, theo census và đối chứng CP090.
PACK_SHA256 = {
    'FxMap.idx': '30fd16b63d13a4a474daeeae611cbd2329077fdc6d3c5846cd8d2ed02d490b9b',
    'FxMap.idd': '9ce6da28ec24901ee489bdffd024eaf93314e1194fe735bb97e1d2bdd2dd7222',
    'FxContents.idx': '56ded9cd49079a528abed3b9d9fa7182a1ddb2b63648a835c22134850af52886',
    'FxContents.idd': '1ea0b3eb8b96381cda23f41e9714f5b1ec32bbc3a36b6c5ca138a2075ce661dd',
    'fx.idx': 'bcf921cc1be51f1cbda081fa0077ea02cdb94a591c714253a3230b4447dc1ae5',
    'fx.idd': '4465e5250bb72c0b4bdebb5e65b769c9ec44153676b76cc91415561eddc02767',
}
G1 = ('Forest07', 'Patrit14', 'Village10', 'Camp08', 'Tomb12', 'Factory07')
# CP382: hai người, floor trống và tắt terrain cho phép thử. Không tự mở rộng họ map.
F1 = ('Camp01', 'Cemetery01', 'Cookie01', 'Desert00', 'Factory07', 'Forest02', 'Ice00',
      'Island01', 'Kfg02', 'Mine00', 'Ocean00', 'Patrit01', 'Tomb01', 'Village00', 'Xmas01')
MAPS = tuple(dict.fromkeys((*G1, *F1, 'ExVillage01')))
_FULL_GAME_F1A_MAPS = (
    'Forest07', 'Patrit14', 'Village10', 'Camp08', 'Tomb12', 'Factory07',
    'BSSmallCamp08', 'BSSmallPatrit14', 'BSSmallVillage10',
    'CaJJ_CAPong01', 'CaJJ_CAPong02', 'CaJJ_CAPong03', 'CaJJ_CAPong04', 'CaJJ_CAPong05',
    'CaJJ_Camp08', 'CaJJ_Clover01', 'CaJJ_Clover02', 'CaJJ_Clover03', 'CaJJ_Clover04', 'CaJJ_Clover05',
    'CaJJ_Factory07', 'CaJJ_Forest07', 'CaJJ_Ocean24', 'CaJJ_Patrit14',
    'CaJJ_RetroCamp08', 'CaJJ_RetroFactory07', 'CaJJ_RetroForest07', 'CaJJ_RetroPatrit14', 'CaJJ_RetroVillage10',
    'CaJJ_Tomb12', 'CaJJ_Village10',
    'Camp01', 'Camp02', 'Camp04', 'Camp05', 'Camp07', 'Camp12', 'Camp13', 'Camp14', 'Camp15', 'Camp16', 'Camp17', 'Camp18',
    'Cemetery01', 'Cemetery02', 'Cemetery04', 'Cemetery05', 'Cemetery19', 'Cemetery20', 'Cemetery21',
    'Cookie01', 'Cookie02', 'Cookie03', 'Cookie04', 'Cookie05', 'Cookie06', 'Cookie07',
    'Desert00', 'Desert03', 'Desert04', 'Desert05', 'Desert06', 'Desert07', 'Desert14',
    'EventCamp00', 'EventFactory00', 'EventForest00', 'EventOcean00', 'EventPatrit00',
    'ExBula01', 'ExBula02', 'ExCamp01', 'ExCamp02', 'ExFactory01', 'ExFactory02', 'ExForest01',
    'ExPatrit01', 'ExPatrit02', 'ExTomb01', 'ExTomb02', 'ExVillage01', 'ExVillage02',
    'Factory00', 'Factory10', 'Factory11', 'Factory19', 'Factory22', 'Factory23',
    'Fm_CAPong01', 'Fm_CAPong02', 'Fm_CAPong03', 'Fm_Camp08', 'Fm_Patrit14', 'Fm_Tomb22', 'Fm_Village10',
    'Forest02', 'Forest12', 'Forest14', 'Forest18', 'Forest20', 'Forest22', 'Forest23', 'Forest24', 'Forest25', 'Forest26', 'Forest27',
    'Ice00', 'Ice01', 'Ice06', 'Ice07', 'Ice14', 'Ice15', 'Ice16',
    'Island01', 'Island02', 'Island03', 'Island04', 'Island05', 'Island06', 'Island07', 'Island08',
    'Island09', 'Island10', 'Island11', 'Island12', 'Island13', 'Island14', 'Island15',
    'Kfg02', 'Kfg03', 'Kfg04',
    'LJ_Camp08', 'LJ_Factory07', 'LJ_Forest07', 'LJ_Patrit14', 'LJ_Tomb12', 'LJ_Village10',
    'Mine00', 'Mine01', 'Mine02', 'Mine05', 'Mine06', 'Mine21', 'Mine22',
    'NL_Camp08', 'NL_Factory07', 'NL_Forest07', 'NL_Patrit14', 'NL_Tomb12', 'NL_Village10',
    'NXCL_Camp08', 'NXCL_Cookie02', 'NXCL_Desert00', 'NXCL_Factory07', 'NXCL_Forest07',
    'NXCL_Ice13', 'NXCL_Mine01', 'NXCL_Ocean02', 'NXCL_Patrit14', 'NXCL_Tomb12', 'NXCL_Village10',
    'NoviceFactory07', 'NoviceForest07', 'NoviceMine21', 'NovicePatrit14', 'NoviceVillage10',
    'Ocean00', 'Ocean01', 'Ocean02', 'Ocean04', 'Ocean08', 'Ocean24', 'Ocean26',
    'Patrit01', 'Patrit17', 'Patrit18', 'Patrit21', 'Patrit22', 'Patrit23', 'Patrit24',
    'Tomb01', 'Tomb07', 'Tomb20', 'Tomb22',
    'Village00', 'Village05', 'Village06', 'Village16', 'Village17',
    'WL_Camp08', 'WL_Patrit14', 'WL_Tomb12', 'WinningStreak_Patrit14',
    'Xmas01', 'Xmas03', 'Xmas06', 'Xmas09', 'Xmas10', 'Xmas11', 'Xmas12', 'Xmas13', 'Xmas14',
    'Xmas15', 'Xmas16', 'Xmas17', 'Xmas18', 'Xmas19',
    'forest21', 'kfg01', 'kfg07', 'kfg11', 'mine23', 'patrit19',
)
_FULL_GAME_F1E_MAPS = (
    'Aqua01', 'Aqua02', 'Aqua03', 'Aqua04', 'Aqua05', 'Aqua06', 'Aqua07', 'Aqua08', 'Aqua09',
    'BSBigCamp08', 'BSBigPatrit14', 'BSBigVillage10',
    'CaJJ_Space02', 'CaJJ_Space08',
    'CaJJ_Wriggle01', 'CaJJ_Wriggle02', 'CaJJ_Wriggle03', 'CaJJ_Wriggle04', 'CaJJ_Wriggle05', 'CaJJ_Wriggle06', 'CaJJ_Wriggle07',
    'Fm_Coloring03', 'Fm_RescueET01', 'Fm_RescueET02', 'Fm_RescueET03', 'Fm_Space01', 'Fm_Space02', 'Fm_Wriggle02', 'Fm_Wriggle04',
    'LovelyRoom01', 'LovelyRoom02', 'LovelyRoom03', 'LovelyRoom04', 'LovelyRoom05',
    'LovelyRoom06', 'LovelyRoom07', 'LovelyRoom08', 'LovelyRoom09', 'LovelyRoom10',
    'NXCL_Aqua01', 'NXCL_PangLand15',
    'PangLand00', 'PangLand02', 'PangLand03', 'PangLand04', 'PangLand06', 'PangLand07',
    'PangLand11', 'PangLand12', 'PangLand15', 'PangLand16', 'Pangland14',
    'RetroCampN01', 'RetroCampN02', 'RetroCampN03', 'RetroCampN04', 'RetroCampN05', 'RetroCampN06',
    'RetroFactoryN01', 'RetroFactoryN02', 'RetroFactoryN03', 'RetroFactoryN04', 'RetroFactoryN05', 'RetroFactoryN06',
    'RetroForestN01', 'RetroForestN02', 'RetroForestN03', 'RetroForestN04', 'RetroForestN05', 'RetroForestN06',
    'RetroPatritN01', 'RetroPatritN02', 'RetroPatritN03', 'RetroPatritN04', 'RetroPatritN05', 'RetroPatritN06',
    'RetroVillageN01', 'RetroVillageN02', 'RetroVillageN03', 'RetroVillageN04', 'RetroVillageN05', 'RetroVillageN06',
    'RetroWriggleN01', 'RetroWriggleN02', 'RetroWriggleN03', 'RetroWriggleN04', 'RetroWriggleN05',
    'Space01', 'Space02', 'Space03', 'Space04', 'Space05', 'Space06', 'Space07', 'Space08', 'WL_Space08',
)
_FULL_GAME_F2_SPECS = {
    'PopcadeB01': ('PopcadeB', 1001, True, '2a34de1c59164552a8619dda598ebdf037395bf132e2e9c3b9286e90c71ce614'),
    'Coloring01': ('Coloring', 1001, True, '75b031bba97293686a32f56c238d5a2f26ec6fd4503dccc6e08a5768e7d55610'),
    'PopcadeC01': ('PopcadeC', 1001, True, '96d87cd234f76a9b3f1f044d6b76da53012613157fbc9555dfa120b63232412d'),
    'RescueET01': ('RescueET', 1001, True, '7b6e2719fc177f8f2bef9187aed57eab4e7a8ba0c3d238bc761f7d45fe1b2911'),
    'SnowyFields07': ('SnowyFields', 1001, True, '3e647a0e64450abd51899d1e1212e699b5edc10abc374723d6d4434783c40cc9'),
    'Wriggle01': ('Wriggle', 1000, True, 'f29850d43fafe995500b7a275fe16a6a205da0c01dbfc63d17e039b6f7d9f045'),
    'Zzolman01': ('Zzolman', 1000, True, '61bb1bd0f07fb84bb4fc364533590836e5169ee3d3035108b14ae9c91d8890f6'),
    'Baseball03': ('Baseball', 1001, True, '7e5eaa264ac6dabd50e7dbf6cd07912cfcf7e3f258e436266676180cc6c6d698'),
    'Clover01': ('Clover', 1000, True, 'b403e2958f6ac9f50d25e472517732ae82cbc824d7033c607d5bb04ab3f2fe69'),
    'Gumiho01': ('Gumiho', 1001, True, 'e603592a5e69e24f776bc86109b6d59b1eb79e4f80bd54b126de8c53313cc88f'),
    'Hamster01': ('Hamster', 1001, True, '28f59b412d78b40f2d11303545341f6bce4bc1a4bc8edfdd47fc8b36316a31c5'),
    'Rabbit01': ('Rabbit', 1000, True, '6df78a9a004d8db78cca82898103732284c68945795c6179a2c98e0326d2c69c'),
    'SnowyFields01': ('SnowyFields', 1001, True, '8bb3d3cba22f97ff103c3251ae3e480ef4afe684d608fa315c5d65287fd80e19'),
    'Zombie04': ('Zombie', 1001, True, '246208afe1953b6b1fb1db95d8a495eef32be31bf477c2fc970f9ad1ea4deed7'),
    'CAPong01': ('CAPong', 1001, False, '1049a24a210c791c133a630c76de773d22021a1495363a9dbe0620318f41aea5'),
    'Bula00': ('Bula', 1000, False, '5ab50595e51bdb83f77b7c9650ec25271ab5ae34489fe6eb08b03bf2cfbb565f'),
    'SuperFighter16': ('SuperFighter', 1001, False, '45bbc9281f46095c907247a33efba058d18d15b4d33c0b4d0a4dfc77ed63baa1'),
}
_FULL_GAME_F3_SPECS = {
    'CAhero01': ('CAhero', 1001, True, '31e6d216d3993c32b8fed49ec505f6ccc90e8cc010f138d0bf27a03173020c3d'),
    'MonGolem01': ('MonGolem', 1001, True, 'be72c056c40869523fe8d630474ce84c2da410bf32a24d7320907aeed211d8c8'),
    'MonPen01': ('MonPen', 1000, True, '5c9a7f3b43239b88e33cc0a15012b213afd520f7e702b145cfa2b09f6718a2fa'),
    'MonSeal01': ('MonSeal', 1000, True, 'ca5ebd1cbecb2c114f15b73edb636e81237696788cd9700f48c6fe26a0162427'),
    'MonSnowBear07': ('MonSnowBear', 1001, True, '23b2ca6b6f637dee4390f9e310f37c950f968e450044694df0d22b6132ad8077'),
    'MonTurtle01': ('MonTurtle', 1000, True, '6f6ed87d7aed9845fec4b229af4ccdebfda806d01800b5ae243cdd239b9b481f'),
    'MonWarsBBR': ('MonWarsBBR', 1001, True, '879a90d16ec247b199676582c7c08b3feae14f509baa41de412474d540ce3d95'),
    'Fm_MonGolem01': ('Fm_MonGolem01', 1001, True, 'be72c056c40869523fe8d630474ce84c2da410bf32a24d7320907aeed211d8c8'),
    'Fm_MonGolem02': ('Fm_MonGolem02', 1000, True, 'd531462d0d110221ecd0fa6a3c9c8de4064535dadd9499682ef948f8a67ed1d9'),
    'Fm_MonGolem03': ('Fm_MonGolem03', 1000, True, 'ee2d9af383beeef55d8fa558e8c11f278b178c43d6a46f43de5fdabc11eddeb6'),
    'Fm_MonTurtle01': ('Fm_MonTurtle01', 1000, True, '6f6ed87d7aed9845fec4b229af4ccdebfda806d01800b5ae243cdd239b9b481f'),
    'Fm_MonTurtle02': ('Fm_MonTurtle02', 1000, True, 'c971a8770fc9e9eeba3a87fcfc8f739ffa813e885e939935dcac6349bf526177'),
    'Fm_MonTurtle03': ('Fm_MonTurtle03', 1000, True, '052196c5185b405289817a4180aa1b1894e0b808c61703c88375122ce640a246'),
    'MonGolem02': ('MonGolem02', 1000, True, 'd531462d0d110221ecd0fa6a3c9c8de4064535dadd9499682ef948f8a67ed1d9'),
    'MonGolem03': ('MonGolem03', 1000, True, 'ee2d9af383beeef55d8fa558e8c11f278b178c43d6a46f43de5fdabc11eddeb6'),
    'MonGolem04': ('MonGolem04', 1000, True, '8d4517b1c99797c0edbec67b195f51dd8dd2eede7d08b636ca60483a655d3e7d'),
    'MonGolem05': ('MonGolem05', 1000, True, 'd25654072d485222db3154a4297f4ed1082b435e9e87c1819f4abfde63c1a2e8'),
    'MonGolem06': ('MonGolem06', 1000, True, '3ce54547e2b919a46a0e7fe6ab3c2667eecee15aa862696bbf2ec4e2db925026'),
    'MonGolem07': ('MonGolem07', 1000, True, '451615c95d4a65f14ac17ee0ff398daf469ac2467163e943b987824769fc7269'),
    'MonGolem08': ('MonGolem08', 1000, True, 'b8c3786bccee4cadbfe73a5606c21437014ecfacd4b2690d770a126393d23c35'),
    'MonGolem09': ('MonGolem09', 1001, True, 'd357e882b9cc87c3255de8f5382ad96df434498aad09b62a40e50c268cf44953'),
    'MonGolem10': ('MonGolem10', 1000, True, '3ece9bb9cb9fee104e4764f145428c30530cc8c0e0c482713b0e4b9507adf9ae'),
    'MonGolem11': ('MonGolem11', 1000, True, '01773cfcb1b6cf8da98e44d7616a9a214e0cef313493a9388ff7f0f7b3363a15'),
    'MonGolem12': ('MonGolem12', 1000, True, 'e30b14c28df7fdf3d338ea40cba9597f98fe76d14de539825724d42f944c470e'),
    'MonGolem13': ('MonGolem13', 1000, True, '680eecc72d99ac3448809e449e821000459b5e30aa962be8ec5de867248ecceb'),
    'MonGolem14': ('MonGolem14', 1000, True, 'b601fa5d2c274a5b0c21a383638195dd7dbbd72c1f1097a9661ed15355812b39'),
    'MonGolem15': ('MonGolem15', 1000, True, 'e87471961012eae377ecf95062fed9d4be9e229fa0a95a519ce32020d1ece2a2'),
    'MonGolem16': ('MonGolem16', 1000, True, 'f208ba24fdebd9051cee12f5e0420355664899edf345fb9521139886dd3a612f'),
    'MonGolem17': ('MonGolem17', 1000, True, '5d46c006a989f6e45354a393ee4edaac623074a5f7aef9e6f3f5d43678aa0cf5'),
    'MonGolem18': ('MonGolem18', 1000, True, '848a3e1e9d5f25f3a1bc68c1750a296a277b0dd52742ac44705249c7bc348795'),
    'MonGolem19': ('MonGolem19', 1000, True, '7c2f047c5e142ea69d83d987728a2cc5c2ea0c7c4d70767608fb99fe5f26abab'),
    'MonGolem20': ('MonGolem20', 1000, True, 'be27bf3374e55ef82a2112b51bb9656e8044860c9c24b1031c6963fc6888f828'),
    'MonGolem21': ('MonGolem21', 1000, True, '30a93b6ad12e190d3e531d2840df8e3d1be73d55bd2c2d67d3e674f050adc4b8'),
    'MonGolem22': ('MonGolem22', 1000, True, 'e88922665204a9bb79aefee1f214c521a9dfd843174c8eae3a7387443d6d78cc'),
    'MonGolem23': ('MonGolem23', 1000, True, '8cbacd84ed61d1cebf8b11d6d2b64da63e95b5b03aedf10bcb3ef8b0c0c8a5e0'),
    'MonGolem24': ('MonGolem24', 1000, True, '39ba20ac9f60ea7d49f877ffd90c2fb5a87a42f2f6aab366a06d4244d19ad41a'),
    'MonGolem25': ('MonGolem25', 1001, True, '7a4451d5ea9d1f414d1d204fdcb27e9122195b191f33bd26fdfc08ddc43a3e9e'),
    'MonGolem26': ('MonGolem26', 1001, True, 'ea05bde2d5700d9afce1baa41c1bc0212c4e7503999aad98e8affa222689d0b7'),
    'MonGolem27': ('MonGolem27', 1001, True, 'a7af9ccf95fc5c12094688f643ad52c429f37b26ac35c089ed5dcbc83f36ab0d'),
    'MonNoviceGolem01': ('MonNoviceGolem01', 1001, True, '0f5c8349cc378e13670a2cf5998ad11254e375c368f71d2d5fe6fb7d83e2e988'),
    'MonNoviceGolem02': ('MonNoviceGolem02', 1001, True, 'f79ff329341d69a84df47106e99ec307eca61be3cba0d9e0c3bdf14c7f879a9b'),
    'MonNoviceTako01': ('MonNoviceTako01', 1001, True, '685cf7f7ff88af1a34439f082b8070c98cc5354d376a7a2c320ba7c503e1b3a9'),
    'MonNoviceTako02': ('MonNoviceTako02', 1001, True, '5a0b4f02470b0b58f29d891feff610f72f4322bbd79b6c2471c0a3198c0ea3a8'),
    'MonNoviceTurtle01': ('MonNoviceTurtle01', 1001, True, 'c00f62b926589d7d98527a60b070ca887028b1a2aa42563e47ead5e0a1527dad'),
    'MonNoviceTurtle02': ('MonNoviceTurtle02', 1001, True, '37b108be518daf2a97f33cc3df075735687ae0093137420aedc4e1752cc2eff1'),
    'MonPen02': ('MonPen02', 1000, True, '70a7ad55b9be331bd5a13441eb5b6f74dd302f04c59b48e06b4cb52a9e5b46dd'),
    'MonPen03': ('MonPen03', 1000, True, '084246cbfd5ce31b2aa378a83ac3f43099dcac82f1bf7f9cd72c46f12e57296b'),
    'MonPen04': ('MonPen04', 1000, True, '3dac2db98b5553b16a62bcb3bfce54f22c3028ecb24f318e9b14ce809ee4e01f'),
    'MonPen05': ('MonPen05', 1000, True, '89db8d48a4b926d22fa45f4bb9125cb62f5fbe5f7c8488a0fe63a5795fae84ba'),
    'MonPen06': ('MonPen06', 1000, True, 'b03503658dd58d9dddea8867e40271c9d3060c12c984e93296a82a407bf0ac37'),
    'MonPen07': ('MonPen07', 1000, True, 'fc2ce3e73a84676ec720c5a24811f46150eb7de2332dfd9e875fb13d77ce1f31'),
    'MonPen08': ('MonPen08', 1000, True, '1ec5ce6bc34dccd417760b845ee8853d8c22eb30581aad04ff9dd9b40062cefc'),
    'MonPen09': ('MonPen09', 1000, True, '67ea83a116dd6a1c8b86f97663f3e46ece468cf7166990b0009c7426ebf6f071'),
    'MonPen10': ('MonPen10', 1000, True, 'c8dc50b7332d229402bb34f3cab81a9d231261d3d978e8153fa17a5209341619'),
    'MonPen11': ('MonPen11', 1000, True, 'b5cb2e2c3c80ea578d7fee5ebe6b5c143267f8816dc333bd7e3f4e9ba04a0708'),
    'MonPen12': ('MonPen12', 1000, True, '0bdaf358aeaea7fffe0c1cbb4a0c07ebdc7eedf0e7cb839a0d400444af9ab2c2'),
    'MonPen13': ('MonPen13', 1000, True, 'cf0957bd0f9fbaf3e8ff13f215896d7b61d69e6bd4955d59b6acd6bf22515751'),
    'MonPen14': ('MonPen14', 1000, True, '9028b83d24485fb4b506d27231d4b09efb8dc912f87a0bdf79bd337896ec7f3f'),
    'MonPen15': ('MonPen15', 1000, True, '611cd55deec5f97f7cc8b272fc791268a87df7b20eaacc1177f08ec452796f0a'),
    'MonPen16': ('MonPen16', 1000, True, '78302ca1469a8ae79ce3b4a9496c8bfa9295ffcb0cf17967076a0605dd75e8df'),
    'MonPen17': ('MonPen17', 1000, True, 'a7b34dfd43e41b4d5d21b2a8f98da1b3606cdaa45cdcaa145e5e8b08e4fb7596'),
    'MonPen18': ('MonPen18', 1000, True, '1a1cb5372e1674f725c05708373823b737ab669ccb87e6878c8cdb34051403fb'),
    'MonPen19': ('MonPen19', 1000, True, 'e0d0c42455b8f950b56bef356a31eee48b76ce6561d6596df08b2985b916589e'),
    'MonPen20': ('MonPen20', 1000, True, 'c9f3fc515db81e79a6de74c86c5096f5b8f27a0f83d218eed4e8ebe45b2cd0b8'),
    'MonPen21': ('MonPen21', 1000, True, '5bfa450d4bf637f09e1845ac1f09c59a78a06abd4bd01c9609da6172526d2eb6'),
    'MonPen22': ('MonPen22', 1000, True, '63f5f0442065612bbbdcd68bdd1044409709c269e7906512e1193af9976605b0'),
    'MonPen23': ('MonPen23', 1000, True, 'a5c121ee220f49a316ebc5f0bad6ccc4450e5c7b0deab23e57bf5145dff764cd'),
    'MonPen24': ('MonPen24', 1000, True, '679b58c48982ca563b7dd88166cc1da36f70c9d6755afd0338f92d1bc239ff6c'),
    'MonPen25': ('MonPen25', 1000, True, '119b81625f3c0e6a835aa982ac7685835f20ebd595f24a80b7a1f3efced8fc9a'),
    'MonPen26': ('MonPen26', 1000, True, '32abba0342accf7f0e8a56df2302a0b70a054660fd961d301e9eca3ded1493fd'),
    'MonPen27': ('MonPen27', 1000, True, '6d366a55c92528b30534c3caef0cb55b473849027b5fac599267cb36b55b583a'),
    'MonPen28': ('MonPen28', 1000, True, '7f39d53df7eb4eebb056d29c57aede0d0ff8f40b6c3fdb4021f8cb754dfd9075'),
    'MonPen29': ('MonPen29', 1000, True, 'cd0f01cadbc1b88d1097247716edf333fae5868107e4673ed4f6fd3d4dee9fcb'),
    'MonPen30': ('MonPen30', 1000, True, '1edb712f21eb97d974d174d44fdcaf3791c9966e22ff797757ab94b8a65199be'),
    'MonPen96': ('MonPen96', 1001, True, 'af19c8bd0ac559fdd25d4f201d7e676542031f8baa183906ab117a3414fc23d6'),
    'MonPen97': ('MonPen97', 1001, True, '1b04165151869273d01ca5ee81e31b0d3ea9de9f83514ea8f1aadabf12ddf08d'),
    'MonPen98': ('MonPen98', 1001, True, '418d49d36b5c22c81ab9fe789c479d290863b8088ab57073c255d528ba7ad549'),
    'MonPen99': ('MonPen99', 1001, True, 'bf3a5e8524f55ee4e4a9210a25e8d547f3aec281aef6cb0829e096a8391d9949'),
    'MonRobot01': ('MonRobot01', 1000, True, '7d48e128240d8ad19805c9aa7c96042c15c59a445108a462b95eb0635380bae8'),
    'MonRobot02': ('MonRobot02', 1000, True, '42d6ebbcc8c0b287cfc8727c6d00c45ce5d0b63950459ed6112aa31ffd83dc36'),
    'MonRobot03': ('MonRobot03', 1000, True, '21183d29e76253d6a259d6acdf7bddbd39b6d7ca01105627d691268fb7084e55'),
    'MonRobot04': ('MonRobot04', 1000, True, 'd879a9e8a4af41248789eb181e694cf4a24ec6f5c887c4eb5cf9b7fbec146272'),
    'MonRobot05': ('MonRobot05', 1000, True, '0f80686fa68c694cffe24ad0d317ccf00b008ac4a384db2a024060a6e43446be'),
    'MonRobot06': ('MonRobot06', 1000, True, 'cdb71de30152871141bc93cf6fd7ccd2e6616148b3ab41d89732e3a2b65094ba'),
    'MonRobot07': ('MonRobot07', 1000, True, '59f57ee9e3c213009caf4622a8a061634fda2ebc344429c596343abdfef7d64e'),
    'MonRobot08': ('MonRobot08', 1000, True, '206c7aa163eb402ad4822b08741b7dbe578440fcecd8c82d20618e7cfd016ca9'),
    'MonRobot09': ('MonRobot09', 1001, True, 'd2baddd29b0c51e9a443bc89a2eadf9876b8e1d37fa1f33a9948ba34919dddb1'),
    'MonRobot10': ('MonRobot10', 1000, True, '286708c32aede08a40ecbaa9794e942f1b4b738e0ce7176841df22341e314459'),
    'MonRobot11': ('MonRobot11', 1000, True, '7ae98787afa5a9753380e5ab78faca88b210e4cdd63728ef42f225993e6824f8'),
    'MonRobot12': ('MonRobot12', 1000, True, '33dbd92a1e366b872f6359bc23c72729a7a15744d41db62e9f91a4ceff672d97'),
    'MonRobot13': ('MonRobot13', 1000, True, 'a9016680cadf00ed8d1979190459023d3aeb228a6d8da9ac001e848d26e68214'),
    'MonRobot14': ('MonRobot14', 1000, True, 'b359e10ee3bc443139f0c101b303bba388e733a9c1c368133b3872364ebcd4c0'),
    'MonRobot15': ('MonRobot15', 1000, True, '300db884ac0e3f77944d55212444409a82eec0afb05d63d14b399954bf94772a'),
    'MonRobot16': ('MonRobot16', 1000, True, '872c3d120b1ac97f4b228b731465d65c2ad9f50f2dfae0bc7a30049a9d074346'),
    'MonRobot17': ('MonRobot17', 1000, True, 'a88b97b6e99127a5f90f253e6700e9f57dd46edbc146cb9ee11fd66efa12c69c'),
    'MonRobot18': ('MonRobot18', 1000, True, 'ae56cbd710498fd71f21d093449cc51851f55bb408c3a509ec3357d8ae0e2c93'),
    'MonSeal02': ('MonSeal02', 1000, True, '43dea98e154084b21cc8ce4aa3b8be051f3a1ff8b0ba8fdfafc22c24df46983f'),
    'MonSeal03': ('MonSeal03', 1000, True, 'e535b039aa4b3b57a9fef5ab81e293bd221553d471048412d275dd7ae91b8f75'),
    'MonSeal04': ('MonSeal04', 1000, True, '2d5eef20ad5803d198156eb0392927537d23b2b9dac09091c992bc01306a8f50'),
    'MonSeal05': ('MonSeal05', 1000, True, '570766c75f829167ae433d3dbf02c7b8edaaa7f9cc22d543e2927d13925e880a'),
    'MonSeal06': ('MonSeal06', 1000, True, '31ca6a04f7859c8947ca07e7625064abd5baad32d054582ba786f12a69eceb61'),
    'MonSeal07': ('MonSeal07', 1000, True, 'cb31ac1c7ab1d26ceab27b13d7d9eada5c4b9a3ddebc7e9baf34a626e1d78ace'),
    'MonSeal08': ('MonSeal08', 1000, True, '9b1c17f3ef5ecefce214c946250c327736db358e2b894e5cb9058993e51e9e78'),
    'MonSeal09': ('MonSeal09', 1000, True, '2bdb0d31dc07211bd9c68a68ffade583e359a46f71ed3ecfdfeca311ae62187e'),
    'MonSeal10': ('MonSeal10', 1000, True, 'e568f3b02e1a6a036c159a5f256073f9baa467082d5364612cf95ba8dddf9405'),
    'MonSeal11': ('MonSeal11', 1000, True, '979ac166b8fa478ee270daab4dbda2446eca6923c6638be82467bf3862fbebe4'),
    'MonSeal12': ('MonSeal12', 1000, True, '90e55b60a783a22a7292a14acffef1c68570a70ff6455bc00840bdcd2cf14f77'),
    'MonSeal13': ('MonSeal13', 1000, True, '707b81bd992da973ea9b4a2bb0a91a45d0f40db1668aeccfc0213967fc26f02b'),
    'MonSeal14': ('MonSeal14', 1000, True, '5c85550fe54c41c78abeba903fcb9595ac4ab55c3a136ede7018fa2253daffb5'),
    'MonSeal15': ('MonSeal15', 1000, True, '25004235bf0d9772064beebce6441f81a8d0e3d5a238423605076b321c4ce288'),
    'MonSeal16': ('MonSeal16', 1000, True, '364340673c925a2b285a828d8865cc6b0e095e3d7476d6e86c7c67a7d0008581'),
    'MonSeal17': ('MonSeal17', 1000, True, 'cbbcbb0a8366f7d5b451552125ff0ecabaf9fcbde0c1c86b8dc8db3f2d312e44'),
    'MonSeal18': ('MonSeal18', 1000, True, 'e0801a175afb2a1b4cb3bb633a5361dfbdbd8d8a6fd1d2fd873c52724afc32f1'),
    'MonSeal19': ('MonSeal19', 1000, True, '11c4f8a09d79c4b5303f8d93f646ed32af2702cb7a2b9e01d6be197f1959c7b6'),
    'MonSeal20': ('MonSeal20', 1000, True, '9129a5ec5faa56b575690ccc5fd0e9fa3a803eb146b77800068e94f688bf20a7'),
    'MonSeal21': ('MonSeal21', 1001, True, 'aae57e0f3ac928c595fe4798c6d72fe69f715811e34e785fd5a505e385f81099'),
    'MonSeal22': ('MonSeal22', 1000, True, '175e1014a39087efe1d4ee363788688b3968df143a211053f544433ca5db3949'),
    'MonSeal23': ('MonSeal23', 1000, True, '0a14307dd83c5e1221f8af1221937627fa393d8f48e6039abe4ec5edff1dee02'),
    'MonSeal24': ('MonSeal24', 1000, True, 'e72e17a17ddcd37bf57b156be3a55f49f4397761f1b839b901b66d3fdf78b3cc'),
    'MonSeal25': ('MonSeal25', 1000, True, '51d85b5645086e5f43aa9864bcc4738d13992b34732a61bcb2b1ec009ff7ed4c'),
    'MonSeal26': ('MonSeal26', 1000, True, '2c35f91ff4298df0ba8cfa4efda0376546fa55a110d23ddc0c1132b06d578e3c'),
    'MonSeal27': ('MonSeal27', 1000, True, '09ee6b053ea2a834e9a1007a46a7cd3061a7734f17c3e7fea6281cd5f6adbbf5'),
    'MonSeal28': ('MonSeal28', 1001, True, 'a0d3e11366efa22e144e5750f038d13a3adae3500abb493c5290d0e2fd0f0dcd'),
    'MonSeal29': ('MonSeal29', 1001, True, '74a648cda06f7b6bf854ed873ccec334e7660abf3f1c8aacd3fe8984f2b1ad4f'),
    'MonSeal30': ('MonSeal30', 1001, True, 'c1e5384f08db8d577bd46c0f55ec41ffbe3bd8c62418cc95e76f58b992094a43'),
    'MonSeal96': ('MonSeal96', 1000, True, '78796c768708d5f991630161a827c445f3bb259a01a6d9c2f8c9516746fa8dae'),
    'MonSeal97': ('MonSeal97', 1000, True, 'e683a6bf9db911c70b0e2f313a2124b71ed467cc308a5d510beb45875fb7cf3c'),
    'MonSeal98': ('MonSeal98', 1000, True, '9513f90fb20591f8b5f26c27aa4fba197c2a5569b13efb67fd395102adb40528'),
    'MonSeal99': ('MonSeal99', 1000, True, '2f441116ed9244276e05298be94c7bf6505347ad625cd8dc719d6818fcb45e56'),
    'MonSnowBear23': ('MonSnowBear23', 1001, True, '209eb93543cb3fb4cb325c597416b9d479c9bdc1a28d75064c3ca7ee00671cb4'),
    'MonTurtle02': ('MonTurtle02', 1000, True, 'c971a8770fc9e9eeba3a87fcfc8f739ffa813e885e939935dcac6349bf526177'),
    'MonTurtle03': ('MonTurtle03', 1000, True, '052196c5185b405289817a4180aa1b1894e0b808c61703c88375122ce640a246'),
    'MonTurtle04': ('MonTurtle04', 1000, True, '0a7feb41c9a7169d07ed2e05737a01afaf0b73bcac0c721b74bc4befeaefbbe5'),
    'MonTurtle05': ('MonTurtle05', 1000, True, 'e938d466efaedc34709665907a6126daf295c35461b452ff4c5d1a95c8827bdc'),
    'MonTurtle06': ('MonTurtle06', 1000, True, 'acf0daa1c1fd503b75509c90bcaf3bed3e30f3dc3dc0ab36f7551ab0be9ac2cd'),
    'MonTurtle07': ('MonTurtle07', 1000, True, 'afa0390afbfefc4f3d3ce66f01c3168c97885ae3669b6793f5814cc844def928'),
    'MonTurtle08': ('MonTurtle08', 1000, True, '1af092877f510aaee0b9fcf46bd9dc80e651dc6d64e8bf85605a1ff7cb62c1d4'),
    'MonTurtle09': ('MonTurtle09', 1000, True, '1398483a0525ff16cd6041ab8e7064055a3dc29cc113482574d13fd3145ec1c6'),
    'MonTurtle10': ('MonTurtle10', 1000, True, 'f686a73fbd80efd99f95f53c1a65d5ac79b50b5e58f10b7ccca6a6fd11b1cf29'),
    'MonTurtle11': ('MonTurtle11', 1000, True, '0496b8080af5f845a3df94d4822e9bff48135061ff438d6ddc4a8a45330f29f5'),
    'MonTurtle12': ('MonTurtle12', 1000, True, '9cf00dfc2e58ccc3e774da18f1baebc0940f3c235242eb4ef6d61791d97f0645'),
    'MonTurtle13': ('MonTurtle13', 1000, True, '124d6d0525e7aa5c8ab82c81b066991c279daacee049114c1f55598886d46445'),
    'MonTurtle14': ('MonTurtle14', 1000, True, '04e62687d49769ef2cc2b98d0d93f950785f89995b921ddef14d04ee4a67c2f1'),
    'MonTurtle15': ('MonTurtle15', 1000, True, 'a28a08e69771d4cca523ccc9336fe3957b55ca3618ef6a60c1ffeed23a301d54'),
    'MonTurtle16': ('MonTurtle16', 1000, True, 'faa902ca7c362e87f1b9179952c91c577ac42c3ebc12d5795cfb3c5264509083'),
    'MonTurtle17': ('MonTurtle17', 1000, True, 'edeb587db948c9bb43df30ad86432930291d559d6413fc53b2745b4e551874b2'),
    'MonTurtle18': ('MonTurtle18', 1000, True, 'aa37dfaeb863b8217455c048650957dd594bda348d4d6d326c3e894276bd5f4b'),
    'MonTurtle19': ('MonTurtle19', 1000, True, 'c257044cdb1543b4377b41ab306497276e8e280bc54064cfb055293ed952fc8a'),
    'MonTurtle20': ('MonTurtle20', 1000, True, '2225e830703c64ba3601eb94df55d1d89e217bbfed27096e54afd0cdce62cad2'),
    'MonTurtle21': ('MonTurtle21', 1000, True, 'f9d1226bf0e05208e219af46aa010c0dea23dc6f8b672830ee876713c8e1ec4f'),
    'MonTurtle22': ('MonTurtle22', 1000, True, '0cf36c37a47ab2cba2cfd399de648227c9fa1bf101615b877b5f288c328ad010'),
    'MonTurtle23': ('MonTurtle23', 1000, True, '16eda8a340e71b6e9d5ab05543059804558ce475da410e0aaf803f3ad51fb2ec'),
    'MonTurtle24': ('MonTurtle24', 1000, True, '04eb1c4905a8a3434984b5f7842acada14d143d09220a5ba8182ce0cd9d8e400'),
    'MonTurtle25': ('MonTurtle25', 1001, True, '44af709f164c3f6c69d1bbe49104b18d44e614f350e3661429ac82aa10855f02'),
    'MonTurtle26': ('MonTurtle26', 1001, True, 'd057aae0ffb3262e5e3409ee2e3819375c002d7fd9e1957bbf3ef80594acf197'),
    'MonTurtle27': ('MonTurtle27', 1001, True, 'e7a1ba2ddb575a520c8b00f651ab7ec6c8c5c77d3eb9ab16587caa92c9ea5212'),
    'Monster01': ('Monster01', 1000, True, '16c2365e1338fc45ac53b89e2e43551e187c264e712f849f1bfdfcc512e9513b'),
    'Monster02': ('Monster02', 1000, True, 'd1e00fc6b4d24f17e32a8597c05221b6914d379de757be006204840350e3bb8f'),
    'Monster03': ('Monster03', 1000, True, 'c2faf1ab761a51ddad50f77dc768560faf38b921af89c0490edf5bc163f9d068'),
    'Monster04': ('Monster04', 1000, True, '87b2001356263d031325991df9d1cc18152376c1e6be67234820c92114462464'),
    'Monster05': ('Monster05', 1000, True, '5222a4b54f1fc05d92a0171b12a4d3dc676e7eb11351d4702541c4113f2723ed'),
    'Monster06': ('Monster06', 1000, True, '0c189eef111552cfdda6d984fe1b0a8321f8a678e55a7bc17593421dc81ddf75'),
    'Monster07': ('Monster07', 1000, True, 'c82992da8b29ac197898a88d2d25c866ce5371ef7f7326108a3bdff047ae2e25'),
    'Monster08': ('Monster08', 1000, True, '9a0640fdc933032c60f235b73cfaa55e7fdc4f23da857c3ca484b04acd6296de'),
    'Monster09': ('Monster09', 1000, True, 'af9d57d23183a0632fe5a00a93da5cd2a190ee5632609264992d0270d82906b9'),
    'Monster10': ('Monster10', 1000, True, '653412ff46ecdd6bed6d4943decb77ac8407c58c5cc787e039b3e79afc0a10c2'),
    'Monster11': ('Monster11', 1000, True, '2b90445acce050cd39f3bbfe3a79643753f8eedf2041d0c55f8eb9b0631da0ff'),
    'Monster12': ('Monster12', 1000, True, '2c7cc14234464cb195e2f8909af052f58518c02a84c54fa2cb31da58d167c79f'),
    'Monster13': ('Monster13', 1000, True, '953da51f97eef1acffe5ec02933fad9da4f2c5d396112a30c955af69a6527d03'),
    'Monster14': ('Monster14', 1000, True, '19e5b88ff96436357141fb62260d75feabf3ea47e8ea23dc091f174d22922903'),
    'Monster15': ('Monster15', 1000, True, '2ced20aa17eb2395c9f0ba98a2760cb7efbd8ae277bab1bc78d8651511e2065a'),
    'Monster16': ('Monster16', 1000, True, 'ad63dff574c0dc2feb72ec3f31a375beab324350bcdd5691d536fa52e56a2279'),
    'Monster17': ('Monster17', 1000, True, '15c7ab3c7e6ac283e3b8e45c0db0de2d6d81f44cf4182802ca9d7070f45a8376'),
    'Monster18': ('Monster18', 1000, True, 'e06f9299cf7920a4a7df249224bda6dcebe0c6bedf49ed388597692854e862e7'),
    'Monster19': ('Monster19', 1000, True, 'e16c8dab753beec1e7ac7bea217bdbc5ec7f0965cb8459d71b7e51eee50717e1'),
    'Monster20': ('Monster20', 1000, True, '4d73cf8b446d455fb712e9dba4717857ea27c0efda50aa4478a9db3e75b8cfb6'),
    'Monster21': ('Monster21', 1000, True, '64bba667bd5d289794c166831256dd5cd5ca4ecf96cd0528d6610c1c0e22843b'),
    'Monster22': ('Monster22', 1000, True, 'd4037cdaa690c6cc77344460389bc74e81e73b557b7655c82963f26d5fba5900'),
    'Monster23': ('Monster23', 1000, True, 'bb2fe40d1fe439e97fbbaf8595ed0530bdcb2ff4608d8217b1bbb30d0bdcbcc2'),
    'Monster24': ('Monster24', 1000, True, 'f86c80c8851c0dffd9b0833b61e37681bf7fe9c5d74465f21c142ce86001aff1'),
    'Monster25': ('Monster25', 1000, True, '01321467575f83f55e2393bc3ae1374aa36a891d97cf828eb2a84464bf1e3267'),
    'Monster26': ('Monster26', 1000, True, '521ea0c0a891260f818b4cc59e28b2883ccd5b6359cee8b48e84f480e569e324'),
    'Monster27': ('Monster27', 1000, True, '5064eb2c3863726ac440b7dfb07a89118788cf730ad6bd27a7d2fda49b10a8e2'),
    'Monster28': ('Monster28', 1000, True, '26fcfedddb62cf363ac41b5bb9158ac483c5f2cf538ccbab10f292d232eac7e8'),
    'Monster29': ('Monster29', 1000, True, '0fd8e3f82840038a60e9941545144e9fa8c21bd763f0dc5fff352c0e0f9f4451'),
    'Monster30': ('Monster30', 1000, True, '1c55813a218a4b65b0e10c8259b28a9c58d3a0273cf06452bc90d19006dcfb9e'),
    'Monster31': ('Monster31', 1000, True, '6c51d4f91e32dac3f5ca081aaa6f527867fb816af9f846565f1fd1e9a93d806c'),
    'Monster32': ('Monster32', 1000, True, '86d9bc7612c92624dff63e9c50e7b3074410e15adcf46045449fe17cb0e635cd'),
    'Monster33': ('Monster33', 1000, True, 'b683e82ef4d0e66da63029825775f5540754acc4501980cc6f391fa3c5e7fa7a'),
    'Monster34': ('Monster34', 1000, True, 'd620e6fb45011f02447cc20d248508837b65cd27a1ca9ba1205e7b05c259fe05'),
    'Monster35': ('Monster35', 1000, True, '0abf7ec5f902d96cc982b6939d01fc4acffe4458f0f20814bcb380370d935aa0'),
    'Monster36': ('Monster36', 1000, True, 'f5fddff58d56a35b7dcd273afa96c5b88a427ac94b889432aefdb2cf1e9ae16d'),
    'Monster37': ('Monster37', 1000, True, '9ed1e5f94910d1bb72e02989fe84e7a70d3c9f78767a7c3237a72e387580780c'),
    'Monster38': ('Monster38', 1000, True, 'a6e634abd95fcc761ef329d532d79f894609badea5bba868aff016d38d2fda18'),
    'Monster39': ('Monster39', 1000, True, '8f071572a525f35f0010fc6e5aa4b437a6af9e0e1d19cd79191848ae018ca942'),
    'Monster40': ('Monster40', 1000, True, 'e3e620c853c0c18f46c3137ce189c28c78fb1cee93ca1ff458d798204e8c1517'),
    'Monster41': ('Monster41', 1000, True, '6f8729f00be6eb1ce3ad76b82cc86ee507de9d6fe3c6ea089c729d7a6954546a'),
    'Monster42': ('Monster42', 1000, True, '7aff583b72899d0c41ed6c3d3c33c6f4b96f82970a031d2b7eb542eebe1e2fbb'),
    'Monster96': ('Monster96', 1001, True, '3e6f194d4748afa5ef3e44834bb1e6ec67235b09868791b59ef348a0537656ad'),
    'Monster97': ('Monster97', 1001, True, '47e68619ac41790aeb6f1484d66ce8b0734d270149bb513ad2656e4cb7063fac'),
    'Monster98': ('Monster98', 1001, True, '5b6083d6035b1b2771914a5072ce20dfeda78d3172c1a540b6ed68af1683c7da'),
    'Monster99': ('Monster99', 1001, True, 'a007bc17f6cdcf3ac96bc71371552213d73c0edf502cf61e4f90025de8f204fe'),
    'Tutorial01': ('Tutorial', 1000, True, '0339aca5e6d882a2012aad15a36d443156734b909f30f4bf34aec5011b449bd9'),
    'Fm_AIBtlDesert05': ('Fm_AIBtlDesert', 1001, False, 'fd0ee24700768b6a215e2044f1bd0dc610009d70026e949b2ce3eba011996168'),
    'Fm_AIBtlForest24': ('Fm_AIBtlForest', 1000, False, 'db730b2c79f8bf2457a2077dcecf2859313bfa5a6befd6ccde94f0c34f1a3af2'),
    'Fm_AIBtlPatrit14': ('Fm_AIBtlPatrit', 1000, False, 'b76892c6c7bc83b8db60a05b26901ee0c54dbc8328acc4f606fd90a933b9a94f'),
    'Fm_AIBtlTomb22': ('Fm_AIBtlTomb', 1000, False, 'a0ccbf699142cdb56742a0e5430d7062089f27e3a026f87676fc2813de7fdab5'),
    'HiddenCatchTest00': ('HiddenCatchTest', 1001, False, '0137b8a9c2f9902c806aea8c7d145a4693c4872381f8004ead5056875cc3f605'),
    'Hdn_Alche_Aqua': ('Hdn_Alche_Aqua', 1001, True, '25c04fd9dfac3a47fed9669848f7653969307b41cb270d73280ecf7f2cb9b7a0'),
    'Hdn_Alche_Cam': ('Hdn_Alche_Cam', 1001, False, 'c044af989864cf5dc1fb171547db307ebe05eb44ea345f3700681a2140870d60'),
    'Hdn_Alche_Ceme': ('Hdn_Alche_Ceme', 1001, False, '4c6cfeac057026d49a5c4dbb60240150a4e851fd6ce87c6cb32e6af5cb5391a0'),
    'Hdn_Alche_Fac': ('Hdn_Alche_Fac', 1001, False, 'b0fc7c1999994a8858b8d718922dbd89130dcac32c85d0262e8865001aa90fd6'),
    'Hdn_Alche_Rab': ('Hdn_Alche_Rab', 1001, True, 'be816290c9c30be6aa05647e3129d3c2ae32d54b4245748ab20b4d8ab03101f5'),
    'Hdn_Alice01': ('Hdn_Alice', 1001, False, '81db112e1c797ff25a955929141f007983438906b0d7ed9b3cd04971d862966b'),
    'Hdn_BlackLucy07': ('Hdn_BlackLucy', 1001, False, '65f06d48ade9c96f5f1d2236f9b6bf2cf72f0d6ec826455fce6555971e142acf'),
    'Hdn_Caffe01': ('Hdn_Caffe', 1001, False, '04bec5a04385fe58a2e441b94c610770b61785d5b1a8e229ead64ce211ee362d'),
    'Hdn_Camp17': ('Hdn_Camp', 1000, False, '4ec42830a90ed9e73b114da406054b6d36deedab3bdaaec60f37dd7cf5a0ee5f'),
    'Hdn_Clover04': ('Hdn_Clover', 1001, True, '68d991826d3cc45a1deb378ad772603f4a15646b35ccf883928ca5e76ac9c387'),
    'Hdn_DarkCastle01': ('Hdn_DarkCastle', 1001, True, 'b0c78bd2560e8eb7fc849ee78860e2b00458199bbad109f9d462c617147874ae'),
    'Hdn_Factory22': ('Hdn_Factory', 1000, False, 'ca35e3a400c361a057005cfee0f6063e7446ee4838b94a75cacda699e688b349'),
    'Hdn_Ice15': ('Hdn_Ice', 1000, False, 'a68e061abe02b4b4e117440f1e7f8a0fdb3f0a8bc9753b71919086be24565863'),
    'Hdn_Mine01': ('Hdn_Mine', 1000, False, '043d560e5586059ce1188a2946d232adfa87c6e7fc6b71457e3d812fce2ea7d5'),
    'Hdn_Mine02': ('Hdn_Mine', 1000, False, '7334757fa308abd127b4a10f3e7d1553d13403d635940ce4a269e023ee8784ac'),
    'Hdn_Ocean25': ('Hdn_Ocean', 1001, False, '60e50f9cbed59515549ada6f526606222606938839d1b4241aef465ae3d17476'),
    'Hdn_Patrit20': ('Hdn_Patrit', 1001, False, '25d59c051a7f7497d6af1432bbb2dd11d1428ef49fb335712f5309d1940f494d'),
    'Hdn_Patrit23': ('Hdn_Patrit', 1000, False, '481f26626e4e47cb6a4882ea10bc2ce3617d54ab38d18f121b2b66a7a21c6b5c'),
    'Hdn_R_Camp08': ('Hdn_R_Camp', 1001, False, 'f6565c86cd86806b2e5067f16a725d07ffc708b1b5904ffdeeee18f7e50437af'),
    'Hdn_R_Factory07': ('Hdn_R_Factory', 1001, False, '39b2af0eaab7222f186b0a3e0bced08ac346bc728e4519f48407fa5d83c89162'),
    'Hdn_R_Forest07': ('Hdn_R_Forest', 1001, False, 'f5a9808418bafb6b014d57355437764f5764baa01ba2fbfa5c9479892f6f31d5'),
    'Hdn_R_Patrit14': ('Hdn_R_Patrit', 1001, False, 'c13e772e0ed62386c0366d2a567ad231c1c661cae1af8f4dd7baf026437a79fe'),
    'Hdn_R_Village10': ('Hdn_R_Village', 1001, False, 'c6ade4d24abe44e5d2f912e6ffecb2f0374043f799cda6e1fd5f8e292ea5a0e6'),
    'Hdn_Smash01': ('Hdn_Smash', 1001, False, 'f0928232b19acbed28f4ef701cbd78f072676d75cb16811c5a189e9d73b57db7'),
    'Hdn_Square01': ('Hdn_Square', 1001, False, '43ccc250ddfb09eddaa7e2df1a02e2fb4520e14b33f254bdea6dad1aa42e18bf'),
    'Hdn_Tomb02': ('Hdn_Tomb', 1001, False, '7250f88480d5c771396ff9d6f0dd0ebbb4fa9c6e3cf4a6341803f1f22a8129ea'),
    'Hdn_Village09': ('Hdn_Village', 1001, False, 'ba9d67149d71ad09ba2df4e115f4353fc7d8a84ceea02f48c7035cf7045ca3db'),
    'Hdn_Wriggle02': ('Hdn_Wriggle', 1001, True, 'bbb931e6582b3943c6e894c4c82667af3451e753f2ab09f98e8e7b0b2d18110e'),
    'Hidden13': ('Hidden', 1000, True, '4ad382c6c0da77a61f4f5d7727ac1bf123d3bf21fc0b8921c05014a3b53ba6fb'),
    'Hidden14': ('Hidden', 1000, True, '5665efe157a91092a24996deafdfe614ff6128b2055ad7f1996f3e35c90360e8'),
    'Hidden15': ('Hidden', 1000, True, '8c93050719e87c04db748ae4291681bd2046092894ebc389668a16b6868a91a7'),
    'Hidden19': ('Hidden', 1000, True, '56d6b547cb29f58c0bdc63a82c1f9aa35ae7724e5f96d7f1595df672304f4a5c'),
    'Hidden20': ('Hidden', 1000, True, 'e2a2c0dcc47ff5a7f0f9be2f2777f014a2ac77fa90f79923dac70329531a6f45'),
    'Hidden21': ('Hidden', 1000, True, 'a239afc7c17a90fccb7ef516c64efe4bb370e7a32508f8887b45a6862026a4f8'),
}
FULL_GAME_MAPS = (*_FULL_GAME_F1A_MAPS, *_FULL_GAME_F1E_MAPS, *_FULL_GAME_F2_SPECS, *_FULL_GAME_F3_SPECS)
ITEMS = {0: 'Item/ItemBomb', 1: 'Item/ItemFire', 2: 'Item/ItemRoller', 3: 'Item/ItemShoe',
         4: 'Item/ItemPunch', 5: 'Item/ItemMaxPower', 145: 'Item/ItemNiddle'}
# G1 đã đo 582/124/165 cho Kim cố định, giới hạn một Kim mỗi catalog.
# Luồng lộ Kim từ thùng chưa được đo; chỉ các kind 0–5 vào bảng drop F1.
F1_HIDDEN_ITEMS = {name: kind for kind, name in ITEMS.items() if kind != 145}
F1_FIXED_ITEMS = {name: kind for kind, name in ITEMS.items()}
_FULL_GAME_HIDDEN_KINDS = frozenset({
    0, 1, 2, 3, 4, 5, *range(67, 73), 77, 143, 146, *range(148, 153), *range(224, 231),
})
_FULL_GAME_FIXED_KINDS = _FULL_GAME_HIDDEN_KINDS | {145, *range(40, 67), 331}
TERRAIN_SEEDS = dict(zip((*G1, 'ExVillage01'), (
    '6760c3bf47d75cda0273d3ba476c8d0e9a972f582c731606f8c2f4466c76555f',
    '5cda90d6e0b21a910352cddfc55c1c655ab60f8c167f044e967d92cf725e3dc9',
    'b531fb3c1b876a805c75cd329c4dc130a3b8f0b6609ff1635f6384606048dda2',
    '1d3274a4c5e6cb72c553351680a0592d2e1134c614f71d2efcb846382c92496e',
    '0e7152a3a10dee15dc6c9de100f87abe00ea6de77b22a90200934eb34d33419b',
    'e077fddcf2624eb50643b8c9e473627d2bf5d6fce765881cf409cc3387e79135',
    'c96dff8c4d148a229bef97ba8c3a279f1a1cac3516281de1689385353b972144',
)))
SCHEMA = 'kr00967-export-v2'
F1E_ADAPTER = 'f1e-adapter-r1'
F2_ADAPTER = 'f2-adapter-r1'
F3_ADAPTER = 'f3-adapter-r1'
_F2_CATALOG_PATH = 'docs/evidence/content/f2-mode-catalog.json'
_F3_CATALOG_PATH = 'docs/evidence/content/f3-pve-catalog.json'
_F2_EVIDENCE = Path('docs/evidence/content')
BULA_MAPS = frozenset(f'Bula{n:02}' for n in (0, 1, 2, 3, 4, 15, 16))
BULA_TAIL_EVIDENCE = _F2_EVIDENCE / 'f2-bula-tail-and-mode-wire-re.json'
_BULA_TAIL_EVIDENCE_SHA256 = '0266617e9d5c2c15b5f69e6f119d8ee9e2e8fce33ecacbb261ec87d8d6e181e5'
# Phạm vi xuất hình học tĩnh. Có tên trong catalog chưa đủ để xuất.
_HAMSTER_MAPS = frozenset(f'Hamster{n:02}' for n in range(1, 9))
_SNOWY_FIELDS_MAPS = frozenset(f'SnowyFields{n:02}' for n in range(1, 19))
_ZOMBIE_MAPS = frozenset(f'Zombie{n:02}' for n in range(1, 7))
_POPCADE_MAPS = frozenset(f'Popcade{family}{n:02}' for family in 'ABC' for n in range(1, 6))
_GUMIHO_MAPS = frozenset(f'Gumiho{n:02}' for n in range(1, 12))
_CAHERO_MAPS = frozenset((*[f'CAhero{n:02}' for n in range(1, 20)],
                          *[f'CAhero{n:02}' for n in range(100, 134)]))
_F2_FAMILIES = {
    'CAPong': frozenset(f'CAPong{n:02}' for n in range(1, 6)),
    'Clover': frozenset(f'Clover{n:02}' for n in range(1, 7)),
    'Rabbit': frozenset((*[f'Rabbit{n:02}' for n in range(1, 6)], 'Rabbit11')),
    'RescueET': frozenset(f'RescueET{n:02}' for n in range(1, 4)),
    'SnowyFields': _SNOWY_FIELDS_MAPS,
    'Wriggle': frozenset(f'Wriggle{n:02}' for n in range(1, 8)),
    'Zzolman': frozenset(f'Zzolman{n:02}' for n in range(1, 6)),
    'Zombie': _ZOMBIE_MAPS,
    'Hamster': _HAMSTER_MAPS,
    'Coloring': frozenset(f'Coloring{n:02}' for n in range(1, 6)),
    'SuperFighter': frozenset(('SuperFighter16', 'SuperFighter19')),
    'PopcadeA': frozenset(f'PopcadeA{n:02}' for n in range(1, 6)),
    'PopcadeB': frozenset(f'PopcadeB{n:02}' for n in range(1, 6)),
    'PopcadeC': frozenset(f'PopcadeC{n:02}' for n in range(1, 6)),
    'Gumiho': _GUMIHO_MAPS,
    'Baseball': frozenset(('Baseball03', 'Baseball07', 'Baseball10')),
    'Kart': frozenset(('Kart02', 'Kart05', 'Kart06', 'Kart07', 'Kart14', 'Kart15', 'Kart16', 'Kart17')),
    'Bula': BULA_MAPS,
}
# Chỉ nhận map 15x13 có địa hình sạch trong census và pack KR 00967.
# Adapter chỉ chiếu tile tĩnh; chưa có contract PvE cho script hoặc vật phẩm.
# Zombie giữ phạm vi xuất F2; census không cấp quyền xuất F3.
_F3_FAMILIES = {
    'BonusCP_18th': frozenset(('BonusCP_18th',)),
    'BonusCP_LINE': frozenset(('BonusCP_LINE',)),
    'BonusCp': frozenset(('BonusCp01', 'BonusCp02', 'BonusCp03')),
    'BonusExp': frozenset(('BonusExp01', 'BonusExp02', 'BonusExp03')),
    'Bonus_16th': frozenset(('Bonus_16th',)),
    'CAPong': frozenset(f'CAPong{n:02}' for n in range(1, 6)),
    'Clover': frozenset(f'Clover{n:02}' for n in range(1, 7)),
    'Fm_AIBtlDesert': frozenset(('Fm_AIBtlDesert05',)),
    'Fm_AIBtlForest': frozenset(('Fm_AIBtlForest24',)),
    'Fm_AIBtlPatrit': frozenset(('Fm_AIBtlPatrit14',)),
    'Fm_AIBtlTomb': frozenset(('Fm_AIBtlTomb22',)),
    'Fm_MonGolem': frozenset(f'Fm_MonGolem{n:02}' for n in range(1, 4)),
    'Fm_MonSeal': frozenset(f'Fm_MonSeal{n:02}' for n in range(1, 4)),
    'Fm_MonTurtle': frozenset(f'Fm_MonTurtle{n:02}' for n in range(1, 4)),
    'Fm_Monster': frozenset(f'Fm_Monster{n:02}' for n in range(1, 4)),
    'Hdn_Alche_Aqua': frozenset(('Hdn_Alche_Aqua',)),
    'Hdn_Alche_Cam': frozenset(('Hdn_Alche_Cam',)),
    'Hdn_Alche_Ceme': frozenset(('Hdn_Alche_Ceme',)),
    'Hdn_Alche_Fac': frozenset(('Hdn_Alche_Fac',)),
    'Hdn_Alche_Rab': frozenset(('Hdn_Alche_Rab',)),
    'Hdn_Caffe': frozenset(('Hdn_Caffe01',)),
    'Hdn_Camp': frozenset(('Hdn_Camp17',)),
    'Hdn_Clover': frozenset(('Hdn_Clover04',)),
    'Hdn_DarkCastle': frozenset(('Hdn_DarkCastle01',)),
    'Hdn_Factory': frozenset(('Hdn_Factory22',)),
    'Hdn_Ice': frozenset(('Hdn_Ice15',)),
    'Hdn_Mine': frozenset(('Hdn_Mine01', 'Hdn_Mine02')),
    'Hdn_Ocean': frozenset(('Hdn_Ocean25',)),
    'Hdn_Patrit': frozenset(('Hdn_Patrit20', 'Hdn_Patrit23')),
    'Hdn_R_Camp': frozenset(('Hdn_R_Camp08',)),
    'Hdn_R_Factory': frozenset(('Hdn_R_Factory07',)),
    'Hdn_R_Forest': frozenset(('Hdn_R_Forest07',)),
    'Hdn_R_Patrit': frozenset(('Hdn_R_Patrit14',)),
    'Hdn_R_Village': frozenset(('Hdn_R_Village10',)),
    'Hdn_Smash': frozenset(('Hdn_Smash01',)),
    'Hdn_Square': frozenset(('Hdn_Square01',)),
    'Hdn_Tomb': frozenset(('Hdn_Tomb02',)),
    'Hdn_Village': frozenset(('Hdn_Village09',)),
    'Hdn_Wriggle': frozenset(('Hdn_Wriggle02',)),
    'PopcadeA': frozenset(f'PopcadeA{n:02}' for n in range(1, 6)),
    'PopcadeB': frozenset(f'PopcadeB{n:02}' for n in range(1, 6)),
    'PopcadeC': frozenset(f'PopcadeC{n:02}' for n in range(1, 6)),
    'Gumiho': _GUMIHO_MAPS,
    'CAhero': _CAHERO_MAPS,
    'HiddenCatchTest': frozenset(('HiddenCatchTest00',)),
    'MonCity': frozenset(f'MonCity{n:02}' for n in range(1, 10)),
    'MonGolem': frozenset(f'MonGolem{n:02}' for n in range(1, 28)),
    'MonNoviceGolem': frozenset(f'MonNoviceGolem{n:02}' for n in range(1, 3)),
    'MonNoviceTako': frozenset(f'MonNoviceTako{n:02}' for n in range(1, 3)),
    'MonNoviceTurtle': frozenset(f'MonNoviceTurtle{n:02}' for n in range(1, 3)),
    'MonPen': frozenset((*[f'MonPen{n:02}' for n in range(1, 31)], 'MonPen96', 'MonPen97', 'MonPen98', 'MonPen99')),
    'MonRobot': frozenset(f'MonRobot{n:02}' for n in range(1, 28)),
    'MonSeal': frozenset((*[f'MonSeal{n:02}' for n in range(1, 34)], 'MonSeal96', 'MonSeal97', 'MonSeal98', 'MonSeal99')),
    'MonTurtle': frozenset(f'MonTurtle{n:02}' for n in range(1, 28)),
    'MonUnlimited': frozenset(f'MonUnlimited{n:02}' for n in range(1, 11)),
    'MonWarsBBR': frozenset(('MonWarsBBR',)),
    'MonWarsBG': frozenset(f'MonWarsBG{n:02}' for n in range(1, 5)),
    'MonWarsBGB': frozenset(('MonWarsBGB01',)),
    'MonWarsBLB': frozenset(('MonWarsBLB01',)),
    'MonWarsBM': frozenset(('MonWarsBM01', 'MonWarsBM02', 'MonWarsBM04', 'MonWarsBM06')),
    'MonWarsBOB': frozenset(('MonWarsBOB01',)),
    'MonWarsBPB': frozenset(('MonWarsBPB01',)),
    'MonWarsBR': frozenset(f'MonWarsBR{n:02}' for n in range(1, 5)),
    'MonWarsBS': frozenset(('MonWarsBS01', 'MonWarsBS02')),
    'MonWarsBSB': frozenset(('MonWarsBSB01',)),
    'MonWarsBT': frozenset(('MonWarsBT01', 'MonWarsBT02', 'MonWarsBT07', 'MonWarsBT09')),
    'MonWarsBTB': frozenset(('MonWarsBTB01',)),
    'MonWarsHGB': frozenset(('MonWarsHGB01',)),
    'MonWarsHH': frozenset(('MonWarsHH02', 'MonWarsHH04')),
    'MonWarsHLB': frozenset(('MonWarsHLB01',)),
    'MonWarsHM': frozenset(('MonWarsHM01', 'MonWarsHM02')),
    'MonWarsHOB': frozenset(('MonWarsHOB01',)),
    'MonWarsHP': frozenset(('MonWarsHP01', 'MonWarsHP03', 'MonWarsHP04', 'MonWarsHP05', 'MonWarsHP06')),
    'MonWarsHPB': frozenset(('MonWarsHPB01',)),
    'MonWarsHR': frozenset(('MonWarsHR01', 'MonWarsHR02')),
    'MonWarsHS': frozenset(('MonWarsHS06', 'MonWarsHS07', 'MonWarsHS08', 'MonWarsHS13', 'MonWarsHS14')),
    'MonWarsHSB': frozenset(('MonWarsHSB01',)),
    'MonWarsHTB': frozenset(('MonWarsHTB01',)),
    'MonWarsNG': frozenset(('MonWarsNG04', 'MonWarsNG06', 'MonWarsNG10')),
    'MonWarsNGB': frozenset(('MonWarsNGB01',)),
    'MonWarsNLB': frozenset(('MonWarsNLB01',)),
    'MonWarsNM': frozenset(('MonWarsNM12', 'MonWarsNM17', 'MonWarsNM19')),
    'MonWarsNOB': frozenset(('MonWarsNOB01',)),
    'MonWarsNP': frozenset(('MonWarsNP02', 'MonWarsNP05', 'MonWarsNP06')),
    'MonWarsNPB': frozenset(('MonWarsNPB01',)),
    'MonWarsNR': frozenset(('MonWarsNR01', 'MonWarsNR02', 'MonWarsNR04')),
    'MonWarsNS': frozenset(('MonWarsNS01', 'MonWarsNS02', 'MonWarsNS03')),
    'MonWarsNSB': frozenset(('MonWarsNSB01',)),
    'MonWarsNT': frozenset(('MonWarsNT01', 'MonWarsNT02', 'MonWarsNT04')),
    'MonWarsNTB': frozenset(('MonWarsNTB01',)),
    'Monster': frozenset((*[f'Monster{n:02}' for n in range(0, 43)], 'Monster96', 'Monster97', 'Monster98', 'Monster99')),
    'Rabbit': frozenset((*[f'Rabbit{n:02}' for n in range(1, 6)], 'Rabbit11')),
    'RescueET': frozenset(f'RescueET{n:02}' for n in range(1, 4)),
    'Tutorial': frozenset(('Tutorial01',)),
    'Wriggle': frozenset(f'Wriggle{n:02}' for n in range(1, 8)),
    'Zzolman': frozenset(f'Zzolman{n:02}' for n in range(1, 6)),
    'BonusLargeGourd': frozenset(('BonusLargeGourd01', 'BonusLargeGourd02')),
    'Hdn_BlackLucy': frozenset(('Hdn_BlackLucy07',)),
    'Hidden': frozenset(('Hidden13', 'Hidden14', 'Hidden15', 'Hidden19', 'Hidden20', 'Hidden21')),
    'Bonus_19th': frozenset(('Bonus_19th',)),
    'Coloring': frozenset(f'Coloring{n:02}' for n in range(1, 6)),
    'SuperFighter': frozenset(('SuperFighter16', 'SuperFighter19')),
    'Hdn_Alice': frozenset(('Hdn_Alice01',)),
    'Hamster': _HAMSTER_MAPS,
    'SnowyFields': _SNOWY_FIELDS_MAPS,
}
# Ba map này không dùng tile động của họ MonSnowBear. Vẫn kiểm từng hàng census.
_F3_TERRAIN_READY_SUBSETS = {
    'MonSnowBear': frozenset(('MonSnowBear07', 'MonSnowBear23', 'MonSnowBear29')),
}
_AQUA_MARKERS = frozenset(('NXCL_Aqua01', 'Aqua01', 'Aqua02', 'Aqua05', 'Aqua06', 'Aqua08'))
_SOUL_MAPS = frozenset(('EventForest00', 'EventPatrit00', 'ExBula01', 'ExBula02'))
# Tile15_Ground/Remain*: B9D8E0 ignores byte +61 and B9DEA0 word +62 < 10000 feeds
# only EA5A10 ground drawing and mode-2 CBulaComponent; ED2350 cancels only >= 10000.
_REMAIN_GROUND_D15 = {
    'Tile15_Ground/Remain00': 7405312,
    'Tile15_Ground/Remain01': 7536384,
    'Tile15_Ground/Remain02': 7536384,
    'Tile15_Ground/Remain03': 7012096,
    'Tile15_Ground/Remain04': 6946560,
    'Tile15_Ground/Remain05': 7601920,
    'Tile15_Ground/Remain06': 7470848,
    'Tile15_Ground/Remain07': 7470848,
    'Tile15_Ground/Remain08': 7077632,
    'Tile15_Ground/Remain09': 7077632,
    'Tile15_Ground/Remain_Green01': 65280,
    'Tile15_Ground/Remain_Green02': 65280,
}
# KR data[8] for Tile*_Box exploding blocks (+33 == 1 -> 1-cell cross blast on break).
_EXPLODING_BOX_FLAGS = {
    'Tile53_Box/Block30': 256,
    'Tile53_Box/Block31': 65792,
    'Tile53_Box/Block32': 65792,
    'Tile30_Box/JellyBombBlock00': 65792,
}
_RETRO_POPUPS = {
    f'Retro{family}N{n:02}': f'Retro/Retro{popup}Start'
    for family, popup in (('Camp', 'Camp'), ('Factory', 'Factory'), ('Patrit', 'Pirate'))
    for n in range(1, 7)
}
_LOVELY_ROOMS = frozenset(f'LovelyRoom{n:02}' for n in range(1, 11))
_BIG_BATTLES = frozenset(('BSBigCamp08', 'BSBigPatrit14', 'BSBigVillage10'))
_SPACE_MAPS = frozenset((
    'CaJJ_Space02', 'CaJJ_Space08', 'Fm_Space01', 'Fm_Space02', 'WL_Space08',
    *(f'Space{n:02}' for n in range(1, 9)),
))
_PANGLAND_MAPS = frozenset((
    'NXCL_PangLand15', 'PangLand00', 'PangLand02', 'PangLand03', 'PangLand04',
    'PangLand06', 'PangLand07', 'PangLand11', 'PangLand12', 'Pangland14',
    'PangLand15', 'PangLand16',
))
_AQUA_OBJECT_MAPS = frozenset(('Aqua03', 'Aqua04', 'Aqua07', 'Aqua09'))
_RETRO_SCRIPT_MAPS = {
    f'Retro{family}N{n:02}': (f'Retro/Retro{family}Start', tag)
    for family, tag in (('Forest', 'cloud'), ('Village', 'retroride'))
    for n in range(1, 7)
}
_RESCUE_ALIEN_MAPS = frozenset(f'Fm_RescueET{n:02}' for n in range(1, 4))
_RETRO_WRIGGLE_MAPS = frozenset(f'RetroWriggleN{n:02}' for n in range(1, 6))
_WRIGGLE_MAPS = _RETRO_WRIGGLE_MAPS | {
    *(f'CaJJ_Wriggle{n:02}' for n in range(1, 8)), 'Fm_Wriggle02', 'Fm_Wriggle04',
}
_COLORING_MAP = 'Fm_Coloring03'
_F1E_FOUR_SPAWN_MAPS = _RESCUE_ALIEN_MAPS | _WRIGGLE_MAPS | {_COLORING_MAP}
_F1E_NEW_SCRIPT_MAPS = _AQUA_OBJECT_MAPS | _RETRO_SCRIPT_MAPS.keys() | _F1E_FOUR_SPAWN_MAPS

# Khóa BomberAttr f0 đã cắt cho trận thường. Nhánh f1=3 (kể cả các
# biến thể trùng tên C15/C08/C26) và nhóm đối thủ còn thiếu luật.
F1_CHARACTERS = frozenset((*range(12), *range(120, 132), 150, 151, *range(3000, 3005)))


def encode(value):
    return (json.dumps(value, ensure_ascii=False, separators=(',', ':'), sort_keys=True) + '\n').encode()


def sha(data):
    return hashlib.sha256(data).hexdigest()


def file_sha(stream):
    stream.seek(0)
    digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    stream.seek(0)
    return digest


class Pack:
    """Giải mã đúng các entry được chọn trên chính descriptor đã băm."""
    def __init__(self, index, data):
        self.order = parse_idx(decrypt_idx(index.read()))
        self.data = data
        self.entries = {name: (offset, size, key) for name, offset, size, key in self.order}
        if len(self.entries) != len(self.order):
            # Pack thật có entry tên lặp ở các nhóm tham chiếu. Chỉ chấp nhận
            # entry được xuất khi tên của nó xuất hiện đúng một lần.
            seen = set()
            for name, *_ in self.order:
                if name in seen:
                    self.entries.pop(name, None)
                seen.add(name)

    def read(self, name):
        offset, size, key = self.entries[name]
        if not 0 < size <= 8 * 1024 * 1024:
            raise ValueError(f'Entry vượt giới hạn: {name}')
        self.data.seek(offset)
        raw = self.data.read(size)
        if len(raw) != size:
            raise ValueError(f'Entry bị cắt: {name}')
        return decrypt_entry(raw, key) if key else raw


def terrain_for(profile, table):
    """Chiếu các lớp seed đã đo, không áp dụng cho map F1 chưa đo terrain."""
    name = profile['name']
    names, tiles = table
    kinds, hits, ray, cancel = [0] * 195, [0] * 195, [0] * 195, []

    def tile(code):
        if code == -1:
            return '', None
        if not 0 <= code < len(names):
            raise ValueError(f'ID tile ngoài bảng: {name}')
        key = names[code]
        return key, tiles[key]

    def footprint(index, data):
        row, col = divmod(index, 15)
        width, height = data[6:8]
        if not (1 <= width <= 3 and 1 <= height <= 2):
            raise ValueError(f'Footprint chưa biết: {name}')
        for r in range(max(0, row - height + 1), row + 1):
            for c in range(col, min(15, col + width)):
                yield r * 15 + c

    for index, (ground, obj, *overlay) in enumerate(profile['cells']):
        if any(code != -1 for code in overlay):
            raise ValueError(f'Overlay chưa được đo: {name}')
        _, ground_data = tile(ground)
        obj_name, obj_data = tile(obj)
        if (name == 'Camp08' and ground_data is not None and ground_data[0] == 0
                and struct.unpack('<h', struct.pack('<i', ground_data[15])[2:])[0] >= 10_000):
            cancel.append(list(divmod(index, 15)))
        if name == 'Tomb12' and ground_data is not None and ground_data[11]:
            for covered in footprint(index, ground_data):
                ray[covered] = 1
        if obj_data is None:
            continue
        if obj_data[0] == 1:
            for covered in footprint(index, obj_data):
                if kinds[covered] == 2:
                    raise ValueError(f'Footprint chồng thùng: {name}')
                kinds[covered] = 1
        elif obj_data[0] == 2:
            if kinds[index]:
                raise ValueError(f'Ô thùng chồng địa hình: {name}')
            kinds[index] = 2
            hits[index] = max(1, obj_data[6]) if name == 'Camp08' else 1
        elif obj_data[0] not in (0, 3):
            raise ValueError(f'Lớp tile chưa biết: {obj_name}')
    seed = sha(bytes(kinds))
    if seed != TERRAIN_SEEDS[name]:
        raise ValueError(f'Terrain {name} không khớp seed đã đo: {seed}')
    terrain = dict(width=15, height=13, kinds=kinds, map_sha256=profile['payload_sha256'],
                   seed_sha256=seed, maximum_power=9)
    if name == 'Camp08':
        terrain['box_hits'] = hits
    if name == 'Tomb12':
        terrain['ray_barriers'] = ray
    result = dict(terrain=terrain)
    if cancel:
        result['bomb_cancellation'] = dict(map_sha256=profile['payload_sha256'], cells=cancel)
    return result


# Projection of the KR initializer (EA1EE0/9B0640) and the two
# dimension getters (7E7350/7E72B0). G1 profiles keep their pinned rules.
_GROUND = (0, 0, 0, 0, 0, 0)
_PASS_ALL = 0x01010101
_TYPE1_PIN_FLAGS = {
    'Tile16_Static/PinPillar01': 16843009,
    'Tile16_Static/PinPillar02': 256,
    'Tile16_Static/PinPillar03': 65536,
    'Tile16_Static/PinPillar04': 1,
    'Tile16_Static/PinPillar05': 16777216,
    'Tile62_Static/PinPillar': 16843009,
    'Tile62_Static/PinPillar_down': 256,
    'Tile62_Static/PinPillar_left': 65536,
    'Tile62_Static/PinPillar_right': 1,
    'Tile62_Static/PinPillar_up': 16777216,
}
# Ground offset 56 is copied by B9D8E0 and read only through B9E500, whose
# callers are bomber/NPC draw routines (alpha 128). No blocking or ray role.
_WATER_RENDER_GROUNDS = frozenset(('Tile07_Ground/Tile00', 'Tile07_Ground/Tile01'))
# Type-1 offset 32 sets map+1D48 via BB3FD0/EA7C90. Its only reader E9C490
# serves IUseAbleSpecialItem slot 10 (B4B5A0, the range-3 leap that tile
# names call "cantjump"); that special item is outside the F1 item scope.
_TYPE1_LEAP_BARRIERS = frozenset(('TileTransParent_Static/Static01', 'Tile19_Static/Block12'))
# Type 3 with offset 44 set enables the directional checks of E9F220/E9C520
# (E90A80). These pieces have identical uniform groups at offsets 24, 28, 32:
# all ones is clear, all zero cannot be entered or left by a ray (as 1D24).
_UNIFORM_PASSABLE_PIECES = frozenset(
    [f'Tile10_Passable/Building0{i}' for i in range(9)]
    + [f'Tile02_Passble/IceHouse0{i}' for i in range(9)]
    + ['Tile65_Passable/FlowerBush', 'Tile65_Passable/FlowerBush03',
       'Tile65_Passable/Gate01', 'Tile65_Passable/Gate02'])
_TENT_PIECES = frozenset((
    'Tile01_Passable/TentBlue', 'Tile01_Passable/TentOrange', 'Tile01_Passable/TentRed',
    'Tile16_Passble/ArmyTent01', 'Tile16_Passble/ArmyTent02',
))
_TENT_PORTS = 0x01000100
# Ground offset 52 is copied to CGOTileGround+0xD4 (B9D8E0) and read only via
# B9E4E0. Every live caller selects a riding speed (B46940: Ship +192 or +180)
# or draws a riding effect; no bomb, ray, flag-grid or placement consumer.
_RAIL_GROUNDS = frozenset(f'Tile08_Ground/Rail0{i}' for i in range(7))
# Ground offset 32 is a conveyor step in pixels, +36 the entry mask and +40 the
# exit direction (B9DB70/B9DBF0, KR direction order W/N/E/S). Only bomber
# movement, idle animation and AI read them; CGOBomb and the ray code do not.
_CONVEYOR_STEP = 2
# Word offset 62 below 10000 does not cancel bombs (ED2350). Values 1/2 are read
# only by ground drawing (EA5A10) and CBulaComponent (mode 2 in EEF020).
_PONG_GROUND_WORDS = {'Tile42_Ground/TileRed': 1, 'Tile42_Ground/TileBlue': 2}
# Static offset 36 is read only through BA1420: CBulaComponent (10001..10199),
# CBonusMapLadderWinnerComponent (999) and B50370, which has no reference.
_TYPE1_UNREAD_OFFSET36 = frozenset(('Tile42_Static/Block03',))
_TYPE1_BULA_OFFSET36 = {
    'Tile15_Static/Bf01_01': 10101,
    'Tile15_Static/Bf01_02': 10102,
    'Tile15_Static/Bf01_03': 10103,
    'Tile15_Static/Bf01_04': 10104,
    'Tile15_Static/Bf02_02': 10102,
    'Tile15_Static/Bf02_03': 10103,
    'Tile15_Static/Bf02_04': 10104,
    'Tile15_Static/Bf03_01': 10101,
    'Tile15_Static/Bf03_04': 10104,
    'Tile15_Static/Bf04_01': 10101,
    'Tile15_Static/Bf04_02': 10102,
    'Tile15_Static/Bf04_03': 10103,
    'Tile15_Static/Bf04_04': 10104,
    'Tile15_Static/Bf05_01': 10101,
    'Tile15_Static/Bf05_02': 10102,
    'Tile15_Static/Bf05_03': 10103,
    'Tile15_Static/Bf05_04': 10104,
}
_RETRO_CONVEYORS = {'Tile59_Ground/Conveyor00': (4, 2), 'Tile59_Ground/Conveyor01': (1, 0),
                   'Tile60_Ground/Conveyor02': (2, 1), 'Tile60_Ground/Conveyor03': (1, 0),
                   'Tile60_Ground/Conveyor04': (8, 3), 'Tile60_Ground/Conveyor05': (4, 2)}
_RETRO_DECORATORS = frozenset((
    'Tile60_Deco/Cloud00', 'Tile60_Deco/Cloud01', 'Tile60_Deco/Deco03',
    'Tile58_Deco/Cloud00', 'Tile58_Deco/Cloud01', 'Tile61_Deco/Static04_2', 'Tile61_Deco/Static05_2',
))
_F1E_LEAP_BARRIERS = frozenset((
    'Tile20_Static/CenterStatic00', 'Tile20_Static/CenterStatic01',
    'Tile20_Static/CenterStatic02', 'Tile20_Static/CenterStatic03',
    'Tile61_Static/GreenHouse01', 'Tile61_Static/GreenHouse02',
    'Tile64_Static/CenterStatic00', 'Tile64_Static/CenterStatic01', 'Tile64_Static/Static00',
))
_F1E_STATIC_WALLS = frozenset((
    'Tile19_Static/Block11', 'Tile19_Static/Doughnut02',
    'Tile23_Static/Temple01', 'Tile23_Static/Temple02', 'Tile23_Static/Temple03',
    'Tile23_Static/Temple14', 'Tile23_Static/Temple15', 'Tile23_Static/Temple45',
))
# KR 00967 fx/TileInfo/TileInfoList (SHA-256 51b738448f5bb0c9dc54c0ef6782bd612561660f256717dc5df1d59c2f5ec795).
# EA1EE0 đặt footprint type 1; +32 = 1 là cờ chặn nhảy tĩnh
# (BB3FD0/EA7C90), còn +36..+68 của các vật cản Baseball này đều bằng 0.
_BASEBALL_STATIC_RECORDS = {
    f'Tile70_Static/Static{suffix}': (1, 0, 0, 0, 0, 0, width, 1, 1, *(0,) * 9)
    for width, suffixes in (
        (1, ('13', '14', '15', '16', '17', '23', '24', '25', '27_1', '27_2',
             '29', '30', '31', '32', '33', '34', '35', '36')),
        (2, ('18', '19', '20', '21')),
        (3, ('22', '26')),
        (4, ('28',)),
    )
    for suffix in suffixes
}
# P241 (#822), KR 00967: chỉ nhận tên và đủ 18 số TileInfo đã được
# xác nhận trong docs/evidence/content/f2-baseball-kart-tiles-re.json.
# Giữ bảng F1 ở trên nguyên vẹn; các tuple bổ sung chỉ dùng cho F2 và census.
_BASEBALL_KART_GROUND = (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 0, 0)
BASEBALL_KART_STATIC_TILES = {
    **{key: (*_BASEBALL_KART_GROUND, 52224, 0, 0) for key in (
        *(f'Tile05_Ground/Road{n:02}' for n in range(8)),
        *(f'Tile05_Ground/{name}' for name in ('TileA00', 'TileA01', 'TileA02', 'TileA03',
                                              'TileB00', 'TileB01', 'TileB03', 'TileFlower00', 'TileFlower01')),
        'Tile12_Ground/Sand00', 'Tile12_Ground/Sand01',
    )},
    **{f'Tile05_Ground/Road{n:02}': (*_BASEBALL_KART_GROUND, 0, 1309272, 0) for n in range(8, 13)},
    'Tile22_Static/Octop_Small': (1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 12360960, *(0,) * 6),
    **{f'Tile70_Box/Block{n:02}': (2, *(0,) * 6, height, *(0,) * 8, 12200506, tail)
       for n, (height, tail) in enumerate(((0, 128198344), (0, 128194480), (0, 128192272),
                                           (0, 128188960), (1, 128192272), (1, 128188960)), 1)},
    **_BASEBALL_STATIC_RECORDS,
    **{f'Tile70_Static/Static{n:02}': (1, *(0,) * 5, 1, 1, *(0,) * 10)
       for n in (*range(1, 11), 12, 37, 38)},
    'Tile01_Box/Box00': (2, *(0,) * 17),
    'Tile01_Static/Rock00': (1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1244184, 0, 18730216, 4274062, 18730216, 0, 0),
    **{f'Tile12_Box/{name}': (2, *(0,) * 6, height, *(0,) * 10)
       for height, names in ((0, ('Brick00', 'Brick01')),
                             (1, ('Safety00', 'WoodBox00', 'WoodBox01', 'WoodBox02')))
       for name in names},
    **{f'Tile12_Static/{name}': (1, *(0,) * 5, width, height, 0, 0, 0, *(-858993460,) * 5, 0, 0)
       for width, height, names in (
           (1, 1, ('ColorBox00', 'ColorBox01', 'GasLeft00', 'GasLeft01', 'SafetyRock00', 'SafetyRock01',
                   'Signal00', 'Signal01', 'TrafficSign02')),
           (4, 2, ('Oil_Station',)), (3, 2, ('Truck00',)),
       )
       for name in names},
    # Kart race/lap/start grounds, passable gas pads, and Tire00..04 static walls
    # (verified TileInfo tuples in docs/evidence/content/f2-baseball-kart-tiles-re.json).
    **{f'Tile12_Ground/Race{n:02}': (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 1, 0, 52224, 0, 0)
       for n in range(14)},
    **{f'Tile12_Ground/Start_{suffix}': (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 1, 0, 52225, 0, 0)
       for suffix in ('Horz', 'Horz1', 'Vert', 'Vert1')},
    **{f'Tile12_Ground/LapTile0{lap}_{ori}': (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 1, 0, d15, 0, 0)
       for lap, d15 in ((1, 117761), (2, 183297), (3, 248833), (4, 314369))
       for ori in ('Horz', 'Vert')},
    **{f'Tile12_Passable/GasRight0{n}': (3, 0, 0, 0, 0, 0, 16777472, 16777472, 16777472, 0, 0, 1, 0, 100, 0, 0, 0, 0)
       for n in (0, 1)},
    **{f'Tile12_Static/Tire0{n}': (1, *(0,) * 5, 1, 1, 0, marker, 0, *(-858993460,) * 5, 0, 0)
       for n, marker in ((0, 30), (1, 50), (2, 70), (3, 80), (4, 95))},
}
# Nền Baseball01/02/04..09 có byte +60 = 1 và Goal_ giữ fail-closed.
_BASEBALL_KART_UNMAPPED = (
    'Tile70_Ground/', 'Tile12_Ground/Goal_',
)
# KR 00967 TileInfo/TileInfoList (hash cặp fx trong PACK_SHA256).
# EA1EE0 và 7E7350/7E72B0 xác định footprint type 1; cờ +32 chỉ
# chặn bước nhảy ngoài phép chiếu này. Temple08 có cùng footprint với
# Temple11 nhưng thêm cờ hướng +40 (ED23E0), nên giữ ngoài phép chiếu.
_F23_STATIC_RECORDS = {
    **_BASEBALL_STATIC_RECORDS,
    'Tile23_Static/Temple09': (1, 0, 0, 0, 0, 0, 8, 1, 1, 0, 0, 2010089472, *(0,) * 6),
    **{f'Tile21_Static/Z_{name}': (1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 2010089472, *(0,) * 6)
       for name in ('Candlelight', 'Fork', 'Shovel', 'Static07', 'Static08', 'Static09')},
    **{f'Tile29_Static/R2_Rock0{n}': (1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, -858993664, *(0,) * 6)
       for n in (1, 2, 3)},
    'Tile69_Static/Object01': (1, 0, 0, 0, 0, 0, 3, 2, 1, *(0,) * 9),
    **{f'Tile69_Static/Object{n:02}': (1, 0, 0, 0, 0, 0, 1, 1, 1, *(0,) * 9)
       for n in (2, 7, 8, 9, 10, 15, 16, 17, 19, 20)},
}
# EA1EE0 chọn CGOTileFixedBox khi +28 = 0. B9C760 nạp counter từ +24;
# B9CEC0 dùng B9D380 để giữ counter 255 khi nhận hit bom thường.
# Tile33_Passble đi qua nhánh theo tên EA36B3 -> EBBA70, nên chưa chiếu
# chúng thành ô trống dù các byte cổng tia đều mở.
_R2_UNBREAKABLE_BOX = (2, 0, 0, 0, 0, 0, 255, *(0,) * 11)
# KR 00967, fx/TileInfo/TileInfoList SHA-256:
# 51b738448f5bb0c9dc54c0ef6782bd612561660f256717dc5df1d59c2f5ec795.
# Khớp đủ 18 số, kể cả các word cuối. Bula chỉ chiếu footprint của type 1;
# +36 vẫn là marker của CBulaComponent, không phải contract của đuôi map.
_MONS2_TENT = (3, 0, 0, 0, 0, 0, *(_TENT_PORTS,) * 3, 0, 0, 1, 0)
_F23_MOVEMENT_BLOCKER = 'TileTransparent_Passable/Passable01'
_F23_SMALL_DELTA_OBJECTS = {
    'Tile28_Static/MonS2_Cross00': (1, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 1637888, *(0,) * 6),
    'Tile28_Static/MonS2_Rock01': (1, 0, 0, 0, 0, 0, 2, 1, 1, 0, 0, 1637888, *(0,) * 6),
    **{f'Tile31_Static_MonS2Desert/RockBox0{n}_cantjump': (1, 0, 0, 0, 0, 0, 1, 1, 1, *(0,) * 9)
       for n in (1, 2)},
    **{f'Tile15_Static/{name}': (1, 0, 0, 0, 0, 0, 1, 1, 0, marker, 0, 1243912,
                               2012964084, 2012754176, -1, 1243928, 0, 0)
       for name, marker in (('Bf02_01', 10101), ('Bf03_02', 10102), ('Bf03_03', 10103))},
    'Tile24_Box/PuzzleUnmovablebox': _R2_UNBREAKABLE_BOX,
    'Tile28_Box/MonS2_UnbreakableBox': _R2_UNBREAKABLE_BOX,
    'Tile28_Box/MonS2_UnbreakableBox02': _R2_UNBREAKABLE_BOX,
    'Tile31_Box_MonS2Desert/UnbreakableBox01': (*_R2_UNBREAKABLE_BOX[:16], 18942554, 13002848),
    'Tile31_Box_MonS2Desert/UnbreakableBox02': (*_R2_UNBREAKABLE_BOX[:16], 20877178, 198385496),
    **{f'Tile31_Passable_MonS2Desert/Tent_{color}': (*_MONS2_TENT, 0, 0, 0, 19436346, 70279904)
       for color in ('Blue', 'Orange', 'Red')},
    'Tile27_Passable_SuperFighter2/TentRed': (*_MONS2_TENT, 20552173, 0, 3144312, 20156698, 25846336),
    # Như Coral, +24 chặn di chuyển nhưng +32 mở cả bốn hướng tia.
    _F23_MOVEMENT_BLOCKER: (3, 0, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, 0, 1, 1, 0,
                            112, 0, 0, 1980460265, 1980460433),
}


def _f23_unsupported_object(key):
    return (key in ('TileBonusMap_static/Tower00', 'Tile23_Static/Temple08')
            or key.startswith((*_BASEBALL_KART_UNMAPPED, 'Tile33_Passble/',
                               'Tile31_Passable_MonS2Desert/Tornado_')))


def _f23_small_delta_object(key, data):
    if _F23_SMALL_DELTA_OBJECTS[key] != data:
        return None
    if data[0] == 1:
        return 1, data[6], data[7], 0b1111
    if data[0] == 2:
        # Counter 255 của FixedBox không giảm với hit bom thường.
        return 1, 1, 1, 0b1111
    return 0, 1, 1, 0b1111 if key == _F23_MOVEMENT_BLOCKER else 0b1010


_ZOMBIE_PASS_B = (3, 0, 0, 0, 0, 0, *(_TENT_PORTS,) * 3,
                  0, 0, 1, 0, 9278848, 0, 20, 1243736, 0)
_ZOMBIE_PASS_B_NAMES = frozenset(f'Tile21_Passible/Z_PassB0{n}' for n in (1, 2, 3))
# Các record này giống Tile02_Passble/IceHouse00..08 từng byte.
# E90A80 bật kiểm hướng; BA0E30 đọc các byte +32..35 theo W/N/E/S.
_R2_ICE_HOUSES = {
    f'Tile29_Passble/IceHouse0{n}': (
        3, 0, 0, 0, 0, 0, *((0 if n in (0, 2, 6, 8) else _PASS_ALL),) * 3,
        0, 0, 1, 0, 0 if n == 7 else 18730216, 0, 18730216, 0, 0)
    for n in range(9)
}
_F1E_OPEN_PASSABLES = {
    'Tile61_Passable/GreenHouse03': (3, 0, 0, 0, 0, 0, *([_PASS_ALL] * 3), 0, 0, 1, 0, 0, 0, 0),
    'Tile61_Passable/GreenHouse04': (3, 0, 0, 0, 0, 0, *([_PASS_ALL] * 3), 0, 0, 1, 0, 0, 0, 0),
    'TileTransparent_Passable/Passable02': (3, 0, 0, 0, 0, 0, *([_PASS_ALL] * 4), 1, 1, 1, 0, 0, 0),
}
_F1E_COLORING_BOXES = {
    'Tile38_Box/LineBlock_D': 1541,
    'Tile38_Box/LineBlock_X': 263,
    'Tile38_Box/LineBlock_Y': 262,
    'Tile38_Box/NumBlock_09_X': 2308,
    'Tile38_Box/NumBlock_09_XY': 2306,
    'Tile38_Box/NumBlock_09_Y': 2307,
}
_F2_COLORING_BOXES = {
    'Tile38_Box/NumBlock_01': 257,
    'Tile38_Box/NumBlock_03_XY': 770,
    'Tile38_Box/NumBlock_05_X': 1284,
    'Tile38_Box/NumBlock_07_X': 1796,
}
_F2_STATIC_WALLS = frozenset((
    'Tile23_Static/Temple01', 'Tile23_Static/Temple02', 'Tile23_Static/Temple03',
    'Tile23_Static/Temple14', 'Tile23_Static/Temple15', 'Tile23_Static/Temple45',
))
_F1E_OPEN_SPECIAL_PASSABLES = {
    'Tile25_Passable/TransparentBlock':
        (3, 0, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, 16777217, 1, 1, 0, 0, 0, 0),
    'Tile50_Passable/DarkBigRabbit':
        (3, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, _PASS_ALL, 0, 0, 1, 0, 0, 0, 0),
    'Tile50_Passable/LittleDarkRabbit':
        (3, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, _PASS_ALL, 0, 0, 1, 0, 0, 0, 0),
    'Tile50_Passable/LittleRabbit':
        (3, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, _PASS_ALL, 0, 0, 1, 0, 0, 0, 0),
    'Tile16_Passble/PinTile01':
        (3, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, _PASS_ALL, _PASS_ALL, 1, 1, 0, 14876672, 0, 0),
}
_RETRO_GROUND_102 = frozenset(f'Tile60_Ground/Tile{i:02}' for i in range(3, 12))
_RETRO_TENTS = frozenset(('Tile62_Passable/ArmyTent00', 'Tile62_Passable/ArmyTent01'))
_RETRO_BOMBPROOF_PORTS = {
    'Tile62_Passable/BombProof_Left01': (1, 0b0001),
    'Tile62_Passable/BombProof_Up01': (256, 0b0010),
    'Tile62_Passable/BombProof_Right01': (65536, 0b0100),
    'Tile62_Passable/BombProof_Down01': (16777216, 0b1000),
}


def f1_terrain_rules(profile, table, *, f1e=False):
    name = profile['name']
    if profile['rectangles']:
        raise ValueError(f'Vùng chữ nhật ngoài adapter F1-a: {name}')
    width, height = profile['width'], profile['height']
    size = width * height
    kinds, hits, exploding, ray, cancel = [0] * size, [0] * size, [0] * size, [0] * size, []
    ray_ports = [0b1111] * size
    names, tiles = table

    def fail(index, role, key):
        y, x = divmod(index, width)
        adapter = 'F1-e' if f1e else 'F1-a'
        raise ValueError(f'Ô ngoài adapter {adapter} của {name} ({x},{y}): {role} {key}')

    def lookup(code, index, role):
        if code == -1:
            return '−1', None
        if not 0 <= code < len(names) or names[code] not in tiles:
            fail(index, role, code)
        key = names[code]
        return key, tiles[key]

    def footprint(index, data, key):
        y, x = divmod(index, width)
        w, h = data[6:8]
        if not (1 <= w <= width and 1 <= h <= height):
            fail(index, 'footprint', key)
        for row in range(max(0, y - h + 1), y + 1):
            for col in range(x, min(width, x + w)):
                yield row * width + col

    def ground(index, key, d):
        # Empty ground uses the default CGOTileGround seen in Tomb12.
        if d is None:
            return
        if key.startswith((*_BASEBALL_KART_UNMAPPED, 'Tile70_Static/')):
            fail(index, 'nền/cờ', key)
        factory_flag = (d[12:15] == (1, 0, 0) and
                        (key == 'Tile03_Ground/Tile07' or (f1e and key == 'Tile59_Ground/Tile05')))
        water_flag = key in _WATER_RENDER_GROUNDS and d[12:15] == (0, 0, 1)
        rail_flag = key in _RAIL_GROUNDS and d[12:15] == (0, 1, 0)
        conveyor = ((key.startswith('TileConv/') or
                     (f1e and _RETRO_CONVEYORS.get(key) == d[9:11])) and d[8] == _CONVEYOR_STEP
                    and d[9] in (1, 2, 4, 8) and d[10] in (0, 1, 2, 3)
                    and d[6:8] == (1, 1) and not any(d[11:15]))
        cancel_ground = (f1e and key == 'Tile50_Ground/Tile44'
                         and d[:15] == (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 0, 0)
                         and d[15] == 655360001)
        grid_ground = (key.startswith(('Tile65_Ground/', 'Tile67_Ground/'))
                       and d[:6] == _GROUND and 1 <= d[6] <= width and 1 <= d[7] <= height
                       and d[8:11] == (0, 0, -1) and d[11] == 0
                       and d[12:15] == (0, 0, 0) and d[15] == 1)
        if (d[:6] != _GROUND or (d[8:11] != (0, 0, -1) and not conveyor and not grid_ground)
                or (any(d[12:15]) and not (factory_flag or water_flag or rail_flag))
                or (d[15] & 0xFF and not cancel_ground and not grid_ground)):
            # A nonzero byte at offset 60 selects CGOTileLap in EB48E0.
            fail(index, 'nền', key)
        if not (1 <= d[6] <= width and 1 <= d[7] <= height and d[11] in (0, 1)):
            fail(index, 'nền/footprint', key)
        if d[15] >> 16 and _PONG_GROUND_WORDS.get(key) != d[15] >> 16:
            # EB48E0's special ground for word 102 is gated by B64870
            # (constant false). ED2350 only cancels at word +62 >= 10000.
            retro = (f1e and d[:15] == (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 0, 0)
                     and d[15] == 102 << 16
                     and key in _RETRO_GROUND_102)
            remain = (d[:15] == (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 0, 0)
                      and _REMAIN_GROUND_D15.get(key) == d[15])
            if retro or remain:
                return
            if (key not in ('Tile16_Ground/PinGround01', 'Tile50_Ground/Tile44',
                            'Tile62_Ground/PinTile00',
                            'Tile62_Ground/PinTile01') or d[15] >> 16 != 10_000):
                fail(index, 'nền/cờ', key)
            cancel.append(list(divmod(index, width)))
        if d[11]:
            for cell in footprint(index, d, key):
                ray[cell] = 1

    spawn_cells = {y * width + x for x, y in profile['spawns']}
    for index, (base, obj, *overlay) in enumerate(profile['cells']):
        for code in overlay:
            if code == -1:
                continue
            if not f1e:
                fail(index, 'overlay', overlay)
            key, d = lookup(code, index, 'overlay')
            # EA1EE0 puts third-layer decorators in a separate render list.
            if ((key.startswith(('Tile65_Deco/', 'Tile67_Deco/', 'Tile65_Static/')) and d[0] == 4)
                    or key in _RETRO_DECORATORS and d[:16] == (4,) + (0,) * 15):
                continue
            if key not in _RETRO_DECORATORS or d[:16] != (4,) + (0,) * 15:
                fail(index, 'overlay', key)
        ground(index, *lookup(base, index, 'nền'))
        key, d = lookup(obj, index, 'vật thể')
        if d is None:
            continue
        if key.startswith('Tile70_Static/') and key in _BASEBALL_STATIC_RECORDS and d != _BASEBALL_STATIC_RECORDS[key]:
            fail(index, 'vật thể/cờ', key)
        if key.startswith(_BASEBALL_KART_UNMAPPED) or (f1e and _f23_unsupported_object(key)):
            fail(index, 'vật thể/cờ', key)
        elif f1e and key in _F23_SMALL_DELTA_OBJECTS:
            projection = _f23_small_delta_object(key, d)
            if projection is None:
                fail(index, 'vật thể/cờ', key)
            kind, _, _, ports = projection
            if kind and d[0] == 1:
                for cell in footprint(index, d, key):
                    if kinds[cell] == 2:
                        fail(cell, 'footprint chồng thùng', key)
                    kinds[cell] = 1
            elif kind:
                if kinds[index] != 0:
                    fail(index, 'thùng chồng footprint', key)
                kinds[index] = 1
            elif key == _F23_MOVEMENT_BLOCKER and index in spawn_cells:
                fail(index, 'spawn trên ô type 3 bị chặn', key)
            else:
                ray_ports[index] = ports
        elif d[0] == 0 and d[6:8] == (1, 1) and not d[11]:
            ground(index, key, d)
        elif f1e and (_F23_STATIC_RECORDS.get(key) == d or (
                key in _F1E_STATIC_WALLS and d[0] == 1
                and d[1:6] == (0,) * 5 and d[8] == 1
                and d[9:11] == (0, 0) and d[11] == 2010089472
                and d[12:16] == (0, 0, 0, 0)) or (
                key.startswith(('Tile65_Static/', 'Tile67_Static/'))
                and d[0] == 1 and d[1:6] == (0,) * 5 and d[8] in (0, 1)
                and d[9:12] == (0, 0, 0) and not any(d[12:])) or (
                key.startswith('Tile23_Static/') and d[:6] == (1, 0, 0, 0, 0, 0)
                and d[8:11] == (1, 0, 0) and d[11] == 2010089472 and not any(d[12:])) or (
                key == 'Tile29_Static/R2_Temple01' and d[11] == -858993664 and not any(d[12:])) or (
                key == 'Tile29_Static/R2_torchlight' and d[11] == 10155264 and not any(d[12:]))):
            # These TileInfo records are solid kind-1 footprints. Their
            # trailing values have no break or script consumer in the static
            # initializer; dynamic bonus Tower00 is intentionally excluded.
            for cell in footprint(index, d, key):
                if kinds[cell] == 2:
                    fail(cell, 'footprint chồng thùng', key)
                kinds[cell] = 1
        elif d[:6] == (1, 0, 0, 0, 0, 0) and (
                d[8:11] == (0, 0, _TYPE1_PIN_FLAGS.get(key, 0))
                or ((key in _TYPE1_LEAP_BARRIERS or (f1e and key in _F1E_LEAP_BARRIERS))
                    and d[8:11] == (1, 0, 0) and not any(d[12:]))
                or (key in _TYPE1_UNREAD_OFFSET36 and d[8:11] == (0, 1, 0) and not any(d[11:]))
                or (d[6:9] == (1, 1, 0) and d[10] == 0 and _TYPE1_BULA_OFFSET36.get(key) == d[9])):
            # EA1EE0 writes the two flags for type 1 after BA1350, using
            # the dimensions and type regardless of the trailing dwords.
            for cell in footprint(index, d, key):
                if kinds[cell] == 2:
                    fail(cell, 'footprint chồng thùng', key)
                kinds[cell] = 1
        elif (d[:6] == (2, 0, 0, 0, 0, 0) and d[7] in (0, 1)
              and (d[8] == 0 or _EXPLODING_BOX_FLAGS.get(key) == d[8])
              and d[9:15] == (0,) * 6 and 0 <= d[6] <= 254):
            if kinds[index] != 0:
                fail(index, 'thùng chồng footprint', key)
            kinds[index], hits[index] = 2, max(1, d[6])
            if d[8]:
                exploding[index] = 1
        elif f1e and key == 'Tile29_Box/R2_UnbreakableBox' and d == _R2_UNBREAKABLE_BOX:
            if kinds[index] != 0:
                fail(index, 'thùng chồng footprint', key)
            kinds[index] = 1
        elif (f1e and key == 'Tile30_Box/Urchins00'
              and d[:16] == (2, 0, 0, 0, 0, 0, 255, 1, 16, 0, 0, 0, 0, 0, 0, 0)):
            # EA4332/EB61D1 -> ED23E0(tile, -1) -> EA4E40 sets bit 0x10; hit=255
            # never breaks from bomb blasts, so project as indestructible solid.
            if kinds[index] != 0:
                fail(index, 'thùng chồng footprint', key)
            kinds[index] = 1
        elif (f1e and key in _F1E_COLORING_BOXES
              and d[:16] == (2, 0, 0, 0, 0, 0, 0, 0, 0, _F1E_COLORING_BOXES[key], 0, 0, 0, 0, 0, 0)):
            if kinds[index] != 0:
                fail(index, 'thùng chồng footprint', key)
            kinds[index], hits[index] = 2, 1
        elif (f1e and key in _F2_COLORING_BOXES
              and d[:16] == (2, 0, 0, 0, 0, 0, 0, 0, 0, _F2_COLORING_BOXES[key], 0, 0, 0, 0, 0, 0)):
            if kinds[index] != 0:
                fail(index, 'thùng chồng footprint', key)
            kinds[index], hits[index] = 2, 1
        elif f1e and _F1E_OPEN_SPECIAL_PASSABLES.get(key) == d[:16]:
            if key == 'Tile25_Passable/TransparentBlock':
                if index in spawn_cells:
                    fail(index, 'spawn trên ô type 3 bị chặn', key)
                ray[index] = 1
        elif f1e and _F1E_OPEN_PASSABLES.get(key) == d[:16]:
            # All four ray ports stay open; no static occupied flag.
            pass
        elif (d[:6] == (3, 0, 0, 0, 0, 0) and d[6:11] == (_PASS_ALL,) * 3 + (0, 0)
              and d[11:13] == (0, 0)):
            # The Herb route confirms type 3 with the three all-ones groups:
            # the layer neither blocks the ray nor sets the occupied flag.
            pass
        elif (key in ('Tile53_Passable/Flower01', 'Tile53_Passable/Flower02')
              and d[:16] == (3, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, _PASS_ALL,
                             0, 0, 1, 0, 0, 0, 0)):
            # 9B0640 checks offset 44 only for ground. These type-3 variants
            # have the same all-ones ray bytes as Herb at offsets 32–35.
            pass
        elif (key.startswith('Tile07_Passable/IslandA') or key == 'Tile07_Passable/Tile00'):
            if (d[:6] == (3, 0, 0, 0, 0, 0) and d[6:9] == (0, _PASS_ALL, 0)
                    and d[9:13] == (16777472, 1, 1, 0)):
                ray_ports[index] = 0
            else:
                fail(index, 'vật thể/cờ', key)
        elif ((key.startswith('Tile16_Passble/Line') or key.startswith('Tile62_Passable/PoliceLine'))
              and d[:7] == (3, 0, 0, 0, 0, 0, 0)
              and d[7] in (65537, 16777472) and d[8:13] == (_PASS_ALL, 16777217, 1, 1, 0)):
            # The G1 shadow keeps these cells clear; native movement can still
            # be blocked. This is not a projection of directional movement.
            pass
        elif (key.startswith('Tile65_Passable/') or key.startswith('Tile50_Passable/RabbitBurrow')):
            if (d[:6] == (3, 0, 0, 0, 0, 0) and d[6] == d[7] == d[8]
                    and d[6] in (_PASS_ALL, 16777472)):
                pass
            else:
                fail(index, 'vật thể/cờ', key)
        elif (key in ('Tile10_Passable/BasicBlock_pass00', 'Tile10_Passable/BasicBlock_pass01')
              and d[:6] == (3, 0, 0, 0, 0, 0)
              and d[6:11] == (_PASS_ALL, _PASS_ALL, _PASS_ALL, 0, 0)
              and d[11] == 0):
            # BasicBlock_pass01 has the same three passable groups as Line*;
            # its trailing render/cache words are opaque to EA1EE0 and are
            # deliberately excluded from the terrain projection.
            pass
        elif ((f1e and _R2_ICE_HOUSES.get(key) == d)
              or (key in _UNIFORM_PASSABLE_PIECES and d[:6] == (3, 0, 0, 0, 0, 0)
                  and d[6] == d[7] == d[8] and d[6] in (0, _PASS_ALL)
                  and d[9:13] == (0, 0, 1, 0) and d[13] not in (100, 101))):
            # EB4C10 still builds CGOTilePassable (offset 4 is 0, offset 52
            # is not 101; 6D29B0 tests 100). Offsets 56-68 are not read.
            if d[6] == 0:
                if index in spawn_cells:
                    fail(index, 'spawn trên ô type 3 bị chặn', key)
                ray[index] = 1
        elif ((key in _TENT_PIECES or (f1e and key in _RETRO_TENTS))
              and d[:13] == (3, 0, 0, 0, 0, 0, *([_TENT_PORTS] * 3), 0, 0, 1, 0)
              and d[13] not in (100, 101)):
            # BA0E30 reads byte +32 + direction; the byte 1 opens that side
            # for leaving and, via BA0EC0, entering. 17929B0/EB7190 give KR
            # direction order W/N/E/S, so bits 1 and 3 are north and south.
            # The value stays in KR bit order; see terrain.md#f1a-ida-round5.
            ray_ports[index] = 0b1010
        elif f1e and key in _ZOMBIE_PASS_B_NAMES and d == _ZOMBIE_PASS_B:
            ray_ports[index] = 0b1010
        elif (f1e and key == 'Tile59_Passable/Shower03'
              and d[:16] == (3, 0, 0, 0, 0, 0, *([_TENT_PORTS] * 3), 16843008, 0, 1, 0, 101, 0, 1000)):
            # EB4C10's Tower branch for +52=101 is dead (B64870 returns
            # false). CGOTilePassable uses the same ray ports as Tent.
            ray_ports[index] = 0b1010
        elif (f1e and key in ('Tile30_Static/Coral00', 'Tile30_Static/Coral01')
              and d[:16] == (3, 0, 0, 0, 0, 0, 0, _PASS_ALL, _PASS_ALL, 1, 0, 1, 0, 0, 0, 0)):
            # EB4C10 -> E90A80/BA0E30: +24 == 0 blocks player movement while
            # +32 == 0x01010101 keeps all four bomb-ray sides open (0b1111).
            if index in spawn_cells:
                fail(index, 'spawn trên ô type 3 bị chặn', key)
        elif (f1e and key in _RETRO_BOMBPROOF_PORTS
              and d[:16] == (10, 0, 0, 0, 0, 0,
                             *([_RETRO_BOMBPROOF_PORTS[key][0]] * 3),
                             0, 0, 1, 0, 0, 0, 0)):
            # EB4C10 case 0xA -> 6D3C00 CGOTilePassableBroken inherits CGOTilePassable
            # (1747CEC); BA0E30 opens only the single non-zero byte side in +32..+35.
            if index in spawn_cells:
                fail(index, 'spawn trên ô type 10 bị chặn', key)
            ray_ports[index] = _RETRO_BOMBPROOF_PORTS[key][1]
        else:
            fail(index, 'vật thể/cờ', key)

    if any(kinds[y * width + x] != 0 for x, y in profile['spawns']):
        raise ValueError(f'Spawn không nằm trên ô trống: {name}')
    terrain = dict(width=width, height=height, kinds=kinds, maximum_power=9,
                   map_sha256=profile['payload_sha256'], seed_sha256=sha(bytes(kinds)))
    if any(ray):
        terrain['ray_barriers'] = ray
    if any(ports != 0b1111 for ports in ray_ports):
        terrain['ray_ports'] = ray_ports
    if any(hit > 1 for hit in hits):
        terrain['box_hits'] = hits
    if any(exploding):
        terrain['exploding_boxes'] = exploding
    rules = dict(terrain=terrain)
    if cancel:
        rules['bomb_cancellation'] = dict(map_sha256=profile['payload_sha256'], cells=cancel)
    return rules


def f1_floor(profile, terrain, *, f1e=False, full_game_items=None):
    """Chính sách nghiệm thu: placement chắc chắn và drop có trọng số từ thùng."""
    # 118FC30 -> 11ED860 -> 11EB960 applies placement_header as a default-weight
    # percent multiplier when per-map weights omit an item; fixed placements ignore it.
    if profile['placement_header'] not in (60, 70, 100) and profile['placements']:
        raise ValueError(f"Placement header chưa biết: {profile['name']}")
    kinds, width, height = terrain['kinds'], terrain['width'], terrain['height']
    if full_game_items is not None:
        fixed_map, hidden_map = full_game_items
        floor_width, floor_height = width, height
    else:
        fixed_map, hidden_map = F1_FIXED_ITEMS, F1_HIDDEN_ITEMS
        floor_width, floor_height = (min(width, 15), min(height, 13)) if f1e else (width, height)
    fixed, hidden, omitted, occupied = [], [], [], set()
    needle_placed = False
    occupied.update(map(tuple, profile['spawns']))
    for row in profile['placements']:
        name, x, y = row['name'], row['x'], row['y']
        if not (0 <= x < width and 0 <= y < height and 0 <= row['probability'] <= 100):
            raise ValueError(f"Placement ngoài giới hạn: {profile['name']}")
        kind = fixed_map.get(name)
        tile = kinds[y * width + x]
        if (kind is None or row['probability'] != 100 or tile != 0 or (x, y) in occupied
                or x >= floor_width or y >= floor_height or len(fixed) >= 64
                or (kind == 145 and needle_placed)):
            omitted.append(row)
            continue
        fixed.append([y, x, kind])
        needle_placed |= kind == 145
        occupied.add((x, y))
    # This seed and density are design choices. Retain weighted pack row order
    # and duplicates; do not interpret excluded entries as another item.
    weights = [(hidden_map[name], weight) for name, weight in profile['drops']
               if name in hidden_map and weight > 0]
    boxes = [i for i, kind in enumerate(kinds)
             if kind == 2 and i % width < floor_width and i // width < floor_height]
    total = sum(weight for _, weight in weights)
    if boxes and total and not terrain.get('disable_bombs'):
        seed = bytes.fromhex(profile['payload_sha256'])
        if full_game_items is not None:
            budget = max(0, min(48, 64 - len(fixed)))
            target = min(len(boxes), budget, max(1, (len(boxes) * 9) // 20))
            ranked = sorted(boxes, key=lambda idx: sha(seed + struct.pack('<I', idx)))
            for slot, cell in enumerate(ranked[:target]):
                y, x = divmod(cell, width)
                roll = int(sha(seed + b'fg-item' + struct.pack('<I', slot)), 16) % total
                for kind, weight in weights:
                    if roll < weight:
                        hidden.append([y, x, kind])
                        break
                    roll -= weight
        else:
            y, x = divmod(boxes[int(sha(seed + b'cell'), 16) % len(boxes)], width)
            roll = int(sha(seed + b'item'), 16) % total
            for kind, weight in weights:
                if roll < weight:
                    hidden.append([y, x, kind])
                    break
                roll -= weight
    if len(fixed) + len(hidden) > 64:
        raise ValueError(f"Floor vượt giới hạn: {profile['name']}")
    return dict(fixed=fixed, hidden=hidden, omitted_placements=omitted)


def _f1e_popup(node, name):
    if node.tag != 'time' or node.attrib != {'ms': '0'} or len(node) != 1:
        return False
    popup = node[0]
    return (popup.tag == 'popup' and not len(popup) and popup.get('name') == name
            and popup.attrib.keys() == {'name', 'targetcx', 'targetcy', 'darkness'}
            and all(re.fullmatch(r'[0-9]+', popup.get(key)) for key in ('targetcx', 'targetcy', 'darkness')))


_F1E_OBJECT_CHILDREN = {
    'ScriptObjects': ('ScriptObject',),
    'ScriptObject': ('InitInfo', 'TriggerTable', 'ActionList'),
    'TriggerTable': ('Time',), 'Time': ('Trigger',), 'ActionList': ('Action', 'action'),
    'ItemTables': ('ItemTable',), 'ItemTable': ('Item',),
}
# These fields are inert. Exact values are checked only for the outer control
# nodes; nothing here is compiled into server-side actions.
_F1E_SCRIPT_FIELDS = {
    'InitInfo': ('centerbase collisionattr collisionbase collisionsize boss chatpos class diedropitemprob '
                 'diedropitemtable firepos fromstart gagebarpos image life lucci passtype pos type '
                 'noinfluencegameend hide item lockedattr avoidduration createappearsec getontheshipscore '
                 'getontheshipsec initappearcount killcnttobebadalien maxappearcount'),
    'Time': 'until', 'Trigger': 'actionlist type', 'ActionList': 'name next',
    'Action': 'class name pos00 func pos timeout time duration event userdist wait speed appeartime',
    'action': 'name say01 say02 selfdamage speed collisionbase collisionsize duration event func wait',
    'ItemTable': 'tablename index weight', 'Item': 'eateffect name weight',
    'cloud': 'cloudappearloop cloudappeartime cloudattacktime cloudmovetime',
    'numberofusers': 'count usercount', 'Respawn': 'col row', 'rideinfo': 'ridetype', 'Pos': 'col row',
    'Domain': 'gridrect index',
    'Match': ('comboruntime combostartkill combostarttime initialappearcount initialappeardelay '
              'sweepinggoldscore sweepingscore vs'),
    'Sweeping': 'combohaggardclass goldwriggleclass haggardclass wriggleclass',
}
_COLORING_FIELDS = frozenset(('groupIdx', 'regensecond', 'minboxcount', 'maxboxcount', 'combocount',
                              'comboIntervalTime', 'comboRunTime', 'scoreLevelGap', 'maxScoreLevel',
                              'timeLevelGap', 'maxTimeLevel'))
_F1E_OBJECT_LABELS = frozenset((
    '#샤크_부활', '#투명몬1', '#외계인', '#외계인꼬리', '#우주선', '#우주인',
    '#까칠이01', '#까칠이02 콤보용', '#꼬물이', '#황금꼬물이', '=' * 75, '=' * 96,
))


def _f1e_inert_tree(node, grammar):
    allowed = set(_F1E_SCRIPT_FIELDS.get(node.tag, '').split())
    if node.tag in ('Domain', 'InitInfo'):
        allowed.update(f'pos{i:02}' for i in range(18 if node.tag == 'InitInfo' else 12))
    fields = {key.lower() for key in node.attrib}
    if not fields <= allowed or len(fields) != len(node.attrib):
        return False
    for chunk in (node.text, *(child.tail for child in node)):
        if chunk and chunk.strip() and (node.tag != 'ScriptObjects' or any(
                line.strip() not in _F1E_OBJECT_LABELS for line in chunk.splitlines() if line.strip())):
            return False
    children = grammar.get(node.tag, ())
    return bool(len(node)) == bool(children) and all(
        child.tag in children and _f1e_inert_tree(child, grammar) for child in node)


def _f1e_coloring_xml(source):
    # Only quote decimal values of known fields in the one shipped leaf. Match
    # quoted strings as tokens so their contents never get rewritten.
    pattern = re.fullmatch(r'(<mapscript>\s*<ColoringPattern)(\s+[^<>]*?)(/\s*>\s*</mapscript>)', source)
    if pattern is None:
        return source
    fields = '|'.join(sorted(_COLORING_FIELDS))
    attrs = re.sub(rf'''"[^"]*"|'[^']*'|(\s+(?:{fields})\s*=\s*)([0-9]+)(?=\s|$)''',
                   lambda match: f'{match[1]}"{match[2]}"' if match[1] else match[0], pattern[2])
    return pattern[1] + attrs + pattern[3]


def _f1e_new_script(root, name):
    def no_text(node):
        return not (node.text or '').strip() and not (node.tail or '').strip()

    if not no_text(root) or any((child.tail or '').strip() for child in root):
        return False
    tags = tuple(child.tag for child in root)
    if name == _COLORING_MAP:
        return (tags == ('ColoringPattern',) and not len(root[0]) and no_text(root[0])
                and root[0].attrib.keys() == _COLORING_FIELDS
                and all(re.fullmatch(r'[0-9]+', value) for value in root[0].attrib.values()))
    if name in _AQUA_OBJECT_MAPS:
        return (tags == ('StageClearScript',)
                and tuple(child.tag for child in root[0]) == ('ItemTables', 'ScriptObjects')
                and _f1e_inert_tree(root[0], {**_F1E_OBJECT_CHILDREN,
                                             'StageClearScript': ('ItemTables', 'ScriptObjects')}))
    if name in _RETRO_SCRIPT_MAPS:
        popup, tag = _RETRO_SCRIPT_MAPS[name]
        return (tags == ('time', 'retroscript') and _f1e_popup(root[0], popup)
                and all(no_text(node) for node in root[0].iter())
                and _f1e_inert_tree(root[1], {
                    'retroscript': ('InitInfos',), 'InitInfos': (tag,),
                    tag: ('numberofusers', 'Respawn' if tag == 'cloud' else 'rideinfo'),
                }))

    option = 0
    if name in _RETRO_WRIGGLE_MAPS:
        if (tags[:1] != ('time',) or not _f1e_popup(root[0], 'RetroWriggle/Y2KWriggleStart')
                or not all(no_text(node) for node in root[0].iter())):
            return False
        option = 1
    if name in _RESCUE_ALIEN_MAPS:
        script = 'RescueAliensScript'
        children = ('InitInfos', 'ScriptObjects')
        grammar = {'InitInfos': ('InitInfo',), 'AppearPosList': ('Pos',), 'AppearActionList': ('Action',),
                   'ScriptObject': (*_F1E_OBJECT_CHILDREN['ScriptObject'], 'AppearPosList', 'AppearActionList')}
    else:
        script = 'WriggleScript'
        children = ('Domains', 'Matches', 'ItemTables', 'Sweeping', 'ScriptObjects')
        grammar = {'Domains': ('Domain',), 'Matches': ('Match',)}
    return (tags[option:] == ('MapScriptOption', script) and not len(root[option])
            and root[option].attrib == {'playTime': '90000'} and no_text(root[option])
            and tuple(child.tag for child in root[-1]) == children
            and _f1e_inert_tree(root[-1], {**_F1E_OBJECT_CHILDREN, **grammar, script: children}))


def f1e_bombs_disabled(raw, name, *, f1e=False):
    """Accept only the observed script shapes, without executing any script."""
    from kr_f1e_script_audit import map_tail_offset, parse_trailer

    def unsupported():
        return ValueError(f'Script ngoài adapter F1-e: {name}')

    trailer = parse_trailer(raw, map_tail_offset(raw))
    script = trailer['script']
    if trailer['groups'] or trailer['records']:
        raise unsupported()
    if name in _BIG_BATTLES:
        if script:
            raise unsupported()
        return False
    new_script = f1e and name in _F1E_NEW_SCRIPT_MAPS
    if not script or (not new_script and name not in (
            _AQUA_MARKERS | _LOVELY_ROOMS | _RETRO_POPUPS.keys() | _SPACE_MAPS | _PANGLAND_MAPS)):
        raise unsupported()
    source = script.rstrip(b'\0').decode('cp949')
    if new_script:
        # ElementTree drops declarations, processing instructions and unused
        # namespace attributes. Reject these before checking the live tree.
        xml = re.sub(r'<!--.*?-->', '', source, flags=re.S)
        if re.search(r'<[!?]|\sxmlns(?::[\w.-]+)?\s*=', xml):
            raise unsupported()
        if name == _COLORING_MAP:
            source = _f1e_coloring_xml(source.strip())
    if name in _LOVELY_ROOMS:
        # The shipped comment contains an internal "--" (invalid XML). Drop
        # only closed comments before requiring an exact live tree.
        source = re.sub(r'<!--.*?-->', '', source, flags=re.S)
    try:
        root = ET.fromstring(source.strip())
    except ET.ParseError as error:
        raise unsupported() from error
    if root.tag != 'mapscript' or root.attrib or not len(root):
        raise unsupported()
    if new_script:
        if not _f1e_new_script(root, name):
            raise unsupported()
        return False
    if name in _PANGLAND_MAPS:
        # Shipped PangLand06 contains a "##special attack" marker line beside <time>.
        for node in root.iter():
            for chunk in (node.text, node.tail):
                text_chunk = (chunk or '').strip()
                if text_chunk and not text_chunk.startswith('#'):
                    raise unsupported()
        if all(
            (ch.tag == 'ground' and not len(ch))
            or (ch.tag == 'limititemcount' and all(sub.tag == 'item' and not len(sub) for sub in ch))
            or (ch.tag == 'time' and all(sub.tag in {'bomb', 'ground', 'mp3', 'state', 'wave'} and not len(sub) for sub in ch))
            for ch in root
        ) and any(ch.tag == 'time' for ch in root):
            return False
        raise unsupported()
    if any((node.text or '').strip() or (node.tail or '').strip() for node in root.iter()):
        raise unsupported()
    if name in _SPACE_MAPS:
        if all(ch.tag == 'changetile' and all(sub.tag == 'position' and not len(sub) for sub in ch) for ch in root):
            return False
        raise unsupported()
    if len(root) != 1:
        raise unsupported()
    node = root[0]
    if name in _AQUA_MARKERS and node.tag == 'StageClearScript' and not node.attrib and not len(node):
        return False
    if name in _LOVELY_ROOMS and node.tag == 'mapscriptoption' and node.attrib == {'enablebomb': '0'} and not len(node):
        return True
    if name in _RETRO_POPUPS and _f1e_popup(node, _RETRO_POPUPS[name]):
        return False
    raise unsupported()


def _decode_soul_map(data):
    """Parse Soul map header/grid plus verified group/record trailer to exact EOF."""
    from kr_f1e_script_audit import map_tail_offset, parse_trailer

    tail_off = map_tail_offset(data)
    trailer = parse_trailer(data, tail_off)
    if trailer['script'] or not (trailer['groups'] or trailer['records']):
        raise ValueError('map parser không đọc hết payload')
    version, _, _, width, height, spawn_count = struct.unpack_from('<6i', data, 0)
    off = 80
    spawns = [list(struct.unpack_from('<2i', data, off + 8 * i)) for i in range(spawn_count)]
    off += 8 * spawn_count
    rect_count = struct.unpack_from('<i', data, off)[0]
    off += 4
    rects = [list(struct.unpack_from('<4i', data, off + 16 * i)) for i in range(rect_count)]
    off += 16 * rect_count
    stride = 2 if version == 1000 else 3
    cells = [list(struct.unpack_from(f'<{stride}i', data, off + i * stride * 4))
             for i in range(width * height)]
    off += width * height * stride * 4
    drop_count = struct.unpack_from('<i', data, off)[0]
    off += 4
    drops = []
    for _ in range(drop_count):
        item_name, off = text(data, off)
        drops.append([item_name, struct.unpack_from('<i', data, off)[0]])
        off += 4
    placement_header, count = struct.unpack_from('<2i', data, off)
    off += 8
    placements = []
    for _ in range(count):
        item_name, off = text(data, off)
        x, y, probability = struct.unpack_from('<3B', data, off)
        off += 3
        placements.append(dict(name=item_name, x=x, y=y, probability=probability))
    if off != tail_off:
        raise ValueError('map parser không khớp offset đuôi Soul')
    return dict(version=version, width=width, height=height, spawns=spawns,
                rectangles=rects, cell_fields=list(FIELDS[:stride]), cells=cells,
                drops=drops, placement_header=placement_header,
                placements=placements, scripted=False)


def _bula_tail_reference():
    raw = (Path(__file__).resolve().parents[1] / BULA_TAIL_EVIDENCE).read_bytes()
    if sha(raw) != _BULA_TAIL_EVIDENCE_SHA256:
        raise ValueError('Bằng chứng đuôi Bula không khớp SHA-256 của P228')
    return json.loads(raw)['bula_tail']['maps']


def validate_bula_tail(raw, name):
    """Trả phần trước đuôi và dữ liệu đuôi khớp P228; chỉ dùng để kiểm tra tĩnh."""
    from kr_f1e_script_audit import map_tail_offset, parse_trailer

    if name not in BULA_MAPS:
        raise ValueError(f'Map ngoài phạm vi kiểm tra Bula: {name}')
    expected = _bula_tail_reference()[name]
    try:
        offset = map_tail_offset(raw)
        trailer = parse_trailer(raw, offset)
        profile = decode_map(raw[:offset])
    except (ValueError, struct.error) as exc:
        raise ValueError(f'Cấu trúc đuôi Bula không hợp lệ: {name}') from exc

    script = trailer['script']
    records = [dict(name=key, x_u8=x, y_u8=y, i32=fields)
               for key, x, y, *fields in trailer['records']]
    tail = raw[offset:]
    report = dict(payload_sha256=sha(raw), payload_bytes=len(raw), tail_offset=offset,
                  tail_bytes=len(tail), tail_sha256=sha(tail), tail_hex=tail.hex(),
                  group_count=len(trailer['groups']), groups=trailer['groups'],
                  record_count=len(records), records=records,
                  script_length_u32=len(script), script_sha256=sha(script))
    if ((profile['version'], profile['width'], profile['height']) != (1000, 15, 13)
            or profile['placements'] or script or report != expected):
        raise ValueError(f'Payload hoặc đuôi Bula không khớp bằng chứng P228: {name}')
    return profile, report


def inspect_bula_maps(game, maps):
    """Đọc các map Bula từ pack đã pin và trả JSON kiểm tra, không tạo cache phòng."""
    if not maps or len(set(maps)) != len(maps) or not BULA_MAPS.issuperset(maps):
        raise ValueError('Chọn các map Bula khác nhau trong Bula00..04, Bula15 và Bula16')
    pins = {key: PACK_SHA256[key] for key in ('FxMap.idx', 'FxMap.idd')}
    with verified_packs(game, pins) as files:
        levels = Pack(files['FxMap.idx'], files['FxMap.idd'])
        rows = {name: validate_bula_tail(levels.read('Map/' + name), name)[1] for name in maps}
    return dict(build='KR00967', source='kr_static', status='confirmed',
                layout='group_record_tail', room_execution=False, maps=rows)


def _reject_bula_room_map(name):
    if name in BULA_MAPS:
        raise ValueError(f'Map Bula chỉ dùng để kiểm tra tĩnh: {name}')


def read_map(levels, name, code, *, f1, f1e=False):
    _reject_bula_room_map(name)
    raw = levels.read('Map/' + name)
    profile = _decode_soul_map(raw) if (f1 and not f1e and name in _SOUL_MAPS) else decode_map(raw)
    profile.update(name=name, map_code=code, payload_sha256=sha(raw))
    spawns = profile['spawns']
    width, height = (19, 17) if f1e and name in _BIG_BATTLES else (15, 13)
    if ((profile['width'], profile['height']) != (width, height)
            or (not f1e and profile['scripted'] and not (f1 and name == 'NXCL_Aqua01'))
            or not 2 <= len(spawns) <= 8
            or (f1e and len(spawns) != (4 if name in _F1E_FOUR_SPAWN_MAPS else 8))
            or any(not (0 <= x < width and 0 <= y < height) for x, y in spawns)
            or ((f1 or f1e) and len({tuple(pair) for pair in spawns}) != len(spawns))):
        raise ValueError(f'Map ngoài phạm vi phục vụ: {name}')
    if f1e:
        profile['adapter'] = F1E_ADAPTER
        if f1e_bombs_disabled(raw, name, f1e=True):
            profile['disable_bombs'] = True
    elif f1 and name == 'NXCL_Aqua01' and f1e_bombs_disabled(raw, name):
        raise ValueError(f'Map ngoài phạm vi phục vụ: {name}')
    return profile


def f1_rules(profile, table, *, f1e=False, full_game_items=None):
    rules = (terrain_for(profile, table) if profile['name'] in TERRAIN_SEEDS
             else f1_terrain_rules(profile, table, f1e=f1e))
    if f1e and profile.get('disable_bombs'):
        rules['terrain']['disable_bombs'] = True
    rules['floor'] = f1_floor(profile, rules['terrain'], f1e=f1e, full_game_items=full_game_items)
    return rules


def load_f2_maps(maps):
    """Chọn các map có catalog và census KR 00967 khớp nhau."""
    if (not 1 <= len(maps) <= 16 or len(set(maps)) != len(maps)
            or any(re.fullmatch(r'[A-Za-z0-9_]{1,64}', name) is None for name in maps)):
        raise ValueError('F2 cần 1–16 tên map KR khác nhau')
    try:
        evidence = Path(__file__).resolve().parents[1] / _F2_EVIDENCE
        raw = (evidence / 'f2-mode-catalog.json').read_bytes()
        catalog = json.loads(raw)
        census = json.loads((evidence / 'f2-f3-tile-grid-census.json').read_bytes())
        if (catalog['schema'] != 'kre.f2-mode-catalog.v1' or catalog['build'] != 'KR00967'
                or census['schema'] != 'kre.f2-f3-tile-grid-census.v1' or census['build'] != 'KR00967'
                or (census['source'], census['status']) != ('kr_static', 'confirmed')
                or census['input_sha256'][_F2_CATALOG_PATH] != sha(raw)
                or census.pop('body_sha256') != sha(encode(census)[:-1])
                or census['pack_sha256'] != {k: PACK_SHA256[k] for k in
                                            ('FxMap.idx', 'FxMap.idd', 'fx.idx', 'fx.idd')}):
            raise ValueError('Catalog và census F2 không khớp KR 00967')
        families = {}
        for family in catalog['families']:
            for row in family['maps']:
                name = row['name']
                if name in families:
                    raise ValueError(f'Tên map trùng trong catalog F2: {name}')
                families[name] = family['family']
        selected = {}
        for name in maps:
            family = families.get(name)
            if not isinstance(family, str):
                raise ValueError(f'Map không thuộc phạm vi F2: {name}')
            row = census['maps'][name]
            if row['grid'] != [15, 13]:
                raise ValueError(f'Lưới F2 phải là 15x13: {name}')
            if ((row['decode'], row['layout']) != ('exact', 'length_prefixed_tail')
                    and not (name in BULA_MAPS and (row['decode'], row['layout']) == ('partial', 'group_record_tail'))):
                raise ValueError(f'Payload map F2 chưa được giải mã đầy đủ: {name}')
            if row['unmapped_tiles'] != {} or row['terrain_constraints'] != []:
                raise ValueError(f'Map F2 có tile chưa ánh xạ hoặc địa hình chưa hỗ trợ: {name}')
            if name not in _F2_FAMILIES.get(family, ()):
                raise ValueError(f'Map chưa có trong allowlist adapter F2: {name}')
            if (re.fullmatch(r'[0-9a-f]{64}', row['payload_sha256']) is None
                    or row['version'] not in (1000, 1001) or type(row['scripted']) is not bool):
                raise ValueError(f'Metadata map F2 chưa hỗ trợ: {name}')
            selected[name] = dict(family=family, payload_sha256=row['payload_sha256'],
                                  version=row['version'], scripted=row['scripted'])
        return selected
    except (OSError, KeyError, TypeError) as exc:
        raise ValueError('Không đọc được catalog hoặc census F2 hợp lệ') from exc


def load_f3_maps(maps):
    """Chọn map F3 15x13 có trong allowlist và có địa hình sạch trong census KR."""
    if (not 1 <= len(maps) <= 16 or len(set(maps)) != len(maps)
            or any(re.fullmatch(r'[A-Za-z0-9_]{1,64}', name) is None for name in maps)):
        raise ValueError('F3 cần 1–16 tên map KR khác nhau')
    try:
        evidence = Path(__file__).resolve().parents[1] / _F2_EVIDENCE
        catalog_raw = (evidence / 'f3-pve-catalog.json').read_bytes()
        catalog = json.loads(catalog_raw)
        census = json.loads((evidence / 'f2-f3-tile-grid-census.json').read_bytes())
        if (catalog['schema'] != 'kre.f3-pve-catalog.v1' or catalog['build'] != 'KR00967'
                or census['schema'] != 'kre.f2-f3-tile-grid-census.v1' or census['build'] != 'KR00967'
                or (census['source'], census['status']) != ('kr_static', 'confirmed')
                or census['input_sha256'][_F3_CATALOG_PATH] != sha(catalog_raw)
                or census.pop('body_sha256') != sha(encode(census)[:-1])
                or census['pack_sha256'] != {k: PACK_SHA256[k] for k in
                                             ('FxMap.idx', 'FxMap.idd', 'fx.idx', 'fx.idd')}):
            raise ValueError('Catalog và census F3 không khớp KR 00967')
        families = {}
        for family in catalog['families']:
            for name in family['maps']['exact']:
                if name in families:
                    raise ValueError(f'Tên map trùng trong catalog F3: {name}')
                families[name] = family['family']
        ready = {row['family']: row['maps'] for row in census['families']['F3']
                 if row['priority'] == 'terrain_ready'}
        selected = {}
        for name in maps:
            family = families.get(name)
            full_family_map = name in _F3_FAMILIES.get(family, ()) and name in ready.get(family, ())
            if not full_family_map and name not in _F3_TERRAIN_READY_SUBSETS.get(family, ()):
                raise ValueError(f'Map không thuộc allowlist F3 terrain_ready: {name}')
            row = census['maps'][name]
            if (row['grid'] != [15, 13] or row['decode'] != 'exact'
                    or row['layout'] != 'length_prefixed_tail' or row['unmapped_tiles'] != {}
                    or row['terrain_constraints'] != []
                    or re.fullmatch(r'[0-9a-f]{64}', row['payload_sha256']) is None
                    or row['version'] not in (1000, 1001) or type(row['scripted']) is not bool):
                raise ValueError(f'Metadata map F3 chưa hỗ trợ: {name}')
            selected[name] = dict(family=family, payload_sha256=row['payload_sha256'],
                                  version=row['version'], scripted=row['scripted'])
        return selected
    except (OSError, KeyError, TypeError, json.JSONDecodeError) as exc:
        raise ValueError('Không đọc được catalog hoặc census F3 hợp lệ') from exc


def _f2_ground(key, data):
    # Giữ nguyên ID ô trong profile, kể cả nền đỏ/xanh của CAPong.
    if key.startswith(_BASEBALL_KART_UNMAPPED):
        return False
    if (expected := BASEBALL_KART_STATIC_TILES.get(key)) is not None:
        return expected[0] == 0 and data == expected
    if (_REMAIN_GROUND_D15.get(key) == data[15]
            and data[:15] == (*_GROUND, 1, 1, 0, 0, -1, 0, 0, 0, 0)):
        return True
    if (key.startswith(('Tile65_Ground/', 'Tile67_Ground/'))
            and data[:6] == _GROUND and 1 <= data[6] <= 15 and 1 <= data[7] <= 13
            and data[8:11] == (0, 0, -1) and data[11] == 0
            and data[12:15] == (0, 0, 0) and data[15] in (0, 1)):
        return True
    if key.startswith('Tile69_Ground/'):
        # +64/+68 đi sau các trường nền mà B9D8E0/EB48E0 đọc.
        return data[:17] == (0, 0, 0, 0, 0, 0, 1, 1, 0, 0, -1, 0, 0, 0, 0, 0, 8908730)
    if key in ('Tile26_Ground/Tile35', 'Tile26_Ground/Tile39'):
        size = (4, 2) if key.endswith('35') else (5, 6)
        return data == (0, 0, 0, 0, 0, 0, *size, 0, 0, -1, 0, 0, 0, 0, 64256, 0, 0)
    if key in ('Tile29_Ground/Icewater00', 'Tile29_Ground/R2_WoodRoad01', 'Tile29_Ground/R2_WoodRoad04'):
        return data == (0, 0, 0, 0, 0, 0, 1, 1, 0, 0, -1, 0, 0, 0, 0, 52224, 0, 0)
    if key.startswith(('Tile23_Ground/', 'Tile38_Ground/')):
        return (data[:6] == (0,) * 6
                and data[6:8] in ((1, 1), (5, 3))
                and data[8:15] == (0, 0, -1, 0, 0, 0, 0)
                and data[15:] in ((0, 1243736, 0), (0, 17602042, 53084256)))
    flags = {'Tile42_Ground/TileRed': 65536, 'Tile42_Ground/TileBlue': 131072}
    if key.startswith(('Tile00_Ground/', 'Tile01_Ground/', 'Tile05_Ground/')):
        tail = (52224, 0, 0)
    elif key.startswith('Tile26_Ground/'):
        tail = (64256, 0, 0)
    elif key.startswith('Tile21_Ground/'):
        tail = (0, 1243736, 0)
    elif key == 'Tile42_Ground/Tile00' or key in flags:
        tail = (flags.get(key, 0), 0, 0)
    elif key.startswith(('Tile02_Ground/', 'Tile22_Ground/')):
        tail = (0, 0, 0)
    elif key.startswith('Tile18_Ground/'):
        # Farm/field visuals carry render words at +60..+68; the initializer
        # still takes the same clear kind-0 path as the other ground tiles.
        return (data[:6] == (0,) * 6 and data[6:8] == (1, 1)
                and data[8:15] == (0, 0, -1, 0, 0, 0, 0)
                and data[15:] in ((4352, 9395096, 9395116), (0, 0, 0)))
    elif key.startswith('Tile20_Ground/'):
        return (data[:6] == (0,) * 6 and data[6:8] == (1, 1)
                and data[8:] == (0, 0, -1, 0, 0, 0, 0, 0, 1243736, 0))
    else:
        return False
    return (data[:6] == (0,) * 6 and data[6:8] in ((1, 1), (2, 1), (2, 2), (3, 2), (5, 3), (6, 6))
            and data[8:] == (0, 0, -1, 0, 0, 0, 0, *tail))


def _f2_object(key, data):
    """Trả kind, chiều rộng vật cản và cổng tia cho các dạng TileInfo đã đọc."""
    if _f23_unsupported_object(key):
        return None
    if (expected := BASEBALL_KART_STATIC_TILES.get(key)) is not None:
        if data != expected or expected[0] == 0:
            return None
        if expected[0] == 1:
            return 1, data[6], data[7], 0b1111
        if expected[0] == 3:
            return 0, 1, 1, 0b1111
        return 2, 1, 1, 0b1111
    if key in _F23_SMALL_DELTA_OBJECTS:
        return _f23_small_delta_object(key, data)
    if (data[:9] == (1, 0, 0, 0, 0, 0, 1, 1, 0) and data[10] == 0
            and (_TYPE1_BULA_OFFSET36.get(key) == data[9]
                 or (key.startswith('Tile15_Static/Rock') and data[9] == 0))):
        return 1, 1, 1, 0b1111
    kind, width, height = data[0], data[6], data[7]
    if (key.startswith('Tile38_Box/') and data[:9] == (2, 0, 0, 0, 0, 0, 0, height, 0)
            and height in (0, 1) and data[10:16] == (0,) * 6
            and data[16:] in ((3249658, 45157264), (19764730, 11575648))):
        return 2, 1, max(1, height), 0b1111
    if (key.startswith(('Tile23_Static/', 'Tile38_Static/')) and kind == 1
            and data[1:6] == (0,) * 5 and height == 1
            and data[8] in (0, 1) and data[9:11] == (0, 0)
            and data[11] in (0, 2010089472) and data[12:] == (0,) * 6):
        return 1, width, height, 0b1111
    if _F23_STATIC_RECORDS.get(key) == data:
        return 1, width, height, 0b1111
    if (key.startswith(('Tile65_Static/', 'Tile67_Static/'))
            and kind == 1 and data[1:6] == (0,) * 5 and data[8] in (0, 1)
            and data[9:12] == (0, 0, 0)
            and not any(data[12:])):
        return 1, width, height, 0b1111
    if key == 'TileTransParent_Static/Jump_Static' and data[:12] == (1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0):
        return 1, 1, 1, 0b1111
    if _R2_ICE_HOUSES.get(key) == data:
        return 0, 1, 1, 0b1111 if data[6] else 0
    if key in _ZOMBIE_PASS_B_NAMES and data == _ZOMBIE_PASS_B:
        return 0, 1, 1, 0b1010
    # Các mẫu tĩnh bổ sung đã qua census và có đủ trường vật lý cho F2.
    if ((key.startswith('Tile69_Static/Object') or key == 'Tile29_Passble/Icewater00')
            and data == (1, 0, 0, 0, 0, 0, 1, 1, *(0,) * 10)):
        return 1, 1, 1, 0b1111
    if (key in ('Tile03_Static/Block02', 'Tile29_Static/Tree02')
            and data == (1, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 1244184, 0, 18730216, 4274062, 18730216, 0, 0)):
        return 1, 1, 1, 0b1111
    if (key in ('Tile29_Static/R2_Penguin01', 'Tile29_Static/R2_Penguin02', 'Tile29_Static/R2_Penguin03',
                'Tile29_Static/R2_Penguin04', 'Tile29_Static/R2_Penguin05')
            and data[:6] == (1, 0, 0, 0, 0, 0) and (width, height) in ((1, 1), (2, 1))
            and data[8:] == (0, 0, 0, -858993664, *(0,) * 6)):
        return 1, width, height, 0b1111
    if (key.startswith('Tile69_Box/Block') and data[:17] == (2, *(0,) * 15, 8908730)):
        return 2, 1, 1, 0b1111
    if (key in ('Tile03_Box/BoxBlue', 'Tile03_Box/Safety00',
                'Tile29_Box/Box00', 'Tile29_Box/Box01', 'Tile29_Box/Box03')
            and data[:7] == (2, *(0,) * 6) and height in (0, 1) and data[8:] == (0,) * 10):
        return 2, 1, 1, 0b1111
    if kind == 1 and data[1:6] == (0,) * 5 and height in (1, 2) and width in (1, 2, 3, 4):
        if key in ('Tile42_Static/Block01', 'Tile42_Static/Block03'):
            tail = (0, int(key.endswith('03'))) + (0,) * 8
        elif key.startswith(('Tile21_Static/', 'Tile26_Static/')):
            tail = (0, 0, 0, 2010089472) + (0,) * 6
        elif key.startswith('Tile20_Static/'):
            if data[8:] == (0, 0, 0, 2010089472) + (0,) * 6:
                tail = data[8:]
            elif data[8:] == (1, 0, 0, 2010089472) + (0,) * 6:
                tail = data[8:]
            else:
                return None
        elif key.startswith('Tile22_Static/') and data[8:] in (
                (0, 0, 0, 12360960) + (0,) * 6,
                (0, 0, 0, 13177600) + (0,) * 6):
            tail = data[8:]
        elif key.startswith('Tile18_Static/') and data[8:] == (0, 0, 0, 1243648) + (0,) * 6:
            tail = data[8:]
        elif key.startswith('Tile00_Static/') and data[8:] == (
                0, 0, 0, 0, 0, 18730216, 4274062, 18730216, 0, 0):
            tail = data[8:]
        elif key.startswith('Tile01_Static/') and data[8:] == (
                0, 0, 0, 1244184, 0, 18730216, 4274062, 18730216, 0, 0):
            tail = data[8:]
        elif key.startswith('Tile02_Static/') and data[8:] == (
                0, 0, 0, -858993664, 0, 0, 0, 0, 0, 0):
            tail = data[8:]
        elif key in ('Tile05_Static/Rock02', 'Tile05_Static/Rock03'):
            tail = (0, 0, 0, 1244184, 0, 18730216, 4274062, 18730216, 0, 0)
        else:
            return None
        if data[8:] == tail:
            return 1, width, height, 0b1111
    if (kind == 2 and key.startswith(('Tile00_Box/', 'Tile01_Box/', 'Tile02_Box/', 'Tile65_Box/', 'Tile67_Box/',
                                      'Tile05_Box/', 'Tile18_Box/', 'Tile20_Box/',
                                      'Tile21_Box/', 'Tile22_Box/', 'Tile26_Box/'))
            and data[1:7] == (0,) * 6 and height in (0, 1) and data[8:] == (0,) * 10):
        return 2, 1, max(1, height), 0b1111
    if (key.startswith(('Tile65_Box/', 'Tile67_Box/')) and data[:6] == (2, 0, 0, 0, 0, 0)
            and data[8:16] == (0,) * 8):
        return 2, 1, 1, 0b1111
    if kind == 3 and data[1:6] == (0,) * 5:
        if (key.startswith(('Tile65_Passable/', 'Tile67_Passable/'))
                and data[6] == data[7] == data[8] in (_PASS_ALL, 16777472)):
            return 0, 1, 1, 0b1111
        if (key == 'Tile00_Passable/Herb00' and
                data[6:] == (16843009,) * 3 + (0, 0, 0, 0, 18730216, 0, 18730216, 0, 0)):
            return 0, 1, 1, 0b1111
        if (key in ('Tile21_Passible/Z_PassA01', 'Tile21_Passible/Z_PassA02') and
                data[6:] == (16843009,) * 3 + (0, 0, 0, 0, 9278848, 9278868, 20, 1243736, 0)):
            return 0, 1, 1, 0b1111
        if (key in ('Tile01_Passable/TentBlue', 'Tile01_Passable/TentOrange', 'Tile01_Passable/TentRed') and
                data[6:] == (16777472,) * 3 + (0, 0, 1, 0, 18730216, 0, 18730216, 0, 0)):
            return 0, 1, 1, 0b1010
    return None


def f2_terrain_rules(profile, table):
    names, tiles = table
    name = profile['name']
    width, height = profile['width'], profile['height']
    kinds, ray_ports = [0] * (width * height), [0b1111] * (width * height)
    spawn_cells = {y * width + x for x, y in profile['spawns']}
    for index, cell in enumerate(profile['cells']):
        row, col = divmod(index, width)
        for role, code in zip(profile['cell_fields'], cell, strict=True):
            if code == -1:
                continue
            key = names[code] if 0 <= code < len(names) else str(code)
            data = tiles.get(key) if 0 <= code < len(names) else None
            error = f'Tile F2 chưa ánh xạ: {name} ({col},{row}) {role} {key}'
            if data is None or len(data) != 18:
                raise ValueError(error)
            if role == 'overlay' and key.startswith(('Tile65_Deco/', 'Tile67_Deco/')) and data[0] == 4:
                continue
            if role == 'overlay' and key.startswith('Tile65_Static/') and data[0] == 4:
                continue
            if role == 'tile' and _f2_ground(key, data):
                continue
            obj = _f2_object(key, data) if role == 'object' else None
            if role == 'object' and key in _F2_COLORING_BOXES:
                expected = (2, 0, 0, 0, 0, 0, 0, 0, 0,
                            _F2_COLORING_BOXES[key], 0, 0, 0, 0, 0, 0, 3249658, 45157264)
                if data == expected:
                    obj = (2, 1, 1, 0b1111)
            if role == 'object' and key in _F2_STATIC_WALLS:
                if (data[0] == 1 and data[1:6] == (0,) * 5 and data[8] == 1
                        and data[9:11] == (0, 0) and data[11] == 2010089472
                        and data[12:] == (0,) * 6):
                    obj = (1, data[6], data[7], 0b1111)
            if obj is None:
                raise ValueError(error)
            kind, span, object_height, ports = obj
            covered = [r * width + c
                       for r in range(row - object_height + 1, row + 1)
                       for c in range(col, col + span)]
            if (row - object_height + 1 < 0 or col + span > width
                    or any(kinds[cell] for cell in covered)):
                raise ValueError(f'Footprint F2 vượt lưới hoặc chồng vật cản: {name} ({col},{row})')
            for cell in covered:
                kinds[cell] = kind
                ray_ports[cell] = ports
            if key == _F23_MOVEMENT_BLOCKER and index in spawn_cells:
                raise ValueError(f'Spawn F2 không nằm trên ô trống: {name}')
    if any(kinds[cell] or not ray_ports[cell] for cell in spawn_cells):
        raise ValueError(f'Spawn F2 không nằm trên ô trống: {name}')
    terrain = dict(width=width, height=height, kinds=kinds, map_sha256=profile['payload_sha256'],
                   seed_sha256=sha(bytes(kinds)))
    if any(ports != 0b1111 for ports in ray_ports):
        terrain['ray_ports'] = ray_ports
    return dict(terrain=terrain)


def read_f2_map(levels, name, code, evidence, table):
    try:
        raw = levels.read('Map/' + name)
        digest = sha(raw)
        if digest != evidence['payload_sha256']:
            raise ValueError('payload không khớp SHA-256 trong census')
        if name in BULA_MAPS:
            profile, _ = validate_bula_tail(raw, name)
        else:
            profile = decode_map(raw)
    except (KeyError, ValueError, struct.error) as exc:
        raise ValueError(f'Không giải mã được map F2 {name}: {exc}') from exc
    if (profile['width'], profile['height']) != (15, 13):
        raise ValueError(f'Lưới F2 phải là 15x13: {name}')
    if (profile['version'] != evidence['version'] or profile['scripted'] != evidence['scripted']
            or profile['rectangles']):
        raise ValueError(f'Bố cục map F2 chưa hỗ trợ: {name}')
    spawns = profile['spawns']
    min_spawns = 1 if evidence['family'].startswith('Popcade') else 2
    if (not min_spawns <= len(spawns) <= 8 or len(set(map(tuple, spawns))) != len(spawns)
            or any(not (0 <= x < 15 and 0 <= y < 13) for x, y in spawns)):
        raise ValueError(f'Tọa độ spawn map F2 không hợp lệ: {name}')
    # Các hàng item và cờ scripted là metadata gốc. Các placement/drop mà
    # census ghi chưa ánh xạ (Spring, Larva, Bomb, SuperMan...) được giữ
    # nguyên trong profile nhưng cố ý bỏ qua ở rules: chưa có contract mode
    # để biến chúng thành spawn server, nên không tự suy wire hoặc item.
    # Không tạo floor hay diễn giải script khi chỉ xuất hình học tĩnh.
    profile.update(name=name, map_code=code, payload_sha256=digest,
                   adapter=F2_ADAPTER, f2_family=evidence['family'])
    return profile, f2_terrain_rules(profile, table)


def read_f3_map(levels, name, code, evidence, table):
    """Đọc profile F3 và chỉ chiếu hình học tile đã được kiểm sạch."""
    _reject_bula_room_map(name)
    try:
        raw = levels.read('Map/' + name)
        digest = sha(raw)
        if digest != evidence['payload_sha256']:
            raise ValueError('payload không khớp SHA-256 trong census')
        profile = decode_map(raw)
    except (KeyError, ValueError, struct.error) as exc:
        raise ValueError(f'Không giải mã được map F3 {name}: {exc}') from exc
    if ((profile['width'], profile['height']) != (15, 13)
            or profile['version'] != evidence['version']
            or profile['scripted'] != evidence['scripted']
            or profile['rectangles']):
        raise ValueError(f'Bố cục map F3 chưa hỗ trợ: {name}')
    spawns = profile['spawns']
    min_spawns = 1 if evidence['family'].startswith('Popcade') else 2
    if (not min_spawns <= len(spawns) <= 8 or len(set(map(tuple, spawns))) != len(spawns)
            or any(not (0 <= x < 15 and 0 <= y < 13) for x, y in spawns)):
        raise ValueError(f'Tọa độ spawn map F3 không hợp lệ: {name}')
    # Giữ drop, placement và cờ scripted trong profile dưới dạng metadata.
    # Không chạy script hoặc chuyển các hàng vật phẩm thành floor rules.
    profile.update(name=name, map_code=code, payload_sha256=digest,
                   adapter=F3_ADAPTER, f3_family=evidence['family'])
    try:
        rules = f1_terrain_rules(profile, table, f1e=True)
    except ValueError as exc:
        raise ValueError(f'Địa hình F3 chưa hỗ trợ: {exc}') from exc
    # Giới hạn sức nổ của F1 thuộc luật trận, không nằm trong hình học tile F3.
    del rules['terrain']['maximum_power']
    return profile, rules


def _read_full_game_f2_or_f3_map(levels, name, code, items, table):
    is_f2 = name in _FULL_GAME_F2_SPECS
    family, version, scripted, expected_sha = (
        _FULL_GAME_F2_SPECS[name] if is_f2 else _FULL_GAME_F3_SPECS[name]
    )
    evidence = dict(family=family, version=version, scripted=scripted, payload_sha256=expected_sha)
    if is_f2 and name in BULA_MAPS:
        from kr_f1e_script_audit import map_tail_offset, parse_trailer
        raw = levels.read('Map/' + name)
        if sha(raw) != expected_sha:
            raise ValueError(f'Không giải mã được map F2 {name}: payload không khớp SHA-256')
        offset = map_tail_offset(raw)
        parse_trailer(raw, offset)
        profile = decode_map(raw[:offset])
        if ((profile['width'], profile['height']) != (15, 13)
                or profile['version'] != version or profile['scripted'] != scripted
                or profile['rectangles']):
            raise ValueError(f'Bố cục map F2 chưa hỗ trợ: {name}')
        profile.update(name=name, map_code=code, payload_sha256=expected_sha)
        rules = f2_terrain_rules(profile, table)
    elif is_f2:
        profile, rules = read_f2_map(levels, name, code, evidence, table)
    else:
        profile, rules = read_f3_map(levels, name, code, evidence, table)
    profile.pop('f2_family', None)
    profile.pop('f3_family', None)
    profile['adapter'] = 'f2f3-probe-r1'
    profile['pack_items'] = {row['name']: row['kind'] for row in items}
    rules['terrain']['maximum_power'] = 9
    rules['floor'] = dict(fixed=[], hidden=[])
    return profile, rules


def outputs(files, maps, measured, f1=False, *, f1e=False, f2_maps=None, f3_maps=None, full_game=False):
    def pack(name):
        return Pack(files[name + '.idx'], files[name + '.idd'])

    attr = pack('FxContents')
    all_items = parse_item_attr(attr.read('Attr/ItemAttr'))['items']
    items = [all_items[i] for i in ITEMS]
    if any(row['name'] != ITEMS[row['kind']] for row in items):
        raise ValueError('ItemAttr có ID khác KR 00967')
    full_game_items = (
        {row['name']: row['kind'] for row in all_items if row['kind'] in _FULL_GAME_FIXED_KINDS},
        {row['name']: row['kind'] for row in all_items if row['kind'] in _FULL_GAME_HIDDEN_KINDS},
    ) if full_game else None
    characters = {}
    seen = set()
    for entry in parse_bomber_attr(attr.read('Attr/BomberAttr')):
        key, group, speed, max_speed, cap, max_cap, power, max_power, *_ = entry['values']
        if key in seen or not 0 <= key <= 0x1fff:
            raise ValueError('BomberAttr có key trùng hoặc nằm ngoài wire KR 00967')
        seen.add(key)
        if key in F1_CHARACTERS:
            if not (0 <= group <= 8 and group not in (3, 4, 6)
                    and 1 <= speed <= max_speed <= 10 and 1 <= cap <= max_cap <= 10
                    and 1 <= power <= max_power <= 10):
                raise ValueError('BomberAttr có nhóm hoặc chỉ số ngoài phạm vi trận thường')
            characters[key] = dict(speed=speed, maximum_speed=max_speed, capacity=cap,
                                   maximum_capacity=max_cap, power=power, maximum_power=max_power)
    if not {0, 1} <= characters.keys():
        raise ValueError('BomberAttr thiếu khóa nền 0 hoặc 1')
    groups = parse_map_group(attr.read('Attr/MapGroup'))
    yield 'tables.json', dict(items=[{k: row[k] for k in ('kind', 'name', 'weight')} for row in items],
                              characters=characters,
                              map_groups=[dict(row, maps=[m for m in row['maps'] if m.rsplit('/', 1)[-1] in maps])
                                          for row in groups])
    levels = pack('FxMap')
    order = [name for name, *_ in levels.order if name.startswith('Map/')]
    table = load_tile_table(pack('fx')) if measured or f1 or f1e or f2_maps or f3_maps or full_game else None
    for name in maps:
        entry = 'Map/' + name
        if f2_maps is not None:
            if entry not in levels.entries:
                raise ValueError(f'Thiếu hoặc trùng entry map F2: {name}')
            profile, rules = read_f2_map(levels, name, order.index(entry), f2_maps[name], table)
            yield name + '.json', profile
            yield name + '.rules.json', rules
            continue
        if f3_maps is not None:
            if entry not in levels.entries:
                raise ValueError(f'Thiếu hoặc trùng entry map F3: {name}')
            profile, rules = read_f3_map(levels, name, order.index(entry), f3_maps[name], table)
            yield name + '.json', profile
            yield name + '.rules.json', rules
            continue
        if full_game and (name in _FULL_GAME_F2_SPECS or name in _FULL_GAME_F3_SPECS):
            if entry not in levels.entries:
                raise ValueError(f'Thiếu entry map full-game: {name}')
            profile, rules = _read_full_game_f2_or_f3_map(
                levels, name, order.index(entry), items, table
            )
            yield name + '.json', profile
            yield name + '.rules.json', rules
            continue
        use_f1e = f1e or (full_game and name in _FULL_GAME_F1E_MAPS)
        use_f1 = f1 or (full_game and not use_f1e and name not in G1)
        profile = read_map(levels, name, order.index(entry), f1=use_f1, f1e=use_f1e)
        profile['pack_items'] = {row['name']: row['kind'] for row in items}
        yield name + '.json', profile
        if f1 or f1e or full_game:
            yield name + '.rules.json', f1_rules(profile, table, f1e=use_f1e, full_game_items=full_game_items)
        elif measured and name in TERRAIN_SEEDS:
            yield name + '.rules.json', terrain_for(profile, table)


def expected_members(maps, measured, f1=False):
    return {'tables.json', *(name + '.json' for name in maps),
            *(name + '.rules.json' for name in maps if f1 or (measured and name in TERRAIN_SEEDS))}


def checked_cache(path, identity, pins, maps, measured, f1=False):
    if path.is_symlink() or not path.is_dir():
        raise ValueError('Thiếu cache hợp lệ; hãy chạy export')
    manifest_path = path / 'manifest.json'
    if (manifest_path.is_symlink() or not manifest_path.is_file()
            or manifest_path.stat().st_size > 524_288):
        raise ValueError('Thiếu manifest cache; hãy chạy export')
    manifest = json.loads(manifest_path.read_bytes())
    expected = expected_members(maps, measured, f1)
    if (not isinstance(manifest, dict) or manifest.get('identity') != identity
            or manifest.get('schema') != SCHEMA or manifest.get('packs') != pins
            or not isinstance(manifest.get('files'), dict) or set(manifest['files']) != expected
            or {p.name for p in path.iterdir()} != expected | {'manifest.json'}):
        raise ValueError('Manifest cache không khớp bản xuất')
    for name in expected:
        member = path / name
        if member.is_symlink() or not member.is_file() or member.stat().st_size > 524_288:
            raise ValueError(f'File cache không hợp lệ: {name}')
        if sha(member.read_bytes()) != manifest['files'][name]:
            raise ValueError(f'File cache sai hash: {name}; hãy bỏ cache lỗi rồi export lại')
    return manifest


def cache_identity(pins, maps, measured, f1=False, *, f1e=False, f2_maps=None, f3_maps=None, full_game=False):
    key = dict(schema=SCHEMA, packs=pins, maps=maps, measured=measured)
    if f1e:
        key['adapter'] = F1E_ADAPTER
    elif f1:
        key['adapter'] = 'f1-a-terrain-r5'
    elif f2_maps is not None:
        key.update(adapter=F2_ADAPTER, f2_maps=f2_maps)
    elif f3_maps is not None:
        key.update(adapter=F3_ADAPTER, f3_maps=f3_maps)
    elif full_game:
        key['adapter'] = 'full-game-r1'
    return sha(encode(key))


@contextmanager
def verified_packs(game, pins=PACK_SHA256, pack_files=None):
    with ExitStack() as stack:
        files = {}
        for name, digest in pins.items():
            path = game / name if pack_files is None else pack_files[name]
            if not path.is_file() or path.is_symlink():
                raise ValueError(f'Thiếu pack KR 00967: {name}')
            stream = stack.enter_context(path.open('rb'))
            if not stat.S_ISREG(os.fstat(stream.fileno()).st_mode) or file_sha(stream) != digest:
                raise ValueError(f'Pack không khớp KR 00967 (SHA-256): {name}')
            files[name] = stream
        yield files


def export(game, cache, *, pins=PACK_SHA256, maps=MAPS, measured=True, f1=False, f1e=False, f2=False, f3=False,
           pack_files=None, full_game=False, full_game_maps=None):
    """Chỉ dùng pins khác qua API kiểm thử; catalog thử có giới hạn."""
    if f1 and f1e:
        raise ValueError('Chỉ chọn một adapter F1-a hoặc F1-e')
    if f2 and (f1 or f1e):
        raise ValueError('Không dùng adapter F2 cùng F1-a hoặc F1-e')
    if f3 and (f1 or f1e or f2):
        raise ValueError('Không dùng adapter F3 cùng F1-a, F1-e hoặc F2')
    if full_game:
        if f1 or f1e or f2 or f3 or not measured:
            raise ValueError('full-game dùng danh mục map riêng và không kết hợp adapter khác')
        maps = FULL_GAME_MAPS if full_game_maps is None else tuple(full_game_maps)
        if (not 2 <= len(maps) <= 1024 or len(set(maps)) != len(maps)
                or any(not isinstance(name, str) or not name.isascii()
                       or not 1 <= len(name) <= 64
                       or not all(char.isalnum() or char == '_' for char in name)
                       for name in maps)):
            raise ValueError('full-game cần 2–1024 tên map KR khác nhau')
    if (f1 or f1e) and (not 1 <= len(maps) <= 16 or len(set(maps)) != len(maps)
               or any(not 1 <= len(name) <= 64 or not name.isascii()
                      or not all(c.isalnum() or c == '_' for c in name) for name in maps)):
        raise ValueError(f'{"F1-e" if f1e else "F1-a"} cần 1–16 tên map KR khác nhau')
    f2_maps = load_f2_maps(maps) if f2 else None
    f3_maps = load_f3_maps(maps) if f3 else None
    game = game.resolve(strict=True)
    if cache.is_symlink():
        raise ValueError('Cache không được là symlink')
    cache = cache.resolve()
    if cache.is_relative_to(game):
        raise ValueError('Cache phải nằm ngoài thư mục game chỉ đọc')
    identity = cache_identity(pins, maps, measured, f1, f1e=f1e, f2_maps=f2_maps, f3_maps=f3_maps,
                              full_game=full_game)
    dest = cache / identity
    with_rules = f1 or f1e or f2 or f3 or full_game
    with verified_packs(game, pins, pack_files) as files:
        if dest.exists() or dest.is_symlink():
            checked_cache(dest, identity, pins, maps, measured, with_rules)
            return dest, True
        cache.mkdir(mode=0o700, parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix='.export-', dir=cache) as work:
            temp = Path(work) / 'data'
            temp.mkdir(mode=0o700)
            hashes = {}
            for name, value in outputs(files, maps, measured, f1, f1e=f1e, f2_maps=f2_maps, f3_maps=f3_maps,
                                       full_game=full_game):
                data = encode(value)
                (temp / name).write_bytes(data)
                hashes[name] = sha(data)
            if any(file_sha(stream) != pins[name] for name, stream in files.items()):
                raise ValueError('Pack đã đổi trong lúc xuất')
            (temp / 'manifest.json').write_bytes(encode(dict(schema=SCHEMA, identity=identity,
                                                             packs=pins, files=hashes)))
            checked_cache(temp, identity, pins, maps, measured, with_rules)
            try:
                temp.rename(dest)
            except OSError:
                if not dest.is_dir():
                    raise
                checked_cache(dest, identity, pins, maps, measured, with_rules)
                return dest, True
    return dest, False


def prebuilt(path, *, pins=None, maps=None, measured=True, full_game=False, selected_maps=None):
    """Kiểm bản JSON xuất sẵn đi kèm repo/gói, không cần thư mục game.

    Mỗi phạm vi dùng thư mục export riêng (G1/F1 hoặc full-game), được phép
    commit theo docs/evidence/owner-directives/pack-data-rights.json. Hằng số
    được đọc lúc gọi để gói thử với pack giả vẫn kiểm theo pin của chính nó.
    """
    pins = PACK_SHA256 if pins is None else pins
    maps = MAPS if maps is None else tuple(maps)
    path = Path(path)
    if path.is_symlink():
        raise ValueError('Dữ liệu JSON đóng sẵn không được là symlink')
    if full_game:
        full_game_maps(path, pins=pins, measured=measured, selected_maps=selected_maps)
    else:
        checked_cache(path, cache_identity(pins, maps, measured), pins, maps, measured)
    return path.resolve(strict=True)


def full_game_maps(path, *, pins=None, measured=True, selected_maps=None):
    """Kiểm catalog full-game mặc định hoặc danh sách map QA đã pin."""
    pins = PACK_SHA256 if pins is None else pins
    maps = FULL_GAME_MAPS if selected_maps is None else tuple(selected_maps)
    identity = cache_identity(pins, maps, measured, full_game=True)
    checked_cache(path, identity, pins, maps, measured, f1=True)
    return maps


def refresh_prebuilt(game, out, *, full_game=False, full_game_maps=None):
    """Xuất lại dữ liệu JSON đóng sẵn từ client KR chỉ đọc (dev/build)."""
    out = Path(out)
    if out.is_symlink() or (out.exists() and not out.is_dir()):
        raise ValueError('Đích dữ liệu JSON đóng sẵn phải là thư mục thường')
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.pack-data-', dir=out.parent) as work:
        cache, _ = export(game, Path(work) / 'cache', full_game=full_game,
                           full_game_maps=full_game_maps)
        if out.exists():
            for child in out.iterdir():
                if child.is_symlink() or not child.is_file() or child.suffix != '.json':
                    raise ValueError(f'Thư mục dữ liệu chỉ chứa file JSON phẳng: {child.name}')
            for child in out.iterdir():
                child.unlink()
        else:
            out.mkdir()
        for source in sorted(cache.iterdir()):
            (out / source.name).write_bytes(source.read_bytes())
    return prebuilt(out, full_game=full_game, selected_maps=full_game_maps)


# Deterministic non-copyrighted geometric HiddenCatch puzzle specifications (381x436 board).
HIDDEN_CATCH_PUZZLE_SPECS = {
    'HCPuzzle01': (
        (0, 322, 129, 36, (255, 70, 90)),
        (1, 210, 129, 36, (60, 210, 255)),
        (2, 100, 129, 36, (255, 215, 40)),
        (3, 100, 270, 36, (110, 240, 120)),
        (4, 240, 270, 36, (210, 110, 255)),
    ),
    'HCPuzzle02': (
        (0, 322, 129, 36, (255, 130, 50)),
        (1, 210, 129, 36, (80, 230, 190)),
        (2, 100, 129, 36, (255, 80, 180)),
        (3, 100, 270, 36, (90, 170, 255)),
        (4, 240, 270, 36, (250, 240, 80)),
    ),
}


def _encode_baseline_jpeg_rgb(width, height, block_rgb_fn):
    """Build a baseline 4:4:4 RGB/YCbCr JPEG in pure stdlib (for CDataJpg / ijl15.dll)."""
    # Annex K DC Huffman codes for categories 0..11:
    dc_bits = bytes((0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0))
    dc_vals = bytes(range(12))
    dc_huff = [
        (0b00, 2), (0b010, 3), (0b011, 3), (0b100, 3), (0b101, 3), (0b110, 3),
        (0b1110, 4), (0b11110, 5), (0b111110, 6), (0b1111110, 7),
        (0b11111110, 8), (0b111111110, 9),
    ]
    # Minimal AC Huffman table where EOB (0x00) = 1-bit code '0' and 0x01 = '10'
    ac_bits = bytes((1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0))
    ac_vals = bytes((0x00, 0x01))

    scan = bytearray()
    bit_buf = 0
    bit_cnt = 0

    def put_bits(val, nbits):
        nonlocal bit_buf, bit_cnt
        bit_buf = (bit_buf << nbits) | (val & ((1 << nbits) - 1))
        bit_cnt += nbits
        while bit_cnt >= 8:
            bit_cnt -= 8
            b = (bit_buf >> bit_cnt) & 0xFF
            scan.append(b)
            if b == 0xFF:
                scan.append(0x00)

    prev_dc = [0, 0, 0]
    blocks_x = (width + 7) // 8
    blocks_y = (height + 7) // 8
    for by in range(blocks_y):
        for bx in range(blocks_x):
            r, g, b = block_rgb_fn(bx * 8, by * 8)
            y_val = round(0.299 * r + 0.587 * g + 0.114 * b) - 128
            cb_val = round(128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b) - 128
            cr_val = round(128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b) - 128
            for comp_idx, level in enumerate((y_val, cb_val, cr_val)):
                dc = max(-1023, min(1023, level * 8))
                diff = dc - prev_dc[comp_idx]
                prev_dc[comp_idx] = dc
                mag = abs(diff)
                cat = mag.bit_length()
                code, clen = dc_huff[cat]
                put_bits(code, clen)
                if cat:
                    put_bits(diff if diff > 0 else (diff + (1 << cat) - 1), cat)
                put_bits(0, 1)  # AC EOB (0x00)

    if bit_cnt:
        put_bits((1 << (8 - bit_cnt)) - 1, 8 - bit_cnt)

    def seg(marker, payload):
        return b'\xff' + bytes((marker,)) + struct.pack('>H', len(payload) + 2) + payload

    out = bytearray(b'\xff\xd8')
    out.extend(seg(0xE0, b'JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00'))
    out.extend(seg(0xDB, b'\x00' + b'\x01' * 64))
    out.extend(seg(0xDB, b'\x01' + b'\x01' * 64))
    out.extend(seg(0xC0, struct.pack('>BHHB', 8, height, width, 3) + b'\x01\x11\x00\x02\x11\x01\x03\x11\x01'))
    out.extend(seg(0xC4, b'\x00' + dc_bits + dc_vals))
    out.extend(seg(0xC4, b'\x01' + dc_bits + dc_vals))
    out.extend(seg(0xC4, b'\x10' + ac_bits + ac_vals))
    out.extend(seg(0xC4, b'\x11' + ac_bits + ac_vals))
    out.extend(seg(0xDA, b'\x03\x01\x00\x02\x11\x03\x11\x00\x3f\x00'))
    out.extend(scan)
    out.extend(b'\xff\xd9')
    return bytes(out)


def _encode_i16_solid_or_striped_bgr(width, height, pixel_fn):
    """Build a minimal valid CDataI16Alpha v2 24-bit BGR sprite blob without external deps."""
    color = bytearray(b'\xc0')
    total = width * height
    pos = 0
    while pos < total:
        y0, x0 = divmod(pos, width)
        r0, g0, b0 = pixel_fn(x0, y0)
        bgr0 = bytes((b0, g0, r0))
        run = 1
        while run < 63 and pos + run < total:
            yn, xn = divmod(pos + run, width)
            if pixel_fn(xn, yn) != (r0, g0, b0):
                break
            run += 1
        if run >= 2:
            color.append(0x40 | run)
            color.extend(bgr0)
        else:
            color.append(1)
            color.extend(bgr0)
        pos += run
    header = struct.pack('<4I', 1, 2, 1, 0)
    sizes = struct.pack('<2I', height, width)
    frame = struct.pack('<12I', 0, 0, 0xFFFFFFFF, 0, 0, 0, width, height, width, height, 0, 0)
    return header + sizes + frame + struct.pack('<I', len(color)) + bytes(color)


def _encrypt_pack_idx(plain, key=0x05B201FC):
    count, tail = divmod(len(plain), 4)
    words = struct.unpack_from(f'<{count}I', plain)
    cipher = [words[0] ^ key] + [words[i] ^ words[i - 1] for i in range(1, count)] if count else []
    out = bytearray(struct.pack(f'<{count}I', *cipher))
    last = words[-1] if words else key
    for i in range(tail):
        out.append(plain[4 * count + i] ^ ((last >> (8 * i)) & 0xFF))
    return bytes(out)


def _build_procedural_hiddencatch_entries(pak_name='HCPuzzle01'):
    spots = HIDDEN_CATCH_PUZZLE_SPECS.get(pak_name, HIDDEN_CATCH_PUZZLE_SPECS['HCPuzzle01'])

    def base_block_rgb(x, y):
        if x < 8 or x >= 368 or y < 8 or y >= 424:
            return (42, 98, 172)
        if 180 <= x < 196 or 208 <= y < 224:
            return (150, 198, 236)
        band = (x // 32 + y // 32) % 2
        return (222, 240, 254) if band == 0 else (192, 224, 248)

    entries = [(f'{pak_name}/Base', _encode_baseline_jpeg_rgb(381, 436, base_block_rgb))]
    for diff_id, _cx, _cy, _rad, (cr, cg, cb) in spots:
        def badge_px(x, y, c=(cr, cg, cb)):
            if x < 3 or x >= 29 or y < 3 or y >= 29:
                return (25, 35, 55)
            return c
        entries.append((f'{pak_name}/Wrong_{diff_id:02d}', _encode_i16_solid_or_striped_bgr(32, 32, badge_px)))
    entries.sort(key=lambda item: item[0].lower())
    return spots, entries


def write_procedural_hiddencatch_pack(ndadata_dir, pak_name='HCPuzzle01'):
    """Write a non-copyrighted geometric ndadata/<pak_name>.{pak,idx,idd} pack for HiddenCatch."""
    spots, entries = _build_procedural_hiddencatch_entries(pak_name)
    out_dir = Path(ndadata_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    idd = bytearray()
    idx_plain = bytearray(struct.pack('<3I', 0, 15, len(entries)))
    for name, blob in entries:
        nb = name.encode('ascii')
        idx_plain.extend(struct.pack('<i', len(nb)))
        idx_plain.extend(nb)
        idx_plain.extend(struct.pack('<4I', len(idd), len(blob), 0, 0))
        idd.extend(blob)

    (out_dir / f'{pak_name}.pak').write_bytes(b'PAK\x00')
    (out_dir / f'{pak_name}.idd').write_bytes(idd)
    (out_dir / f'{pak_name}.idx').write_bytes(_encrypt_pack_idx(idx_plain))
    return spots


def inject_procedural_hiddencatch_into_pack(idx_path, idd_path, pak_names=('HCPuzzle01', 'HCPuzzle02')):
    """Append procedural HiddenCatch entries into a scratch FxHiddenCatch.{idx,idd} copy."""
    inject_procedural_hiddencatch_shared(idd_path, [idx_path], pak_names=pak_names)


def inject_procedural_hiddencatch_shared(idd_path, idx_paths, pak_names=('HCPuzzle01', 'HCPuzzle02')):
    """Append procedural HiddenCatch entries once to a shared FxHiddenCatch.idd and update all idx files."""
    idd_file = Path(idd_path)
    idd_size = idd_file.stat().st_size
    extra_idd = bytearray()
    added_records = []
    for pak_name in pak_names:
        _spots, entries = _build_procedural_hiddencatch_entries(pak_name)
        for name, blob in entries:
            nb = name.encode('ascii')
            added_records.append((nb, (idd_size + len(extra_idd), len(blob), 0, 0)))
            extra_idd.extend(blob)

    with idd_file.open('ab') as handle:
        handle.write(extra_idd)

    for idx_path in idx_paths:
        idx_file = Path(idx_path)
        raw_idx = idx_file.read_bytes()
        orig_key = struct.unpack_from('<I', raw_idx, 0)[0]
        plain = decrypt_idx(raw_idx)
        first, ver, count = struct.unpack_from('<3I', plain, 0)
        if first != 0:
            raise ValueError('expected v15 pack index header')
        off = 12
        records = {}
        for _ in range(count):
            nlen = struct.unpack_from('<i', plain, off)[0]
            off += 4
            nb = bytes(plain[off:off + nlen])
            off += nlen
            f4 = struct.unpack_from('<4I', plain, off)
            off += 16
            records[nb.lower()] = (nb, f4)
        for nb, f4 in added_records:
            records[nb.lower()] = (nb, f4)
        sorted_recs = [records[k] for k in sorted(records)]
        new_plain = bytearray(struct.pack('<3I', 0, ver, len(sorted_recs)))
        for nb, f4 in sorted_recs:
            new_plain.extend(struct.pack('<i', len(nb)))
            new_plain.extend(nb)
            new_plain.extend(struct.pack('<4I', *f4))
        idx_file.write_bytes(_encrypt_pack_idx(new_plain, key=orig_key))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--game-dir', type=Path, help='Thư mục game KR 00967, chỉ đọc')
    target = parser.add_mutually_exclusive_group(required=True)
    target.add_argument('--cache', type=Path, help='Cache theo identity của bản xuất')
    target.add_argument('--prebuilt-out', type=Path,
                        help='Ghi đè thư mục dữ liệu JSON đóng sẵn, server/pack-data/g1 hoặc server/pack-data/full-game với --full-game')
    target.add_argument('--check-prebuilt', type=Path, help='Chỉ kiểm dữ liệu JSON đóng sẵn')
    target.add_argument('--inspect-bula', action='append', metavar='MAP',
                        help='In JSON đuôi Bula đã kiểm; lặp lại cho nhiều map, không tạo cache phòng')
    adapter = parser.add_mutually_exclusive_group()
    adapter.add_argument('--f1-map', action='append', help='Tên map F1-a chính xác; lặp lại tối đa 16 lần')
    adapter.add_argument('--f1e-map', action='append', help='Tên map F1-e chính xác; lặp lại tối đa 16 lần')
    adapter.add_argument('--f2-map', action='append', help='Tên map F2 trong allowlist; lặp lại tối đa 16 lần')
    adapter.add_argument('--f3-map', action='append', help='Tên map F3 terrain_ready; lặp lại tối đa 16 lần')
    adapter.add_argument('--full-game', action='store_true', help='Xuất hoặc kiểm danh mục full-game')
    parser.add_argument('--full-game-map', action='append',
                        help='Tên map full-game đã pin cho QA; lặp lại ít nhất hai lần')
    args = parser.parse_args()
    if (args.check_prebuilt is None) != (args.game_dir is not None):
        parser.error('--game-dir bắt buộc khi xuất và không dùng với --check-prebuilt')
    if (args.f1_map or args.f1e_map) and args.cache is None:
        parser.error('--f1-map và --f1e-map chỉ dùng với --cache')
    if args.f2_map and args.cache is None:
        parser.error('--f2-map chỉ dùng với --cache')
    if args.f3_map and args.cache is None:
        parser.error('--f3-map chỉ dùng với --cache')
    if args.full_game_map and not args.full_game:
        parser.error('--full-game-map chỉ dùng với --full-game')
    try:
        if args.inspect_bula:
            print(encode(inspect_bula_maps(args.game_dir, args.inspect_bula)).decode(), end='')
            return
        if args.check_prebuilt is not None:
            path, reused = prebuilt(args.check_prebuilt, full_game=args.full_game,
                                    selected_maps=args.full_game_map), True
        elif args.prebuilt_out is not None:
            path, reused = refresh_prebuilt(args.game_dir, args.prebuilt_out, full_game=args.full_game,
                                            full_game_maps=args.full_game_map), False
        else:
            path, reused = export(args.game_dir, args.cache,
                                  maps=args.f1_map or args.f1e_map or args.f2_map or args.f3_map or MAPS,
                                  f1=bool(args.f1_map), f1e=bool(args.f1e_map),
                                  f2=bool(args.f2_map), f3=bool(args.f3_map), full_game=args.full_game,
                                  full_game_maps=args.full_game_map)
    except (OSError, ValueError, KeyError, IndexError, struct.error, ET.ParseError) as exc:
        parser.exit(1, f'Không thể xuất pack KR 00967: {exc}\n')
    print(json.dumps(dict(cache=str(path), reused=reused)))


if __name__ == '__main__':
    main()
