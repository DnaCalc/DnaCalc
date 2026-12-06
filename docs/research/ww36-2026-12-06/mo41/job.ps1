$d='C:\Work\DnaCalc\codex-runs\ww36\mo41'
$a=New-Object -ComObject Excel.Application; $a.DisplayAlerts=$false; $a.Visible=$false
$o=New-Object System.Collections.Generic.List[string]
function Try1($k,[scriptblock]$s){ try{ $v=& $s; $o.Add("$k`t$v") }catch{ $o.Add(("$k`tEXC 0x{0:X8} {1}" -f $_.Exception.HResult,($_.Exception.Message -replace '\s+',' '))) } }
$o.Add("meta`t$($a.Version) $($a.Build)")
$M=[Type]::Missing
$wb1=$a.Workbooks.Add(); $wb2=$a.Workbooks.Add()
Try1 'VBProject read' { $wb1.VBProject.Name }
Try1 'VBProject components initial' { $wb1.VBProject.VBComponents.Count }
$code1="Public Function Fone(ByVal x As Double, ByVal y As Double) As Double`r`nFone = x + y`r`nEnd Function`r`nPublic Function Ftwo(ByVal x As Double) As Double`r`nFtwo = x`r`nEnd Function`r`n"
Try1 'AddFromString wb1' { $c=$wb1.VBProject.VBComponents.Add(1); $c.CodeModule.AddFromString($code1); "name=$($c.Name) lines=$($c.CodeModule.CountOfLines) type=$($c.Type)" }
Try1 'Lines(1,2)' { $wb1.VBProject.VBComponents.Item(2).CodeModule.Lines(1,2) -replace "`r`n",'|' }
Try1 'Lines(0,1) invalid' { $wb1.VBProject.VBComponents.Item(2).CodeModule.Lines(0,1) }
Try1 'Lines(99,1) invalid' { $wb1.VBProject.VBComponents.Item(2).CodeModule.Lines(99,1) }
Try1 'AddFromString syntax error' { $c=$wb1.VBProject.VBComponents.Add(1); $c.CodeModule.AddFromString("Public Function Bad(`r`n"); "lines=$($c.CodeModule.CountOfLines)" }
Try1 'wb2 module Fone collision' { $c=$wb2.VBProject.VBComponents.Add(1); $c.CodeModule.AddFromString($code1); "ok" }
$wb1.Activate()
Try1 'MacroOptions bare Fone' { $a.MacroOptions('Fone','Adds two',$false,$M,$M,$M,'Fone category',$M,$M,$M,@('first','second')); 'ok' }
Try1 'MacroOptions bare check' { $a.MacroOptions('Ftwo','Only one',$M,$M,$M,$M,$M,$M,$M,$M,@('x only')); 'ok' }
Try1 'MacroOptions qualified' { $a.MacroOptions("'$($wb2.Name)'!Fone",'Adds two wb2',$M,$M,$M,$M,'wb2cat',$M,$M,$M,@('a','b')); 'ok' }
Try1 'MacroOptions missing name' { $a.MacroOptions('NoSuchMacro','x'); 'ok' }
Try1 'MacroOptions qualified missing wb' { $a.MacroOptions("'Nope.xlsm'!Fone",'x'); 'ok' }
Try1 'MacroOptions empty args array' { $a.MacroOptions('Fone',$M,$M,$M,$M,$M,$M,$M,$M,$M,@('','')); 'ok' }
Try1 'MacroOptions too many arg descr' { $a.MacroOptions('Fone',$M,$M,$M,$M,$M,$M,$M,$M,$M,@('1','2','3')); 'ok' }
Try1 'MacroOptions category numeric 99' { $a.MacroOptions('Fone',$M,$M,$M,$M,$M,99); 'ok' }
Try1 'MacroOptions category numeric 4' { $a.MacroOptions('Fone',$M,$M,$M,$M,$M,4); 'ok' }
Try1 'MacroOptions description 256' { $a.MacroOptions('Fone',('d'*256)); 'ok' }
Try1 'MacroOptions description 300' { $a.MacroOptions('Fone',('d'*300)); 'ok' }
Try1 'Run bare after' { $a.Run('Fone',1.0,2.0) }
Try1 'Run qualified wb2' { $a.Run("'$($wb2.Name)'!Fone",3.0,4.0) }
$wb1.Worksheets.Item(1).Range('A1').Formula='=Fone(1,2)'; $a.Calculate()
Try1 'cell Fone(1,2)' { $wb1.Worksheets.Item(1).Range('A1').Value2 }
Try1 'wb1 Fone list' { "$($wb1.VBProject.VBComponents.Count) components" }
$p="$d\mo41.xlsm"
Try1 'SaveAs xlsm' { $wb1.SaveAs($p,52); 'saved' }
$wb1.Close($false)
Try1 'reopen' { $w=$a.Workbooks.Open($p); "comps=$($w.VBProject.VBComponents.Count)" }
Try1 'reopen Run Fone' { $a.Run('Fone',5.0,6.0) }
$o | Set-Content "$d\mo41.tsv"
$a.Quit()
