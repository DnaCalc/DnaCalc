// dc-vengg: a UDF written against the xlOil C++ API (XLO_FUNC_START / registrationMemo), built as
// an ELF .so on top of libxloil_core.so and loaded by the Linux dispatcher (calc-xll-host).
#include <xloil/StaticRegister.h>
#include <xloil/ExcelCall.h>
#include <xloil/ExcelObj.h>
#include <xloil/Throw.h>
#include <string>

using namespace xloil;

XLO_FUNC_START(XlOilAdd(const ExcelObj& a, const ExcelObj& b))
{
  return returnValue(a.get<double>() + b.get<double>());
}
XLO_FUNC_END(XlOilAdd).help(L"Adds two numbers through xlOil");

XLO_FUNC_START(XlOilGreet(const ExcelObj& name))
{
  return returnValue(std::wstring(L"Hello, ") + name.toString());
}
XLO_FUNC_END(XlOilGreet);

extern "C" int xlAutoOpen()
{
  std::wstring errors;
  static auto funcs = xloil::detail::registerStaticFuncs(L"xloil_udf_test.so", errors);
  return errors.empty() && !funcs.empty() ? 1 : 0;
}

extern "C" void xlAutoFree12(msxll::XLOPER12* p)
{
  if (!p) return;
  delete static_cast<ExcelObj*>(p);
}
