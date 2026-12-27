// Excel's object model for C++ add-ins on Linux, written as Visual C++ writes it after `#import`: excel_classes.h holds the classes
// Excel::Range, Excel::_Workbook and so on, and this file what they stand on: VARIANT, SAFEARRAY, BSTR, _variant_t, _bstr_t,
// _com_ptr_t and _com_error. There is no COM here. Each call goes to the host by the member's name, through the C API function
// xlDnaObject (xlcall.h), and answers where that does: in a command, and to read, in a worksheet function that isn't thread-safe.
//
//   #ifdef _WIN32
//   #import ...
//   #else
//   #include "excel_classes.h"
//   #endif
//   Excel::_ApplicationPtr app = DnaCalcApplication();
//   app->Range[L"A1"]->NumberFormat = L"0.00";       // clang++ -fdeclspec
//   app->GetRange(L"A1")->PutNumberFormat(L"0.00");  // every compiler, and Visual C++ too
//
// Compile with -std=c++17 or later and -fshort-wchar, and add excel_com.cpp to the add-in.
#pragma once
#include <atomic>
#include <cstdint>
#include <cstring>
#include <exception>
#include <initializer_list>
#include <memory>
#include <optional>
#include <string>
#include <type_traits>
#include <utility>

static_assert(sizeof(wchar_t) == 2, "Excel's characters have 16 bits: compile with -fshort-wchar");

#ifndef DNACALC_HRESULT
#define DNACALC_HRESULT
typedef int HRESULT;
#endif
#ifndef S_OK
#define S_OK ((HRESULT)0)
#define E_FAIL ((HRESULT)0x80004005)
#define SUCCEEDED(status) ((HRESULT)(status) >= 0)
#define FAILED(status) ((HRESULT)(status) < 0)
#endif
typedef wchar_t OLECHAR;
typedef wchar_t* BSTR;
typedef const wchar_t* LPCOLESTR;
typedef unsigned short VARTYPE;
typedef short VARIANT_BOOL;
typedef int32_t SCODE;
typedef double DATE;
#ifndef VARIANT_TRUE
#define VARIANT_TRUE ((VARIANT_BOOL)-1)
#define VARIANT_FALSE ((VARIANT_BOOL)0)
#endif
enum VARENUM
{
  VT_EMPTY = 0, VT_NULL = 1, VT_I2 = 2, VT_I4 = 3, VT_R4 = 4, VT_R8 = 5, VT_CY = 6, VT_DATE = 7, VT_BSTR = 8, VT_DISPATCH = 9,
  VT_ERROR = 10, VT_BOOL = 11, VT_VARIANT = 12, VT_UNKNOWN = 13, VT_I1 = 16, VT_UI1 = 17, VT_UI2 = 18, VT_UI4 = 19, VT_I8 = 20,
  VT_UI8 = 21, VT_INT = 22, VT_UINT = 23, VT_ARRAY = 0x2000, VT_BYREF = 0x4000, VT_TYPEMASK = 0xFFF
};
constexpr SCODE DISP_E_PARAMNOTFOUND = (SCODE)0x80020004, DISP_E_TYPEMISMATCH = (SCODE)0x80020005, DISP_E_BADINDEX = (SCODE)0x8002000B;

/// An amount in ten-thousandths.
union CY { int64_t int64; };

/// The name of an interface.
#ifndef DNACALC_GUID
#define DNACALC_GUID
struct GUID { uint32_t Data1; uint16_t Data2, Data3; unsigned char Data4[8]; };
#endif
constexpr GUID IID_IUnknown{ 0, 0, 0, { 0xC0, 0, 0, 0, 0, 0, 0, 0x46 } }, IID_IDispatch{ 0x20400, 0, 0, { 0xC0, 0, 0, 0, 0, 0, 0, 0x46 } };

struct IUnknown;
/// The Application that runs the add-in, with a reference of the caller's: DnaCalcApplication() in excel_classes.h gives its pointer.
IUnknown* DnaCalcApplicationObject();

