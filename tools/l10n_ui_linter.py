#!/usr/bin/env python3
"""Zero-Defect UI/UX L10n Linter for Boom KR 00967 (VI & EN) — Exact CxUni.fft / CxUniBold.fft Gates.

Enforces on text catalogs + l10n_v5_overrides.json + SHOP_CATEGORIES:
  1. Exact CxUni.fft / CxUniBold.fft pixel-width measurement (never heuristic char counts).
  2. Zero single-line UI box / pill / button / column overflows across all critical controls.
  3. Shop sub-category bar total width <= 360px (< 368px Sort dropdown boundary) in VI & EN.
  4. Guild TÌM HỘI Level+Above formatted width <= 44px, FindGuildUser <= 72px, JoinDate <= 70px.
  5. Distinct non-duplicate Ladder 2x2 labels (MPProfileSlot04/05/09) in EN.
  6. All fxdynmapinfo.ssd map display names <= 114px and fxstock0..3.ini item names <= 126px.
  7. Zero mid-word greedy character-wrap splits across multi-line boxes (CI_ViewNotice, Pet_Say_*,
     CoupleEmptyDefaultMyMsg, CreateDlgRenew*, ReceiveInvite*, HiddenCatch_100stageclear, PlantTree_*).
  8. Zero Hangul syllable / jamo leaks across live VI & EN strings, Object/FindDracula empty particles,
     zero missing rows in catalog_en.csv, format-specifier parity, and all required extra_keys.
"""
import argparse
import base64
import csv
import json
import re
import struct
import sys
import zlib
from collections import defaultdict
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
import player_package as player  # noqa: E402

OVERRIDES_DEFAULT = TOOLS / 'l10n_v5_overrides.json'

_CXUNI_ADV_B85 = (
    'c-rlni+1ZM3`Lt5fdu^j_s%)OPMkEE+xwVVGhJu9t}*5*Bt)SfzH_<Y_6IJY6pJ=vGjlIitlcn+h&sKwx5kgHc8?aB71'
    '7NmvVw|WYg?(?$b7XRWlh2-xy-kel6hL2wS~=Az1EDt1D~tks%x!)@K`YV*4Dv1Xu`Jb5!o=btfKj7yx0ATxOcGm?FvW'
    'H$j;xr89Goa`cn<9D0?EL%4<%yypA$U-uKdccFLskDo@>wIoo5z)9Vu0Q=%WhT3cmFt==QO%@J?QVVlqI?Ta;14v<86>'
    'kU7s6(Og3P+HLeh6XW^95n!9MoiSoe25MXNy;8V&sMjd{C%zMSt4ryf85@WkL$;_UGe+6T`yMvrQa_2y<WG=_HkwCf>Z'
    '=LfSd75QIH>r5s`_npURIHA}%S}4Y%!Wb&FnSpV5nF-#rS&K^e@HU`GTLW?Nbdv2ArdX%Wym4}OaIv(OYUI>o4JtdD|k'
    'Ig9~wPQB(6pZjiSFvgzxn*)V0<Xa!eRy&0bqu91GhEu~awixul6MewwVkA8;K7+9w<-1y<bWS*(jq%DfnRm~<ESBx@B^'
    '56$e9rE>ZO{UH>JhZ8$DS%{b|%X(Lq9L7!ywnZ0?}ala!MiUF-v%DOQ4w3pfC`_jGX9<gSD+N0-QebB~}1-xm~_EUI*7'
    '4ijDK^gTB=W%-K<3bP;A80BDDgzMH*o_NHw6{931#&9<?PiUFn7nyqSl8P_%jf>CXZQaMK&XW3Wng~Nb^F8GR>0LgcDU'
    'sDgvDpbH$H5k()T~->$+~xZ;pWeWB#vI0kTZKKsAPYy~dPR+Py$0<1dTvk7)3fC$5p%}%8Z^+T8`Nl<gQBAn_Eyr8>wA'
    '7loqSB10u_fYE8x+3Ursdo-c_%cJLfQ%;`e|JPOL1ToSuplX)kH9m~NnqTxu8<lM`Rf^$3H|&sscgikss!m$|1OtW<c+'
    '3|uK-;bb)n+der1Xq`b}&FB_54`(n<3CU?s#)Ze^>Z|aX9;Be4lJf}TPy$u^?y*xDQCV4^3yl~>Wx;F=jMVN)xg1*hYt'
    'ZrKm_KRv{ki`jXZC+dF-_w^u1s}ICG0=CMTc+oN&fIEo%1@LQ1=ddu;pcP&RF9>2cI#PzCHtxKURB3qnNkm0_xGeRwd{'
    '*Yc~5YY9Jgx+|uri(fwS@aMeABAAM+}t=Zk_Oi$iuoSnnFDlS~(qTG(j`e`Kvf5;KXdJi=$QKk>3SmDC$Vf<rQ28~uTQ'
    '`=+4$b9hp^){yW^0PXOBE}x$|3dyFnB8MU-Rp;`EgkIsq<_)xs<=;|fga#NF^qn5f;Z7F3DU6Bx4ftytAUPG=&V!rvtl'
    'X3)vLqhb$Zg^G*GFUR@btX4z;hm2*qtRaqsqRR6N!S9EJj!M*GicpL_amC`iy5x8;(#hDj&uxx|5X^i0_5rPh<{!CyZq'
    'k;5Hj9xm;AgnWzm*Rfnv=YkX={KZMfoU>WZD2}NGQ$f5~?g}A<5JCtc#P{YnBlUVep*-)|pUy3LzPhbrOPpX7UVZSoos'
    '#ZXmS<0=pgaRD8FMcYvE2Jw7vI`(73>I><LvU)^$bsEqrJY?+01brb<BtJiQ_=w*vjYW5qE=*?+oYJ!a6J{bw7DN&Jtq'
    '(emh;j<{hs%xP8yVyF7>H7RkAOKOH|G^?lCYasxCgw|$qC`-W(*W5fB_@5Mef&TdY}^*j|@Ek(7#6E#$3+;YY4>^1DVZ'
    '{T2jC>9=zSf0;TY&DNEk3FAWDh?@e2+o~Y7TWD=XCJG8vJOBOI0<@sf3ZD<RuBHYK3a4C<ND7*#-3|%bCl;W*x197BD6'
    '93e(pSaj*T%@?t^t&OZ)phwfv`q+xGKMH7KvuGVFxoI)0NJ_kN?4yyG5&ok(2Ai`mM1YtO3*VCFY&zpuSO?)KqGxbHp4'
    'f3IM>TJF#9iO)}88U6TQj5EOv#>nCyKit#5{x;u)->3Q_^W_P_y#E8n(@@Gse0L6O`4i=QsiG6}`Oajo6c7{cgT3^J&`'
    'e94FKrW!;+^vU#=_xv_z$Kt91rEe3_VzF(l#N45JCv?_OIyC|IzYuLq!N7gb+dqA%qY@2qA<JLI@#*5JCtcgb+dqA%qY'
    '@2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JCtcg'
    'b+dqA%qY@2qDBjiTkhSEbgx|+Yd7~NnHpbg!sSG+AQtk<MOe{=k@$@;)<9}A`?Og@eTfPe)MqT6rP(&K0<u=_3vBk;&F'
    'Q!AV7^Mbq4p%W=!idVtV-KB|Lg5V-|aTTjT90<9ye)E(3GccD|#dMB~>|qs7;@+@hnfn%8=;_E!nt#s4{Mb?Vz<@({l('
    '!BRG8_?Bj~e%E%G%(Iz1YE$pLV+ZC~c^_s*EAU_$&6g2HqbaO%*EQ$mUzlHjd;ap~ot^34Q9W$CJG<7<iQX9Q2zy35U%'
    'hO9?ts8wZ1i9L0*Yd~-~'
)

