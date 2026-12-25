// dc-vengg: 16-bit wchar_t versions of the wide libc routines (see wlibc16.h).
#include <stdarg.h>
#include <stddef.h>
#include <stdio.h>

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
