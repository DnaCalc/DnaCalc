// What excel_com.h declares: its values, and the call to the host through xlDnaObject. Compile it into the add-in, or let
// xlOil's library for Linux bring it.
#include "excel_com.h"
#include "xlcall.h"
#include <charconv>
#include <cmath>
#include <cstdlib>
#include <deque>
#include <mutex>
#include <vector>

#ifndef DNACALC_EXCEL12V
#define DNACALC_EXCEL12V Excel12v
#endif

using std::u16string;
using std::u16string_view;

// Texts

std::string dnacalc::utf8(const char16_t* text, size_t length)
{
  std::string out;
  for (size_t at = 0; at < length; ++at)
  {
    uint32_t c = text[at];
    if (c >= 0xD800 && c < 0xDC00 && at + 1 < length && text[at + 1] >= 0xDC00 && text[at + 1] < 0xE000)
      c = 0x10000 + ((c - 0xD800) << 10) + (text[++at] - 0xDC00);
    if (c < 0x80) out += (char)c;
    else if (c < 0x800) { out += (char)(0xC0 | c >> 6); out += (char)(0x80 | (c & 63)); }
    else if (c < 0x10000) { out += (char)(0xE0 | c >> 12); out += (char)(0x80 | (c >> 6 & 63)); out += (char)(0x80 | (c & 63)); }
    else { out += (char)(0xF0 | c >> 18); out += (char)(0x80 | (c >> 12 & 63)); out += (char)(0x80 | (c >> 6 & 63)); out += (char)(0x80 | (c & 63)); }
  }
  return out;
}

u16string dnacalc::utf16(const char* text)
{
  u16string out;
  for (auto at = (const unsigned char*)text; *at;)
  {
    const int more = *at < 0x80 ? 0 : *at >= 0xF0 ? 3 : *at >= 0xE0 ? 2 : *at >= 0xC0 ? 1 : -1;
    uint32_t c = more < 0 ? 0xFFFD : more == 0 ? *at : *at & (0x3F >> more);
    ++at;
    for (int i = 0; i < more; ++i)
      if ((*at & 0xC0) == 0x80) c = c << 6 | (*at++ & 63);
      else { c = 0xFFFD; break; }
    if (c < 0x10000) out += (char16_t)c;
    else { out += (char16_t)(0xD800 + ((c - 0x10000) >> 10)); out += (char16_t)(0xDC00 + ((c - 0x10000) & 0x3FF)); }
  }
  return out;
}

BSTR SysAllocStringLen(const wchar_t* text, unsigned length)
{
  auto* block = (char*)malloc(8 + (size_t(length) + 1) * sizeof(wchar_t));
  if (!block) return nullptr;
  *(uint32_t*)(block + 4) = length * sizeof(wchar_t);
  auto* made = (wchar_t*)(block + 8);
  if (text) memcpy(made, text, length * sizeof(wchar_t));
  made[length] = 0;
  return made;
}
BSTR SysAllocString(const wchar_t* text)
{
  return text ? SysAllocStringLen(text, (unsigned)std::char_traits<char16_t>::length((const char16_t*)text)) : nullptr;
}
unsigned SysStringLen(BSTR text) { return text ? *(uint32_t*)((char*)text - 4) / sizeof(wchar_t) : 0; }
void SysFreeString(BSTR text) { if (text) free((char*)text - 8); }

// Arrays

namespace
{
  unsigned sizeOf(VARTYPE type)
  {
    switch (type)
    {
    case VT_I2: case VT_BOOL: return 2;
    case VT_I4: case VT_R4: case VT_ERROR: case VT_INT: return 4;
    case VT_R8: case VT_DATE: case VT_CY: case VT_BSTR: case VT_DISPATCH: return 8;
    case VT_VARIANT: return sizeof(VARIANT);
    default: return 0;
    }
  }
  size_t countOf(const SAFEARRAY* array) { return size_t(array->rgsabound[0].cElements) * (array->cDims > 1 ? array->rgsabound[1].cElements : 1); }

