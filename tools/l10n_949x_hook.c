/* Hook 949x cho bản sao client 00967 (CA-r2-*), nạp ở section .l10n.
 *
 * Mọi chuyển mã trong exe đi qua hai slot IAT MultiByteToWideChar/WideCharToMultiByte.
 * Với codepage 949, hook giải/ghi thêm các mã hai byte của bảng mở rộng tĩnh 949x
 * (tools/l10n_949x.py); mọi đoạn khác chuyển nguyên cho API gốc. Codepage khác đi thẳng API gốc.
 * Thêm hook PeekMessageA, ImmGetCompositionStringA/W và gethostbyname loopback (xem dưới).
 * Biên dịch: tools/l10n_949x_patch.py (clang i386 freestanding, nhị phân phẳng).
 */
#include "l10n_949x_table.h"

typedef unsigned char u8;
typedef unsigned short u16;
typedef int(__attribute__((stdcall)) * mb2wc_t)(unsigned, unsigned, const char *, int, u16 *, int);
typedef int(__attribute__((stdcall)) * wc2mb_t)(unsigned, unsigned, const u16 *, int, char *, int, const char *, int *);

#define SLOT_MB2WC ((void **)IAT_MB2WC)
#define SLOT_WC2MB ((void **)IAT_WC2MB)

mb2wc_t orig_mb2wc;
wc2mb_t orig_wc2mb;
unsigned l10n_stats[4]; /* số lần decode/encode có ký tự mở rộng; đọc được bằng debugger */

static int ext_index(u8 lead, u8 trail) {
    int t;
    if (lead < 0xC7 || lead == 0xFF) return -1;
    if (trail >= 0x41 && trail <= 0x5A) t = trail - 0x41;
    else if (trail >= 0x61 && trail <= 0x7A) t = 26 + trail - 0x61;
    else if (trail >= 0x81 && trail <= 0xA0) t = 52 + trail - 0x81;
    else return -1;
    t += (lead - 0xC7) * 84;
    return t < EXT_COUNT ? t : -1;
}

static int ext_lookup(u16 c) {
    int lo = 0, hi = EXT_COUNT - 1;
    if (c < 0xA0) return -1;
    while (lo <= hi) {
        int mid = (lo + hi) >> 1;
        if (ext_sorted[mid] == c) return ext_sorted_idx[mid];
        if (ext_sorted[mid] < c) lo = mid + 1; else hi = mid - 1;
    }
    return -1;
}

static const u8 trails[84] = {
    0x41,0x42,0x43,0x44,0x45,0x46,0x47,0x48,0x49,0x4A,0x4B,0x4C,0x4D,0x4E,0x4F,0x50,0x51,0x52,0x53,0x54,0x55,0x56,0x57,0x58,0x59,0x5A,
    0x61,0x62,0x63,0x64,0x65,0x66,0x67,0x68,0x69,0x6A,0x6B,0x6C,0x6D,0x6E,0x6F,0x70,0x71,0x72,0x73,0x74,0x75,0x76,0x77,0x78,0x79,0x7A,
    0x81,0x82,0x83,0x84,0x85,0x86,0x87,0x88,0x89,0x8A,0x8B,0x8C,0x8D,0x8E,0x8F,0x90,0x91,0x92,0x93,0x94,0x95,0x96,0x97,0x98,0x99,0x9A,
    0x9B,0x9C,0x9D,0x9E,0x9F,0xA0};

__attribute__((stdcall)) int hook_mb2wc(unsigned cp, unsigned flags, const char *src, int n, u16 *dst, int dn) {
    const u8 *s = (const u8 *)src;
    int len, i, start, out, found = 0;
    if (cp != 949 || !s || n == 0 || dn < 0) return orig_mb2wc(cp, flags, src, n, dst, dn);
    if (n < 0) { for (len = 0; s[len]; len++) {} len++; } else len = n;
    for (i = 0; i < len;) {
        if (s[i] < 0x80) { i++; continue; }
        if (i + 1 < len && ext_index(s[i], s[i + 1]) >= 0) { found = 1; break; }
        i += 2;
    }
    if (!found) return orig_mb2wc(cp, flags, src, n, dst, dn);
    l10n_stats[0]++;
    out = 0; start = 0; i = 0;
    for (;;) {
        int k = -1;
        if (i < len) {
            if (s[i] < 0x80) { i++; continue; }
            if (i + 1 < len) k = ext_index(s[i], s[i + 1]);
            if (k < 0) { i += 2; if (i > len) i = len; continue; }
        }
        if (i > start) {
            int r;
            if (dn && out >= dn) return 0;
            r = orig_mb2wc(cp, flags, src + start, i - start, dn ? dst + out : 0, dn ? dn - out : 0);
            if (r <= 0) return 0;
            out += r;
        }
        if (i >= len) break;
        if (dn) { if (out >= dn) return 0; dst[out] = ext_uni[k]; }
        out++; i += 2; start = i;
    }
    return out;
}

__attribute__((stdcall)) int hook_wc2mb(unsigned cp, unsigned flags, const u16 *src, int n, char *dst, int dn,
                                        const char *def, int *used) {
    int len, i, start, out, any_used = 0, found = 0;
    if (cp != 949 || !src || n == 0 || dn < 0) return orig_wc2mb(cp, flags, src, n, dst, dn, def, used);
    if (n < 0) { for (len = 0; src[len]; len++) {} len++; } else len = n;
    for (i = 0; i < len; i++) if (src[i] >= 0xA0 && ext_lookup(src[i]) >= 0) { found = 1; break; }
    if (!found) return orig_wc2mb(cp, flags, src, n, dst, dn, def, used);
    l10n_stats[1]++;
    out = 0; start = 0; i = 0;
    for (;;) {
        int k = -1;
        if (i < len) { k = src[i] >= 0xA0 ? ext_lookup(src[i]) : -1; if (k < 0) { i++; continue; } }
        if (i > start) {
            int r, u = 0;
            if (dn && out >= dn) return 0;
            r = orig_wc2mb(cp, flags, src + start, i - start, dn ? dst + out : 0, dn ? dn - out : 0, def, used ? &u : 0);
            if (r <= 0) return 0;
            out += r; any_used |= u;
        }
        if (i >= len) break;
        if (dn) {
            if (out + 2 > dn) return 0;
            dst[out] = (char)(0xC7 + k / 84); dst[out + 1] = (char)trails[k % 84];
        }
        out += 2; i++; start = i;
    }
    if (used) *used = any_used;
    return out;
}

/* Nhập liệu: cửa sổ game là ANSI và lấy message bằng PeekMessageA, nên WM_CHAR ngoài bảng mã ACP thành '?'.
 * Hai hệ ô nhập của client (0x15222C8 và 0x1514A29) chỉ nhận chữ ngoài ASCII qua composition IME
 * (WM_IME_COMPOSITION + GCS_RESULTSTR); hệ thứ hai cố ý bỏ cặp DBCS đến bằng WM_CHAR. Hook lấy message bằng
 * PeekMessageW; WM_CHAR ngoài ASCII (Unikey/VK_PACKET hay xdotool) được đổi thành WM_IME_COMPOSITION với
 * GCS_RESULTSTR, và hai hook ImmGetCompositionStringA/W trả đúng ký tự đó (A: mã 949x) cho lần xử lý message này.
 * Composition thật của IME đi nguyên vẹn khi không có ký tự tiêm. */
typedef struct { void *hwnd; unsigned message, wParam; long lParam; unsigned time; long x, y; } msg_t;
typedef int(__attribute__((stdcall)) * peek_t)(msg_t *, void *, unsigned, unsigned, unsigned);
typedef long(__attribute__((stdcall)) * imm_t)(void *, unsigned, void *, unsigned);
typedef void *(__attribute__((stdcall)) * gmh_t)(const char *);
typedef void *(__attribute__((stdcall)) * gpa_t)(void *, const char *);
peek_t orig_peeka, peekw;
typedef int(__attribute__((stdcall)) * translate_t)(msg_t *);
static translate_t translate;
imm_t orig_imma, orig_immw;
#ifdef L10N_MSGBOXW
typedef int(__attribute__((stdcall)) * msgboxa_t)(void *, const char *, const char *, unsigned);
typedef int(__attribute__((stdcall)) * msgboxw_t)(void *, const u16 *, const u16 *, unsigned);
msgboxa_t orig_msgboxa;
msgboxw_t orig_msgboxw;
#endif
static u16 inj_char;
static int inj_active;

