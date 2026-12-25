// Excel's objects for an add-in that was compiled for Windows and is loaded here as it is: only with Windows compatibility on
// (docs/architecture/WINDOWS_COMPATIBILITY.md).
//
// Such an add-in calls COM interfaces: those of an interop library that it brings along or that we stand in for, or copies of
// the ones it uses, which the compiler embedded in the add-in ("Embed Interop Types"). Without COM they are ordinary .NET
// interfaces, so a class can be made that implements them all. As with COM, an interface is known by its GUID. Each call then goes by its
// member's name to DNA Calc's own object.
//
// The class has the members as public ones too. So code that asks by name finds them: `dynamic`, Visual Basic's late binding
// and `application.GetType().InvokeMember("Run", ...)`, which many COM add-ins use to work with every version of Excel.
#if WINDOWS_COMPATIBILITY
using System;
using System.Collections;
using System.Collections.Generic;
using System.Dynamic;
using System.Globalization;
using System.Linq;
using System.Linq.Expressions;
using System.Reflection;
using System.Reflection.Emit;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;

namespace Microsoft.Office.Interop.Excel
{
    /// <summary>What a call through an interface does: the made classes hand each one to <see cref="IComFace.Invoke"/>.</summary>
    public enum ComCall { Method, Get, Put, Listen, Ignore, Each }

    public interface IComFace
    {
        object Invoke(string name, ComCall how, object[] arguments);
    }

    /// <summary>An object of the workbook program with the interfaces that the loaded add-in has for it.</summary>
    public abstract class ExcelFace : ExcelObject, IComFace
    {
        protected ExcelFace(ExcelObject held) : base(held) { }

        public object Invoke(string name, ComCall how, object[] arguments)
        {
            switch (how)
            {
                case ComCall.Get: return Get(name, arguments);
                // `sheet.Cells[1, 2] = 3`: what is set is an item of the range.
                case ComCall.Put when name == "Cells": ((ExcelObject)Get(name)).Put("Item", arguments); return null;
                case ComCall.Put: Put(name, arguments); return null;
                case ComCall.Listen: Listen(name, (Delegate)arguments[0]); return null;
                case ComCall.Ignore: Ignore(name, (Delegate)arguments[0]); return null;
                case ComCall.Each: return Each();
                default: return Call(name, arguments);
            }
        }

        IEnumerator Each()
        {
            IEnumerator<object> items = Items();
            while (items.MoveNext()) yield return ComFace.Of(items.Current);
        }

        /// <summary>`dynamic` finds the members by name alone. What the class declares would only confuse the compiler.</summary>
        public override DynamicMetaObject GetMetaObject(Expression parameter) => new LateFace(parameter, this, base.GetMetaObject(parameter));

        public DynamicObject Late => _late ??= new Late(this);
        DynamicObject _late;
    }

    /// <summary>Hands what `dynamic` asks of an object to its <see cref="ExcelFace.Late"/>.</summary>
    sealed class LateFace : DynamicMetaObject
    {
        readonly DynamicMetaObject _own, _late;

        internal LateFace(Expression parameter, ExcelFace face, DynamicMetaObject own) : base(parameter, BindingRestrictions.Empty, face)
        {
            _own = own;
            _late = face.Late.GetMetaObject(Expression.Property(Expression.Convert(parameter, typeof(ExcelFace)), nameof(ExcelFace.Late)));
        }

        // The rule holds for objects of this class only, and asks that before anything else of them.
        DynamicMetaObject Only(DynamicMetaObject bound) =>
            new DynamicMetaObject(bound.Expression, BindingRestrictions.GetTypeRestriction(Expression, LimitType).Merge(bound.Restrictions));

        public override DynamicMetaObject BindGetMember(GetMemberBinder binder) => Only(_late.BindGetMember(binder));
        public override DynamicMetaObject BindSetMember(SetMemberBinder binder, DynamicMetaObject value) => Only(_late.BindSetMember(binder, value));
        public override DynamicMetaObject BindInvokeMember(InvokeMemberBinder binder, DynamicMetaObject[] arguments) => Only(_late.BindInvokeMember(binder, arguments));
        public override DynamicMetaObject BindGetIndex(GetIndexBinder binder, DynamicMetaObject[] indexes) => Only(_late.BindGetIndex(binder, indexes));
        public override DynamicMetaObject BindSetIndex(SetIndexBinder binder, DynamicMetaObject[] indexes, DynamicMetaObject value) => Only(_late.BindSetIndex(binder, indexes, value));
        public override DynamicMetaObject BindConvert(ConvertBinder binder) => _own.BindConvert(binder);
    }