  void clearElement(VARTYPE type, void* element)
  {
    if (type == VT_BSTR) SysFreeString(*(BSTR*)element);
    else if (type == VT_DISPATCH) { if (auto object = *(IDispatch**)element) object->Release(); }
    else if (type == VT_VARIANT) VariantClear((VARIANT*)element);
  }
  HRESULT copyElement(VARTYPE type, void* to, const void* from)
  {
    if (type == VT_BSTR) { const auto text = *(BSTR*)from; *(BSTR*)to = text ? SysAllocStringLen(text, SysStringLen(text)) : nullptr; }
    else if (type == VT_VARIANT) { VariantInit((VARIANT*)to); return VariantCopy((VARIANT*)to, (const VARIANT*)from); }
    else { memcpy(to, from, sizeOf(type)); if (type == VT_DISPATCH) if (auto object = *(IDispatch**)to) object->AddRef(); }
    return 0;
  }
}

SAFEARRAY* SafeArrayCreate(VARTYPE type, unsigned dimensions, SAFEARRAYBOUND* bounds)
{
  if (!dimensions || dimensions > 2 || !sizeOf(type)) return nullptr;
  auto array = new SAFEARRAY{};
  array->cDims = (unsigned short)dimensions;
  array->cbElements = sizeOf(type);
  array->type = type;
  for (unsigned at = 0; at < dimensions; ++at) array->rgsabound[dimensions - 1 - at] = bounds[at];
  array->pvData = calloc(countOf(array) + 1, array->cbElements);
  if (!array->pvData) { delete array; return nullptr; }
  return array;
}
SAFEARRAY* SafeArrayCreateVector(VARTYPE type, int32_t lower, uint32_t count)
{
  SAFEARRAYBOUND bound{ count, lower };
  return SafeArrayCreate(type, 1, &bound);
}
HRESULT SafeArrayDestroy(SAFEARRAY* array)
{
  if (!array) return 0;
  for (size_t at = 0, count = countOf(array); at < count; ++at) clearElement(array->type, (char*)array->pvData + at * array->cbElements);
  free(array->pvData);
  delete array;
  return 0;
}
HRESULT SafeArrayCopy(SAFEARRAY* array, SAFEARRAY** copy)
{
  *copy = nullptr;
  if (!array) return 0;
  SAFEARRAYBOUND bounds[2] = { array->rgsabound[array->cDims - 1], array->rgsabound[0] };
  auto made = SafeArrayCreate(array->type, array->cDims, bounds);
  if (!made) return (HRESULT)0x8007000E;
  for (size_t at = 0, count = countOf(array), size = array->cbElements; at < count; ++at)
    copyElement(array->type, (char*)made->pvData + at * size, (char*)array->pvData + at * size);
  *copy = made;
  return 0;
}
unsigned SafeArrayGetDim(SAFEARRAY* array) { return array ? array->cDims : 0; }
void* SafeArrayElement(SAFEARRAY* array, const long* index)
{
  if (!array) return nullptr;
  size_t place = 0, step = 1;
  for (unsigned at = 0; at < array->cDims; ++at)
  {
    const auto& bound = array->rgsabound[array->cDims - 1 - at];
    if (index[at] < bound.lLbound || index[at] - (long)bound.lLbound >= (long)bound.cElements) return nullptr;
    place += step * (index[at] - bound.lLbound);
    step *= bound.cElements;
  }
  return (char*)array->pvData + place * array->cbElements;
}
HRESULT SafeArrayTakeElement(SAFEARRAY* array, const long* index, void* value)
{
  const auto element = SafeArrayElement(array, index);
  return element ? copyElement(array->type, value, element) : DISP_E_BADINDEX;
}
HRESULT SafeArrayGiveElement(SAFEARRAY* array, const long* index, void* value)
{
  const auto element = SafeArrayElement(array, index);
  if (!element) return DISP_E_BADINDEX;
  // As in Windows, a text or an object is given as itself and not by its address.
  const void* from = array->type == VT_BSTR || array->type == VT_DISPATCH ? (const void*)&value : value;
  alignas(8) char copied[sizeof(VARIANT)];
  const auto status = copyElement(array->type, copied, from);
  if (status < 0) return status;
  clearElement(array->type, element);
  memcpy(element, copied, array->cbElements);
  return 0;
}