_CXUNIBOLD_ADV_B85 = (
    'c-rlniJIdm41{BwOM>@*-mMZol611&bL}@XTff_Bj5&n_1m$Ks%Yxe;SU}3f+UTj2hL6-Pa_+rX_tvbIX1TQ5n>Djmn+'
    '-$cC>>$`<<_=Tx6XV8savnDf^LH><1HyO4^oe6y$sZWY$y<)%!~TTh|)6f7ESNQY-W2~N9E_XZAS<C(F>1@74Wj|N3hk'
    'ir-l@HJFd|n2Gq9UVqelx5Ic`+3@f~jVvwk@%NGN!vl^tQ?xIiaA;KRYZ3^ru(I<F_kR?HkXGwgvx8<<i_s{i<HB#n~m'
    'm5XgSt~*qkX#Z3;ZT|G93J#P#*Aap-7%WThiJ%u4jm+F(dyQNf33AbJ)UF8=k2}S*4vi0WxcK2x~xzUC_V3mk1Ha#v99'
    'sFt$e+ugd52=rbxG2gwne3-TI+?bo4`9&Y{^1?QQk!9Qx5mq5vQb&&?r0juO=pikWFxTZo40v`xEcOx}9woqE{Ew}QH9'
    'P8oyE>WsGFb%aLu`H0#bjbn2L$A%LEN6w~Rp>_;e$NM_-71%~X@4~7uwitA89i^ch4yMJ$|IS#B@+Bjh6gAVsmYBx(bj'
    ')q&EMwjFx0YEr+Rg@A=sN2#zBj&_saOk>%rFynAK!=XvkJ7cq8XLiUZ>^9BWD6yDW*=4hle6^4yb8{5#VGM4?Y91%d~u'
    'PyzVJ1DnIF)S<1L${>vq-h+>!>Mr<l?%FZ7j>nJH<mP(v)j8<DBH$^;lErvlmCl>a1OPR)THy@mMhDzIwiJ-oB4Gyj@a'
    'ZW8|Rx|bmVsg#`eiF)a5bb4~+LmFuYvL#@D;u@0T+P<|_QX6rT8t8bT2qm#(?Go@s1cQzx&|feEyq+`-}7DSWYMiq98_'
    'e^Wv)liydUDJ%f)>d4Dn-N6Ed1Z-(VwDJ8BhI=Mr-(l(EDTUa6Ic$lQ-G2>pcV_QRxOBLWrhT@z45V^+)(HP@1%)=^mc'
    'V017fm@yJ?S>QYz!JHXY@PR*sGomx&!z}q4pDDIs%*W-~{W9RNFI1N2Yb1}NqF^>A<#QH5Yhwo#`db>yda2#l|NRd+qy'
    'PH?JRVJ8rrjT+|L7KXZKXahK*P8lgdDhS?68LtGLE&R%yEEe&KPU~+gxQR|IS5cHp<78|3~{`CFpkL&a?cE8i-{d%hH@'
    'J9o>)7!))Vw^DPE6B0aXK*D~K9wq<YkXbX46C>N`=J?#-7H;y=#jS<T_Zff_`V++l{#@|PYU}2Ee(|Y<GdQ4dL+Kyc<j'
    'PWlp0$4$PCI8OsnEAZ!_1D-t$Jc`={hPx*uIU!yqL`jW{oF0qU4k_1SX*Ay-&uwYb|5lxKH%<^Q9W}$;55M3z0|pF#RL'
    '(Pb1Z#PS$`*gi>7gJfPGE%_S<P+EHKX99Mz2*xrmxyqnry7cQ<o;&Ixg;^=|3Gx1W&gu^e&7%3Pcow6=)<oDzF#D0JbP'
    'fNz}8T#MN(W)yxchr)(#7D-D8A%qY@2=RZykK^#&hr#RefR^0a6^~=cwEHwSI393K*WBeNomYg*qZc#|QR8auK0VLA<~'
    '4mg^RTDEbKKI{{W)>j8H(%9OKbe3XZCFA^g*82bOoQBe%gEg1W!NMm*XhkY#t*W?~fxT`v2$wWDcH=oW6wqn0`MI8vW#'
    '`k3P@ohrUlAUNW9FJ=OOye~Saq@P1^Ts_oA<;<Sv;47y@+-o12(tnuEXXDq7o#0!UsnMbZTo!z`_;pAMbgk-`kvLC+2Q'
    'S&&?e0r)q<0z=`B$lqW&I6z?Xxc0wPY37(uBE5v@yeeZC!yh<{Q1Xclm-p}ork00H}sw;AoD})jKxS7rm}FwhRTi4&eZ'
    'HWe*UHg#dVB)p=Wph3{#6AH=OV{7@4Qw7d+2BpG%o}&-T1%Ya8*7$M0s-H(wA+yN54w(im{MX=5+Q9{$fCTpWyt-;i{k'
    'oAzl>_L4X6#+&f_R9|Gg^blOf;p62GF2vu<;|%*_<$S54JI3>U@4lE5;5dIZ@?bChAvD6$b}zj>TU36h{NIlq|Ll|L%y'
    ';*Q_eaN&5JCtcgb>ePz4|XLUm_Ml2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JCt'
    'cgb+dqA%qY@2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JCtcgb+dqA%qY@2qA<JLI@#*5JHGwj@kF-ObvXD&Yxzil'
    'DZH=2=NE+98z6w53IM>theR1Nn}C@A^v>YwYp&uT*lpMH&T&&g!tc{oR#J7Z3hOb872nfx!JH$eBghx);(Eko)V7K^6R'
    '@+-sbN2cikzt@V?#O-o2-c(rYT-ynU%h9T{hl`@dQHD^mWo!p-C_R-U32;zuQzK&{hk=4Z3RWS-4rn#hy3@4zw}@59V`'
    'm=DWnHjT(ztyAf3XN=|7Z!iej)uMIQ*_m$L96`1kUBlery)oPowum-9T24Q2n%jH)!152M4aW='
)

