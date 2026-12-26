// pxl4: Win32/CRT subset the xlOil core uses, on Linux with -fshort-wchar (wchar_t = 16 bits).
// Not a general Windows layer: only what src/xlOil-XLL, xlOilHelpers and xlOil/Interface need.
#pragma once
#include <cstdint>
#include <cstddef>
#include <cstdio>
#include <cstdarg>
#include <cstring>
#include <cstdlib>
#include <cstdint>
#include <dlfcn.h>
#include <link.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/types.h>
#include <sys/stat.h>
#include <dirent.h>
#include <string>

typedef long long LPARAM; typedef unsigned long long WPARAM; typedef long long LRESULT; typedef int HRESULT;
#define DNACALC_HRESULT
 typedef uint16_t USHORT;
typedef uint32_t DWORD; typedef int BOOL; typedef uint8_t BYTE; typedef uint16_t WORD; typedef uint32_t UINT32; typedef unsigned UINT;
typedef void* HANDLE; typedef void* HWND; typedef void* HMODULE; typedef void* HINSTANCE; typedef void* HKEY; typedef void* LPVOID; typedef void* PVOID;
typedef const void* LPCVOID; typedef DWORD* LPDWORD; typedef DWORD* PDWORD; typedef BYTE* PBYTE; typedef int LONG; typedef int32_t NTSTATUS;
typedef wchar_t TCHAR; typedef wchar_t* LPTSTR; typedef const wchar_t* LPCTSTR; typedef wchar_t WCHAR;
typedef void* FARPROC_; typedef void* (*FARPROC)();
typedef intptr_t INT_PTR; typedef uintptr_t UINT_PTR;
typedef int (*WNDENUMPROC)(HWND, LPARAM); typedef void* HMENU; typedef LRESULT (*WNDPROC)(HWND, unsigned, WPARAM, LPARAM);
#define _WINDOWS_
#define DLL_PROCESS_ATTACH 1
#define CALLBACK
#define WINAPI
#define TRUE 1
#define FALSE 0
#define MAX_PATH 260
#define MAXDWORD 0xFFFFFFFFu
#define INVALID_HANDLE_VALUE ((HANDLE)(intptr_t)-1)
#define ERROR_SUCCESS 0
#define ERROR_INSUFFICIENT_BUFFER 122
#define CP_UTF8 65001
#define GENERIC_READ 0x80000000u
#define GENERIC_WRITE 0x40000000u
#define FILE_SHARE_READ 1
#define FILE_SHARE_WRITE 2
#define OPEN_ALWAYS 4
#define CREATE_ALWAYS 2
#define ERROR_FILE_NOT_FOUND 2
#define FILE_ATTRIBUTE_TEMPORARY 0x100
#define FILE_ATTRIBUTE_NORMAL 0x80
#define LANG_NEUTRAL 0
#define SUBLANG_DEFAULT 1
#define MAKELANGID(p, s) ((((WORD)(s)) << 10) | (WORD)(p))
#define FORMAT_MESSAGE_ALLOCATE_BUFFER 0x100
#define FORMAT_MESSAGE_IGNORE_INSERTS 0x200
#define FORMAT_MESSAGE_FROM_SYSTEM 0x1000
#define HKEY_CLASSES_ROOT ((HKEY)(uintptr_t)0x80000000u)
#define HKEY_CURRENT_USER ((HKEY)(uintptr_t)0x80000001u)
#define HKEY_LOCAL_MACHINE ((HKEY)(uintptr_t)0x80000002u)
#define RRF_RT_REG_SZ 0x2
#define RRF_RT_REG_DWORD 0x10
#define IntToPtr(i) ((void*)(intptr_t)(i))
#define _stricmp strcasecmp
#define _wcsicmp wcscasecmp16
#define _In_
#define _Out_
#define _In_opt_
#define _Inout_
#define _Outptr_
#define DNACALC_GUID
typedef struct _GUID { uint32_t Data1; uint16_t Data2; uint16_t Data3; uint8_t Data4[8]; } GUID;
struct WIN32_FIND_DATA { DWORD dwFileAttributes; wchar_t cFileName[MAX_PATH]; };

