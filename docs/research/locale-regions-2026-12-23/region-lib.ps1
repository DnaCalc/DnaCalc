# Gives one running Excel another Windows region. The person's region values (HKCU\Control Panel\International, nothing
# else) hold the other region only while that Excel reads them, and are put back at once; other programs are not told.
# A second process puts them back too, if this one dies. Refuses while the PC is in use.
$RegionKey = 'HKCU:\Control Panel\International'
Add-Type @"
using System; using System.Text; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Rg { [DllImport("kernel32.dll", CharSet=CharSet.Unicode)] static extern int GetLocaleInfoEx(string n, uint t, StringBuilder s, int l);
 public static string Get(string n, uint t) { var s = new StringBuilder(256); return GetLocaleInfoEx(n, t | 0x80000000u, s, 256) > 0 ? s.ToString() : null; }
 [StructLayout(LayoutKind.Sequential)] struct LI { public uint s, t; } [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LI t); public static uint Idle() { var t = new LI(); t.s = 8; GetLastInputInfo(ref t); return ((uint)Environment.TickCount - t.t) / 1000; }
 delegate bool CB(IntPtr h, IntPtr d); [DllImport("user32.dll")] static extern bool EnumWindows(CB c, IntPtr d); [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
 [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, string l, uint f, uint ms, out IntPtr r);
 public static int Tell(uint pid) { var a = new List<IntPtr>(); EnumWindows((h, d) => { uint p; GetWindowThreadProcessId(h, out p); if (p == pid) a.Add(h); return true; }, IntPtr.Zero); IntPtr r; foreach (var h in a) SendMessageTimeout(h, 0x1A, IntPtr.Zero, "intl", 2, 3000, out r); return a.Count; } }
"@
$LcTypes = [ordered]@{ LocaleName = 0x5C; Locale = 0x01; sLanguage = 0x03; iCountry = 0x05; sList = 0x0C; iMeasure = 0x0D; sDecimal = 0x0E; sThousand = 0x0F; sGrouping = 0x10; iDigits = 0x11; iLZero = 0x12; iNegNumber = 0x1010; sNativeDigits = 0x13; NumShape = 0x1014; sCurrency = 0x14; sMonDecimalSep = 0x16; sMonThousandSep = 0x17; sMonGrouping = 0x18; iCurrDigits = 0x19; iCurrency = 0x1B; iNegCurr = 0x1C; sPositiveSign = 0x50; sNegativeSign = 0x51; sDate = 0x1D; sTime = 0x1E; sShortDate = 0x1F; sLongDate = 0x20; sYearMonth = 0x1006; sTimeFormat = 0x1003; sShortTime = 0x79; iDate = 0x21; iTime = 0x23; iTLZero = 0x25; iTimePrefix = 0x1005; s1159 = 0x28; s2359 = 0x29; iCalendarType = 0x1009; iFirstDayOfWeek = 0x100C; iFirstWeekOfYear = 0x100D; iPaperSize = 0x100A }
function Read-RegionValues { $o = [ordered]@{}; $k = Get-Item $RegionKey; foreach ($n in $k.GetValueNames()) { $o[$n] = [string]$k.GetValue($n) }; $o }
function Restore-RegionValues([string]$File) { $j = Get-Content $File -Raw | ConvertFrom-Json; $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Control Panel\International', $true); foreach ($p in $j.PSObject.Properties) { if ([string]$k.GetValue($p.Name) -cne [string]$p.Value) { $k.SetValue($p.Name, [string]$p.Value, 'String') } }; foreach ($n in $k.GetValueNames()) { if (-not $j.PSObject.Properties[$n]) { $k.DeleteValue($n) } }; $k.Dispose() }
# -Read is run while the other region is in force; it returns true once Excel has taken it. The change is made by
# region-outside.ps1, in a process outside the Claude app.
function Use-Region([string]$Name, [uint32]$ExcelPid, [string]$Dir, [scriptblock]$Read) {
  Remove-Item "$Dir\region-outside.json", "$Dir\region-done.flag" -ErrorAction Ignore; $from = Get-Date; $took = $false
  $exe = (Get-Process -Id $PID).Path; $c = "`"$exe`" -NoProfile -WindowStyle Hidden -File `"$PSScriptRoot\region-outside.ps1`" -Name $Name -Dir `"$Dir`""
  $null = Invoke-CimMethod Win32_Process -MethodName Create -Arguments @{ CommandLine = $c }
  try { for ($i = 0; $i -lt 80 -and !(Test-Path "$Dir\region-outside.json"); $i++) { Start-Sleep -Milliseconds 100 }
    $j = Get-Content "$Dir\region-outside.json" -Raw | ConvertFrom-Json; if (!$j.changed) { throw "the region was not changed: $($j.error)" }
    for ($i = 0; $i -lt 6 -and !$took; $i++) { $null = [Rg]::Tell($ExcelPid); Start-Sleep -Milliseconds 300; $took = [bool](& $Read) }
  } finally { [IO.File]::WriteAllText("$Dir\region-done.flag", 'x') }
  for ($i = 0; $i -lt 200; $i++) { Start-Sleep -Milliseconds 100; $j = Get-Content "$Dir\region-outside.json" -Raw | ConvertFrom-Json; if ($null -ne $j.restored -or $j.error) { break } }
  [ordered]@{ region = $Name; took = $took; seconds = $j.seconds; restored = [bool]$j.restored; error = $j.error; others = @(Get-Process EXCEL -ErrorAction Ignore | Where-Object { $_.StartTime -gt $from.AddSeconds(-3) } | ForEach-Object Id) } }