    /// <summary>An object as `dynamic` sees it.</summary>
    sealed class Late : DynamicObject
    {
        readonly ExcelFace _face;
        internal Late(ExcelFace face) => _face = face;

        public override bool TryGetMember(GetMemberBinder binder, out object result)
        {
            bool indexed = binder is IInvokeOnGetBinder on && !on.InvokeOnGet;
            result = indexed && ComFace.TakesArguments(_face.GetType(), binder.Name) ? new Indexed(_face, binder.Name) : ComFace.Of(_face.Get(binder.Name));
            return true;
        }

        public override bool TrySetMember(SetMemberBinder binder, object value)
        {
            _face.Put(binder.Name, value);
            return true;
        }

        public override bool TryInvokeMember(InvokeMemberBinder binder, object[] arguments, out object result)
        {
            result = ComFace.Of(_face.Call(binder.Name, ComFace.InOrder(_face.GetType(), binder.Name, binder.CallInfo, arguments)));
            return true;
        }

        public override bool TryGetIndex(GetIndexBinder binder, object[] indexes, out object result)
        {
            result = ComFace.Of(_face.Get("Item", indexes));
            return true;
        }

        public override bool TrySetIndex(SetIndexBinder binder, object[] indexes, object value)
        {
            _face.Put("Item", indexes.Append(value).ToArray());
            return true;
        }
    }

    /// <summary>`sheet.Range` in `sheet.Range["A1"]`, for `dynamic`.</summary>
    public sealed class Indexed : DynamicObject
    {
        readonly ExcelObject _of;
        readonly string _name;
        internal Indexed(ExcelObject of, string name) { _of = of; _name = name; }

        public override bool TryGetIndex(GetIndexBinder binder, object[] indexes, out object result)
        {
            result = ComFace.Of(_of.Get(_name, indexes));
            return true;
        }

        public override bool TrySetIndex(SetIndexBinder binder, object[] indexes, object value)
        {
            _of.Put(_name, indexes.Append(value).ToArray());
            return true;
        }
    }

    /// <summary>An object of ours that has events for the add-in.</summary>
    public interface IHeard
    {
        void Listen(string name, Delegate handler);
        void Ignore(string name, Delegate handler);
    }

    /// <summary>An object of ours, not the workbook's, for an add-in: a ribbon's control, a task pane, or the add-in's own entry in the list of
    /// COM add-ins. Its members are found by name.</summary>
    public abstract class OwnFace : IComFace
    {
        internal readonly object Held;
        protected OwnFace(object held) => Held = held;

        public object Invoke(string name, ComCall how, object[] arguments)
        {
            if (how == ComCall.Listen || how == ComCall.Ignore)
            {
                if (how == ComCall.Listen) ((IHeard)Held).Listen(name, (Delegate)arguments[0]);
                else ((IHeard)Held).Ignore(name, (Delegate)arguments[0]);
                return null;
            }
            BindingFlags flags = BindingFlags.Public | BindingFlags.Instance | BindingFlags.IgnoreCase |
                (how == ComCall.Get ? BindingFlags.GetProperty : how == ComCall.Put ? BindingFlags.SetProperty : BindingFlags.InvokeMethod);
            try { return Held.GetType().InvokeMember(name, flags, null, Held, arguments, CultureInfo.InvariantCulture); }
            catch (MissingMemberException)
            {
                throw new COMException("Object doesn't support this property or method: " + name, unchecked((int)0x800A01B6));
            }
            catch (TargetInvocationException why)
            {
                ExceptionDispatchInfo.Throw(why.InnerException);
                throw;
            }
        }
    }

    /// <summary>Makes the classes.</summary>
    public static class ComFace
    {
        const string Excel = "Microsoft.Office.Interop.Excel", Office = "office";
        static readonly Dictionary<(string, Type), ConstructorInfo> s_faces = new Dictionary<(string, Type), ConstructorInfo>();
        static readonly Dictionary<Assembly, ILookup<Guid, Type>> s_interfaces = new Dictionary<Assembly, ILookup<Guid, Type>>();
        static readonly HashSet<string> s_opened = new HashSet<string>();
        static AssemblyBuilder s_assembly;
        static ModuleBuilder s_module;
        static int s_made;

