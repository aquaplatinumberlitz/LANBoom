#!/usr/bin/env python3
"""Fast UI/UX L10n Linter for Boom KR 00967 (VI & EN).

Checks text catalogs (after applying l10n_v5_overrides.json) for:
  1. Stretched Korean-style mid-word/multi-space padding (e.g. 'C  ấp', 'V ÀNG', 'C P').
  2. Pixel-width overflow against real UI box limits (approximate CxUni 12px advance width).
  3. Missing critical EXTRA_KEYS ('ThemeDefault', 'Pet_Say_*').
  4. Format-specifier parity (%s, %d, %.1f%%) between KR and VI/EN overrides.
"""
import argparse
import csv
import json
import re
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))
import player_package as player  # noqa: E402

OVERRIDES_DEFAULT = TOOLS / 'l10n_v5_overrides.json'

WIDE_CHARS = set('MWmwĐđƠơƯưĂăÂâÊêÔô')
NARROW_CHARS = set("ilI1!.,:;'|[]() /")


def est_px(text: str) -> int:
    sample = re.sub(r'%\.1f%%', '100.0%', text)
    sample = re.sub(r'%[sd]', '99', sample)
    total = 0
    for ch in sample:
        if ch in NARROW_CHARS:
            total += 4
        elif ch in WIDE_CHARS or ch.isupper():
            total += 7
        else:
            total += 6
    return total


UI_BOX_LIMITS = {
    'PRELEVEL': 34,
    'PREDIFFICULTY': 34,
    'PREDIFF': 34,
    'MPProfileSlot00': 85,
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
    'TotalWinRate': 210,
    'RecentWinRate': 210,
    'CreateDlgGameTypeAll': 76,
    'CreateDlgGameTypeDefault': 76,
    'CreateDlgGameTypeNpcBattle': 76,
    'MapPlayer': 62,
    'BookMark': 66,
    'NewShop_SortByHot': 78,
    'NewShop_SortDefault': 78,
    'NewShop_SortCashDesc': 78,
    'NewShop_SortPriceDesc': 78,
    'NewShop_SortLucciDesc': 78,
    'NewShop_SortPriceAsc': 78,
    'CreateDlgModeManner': 58,
    'SubMyGuild00': 78,
    'SubMyGuild01': 78,
    'SubMyGuild02': 78,
    'SubMyGuild03': 78,
    'GuildUserAdmin': 85,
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
    'FindGuildOrder0': 68,
    'FindGuildOrder1': 68,
    'FindGuildOrder2': 68,
    'LastConnDay': 58,
}

SUB_MY_ITEM_STRIP_KEYS = ('SubMyItem00', 'SubMyItem01', 'SubMyItem02', 'SubMyItem03', 'SubMyItem04')
SUB_MY_ITEM_STRIP_MAX_PX = 172  # 542 + 172 + 64 separators = 778 <= 788 KHO TẠM button - 10px margin

FMT_RE = re.compile(r'%(?:[0-9.]*[sdifxX]|%)')


def lint(polish_dir: Path, overrides_path: Path = OVERRIDES_DEFAULT) -> int:
    ov = json.loads(overrides_path.read_text(encoding='utf-8'))
    errors = []

    for lang, fname, col in (('vi', 'catalog.csv', 'vi'), ('en', 'catalog_en.csv', 'en')):
        rows = {}
        with (polish_dir / fname).open(encoding='utf-8-sig', newline='') as f:
            for r in csv.DictReader(f):
                rows[r['id']] = r
        lang_ov = ov.get(lang, {})

        for k, new_val in lang_ov.items():
            if k not in rows:
                errors.append(f'[{lang}] override key missing in {fname}: {k}')
                continue
            ko_fmt = FMT_RE.findall(rows[k]['ko'])
            new_fmt = FMT_RE.findall(new_val)
            if ko_fmt != new_fmt:
                errors.append(f'[{lang}] format mismatch on {k}: ko={ko_fmt} new={new_fmt}')
            rows[k][col] = new_val

        for k, r in rows.items():
            v = r[col]
            if not v or len(v) > 28:
                continue
            if v in ('V ÀNG', 'C P', 'C  ấp', 'C    ấp', 'V  ÀNG', 'V    ÀNG'):
                errors.append(f'[{lang}] stretched label {k}: {v!r}')
            elif lang == 'vi' and re.search(r'[A-Za-zÀ-ỹ]\s{2,}[A-Za-zÀ-ỹ]', v):
                if not any(x in v for x in ('[', '%', '\n', ':', '  -')):
                    errors.append(f'[{lang}] multi-space label {k}: {v!r}')

        for k, max_px in UI_BOX_LIMITS.items():
            v = rows[k][col] if k in rows else ''
            px = est_px(v)
            if px > max_px:
                errors.append(f'[{lang}] box overflow {k}: {v!r} (~{px}px > {max_px}px)')

        strip_px = sum(est_px(rows[k][col]) for k in SUB_MY_ITEM_STRIP_KEYS if k in rows)
        if strip_px > SUB_MY_ITEM_STRIP_MAX_PX:
            errors.append(
                f'[{lang}] SubMyItem strip overflow: ~{strip_px}px > {SUB_MY_ITEM_STRIP_MAX_PX}px '
                f'(collides with KHO TẠM / LOCKER button at x=788)'
            )

    extra = ov.get('extra_keys', {})
    required_extra = (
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
    for req in required_extra:
        if req not in extra or not extra[req].get('vi') or not extra[req].get('en'):
            errors.append(f'missing extra_key: {req}')
    for ek, pair in extra.items():
        for lang in ('vi', 'en'):
            txt = pair.get(lang, '')
            if any(ch in txt for ch in '<>&'):
                errors.append(f'[{lang}] XML-unsafe character in extra_key {ek}: {txt!r}')

    if errors:
        print(f'LINTER FAILED ({len(errors)} issues):')
        for e in errors:
            print('  -', e)
        return 1
    print(f'LINTER PASSED: 0 stretched labels, 0 box overflows across {len(UI_BOX_LIMITS)} critical UI boxes (VI+EN), {len(extra)} extra_keys OK.')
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
