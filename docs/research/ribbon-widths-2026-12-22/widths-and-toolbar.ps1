# Session-host job, dc-sun2w and dc-sei2d: how the ribbon folds with the window's width, and the Quick Access Toolbar's key tips.
param($OwnedExcel, [string]$Result)
$ErrorActionPreference = 'Stop'; $x = $OwnedExcel; $dir = Split-Path $Result; $notes = New-Object System.Collections.Generic.List[string]; $log = $notes
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Native -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
delegate bool Each(IntPtr h, IntPtr d); [DllImport("user32.dll")] static extern bool EnumWindows(Each c, IntPtr d); [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr top, Each c, IntPtr d); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder n, int l);
public static string Class(IntPtr h) { var n = new System.Text.StringBuilder(128); GetClassName(h, n, 128); return n.ToString(); }
public static IntPtr[] Children(IntPtr top) { var o = new System.Collections.Generic.List<IntPtr>(); EnumChildWindows(top, (h, d) => { o.Add(h); return true; }, IntPtr.Zero); return o.ToArray(); }
public static IntPtr[] Tops(uint pid) { var o = new System.Collections.Generic.List<IntPtr>(); EnumWindows((h, d) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) o.Add(h); return true; }, IntPtr.Zero); return o.ToArray(); }'
Add-Type @"
using System;
using System.Text;
using System.Runtime.InteropServices;

public static class Ww4ExcelGrid {
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)]
    struct Gui { public int Size, Flags; public IntPtr Active, Focus, Capture, Menu, Move, Caret; public Rect CaretRect; }
    delegate bool WindowCallback(IntPtr hwnd, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr root, WindowCallback callback, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(WindowCallback callback, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr hwnd, uint flags);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder name, int length);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref Gui info);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll", SetLastError=true)] static extern bool AttachThreadInput(uint current, uint target, bool attach);
    [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SetFocus(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr SetActiveWindow(IntPtr hwnd);
    [DllImport("user32.dll", SetLastError=true)] static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr word, IntPtr data);
    [DllImport("user32.dll")] static extern bool PeekMessage(IntPtr buffer, IntPtr hwnd, uint min, uint max, uint flags);

    public static bool Owns(IntPtr hwnd, uint pid) {
        uint owner;
        return hwnd != IntPtr.Zero && GetWindowThreadProcessId(hwnd, out owner) != 0 && owner == pid;
    }
    public static string Kind(IntPtr hwnd) {
        var name = new StringBuilder(128);
        GetClassName(hwnd, name, name.Capacity);
        return name.ToString();
    }
    public static IntPtr VisibleGrid(IntPtr root, uint pid) {
        IntPtr shown = IntPtr.Zero, hidden = IntPtr.Zero;
        WindowCallback child = (h, unused) => {
            if (!Owns(h, pid) || Kind(h) != "EXCEL7") return true;
            if (IsWindowVisible(h)) { shown = h; return false; }
            if (hidden == IntPtr.Zero) hidden = h;
            return true;
        };
        if (Owns(root, pid)) EnumChildWindows(root, child, IntPtr.Zero);
        if (shown == IntPtr.Zero && hidden == IntPtr.Zero)
            EnumWindows((h, unused) => {
                if (Owns(h, pid) && Kind(h) == "XLMAIN") EnumChildWindows(h, child, IntPtr.Zero);
                return shown == IntPtr.Zero;
            }, IntPtr.Zero);
        if (shown != IntPtr.Zero || hidden == IntPtr.Zero) return shown;
        var main = GetAncestor(hidden, 2);
        if (!Owns(main, pid)) return IntPtr.Zero;
        ShowWindow(main, 5);
        ShowWindow(hidden, 5);
        return hidden;
    }
    public static IntPtr Dialog(uint pid) {
        IntPtr result = IntPtr.Zero;
        EnumWindows((h, unused) => {
            if (!Owns(h, pid) || !IsWindowVisible(h) || Kind(h) != "#32770") return true;
            result = h;
            return false;
        }, IntPtr.Zero);
        return result;
    }
    public static string FocusGrid(IntPtr root, IntPtr grid, uint pid) {
        uint owner;
        root = GetAncestor(grid, 2);
        if (!Owns(root, pid) || !Owns(grid, pid)) return "ownership mismatch";
        var current = GetCurrentThreadId();
        var target = GetWindowThreadProcessId(grid, out owner);
        var buffer = Marshal.AllocHGlobal(128);
        try { PeekMessage(buffer, IntPtr.Zero, 0, 0, 0); }
        finally { Marshal.FreeHGlobal(buffer); }
        if (!AttachThreadInput(current, target, true)) return "AttachThreadInput " + Marshal.GetLastWin32Error();
        try {
            SetActiveWindow(root);
            SetFocus(grid);
            return "focus " + Focused(grid, pid);
        } finally { AttachThreadInput(current, target, false); }
    }
    public static IntPtr Focused(IntPtr grid, uint pid) {
        uint owner;
        var target = GetWindowThreadProcessId(grid, out owner);
        if (target == 0 || owner != pid) return IntPtr.Zero;
        var gui = new Gui { Size = Marshal.SizeOf<Gui>() };
        return GetGUIThreadInfo(target, ref gui) && Owns(gui.Focus, pid) ? gui.Focus : IntPtr.Zero;
    }
    [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] state);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    public static void Ctrl(IntPtr grid, uint pid, int key, bool extended) {
        uint owner; var current = GetCurrentThreadId(); var target = GetWindowThreadProcessId(grid, out owner);
        if (owner != pid) throw new InvalidOperationException("ownership");
        if (!AttachThreadInput(current, target, true)) throw new InvalidOperationException("attach");
        try {
            var down = new byte[256]; down[0x11] = 0x80; down[0xA2] = 0x80; SetKeyboardState(down);
            var focus = Focused(grid, pid); if (focus == IntPtr.Zero) focus = grid;
            long l = 1 | ((long)MapVirtualKey((uint)key, 0) << 16) | (extended ? 0x01000000L : 0);
            Post(focus, pid, 0x100, 0x11, 1 | (0x1DL << 16)); Post(focus, pid, 0x100, key, l);
            System.Threading.Thread.Sleep(400);
            Post(focus, pid, 0x101, key, l | 0xC0000000L); SetKeyboardState(new byte[256]); Post(focus, pid, 0x101, 0x11, 1 | (0x1DL << 16) | 0xC0000000L);
        } finally { AttachThreadInput(current, target, false); }
    }
    public static void Post(IntPtr hwnd, uint pid, uint message, int word, long data) {
        if (!Owns(hwnd, pid) || !PostMessage(hwnd, message, new IntPtr(word), new IntPtr(data)))
            throw new InvalidOperationException("Excel input message was refused");
    }
}
"@


