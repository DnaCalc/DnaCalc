<#
What Excel's ribbon shows, for UI_PLAN U2.01 (dc-xsjc1). Windows PowerShell 5.1, on a machine with Excel, in a
signed-in desktop session with nobody using the screen.

It reads through two documented interfaces only: CommandBars.Get...Mso for the caption, screentip and state of
each idMso, and UI Automation for what the ribbon shows: order, names, key tips (AccessKey), shortcut keys,
places and sizes. It starts its own Excel with its own unsaved workbook. It opens menus and closes them again.
It never presses a command, changes a setting or touches another Excel.

  powershell -NoProfile -ExecutionPolicy Bypass -File capture-ribbon.ps1 -Out <new empty directory>

or as a job of tools/excel-session (submit.ps1 -Script capture-ribbon.ps1 -Parameters '{"Result":"<file>"}' -TimeoutSeconds 2400),
under on-private-desktop.ps1 when somebody uses the screen: the session host's Excel is used and left running, and the files
go to a new directory out-<time> beside -Result. All contexts take about 45 minutes. That is how it was run on 2026-12-22;
the first form has not been run.

Files written to -Out:
  about.json     Excel's build, language, screen and window size
  labels.tsv     idMso, known, label, screentip, supertip
  states.tsv     context, idMso, visible, enabled, pressed
  ribbon.jsonl   one line for each element: context, tab, menu path, depth, name, id, type, key tip, shortcut, place
  problems.txt   what could not be read; the run goes on after each
#>
param(
    [string]$Out,
    $OwnedExcel, # given by tools/excel-session/host.ps1: its Excel is used and left running
    [string]$Result,
    [string]$Controls = "$PSScriptRoot/../../apps/dna-skin-runtime/data/excel-365.controls.tsv",
    [int]$MenuDepth = 3,
    [switch]$ContextualOnly # skips the common tabs
)
$ErrorActionPreference = 'Stop'
if ($Result) { $Out = Join-Path (Split-Path $Result) ('out-' + (Get-Date -Format HHmmss)) }
if (!$Out) { throw '-Out is required' }
if ((Test-Path $Out) -and (Get-ChildItem $Out -Force)) { throw "$Out is not empty" }
$null = New-Item -ItemType Directory -Force $Out
$Out = (Resolve-Path $Out).Path
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms
Add-Type -Namespace Native -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint p); [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h); [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
delegate bool Each(IntPtr h, IntPtr d); [DllImport("user32.dll")] static extern bool EnumWindows(Each c, IntPtr d); [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr top, Each c, IntPtr d); [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h); [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, System.Text.StringBuilder n, int l);
public static string Class(IntPtr h) { var n = new System.Text.StringBuilder(128); GetClassName(h, n, 128); return n.ToString(); }
public static IntPtr[] Children(IntPtr top) { var o = new System.Collections.Generic.List<IntPtr>(); EnumChildWindows(top, (h, d) => { o.Add(h); return true; }, IntPtr.Zero); return o.ToArray(); }
public static IntPtr[] Tops(uint pid) { var o = new System.Collections.Generic.List<IntPtr>(); EnumWindows((h, d) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid && IsWindowVisible(h)) o.Add(h); return true; }, IntPtr.Zero); return o.ToArray(); }'
$A = [Windows.Automation.AutomationElement]
$Scope = [Windows.Automation.TreeScope]
$Type = [Windows.Automation.ControlType]
$utf8 = New-Object Text.UTF8Encoding $false
function Writer([string]$name) { New-Object IO.StreamWriter((Join-Path $Out $name), $false, $utf8) }
$labels = Writer 'labels.tsv'; $states = Writer 'states.tsv'; $ribbon = Writer 'ribbon.jsonl'; $problems = Writer 'problems.txt'
function Problem([string]$what) { $problems.WriteLine($what); $problems.Flush() }
function Line([object]$text) { ([string]$text) -replace '\\', '\\' -replace "`t", '\t' -replace "`r", '' -replace "`n", '\n' }

$cache = New-Object Windows.Automation.CacheRequest
foreach ($p in $A::NameProperty, $A::AutomationIdProperty, $A::ControlTypeProperty, $A::ClassNameProperty, $A::AccessKeyProperty,
    $A::AcceleratorKeyProperty, $A::IsEnabledProperty, $A::IsOffscreenProperty, $A::BoundingRectangleProperty, $A::HelpTextProperty) { $cache.Add($p) }
