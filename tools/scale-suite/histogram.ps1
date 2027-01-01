# All data and boundaries are positive integers. Construct the expected
# destination of every possible input once, working down from overflow.
$HistogramShapes='boundary','move','fixed','generated','compact'
$HistogramCounters='count','counts','map','sequence','array','sum'
foreach($kind in $HistogramCounters){
    foreach($suffix in '','-first','-last','-sorted','-fixed'){$HistogramShapes+="$kind$suffix"}
}
foreach($k in 4,16,64,256,1024,2048,4096){$HistogramShapes+="cycle-k$k","count-k$k"}
foreach($style in 'cycle','first','last','above','sorted'){
    foreach($suffix in '','-down','-zigzag','-pairs','-one'){$HistogramShapes+="$style$suffix"}
}

function New-HistogramBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $height=$n+1
    $style,$order=$Job.shape.Split('-')
    $kind=$style
    $period=$n
    if($order -match '^k([0-9]+)$'){$period=[int]$Matches[1];$order=$null}
    if($kind -eq 'compact'){$style='cycle';$order='one'}
    if($kind -in $HistogramCounters){
        $style=if($order){$order}else{'cycle'}
        $order=$null
    }
    $editBin=$style -in 'boundary','move'
    $bins=[int[]]::new($n+1)
    for($i=1;$i -le $n;$i++){
        $bins[$i]=if($editBin -and $i -gt 1){$i+1}
            elseif($order -eq 'down'){$n+1-$i}
            elseif($order -eq 'zigzag'){if($i%2){($i+1)/2}else{$n+1-$i/2}}
            elseif($order -eq 'pairs'){[Math]::Ceiling($i/2)}
            elseif($order -eq 'one'){1}
            else{$i}
    }
    $values=[int[]]::new($m+1)
    $before=[int[]]::new($n+2)
    $after=[int[]]::new($n+2)
    for($i=1;$i -le $m;$i++){
        $x=if($style -eq 'move'){2}
            elseif($style -eq 'boundary'){2+($i-1)%$n}
            elseif($i -eq 1 -or $style -eq 'first'){1}
            elseif($style -eq 'above'){$n+1}
            elseif($style -eq 'last'){$n}
            elseif($style -eq 'sorted'){1+[Math]::Floor(($i-1)*$n/$m)}
            else{1+($i-1)%$period}
        $values[$i]=$x
        $y=if($style -eq 'generated'){$x+1}
            elseif($i -eq 1 -and !$editBin -and $style -ne 'fixed'){2}
            else{$x}
        $before[$x]++
        $after[$y]++
    }
    # The first occurrence wins ties. Walk boundaries backwards so
    # later copies cannot displace the first.
    $counts=foreach($state in 1,2){
        $dest=[int[]]::new($n+2)
        for($i=$n;$i -ge 1;$i--){
            $threshold=if($i -eq 1 -and $editBin){$state}else{$bins[$i]}
            $dest[$threshold]=$i
        }
        $bucket=[int[]]::new($n+2)
        $at=$height
        for($i=$height;$i -ge 1;$i--){
            if($dest[$i]){$at=$dest[$i]}
            $bucket[$at]+=if($state -eq 1){$before[$i]}else{$after[$i]}
        }
        ,$bucket
    }
    $data="A1:A$m"
    $limits="C1:C$n"
    if($editBin){$data="C1:C$m";$limits="A1:A$n"}
    if($style -eq 'fixed'){$data="A2:A$($m+1)"}
    if($style -eq 'generated'){
        $data="MOD(_xlfn.SEQUENCE($m)-1,$n)"+'+$A$1'
        $limits="_xlfn.SEQUENCE($n)"
    }
    $result=switch($kind){
        'count'    {"COUNTIF($data,C1:C$height)"}
        'counts'   {"COUNTIFS($data,C1:C$height)"}
        'map'      {"_xlfn.MAP(C1:C$height,_xlfn.LAMBDA(_xlpm.key,COUNTIF($data,_xlpm.key)))"}
        'sequence' {"COUNTIF($data,_xlfn.SEQUENCE($height))"}
        'array'    {"COUNTIF($data,C1:C$height+0)"}
        'sum'      {"SUMIF($data,C1:C$height)/C1:C$height"}
        'compact'  {
            # All thresholds are 1. Only the first and overflow slots can be nonzero.
            "_xlfn.LET(_xlpm.freq,FREQUENCY($data,MAX($limits)),_xlpm.idx,_xlfn.SEQUENCE($height),"+
                "IF(_xlpm.idx=1,INDEX(_xlpm.freq,1),IF(_xlpm.idx=$height,INDEX(_xlpm.freq,2),0)))"
        }
        default    {"FREQUENCY($data,$limits)"}
    }
    # The shared writer adds A1. Any count error changes that output.
    $expr="_xlfn.SEQUENCE($height)+$result-D1:D$height-"+'($A$1-1)*'+"E1:E$height"
    Write-SpillBook $Job $Template $expr {
        param($writer,$anchor)
        $offset=[int]($style -eq 'fixed')
        $end=[Math]::Max($height,$m+$offset)
        for($r=1;$r -le $end;$r++){
            $writer.Write('<row r="'+$r+'">')
            if($r -eq 1){$writer.Write($anchor)}
            elseif($editBin -and $r -le $n){$writer.Write('<c r="A'+$r+'"><v>'+$bins[$r]+'</v></c>')}
            elseif(!$editBin -and $r -le $m+$offset){$writer.Write('<c r="A'+$r+'"><v>'+$values[$r-$offset]+'</v></c>')}
            if($editBin -and $r -le $m){$writer.Write('<c r="C'+$r+'"><v>'+$values[$r]+'</v></c>')}
            elseif(!$editBin -and $r -le $height){
                $limit=if($r -le $n){$bins[$r]}else{$height}
                $writer.Write('<c r="C'+$r+'"><v>'+$limit+'</v></c>')
            }
            if($r -le $height){
                $initial=$counts[0][$r]
                $delta=$counts[1][$r]-$initial
                $writer.Write('<c r="D'+$r+'"><v>'+$initial+'</v></c><c r="E'+$r+'"><v>'+$delta+'</v></c>')
            }
            $writer.Write('</row>')
        }
    }
}