#ifdef L10N_TRACE
/* Bản chẩn đoán: ghi sự kiện nhập liệu vào l10n-trace.log trong thư mục làm việc của game. */
typedef void *(__attribute__((stdcall)) * cfa_t)(const char *, unsigned, unsigned, void *, unsigned, unsigned, void *);
typedef int(__attribute__((stdcall)) * wf_t)(void *, const void *, unsigned, unsigned *, void *);
static cfa_t tr_create;
static wf_t tr_write;
static void *tr_file;
static void trace(char tag, unsigned a, unsigned b, unsigned c) {
    char line[48];
    unsigned v[3] = {a, b, c}, n = 0, w;
    if (!tr_file) return;
    line[n++] = tag;
    for (int k = 0; k < 3; k++) {
        line[n++] = ' ';
        for (int sh = 28; sh >= 0; sh -= 4) line[n++] = "0123456789abcdef"[(v[k] >> sh) & 15];
    }
    line[n++] = '\n';
    tr_write(tr_file, line, n, &w, 0);
}
#else
#define trace(tag, a, b, c) ((void)0)
#endif

__attribute__((stdcall)) int hook_peeka(msg_t *m, void *hwnd, unsigned fmin, unsigned fmax, unsigned flags) {
    int r;
    if (!peekw) return orig_peeka(m, hwnd, fmin, fmax, flags);
    if (flags & 1) inj_active = 0;
    r = peekw(m, hwnd, fmin, fmax, flags);
#ifdef L10N_TRACE
    if (r && (flags & 1) && ((m->message >= 0x100 && m->message <= 0x10F) || (m->message >= 0x280 && m->message <= 0x291)))
        trace('M', m->message, m->wParam, (unsigned)m->lParam);
    {
        /* Trạng thái bộ quản lý nhập 0x1514A29 (con trỏ toàn cục 0x19DB898): +0x20 control focus, +0x24 mode. */
        static unsigned last_focus = 1, last_mode = 7;
        unsigned *im = *(unsigned **)0x19DB898;
        if (im && (im[8] != last_focus || im[9] != last_mode)) {
            last_focus = im[8]; last_mode = im[9];
            trace('Z', im[8], im[9], m ? m->time : 0);
        }
    }
#endif
    if (r && (flags & 1) && (m->message == 0x100 || m->message == 0x101) && m->wParam == 0xE7) {
        /* VK_PACKET mang ký tự Unicode ở HIWORD(lParam); client đọc phần đó như scan code nên một số ký tự
         * (vd 하 -> 0x58) kích phím tắt trong phòng và khóa ô nhập (CInputMan+0x24 qua 0xB916D0). Tự dịch
         * phím này ở đây để sinh WM_CHAR, rồi giao cho game WM_NULL thay cho phím. */
        if (m->message == 0x100 && translate) translate(m);
        trace('K', m->message, (unsigned)m->lParam, 0);
        m->message = 0;
        m->wParam = 0;
        m->lParam = 0;
        return r;
    }
    if (r && m->message == 0x102 && m->wParam >= 0x80 && m->wParam <= 0xFFFF &&
        !(m->wParam >= 0xD800 && m->wParam <= 0xDFFF)) {
        l10n_stats[2]++;
        trace('P', flags, m->wParam, (unsigned)m->hwnd);
        if (flags & 1) { inj_char = (u16)m->wParam; inj_active = 1; }
        m->message = 0x10F; /* WM_IME_COMPOSITION */
        m->lParam = 0x800;  /* GCS_RESULTSTR */
    }
    return r;
}

__attribute__((stdcall)) long hook_immw(void *himc, unsigned index, void *buf, unsigned len) {
    trace('W', index, len, inj_active ? inj_char : 0xFFFFFFFF);
    if (!inj_active) return orig_immw(himc, index, buf, len);
    if (index != 0x800) return 0;
    if (len == 0) return 2;
    if (len < 2) return -1;
    *(u16 *)buf = inj_char;
    return 2;
}

__attribute__((stdcall)) long hook_imma(void *himc, unsigned index, void *buf, unsigned len) {
    char b[4];
    int n;
    trace('A', index, len, inj_active ? inj_char : 0xFFFFFFFF);
    if (!inj_active) return orig_imma(himc, index, buf, len);
    if (index != 0x800) return 0;
    n = hook_wc2mb(949, 0, &inj_char, 1, b, 4, 0, 0);
    if (n <= 0) { b[0] = '?'; n = 1; }
    if (len == 0) return n;
    if (len < (unsigned)n) return -1;
    for (int i = 0; i < n; i++) ((char *)buf)[i] = b[i];
    return n;
}

#ifdef L10N_MSGBOXW
__attribute__((stdcall)) int hook_messageboxa(void *hwnd, const char *text, const char *cap, unsigned utype) {
    u16 wtext[1024], wcap[256];
    const u16 *wt = 0, *wc = 0;
    if (!orig_msgboxw) return orig_msgboxa(hwnd, text, cap, utype);
    if (text) {
        if (hook_mb2wc(949, 0, text, -1, wtext, 1024) <= 0) return orig_msgboxa(hwnd, text, cap, utype);
        wt = wtext;
    }
    if (cap) {
        if (hook_mb2wc(949, 0, cap, -1, wcap, 256) <= 0) return orig_msgboxa(hwnd, text, cap, utype);
        wc = wcap;
    }
    return orig_msgboxw(hwnd, wt, wc, utype);
}
#endif