$cache.TreeScope = $Scope::Element -bor $Scope::Children
$cache.TreeFilter = [Windows.Automation.Automation]::ControlViewCondition

$excel = if ($OwnedExcel) { $OwnedExcel } else { New-Object -ComObject Excel.Application }
$owned = 0; $null = [Native.Win]::GetWindowThreadProcessId([IntPtr]$excel.Hwnd, [ref]$owned)
$process = Get-Process -Id $owned; $started = $process.StartTime

function Pattern($element, $pattern) { $found = $null; if ($element.TryGetCurrentPattern($pattern, [ref]$found)) { $found } }

# Every element below $element in reading order. Returns the elements that open a menu.
function Walk($element, [string]$context, [string]$tab, [string]$menu, [int]$depth, $openers) {
    if ($depth -gt 14) { return }
    try { $whole = $element.GetUpdatedCache($cache) } catch { Problem "$context/$tab/$menu depth ${depth}: $($_.Exception.Message)"; return }
    foreach ($child in $whole.CachedChildren) {
        $c = $child.Cached; $r = $c.BoundingRectangle; $private = $c.AutomationId -eq 'MeControlWidget'
        # Nothing about the person: not the account's name or menu, and no file names (Link lists recent files).
        $label, $help = foreach ($t in $c.Name, $c.HelpText) { if ($private) { '(account)' } elseif ($t -match '\.(xl\w{1,2}|csv|txt|docx?|pdf)\b|[A-Z]:\\|https?://|\S@\S') { '(private)' } else { $t } }
        if ($c.ControlType -eq $Type::TitleBar) { $label = '(title)' }
        $place = if ($r.IsEmpty) { $null } else { @([int]$r.X, [int]$r.Y, [int]$r.Width, [int]$r.Height) }
        $ribbon.WriteLine((ConvertTo-Json -Compress ([ordered]@{
            context = $context; tab = $tab; menu = $menu; depth = $depth; name = $label; id = $c.AutomationId
            type = $c.ControlType.ProgrammaticName -replace 'ControlType\.', ''; class = $c.ClassName
            keytip = $c.AccessKey; shortcut = $c.AcceleratorKey; enabled = $c.IsEnabled; offscreen = $c.IsOffscreen; place = $place; help = $help
        })))
        if ($null -ne $openers -and !$private -and $c.AutomationId -notmatch '^(TellMeControlAnchor|InsertLinkGallery)' -and $c.Name -notin 'Share', 'Ribbon Display Options' -and $c.IsEnabled -and !$c.IsOffscreen -and $c.ControlType -ne $Type::ComboBox -and $c.ControlType -ne $Type::Edit) {
            $open = Pattern $child ([Windows.Automation.ExpandCollapsePattern]::Pattern)
            if ($open -and $open.Current.ExpandCollapseState -eq 'Collapsed') { $null = $openers.Add(@($child, $label)) }
        }
        if (!$private) { Walk $child $context $tab $menu ($depth + 1) $openers }
    }
}

# The top windows beside Excel's own, as handles. The ribbon and its menus are read from their own NetUIHWND: on a
# desktop that is not on the screen, Excel's window does not lead UI Automation to them.
function Popups { @([Native.Win]::Tops($owned) | Where-Object { [Native.Win]::Class($_) -notin 'XLMAIN', 'MSO_BORDEREFFECT_WINDOW_CLASS' }) }
function Net([IntPtr]$top) {
    $inner = @([Native.Win]::Children($top) | Where-Object { [Native.Win]::Class($_) -eq 'NetUIHWND' })
    if ($inner) { $A::FromHandle($inner[0]) } else { $A::FromHandle($top) }
}
function Ribbon {
    foreach ($h in [Native.Win]::Children([IntPtr]$excel.Hwnd)) {
        if ([Native.Win]::Class($h) -ne 'NetUIHWND') { continue }
        $root = $A::FromHandle($h)
        if ($root.FindFirst($Scope::Subtree, (New-Object Windows.Automation.PropertyCondition($A::ClassNameProperty, 'NetUIRibbonTab')))) { return $root }
    }
    $A::FromHandle([IntPtr]$excel.Hwnd)
}