// Variants

HRESULT VariantClear(VARIANT* value)
{
  if (value->vt & VT_ARRAY) SafeArrayDestroy(value->parray);
  else if (value->vt == VT_BSTR) SysFreeString(value->bstrVal);
  else if ((value->vt == VT_DISPATCH || value->vt == VT_UNKNOWN) && value->punkVal) value->punkVal->Release();
  VariantInit(value);
  return 0;
}
HRESULT VariantCopy(VARIANT* to, const VARIANT* from)
{
  VARIANT copied = *from;
  if (from->vt & VT_BYREF) return DISP_E_TYPEMISMATCH;
  if (from->vt & VT_ARRAY) { if (const auto status = SafeArrayCopy(from->parray, &copied.parray); status < 0) return status; }
  else if (from->vt == VT_BSTR) { if (from->bstrVal) copied.bstrVal = SysAllocStringLen(from->bstrVal, SysStringLen(from->bstrVal)); }
  else if ((from->vt == VT_DISPATCH || from->vt == VT_UNKNOWN) && from->punkVal) from->punkVal->AddRef();
  VariantClear(to);
  *to = copied;
  return 0;
}

namespace
{
  bool numberIn(const VARIANT& value, double& number)
  {
    switch (value.vt)
    {
    case VT_EMPTY: number = 0; return true;
    case VT_I2: number = value.iVal; return true;
    case VT_I4: case VT_INT: number = value.lVal; return true;
    case VT_R4: number = value.fltVal; return true;
    case VT_R8: case VT_DATE: number = value.dblVal; return true;
    case VT_CY: number = (double)value.cyVal.int64 / 10000; return true;
    case VT_BOOL: number = value.boolVal ? -1 : 0; return true;
    case VT_I1: number = value.cVal; return true;
    case VT_UI1: number = value.bVal; return true;
    case VT_UI2: number = value.uiVal; return true;
    case VT_UI4: case VT_UINT: number = value.ulVal; return true;
    case VT_I8: number = (double)value.llVal; return true;
    case VT_UI8: number = (double)value.ullVal; return true;
    case VT_BSTR:
    {
      // Plain numbers alone. Windows also reads those of the person's region.
      auto text = dnacalc::utf8((const char16_t*)value.bstrVal, SysStringLen(value.bstrVal));
      const auto first = text.find_first_not_of(' '), last = text.find_last_not_of(' ');
      if (first == std::string::npos) return false;
      text = text.substr(first, last - first + 1);
      const char* from = text.data() + (text[0] == '+' && text.size() > 1 && text[1] != '-');
      const auto [end, wrong] = std::from_chars(from, text.data() + text.size(), number);
      return wrong == std::errc() && end == text.data() + text.size() && std::isfinite(number);
    }
    default: return false;
    }
  }
  std::string shortest(double number, int digits)
  {
    char text[40];
    const auto [end, _] = std::to_chars(text, text + sizeof text, number, std::chars_format::general, digits);
    return { text, end };
  }
}

