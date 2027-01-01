# What the trials of an open DNA Calc share: its windows, its pages, and a change in H3. Read with `.` after Installer-Tools.ps1.
# Pictures go to `$Pictures`.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Namespace Seen -Name Native -UsingNamespace System.Text, System.Collections.Generic -MemberDefinition @'
delegate bool Visit(IntPtr window, IntPtr with);
[DllImport("user32.dll")] static extern bool EnumWindows(Visit visit, IntPtr with);
[DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr with);
[DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder text, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr window, StringBuilder text, int size);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr size, StringBuilder text, uint how, uint wait, out IntPtr said);
[DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
public class Window { public IntPtr Handle; public uint Process; public string Class; public string Text; }
static Window Read(IntPtr window) {
    var one = new Window { Handle = window };
    GetWindowThreadProcessId(window, out one.Process);
    var text = new StringBuilder(1024);
    GetClassNameW(window, text, 1024);
    one.Class = text.ToString();
    IntPtr said;
    var words = new StringBuilder(1024);
    SendMessageTimeoutW(window, 0x000D, (IntPtr)1024, words, 2, 500, out said);
    one.Text = words.ToString();
    return one;
}
public static Window[] Top() {
    var all = new List<Window>();
    EnumWindows((window, with) => { if (IsWindowVisible(window)) all.Add(Read(window)); return true; }, IntPtr.Zero);
    return all.ToArray();
}
public static Window[] Inside(IntPtr parent) {
    var all = new List<Window>();
    EnumChildWindows(parent, (window, with) => { if (IsWindowVisible(window)) all.Add(Read(window)); return true; }, IntPtr.Zero);
    return all.ToArray();
}
public static void Press(IntPtr button) { PostMessageW(button, 0x00F5, IntPtr.Zero, IntPtr.Zero); }
public static void Close(IntPtr window) { PostMessageW(window, 0x0010, IntPtr.Zero, IntPtr.Zero); }
'@

function Save-Picture([string]$name) {
    $size = [Windows.Forms.SystemInformation]::VirtualScreen
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    $draw = [Drawing.Graphics]::FromImage($picture)
    try { $draw.CopyFromScreen($size.Location, [Drawing.Point]::Empty, $size.Size); $picture.Save((Join-Path $Pictures "$name.png")) } catch { Write-Host "INSTALLER note    no picture: $_" }
    $draw.Dispose(); $picture.Dispose()
}

# Every DNA Calc shares one browser, which takes one port.
$port = 9341
function Get-Pages {
    try { @(Invoke-RestMethod "http://127.0.0.1:$port/json" -TimeoutSec 5 | ForEach-Object { $_ }) | Where-Object type -eq 'page' | ForEach-Object webSocketDebuggerUrl } catch { }
}

# Waits until the script is true in one of the programs' pages, and gives that page.
function Wait-Page([string]$script, [string]$what, [int]$seconds = 40) {
    for ($until = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $until; Start-Sleep -Milliseconds 300) {
        foreach ($page in Get-Pages) { try { if ((Get-FromPage $page $script) -eq $true) { return $page } } catch { } }
    }
    $shown = foreach ($page in Get-Pages) { try { Get-FromPage $page 'document.title + "\n" + document.body.innerText' } catch { "$_" } }
    throw "$what is not there. The pages show:`n$($shown -join "`n--`n")"
}

$cell = "document.querySelector('[data-cell=H3]')"
$bar = "document.querySelector(`"[data-dnacalc='formula-bar']`")"
function Set-Click([string]$page, [string]$what) {
    $at = Get-FromPage $page "(() => { const r = $what.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()"
    foreach ($type in 'mousePressed', 'mouseReleased') {
        Invoke-Page $page 'Input.dispatchMouseEvent' @{ type = $type; x = $at[0]; y = $at[1]; button = 'left'; clickCount = 1 } | Out-Null
    }
}

# Types a number into H3 of the workbook that the program has open.
function Set-Change([string]$number) {
    # Not the page that has a number already.
    $page = Wait-Page "!!$cell && !!$bar && !$cell.textContent.trim()" 'an untouched sheet'
    Set-Click $page $cell
    Set-Click $page $bar
    Invoke-Page $page 'Input.insertText' @{ text = $number } | Out-Null
    foreach ($type in 'keyDown', 'keyUp') {
        Invoke-Page $page 'Input.dispatchKeyEvent' @{ type = $type; key = 'Enter'; code = 'Enter'; windowsVirtualKeyCode = 13; text = $(if ($type -eq 'keyDown') { "`r" } else { '' }) } | Out-Null
    }
    Wait-Page "$cell.textContent.includes('$number')" "$number in H3" 15 | Out-Null
}
