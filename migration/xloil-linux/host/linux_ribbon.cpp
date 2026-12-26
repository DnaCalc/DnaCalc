// xlOil's ExcelUI.h off Windows: makeComAddin with a ribbon and task panes, for add-ins in C++. On Windows Excel asks a COM
// add-in for the ribbon and calls the functions that its XML names. Here they are called the same way, and the host gets the
// finished XML through its C API function xlDnaRibbon (crates/calc-xll-abi/include/xlcall.h). What the person does comes
// back in a macro of the XLL. The ribbon of an add-in in Python is made in Python: see ribbonsAreServedBy.
#include <xloil/AppObjects.h>
#include <xloil/ArrayBuilder.h>
#include <xloil/ExcelCall.h>
#include <xloil/ExcelThread.h>
#include <xloil/ExcelUI.h>
#include <xloil/Log.h>
#include <xloil/StringUtils.h>
#include <xloil/Throw.h>
#include <algorithm>
#include <map>
#include <memory>
#include <set>
#include <string>
#include <vector>

using std::string;
using std::wstring;

namespace xloil
{
  wstring addinMacro(const string& xll, const wchar_t* what);  // linux_thread.cpp
  void ringMacro(const wstring& name);

  namespace
  {
    constexpr int xlDnaPane = 0x0D4F | 0x4000;
    constexpr int xlDnaRibbon = 0x0D50 | 0x4000;
    constexpr size_t kPiece = 32000;  // The longest text of the C API has 32767 characters.

    bool (*theOtherServer)(const string& xll, bool closed) = nullptr;

    // XML, as much of it as a ribbon has: elements and attributes. Texts, comments and declarations are left out.
    struct Element
    {
      string name;
      std::vector<std::pair<string, string>> attributes;
      std::vector<std::shared_ptr<Element>> inside;

      const string* get(const char* key) const
      {
        for (const auto& [name, value] : attributes) if (name == key) return &value;
        return nullptr;
      }
      void set(const string& key, const string& value)
      {
        for (auto& [name, now] : attributes) if (name == key) { now = value; return; }
        attributes.emplace_back(key, value);
      }
      void drop(const string& key)
      {
        attributes.erase(std::remove_if(attributes.begin(), attributes.end(), [&](auto& one) { return one.first == key; }), attributes.end());
      }
      string plainName() const { return name.substr(name.find(':') + 1); }
      string id() const
      {
        for (const auto* key : { "id", "idQ", "idMso" }) if (const auto* value = get(key)) return *value;
        return {};
      }
    };

    class Reader
    {
    public:
      explicit Reader(const string& text) : _text(text) {}
      std::shared_ptr<Element> document()
      {
        toElement();
        return element();
      }

