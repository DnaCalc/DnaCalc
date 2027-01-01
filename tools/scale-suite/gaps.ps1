# Split the same number of blank cells into G runs. A and the source
# starting at C1 contain the same sequence until the A1 edit.
$GapLayouts=@('packed','alternating','tail32','tail33')+@(1..64|ForEach-Object {"g$_"})
$GapShapes=foreach($method in 'sum','source','average','countif','sumif','median','countblank','max','match','front','filled'){
    if($method -in 'sum','average'){
        foreach($suffix in 'row32','row33','box32','box33'){"$method-$suffix"}
    }
    foreach($suffix in $GapLayouts){"$method-$suffix"}
}

function New-GapBook($Job){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $method,$layout=$Job.shape.Split('-')
    $half=$layout -in 'packed','alternating'
    $blanks=if($half){[int]($m/2)-1}else{64}
    $runs=if($layout -eq 'packed'){1}elseif($half){$blanks}else{[int]($layout -replace '^(g|tail|row|box)','')}
    $mirror=$layout.StartsWith('tail')
    $numbers=$m-$blanks
    $width=if($layout.StartsWith('row')){$m}elseif($layout.StartsWith('box')){16}else{1}
    $height=[int]($m/$width)
    $letters=@(for($j=1;$j -le $width;$j++){Get-ScaleColumn ($j+2)})
    $range='$C$1:$'+$letters[-1]+'$'+$height
    $expression=switch($method){
        'source'     {'SUM($A$1:$A$'+$m+')-'+($numbers-1)}
        'sum'        {"SUM($range)-$numbers"}
        'filled'     {"SUM($range)-$numbers"}
        'average'    {"AVERAGE($range)-1"}
        'countif'    {"COUNTIF($range,1)-$numbers"}
        'sumif'      {"SUMIF($range,1)-$numbers"}
        'median'     {"MEDIAN($range)-1"}
        'countblank' {"COUNTBLANK($range)-$blanks"}
        'max'        {"MAX($range)-1"}
        'front'      {"MATCH(1,$range,0)-1"}
        'match'      {"MATCH(2,$range,0)-$m"}
        default      {throw "Unknown gap method $method"}
    }
    if($method -ne 'source'){$expression+='+$A$1'}

    # G-1 isolated blanks at even positions, then the remaining blanks
    # in one run. Both endpoints of the range stay full.
    $values=[int[]]::new($m+1)
    for($i=1;$i -le $m;$i++){
        $at=if($mirror){$m+1-$i}else{$i}
        $gap=if($at -lt 2*$runs){$at%2 -eq 0}else{$at -le $blanks+$runs}
        if(!$gap){$values[$i]=1}
    }
    if($method -in 'match','front'){$values[$m]=2}
    $filled=$method -eq 'filled'

    Write-FanBook $Job {
        param($xml)
        $end=[math]::Max($m,$n)
        for($i=1;$i -le $end;$i++){
            $hasA=$i -le $m -and ($filled -or $values[$i])
            if(!$hasA -and $i -gt $n -and $i -gt $height){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($hasA){$null=$xml.Append('<c r="A'+$i+'"><v>'+$values[$i]+'</v></c>')}
            if($i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$expression+'+ROW()</f></c>')}
            if($i -le $height){
                for($col=0;$col -lt $width;$col++){
                    $value=$values[($i-1)*$width+$col+1]
                    if($filled -or $value){
                        $null=$xml.Append('<c r="'+$letters[$col]+$i+'"><v>'+$value+'</v></c>')
                    }
                }
            }
            $null=$xml.Append('</row>')
        }
    }
}
