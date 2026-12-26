// xlOil's Excel objects off Windows: what AppObjects.cpp and ExcelRange.cpp do with COM, through one Excel12 function of
// DNA Calc's own, xlDnaObject (crates/calc-object-model/src/addin_calls.rs has its operands and its answer). The host
// answers it while a command runs, not while a worksheet function does.
//
// An object of xlOil is a pointer to IUnknown. Here it points to an Object: the number by which the host knows it.
#include <xloil/AppObjects.h>
#include <xloil/ExcelArray.h>
#include <xloil/ExcelCall.h>
#include <xloil/ExcelRef.h>
#include <xloil/ExcelThread.h>
#include <xloil/Events.h>
#include <xloil/HostObject.h>
#include <xloil/Log.h>
#include <xloil/Range.h>
#include <xloil/Throw.h>
#include <atomic>
#include <mutex>
#include <set>
#include <string>
#include <vector>

using std::vector;
using std::wstring;
using std::wstring_view;

namespace xloil
{
  using detail::UnknownObject;

  namespace
  {
    constexpr int xlDnaObject = 0x0D4E | 0x4000;

    struct Object
    {
      std::atomic<int> refs = 1;
      double number = 0;                    // 0 is the Application
      wstring kind;                         // the class: Range, Workbook...
      vector<UnknownObject> parts;          // an enumerator has the collections it walks through,
      vector<int> counts;                   // how many members each has,
      size_t part = 0;                      // and where it is
      int index = 0;
    };

    Object* object(const UnknownObject& x)
    {
      if (!x.valid()) XLO_THROW("There is no such Excel object");
      return reinterpret_cast<Object*>(x.ptr());
    }

    // An object can be given up on any thread and outside a command. The host hears of it with the next call.
    std::mutex theUnusedMutex;
    vector<double> theUnused;

    struct Argument
    {
      wstring type;
      ExcelObj value;
      Argument() : type(L"m") {}            // left out
      Argument(const ExcelObj& x)
        : type(x.isMissing() || x.isType(ExcelType::Nil) ? L"n" : x.isType(ExcelType::Multi) ? L"a1,1" : L"v")
        , value(type == L"n" ? ExcelObj() : ExcelObj(x))
      {}
      Argument(const wstring_view& x) : type(L"v"), value(x) {}
      Argument(const wchar_t* x) : Argument(wstring_view(x)) {}
      Argument(bool x) : type(L"v"), value(x) {}
      Argument(int x) : type(L"i"), value(x) {}
      Argument(const UnknownObject& x) : type(L"o"), value(object(x)->number) {}
      Argument(const Object* x) : type(L"o"), value(x->number) {}
    };

    struct ObjectError : std::runtime_error
    {
      int number;
      ObjectError(int n, const wstring& text) : std::runtime_error(utf16ToUtf8(text)), number(n) {}
    };

    ExcelObj callHost(vector<ExcelObj>& operands)
    {
      vector<const ExcelObj*> pointers;
      for (const auto& operand : operands) pointers.push_back(&operand);
      ExcelObj answer;
      const auto status = callExcelRaw(xlDnaObject, &answer, pointers.size(), pointers.data());
      if (status != 0 || !answer.isType(ExcelType::Multi))
        XLO_THROW("Excel's objects answer while a command or a worksheet function runs, not on another thread or in a thread-safe function");
      return answer;
    }

    /// The object in a row of an answer: its type and class, and its number.
    UnknownObject held(const ExcelArray& table, ExcelArray::row_t row)
    {
      auto found = new Object();
      found->number = table(row, 1).get<double>(0);
      found->kind = table(row, 0).toString().substr(2);
      return UnknownObject(reinterpret_cast<IUnknown*>(found), true);
    }

    struct Answer
    {
      ExcelObj value;
      UnknownObject held;
      wstring kind;                         // as xlDnaObject says it: "d" is a date, "a1,1:v2d" an array with one last
    };

