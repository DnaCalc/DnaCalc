$ErrorActionPreference='Continue'
$out='C:\Work\DnaCalc\codex-runs\ww36\mtc-matrix.tsv'
$rows=New-Object System.Collections.Generic.List[string]
$rows.Add("step`tdetail`tresult")
$sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W -Namespace N -PassThru
function Launch { $a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false; [uint32]$p=0; [void]$sig::GetWindowThreadProcessId([IntPtr]$a.Hwnd,[ref]$p); $a.Workbooks.Add()|Out-Null; return @{app=$a;pid=$p} }
function Stop($s){ try{$s.app.DisplayAlerts=$false; $s.app.Quit()}catch{}; [void][Runtime.InteropServices.Marshal]::ReleaseComObject($s.app); [GC]::Collect(); [GC]::WaitForPendingFinalizers(); $pr=Get-Process -Id $s.pid -ErrorAction SilentlyContinue; if($pr){ $pr.WaitForExit(8000)|Out-Null; $pr=Get-Process -Id $s.pid -ErrorAction SilentlyContinue; if($pr){Stop-Process -Id $s.pid}} }
function Read($a){ $m=$a.MultiThreadedCalculation; "Enabled=$($m.Enabled) ThreadMode=$($m.ThreadMode) ThreadCount=$($m.ThreadCount)" }
function Put($a,$prop,$val){ try{ $a.MultiThreadedCalculation.$prop=$val; "ok -> "+(Read $a) }catch{ $e=$_.Exception; "ERR 0x{0:X8} {1} -> {2}" -f $e.HResult,($e.Message -replace "[\r\n]+"," "),(Read $a) } }
$s=Launch; $a=$s.app
$cpu=[Environment]::ProcessorCount
$rows.Add("meta`tbuild`t$($a.Version) $($a.Build) cpu=$((Get-CimInstance Win32_Processor|select -First 1 -Expand Name)) logical=$cpu culture=$((Get-Culture).Name)")
$orig=@{en=$a.MultiThreadedCalculation.Enabled;tm=$a.MultiThreadedCalculation.ThreadMode;tc=$a.MultiThreadedCalculation.ThreadCount;calc=$a.Calculation}
$rows.Add("pre-change`tfresh launch`t$(Read $a) Calculation=$($a.Calculation)")
$counts=@(0,1,$cpu,($cpu+1),1024,1025,-1,2)
foreach($calc in @(-4105,-4135)){
 $a.Calculation=$calc
 foreach($en in $true,$false){
  $a.MultiThreadedCalculation.Enabled=$en
  foreach($tm in 0,1){
   $rows.Add("mode`tcalc=$calc enabled=$en put ThreadMode=$tm`t$(Put $a 'ThreadMode' $tm)")
   foreach($c in $counts){ $rows.Add("count`tcalc=$calc enabled=$en tm=$tm put ThreadCount=$c`t$(Put $a 'ThreadCount' $c)") }
  }
 }
}
# re-enable cycle
$a.Calculation=-4105
$rows.Add("cycle`tput Enabled=false`t$(Put $a 'Enabled' $false)")
$rows.Add("cycle`tput ThreadMode=1`t$(Put $a 'ThreadMode' 1)")
$rows.Add("cycle`tput ThreadCount=3`t$(Put $a 'ThreadCount' 3)")
$rows.Add("cycle`tput Enabled=true`t$(Put $a 'Enabled' $true)")
$rows.Add("cycle`tput ThreadMode=0`t$(Put $a 'ThreadMode' 0)")
$rows.Add("cycle`tput ThreadMode=1`t$(Put $a 'ThreadMode' 1)")
$rows.Add("cycle`tput ThreadCount=3`t$(Put $a 'ThreadCount' 3)")
$rows.Add("cycle`tput Enabled=false`t$(Put $a 'Enabled' $false)")
$rows.Add("persist-set`tstate before quit`t$(Read $a)")
Stop $s
$s=Launch; $a=$s.app
$rows.Add("persist-restart1`tafter quit and relaunch`t$(Read $a)")
# restore
$null=Put $a 'Enabled' $orig.en; $null=Put $a 'ThreadMode' $orig.tm; $null=Put $a 'ThreadCount' $orig.tc
$rows.Add("restore`tto originals Enabled=$($orig.en) ThreadMode=$($orig.tm) ThreadCount=$($orig.tc)`t$(Read $a)")
Stop $s
$s=Launch; $a=$s.app
$rows.Add("persist-restart2`tafter restore and relaunch`t$(Read $a)")
Stop $s
$rows|Set-Content $out -Encoding utf8
