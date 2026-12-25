#!/usr/bin/env python3
"""Shorten and de-truncate visible Shop item names in `server/shop-ssi1/fxstock0..3.ini`
(and sync `tools/l10n_v5_overrides.json`) into crisp, cute, casual Boom VN wording.

Goals:
- Eliminate 100% of baked `".."` truncations left in `fxstock0..3.ini` (`779` -> `0`).
- Keep visible card titles comfortably within Shop card width (target <= 15-16 chars,
  avoiding mid-word `...` clipping even when the `CP` badge is shown).
- Keep cute casual Boom VN tone (`Bom`, `Balo`, `Choàng`, `Noel`, `Socola`, `cưng`, `chất`),
  preserving character identity on Emotion cards (`tab 2/8`) and clean themes on AvatarDeco
  cards (which already display the character's portrait badge in the corner).
"""

from __future__ import annotations

import argparse
import json
import re
import struct
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))

import expand_shop_golden_kr as ex  # noqa: E402
import l10n_949x as t949  # noqa: E402
import shop_l10n_audit as sa  # noqa: E402

DEFAULT_KR = Path('/home/admin/boom/clients/kr-00967')
DEFAULT_SRV = REPO / 'server/shop-ssi1'
DEFAULT_OVERRIDES = TOOLS / 'l10n_v5_overrides.json'

