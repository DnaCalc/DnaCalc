/*
 * windows.h for an Excel add-in in C or C++ that is compiled for Linux: the few things of the Windows headers that
 * add-ins lean on beside the C API, written for DNA Calc from their public documentation. It is not Microsoft's file.
 *
 *   cc -shared -fPIC -fshort-wchar -I<include>/linux -I<include> -o addin.xll addin.c <include>/xlcall.c
 *
 * Here: the types, texts with 16-bit characters, GlobalAlloc and HeapAlloc, the clock, the thread's number and
 * OutputDebugString, which writes to the terminal. Windows, dialog boxes, the registry and MessageBox are not here, so that
 * the compiler names what has to be changed. On Windows use the real windows.h: leave <include>/linux out.
 */
#ifndef DNACALC_LINUX_WINDOWS_H
#define DNACALC_LINUX_WINDOWS_H
#ifdef _WIN32
#error "This windows.h is for Linux. Leave its folder out of the include path on Windows."
#endif

#include "../xlcall.h"
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <time.h>
#include <unistd.h>
#include <wchar.h>
#include <wctype.h>
#include <sys/syscall.h>
#ifdef __cplusplus
/* These take the names below back when they come later, so they come now. */
#include <cstring>
#include <cwchar>
#include <string>
#endif