        /// <summary>The object with the interfaces that the loaded add-in has for it, or itself when it has none.</summary>
        public static object Of(object value) =>
            value is ExcelObject held && !(value is ExcelFace) ? Make(held.Kind, typeof(ExcelFace), held) ?? value : value;

        /// <summary>Shows a message box, with `MsgBox`'s numbers for the buttons and the answer. Where nobody can see one, as on a thread of the
        /// add-in or in a program without a window, the text goes to the error output, and the answer is the box's default button.</summary>
        public static int Message(string text, string title, int buttons)
        {
            try { return Convert.ToInt32(ExcelObject.Tell(text, title, buttons), CultureInfo.InvariantCulture); }
            catch (Exception)
            {
                Console.Error.WriteLine(title.Length == 0 ? text : title + ": " + text);
                int[] answers = new[] { new[] { 1 }, new[] { 1, 2 }, new[] { 3, 4, 5 }, new[] { 6, 7, 2 }, new[] { 6, 7 }, new[] { 4, 2 }, new[] { 2, 10, 11 }, new[] { 1 } }[buttons & 7];
                return answers[Math.Min(buttons >> 8 & 3, answers.Length - 1)];
            }
        }

        /// <summary>The same for an object that may have got its interfaces before the add-in's library was loaded.</summary>
        public static object Anew(object value) => value is ExcelObject held ? Make(held.Kind, typeof(ExcelFace), held) ?? value : value;

        /// <summary>`held` as the add-in's own `name`, an interface of Office's library such as `IRibbonControl`.</summary>
        public static object Own(object held, string name) => Make(name, typeof(OwnFace), held);

        internal static ExcelObject Behind(object value) => value as ExcelObject;

        /// <summary>The id and the tag of a ribbon's control, which an add-in passes on to a macro with `Application.Run`.</summary>
        internal static string Control(object value)
        {
            object held = value is OwnFace face ? face.Held : value;
            if (held == null || !held.GetType().GetInterfaces().Any(one => one.Name == "IRibbonControl")) return null;
            object Get(string name) => held.GetType().GetProperty(name)?.GetValue(held);
            return Get("Id") + "\n" + Get("Tag");
        }

        internal static bool TakesArguments(Type face, string name) =>
            face.GetMember(name, MemberTypes.Property, BindingFlags.Public | BindingFlags.Instance)
                .Any(one => ((PropertyInfo)one).GetMethod?.GetParameters() is { Length: > 0 } index && !index[0].IsDefined(typeof(ParamArrayAttribute)));

        /// <summary>The arguments of a call as its method has them, when some were given by name.</summary>
        internal static object[] InOrder(Type face, string name, CallInfo call, object[] arguments)
        {
            int named = call.ArgumentNames.Count;
            if (named == 0) return arguments;
            foreach (MethodInfo method in face.GetMethods().Where(one => one.Name == name))
            {
                string[] parameters = method.GetParameters().Select(one => one.Name).ToArray();
                int[] places = call.ArgumentNames.Select(one => Array.IndexOf(parameters, one)).ToArray();
                if (places.Contains(-1)) continue;
                object[] all = Enumerable.Repeat(Type.Missing, Math.Max(places.Max() + 1, arguments.Length - named)).ToArray();
                Array.Copy(arguments, all, arguments.Length - named);
                for (int i = 0; i < named; i++) all[places[i]] = arguments[arguments.Length - named + i];
                return all;
            }
            throw new COMException("Named argument not found: " + name, unchecked((int)0x80020004));
        }

        static object Make(string name, Type kind, object held)
        {
            if (name == null) return null;
            lock (s_faces)
            {
                if (Look()) s_faces.Clear();
                if (!s_faces.TryGetValue((name, kind), out ConstructorInfo made))
                {
                    Type[] all = Faces(name);
                    s_faces[(name, kind)] = made = all.Length == 0 ? null : Define(name, kind, all);
                }
                return made?.Invoke(new[] { held });
            }
        }