#ifdef L10N_TRACE
/* Bản chẩn đoán: bọc wndproc của lớp cửa sổ để ghi cả message gửi thẳng (SendMessage), như WM_IME_*. */
typedef long(__attribute__((stdcall)) * wndproc_t)(void *, unsigned, unsigned, long);
typedef unsigned short(__attribute__((stdcall)) * regcls_t)(void *);
static regcls_t orig_regcls;
static wndproc_t wp_orig[4];
static int wp_count;
static long wp_call(int k, void *h, unsigned m, unsigned w, long l) {
    if ((m >= 0x10D && m <= 0x10F) || (m >= 0x281 && m <= 0x291) || m == 7 || m == 8 || m == 6)
        trace('S', (unsigned)k << 16 | m, w, (unsigned)l);
    return wp_orig[k](h, m, w, l);
}
#define WP(k) __attribute__((stdcall)) static long wp##k(void *h, unsigned m, unsigned w, long l) { return wp_call(k, h, m, w, l); }
WP(0) WP(1) WP(2) WP(3)
static const wndproc_t wp_wrap[4] = {wp0, wp1, wp2, wp3};
__attribute__((stdcall)) unsigned short hook_regcls(void *wc) {
    wndproc_t *slot = (wndproc_t *)((char *)wc + 8);
    if (wp_count < 4 && *slot) {
        wp_orig[wp_count] = *slot;
        *slot = wp_wrap[wp_count];
        trace('R', wp_count, (unsigned)wp_orig[wp_count], 0);
        wp_count++;
    }
    return orig_regcls(wc);
}
/* Bọc +212 (chèn kết quả composition) và +228 (chèn byte) của ô nhập ORG để xem nhánh từ chối. */
typedef void(__attribute__((thiscall)) * ins212_t)(unsigned *, unsigned *);
typedef int(__attribute__((thiscall)) * ins228_t)(unsigned *, unsigned char *, int);
static ins212_t orig212;
static ins228_t orig228;
__attribute__((thiscall)) static void w212(unsigned *t, unsigned *a2) {
    trace('E', a2[4] | t[339] << 16, t[6] | t[79] << 16, t[598] | t[597] << 16);
    orig212(t, a2);
    trace('e', t[339], t[6] | t[79] << 16, t[598] | t[597] << 16);
}
__attribute__((stdcall)) static int dummy_unused(void) { return 0; }
__attribute__((thiscall)) static int w228(unsigned *t, unsigned char *a2, int a3) {
    int r;
    trace('F', a2[0] | a2[1] << 8 | (unsigned)a3 << 16, t[6] | t[79] << 16, t[598] | t[597] << 16);
    r = orig228(t, a2, a3);
    trace('f', (unsigned)r, t[6] | t[79] << 16, t[598] | t[597] << 16);
    return r;
}
typedef int(__attribute__((thiscall)) * ime48_t)(unsigned *, int, int, unsigned short *);
typedef int(__attribute__((thiscall)) * ime300_t)(unsigned *, int, int);
static ime48_t orig48;
static ime300_t orig300;
__attribute__((thiscall)) static int w48(unsigned *t, int kind, int len, unsigned short *w) {
    int r;
    trace('G', (unsigned)kind, (unsigned)len, (kind == 64 || kind == 1) && w && len > 0 ? w[0] : 0);
    r = orig48(t, kind, len, w);
    trace('g', (unsigned)r, t[346], t[345]);
    return r;
}
__attribute__((thiscall)) static int w300(unsigned *t, int ch, int lp) {
    int r = orig300(t, ch, lp);
    trace('H', (unsigned)ch, (unsigned)r, t[346]);
    return r;
}
typedef int(__attribute__((thiscall)) * navi_t)(unsigned *);
static navi_t orig_navi;
__attribute__((thiscall)) static int wnavi(unsigned *t) {
    static unsigned last[4];
    unsigned *im = *(unsigned **)0x19DB898;
    unsigned before = im ? im[9] : 9;
    int r = orig_navi(t);
    unsigned after = im ? im[9] : 9;
    unsigned cur[4] = {t[0x48 / 4] | t[0x4C / 4] << 16, t[0x60 / 4] | t[0x64 / 4] << 16,
                       ((unsigned char *)t)[272] | ((unsigned char *)t)[2188] << 8 | t[0x90 / 4] << 16, after};
    if (before != after || cur[0] != last[0] || cur[1] != last[1] || cur[2] != last[2]) {
        trace('N', cur[0], cur[1], cur[2] | after << 31);
        for (int i = 0; i < 4; i++) last[i] = cur[i];
    }
    return r;
}
static void wrap_edit_vtables(void) {
    {
        void **v = (void **)VT_NAVI;
        if ((unsigned)v[0x44 / 4] == 0x790940) { orig_navi = (navi_t)v[0x44 / 4]; v[0x44 / 4] = (void *)wnavi; }
    }
    static const unsigned ime[] = {VT_EDITIME, VT_TEMPCHATEDITIME};
    for (int i = 0; i < 2; i++) {
        void **v = (void **)ime[i];
        if (!orig48) orig48 = (ime48_t)v[48 / 4];
        if (!orig300) orig300 = (ime300_t)v[300 / 4];
        if (v[48 / 4] == (void *)orig48) v[48 / 4] = (void *)w48;
        if (v[300 / 4] == (void *)orig300) v[300 / 4] = (void *)w300;
    }
    static const unsigned vts[] = {VT_EDITORG, VT_TEMPCHATEDITORG};
    for (int i = 0; i < 2; i++) {
        void **v = (void **)vts[i];
        if (!orig212) orig212 = (ins212_t)v[212 / 4];
        if (!orig228) orig228 = (ins228_t)v[228 / 4];
        if (v[212 / 4] == (void *)orig212) v[212 / 4] = (void *)w212;
        if (v[228 / 4] == (void *)orig228) v[228 / 4] = (void *)w228;
    }
    (void)dummy_unused;
}
#endif

struct hostent_v4 {
    char *h_name;
    char **h_aliases;
    short h_addrtype;
    short h_length;
    char **h_addr_list;
};
typedef struct hostent_v4 *(__attribute__((stdcall)) * gethostbyname_t)(const char *);
static gethostbyname_t orig_gethostbyname;
static char lo1_name[] = "localhost";
static char lo2_name[] = "kr-local";
static char *empty_aliases[1] = {0};
static u8 lo1_ip[4] = {127, 0, 0, 1};
static char *lo1_list[2] = {(char *)lo1_ip, 0};
static struct hostent_v4 lo1_ent = {lo1_name, empty_aliases, 2, 4, lo1_list};
static u8 lo2_ip[4] = {127, 0, 0, 2};
static char *lo2_list[2] = {(char *)lo2_ip, 0};
static struct hostent_v4 lo2_ent = {lo2_name, empty_aliases, 2, 4, lo2_list};

static int str_len_ascii(const char *s) {
    int n = 0;
    if (!s) return 0;
    while (s[n]) n++;
    return n;
}

static int eq_ascii_ci(const char *a, const char *b) {
    int i = 0;
    if (!a || !b) return 0;
    for (;; i++) {
        u8 ca = (u8)a[i], cb = (u8)b[i];
        if (ca >= 'A' && ca <= 'Z') ca = (u8)(ca + 32);
        if (cb >= 'A' && cb <= 'Z') cb = (u8)(cb + 32);
        if (ca != cb) return 0;
        if (!ca) return 1;
    }
}

static int ends_with_ci(const char *s, const char *suffix) {
    int sl = str_len_ascii(s), fl = str_len_ascii(suffix);
    if (!s || !suffix || sl < fl) return 0;
    return eq_ascii_ci(s + (sl - fl), suffix);
}

/* Chuyển các tên miền đăng nhập/bootstrap sang loopback 127.0.0.1 để không cần quyền Admin sửa hosts,
 * chặn truy vấn ra ngoài các tên miền nhà phát hành cũ, và bảo đảm tên máy cục bộ luôn trả IPv4 hợp lệ. */
__attribute__((stdcall)) struct hostent_v4 *hook_gethostbyname(const char *name) {
    struct hostent_v4 *res;
    if (eq_ascii_ci(name, "lslist.crazyarcade.com") ||
        eq_ascii_ci(name, "dream-login-ca.nexon.com") ||
        eq_ascii_ci(name, "happy-login-ca.nexon.com")) {
        return &lo1_ent;
    }
    if (eq_ascii_ci(name, "nexonclub.com") ||
        ends_with_ci(name, ".nexon.com") ||
        ends_with_ci(name, ".nexon.net") ||
        ends_with_ci(name, ".nexoncdn.co.kr") ||
        ends_with_ci(name, ".crazyarcade.com") ||
        ends_with_ci(name, ".sdo.com") ||
        ends_with_ci(name, ".beanfun.com")) {
        return 0;
    }
    res = orig_gethostbyname ? orig_gethostbyname(name) : 0;
    if (!res || res->h_addrtype != 2 || res->h_length != 4 || !res->h_addr_list || !res->h_addr_list[0]) {
        return &lo2_ent;
    }
    return res;
}

/* =========================================================================
 * LANBoom Display Scaler: Auto HiDPI 4:3 + Free 4:3 Resize + Borderless 4:3
 * Hooks CRenderD3D9 (vtable 0x17af840) which natively renders 800x600 and
 * GPU-scales via StretchRect (POINT for integer 2x/3x, LINEAR for 1.5x)
 * with built-in mouse scaling via CRenderD3D9::GetScaleFactor().
 * ========================================================================= */
typedef struct { long left, top, right, bottom; } rect_t;
typedef struct { long x, y; } point_t;
typedef struct { void *hwnd, *hwndInsertAfter; int x, y, cx, cy; unsigned flags; } windowpos_t;
typedef struct { point_t reserved, max_size, max_pos, min_track, max_track; } minmaxinfo_t;
typedef struct {
    unsigned cbSize, style;
    void *lpfnWndProc;
    int cbClsExtra, cbWndExtra;
    void *hInstance, *hIcon, *hCursor, *hbrBackground;
    const char *lpszMenuName, *lpszClassName;
    void *hIconSm;
} wndclassexa_t;

typedef int(__attribute__((thiscall)) * d3d9_init_t)(void *, void *, int, int, int, int, int);
typedef u8(__attribute__((thiscall)) * d3d9_validate_t)(void *, const int *);
typedef u8(__attribute__((thiscall)) * d3d9_changesize_t)(void *, const int *, int);
typedef long(__attribute__((stdcall)) * disp_wndproc_t)(void *, unsigned, unsigned, long);

typedef int(__attribute__((stdcall)) * vprotect_t)(void *, unsigned, unsigned, unsigned *);
typedef unsigned(__attribute__((stdcall)) * getenv_t)(const char *, char *, unsigned);
typedef void *(__attribute__((stdcall)) * createfilea_t)(const char *, unsigned, unsigned, void *, unsigned, unsigned, void *);
typedef int(__attribute__((stdcall)) * readfile_t)(void *, void *, unsigned, unsigned *, void *);
typedef int(__attribute__((stdcall)) * writefile_t)(void *, const void *, unsigned, unsigned *, void *);
typedef int(__attribute__((stdcall)) * closehandle_t)(void *);