    private:
      [[noreturn]] void wrong(const char* what) const { XLO_THROW("The ribbon's XML has {0} at character {1}", what, _at + 1); }
      bool at(const char* what) const { return _text.compare(_at, strlen(what), what) == 0; }
      void past(const char* what)
      {
        _at = _text.find(what, _at);
        if (_at == string::npos) { _at = _text.size(); wrong("no end"); }
        _at += strlen(what);
      }
      void spaces() { while (_at < _text.size() && isspace((unsigned char)_text[_at])) ++_at; }
      /// To the next element, or the end of the one that is open.
      void toElement()
      {
        for (;;)
        {
          _at = _text.find('<', _at);
          if (_at == string::npos) { _at = _text.size(); wrong("no end"); }
          if (at("<!--")) past("-->");
          else if (at("<?")) past("?>");
          else if (at("<!")) past(">");
          else return;
        }
      }
      string word()
      {
        const auto from = _at;
        while (_at < _text.size() && !isspace((unsigned char)_text[_at]) && !strchr("=/>\"'<", _text[_at])) ++_at;
        if (_at == from) wrong("no name");
        return _text.substr(from, _at - from);
      }
      string value()
      {
        const char quote = _at < _text.size() ? _text[_at] : 0;
        if (quote != '"' && quote != '\'') wrong("an attribute without quotes");
        string out;
        for (++_at; _at < _text.size() && _text[_at] != quote; ++_at)
        {
          if (_text[_at] != '&') { out += _text[_at]; continue; }
          const auto end = _text.find(';', _at);
          if (end == string::npos) wrong("& alone");
          const auto name = _text.substr(_at + 1, end - _at - 1);
          static const std::map<string, string> known{ {"amp", "&"}, {"lt", "<"}, {"gt", ">"}, {"quot", "\""}, {"apos", "'"} };
          if (const auto found = known.find(name); found != known.end()) out += found->second;
          else if (!name.empty() && name[0] == '#')
          {
            const auto code = name.size() > 1 && (name[1] == 'x' || name[1] == 'X') ? strtoul(name.c_str() + 2, nullptr, 16) : strtoul(name.c_str() + 1, nullptr, 10);
            wstring wide;
            if (code >= 0x10000) { wide += (wchar_t)(0xD800 + ((code - 0x10000) >> 10)); wide += (wchar_t)(0xDC00 + ((code - 0x10000) & 1023)); }
            else wide += (wchar_t)code;
            out += utf16ToUtf8(wide);
          }
          else wrong("an unknown & name");
          _at = end;
        }
        ++_at;
        return out;
      }
      std::shared_ptr<Element> element()
      {
        auto made = std::make_shared<Element>();
        ++_at;
        made->name = word();
        for (;;)
        {
          spaces();
          if (at("/>")) { _at += 2; return made; }
          if (at(">")) { ++_at; break; }
          const auto key = word();
          spaces();
          if (!at("=")) wrong("an attribute without a value");
          ++_at;
          spaces();
          made->attributes.emplace_back(key, value());
        }
        for (;;)
        {
          toElement();
          if (at("</"))
          {
            _at += 2;
            if (word() != made->name) wrong("an end that doesn't match its beginning");
            past(">");
            return made;
          }
          made->inside.push_back(element());
        }
      }

      const string& _text;
      size_t _at = 0;
    };

    void write(const Element& element, string& out)
    {
      out += "<" + element.name;
      for (const auto& [name, value] : element.attributes)
      {
        out += " " + name + "=\"";
        for (const char c : value)
          if (c == '&') out += "&amp;";
          else if (c == '<') out += "&lt;";
          else if (c == '"') out += "&quot;";
          else if (c == '\n') out += "&#10;";
          else out += c;
        out += '"';
      }
      if (element.inside.empty()) { out += "/>"; return; }
      out += ">";
      for (const auto& child : element.inside) write(*child, out);
      out += "</" + element.name + ">";
    }

    /// One flat JSON object, as the host tells what the person did. A text is as it is, anything else as it is written.
    std::map<string, string> told(const wstring& wide)
    {
      const auto text = utf16ToUtf8(wide);
      std::map<string, string> out;
      size_t at = 0;
      const auto skip = [&] { while (at < text.size() && strchr(" \t\r\n,:{}", text[at])) ++at; };
      const auto one = [&]() -> string {
        string made;
        if (text[at] != '"')
        {
          while (at < text.size() && !strchr(",}", text[at])) made += text[at++];
          return made;
        }
        for (++at; at < text.size() && text[at] != '"'; ++at)
        {
          if (text[at] != '\\' || at + 1 >= text.size()) { made += text[at]; continue; }
          switch (const char c = text[++at])
          {
          case 'n': made += '\n'; break;
          case 't': made += '\t'; break;
          case 'r': made += '\r'; break;
          case 'b': made += '\b'; break;
          case 'f': made += '\f'; break;
          case 'u':
          {
            const auto hex = [&](size_t from) { return (wchar_t)strtoul(text.substr(from, 4).c_str(), nullptr, 16); };
            wstring pair(1, hex(at + 1));
            at += 4;
            if (pair[0] >= 0xD800 && pair[0] < 0xDC00 && text.compare(at + 1, 2, "\\u") == 0) { pair += hex(at + 3); at += 6; }
            made += utf16ToUtf8(pair);
            break;
          }
          default: made += c;
          }
        }
        ++at;
        return made;
      };
      for (skip(); at < text.size(); skip())
      {
        const auto key = one();
        skip();
        if (at < text.size()) out[key] = one();
      }
      return out;
    }

