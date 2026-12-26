// dc-vengg: 16-bit wchar_t versions of the wide libc routines (see wlibc16.h).
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>

extern "C" {
size_t xl16_wcslen(const wchar_t* s) { size_t n = 0; while (s[n]) ++n; return n; }
wchar_t* xl16_wmemcpy(wchar_t* d, const wchar_t* s, size_t n) { for (size_t i = 0; i < n; ++i) d[i] = s[i]; return d; }
wchar_t* xl16_wmemmove(wchar_t* d, const wchar_t* s, size_t n)
{
  if (d < s) for (size_t i = 0; i < n; ++i) d[i] = s[i];
  else for (size_t i = n; i > 0; --i) d[i - 1] = s[i - 1];
  return d;
}
wchar_t* xl16_wmemset(wchar_t* d, wchar_t c, size_t n) { for (size_t i = 0; i < n; ++i) d[i] = c; return d; }
int xl16_wmemcmp(const wchar_t* a, const wchar_t* b, size_t n)
{
  for (size_t i = 0; i < n; ++i) if (a[i] != b[i]) return (unsigned short)a[i] < (unsigned short)b[i] ? -1 : 1;
  return 0;
}
wchar_t* xl16_wmemchr(const wchar_t* s, wchar_t c, size_t n) { for (size_t i = 0; i < n; ++i) if (s[i] == c) return (wchar_t*)s + i; return nullptr; }
int xl16_wcscmp(const wchar_t* a, const wchar_t* b)
{
  for (; *a && *a == *b; ++a, ++b) {}
  return (unsigned short)*a == (unsigned short)*b ? 0 : ((unsigned short)*a < (unsigned short)*b ? -1 : 1);
}
int xl16_wcsncmp(const wchar_t* a, const wchar_t* b, size_t n)
{
  for (; n && *a && *a == *b; --n, ++a, ++b) {}
  if (!n) return 0;
  return (unsigned short)*a == (unsigned short)*b ? 0 : ((unsigned short)*a < (unsigned short)*b ? -1 : 1);
}
wchar_t* xl16_wcschr(const wchar_t* s, wchar_t c) { for (;; ++s) { if (*s == c) return (wchar_t*)s; if (!*s) return nullptr; } }

// GCC lowers char_traits<wchar_t>::copy/move/assign/find to __builtin_wmem* and emits calls to the
// real libc names, ignoring the asm renames in wlibc16.h. Define them here, hidden, so that the
// static link binds every call in the core to these 16-bit versions and not to glibc's.
#define XL_HIDDEN __attribute__((visibility("hidden")))
XL_HIDDEN wchar_t* wmemcpy(wchar_t* d, const wchar_t* s, size_t n) noexcept { return xl16_wmemcpy(d, s, n); }
XL_HIDDEN wchar_t* wmemmove(wchar_t* d, const wchar_t* s, size_t n) noexcept { return xl16_wmemmove(d, s, n); }
XL_HIDDEN wchar_t* wmemset(wchar_t* d, wchar_t c, size_t n) noexcept { return xl16_wmemset(d, c, n); }
XL_HIDDEN wchar_t* wmemchr(const wchar_t* s, wchar_t c, size_t n) noexcept { return xl16_wmemchr(s, c, n); }
XL_HIDDEN int wmemcmp(const wchar_t* a, const wchar_t* b, size_t n) noexcept { return xl16_wmemcmp(a, b, n); }
XL_HIDDEN size_t wcslen(const wchar_t* s) noexcept { return xl16_wcslen(s); }
XL_HIDDEN wchar_t* wcschr(const wchar_t* s, wchar_t c) noexcept { return xl16_wcschr(s, c); }
XL_HIDDEN int wcscmp(const wchar_t* a, const wchar_t* b) noexcept { return xl16_wcscmp(a, b); }
XL_HIDDEN int wcsncmp(const wchar_t* a, const wchar_t* b, size_t n) noexcept { return xl16_wcsncmp(a, b, n); }
XL_HIDDEN wchar_t* wcsrchr(const wchar_t* s, wchar_t c) noexcept
{
  const wchar_t* last = nullptr;
  for (;; ++s) { if (*s == c) last = s; if (!*s) return (wchar_t*)last; }
}
static bool holds(const wchar_t* set, wchar_t c) { for (; *set; ++set) if (*set == c) return true; return false; }
XL_HIDDEN size_t wcsspn(const wchar_t* s, const wchar_t* set) noexcept { size_t n = 0; while (s[n] && holds(set, s[n])) ++n; return n; }
XL_HIDDEN size_t wcscspn(const wchar_t* s, const wchar_t* set) noexcept { size_t n = 0; while (s[n] && !holds(set, s[n])) ++n; return n; }
XL_HIDDEN wchar_t* wcspbrk(const wchar_t* s, const wchar_t* set) noexcept { s += wcscspn(s, set); return *s ? (wchar_t*)s : nullptr; }
XL_HIDDEN size_t wcsnlen(const wchar_t* s, size_t most) noexcept { size_t n = 0; while (n < most && s[n]) ++n; return n; }
XL_HIDDEN wchar_t* wcscpy(wchar_t* d, const wchar_t* s) noexcept { return xl16_wmemcpy(d, s, xl16_wcslen(s) + 1); }
XL_HIDDEN wchar_t* wcsncpy(wchar_t* d, const wchar_t* s, size_t n) noexcept
{
  const size_t length = wcsnlen(s, n);
  xl16_wmemcpy(d, s, length);
  xl16_wmemset(d + length, 0, n - length);
  return d;
}
XL_HIDDEN wchar_t* wcscat(wchar_t* d, const wchar_t* s) noexcept { wcscpy(d + xl16_wcslen(d), s); return d; }
XL_HIDDEN wchar_t* wcsncat(wchar_t* d, const wchar_t* s, size_t n) noexcept
{
  wchar_t* end = d + xl16_wcslen(d);
  const size_t length = wcsnlen(s, n);
  xl16_wmemcpy(end, s, length);
  end[length] = 0;
  return d;
}
XL_HIDDEN wchar_t* wcsstr(const wchar_t* s, const wchar_t* part) noexcept
{
  const size_t length = xl16_wcslen(part);
  for (;; ++s) { if (!xl16_wcsncmp(s, part, length)) return (wchar_t*)s; if (!*s) return nullptr; }
}
XL_HIDDEN wchar_t* wcsdup(const wchar_t* s) noexcept
{
  const size_t size = xl16_wcslen(s) + 1;
  wchar_t* copy = (wchar_t*)malloc(size * sizeof(wchar_t));
  return copy ? xl16_wmemcpy(copy, s, size) : nullptr;
}
XL_HIDDEN wchar_t* wcstok(wchar_t* s, const wchar_t* set, wchar_t** rest) noexcept
{
  if (!s) s = *rest;
  s += wcsspn(s, set);
  if (!*s) { *rest = s; return nullptr; }
  wchar_t* end = s + wcscspn(s, set);
  *rest = *end ? end + 1 : end;
  *end = 0;
  return s;
}

// Numbers are ASCII, so the narrow function reads them. No number that Excel or C++ writes is longer than this.
// Read through the C functions by these names: the headers of glibc 2.38 give others, which older systems don't have.
long plain_strtol(const char*, char**, int) __asm__("strtol");
unsigned long plain_strtoul(const char*, char**, int) __asm__("strtoul");
#define XL_NUMBER(T, NARROW, ...) \
  char narrow[1200]; \
  size_t n = 0; \
  for (; n + 1 < sizeof(narrow) && text[n] && text[n] < 128; ++n) narrow[n] = (char)text[n]; \
  narrow[n] = 0; \
  char* stop; \
  const T value = NARROW(narrow, &stop __VA_OPT__(,) __VA_ARGS__); \
  if (end) *end = (wchar_t*)text + (stop - narrow); \
  return value;
XL_HIDDEN long wcstol(const wchar_t* text, wchar_t** end, int base) noexcept { XL_NUMBER(long, plain_strtol, base) }
XL_HIDDEN unsigned long wcstoul(const wchar_t* text, wchar_t** end, int base) noexcept { XL_NUMBER(unsigned long, plain_strtoul, base) }
XL_HIDDEN double wcstod(const wchar_t* text, wchar_t** end) noexcept { XL_NUMBER(double, strtod) }
XL_HIDDEN float wcstof(const wchar_t* text, wchar_t** end) noexcept { XL_NUMBER(float, strtof) }
// long long is as long as long here.
static_assert(sizeof(long) == sizeof(long long));
XL_HIDDEN long long wcstoll(const wchar_t* text, wchar_t** end, int base) noexcept { XL_NUMBER(long long, plain_strtol, base) }
XL_HIDDEN unsigned long long wcstoull(const wchar_t* text, wchar_t** end, int base) noexcept { XL_NUMBER(unsigned long long, plain_strtoul, base) }
XL_HIDDEN long __isoc23_wcstol(const wchar_t* text, wchar_t** end, int base) { return wcstol(text, end, base); }
XL_HIDDEN unsigned long __isoc23_wcstoul(const wchar_t* text, wchar_t** end, int base) { return wcstoul(text, end, base); }
XL_HIDDEN long long __isoc23_wcstoll(const wchar_t* text, wchar_t** end, int base) { return wcstoll(text, end, base); }
XL_HIDDEN unsigned long long __isoc23_wcstoull(const wchar_t* text, wchar_t** end, int base) { return wcstoull(text, end, base); }
XL_HIDDEN long __isoc23_strtol(const char* text, char** end, int base) { return plain_strtol(text, end, base); }
XL_HIDDEN unsigned long __isoc23_strtoul(const char* text, char** end, int base) { return plain_strtoul(text, end, base); }
XL_HIDDEN long long __isoc23_strtoll(const char* text, char** end, int base) { return plain_strtol(text, end, base); }
XL_HIDDEN unsigned long long __isoc23_strtoull(const char* text, char** end, int base) { return plain_strtoul(text, end, base); }
// std::to_wstring formats one number through it: the format and the result are ASCII. Other formats are refused.
int xl16_vswprintf(wchar_t* text, size_t size, const wchar_t* format, va_list values)
{
  char narrow[16], result[400];
  const size_t length = xl16_wcslen(format);
  if (length >= sizeof(narrow)) return -1;
  for (size_t i = 0; i <= length; ++i) narrow[i] = (char)format[i];
  if (xl16_wcschr(format, L's')) return -1;
  const int written = vsnprintf(result, sizeof(result), narrow, values);
  if (written < 0 || (size_t)written >= size || (size_t)written >= sizeof(result)) return -1;
  for (int i = 0; i <= written; ++i) text[i] = (unsigned char)result[i];
  return written;
}
}
