// force-included: MSVC-isms the xlOil core uses (dc-vengg step 1)
#pragma once
#include <cstdint>
#include <locale>
#include <codecvt>
#define __int32 int
#define __int64 long long
#define __stdcall
#define __cdecl
#define __forceinline inline
#define __declspec(x)
#define _cdecl
#include <cmath>
#include <cstring>
#include <cstdlib>
#include <algorithm>
// pxl3 additions: MSVC secure/CRT functions used by the core
#include <cwchar>
#include <cstdio>
#include <cstdarg>
#include <cerrno>
#include <ctime>
static inline int memcpy_s(void* d, size_t, const void* s, size_t n){ memcpy(d,s,n); return 0; }
#define _countof(a) (sizeof(a)/sizeof((a)[0]))
using std::fpclassify;
// pxl4
#include "win32_linux.h"
static inline int _wcsncoll(const wchar_t* a, const wchar_t* b, size_t n){ return _wcsncoll16(a,b,n); }
static inline int _wcsnicoll(const wchar_t* a, const wchar_t* b, size_t n){ return _wcsnicoll16(a,b,n); }
static inline int wmemcpy_s(wchar_t* d, size_t, const wchar_t* s, size_t n){ memcpy(d,s,n*sizeof(wchar_t)); return 0; }
static inline int localtime_s(struct tm* out, const time_t* in){ return localtime_r(in, out) ? 0 : errno; }
static inline void OutputDebugStringW(const wchar_t* text){ fprintf(stderr, "%s\n", xl_utf8(text).c_str()); }
using std::nullptr_t;  // clang wants it said
#include "oleauto.h"
