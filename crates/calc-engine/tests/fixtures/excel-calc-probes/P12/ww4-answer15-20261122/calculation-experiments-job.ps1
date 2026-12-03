param($OwnedExcel,[string]$Output,[string]$Result,[string]$Family)
$ErrorActionPreference='Stop'
$app=$OwnedExcel
$fixtures='C:/Work/DnaCalc/DnaCalc/crates/calc-engine/tests/fixtures/excel-calc-probes'
$tk=(Get-Content "$fixtures/suspension/Probe.bas" -Raw) -replace '(?m)^Attribute VB_Name[^\r\n]*\r?\n',''
$vol=(Get-Content "$fixtures/volatility/Probe.bas" -Raw) -replace '(?m)^Attribute VB_Name[^\r\n]*\r?\n',''
$vol+=[Environment]::NewLine+@'
Public Function NextName() As Long
    NextName = Cnt(1)
    Call Tk("NextName", NextName)
End Function
'@
function Invoke-Tick([string]$Name) {
        $moduleName=if($Name -in 'GetSeq','ResetSeq'){'SuspensionProbe'}else{'VolatilityProbe'}
    try { $app.Run("'$([IO.Path]::GetFileName($script:path))'!$moduleName.$Name") }
    catch { if($_.Exception.Message -notlike "*Parameter 'ptr'*"){throw} }
}
function Record([string]$Phase,[string[]]$Addresses,[switch]$NoCalc) {
    if(-not $NoCalc){$app.Calculate()}
    $sequence=[string](Invoke-Tick 'GetSeq')
    $counts=[string](Invoke-Tick 'GetCounts')
    $values=@{}
    foreach($address in $Addresses){
        $c=$script:ws.Range($address)
        $v=$c.Value2
        if($v -is [double]){$v=@{number_bits=[BitConverter]::DoubleToInt64Bits($v).ToString('x16')}}
        $values[$address]=@{value=$v;text=[string]$c.Text;formula=[string]$c.Formula2}
    }
    $script:trace.Add(@{phase=$Phase;ordered_tk=$sequence;counts=$counts;cells=$values})
    [void](Invoke-Tick 'ResetSeq')
    [void](Invoke-Tick 'VReset')
}
function X2([string]$Case) {
    $s=$script:ws;$b=$script:book
    $s.Range('B1').Value2=11.0;$s.Range('C1').Value2=22.0
    $s.Range('A2').Value2=31.0;$s.Range('A3').Value2=32.0
    $watch=@('D1','D2')
    switch($Case) {
        'shadow'{
            $globalName=$b.Names.Add('Pick','=Sheet1!$B$1')
            $s.Range('D1').Formula2='=Tk("D",0)+Pick'
            Record 'Calculate: global' $watch
            $local=$s.Names.Add('Sheet1!Pick','=Sheet1!$C$1')
            Record 'Calculate: add shadow' $watch
            $local.Delete()
            Record 'Calculate: delete shadow' $watch
            [void]$s.Names.Add('Sheet1!Pick','=Sheet1!$C$1')
            Record 'Calculate: recreate shadow' $watch
            $globalName.RefersTo='=Sheet1!$A$2'
            Record 'Calculate: edit hidden global' $watch
        }
        'missing'{
            $s.Range('D1').Formula2='=Tk("m",0)+Nm'
            Record 'Calculate: missing' $watch
            [void]$b.Names.Add('Nm','=Sheet1!$B$1')
            Record 'Calculate: define missing' $watch
        }
        'nested-missing'{
            [void]$b.Names.Add('OuterPick','=InnerPick')
            $s.Range('D1').Formula2='=Tk("n",0)+OuterPick'
            Record 'Calculate: missing nested' $watch
            [void]$b.Names.Add('InnerPick','=Sheet1!$C$1')
            Record 'Calculate: define nested' $watch
        }
        'relative'{
            $s.Range('D1').Select()
            $m=[Type]::Missing
            [void]$b.Names.Add('RelPick',$m,$m,$m,$m,$m,$m,$m,$m,'=Sheet1!R[1]C[-3]')
            $s.Range('D1').Formula2='=Tk("rel1",0)+RelPick'
            $s.Range('D2').Formula2='=Tk("rel2",0)+RelPick'
            Record 'Calculate: two callers' $watch
            $s.Range('A3').Value2=45.0
            Record 'Calculate: second anchor input' $watch
        }
        'stateful'{
            [void]$b.Names.Add('NmCount','=NextName()')
            $s.Range('D1').Formula2='=NmCount+NmCount'
            $s.Range('D2').Formula2='=NmCount'
            Record 'Calculate: three name occurrences' $watch
            $app.CalculateFull()
            Record 'CalculateFull: three name occurrences' $watch -NoCalc
        }
        'constant-shadow'{
            $globalName=$b.Names.Add('Pick','=11')
            $s.Range('D1').Formula2='=Tk("constant",0)+Pick'
            Record 'Calculate: global constant' $watch
            $local=$s.Names.Add('Sheet1!Pick','=22')
            Record 'Calculate: local constant' $watch
            $globalName.RefersTo='=33'
            Record 'Calculate: shadowed constant global' $watch
            $local.Delete()
            Record 'Calculate: removed local constant' $watch
        }
    }
}
$x1=@{
    'if-cnt'='=Cnt(IF(A2,B1,C1)&"")'
    'if-tk'='=IF(TRUE,1,C1)+Tk("i",0)'
    'let-lambda'='=LET(f,LAMBDA(x,C1+x),1)+Tk("l",0)'
    'indirect'='=INDIRECT(A1)+VFalse()+Tk("d",0)'
    'indirect-error'='=IFERROR(INDIRECT(A1),0)+VFalse()+Tk("err",0)'
    'indirect-overlap'='=B1+INDIRECT(A1)+VFalse()+Tk("o",0)'
    'offset'='=OFFSET(B1,0,A3-1)+VFalse()+Tk("offset",0)'
    'index'='=INDEX(B1:C1,1,A3)+VFalse()+Tk("index",0)'
    'index-overlap'='=B1+INDEX(B1:C1,1,A3)+VFalse()+Tk("index2",0)'
}
function X1([string]$Case){
    $s=$script:ws
    $s.Range('B1').Value2=11.0;$s.Range('C1').Value2=22.0
    $s.Range('A1').Value2='B1';$s.Range('A2').Value2=$true;$s.Range('A3').Value2=1.0
    $s.Range('D1').Formula2=$x1[$Case]
    $watch=@('D1','C1','B1')
    Record 'Calculate: warm' $watch
    if($Case -in 'if-cnt','if-tk','let-lambda'){
        $s.Range('C1').Value2=23.0
        Record 'Calculate: untaken reference edit' $watch
    }else{
        $s.Range('A1').Value2=$(if($Case -eq 'indirect-error'){'#REF!'}else{'C1'})
        $s.Range('A3').Value2=2.0
        Record 'Calculate: retarget' $watch
        $s.Range('B1').Value2=12.0
        Record 'Calculate: old target edit' $watch
        $s.Range('C1').Value2=23.0
        Record 'Calculate: new target edit' $watch
    }
}
$x3=@{
    'blocked-first'='=SEQUENCE(2)+VFalse()';'blocked-last'='=VFalse()+SEQUENCE(2)'
    'spill-first'='=SEQUENCE(2)+VFalse()';'spill-last'='=VFalse()+SEQUENCE(2)'
    'div-zero'='=VTrue()+1/Z1';'div-control'='=VTrue()+1'
}
function X3([string]$Case){
    $s=$script:ws
    $watch=@('A1','A2')
    if($Case.StartsWith('blocked')){$s.Range('A2').Value2=99.0}
    if($Case -eq 'div-zero'){$s.Range('Z1').Value2=0.0}
    $s.Range('A1').Formula2=$x3[$Case]
    Record 'Calculate: warm' $watch
    Record 'Calculate: clean' $watch
    if($Case.StartsWith('blocked')){
        $s.Range('A2').ClearContents()
        Record 'Calculate: clear blocker' $watch
    }
}
$cases=switch($Family){
   'X1'{@($x1.Keys | Sort-Object)}
   'X1b'{@('untaken','taken')}
   'X2'{@('shadow','missing','nested-missing','relative','stateful','constant-shadow')}
   'X3'{@($x3.Keys | Sort-Object)}
}
$all=[Collections.Generic.List[object]]::new()
$alerts=$app.DisplayAlerts
$app.DisplayAlerts=$false
try{
    foreach($case in $cases){
        for($i=1;$i -le 3;$i++){
            $script:trace=[Collections.Generic.List[object]]::new()
            $errorText=$null
            $script:path=$path=Join-Path $Output "$case-$i.xlsm"
            $script:book=$app.Workbooks.Add(-4167)
            try{
                $app.Calculation=-4135
                $app.CalculateBeforeSave=$false
                $app.Iteration=$false
                $script:ws=$script:book.Worksheets.Item(1)
                $script:ws.Name='Sheet1'
                $module=$script:book.VBProject.VBComponents.Add(1)
                $module.Name='SuspensionProbe'
                [void]$module.CodeModule.AddFromString($tk)
                $module=$script:book.VBProject.VBComponents.Add(1)
                $module.Name='VolatilityProbe'
                [void]$module.CodeModule.AddFromString($vol)
                $script:book.SaveAs($path,52)
                switch($Family){
                    'X1'{ X1 $case }
                    'X1b'{
                        $selector=if($case -eq 'taken'){'TRUE'}else{'FALSE'}
                        $script:ws.Range('A1').Formula2="=IF($selector,A1,1)"
                        Record 'Calculate: iteration off' @('A1')
                    }
                    'X2'{ X2 $case }
                    'X3'{ X3 $case }
                }
                $script:book.Save()
            }catch{
                $errorText=$_.Exception.Message
            }finally{
                $script:book.Close($false)
            }
            $entry=@{trial=$i;case=$case;error=$errorText;trace=$script:trace;package=$path}
            $all.Add($entry)
            [IO.File]::AppendAllText((Join-Path $Output 'trials.jsonl'),(($entry|ConvertTo-Json -Depth 15 -Compress)+[Environment]::NewLine))
        }
    }
}finally{
    $app.DisplayAlerts=$alerts
    @{build=[string]$app.Build;version=[string]$app.Version;timestamp_utc=[datetime]::UtcNow.ToString('o');family=$Family;trials=$all} | ConvertTo-Json -Depth 15 | Set-Content $Result -Encoding utf8NoBOM
}