        /// <summary>Take note of the interfaces in assemblies that were loaded since.</summary>
        static bool Look()
        {
            var context = System.Runtime.Loader.AssemblyLoadContext.GetLoadContext(typeof(ComFace).Assembly);
            bool news = false;
            // Another add-in, or this one from before it was loaded again, has a context of its own with libraries of the same names.
            foreach (Assembly one in context.Assemblies.Concat(System.Runtime.Loader.AssemblyLoadContext.Default.Assemblies).ToArray())
            {
                if (one.IsDynamic || s_interfaces.ContainsKey(one) || one == typeof(ComFace).Assembly) continue;
                ILookup<Guid, Type> found = Interfaces(one);
                s_interfaces[one] = found;
                news |= found.Count > 0;
            }
            return news;
        }

        // Each library of an add-in has its own copy of an embedded interface, so the object implements them all.
        static Type[] Faces(string name)
        {
            var guids = new HashSet<Guid>();
            foreach (var (library, space) in new[] { (Excel, "Microsoft.Office.Interop.Excel."), (Office, "Microsoft.Office.Core.") })
            {
                Assembly described;
                try { described = Assembly.Load(new AssemblyName(library)); }
                catch (System.IO.IOException) { continue; }
                foreach (string full in new[] { space + name, space + "_" + name })
                    if (described.GetType(full) is Type type && IdOf(type) is Guid guid) guids.Add(guid);
                if (guids.Count > 0) break;
            }
            if (Look()) s_faces.Clear();
            Type[] all = guids.SelectMany(guid => s_interfaces.Values.SelectMany(one => one[guid])).ToArray();
            // Worksheet derives from _Worksheet: the first is enough where a library has it.
            return all.Where(t => !all.Any(other => other != t && t.IsAssignableFrom(other))).ToArray();
        }

        /// <summary>The GUID that an interface was given in its source. .NET makes one up for the others.</summary>
        public static Guid? IdOf(Type type)
        {
            try
            {
                foreach (CustomAttributeData one in type.GetCustomAttributesData())
                    if (one.AttributeType.FullName == "System.Runtime.InteropServices.GuidAttribute" &&
                        System.Guid.TryParse(one.ConstructorArguments[0].Value as string, out Guid guid)) return guid;
                return null;
            }
            // .NET has some attributes on Windows only, such as TypeLibTypeAttribute.
            catch (TypeLoadException) { return type.GUID; }
        }

        static ILookup<Guid, Type> Interfaces(Assembly one)
        {
            IEnumerable<Type> types = Enumerable.Empty<Type>();
            string name = one.GetName().Name;
            // A framework library has none, and asking it for its types costs time.
            if (!name.StartsWith("System.", StringComparison.Ordinal) && !name.StartsWith("ExcelDna.", StringComparison.Ordinal)
                && name != "System" && name != "mscorlib" && name != "netstandard")
                types = Types(one).Where(t => t.IsInterface);
            return types.Select(type => (type, guid: IdOf(type))).Where(one => one.guid != null).ToLookup(one => one.guid.Value, one => one.type);
        }

        // Some of a .NET Framework library's classes can't be loaded: those that derive from one that .NET hasn't got, as a Visual
        // Basic library's My.Computer does, or log4net's for System.Web. The others count.
        public static IEnumerable<Type> Types(Assembly one)
        {
            try { return one.GetTypes(); }
            catch (ReflectionTypeLoadException some) { return some.Types.Where(t => t != null); }
            catch (System.IO.IOException) { return Enumerable.Empty<Type>(); }
        }