typedef int(__attribute__((stdcall)) * getsysmetrics_t)(int);
typedef int(__attribute__((stdcall)) * spi_t)(unsigned, unsigned, void *, unsigned);
typedef long(__attribute__((stdcall)) * getwlong_t)(void *, int);
typedef long(__attribute__((stdcall)) * setwlong_t)(void *, int, long);
typedef long(__attribute__((stdcall)) * callwndproc_t)(disp_wndproc_t, void *, unsigned, unsigned, long);
typedef int(__attribute__((stdcall)) * adjrect_t)(rect_t *, unsigned, int);
typedef int(__attribute__((stdcall)) * setwinpos_t)(void *, void *, int, int, int, int, unsigned);
typedef int(__attribute__((stdcall)) * getrect_t)(void *, rect_t *);
typedef void *(__attribute__((stdcall)) * createwina_t)(unsigned, const char *, const char *, unsigned, int, int, int, int, void *, void *, void *, void *);
typedef int(__attribute__((stdcall)) * destroywin_t)(void *);
typedef int(__attribute__((stdcall)) * showwin_t)(void *, int);
typedef int(__attribute__((stdcall)) * setfg_t)(void *);
typedef int(__attribute__((stdcall)) * isiconic_t)(void *);
typedef unsigned short(__attribute__((stdcall)) * regclsa_t)(const wndclassexa_t *);
typedef long(__attribute__((stdcall)) * defwndproc_t)(void *, unsigned, unsigned, long);
typedef void *(__attribute__((stdcall)) * getstockobj_t)(int);
typedef void *(__attribute__((stdcall)) * getdc_t)(void *);
typedef int(__attribute__((stdcall)) * releasedc_t)(void *, void *);
typedef int(__attribute__((stdcall)) * fillrect_t)(void *, const rect_t *, void *);
typedef void *(__attribute__((stdcall)) * bink_buf_open_t)(void *, unsigned, unsigned, unsigned);
typedef int(__attribute__((stdcall)) * bink_buf_set_scale_t)(void *, unsigned, unsigned);
typedef void *(__attribute__((thiscall)) * loginstage_cmd_t)(void *, unsigned);

static d3d9_init_t orig_d3d9_init;
static d3d9_validate_t orig_d3d9_validate;
static d3d9_changesize_t orig_d3d9_changesize;
static bink_buf_open_t orig_bink_buf_open;
static bink_buf_set_scale_t orig_bink_buf_set_scale;
static loginstage_cmd_t orig_loginstage_cmd;

static getenv_t d_getenv;
static createfilea_t d_createfile;
static readfile_t d_readfile;
static writefile_t d_writefile;
static closehandle_t d_closehandle;
static getsysmetrics_t d_getmetrics;
static spi_t d_spi;
static getwlong_t d_getwlong;
static setwlong_t d_setwlong;
static callwndproc_t d_callwndproc;
static adjrect_t d_adjrect;
static setwinpos_t d_setwinpos;
static getrect_t d_getwinrect;
static getrect_t d_getclientrect;
static createwina_t d_createwin;
static destroywin_t d_destroywin;
static showwin_t d_showwin;
static setfg_t d_setfg;
static isiconic_t d_isiconic;
static regclsa_t d_regcls;
static defwndproc_t d_defwndproc;
static getstockobj_t d_getstockobj;
static getdc_t d_getdc;
static releasedc_t d_releasedc;
static fillrect_t d_fillrect;

static void *g_d3d9_renderer;
static void *g_game_hwnd;
static void *g_matte_hwnd;
static disp_wndproc_t g_orig_game_wndproc;
static int g_disp_w = 800;
static int g_disp_h = 600;
static int g_disp_win_w = 800;
static int g_disp_win_h = 600;
static int g_disp_borderless;
static int g_disp_in_resize;
static int g_user_sizing;
static int g_matte_class_ok;
static char g_disp_save_path[512];
static char g_register_trigger_path[512];

static int parse_wxh(const char *s, int *out_w, int *out_h) {
    int w = 0, h = 0, i = 0;
    if (!s) return 0;
    while (s[i] == ' ' || s[i] == '\t') i++;
    if (s[i] < '0' || s[i] > '9') return 0;
    while (s[i] >= '0' && s[i] <= '9') {
        w = w * 10 + (s[i] - '0');
        if (w > 7680) return 0;
        i++;
    }
    if (s[i] != 'x' && s[i] != 'X') return 0;
    i++;
    if (s[i] < '0' || s[i] > '9') return 0;
    while (s[i] >= '0' && s[i] <= '9') {
        h = h * 10 + (s[i] - '0');
        if (h > 4320) return 0;
        i++;
    }
    if (w < 800 || h < 600) return 0;
    *out_w = w;
    *out_h = h;
    return 1;
}

static void get_work_area(rect_t *wa) {
    if (d_spi && d_spi(0x30 /*SPI_GETWORKAREA*/, 0, wa, 0) &&
        wa->right > wa->left && wa->bottom > wa->top) {
        return;
    }
    wa->left = 0;
    wa->top = 0;
    wa->right = d_getmetrics ? d_getmetrics(0) : 1024;
    wa->bottom = d_getmetrics ? d_getmetrics(1) : 768;
    if (wa->right < 800) wa->right = 800;
    if (wa->bottom < 600) wa->bottom = 600;
}

static void get_monitor_size(int *mw, int *mh) {
    int w = d_getmetrics ? d_getmetrics(0) : 1024;
    int h = d_getmetrics ? d_getmetrics(1) : 768;
    if (w < 800) w = 800;
    if (h < 600) h = 600;
    *mw = w;
    *mh = h;
}

static void clamp_4x3(int in_w, int max_w, int max_h, int *out_w, int *out_h) {
    int limit_w = max_w;
    int from_h = (max_h * 4) / 3;
    if (from_h < limit_w) limit_w = from_h;
    limit_w &= ~3;
    if (limit_w < 800) limit_w = 800;
    int w = (in_w + 2) & ~3;
    if (w < 800) w = 800;
    if (w > limit_w) w = limit_w;
    *out_w = w;
    *out_h = (w * 3) / 4;
}

static void compute_borderless_4x3(int *out_w, int *out_h) {
    int mw, mh;
    get_monitor_size(&mw, &mh);
    clamp_4x3(mw, mw, mh, out_w, out_h);
}

static void compute_auto_window_4x3(int *out_w, int *out_h) {
    static const int presets[5][2] = {
        {2400, 1800},
        {1600, 1200},
        {1200, 900},
        {1024, 768},
        {800, 600},
    };
    rect_t wa;
    get_work_area(&wa);
    int max_w = (int)(wa.right - wa.left) - 32;
    int max_h = (int)(wa.bottom - wa.top) - 60;
    for (int i = 0; i < 5; i++) {
        if (presets[i][0] <= max_w && presets[i][1] <= max_h) {
            *out_w = presets[i][0];
            *out_h = presets[i][1];
            return;
        }
    }
    *out_w = 800;
    *out_h = 600;
}

static void load_saved_size(int *out_w, int *out_h, int *ok) {
    char buf[64];
    unsigned rd = 0;
    *ok = 0;
    if (!g_disp_save_path[0] || !d_createfile || !d_readfile || !d_closehandle) return;
    void *f = d_createfile(g_disp_save_path, 0x80000000 /*GENERIC_READ*/, 1 /*FILE_SHARE_READ*/,
                           0, 3 /*OPEN_EXISTING*/, 0x80, 0);
    if (!f || f == (void *)-1) return;
    if (d_readfile(f, buf, sizeof(buf) - 1, &rd, 0) && rd > 0) {
        buf[rd] = 0;
        int w = 0, h = 0;
        if (parse_wxh(buf, &w, &h)) {
            rect_t wa;
            get_work_area(&wa);
            clamp_4x3(w, (int)(wa.right - wa.left) - 24, (int)(wa.bottom - wa.top) - 48, out_w, out_h);
            *ok = 1;
        }
    }
    d_closehandle(f);
}

