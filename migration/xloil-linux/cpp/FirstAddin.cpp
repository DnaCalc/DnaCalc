// A first add-in in C++ with xlOil. The same file is an add-in for Excel when it is built with xlOil on Windows.
#include <xloil/xlOil.h>
#include <xloil/XllEntryPoint.h>
#include <numeric>
using namespace xloil;

struct FirstAddin {};
XLO_DECLARE_ADDIN(FirstAddin);

XLO_FUNC_START(greetFrom(const ExcelObj& name))
{
  return returnValue(L"Hello from C++, " + name.toString() + L"!");
}
XLO_FUNC_END(greetFrom)
  .help(L"Greets somebody")
  .arg(L"name", L"Who is greeted");

XLO_FUNC_START(meanAbove(const ExcelObj& values, const ExcelObj& limit))
{
  const ExcelArray cells(values);
  const auto least = limit.get<double>(0);
  double sum = 0;
  int count = 0;
  for (const auto& cell : cells)
    if (cell.isType(ExcelType::Num) && cell.get<double>() > least)
    {
      sum += cell.get<double>();
      ++count;
    }
  if (count == 0) return returnValue(CellError::Div0);
  return returnValue(sum / count);
}
XLO_FUNC_END(meanAbove).threadsafe()
  .help(L"The mean of the numbers that are above a limit")
  .arg(L"values", L"The cells")
  .arg(L"limit", L"[opt] The limit, 0 when it is left out");
