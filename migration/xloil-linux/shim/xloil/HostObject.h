#pragma once
// The objects of Excel by the names of their members, off Windows. There, an add-in in C++ has them from Excel's type library
// (ExcelTypeLib.h) and writes
//     thisApp().com().Range[L"A1"]->NumberFormat = L"0.00";
// which needs COM and Visual C++. Here it writes
//     HostObject(thisApp()).get(L"Range", L"A1").put(L"NumberFormat", L"0.00");
// They answer on the host's thread, in a command or an event and, to read, in a worksheet function.
#include <xloil/AppObjects.h>
#include <xloil/ExcelObj.h>
#include <string>
#include <vector>

namespace xloil
{
  class HostObject
  {
  public:
    /// An Application, ExcelWorkbook, ExcelWorksheet, ExcelRange or ExcelWindow, or an object that a member answered.
    HostObject(const detail::UnknownObject& object) : _object(object) {}

    /// An argument: a value or an object. `HostObject::Missing()` leaves one out.
    struct Argument
    {
      template<class T> Argument(const T& x) : value(x) {}
      Argument(const ExcelObj& x) : value(x) {}
      Argument(const HostObject& x) : object(x._object) {}
      Argument(const detail::UnknownObject& x) : object(x) {}
      Argument(const ExcelRange& x) : object(x) {}
      Argument(const ExcelWorksheet& x) : object(x) {}
      Argument(const ExcelWorkbook& x) : object(x) {}
      ExcelObj value;
      detail::UnknownObject object;
      bool missing = false;
      bool date = false;                    // the number is a date: a cell that takes it gets a date's format
    };
    static Argument Missing() { Argument none(0); none.missing = true; return none; }

    /// A member that answers with another object.
    template<class... A> HostObject get(const wchar_t* member, const A&... arguments) const { return ask(member, L"get", { arguments... }).object(); }
    /// A member that answers with a value or an array.
    template<class... A> ExcelObj value(const wchar_t* member, const A&... arguments) const { return ask(member, L"get", { arguments... })._value; }
    static Argument Date(double serial) { Argument date(serial); date.date = true; return date; }

    /// Calls a method. Its answer is a value() or an object().
    struct Answer;
    template<class... A> Answer call(const wchar_t* member, const A&... arguments) const { return ask(member, L"call", { arguments... }); }
    /// Sets a property. With more than one argument, the last one is the new value.
    template<class... A> void put(const wchar_t* member, const A&... arguments) const { ask(member, L"put", { arguments... }); }

    struct Answer
    {
      const ExcelObj& value() const { return _value; }
      HostObject object() const { return HostObject(_object); }
      ExcelObj _value;
      detail::UnknownObject _object;
      std::wstring _kind;                   // its type, as xlDnaObject gives it (xlcall.h)
    };
    const detail::UnknownObject& unknown() const { return _object; }

    /// `how` is one of xlDnaObject's words.
    XLOIL_EXPORT static Answer ask(const detail::UnknownObject&, const wchar_t* member, const wchar_t* how, const std::vector<Argument>&);
    /// The name of its class, such as Range.
    XLOIL_EXPORT std::wstring className() const;

  private:
    Answer ask(const wchar_t* member, const wchar_t* how, const std::vector<Argument>& arguments) const { return ask(_object, member, how, arguments); }
    detail::UnknownObject _object;
  };
}