# High-visibility exact overrides keyed by KR name (or VI exact name fallback).
BY_KR_EXACT: dict[str, str] = {
    # Wings / Vehicles / Backpacks (`tab 2/7`)
    '천사날개': 'Cánh Thiên Thần',
    '상급천사 날개': 'Cánh Th.Thần+',
    '악마날개': 'Cánh Quỷ',
    '루시퍼날개': 'Cánh Lucifer',
    '무지개날개': 'Cánh Cầu Vồng',
    '불꽃날개': 'Cánh Lửa',
    '초록엘프날개': 'Cánh Tiên Xanh',
    '다크나이트날개': 'Cánh Hắc Kỵ',
    '크리스탈 날개': 'Cánh Pha Lê',
    '데스스피어 날개': 'Cánh Tử Thần',
    '골든 페어리 날개': 'Cánh Tiên Vàng',
    '반짝별구름': 'Mây Sao Xinh',
    '대왕문어 대포': 'Pháo Bạch Tuộc',
    '블랙 샷건': 'Shotgun Đen',
    '클래식 스쿠터': 'Xe Cổ Điển',
    '꼬마 스쿠터': 'Xe Tay Ga Nhỏ',
    '포르새 터보': 'Turbo Porsche',
    '배트카': 'Xe Bat',
    '히어로 다크드래곤': 'Rồng Đen',
    '나비조명': 'Đèn Bướm',
    '웨딩 리본': 'Nơ Cưới',
    '따끈따끈냄비': 'Nồi Nóng Hổi',
    '고대영웅의 망토': 'Choàng Anh Hùng',
    '몬스터의 망토': 'Choàng Quái Vật',
    '인디언망토': 'Choàng Thổ Dân',
    '럭셔리 바바리': 'Khoác Sang Xịn',
    '배찌 노트북 백팩': 'Balo Laptop',
    '배찌 비비통 가방': 'Túi Bibitong',
    '배찌 오콜리 가방': 'Túi Okoli Đỏ',
    '마리드 오콜리 가방': 'Túi Okoli Xanh',
    '마리드 스포티가방': 'Túi Thể Thao',
    '배찌 망치크로스 가방': 'Túi Búa Khò',
    '배찌 허리쌕': 'Túi Hông Khò',
    '배찌 사과바구니': 'Giỏ Táo Khò',
    '아기오리 가방': 'Balo Vịt Con',
    '와팬 가방': 'Túi Huy Hiệu',
    # Bomb skins (`tab 2/2`)
    '데스스피어 물풍선': 'Bom Tử Thần',
    '아이템박스 물풍선': 'Bom Hộp Quà',
    '대왕문어 물풍선': 'Bom Bạch Tuộc',
    '리본문어양 물풍선': 'Bom Bé Tuộc',
    '부자되세요 물풍선': 'Bom Phát Tài',
    '옆집소녀 물풍선': 'Bom Cô Hàng Xóm',
    '허스키댕댕이 물풍선': 'Bom Husky',
    '생크림딸기와플 물풍선': 'Bom Waffle Dâu',
    '트리트리연결 물풍선': 'Bom Cây Noel',
    '성탄연결물풍선': 'Bom Noel',
    '스노우캐슬 물풍선': 'Bom Lâu Đài',
    '하트곰 물풍선': 'Bom Gấu Tim',
    '힙합본 물풍선': 'Bom Hip Hop',
    '파삼물풍선': 'Bom Nhân Sâm',
    '다오컵축구 물풍선': 'Bom Cúp Bóng Đá',
    '배찌볼 물풍선': 'Bom Bóng Khò',
    # Effects (`tab 2/9`)
    '레인보우버블 샤샤샥': 'BM Cầu Vồng',
    '15주년버블버블': 'Bóng 15 Năm',
    '13주년 따라와 풍선': 'Bóng 13 Năm',
    '9주년 플래카드': 'Băng Rôn 9 Năm',
    '따라와 야구공풍선': 'Bóng Chày Bay',
    '따라와 곰풍선': 'Bóng Gấu Cưng',
    '따라와 팬더풍선': 'Bóng Gấu Trúc',
    '따라와 토끼풍선': 'Bóng Thỏ Cưng',
    '따라와 옐로우하트풍선': 'Bóng Tim Vàng',
    '바둥바둥 황제펭귄': 'Bé Cánh Cụt',
    '빙글빙글 검뎅군': 'Cậu Bé Xoay',
    '공놀이 샤샤샥': 'BM Thể Thao',
    '꽃길만걷자 샤샤샥': 'Đường Hoa Xinh',
    '아쿠아 샤샤샥': 'BM Thủy Cung',
    '레인보우 회오리': 'Lốc Cầu Vồng',
    'Bóng mờ Plus': 'Bóng mờ Plus',
    # Notable Slots / Flags / Backgrounds
    '따뜻한어묵과포장마차': 'Quán Chả Cá',
    '달리는 카트맵': 'Đường Đua Kart',
    '낙엽진 가을공원': 'Công Viên Thu',
    '지하철 BnB역': 'Ga Tàu BnB',
    '피로회복 바카스': 'Nước Tăng Lực',
    '슈주-T 말풍선': 'Bóng Thoại SJ-T',
    '스타벚꽃씨앗': 'Hạt Anh Đào Sao',
    '크아독스 치와와': 'Cún Chihuahua',
    '생일축하케익': 'Bánh Sinh Nhật',
    '매직 성탄쾅쾅 망치': 'Búa Noel Phép',
    '레인보우무당벌레따라와': 'Bọ Rùa Cầu Vồng',
    '따라와 햄스터풍선': 'Bóng Hamster',
    '왕꼬물이': 'Bé Sâu Khổng Lồ',
    '동굴표지판': 'Biển Hang Động',
    '우산셋이 나란히': 'Ba Chiếc Dù',
    '감나무와 담': 'Cây Hồng Hàng Rào',
    '누군가보고있다': 'Ánh Mắt Rình',
    '겨울모자': 'Mũ Mùa Đông',
    '하트모양': 'Trái Tim',
    'X-MAS 트리': 'Cây Noel',
}

