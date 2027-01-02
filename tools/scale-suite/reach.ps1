# Probe a cell next to M unrelated one-cell formulas. An optional
# multi-row array begins in C5, here or on a different sheet.
function Test-ReachShape($Shape){
    if($Shape -cnotmatch '^(read|literal|calc|blank|is|value|has|text|shown|total|count|indirect|offset|row)-(plain|cse|array|stack|tile[1-9][0-9]{0,2}|one|lower)-(left|right|x[1-9][0-9]{0,4}|p[1-9][0-9]{0,3})(-r[1-9][0-9]{0,3})?(-(here|away|spill)[1-9][0-9]{0,3})?(-audit|-wall|-once|-fill|-(spread|pack)[1-9][0-9]{0,2}at[1-9][0-9]{0,2})?$'){
        throw "Unknown array reach shape $Shape"
    }
}

function Get-ReachLayout($Shape,$M){
    $op,$kind,$where,$rest=$Shape.Split('-')
    $row=if($Shape -match '-r([0-9]+)'){[int]$Matches[1]}else{1}
    $height=1
    $site='here'
    if($Shape -match '-(here|away|spill)([0-9]+)'){
        $site=$Matches[1]
        $height=[int]$Matches[2]
    }
    $col=switch($where){
        'left'  {4}
        'right' {4+2*$M}
        { $_ -match '^x' } {[int]$where.Substring(1)}
        default {4+2*[int]$where.Substring(1)}
    }
    $columns=if($kind -eq 'stack'){1}elseif($kind.StartsWith('tile')){[int]$kind.Substring(4)}else{$M}
    $first=if($kind -eq 'lower'){2}else{1}
    $bottom=$first+[int][math]::Ceiling($M/$columns)-1
    $count=$line=$step=0
    if($Shape -match '-(spread|pack)([0-9]+)at([0-9]+)$'){
        $count=[int]$Matches[2]
        $line=[int]$Matches[3]
        $step=if($Matches[1] -eq 'spread'){16}else{1}
    }
    [pscustomobject]@{count=$count;line=$line;step=$step
        first=$first;bottom=$bottom;columns=$columns;edge=(3+2*$columns);where=$where
        dynamic=($kind -notin 'plain','cse');fill=$Shape.EndsWith('-fill')
        wall=$Shape.EndsWith('-wall');once=$Shape.EndsWith('-once')
        op=$op;kind=$kind;row=$row;col=$col;site=$site;height=$height
        stored=($op -in 'literal','value');formula=($op -in 'calc','has','shown')}
}

function Test-ReachSize($Shape,$N,$M){
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M -gt 4096 -or $N*$M -gt 16777216){
        throw "Invalid array reach sizes, $N readers and $M formulas"
    }
    $a=Get-ReachLayout $Shape $M
    if(($a.count -and ($M -gt 128 -or $a.col -ne 16384 -or $a.row -ne 1 -or
        $a.line -lt 2 -or $a.count*$N*$M -gt 2097152)) -or
        $a.row -gt 4096 -or $a.height -gt 4096 -or
        $M%$a.columns -ne 0 -or ($a.where -like 'p*' -and $a.col -gt $a.edge+1) -or
        ($a.where -like 'x*' -and ($a.col -le $a.edge -or $a.col -gt 16384)) -or
        (($a.wall -or $a.fill) -and $a.col -le $a.edge+1) -or
        ($a.dynamic -and ($M -gt 512 -or $N*$M -gt 65536 -or
            [long]$N*$M*($a.col+$a.row) -gt 33554432 -or
            ($Shape.EndsWith('-audit') -and $M -gt 256)))){
        throw "Invalid array reach sizes, $N readers and $M formulas"
    }
}

