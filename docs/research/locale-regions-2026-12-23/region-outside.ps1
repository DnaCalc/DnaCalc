# Runs OUTSIDE the Claude app (region-lib.ps1 starts it): what the app writes in the registry stays in its private copy, and
# Windows' locale functions do not read that. Gives the account another region until $Dir\region-done.flag appears, 15 seconds
# at most, then puts every value back and writes what it did to $Dir\region-outside.json.
param([Parameter(Mandatory)][string]$Name, [Parameter(Mandatory)][string]$Dir, [int]$IdleSeconds = 600, [int]$Hold = 60)
$ErrorActionPreference = 'Stop'; $env:DNACALC_REGION_LIB_ONLY = '1'; . "$PSScriptRoot\region-lib.ps1"
$o = [ordered]@{ region = $Name; changed = $false; restored = $null; seconds = 0; error = $null }; $file = "$Dir\region-before.json"
function Say { [IO.File]::WriteAllText("$Dir\region-outside.tmp", ($o | ConvertTo-Json)); Move-Item -Force "$Dir\region-outside.tmp" "$Dir\region-outside.json" }
try { if ([Rg]::Idle() -lt $IdleSeconds) { throw 'the PC is in use' }
  [IO.File]::WriteAllText($file, ((Read-RegionValues) | ConvertTo-Json)); [IO.File]::WriteAllText("$Dir\region-changed.flag", $Name)
  $guard = "Start-Sleep $($Hold + 15); if (Test-Path '$Dir\region-changed.flag') { . '$PSScriptRoot\region-lib.ps1'; Restore-RegionValues '$file'; Remove-Item '$Dir\region-changed.flag' }"
  $null = Start-Process pwsh -WindowStyle Hidden -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($guard)))
  $from = Get-Date
  try { $k = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Control Panel\International', $true); $have = $k.GetValueNames()
    foreach ($n in $LcTypes.Keys) { if ($n -notin $have) { continue }; $v = [Rg]::Get($Name, $LcTypes[$n]); if ($null -eq $v) { continue }; if ($n -eq 'Locale') { $v = $v.PadLeft(8, '0') }; $k.SetValue($n, $v, 'String') }; $k.Dispose()
    $o.changed = $true; Say
    while (!(Test-Path "$Dir\region-done.flag") -and ((Get-Date) - $from).TotalSeconds -lt $Hold -and [Rg]::Idle() -ge 5) { Start-Sleep -Milliseconds 50 }
  } finally { Restore-RegionValues $file; Remove-Item "$Dir\region-changed.flag" -ErrorAction Ignore; $o.seconds = ((Get-Date) - $from).TotalSeconds }
  $was = Get-Content $file -Raw | ConvertFrom-Json; $now = Read-RegionValues
  $o.restored = !(@($was.PSObject.Properties | Where-Object { [string]$now[$_.Name] -cne [string]$_.Value }).Count) -and (@($now.Keys).Count -eq @($was.PSObject.Properties).Count)
} catch { $o.error = $_.Exception.Message }
Say
