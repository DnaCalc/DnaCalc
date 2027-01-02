<#
DNA Calc's title bar as a person uses it, with the real mouse and keyboard (dc-c6lku), on a Windows machine where nobody is at
work, such as one of GitHub's: program.yml, part `title-bar`.

  .\Try-TitleBar.ps1 -Program dna-calc-desktop.exe -Page folder -Pictures folder

It looks at each scale that the screen can be set to, and puts the screen's own back.
#>
param(
    [Parameter(Mandatory = $true)][string]$Program,
    [Parameter(Mandatory = $true)][string]$Page,
    [Parameter(Mandatory = $true)][string]$Pictures
)
. (Join-Path $PSScriptRoot 'Installer-Tools.ps1')
. (Join-Path $PSScriptRoot 'Screen-Tools.ps1')
New-Item -ItemType Directory -Force $Pictures | Out-Null
$Pictures = (Resolve-Path $Pictures).Path
Add-Type -Namespace Bar -Name Native -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
[StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out Rect rect);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref Point point);
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")] public static extern bool IsWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int width, int height, uint flags);
[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Point point);
[DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint action, int value, IntPtr with, uint how);
[DllImport("user32.dll")] static extern int ChangeDisplaySettingsW(byte[] mode, uint how);
// The screen in this size, in pixels (DEVMODEW: its size at 68, what it tells at 72, width at 172, height at 176).
public static bool SetScreen(int width, int height) {
    var mode = new byte[220];
    BitConverter.GetBytes((ushort)220).CopyTo(mode, 68);
    BitConverter.GetBytes(0x180000).CopyTo(mode, 72);
    BitConverter.GetBytes(width).CopyTo(mode, 172);
    BitConverter.GetBytes(height).CopyTo(mode, 176);
    return ChangeDisplaySettingsW(mode, 0) == 0;
}
'@
# Pixels as the screen has them.
[void][Bar.Native]::SetProcessDpiAwarenessContext([IntPtr]-4)

# 200 % needs a large screen.
foreach ($size in @(2560, 1440), @(1920, 1080)) { if ([Bar.Native]::SetScreen($size[0], $size[1])) { break } }
Start-Sleep -Seconds 2
Write-Host "INSTALLER note    the screen is $([Windows.Forms.SystemInformation]::PrimaryMonitorSize)"

