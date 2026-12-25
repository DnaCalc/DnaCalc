// The part of Microsoft's WebView2 that a task pane with a page of its own needs, under Microsoft's names, for DNA Calc
// where there is no WebView2. The page runs in a frame of DNA Calc's own page, with an origin of its own and without a
// network. docs/architecture/ADDIN_PANES.md says what works.
#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;

namespace Microsoft.Web.WebView2.Core;

public class CoreWebView2EnvironmentOptions
{
    public CoreWebView2EnvironmentOptions(string? additionalBrowserArguments = null, string? language = null,
        string? targetCompatibleBrowserVersion = null, bool allowSingleSignOnUsingOSPrimaryAccount = false)
    {
        AdditionalBrowserArguments = additionalBrowserArguments;
        Language = language;
    }

    /// <summary>Not used here: there is no browser of the add-in's own.</summary>
    public string? AdditionalBrowserArguments { get; set; }
    public string? Language { get; set; }
}

public class CoreWebView2Environment
{
    CoreWebView2Environment(string? userDataFolder) => UserDataFolder = userDataFolder ?? "";

    public string UserDataFolder { get; }

    /// <summary>Names no browser version, since the page is one of DNA Calc's.</summary>
    public string BrowserVersionString => "DNA Calc";

    public static Task<CoreWebView2Environment> CreateAsync(string? browserExecutableFolder = null, string? userDataFolder = null,
        CoreWebView2EnvironmentOptions? options = null) => Task.FromResult(new CoreWebView2Environment(userDataFolder));

    public static string GetAvailableBrowserVersionString(string? browserExecutableFolder = null) => "DNA Calc";
}

/// <summary>Only IsWebMessageEnabled and AreHostObjectsAllowed change anything here.</summary>
public class CoreWebView2Settings
{
    public bool IsScriptEnabled { get; set; } = true;
    public bool IsWebMessageEnabled { get; set; } = true;
    public bool AreHostObjectsAllowed { get; set; } = true;
    public bool AreDefaultScriptDialogsEnabled { get; set; } = true;
    public bool AreDefaultContextMenusEnabled { get; set; } = true;
    public bool AreDevToolsEnabled { get; set; } = true;
    public bool AreBrowserAcceleratorKeysEnabled { get; set; } = true;
    public bool IsStatusBarEnabled { get; set; } = true;
    public bool IsZoomControlEnabled { get; set; } = true;
    public bool IsBuiltInErrorPageEnabled { get; set; } = true;
}

public enum CoreWebView2HostResourceAccessKind { Deny, Allow, DenyCors }

/// <summary>The faults that can happen here, with Microsoft's numbers.</summary>
public enum CoreWebView2WebErrorStatus { Unknown = 0, Disconnected = 11, OperationCanceled = 14, UnexpectedError = 16 }

public class CoreWebView2NavigationStartingEventArgs(string uri, ulong navigationId) : EventArgs
{
    public string Uri { get; } = uri;
    public ulong NavigationId { get; } = navigationId;
    public bool Cancel { get; set; }
    public bool IsRedirected => false;
    public bool IsUserInitiated { get; init; }
}

public class CoreWebView2SourceChangedEventArgs : EventArgs
{
    public bool IsNewDocument => true;
}

public class CoreWebView2DOMContentLoadedEventArgs(ulong navigationId) : EventArgs
{
    public ulong NavigationId { get; } = navigationId;
}

public class CoreWebView2NavigationCompletedEventArgs(ulong navigationId, CoreWebView2WebErrorStatus? fault) : EventArgs
{
    public ulong NavigationId { get; } = navigationId;
    public bool IsSuccess => fault is null;
    public CoreWebView2WebErrorStatus WebErrorStatus => fault ?? CoreWebView2WebErrorStatus.Unknown;
    public int HttpStatusCode => fault is null ? 200 : 0;
}

public class CoreWebView2WebMessageReceivedEventArgs(string source, string json) : EventArgs
{
    public string Source { get; } = source;
    public string WebMessageAsJson { get; } = json;

    /// <summary>The text that the page posted. As with WebView2, anything but a text is an ArgumentException.</summary>
    public string TryGetWebMessageAsString()
    {
        using var message = JsonDocument.Parse(WebMessageAsJson);
        return message.RootElement.ValueKind == JsonValueKind.String
            ? message.RootElement.GetString()!
            : throw new ArgumentException("The web message is not a text.");
    }
}