        static ConstructorInfo Define(string name, Type kind, Type[] faces)
        {
            if (s_module == null)
            {
                s_assembly = AssemblyBuilder.DefineDynamicAssembly(new AssemblyName("DnaCalc.Excel.Faces"), AssemblyBuilderAccess.Run);
                s_module = s_assembly.DefineDynamicModule("faces");
            }
            TypeBuilder type = s_module.DefineType(name + (s_made++ == 0 ? "" : "_" + s_made), TypeAttributes.Public | TypeAttributes.Class, kind, faces);
            Type holds = kind == typeof(ExcelFace) ? typeof(ExcelObject) : typeof(object);
            ILGenerator il = type.DefineConstructor(MethodAttributes.Public, CallingConventions.Standard, new[] { holds }).GetILGenerator();
            il.Emit(OpCodes.Ldarg_0);
            il.Emit(OpCodes.Ldarg_1);
            il.Emit(OpCodes.Call, kind.GetConstructor(BindingFlags.NonPublic | BindingFlags.Instance, null, new[] { holds }, null));
            il.Emit(OpCodes.Ret);

            // The fullest description of a member comes first: a copy that the compiler embedded has only what the add-in uses.
            IEnumerable<Type> all = faces.Concat(faces.SelectMany(one => one.GetInterfaces())).Distinct();
            var seen = new HashSet<string>();
            var accessors = new Dictionary<string, (MethodBuilder Get, MethodBuilder Put, Type Type, Type[] Index)>();
            foreach (Type face in all.OrderBy(one => one.Assembly.GetName().Name == Excel || one.Assembly.GetName().Name == Office ? 0 : 1))
            {
                Open(face.Assembly);
                foreach (MethodInfo method in face.GetMethods())
                    if (!method.Name.StartsWith("_VtblGap", StringComparison.Ordinal)) Implement(type, method, seen, accessors);
            }
            foreach (var (named, one) in accessors)
            {
                PropertyBuilder property = type.DefineProperty(named.Substring(0, named.IndexOf('(')), PropertyAttributes.None, one.Type, one.Index);
                if (one.Get != null) property.SetGetMethod(one.Get);
                if (one.Put != null) property.SetSetMethod(one.Put);
            }
            AllowAnyCount(type, seen, accessors);
            return type.CreateType().GetConstructor(new[] { holds });
        }

        /// <summary>COM takes a call by name with any number of arguments, and a number for an enumeration's value. Reflection wants what the
        /// member declares. So each member is there once more with `params object[]`: `InvokeMember("Close", ..., new object[] { false })`.</summary>
        static void AllowAnyCount(TypeBuilder type, HashSet<string> seen, Dictionary<string, (MethodBuilder Get, MethodBuilder Put, Type Type, Type[] Index)> accessors)
        {
            var names = seen.Select(one => one.Substring(0, one.IndexOf('('))).Distinct()
                .Where(one => one != "GetEnumerator" && !new[] { "get_", "set_", "let_", "add_", "remove_" }.Any(start => one.StartsWith(start, StringComparison.Ordinal)));
            foreach (string name in names) Late(type, name, name, ComCall.Method, new[] { typeof(object[]) }, true);
            foreach (var one in accessors.GroupBy(one => one.Key.Substring(0, one.Key.IndexOf('('))))
            {
                if (one.Any(each => each.Value.Get != null))
                    type.DefineProperty(one.Key, PropertyAttributes.None, typeof(object), new[] { typeof(object[]) })
                        .SetGetMethod(Late(type, "get_" + one.Key, one.Key, ComCall.Get, new[] { typeof(object[]) }, true));
                // `sheet.Cells[1, 2] = 3`, whose value comes last.
                if (one.Key != "Cells" && one.All(each => each.Value.Put == null || each.Value.Index.Length == 0)) continue;
                foreach (int count in new[] { 0, 1, 2 })
                {
                    if (one.Any(each => each.Value.Put != null && each.Value.Index.Length == count)) continue;
                    Type[] all = Enumerable.Repeat(typeof(object), count + 1).ToArray();
                    type.DefineProperty(one.Key, PropertyAttributes.None, typeof(object), all.Skip(1).ToArray())
                        .SetSetMethod(Late(type, "set_" + one.Key, one.Key, ComCall.Put, all, false));
                }
            }
        }

        static MethodBuilder Late(TypeBuilder type, string name, string member, ComCall how, Type[] types, bool any)
        {
            MethodBuilder made = type.DefineMethod(name, MethodAttributes.Public | MethodAttributes.HideBySig, how == ComCall.Put ? typeof(void) : typeof(object), types);
            if (any)
                made.DefineParameter(1, ParameterAttributes.None, "arguments")
                    .SetCustomAttribute(new CustomAttributeBuilder(typeof(ParamArrayAttribute).GetConstructor(Type.EmptyTypes), Array.Empty<object>()));
            ILGenerator il = made.GetILGenerator();
            il.Emit(OpCodes.Ldarg_0);
            il.Emit(OpCodes.Ldstr, member);
            il.Emit(OpCodes.Ldc_I4, (int)how);
            if (any) il.Emit(OpCodes.Ldarg_1);
            else
            {
                il.Emit(OpCodes.Ldc_I4, types.Length);
                il.Emit(OpCodes.Newarr, typeof(object));
                for (int i = 0; i < types.Length; i++)
                {
                    il.Emit(OpCodes.Dup);
                    il.Emit(OpCodes.Ldc_I4, i);
                    il.Emit(OpCodes.Ldarg, i + 1);
                    il.Emit(OpCodes.Stelem_Ref);
                }
            }
            il.Emit(OpCodes.Ldtoken, typeof(object));
            il.Emit(OpCodes.Call, typeof(ComFace).GetMethod(nameof(Pass)));
            if (how == ComCall.Put) il.Emit(OpCodes.Pop);
            il.Emit(OpCodes.Ret);
            return made;
        }

