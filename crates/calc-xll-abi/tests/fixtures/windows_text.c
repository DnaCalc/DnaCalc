/* What the texts of windows.h answer. The same program on Windows, with Microsoft's header, and on Linux, with
 * include/linux/windows.h, prints the same lines (windows_text.txt). */
#include <windows.h>
#include <stdio.h>
#include <string.h>
#include <wchar.h>

static void show(const char *what, const wchar_t *text) {
    printf("%s:", what);
    for (; *text; text++) printf(*text >= 32 && *text < 127 ? "%c" : "<%04x>", (unsigned)(unsigned short)*text);
    printf("\n");
}

int main(void) {
    wchar_t wide[1100], brief[4];
    char bytes[1100];
    const wchar_t *sample = L"h\x00e9 \x4e2d \xd83d\xde00";
    int length;
    wsprintfW(wide, L"[%d|%5d|%-5d|%05d|%.4d|%i]", -7, 42, 42, -42, 42, 9); show("numbers", wide);
    wsprintfW(wide, L"[%u|%x|%X|%#x|%08X|%lu]", 7u, 0xbeefu, 0xbeefu, 255u, 0xbeefu, 123456ul); show("unsigned", wide);
    wsprintfW(wide, L"[%I64d|%I64x]", -5000000000ll, 0x123456789abll); show("sixty-four", wide);
    wsprintfW(wide, L"[%s|%hs|%ls|%S|%8s|%-8s|%.2s]", L"wide", "narrow", L"long", "other", L"right", L"left", L"cut"); show("texts", wide);
    wsprintfW(wide, L"[%c|%C|%%|%hc]", L'w', 'n', 'h'); show("characters", wide);
    wsprintfW(wide, L"0x%p", (void *)0x1234); show("pointer", wide);
    wsprintfW(wide, L"0:%lu", 59000ul / 1000L); show("clock", wide);
    length = wsprintfA(bytes, "%s %S %d", "narrow", L"wide", 3);
    printf("bytes:%s %d\n", bytes, length);
    memset(wide, 0, sizeof wide);
    lstrcpynW(wide, L"abcdef", 4); show("lstrcpyn", wide);
    lstrcpynW(brief, L"ab", 4); show("lstrcpyn short", brief);
    printf("lengths:%d %d %d\n", lstrlenW(NULL), lstrlenW(sample), (int)wcslen(sample));
    length = WideCharToMultiByte(CP_UTF8, 0, sample, -1, NULL, 0, NULL, NULL);
    printf("utf8:%d", length);
    length = WideCharToMultiByte(CP_UTF8, 0, sample, (int)wcslen(sample), bytes, sizeof bytes, NULL, NULL);
    for (int i = 0; i < length; i++) printf(" %02x", (unsigned char)bytes[i]);
    printf("\nroom:%d %d\n", WideCharToMultiByte(CP_UTF8, 0, sample, 3, bytes, 2, NULL, NULL), MultiByteToWideChar(CP_UTF8, 0, "abc", 3, brief, 2));
    length = MultiByteToWideChar(CP_UTF8, 0, "h\xc3\xa9 \xe4\xb8\xad \xf0\x9f\x98\x80", -1, wide, 100);
    printf("units:%d\n", length); show("back", wide);
    length = MultiByteToWideChar(CP_UTF8, 0, "a\xff" "b\xc3", 4, wide, 100); wide[length] = 0; show("broken", wide);
    printf("compare:%d %d %d %d\n", wcscmp(L"a", L"b") < 0, wcscmp(L"b", L"b"), _wcsicmp(L"ABC", L"abc"), _wcsnicmp(L"ABx", L"aby", 2));
    show("find", wcschr(L"one=two", L'=')); show("search", wcsstr(L"one two", L"tw"));
    wcscpy(wide, L"one"); wcscat(wide, L" two"); show("joined", wide);
    printf("copy:%d", wmemcpy_s(wide, 10, L"xyz", 3)); show("", wide);
    { HGLOBAL block = GlobalAlloc(GHND, 16); char *at = (char *)GlobalLock(block); int sum = 0;
      for (int i = 0; i < 16; i++) sum += at[i];
      GlobalUnlock(block); printf("memory:%d %d\n", sum, GlobalFree(block) == NULL); }
    { DWORD before = GetTickCount(); Sleep(30); printf("clock:%d\n", GetTickCount() - before >= 15); }
    return 0;
}