    Answer invoke(const Object* target, const wchar_t* member, const wchar_t* how, const vector<Argument>& arguments)
    {
      vector<double> unused;
      {
        std::lock_guard lock(theUnusedMutex);
        unused.swap(theUnused);
      }
      if (!unused.empty())
      {
        vector<ExcelObj> release;
        release.emplace_back(0);
        for (const auto* word : { L"", L"release", L"" }) release.emplace_back(word);
        // A call takes no more than 255 operands. The others wait for the next one.
        while (!unused.empty() && release.size() < 250)
        {
          release.emplace_back(unused.back());
          unused.pop_back();
        }
        if (!unused.empty())
        {
          std::lock_guard lock(theUnusedMutex);
          theUnused.insert(theUnused.end(), unused.begin(), unused.end());
        }
        callHost(release);
      }

      wstring types;
      for (const auto& argument : arguments) types += argument.type + L" ";
      vector<ExcelObj> operands;
      operands.emplace_back(target->number);
      operands.emplace_back(member);
      operands.emplace_back(how);
      operands.emplace_back(types);
      for (const auto& argument : arguments) operands.emplace_back(argument.value);

      const auto answer = callHost(operands);
      const ExcelArray table(answer, false);
      const auto kind = table(0, 0).toString();
      if (kind.empty()) XLO_THROW(L"No answer from {}", member);
      switch (kind[0])
      {
      case L'x':
        throw ObjectError(table(0, 1).get<int>(0), table(1, 1).toString());
      case L'o':
        return { ExcelObj(), held(table, 0) };
      case L'a':
      case L'r':
        if (table.nRows() < 2) return { ExcelObj(), UnknownObject() };
        return { table.slice(1, 0).toExcelObj(), UnknownObject(), kind };
      case L'c':
        return { ExcelObj(std::stod(utf16ToUtf8(table(0, 1).toString())) / 10000), UnknownObject() };
      case L'e':
        return { ExcelObj(CellError::NA), UnknownObject() };
      case L'l':
      case L'm':
        return { ExcelObj(), UnknownObject() };
      default:
        return { ExcelObj(table(0, 1)), UnknownObject(), kind };
      }
    }

    // The member calls below take the object itself, as com() does.
    ExcelObj get(const UnknownObject& x, const wchar_t* member, const vector<Argument>& arguments = {})
    {
      return invoke(object(x), member, L"get", arguments).value;
    }
    UnknownObject getObject(const UnknownObject& x, const wchar_t* member, const vector<Argument>& arguments = {})
    {
      auto found = invoke(object(x), member, L"get", arguments).held;
      if (!found.valid()) XLO_THROW(L"There is no {}", member);
      return found;
    }
    void put(const UnknownObject& x, const wchar_t* member, const Argument& value)
    {
      invoke(object(x), member, L"put", { value });
    }
    Answer call(const UnknownObject& x, const wchar_t* member, const vector<Argument>& arguments = {})
    {
      return invoke(object(x), member, L"call", arguments);
    }
    wstring text(const UnknownObject& x, const wchar_t* member) { return get(x, member).toString(); }
    int number(const UnknownObject& x, const wchar_t* member) { return get(x, member).get<int>(0); }
    bool flag(const UnknownObject& x, const wchar_t* member) { return get(x, member).get<bool>(false); }
    bool replace(const UnknownObject& x, const wchar_t* member, bool value)
    {
      const auto before = flag(x, member);
      put(x, member, value);
      return before;
    }

    template <class T> T as(UnknownObject&& x) { return T(x); }

    /// Makes a T from its own kind of pointer, taking over the reference.
    template <class T> T* taken(UnknownObject&& x)
    {
      auto pointer = reinterpret_cast<Object*>(x.ptr());
      ++pointer->refs;
      return reinterpret_cast<T*>(pointer);
    }

    IUnknown* enumerator(const UnknownObject& collection)
    {
      auto walk = new Object();
      walk->number = -1;
      const bool range = object(collection)->kind == L"Range";
      const auto areas = range ? number(getObject(collection, L"Areas"), L"Count") : 1;
      for (int i = 1; i <= areas; ++i)
        walk->parts.push_back(areas > 1 ? getObject(getObject(collection, L"Areas"), L"Item", { i }) : collection);
      for (const auto& part : walk->parts) walk->counts.push_back(number(part, L"Count"));
      return reinterpret_cast<IUnknown*>(walk);
    }
  }

