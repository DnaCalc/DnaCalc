// WebView2's control for Windows Forms, over the controls of DnaCalc.Forms: a web control of the pane's form.
#nullable enable
using System;
using System.ComponentModel;
using System.Drawing;
using System.Text.Json;
using System.Threading.Tasks;
using System.Windows.Forms;
using Microsoft.Web.WebView2.Core;

namespace Microsoft.Web.WebView2.WinForms;

/// <summary>Kept for the code of forms, and not used: there is no browser of the add-in's own to start.</summary>
public class CoreWebView2CreationProperties
{
    public string? BrowserExecutableFolder { get; set; }
    public string? UserDataFolder { get; set; }
    public string? Language { get; set; }
    public string? AdditionalBrowserArguments { get; set; }
}

public class WebView2 : Control, ISupportInitialize
{
    CoreWebView2? core;
    Uri? source;
    bool building;

    /// <summary>The page's own messages and answers. Null until <see cref="EnsureCoreWebView2Async"/>.</summary>
    public CoreWebView2? CoreWebView2 => core;
    public CoreWebView2CreationProperties? CreationProperties { get; set; }
    public Color DefaultBackgroundColor { get; set; } = Color.White;
    public bool AllowExternalDrop { get; set; } = true;
    /// <summary>Kept, and not used yet.</summary>
    public double ZoomFactor { get; set; } = 1;
    public bool CanGoBack => core?.CanGoBack ?? false;
    public bool CanGoForward => core?.CanGoForward ?? false;

    /// <summary>Setting it starts the control, as in WebView2.</summary>
    public Uri? Source
    {
        get => core is null ? source : new Uri(core.Source);
        set
        {
            source = value ?? throw new NotSupportedException("Source can't be null.");
            if (!building) Open();
        }
    }

    public event EventHandler<CoreWebView2InitializationCompletedEventArgs>? CoreWebView2InitializationCompleted;
    public event EventHandler<CoreWebView2NavigationStartingEventArgs>? NavigationStarting;
    public event EventHandler<CoreWebView2SourceChangedEventArgs>? SourceChanged;
    public event EventHandler<CoreWebView2NavigationCompletedEventArgs>? NavigationCompleted;
    public event EventHandler<CoreWebView2WebMessageReceivedEventArgs>? WebMessageReceived;

    void ISupportInitialize.BeginInit() => building = true;

    void ISupportInitialize.EndInit()
    {
        building = false;
        if (source is not null) Open();
    }

    void Open()
    {
        Start(null);
        core!.Navigate(source!.AbsoluteUri);
    }

    public Task EnsureCoreWebView2Async(CoreWebView2Environment? environment = null)
    {
        Start(environment);
        return Task.CompletedTask;
    }

    void Start(CoreWebView2Environment? environment)
    {
        if (core is not null) return;
        core = new CoreWebView2((kind, text) => SendToPane($"{kind}#{WireId}:{text}"), environment ?? CoreWebView2Environment.CreateAsync().Result);
        core.NavigationStarting += (_, what) => NavigationStarting?.Invoke(this, what);
        core.SourceChanged += (_, what) => SourceChanged?.Invoke(this, what);
        core.NavigationCompleted += (_, what) => NavigationCompleted?.Invoke(this, what);
        core.WebMessageReceived += (_, what) => WebMessageReceived?.Invoke(this, what);
        CoreWebView2InitializationCompleted?.Invoke(this, new());
    }

    CoreWebView2 Started => core ?? throw new InvalidOperationException("Call EnsureCoreWebView2Async first, and await it.");

    public void NavigateToString(string htmlContent) => Started.NavigateToString(htmlContent);
    public Task<string> ExecuteScriptAsync(string script) => Started.ExecuteScriptAsync(script);
    public void Reload() => core?.Reload();
    public void Stop() => core?.Stop();
    public void GoBack() => core?.GoBack();
    public void GoForward() => core?.GoForward();

    protected internal override void Draw(FormWriter form) => form.Web(this);

    protected internal override void Happened(string kind, JsonElement what)
    {
        if (kind == "message") core?.Heard(what.GetProperty("text").GetString()!);
        else base.Happened(kind, what);
    }
}