        /// <summary>Let the made classes implement interfaces that an add-in keeps to itself.</summary>
        static void Open(Assembly library)
        {
            string name = library.GetName().Name;
            if (!s_opened.Add(name)) return;
            Type attribute = s_module.GetType("System.Runtime.CompilerServices.IgnoresAccessChecksToAttribute");
            if (attribute == null)
            {
                TypeBuilder made = s_module.DefineType("System.Runtime.CompilerServices.IgnoresAccessChecksToAttribute",
                    TypeAttributes.Public | TypeAttributes.Class, typeof(Attribute));
                ILGenerator il = made.DefineConstructor(MethodAttributes.Public, CallingConventions.Standard, new[] { typeof(string) }).GetILGenerator();
                il.Emit(OpCodes.Ldarg_0);
                il.Emit(OpCodes.Call, typeof(Attribute).GetConstructor(BindingFlags.NonPublic | BindingFlags.Instance, null, Type.EmptyTypes, null));
                il.Emit(OpCodes.Ret);
                attribute = made.CreateType();
            }
            s_assembly.SetCustomAttribute(new CustomAttributeBuilder(attribute.GetConstructor(new[] { typeof(string) }), new object[] { name }));
        }

        static void Implement(TypeBuilder type, MethodInfo method, HashSet<string> seen,
            Dictionary<string, (MethodBuilder Get, MethodBuilder Put, Type Type, Type[] Index)> accessors)
        {
            ParameterInfo[] parameters = method.GetParameters();
            Type[] types = parameters.Select(one => one.ParameterType).ToArray();
            string name = method.Name;
            ComCall how = ComCall.Method;
            string member = name;
            if (name == "GetEnumerator") how = ComCall.Each;
            else if (Cut(name, "get_") is string got) (how, member) = (ComCall.Get, got);
            else if ((Cut(name, "set_") ?? Cut(name, "let_")) is string put) (how, member) = (ComCall.Put, put);
            else if (types.Length == 1 && typeof(Delegate).IsAssignableFrom(types[0]))
            {
                if (Cut(name, "add_") is string heard) (how, member) = (ComCall.Listen, heard);
                else if (Cut(name, "remove_") is string ignored) (how, member) = (ComCall.Ignore, ignored);
            }

            string signature = string.Join(",", types.Select(one => one.IsValueType || one.IsByRef ? one.ToString() : "object")) + ")";
            bool shown = seen.Add(name + "(" + signature);
            MethodAttributes attributes = MethodAttributes.Virtual | MethodAttributes.HideBySig | MethodAttributes.NewSlot | MethodAttributes.Final |
                (shown ? MethodAttributes.Public : MethodAttributes.Private);
            if (how != ComCall.Method && how != ComCall.Each) attributes |= MethodAttributes.SpecialName;
            MethodBuilder made = type.DefineMethod(shown ? name : method.DeclaringType.FullName + "." + name + seen.Count + "." + type.GetHashCode(), attributes,
                method.ReturnType, types);
            for (int i = 0; i < parameters.Length; i++)
            {
                ParameterBuilder parameter = made.DefineParameter(i + 1, parameters[i].Attributes & (ParameterAttributes.Optional | ParameterAttributes.Out), parameters[i].Name);
                if (parameters[i].IsOptional && parameters[i].RawDefaultValue is object value && value != Type.Missing && value != DBNull.Value && types[i].IsValueType)
                    parameter.SetConstant(types[i].IsEnum ? Enum.ToObject(types[i], value) : value);
            }

            ILGenerator il = made.GetILGenerator();
            LocalBuilder arguments = il.DeclareLocal(typeof(object[]));
            il.Emit(OpCodes.Ldc_I4, types.Length);
            il.Emit(OpCodes.Newarr, typeof(object));
            il.Emit(OpCodes.Stloc, arguments);
            for (int i = 0; i < types.Length; i++)
            {
                il.Emit(OpCodes.Ldloc, arguments);
                il.Emit(OpCodes.Ldc_I4, i);
                il.Emit(OpCodes.Ldarg, i + 1);
                Type plain = types[i];
                if (plain.IsByRef)
                {
                    plain = plain.GetElementType();
                    il.Emit(OpCodes.Ldobj, plain);
                }
                if (plain.IsValueType) il.Emit(OpCodes.Box, plain);
                il.Emit(OpCodes.Stelem_Ref);
            }
            il.Emit(OpCodes.Ldarg_0);
            il.Emit(OpCodes.Ldstr, member);
            il.Emit(OpCodes.Ldc_I4, (int)how);
            il.Emit(OpCodes.Ldloc, arguments);
            il.Emit(OpCodes.Ldtoken, method.ReturnType);
            il.Emit(OpCodes.Call, typeof(ComFace).GetMethod(nameof(Pass)));
            if (method.ReturnType == typeof(void)) il.Emit(OpCodes.Pop);
            else il.Emit(OpCodes.Unbox_Any, method.ReturnType);
            for (int i = 0; i < types.Length; i++)
            {
                if (!types[i].IsByRef) continue;
                Type plain = types[i].GetElementType();
                il.Emit(OpCodes.Ldarg, i + 1);
                il.Emit(OpCodes.Ldloc, arguments);
                il.Emit(OpCodes.Ldc_I4, i);
                il.Emit(OpCodes.Ldelem_Ref);
                il.Emit(OpCodes.Unbox_Any, plain);
                il.Emit(OpCodes.Stobj, plain);
            }
            il.Emit(OpCodes.Ret);
            type.DefineMethodOverride(made, method);

            if (!shown || (how != ComCall.Get && how != ComCall.Put)) return;
            bool gets = how == ComCall.Get;
            Type[] index = gets ? types : types.Take(types.Length - 1).ToArray();
            Type holds = gets ? method.ReturnType : types.LastOrDefault();
            if (holds == null) return;
            if (holds.IsEnum && index.Length == 0)
            {
                // A number does for an enumeration's value, as with COM.
                holds = typeof(object);
                made = Late(type, name, member, how, gets ? Type.EmptyTypes : new[] { typeof(object) }, false);
            }
            string key = member + "(" + string.Join(",", index.Select(one => one.ToString()));
            accessors.TryGetValue(key, out var known);
            if (known.Type != null && known.Type != holds) return;
            accessors[key] = (gets ? made : known.Get, gets ? known.Put : made, holds, index);
        }

