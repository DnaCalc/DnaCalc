// dc-vengg: glibc's w* functions assume a 32-bit wchar_t; the xlOil core is built with
// -fshort-wchar (16-bit, like XCHAR). Rename every wide libc routine the core can reach to the
// 16-bit implementations in wlibc16.cpp. Force-included before any system header, so the renamed
// declarations are the first ones the compiler sees (libstdc++'s char_traits<wchar_t> lowers to
// these through __builtin_wcslen / __builtin_wmemcpy and friends).
#pragma once
#include <stdarg.h>
#include <stddef.h>
#include <sys/cdefs.h>
#ifdef __cplusplus
extern "C" {
#endif
size_t wcslen(const wchar_t*) __THROW __asm__("xl16_wcslen");
wchar_t* wmemcpy(wchar_t*, const wchar_t*, size_t) __THROW __asm__("xl16_wmemcpy");
wchar_t* wmemmove(wchar_t*, const wchar_t*, size_t) __THROW __asm__("xl16_wmemmove");
wchar_t* wmemset(wchar_t*, wchar_t, size_t) __THROW __asm__("xl16_wmemset");
int wmemcmp(const wchar_t*, const wchar_t*, size_t) __THROW __asm__("xl16_wmemcmp");
int wcscmp(const wchar_t*, const wchar_t*) __THROW __asm__("xl16_wcscmp");
int wcsncmp(const wchar_t*, const wchar_t*, size_t) __THROW __asm__("xl16_wcsncmp");
int vswprintf(wchar_t*, size_t, const wchar_t*, va_list) __THROW __asm__("xl16_vswprintf");
#ifdef __cplusplus
}
#endif
