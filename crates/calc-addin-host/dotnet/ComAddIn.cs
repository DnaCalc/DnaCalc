// A .NET COM add-in without COM (docs/architecture/WINDOWS_COMPATIBILITY.md). On Windows its setup writes into the registry which class of
// which file Excel has to start. Here the person chooses the file, and this add-in, which DNA Calc loads for it, finds the
// class, starts it and calls it in the order in which Excel does.
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Runtime.Loader;
using ExcelDna.Integration;
using ExcelDna.Integration.CustomUI;
using ExcelDna.Integration.Extensibility;
using Microsoft.Office.Interop.Excel;

namespace DnaCalc.ComAddIns
{
    /// <summary>The add-in of the file that `comaddin.txt` names. The host of Excel-DNA's ribbons asks it for its ribbon and
    /// calls it back by name, through <see cref="IReflect"/>.</summary>
    public sealed class ComAddIn : ExcelRibbon, IReflect
    {
        static readonly Guid s_extensibility = new Guid("B65AD801-ABAF-11D0-BB8B-00A0C90F2744");
        static readonly Guid s_paneConsumer = new Guid("000C033E-0000-0000-C000-000000000046");
        static readonly Guid s_ribbonExtensibility = new Guid("000C0396-0000-0000-C000-000000000046");

        readonly List<Connected> _connected = new List<Connected>();
        Connected _ribbon;

        public override void OnConnection(object application, ext_ConnectMode mode, object self, ref Array custom)
        {
            string[] told = File.ReadAllLines(Path.Combine(Path.GetDirectoryName(ExcelDnaUtil.XllPath), "comaddin.txt"));
            string file = told[0];
            Framework(told[1]);
            try { Start(file, application, mode); }
            catch (Exception why)
            {
                // The person hears of it, and the whole error is in the error output.
                Console.Error.WriteLine(why);
                Exception first = why;
                while (first is TypeInitializationException && first.InnerException != null) first = first.InnerException;
                ComFace.Message(Path.GetFileName(file) + " could not start.\n\n" + first.Message, "COM add-in", 0x30);
            }
        }

        /// <summary>Microsoft's packages for what .NET Framework had built in. .NET's own System.Configuration refers to them, and looks where .NET
        /// itself is loaded, not in this add-in's context.</summary>
        static void Framework(string folder)
        {
            foreach (string name in new[] { "System.Configuration.ConfigurationManager", "System.Security.Cryptography.ProtectedData", "System.Diagnostics.EventLog" })
            {
                string library = Path.Combine(folder, name + ".dll");
                if (File.Exists(library) && AssemblyLoadContext.Default.Assemblies.All(one => one.GetName().Name != name))
                    AssemblyLoadContext.Default.LoadFromAssemblyPath(library);
            }
        }

        void Start(string file, object application, ext_ConnectMode mode)
        {
            PaneFactory.Connect();
            foreach (Type type in Classes(Open(file)))
            {
                application = ComFace.Anew(application);
                var one = new Connected(type, application);
                one.Tell("OnConnection", application, (int)mode, one.Entry);
                _connected.Add(one);
            }
            if (_connected.Count == 0) throw new InvalidOperationException(Path.GetFileName(file) + " has no class that is a COM add-in." + Missing(Open(file)));
        }

        /// <summary>The add-in's library, in the load context of this add-in. What it needs is looked for beside it.</summary>
        static Assembly Open(string file)
        {
            string folder = Path.GetDirectoryName(file);
            AssemblyLoadContext context = AssemblyLoadContext.GetLoadContext(typeof(ComAddIn).Assembly);
            // An add-in for today's .NET says in its .deps.json which of its libraries' files are for which system.
            AssemblyDependencyResolver listed = null;
            if (File.Exists(Path.ChangeExtension(file, ".deps.json")))
                try { listed = new AssemblyDependencyResolver(file); }
                catch (InvalidOperationException) { }
            if (listed != null) context.ResolvingUnmanagedDll += (_, name) => listed.ResolveUnmanagedDllToPath(name) is string place ? NativeLibrary.Load(place) : IntPtr.Zero;
            context.Resolving += (_, name) =>
            {
                if (listed?.ResolveAssemblyToPath(name) is string known) return context.LoadFromAssemblyPath(known);
                string place = string.IsNullOrEmpty(name.CultureName) ? folder : Path.Combine(folder, name.CultureName);
                string found = new[] { ".dll", ".exe" }.Select(end => Path.Combine(place, name.Name + end)).FirstOrDefault(File.Exists);
                return found == null ? null : context.LoadFromAssemblyPath(found);
            };
            return context.LoadFromAssemblyPath(file);
        }

