/* In-process crash reporter for KR 00967 CA.exe (Windows native + Linux/Wine).
 *
 * Compiled as a flat, zero-CRT, zero-import i386 blob into the `.crash` PE section
 * by `tools/crash_handler_patch.py`. Resolves kernel32 exports by walking the PEB
 * `InLoadOrderModuleList` (`fs:[0x30]`), reads `LANBOOM_CRASH_LOG` / `LANBOOM_CRASH_DMP`
 * at startup into static RW storage inside `.crash`, registers:
 *   1. `SetUnhandledExceptionFilter(uef_handler)` for unhandled crashes (AV, ILL, DIV0, SO, ...).
 *   2. `AddVectoredExceptionHandler(1, veh_handler)` ONLY for unrecoverable fatal codes
 *      (`0xC0000029` INVALID_UNWIND_TARGET, `0xC0000374` HEAP_CORRUPTION,
 *       `0xC0000409` STACK_BUFFER_OVERRUN, `0xC00000FD` STACK_OVERFLOW).
 *
 * On crash (first-writer atomic `xchg` guard), writes:
 *   - `crash.txt`: UTC timestamp, pid/tid, exception code/name/flags/params, EIP + module+offset,
 *     full i386 registers, VirtualQuery-guarded EBP frame walk (up to 16 frames), and 16 raw ESP DWORDs.
 *   - `crash.dmp` (best-effort via `dbghelp.dll!MiniDumpWriteDump`, `MiniDumpNormal=0`).
 * Always returns `EXCEPTION_CONTINUE_SEARCH` so normal OS termination proceeds cleanly.
 */

typedef unsigned char u8;
typedef unsigned short u16;
typedef unsigned int u32;
typedef int i32;

#define STD __attribute__((stdcall))
#define NULL ((void *)0)
#define INVALID_HANDLE_VALUE ((void *)(u32)0xFFFFFFFFu)
#define GENERIC_WRITE 0x40000000u
#define CREATE_ALWAYS 2u
#define FILE_ATTRIBUTE_NORMAL 0x80u
#define EXCEPTION_CONTINUE_SEARCH 0
#define GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS 0x00000004u
#define GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT 0x00000002u
#define MEM_COMMIT 0x1000u
#define PAGE_NOACCESS 0x01u
#define PAGE_GUARD 0x100u

typedef struct {
    u32 ExceptionCode;
    u32 ExceptionFlags;
    void *ExceptionRecord;
    void *ExceptionAddress;
    u32 NumberParameters;
    u32 ExceptionInformation[15];
} EXC_RECORD;

typedef struct {
    u8 _pad0[0x9C];
    u32 Edi;
    u32 Esi;
    u32 Ebx;
    u32 Edx;
    u32 Ecx;
    u32 Eax;
    u32 Ebp;
    u32 Eip;
    u32 SegCs;
    u32 EFlags;
    u32 Esp;
} EXC_CONTEXT;

typedef struct {
    EXC_RECORD *ExceptionRecord;
    EXC_CONTEXT *ContextRecord;
} EXC_POINTERS;

typedef struct {
    u32 BaseAddress;
    u32 AllocationBase;
    u32 AllocationProtect;
    u32 RegionSize;
    u32 State;
    u32 Protect;
    u32 Type;
} MEM_BASIC_INFO;

typedef struct {
    u16 wYear;
    u16 wMonth;
    u16 wDayOfWeek;
    u16 wDay;
    u16 wHour;
    u16 wMinute;
    u16 wSecond;
    u16 wMilliseconds;
} SYS_TIME;

typedef struct {
    u32 ThreadId;
    EXC_POINTERS *ExceptionPointers;
    i32 ClientPointers;
} MINIDUMP_EXC_INFO;

typedef i32 (STD *exc_filter_t)(EXC_POINTERS *);
typedef void *(STD *set_uef_t)(exc_filter_t);
typedef void *(STD *add_veh_t)(u32, exc_filter_t);
typedef u32 (STD *get_env_t)(const char *, char *, u32);
typedef void *(STD *create_file_t)(const char *, u32, u32, void *, u32, u32, void *);
typedef i32 (STD *write_file_t)(void *, const void *, u32, u32 *, void *);
typedef i32 (STD *close_handle_t)(void *);
typedef void (STD *get_systime_t)(SYS_TIME *);
typedef u32 (STD *get_pid_t)(void);
typedef u32 (STD *get_tid_t)(void);
typedef void *(STD *get_proc_t)(void);
typedef i32 (STD *get_mod_ex_t)(u32, const char *, void **);
typedef u32 (STD *get_mod_name_t)(void *, char *, u32);
typedef u32 (STD *virt_query_t)(const void *, MEM_BASIC_INFO *, u32);
typedef void *(STD *load_lib_t)(const char *);
typedef void *(STD *get_proc_addr_t)(void *, const char *);
typedef i32 (STD *minidump_fn_t)(void *, u32, void *, u32, MINIDUMP_EXC_INFO *, void *, void *);