// Objects have the order of functions that they have in Windows. An object that a macro passes to a function of a library
// (VBA's Declare) is called through these. The add-in's own are a dnacalc::HostObject.
struct IUnknown
{
  virtual HRESULT QueryInterface(const GUID& interface, void** object) = 0;
  virtual unsigned AddRef() = 0;
  virtual unsigned Release() = 0;           // on any thread; the host hears of it with the next call
};
struct tagVARIANT;
struct DISPPARAMS { tagVARIANT* rgvarg; int32_t* rgdispidNamedArgs; uint32_t cArgs, cNamedArgs; };
struct EXCEPINFO
{
  unsigned short wCode, wReserved;
  BSTR bstrSource, bstrDescription, bstrHelpFile;
  uint32_t dwHelpContext;
  void* pvReserved;
  HRESULT (*pfnDeferredFillIn)(EXCEPINFO*);
  SCODE scode;
};
struct IDispatch : IUnknown
{
  virtual HRESULT GetTypeInfoCount(uint32_t* count) = 0;
  virtual HRESULT GetTypeInfo(uint32_t index, uint32_t language, void** info) = 0;
  virtual HRESULT GetIDsOfNames(const GUID& zero, wchar_t** names, uint32_t count, uint32_t language, int32_t* ids) = 0;
  virtual HRESULT Invoke(int32_t id, const GUID& zero, uint32_t language, unsigned short how, DISPPARAMS* arguments, tagVARIANT* answer,
    EXCEPINFO* error, uint32_t* wrongArgument) = 0;
};

namespace dnacalc
{
  /// An object of the host: the number by which it knows the object, and its class. Calls go by excel_classes.h, not by Invoke.
  struct HostObject : IDispatch
  {
    std::atomic<int> refs{ 1 };
    double number = 0;                      // 0 is the Application
    std::u16string kind;
    virtual ~HostObject() = default;
    HRESULT QueryInterface(const GUID& interface, void** object) override;
    unsigned AddRef() override { return ++refs; }
    unsigned Release() override;
    HRESULT GetTypeInfoCount(uint32_t* count) override { *count = 0; return 0; }
    HRESULT GetTypeInfo(uint32_t, uint32_t, void** info) override { *info = nullptr; return (HRESULT)0x80004001; }
    HRESULT GetIDsOfNames(const GUID&, wchar_t**, uint32_t, uint32_t, int32_t*) override { return (HRESULT)0x80004001; }
    HRESULT Invoke(int32_t, const GUID&, uint32_t, unsigned short, DISPPARAMS*, tagVARIANT*, EXCEPINFO*, uint32_t*) override { return (HRESULT)0x80004001; }
  };
  /// The same object, or null when it is one of a macro's.
  HostObject* own(const IUnknown* object);
}

// BSTR: its length in bytes in front of its characters, and a zero behind them, as in Windows. Texts and arrays lie in malloc's
// memory as CalcVBA has them (calcvba-automation, bstr.rs and safe_array.rs), so a function that VBA calls through Declare
// may keep or free what it gets in a VARIANT, and VBA what it answers.
BSTR SysAllocStringLen(const wchar_t* text, unsigned length);
BSTR SysAllocString(const wchar_t* text);
unsigned SysStringLen(BSTR text);
void SysFreeString(BSTR text);

