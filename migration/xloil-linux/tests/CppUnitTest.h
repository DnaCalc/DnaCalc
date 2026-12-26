// What xlOil's unit tests (xlOil/tests/*.cpp) use of Visual Studio's test framework. run_unit_tests.py writes the program that
// calls them.
#pragma once
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <stdexcept>
#include <string>
#include <type_traits>
#include <xloil/StringUtils.h>

#define TEST_CLASS(NAME) class NAME
#define TEST_METHOD(NAME) void NAME()

inline int _ui64toa_s(uint64_t value, char* out, size_t, int radix)
{
  std::string digits;
  do { digits.insert(digits.begin(), "0123456789abcdefghijklmnopqrstuvwxyz"[value % radix]); } while (value /= radix);
  std::strcpy(out, digits.c_str());
  return 0;
}
template<size_t N> int _itoa_s(int value, char (&out)[N], int radix) { return _ui64toa_s(unsigned(value), out, N, radix); }

namespace Microsoft::VisualStudio::CppUnitTestFramework
{
  template<class T> std::wstring ToString(const T&) { return L""; }

  class Assert
  {
  public:
    static void IsTrue(bool x, const wchar_t* why = L"") { check(x, "not true", why); }
    static void IsFalse(bool x, const wchar_t* why = L"") { check(!x, "not false", why); }
    static void AreEqual(double a, double b, double within, const wchar_t* why = L"") { check(a - b <= within && b - a <= within, "not equal", why); }
    /// Texts by their characters, anything else by ==.
    template<class A = void, class B = void, class X, class Y> static void AreEqual(const X& a, const Y& b, const wchar_t* why = L"") { check(same(a, b, false), "not equal", why); }
    template<class X> static void AreEqual(const X& a, const X& b, bool ignoreCase) { check(same(a, b, ignoreCase), "not equal", L""); }
    static void AreEqual(const wchar_t* a, const wchar_t* b, bool ignoreCase) { check(same(a, b, ignoreCase), "not equal", L""); }
    template<class E, class F> static void ExpectException(F f, const wchar_t* why = L"")
    {
      try { f(); }
      catch (const E&) { return; }
      check(false, "no exception", why);
    }

  private:
    template<class X, class Y> static bool same(const X& a, const Y& b, bool ignoreCase)
    {
      using P = std::decay_t<X>;
      using Q = std::decay_t<Y>;
      if constexpr (std::is_same_v<P, std::nullptr_t> || std::is_same_v<Q, std::nullptr_t>) return a == b;
      else if constexpr ((std::is_same_v<P, const char*> || std::is_same_v<P, char*>) && (std::is_same_v<Q, const char*> || std::is_same_v<Q, char*>))
        return a == b || (a && b && (ignoreCase ? strcasecmp(a, b) : strcmp(a, b)) == 0);
      else if constexpr (std::is_convertible_v<X, std::wstring> && std::is_convertible_v<Y, std::wstring>)
      {
        const std::wstring one(a), other(b);
        return ignoreCase ? _wcsicmp(one.c_str(), other.c_str()) == 0 : one == other;
      }
      else return a == b;
    }
    static void check(bool good, const char* what, const wchar_t* why)
    {
      if (!good) throw std::runtime_error(std::string(what) + " " + xloil::utf16ToUtf8(why));
    }
  };
  struct Logger
  {
    static void WriteMessage(const char* text) { std::puts(text); }
    static void WriteMessage(const wchar_t* text) { std::puts(xloil::utf16ToUtf8(text).c_str()); }
  };
}