HRESULT VariantChangeType(VARIANT* to, const VARIANT* from, unsigned short, VARTYPE type)
{
  if (from->vt == type) return VariantCopy(to, from);
  VARIANT changed{};
  changed.vt = type;
  if (type == VT_BSTR)
  {
    std::string text;
    double number;
    if (from->vt == VT_BOOL) text = from->boolVal ? "True" : "False";
    else if (from->vt == VT_EMPTY) {}
    // A date's text depends on the region, which only the host knows: ask for the cell's Text.
    else if (from->vt == VT_DATE || !numberIn(*from, number)) return DISP_E_TYPEMISMATCH;
    else text = shortest(number, from->vt == VT_R4 ? 7 : 15);
    changed.bstrVal = _bstr_t(text.c_str()).copy();
    VariantClear(to);
    *to = changed;
    return 0;
  }
  double number;
  if (type == VT_BOOL && from->vt == VT_BSTR)
  {
    const auto text = dnacalc::utf8((const char16_t*)from->bstrVal, SysStringLen(from->bstrVal));
    const auto same = [&](const char* word) { return !strcasecmp(text.c_str(), word); };
    if (same("true") || same("false")) number = same("true");
    else if (!numberIn(*from, number)) return DISP_E_TYPEMISMATCH;
  }
  else if (!numberIn(*from, number)) return DISP_E_TYPEMISMATCH;
  // Automation rounds halves to the even number.
  const double whole = std::nearbyint(number);
  const auto fits = [&](double least, double most) { return whole >= least && whole <= most; };
  switch (type)
  {
  case VT_BOOL: changed.boolVal = number != 0 ? VARIANT_TRUE : VARIANT_FALSE; break;
  case VT_R8: case VT_DATE: changed.dblVal = number; break;
  case VT_R4: changed.fltVal = (float)number; break;
  case VT_I2: if (!fits(-32768, 32767)) return (HRESULT)0x8002000A; changed.iVal = (short)whole; break;
  case VT_I4: case VT_INT: if (!fits(-2147483648.0, 2147483647)) return (HRESULT)0x8002000A; changed.lVal = (int32_t)whole; break;
  case VT_I8: if (!fits(-9.2233720368547e18, 9.2233720368547e18)) return (HRESULT)0x8002000A; changed.llVal = (int64_t)whole; break;
  case VT_CY: if (!fits(-9.2233720368547e14, 9.2233720368547e14)) return (HRESULT)0x8002000A; changed.cyVal.int64 = (int64_t)std::nearbyint(number * 10000); break;
  default: return DISP_E_TYPEMISMATCH;
  }
  VariantClear(to);
  *to = changed;
  return 0;
}

// Errors

_com_error::_com_error(HRESULT error, u16string text) : _error(error), _text(std::move(text))
{
  if (_text.empty())
  {
    const char* known = error == DISP_E_TYPEMISMATCH ? "Type mismatch." : error == DISP_E_BADINDEX ? "Invalid index."
      : error == (HRESULT)0x8002000A ? "Out of present range." : error == (HRESULT)0x80004003 ? "Invalid pointer" : nullptr;
    char number[32];
    snprintf(number, sizeof number, "Error 0x%08X", (unsigned)error);
    _text = dnacalc::utf16(known ? known : number);
  }
  _utf8 = dnacalc::utf8(_text.data(), _text.size());
}
void _com_issue_error(HRESULT error) { throw _com_error(error); }

// Calls

namespace
{
  // An object can be given up on any thread and outside a command. The host hears of it with the next call.
  std::mutex& theLock = *new std::mutex();
  std::vector<double>& theUnused = *new std::vector<double>();

  /// Operands and the texts that they point to.
  struct Operands
  {
    std::deque<std::vector<XCHAR>> texts;
    std::deque<std::vector<XLOPER12>> arrays;
    std::deque<XLOPER12> values;

    static XLOPER12 number(double value) { XLOPER12 cell{}; cell.xltype = xltypeNum; cell.val.num = value; return cell; }
    static XLOPER12 nothing() { XLOPER12 cell{}; cell.xltype = xltypeNil; return cell; }
    XLOPER12 text(u16string_view from)
    {
      if (from.size() > 32767) throw _com_error((HRESULT)0x800A03EC, u"A text for Excel has no more than 32,767 characters");
      auto& held = texts.emplace_back(from.size() + 1);
      held[0] = (XCHAR)from.size();
      memcpy(held.data() + 1, from.data(), from.size() * sizeof(XCHAR));
      XLOPER12 cell{};
      cell.xltype = xltypeStr;
      cell.val.str = held.data();
      return cell;
    }