// ---- 16-bit wide-string helpers (glibc's w* functions assume 32-bit wchar_t) ----
extern "C++" {
inline const wchar_t* wcschr_16(const wchar_t* s, wchar_t c){ for(;*s;++s) if(*s==c) return s; return nullptr; }
inline size_t xl_wlen(const wchar_t* s) { size_t n = 0; while (s[n]) ++n; return n; }
inline int wcscasecmp16(const wchar_t* a, const wchar_t* b)
{
  for (;; ++a, ++b) {
    wchar_t x = (*a >= L'A' && *a <= L'Z') ? *a + 32 : *a, y = (*b >= L'A' && *b <= L'Z') ? *b + 32 : *b;
    if (x != y || !x) return (int)x - (int)y;
  }
}
inline int _wcsncoll16(const wchar_t* a, const wchar_t* b, size_t n){ for (; n; --n, ++a, ++b) { if (*a != *b || !*a) return (int)*a - (int)*b; } return 0; }
inline int _wcsnicoll16(const wchar_t* a, const wchar_t* b, size_t n)
{
  for (; n; --n, ++a, ++b) {
    wchar_t x = (*a >= L'A' && *a <= L'Z') ? *a + 32 : *a, y = (*b >= L'A' && *b <= L'Z') ? *b + 32 : *b;
    if (x != y || !x) return (int)x - (int)y;
  }
  return 0;
}
inline std::string xl_utf8(const wchar_t* w)
{
  std::string o;
  for (size_t i = 0; w[i]; ++i) {
    uint32_t c = (uint16_t)w[i];
    if (c >= 0xD800 && c < 0xDC00 && (uint16_t)w[i + 1] >= 0xDC00 && (uint16_t)w[i + 1] < 0xE000) c = 0x10000 + ((c - 0xD800) << 10) + ((uint16_t)w[++i] - 0xDC00);
    if (c < 0x80) o += (char)c;
    else if (c < 0x800) { o += (char)(0xC0 | c >> 6); o += (char)(0x80 | (c & 63)); }
    else if (c < 0x10000) { o += (char)(0xE0 | c >> 12); o += (char)(0x80 | ((c >> 6) & 63)); o += (char)(0x80 | (c & 63)); }
    else { o += (char)(0xF0 | c >> 18); o += (char)(0x80 | ((c >> 12) & 63)); o += (char)(0x80 | ((c >> 6) & 63)); o += (char)(0x80 | (c & 63)); }
  }
  return o;
}
inline size_t xl_from_utf8(const char* s, size_t n, wchar_t* out, size_t cap)
{
  size_t k = 0;
  auto put = [&](uint32_t u) { if (out && k < cap) out[k] = (wchar_t)u; ++k; };
  for (size_t i = 0; i < n;) {
    uint8_t b = (uint8_t)s[i]; uint32_t c; int extra;
    if (b < 0x80) { c = b; extra = 0; } else if (b >> 5 == 6) { c = b & 31; extra = 1; } else if (b >> 4 == 14) { c = b & 15; extra = 2; } else { c = b & 7; extra = 3; }
    ++i;
    for (int e = 0; e < extra && i < n; ++e, ++i) c = (c << 6) | ((uint8_t)s[i] & 63);
    if (c >= 0x10000) { c -= 0x10000; put(0xD800 + (c >> 10)); put(0xDC00 + (c & 1023)); } else put(c);
  }
  return k;
}
inline int MultiByteToWideChar(unsigned, DWORD, const char* s, int n, wchar_t* out, int cap)
{
  size_t len = n < 0 ? strlen(s) + 1 : (size_t)n;
  size_t k = xl_from_utf8(s, len, out, out ? (size_t)cap : 0);
  return (out && k > (size_t)cap) ? 0 : (int)k;
}
inline DWORD& xl_lasterror_() { static thread_local DWORD e = 0; return e; }
inline DWORD GetLastError() { return xl_lasterror_(); }
inline void SetLastError(DWORD e) { xl_lasterror_() = e; }
inline DWORD GetCurrentThreadId() { return (DWORD)gettid(); }
inline HANDLE GetCurrentProcess() { return (HANDLE)(intptr_t)getpid(); }
inline DWORD GetProcessId(HANDLE h) { return (DWORD)(intptr_t)h; }
inline BOOL EnumWindows(WNDENUMPROC, LPARAM) { return TRUE; }
inline void* LocalFree(void* p) { free(p); return nullptr; }
inline HMODULE GetModuleHandle(const wchar_t* n)
{
  if (!n) return dlopen(nullptr, RTLD_NOW);
  // Windows matches a module by file name; dlopen(NOLOAD) only matches the string it was opened with.
  struct Ctx { std::string want; std::string found; } ctx{ xl_utf8(n), {} };
  dl_iterate_phdr([](struct dl_phdr_info* info, size_t, void* p) -> int {
    auto* c = static_cast<Ctx*>(p);
    std::string full = info->dlpi_name ? info->dlpi_name : "";
    auto slash = full.find_last_of('/');
    if (full == c->want || (slash != std::string::npos && full.substr(slash + 1) == c->want)) { c->found = full; return 1; }
    return 0; }, &ctx);
  return ctx.found.empty() ? nullptr : dlopen(ctx.found.c_str(), RTLD_NOW | RTLD_NOLOAD);
}
inline FARPROC GetProcAddress(HMODULE m, const char* n) { return (FARPROC)dlsym(m, n); }
inline DWORD GetModuleFileName(HMODULE m, wchar_t* buf, DWORD cap)
{
  Dl_info info; std::string p;
  if (m == nullptr) { char tmp[4096]; auto r = readlink("/proc/self/exe", tmp, sizeof tmp - 1); p.assign(tmp, r > 0 ? r : 0); }
  else if (dladdr(dlsym(m, "xlAutoOpen") ? dlsym(m, "xlAutoOpen") : (void*)m, &info) && info.dli_fname) p = info.dli_fname;
  size_t n = xl_from_utf8(p.c_str(), p.size(), buf, cap > 0 ? cap - 1 : 0);
  if (n >= cap) { if (cap) buf[cap - 1] = 0; SetLastError(ERROR_INSUFFICIENT_BUFFER); return cap; }
  buf[n] = 0; return (DWORD)n;
}
inline DWORD GetEnvironmentVariableA(const char* n, char* buf, DWORD cap)
{
  const char* v = getenv(n); if (!v) return 0; size_t l = strlen(v);
  if (l + 1 > cap) return (DWORD)l + 1; memcpy(buf, v, l + 1); return (DWORD)l;
}
inline DWORD GetEnvironmentVariableW(const wchar_t* n, wchar_t* buf, DWORD cap)
{
  const auto name = xl_utf8(n);
  const char* v = getenv(name.c_str());
  // Where xlOil's settings are and add-ins keep their own files: ~/.config, as linux_plugins.cpp says.
  std::string config;
  if (!v && name == "APPDATA")
  {
    const char* home = getenv("HOME");
    if ((v = getenv("XDG_CONFIG_HOME")) == nullptr && home) { config = std::string(home) + "/.config"; v = config.c_str(); }
  }
  if (!v) return 0;
  size_t need = xl_from_utf8(v, strlen(v), nullptr, 0);
  if (need + 1 > cap) return (DWORD)need + 1;
  xl_from_utf8(v, strlen(v), buf, cap); buf[need] = 0; return (DWORD)need;
}
inline BOOL SetEnvironmentVariable(const wchar_t* n, const wchar_t* v)
{ return (v ? setenv(xl_utf8(n).c_str(), xl_utf8(v).c_str(), 1) : unsetenv(xl_utf8(n).c_str())) == 0; }
inline int _putenv_s(const char* n, const char* v) { return setenv(n, v, 1); }
inline int _wputenv_s(const wchar_t* n, const wchar_t* v) { return setenv(xl_utf8(n).c_str(), xl_utf8(v).c_str(), 1); }
inline DWORD ExpandEnvironmentStringsW(const wchar_t* src, wchar_t* dst, DWORD cap)
{
  std::string s = xl_utf8(src), o;
  for (size_t i = 0; i < s.size(); ++i) {
    if (s[i] == '%') { auto e = s.find('%', i + 1); if (e != std::string::npos) { auto v = getenv(s.substr(i + 1, e - i - 1).c_str()); if (v) { o += v; i = e; continue; } } }
    o += s[i];
  }
  size_t need = xl_from_utf8(o.data(), o.size(), nullptr, 0);
  if (need + 1 > cap || !dst) return (DWORD)need + 1;
  xl_from_utf8(o.data(), o.size(), dst, cap); dst[need] = 0; return (DWORD)need + 1;
}
// There is no DLL search path to set on Linux; remember the value so Get returns it.
inline std::wstring& xl_dlldir_() { static std::wstring d; return d; }
inline DWORD GetDllDirectory(DWORD cap, wchar_t* buf) { auto& d = xl_dlldir_(); if (d.size() + 1 > cap) return (DWORD)d.size() + 1; memcpy(buf, d.c_str(), (d.size() + 1) * sizeof(wchar_t)); return (DWORD)d.size(); }
inline BOOL SetDllDirectory(const wchar_t* p) { xl_dlldir_() = p ? p : L""; return TRUE; }
inline BOOL SetDllDirectoryA(const char* p) { std::wstring w(strlen(p) + 1, 0); w.resize(xl_from_utf8(p, strlen(p), &w[0], w.size())); xl_dlldir_() = w; return TRUE; }
inline DWORD GetTempPath(DWORD cap, wchar_t* buf)
{ const char* t = getenv("TMPDIR"); std::string p = t ? t : "/tmp"; if (p.back() != '/') p += '/'; size_t n = xl_from_utf8(p.data(), p.size(), nullptr, 0); if (n + 1 > cap) return (DWORD)n + 1; xl_from_utf8(p.data(), p.size(), buf, cap); buf[n] = 0; return (DWORD)n; }
inline DWORD GetTempFileName(const wchar_t* dir, const wchar_t* prefix, DWORD, wchar_t* out)
{
  std::string t = xl_utf8(dir) + (xl_utf8(dir).back() == '/' ? "" : "/") + xl_utf8(prefix) + "XXXXXX";
  int fd = mkstemp(&t[0]); if (fd < 0) return 0; close(fd);
  size_t n = xl_from_utf8(t.data(), t.size(), out, MAX_PATH - 1); out[n] = 0; return 1;
}
inline HANDLE CreateFile(const wchar_t* name, DWORD access, DWORD, void*, DWORD, DWORD, HANDLE)
{
  int fl = O_CREAT | ((access & GENERIC_WRITE) ? ((access & GENERIC_READ) ? O_RDWR : O_WRONLY) : O_RDONLY);
  int fd = open(xl_utf8(name).c_str(), fl, 0644); return fd < 0 ? INVALID_HANDLE_VALUE : (HANDLE)(intptr_t)fd;
}
inline BOOL CloseHandle(HANDLE h) { return close((int)(intptr_t)h) == 0; }
inline HANDLE FindFirstFile(const wchar_t*, WIN32_FIND_DATA*) { SetLastError(2); return INVALID_HANDLE_VALUE; }
inline BOOL FindNextFile(HANDLE, WIN32_FIND_DATA*) { return FALSE; }
inline BOOL FindClose(HANDLE) { return TRUE; }
inline DWORD FormatMessage(DWORD, const void*, DWORD, DWORD, wchar_t* out, DWORD, void*)
{ auto** p = (wchar_t**)out; static const wchar_t m[] = L"error"; *p = (wchar_t*)malloc(sizeof m); memcpy(*p, m, sizeof m); return 5; }
// No registry on Linux: every lookup reports "not found".
inline long RegGetValue(HKEY, const wchar_t*, const wchar_t*, DWORD, DWORD*, void*, DWORD*) { return 2; }
inline int sprintf_s(char* b, size_t n, const char* f, ...) { va_list a; va_start(a, f); int r = vsnprintf(b, n, f, a); va_end(a); return r; }
template<size_t N> inline int sprintf_s(char (&b)[N], const char* f, ...) { va_list a; va_start(a, f); int r = vsnprintf(b, N, f, a); va_end(a); return r; }
inline int _scprintf(const char* f, ...) { va_list a; va_start(a, f); int r = vsnprintf(nullptr, 0, f, a); va_end(a); return r; }
}

