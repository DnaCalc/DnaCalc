$ErrorActionPreference='Continue'
$f="$env:TEMP\Jobs.xlsx"; Set-Content $f x
$s=Start-Process .\target\release\comseen.exe -ArgumentList $f,120 -PassThru -NoNewWindow -RedirectStandardOutput out.txt -RedirectStandardError err.txt
Start-Sleep 2
@"
`$o=[Runtime.InteropServices.Marshal]::BindToMoniker('$f')
1..5|%{`$n=[System.__ComObject].InvokeMember('Name','GetProperty',`$null,`$o,`$null)}
"got `$n"; Start-Sleep 3
[void][Runtime.InteropServices.Marshal]::FinalReleaseComObject(`$o); Start-Sleep 2
"@ | Set-Content ps.ps1
"--- Windows PowerShell"; powershell -NoProfile -File ps.ps1
"--- PowerShell 7"; pwsh -NoProfile -File ps.ps1
"Set o=GetObject(""$f""):WScript.Echo o.Name:WScript.Sleep 2000" | Set-Content t.vbs
"--- VBScript"; cscript //nologo t.vbs
"--- Python"; pip install -q pywin32
"import win32com.client,time,sys`no=win32com.client.GetObject(r'$f')`nprint(o.Name);sys.stdout.flush();time.sleep(int(sys.argv[1]))" | Set-Content t.py
cmd /c "python t.py 2"
"--- Python, killed while it holds the object"; $p=Start-Process python -ArgumentList 't.py','300' -PassThru -NoNewWindow; Start-Sleep 5; "kill $($p.Id)"; taskkill /f /t /pid $p.Id
$s.WaitForExit(); Get-Content out.txt,err.txt
