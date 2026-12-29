# Runs a trial in a PowerShell of its own and ends it at a limit, with a picture of the screen and the programs that run. GitHub
# keeps no log of a step that it can't end.
#   .\Limit-Trial.ps1 -Minutes 10 -Folder results -Trial Try-OpenUpdate.ps1 -With '-Msi','new.msi'
param([int]$Minutes, [string]$Folder, [string]$Trial, [string[]]$With)
$log = Join-Path $Folder 'installer.log'
$errors = Join-Path $Folder 'errors.log'
$run = Start-Process pwsh -ArgumentList (@('-NoProfile', '-File', (Join-Path $PSScriptRoot $Trial)) + $With) -PassThru -NoNewWindow -RedirectStandardOutput $log -RedirectStandardError $errors
[void]$run.Handle
$code = 1
if ($run.WaitForExit($Minutes * 60000)) { $code = $run.ExitCode } else {
    Get-CimInstance Win32_Process | Where-Object Name -match 'pwsh|msiexec|dna-calc|WebView2|cscript|cmd' | ForEach-Object { "$($_.ProcessId) of $($_.ParentProcessId) $($_.CommandLine)" } | Set-Content (Join-Path $Folder 'programs.log')
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    $size = [Windows.Forms.SystemInformation]::VirtualScreen
    $picture = New-Object Drawing.Bitmap $size.Width, $size.Height
    try { [Drawing.Graphics]::FromImage($picture).CopyFromScreen($size.Location, [Drawing.Point]::Empty, $size.Size); $picture.Save((Join-Path $Folder 'limit.png')) } catch { "$_" }
    taskkill /PID $run.Id /T /F
    Write-Host "INSTALLER FAILED  the trial did not end in $Minutes minutes"
}
Get-Process msiexec, dna-calc-desktop -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Get-Content $log, $errors
exit $code