  HostObject::Answer HostObject::ask(
    const UnknownObject& target, const wchar_t* member, const wchar_t* how, const vector<HostObject::Argument>& given)
  {
    vector<xloil::Argument> arguments;
    for (const auto& one : given)
      if (one.missing) arguments.emplace_back();
      else if (one.object.valid()) arguments.emplace_back(one.object);
      else if (one.date) { arguments.emplace_back(one.value); arguments.back().type = L"d"; }
      else arguments.emplace_back(one.value);
    auto answer = invoke(object(target), member, how, arguments);
    return { std::move(answer.value), std::move(answer.held), std::move(answer.kind) };
  }

  wstring HostObject::className() const { return object(_object)->kind; }

  void detail::UnknownObject::init(IUnknown* ptr, bool steal)
  {
    _ptr = ptr;
    if (ptr && !steal) ++reinterpret_cast<Object*>(ptr)->refs;
  }

  void detail::UnknownObject::release()
  {
    auto held = reinterpret_cast<Object*>(_ptr);
    _ptr = nullptr;
    if (!held || --held->refs > 0) return;
    if (held->number > 0)
    {
      std::lock_guard lock(theUnusedMutex);
      theUnused.push_back(held->number);
    }
    delete held;
  }

  // Application

  Application& thisApp()
  {
    static Application app(reinterpret_cast<Excel::_Application*>([] {
      auto application = new Object();
      application->kind = L"Application";
      return application;
    }()));
    return app;
  }

  Application::Application(Excel::_Application* app) : AppObject(app, true)
  {
    if (!app) XLO_THROW("An add-in on Linux works in the DNA Calc that runs it: use app() for its Application");
  }
  Application::Application(size_t)
    : AppObject([]() -> Excel::_Application* { XLO_THROW("Windows of other programs are not available on Linux"); }(), true)
  {}
  Application::Application(const wchar_t* workbook) : AppObject(thisApp())
  {
    ExcelWorkbook found(nullptr);
    if (!workbooks().tryGet(workbook, found)) XLO_THROW(L"The workbook '{}' is not open", workbook);
  }

  wstring Application::name() const { return text(*this, L"Name"); }
  void Application::calculate(const bool full, const bool rebuild)
  {
    call(*this, rebuild ? L"CalculateFullRebuild" : full ? L"CalculateFull" : L"Calculate");
  }
  ExcelWorksheet Application::activeWorksheet() const { return as<ExcelWorksheet>(getObject(*this, L"ActiveSheet")); }
  ExcelRange Application::activeCell() const { return as<ExcelRange>(getObject(*this, L"ActiveCell")); }
  ExcelRange Application::selection()
  {
    auto selected = getObject(*this, L"Selection");
    if (object(selected)->kind != L"Range") XLO_THROW(L"The selection is a {}, not a range", object(selected)->kind);
    return as<ExcelRange>(std::move(selected));
  }
  void Application::quit(bool) { call(*this, L"Quit"); }
  bool Application::getVisible() const { return flag(*this, L"Visible"); }
  void Application::setVisible(bool x) { put(*this, L"Visible", x); }
  bool Application::getEnableEvents() const { return flag(*this, L"EnableEvents"); }
  bool Application::setEnableEvents(bool x) { return replace(*this, L"EnableEvents", x); }
  bool Application::getDisplayAlerts() const { return flag(*this, L"DisplayAlerts"); }
  bool Application::setDisplayAlerts(bool x) { return replace(*this, L"DisplayAlerts", x); }
  bool Application::getScreenUpdating() const { return flag(*this, L"ScreenUpdating"); }
  bool Application::setScreenUpdating(bool x) { return replace(*this, L"ScreenUpdating", x); }
  Application::CalculationMode Application::getCalculationMode() const
  {
    return (CalculationMode)number(*this, L"Calculation");
  }
  Application::CalculationMode Application::setCalculationMode(CalculationMode value)
  {
    const auto before = getCalculationMode();
    put(*this, L"Calculation", (int)value);
    return before;
  }
  ExcelObj Application::run(const wstring& func, const size_t nArgs, const ExcelObj* args[])
  {
    if (nArgs > 30) XLO_THROW("Application::Run maximum number of args is 30");
    vector<Argument> arguments{ wstring_view(func) };
    // As xlOil does on Windows, None is an argument left out, and a range that comes back is its values.
    for (size_t i = 0; i < nArgs; ++i)
      if (args[i]->isMissing() || args[i]->isType(ExcelType::Nil)) arguments.emplace_back();
      else arguments.emplace_back(*args[i]);
    auto answer = call(*this, L"Run", arguments);
    return answer.held.valid() && object(answer.held)->kind == L"Range" ? get(answer.held, L"Value2") : answer.value;
  }
  ExcelWorkbook Application::open(const wstring& filepath, bool updateLinks, bool readOnly, wchar_t delimiter)
  {
    vector<Argument> arguments{ wstring_view(filepath), updateLinks ? 3 : 0, readOnly };
    if (delimiter)
    {
      arguments.emplace_back(6);
      arguments.resize(8);
      arguments.emplace_back(wstring_view(&delimiter, 1));
    }
    auto opened = call(getObject(*this, L"Workbooks"), L"Open", arguments).held;
    if (!opened.valid()) XLO_THROW(L"Could not open {}", filepath);
    return as<ExcelWorkbook>(std::move(opened));
  }
  const std::set<wstring>& Application::workbookPaths()
  {
    static std::set<wstring> paths;
    paths.clear();
    for (const auto& workbook : workbooks().list()) paths.insert(text(workbook, L"FullName"));
    return paths;
  }

