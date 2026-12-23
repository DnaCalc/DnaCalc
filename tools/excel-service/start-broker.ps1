# Starts the Excel answer service on the Windows host, on its own private desktop: three workers, the relays to the
# Linux hosts and the v1 file queue. For a start by hand; the scheduled task "DnaCalc Touchstone broker" uses `broker.py start`.
# State (logs, crash and deadline lists, learnt costs) goes to $State and stays out of the repository.
param([string]$State = 'C:\Work\DnaCalc\codex-runs\excel-service-v2', [string]$Queue = (Join-Path $env:USERPROFILE 'excel-queue'), [string]$Desktop = 'DnaCalcExcelV2')
$tools = Split-Path $PSScriptRoot
$cmd = "py -3 `"$PSScriptRoot\touchstone\broker.py`" run --state `"$State`" --workers 3 --local-queue `"$Queue`" --hosts dna-firehorse dna-koderbot --relay-v1-queue `"~/excel-queue`" --relay-socket `"~/.excel-service/excel.sock`" --desktop $Desktop --leak-every 100 --addin-worker EUROTOOL.XLAM --admission policy:admission"
& (Join-Path $tools 'excel-session\on-private-desktop.ps1') -Command $cmd -Log (Join-Path $State 'console.log') -GuardOut (Join-Path $State 'guard.json') -SessionRoot (Join-Path $State 'excel') -DesktopName $Desktop