/* Resolved kernel32 function pointers + env paths stored in `.crash` RW area. */
static set_uef_t p_set_uef;
static add_veh_t p_add_veh;
static get_env_t p_get_env;
static create_file_t p_create_file;
static write_file_t p_write_file;
static close_handle_t p_close_handle;
static get_systime_t p_get_systime;
static get_pid_t p_get_pid;
static get_tid_t p_get_tid;
static get_proc_t p_get_proc;
static get_mod_ex_t p_get_mod_ex;
static get_mod_name_t p_get_mod_name;
static virt_query_t p_virt_query;
static load_lib_t p_load_lib;
static get_proc_addr_t p_get_proc_addr;

static volatile i32 g_installed;
static volatile i32 g_in_handler;
static char g_log_path[520];
static char g_dmp_path[520];
static char g_out_buf[4096];
static u32 g_out_len;
static char g_mod_buf[264];

static int ascii_eq(const char *a, const char *b) {
    while (*a && *b) {
        if (*a != *b) return 0;
        a++;
        b++;
    }
    return *a == 0 && *b == 0;
}

static char lower_ascii(u16 c) {
    if (c >= 'A' && c <= 'Z') return (char)(c + 32);
    return (char)(c & 0xFF);
}

static int u16_eq_ascii_ci(const u16 *ws, u16 byte_len, const char *ascii) {
    u32 n = byte_len / 2;
    u32 i = 0;
    for (; i < n && ascii[i]; i++) {
        if (lower_ascii(ws[i]) != ascii[i]) return 0;
    }
    return i == n && ascii[i] == 0;
}

static void *find_kernel32(void) {
    u32 peb;
    __asm__ volatile("movl %%fs:0x30, %0" : "=r"(peb));
    if (!peb) return NULL;
    u32 ldr = *(u32 *)(peb + 0x0C);
    if (!ldr) return NULL;
    u32 head = ldr + 0x0C;
    u32 cur = *(u32 *)head;
    for (int guard = 0; guard < 128 && cur && cur != head; guard++) {
        u32 base = *(u32 *)(cur + 0x18);
        u16 name_len = *(u16 *)(cur + 0x2C);
        const u16 *name_ptr = *(const u16 **)(cur + 0x30);
        if (base && name_ptr && u16_eq_ascii_ci(name_ptr, name_len, "kernel32.dll")) {
            return (void *)base;
        }
        cur = *(u32 *)cur;
    }
    return NULL;
}

static void *resolve_export(void *mod, const char *name) {
    if (!mod || !name) return NULL;
    const u8 *b = (const u8 *)mod;
    if (*(const u16 *)b != 0x5A4D) return NULL;
    u32 pe_off = *(const u32 *)(b + 0x3C);
    const u8 *nt = b + pe_off;
    if (*(const u32 *)nt != 0x00004550u) return NULL;
    u32 exp_rva = *(const u32 *)(nt + 0x78);
    u32 exp_size = *(const u32 *)(nt + 0x7C);
    if (!exp_rva || !exp_size) return NULL;
    const u8 *exp = b + exp_rva;
    u32 num_names = *(const u32 *)(exp + 0x18);
    const u32 *funcs = (const u32 *)(b + *(const u32 *)(exp + 0x1C));
    const u32 *names = (const u32 *)(b + *(const u32 *)(exp + 0x20));
    const u16 *ords = (const u16 *)(b + *(const u32 *)(exp + 0x24));
    for (u32 i = 0; i < num_names; i++) {
        const char *en = (const char *)(b + names[i]);
        if (ascii_eq(en, name)) {
            u32 rva = funcs[ords[i]];
            if (rva >= exp_rva && rva < exp_rva + exp_size) {
                return NULL; /* Skip forwarded exports; handled cleanly by GetProcAddress if needed. */
            }
            return (void *)(b + rva);
        }
    }
    return NULL;
}