  // Window

  ExcelWindow::ExcelWindow(const wstring_view& caption, Application app)
    : AppObject(caption.empty() ? getObject(app, L"ActiveWindow") : getObject(app, L"Windows", { caption }))
  {}
  size_t ExcelWindow::hwnd() const { return (size_t)number(*this, L"Hwnd"); }
  wstring ExcelWindow::name() const { return text(*this, L"Caption"); }
  Application ExcelWindow::app() const { return thisApp(); }
  ExcelWorkbook ExcelWindow::workbook() const { return as<ExcelWorkbook>(getObject(*this, L"Parent")); }

  // Workbook

  ExcelWorkbook::ExcelWorkbook(const wstring_view& name, Application app)
    : AppObject(name.empty() ? getObject(app, L"ActiveWorkbook") : getObject(app, L"Workbooks", { name }))
  {}
  wstring ExcelWorkbook::name() const { return text(*this, L"Name"); }
  wstring ExcelWorkbook::path() const { return text(*this, L"Path"); }
  Application ExcelWorkbook::app() const { return thisApp(); }
  void ExcelWorkbook::activate() const { call(*this, L"Activate"); }
  ExcelWorksheet ExcelWorkbook::add(
    const wstring_view& name, const ExcelWorksheet& before, const ExcelWorksheet& after) const
  {
    if (before.valid() && after.valid())
      XLO_THROW("ExcelWorkbook::add: at most one of 'before' and 'after' should be specified");
    auto added = call(getObject(*this, L"Worksheets"), L"Add", {
      before.valid() ? Argument(before) : Argument(), after.valid() ? Argument(after) : Argument() }).held;
    auto sheet = as<ExcelWorksheet>(std::move(added));
    if (!name.empty()) sheet.setName(name);
    return sheet;
  }
  void ExcelWorkbook::save(const wstring_view& filepath)
  {
    if (filepath.empty()) call(*this, L"Save");
    else call(*this, L"SaveAs", { filepath });
  }
  void ExcelWorkbook::close(bool save) { call(*this, L"Close", { save }); }

  // Worksheet

