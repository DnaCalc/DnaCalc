// Says before loading which worksheet functions and commands of a compiled Windows Excel-DNA add-in would fail
// in the Linux host or in the browser. Reads metadata and IL only; runs nothing of the add-in.
//
//   check <folder of .NET reference assemblies> <our ExcelDna.Integration.dll> <add-in .dll>...
//
// The add-in's own libraries are looked for beside each .dll.
using Mono.Cecil;
using Mono.Cecil.Cil;

var framework = args[0];
var integration = args[1];
var addins = args[2..].Where(a => a != "-v").ToArray();
var verbose = args.Contains("-v");

var resolver = new Resolver(framework, integration, addins.Select(Path.GetDirectoryName).Distinct().ToArray());
var parameters = new ReaderParameters { AssemblyResolver = resolver };
var modules = new List<ModuleDefinition>();
foreach (var path in addins)
{
    ModuleDefinition module;
    try { module = ModuleDefinition.ReadModule(path, parameters); }
    catch (BadImageFormatException) { Console.WriteLine($"{Path.GetFileName(path)}: not a .NET library"); continue; }
    modules.Add(module);
}
var graph = new Graph(resolver);
foreach (var module in modules)
{
    var target = module.Assembly.CustomAttributes
        .FirstOrDefault(a => a.AttributeType.Name == "TargetFrameworkAttribute")?.ConstructorArguments[0].Value as string;
    Console.WriteLine($"{Path.GetFileName(module.FileName)}  built for {target ?? $".NET Framework, runtime {module.RuntimeVersion}"}");
    if ((module.Attributes & ModuleAttributes.ILOnly) == 0)
        Console.WriteLine("  FAILS: contains native Windows code (mixed mode), can't load off Windows");
    if ((module.Attributes & ModuleAttributes.Required32Bit) != 0)
        Console.WriteLine("  FAILS: marked for 32-bit only");
    foreach (var missing in module.AssemblyReferences.Where(r => resolver.TryResolve(r) == null))
        Console.WriteLine($"  library not found: {missing.Name} {missing.Version}");

    int functions = 0, linux = 0, browser = 0;
    var causes = new SortedDictionary<string, int>();
    foreach (var type in module.GetTypes())
        foreach (var method in type.Methods)
        {
            if (!method.IsStatic || !method.IsPublic) continue;
            CustomAttribute mark = null;
            try { mark = method.CustomAttributes.FirstOrDefault(a => a.AttributeType.Name is "ExcelFunctionAttribute" or "ExcelCommandAttribute"); }
            catch (AssemblyResolutionException) { }
            if (mark == null) continue;
            functions++;
            var name = mark.Fields.Concat(mark.Properties).FirstOrDefault(p => p.Name == "Name").Argument.Value as string ?? method.Name;
            var found = graph.From(method);
            var onLinux = found.Where(f => f.Linux).ToArray();
            if (onLinux.Length == 0) linux++;
            if (found.Count == 0) browser++;
            foreach (var cause in found.Select(f => $"{(f.Linux ? "Linux, browser" : "browser")}: {f.What}").Distinct())
                causes[cause] = causes.GetValueOrDefault(cause) + 1;
            if (verbose)
                Console.WriteLine($"  {name}({string.Join(", ", method.Parameters.Select(p => p.ParameterType.Name))})  {(found.Count == 0 ? "ok" : string.Join("; ", found.Select(f => (f.Linux ? "" : "[browser] ") + f.What + " in " + f.Where).Distinct().Take(4)))}");
        }
    Console.WriteLine($"  {functions} functions and commands: {linux} without a finding on Linux, {browser} in the browser");
    foreach (var (cause, count) in causes.OrderByDescending(c => c.Value).Take(verbose ? 100 : 12))
        Console.WriteLine($"    {count,4}  {cause}");
    // What only the rest of the library uses: AutoOpen, ribbons, forms.
    var all = module.GetTypes().SelectMany(t => t.Methods).SelectMany(graph.Direct).Where(f => f.Linux).Select(f => f.What).Distinct().ToArray();
    var elsewhere = all.Where(w => !causes.ContainsKey($"Linux, browser: {w}")).ToArray();
    if (elsewhere.Length > 0)
        Console.WriteLine($"  outside the functions: {string.Join("; ", elsewhere.Take(verbose ? 1000 : 8))}{(elsewhere.Length > 8 && !verbose ? $"; and {elsewhere.Length - 8} more" : "")}");
}

record Finding(string What, string Where, bool Linux);

