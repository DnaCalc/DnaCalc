// The custom task panes of a COM add-in without COM: Office's ICTPFactory and its CustomTaskPane, over DNA Calc's own C API
// function xlDnaPane (crates/calc-xll-abi/include/xlcall.h).
//
// In Excel a pane's content is an ActiveX control, for a .NET add-in a UserControl of Windows Forms that its setup registered.
// Neither is here. What a pane can show is a control of the library DnaCalc.Forms (crates/calc-form-pane/dotnet/Forms), which
// the add-in brings along. The two meet by .NET's own types and by names only, as the add-in's library may be another version:
//  - AppContext's data "DnaCalc.Forms.Connect" has for each add-in's load context a function, which takes what is to be run after the person
//    did something in a pane, and gives `show(name, title, content)` and `next(name)`, the next thing that happened, or null;
//  - the control has `PaneName`, `ShowInPane(title)`, `ClosePane()` and the property `PaneClosed`, called when the person closes it.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using System.Text.Json;
using ExcelDna.Integration;
using Microsoft.Office.Interop.Excel;

namespace DnaCalc.ComAddIns
{
    /// <summary>Office's ICTPFactory, which the add-in gets in CTPFactoryAvailable.</summary>
    public sealed class PaneFactory
    {
        const string Key = "DnaCalc.Forms.Connect";
        /// <summary>DNA Calc runs it after each thing that the person does in a pane.</summary>
        const string Command = "_COM.ADDIN.PANE";
        const int XlDnaPane = 0x4000 | 0x0D4F;
        // The longest text of the C API is 32767 long.
        const int Piece = 32000;

        static readonly List<Action> s_told = new List<Action>();
        static readonly List<TaskPane> s_panes = new List<TaskPane>();

        readonly Assembly _addin;
        readonly object _application;
        internal readonly object Face;

        internal PaneFactory(Assembly addin, object application)
        {
            _addin = addin;
            _application = application;
            Face = ComFace.Own(this, "ICTPFactory");
        }

        /// <summary>Let the controls of this add-in show themselves.</summary>
        internal static void Connect()
        {
            ConditionalWeakTable<AssemblyLoadContext, Func<Action, object[]>> all;
            lock (typeof(AppContext))
            {
                all = AppContext.GetData(Key) as ConditionalWeakTable<AssemblyLoadContext, Func<Action, object[]>>;
                if (all == null) AppContext.SetData(Key, all = new ConditionalWeakTable<AssemblyLoadContext, Func<Action, object[]>>());
            }
            all.AddOrUpdate(AssemblyLoadContext.GetLoadContext(typeof(PaneFactory).Assembly), told =>
            {
                s_told.Add(told);
                return new object[] { (Action<string, string, string>)Show, (Func<string, string>)Next };
            });
        }

        public object CreateCTP(string CTPAxID, string CTPTitle, object CTPParentWindow = null)
        {
            Type type = Named(CTPAxID) ?? throw new COMException($"{CTPAxID} is not a class of this add-in. A pane can't show other ActiveX controls here." + ComAddIn.Missing(_addin), unchecked((int)0x800401F3));
            if (type.GetMethod("ShowInPane", new[] { typeof(string) }) == null)
                throw new COMException($"{type.FullName} can't be shown in a pane here: it is not a control of DnaCalc.Forms.", unchecked((int)0x80004002));
            var pane = new TaskPane(Activator.CreateInstance(type), CTPTitle, _application,
                CTPParentWindow is null or Missing ? ((IComFace)_application).Invoke("ActiveWindow", ComCall.Get, Array.Empty<object>()) : CTPParentWindow);
            s_panes.Add(pane);
            return pane.Face;
        }