public class CoreWebView2InitializationCompletedEventArgs(Exception? initializationException = null) : EventArgs
{
    public bool IsSuccess => InitializationException is null;
    public Exception? InitializationException { get; } = initializationException;
}

public class CoreWebView2
{
    /// <summary>More than a pane's page should need, and little enough to go to the frame at once.</summary>
    const long Most = 32 << 20;
    const string Blank = "about:blank";

    static readonly string page = Text("page.js");

    /// <summary>Sends "web" with a page's files, or "message" with JSON, to the page of the control.</summary>
    readonly Action<string, string> send;
    readonly Dictionary<string, string> hosts = new(StringComparer.OrdinalIgnoreCase);
    readonly Dictionary<string, object> objects = [];
    /// <summary>Those that a member of a host object gave to the page.</summary>
    readonly List<object> given = [];
    readonly SortedDictionary<int, string> scripts = [];
    readonly Dictionary<int, TaskCompletionSource<string>> running = [];
    readonly List<(string Address, string? Html)> history = [];
    int at = -1, numbered;
    ulong navigation;

    internal CoreWebView2(Action<string, string> send, CoreWebView2Environment environment)
    {
        this.send = send;
        Environment = environment;
    }

    public CoreWebView2Environment Environment { get; }
    public CoreWebView2Settings Settings { get; } = new();
    public string Source => at < 0 ? Blank : history[at].Address;
    public string DocumentTitle { get; private set; } = "";
    public bool CanGoBack => at > 0;
    public bool CanGoForward => at + 1 < history.Count;

    public event EventHandler<CoreWebView2NavigationStartingEventArgs>? NavigationStarting;
    public event EventHandler<CoreWebView2SourceChangedEventArgs>? SourceChanged;
    public event EventHandler<CoreWebView2DOMContentLoadedEventArgs>? DOMContentLoaded;
    public event EventHandler<CoreWebView2NavigationCompletedEventArgs>? NavigationCompleted;
    public event EventHandler<CoreWebView2WebMessageReceivedEventArgs>? WebMessageReceived;
    public event EventHandler<object?>? DocumentTitleChanged;
    public event EventHandler<object?>? HistoryChanged;

    public void Navigate(string uri) => Go(new Uri(uri).AbsoluteUri, null);

    public void NavigateToString(string htmlContent) => Go(Blank, htmlContent);

    public void Reload()
    {
        if (at >= 0) Show(false);
    }

    /// <summary>Give the page to a pane that has just opened.</summary>
    internal void Again() => Reload();

    /// <summary>A page here comes at once, so there is nothing to stop.</summary>
    public void Stop() { }

    public void GoBack()
    {
        if (CanGoBack) Step(-1);
    }

    public void GoForward()
    {
        if (CanGoForward) Step(1);
    }

    public void PostWebMessageAsJson(string webMessageAsJson)
    {
        // A fault in it is the caller's, as with WebView2.
        try { using var _ = JsonDocument.Parse(webMessageAsJson); }
        catch (JsonException fault) { throw new ArgumentException(fault.Message, nameof(webMessageAsJson)); }
        Post(webMessageAsJson);
    }

    public void PostWebMessageAsString(string webMessageAsString) => Post(Json(writer => writer.WriteStringValue(webMessageAsString)));

    void Post(string json)
    {
        if (Settings.IsWebMessageEnabled) send("message", json);
    }

    /// <summary>Runs in the page that is shown, and answers the JSON of the value.</summary>
    public Task<string> ExecuteScriptAsync(string javaScript)
    {
        if (at < 0) return Task.FromResult("null");
        var done = new TaskCompletionSource<string>();
        running[++numbered] = done;
        Tell(writer =>
        {
            writer.WriteNumber("run", numbered);
            writer.WriteString("code", javaScript);
        });
        return done.Task;
    }

    /// <summary>Runs in each later page before the page's own scripts.</summary>
    public Task<string> AddScriptToExecuteOnDocumentCreatedAsync(string javaScript)
    {
        scripts[++numbered] = javaScript;
        return Task.FromResult(numbered.ToString(CultureInfo.InvariantCulture));
    }