  wstring ExcelWorksheet::name() const { return text(*this, L"Name"); }
  void ExcelWorksheet::setName(const wstring_view& name) { put(*this, L"Name", name); }
  Application ExcelWorksheet::app() const { return thisApp(); }
  ExcelWorkbook ExcelWorksheet::parent() const { return as<ExcelWorkbook>(getObject(*this, L"Parent")); }
  ExcelRange ExcelWorksheet::range(const wstring_view& address) const
  {
    return as<ExcelRange>(getObject(*this, L"Range", { address }));
  }
  ExcelRange ExcelWorksheet::range(int fromRow, int fromCol, int toRow, int toCol) const
  {
    if (toRow == Range::TO_END) toRow = XL_MAX_ROWS - 1;
    if (toCol == Range::TO_END) toCol = XL_MAX_COLS - 1;
    const auto first = getObject(*this, L"Cells", { fromRow + 1, fromCol + 1 });
    const auto last = getObject(*this, L"Cells", { toRow + 1, toCol + 1 });
    return as<ExcelRange>(getObject(*this, L"Range", { first, last }));
  }
  ExcelObj ExcelWorksheet::value(Range::row_t i, Range::col_t j) const { return range((int)i, (int)j, (int)i, (int)j).value(); }
  ExcelRange ExcelWorksheet::usedRange() const { return as<ExcelRange>(getObject(*this, L"UsedRange")); }
  void ExcelWorksheet::activate() { call(*this, L"Activate"); }
  void ExcelWorksheet::calculate() { call(*this, L"Calculate"); }

  // Range

  ExcelRef refFromComRange(Excel::Range& range)
  {
    const ExcelRange cells(&range);
    const auto sheet = cells.parent();
    const auto id = callExcel(msxll::xlSheetId, L"[" + sheet.parent().name() + L"]" + sheet.name());
    const auto [fromRow, fromCol, toRow, toCol] = cells.bounds();
    return ExcelRef(id.val.mref.idSheet, (int)fromRow, (int)fromCol, (int)toRow, (int)toCol);
  }

  ExcelRange::ExcelRange(const wstring_view& address, const Application& app)
    : AppObject(getObject(app, L"Range", { address }))
  {}
  ExcelRange::ExcelRange(const Range& range) : AppObject(nullptr)
  {
    if (const auto* same = dynamic_cast<const ExcelRange*>(&range)) *this = ExcelRange(*same);
    else *this = ExcelRange(range.address());
  }
  std::unique_ptr<Range> ExcelRange::range(int fromRow, int fromCol, int toRow, int toCol) const
  {
    const auto [rows, columns] = shape();
    if (toRow == Range::TO_END) toRow = (int)rows - 1;
    if (toCol == Range::TO_END) toCol = (int)columns - 1;
    const auto first = getObject(*this, L"Cells", { fromRow + 1, fromCol + 1 });
    const auto last = getObject(*this, L"Cells", { toRow + 1, toCol + 1 });
    return std::make_unique<ExcelRange>(as<ExcelRange>(getObject(parent(), L"Range", { first, last })));
  }
  std::unique_ptr<Range> ExcelRange::trim() const
  {
    const auto all = value();
    if (!all.isType(ExcelType::Multi)) return std::make_unique<ExcelRange>(*this);
    const ExcelArray filled(all, true);
    return range(0, 0, std::max((int)filled.nRows() - 1, 0), std::max((int)filled.nCols() - 1, 0));
  }
  std::tuple<Range::row_t, Range::col_t> ExcelRange::shape() const
  {
    return { number(getObject(*this, L"Rows"), L"Count"), number(getObject(*this, L"Columns"), L"Count") };
  }
  std::tuple<Range::row_t, Range::col_t, Range::row_t, Range::col_t> ExcelRange::bounds() const
  {
    const auto row = number(*this, L"Row") - 1, column = number(*this, L"Column") - 1;
    const auto [rows, columns] = shape();
    return { row, column, row + rows - 1, column + columns - 1 };
  }
  wstring ExcelRange::address(AddressStyle style) const
  {
    return get(*this, L"Address", {
      (style & AddressStyle::ROW_FIXED) != 0, (style & AddressStyle::COL_FIXED) != 0,
      (style & AddressStyle::RC) != 0 ? -4150 : 1, (style & AddressStyle::LOCAL) == 0 }).toString();
  }
  size_t ExcelRange::nAreas() const { return (size_t)number(getObject(*this, L"Areas"), L"Count"); }
  ExcelObj ExcelRange::value() const { return get(*this, L"Value2"); }
  ExcelObj ExcelRange::value(row_t i, col_t j) const
  {
    return get(getObject(*this, L"Cells", { (int)i + 1, (int)j + 1 }), L"Value2");
  }
  void ExcelRange::set(const ExcelObj& value) { put(*this, L"Value2", value); }
  void ExcelRange::setFormula(const wstring_view& formula, const SetFormulaMode mode)
  {
    setFormula(ExcelObj(formula), mode);
  }
  void ExcelRange::setFormula(const ExcelObj& formula, const SetFormulaMode mode)
  {
    const bool array = mode == ARRAY_FORMULA && formula.isType(ExcelType::Str) && size() > 1;
    put(*this, array ? L"FormulaArray" : mode == OLD_ARRAY ? L"Formula" : L"Formula2", formula);
  }
  ExcelObj ExcelRange::formula() const { return get(*this, L"Formula2"); }
  std::optional<bool> ExcelRange::hasFormula() const
  {
    const auto has = get(*this, L"HasFormula");
    return has.isType(ExcelType::Bool) ? std::optional<bool>(has.get<bool>()) : std::nullopt;
  }
  void ExcelRange::clear() { call(*this, L"Clear"); }
  wstring ExcelRange::name() const { return address(); }
  ExcelWorksheet ExcelRange::parent() const { return as<ExcelWorksheet>(getObject(*this, L"Worksheet")); }
  Application ExcelRange::app() const { return thisApp(); }
  ExcelRange ExcelRange::specialCells(SpecialCells type, ExcelType values) const
  {
    vector<Argument> arguments{ (int)type };
    if (unsigned(values) && (type == SpecialCells::Constants || type == SpecialCells::Formulas))
      arguments.emplace_back((int)values);
    try
    {
      return as<ExcelRange>(call(*this, L"SpecialCells", arguments).held);
    }
    catch (const ObjectError& error)
    {
      if (error.number == 1004) return ExcelRange();
      throw;
    }
  }
  ComIterator<ExcelRange> ExcelRange::begin() const { return ComIterator<ExcelRange>(enumerator(*this)); }