# Opens each menu, reads it, goes one level further, and closes it.
function Menus($openers, [string]$context, [string]$tab, [string]$path, [int]$level) {
    foreach ($entry in @($openers)) {
        $element, $name = $entry
        $at = if ($path) { "$path > $name" } else { $name }
        try {
            $open = Pattern $element ([Windows.Automation.ExpandCollapsePattern]::Pattern)
            if (!$open) { continue }
            $before = @(Popups)
            $open.Expand(); Start-Sleep -Milliseconds 450
            $new = @(Popups | Where-Object { $_ -notin $before })
            if (!$new) { Problem "$context/$tab/${at}: nothing opened" }
            foreach ($popup in $new) {
                if ([Native.Win]::Class($popup) -eq '#32770') { Problem "$context/$tab/${at}: a dialog opened"; continue }
                $inner = New-Object Collections.ArrayList
                $deeper = $null; if ($level -lt $MenuDepth) { $deeper = $inner }
                Walk (Net $popup) $context $tab $at 0 $deeper
                if ($level -lt $MenuDepth) { Menus $inner $context $tab $at ($level + 1) }
            }
            try { if ($open.Current.ExpandCollapseState -ne 'Collapsed') { $open.Collapse() } } catch { Problem "$context/$tab/${at}: did not close: $($_.Exception.Message)" }
            Start-Sleep -Milliseconds 120
        } catch { Problem "$context/$tab/${at}: $($_.Exception.Message)" }
    }
}

$ids = @(Get-Content $Controls -Encoding UTF8 | Where-Object { $_ -notmatch '^#' } | ForEach-Object { ($_ -split "`t")[2] } | Where-Object { $_ -ne '-' } | Select-Object -Unique)
$known = New-Object Collections.Generic.List[string]
$bars = $null
function Read-State([string]$context) {
    foreach ($id in $known) {
        $row = foreach ($method in 'GetVisibleMso', 'GetEnabledMso', 'GetPressedMso') { try { [string]$bars.$method($id) } catch { '' } }
        $states.WriteLine((@($context, $id) + $row) -join "`t")
    }
    $states.Flush()
}

