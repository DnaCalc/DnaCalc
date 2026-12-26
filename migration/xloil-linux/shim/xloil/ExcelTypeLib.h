// xlOil's own header has Visual C++ make classes of Excel's type library. Here they are made from DNA Calc's description of it (excel_com.h),
// so `thisApp().com().Range[L"A1"]->NumberFormat = L"0.00"` stays as it is. The compiler has to be clang (xloil-c++ calls it with
// CXX=clang++); g++ knows only GetRange(...) and PutNumberFormat(...), which Visual C++ knows too.
#pragma once
#include <xloil/ExcelThread.h>
#include <xloil/Throw.h>
#include "excel_classes.h"

constexpr HRESULT VBA_E_IGNORE = (HRESULT)0x800ac472;

#define XLO_RETURN_COM_ERROR \
  catch (_com_error& error) \
  { \
    return xloil::returnValue(xloil::formatStr(L"#COM ERROR %X: %s", (size_t)(unsigned)error.Error(), error.ErrorMessage())); \
  }

#define XLO_RETHROW_COM_ERROR \
  catch (_com_error& error) \
  { \
    XLO_THROW(L"COM Error {0:#x}: {1}", (unsigned)error.Error(), error.ErrorMessage()); \
  }