struct SAFEARRAYBOUND { uint32_t cElements; int32_t lLbound; };
/// As in Windows: the bounds stand in the opposite order, and the first index moves fastest in the data.
typedef struct tagSAFEARRAY
{
  unsigned short cDims, fFeatures;
  uint32_t cbElements, cLocks;
  void* pvData;
  SAFEARRAYBOUND rgsabound[1];              // as many as there are dimensions
} SAFEARRAY;                                // the type of its elements stands in front of it
HRESULT SafeArrayGetVartype(SAFEARRAY* array, VARTYPE* type);
/// A null for more than two dimensions, or for a type that no array of Excel has.
SAFEARRAY* SafeArrayCreate(VARTYPE type, unsigned dimensions, SAFEARRAYBOUND* bounds);
SAFEARRAY* SafeArrayCreateVector(VARTYPE type, int32_t lower, uint32_t count);
HRESULT SafeArrayDestroy(SAFEARRAY* array);
HRESULT SafeArrayCopy(SAFEARRAY* array, SAFEARRAY** copy);
unsigned SafeArrayGetDim(SAFEARRAY* array);
template<class Long> HRESULT SafeArrayGetLBound(SAFEARRAY* array, unsigned dimension, Long* bound)
{
  if (!array || !dimension || dimension > array->cDims) return DISP_E_BADINDEX;
  *bound = array->rgsabound[array->cDims - dimension].lLbound;
  return 0;
}
template<class Long> HRESULT SafeArrayGetUBound(SAFEARRAY* array, unsigned dimension, Long* bound)
{
  if (!array || !dimension || dimension > array->cDims) return DISP_E_BADINDEX;
  const auto& one = array->rgsabound[array->cDims - dimension];
  *bound = one.lLbound + (Long)one.cElements - 1;
  return 0;
}
void* SafeArrayElement(SAFEARRAY* array, const long* index);  // null outside of it
HRESULT SafeArrayTakeElement(SAFEARRAY* array, const long* index, void* value);
HRESULT SafeArrayGiveElement(SAFEARRAY* array, const long* index, void* value);
// The indexes are LONG in Windows, which some compilers have with 32 bits and some with 64.
template<class Long> HRESULT SafeArrayGetElement(SAFEARRAY* array, const Long* index, void* value)
{
  const long at[] = { (long)index[0], array && array->cDims > 1 ? (long)index[1] : 0 };
  return SafeArrayTakeElement(array, at, value);
}
template<class Long> HRESULT SafeArrayPutElement(SAFEARRAY* array, const Long* index, void* value)
{
  const long at[] = { (long)index[0], array && array->cDims > 1 ? (long)index[1] : 0 };
  return SafeArrayGiveElement(array, at, value);
}
template<class T> HRESULT SafeArrayAccessData(SAFEARRAY* array, T** data) { ++array->cLocks; *data = (T*)array->pvData; return 0; }
inline HRESULT SafeArrayUnaccessData(SAFEARRAY* array) { --array->cLocks; return 0; }

typedef struct tagVARIANT
{
  VARTYPE vt;
  unsigned short wReserved1, wReserved2, wReserved3;
  union
  {
    int64_t llVal; uint64_t ullVal; int32_t lVal; uint32_t ulVal; int intVal; unsigned uintVal; short iVal; unsigned short uiVal; signed char cVal;
    unsigned char bVal; float fltVal; double dblVal; VARIANT_BOOL boolVal; SCODE scode; CY cyVal; DATE date; BSTR bstrVal; IUnknown* punkVal;
    IDispatch* pdispVal; SAFEARRAY* parray; void* byref; tagVARIANT* pvarVal;
    struct { void* pvRecord; void* pRecInfo; } record;  // the size that a VARIANT has in Windows
  };
} VARIANT;
static_assert(sizeof(VARIANT) == 24 || sizeof(void*) != 8);
#ifndef V_VT
#define V_VT(value) ((value)->vt)
#define V_BSTR(value) ((value)->bstrVal)
#define V_ARRAY(value) ((value)->parray)
#define V_DISPATCH(value) ((value)->pdispVal)
#endif
inline void VariantInit(VARIANT* value) { *value = VARIANT(); }
HRESULT VariantClear(VARIANT* value);
HRESULT VariantCopy(VARIANT* to, const VARIANT* from);
/// Changes the type as Automation does for numbers, truth values, texts of numbers, and dates.
HRESULT VariantChangeType(VARIANT* to, const VARIANT* from, unsigned short flags, VARTYPE type);

/// Thrown by every call that fails. `Error()` is 0x800A0000 and Excel's number, as in 0x800A03EC for 1004.
class _com_error : public std::exception
{
public:
  _com_error(HRESULT error, std::u16string text = {});
  HRESULT Error() const { return _error; }
  class _bstr_t Description() const;
  const wchar_t* ErrorMessage() const { return reinterpret_cast<const wchar_t*>(_text.c_str()); }
  const char* what() const noexcept override { return _utf8.c_str(); }
private:
  HRESULT _error;
  std::u16string _text;
  std::string _utf8;
};
[[noreturn]] void _com_issue_error(HRESULT error);

namespace dnacalc
{
  std::string utf8(const char16_t* text, size_t length);
  std::u16string utf16(const char* text);
  inline void check(HRESULT status) { if (status < 0) _com_issue_error(status); }
}