    public void RemoveScriptToExecuteOnDocumentCreated(string id) => scripts.Remove(int.Parse(id, CultureInfo.InvariantCulture));

    /// <summary>The page awaits its members: <c>await chrome.webview.hostObjects.name.Member(...)</c>.</summary>
    public void AddHostObjectToScript(string name, object rawObject) => objects[name] = rawObject;

    public void RemoveHostObjectFromScript(string name) => objects.Remove(name);

    /// <summary>The page gets all files of the folder when it goes to an address of the host.</summary>
    public void SetVirtualHostNameToFolderMapping(string hostName, string folderPath, CoreWebView2HostResourceAccessKind accessKind) =>
        hosts[hostName] = Path.GetFullPath(folderPath);

    public void ClearVirtualHostNameToFolderMapping(string hostName) => hosts.Remove(hostName);

    void Go(string address, string? html, bool byPerson = false)
    {
        if (!Starts(address, byPerson)) return;
        history.RemoveRange(at + 1, history.Count - at - 1);
        history.Add((address, html));
        at++;
        Show(true);
    }

    void Step(int by)
    {
        if (!Starts(history[at + by].Address, false)) return;
        at += by;
        Show(true);
    }

    bool Starts(string address, bool byPerson)
    {
        var starting = new CoreWebView2NavigationStartingEventArgs(address, navigation + 1) { IsUserInitiated = byPerson };
        NavigationStarting?.Invoke(this, starting);
        if (!starting.Cancel) return true;
        navigation++;
        NavigationCompleted?.Invoke(this, new(navigation, CoreWebView2WebErrorStatus.OperationCanceled));
        return false;
    }

    void Show(bool changed)
    {
        navigation++;
        foreach (var script in running.Values.ToArray()) script.TrySetResult("null");
        running.Clear();
        given.Clear();
        var (address, html) = history[at];
        var fault = default(CoreWebView2WebErrorStatus?);
        string start = "index.html";
        IEnumerable<(string Name, byte[] Bytes)> files;
        if (html is null && address != Blank && Folder(address) is var (folder, name) && File.Exists(Path.Combine(folder, name)))
        {
            start = name;
            files = Files(folder);
        }
        else
        {
            if (html is null && address != Blank)
            {
                fault = CoreWebView2WebErrorStatus.Disconnected;
                html = $"<p style='font:14px sans-serif;padding:1em'>This pane shows the add-in's own pages. It has no network for {Escaped(address)}.";
            }
            files = [("index.html", Encoding.UTF8.GetBytes(html ?? ""))];
        }
        var root = html is null && address != Blank ? address : "https://add-in.invalid/";
        var before = Json(writer =>
        {
            writer.WriteStartArray();
            writer.WriteNumberValue(navigation);
            writer.WriteStringValue(root);
            writer.WriteEndArray();
        });
        var own = string.Concat(scripts.Values.Select(script => $"\n(0, eval)({Json(writer => writer.WriteStringValue(script))});"));
        failed = fault;
        send("web", Json(writer =>
        {
            writer.WriteStartObject();
            writer.WriteString("start", start);
            writer.WriteStartObject("files");
            foreach (var (file, bytes) in files) writer.WriteBase64String(file, bytes);
            writer.WriteEndObject();
            writer.WriteString("script", $"((navigation, address) => {{\n{page}\n}})(...{before});{own}");
            writer.WriteEndObject();
        }));
        if (!changed) return;
        SourceChanged?.Invoke(this, new());
        HistoryChanged?.Invoke(this, null);
    }

    /// <summary>What was wrong with the page on show.</summary>
    CoreWebView2WebErrorStatus? failed;

    static string Escaped(string text) => text.Replace("&", "&amp;").Replace("<", "&lt;");

    /// <summary>The folder that an address goes to, and the file in it, with "/" between its parts.</summary>
    (string Folder, string Name)? Folder(string address)
    {
        var uri = new Uri(address);
        if (uri.IsFile) return (Path.GetDirectoryName(uri.LocalPath) ?? "/", Path.GetFileName(uri.LocalPath));
        if (!hosts.TryGetValue(uri.Host, out var folder)) return null;
        var name = Uri.UnescapeDataString(uri.AbsolutePath).TrimStart('/');
        // The person's other files are none of the page's.
        return Path.GetFullPath(Path.Combine(folder, name)).StartsWith(folder + Path.DirectorySeparatorChar, StringComparison.Ordinal) ? (folder, name) : null;
    }