Add-Type 'using System;using System.Runtime.InteropServices;public static class XPid{[DllImport("user32.dll")]public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);}'
[uint32]$xp = 0; [void][XPid]::GetWindowThreadProcessId([IntPtr]$x.Hwnd, [ref]$xp)
$G = [Ww4ExcelGrid]


$A = [Windows.Automation.AutomationElement]; $Scope = [Windows.Automation.TreeScope]; $utf8 = [Text.UTF8Encoding]::new($false)
$cache = New-Object Windows.Automation.CacheRequest; foreach ($p in $A::NameProperty, $A::ControlTypeProperty, $A::ClassNameProperty, $A::AccessKeyProperty, $A::IsOffscreenProperty, $A::BoundingRectangleProperty) { $cache.Add($p) }
$cache.TreeScope = $Scope::Subtree; $cache.TreeFilter = [Windows.Automation.Automation]::ControlViewCondition
function Say($t) { $notes.Add([string]$t) }
function Hw { for ($i = 0; $i -lt 40; $i++) { try { $v = $x.Hwnd; if ($v) { return [IntPtr]$v } } catch {}; Start-Sleep -Milliseconds 250
    if ($i -eq 12) { foreach ($t in [Native.Win]::Tops($xp)) { $k = [Native.Win]::Class($t); if ($k -in 'NUIDialog', '#32770', 'bosa_sdm_XL9') { $e = $A::FromHandle($t); Say "window up [$k] [$($e.Current.Name)]: $((@($e.FindAll($Scope::Descendants, [Windows.Automation.Condition]::TrueCondition)) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | ')"; $G::Post($t, $xp, 0x100, 27, 1) } } } }; throw 'Excel stayed busy' }