try {
    # The session host turns both off, and the contextual tabs only come up with both on.
    $was = $excel.EnableEvents, $excel.ScreenUpdating; $excel.EnableEvents = $true; $excel.ScreenUpdating = $true
    $excel.Visible = $true; $excel.DisplayAlerts = $false; $excel.WindowState = -4137 # maximized
    $null = [Native.Win]::SetWindowPos([IntPtr]$excel.Hwnd, [IntPtr]::Zero, 0, 0, 1920, 1040, 0x40)
    $book = $excel.Workbooks.Add(); $sheet = $book.Worksheets.Item(1); $bars = $excel.CommandBars
    $values = @(@('Region', 'Month', 'Sales'), @('North', 'Jan', 10), @('South', 'Jan', 20), @('North', 'Feb', 30), @('South', 'Feb', 40))
    for ($r = 0; $r -lt 5; $r++) { for ($c = 0; $c -lt 3; $c++) { $sheet.Cells.Item($r + 1, $c + 1).Formula = [string]$values[$r][$c] } }

    $labels.WriteLine("idMso`tknown`tlabel`tscreentip`tsupertip")
    foreach ($id in $ids) {
        $text = @(); $ok = $true
        foreach ($method in 'GetLabelMso', 'GetScreentipMso', 'GetSupertipMso') {
            try { $text += Line ($bars.$method($id)) } catch { $text += ''; if ($method -eq 'GetLabelMso') { $ok = $false } }
        }
        if ($ok) { $known.Add($id) }
        $labels.WriteLine((@($id, $ok) + $text) -join "`t")
    }
    $labels.Flush()
    $states.WriteLine("context`tidMso`tvisible`tenabled`tpressed")

    # Each context selects something of its own. The common tabs are read once, for a cell.
    $contexts = [ordered]@{
        cell = { $sheet.Range('F10').Select() }
        table = { $script:table = $sheet.ListObjects.Add(1, $sheet.Range('A1:C5'), $null, 1); $sheet.Range('A2').Select() }
        chart = { $script:chart = $sheet.Shapes.AddChart2(201, 51, 400, 20, 300, 200); $chart.Select() }
        shape = { $script:shape = $sheet.Shapes.AddShape(1, 400, 240, 100, 60); $shape.Select() }
        sparkline = { $null = $sheet.Range('E2').SparklineGroups.Add(1, 'C2:C5'); $sheet.Range('E2').Select() }
        pivot = { $c = $book.PivotCaches().Create(1, 'Sheet1!R1C1:R5C3'); $p = $c.CreatePivotTable($sheet.Range('H20')); $p.PivotFields('Region').Orientation = 1; $null = $p.AddDataField($p.PivotFields('Sales')); $sheet.Range('H20').Select() }
        slicer = { $s = $book.SlicerCaches.Add2($table, 'Region').Slicers.Add($sheet); $s.Shape.Select() }
    }
    $seen = @{}; if ($ContextualOnly) { foreach ($t in 'Home', 'Insert', 'Page Layout', 'Formulas', 'Data', 'Review', 'View', 'Automate', 'Developer', 'Help') { $seen[$t] = $true } }
    foreach ($context in $contexts.Keys) {
        try { $null = & $contexts[$context] } catch { Problem "context ${context}: $($_.Exception.Message)"; continue }
        Start-Sleep -Milliseconds 900
        Read-State $context
        $window = $A::FromHandle([IntPtr]$excel.Hwnd)
        if (!(Test-Path "$Out/about.json")) {
            $r = $window.Current.BoundingRectangle; $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
            [IO.File]::WriteAllText("$Out/about.json", (ConvertTo-Json ([ordered]@{
                version = $excel.Version; build = $excel.Build; file = $process.MainModule.FileVersionInfo.FileVersion
                language = $excel.LanguageSettings.LanguageID(2); culture = (Get-Culture).Name; screen = @($screen.Width, $screen.Height)
                window = @([int]$r.Width, [int]$r.Height); dpi = [Native.Win]::GetDpiForWindow([IntPtr]$excel.Hwnd); taken = (Get-Date).ToUniversalTime().ToString('o')
            })), $utf8)
        }
        $tabs = @((Ribbon).FindAll($Scope::Descendants, (New-Object Windows.Automation.PropertyCondition($A::ClassNameProperty, 'NetUIRibbonTab'))) |
            Where-Object { $_.Current.AutomationId -ne 'FileTabButton' })
        if (!$tabs) { Problem "context ${context}: no ribbon tabs found" }
        foreach ($item in $tabs) {
            $name = $item.Current.Name
            $ribbon.WriteLine((ConvertTo-Json -Compress ([ordered]@{ context = $context; tab = $name; menu = $null; depth = -1; name = $name; id = $item.Current.AutomationId; type = ($item.Current.ControlType.ProgrammaticName -replace 'ControlType\.', ''); keytip = $item.Current.AccessKey })))
            if ($seen[$name]) { continue }
            $seen[$name] = $true
            $choose = Pattern $item ([Windows.Automation.SelectionItemPattern]::Pattern)
            if (!$choose) { Problem "$context/${name}: the tab cannot be selected"; continue }
            $choose.Select(); Start-Sleep -Milliseconds 700
            $openers = New-Object Collections.ArrayList
            Walk (Ribbon) $context $name '' 0 $openers
            Menus $openers $context $name '' 1
            $ribbon.Flush()
        }
    }
} catch {
    Problem "stopped: $($_ | Out-String)"
    throw
} finally {
    foreach ($file in $labels, $states, $ribbon, $problems) { $file.Dispose() }
    if ($OwnedExcel) { if ($book) { $book.Saved = $true; $book.Close($false) }; $excel.EnableEvents, $excel.ScreenUpdating = $was; $excel.Visible = $false; [IO.File]::WriteAllText($Result, '{}') }
    else {
    try { foreach ($b in @($excel.Workbooks)) { $b.Saved = $true; $b.Close($false) }; $excel.Quit() } catch { }
    $null = [Runtime.InteropServices.Marshal]::FinalReleaseComObject($excel)
    [GC]::Collect(); [GC]::WaitForPendingFinalizers()
    # Only the Excel this script started, and only when it did not close.
    $left = Get-Process -Id $owned -ErrorAction Ignore
    if ($left -and !$left.WaitForExit(15000) -and $left.StartTime -eq $started) { Stop-Process -Id $owned }
    }
}
Get-ChildItem $Out | Select-Object Name, Length