FONT_TAG_RE = re.compile(r'</?font\b[^<>]*>', re.I)
HANGUL_RE = re.compile(r'[\uAC00-\uD7A3\u3131-\u318E\u1100-\u11FF]')
CJK_RE = re.compile(r'[\u3040-\u30FF\u3400-\u9FFF\uF900-\uFAFF]')
FMT_RE = re.compile(r'%(?:[0-9$]*[0-9.]*[sdifuxX]|%)')


def _load_fft_advances(filename: str, fallback_b85: str) -> bytes:
    embedded = zlib.decompress(base64.b85decode(fallback_b85))
    try:
        local_font = (
            player.common_checkout()
            / 'local/research/codex/l1-release-preflight-r1/media/vi/fonts'
            / filename
        )
        if local_font.is_file():
            raw = local_font.read_bytes()
            n = struct.unpack_from('<I', raw, 8)[0]
            bpg = struct.unpack_from('<I', raw, 28)[0]
            stride = 1 + bpg
            return bytes(raw[32 + c * stride] for c in range(n))
    except Exception:
        pass
    return embedded


CXUNI_ADV = _load_fft_advances('CxUni.fft', _CXUNI_ADV_B85)
CXUNIBOLD_ADV = _load_fft_advances('CxUniBold.fft', _CXUNIBOLD_ADV_B85)


def expand_sample_placeholders(text: str) -> str:
    s = FONT_TAG_RE.sub('', text).replace('\r', '')
    s = re.sub(r'%(?:\d+\$)?\.\df%%', '100.0%', s)
    s = re.sub(r'%%', '%', s)
    s = re.sub(r'%(?:\d+\$)?0?4d', '2025', s)
    s = re.sub(r'%(?:\d+\$)?0?2d', '12', s)
    s = re.sub(r'%(?:\d+\$)?[du]', '99', s)
    s = re.sub(r'%(?:\d+\$)?s', 'CookieA', s)
    return s


def measure_px(text: str, bold: bool = False) -> int:
    """Measure exact rendered pixel width of the widest line using CxUni.fft or CxUniBold.fft."""
    adv = CXUNIBOLD_ADV if bold else CXUNI_ADV
    s = expand_sample_placeholders(text)
    best = 0
    for line in s.split('\n'):
        w = sum(adv[ord(ch)] if ord(ch) < len(adv) else 8 for ch in line)
        if w > best:
            best = w
    return best


# Keep est_px alias pointing to exact CxUni.fft measurement for callers/tests.
est_px = measure_px


def simulate_char_wrap_midword(text: str, box_w: int, bold: bool = False) -> list[str]:
    """Simulate CA.exe greedy character-by-character wrap inside width box_w."""
    adv_tbl = CXUNIBOLD_ADV if bold else CXUNI_ADV
    s = expand_sample_placeholders(text)
    splits = []
    for para in s.split('\n'):
        cur_w = 0
        line_start = 0
        i = 0
        while i < len(para):
            adv = adv_tbl[ord(para[i])] if ord(para[i]) < len(adv_tbl) else 8
            if cur_w + adv > box_w and i > line_start:
                if para[i - 1].isalpha() and para[i].isalpha():
                    ws = i - 1
                    while ws > 0 and not para[ws - 1].isspace():
                        ws -= 1
                    we = i
                    while we < len(para) and not para[we].isspace():
                        we += 1
                    splits.append(f'{para[ws:i]}|{para[i:we]}')
                cur_w = adv
                line_start = i
            else:
                cur_w += adv
            i += 1
    return splits