function ByClass($c) { New-Object Windows.Automation.PropertyCondition($A::ClassNameProperty, $c) }
function Ribbon { foreach ($h in [Native.Win]::Children((Hw))) { if ([Native.Win]::Class($h) -ne 'NetUIHWND') { continue }; $r = $A::FromHandle($h); if ($r.FindFirst($Scope::Subtree, (ByClass 'NetUIRibbonTab'))) { return $r } }; throw 'no ribbon' }
function Tabs { @((Ribbon).FindAll($Scope::Descendants, (ByClass 'NetUIRibbonTab')) | Where-Object { $_.Current.ControlType.ProgrammaticName -eq 'ControlType.TabItem' }) }
function OpenTab { (Tabs | Where-Object { $p = $null; $_.TryGetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern, [ref]$p) -and $p.Current.IsSelected } | ForEach-Object { $_.Current.Name }) -join ',' }
function Choose($name) { $t = @(Tabs | Where-Object { $_.Current.Name -eq $name })[0]; $t.GetCurrentPattern([Windows.Automation.SelectionItemPattern]::Pattern).Select(); Start-Sleep -Milliseconds 700 }
function Size([int]$w) { $null = [Native.Win]::SetWindowPos((Hw), [IntPtr]::Zero, 0, 0, $w, 1040, 0x44); Start-Sleep -Milliseconds 170 }
function Flat($e, $d, $o) { $c = $e.Cached; $r = $c.BoundingRectangle; $o.Add(@($d, $c.ClassName, $c.Name, $(if ($r.IsEmpty) { $null } else { @([int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height) }), $c.AccessKey, $c.IsOffscreen)); foreach ($k in $e.CachedChildren) { Flat $k ($d + 1) $o } }
$was = @($x.Visible, $x.Interactive, $x.ScreenUpdating, $x.EnableEvents); $f = [IO.StreamWriter]::new("$dir\widths.jsonl", $false, $utf8)
try { $x.Visible = $true; $x.Interactive = $true; $x.ScreenUpdating = $true; $x.EnableEvents = $true; $x.DisplayAlerts = $false
  # A. key tips of the Quick Access Toolbar, with a workbook's own commands behind the shared ones
  $x.WindowState = -4143; $q = $x.Workbooks.Open("$dir\own-toolbar.xlsx"); Size 2500; Start-Sleep -Milliseconds 1500
  function Toolbar($n) { $o = New-Object System.Collections.Generic.List[object]; $bar = (Ribbon).FindFirst($Scope::Descendants, (New-Object Windows.Automation.PropertyCondition($A::NameProperty, 'Quick Access Toolbar'))); if (!$bar) { Say "$n`: no toolbar found"; return }; Flat ($bar.GetUpdatedCache($cache)) 0 $o; Say "$n toolbar at $($o[0][3] -join ',')"; foreach ($r in $o) { if ($r[0] -eq 1) { Say "  $($r[2]) [$($r[1])] tip [$($r[4])] at $($r[3] -join ',') hidden $($r[5])" } } }
  Toolbar 'own commands, 2500 wide'; Size 1200; Start-Sleep 1; Toolbar 'own commands, 1200 wide'
  $b = $x.Workbooks.Add(); Size 1920; Start-Sleep 1; Toolbar 'a new workbook beside it'; $q.Close($false)
  # B. the ribbon by width
  $x.WindowState = -4143; $s = $b.Worksheets.Item(1)
  foreach ($tab in 'Home', 'Insert', 'Formulas', 'Data') { Size 2600; Choose $tab; $last = ''; $step = if ($tab -eq 'Home') { 8 } else { 16 }
    for ($w = 2600; $w -ge 440; $w -= $step) { Size $w; $o = New-Object System.Collections.Generic.List[object]
      foreach ($g in (Ribbon).FindAll($Scope::Descendants, (ByClass 'NetUIChunk'))) { try { Flat ($g.GetUpdatedCache($cache)) 0 $o } catch {} }
      $sig = ($o | ForEach-Object { "$($_[0])$($_[1])$($_[2])$($_[3][2])x$($_[3][3])$($_[5])" }) -join ';'
      if ($sig -ne $last) { $last = $sig; $f.WriteLine((ConvertTo-Json -Compress -Depth 5 -InputObject ([ordered]@{ tab = $tab; width = $w; open = (OpenTab); rows = $o.ToArray() }))) } } ; $f.Flush() }
  # C. a folded group: opens, and does it close after a command?
  Choose 'Home'; Size 700; Start-Sleep 1; $null = $s.Range('B2').Select()
  $tops = { @([Native.Win]::Tops($xp) | Where-Object { [Native.Win]::Class($_) -notin 'XLMAIN', 'MSO_BORDEREFFECT_WINDOW_CLASS' }) }
  foreach ($g in @((Ribbon).FindAll($Scope::Descendants, (ByClass 'NetUIChunk')))) { $k = $g.FindFirst($Scope::Children, [Windows.Automation.Condition]::TrueCondition); Say "at 700: $($g.Current.Name) tip [$($g.Current.AccessKey)] first child $($k.Current.Name) [$($k.Current.ClassName)] tip [$($k.Current.AccessKey)]" }
  $font = @((Ribbon).FindAll($Scope::Descendants, (New-Object Windows.Automation.PropertyCondition($A::NameProperty, 'Font'))) | Where-Object { $p = $null; $_.TryGetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern, [ref]$p) })
  Say "Font elements that open: $(($font | ForEach-Object { $_.Current.ClassName }) -join ', ')"
  if ($font) { $before = & $tops; $font[0].GetCurrentPattern([Windows.Automation.ExpandCollapsePattern]::Pattern).Expand(); Start-Sleep -Milliseconds 700; $new = @(& $tops | Where-Object { $_ -notin $before }); Say "opened windows: $(($new | ForEach-Object { [Native.Win]::Class($_) }) -join ', ')"
    foreach ($h in $new) { $e = $A::FromHandle($h); $r = $e.Current.BoundingRectangle; Say "  at $r"; $bold = $e.FindFirst($Scope::Descendants, (New-Object Windows.Automation.PropertyCondition($A::NameProperty, 'Bold'))); if ($bold) { Say "  Bold tip [$($bold.Current.AccessKey)]"; $p = $null; if ($bold.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$p)) { $p.Toggle() } elseif ($bold.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$p)) { $p.Invoke() }; Start-Sleep -Milliseconds 700; Say "  after Bold: B2 bold $($s.Range('B2').Font.Bold), still open $($h -in (& $tops))" } } }
  # D. does selecting an object open its tab?
  Size 1920; Choose 'Home'; foreach ($n in 1..4) { $s.Cells.Item($n, 1).Value2 = [double]$n }
  $ch = $s.Shapes.AddChart2(201, 51, 300, 40, 300, 200); $null = $s.Range('A8').Select(); Start-Sleep 1; Say "cell selected: open $(OpenTab)"
  $sh = $s.Shapes.AddShape(1, 700, 40, 100, 60); $null = $s.ListObjects.Add(1, $s.Range('F20:G22'), $null, 2); $null = $s.Range('A8').Select(); Choose 'Home'
  Add-Type 'using System;using System.Runtime.InteropServices;public static class Dpi{[DllImport("user32.dll")]public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);[DllImport("user32.dll")]public static extern bool ScreenToClient(IntPtr h,ref P p);public struct P{public int X,Y;}}'
  $null = [Dpi]::SetThreadDpiAwarenessContext([IntPtr](-4))
  function Click($name, $left, $topp) { $pane = $x.ActiveWindow.Panes.Item(1); $p = New-Object Dpi+P; $p.X = $pane.PointsToScreenPixelsX($left); $p.Y = $pane.PointsToScreenPixelsY($topp); $h = $G::VisibleGrid((Hw), $xp); $null = $G::FocusGrid((Hw), $h, $xp); $null = [Dpi]::ScreenToClient($h, [ref]$p); $l = ($p.Y -shl 16) -bor $p.X; $G::Post($h, $xp, 0x200, 0, $l); $G::Post($h, $xp, 0x201, 1, $l); $G::Post($h, $xp, 0x202, 0, $l); Start-Sleep -Milliseconds 1500; Say "click on $name -> selection $([Microsoft.VisualBasic.Information]::TypeName($x.Selection)), open tab $(OpenTab), tabs $((Tabs | Select-Object -Last 3 | ForEach-Object { $_.Current.Name }) -join ', ')" }
  Add-Type -AssemblyName Microsoft.VisualBasic.Core
  $cell = $s.Range('A12'); $tc = $s.Range('F21'); $c0 = @(($cell.Left + 5), ($cell.Top + 5)); $t0 = @(($tc.Left + 5), ($tc.Top + 5))
  Click 'the chart' ($ch.Left + 8) ($ch.Top + 100); Click 'a cell' $c0[0] $c0[1]; Click 'the shape' ($sh.Left + 50) ($sh.Top + 30); Click 'a cell' $c0[0] $c0[1]; Click 'a table cell' $t0[0] $t0[1]; Click 'a cell' $c0[0] $c0[1]
  Click 'the chart' ($ch.Left + 8) ($ch.Top + 100); try { Choose 'Chart Design'; Say "chose Chart Design: open $(OpenTab)" } catch { Say 'no Chart Design tab' }; Click 'a cell' $c0[0] $c0[1]; Click 'the chart again' ($ch.Left + 8) ($ch.Top + 100); Click 'a cell' $c0[0] $c0[1]
  $null = $s.Range('A1:A4').Select(); Choose 'Insert'; $x.CommandBars.ExecuteMso('ShapeRectangle'); Start-Sleep 1; Say "Rectangle command: open $(OpenTab)"; 
} catch { Say "failed $($_.Exception.Message) line $($_.InvocationInfo.ScriptLineNumber)" } finally { $f.Dispose(); [IO.File]::WriteAllText($Result, (ConvertTo-Json -InputObject $notes.ToArray()), $utf8)
  foreach ($w in @($x.Workbooks)) { try { $w.Close($false) } catch {} }; try { $x.Interactive = $was[1]; $x.ScreenUpdating = $was[2]; $x.EnableEvents = $was[3]; $x.Visible = $was[0] } catch {} }