static void trigger_launcher_register(void) {
    unsigned wr = 0;
    if (!g_register_trigger_path[0] || !d_createfile || !d_writefile || !d_closehandle) return;
    void *f = d_createfile(g_register_trigger_path, 0x40000000 /*GENERIC_WRITE*/, 1,
                           0, 2 /*CREATE_ALWAYS*/, 0x80, 0);
    if (!f || f == (void *)-1) return;
    d_writefile(f, "1\n", 2, &wr, 0);
    d_closehandle(f);
}

static __attribute__((thiscall)) void *hook_loginstage_cmd(void *self, unsigned cmd_id) {
    if (cmd_id == 1001 && g_register_trigger_path[0]) {
        trigger_launcher_register();
        return self;
    }
    return orig_loginstage_cmd ? orig_loginstage_cmd(self, cmd_id) : self;
}

static __attribute__((stdcall)) void *hook_bink_buf_open(void *hwnd, unsigned w, unsigned h, unsigned flags) {
    /* Clear full scaled window to pure black before Bink draws intro frames so
     * no uninitialized yellow/garbage border ever shows around nm.bik. */
    if (hwnd && d_getdc && d_releasedc && d_getclientrect && d_fillrect && d_getstockobj) {
        rect_t cr;
        if (d_getclientrect(hwnd, &cr)) {
            void *hdc = d_getdc(hwnd);
            if (hdc) {
                void *br = d_getstockobj(4 /*BLACK_BRUSH*/);
                if (br) d_fillrect(hdc, &cr, br);
                d_releasedc(hwnd, hdc);
            }
        }
    }
    return orig_bink_buf_open ? orig_bink_buf_open(hwnd, w, h, flags) : 0;
}

static __attribute__((stdcall)) int hook_bink_buf_set_scale(void *buf, unsigned w, unsigned h) {
    if (g_disp_w >= 800 && g_disp_h >= 600) {
        w = (unsigned)g_disp_w;
        h = (unsigned)g_disp_h;
    }
    return orig_bink_buf_set_scale ? orig_bink_buf_set_scale(buf, w, h) : 0;
}

static void save_custom_size(int w, int h) {
    char buf[32];
    int pos = 0, tmp[10], n = 0, v;
    unsigned wr = 0;
    if (!g_disp_save_path[0] || !d_createfile || !d_writefile || !d_closehandle) return;
    v = w;
    do { tmp[n++] = v % 10; v /= 10; } while (v > 0 && n < 10);
    while (n > 0) buf[pos++] = (char)('0' + tmp[--n]);
    buf[pos++] = 'x';
    v = h;
    do { tmp[n++] = v % 10; v /= 10; } while (v > 0 && n < 10);
    while (n > 0) buf[pos++] = (char)('0' + tmp[--n]);
    buf[pos++] = '\n';
    void *f = d_createfile(g_disp_save_path, 0x40000000 /*GENERIC_WRITE*/, 1,
                           0, 2 /*CREATE_ALWAYS*/, 0x80, 0);
    if (!f || f == (void *)-1) return;
    d_writefile(f, buf, (unsigned)pos, &wr, 0);
    d_closehandle(f);
}

static __attribute__((stdcall)) long matte_wndproc(void *hwnd, unsigned msg, unsigned wp, long lp) {
    if (msg == 0x0201 /*WM_LBUTTONDOWN*/ || msg == 0x0204 /*WM_RBUTTONDOWN*/ ||
        (msg == 0x0006 /*WM_ACTIVATE*/ && (wp & 0xFFFF) != 0)) {
        if (g_game_hwnd && d_setfg) d_setfg(g_game_hwnd);
        return 0;
    }
    return d_defwndproc ? d_defwndproc(hwnd, msg, wp, lp) : 0;
}

static void sync_matte(int show) {
    if (!g_game_hwnd || !d_setwinpos || !d_showwin) return;
    if (!show) {
        if (g_matte_hwnd) d_showwin(g_matte_hwnd, 0 /*SW_HIDE*/);
        return;
    }
    int mw, mh;
    get_monitor_size(&mw, &mh);
    if (!g_matte_hwnd && d_createwin && d_regcls) {
        if (!g_matte_class_ok) {
            wndclassexa_t wc;
            u8 *p = (u8 *)&wc;
            for (unsigned i = 0; i < sizeof(wc); i++) p[i] = 0;
            wc.cbSize = sizeof(wc);
            wc.lpfnWndProc = (void *)matte_wndproc;
            wc.hbrBackground = d_getstockobj ? d_getstockobj(4 /*BLACK_BRUSH*/) : 0;
            wc.lpszClassName = "LANBoomMatte4x3";
            d_regcls(&wc);
            g_matte_class_ok = 1;
        }
        g_matte_hwnd = d_createwin(
            0x00000080 /*WS_EX_TOOLWINDOW*/,
            "LANBoomMatte4x3", "",
            0x80000000 /*WS_POPUP*/,
            0, 0, mw, mh,
            0, 0, 0, 0);
    }
    if (g_matte_hwnd) {
        if (d_isiconic && d_isiconic(g_game_hwnd)) {
            d_showwin(g_matte_hwnd, 0 /*SW_HIDE*/);
        } else {
            /* Show matte first, then explicitly place game HWND strictly ABOVE it. */
            d_setwinpos(g_matte_hwnd, (void *)0 /*HWND_TOP*/, 0, 0, mw, mh,
                        0x0010 /*SWP_NOACTIVATE*/ | 0x0040 /*SWP_SHOWWINDOW*/);
            d_setwinpos(g_game_hwnd, (void *)0 /*HWND_TOP*/, 0, 0, 0, 0,
                        0x0001 /*SWP_NOSIZE*/ | 0x0002 /*SWP_NOMOVE*/ | 0x0040 /*SWP_SHOWWINDOW*/);
            if (d_setfg) d_setfg(g_game_hwnd);
        }
    }
}

static void apply_window_chrome(void *hwnd, int preserve_pos) {
    if (!hwnd || !d_getwlong || !d_setwlong || !d_setwinpos || !d_adjrect) return;
    if (g_disp_borderless) {
        int mw, mh;
        get_monitor_size(&mw, &mh);
        int x = (mw - g_disp_w) / 2;
        int y = (mh - g_disp_h) / 2;
        if (x < 0) x = 0;
        if (y < 0) y = 0;
        long style = d_getwlong(hwnd, -16 /*GWL_STYLE*/);
        style &= ~(long)0x00CF0000; /* strip WS_CAPTION|WS_THICKFRAME|WS_MINIMIZEBOX|WS_MAXIMIZEBOX|WS_SYSMENU */
        style |= (long)0x96000000;  /* WS_POPUP|WS_VISIBLE|WS_CLIPSIBLINGS|WS_CLIPCHILDREN */
        d_setwlong(hwnd, -16, style);
        /* Show matte BEFORE raising game HWND to HWND_TOP so game is guaranteed on top on Windows & Wine/X11. */
        sync_matte(1);
        d_setwinpos(hwnd, (void *)0 /*HWND_TOP*/, x, y, g_disp_w, g_disp_h,
                    0x0020 /*SWP_FRAMECHANGED*/ | 0x0040 /*SWP_SHOWWINDOW*/);
        if (d_setfg) d_setfg(hwnd);
    } else {
        sync_matte(0);
        rect_t old_wr;
        int have_old = preserve_pos && d_getwinrect && d_getwinrect(hwnd, &old_wr);
        long style = d_getwlong(hwnd, -16);
        style &= ~(long)0x80000000; /* strip WS_POPUP */
        style |= (long)0x10CF0000;  /* WS_VISIBLE|WS_CAPTION|WS_SYSMENU|WS_THICKFRAME|WS_MINIMIZEBOX|WS_MAXIMIZEBOX */
        d_setwlong(hwnd, -16, style);
        rect_t rc = {0, 0, g_disp_w, g_disp_h};
        d_adjrect(&rc, (unsigned)style, 0);
        int ow = (int)(rc.right - rc.left);
        int oh = (int)(rc.bottom - rc.top);
        int x, y;
        if (have_old) {
            x = (int)old_wr.left;
            y = (int)old_wr.top;
        } else {
            rect_t wa;
            get_work_area(&wa);
            x = (int)wa.left + ((int)(wa.right - wa.left) - ow) / 2;
            y = (int)wa.top + ((int)(wa.bottom - wa.top) - oh) / 2;
            if (x < (int)wa.left) x = (int)wa.left;
            if (y < (int)wa.top) y = (int)wa.top;
        }
        d_setwinpos(hwnd, (void *)-2 /*HWND_NOTOPMOST*/, x, y, ow, oh,
                    0x0020 /*SWP_FRAMECHANGED*/ | 0x0040 /*SWP_SHOWWINDOW*/);
    }
}