function New-ReachBook($Job,$Template){
    $n=$Job.rows
    $m=$Job.cols
    $a=Get-ReachLayout $Job.shape $m
    $probe=(Get-ScaleColumn $a.col)+$a.row
    $at='$'+(Get-ScaleColumn $a.col)+'$'+$a.row
    $test=switch($a.op){
        {$_ -in 'read','literal','calc'} {$at}
        'blank'    {"IF(ISBLANK($at),0,1)"}
        {$_ -in 'is','value'} {"IF(_xlfn.ISFORMULA($at),1,0)"}
        'has'      {"IF(_xlfn.ISFORMULA($at),0,1)"}
        'text'     {"_xlfn.IFNA(LEN(_xlfn.FORMULATEXT($at)),0)"}
        'shown'    {"LEN(_xlfn.FORMULATEXT($at))-2"}
        'total'    {"SUM($at)"}
        'count'    {"COUNTBLANK($at)-1"}
        'indirect' {'INDIRECT("'+$probe+'")'}
        'offset'   {"OFFSET($at,0,0)"}
        'row'      {"ROW($at)-"+$a.row}
    }
    $height=$a.height
    $last=4+$height
    $area="C5:C$last"
    $far=$a.site -eq 'away'
    $marker=if($a.site -eq 'spill'){
        '<c r="C5" cm="1"><f t="array" ref="'+$area+'">_xlfn.SEQUENCE('+$height+')</f></c>'
    }else{
        '<c r="C5"><f t="array" ref="'+$area+'">ROW(A5:A'+$last+')-4</f></c>'
    }
    $extra=@()
    if($far){
        $extra+=@{name='Remote';data='<row r="5">'+$marker+'</row>'}
        $area='Remote!'+$area
    }
    $edge=(Get-ScaleColumn $a.edge)+$a.bottom
    $start='E'+$a.first
    $endpoints=if($Job.shape.EndsWith('-audit')){"SUM(${start}:$edge)-$m"}else{"$start+$edge-2"}
    $body=if($a.once){'$C$3'}else{'$A$1+'+$test}
    $check="$endpoints+SUM($area)-"+[int]($height*($height+1)/2)
    $metadata=if($a.dynamic -or $a.site -eq 'spill'){$Template}
    Write-FanBook $Job {
        param($xml)
        $end=[math]::Max($n,$a.row)
        $end=[math]::Max($end,$a.bottom)
        $end=[math]::Max($end,$a.line)
        if(!$far){$end=[math]::Max($end,5)}
        for($r=1;$r -le $end;$r++){
            $probeHere=$r -eq $a.row -and ($a.stored -or $a.formula)
            $passive=$r -ge $a.first -and $r -le $a.bottom
            if($r -gt $n -and $r -ne $a.line -and !$passive -and !$probeHere -and ($far -or $r -ne 5)){continue}
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($r -le $n){
                $guard=if($r -eq 1){'+$C$2'}else{''}
                $null=$xml.Append('<c r="B'+$r+'"><f>ROW()+'+$body+$guard+'</f></c>')
            }
            if($r -eq 2){$null=$xml.Append('<c r="C2"><f>'+$check+'</f></c>')}
            if($r -eq 3 -and $a.once){$null=$xml.Append('<c r="C3"><f>$A$1+'+$test+'</f></c>')}
            if($r -eq 5 -and !$far){$null=$xml.Append($marker)}
            if($passive -or $probeHere){
                $stop=if($passive){$a.columns}else{0}
                for($j=0;$j -le $stop;$j++){
                    if($a.wall -and $r -eq $a.first -and $j -eq $stop){
                        $null=$xml.Append('<c r="'+(Get-ScaleColumn ($a.edge+1))+$r+'"><v>0</v></c>')
                    }
                    if($probeHere -and ($a.col -eq 4+2*$j -or ($j -eq $stop -and $a.col -gt 4+2*$j))){
                        $v=if($a.stored){'<v>0</v>'}else{'<f>0</f>'}
                        $null=$xml.Append('<c r="'+$probe+'">'+$v+'</c>')
                    }
                    if($j -lt $stop){
                        $cell=(Get-ScaleColumn (5+2*$j))+$r
                        $cm=if($a.dynamic){' cm="1"'}else{''}
                        $tag=if($a.kind -eq 'plain'){''}else{' t="array" ref="'+$cell+'"'}
                        $expr=if($a.kind -eq 'one'){'_xlfn.SEQUENCE(1)'}else{'1'}
                        $null=$xml.Append('<c r="'+$cell+'"'+$cm+'><f'+$tag+'>'+$expr+'</f></c>')
                        if($a.fill){
                            $null=$xml.Append('<c r="'+(Get-ScaleColumn (6+2*$j))+$r+'"><v>0</v></c>')
                        }
                    }
                }
            }
            # Literal zeros beyond all helper formulas, on an unrelated row.
            if($r -eq $a.line){
                for($i=0;$i -lt $a.count;$i++){
                    $loc=(Get-ScaleColumn (273+$i*$a.step))+$r
                    $null=$xml.Append('<c r="'+$loc+'"><v>0</v></c>')
                }
            }
            $null=$xml.Append('</row>')
        }
    } '' $extra $metadata
}
