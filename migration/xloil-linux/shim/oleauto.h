// VARIANT and BSTR for the callbacks of an add-in's ribbon: they get their arguments in VARIANTs and answer in one. Only the
// types that a ribbon has. xloil::excelObjToVariant and variantToExcelObj (linux_ribbon.cpp) convert them.
#pragma once
#include "win32_linux.h"

typedef wchar_t* BSTR; typedef const wchar_t* LPCOLESTR; typedef wchar_t OLECHAR;
typedef unsigned short VARTYPE; typedef short VARIANT_BOOL; typedef int32_t SCODE;
#define VARIANT_TRUE ((VARIANT_BOOL)-1)
#define VARIANT_FALSE ((VARIANT_BOOL)0)
enum VARENUM { VT_EMPTY = 0, VT_NULL = 1, VT_I2 = 2, VT_I4 = 3, VT_R4 = 4, VT_R8 = 5, VT_BSTR = 8, VT_DISPATCH = 9, VT_ERROR = 10, VT_BOOL = 11,
  VT_UI4 = 19, VT_I8 = 20, VT_INT = 22 };
struct IDispatch;
typedef struct tagVARIANT
{
  VARTYPE vt; unsigned short wReserved1, wReserved2, wReserved3;
  union { int64_t llVal; int32_t lVal; uint32_t ulVal; int intVal; short iVal; float fltVal; double dblVal; VARIANT_BOOL boolVal; SCODE scode; BSTR bstrVal; IDispatch* pdispVal; };
} VARIANT;

/// Like Windows', a BSTR has its length in bytes in front of its characters, and a zero behind them.
inline BSTR SysAllocStringLen(const wchar_t* text, unsigned length)
{
  auto* block = (char*)malloc(8 + (size_t(length) + 1) * sizeof(wchar_t));
  if (!block) return nullptr;
  *(uint32_t*)(block + 4) = length * sizeof(wchar_t);
  auto* made = (wchar_t*)(block + 8);
  if (text) memcpy(made, text, length * sizeof(wchar_t));
  made[length] = 0;
  return made;
}
inline BSTR SysAllocString(const wchar_t* text) { return text ? SysAllocStringLen(text, (unsigned)xl_wlen(text)) : nullptr; }
inline unsigned SysStringLen(BSTR text) { return text ? *(uint32_t*)((char*)text - 4) / sizeof(wchar_t) : 0; }
inline void SysFreeString(BSTR text) { if (text) free((char*)text - 8); }
inline void VariantInit(VARIANT* value) { *value = VARIANT(); }
inline HRESULT VariantClear(VARIANT* value) { if (value->vt == VT_BSTR) SysFreeString(value->bstrVal); VariantInit(value); return 0; }
