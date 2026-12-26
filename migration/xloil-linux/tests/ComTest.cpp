// Excel's own classes through xlOil's thisApp().com(), as an add-in for Windows writes them. apps/dnacalc/tests/cli.rs builds and runs it.
#include <xlOil/xlOil.h>
#include <xlOil/ExcelTypeLib.h>
#include <xlOil/XllEntryPoint.h>
#include <xlOil/AppObjects.h>
using namespace xloil;

struct ComTest {};
XLO_DECLARE_ADDIN(ComTest);

namespace {
XLO_FUNC_START(comReport())
{
  auto& app = thisApp().com();
  app.Range[L"Z1"]->Formula = L"=1+2";
  app.Range[L"Z1"]->NumberFormat = L"0.00";
  Excel::_WorksheetPtr sheet = app.ActiveSheet;
  sheet->Range[L"Z2"]->Value2 = L"format " + _bstr_t(app.Range[L"Z1"]->NumberFormat);
  // The class of xlOil around a pointer of Excel's.
  ExcelRange range(app.Range[L"Z1:Z2"].GetInterfacePtr());
  sheet->Range[L"Z3"]->Value2 = range.com().GetAddress(VARIANT_TRUE, VARIANT_TRUE, Excel::xlA1);
  return returnValue(1);
}
XLO_FUNC_END(comReport).command();

XLO_FUNC_START(comError())
{
  // Excel's error leaves as an exception, which xlOil writes into the cell.
  return returnValue(thisApp().com().Range[L"no such"]->Count);
}
XLO_FUNC_END(comError);
}