// ---- wide printf for 16-bit wchar_t: %s/%ls/%S take wide strings (MSVC swprintf rules) ----
extern "C++" {
inline int xl_vswprintf(wchar_t* out, size_t cap, const wchar_t* fmt, va_list ap)
{
  size_t k = 0;
  auto put = [&](wchar_t c) { if (out && k + 1 < cap) out[k] = c; ++k; };
  for (const wchar_t* p = fmt; *p; ++p) {
    if (*p != L'%') { put(*p); continue; }
    std::string spec = "%"; ++p;
    while (*p && wcschr_16(L"-+ #0123456789.", *p)) spec += (char)*p++;
    bool lng = false, ll = false;
    while (*p == L'l' || *p == L'h' || *p == L'I' || *p == L'z' || *p == L'j' || *p == L't') { if (*p == L'l') { if (lng) ll = true; lng = true; } else if (*p == L'z' || *p == L'j' || *p == L't' || *p == L'I') ll = true; ++p; }
    wchar_t c = *p; if (!c) break;
    char buf[512];
    switch (c) {
      case L'%': put(L'%'); break;
      case L'c': put((wchar_t)va_arg(ap, int)); break;
      case L's': case L'S': { const wchar_t* s = va_arg(ap, const wchar_t*); if (!s) s = L"(null)"; for (; *s; ++s) put(*s); break; }
      case L'd': case L'i': { spec += (ll ? "lld" : "d"); int n = ll ? snprintf(buf, sizeof buf, spec.c_str(), va_arg(ap, long long)) : snprintf(buf, sizeof buf, spec.c_str(), va_arg(ap, int)); for (int i = 0; i < n; ++i) put(buf[i]); break; }
      case L'u': case L'x': case L'X': case L'o': { spec += (ll ? "ll" : ""); spec += (char)c; int n = ll ? snprintf(buf, sizeof buf, spec.c_str(), va_arg(ap, unsigned long long)) : snprintf(buf, sizeof buf, spec.c_str(), va_arg(ap, unsigned)); for (int i = 0; i < n; ++i) put(buf[i]); break; }
      case L'p': { int n = snprintf(buf, sizeof buf, "%p", va_arg(ap, void*)); for (int i = 0; i < n; ++i) put(buf[i]); break; }
      case L'f': case L'F': case L'e': case L'E': case L'g': case L'G': case L'a': case L'A': { spec += (char)c; int n = snprintf(buf, sizeof buf, spec.c_str(), va_arg(ap, double)); for (int i = 0; i < n; ++i) put(buf[i]); break; }
      default: put(c);
    }
  }
  if (out && cap) out[k < cap ? k : cap - 1] = 0;
  return (int)k;
}
inline int swprintf_s(wchar_t* b, size_t n, const wchar_t* f, ...) { va_list a; va_start(a, f); int r = xl_vswprintf(b, n, f, a); va_end(a); return r; }
template<size_t N> inline int swprintf_s(wchar_t (&b)[N], const wchar_t* f, ...) { va_list a; va_start(a, f); int r = xl_vswprintf(b, N, f, a); va_end(a); return r; }
inline int _snwprintf_s(wchar_t* b, size_t n, size_t, const wchar_t* f, ...) { va_list a; va_start(a, f); int r = xl_vswprintf(b, n, f, a); va_end(a); return r; }
template<size_t N> inline int _snwprintf_s(wchar_t (&b)[N], size_t m, const wchar_t* f, ...) { va_list a; va_start(a, f); int r = xl_vswprintf(b, m < N ? m : N, f, a); va_end(a); return r; }
inline int _scwprintf(const wchar_t* f, ...) { va_list a; va_start(a, f); int r = xl_vswprintf(nullptr, 0, f, a); va_end(a); return r; }
inline int wcscpy_s(wchar_t* d, size_t n, const wchar_t* s) { size_t l = xl_wlen(s); if (l + 1 > n) return 34; memcpy(d, s, (l + 1) * sizeof(wchar_t)); return 0; }
template<size_t N> inline int wcscpy_s(wchar_t (&d)[N], const wchar_t* s) { return wcscpy_s(d, N, s); }
}
#include <thread>
#include <chrono>
inline void Sleep(unsigned long ms) { std::this_thread::sleep_for(std::chrono::milliseconds(ms)); }