        // A class's ProgID is its full name when it gives no other. The add-in's own library comes first, then those beside it.
        Type Named(string id)
        {
            AssemblyLoadContext context = AssemblyLoadContext.GetLoadContext(_addin);
            foreach (AssemblyName one in _addin.GetReferencedAssemblies())
                try { context.LoadFromAssemblyName(one); }
                catch (Exception why) when (why is System.IO.IOException or BadImageFormatException) { }
            Guid? guid = Guid.TryParse(id, out Guid read) ? read : null;
            return new[] { _addin }.Concat(context.Assemblies.Where(one => one != _addin && !one.IsDynamic)).SelectMany(ComFace.Types)
                .Where(one => one.IsClass && !one.IsAbstract)
                .FirstOrDefault(one => guid != null ? ComFace.IdOf(one) == guid
                    : id.Equals(ProgId(one) ?? one.FullName, StringComparison.OrdinalIgnoreCase));
        }

        static string ProgId(Type type)
        {
            try { return type.GetCustomAttribute<ProgIdAttribute>()?.Value; }
            // An attribute that .NET has on Windows only.
            catch (TypeLoadException) { return null; }
        }

        internal static void Show(string name, string title, string content)
        {
            object pieces = content;
            if (content.Length > Piece)
            {
                var column = new object[(content.Length + Piece - 1) / Piece, 1];
                for (int i = 0; i < column.Length; i++) column[i, 0] = content.Substring(i * Piece, Math.Min(Piece, content.Length - i * Piece));
                pieces = column;
            }
            XlCall.Excel(XlDnaPane, name, title, pieces, Command);
        }

        /// <summary>Tell where a pane is to be. A DNA Calc that can't place panes says no, and shows it where it shows all.</summary>
        internal static void Place(string name, string title, string place) => XlCall.TryExcel(XlDnaPane, out _, name, title, "place:" + place, Command);

        static string Next(string name)
        {
            while (true)
            {
                object told = XlCall.Excel(XlDnaPane, name);
                string json = told is object[,] pieces ? string.Concat(pieces.Cast<object>()) : told as string;
                if (string.IsNullOrEmpty(json)) return null;
                if (!json.StartsWith("{\"event\":\"placed\"", StringComparison.Ordinal)) return json;
                s_panes.Find(one => one.Name == name)?.Placed(json);
            }
        }

        [ExcelCommand(Name = Command)]
        public static void PaneEvent()
        {
            foreach (Action one in s_told.ToArray()) one();
        }

        internal static void Gone(TaskPane pane) => s_panes.Remove(pane);

        internal static void CloseAll()
        {
            foreach (TaskPane one in s_panes.ToArray()) one.Delete();
        }
    }

    /// <summary>Office's CustomTaskPane.</summary>
    public sealed class TaskPane : IHeard
    {
        const int Left = 0, Top = 1, Right = 2, Bottom = 3, Floating = 4;
        static readonly string[] s_places = { "left", "top", "right", "bottom", "floating" };
        static readonly string[] s_restricts = { "none", "noChange", "noHorizontal", "noVertical" };

        internal readonly object Face;
        internal readonly string Name;
        readonly object _control;
        readonly Dictionary<string, Delegate> _handlers = new Dictionary<string, Delegate>();
        bool _visible, _deleted;
        int _dock = Right, _restrict, _width, _height;

        internal TaskPane(object control, string title, object application, object window)
        {
            (_control, Title, Application, Window) = (control, title, application, window);
            Name = (string)Of("PaneName").GetValue(control);
            Of("PaneClosed").SetValue(control, (Action)(() => Shown(false)));
            Face = ComFace.Own(this, "CustomTaskPane");
        }

        PropertyInfo Of(string name) => _control.GetType().GetProperty(name) ?? throw new COMException($"{_control.GetType().FullName} has no {name}: its DnaCalc.Forms doesn't fit this DNA Calc.");

        public string Title { get; }
        public object Application { get; }
        public object Window { get; }
        public object ContentControl => _control;

        public bool Visible
        {
            get => _visible;
            set
            {
                There();
                if (value == _visible) return;
                if (value)
                {
                    // Its place first, so that it doesn't jump.
                    Place();
                    Do("ShowInPane", Title);
                }
                else Do("ClosePane");
                Shown(value);
            }
        }

