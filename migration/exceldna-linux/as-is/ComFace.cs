// An experiment (Govert, 25 December 2026), not wired into anything: Excel's objects for an add-in that was compiled for
// Windows against Microsoft.Office.Interop.Excel and is loaded here as it is.
//
// Such an add-in calls COM interfaces: those of the interop library, or copies of the ones it uses that the compiler embedded
// in the add-in ("Embed Interop Types"). Without COM they are ordinary .NET interfaces, so an object can be made that
// implements them. Each call then goes by its member's name to DNA Calc's own object, as `dynamic` already does.
using System;
using System.Collections;
using System.Collections.Generic;
using System.Dynamic;
using System.Linq;
using System.Linq.Expressions;
using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.InteropServices;

namespace Microsoft.Office.Interop.Excel
{
    public class ComFace : DispatchProxy, IDynamicMetaObjectProvider
    {
        const string Names = "Microsoft.Office.Interop.Excel.";
        static readonly Dictionary<string, Type> s_faces = new Dictionary<string, Type>();
        static readonly Dictionary<Assembly, Dictionary<string, Type>> s_interfaces = new Dictionary<Assembly, Dictionary<string, Type>>();
        static readonly Lazy<ModuleBuilder> s_made = new Lazy<ModuleBuilder>(() =>
            AssemblyBuilder.DefineDynamicAssembly(new AssemblyName("DnaCalc.Excel.Faces"), AssemblyBuilderAccess.Run).DefineDynamicModule("faces"));

        internal ExcelObject Held;

        /// <summary>The object with the interfaces that the loaded add-in has for it, or itself when it has none.</summary>
        internal static object Of(object value)
        {
            if (!(value is ExcelObject held)) return value;
            Type face = Face(held.GetType().Name);
            if (face == null) return value;
            var proxy = (ComFace)DispatchProxy.Create(face, typeof(ComFace));
            proxy.Held = held;
            return proxy;
        }

        internal static ExcelObject Behind(object value) => (value as ComFace)?.Held ?? value as ExcelObject;

        // Each library of an add-in has its own copy of an embedded interface, so the object implements them all.
        static Type Face(string name)
        {
            lock (s_faces)
            {
                var context = System.Runtime.Loader.AssemblyLoadContext.GetLoadContext(typeof(ComFace).Assembly);
                bool news = false;
                // With LoadFromBytes the add-in is in the same context or, on some paths, in one of its own.
                foreach (Assembly one in context.Assemblies.Concat(AppDomain.CurrentDomain.GetAssemblies()).Distinct().ToArray())
                {
                    if (one.IsDynamic || s_interfaces.ContainsKey(one) || one == typeof(ComFace).Assembly) continue;
                    news = true;
                    s_interfaces[one] = Interfaces(one);
                }
                if (news) s_faces.Clear();
                if (s_faces.TryGetValue(name, out Type known)) return known;
                Type[] all = s_interfaces.Values.SelectMany(i => new[] { name, "_" + name }.Select(n => i.TryGetValue(n, out Type t) ? t : null)
                    .Where(t => t != null)).ToArray();
                // Worksheet derives from _Worksheet: the first is enough where a library has it.
                all = all.Where(t => !all.Any(other => other != t && t.IsAssignableFrom(other))).ToArray();
                if (all.Length > 1)
                {
                    TypeBuilder joined = s_made.Value.DefineType($"{name}{s_made.Value.GetTypes().Length}",
                        TypeAttributes.Public | TypeAttributes.Interface | TypeAttributes.Abstract, null, all);
                    all = new[] { joined.CreateType() };
                }
                return s_faces[name] = all.FirstOrDefault();
            }
        }

        static Dictionary<string, Type> Interfaces(Assembly one)
        {
            bool interop = one.GetName().Name == "Microsoft.Office.Interop.Excel";
            // A framework library has none, and asking it for its types costs time.
            if (!interop && !one.GetReferencedAssemblies().Any(r => r.Name == "ExcelDna.Integration" || r.Name == "mscorlib"))
                return new Dictionary<string, Type>();
            // Not GetTypes: a Visual Basic library for .NET Framework has classes of its own (My.Computer) that .NET can't load.
            return one.GetExportedTypes().Where(t => t.IsInterface && t.FullName.StartsWith(Names, StringComparison.Ordinal)
                    && (interop || t.IsDefined(typeof(TypeIdentifierAttribute), false)))
                .ToDictionary(t => t.Name);
        }

        protected override object Invoke(MethodInfo method, object[] arguments)
        {
            string name = method.Name;
            arguments = arguments ?? Array.Empty<object>();
            object answer = null;
            if (name == "GetEnumerator") return Each();
            if (method.IsSpecialName && name.StartsWith("get_", StringComparison.Ordinal)) answer = Held.Get(name.Substring(4), arguments);
            else if (method.IsSpecialName && (name.StartsWith("set_", StringComparison.Ordinal) || name.StartsWith("let_", StringComparison.Ordinal)))
                Held.Put(name.Substring(4), arguments);
            else if (method.IsSpecialName && (name.StartsWith("add_", StringComparison.Ordinal) || name.StartsWith("remove_", StringComparison.Ordinal)))
                throw new NotSupportedException($"The event {name.Substring(name.IndexOf('_') + 1)} of an add-in compiled for Windows.");
            else answer = Held.Call(name, arguments);
            return As(answer, method.ReturnType);
        }

        internal static object As(object value, Type wanted)
        {
            if (wanted == typeof(void)) return null;
            value = Of(value);
            if (value == null || wanted.IsInstanceOfType(value)) return value;
            if (wanted.IsEnum) return Enum.ToObject(wanted, Convert.ToInt32(value));
            if (value is IConvertible && wanted.IsValueType || wanted == typeof(string)) return Convert.ChangeType(value, wanted, System.Globalization.CultureInfo.InvariantCulture);
            return value;
        }

        IEnumerator Each()
        {
            IEnumerator<object> items = Held.Items();
            while (items.MoveNext()) yield return Of(items.Current);
        }

        // `dynamic`: C#'s binder asks the object behind.
        public DynamicMetaObject GetMetaObject(Expression parameter) => new Meta(parameter, this);
        sealed class Meta : DynamicMetaObject
        {
            readonly DynamicMetaObject _inner;
            internal Meta(Expression e, ComFace face) : base(e, BindingRestrictions.Empty, face) =>
                _inner = ((IDynamicMetaObjectProvider)face.Held).GetMetaObject(Expression.Field(Expression.Convert(e, typeof(ComFace)), typeof(ComFace), nameof(Held)));
            DynamicMetaObject With(DynamicMetaObject m) => new DynamicMetaObject(m.Expression, BindingRestrictions.GetTypeRestriction(Expression, Value.GetType()).Merge(m.Restrictions));
            public override DynamicMetaObject BindGetMember(GetMemberBinder b) => With(_inner.BindGetMember(b));
            public override DynamicMetaObject BindSetMember(SetMemberBinder b, DynamicMetaObject v) => With(_inner.BindSetMember(b, v));
            public override DynamicMetaObject BindInvokeMember(InvokeMemberBinder b, DynamicMetaObject[] a) => With(_inner.BindInvokeMember(b, a));
            public override DynamicMetaObject BindGetIndex(GetIndexBinder b, DynamicMetaObject[] i) => With(_inner.BindGetIndex(b, i));
        }
    }
}
