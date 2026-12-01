/*
 * xlcall.h: the Excel C API types and entry points an XLL source uses, written for DNA Calc from
 * the documented XLOPER12 layout, function and return-code numbers. It is not Microsoft's file.
 *
 * One source, two builds (dc-ljnou, PORTABLE_EXECUTION.md 11.5):
 *   Windows : cl /LD addin.c        (windows.h supplies the types below; Excel12v comes from the host)
 *   Linux   : cc -shared -fPIC -fshort-wchar -Icrates/calc-xll-abi/include addin.c xlcall.c
 * Where windows.h is absent this header defines the few windows.h names the XLL source leans on.
 * `-fshort-wchar` keeps wchar_t 16 bits, so XCHAR, L"..." literals and wcslen mean what they do on
 * Windows. A Windows PE .xll is never loaded off Windows; a recompiled source is.
 */
#ifndef DNACALC_XLCALL_H
#define DNACALC_XLCALL_H

#ifdef __cplusplus
extern "C" {
#endif

#ifdef _WIN32
#include <windows.h>
#include <stddef.h>
#else
#include <stddef.h>
#include <stdint.h>
#include <wchar.h>
/* The windows.h names xlcall users reach for, with their Windows sizes (LP64 safe). */
typedef int BOOL;
typedef unsigned char BYTE;
typedef unsigned short WORD;
typedef unsigned int DWORD;
typedef int LONG;
typedef unsigned int ULONG;
typedef unsigned int UINT;
typedef void *HANDLE;
typedef void *LPVOID;
typedef char *LPSTR;
typedef const char *LPCSTR;
typedef wchar_t *LPWSTR;
typedef const wchar_t *LPCWSTR;
#ifndef TRUE
#define TRUE 1
#endif
#ifndef FALSE
#define FALSE 0
#endif
#define MAX_PATH 260
#define WINAPI
#define PASCAL
#define CALLBACK
#define __stdcall
#define __cdecl
#define __declspec(x) __declspec_##x
#define __declspec_dllexport __attribute__((visibility("default")))
#define __declspec_dllimport
#define EXPORT __attribute__((visibility("default")))
#ifdef __cplusplus
static_assert(sizeof(wchar_t) == 2, "compile with -fshort-wchar: XCHAR is a 16-bit unit");
#else
_Static_assert(sizeof(wchar_t) == 2, "compile with -fshort-wchar: XCHAR is a 16-bit unit");
#endif
#endif
#ifndef EXPORT
#define EXPORT __declspec(dllexport)
#endif

typedef wchar_t XCHAR;
typedef int RW;
typedef int COL;
typedef size_t IDSHEET;

typedef struct xlref12 {
    RW rwFirst;
    RW rwLast;
    COL colFirst;
    COL colLast;
} XLREF12, *LPXLREF12;

typedef struct xlmref12 {
    WORD count;
    XLREF12 reftbl[1];
} XLMREF12, *LPXLMREF12;

typedef struct xloper12 {
    union {
        double num;
        XCHAR *str;
        BOOL xbool;
        int err;
        int w;
        struct {
            WORD count;
            XLREF12 ref;
        } sref;
        struct {
            XLMREF12 *lpmref;
            IDSHEET idSheet;
        } mref;
        struct {
            struct xloper12 *lparray;
            RW rows;
            COL columns;
        } array;
        struct {
            union {
                int level;
                int tbctrl;
                IDSHEET idSheet;
            } valflow;
            RW rw;
            COL col;
            BYTE xlflow;
        } flow;
        struct {
            union {
                BYTE *lpbData;
                HANDLE hdata;
            } h;
            LONG cbData;
        } bigdata;
    } val;
    DWORD xltype;
} XLOPER12, *LPXLOPER12;

/* xltype values */
#define xltypeNum 0x0001
#define xltypeStr 0x0002
#define xltypeBool 0x0004
#define xltypeRef 0x0008
#define xltypeErr 0x0010
#define xltypeFlow 0x0020
#define xltypeMulti 0x0040
#define xltypeMissing 0x0080
#define xltypeNil 0x0100
#define xltypeSRef 0x0400
#define xltypeInt 0x0800
#define xlbitXLFree 0x1000
#define xlbitDLLFree 0x4000
#define xltypeBigData (xltypeStr | xltypeInt)

/* error values */
#define xlerrNull 0
#define xlerrDiv0 7
#define xlerrValue 15
#define xlerrRef 23
#define xlerrName 29
#define xlerrNum 36
#define xlerrNA 42
#define xlerrGettingData 43

/* Excel12 return codes */
#define xlretSuccess 0
#define xlretAbort 1
#define xlretInvXlfn 2
#define xlretInvCount 4
#define xlretInvXloper 8
#define xlretStackOvfl 16
#define xlretFailed 32
#define xlretUncalced 64
#define xlretNotThreadSafe 128
#define xlretInvAsynchronous 256
#define xlretInvArrayFunction 512

/* function number flags and the callbacks every XLL uses */
#define xlCommand 0x8000
#define xlSpecial 0x4000
#define xlIntl 0x2000
#define xlPrompt 0x1000

#define xlFree (0 | xlSpecial)
#define xlStack (1 | xlSpecial)
#define xlCoerce (2 | xlSpecial)
#define xlSet (3 | xlSpecial)
#define xlSheetId (4 | xlSpecial)
#define xlSheetNm (5 | xlSpecial)
#define xlAbort (6 | xlSpecial)
#define xlGetInst (7 | xlSpecial)
#define xlGetHwnd (8 | xlSpecial)
#define xlGetName (9 | xlSpecial)
#define xlEnableXLMsgs (10 | xlSpecial)
#define xlDisableXLMsgs (11 | xlSpecial)
#define xlDefineBinaryName (12 | xlSpecial)
#define xlGetBinaryName (13 | xlSpecial)
#define xlGetFmlaInfo (14 | xlSpecial)
#define xlAsyncReturn (16 | xlSpecial)
#define xlEventRegister (17 | xlSpecial)
#define xlRunningOnCluster (18 | xlSpecial)
#define xlGetInstPtr (19 | xlSpecial)

#define xlfRegister 149
#define xlfCall 150
#define xlfUnregister 201
#define xlfCaller 89
#define xlfSetName 88
#define xlfEvaluate 257
#define xlfReftext 146
#define xlfGetWorkspace 186
#define xlfRegisterId 267
#define xlfVolatile 237
#define xlfRtd 379
#define xlfSum 4
#define xlfConcatenate 336
#define xlcMessage (122 | xlCommand)

/*
 * The one entry into the host. On Windows both come from the host's xlcall32 import. Elsewhere
 * xlcall.c (compiled into the add-in, as the SDK's XLCALL.CPP is) implements them over the host
 * callback the loader hands in through DnaCalcBindMdCallBack12 before xlAutoOpen runs.
 */
int __cdecl Excel12v(int xlfn, LPXLOPER12 operRes, int count, LPXLOPER12 opers[]);
int __cdecl Excel12(int xlfn, LPXLOPER12 operRes, int count, ...);

#ifndef _WIN32
typedef int (*DnaCalcMdCallBack12)(int xlfn, int count, LPXLOPER12 *opers, LPXLOPER12 result);
/* Exported by every add-in that includes xlcall.c: the loader calls it once, after dlopen. */
EXPORT void DnaCalcBindMdCallBack12(DnaCalcMdCallBack12 callback);
#endif

/* The C library's wcslen assumes a 32-bit wchar_t off Windows; this one counts XCHAR units. */
static inline size_t xlcall_wcslen(const XCHAR *chars) {
    size_t length = 0;
    while (chars[length]) length++;
    return length;
}

/* XLL text: a counted string. L"\005hello" on Windows and, with -fshort-wchar, here. */
#define XLTEXT(s) L##s

#ifdef __cplusplus
}
#endif
#endif