  // Collections

  detail::ComIteratorBase::ComIteratorBase(IUnknown* ptr, UnknownObject next)
    : AppObject(reinterpret_cast<IEnumVARIANT*>(ptr), true), _next(next)
  {}
  UnknownObject detail::ComIteratorBase::get() { return _next; }
  void detail::ComIteratorBase::increment()
  {
    auto& walk = *object(*this);
    _next = UnknownObject();
    while (walk.part < walk.parts.size() && walk.index >= walk.counts[walk.part])
    {
      ++walk.part;
      walk.index = 0;
    }
    if (walk.part < walk.parts.size())
      _next = getObject(walk.parts[walk.part], L"Item", { ++walk.index });
  }
  detail::ComIteratorBase detail::ComIteratorBase::excrement()
  {
    const auto& walk = *object(*this);
    auto copy = new Object();
    copy->number = -1;
    copy->parts = walk.parts;
    copy->counts = walk.counts;
    copy->part = walk.part;
    copy->index = walk.index;
    ComIteratorBase before(reinterpret_cast<IUnknown*>(copy), _next);
    increment();
    return before;
  }
  bool detail::ComIteratorBase::operator==(const detail::ComIteratorBase& other) const
  {
    return _next.ptr() == other._next.ptr();
  }
  void detail::ComIteratorBase::getMany(size_t n, vector<UnknownObject>& result)
  {
    for (; n > 0 && _next.valid(); --n)
    {
      result.push_back(_next);
      increment();
    }
  }