        // Why some of its classes could not be loaded, which the add-in's own may be among.
        internal static string Missing(Assembly library)
        {
            try { library.GetTypes(); }
            catch (ReflectionTypeLoadException some)
            {
                return " Some of its classes could not be loaded: " + string.Join(" ", some.LoaderExceptions.Select(why => why.Message.Trim()).Distinct().Where(why => why.Length > 0).Take(3));
            }
            return "";
        }

        static IEnumerable<Type> Classes(Assembly library) =>
            ComFace.Types(library).Where(type => type.IsClass && !type.IsAbstract && type.IsVisible && type.GetConstructor(Type.EmptyTypes) != null
                && Interface(type, s_extensibility) != null && type.GetCustomAttribute<ComVisibleAttribute>()?.Value != false).ToList();

        internal static Type Interface(Type type, Guid id) => type.GetInterfaces().FirstOrDefault(one => ComFace.IdOf(one) == id);

        public override string GetCustomUI(string id)
        {
            string shown = null;
            foreach (Connected one in _connected)
            {
                if (Interface(one.Type, s_ribbonExtensibility) is not Type asks) continue;
                string xml = (string)one.Call(asks.GetMethod("GetCustomUI"), id);
                if (string.IsNullOrWhiteSpace(xml)) continue;
                // Excel shows a ribbon for each class. The host has one for the file.
                if (shown == null) (shown, _ribbon) = (xml, one);
                else Console.Error.WriteLine($"The ribbon of {one.Entry.ProgId} is not shown: {_ribbon.Entry.ProgId} in the same file has one.");
            }
            return shown;
        }

        public override void OnStartupComplete(ref Array custom)
        {
            // Microsoft doesn't say where in this order Excel calls it. Here it comes after the ribbon, as the last thing before the start is complete.
            foreach (Connected one in _connected)
            {
                if (Interface(one.Type, s_paneConsumer) is not Type asks) continue;
                try { one.Call(asks.GetMethod("CTPFactoryAvailable"), new PaneFactory(one.Type.Assembly, one.Entry.Application)); }
                catch (Exception why)
                {
                    // Its ribbon and its commands work without the pane.
                    Console.Error.WriteLine(why);
                    ComFace.Message(one.Entry.ProgId + " could not make its task pane.\n\n" + why.Message, "COM add-in", 0x30);
                }
            }
            All("OnStartupComplete");
        }

        public override void OnBeginShutdown(ref Array custom) => All("OnBeginShutdown");

        public override void OnDisconnection(ext_DisconnectMode mode, ref Array custom)
        {
            All("OnDisconnection", (int)mode);
            PaneFactory.CloseAll();
            _connected.Clear();
        }

        void All(string method, params object[] arguments)
        {
            foreach (Connected one in _connected)
            {
                try { one.Tell(method, arguments); }
                catch (Exception why) { Console.Error.WriteLine($"{one.Entry.ProgId}: {method}: {why}"); }
            }
        }

        // The ribbon's callbacks: a public method of the add-in's class, by its name in any case.
        object IReflect.InvokeMember(string name, BindingFlags flags, Binder binder, object target, object[] arguments, ParameterModifier[] modifiers, CultureInfo culture, string[] names) =>
            _ribbon.Callback(name, arguments);