    /// One value and its letter in xlDnaObject's table.
    XLOPER12 simple(const VARIANT& value, char16_t& letter)
    {
      letter = u'v';
      double plain;
      switch (value.vt)
      {
      case VT_EMPTY: letter = u'n'; return nothing();
      case VT_NULL: letter = u'l'; return nothing();
      case VT_BOOL: { XLOPER12 cell{}; cell.xltype = xltypeBool; cell.val.xbool = value.boolVal != 0; return cell; }
      case VT_BSTR: return text({ (const char16_t*)value.bstrVal, SysStringLen(value.bstrVal) });
      case VT_DATE: letter = u'd'; return number(value.dblVal);
      case VT_CY:
        letter = u'c';                      // in ten-thousandths, as a text
        return text(dnacalc::utf16(std::to_string(value.cyVal.int64).c_str()));
      case VT_ERROR:
        if (value.scode == DISP_E_PARAMNOTFOUND) { letter = u'm'; return nothing(); }
        // CVErr: 0x800A0000 and 2042 for #N/A.
        if ((value.scode & 0xFFFF0000) == 0x800A0000 && (value.scode & 0xFFFF) >= 2000 && (value.scode & 0xFFFF) < 2100)
        {
          XLOPER12 cell{};
          cell.xltype = xltypeErr;
          cell.val.err = (value.scode & 0xFFFF) - 2000;
          return cell;
        }
        letter = u'e';
        return number(value.scode);
      case VT_I2: case VT_I4: case VT_INT: case VT_I1: case VT_UI1: case VT_UI2:
        letter = u'i';
        [[fallthrough]];
      default:
        if (!numberIn(value, plain)) throw _com_error(DISP_E_TYPEMISMATCH);
        return number(plain);
      }
    }

    XLOPER12 array(SAFEARRAY* given, u16string& type)
    {
      if (!given) throw _com_error(DISP_E_TYPEMISMATCH);
      const bool vector = given->cDims == 1;
      const auto& first = given->rgsabound[given->cDims - 1];
      const auto rows = vector ? 1 : first.cElements, columns = vector ? first.cElements : given->rgsabound[0].cElements;
      if (!rows || !columns) throw _com_error((HRESULT)0x800A03EC, u"An array without elements");
      const auto lower = [](int bound) { return dnacalc::utf16(std::to_string(bound).c_str()); };
      type = vector ? u"r" + lower(first.lLbound) : u"a" + lower(first.lLbound) + u"," + lower(given->rgsabound[0].lLbound);
      auto& cells = arrays.emplace_back();
      cells.reserve((size_t)rows * columns);
      u16string letters;
      char16_t last = 0;
      size_t times = 0;
      const auto packed = [&] { if (times) letters += last; if (times > 1) letters += dnacalc::utf16(std::to_string(times).c_str()); };
      bool plain = true;
      for (uint32_t row = 0; row < rows; ++row)
        for (uint32_t column = 0; column < columns; ++column)
        {
          const auto place = (char*)given->pvData + (vector ? column : row + (size_t)column * rows) * given->cbElements;
          VARIANT one{};
          if (given->type == VT_VARIANT) one = *(VARIANT*)place;
          else { one.vt = given->type; memcpy(&one.llVal, place, given->cbElements); }
          char16_t letter;
          cells.push_back(simple(one, letter));
          if (letter == u'i' || letter == u'n') letter = u'v';  // what a cell with a number or nothing is anyway
          plain = plain && letter == u'v';
          if (letter != last) { packed(); last = letter; times = 0; }
          ++times;
        }
      packed();
      if (!plain) type += u":" + letters;
      XLOPER12 value{};
      value.xltype = xltypeMulti;
      value.val.array.lparray = cells.data();
      value.val.array.rows = (RW)rows;
      value.val.array.columns = (COL)columns;
      return value;
    }

    void add(const XLOPER12& value) { values.push_back(value); }
    int call(XLOPER12& answer)
    {
      std::vector<XLOPER12*> pointers;
      for (auto& value : values) pointers.push_back(&value);
      return DNACALC_EXCEL12V(xlDnaObject, &answer, (int)pointers.size(), pointers.data());
    }
  };

  /// The host's answer, given back to it at the end.
  struct Reply
  {
    XLOPER12 table{};
    ~Reply() { if (table.xltype & ~0xFFF) { XLOPER12* one = &table; DNACALC_EXCEL12V(xlFree, nullptr, 1, &one); } }
    const XLOPER12& cell(int row, int column) const { return table.val.array.lparray[(size_t)row * table.val.array.columns + column]; }
  };