class _bstr_t
{
public:
  _bstr_t() = default;
  _bstr_t(const wchar_t* text) { if (text) hold(SysAllocString(text)); }
  _bstr_t(const char* text)
  {
    if (!text) return;
    const auto wide = dnacalc::utf16(text);
    hold(SysAllocStringLen(reinterpret_cast<const wchar_t*>(wide.data()), (unsigned)wide.size()));
  }
  _bstr_t(BSTR text, bool copy) { if (text) hold(copy ? SysAllocStringLen(text, SysStringLen(text)) : text); }
  template<class Traits, class Allocator> _bstr_t(const std::basic_string<wchar_t, Traits, Allocator>& text)
  { hold(SysAllocStringLen(text.data(), (unsigned)text.size())); }
  _bstr_t(const std::string& text) : _bstr_t(text.c_str()) {}
  _bstr_t(const class _variant_t& value);

  operator const wchar_t*() const { return _text.get(); }
  operator wchar_t*() const { return _text.get(); }
  /// In UTF-8. Windows gives the characters of the computer's code page here.
  operator const char*() const
  {
    if (!_text) return nullptr;
    if (!_utf8) _utf8 = std::make_shared<std::string>(dnacalc::utf8(reinterpret_cast<const char16_t*>(_text.get()), length()));
    return _utf8->c_str();
  }
  unsigned length() const { return SysStringLen(_text.get()); }
  bool operator!() const { return !_text; }
  BSTR GetBSTR() const { return _text.get(); }
  BSTR copy(bool = true) const { return _text ? SysAllocStringLen(_text.get(), length()) : nullptr; }
  _bstr_t& operator+=(const _bstr_t& other)
  {
    const auto mine = length(), more = other.length();
    BSTR both = SysAllocStringLen(nullptr, mine + more);
    if (mine) memcpy(both, _text.get(), mine * sizeof(wchar_t));
    if (more) memcpy(both + mine, other._text.get(), more * sizeof(wchar_t));
    hold(both);
    return *this;
  }
  _bstr_t operator+(const _bstr_t& other) const { auto both = *this; return both += other; }
  bool operator==(const _bstr_t& other) const
  { return length() == other.length() && (!length() || !memcmp(_text.get(), other._text.get(), length() * sizeof(wchar_t))); }
  bool operator!=(const _bstr_t& other) const { return !(*this == other); }
  friend _bstr_t operator+(const wchar_t* text, const _bstr_t& other) { return _bstr_t(text) + other; }
  friend _bstr_t operator+(const char* text, const _bstr_t& other) { return _bstr_t(text) + other; }
  // Without these, a text of the source could be compared as a pointer.
  bool operator==(const wchar_t* text) const { return *this == _bstr_t(text); }
  bool operator!=(const wchar_t* text) const { return *this != _bstr_t(text); }
  bool operator==(const char* text) const { return *this == _bstr_t(text); }
  bool operator!=(const char* text) const { return *this != _bstr_t(text); }

private:
  void hold(BSTR text) { _text.reset(text, SysFreeString); _utf8.reset(); }
  std::shared_ptr<wchar_t> _text;
  mutable std::shared_ptr<std::string> _utf8;
};
inline _bstr_t _com_error::Description() const { return _bstr_t(ErrorMessage()); }

template<class I> class _com_ptr_t;