    string quoted(const string& text)
    {
      string out = "\"";
      for (const char c : text)
        if (c == '"' || c == '\\') (out += '\\') += c;
        else if ((unsigned char)c < 32) { char code[8]; std::snprintf(code, sizeof(code), "\\u%04x", c); out += code; }
        else out += c;
      return out + "\"";
    }

    /// A VARIANT that a callback was given or filled in.
    struct Value : VARIANT
    {
      Value() { VariantInit(this); }
      explicit Value(bool x) : Value() { vt = VT_BOOL; boolVal = x ? VARIANT_TRUE : VARIANT_FALSE; }
      explicit Value(int x) : Value() { vt = VT_I4; lVal = x; }
      explicit Value(const string& x) : Value() { vt = VT_BSTR; const auto wide = utf8ToUtf16(x); bstrVal = SysAllocStringLen(wide.c_str(), (unsigned)wide.size()); }
      ~Value() { VariantClear(this); }
      Value(const Value&) = delete;
      Value& operator=(const Value&) = delete;
    };

    class Ribbon
    {
    public:
      Ribbon(const wchar_t* xml, const IComAddin::RibbonMap& mapper) : _mapper(mapper)
      {
        const auto text = utf16ToUtf8(xml);
        _source = Reader(text).document();
        // Ids are the ribbon's own. The host needs to tell those of two ribbons apart.
        static int count = 0;
        _prefix = "x" + std::to_string(++count) + ".";
      }

      std::shared_ptr<Element> finished()
      {
        auto whole = copy(*_source);
        finish(*_source, *whole);
        return whole;
      }

      void forget(const string& id)
      {
        for (auto answer = _answers.begin(); answer != _answers.end();)
          answer = id.empty() || answer->first.first->id() == id ? _answers.erase(answer) : std::next(answer);
      }

      bool owns(const string& id) const { return id.compare(0, _prefix.size(), _prefix) == 0; }

      bool hear(const std::map<string, string>& what)
      {
        const auto field = [&](const char* name) { const auto found = what.find(name); return found == what.end() ? string() : found->second; };
        const auto id = field("id");
        const auto* element = find(*_source, owns(id) ? id.substr(_prefix.size()) : id);
        if (!element) return false;
        const auto how = field("event"), value = field("value");
        const auto index = field("index");
        const auto keep = [&](const char* get, const string& now) { if (element->get(get)) _answers[{ element, string(get) }] = { true, now }; };
        const auto* callback = element->get(how == "text" ? "onChange" : "onAction");
        if (how == "toggle")
        {
          keep("getPressed", value);
          Value pressed(value == "true");
          if (callback) call(*callback, *element, nullptr, { &pressed });
        }
        else if (how == "text")
        {
          keep("getText", value);
          Value text(value);
          if (callback) call(*callback, *element, nullptr, { &text });
        }
        else if (how == "select")
        {
          keep("getSelectedItemID", value);
          keep("getSelectedItemIndex", index);
          Value item(value), at(atoi(index.c_str()));
          if (callback) call(*callback, *element, nullptr, { &item, &at });
        }
        else if (callback) call(*callback, *element, nullptr, {});
        return true;
      }

    private:
      using Answer = std::pair<bool, string>;  // false: the function gave none

      static std::shared_ptr<Element> copy(const Element& from)
      {
        auto made = std::make_shared<Element>(from);
        for (auto& child : made->inside) child = copy(*child);
        return made;
      }