sealed class Resolver(string framework, string integration, string[] beside) : IAssemblyResolver
{
    readonly Dictionary<string, AssemblyDefinition> _known = new(StringComparer.OrdinalIgnoreCase);
    public AssemblyDefinition TryResolve(AssemblyNameReference name)
    {
        if (_known.TryGetValue(name.Name, out var known)) return known;
        // The host's Integration always wins; then .NET itself; then what lies beside the add-in.
        var candidates = name.Name.Equals("ExcelDna.Integration", StringComparison.OrdinalIgnoreCase)
            ? new[] { integration }
            : beside.Prepend(framework).Select(f => Path.Combine(f, name.Name + ".dll")).ToArray();
        var path = candidates.FirstOrDefault(File.Exists);
        return _known[name.Name] = path == null ? null : AssemblyDefinition.ReadAssembly(path, new ReaderParameters { AssemblyResolver = this });
    }
    /// The library whose type forwarders lead back to themselves: a NuGet library's .NET Framework edition forwards to
    /// System.X, and .NET's System.X forwards to the library.
    public string Circle(TypeReference type)
    {
        while (type.DeclaringType != null) type = type.DeclaringType;
        var seen = new HashSet<string>();
        var name = type.Scope as AssemblyNameReference;
        while (name != null)
        {
            if (!seen.Add(name.Name)) return seen.Last();
            name = TryResolve(name)?.MainModule.ExportedTypes.FirstOrDefault(e => e.IsForwarder && e.Name == type.Name && e.Namespace == type.Namespace)?.Scope as AssemblyNameReference;
        }
        return null;
    }
    public bool IsFramework(ModuleDefinition module) => Path.GetDirectoryName(module.FileName) == framework;
    public bool IsIntegration(ModuleDefinition module) => module.FileName == integration;
    public AssemblyDefinition Resolve(AssemblyNameReference name) => TryResolve(name) ?? throw new AssemblyResolutionException(name);
    public AssemblyDefinition Resolve(AssemblyNameReference name, ReaderParameters parameters) => Resolve(name);
    public void Dispose() { }
}

sealed class Graph(Resolver resolver)
{

    readonly Dictionary<MethodDefinition, (List<Finding> Found, List<MethodDefinition> Next)> _seen = new();

    // Present in .NET, not marked for a platform, and still thrown at run time.
    static readonly Dictionary<string, string> Refused = new()
    {
        ["System.AppDomain::CreateDomain"] = "second AppDomain",
        ["System.Threading.Thread::Abort"] = "Thread.Abort",
        ["System.Runtime.Serialization.Formatters.Binary.BinaryFormatter::Serialize"] = "BinaryFormatter",
        ["System.Runtime.Serialization.Formatters.Binary.BinaryFormatter::Deserialize"] = "BinaryFormatter",
        ["System.Reflection.Emit.AssemblyBuilder::Save"] = "saving a generated assembly",
        ["System.CodeDom.Compiler.CodeDomProvider::CompileAssemblyFromSource"] = "compiling source with CodeDom",
        ["ExcelDna.Integration.ExcelDnaUtil::get_Application"] = "Excel's object model through COM",
    };
    static readonly HashSet<string> Blocks = ["System.Threading.Thread::Start", "System.Threading.Tasks.Task::Wait", "System.Threading.Tasks.Task`1::get_Result",
        "System.Threading.Thread::Sleep", "System.Threading.WaitHandle::WaitOne", "System.Runtime.CompilerServices.TaskAwaiter::GetResult"];

    public List<Finding> From(MethodDefinition root)
    {
        var found = new List<Finding>();
        var visited = new HashSet<MethodDefinition> { root };
        var queue = new Queue<MethodDefinition>(visited);
        while (queue.TryDequeue(out var method))
        {
            var (own, next) = Read(method);
            found.AddRange(own);
            foreach (var n in next) if (visited.Add(n)) queue.Enqueue(n);
        }
        return found;
    }
    public List<Finding> Direct(MethodDefinition method) => Read(method).Found;