  u16string_view textIn(const XLOPER12& cell)
  {
    return (cell.xltype & 0xFFF) == xltypeStr ? u16string_view((const char16_t*)cell.val.str + 1, (uint16_t)cell.val.str[0]) : u16string_view();
  }
  double numberIn(const XLOPER12& cell)
  {
    const auto type = cell.xltype & 0xFFF;
    return type == xltypeNum ? cell.val.num : type == xltypeInt ? cell.val.w : 0;
  }

  /// A cell of the answer, as its letter says.
  VARIANT valueOf(char16_t letter, const XLOPER12& cell)
  {
    VARIANT value{};
    switch (letter)
    {
    case u'l': value.vt = VT_NULL; return value;
    case u'm': value.vt = VT_ERROR; value.scode = DISP_E_PARAMNOTFOUND; return value;
    case u'e': value.vt = VT_ERROR; value.scode = (SCODE)numberIn(cell); return value;
    case u'i': value.vt = VT_I4; value.lVal = (int32_t)numberIn(cell); return value;
    case u'd': value.vt = VT_DATE; value.dblVal = numberIn(cell); return value;
    case u'c':
    {
      const auto text = textIn(cell);
      value.vt = VT_CY;
      const auto digits = dnacalc::utf8(text.data(), text.size());
      value.cyVal.int64 = strtoll(digits.c_str(), nullptr, 10);  // in ten-thousandths
      return value;
    }
    }
    switch (cell.xltype & 0xFFF)
    {
    case xltypeNum: value.vt = VT_R8; value.dblVal = cell.val.num; break;
    case xltypeInt: value.vt = VT_R8; value.dblVal = cell.val.w; break;
    case xltypeBool: value.vt = VT_BOOL; value.boolVal = cell.val.xbool ? VARIANT_TRUE : VARIANT_FALSE; break;
    case xltypeStr: { const auto text = textIn(cell); value.vt = VT_BSTR; value.bstrVal = SysAllocStringLen((const wchar_t*)text.data(), (unsigned)text.size()); break; }
    case xltypeErr: value.vt = VT_ERROR; value.scode = (SCODE)(0x800A0000 | (2000 + cell.val.err)); break;
    default: break;
    }
    return value;
  }

  int whole(u16string_view text, size_t& at)
  {
    const bool negative = at < text.size() && text[at] == u'-';
    at += negative;
    int value = 0;
    while (at < text.size() && text[at] >= u'0' && text[at] <= u'9') value = value * 10 + (text[at++] - u'0');
    return negative ? -value : value;
  }
}

void dnacalc::release()
{
  std::vector<double> unused;
  { std::lock_guard lock(theLock); unused.swap(theUnused); }
  while (!unused.empty())
  {
    // A call takes no more than 255 operands.
    Operands operands;
    operands.add(Operands::number(0));
    for (const auto word : { u"", u"release", u"" }) operands.add(operands.text(word));
    while (!unused.empty() && operands.values.size() < 250) { operands.add(Operands::number(unused.back())); unused.pop_back(); }
    Reply reply;
    if (operands.call(reply.table) == xlretSuccess) continue;
    // Not a moment for calls: the next one takes them again.
    std::lock_guard lock(theLock);
    for (size_t at = 4; at < operands.values.size(); ++at) theUnused.push_back(operands.values[at].val.num);
    theUnused.insert(theUnused.end(), unused.begin(), unused.end());
    return;
  }
}

unsigned IUnknown::Release()
{
  const unsigned left = --refs;
  if (left) return left;
  if (number > 0) { std::lock_guard lock(theLock); theUnused.push_back(number); }
  delete this;
  return 0;
}

IUnknown* DnaCalcApplicationObject()
{
  auto application = new IDispatch();
  application->kind = u"Application";
  return application;
}