static void apply_live_resize(int nw, int nh, int want_borderless, int preserve_pos, int save_pref) {
    if (!g_d3d9_renderer || !g_game_hwnd || !orig_d3d9_changesize || g_disp_in_resize) return;
    g_disp_in_resize = 1;
    int prev_w = g_disp_w, prev_h = g_disp_h, prev_bl = g_disp_borderless;
    if (want_borderless) {
        if (!g_disp_borderless) {
            g_disp_win_w = g_disp_w;
            g_disp_win_h = g_disp_h;
        }
        compute_borderless_4x3(&nw, &nh);
    } else {
        rect_t wa;
        get_work_area(&wa);
        clamp_4x3(nw, (int)(wa.right - wa.left) - 16, (int)(wa.bottom - wa.top) - 40, &nw, &nh);
    }
    /* Resize/restyle HWND BEFORE D3D9 Reset so swapchain matches client rect immediately. */
    g_disp_w = nw;
    g_disp_h = nh;
    g_disp_borderless = want_borderless;
    apply_window_chrome(g_game_hwnd, preserve_pos);
    int sz[2] = {nw, nh};
    u8 ok = orig_d3d9_changesize(g_d3d9_renderer, sz, 0);
    if (ok) {
        if (!want_borderless) {
            g_disp_win_w = nw;
            g_disp_win_h = nh;
            if (save_pref) save_custom_size(nw, nh);
        }
        apply_window_chrome(g_game_hwnd, preserve_pos);
    } else {
        g_disp_w = prev_w;
        g_disp_h = prev_h;
        g_disp_borderless = prev_bl;
        apply_window_chrome(g_game_hwnd, preserve_pos);
    }
    g_disp_in_resize = 0;
}

static __attribute__((stdcall)) long hook_game_wndproc(void *hwnd, unsigned msg, unsigned wp, long lp) {
    /* Returning to a rebuilt room loses the hover on Ready/Start. With a
     * stationary pointer there may be no move before the next press. Refresh
     * hit testing only for a repeated left press, without moving the cursor
     * or generating another click. Keep client coordinates (also when scaled). */
    static int has_press;
    static long last_press;
    if (msg == 0x0201 /*WM_LBUTTONDOWN*/) {
        if (has_press && last_press == lp && wp == 1 /*MK_LBUTTON*/ &&
            d_callwndproc && g_orig_game_wndproc)
            d_callwndproc(g_orig_game_wndproc, hwnd, 0x0200 /*WM_MOUSEMOVE*/, 0, lp);
        last_press = lp;
        has_press = 1;
    }
    if (msg == 0x0024 /*WM_GETMINMAXINFO*/ && lp && d_getwlong && d_adjrect) {
        minmaxinfo_t *mmi = (minmaxinfo_t *)lp;
        long style = d_getwlong(hwnd, -16);
        rect_t rc = {0, 0, 800, 600};
        if (!g_disp_borderless) d_adjrect(&rc, (unsigned)style, 0);
        mmi->min_track.x = rc.right - rc.left;
        mmi->min_track.y = rc.bottom - rc.top;
        int mw, mh;
        get_monitor_size(&mw, &mh);
        mmi->max_track.x = mw + 64;
        mmi->max_track.y = mh + 64;
        return 0;
    }
    if (msg == 0x0214 /*WM_SIZING*/ && lp && !g_disp_borderless && d_getwlong && d_adjrect) {
        rect_t *r = (rect_t *)lp;
        rect_t nc = {0, 0, 0, 0};
        d_adjrect(&nc, (unsigned)d_getwlong(hwnd, -16), 0);
        int nc_w = (int)(nc.right - nc.left);
        int nc_h = (int)(nc.bottom - nc.top);
        rect_t wa;
        get_work_area(&wa);
        int raw_cw = (int)(r->right - r->left) - nc_w;
        int raw_ch = (int)(r->bottom - r->top) - nc_h;
        int target_cw = (wp == 3 /*WMSZ_TOP*/ || wp == 6 /*WMSZ_BOTTOM*/) ? (raw_ch * 4) / 3 : raw_cw;
        int cw, ch;
        clamp_4x3(target_cw, (int)(wa.right - wa.left) - nc_w, (int)(wa.bottom - wa.top) - nc_h, &cw, &ch);
        int ow = cw + nc_w;
        int oh = ch + nc_h;
        if (wp == 1 /*LEFT*/ || wp == 4 /*TOPLEFT*/ || wp == 7 /*BOTTOMLEFT*/) {
            r->left = r->right - ow;
        } else {
            r->right = r->left + ow;
        }
        if (wp == 3 /*TOP*/ || wp == 4 /*TOPLEFT*/ || wp == 5 /*TOPRIGHT*/) {
            r->top = r->bottom - oh;
        } else {
            r->bottom = r->top + oh;
        }
        return 1;
    }
    if (msg == 0x0046 /*WM_WINDOWPOSCHANGING*/ && lp) {
        windowpos_t *wpos = (windowpos_t *)lp;
        if (!g_disp_in_resize && !g_user_sizing && !(wpos->flags & 0x0001 /*SWP_NOSIZE*/) &&
            g_disp_w > 800 && g_disp_h > 600 && d_getwlong && d_adjrect) {
            int ow = g_disp_w, oh = g_disp_h;
            int min_ow = 800, min_oh = 600;
            if (!g_disp_borderless) {
                long style = d_getwlong(hwnd, -16);
                rect_t rc = {0, 0, g_disp_w, g_disp_h};
                d_adjrect(&rc, (unsigned)style, 0);
                ow = (int)(rc.right - rc.left);
                oh = (int)(rc.bottom - rc.top);
                rect_t mrc = {0, 0, 800, 600};
                d_adjrect(&mrc, (unsigned)style, 0);
                min_ow = (int)(mrc.right - mrc.left);
                min_oh = (int)(mrc.bottom - mrc.top);
            }
            /* Only block CA.exe's internal 800x600 snap-back (e.g. CLogoMan/init);
             * let Linux/Wine window managers (KWin/X11) drag-resize freely! */
            if (g_disp_borderless || (wpos->cx <= min_ow + 2 && wpos->cy <= min_oh + 2)) {
                wpos->cx = ow;
                wpos->cy = oh;
            }
        }
        /* Do NOT forward WM_WINDOWPOSCHANGING to CA.exe's original WndProc, which clamps size to 800x600. */
        return 0;
    }
    if (msg == 0x0231 /*WM_ENTERSIZEMOVE*/) {
        g_user_sizing = 1;
    }
    if (msg == 0x0232 /*WM_EXITSIZEMOVE*/) {
        g_user_sizing = 0;
        if (!g_disp_borderless && !g_disp_in_resize && d_getclientrect) {
            rect_t cr;
            if (d_getclientrect(hwnd, &cr)) {
                int cw, ch;
                rect_t wa;
                get_work_area(&wa);
                clamp_4x3((int)(cr.right - cr.left),
                          (int)(wa.right - wa.left) - 16,
                          (int)(wa.bottom - wa.top) - 40, &cw, &ch);
                if (cw != g_disp_w || ch != g_disp_h) {
                    apply_live_resize(cw, ch, 0, 1, 1);
                }
            }
        }
    }
    if (msg == 0x0112 /*WM_SYSCOMMAND*/ && (wp & 0xFFF0) == 0xF030 /*SC_MAXIMIZE*/) {
        /* Maximize button toggles crisp Borderless 4:3 Fullscreen instead of stretched 16:9. */
        if (g_disp_borderless) {
            apply_live_resize(g_disp_win_w, g_disp_win_h, 0, 0, 0);
        } else {
            apply_live_resize(0, 0, 1, 0, 0);
        }
        return 0;
    }
    if ((msg == 0x0104 /*WM_SYSKEYDOWN*/ && wp == 0x0D /*VK_RETURN*/ && (lp & 0x40000000) == 0) ||
        (msg == 0x0100 /*WM_KEYDOWN*/ && wp == 0x7A /*VK_F11*/ && (lp & 0x40000000) == 0)) {
        if (g_disp_borderless) {
            apply_live_resize(g_disp_win_w, g_disp_win_h, 0, 0, 0);
        } else {
            apply_live_resize(0, 0, 1, 0, 0);
        }
        return 0;
    }
    if ((msg == 0x0005 /*WM_SIZE*/ && wp == 0 /*SIZE_RESTORED*/) ||
        (msg == 0x0047 /*WM_WINDOWPOSCHANGED*/ && lp &&
         !(((windowpos_t *)lp)->flags & 0x0001 /*SWP_NOSIZE*/))) {
        if (!g_disp_borderless && !g_disp_in_resize && !g_user_sizing && d_getclientrect) {
            rect_t cr;
            if (d_getclientrect(hwnd, &cr)) {
                int nw = (int)(cr.right - cr.left);
                int nh = (int)(cr.bottom - cr.top);
                if (nw >= 320 && nh >= 240 && (nw != g_disp_w || nh != g_disp_h)) {
                    int dw = nw > g_disp_w ? nw - g_disp_w : g_disp_w - nw;
                    int dh = nh > g_disp_h ? nh - g_disp_h : g_disp_h - nh;
                    int target_w = (dh * 4 > dw * 3) ? (nh * 4) / 3 : nw;
                    int cw, ch;
                    rect_t wa;
                    get_work_area(&wa);
                    clamp_4x3(target_w,
                              (int)(wa.right - wa.left) - 16,
                              (int)(wa.bottom - wa.top) - 40, &cw, &ch);
                    if (cw != g_disp_w || ch != g_disp_h) {
                        apply_live_resize(cw, ch, 0, 1, 1);
                    } else {
                        g_disp_in_resize = 1;
                        apply_window_chrome(hwnd, 1);
                        g_disp_in_resize = 0;
                    }
                }
            }
        }
    }
    if (msg == 0x0006 /*WM_ACTIVATE*/ || msg == 0x0005 /*WM_SIZE*/) {
        if (g_disp_borderless && !g_disp_in_resize) {
            sync_matte(1);
        }
    }
    if (msg == 0x0002 /*WM_DESTROY*/ && g_matte_hwnd && d_destroywin) {
        d_destroywin(g_matte_hwnd);
        g_matte_hwnd = 0;
    }
    return d_callwndproc && g_orig_game_wndproc
               ? d_callwndproc(g_orig_game_wndproc, hwnd, msg, wp, lp)
               : 0;
}