      const Element* find(const Element& from, const string& id) const
      {
        if (from.id() == id) return &from;
        for (const auto& child : from.inside) if (const auto* found = find(*child, id)) return found;
        return nullptr;
      }

      void call(const string& name, const Element& element, VARIANT* answer, std::vector<VARIANT*> arguments)
      {
        // Excel goes on without an answer, too.
        try
        {
          const auto function = _mapper(utf8ToUtf16(name).c_str());
          if (!function) { XLO_ERROR("The ribbon names {0}, which the add-in doesn't have", name); return; }
          const auto id = utf8ToUtf16(element.id());
          const auto* tag = element.get("tag");
          const auto wideTag = tag ? utf8ToUtf16(*tag) : wstring();
          function(RibbonControl{ id.c_str(), wideTag.c_str() }, answer, (int)arguments.size(), arguments.data());
        }
        catch (const std::exception& e) { XLO_ERROR("Error during ribbon callback {0}: {1}", name, e.what()); }
      }

      Answer asked(const Element& element, const string& get, int index = -1)
      {
        const auto* callback = element.get(get.c_str());
        if (!callback) return {};
        const auto key = std::make_pair(&element, index < 0 ? get : get + std::to_string(index));
        if (const auto found = _answers.find(key); found != _answers.end()) return found->second;
        Value answer, position(index);
        call(*callback, element, &answer, index < 0 ? std::vector<VARIANT*>{} : std::vector<VARIANT*>{ &position });
        Answer made;
        switch (answer.vt)
        {
        case VT_EMPTY: case VT_NULL: break;
        case VT_BOOL: made = { true, answer.boolVal ? "true" : "false" }; break;
        case VT_BSTR: made = { true, utf16ToUtf8(wstring(answer.bstrVal, SysStringLen(answer.bstrVal))) }; break;
        case VT_I2: made = { true, std::to_string(answer.iVal) }; break;
        case VT_I4: case VT_INT: made = { true, std::to_string(answer.lVal) }; break;
        case VT_R8: made = { true, std::to_string((long long)answer.dblVal) }; break;
        default: XLO_ERROR("The ribbon function {0} answered with a VARIANT of type {1}, which this host doesn't take", *callback, answer.vt);
        }
        return _answers[key] = made;
      }

      /// A picture is one of the host's own by its name, or a whole one as "data:image/png;base64,...".
      static void picture(Element& finished, const string& name)
      {
        finished.drop("image");
        finished.set(name.compare(0, 5, "data:") == 0 ? "image" : "imageMso", name);
      }

      void finish(const Element& source, Element& finished)
      {
        for (size_t i = 0; i < source.inside.size(); ++i) finish(*source.inside[i], *finished.inside[i]);
        if (source.get("getContent")) content(source, finished);
        if (const auto* id = finished.get("id"); id && finished.plainName() != "item") finished.set("id", _prefix + *id);
        if (const auto* load = _source->get("loadImage"); load && source.get("image"))
        {
          Value answer, name(*source.get("image"));
          call(*load, source, &answer, { &name });
          if (answer.vt == VT_BSTR) picture(finished, utf16ToUtf8(wstring(answer.bstrVal, SysStringLen(answer.bstrVal))));
        }
        for (const auto& [get, callback] : source.attributes)
        {
          if (get.compare(0, 3, "get") != 0) continue;
          finished.drop(get);
          if (get == "getContent" || get.compare(0, 7, "getItem") == 0 && get != "getItemCount") continue;
          const auto [given, value] = asked(source, get);
          if (!given) continue;
          const auto name = string(1, (char)tolower(get[3])) + get.substr(4);
          if (name == "image") picture(finished, value);
          else if (name == "size") finished.set(name, value == "1" ? "large" : value == "0" ? "normal" : value);
          else if (name == "itemCount") items(source, finished, atoi(value.c_str()));
          else finished.set(name, value);
        }
      }