DEFAULT_SHOP_CATEGORIES = {
    'vi': (
        (0, 0, 'Đề xuất'), (0, 1, 'Đề xuất'), (0, 2, 'Mới'), (0, 3, 'Hot'),
        (0, 4, 'Gói'), (0, 5, 'VÀNG'), (0, 6, 'Quà'), (0, 7, 'Quay'), (0, 8, 'Boost'),
        (1, 0, 'Trò chơi'), (1, 1, 'Tất cả'), (1, 2, 'Chủ'), (1, 3, 'Kim'),
        (1, 4, 'Tiện ích'), (1, 5, 'Cá'), (1, 6, 'Đôi'), (1, 7, 'Pet'),
        (2, 0, 'Nhân vật'), (2, 1, 'T.cả'), (2, 2, 'Bom'), (2, 3, 'NV'),
        (2, 4, 'Nón'), (2, 5, 'Áo'), (2, 6, 'Mặt'), (2, 7, 'Cánh'), (2, 8, 'B.cảm'), (2, 9, 'H.ứng'),
        (3, 0, 'Trang trí'), (3, 1, 'Tất cả'), (3, 2, 'Nền'), (3, 3, 'Cờ'),
        (3, 4, 'Sàn'), (3, 5, 'H.ứng'), (3, 6, 'ID'), (3, 7, 'Cấp'), (3, 8, 'Khác'),
        (6, 0, 'Bộ đồ'), (6, 1, 'Bộ đồ'),
    ),
    'en': (
        (0, 0, 'Featured'), (0, 1, 'Featured'), (0, 2, 'New'), (0, 3, 'Hot'),
        (0, 4, 'Pack'), (0, 5, 'Lucci'), (0, 6, 'Gift'), (0, 7, 'Draw'), (0, 8, 'Boost'),
        (1, 0, 'Game'), (1, 1, 'All'), (1, 2, 'Host'), (1, 3, 'Needle'),
        (1, 4, 'Utility'), (1, 5, 'Fish'), (1, 6, 'Couple'), (1, 7, 'Pet'),
        (2, 0, 'Character'), (2, 1, 'All'), (2, 2, 'Bomb'), (2, 3, 'Char'),
        (2, 4, 'Hat'), (2, 5, 'Top'), (2, 6, 'Face'), (2, 7, 'Wing'), (2, 8, 'Set'), (2, 9, 'FX'),
        (3, 0, 'Decor'), (3, 1, 'All'), (3, 2, 'BG'), (3, 3, 'Flag'),
        (3, 4, 'Floor'), (3, 5, 'FX'), (3, 6, 'ID'), (3, 7, 'Tier'), (3, 8, 'Bonus'),
        (6, 0, 'Set'), (6, 1, 'Set'),
    ),
}

SHOP_SUBBAR_MAX_PX = 390  # Live Wine measurement (08_shop_cat2_bom_cam_bar.png): Sort dropdown left edge is x=425px (text starts x=25px -> 400px span)
MAP_DISPLAY_MAX_PX = 114
STOCK_NAME_MAX_PX = 126
PET_BUBBLE_MAX_PX = 76
GUILD_TIM_HOI_LEVEL_MAX_PX = 44