        FieldInfo IReflect.GetField(string name, BindingFlags flags) => null;
        FieldInfo[] IReflect.GetFields(BindingFlags flags) => Array.Empty<FieldInfo>();
        MemberInfo[] IReflect.GetMember(string name, BindingFlags flags) => Array.Empty<MemberInfo>();
        MemberInfo[] IReflect.GetMembers(BindingFlags flags) => Array.Empty<MemberInfo>();
        MethodInfo IReflect.GetMethod(string name, BindingFlags flags) => null;
        MethodInfo IReflect.GetMethod(string name, BindingFlags flags, Binder binder, Type[] types, ParameterModifier[] modifiers) => null;
        MethodInfo[] IReflect.GetMethods(BindingFlags flags) => Array.Empty<MethodInfo>();
        PropertyInfo[] IReflect.GetProperties(BindingFlags flags) => Array.Empty<PropertyInfo>();
        PropertyInfo IReflect.GetProperty(string name, BindingFlags flags) => null;
        PropertyInfo IReflect.GetProperty(string name, BindingFlags flags, Binder binder, Type type, Type[] types, ParameterModifier[] modifiers) => null;
        Type IReflect.UnderlyingSystemType => typeof(ComAddIn);
    }

    /// <summary>One class of the file, started.</summary>
    sealed class Connected
    {
        internal readonly Type Type;
        internal readonly Entry Entry;
        readonly object _instance;
        readonly Type _extensibility;

        internal Connected(Type type, object application)
        {
            Type = type;
            Entry = new Entry(type, application);
            _extensibility = ComAddIn.Interface(type, new Guid("B65AD801-ABAF-11D0-BB8B-00A0C90F2744"));
            _instance = Made(() => Activator.CreateInstance(type));
        }

        /// <summary>Call a method of IDTExtensibility2. All of them end with the array `custom`.</summary>
        internal void Tell(string method, params object[] arguments)
        {
            // Excel's array starts at 1 and says there how Excel was started: 1 is by a person.
            Array custom = Array.CreateInstance(typeof(object), new[] { 1 }, new[] { 1 });
            custom.SetValue(1, 1);
            Call(_extensibility.GetMethod(method), arguments.Append(custom).ToArray());
        }

        internal object Call(MethodInfo method, params object[] arguments)
        {
            ParameterInfo[] parameters = method.GetParameters();
            object[] given = arguments.Select((one, i) => As(one, parameters[i].ParameterType)).ToArray();
            return Made(() => method.Invoke(_instance, given));
        }

        internal object Callback(string name, object[] arguments)
        {
            var named = Type.GetMethods(BindingFlags.Public | BindingFlags.Instance).Where(one => one.Name.Equals(name, StringComparison.OrdinalIgnoreCase));
            MethodInfo method = named.FirstOrDefault(one => one.GetParameters().Length == arguments.Length)
                ?? throw new MissingMethodException(Type.FullName, name);
            return Call(method, arguments);
        }

        static object As(object value, Type wanted)
        {
            if (wanted.IsByRef) wanted = wanted.GetElementType();
            value = value switch
            {
                IRibbonControl => ComFace.Own(value, "IRibbonControl"),
                IRibbonUI => ComFace.Own(value, "IRibbonUI"),
                Entry entry => entry.Face,
                PaneFactory panes => panes.Face,
                _ => value,
            };
            return value is Array ? value : ComFace.As(value, wanted);
        }

        // The add-in's own exception says more than the one that .NET wraps around it.
        static object Made(Func<object> make)
        {
            try { return make(); }
            catch (TargetInvocationException why)
            {
                System.Runtime.ExceptionServices.ExceptionDispatchInfo.Throw(why.InnerException);
                throw;
            }
        }
    }

    /// <summary>The add-in as Excel lists it in Application.COMAddIns. The add-in gets it when it is connected, and can put an object in
    /// it for others.</summary>
    public sealed class Entry
    {
        internal readonly object Face;

        internal Entry(Type type, object application)
        {
            ProgId = type.GetCustomAttribute<ProgIdAttribute>()?.Value ?? type.FullName;
            Guid = type.GUID.ToString("B").ToUpperInvariant();
            Description = ProgId;
            Application = application;
            Face = ComFace.Own(this, "COMAddIn") ?? this;
        }

        public string Description { get; set; }
        public string ProgId { get; }
        public string Guid { get; }
        public bool Connect { get; set; } = true;
        public object Object { get; set; }
        public object Application { get; }
        public object Parent => Application;
        public int Creator => 0x5843454C;
    }
}