      void items(const Element& source, Element& finished, int count)
      {
        auto& all = finished.inside;
        all.erase(std::remove_if(all.begin(), all.end(), [](auto& one) { return one->plainName() == "item"; }), all.end());
        const auto space = finished.name.substr(0, finished.name.size() - finished.plainName().size());
        for (int index = 0; index < count; ++index)
        {
          auto item = std::make_shared<Element>();
          item->name = space + "item";
          const auto [given, id] = asked(source, "getItemID", index);
          item->set("id", given && !id.empty() ? id : source.id() + "." + std::to_string(index));
          for (const auto* name : { "Label", "Screentip", "Supertip" })
            if (const auto [has, text] = asked(source, string("getItem") + name, index); has)
              item->set(string(1, (char)tolower(name[0])) + (name + 1), text);
          if (const auto [has, image] = asked(source, "getItemImage", index); has) picture(*item, image);
          all.insert(all.begin() + index, item);
        }
      }

      /// A menu that is written when it opens in Excel is there from the start here.
      void content(const Element& source, Element& finished)
      {
        const auto [given, text] = asked(source, "getContent");
        const auto space = finished.name.substr(0, finished.name.size() - finished.plainName().size());
        finished.name = space + "menu";
        if (!given || text.empty()) return;
        try
        {
          auto& menu = _menus[&source];
          if (!menu.second || menu.first != text) menu = { text, Reader(text).document() };
          auto whole = copy(*menu.second);
          finish(*menu.second, *whole);
          rename(*whole, space);
          for (auto& child : whole->inside) finished.inside.push_back(child);
        }
        catch (const std::exception& e) { XLO_ERROR("The menu {0}: {1}", source.id(), e.what()); }
      }
      static void rename(Element& element, const string& space)
      {
        element.name = space + element.plainName();
        for (auto& child : element.inside) rename(*child, space);
      }

    public:
      /// The parts of a menu that getContent wrote are heard too.
      bool hearInMenus(const std::map<string, string>& what)
      {
        for (const auto& [source, menu] : _menus)
        {
          if (!menu.second) continue;
          const auto whole = _source;
          _source = menu.second;
          const bool heard = hear(what);
          _source = whole;
          if (heard) return true;
        }
        return false;
      }

    private:
      IComAddin::RibbonMap _mapper;
      std::shared_ptr<Element> _source;
      string _prefix;
      std::map<std::pair<const Element*, string>, Answer> _answers;
      std::map<const Element*, std::pair<string, std::shared_ptr<Element>>> _menus;
    };

    class Pane;

    /// What the host shows for one XLL.
    struct Shown
    {
      std::vector<Ribbon*> ribbons;
      std::vector<Pane*> panes;
      std::vector<std::function<void()>> waiting;
      bool changed = false;
    };
    // All of it is used on the host's thread.
    std::map<string, Shown>& shown() { static auto& all = *new std::map<string, Shown>(); return all; }

    void change(const string& xll)
    {
      auto& own = shown()[xll];
      if (own.changed) return;
      own.changed = true;
      ringMacro(addinMacro(xll, L"ShowRibbon"));
    }

    /// The host shows one ribbon for each XLL, which may have several.
    string joined(const std::vector<Ribbon*>& ribbons)
    {
      std::shared_ptr<Element> whole;
      const auto tabs = [](Element& root) -> Element* {
        for (auto& ribbon : root.inside)
          if (ribbon->plainName() == "ribbon")
            for (auto& tabs : ribbon->inside) if (tabs->plainName() == "tabs") return tabs.get();
        return nullptr;
      };
      for (auto* ribbon : ribbons)
      {
        auto part = ribbon->finished();
        auto* more = tabs(*part);
        if (!whole || (!tabs(*whole) && more)) whole = part;
        else if (more) for (auto& tab : more->inside) tabs(*whole)->inside.push_back(tab);
      }
      string text;
      if (whole) write(*whole, text);
      return text;
    }