    static List<(string, byte[])> Files(string folder)
    {
        var files = new DirectoryInfo(folder).GetFiles("*", SearchOption.AllDirectories);
        if (files.Sum(file => file.Length) > Most)
            throw new InvalidOperationException($"The folder {folder} holds more than {Most >> 20} MB, which a pane's page can't take.");
        return [.. files.Select(file => (Path.GetRelativePath(folder, file.FullName).Replace('\\', '/'), File.ReadAllBytes(file.FullName)))];
    }

    /// <summary>What the page posted, as the control heard it.</summary>
    internal void Heard(string text)
    {
        if (text[0] != '!')
        {
            if (Settings.IsWebMessageEnabled) WebMessageReceived?.Invoke(this, new(Source, text));
            return;
        }
        using var said = JsonDocument.Parse(text[1..]);
        var what = said.RootElement;
        if (what.TryGetProperty("ran", out var ran))
        {
            if (running.Remove(ran.GetInt32(), out var done)) done.TrySetResult(what.GetProperty("result").GetString()!);
        }
        else if (what.TryGetProperty("go", out var address))
        {
            Go(address.GetString()!, null, true);
        }
        else if (what.TryGetProperty("content", out var content))
        {
            if (content.GetUInt64() != navigation) return;
            var title = what.GetProperty("title").GetString()!;
            var renamed = title != DocumentTitle;
            DocumentTitle = title;
            DOMContentLoaded?.Invoke(this, new(navigation));
            if (renamed) DocumentTitleChanged?.Invoke(this, null);
        }
        else if (what.TryGetProperty("loaded", out var loaded))
        {
            if (loaded.GetUInt64() == navigation) NavigationCompleted?.Invoke(this, new(navigation, failed));
        }
        else
        {
            Answer(what);
        }
    }

    void Answer(JsonElement asked)
    {
        var id = asked.GetProperty("id").GetInt32();
        try
        {
            if (asked.TryGetProperty("file", out var file))
            {
                var there = Folder(file.GetString()!) is var (folder, name) ? Path.Combine(folder, name) : null;
                var bytes = File.Exists(there) ? File.ReadAllBytes(there) : null;
                Tell(writer =>
                {
                    writer.WriteNumber("id", id);
                    if (bytes is null) writer.WriteNull("value");
                    else writer.WriteBase64String("value", bytes);
                });
                return;
            }
            var value = Member(asked);
            Tell(writer =>
            {
                writer.WriteNumber("id", id);
                writer.WritePropertyName("value");
                Write(writer, value);
            });
        }
        catch (Exception fault)
        {
            // The page's promise fails with it, as with WebView2.
            var cause = fault is TargetInvocationException { InnerException: { } inner } ? inner : fault;
            Tell(writer =>
            {
                writer.WriteNumber("id", id);
                writer.WriteString("error", cause.Message);
            });
        }
    }

    object? Member(JsonElement asked)
    {
        const BindingFlags Any = BindingFlags.Public | BindingFlags.Instance | BindingFlags.IgnoreCase | BindingFlags.OptionalParamBinding;
        if (!Settings.AreHostObjectsAllowed) throw new InvalidOperationException("The add-in allows no host objects.");
        object? on;
        if (asked.TryGetProperty("object", out var number))
            on = given[number.GetInt32()];
        else if (!objects.TryGetValue(asked.GetProperty("name").GetString()!, out on))
            throw new InvalidOperationException($"The add-in has no host object {asked.GetProperty("name")}.");
        var path = asked.GetProperty("path").EnumerateArray().Select(name => name.GetString()!).ToArray();
        for (var step = 0; step < path.Length; step++)
        {
            if (on is null) throw new InvalidOperationException($"{path[step - 1]} is null.");
            var (type, name) = (on.GetType(), path[step]);
            var last = step == path.Length - 1;
            if (last && asked.TryGetProperty("call", out var values)) return Call(on, name, values);
            if (type.GetProperty(name, Any) is { } property)
            {
                if (last && asked.TryGetProperty("set", out var set))
                {
                    property.SetValue(on, Read(set, property.PropertyType));
                    return null;
                }
                on = property.GetValue(on);
            }
            else if (type.GetField(name, Any) is { } field)
            {
                if (last && asked.TryGetProperty("set", out var set))
                {
                    field.SetValue(on, Read(set, field.FieldType));
                    return null;
                }
                on = field.GetValue(on);
            }
            else
            {
                throw new MissingMemberException(type.Name, name);
            }
        }
        return on;
    }