static void out_ch(char c) {
    if (g_out_len + 1 < sizeof(g_out_buf)) {
        g_out_buf[g_out_len++] = c;
    }
}

static void out_str(const char *s) {
    if (!s) return;
    while (*s) out_ch(*s++);
}

static void out_hex(u32 v, int digits) {
    static const char hex[] = "0123456789ABCDEF";
    for (int i = (digits - 1) * 4; i >= 0; i -= 4) {
        out_ch(hex[(v >> i) & 0xFu]);
    }
}

static void out_u32(u32 v) {
    char tmp[12];
    int n = 0;
    if (v == 0) {
        out_ch('0');
        return;
    }
    while (v && n < 12) {
        tmp[n++] = (char)('0' + (v % 10u));
        v /= 10u;
    }
    while (n > 0) out_ch(tmp[--n]);
}

static void out_u32_pad(u32 v, int width) {
    char tmp[12];
    int n = 0;
    if (v == 0) tmp[n++] = '0';
    while (v && n < 12) {
        tmp[n++] = (char)('0' + (v % 10u));
        v /= 10u;
    }
    for (int i = n; i < width; i++) out_ch('0');
    while (n > 0) out_ch(tmp[--n]);
}

static int readable_range(u32 addr, u32 size) {
    if (!addr || !p_virt_query) return 0;
    if (addr + size < addr) return 0;
    MEM_BASIC_INFO mbi;
    if (p_virt_query((const void *)addr, &mbi, sizeof(mbi)) == 0) return 0;
    if (mbi.State != MEM_COMMIT) return 0;
    if (mbi.Protect & (PAGE_NOACCESS | PAGE_GUARD)) return 0;
    if (addr + size > mbi.BaseAddress + mbi.RegionSize) return 0;
    return 1;
}

static const char *exc_name(u32 code) {
    switch (code) {
        case 0xC0000005u: return "STATUS_ACCESS_VIOLATION";
        case 0xC000001Du: return "STATUS_ILLEGAL_INSTRUCTION";
        case 0xC0000029u: return "STATUS_INVALID_UNWIND_TARGET";
        case 0x80000029u: return "STATUS_UNWIND_CONSOLIDATE";
        case 0xC0000094u: return "STATUS_INTEGER_DIVIDE_BY_ZERO";
        case 0xC0000096u: return "STATUS_PRIVILEGED_INSTRUCTION";
        case 0xC00000FDu: return "STATUS_STACK_OVERFLOW";
        case 0xC0000374u: return "STATUS_HEAP_CORRUPTION";
        case 0xC0000409u: return "STATUS_STACK_BUFFER_OVERRUN";
        case 0x40000015u: return "STATUS_FATAL_APP_EXIT";
        case 0xC000008Cu: return "STATUS_ARRAY_BOUNDS_EXCEEDED";
        case 0xC0000090u: return "STATUS_FLOAT_INVALID_OPERATION";
        case 0xC000008Eu: return "STATUS_FLOAT_DIVIDE_BY_ZERO";
        default: return "UNKNOWN";
    }
}

static void out_addr_symbol(u32 addr) {
    out_str("0x");
    out_hex(addr, 8);
    void *mod = NULL;
    if (p_get_mod_ex && p_get_mod_name &&
        p_get_mod_ex(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            (const char *)addr,
            &mod) &&
        mod) {
        u32 n = p_get_mod_name(mod, g_mod_buf, sizeof(g_mod_buf) - 1);
        if (n > 0) {
            g_mod_buf[n] = 0;
            const char *base = g_mod_buf;
            for (const char *p = g_mod_buf; *p; p++) {
                if (*p == '\\' || *p == '/') base = p + 1;
            }
            out_str(" (");
            out_str(base);
            out_str("+0x");
            out_hex(addr - (u32)mod, 6);
            out_ch(')');
        }
    }
}

static void copy_str(char *dst, const char *src, u32 max) {
    u32 i = 0;
    while (src[i] && i + 1 < max) {
        dst[i] = src[i];
        i++;
    }
    dst[i] = 0;
}