    /// A long text goes as an array of texts.
    ExcelObj inPieces(const wstring& text)
    {
      if (text.size() <= kPiece) return ExcelObj(text);
      const auto count = (text.size() + kPiece - 1) / kPiece;
      ExcelArrayBuilder pieces((ExcelObj::row_t)count, 1, text.size());
      for (size_t i = 0; i < count; ++i) pieces((ExcelObj::row_t)i, 0) = text.substr(i * kPiece, kPiece);
      return pieces.toExcelObj();
    }

    /// A task pane of the host's. What an add-in puts into one on Windows is a window or an ActiveX control, which no other
    /// system has: the pane is there with its title and its place, and empty.
    class Pane : public ICustomTaskPane
    {
    public:
      Pane(const string& xll, const wchar_t* title) : _xll(xll), _title(title)
      {
        static int count = 0;
        _name = L"xlOil" + std::to_wstring(++count);
        shown()[_xll].panes.push_back(this);
        place("\"visible\":false");
        call(L"html:<!doctype html><title></title>");
      }
      ~Pane() override { destroy(); }

      IDispatch* content() const override { XLO_THROW("What is in a task pane is a COM control, on Windows only"); }
      ExcelWindow window() const override { return ExcelWindow(); }
      void setVisible(bool visible) override { if (visible != _visible) { place(visible ? "\"visible\":true" : "\"visible\":false"); _visible = visible; } }
      bool getVisible() override { return _visible; }
      std::pair<int, int> getSize() override { return { _width, _height }; }
      void setSize(int width, int height) override
      {
        // The host counts in points.
        place("\"width\":" + std::to_string(width * 3 / 4) + ",\"height\":" + std::to_string(height * 3 / 4));
        _width = width;
        _height = height;
      }
      DockPosition getPosition() const override { return _position; }
      void setPosition(DockPosition position) override
      {
        static const char* const names[] = { "left", "top", "right", "bottom", "floating" };
        place(string("\"dock\":\"") + names[position] + "\"");
        _position = position;
      }
      wstring getTitle() const override { return _title; }
      void listen(const std::shared_ptr<ICustomTaskPaneEvents>& events) override { _events = events; }
      void attach(size_t, bool) override { XLO_THROW("A window can go into a task pane on Windows only"); }
      void destroy() override
      {
        if (_gone) return;
        _gone = true;
        auto& all = shown()[_xll].panes;
        all.erase(std::remove(all.begin(), all.end(), this), all.end());
        if (_events) _events->onDestroy();
        try { call(L""); }
        catch (const std::exception& e) { XLO_DEBUG("A task pane was closed late: {0}", e.what()); }
      }

      void hear()
      {
        for (;;)
        {
          const auto [event, status] = tryCallExcel(xlDnaPane, _name);
          if (status != 0 || !event.isType(ExcelType::Str) || event.toString().empty()) return;
          auto what = told(event.toString());
          if (what["event"] != "placed") continue;
          const bool visible = what["visible"] == "true";
          const auto position = what["dock"] == "floating" ? Floating : what["dock"] == "left" ? Left : what["dock"] == "top" ? Top : what["dock"] == "bottom" ? Bottom : Right;
          if (const auto width = atof(what["width"].c_str())) _width = (int)(width * 4 / 3);
          if (const auto height = atof(what["height"].c_str())) _height = (int)(height * 4 / 3);
          const bool shownOrHidden = visible != _visible, moved = position != _position;
          _visible = visible;
          _position = position;
          if (_events && shownOrHidden) _events->onVisible(visible);
          if (_events && moved) _events->onDocked();
        }
      }

