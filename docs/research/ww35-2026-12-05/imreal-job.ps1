$ErrorActionPreference='Stop'
$out='C:\Work\DnaCalc\codex-runs\ww35'
$app=New-Object -ComObject Excel.Application
[uint32]$xlpid=0
try {
 $sig=Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out uint p);' -Name W7 -Namespace N7 -PassThru
 [void]$sig::GetWindowThreadProcessId([IntPtr]$app.Hwnd,[ref]$xlpid)
 $app.DisplayAlerts=$false
 $wb=$app.Workbooks.Add(); $ws=$wb.Worksheets.Item(1)
 $lines=New-Object System.Collections.Generic.List[string]
 $lines.Add("excel $($app.Version) build $($app.Build)")
 foreach($t in '0e308+0i','0e309+0i','1e999+0i','0e-999+0i','1e308+0i','1e309+0i','0e-310+0i','1e-309+0i','1e-400+0i','-0e308+0i','5e-324+0i','2.2250738585072014e-308+0i','0e999+1i','0+0e309i','1e308','1e309','1e-999'){
  foreach($fn in 'IMREAL','IMAGINARY','IMABS','COMPLEX'){
   $c=$ws.Range('A1'); $c.Clear()
   if($fn -eq 'COMPLEX'){ continue }
   $c.Formula="=$fn(`"$t`")"; $v=$c.Value2
   $r= if($v -is [double]){ '{0:x16} {1}' -f [BitConverter]::DoubleToInt64Bits($v),$v.ToString('R',[Globalization.CultureInfo]::InvariantCulture) } elseif($v -is [int]){ "err {0:X8} {1}" -f $v,$c.Text } else { "[$v]" }
   $lines.Add("$fn(`"$t`")`t$r")
  } }
 $lines|Set-Content "$out\cs1-imreal.tsv" -Encoding utf8
 $wb.Close($false)
} finally { try{$app.Quit()}catch{}; Start-Sleep 2; if($xlpid){ Stop-Process -Id $xlpid -Force -ErrorAction SilentlyContinue } }