static void write_minidump(EXC_POINTERS *info) {
    if (!g_dmp_path[0] || !p_load_lib || !p_get_proc_addr || !p_create_file || !p_close_handle) {
        return;
    }
    void *dbghelp = p_load_lib("dbghelp.dll");
    if (!dbghelp) return;
    minidump_fn_t md = (minidump_fn_t)p_get_proc_addr(dbghelp, "MiniDumpWriteDump");
    if (!md) return;
    void *hfile = p_create_file(
        g_dmp_path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (hfile == INVALID_HANDLE_VALUE || !hfile) return;
    MINIDUMP_EXC_INFO mei;
    mei.ThreadId = p_get_tid ? p_get_tid() : 0;
    mei.ExceptionPointers = info;
    mei.ClientPointers = 0;
    md(p_get_proc ? p_get_proc() : (void *)0xFFFFFFFFu,
       p_get_pid ? p_get_pid() : 0,
       hfile,
       0 /* MiniDumpNormal */,
       &mei,
       NULL,
       NULL);
    p_close_handle(hfile);
}

static void record_crash(EXC_POINTERS *info, const char *source) {
    if (__sync_lock_test_and_set(&g_in_handler, 1) != 0) return;
    if (!info || !info->ExceptionRecord || !info->ContextRecord) return;
    if (!p_create_file || !p_write_file || !p_close_handle) return;

    EXC_RECORD *er = info->ExceptionRecord;
    EXC_CONTEXT *ctx = info->ContextRecord;
    g_out_len = 0;

    out_str("LANBoom CA.exe Crash Report\r\n");
    out_str("source=");
    out_str(source);
    if (p_get_systime) {
        SYS_TIME st;
        p_get_systime(&st);
        out_str(" utc=");
        out_u32_pad(st.wYear, 4); out_ch('-');
        out_u32_pad(st.wMonth, 2); out_ch('-');
        out_u32_pad(st.wDay, 2); out_ch('T');
        out_u32_pad(st.wHour, 2); out_ch(':');
        out_u32_pad(st.wMinute, 2); out_ch(':');
        out_u32_pad(st.wSecond, 2); out_ch('.');
        out_u32_pad(st.wMilliseconds, 3); out_ch('Z');
    }
    if (p_get_pid && p_get_tid) {
        out_str(" pid="); out_u32(p_get_pid());
        out_str(" tid="); out_u32(p_get_tid());
    }
    out_str("\r\n");

    out_str("exception_code=0x"); out_hex(er->ExceptionCode, 8);
    out_str(" name="); out_str(exc_name(er->ExceptionCode));
    out_str(" flags=0x"); out_hex(er->ExceptionFlags, 8);
    out_str("\r\n");

    if (er->NumberParameters > 0) {
        u32 count = er->NumberParameters > 4 ? 4 : er->NumberParameters;
        out_str("params=");
        for (u32 i = 0; i < count; i++) {
            if (i > 0) out_ch(' ');
            out_str("p"); out_u32(i); out_str("=0x"); out_hex(er->ExceptionInformation[i], 8);
        }
        out_str("\r\n");
    }

    out_str("eip="); out_addr_symbol(ctx->Eip); out_str("\r\n");
    out_str("exc_addr="); out_addr_symbol((u32)er->ExceptionAddress); out_str("\r\n");

    out_str("eax=0x"); out_hex(ctx->Eax, 8);
    out_str(" ebx=0x"); out_hex(ctx->Ebx, 8);
    out_str(" ecx=0x"); out_hex(ctx->Ecx, 8);
    out_str(" edx=0x"); out_hex(ctx->Edx, 8);
    out_str("\r\n");
    out_str("esi=0x"); out_hex(ctx->Esi, 8);
    out_str(" edi=0x"); out_hex(ctx->Edi, 8);
    out_str(" ebp=0x"); out_hex(ctx->Ebp, 8);
    out_str(" esp=0x"); out_hex(ctx->Esp, 8);
    out_str(" eflags=0x"); out_hex(ctx->EFlags, 8);
    out_str("\r\n");

    out_str("backtrace:\r\n");
    u32 ebp = ctx->Ebp;
    for (int depth = 0; depth < 16; depth++) {
        if (ebp < 0x10000u || (ebp & 3u) != 0 || !readable_range(ebp, 8)) break;
        u32 next_ebp = *(const u32 *)ebp;
        u32 ret_addr = *(const u32 *)(ebp + 4);
        if (!ret_addr) break;
        out_str("  #"); out_u32((u32)depth); out_str(" ");
        out_addr_symbol(ret_addr);
        out_str("\r\n");
        if (next_ebp <= ebp || next_ebp - ebp > 0x100000u) break;
        ebp = next_ebp;
    }

    out_str("stack_top:\r\n");
    if (readable_range(ctx->Esp, 64)) {
        for (u32 i = 0; i < 16; i += 4) {
            out_str("  +0x"); out_hex(i * 4, 2); out_str(":");
            for (u32 j = 0; j < 4; j++) {
                out_str(" 0x");
                out_hex(*(const u32 *)(ctx->Esp + (i + j) * 4), 8);
            }
            out_str("\r\n");
        }
    }

    const char *path = g_log_path[0] ? g_log_path : "crash.txt";
    void *hf = p_create_file(
        path, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (hf != INVALID_HANDLE_VALUE && hf) {
        u32 written = 0;
        p_write_file(hf, g_out_buf, g_out_len, &written, NULL);
        p_close_handle(hf);
    }

    write_minidump(info);
}

static i32 STD uef_handler(EXC_POINTERS *info) {
    record_crash(info, "uef");
    return EXCEPTION_CONTINUE_SEARCH;
}

static i32 STD veh_handler(EXC_POINTERS *info) {
    if (info && info->ExceptionRecord) {
        u32 code = info->ExceptionRecord->ExceptionCode;
        /* Only capture unrecoverable fatal codes in VEH so normal C++ SEH/Wine traces are untouched. */
        if (code == 0xC0000029u || code == 0xC0000374u ||
            code == 0xC0000409u || code == 0xC00000FDu) {
            record_crash(info, "veh_fatal");
        }
    }
    return EXCEPTION_CONTINUE_SEARCH;
}

/* Called once from `.crash` entry stub before chaining to the previous EP. */
void crash_install(void) {
    if (g_installed) return;
    g_installed = 1;

    void *k32 = find_kernel32();
    if (!k32) return;

    p_get_proc_addr = (get_proc_addr_t)resolve_export(k32, "GetProcAddress");
    if (!p_get_proc_addr) return;

    p_set_uef = (set_uef_t)p_get_proc_addr(k32, "SetUnhandledExceptionFilter");
    p_add_veh = (add_veh_t)p_get_proc_addr(k32, "AddVectoredExceptionHandler");
    p_get_env = (get_env_t)p_get_proc_addr(k32, "GetEnvironmentVariableA");
    p_create_file = (create_file_t)p_get_proc_addr(k32, "CreateFileA");
    p_write_file = (write_file_t)p_get_proc_addr(k32, "WriteFile");
    p_close_handle = (close_handle_t)p_get_proc_addr(k32, "CloseHandle");
    p_get_systime = (get_systime_t)p_get_proc_addr(k32, "GetSystemTime");
    p_get_pid = (get_pid_t)p_get_proc_addr(k32, "GetCurrentProcessId");
    p_get_tid = (get_tid_t)p_get_proc_addr(k32, "GetCurrentThreadId");
    p_get_proc = (get_proc_t)p_get_proc_addr(k32, "GetCurrentProcess");
    p_get_mod_ex = (get_mod_ex_t)p_get_proc_addr(k32, "GetModuleHandleExA");
    p_get_mod_name = (get_mod_name_t)p_get_proc_addr(k32, "GetModuleFileNameA");
    p_virt_query = (virt_query_t)p_get_proc_addr(k32, "VirtualQuery");
    p_load_lib = (load_lib_t)p_get_proc_addr(k32, "LoadLibraryA");

    if (p_get_env) {
        u32 n1 = p_get_env("LANBOOM_CRASH_LOG", g_log_path, sizeof(g_log_path) - 1);
        if (n1 == 0 || n1 >= sizeof(g_log_path)) copy_str(g_log_path, "crash.txt", sizeof(g_log_path));
        else g_log_path[n1] = 0;

        u32 n2 = p_get_env("LANBOOM_CRASH_DMP", g_dmp_path, sizeof(g_dmp_path) - 1);
        if (n2 == 0 || n2 >= sizeof(g_dmp_path)) g_dmp_path[0] = 0;
        else g_dmp_path[n2] = 0;
    } else {
        copy_str(g_log_path, "crash.txt", sizeof(g_log_path));
        g_dmp_path[0] = 0;
    }

    if (p_set_uef) p_set_uef(uef_handler);
    if (p_add_veh) p_add_veh(1, veh_handler);
}