    private:
      void call(const wstring& what)
      {
        const auto [answer, status] = tryCallExcel(xlDnaPane, _name, _title, what, addinMacro(_xll, L"Ribbon"));
        if (status != 0) XLO_THROW("This host has no task panes for add-ins, or it was asked outside a command");
      }
      void place(const string& what) { call(L"place:" + utf8ToUtf16("{" + what + "}")); }

      string _xll;
      wstring _name, _title;
      bool _visible = false, _gone = false;
      int _width = 320, _height = 400;
      DockPosition _position = Right;
      std::shared_ptr<ICustomTaskPaneEvents> _events;
    };

    class HostAddin : public IComAddin
    {
    public:
      HostAddin(const string& xll, const wchar_t* name) : _xll(xll), _name(name) {}
      ~HostAddin() { close(); }

      const wchar_t* progid() const override { return _name.c_str(); }
      void connect(const wchar_t* xml, const RibbonMap& mapper) override
      {
        if (_connected) return;
        if (xml && *xml)
        {
          _ribbon = std::make_unique<Ribbon>(xml, mapper);
          shown()[_xll].ribbons.push_back(_ribbon.get());
          change(_xll);
        }
        _connected = true;
      }
      void disconnect() override
      {
        if (!_connected) return;
        _connected = false;
        for (auto& [name, pane] : _panes) pane->destroy();
        _panes.clear();
        if (!_ribbon) return;
        auto& all = shown()[_xll].ribbons;
        all.erase(std::remove(all.begin(), all.end(), _ribbon.get()), all.end());
        _ribbon.reset();
        change(_xll);
      }
      void ribbonInvalidate(const wchar_t* controlId) const override
      {
        if (!_ribbon) return;
        _ribbon->forget(controlId ? utf16ToUtf8(controlId) : string());
        change(_xll);
      }
      /// The person chooses the tab here.
      bool ribbonActivate(const wchar_t*) const override { return false; }
      std::shared_ptr<ICustomTaskPane> createTaskPane(const wchar_t* name, const ExcelWindow*, const wchar_t* progId) override
      {
        if (progId && *progId) XLO_THROW(L"The control {} is a COM control, on Windows only", progId);
        auto pane = std::make_shared<Pane>(_xll, name);
        _panes.emplace(name, pane);
        return pane;
      }
      const TaskPaneMap& panes() const override { return _panes; }
      void close() noexcept override
      {
        try { disconnect(); }
        catch (const std::exception& e) { XLO_ERROR("ComAddin failed to close: {0}", e.what()); }
      }

    private:
      string _xll;
      wstring _name;
      bool _connected = false;
      std::unique_ptr<Ribbon> _ribbon;
      TaskPaneMap _panes;
    };
  }

  /// The XLL that the host runs now.
  string runningAddin()
  {
    const auto [name, status] = tryCallExcel(msxll::xlGetName);
    return status == 0 && name.isType(ExcelType::Str) ? utf16ToUtf8(name.toString()) : string();
  }

  void ribbonsAreServedBy(bool (*serve)(const string& xll, bool closed)) { theOtherServer = serve; }

  /// The host took the ribbon of an XLL away with it.
  void closeRibbon(const string& xll)
  {
    shown().erase(xll);
    if (theOtherServer) theOtherServer(xll, true);
  }

  std::shared_ptr<IComAddin> makeComAddin(const wchar_t* name, const wchar_t* /*description*/)
  {
    if (!name || !*name) XLO_THROW("Com add-in name must be provided");
    return std::make_shared<HostAddin>(runningAddin(), name);
  }

  void runComSetupOnXllOpen(const std::function<void()>& func)
  {
    const auto xll = runningAddin();
    // In a macro of the same XLL, when it is open.
    if (addinMacro(xll, L"").empty()) return func();
    shown()[xll].waiting.push_back(func);
    ringMacro(addinMacro(xll, L"ShowRibbon"));
  }