# Ordered phrase shortenings (applied carefully only when needed / for consistency)
PHRASE_SUBS = [
    ('Bom nước ', 'Bom '),
    ('Phông nền ', 'Nền '),
    ('Hình nền ', 'Nền '),
    ('Bong bóng ', 'Bóng '),
    ('Bóng bay ', 'Bóng '),
    ('Hiệu ứng ', 'H.ứng '),
    ('Trang trí ID ', 'ID '),
    ('TT ID ', 'ID '),
    ('chim cánh cụt', 'Cánh Cụt'),
    ('Chim cánh cụt', 'Cánh Cụt'),
    ('Huy chương vàng đại', 'HC Vàng'),
    ('Huy chương bạc đại', 'HC Bạc'),
    ('Huy chương đồng đại', 'HC Đồng'),
    ('Huy chương vàng', 'HC Vàng'),
    ('Huy chương bạc', 'HC Bạc'),
    ('Huy chương đồng', 'HC Đồng'),
    ('Giáng sinh', 'Noel'),
    ('ông già Noel', 'Noel'),
    ('Ông già Noel', 'Noel'),
    ('sô cô la', 'Socola'),
    ('Sô cô la', 'Socola'),
    ('Ba lô ', 'Balo '),
    ('ba lô ', 'balo '),
    ('Áo choàng ', 'Choàng '),
    ('áo choàng ', 'choàng '),
    ('dễ thương', 'cưng'),
    ('sành điệu', 'chất'),
    ('không mặt', 'Vô Diện'),
    ('theo chân', 'bay'),
    ('theo sau', 'bay'),
    ('lấp lánh', 'xinh'),
    ('chàng trai', 'chàng'),
    ('cô gái', 'nàng'),
    ('Băng đô ', 'B.đô '),
    ('thiên thần', 'Th.Thần'),
    ('Thiên thần', 'Th.Thần'),
    ('kỷ niệm ', ''),
]

# Character names to drop cleanly ONLY on AvatarDeco/Set cards (which show portrait badges)
CHAR_NAMES = [
    'Nhanh Nhẩu', 'Mật Ngọt', 'Đầu Đinh', 'Mọt Sách',
    'Mắt Xanh', 'Khò Khò', 'Bé Bỏng', 'Thịt Mỡ',
    'Thiên Sứ', 'Tí Điệu', 'Ánh Sao', 'Kiêu Sa',
    'Tia Chớp', 'Mắt Biếc', 'Tí Tách', 'Tai Thính', 'Đinh Ốc',
]

# Compact 1-word character nicknames for Emotion cards (tab 2/8, no portrait badge)
CHAR_SHORT_EMO = {
    'Nhanh Nhẩu': 'N.Nhẩu',
    'Mật Ngọt': 'M.Ngọt',
    'Đầu Đinh': 'Đ.Đinh',
    'Mọt Sách': 'M.Sách',
    'Mắt Xanh': 'M.Xanh',
    'Khò Khò': 'Khò Khò',
    'Bé Bỏng': 'Bé Bỏng',
    'Thịt Mỡ': 'Thịt Mỡ',
}