        static string Cut(string name, string start) => name.StartsWith(start, StringComparison.Ordinal) ? name.Substring(start.Length) : null;

        /// <summary>Every call through a made class.</summary>
        public static object Pass(IComFace face, string name, ComCall how, object[] arguments, RuntimeTypeHandle wanted) =>
            As(face.Invoke(name, how, arguments), Type.GetTypeFromHandle(wanted));

        public static object As(object value, Type wanted)
        {
            if (wanted == typeof(void)) return null;
            value = Of(value);
            if (value == null) return wanted.IsValueType ? Activator.CreateInstance(wanted) : null;
            if (wanted.IsInstanceOfType(value)) return value;
            if (wanted.IsEnum) return Enum.ToObject(wanted, Convert.ToInt32(value, CultureInfo.InvariantCulture));
            if (value is IConvertible && wanted.IsValueType || wanted == typeof(string)) return Convert.ChangeType(value, wanted, CultureInfo.InvariantCulture);
            return value;
        }

        /// <summary>Calls a handler of the add-in, whose own interfaces its arguments have. What it leaves in a `ref` argument comes back.</summary>
        public static void Tell(Delegate handler, object[] arguments)
        {
            ParameterInfo[] wanted = handler.Method.GetParameters();
            // A static method behind a delegate can have a first parameter that the delegate fills in itself.
            int skip = wanted.Length - arguments.Length;
            object[] given = arguments.Select((one, i) =>
            {
                Type type = wanted[skip + i].ParameterType;
                return As(one, type.IsByRef ? type.GetElementType() : type);
            }).ToArray();
            handler.DynamicInvoke(given);
            for (int i = 0; i < given.Length; i++)
                if (wanted[skip + i].ParameterType.IsByRef) arguments[i] = given[i];
        }
    }
}
#endif