  ExcelObj variantToExcelObj(const VARIANT& variant, bool)
  {
    switch (variant.vt)
    {
    case VT_EMPTY: case VT_NULL: return ExcelObj(ExcelType::Nil);
    case VT_BOOL: return ExcelObj(variant.boolVal != 0);
    case VT_I2: return ExcelObj((int)variant.iVal);
    case VT_I4: case VT_INT: return ExcelObj((int)variant.lVal);
    case VT_I8: return ExcelObj((double)variant.llVal);
    case VT_R4: return ExcelObj((double)variant.fltVal);
    case VT_R8: return ExcelObj(variant.dblVal);
    case VT_BSTR: return ExcelObj(std::wstring_view(variant.bstrVal, SysStringLen(variant.bstrVal)));
    default: XLO_THROW("A VARIANT of type {0} can't be converted on Linux", variant.vt);
    }
  }

  void excelObjToVariant(VARIANT* v, const ExcelObj& obj)
  {
    VariantInit(v);
    switch (obj.type())
    {
    case ExcelType::Num: v->vt = VT_R8; v->dblVal = obj.get<double>(); break;
    case ExcelType::Int: v->vt = VT_I4; v->lVal = obj.get<int>(); break;
    case ExcelType::Bool: v->vt = VT_BOOL; v->boolVal = obj.get<bool>() ? VARIANT_TRUE : VARIANT_FALSE; break;
    case ExcelType::Str: { const auto text = obj.toString(); v->vt = VT_BSTR; v->bstrVal = SysAllocStringLen(text.c_str(), (unsigned)text.size()); break; }
    case ExcelType::Missing: case ExcelType::Nil: break;
    default: XLO_THROW("An array, a range or an error can't be a VARIANT on Linux");
    }
  }
}

/// The macro of an XLL runs: after the person used its ribbon or a pane, and when the ribbon is to be shown.
extern "C" __attribute__((visibility("default"))) short xloilRibbon()
{
  using namespace xloil;
  try
  {
    const auto xll = runningAddin();
    const auto found = shown().find(xll);
    if (found == shown().end()) return !theOtherServer || theOtherServer(xll, false);
    auto& own = found->second;
    for (auto waiting = std::move(own.waiting); const auto& work : waiting)
    {
      try { work(); }
      catch (const std::exception& e) { XLO_ERROR("The add-in's setup: {0}", e.what()); }
    }
    // Once a Python file has a ribbon, all that happens on it is for that one.
    if (own.ribbons.empty() && !own.changed && theOtherServer) theOtherServer(xll, false);
    else
      for (;;)
      {
        const auto [event, status] = tryCallExcel(xlDnaRibbon);
        if (status != 0 || !event.isType(ExcelType::Str) || event.toString().empty()) break;
        const auto what = told(event.toString());
        const auto id = what.count("id") ? what.at("id") : string();
        // A built-in control has the same id in every ribbon.
        auto ribbons = own.ribbons;
        std::stable_partition(ribbons.begin(), ribbons.end(), [&](auto* one) { return one->owns(id); });
        for (auto* ribbon : ribbons) if (ribbon->hear(what) || ribbon->hearInMenus(what)) break;
      }
    for (auto* pane : std::vector<Pane*>(own.panes)) pane->hear();
    if (!own.changed) return 1;
    own.changed = false;
    const auto [answer, status] = tryCallExcel(xlDnaRibbon, inPieces(utf8ToUtf16(joined(own.ribbons))), addinMacro(xll, L"Ribbon"));
    if (status != 0 || !answer.isType(ExcelType::Bool) || !answer.get<bool>()) XLO_ERROR("This host has no ribbon for add-ins");
    return 1;
  }
  catch (const std::exception& e) { XLO_ERROR("The ribbon: {0}", e.what()); return 0; }
}

/// The same as a posted macro, which the host gives a number.
extern "C" __attribute__((visibility("default"))) void xloilShowRibbon(double) { xloilRibbon(); }