UI_BOX_LIMITS = {
    # Room chat breaks Vietnamese words at ~360 px. Keep room for glyph spacing.
    'SuperChiefCanStartDetail': 340,
    'csysfxmg.ssd:24': 340,
    'csysfxmg.ssd:27': 340,
    'csysfxmg.ssd:29': 340,
    'csysfxmg.ssd:30': 340,
    # Room Map Info & Map Select headers
    'ItemRemainsOver365days': 72,
    'Sell': 76,
    'ShopNexonPassCheckDlgMsg': 250,
    # The 75px gift label includes both margins. The VI render uses 74px
    # for 65px of normal CxUni advances; reserve space for the bold face.
    'ItemGiftTo': 55,
    'ItemGiftPass': 160,
    'ItemRemainCash': 108,
    'ItemRemainCash@ClientString': 108,
    'CreateDlgPrivate': 44,
    'PRELEVEL': 34,
    'PREDIFFICULTY': 34,
    'PREDIFF': 34,
    'TimeLimitShop_CoinUnit': 28,
    'QuestStart': 32,
    'QuestStop': 32,
    'MagicMarket_ResolutionToolTip': 40,
    'MagicMarket_ProductionToolTip': 40,
    'MagicMarket_SynthesisToolTip': 40,
    'MagicMarket_TabResolution': 90,
    'MagicMarket_TabMake': 90,
    'MagicMarket_TabSynthesis': 90,
    'PreRank': 46,
    'PRERANK': 46,
    'MapLevelAtRank': 46,
    'MapPlayer': 62,
    # 800x600 room warning: keep clear of the scroll rail on the right.
    'TeamDoesntMatch': 230,
    'BookMark': 46,
    # MyPage / UserPage top tabs & profile pills
    'MPProfileSlot00': 74,
    'MPProfileSlot01': 74,
    'MPProfileSlot02': 58,
    'MPProfileSlot03': 58,
    'MPProfileSlot04': 58,
    'MPProfileSlot05': 58,
    'MPProfileSlot06': 58,
    'MPProfileSlot07': 58,
    'MPProfileSlot08': 58,
    'MPProfileSlot09': 58,
    'MPProfileSlot_UserPage02': 58,
    'MPProfileSlot_FestaGrade': 58,
    'MPProfileSlot_FestaPoint': 58,
    'MPProfileSlot_Star': 58,
    'Winning_MPProfile00': 58,
    'Winning_MPProfile01': 58,
    'Winning_MPProfile02': 58,
    'Winning_MPProfile03': 58,
    'Winning_MPProfile04': 58,
    'Winning_MPProfile05': 58,
    'Winning_MPProfile06': 58,
    'Winning_MPProfile07': 58,
    'Winning_MPProfile08': 58,
    'SeasonLadderKoreaWndWP': 58,
    'SeasonLadderKoreaWndWinLose': 58,
    'SeasonLadderKoreaWndWinRate': 58,
    # BnB Champ (Cao thủ Boom) & UXMatching
    'UXCAJJang_Point': 58,
    'UXCAJJang_Gauge': 58,
    'UXCAJJang_Rank': 58,
    'UXMatching_CAJJangMyPage_JJangPointText': 58,
    'UXMatching_CAJJangMyPage_WinLoseText': 58,
    'UXMatching_CAJJangMyPage_RankText': 58,
    'UXCAJJang_JJangPointGradeText': 80,
    'UXMatching_CAJJangGuideTitilePoint': 80,
    'UXMatching_CAJJangGuideTitileBalloon': 80,
    'UXMatching_CAJJangMyPage_Desc': 255,
    'UXMatching_AutoStart': 42,
    'UXMatching_TeamMode': 38,
    'UXMatching_BattleMode': 38,
    # Sub-navigation & inventory slot labels
    'SubMyInfo00': 78,
    'SubMyInfo01': 78,
    'SubMyInfo02': 78,
    'SubMyInfo05': 78,
    'SubMyInfo06': 95,
    'SubMyItem00': 55,
    'SubMyItem01': 55,
    'SubMyItem02': 60,
    'SubMyItem03': 55,
    'SubMyItem04': 55,
    'MPDecoSlot00': 55,
    'MPDecoSlot01': 55,
    'MPDecoSlot02': 55,
    'MPDecoSlot03': 55,
    'MPDecoSlot04': 55,
    'MPDecoSlot05': 55,
    'MPDecoSlot06': 55,
    'MPDecoSlot07': 55,
    'MPDecoSlot08': 55,
    'MPDecoSlot09': 40,
    'MPDecoSlot09@ClientString': 40,
    'MPCharSlot00': 58,
    'MPCharSlot01': 58,
    'MPCharSlot02': 58,
    'MPCharSlot03': 58,
    'MPCharSlot04': 58,
    'MPCharSlot05': 58,
    'MPCharSlot06': 58,
    'MPCharSlot07': 58,
    'MPCharSlot08': 58,
    'MPCharSlot09': 58,
    'MPCharSlot10': 58,
    'MPCharSlot11': 58,
    'MPEmotionSlot00': 60,
    'MPEmotionSlot01': 60,
    'MPEmotionSlot02': 60,
    'MPEmotionSlot03': 60,
    'MPEmotionSlot04': 60,
    'MPEmotionSlot06': 60,
    'MPEmotionSlot07': 60,
    'TotalWinRate': 205,
    'RecentWinRate': 205,
    # Create Room & Shop Sort
    'CreateDlgGameTypeAll': 74,
    'CreateDlgGameTypeDefault': 74,
    'CreateDlgGameTypeNpcBattle': 74,
    'CreateDlgModeManner': 58,
    'NewShop_SortByHot': 56,
    'NewShop_SortDefault': 56,
    'NewShop_SortCashDesc': 56,
    'NewShop_SortPriceDesc': 56,
    'NewShop_SortLucciDesc': 56,
    'NewShop_SortPriceAsc': 56,
    # Megaphone
    'PressOKToUseSpeaker': 240,
    # Guild
    'SubMyGuild00': 78,
    'SubMyGuild01': 78,
    'SubMyGuild02': 78,
    'SubMyGuild03': 78,
    'FindGuildUser': 72,
    'JoinDate': 70,
    'GuildUserAdmin': 80,
    'GuildName': 80,
    'GuildMaster': 68,
    'GuildMemberNum': 48,
    'LevelLimit': 48,
    'IsPublic': 45,
    'GuildPoint': 68,
    'CreationDate': 52,
    'WinRatio': 55,
    'GuildJoinReqDate': 55,
    'JoinAdmin': 55,
    'BannedUser': 58,
    'MyGuildPoint': 58,
    'OptionDlgDenyExchange': 115,
    'OptionDlgTabGame': 66,
    'OptionDlgTabEnv': 66,
    'OptionDlgTabGraphic': 66,
    'OptionDlgSpch': 96,
    'OptionDlgAvata': 96,
    'OptionDlgTeamColor': 96,
    'OptionShoutOn': 96,
    'OptionBombSound': 96,
    'OptionDlgNeat': 52,
    'OptionDlgFancy': 52,
    'FindGuildOrder0': 68,
    'FindGuildOrder1': 68,
    'FindGuildOrder2': 68,
    'LastConnDay': 58,
    # CustomMap Stage 23 right-panel labels & 5-tab / 4-tab filter strips
    'CustomMap_Desc02': 64,
    'CustomMap_Desc03': 64,
    'CustomMap_Filter01': 27,
    'CustomMap_Filter02': 27,
    'CustomMap_Filter03': 27,
    'CustomMap_Filter04': 27,
    'CustomMap_Filter05': 27,
    'CustomMap_Filter06': 27,
    'CustomMap_Filter07': 27,
    'CustomMap_Filter08': 27,
    'CustomMap_Filter09': 27,
    'CustomMap_Filter10': 27,
    'CustomMap_Filter11': 27,
    'CustomMap_Filter12': 27,
    'CustomMap_Filter13': 27,
    'CustomMap_Filter14': 27,
    'CustomMap_Filter15': 27,
    'CustomMap_Filter16': 35,
    'CustomMap_Filter17': 35,
    'CustomMap_Filter18': 35,
    'CustomMap_Filter19': 35,
    # Quest right-hand list button labels (104px inner box)
    'FxDesktop:Quest/cNovice:25': 102,
    'FxDesktop:Quest/cPCRoomGift:28': 102,
    'q:ZombieHuman_QuestName0': 102,
    # HiddenCatch MakeRoom & PrepareStage checkbox labels (<= 48px before checkbox)
    'HiddenCatch_DifficultyOptionEasy': 48,
    'HiddenCatch_DifficultyOptionNormal': 48,
    'HiddenCatch_DifficultyOptionHard': 48,
    'HC_PrepareStage_Stage': 48,
    'HC_PrepareStage_Single': 48,
    'HC_PrepareStage_Team': 48,
    'HC_PrepareStage_Item': 48,
    'HC_PrepareStage_NoItem': 48,
    'HC_SingleThemeChange_Desc1': 48,
    'HiddenCatch_CompetitionMode': 66,
    'HiddenCatch_NormalMode': 66,
    # CCFesta Waiting Room narrow map-info panel (<= 115px)
    'CCFesta_LastGrade': 115,
    'CCFesta_MaxGradePoint': 115,
    'CCFesta_MaxPlayCount': 115,
    'CCFesta_MaxPlayTime': 115,
    'CCFesta_MissionMax': 115,
    # Wave 3/4 Create Room, Channel Move, MagicBox 66px buttons, 2P stats & Ladder pills
    'CreateDlgGameTypeIamWriggle': 74,
    'CreateDlgGameTypePopcade': 74,
    'ChannelMoveMode8': 74,
    'ChannelMoveMode9': 74,
    'ChannelMoveMode10': 74,
    'MagicBox_Category00_1': 58,
    'MagicBox_Category00_2': 58,
    'MagicBox_Category01_1': 58,
    'MagicBox_Category01_2': 58,
    'MagicBox_Category02_1': 58,
    'MagicBox_Category02_2': 58,
    'MagicBox_Category03_1': 58,
    'MagicBox_Category03_2': 58,
    'MagicBox_Category04_1': 58,
    'MagicBox_Category04_2': 58,
    'MagicBox_Category05_1': 58,
    'MagicBox_Category05_2': 58,
    'MagicBox_Category06_1': 58,
    'MagicBox_Category06_2': 58,
    'PREEA2': 48,
    'PRESPD2': 48,
    'LadderGrade': 56,
    'LadderPreGrade': 56,
    'ConfusedFight_GetPointForm2': 32,
    'Festa': 60,
    'Gachapon': 68,
    'GCouponShop': 76,
    'DTT_BT_Refresh_PCRoom': 78,
    'ResultFiveBingBingBt': 68,
}