# Clean dictionary to repair truncated Vietnamese endings after removing ".."
DOTDOT_WORD_FIX = [
    ('cao cấ..', 'Cao Cấp'),
    ('trung..', 'Trung'),
    ('Anh h..', 'Anh Hùng'),
    ('hoàng t..', 'Hoàng Tử'),
    ('hoàng..', 'Hoàng Gia'),
    ('công c..', 'Công Chúa'),
    ('phù thủ..', 'Phù Thủy'),
    ('thám hi..', 'Thám Hiểm'),
    ('cô gái..', 'Xinh'),
    ('cô bé n..', 'Nấm'),
    ('cô gái q..', 'Quyến Rũ'),
    ('cô gái á..', 'Áo Đẹp'),
    ('dễ thươ..', 'Cưng'),
    ('dễ thư..', 'Cưng'),
    ('phong c..', 'Phong Cách'),
    ('phong..', 'Phong Cách'),
    ('sườn x..', 'Sườn Xám'),
    ('sườn xá..', 'Sườn Xám'),
    ('âm dư..', 'Âm Dương'),
    ('âm dươn..', 'Âm Dương'),
    ('đen sà..', 'Đen Chất'),
    ('chó bull..', 'Cún Bull'),
    ('cây th..', 'Cây Noel'),
    ('cây thô..', 'Cây Noel'),
    ('lính chì n..', 'Lính Chì'),
    ('lính chì..', 'Lính Chì'),
    ('xuyên t..', 'Xuyên Thấu'),
    ('Cướp b..', 'Cướp Biển'),
    ('thanh lị..', 'Thanh Lịch'),
    ('chấp hà..', 'Chấp Hành'),
    ('gấu nón..', 'Gấu Nón'),
    ('dâu tây..', 'Dâu Tây'),
    ('đặc bi..', 'Đặc Biệt'),
    ('bí ngô..', 'Bí Ngô'),
    ('thỏ h..', 'Thỏ Hồng'),
    ('sô..', 'Socola'),
    ('đạ..', ''),
    ('đại..', ''),
    ('mùa đ..', 'Đông'),
    ('mùa x..', 'Xuân'),
    ('mùa th..', 'Thu'),
    ('Tí Đ..', 'Tí Điệu'),
    ('Tí Tá..', 'Tí Tách'),
    ('Mắt Xa..', 'Mắt Xanh'),
    ('Mắt Bi..', 'Mắt Biếc'),
    ('Thiên..', 'Th.Thần'),
    ('Khò..', 'Khò'),
    ('Bé B..', 'Bé Bỏng'),
    ('Tuần l..', 'Tuần Lộc'),
    ('tuần lộc R..', 'Tuần Lộc'),
    ('Rud..', 'Rudolph'),
    ('R..', 'Rudolph'),
    ('bằng c..', 'Bằng'),
    ('người á..', 'Áo Khoác'),
    ('tân b..', 'Tân Binh'),
    ('vườn n..', 'Vườn'),
    ('nă..', 'Năm Mới'),
    ('trư..', 'Trượt Tuyết'),
    ('mì t..', 'Mì Đen'),
    ('xác..', 'Hoa'),
    ('liên..', 'Liên Hoàn'),
    ('khổn..', 'Khổng Lồ'),
    ('mặt tr..', 'Mặt Trời'),
    ('hành đ..', 'Hành Động'),
]

# Additional KR-suffix exact translations for common Emotion themes
KR_EMO_THEMES = {
    '천사': 'Th.Thần',
    '악마': 'Ác Quỷ',
    '루돌프': 'Tuần Lộc',
    'X-MAS 트리': 'Cây Noel',
    '가을남자': 'Chàng Thu',
    '사랑의 캔디': 'Kẹo Tình',
    '스노우보드': 'Trượt Tuyết',
    '눈사람': 'Người Tuyết',
    '산타': 'Noel',
    '사랑해': 'Yêu',
    '웃기1': 'Cười',
    '화내기1': 'Giận 1',
    '화내기2': 'Giận 2',
    '슬퍼1': 'Buồn',
    '미안해': 'Xin Lỗi',
    '인사1': 'Chào',
    '댄스1': 'Nhảy',
    '세레머니': 'Ăn Mừng',
    '꽃가루': 'Tung Hoa',
    '재되기': 'Hóa Tro',
    '눈물바다': 'Khóc Lụt',
    '돌이되다': 'Hóa Đá',
    '물놀이': 'Đi Bơi',
    '잠수해': 'Lặn Biển',
    '한가위': 'Trung Thu',
    '응원': 'Cổ Vũ',
    '추카추카': 'Chúc Mừng',
    '풍선': 'Bóng',
    '검객': 'Kiếm Khách',
    '희망의 초': 'Nến Hy Vọng',
    '허걱': 'Giật Mình',
    '쇠바스찬': 'Tóc Cam',
    '러브샷': 'Tim Bay',
    '우비동자': 'Áo Mưa',
    '피곤해': 'Buồn Ngủ',
    '손오공': 'Ngộ Không',
    '충성': 'Chào Cờ',
    '프로포즈': 'Cầu Hôn',
    '뽀뽀': 'Hôn',
    '복서': 'Đấm Bốc',
    '바보': 'Ngốc',
    '분신술': 'Phân Thân',
    '우헤헤': 'Cười Đểu',
    '뿡뿡이': 'Xì Hơi',
    '화르륵': 'Bốc Cháy',
    '절하기': 'Cúi Chào',
    '황금돼지': 'Heo Vàng',
    '파워업': 'Tăng Lực',
    '초롱초롱': 'Long Lanh',
    '오리좋아': 'Vịt Cưng',
    '느끼샤방': 'Sến Súa',
    '요술오뚜기': 'Lật Đật',
    '은반위의': 'Trượt Băng',
    '행운 고양이': 'Mèo Thần Tài',
    '선물': 'Quà',
    '메롱': 'Lè Lưỡi',
    '부끄': 'Xấu Hổ',
}

