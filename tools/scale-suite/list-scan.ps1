# A four-row list on its own sheet. The filler cells never enter the list.
function Test-ListScanShape($Shape){
    if($Shape -cnotmatch '^list-(rows|all|field|sum|short|one|filled|match|rule|switch|reverse|once|map)-(down|step[1-9][0-9]{0,2}|(tile|pack)(4|16))(-away)?$'){
        throw "Invalid list scan shape $Shape"
    }
}

function Test-ListScanSize($Shape,[int]$N,[int]$M){
    Test-ListScanShape $Shape
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M -gt 8192 -or [long]$N*$M -gt 8388608 -or
       ($Shape -match '-step(\d+)' -and 64+[long]$Matches[1]*$M -ge 1048576)){
        throw "Invalid list scan sizes for $Shape with $N answers and $M extra values"
    }
}

function New-ListScanBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    Test-ListScanSize $Job.shape $n $m
    $family,$op,$layout,$away=$Job.shape.Split('-')
    $list=[Text.StringBuilder]::new('<row r="1"><c r="C1" t="inlineStr"><is><t>Qty</t></is></c><c r="E1" t="inlineStr"><is><t>Qty</t></is></c></row>')
    $spare=[Text.StringBuilder]::new()
    $null=$list.Append('<row r="2"><c r="C2"><v>1</v></c>')
    if($op -eq 'match'){$null=$list.Append('<c r="E2"><v>1</v></c>')}
    if($op -eq 'rule'){$null=$list.Append('<c r="F2"><f>C2&gt;0</f></c>')}
    $null=$list.Append('</row>')
    if($op -eq 'filled'){$null=$list.Append('<row r="3"><c r="C3"><v>1</v></c></row><row r="4"><c r="C4"><v>1</v></c></row>')}
    $stride=if($layout -match '^step(\d+)$'){[int]$Matches[1]}elseif($layout -eq 'down'){1}else{256}
    $width=if($layout -match '^(pack|tile)(4|16)$'){[int]$Matches[2]}else{1}
    $columns=if($layout.StartsWith('tile')){'A','Q','AG','AW','BM','CC','CS','DI','DY','EO','FE','FU','GK','HA','HQ','IG'}
        elseif($layout.StartsWith('pack')){[char[]](65..80)}
        else{'H'}
    $dest=if($away){$spare}else{$list}
    for($i=0;$i -lt $m;$i+=$width){
        $r=64+$stride*(1+[int]($i/$width))
        $null=$dest.Append('<row r="'+$r+'">')
        for($k=0;$k -lt $width -and $i+$k -lt $m;$k++){
            $null=$dest.Append('<c r="'+$columns[$k]+$r+'"><v>1</v></c>')
        }
        $null=$dest.Append('</row>')
    }
    # Fix both used ranges even when all M cells move sheets.
    foreach($data in $list,$spare){
        $null=$data.Append('<row r="1048576"><c r="IG1048576"><v>1</v></c></row>')
    }
    $area='Ledger!$C$1:$C$4'
    $criteria='Ledger!$E$1:$E$2'
    $rows="DCOUNT($area,,$criteria)-3"
    $field="DCOUNT($area,1,$criteria)-1"
    $expr=switch($op){
        'all'     {"DCOUNTA($area,,$criteria)-3"}
        'field'   {$field}
        'sum'     {"DSUM($area,1,$criteria)-1"}
        'short'   {'DCOUNT(Ledger!$C$1:$C$2,,'+$criteria+')-1'}
        'one'     {'DCOUNT(Ledger!$C$1:$C$3,,'+$criteria+')-2'}
        'match'   {"DCOUNT($area,,$criteria)-1"}
        'rule'    {"DSUM($area,1,"+'Ledger!$F$1:$F$2)-1'}
        'switch'  {'IF($A$1=1,'+$rows+','+$field+')'}
        'reverse' {'IF($A$1=2,'+$rows+','+$field+')'}
        default   {$rows}
    }
    Write-FanBook $Job {
        param($xml)
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c>')
        if($op -in 'once','map'){
            $seq="_xlfn.SEQUENCE($n)"
            $spill=if($op -eq 'once'){"$seq+($expr)"}else{"_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,_xlpm.idx+($expr)))"}
            $null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$spill+'+$A$1</f></c></row>')
        }else{
            for($i=1;$i -le $n;$i++){
                if($i -gt 1){$null=$xml.Append('<row r="'+$i+'">')}
                $null=$xml.Append('<c r="B'+$i+'"><f>ROW()+('+$expr+')+$A$1</f></c></row>')
            }
        }
    } '' @(@{name='Ledger';data=$list.ToString()},@{name='Spare';data=$spare.ToString()}) $Template
}