static __attribute__((thiscall)) u8 hook_d3d9_validate(void *self, const int *sz) {
    if (sz && sz[0] >= 800 && sz[0] <= 3840 && sz[1] >= 600 && sz[1] <= 2880) {
        return 1;
    }
    return orig_d3d9_validate ? orig_d3d9_validate(self, sz) : 0;
}

static __attribute__((thiscall)) u8 hook_d3d9_changesize(void *self, const int *sz, int is_fs) {
    if (g_disp_in_resize || !orig_d3d9_changesize) {
        return orig_d3d9_changesize ? orig_d3d9_changesize(self, sz, is_fs) : 0;
    }
    if (is_fs) {
        apply_live_resize(0, 0, 1, 0, 0);
        return 1;
    }
    int nw = sz ? sz[0] : g_disp_win_w;
    int nh = sz ? sz[1] : g_disp_win_h;
    if (nw == 800 && nh == 600 && g_disp_win_w > 800) {
        nw = g_disp_win_w;
        nh = g_disp_win_h;
    }
    apply_live_resize(nw, nh, 0, 0, 0);
    return 1;
}

static __attribute__((thiscall)) int hook_d3d9_init(void *self, void *hwnd_wrap, int w, int h, int bpp, int is_fs, int arg6) {
    char mode[64];
    int tw = w, th = h, want_borderless = 0;
    g_d3d9_renderer = self;
    mode[0] = 0;
    g_disp_save_path[0] = 0;
    if (d_getenv) {
        d_getenv("LANBOOM_DISPLAY", mode, sizeof(mode));
        d_getenv("LANBOOM_DISPLAY_SAVE", g_disp_save_path, sizeof(g_disp_save_path));
    }
    compute_auto_window_4x3(&g_disp_win_w, &g_disp_win_h);
    if (eq_ascii_ci(mode, "borderless") || is_fs) {
        want_borderless = 1;
        compute_borderless_4x3(&tw, &th);
    } else if (mode[0] && !eq_ascii_ci(mode, "auto")) {
        int pw = 0, ph = 0;
        if (parse_wxh(mode, &pw, &ph)) {
            rect_t wa;
            get_work_area(&wa);
            clamp_4x3(pw, (int)(wa.right - wa.left) - 16, (int)(wa.bottom - wa.top) - 40, &tw, &th);
            g_disp_win_w = tw;
            g_disp_win_h = th;
        } else {
            tw = g_disp_win_w;
            th = g_disp_win_h;
        }
    } else {
        int saved_ok = 0;
        load_saved_size(&tw, &th, &saved_ok);
        if (saved_ok) {
            g_disp_win_w = tw;
            g_disp_win_h = th;
        } else {
            tw = g_disp_win_w;
            th = g_disp_win_h;
        }
    }
    g_disp_in_resize = 1;
    int r = orig_d3d9_init(self, hwnd_wrap, tw, th, bpp, 0, arg6);
    if (r >= 0) {
        g_game_hwnd = *(void **)((char *)self + 0x10);
        g_disp_w = tw;
        g_disp_h = th;
        g_disp_borderless = want_borderless;
        if (g_game_hwnd && d_setwlong && !g_orig_game_wndproc) {
            g_orig_game_wndproc = (disp_wndproc_t)d_setwlong(g_game_hwnd, -4 /*GWL_WNDPROC*/, (long)hook_game_wndproc);
        }
        apply_window_chrome(g_game_hwnd, 0);
    }
    g_disp_in_resize = 0;
    return r;
}

typedef void (__stdcall *exitprocess_t)(unsigned);
typedef void (__stdcall *postquit_t)(int);
static exitprocess_t d_exitprocess = 0;
static postquit_t orig_post_quit_message = 0;
static void __stdcall hook_couninit_noop(void) {}

static void __stdcall hook_post_quit_message(int exit_code) {
    /* Terminate cleanly with ExitProcess(exit_code) so CA.exe never hits
     * stripped .repair ud2 IAT traps during legacy CRT/COM teardown on Wine or Windows. */
    if (d_exitprocess) {
        d_exitprocess((unsigned)exit_code);
    }
    if (orig_post_quit_message) {
        orig_post_quit_message(exit_code);
    }
}