KR_CHAR_PREFIXES = {
    '다오': 'N.Nhẩu',
    '디지니': 'M.Ngọt',
    '모스': 'Đ.Đinh',
    '에띠': 'M.Sách',
    '마리드': 'M.Xanh',
    '배찌': 'Khò Khò',
    '우니': 'Bé Bỏng',
    '케피': 'Thịt Mỡ',
}


def clean_word_end(s: str) -> str:
    s = re.sub(r'\s+', ' ', s).strip()
    if s.endswith('..'):
        for pat, rep in DOTDOT_WORD_FIX:
            if s.endswith(pat):
                s = s[:-len(pat)] + rep
                break
        else:
            # Strip trailing ".." + any dangling 1-2 char stub word cleanly
            s = s.rstrip('.').strip()
            parts = s.split()
            if len(parts) >= 2 and len(parts[-1]) <= 2 and parts[-1].islower():
                parts.pop()
            s = ' '.join(parts)
    # Collapse duplicate spaces / trailing punctuation
    s = re.sub(r'\s+', ' ', s).strip(' ,.-')
    return s


def shorten_vi(vi: str, kr: str, item_type: int, tab: tuple[int, int]) -> str:
    # 1. Exact golden/curated KR override first
    if kr in BY_KR_EXACT:
        return BY_KR_EXACT[kr]
    if vi in BY_KR_EXACT:
        return BY_KR_EXACT[vi]

    # 2. Emotion (`type=3`): keep cute short char tag + compact theme from KR
    if item_type == 3:
        parts = kr.split(' ', 1)
        if len(parts) == 2 and parts[0] in KR_CHAR_PREFIXES:
            cshort = KR_CHAR_PREFIXES[parts[0]]
            th_kr = parts[1].strip()
            if th_kr in KR_EMO_THEMES:
                return f'{KR_EMO_THEMES[th_kr]} {cshort}'
            if '루돌프' in th_kr:
                return f'Tuần Lộc {cshort}'
            if '트리' in th_kr:
                return f'Cây Noel {cshort}'
            if '천사' in th_kr:
                return f'Th.Thần {cshort}'
            if '악마' in th_kr:
                return f'Ác Quỷ {cshort}'

    orig = clean_word_end(vi)
    out = orig

    # 3. Apply clean casual Vietnamese phrase shortenings if long or originally truncated
    if vi.endswith('..') or len(out) > 15:
        for a, b in PHRASE_SUBS:
            out = out.replace(a, b)
        out = re.sub(r'\s+', ' ', out).strip()

    # 4. For AvatarDeco / Set items with a portrait badge, drop redundant char name if still > 15
    if (item_type in (19, 21) or tab in ((2, 4), (2, 5), (2, 6), (2, 7))) and len(out) > 15:
        for ch in CHAR_NAMES:
            if f' {ch} ' in out:
                cand = out.replace(f' {ch} ', ' ', 1)
                if len(cand.strip()) >= 5:
                    out = cand
                    break
            elif out.endswith(f' {ch}'):
                cand = out[:-len(ch) - 1]
                if len(cand.strip()) >= 5:
                    out = cand
                    break
        out = re.sub(r'\s+', ' ', out).strip()

    # 5. If a clean Emotion row is still > 16, swap 2-word char name for compact tag
    if item_type == 3 and len(out) > 16:
        for ch, sh in CHAR_SHORT_EMO.items():
            if ch in out:
                out = out.replace(ch, sh, 1)
                break
        out = re.sub(r'\s+', ' ', out).strip()

    # 6. Never leave any trailing ".." or dangling lowercase single-letter stub
    out = out.replace('..', '').strip(' ,.-')
    out = re.sub(r'\s+', ' ', out).strip(' ,.-')
    # Also strip redundant orphan 'đại' left from truncated 'đại hội'
    out = re.sub(r'\s+đại$', '', out)
    # Remove trailing orphan `t`, `n`, `c`, `r`, `k`, `m`, `d` left by old truncation
    toks = out.split()
    while len(toks) >= 3 and len(toks[-1]) == 1 and toks[-1].islower() and toks[-1] not in ('a',):
        toks.pop()
    out = ' '.join(toks)
    # Keep `s` safety: never return empty string or Hangul
    if not out or re.search(r'[\uac00-\ud7af]', out):
        return vi.replace('..', '').strip() or vi
    return out


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--kr', type=Path, default=DEFAULT_KR)
    ap.add_argument('--srv', type=Path, default=DEFAULT_SRV)
    ap.add_argument('--overrides', type=Path, default=DEFAULT_OVERRIDES)
    ap.add_argument('--apply', action='store_true')
    args = ap.parse_args()

    kr_by_key = {r['key']: r for i in range(4) for r in sa.parse_fxstock_ssi1(args.kr / f'fxstock{i}.ini')}
    ov = json.loads(args.overrides.read_text(encoding='utf-8'))
    vi_ov = ov.setdefault('vi', {})

    changed_rows = 0
    dotdot_before = 0
    dotdot_after = 0
    long18_before = 0
    long18_after = 0
    samples = []

    for i in range(4):
        p = args.srv / f'fxstock{i}.ini'
        orig = p.read_bytes()
        recs = ex.parse_records(t949.ssi_read(orig))
        dirty = False
        for r in recs:
            tab = (r['tail'][15], r['tail'][16])
            if tab[0] >= 10:
                continue
            vi_old = t949.decode(r['name'])
            if vi_old.endswith('..'):
                dotdot_before += 1
            if len(vi_old) > 18:
                long18_before += 1
            kr_row = kr_by_key.get(r['key'])
            kr_n = kr_row['name_bytes'].decode('cp949', 'ignore').strip() if kr_row else ''
            vi_new = shorten_vi(vi_old, kr_n, r['item_type'], tab)
            # Never emit unencodable chars
            try:
                enc = t949.encode(vi_new)
            except Exception:
                vi_new = vi_old.replace('..', '').strip()
                enc = t949.encode(vi_new)
            if vi_new.endswith('..'):
                dotdot_after += 1
            if len(vi_new) > 18:
                long18_after += 1
            if vi_new != vi_old:
                changed_rows += 1
                if len(samples) < 35:
                    samples.append((tab, vi_old, vi_new))
                r['name'] = enc
                dirty = True
                if f"stock:{r['key']}" in vi_ov:
                    vi_ov[f"stock:{r['key']}"] = vi_new
        if dirty and args.apply:
            p.write_bytes(t949.ssi_write(orig, ex.serialize_records(recs)))
            print(f'Wrote {p}')

    if args.apply:
        args.overrides.write_text(json.dumps(ov, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
        print(f'Updated {args.overrides}')

    print(f'Changed rows:   {changed_rows}')
    print(f'Ends with "..": {dotdot_before} -> {dotdot_after}')
    print(f'len > 18 chars: {long18_before} -> {long18_after}')
    print('\nSample changes:')
    for tab, old, new in samples:
        print(f'  {tab} {old!r:28s} -> {new!r}')
    if not args.apply:
        print('\n(dry-run — pass --apply to write)')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