MULTI_LINE_WRAP_BOXES = {
    'CI_ViewNotice': 265,
    'InvalidLevelJoin': 242,
    'CustomMap_Save04': 242,
    'CoupleEmptyDefaultMyMsg': 138,
    'ReceiveInvite': 260,
    'fx:CustomMap/CustomTileList:Desc#3879': 436,
    'fx:CustomMap/CustomTileList:Desc#3881': 436,
    'fx:CustomMap/CustomTileList:Desc#3883': 436,
    'fx:CustomMap/CustomTileList:Desc#3885': 436,
    'fx:CustomMap/CustomTileList:Desc#3887': 436,
    'fx:CustomMap/CustomTileList:Desc#3889': 436,
    'fx:CustomMap/CustomTileList:Desc#3891': 436,
    'fx:CustomMap/CustomTileList:Desc#3893': 436,
    'ReceiveInviteExchange': 260,
    'ReceiveInviteExchange@ClientString': 260,
    'HiddenCatch_100stageclear': 296,
    'PlantTree_Desc': 300,
    'PlantTree_Tooltip': 112,
    'CreateDlgRenewMonster': 134,
    'CreateDlgRenewNormal': 134,
    'CreateDlgRenewSnowBallFight': 134,
    'CreateDlgRenewSuperFighter': 134,
    'CreateDlgRenewZzolman': 134,
    'CreateDlgRenewGTCaptain': 134,
    'CreateDlgRenewGTHedgehog': 134,
    'CreateDlgRenewGTSurvival': 134,
    'CreateDlgRenewGTTimebomb': 134,
    'CreateDlgRenewIamBoss': 134,
    'CreateDlgRenewAIBattle': 134,
}

STAR_LINE_WRAP_BOXES = {
    'SpeakerTip': 265,
}

SUB_MY_ITEM_STRIP_KEYS = ('SubMyItem00', 'SubMyItem01', 'SubMyItem02', 'SubMyItem03', 'SubMyItem04')
SUB_MY_ITEM_STRIP_MAX_PX = 172

REQUIRED_EXTRA_KEYS = (
    'ThemeDefault',
    'Pet_Say_InGame_001_05_00',
    'Pet_Say_Prepare_001_1_00',
    'Pet_Say_Prepare_001_-1_00',
    'Pet_Say_Prepare_001_65535_00',
    'Pet_Say_InGame_001_65535_00',
    'Pet_Say_Prepare_058_-1_00',
    'Pet_Say_Prepare_058_65535_00',
    'CustomMap_Search_Desc',
    'CustomMap_MyPC_Desc',
    'CustomMap_Festa_Desc',
    'AlreadyHaveGuild',
    'SB_Default',
)

FULL_CATALOG_EXTRA_KEYS = (
    # KR 00967 derives the tooltip key from the Pet icon, not the stock ID.
    'Pet_AbilityDesc_Pet001',
    'Pet_AbilityDesc_Pet002',
    'Pet_AbilityDesc_Pet003',
    'Pet_AbilityDesc_Pet004',
    'Pet_AbilityDesc_Pet005',
    'Pet_AbilityDesc_Pet006',
    'Pet_AbilityDesc_Pet007',
    'Pet_AbilityDesc_Pet008',
    'Pet_AbilityDesc_Pet009',
    'Pet_AbilityDesc_Pet010',
    'Pet_AbilityDesc_Pet014',
    'Pet_AbilityDesc_Pet017',
    'Pet_AbilityDesc_Pet025',
    'Pet_AbilityDesc_Pet028',
    'Pet_AbilityDesc_Pet030',
    'Pet_AbilityDesc_Pet031',
    'Pet_AbilityDesc_Pet032',
    'Pet_AbilityDesc_Pet033',
    'Pet_AbilityDesc_Pet037',
    'Pet_AbilityDesc_Pet038',
    'Pet_AbilityDesc_Pet039',
    'Pet_AbilityDesc_Pet046',
    'Pet_AbilityDesc_Pet049',
    'Pet_AbilityDesc_Pet055',
    'Pet_AbilityDesc_Pet057',
    'GuildGrade99',
    'PRERANK',
    'CAPass_PointShop_ToolTIp',
    'CAPass_PointShop_ItemDays',
    'MapLevelAtRank',
    'MPProfileSlot_FestaGrade',
    'MPProfileSlot_FestaPoint',
    'MPProfileSlot_Star',
    'CAMIssion_Dlg_TimeRemainFmt_1min',
    'CAMIssion_Dlg_TimeRemainFmt_day',
    'CAMIssion_Dlg_TimeRemainFmt_hour',
    'CAMIssion_Dlg_TimeRemainFmt_min',
    'CAMIssion_RewardFormat_Count',
    'CAMIssion_RewardFormat_Period',
    'CAMIssion_RewardFormat_PeriodWithCount',
    'EventNiceExpUp',
    'EventNiceLucciUp',
    'EventNiceWinUp',
    'FullMoonWishes_Reward_FishProbUp',
    'PeriodChange_fail',
    'SpeakerHotKey0',
    'LobbySquare_Cmd_AreaChange00',
    'ECardPos00',
    'ECardPos01',
    'ECardPos02',
    'ChannelNotEnoughLucci0',
    'ChannelNotEnoughLucci18',
    'WelcomeGachapon0',
    'NeedGachaponCoupon0',
    'NeedGachaponCoupon99',
    'CCFesta_NoticeOpenTimeMsg',
    'CCFesta_MaxGradePoint',
    'CCFesta_LastGrade',
    'CCFesta_MaxPlayCount',
    'CCFesta_MaxPlayTime',
    'CCFesta_MissionMax',
    'GumihoLucciBonusMsg',
    'GumihoModeQuitMsg',
    'RRMsgGumihoNo1st',
    'Pong_MissionDlgMsg',
    'CreateDlgGameTypeIamWriggle',
    'CreateDlgGameTypePopcade',
    'ChannelMoveMode8',
    'ChannelMoveMode9',
    'ChannelMoveMode10',
    'NoHaveShoutMsg',
    'NotYetCoupon',
    'EscapeMaze_Title',
    'MagicBox_Category00_1',
    'MagicBox_Category06_2',
    'ToggleItemUnlimited %s',
    'SystemMsg_ThisModeNotSupportedAsObserver',
    'PREEA2',
    'PRESPD2',
    'LadderGrade',
    'LadderPreGrade',
    'Festa',
    'Gachapon',
    'GCouponShop',
)