bool dnacalc::is(const IUnknown* object, const wchar_t* wanted)
{
  const auto plain = [](u16string_view name) { while (!name.empty() && name[0] == u'_') name.remove_prefix(1); return name; };
  const auto name = plain((const char16_t*)wanted);
  return name.empty() || name == plain(object->kind);
}

_variant_t dnacalc::ask(const IUnknown* target, const wchar_t* member, const wchar_t* how, const _variant_t* arguments, size_t count)
{
  release();
  Operands operands;
  // Arguments left out at the end are not given. Before the value that a property gets they are.
  const bool put = how[0] == L'p';
  while (!put && count && arguments[count - 1].vt == VT_ERROR && arguments[count - 1].scode == DISP_E_PARAMNOTFOUND) --count;
  operands.add(Operands::number(target->number));
  operands.add(operands.text((const char16_t*)member));
  operands.add(operands.text((const char16_t*)how));
  operands.add(Operands::nothing());                    // the types, below
  u16string types;
  for (size_t at = 0; at < count; ++at)
  {
    const auto& one = arguments[at];
    if (at) types += u' ';
    u16string type;
    if (one.vt & VT_ARRAY) operands.add(operands.array(one.parray, type));
    else if (one.vt == VT_DISPATCH || one.vt == VT_UNKNOWN)
    {
      type = one.punkVal ? u"o" : u"m";
      operands.add(one.punkVal ? Operands::number(one.punkVal->number) : Operands::nothing());
    }
    else
    {
      char16_t letter;
      operands.add(operands.simple(one, letter));
      type = letter;
    }
    types += type;
  }
  operands.values[3] = operands.text(types);

  Reply reply;
  const auto status = operands.call(reply.table);
  if (status != xlretSuccess || (reply.table.xltype & 0xFFF) != xltypeMulti)
    throw _com_error((HRESULT)0x8001010A, u"Excel's objects answer while a command or a worksheet function runs, not on another thread or in a thread-safe function");
  const auto kind = textIn(reply.cell(0, 0));
  _variant_t answer;
  if (kind.empty()) return answer;
  if (kind[0] == u'x')
  {
    const auto number = (int64_t)numberIn(reply.cell(0, 1));
    throw _com_error(number > 0 && number < 65536 ? (HRESULT)(0x800A0000 | number) : (HRESULT)number, u16string(textIn(reply.cell(1, 1))));
  }
  if (kind[0] == u'o')
  {
    auto object = new IDispatch();
    object->number = numberIn(reply.cell(0, 1));
    object->kind = kind.substr(2);
    return _variant_t(object, false);
  }
  const bool vector = kind[0] == u'r';
  if (!vector && kind[0] != u'a')
  {
    static_cast<VARIANT&>(answer) = valueOf(kind[0], reply.cell(0, 1));
    return answer;
  }
  size_t at = 1;
  int lower[2] = { whole(kind, at), 0 };
  if (!vector) lower[1] = whole(kind, ++at);
  ++at;                                                 // the colon
  const bool empty = reply.table.val.array.rows < 2;
  const auto rows = empty ? 0u : (uint32_t)reply.table.val.array.rows - 1, columns = empty ? 0u : (uint32_t)reply.table.val.array.columns;
  SAFEARRAYBOUND bounds[2] = { { vector ? rows * columns : rows, lower[0] }, { columns, lower[1] } };
  auto made = SafeArrayCreate(VT_VARIANT, vector ? 1 : 2, bounds);
  if (!made) throw _com_error((HRESULT)0x8007000E);
  answer.vt = VT_ARRAY | VT_VARIANT;
  answer.parray = made;
  char16_t letter = u'v';
  int times = 0;
  for (uint32_t row = 0; row < rows; ++row)
    for (uint32_t column = 0; column < columns; ++column)
    {
      if (!times)
      {
        letter = at < kind.size() ? kind[at++] : u'v';
        times = at < kind.size() && kind[at] >= u'0' && kind[at] <= u'9' ? whole(kind, at) : 1;
      }
      --times;
      ((VARIANT*)made->pvData)[vector ? row * columns + column : row + (size_t)column * rows] = valueOf(letter, reply.cell(row + 1, column));
    }
  return answer;
}