    static object? Call(object on, string name, JsonElement values)
    {
        var count = values.GetArrayLength();
        var named = on.GetType().GetMethods().Where(method => method.Name.Equals(name, StringComparison.OrdinalIgnoreCase)).ToArray();
        if (named.Length == 0) throw new MissingMethodException(on.GetType().Name, name);
        var fits = named.FirstOrDefault(method =>
        {
            var parameters = method.GetParameters();
            return count <= parameters.Length && parameters.Skip(count).All(parameter => parameter.IsOptional);
        }) ?? throw new TargetParameterCountException($"{name} does not take {count} values.");
        var arguments = fits.GetParameters().Select((parameter, index) =>
            index < count ? Read(values[index], parameter.ParameterType) : parameter.DefaultValue).ToArray();
        return fits.Invoke(on, arguments);
    }

    static object? Read(JsonElement value, Type type)
    {
        type = Nullable.GetUnderlyingType(type) ?? type;
        switch (value.ValueKind)
        {
            case JsonValueKind.Null:
                return null;
            case JsonValueKind.Array:
                var element = type.IsArray ? type.GetElementType()! : typeof(object);
                var array = Array.CreateInstance(element, value.GetArrayLength());
                for (var index = 0; index < array.Length; index++) array.SetValue(Read(value[index], element), index);
                return array;
            case JsonValueKind.Object:
                return value.GetRawText();
        }
        object plain = value.ValueKind switch
        {
            JsonValueKind.True => true,
            JsonValueKind.False => false,
            JsonValueKind.Number => value.GetDouble(),
            _ => value.GetString()!,
        };
        if (type.IsInstanceOfType(plain)) return plain;
        return type.IsEnum
            ? Enum.ToObject(type, Convert.ToInt64(plain, CultureInfo.InvariantCulture))
            : Convert.ChangeType(plain, type, CultureInfo.InvariantCulture);
    }

    void Write(Utf8JsonWriter writer, object? value)
    {
        switch (value)
        {
            case null: writer.WriteNullValue(); break;
            case string or char: writer.WriteStringValue(value.ToString()); break;
            case bool flag: writer.WriteBooleanValue(flag); break;
            case double.NaN or double.PositiveInfinity or double.NegativeInfinity: writer.WriteNullValue(); break;
            case double number: writer.WriteNumberValue(number); break;
            case float number: writer.WriteNumberValue(number); break;
            case decimal number: writer.WriteNumberValue(number); break;
            case Enum or sbyte or byte or short or ushort or int or uint or long:
                writer.WriteNumberValue(Convert.ToInt64(value, CultureInfo.InvariantCulture));
                break;
            case ulong number: writer.WriteNumberValue(number); break;
            case DateTime time: writer.WriteStringValue(time); break;
            case Array { Rank: 1 } array:
                writer.WriteStartArray();
                foreach (var item in (IEnumerable)array) Write(writer, item);
                writer.WriteEndArray();
                break;
            default:
                given.Add(value);
                writer.WriteStartObject();
                writer.WriteNumber("object", given.Count - 1);
                writer.WriteEndObject();
                break;
        }
    }

    /// <summary>To <c>library.heard</c> in page.js.</summary>
    void Tell(Action<Utf8JsonWriter> write) => send("message", "!" + Json(writer =>
    {
        writer.WriteStartObject();
        write(writer);
        writer.WriteEndObject();
    }));

    static string Json(Action<Utf8JsonWriter> write)
    {
        using var buffer = new MemoryStream();
        using (var writer = new Utf8JsonWriter(buffer)) write(writer);
        return Encoding.UTF8.GetString(buffer.ToArray());
    }

    static string Text(string name)
    {
        using var stream = typeof(CoreWebView2).Assembly.GetManifestResourceStream(name)!;
        using var reader = new StreamReader(stream);
        return reader.ReadToEnd();
    }
}
