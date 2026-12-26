<#
One round of an update on a Windows computer, with the kit that update-trial.sh makes
(docs/architecture/APP_UPDATES.md, "A trial on Windows").

  .\Try-Update.ps1 Start    installs the kit's old version in a folder of its own, serves the update on this computer
                            only, and starts DNA Calc twice, once for each workbook
  .\Try-Update.ps1 Status   says which version every file is, what runs, and what was fetched
  .\Try-Update.ps1 Damage   serves a list that was changed after it was signed, from now on; Repair ends that
  .\Try-Update.ps1 Stop     ends the server, and removes the trial's folder once its DNA Calcs are closed

It changes nothing of an installed DNA Calc: the trial has its own program folder, settings, page data and updates under
%TEMP%\dna-update-trial.
#>
param(
    [Parameter(Mandatory = $true, Position = 0)][ValidateSet('Start', 'Status', 'Damage', 'Repair', 'Stop', 'Serve')][string]$Step,
    [string]$Work = (Join-Path ([IO.Path]::GetTempPath()) 'dna-update-trial')
)
$ErrorActionPreference = 'Stop'
$Kit = $PSScriptRoot
$Exe = 'dna-calc-desktop.exe'
$Install = Join-Path $Work 'DNA Calc trial'
$Data = Join-Path $Work 'data'
$Mark = Join-Path $Work 'made-by-Try-Update.txt'
$Pid_ = Join-Path $Work 'server.pid'
$Log = Join-Path $Work 'server.log'
$Damaged = Join-Path $Work 'damaged'

function Get-Sum([string]$path) { (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash }

function Get-Programs { @(Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith($Work, [StringComparison]::OrdinalIgnoreCase) }) }

function Start-Books {
    # The programs that the trial starts, and those that they start, keep their data in the trial's folder.
    $before = $env:LOCALAPPDATA
    $env:LOCALAPPDATA = $Data
    try {
        foreach ($book in 'One.xlsx', 'Two.xlsx') {
            Start-Process -FilePath (Join-Path $Install $Exe) -ArgumentList ('"' + (Join-Path $Work $book) + '"') -WorkingDirectory $Install
        }
    } finally { $env:LOCALAPPDATA = $before }
}

function Send-Answer($context) {
    $name = $context.Request.Url.AbsolutePath.TrimStart('/')
    $path = Join-Path $Kit $name
    $answer = $context.Response
    if ($name -notmatch '^updates/dna-calc-windows-x64/[A-Za-z0-9._-]+$' -or -not (Test-Path -LiteralPath $path)) {
        $answer.StatusCode = 404
        $bytes = [byte[]]@()
    } else {
        $bytes = [IO.File]::ReadAllBytes($path)
        if ($name.EndsWith('/release.json') -and (Test-Path -LiteralPath $Damaged)) {
            $bytes = [Text.Encoding]::UTF8.GetBytes([Text.Encoding]::UTF8.GetString($bytes).Replace("the trial's new version", "the trial's bad version"))
        }
    }
    Add-Content -LiteralPath $Log ('{0:HH:mm:ss} {1} {2} {3}' -f (Get-Date), $answer.StatusCode, $bytes.Length, $name)
    $answer.ContentLength64 = $bytes.Length
    $answer.OutputStream.Write($bytes, 0, $bytes.Length)
    $answer.Close()
}

switch ($Step) {
    'Serve' {
        $listener = New-Object Net.HttpListener
        $listener.Prefixes.Add('http://localhost:8099/')
        $listener.Start()
        while ($true) {
            $context = $listener.GetContext()
            try { Send-Answer $context } catch { Add-Content -LiteralPath $Log "failed: $_" }
        }
    }
    'Start' {
        if (Test-Path -LiteralPath $Work) { throw "$Work is there already: run Stop first" }
        New-Item -ItemType Directory -Path $Install, $Data | Out-Null
        Set-Content -LiteralPath $Mark 'Everything in this folder belongs to the trial.'
        Copy-Item -Path (Join-Path $Kit 'old\*') -Destination $Install
        Copy-Item -Path (Join-Path $Kit 'books\*') -Destination $Work
        $shell = (Get-Process -Id $PID).Path
        $server = Start-Process -FilePath $shell -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass',
            '-File', ('"' + $PSCommandPath + '"'), 'Serve', '-Work', ('"' + $Work + '"')
        Set-Content -LiteralPath $Pid_ $server.Id
        Start-Books
        'Two DNA Calcs start. Change a cell in Two. "Update ready" comes to the title bars in about half a minute.'
    }
    'Status' {
        foreach ($file in Get-ChildItem -LiteralPath $Install -File) {
            $sum = Get-Sum $file.FullName
            $is = @(foreach ($version in 'old', 'new') {
                $of = Join-Path (Join-Path $Kit $version) $file.Name
                if ((Test-Path -LiteralPath $of) -and (Get-Sum $of) -eq $sum) { $version }
            }) -join ' and '
            '{0,-28} {1}' -f $file.Name, $(if ($is) { $is } else { 'NEITHER VERSION' })
        }
        'Running: {0}' -f ((Get-Programs | ForEach-Object { '{0} ({1})' -f $_.ProcessName, $_.Id }) -join ', ')
        if (Test-Path -LiteralPath $Log) { Get-Content -LiteralPath $Log | Select-Object -Last 12 }
    }
    'Damage' { Set-Content -LiteralPath $Damaged ''; 'The list is changed from now on.' }
    'Repair' { Remove-Item -LiteralPath $Damaged -ErrorAction SilentlyContinue; 'The list is as it was signed.' }
    'Stop' {
        if (-not (Test-Path -LiteralPath $Mark)) { throw "$Work was not made by this script" }
        if (Test-Path -LiteralPath $Pid_) {
            $server = Get-Process -Id ([int](Get-Content -LiteralPath $Pid_)) -ErrorAction SilentlyContinue
            if ($server -and $server.ProcessName -match '^(powershell|pwsh)$') { Stop-Process -InputObject $server }
            Remove-Item -LiteralPath $Pid_
        }
        $left = @(Get-Programs)
        if ($left.Count) { throw "close the trial's DNA Calcs first, then run Stop again: $(($left | ForEach-Object { $_.Id }) -join ', ')" }
        Remove-Item -LiteralPath $Work -Recurse -Force
        'The trial is gone.'
    }
}
