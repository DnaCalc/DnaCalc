# Each level returns the preceding result plus the amount by which
# A1 exceeds 1. Only the way it consumes the preceding result changes.
$NameShapes='chain','branch','choose','both','gated','lazy','let','cells-branch','cells-both','cells-gated',
            'guard','local','input','split','shared','cells-guard'
$NameShapes+=0..16|ForEach-Object {"at$_"}
$NameArrayShapes='vector','map','capture'
$NameShapes+=$NameArrayShapes

. "$PSScriptRoot/trace.ps1"

function Get-LevelFormula($kind,$previous,$signal,$level){
    switch($kind){
        'guard'  {"IF($previous=1,1,$previous+1)"}
        'input'  {"IF($signal=1,1,$previous+1)"}
        'local'  {"_xlfn.LET(_xlpm.term,$previous,IF(_xlpm.term=1,1,_xlpm.term+1))"}
        'chain'  {"$previous+($signal-1)"}
        'branch' {"IF($signal=1,$previous,$previous+1)"}
        'choose' {"CHOOSE($signal,$previous,$previous+1)"}
        'lazy'   {"IF($signal=1,$previous,$signal+$level)"}
        'both'   {"MIN($previous,$previous)+($signal-1)"}
        'gated'  {"MIN($previous,IF($signal=1,1000,$previous))+($signal-1)"}
        'let'    {"_xlfn.LET(_xlpm.term,$previous,MIN(_xlpm.term,_xlpm.term)+($signal-1))"}
    }
}

function New-NamesBook($Job,$Template){
    if($Job.shape -cin $TraceShapes){New-TraceBook $Job $Template;return}
    $n=[int]$Job.rows
    $d=[int]$Job.cols
    $cells=$Job.shape.StartsWith('cells-')
    $kind=$Job.shape.Replace('cells-','')
    # With one helper cell, C1 holds the chosen level for all later uses.
    $cut=switch($kind){
        'split'  {[Math]::Floor($d/2)}
        {$_.StartsWith('at')} {[int]$kind.Substring(2)}
        'shared' {$d}
        default  {-1}
    }
    if($cut -ge 0 -or $Job.nameSpill){$kind='guard'}
    $signal='Sheet1!$A$1'
    $defs='<definedNames><definedName name="Step_0">'+$signal+'+0</definedName>'
    for($i=1;$i -le $d;$i++){
        $ref=if($i-1 -eq $cut){'Sheet1!$C$1'}else{"Step_$($i-1)"}
        $body=Get-LevelFormula $kind $ref $signal $i
        $defs+='<definedName name="Step_'+$i+'">'+$body+'</definedName>'
    }
    $defs+='</definedNames>'
    if($Job.nameSpill){
        # This check contributes zero exactly when Step_d has its expected value.
        $check='IF(Step_'+$d+'=1+($A$1-1)*'+($d+1)+',0,1000)'
        $seq="_xlfn.SEQUENCE($n)"
        $expr=switch($Job.shape){
            'vector'  {"$seq+$check"}
            'map'     {"_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,_xlpm.idx+$check))"}
            'capture' {"_xlfn.LET(_xlpm.inc,$check,_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,_xlpm.idx+_xlpm.inc)))"}
        }
        Write-SpillBook $Job $Template $expr {
            param($writer,$anchor)
            $writer.Write('<row r="1">'+$anchor+'</row>')
        } $defs
        return
    }
    $last=if($cells){'$C$'+($d+1)}elseif($cut -eq $d){'$C$1'}else{"Step_$d"}
    $reader=$last+'-($A$1-1)*'+$d+'+ROW()'
    Write-FanBook $Job {
        param($xml)
        $end=if($cells){[Math]::Max($d+1,$n)}else{$n}
        for($r=1;$r -le $end;$r++){
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($r -le $n){$null=$xml.Append('<c r="B'+$r+'"><f>'+$reader+'</f></c>')}
            if($r -eq 1 -and $cut -ge 0){$null=$xml.Append('<c r="C1"><f>Step_'+$cut+'</f></c>')}
            if($cells -and $r -le $d+1){
                $value=if($r -eq 1){'$A$1+0'}else{Get-LevelFormula $kind "C$($r-1)" '$A$1' ($r-1)}
                $null=$xml.Append('<c r="C'+$r+'"><f>'+$value+'</f></c>')
            }
            $null=$xml.Append('</row>')
        }
    } $defs
}
