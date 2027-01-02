# One spill with N callbacks, plus M references outside the callback.
function Test-FootprintShape($Shape){
    if($Shape -cnotmatch '^(offset|indirect|index|identity|direct|fold|reduce)-(cells|repeat|values|band|sum|total)(-(before|after|beside|read|late|wrong|at(0|[1-9][0-9]{0,3})|head[1-9][0-9]{0,4}))?(-swap)?(-k[1-9][0-9]{0,4})?$' -or
        ($Shape -match '-at[0-9]' -and $Shape -notmatch '-cells-at') -or
        ($Shape -match '^(identity|direct)-' -and $Shape -match '-(swap|k[0-9])')){
        throw "Unknown footprint shape $Shape"
    }
}

function Test-FootprintSize($Shape,$N,$M){
    if($N -lt 4 -or $N -gt 32768 -or $M -lt 1 -or $M -gt 1280 -or
        [long]$N*$M -gt 33554432 -or
        ($Shape -match '-at([0-9]+)' -and [int]$Matches[1] -gt $M) -or
        ($Shape -match '-head([0-9]+)' -and [int]$Matches[1] -gt $N) -or
        ($Shape -match '-k([0-9]+)$' -and [int]$Matches[1] -gt $N)){
        throw "Invalid footprint dimensions for $Shape"
    }
}

function New-FootprintBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $method,$list,$extra=$Job.shape.Split('-')
    $swap=$Job.shape.Contains('-swap')
    $i='_xlpm.idx'
    $pos=$i
    if($Job.shape -match '-k([0-9]+)$'){$pos="(MOD($i-1,$($Matches[1]))+1)"}
    $column=if($swap){'$A$1'}else{'1'}
    $read=switch($method){
        {$_ -in 'offset','fold'} {'OFFSET($A$1,'+$pos+'-1,2+'+$column+')'}
        {$_ -in 'indirect','reduce'} {
            $letter=if($swap){'IF($A$1=1,"D","E")'}else{'"D"'}
            'INDIRECT('+$letter+'&amp;'+$pos+')'
        }
        'index' {"INDEX(D1:E$n,$pos,$column)"}
        default {$i}
    }
    $value="$read+0"
    if($pos -ne $i){$value+="+$i-$pos"}
    if($swap){$value+='-($A$1-1)'}
    $seq="_xlfn.SEQUENCE($n)"
    $main=if($method -eq 'direct'){"D1:D$n+0"}
    elseif($method -in 'fold','reduce'){
        "$seq+_xlfn.REDUCE(0,$seq,_xlfn.LAMBDA(_xlpm.acc,$i,_xlpm.acc+$value))-"+[long]($n*($n+1)/2)
    }else{"_xlfn.MAP($seq,_xlfn.LAMBDA($i,$value))"}

    # SUM accepts at most 255 arguments. Keep groups identical across controls.
    # Move just one range through an inactive argument list.
    $at=if($extra -match '^at([0-9]+)$'){[int]$Matches[1]}else{-1}
    $listSum=if($list -in 'band','total'){"SUM(C1:C$m)"}
    else{
        $groups=for($first=1;$first -le $m;$first+=128){
            $argsList=for($j=$first;$j -le [math]::Min($m,$first+127);$j++){
                if($at -eq 0 -and $j -eq 1){"D1:E$n"}
                if($list -eq 'repeat'){'C1'}elseif($list -eq 'values'){'1'}else{"C$j"}
                if($j -eq $at){"D1:E$n"}
            }
            'SUM('+($argsList -join ',')+')'
        }
        $groups -join '+'
    }
    $term=if($list -in 'sum','total'){"$listSum-$m"}else{"IF(0,$listSum,0)"}
    $cover=switch($extra){
        {$_ -in 'before','after'} {"IF(0,SUM(D1:E$n),0)"}
        {$_ -match '^head([0-9]+)$'} {"IF(0,SUM(D1:E$($extra.Substring(4))),0)"}
        'beside' {"IF(0,SUM(F1:G$n),0)"}
        {$_ -in 'read','late'} {"SUM(D1:E$n)-"+[long]($n*($n+2))}
        'wrong' {"SUM(F1:G$n)"}
    }
    $formula="$term+$main"
    if($cover){
        $formula=if($extra -in 'after','late'){"$formula+$cover"}else{"$cover+$formula"}
    }
    if($formula.Length -gt 8000){throw 'Footprint formula too long'}
    Write-SpillBook $Job $Template $formula {
        param($writer,$anchor)
        for($row=1;$row -le [math]::Max($m,$n);$row++){
            $writer.Write('<row r="'+$row+'">')
            if($row -eq 1){$writer.Write($anchor)}
            if($row -le $m){$writer.Write('<c r="C'+$row+'"><v>1</v></c>')}
            if($row -le $n){
                $writer.Write('<c r="D'+$row+'"><v>'+$row+'</v></c>')
                $writer.Write('<c r="E'+$row+'"><v>'+($row+1)+'</v></c>')
            }
            $writer.Write('</row>')
        }
    }
}