class _variant_t : public tagVARIANT
{
public:
  _variant_t() : tagVARIANT() {}
  _variant_t(const VARIANT& other) : tagVARIANT() { dnacalc::check(VariantCopy(this, &other)); }
  _variant_t(const _variant_t& other) : _variant_t(static_cast<const VARIANT&>(other)) {}
  _variant_t(_variant_t&& other) noexcept : tagVARIANT(other) { VariantInit(&other); }
  _variant_t(const VARIANT& other, bool copy) : tagVARIANT() { if (copy) dnacalc::check(VariantCopy(this, &other)); else static_cast<VARIANT&>(*this) = other; }
  _variant_t(bool value) : tagVARIANT() { vt = VT_BOOL; boolVal = value ? VARIANT_TRUE : VARIANT_FALSE; }
  _variant_t(short value) : tagVARIANT() { vt = VT_I2; iVal = value; }
  _variant_t(float value) : tagVARIANT() { vt = VT_R4; fltVal = value; }
  _variant_t(double value, VARTYPE type = VT_R8) : tagVARIANT() { vt = type; dblVal = value; }
  _variant_t(CY value) : tagVARIANT() { vt = VT_CY; cyVal = value; }
  /// Whole numbers that VT_I4 can't hold become numbers with a point, which is how Excel keeps them.
  template<class T, std::enable_if_t<(std::is_integral_v<T> && !std::is_same_v<T, wchar_t>) || std::is_enum_v<T>, int> = 0>
  _variant_t(T value) : tagVARIANT()
  {
    vt = VT_I4;
    lVal = (int32_t)value;
    if ((double)lVal != (double)value) { vt = VT_R8; dblVal = (double)value; }
  }
  /// `_variant_t(DISP_E_PARAMNOTFOUND, VT_ERROR)`, and VARIANT_BOOLs with VT_BOOL.
  _variant_t(int value, VARTYPE type) : tagVARIANT() { vt = type; if (type == VT_BOOL) boolVal = (VARIANT_BOOL)value; else if (type == VT_I2) iVal = (short)value; else lVal = value; }
  _variant_t(long value, VARTYPE type) : _variant_t((int)value, type) {}
  _variant_t(const wchar_t* text) : _variant_t(_bstr_t(text)) {}
  _variant_t(const char* text) : _variant_t(_bstr_t(text)) {}
  _variant_t(const _bstr_t& text) : tagVARIANT() { vt = VT_BSTR; bstrVal = text.copy(); }
  template<class Traits, class Allocator> _variant_t(const std::basic_string<wchar_t, Traits, Allocator>& text) : _variant_t(_bstr_t(text)) {}
  _variant_t(const std::string& text) : _variant_t(_bstr_t(text)) {}
  _variant_t(IDispatch* object, bool addRef = true) : tagVARIANT() { vt = VT_DISPATCH; pdispVal = object; if (object && addRef) object->AddRef(); }
  template<class I> _variant_t(const _com_ptr_t<I>& object) : _variant_t(static_cast<IDispatch*>(object.GetInterfacePtr())) {}
  ~_variant_t() { VariantClear(this); }

  _variant_t& operator=(const _variant_t& other) { if (this != &other) dnacalc::check(VariantCopy(this, &other)); return *this; }
  _variant_t& operator=(_variant_t&& other) noexcept { std::swap(static_cast<VARIANT&>(*this), static_cast<VARIANT&>(other)); return *this; }

  template<class T, std::enable_if_t<std::is_arithmetic_v<T> && !std::is_same_v<T, wchar_t>, int> = 0> operator T() const
  {
    _variant_t changed;
    if constexpr (std::is_same_v<T, bool>) { dnacalc::check(VariantChangeType(&changed, this, 0, VT_BOOL)); return changed.boolVal != 0; }
    else if constexpr (std::is_floating_point_v<T>) { dnacalc::check(VariantChangeType(&changed, this, 0, VT_R8)); return (T)changed.dblVal; }
    else { dnacalc::check(VariantChangeType(&changed, this, 0, VT_I8)); return (T)changed.llVal; }
  }
  void ChangeType(VARTYPE type, const _variant_t* from = nullptr)
  {
    _variant_t changed;
    dnacalc::check(VariantChangeType(&changed, from ? from : this, 0, type));
    *this = std::move(changed);
  }
  void Clear() { VariantClear(this); }
  void Attach(VARIANT& other) { VariantClear(this); static_cast<VARIANT&>(*this) = other; VariantInit(&other); }
  VARIANT Detach() { VARIANT own = *this; VariantInit(this); return own; }
};
inline _bstr_t::_bstr_t(const _variant_t& value)
{
  _variant_t changed;
  dnacalc::check(VariantChangeType(&changed, &value, 0, VT_BSTR));
  hold(std::exchange(changed.bstrVal, nullptr));
}
/// An argument that is left out.
inline const _variant_t vtMissing((int)DISP_E_PARAMNOTFOUND, VT_ERROR);

namespace dnacalc
{
  /// One call: `how` is `get`, `put` or `call`.
  _variant_t ask(const IUnknown* target, const wchar_t* member, const wchar_t* how, const _variant_t* arguments, size_t count);
  /// Whether an object of class `kind` is one of `wanted`: _Workbook is the interface of Workbook.
  bool is(const IUnknown* object, const wchar_t* wanted);
  /// Tells the host of the objects that nobody holds any more. Each call does.
  void release();
  template<class I> const wchar_t* name() { return I::DnaCalcName(); }
  template<> inline const wchar_t* name<IDispatch>() { return L""; }
  template<> inline const wchar_t* name<IUnknown>() { return L""; }
  /// What a `raw_` function does with the call it stands for: the status in the place of an exception.
  template<class Call> HRESULT status(Call&& call)
  {
    try { call(); return 0; }
    catch (const _com_error& error) { return error.Error(); }
  }
}

