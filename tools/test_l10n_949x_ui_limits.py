"""Kiểm giới hạn byte 949x ở cả hai nguồn chuỗi UI của bộ dựng."""
import struct
import unittest

import l10n_949x as codec


def pair(key, value):
    return struct.pack('<H', 1) + codec.packed(key.encode()) + codec.packed(value.encode())


class UITextLimitTests(unittest.TestCase):
    def test_room_title_limits_follow_encoded_bytes_in_ssi(self):
        key = 'DefaultRoomTitle2'
        raw = codec.conv_pair(pair(key, 'ệ' * 11), {})
        _, at = codec.lstr(raw, 2)
        value, _ = codec.lstr(raw, at)
        self.assertEqual(len(value), 22)
        self.assertEqual(codec.decode(value), 'ệ' * 11)
        with self.assertRaisesRegex(ValueError, 'DefaultRoomTitle2.*23.*22'):
            codec.conv_pair(pair(key, 'ệ' * 11 + 'a'), {})

    def test_label_counts_display_bytes_after_unescaping_client_string_xml(self):
        fragment = '<Elem><key>ChatToAll</key><string>{}</string></Elem>'
        codec.check_client_string_ui(fragment.format('&lt;ệệệệệệ&gt;'))
        with self.assertRaisesRegex(ValueError, 'ChatToAll.*15.*14'):
            codec.check_client_string_ui(fragment.format('&lt;ệệệệệệa&gt;'))

    def test_bounded_unsupported_text_fails_without_replacement(self):
        with self.assertRaisesRegex(ValueError, 'ChatToOurTeam.*ngoài 949x'):
            codec.conv_pair(pair('ChatToOurTeam', '😀'), {})
        # Other strings retain the existing replacement policy.
        stats = {}
        codec.conv_pair(pair('Unrelated', '😀'), stats)
        self.assertEqual(stats['unmapped'], {'😀': 1})

    def test_sync_gulim_one_copies_proportional_latin_and_keeps_hangul(self):
        def make_fft(n, w, h):
            bpg = (w * h + 7) // 8
            obpg = ((w + 2) * (h + 2) + 7) // 8
            hdr = struct.pack('<8I', 0xFFFF0000, 0, n, w, h, 0, 0, bpg)
            return bytearray(hdr + bytes(n * (1 + bpg) + n * (1 + obpg)))

        n = 0xAC05
        cx = make_fft(n, 12, 16)
        gu = make_fft(n, 12, 12)
        _, ((og_c, sg_c), _) = codec._fft_blocks(cx)
        _, ((og_b, sg_b), _) = codec._fft_blocks(gu)

        # Put proportional 'đ' (adv=7, ink on row 5) in CxUni 12x16 and old 12px 'đ' + Hangul '가' (0xAC00) in Gulim 12x12
        g_d = [[0] * 12 for _ in range(16)]
        g_d[5][2] = 1
        cx[og_c + 0x0111 * sg_c] = 7
        cx[og_c + 0x0111 * sg_c + 1:og_c + (0x0111 + 1) * sg_c] = codec._pack(g_d, 12, 16, sg_c - 1)
        gu[og_b + 0x0111 * sg_b] = 12

        g_ko = [[0] * 12 for _ in range(12)]
        g_ko[3][4] = 1
        gu[og_b + 0xAC00 * sg_b] = 12
        gu[og_b + 0xAC00 * sg_b + 1:og_b + (0xAC00 + 1) * sg_b] = codec._pack(g_ko, 12, 12, sg_b - 1)

        merged, info = codec.sync_gulim_one(bytes(cx), bytes(gu))
        self.assertGreaterEqual(info['copied_proportional_glyphs'], 2)
        self.assertEqual(merged[og_b + 0x0111 * sg_b], 7)
        g_d_out = codec._grid(merged[og_b + 0x0111 * sg_b + 1:og_b + (0x0111 + 1) * sg_b], 12, 12)
        self.assertEqual(g_d_out[4][2], 1)
        # Hangul '가' remains untouched from KR Gulim
        self.assertEqual(merged[og_b + 0xAC00 * sg_b:og_b + (0xAC00 + 1) * sg_b],
                         bytes(gu[og_b + 0xAC00 * sg_b:og_b + (0xAC00 + 1) * sg_b]))