    (List<Finding> Found, List<MethodDefinition> Next) Read(MethodDefinition method)
    {
        if (_seen.TryGetValue(method, out var known)) return known;
        var found = new List<Finding>();
        var next = new List<MethodDefinition>();
        _seen[method] = (found, next);
        var where = $"{method.DeclaringType.Name}.{method.Name}";
        void Add(string what, bool linux = true) => found.Add(new(what, where, linux));

        if (method.IsPInvokeImpl) Add($"Windows library {method.PInvokeInfo.Module.Name}");
        foreach (var p in method.Parameters) Type(p.ParameterType);
        Type(method.ReturnType);
        if (!method.HasBody) return (found, next);
        foreach (var v in method.Body.Variables)
        {
            Type(v.VariableType);
            // The body of an `async` method is in a structure that is only ever a local variable.
            var machine = v.VariableType is ArrayType or GenericParameter ? null : Try(v.VariableType.Resolve);
            if (machine != null && machine.Interfaces.Any(i => i.InterfaceType.Name == "IAsyncStateMachine")) next.AddRange(machine.Methods.Where(m => m.Name == "MoveNext"));
        }
        foreach (var i in method.Body.Instructions)
            switch (i.Operand)
            {
                case MethodReference m: Method(m, i.OpCode); break;
                case FieldReference f:
                    if (Type(f.DeclaringType))
                    {
                        var d = Try(f.Resolve);
                        if (d == null) Add($"field {f.DeclaringType.Name}.{f.Name} is not there");
                        else Initializer(d.DeclaringType);
                    }
                    break;
                case TypeReference t: Type(t); break;
            }
        return (found, next);

        void Initializer(TypeDefinition t)
        {
            if (resolver.IsFramework(t.Module) || resolver.IsIntegration(t.Module)) return;
            var c = t.Methods.FirstOrDefault(m => m.IsConstructor && m.IsStatic);
            if (c != null) next.Add(c);
        }
        bool Type(TypeReference t)
        {
            while (t is TypeSpecification s) { if (t is GenericInstanceType g) foreach (var a in g.GenericArguments) Type(a); t = s.ElementType; }
            if (t is GenericParameter || t.IsArray || t is FunctionPointerType) return true;
            if (t.Scope is AssemblyNameReference n && resolver.TryResolve(n) == null) { Add($"library {n.Name}"); return false; }
            if (resolver.Circle(t) is string circle) { Add($"library {circle}: the edition for .NET Framework is beside the add-in, .NET needs its own"); return false; }
            var d = Try(t.Resolve);
            if (d == null) { Add($"type {t.FullName} is not there"); return false; }
            Marks(d, d.FullName);
            return true;
        }
        void Method(MethodReference m, OpCode op)
        {
            foreach (var a in (m as GenericInstanceMethod)?.GenericArguments ?? []) Type(a);
            if (m.DeclaringType is ArrayType) return;
            if (!Type(m.DeclaringType)) return;
            var d = Try(m.Resolve);
            if (d == null) { Add($"{m.DeclaringType.Name}.{m.Name}({string.Join(", ", m.Parameters.Select(p => p.ParameterType.Name))}) is not there"); return; }
            var key = $"{d.DeclaringType.FullName}::{d.Name}";
            if (Refused.TryGetValue(key, out var why)) Add(why);
            // In MoveNext, GetResult is the end of an `await`, which has its result.
            if (Blocks.Contains(key) && !(method.Name == "MoveNext" && d.Name == "GetResult")) Add($"thread or waiting ({d.DeclaringType.Name}.{d.Name})", false);
            if (d.Name is "BeginInvoke" or "EndInvoke" && d.DeclaringType.BaseType?.Name == "MulticastDelegate") Add("BeginInvoke of a delegate");
            Marks(d, $"{d.DeclaringType.Name}.{d.Name}");
            foreach (var p in d.DeclaringType.Properties.Where(p => p.GetMethod == d || p.SetMethod == d)) Marks(p, $"{d.DeclaringType.Name}.{p.Name}");
            if (resolver.IsFramework(d.Module) || resolver.IsIntegration(d.Module)) return;
            next.Add(d);
            Initializer(d.DeclaringType);
            // An object that is made can have any of its overrides called: closures, state machines, iterators.
            if (op.Code == Code.Newobj || d.IsConstructor || op.Code == Code.Initobj)
                next.AddRange(d.DeclaringType.Methods.Where(x => x.IsVirtual));
        }
        void Marks(ICustomAttributeProvider p, string name)
        {
            var platforms = new List<string>();
            foreach (var a in p.CustomAttributes)
            {
                if (!a.AttributeType.Name.EndsWith("OSPlatformAttribute")) continue;
                var value = a.ConstructorArguments.Count > 0 ? a.ConstructorArguments[0].Value as string : null;
                if (a.AttributeType.Name == "SupportedOSPlatformAttribute") platforms.Add(value);
                if (a.AttributeType.Name == "UnsupportedOSPlatformAttribute")
                {
                    if (value == "linux") Add($"{name} (not on Linux)");
                    if (value == "browser") Add($"{name} (not in the browser)", false);
                }
            }
            if (platforms.Any(x => x.StartsWith("windows")) && !platforms.Any(x => x.StartsWith("linux"))) Add($"{name} (Windows only)");
        }
    }
    static T Try<T>(Func<T> f) where T : class { try { return f(); } catch (AssemblyResolutionException) { return null; } }
}