function Start-Calc {
    $arguments = '--app', '--assets', "`"$Page`"", '--debug-port', $port, '--size', '1100x700'
    $script:run = Start-Process $Program -ArgumentList $arguments -PassThru -RedirectStandardError (Join-Path $Pictures "program-$([DateTime]::Now.ToString('HHmmss')).log")
    [void]$run.Handle
    Wait-Until 'the window' { $script:window = ([Seen.Native]::Top() | Where-Object { $_.Process -eq $run.Id -and $_.Class -eq 'XLMAIN' } | Select-Object -First 1).Handle; $window }
}
function Wait-Until([string]$what, [scriptblock]$body, [int]$seconds = 15) {
    for ($until = (Get-Date).AddSeconds($seconds); (Get-Date) -lt $until; Start-Sleep -Milliseconds 100) { if (& $body) { return } }
    Save-Picture "missing-$([DateTime]::Now.ToString('HHmmss'))"
    throw "not in $seconds s: $what"
}
function Get-Rect { $rect = New-Object Bar.Native+Rect; [void][Bar.Native]::GetWindowRect($window, [ref]$rect); $rect }
function Get-Width { $rect = New-Object Bar.Native+Rect; [void][Bar.Native]::GetClientRect($window, [ref]$rect); $rect.Right }
# A place of the page on the screen. A negative x counts from the right.
function Get-Place([double]$x, [double]$y) {
    $scale = [Bar.Native]::GetDpiForWindow($window) / 96
    $at = New-Object Bar.Native+Point
    $at.X = [int]$(if ($x -lt 0) { (Get-Width) + $x * $scale } else { $x * $scale })
    $at.Y = [int]($y * $scale)
    [void][Bar.Native]::ClientToScreen($window, [ref]$at)
    $at
}
function Move-Mouse($at) { [void][Bar.Native]::SetCursorPos($at.X, $at.Y); [Bar.Native]::mouse_event(1, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
function Send-Mouse([uint32]$flags) { [Bar.Native]::mouse_event($flags, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }
function Set-Press($at, [int]$times = 1) { Move-Mouse $at; foreach ($one in 1..$times) { Send-Mouse 2; Send-Mouse 4 } }
function Send-Key([byte[]]$keys) {
    foreach ($key in $keys) { [Bar.Native]::keybd_event($key, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }
    [array]::Reverse($keys)
    foreach ($key in $keys) { [Bar.Native]::keybd_event($key, 0, 2, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40 }
}
function Move-From($from, [int]$right, [int]$down) {
    Move-Mouse $from; Send-Mouse 2; Start-Sleep -Milliseconds 300
    foreach ($step in 1..10) { $at = $from; $at.X += [int]($right * $step / 10); $at.Y += [int]($down * $step / 10); Move-Mouse $at }
    Send-Mouse 4; Start-Sleep -Milliseconds 300
}
function Test-Menu { @([Seen.Native]::Top() | Where-Object Class -eq '#32768').Count -gt 0 }
function Assert([bool]$so, [string]$what) { if (-not $so) { Save-Picture "wrong-$([DateTime]::Now.ToString('HHmmss'))"; throw $what } }
$large = { [Bar.Native]::IsZoomed($window) }
# Between the quick buttons and the view menu, in a window 900 wide too.
$free = { Get-Place 450 20 }

function Test-Bar([string]$name) {
    Check "$name`: one bar" {
        [void][Bar.Native]::SetForegroundWindow($window)
        Move-Mouse (Get-Place 300 400)
        Start-Sleep -Milliseconds 500
        $rect = Get-Rect; $top = Get-Place 0 0
        Assert ($top.Y -eq $rect.Top) "the page begins $($top.Y - $rect.Top) pixels below the window's top"
        Save-Picture "$name-1-window"
        "scale $([Bar.Native]::GetDpiForWindow($window) / 96)"
    }
    Check "$name`: a drag moves the window" {
        $before = Get-Rect
        Move-From (& $free) 60 40
        $now = Get-Rect
        # The window follows from the mouse's first step.
        Assert ([Math]::Abs($now.Left - $before.Left - 60) -le 14 -and [Math]::Abs($now.Top - $before.Top - 40) -le 10) "moved by $($now.Left - $before.Left), $($now.Top - $before.Top)"
        Assert ($now.Right - $now.Left -eq $before.Right - $before.Left) 'another width'
    }
    Check "$name`: the top edge makes it higher" {
        $before = Get-Rect
        Move-From (Get-Place 500 2) 0 30
        $now = Get-Rect
        Assert ([Math]::Abs($now.Top - $before.Top - 30) -le 3 -and $now.Bottom -eq $before.Bottom) "top $($before.Top) to $($now.Top), bottom $($before.Bottom) to $($now.Bottom)"
    }
    Check "$name`: double-click, and the button, make it large and small" {
        $before = Get-Rect
        Start-Sleep -Milliseconds 700
        Get-FromPage $there "(window.__presses = []) && ['mousedown', 'mouseup'].forEach(kind => window.addEventListener(kind, e => window.__presses.push([kind, e.detail, e.clientX, e.clientY, Math.round(e.timeStamp), e.target.className]), true))" | Out-Null
        Set-Press (& $free) 2
        try { Wait-Until 'maximized by a double-click' $large 5 }
        catch {
            Write-Host "INSTALLER note    the page heard $(Get-FromPage $there 'JSON.stringify(window.__presses)')"
            Get-FromPage $there "void window.chrome.webview.postMessage('desktop:title-bar:size')" | Out-Null
            Start-Sleep -Seconds 1
            Write-Host "INSTALLER note    asked by the page alone, the window is $(if (& $large) { 'large' } else { 'as it was' })"
            throw
        }
        Start-Sleep -Milliseconds 700
        Save-Picture "$name-2-maximized"
        # The corner of the screen closes: the button reaches it.
        $screen = [Windows.Forms.Screen]::FromHandle($window).WorkingArea
        $top = Get-Place 0 0
        Assert ($top.Y -eq $screen.Top) "the page begins at $($top.Y) on the screen"
        Set-Press (& $free) 2
        Wait-Until 'small again by a double-click' { -not (& $large) }
        Set-Press (Get-Place -69 20)
        Wait-Until 'maximized by its button' $large
        Start-Sleep -Milliseconds 400
        Set-Press (Get-Place -69 20)
        Wait-Until 'small again by its button' { -not (& $large) }
        Start-Sleep -Milliseconds 400
        $now = Get-Rect
        Assert ("$($now.Left) $($now.Top) $($now.Right) $($now.Bottom)" -eq "$($before.Left) $($before.Top) $($before.Right) $($before.Bottom)") 'another place than before'
    }
    Check "$name`: the system menu, by mouse and by Alt+Space" {
        Move-Mouse (& $free); Send-Mouse 8; Send-Mouse 16
        Wait-Until 'the menu by a right-click' { Test-Menu } 5
        Save-Picture "$name-3-menu"
        Send-Key 0x1B
        Wait-Until 'the menu gone' { -not (Test-Menu) } 5
        Move-Mouse (Get-Place -190 20); Send-Mouse 8; Send-Mouse 16
        Wait-Until 'the same menu at a button of the bar' { Test-Menu } 5
        Send-Key 0x1B
        Wait-Until 'that menu gone' { -not (Test-Menu) } 5
        Set-Press (Get-Place 300 400)
        Send-Key 0x12, 0x20
        Wait-Until 'the menu by Alt+Space' { Test-Menu } 5
        # X is Maximize there.
        Send-Key 0x58
        Wait-Until 'maximized by the menu' $large
        Send-Key 0x12, 0x20
        Wait-Until 'the menu of a large window' { Test-Menu } 5
        Send-Key 0x52
        Wait-Until 'restored by the menu' { -not (& $large) }
    }
    Check "$name`: hover, snap layouts, and minimize" {
        Move-Mouse (Get-Place -23 20); Start-Sleep -Milliseconds 300; Save-Picture "$name-4-over-close"
        Move-Mouse (Get-Place -69 20); Start-Sleep -Milliseconds 1800; Save-Picture "$name-5-over-maximize"
        Send-Key 0x1B
        Set-Press (Get-Place -115 20)
        Wait-Until 'minimized' { [Bar.Native]::IsIconic($window) }
        [void][Bar.Native]::ShowWindow($window, 9)
        Wait-Until 'back' { -not [Bar.Native]::IsIconic($window) }
        Start-Sleep -Milliseconds 600
    }
}