static void init_display_scaler(void *k32, void *user32, gpa_t gpa, gmh_t gmh) {
    vprotect_t vp;
    void *gdi32;
    unsigned old_prot = 0;
    if (!k32 || !user32 || !gpa || !gmh) return;
    vp = (vprotect_t)gpa(k32, "VirtualProtect");
    if (!vp) return;
    d_getenv = (getenv_t)gpa(k32, "GetEnvironmentVariableA");
    d_createfile = (createfilea_t)gpa(k32, "CreateFileA");
    d_readfile = (readfile_t)gpa(k32, "ReadFile");
    d_writefile = (writefile_t)gpa(k32, "WriteFile");
    d_closehandle = (closehandle_t)gpa(k32, "CloseHandle");
    d_getmetrics = (getsysmetrics_t)gpa(user32, "GetSystemMetrics");
    d_spi = (spi_t)gpa(user32, "SystemParametersInfoA");
    d_getwlong = (getwlong_t)gpa(user32, "GetWindowLongA");
    d_setwlong = (setwlong_t)gpa(user32, "SetWindowLongA");
    d_callwndproc = (callwndproc_t)gpa(user32, "CallWindowProcA");
    d_adjrect = (adjrect_t)gpa(user32, "AdjustWindowRect");
    d_setwinpos = (setwinpos_t)gpa(user32, "SetWindowPos");
    d_getwinrect = (getrect_t)gpa(user32, "GetWindowRect");
    d_getclientrect = (getrect_t)gpa(user32, "GetClientRect");
    d_createwin = (createwina_t)gpa(user32, "CreateWindowExA");
    d_destroywin = (destroywin_t)gpa(user32, "DestroyWindow");
    d_showwin = (showwin_t)gpa(user32, "ShowWindow");
    d_setfg = (setfg_t)gpa(user32, "SetForegroundWindow");
    d_isiconic = (isiconic_t)gpa(user32, "IsIconic");
    d_regcls = (regclsa_t)gpa(user32, "RegisterClassExA");
    d_defwndproc = (defwndproc_t)gpa(user32, "DefWindowProcA");
    d_getdc = (getdc_t)gpa(user32, "GetDC");
    d_releasedc = (releasedc_t)gpa(user32, "ReleaseDC");
    d_fillrect = (fillrect_t)gpa(user32, "FillRect");
    gdi32 = gmh("gdi32.dll");
    d_getstockobj = gdi32 ? (getstockobj_t)gpa(gdi32, "GetStockObject") : 0;

    g_register_trigger_path[0] = 0;
    if (d_getenv) {
        d_getenv("LANBOOM_OPEN_REGISTER_FILE", g_register_trigger_path, sizeof(g_register_trigger_path));
    }

    if (vp((void *)VT_D3D9_BASE, 0x120, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
        orig_d3d9_init = (d3d9_init_t) * (void **)VT_D3D9_INIT;
        orig_d3d9_validate = (d3d9_validate_t) * (void **)VT_D3D9_VALIDATE;
        orig_d3d9_changesize = (d3d9_changesize_t) * (void **)VT_D3D9_CHANGESIZE;
        *(void **)VT_D3D9_INIT = (void *)hook_d3d9_init;
        *(void **)VT_D3D9_VALIDATE = (void *)hook_d3d9_validate;
        *(void **)VT_D3D9_CHANGESIZE = (void *)hook_d3d9_changesize;
        vp((void *)VT_D3D9_BASE, 0x120, old_prot, &old_prot);
    }
    if (vp((void *)IAT_BINKBUFFEROPEN, 0x20, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
        orig_bink_buf_open = (bink_buf_open_t) * (void **)IAT_BINKBUFFEROPEN;
        orig_bink_buf_set_scale = (bink_buf_set_scale_t) * (void **)IAT_BINKBUFFERSETSCALE;
        *(void **)IAT_BINKBUFFEROPEN = (void *)hook_bink_buf_open;
        *(void **)IAT_BINKBUFFERSETSCALE = (void *)hook_bink_buf_set_scale;
        vp((void *)IAT_BINKBUFFEROPEN, 0x20, old_prot, &old_prot);
    }
    /* Repair win32u forwarded IAT slots (NtUserCallOneParam -> PostQuitMessage,
     * NtUserCallHwndParamLockSafe -> EnableWindow) and ole32!CoUninitialize
     * (0x16ea4ec, which pointed at a .repair ud2 trap during clean process exit)
     * so all 35 in-game Exit paths (Login Exit, Lobby GameOut, MultiServer Exit)
     * quit cleanly with exit code 0 on Wine & Windows. */
    {
        d_exitprocess = (exitprocess_t)gpa(k32, "ExitProcess");
        orig_post_quit_message = (postquit_t)gpa(user32, "PostQuitMessage");
        if (vp((void *)0x16ea59c, 8, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
            *(void **)0x16ea59c = (void *)hook_post_quit_message;
            vp((void *)0x16ea59c, 8, old_prot, &old_prot);
        }
        void *enw = gpa(user32, "EnableWindow");
        if (enw && vp((void *)0x16ea640, 8, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
            *(void **)0x16ea640 = enw;
            vp((void *)0x16ea640, 8, old_prot, &old_prot);
        }
        void *ole32 = gmh("ole32.dll");
        void *couninit = ole32 ? gpa(ole32, "CoUninitialize") : (void *)0;
        if (!couninit) {
            couninit = (void *)hook_couninit_noop;
        }
        if (vp((void *)0x16ea4ec, 8, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
            *(void **)0x16ea4ec = couninit;
            vp((void *)0x16ea4ec, 8, old_prot, &old_prot);
        }
    }
    if (g_register_trigger_path[0]) {
        /* Enable LoginStage Register button (BtNewID, 1001) and route clicks to LANBoom. */
        if (vp((void *)PATCH_BTNEWID_DISABLE, 8, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
            u8 *p = (u8 *)PATCH_BTNEWID_DISABLE;
            if (p[0] == 0x6a && p[1] == 0x00) {
                p[1] = 0x01;
            }
            vp((void *)PATCH_BTNEWID_DISABLE, 8, old_prot, &old_prot);
        }
        if (vp((void *)VT_LOGINSTAGE_CMD, 8, 0x40 /*PAGE_EXECUTE_READWRITE*/, &old_prot)) {
            orig_loginstage_cmd = (loginstage_cmd_t) * (void **)VT_LOGINSTAGE_CMD;
            *(void **)VT_LOGINSTAGE_CMD = (void *)hook_loginstage_cmd;
            vp((void *)VT_LOGINSTAGE_CMD, 8, old_prot, &old_prot);
        }
    }
}

void l10n_init(void) {
    gmh_t gmh = (gmh_t) * (void **)IAT_GETMODULEHANDLEA;
    gpa_t gpa = (gpa_t) * (void **)IAT_GETPROCADDRESS;
    void *k32 = gmh("kernel32.dll");
    void *user32 = gmh("user32.dll");
    orig_gethostbyname = (gethostbyname_t) * (void **)IAT_GETHOSTBYNAME;
    orig_mb2wc = (mb2wc_t)*SLOT_MB2WC;
    orig_wc2mb = (wc2mb_t)*SLOT_WC2MB;
    orig_peeka = (peek_t) * (void **)IAT_PEEKMESSAGEA;
    translate = (translate_t) * (void **)IAT_TRANSLATEMESSAGE;
    orig_imma = (imm_t) * (void **)IAT_IMMGETCOMPOSITIONSTRINGA;
    orig_immw = (imm_t) * (void **)IAT_IMMGETCOMPOSITIONSTRINGW;
#ifdef L10N_MSGBOXW
    orig_msgboxa = (msgboxa_t) * (void **)IAT_MESSAGEBOXA;
    orig_msgboxw = (msgboxw_t) * (void **)IAT_MESSAGEBOXW;
#endif
    peekw = user32 ? (peek_t)gpa(user32, "PeekMessageW") : 0;
    *(void **)IAT_GETHOSTBYNAME = (void *)hook_gethostbyname;
    *SLOT_MB2WC = (void *)hook_mb2wc;
    *SLOT_WC2MB = (void *)hook_wc2mb;
    *(void **)IAT_PEEKMESSAGEA = (void *)hook_peeka;
    *(void **)IAT_IMMGETCOMPOSITIONSTRINGA = (void *)hook_imma;
    *(void **)IAT_IMMGETCOMPOSITIONSTRINGW = (void *)hook_immw;
#ifdef L10N_MSGBOXW
    *(void **)IAT_MESSAGEBOXA = (void *)hook_messageboxa;
#endif
    init_display_scaler(k32, user32, gpa, gmh);
    l10n_stats[3] = 0x39343978; /* "x949": dấu đã cài */
#ifdef L10N_TRACE
    {
        void *k32 = ((gmh_t) * (void **)IAT_GETMODULEHANDLEA)("kernel32.dll");
        gpa_t gpa = (gpa_t) * (void **)IAT_GETPROCADDRESS;
        tr_create = (cfa_t)gpa(k32, "CreateFileA");
        tr_write = (wf_t)gpa(k32, "WriteFile");
        if (tr_create && tr_write) tr_file = tr_create("l10n-trace.log", 0x40000000, 1, 0, 2, 0x80, 0);
        if (tr_file == (void *)-1) tr_file = 0;
        trace('I', 0, 0, 0);
        wrap_edit_vtables();
        orig_regcls = (regcls_t) * (void **)IAT_REGISTERCLASSEXA;
        *(void **)IAT_REGISTERCLASSEXA = (void *)hook_regcls;
    }
#endif
}

__asm__(".globl l10n_entry\n"
        "l10n_entry:\n"
        "  pushal\n"
        "  call l10n_init\n"
        "  popal\n"
        "  jmp *l10n_oep\n");
void *l10n_oep = (void *)OEP;