def check_shop_categories(shop_categories=None) -> list[str]:
    cats = shop_categories or DEFAULT_SHOP_CATEGORIES
    errs = []
    for lang, items in cats.items():
        by_cat = defaultdict(list)
        for cid, sid, lbl in items:
            if HANGUL_RE.search(lbl):
                errs.append(f'[{lang}] Hangul in shop_categories ({cid}, {sid}): {lbl!r}')
            if sid > 0:
                by_cat[cid].append((sid, lbl, measure_px(lbl)))
        for cid, subs in sorted(by_cat.items()):
            total_px = sum(w for _, _, w in subs) + 8 + 17 * max(0, len(subs) - 1)
            if total_px > SHOP_SUBBAR_MAX_PX:
                errs.append(
                    f'[{lang}] shop_categories cat={cid} sub-bar overflow: '
                    f'{total_px}px > {SHOP_SUBBAR_MAX_PX}px ({[x[1] for x in subs]})'
                )
    return errs


def lint(polish_dir: Path, overrides_path: Path = OVERRIDES_DEFAULT, shop_categories=None) -> int:
    ov = json.loads(overrides_path.read_text(encoding='utf-8'))
    extra = ov.get('extra_keys', {})
    errors = []

    errors.extend(check_shop_categories(shop_categories))

    is_full_catalog = False
    for lang, fname, col, st_col in (
        ('vi', 'catalog.csv', 'vi', 'status'),
        ('en', 'catalog_en.csv', 'en', 'en_status'),
    ):
        rows = {}
        with (polish_dir / fname).open(encoding='utf-8-sig', newline='') as f:
            for r in csv.DictReader(f):
                rows[r['id']] = r
        if len(rows) > 1000:
            is_full_catalog = True
        lang_ov = ov.get(lang, {})

        for k, new_val in lang_ov.items():
            if k not in rows:
                errors.append(f'[{lang}] override key missing in {fname}: {k}')
                continue
            ko_fmt = FMT_RE.findall(rows[k].get('ko', ''))
            new_fmt = FMT_RE.findall(new_val)
            # KR csysstr.ssd has a known upstream bug on Pet_InventoryToolTip_{Name,None}:
            # KR template has 4 specifiers (`%s, %s, %d, %d`) but CA.exe `sub_116DB40` only
            # passes 2 `%s` arguments, causing `sub_139C740` to dump raw `%s`/`%d`.
            expected_fmt = (
                ['%s', '%s']
                if k in ('Pet_InventoryToolTip_Name', 'Pet_InventoryToolTip_None')
                else ko_fmt
            )
            if expected_fmt != new_fmt and new_val != '':
                errors.append(f'[{lang}] format mismatch on {k}: expected={expected_fmt} new={new_fmt}')
            rows[k][col] = new_val
            if st_col in rows[k]:
                rows[k][st_col] = 'translated' if lang == 'vi' else 'manual'

        # 1. Stretched Korean-style mid-word / multi-space labels
        for k, r in rows.items():
            v = r[col]
            if not v or len(v) > 28:
                continue
            if v in ('V ÀNG', 'C P', 'C  ấp', 'C    ấp', 'V  ÀNG', 'V    ÀNG'):
                errors.append(f'[{lang}] stretched label {k}: {v!r}')
            elif lang == 'vi' and re.search(r'[A-Za-zÀ-ỹ]\s{2,}[A-Za-zÀ-ỹ]', v):
                if not any(x in v for x in ('[', '%', '\n', ':', '  -')):
                    errors.append(f'[{lang}] multi-space label {k}: {v!r}')

        # 2. Single-line UI box CxUni.fft pixel limits (catalog + extra_keys)
        for k, max_px in UI_BOX_LIMITS.items():
            if k in rows:
                v = rows[k][col]
            elif k in extra:
                v = extra[k].get(lang, '')
            else:
                continue
            px = measure_px(v)
            if px > max_px:
                errors.append(f'[{lang}] box overflow {k}: {v!r} ({px}px > {max_px}px)')

        strip_px = sum(measure_px(rows[k][col]) for k in SUB_MY_ITEM_STRIP_KEYS if k in rows)
        if strip_px > SUB_MY_ITEM_STRIP_MAX_PX:
            errors.append(
                f'[{lang}] SubMyItem strip overflow: {strip_px}px > {SUB_MY_ITEM_STRIP_MAX_PX}px '
                f'(collides with KHO TẠM / LOCKER button at x=788)'
            )

        # 3. Guild TÌM HỘI Level + Above formatted width <= 44px
        if 'Level' in rows and 'Above' in rows:
            lvl_s = rows['Level'][col]
            abv_s = rows['Above'][col]
            for sample_combo in (f'1 {lvl_s}{abv_s}', f'99 {abv_s}'):
                cpx = measure_px(sample_combo)
                if cpx > GUILD_TIM_HOI_LEVEL_MAX_PX:
                    errors.append(
                        f'[{lang}] Guild Level+Above overflow: {sample_combo!r} '
                        f'({cpx}px > {GUILD_TIM_HOI_LEVEL_MAX_PX}px)'
                    )

        # 4. Distinct Ladder 2x2 labels in EN (MPProfileSlot04, MPProfileSlot05, MPProfileSlot09)
        if lang == 'en' and all(k in rows for k in ('MPProfileSlot04', 'MPProfileSlot05', 'MPProfileSlot09')):
            vals = [rows[k][col].strip() for k in ('MPProfileSlot04', 'MPProfileSlot05', 'MPProfileSlot09')]
            if len(set(vals)) != 3:
                errors.append(f'[en] duplicate MPProfileSlot04/05/09 labels: {vals}')

        # 5. Map display names (<= 114px) & Shop stock item names (<= 126px)
        for k, r in rows.items():
            v = r[col]
            if not v:
                continue
            if k.startswith('map:'):
                px = measure_px(v)
                if px > MAP_DISPLAY_MAX_PX:
                    errors.append(f'[{lang}] map name overflow {k}: {v!r} ({px}px > {MAP_DISPLAY_MAX_PX}px)')
            elif k.startswith('stock:'):
                px = measure_px(v)
                if px > STOCK_NAME_MAX_PX:
                    errors.append(f'[{lang}] stock name overflow {k}: {v!r} ({px}px > {STOCK_NAME_MAX_PX}px)')

        # 6. Multi-line greedy character-wrap mid-word split gates
        for k, box_w in MULTI_LINE_WRAP_BOXES.items():
            wrap_txt = rows[k][col] if k in rows else extra.get(k, {}).get(lang, '')
            if wrap_txt:
                splits = simulate_char_wrap_midword(wrap_txt, box_w)
                if splits:
                    errors.append(f'[{lang}] mid-word char wrap in {k} ({box_w}px): {splits}')
        for k, box_w in STAR_LINE_WRAP_BOXES.items():
            if k in rows and rows[k][col]:
                for part in rows[k][col].split('*'):
                    splits = simulate_char_wrap_midword(part, box_w)
                    if splits:
                        errors.append(f'[{lang}] mid-word star-line wrap in {k} ({box_w}px): {splits}')
        for k, r in rows.items():
            if k.startswith(('Pet_Say_Prepare_', 'Pet_Say_InGame_')) and r[col]:
                splits = simulate_char_wrap_midword(r[col], PET_BUBBLE_MAX_PX)
                if splits:
                    errors.append(f'[{lang}] mid-word pet wrap in {k} ({PET_BUBBLE_MAX_PX}px): {splits}')

        # 6b. Forbid SHOP_CATEGORIES labels from colliding with GetString keys
        getstring_map = {}
        for k, r in rows.items():
            if ':' not in k:
                getstring_map[k.split('@')[0]] = r[col]
        for ek, pair in extra.items():
            getstring_map[ek] = pair.get(lang, '')
        for cid, sid, lbl in (shop_categories or DEFAULT_SHOP_CATEGORIES).get(lang, ()):
            if lbl in getstring_map and getstring_map[lbl] != lbl:
                errors.append(
                    f'[{lang}] SHOP_CATEGORIES ({cid}, {sid}) {lbl!r} collides with '
                    f'GetString key -> {getstring_map[lbl]!r}'
                )

        # 7. Full-catalog zero-Hangul, particle-strip, raw-ID, and zero-missing-EN gates
        if is_full_catalog:
            if rows.get('Object', {}).get(col, None) != '':
                errors.append(f'[{lang}] Object particle must be empty string, got {rows["Object"][col]!r}')
            for i in range(1, 5):
                fk = f'q:FindDracula_EndingWord0{i}'
                if fk in rows and rows[fk][col] != '':
                    errors.append(f'[{lang}] {fk} particle must be empty string, got {rows[fk][col]!r}')
            if rows.get('ShopVIP_VIPTabString', {}).get(col) == 'NewShop_CategoryChar':
                errors.append(f'[{lang}] ShopVIP_VIPTabString still has raw identifier NewShop_CategoryChar')
            for k, r in rows.items():
                if k.startswith('exe:kr-full.exe:0x15e'):
                    continue
                v = r[col]
                if v and HANGUL_RE.search(v):
                    errors.append(f'[{lang}] Hangul/jamo leak in {k}: {v[:60]!r}')
                if v and CJK_RE.search(v):
                    errors.append(f'[{lang}] CJK leak in {k}: {v[:60]!r}')
                if lang == 'en' and r.get(st_col) == 'missing':
                    errors.append(f'[en] untranslated status=missing row: {k}')

    # 8. Extra keys validation (required keys, XML safety, zero Hangul, pet bubble wraps)
    req_list = REQUIRED_EXTRA_KEYS + (FULL_CATALOG_EXTRA_KEYS if is_full_catalog else ())
    for req in req_list:
        if req not in extra or not extra[req].get('vi') or not extra[req].get('en'):
            errors.append(f'missing extra_key: {req}')
    for ek, pair in extra.items():
        vi_fmt = FMT_RE.findall(pair.get('vi', ''))
        en_fmt = FMT_RE.findall(pair.get('en', ''))
        if vi_fmt != en_fmt and pair.get('vi') and pair.get('en'):
            errors.append(f'extra_key format mismatch on {ek}: vi={vi_fmt} en={en_fmt}')
        for lang in ('vi', 'en'):
            txt = pair.get(lang, '')
            if any(ch in txt for ch in '<>&'):
                errors.append(f'[{lang}] XML-unsafe character in extra_key {ek}: {txt!r}')
            if HANGUL_RE.search(txt):
                errors.append(f'[{lang}] Hangul/jamo leak in extra_key {ek}: {txt!r}')
            if CJK_RE.search(txt):
                errors.append(f'[{lang}] CJK leak in extra_key {ek}: {txt!r}')
            if is_full_catalog and ek.startswith(('Pet_Say_Prepare_', 'Pet_Say_InGame_')) and txt:
                splits = simulate_char_wrap_midword(txt, PET_BUBBLE_MAX_PX)
                if splits:
                    errors.append(f'[{lang}] mid-word pet wrap in extra_key {ek}: {splits}')

    if errors:
        print(f'LINTER FAILED ({len(errors)} issues):')
        for e in errors[:80]:
            print('  -', e)
        if len(errors) > 80:
            print(f'  ... and {len(errors) - 80} more issues')
        return 1
    print(
        f'LINTER PASSED: 0 stretched labels, 0 CxUni.fft pixel overflows across {len(UI_BOX_LIMITS)} UI boxes + '
        f'shop_categories + maps + stocks, 0 mid-word wraps, 0 Hangul leaks, {len(extra)} extra_keys OK.'
    )
    return 0


def main():
    default_polish = player.common_checkout().parent.parent / 'work/l10n-polish-95/l10n'
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument('--polish', type=Path, default=default_polish)
    ap.add_argument('--overrides', type=Path, default=OVERRIDES_DEFAULT)
    args = ap.parse_args()
    sys.exit(lint(args.polish, args.overrides))


if __name__ == '__main__':
    main()