Check 'the window shows its bar at once' {
    Start-Calc
    Save-Picture '0-start'
    [void][Bar.Native]::SetWindowPos($window, [IntPtr]::Zero, 60, 60, 0, 0, 0x15)
    $script:there = Wait-Page "!!document.querySelector('.dna-book-mast') && !!document.querySelector('[data-cell=A1], canvas')" 'the page' 90
    Start-Sleep -Seconds 2
}
if ($window -and $there) {
    Test-Bar '100'
    Check 'another window is active' {
        $other = Start-Process notepad -PassThru
        Start-Sleep -Seconds 3
        Assert ((Get-FromPage $there "document.documentElement.hasAttribute('data-dna-inactive')") -eq $true) 'the page does not know'
        Save-Picture '6-inactive'
        Stop-Process -Id $other.Id -Force
        Get-Process notepad -ErrorAction SilentlyContinue | Stop-Process -Force
        [void][Bar.Native]::SetForegroundWindow($window)
        Set-Press (Get-Place 300 400)
        Start-Sleep -Milliseconds 500
        Assert ((Get-FromPage $there "document.documentElement.hasAttribute('data-dna-inactive')") -eq $false) 'the page still fades'
    }
    # SPI_SETLOGICALDPIOVERRIDE: steps of 25 % from the scale that Windows recommends for the screen.
    foreach ($step in 2, 4) {
        $name = "$(100 + 25 * $step)"
        [void][Bar.Native]::SystemParametersInfoW(0x009F, $step, [IntPtr]::Zero, 1)
        Start-Sleep -Seconds 4
        $has = [Bar.Native]::GetDpiForWindow($window) * 100 / 96
        if ($has -lt 110) { Write-Host "INSTALLER note    this screen stays at $has %"; continue }
        [void][Bar.Native]::SetWindowPos($window, [IntPtr]::Zero, 20, 20, [int](900 * $has / 100), [int](500 * $has / 100), 0x14)
        Start-Sleep -Seconds 1
        Test-Bar $name
    }
    [void][Bar.Native]::SystemParametersInfoW(0x009F, 0, [IntPtr]::Zero, 1)
    Start-Sleep -Seconds 3
    Check 'the buttons outlive the page' {
        Invoke-Page $there 'Page.crash' @{} -ErrorAction SilentlyContinue | Out-Null
    }
    Start-Sleep -Seconds 2
    Save-Picture '7-crashed'
    Check 'the bar drags and closes without its page' {
        $before = Get-Rect
        Move-From (& $free) 50 30
        $now = Get-Rect
        Assert ([Math]::Abs($now.Left - $before.Left - 50) -le 3) 'it does not move'
        Set-Press (Get-Place -23 20)
        Wait-Until 'closed, or a question about closing' { $run.HasExited -or @([Seen.Native]::Top() | Where-Object { $_.Process -eq $run.Id -and $_.Class -eq '#32770' }).Count } 20
        "the program $(if ($run.HasExited) { 'ended' } else { 'asks' })"
    }
    Get-Process dna-calc-desktop -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Seconds 2
    Check 'Close closes' {
        Start-Calc
        $script:there = Wait-Page "!!document.querySelector('.dna-book-mast')" 'the page' 90
        Start-Sleep -Seconds 2
        Set-Press (Get-Place -23 20)
        Wait-Until 'the end of the program' { $run.HasExited } 20
    }
}
Write-Host "INSTALLER RESULT  $failed failed"
exit [int]($failed -gt 0)