// dc-vengg: std::filesystem::path converts wstring through the 32-bit wchar_t codecvt, which breaks with
// -fshort-wchar. These go through UTF-16 <-> UTF-8 explicitly.
#include <filesystem>
#include <string>
#include <string_view>
namespace xloil
{
  inline std::string xlWideToUtf8(const wchar_t* s, size_t n)
  {
    std::string out;
    for (size_t i = 0; i < n; ++i)
    {
      unsigned c = (unsigned short)s[i];
      if (c >= 0xD800 && c < 0xDC00 && i + 1 < n) c = 0x10000 + ((c - 0xD800) << 10) + ((unsigned short)s[++i] - 0xDC00);
      if (c < 0x80) out += (char)c;
      else if (c < 0x800) { out += (char)(0xC0 | (c >> 6)); out += (char)(0x80 | (c & 63)); }
      else if (c < 0x10000) { out += (char)(0xE0 | (c >> 12)); out += (char)(0x80 | ((c >> 6) & 63)); out += (char)(0x80 | (c & 63)); }
      else { out += (char)(0xF0 | (c >> 18)); out += (char)(0x80 | ((c >> 12) & 63)); out += (char)(0x80 | ((c >> 6) & 63)); out += (char)(0x80 | (c & 63)); }
    }
    return out;
  }
  inline std::wstring xlUtf8ToWide(const std::string& s)
  {
    std::wstring out;
    for (size_t i = 0; i < s.size();)
    {
      unsigned char b = s[i];
      unsigned c; int n;
      if (b < 0x80) { c = b; n = 1; } else if (b < 0xE0) { c = b & 31; n = 2; } else if (b < 0xF0) { c = b & 15; n = 3; } else { c = b & 7; n = 4; }
      for (int k = 1; k < n && i + k < s.size(); ++k) c = (c << 6) | (s[i + k] & 63);
      i += n;
      if (c >= 0x10000) { c -= 0x10000; out += (wchar_t)(0xD800 + (c >> 10)); out += (wchar_t)(0xDC00 + (c & 1023)); }
      else out += (wchar_t)c;
    }
    return out;
  }
  inline std::filesystem::path fsPath(const std::wstring& w) { return std::filesystem::path(xlWideToUtf8(w.data(), w.size())); }
  inline std::filesystem::path fsPath(const std::wstring_view& w) { return std::filesystem::path(xlWideToUtf8(w.data(), w.size())); }
  inline std::filesystem::path fsPath(const wchar_t* w) { size_t n = 0; while (w[n]) ++n; return std::filesystem::path(xlWideToUtf8(w, n)); }
  inline std::wstring fsWide(const std::filesystem::path& p) { return xlUtf8ToWide(p.string()); }
}