#ifdef __cplusplus
extern "C" {
#endif

#define _WINDOWS_
#define VOID void
#define CONST const
#define FAR
#define NEAR
#define far
#define near
#define pascal
#define cdecl
#define _cdecl
#define _stdcall
#define APIENTRY
#define __forceinline static inline __attribute__((always_inline))
#define __int64 long long
#define __int32 int
#define __int16 short

typedef char CHAR;
typedef wchar_t WCHAR;
typedef short SHORT;
typedef unsigned short USHORT;
typedef unsigned char UCHAR;
typedef int INT;
typedef float FLOAT;
typedef double DOUBLE;
typedef int INT32;
typedef unsigned int UINT32;
typedef long long INT64, LONGLONG, LONG64;
typedef unsigned long long UINT64, ULONGLONG, DWORD64;
typedef intptr_t INT_PTR, LONG_PTR;
typedef uintptr_t UINT_PTR, ULONG_PTR, DWORD_PTR;
typedef size_t SIZE_T;
typedef BYTE *LPBYTE, *PBYTE;
typedef WORD *LPWORD;
typedef DWORD *LPDWORD, *PDWORD;
typedef BOOL *LPBOOL;
typedef const void *LPCVOID;
typedef wchar_t *PWSTR;
typedef const wchar_t *PCWSTR;
typedef char *PSTR;
typedef const char *PCSTR;
typedef HANDLE HGLOBAL, HLOCAL, HINSTANCE, HMODULE, HWND;
typedef int HRESULT;
typedef UINT_PTR WPARAM;
typedef LONG_PTR LPARAM, LRESULT;

#define MAXWORD 0xffff
#define MAXDWORD 0xffffffffu
#define LOWORD(value) ((WORD)((DWORD_PTR)(value) & 0xffff))
#define HIWORD(value) ((WORD)(((DWORD_PTR)(value) >> 16) & 0xffff))
#define _countof(array) (sizeof(array) / sizeof((array)[0]))
#define ARRAYSIZE(array) _countof(array)
#define UNREFERENCED_PARAMETER(name) (void)(name)
#ifndef __cplusplus
#ifndef min
#define min(a, b) ((a) < (b) ? (a) : (b))
#endif
#ifndef max
#define max(a, b) ((a) > (b) ? (a) : (b))
#endif
#endif

/* DllMain compiles, and nothing calls it on Linux: put what it does into xlAutoOpen. */
#define DLL_PROCESS_DETACH 0
#define DLL_PROCESS_ATTACH 1
#define DLL_THREAD_ATTACH 2
#define DLL_THREAD_DETACH 3

/* ---- Texts of 16-bit characters. The C library's own functions of these names expect 32 bits. ---- */

static inline size_t dnacalc_wcsnlen(const wchar_t *text, size_t most) {
    const volatile wchar_t *each = text;
    size_t length = 0;
    while (length < most && each[length]) length++;
    return length;
}
static inline int dnacalc_wcsncmp(const wchar_t *a, const wchar_t *b, size_t most, int fold) {
    for (size_t i = 0; i < most; i++) {
        wint_t x = fold ? towlower(a[i]) : (wint_t)a[i], y = fold ? towlower(b[i]) : (wint_t)b[i];
        if (x != y) return x < y ? -1 : 1;
        if (!x) break;
    }
    return 0;
}
static inline wchar_t *dnacalc_wcsncpy(wchar_t *to, const wchar_t *from, size_t most) {
    size_t length = dnacalc_wcsnlen(from, most);
    memcpy(to, from, length * sizeof(wchar_t));
    memset(to + length, 0, (most - length) * sizeof(wchar_t));
    return to;
}
static inline wchar_t *dnacalc_wcscpy(wchar_t *to, const wchar_t *from) {
    return (wchar_t *)memcpy(to, from, (xlcall_wcslen(from) + 1) * sizeof(wchar_t));
}
static inline wchar_t *dnacalc_wcschr(const wchar_t *text, wchar_t wanted) {
    for (;; text++) {
        if (*text == wanted) return (wchar_t *)text;
        if (!*text) return NULL;
    }
}
static inline wchar_t *dnacalc_wcsstr(const wchar_t *text, const wchar_t *wanted) {
    size_t length = xlcall_wcslen(wanted);
    for (;; text++) {
        if (!dnacalc_wcsncmp(text, wanted, length, 0)) return (wchar_t *)text;
        if (!*text) return NULL;
    }
}
static inline int dnacalc_wcscpy_s(wchar_t *to, size_t room, const wchar_t *from) {
    size_t length = xlcall_wcslen(from);
    if (length >= room) {
        if (room) *to = 0;
        return 34; /* ERANGE */
    }
    dnacalc_wcscpy(to, from);
    return 0;
}
#undef wcschr
#undef wcsstr
#define wcslen xlcall_wcslen
#define wcsnlen dnacalc_wcsnlen
#define wcscpy dnacalc_wcscpy
#define wcsncpy dnacalc_wcsncpy
#define wcscat(to, from) (dnacalc_wcscpy((to) + xlcall_wcslen(to), from), (to))
#define wcschr dnacalc_wcschr
#define wcsstr dnacalc_wcsstr
#define wcscmp(a, b) dnacalc_wcsncmp(a, b, (size_t)-1, 0)
#define wcsncmp(a, b, most) dnacalc_wcsncmp(a, b, most, 0)
#define _wcsicmp(a, b) dnacalc_wcsncmp(a, b, (size_t)-1, 1)
#define _wcsnicmp(a, b, most) dnacalc_wcsncmp(a, b, most, 1)
#define wcscpy_s dnacalc_wcscpy_s
#define wmemcpy(to, from, count) ((wchar_t *)memcpy(to, from, (count) * sizeof(wchar_t)))
#define lstrcmpW wcscmp
#define lstrcmpiW _wcsicmp
#define lstrcpyW dnacalc_wcscpy
#define lstrcatW wcscat
#define lstrlenA(text) ((text) ? (int)strlen(text) : 0)
#define lstrcpyA strcpy
#define lstrcmpA strcmp
#define lstrcmpiA strcasecmp
#define _stricmp strcasecmp
#define _strnicmp strncasecmp

/* As on Windows, a missing text has no characters. */
static inline int lstrlenW(LPCWSTR text) { return text ? (int)xlcall_wcslen(text) : 0; }
/* `room` counts the 0 at the end, which is always written. */
static inline LPWSTR lstrcpynW(LPWSTR to, LPCWSTR from, int room) {
    if (room > 0) {
        size_t length = dnacalc_wcsnlen(from, (size_t)room - 1);
        memmove(to, from, length * sizeof(wchar_t));
        to[length] = 0;
    }
    return to;
}
static inline int memcpy_s(void *to, size_t room, const void *from, size_t bytes) {
    if (bytes > room) return 34; /* ERANGE */
    memcpy(to, from, bytes);
    return 0;
}
static inline int wmemcpy_s(wchar_t *to, size_t room, const wchar_t *from, size_t count) {
    return count > room ? 34 : memcpy_s(to, room * sizeof(wchar_t), from, count * sizeof(wchar_t));
}
static inline int strcpy_s(char *to, size_t room, const char *from) {
    size_t length = strlen(from);
    if (length >= room) {
        if (room) *to = 0;
        return 34; /* ERANGE */
    }
    memcpy(to, from, length + 1);
    return 0;
}

/* CP_ACP is UTF-8 here, as every text of Linux. The flags and the default character are not used. */
#define CP_ACP 0u
#define CP_UTF8 65001u
static inline int WideCharToMultiByte(UINT page, DWORD flags, LPCWSTR from, int count, LPSTR to, int room, LPCSTR other, BOOL *used) {
    int written = 0;
    (void)page; (void)flags; (void)other;
    if (used) *used = 0;
    if (count < 0) count = lstrlenW(from) + 1;
    for (int i = 0; i < count; i++) {
        unsigned point = (unsigned short)from[i];
        char bytes[4];
        int length;
        if (point >= 0xd800 && point < 0xdc00 && i + 1 < count && (from[i + 1] & 0xfc00) == 0xdc00)
            point = 0x10000 + ((point - 0xd800) << 10) + ((unsigned short)from[++i] - 0xdc00);
        else if (point >= 0xd800 && point < 0xe000)
            point = 0xfffd;
        if (point < 0x80) {
            length = 1;
            bytes[0] = (char)point;
        } else {
            length = point < 0x800 ? 2 : point < 0x10000 ? 3 : 4;
            for (int at = length - 1; at > 0; at--, point >>= 6) bytes[at] = (char)(0x80 | (point & 0x3f));
            bytes[0] = (char)((0xf00 >> length & 0xff) | point);
        }
        if (room > 0) {
            if (written + length > room) return 0;
            memcpy(to + written, bytes, (size_t)length);
        }
        written += length;
    }
    return written;
}
static inline int MultiByteToWideChar(UINT page, DWORD flags, LPCSTR from, int count, LPWSTR to, int room) {
    int written = 0;
    (void)page; (void)flags;
    if (count < 0) count = (int)strlen(from) + 1;
    for (int i = 0; i < count;) {
        unsigned char lead = (unsigned char)from[i++];
        int more = lead < 0x80 ? 0 : lead >= 0xf0 && lead < 0xf5 ? 3 : lead >= 0xe0 && lead < 0xf0 ? 2 : lead >= 0xc2 && lead < 0xe0 ? 1 : -1;
        unsigned point = more <= 0 ? lead : lead & (0x3fu >> more);
        int at = i, units;
        for (; more > 0 && at < count && ((unsigned char)from[at] & 0xc0) == 0x80; more--) point = point << 6 | ((unsigned char)from[at++] & 0x3f);
        if (more) point = 0xfffd; else i = at;
        units = point > 0xffff ? 2 : 1;
        if (room > 0) {
            if (written + units > room) return 0;
            if (units == 2) {
                to[written] = (wchar_t)(0xd800 + ((point - 0x10000) >> 10));
                to[written + 1] = (wchar_t)(0xdc00 + ((point - 0x10000) & 0x3ff));
            } else {
                to[written] = (wchar_t)point;
            }
        }
        written += units;
    }
    return written;
}

/*
 * wsprintf: %c %C %d %i %u %x %X %p %s %S %hs %ls %%, with -, 0, #, a width, a precision and l, ll or I64. It writes at most
 * 1024 characters with the 0 at the end. As on Windows it knows no floating point numbers: use swprintf or snprintf.
 * %ld and %lu read a long, which has 64 bits here and in what you give it.
 */
static inline int dnacalc_format(void *out, int wide, const void *format, va_list values) {
    int written = 0;
    size_t at = 0;
#define DNACALC_AT(text, is_wide, index) ((is_wide) ? (unsigned)(unsigned short)((const wchar_t *)(text))[index] : (unsigned)((const unsigned char *)(text))[index])
#define DNACALC_PUT(unit) do { if (written < 1023) { if (wide) ((wchar_t *)out)[written] = (wchar_t)(unit); else ((char *)out)[written] = (char)(unit); written++; } } while (0)
    for (unsigned unit; (unit = DNACALC_AT(format, wide, at)) != 0;) {
        int left = 0, zero = 0, prefix = 0, width = 0, precision = -1, size = 0, text_wide = wide, digits = 0;
        char number[32];
        const void *text = number;
        size_t length = 0;
        at++;
        if (unit != '%') { DNACALC_PUT(unit); continue; }
        for (;; at++) {
            unit = DNACALC_AT(format, wide, at);
            if (unit == '-') left = 1; else if (unit == '0') zero = 1; else if (unit == '#') prefix = 1; else break;
        }
        for (; (unit = DNACALC_AT(format, wide, at)) >= '0' && unit <= '9'; at++) width = width * 10 + (int)(unit - '0');
        if (unit == '.')
            for (precision = 0, at++; (unit = DNACALC_AT(format, wide, at)) >= '0' && unit <= '9'; at++) precision = precision * 10 + (int)(unit - '0');
        for (;; at++) {
            unit = DNACALC_AT(format, wide, at);
            if (unit == 'h') size = -1;
            else if (unit == 'l' || unit == 'w') size = size < 1 ? 1 : 2;
            else if (unit == 'I' && DNACALC_AT(format, wide, at + 1) == '6') { size = 2; at += 2; }
            else break;
        }
        if (!unit) break;
        at++;
        switch (unit) {
        case 'd': case 'i': case 'u': case 'x': case 'X': case 'p': {
            unsigned long long value;
            int minus = 0;
            if (unit == 'p') { value = (uintptr_t)va_arg(values, void *); precision = 16; unit = 'X'; }
            else if (unit == 'd' || unit == 'i') {
                long long given = size == 2 ? va_arg(values, long long) : size == 1 ? va_arg(values, long) : va_arg(values, int);
                minus = given < 0;
                value = minus ? 0ull - (unsigned long long)given : (unsigned long long)given;
            } else value = size == 2 ? va_arg(values, unsigned long long) : size == 1 ? va_arg(values, unsigned long) : va_arg(values, unsigned);
            digits = 1;
            length = (size_t)snprintf(number, sizeof number, unit == 'x' ? "%s%llx" : unit == 'X' ? "%s%llX" : "%s%llu",
                                      minus ? "-" : prefix && unit == 'x' ? "0x" : prefix && unit == 'X' ? "0X" : "", value);
            if (precision > (int)length && precision < 32) {
                memmove(number + precision - (int)length, number, length);
                memset(number, '0', (size_t)precision - length);
                length = (size_t)precision;
            }
            text_wide = 0;
            break;
        }
        case 'c': case 'C':
            if ((wide != (unit == 'C')) && size != -1) { *(wchar_t *)(void *)number = (wchar_t)va_arg(values, int); text_wide = 1; }
            else { number[0] = (char)va_arg(values, int); text_wide = 0; }
            length = 1;
            break;
        case 's': case 'S':
            text_wide = size == -1 ? 0 : size == 1 ? 1 : wide != (unit == 'S');
            text = va_arg(values, const void *);
            if (!text) { text = "(null)"; text_wide = 0; }
            while (precision < 0 || (int)length < precision) { if (!DNACALC_AT(text, text_wide, length)) break; length++; }
            break;
        default:
            number[0] = (char)unit;
            text_wide = 0;
            length = 1;
        }
        {
            int fill = width - (int)length;
            size_t from = 0;
            if (!left && zero && digits && number[0] == '-') { DNACALC_PUT('-'); from = 1; }
            for (; !left && fill > 0; fill--) DNACALC_PUT(zero ? '0' : ' ');
            for (; from < length; from++) DNACALC_PUT(DNACALC_AT(text, text_wide, from));
            for (; fill > 0; fill--) DNACALC_PUT(' ');
        }
    }
    if (wide) ((wchar_t *)out)[written] = 0; else ((char *)out)[written] = 0;
#undef DNACALC_AT
#undef DNACALC_PUT
    return written;
}
static inline int wvsprintfW(LPWSTR out, LPCWSTR format, va_list values) { return dnacalc_format(out, 1, format, values); }
static inline int wvsprintfA(LPSTR out, LPCSTR format, va_list values) { return dnacalc_format(out, 0, format, values); }
static inline int wsprintfW(LPWSTR out, LPCWSTR format, ...) {
    va_list values;
    int written;
    va_start(values, format);
    written = dnacalc_format(out, 1, format, values);
    va_end(values);
    return written;
}
static inline int wsprintfA(LPSTR out, LPCSTR format, ...) {
    va_list values;
    int written;
    va_start(values, format);
    written = dnacalc_format(out, 0, format, values);
    va_end(values);
    return written;
}

/* ---- Memory. A handle is the memory itself, which never moves. ---- */

#define GMEM_FIXED 0x0000
#define GMEM_MOVEABLE 0x0002
#define GMEM_ZEROINIT 0x0040
#define GHND (GMEM_MOVEABLE | GMEM_ZEROINIT)
#define GPTR (GMEM_FIXED | GMEM_ZEROINIT)
#define HEAP_ZERO_MEMORY 0x0008
static inline HGLOBAL GlobalAlloc(UINT flags, SIZE_T bytes) { return flags & GMEM_ZEROINIT ? calloc(1, bytes ? bytes : 1) : malloc(bytes ? bytes : 1); }
static inline LPVOID GlobalLock(HGLOBAL memory) { return memory; }
static inline BOOL GlobalUnlock(HGLOBAL memory) { (void)memory; return 0; }
static inline HGLOBAL GlobalFree(HGLOBAL memory) { free(memory); return NULL; }
#define LocalAlloc GlobalAlloc
#define LocalLock GlobalLock
#define LocalUnlock GlobalUnlock
#define LocalFree GlobalFree
static inline HANDLE GetProcessHeap(void) { return (HANDLE)1; }
static inline LPVOID HeapAlloc(HANDLE heap, DWORD flags, SIZE_T bytes) { (void)heap; return GlobalAlloc(flags & HEAP_ZERO_MEMORY ? GMEM_ZEROINIT : 0, bytes); }
static inline BOOL HeapFree(HANDLE heap, DWORD flags, LPVOID memory) { (void)heap; (void)flags; free(memory); return 1; }
#define ZeroMemory(memory, bytes) memset(memory, 0, bytes)
#define FillMemory(memory, bytes, value) memset(memory, value, bytes)
#define CopyMemory(to, from, bytes) memcpy(to, from, bytes)
#define MoveMemory(to, from, bytes) memmove(to, from, bytes)

/* ---- The clock, the thread and messages for the developer. ---- */

static inline ULONGLONG GetTickCount64(void) {
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    return (ULONGLONG)now.tv_sec * 1000 + (ULONGLONG)now.tv_nsec / 1000000;
}
static inline DWORD GetTickCount(void) { return (DWORD)GetTickCount64(); }
static inline void Sleep(DWORD milliseconds) {
    struct timespec time;
    time.tv_sec = milliseconds / 1000;
    time.tv_nsec = (long)(milliseconds % 1000) * 1000000;
    nanosleep(&time, NULL);
}
static inline DWORD GetCurrentThreadId(void) { return (DWORD)syscall(SYS_gettid); }
static inline DWORD GetCurrentProcessId(void) { return (DWORD)getpid(); }
static inline void OutputDebugStringA(LPCSTR text) { fputs(text, stderr); }
static inline void OutputDebugStringW(LPCWSTR text) {
    int room = WideCharToMultiByte(CP_UTF8, 0, text, -1, NULL, 0, NULL, NULL);
    char *bytes = (char *)malloc((size_t)room);
    if (bytes && WideCharToMultiByte(CP_UTF8, 0, text, -1, bytes, room, NULL, NULL)) fputs(bytes, stderr);
    free(bytes);
}

/* As in Windows, a name without A or W is the one for the program's characters. */
#ifdef UNICODE
#define wsprintf wsprintfW
#define wvsprintf wvsprintfW
#define lstrlen lstrlenW
#define lstrcpy lstrcpyW
#define lstrcmp lstrcmpW
#define lstrcmpi lstrcmpiW
#define OutputDebugString OutputDebugStringW
#else
#define wsprintf wsprintfA
#define wvsprintf wvsprintfA
#define lstrlen lstrlenA
#define lstrcpy lstrcpyA
#define lstrcmp lstrcmpA
#define lstrcmpi lstrcmpiA
#define OutputDebugString OutputDebugStringA
#endif

#ifdef __cplusplus
}
#endif
#endif
