# Session-host job, dc-g0n31: the locale questions in an Excel that was started while Windows had another region. ../one.ps1 starts it.
param($OwnedExcel, [string]$Result)
$ErrorActionPreference = 'Stop'; [Threading.Thread]::CurrentThread.CurrentCulture = 'en-US'; $x = $OwnedExcel; $dir = Split-Path $Result; . "$dir\..\battery.ps1"
$out = [ordered]@{ build = "$($x.Version).$($x.Build)"; name = (Split-Path $dir -Leaf); international = [ordered]@{}; rows = @() }
function Save { [IO.File]::WriteAllText($Result, (ConvertTo-Json -InputObject $out -Depth 6), [Text.UTF8Encoding]::new($false)) }
try { foreach ($p in ([ordered]@{ country = 2; decimal = 3; thousands = 4; list = 5; currency = 25; date_separator = 17; time_separator = 18; date_order = 32; hour24 = 33; currency_before = 37; currency_space = 36; currency_negative = 38; metric = 35; day_code = 21; month_code = 20; year_code = 19 }).GetEnumerator()) { $out.international[$p.Key] = "$($x.International($p.Value))" }
  $out.system_separators = $x.UseSystemSeparators; $b = $x.Workbooks.Add(); $s = $b.Worksheets.Item(1); $s.Range('A1').Value2 = 46000.75; Set-En $s.Range('A1') 'NumberFormat' 'm/d/yyyy'; $out.short_date = "$($s.Range('A1').Text)"; $s.Range('A2').Formula = '=TEXT(46000.75,"[$-F800]dddd, mmmm dd, yyyy")'; $out.long_date = "$($s.Range('A2').Value2)"; $null = $s.Cells.Clear()
  Save; [IO.File]::WriteAllText("$dir\region-done.flag", 'x'); $x.DisplayAlerts = $false; $out.rows = (Battery $s); Save
  $s.Cells.Clear() | Out-Null; $s.Range('A1').Value2 = 46000.75; Set-En $s.Range('A1') 'NumberFormat' 'm/d/yyyy'; $out.short_date_after = "$($s.Range('A1').Text)"
} catch { $out.failed = "$($_.Exception.Message) line $($_.InvocationInfo.ScriptLineNumber)" } finally { [IO.File]::WriteAllText("$dir\region-done.flag", 'x'); if ($b) { $b.Close($false) } }
Save