        public object DockPosition
        {
            get => _dock;
            set
            {
                There();
                int dock = Convert.ToInt32(value, CultureInfo.InvariantCulture);
                if (dock < Left || dock > Floating) throw new ArgumentException("The value does not fall within the expected range.");
                if (dock == _dock) return;
                _dock = dock;
                Place();
                Tell("DockPositionStateChange");
            }
        }

        public object DockPositionRestrict
        {
            get => _restrict;
            set
            {
                There();
                int restrict = Convert.ToInt32(value, CultureInfo.InvariantCulture);
                if (restrict < 0 || restrict >= s_restricts.Length) throw new ArgumentException("The value does not fall within the expected range.");
                _restrict = restrict;
                Place();
            }
        }

        // In points. Microsoft's description of the same members in VSTO: a pane at the side has no height of its own.
        public int Height
        {
            get => _dock is Left or Right ? 0 : _height;
            set
            {
                There();
                if (_dock is Left or Right) throw new COMException("The height of a pane at the left or right can't be set.", unchecked((int)0x80004005));
                _height = value;
                Place();
            }
        }

        public int Width
        {
            get => _dock is Top or Bottom ? 0 : _width;
            set
            {
                There();
                if (_dock is Top or Bottom) throw new COMException("The width of a pane at the top or bottom can't be set.", unchecked((int)0x80004005));
                _width = value;
                Place();
            }
        }

        public void Delete()
        {
            if (_deleted) return;
            if (_visible) Do("ClosePane");
            (_visible, _deleted) = (false, true);
            PaneFactory.Gone(this);
            (_control as IDisposable)?.Dispose();
        }

        void There()
        {
            if (_deleted) throw new COMException("The task pane has been deleted.", unchecked((int)0x80004005));
        }

        void Do(string method, params object[] arguments)
        {
            MethodInfo found = _control.GetType().GetMethod(method, arguments.Select(one => one.GetType()).ToArray())
                ?? throw new MissingMethodException(_control.GetType().FullName, method);
            found.Invoke(_control, BindingFlags.DoNotWrapExceptions, null, arguments, null);
        }

        void Place()
        {
            var place = new Dictionary<string, object> { ["dock"] = s_places[_dock], ["restrict"] = s_restricts[_restrict] };
            if (_width > 0) place["width"] = _width;
            if (_height > 0) place["height"] = _height;
            PaneFactory.Place(Name, Title, JsonSerializer.Serialize(place));
        }

        /// <summary>The person moved the pane or changed its size.</summary>
        internal void Placed(string json)
        {
            JsonElement now = JsonDocument.Parse(json).RootElement;
            int Points(string name, int before) => now.TryGetProperty(name, out JsonElement one) ? (int)Math.Round(one.GetDouble()) : before;
            _width = Points("width", _width);
            _height = Points("height", _height);
            int dock = now.TryGetProperty("dock", out JsonElement at) ? Array.IndexOf(s_places, at.GetString()) : -1;
            if (dock >= 0 && dock != _dock)
            {
                _dock = dock;
                Tell("DockPositionStateChange");
            }
        }

        void Shown(bool visible)
        {
            if (_deleted || visible == _visible) return;
            _visible = visible;
            Tell("VisibleStateChange");
        }

        void IHeard.Listen(string name, Delegate handler) => _handlers[name] = Delegate.Combine(_handlers.GetValueOrDefault(name), handler);
        void IHeard.Ignore(string name, Delegate handler) => _handlers[name] = Delegate.Remove(_handlers.GetValueOrDefault(name), handler);

        void Tell(string name)
        {
            foreach (Delegate one in _handlers.GetValueOrDefault(name)?.GetInvocationList() ?? Array.Empty<Delegate>()) ComFace.Tell(one, new[] { Face });
        }
    }
}