  template<class T, class Ptr> T Collection<T, Ptr>::get(const wstring_view& name) const
  {
    T found;
    if (!tryGet(name, found)) XLO_THROW(L"Collection: could not find '{}'", name);
    return found;
  }
  template<class T, class Ptr> T Collection<T, Ptr>::get(const size_t index) const
  {
    T found;
    if (!tryGet(index, found)) XLO_THROW("Collection: could not find '{}'", index);
    return found;
  }
  template<class T> bool find(const UnknownObject& collection, const Argument& what, T& out)
  {
    try
    {
      out = T(getObject(collection, L"Item", { what }));
      return true;
    }
    catch (const ObjectError& error)
    {
      // Subscript out of range
      if (error.number == 9 || error.number == (int)0x8002000B) return false;
      throw;
    }
  }
  template<class T, class Ptr> bool Collection<T, Ptr>::tryGet(const wstring_view& name, T& out) const
  {
    return find(*this, name, out);
  }
  template<class T, class Ptr> bool Collection<T, Ptr>::tryGet(const size_t index, T& out) const
  {
    return find(*this, (int)index, out);
  }
  template<class T, class Ptr> size_t Collection<T, Ptr>::count() const { return (size_t)number(*this, L"Count"); }
  template<class T, class Ptr> Application Collection<T, Ptr>::app() const { return thisApp(); }
  template<class T, class Ptr> vector<T> Collection<T, Ptr>::list() const { return begin().getMany(count()); }
  template<class T, class Ptr> ComIterator<T> Collection<T, Ptr>::begin() const { return ComIterator<T>(enumerator(*this)); }

  template class Collection<ExcelWorksheet, Excel::Sheets>;
  template class Collection<ExcelWorkbook, Excel::Workbooks>;
  template class Collection<ExcelWorksheet, Excel::Windows>;
  template class Collection<ExcelRange, Excel::Areas>;

  Worksheets::Worksheets(const Application& app) : Worksheets(ExcelWorkbook(wstring_view(), app)) {}
  Worksheets::Worksheets(const ExcelWorkbook& workbook)
    : Collection(taken<Excel::Sheets>(getObject(workbook, L"Worksheets")))
  {}
  ExcelWorkbook Worksheets::parent() const { return as<ExcelWorkbook>(getObject(*this, L"Parent")); }
  Workbooks::Workbooks(const Application& app) : Collection(taken<Excel::Workbooks>(getObject(app, L"Workbooks"))) {}
  ExcelWorkbook Workbooks::add() { return as<ExcelWorkbook>(call(*this, L"Add").held); }
  Windows::Windows(const Application& app) : Collection(taken<Excel::Windows>(getObject(app, L"Windows"))) {}
  Windows::Windows(const ExcelWorkbook& workbook) : Collection(taken<Excel::Windows>(getObject(workbook, L"Windows"))) {}
  Ranges::Ranges(const ExcelRange& range) : Collection(taken<Excel::Areas>(getObject(range, L"Areas"))) {}

  // Events. The host runs the command after an event that is listened to; the command takes what is waiting.

  std::wstring macroName(const wchar_t* what);  // linux_thread.cpp

  std::set<wstring> theEvents;

  void listen(const wstring& event, bool on)
  {
    // A handler is often added while its file is loaded. The host is asked in a macro, when a workbook is open.
    runExcelThread([=] {
      const auto command = on ? macroName(L"TellEvents") : wstring();
      invoke(object(thisApp()), event.c_str(), L"listen", { wstring_view(command) });
    }, ExcelRunQueue::ENQUEUE);
  }

  void listenAgain()
  {
    for (const auto& event : theEvents) listen(event, true);
  }

  void listenToHost(const wstring& event, bool on)
  {
    static const std::set<wstring> offered{ L"SheetChange", L"SheetCalculate", L"SheetSelectionChange", L"AfterCalculate",
      L"NewWorkbook", L"WorkbookOpen", L"WorkbookBeforeSave", L"WorkbookAfterSave", L"WorkbookBeforeClose", L"WorkbookBeforePrint",
      L"WorkbookNewSheet", L"SheetActivate", L"SheetDeactivate", L"SheetBeforeDoubleClick",
      L"SheetBeforeRightClick", L"WorkbookActivate", L"WorkbookDeactivate" };
    if (!offered.count(event))
    {
      // The other names are of folders that are watched for changes to Python files, and of xlOil's own events.
      static const auto known = [] {
        std::set<wstring> all;
#define KNOWN(event) all.insert(Event::event().name())
        KNOWN(WorkbookAfterClose); KNOWN(WorkbookRename);
#undef KNOWN
        return all;
      }();
      if (on && known.count(event)) XLO_WARN(L"The event {} is not told on Linux", event);
      return;
    }
    if (on) theEvents.insert(event);
    else theEvents.erase(event);
    listen(event, on);
  }
}