/// A pointer that counts, `Excel::RangePtr`. Made from another class's pointer it is null when the object isn't of its class.
template<class I> class _com_ptr_t
{
public:
  typedef I Interface;
  _com_ptr_t() = default;
  _com_ptr_t(std::nullptr_t) {}
  _com_ptr_t(I* object, bool addRef = true) : _object(object) { if (_object && addRef) _object->AddRef(); }
  _com_ptr_t(const _com_ptr_t& other) : _com_ptr_t(other._object) {}
  _com_ptr_t(_com_ptr_t&& other) noexcept : _object(std::exchange(other._object, nullptr)) {}
  template<class Other, std::enable_if_t<!std::is_same_v<Other, I>, int> = 0> _com_ptr_t(const _com_ptr_t<Other>& other) : _com_ptr_t(as(other.GetInterfacePtr())) {}
  _com_ptr_t(const _variant_t& value)
  {
    if (value.vt == VT_DISPATCH || value.vt == VT_UNKNOWN) *this = _com_ptr_t(as(value.punkVal));
    else if (value.vt != VT_EMPTY && value.vt != VT_NULL) _com_issue_error(DISP_E_TYPEMISMATCH);
  }
  ~_com_ptr_t() { if (_object) _object->Release(); }
  _com_ptr_t& operator=(_com_ptr_t other) noexcept { std::swap(_object, other._object); return *this; }

  I* operator->() const { return there(); }
  I& operator*() const { return *there(); }
  operator I*() const { return _object; }
  I* GetInterfacePtr() const { return _object; }
  I* Detach() { return std::exchange(_object, nullptr); }
  void Attach(I* object, bool addRef = false) { *this = _com_ptr_t(object, addRef); }
  void Release() { *this = _com_ptr_t(); }
  explicit operator bool() const { return _object != nullptr; }
  bool operator!() const { return !_object; }
  bool operator==(std::nullptr_t) const { return !_object; }
  bool operator!=(std::nullptr_t) const { return _object; }

private:
  static I* as(IUnknown* object) { return object && dnacalc::is(object, dnacalc::name<I>()) ? static_cast<I*>(object) : nullptr; }
  I* there() const { if (!_object) _com_issue_error((HRESULT)0x80004003); return _object; }
  I* _object = nullptr;
};
typedef _com_ptr_t<IDispatch> IDispatchPtr;
typedef _com_ptr_t<IUnknown> IUnknownPtr;

namespace dnacalc
{
  /// A member's answer in the type that Excel's type library gives it.
  template<class T> struct Answer
  {
    static T of(_variant_t&& value) { return (T)(long)value; }  // numbers and enumerations
  };
  template<> struct Answer<_variant_t> { static _variant_t of(_variant_t&& value) { return std::move(value); } };
  template<> struct Answer<_bstr_t> { static _bstr_t of(_variant_t&& value) { return value.vt == VT_EMPTY ? _bstr_t() : _bstr_t(value); } };
  template<> struct Answer<double> { static double of(_variant_t&& value) { return value; } };
  template<> struct Answer<float> { static float of(_variant_t&& value) { return value; } };
  template<> struct Answer<bool> { static bool of(_variant_t&& value) { return value; } };
  template<class I> struct Answer<_com_ptr_t<I>> { static _com_ptr_t<I> of(_variant_t&& value) { return value; } };
  template<> struct Answer<void> { static void of(_variant_t&&) {} };

  /// A truth value, which is a short in Automation and has to be told from a number.
  inline _variant_t truth(VARIANT_BOOL value) { return _variant_t(value != 0); }
  inline _variant_t day(DATE value) { return _variant_t(value, VT_DATE); }

  template<class T> T ask(const IUnknown* target, const wchar_t* member, const wchar_t* how, std::initializer_list<_variant_t> arguments)
  { return Answer<T>::of(ask(target, member, how, arguments.begin(), arguments.size())); }
}
