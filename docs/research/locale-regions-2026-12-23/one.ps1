# One region: change it outside the app, start my own Excel outside the app, put the values back once that Excel has read them.
param([Parameter(Mandatory)][string]$Name, [switch]$Control)
$w = 'C:\Work\DnaCalc\codex-runs\batch-plan\win\region2'; $o = "$w\$Name"; if (Test-Path $o) { throw 'folder exists' }; [void][IO.Directory]::CreateDirectory($o); $exe = (Get-Process -Id $PID).Path
function Out-Run([string]$c) { $r = Invoke-CimMethod Win32_Process -MethodName Create -Arguments @{ CommandLine = "`"$exe`" -NoProfile -WindowStyle Hidden $c" }; if ($r.ReturnValue) { throw "start $($r.ReturnValue)" } }
$from = Get-Date; $j = $null
if (-not $Control) { Out-Run "-File `"$w\region-outside.ps1`" -Name $Name -Dir `"$o`" -Hold 60"; for ($i = 0; $i -lt 100 -and !(Test-Path "$o\region-outside.json"); $i++) { Start-Sleep -Milliseconds 100 }; $j = Get-Content "$o\region-outside.json" -Raw | ConvertFrom-Json; if (!$j.changed) { "not changed: $($j.error)"; exit 1 } }
Out-Run "-File `"$w\start.ps1`" -Name $Name"
if (-not $Control) { for ($i = 0; $i -lt 900; $i++) { Start-Sleep -Milliseconds 100; $j = Get-Content "$o\region-outside.json" -Raw | ConvertFrom-Json; if ($null -ne $j.restored -or $j.error) { break } }; "$Name held $($j.seconds) s, restored $($j.restored) $($j.error)"; if (!$j.restored) { 'NOT RESTORED'; exit 2 } }
$to = Get-Date; for ($i = 0; $i -lt 900 -and !(Test-Path "$o\ended.flag"); $i++) { Start-Sleep 1 }
"service Excels started meanwhile: $(@(Get-CimInstance Win32_Process -Filter "Name='EXCEL.EXE'" | Where-Object { $_.CommandLine -match 'excel-service-v2' -and $_.CreationDate -gt $from.AddSeconds(-2) -and $_.CreationDate -lt $to.AddSeconds(2) }).Count)"
$r = Get-Content "$o\result.json" -Raw | ConvertFrom-Json; "$Name rows $($r.rows.Count) failed [$($r.failed)] $($r.international | ConvertTo-Json -Compress) short $($r.short_date) then $($r.short_date_after) long $($r.long_date)"