extern "C" __attribute__((visibility("default"))) short xloilTellEvents()
{
  using namespace xloil;
  try
  {
    for (;;)
    {
      vector<ExcelObj> operands;
      operands.emplace_back(0);
      for (const auto* word : { L"", L"event", L"" }) operands.emplace_back(word);
      const auto answer = callHost(operands);
      const ExcelArray told(answer, false);
      if (told(0, 0).toString() != L"s") return 1;
      const auto event = told(1, 0).toString();
      vector<UnknownObject> arguments;
      // Logicals: whether Save As asks, whether the save succeeded, and last whether what follows is cancelled.
      vector<bool> flags;
      for (ExcelArray::row_t row = 2; row < told.nRows(); ++row)
      {
        if (told(row, 0).toString()[0] == L'o') arguments.push_back(held(told, row));
        else flags.push_back(told(row, 1).get<bool>(false));
      }
      const auto sheet = arguments.empty() ? wstring() : text(arguments[0], L"Name");
      const auto& book = sheet;
      bool cancel = !flags.empty() && flags.back();
      if (event == L"AfterCalculate") Event::AfterCalculate().fire();
      else if (event == L"SheetCalculate") Event::SheetCalculate().fire(sheet.c_str());
      else if (event == L"SheetChange") Event::SheetChange().fire(sheet.c_str(), ExcelRange(arguments.at(1)));
      else if (event == L"SheetSelectionChange") Event::SheetSelectionChange().fire(sheet.c_str(), ExcelRange(arguments.at(1)));
      else if (event == L"SheetActivate") Event::SheetActivate().fire(sheet.c_str());
      else if (event == L"SheetDeactivate") Event::SheetDeactivate().fire(sheet.c_str());
      else if (event == L"NewWorkbook") Event::NewWorkbook().fire(book.c_str());
      else if (event == L"WorkbookOpen") Event::WorkbookOpen().fire(text(arguments.at(0), L"Path").c_str(), book.c_str());
      else if (event == L"WorkbookNewSheet") Event::WorkbookNewSheet().fire(book.c_str(), text(arguments.at(1), L"Name").c_str());
      else if (event == L"WorkbookAfterSave") Event::WorkbookAfterSave().fire(book.c_str(), cancel);
      else if (event == L"WorkbookBeforeSave") Event::WorkbookBeforeSave().fire(book.c_str(), flags.at(0), cancel);
      else if (event == L"WorkbookBeforeClose") Event::WorkbookBeforeClose().fire(book.c_str(), cancel);
      else if (event == L"WorkbookBeforePrint") Event::WorkbookBeforePrint().fire(book.c_str(), cancel);
      else if (event == L"SheetBeforeDoubleClick") Event::SheetBeforeDoubleClick().fire(sheet.c_str(), ExcelRange(arguments.at(1)), cancel);
      else if (event == L"SheetBeforeRightClick") Event::SheetBeforeRightClick().fire(sheet.c_str(), ExcelRange(arguments.at(1)), cancel);
      else if (event == L"WorkbookActivate") Event::WorkbookActivate().fire(book.c_str());
      else if (event == L"WorkbookDeactivate") Event::WorkbookDeactivate().fire(book.c_str());
      if (event.find(L"Before") != wstring::npos)
      {
        // DNA Calc waits for the answer.
        vector<ExcelObj> answer;
        answer.emplace_back(0);
        for (const auto* word : { L"", L"cancel", L"" }) answer.emplace_back(word);
        answer.emplace_back(cancel);
        callHost(answer);
      }
    }
  }
  catch (const std::exception& e)
  {
    XLO_ERROR("Events: {0}", e.what());
  }
  return 0;
}
