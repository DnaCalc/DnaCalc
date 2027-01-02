. "$PSScriptRoot/pick.ps1"

# N iterations, M values in a carried or captured vector.
function Test-CarryShape($Shape){
    if($Shape.StartsWith('pick-')){Test-PickShape $Shape;return}
    if($Shape -cnotmatch '^(grow-(append|front|flat)|carry-(pass|guard|copy|trim)|((carry|fold|map)-(size|first|last|pick|take|drop|select|count)(-flip)?)|((fold|map)-(plain|once|cached))|many-(size|first|once|cached))(-row)?$' -and
        $Shape -cnotmatch '^(fold|map|many)-(size|first|once|cached)-(fn|num)[1-9][0-9]{0,4}(-row)?$' -and
        $Shape -cnotmatch '^(fold|map|many)-(size|first|once|cached)-(ref|array)$'){
        throw "Unknown carry shape $Shape"
    }
}

function Test-CarrySize($Shape,$N,$M){
    if($Shape.StartsWith('pick-')){Test-PickSize $Shape $N $M;return}
    $work=[long]$N*$M
    $grow=$Shape.StartsWith('grow-')
    if($N -lt 4 -or $N -gt 32768 -or $M -lt 1 -or $M -gt 65536 -or
        ($Shape.StartsWith('many-') -and $N -gt 128) -or
        ($Shape -match '-(fn|num)([0-9]+)' -and ([int]$Matches[2] -lt 2 -or [int]$Matches[2] -ge $M)) -or
        ($Shape -match '^carry-(copy|trim)' -and $work -gt 1048576) -or
        (!$grow -and $M -lt 4) -or $work -gt 67108864 -or
        ($grow -and ($work -gt 65536 -or $work*($N+1) -gt 16777216)) -or
        ($Shape.EndsWith('-row') -and $(if($grow){$work}else{$M}) -gt 16384)){
        throw "Invalid carry dimensions for $Shape"
    }
}

function Get-CarryOutputs($Shape,$N,$M){
    switch($Shape.Split('-')[0]){
        'pick'  {$N*(Get-PickSize $Shape)[1]}
        'grow'  {$N*$M}
        'carry' {$M}
        'map'   {$N}
        'fold'  {4}
        'many'  {4}
    }
}

function New-CarryBook($Job,$Template){
    if($Job.shape.StartsWith('pick-')){New-PickBook $Job $Template;return}
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $family,$op,$rest=$Job.shape.Split('-')
    $row=$Job.shape.EndsWith('-row')
    $acc='_xlpm.acc'
    $i='_xlpm.item'
    $vec=if($family -eq 'carry'){$acc}else{'_xlpm.vec'}
    $a='$A$1'
    $dims=if($row){"1,$m"}else{"$m,1"}
    $stack=if($row){'_xlfn.HSTACK'}else{'_xlfn.VSTACK'}
    $seed="_xlfn.SEQUENCE($dims,$a+1)"
    $sheetSource=$Job.shape -match '-(ref|array)$'
    $base=$a
    if($sheetSource){
        $base='0'
        $seed="D1:D$m"
        if($Job.shape.EndsWith('-array')){$seed+='+0'}
    }elseif($Job.shape -match '-(fn|num)([0-9]+)'){
        # Keep the first and last numbers intact. The interior item is never selected.
        $p=[int]$Matches[2]
        $marker=switch($Matches[1]){
            'fn'  {'_xlfn.LAMBDA(_xlpm.x,_xlpm.x)'}
            'num' {"$a+$p"}
        }
        $left=if($row){"1,$($p-1)"}else{"$($p-1),1"}
        $right=if($row){"1,$($m-$p)"}else{"$($m-$p),1"}
        $seed="$stack(_xlfn.SEQUENCE($left,$a+1),$marker,_xlfn.SEQUENCE($right,$a+$($p+1)))"
    }
    $steps="_xlfn.SEQUENCE($n)"
    if($family -eq 'grow'){
        $length=$n*$m
        $result=if($op -eq 'flat'){
            $size=if($row){"1,$length"}else{"$length,1"}
            "_xlfn.SEQUENCE($size,$a+1)"
        }else{
            $steps="_xlfn.SEQUENCE($($n-1))"
            $block="_xlfn.SEQUENCE($dims,$a+1+$i*$m)"
            $body=if($op -eq 'append'){"$stack($acc,$block)"}else{
                $seed="_xlfn.SEQUENCE($dims,$a+1+$($length-$m))"
                $block="_xlfn.SEQUENCE($dims,$a+1+($($n-1)-$i)*$m)"
                "$stack($block,$acc)"
            }
            "_xlfn.REDUCE($seed,$steps,_xlfn.LAMBDA($acc,$i,$body))"
        }
    }else{
        $pos=switch($op){
            'last' {"$m"}
            'pick' {"(MOD($i-1,$m)+1)"}
            default {'1'}
        }
        $coords=if($row){"1,$pos"}else{"$pos,1"}
        $dim=if($row){'COLUMNS'}else{'ROWS'}
        $slice=if($row){','}else{''}
        $choose=if($row){'_xlfn.CHOOSECOLS'}else{'_xlfn.CHOOSEROWS'}
        $probe=switch($op){
            'size'   {"$dim($vec)-$m"}
            'count'  {"COUNT($vec)-$m"}
            'take'   {"SUM(_xlfn.TAKE($vec,$($slice)1))-$a-1"}
            'drop'   {"SUM(_xlfn.DROP($vec,$slice-$($m-1)))-$a-1"}
            'select' {"SUM($choose($vec,1))-$a-1"}
            'plain'  {'0'}
            {$_ -in 'once','cached'} {'_xlpm.saved'}
            default  {"INDEX($vec,$coords)-$base-$pos"}
        }
        if($Job.shape.Contains('-flip')){$probe="IF($a=1,0,$probe)"}
        if($family -eq 'carry'){
            $body=switch($op){
                'pass'  {$acc}
                'guard' {"IF($i&gt;0,$acc,0)"}
                'copy'  {"$acc+0"}
                'trim'  {"_xlfn.TAKE($stack($acc,0),$slice$m)"}
                default {"IF(($probe)=0,$acc,0)"}
            }
            $result="_xlfn.REDUCE($seed,$steps,_xlfn.LAMBDA($acc,$i,$body))"
        }else{
            $bindings="$vec,$seed"
            if($op -eq 'once'){$bindings+=",_xlpm.saved,INDEX($vec,1,1)-$base-1"}
            if($op -eq 'cached'){$bindings+=",_xlpm.saved,$dim($vec)-$m"}
            $expr=if($family -eq 'many'){
                $terms=(@($probe)*$n) -join ','
                "_xlfn.SEQUENCE(4)+SUM($terms)"
            }elseif($family -eq 'map'){"_xlfn.MAP($steps,_xlfn.LAMBDA($i,$i+($probe)))"}
            else{"_xlfn.SEQUENCE(4)+_xlfn.REDUCE(0,$steps,_xlfn.LAMBDA($acc,$i,$acc+($probe)))"}
            # Use the vector even for the controls without a read inside the callback.
            $result="_xlfn.LET($bindings,$expr+INDEX($vec,1,1)-1)"
            if($sheetSource){$result+="+$a"}
        }
    }
    if($row -and $family -in 'carry','grow'){$result="TRANSPOSE($result)"}
    # Write-SpillBook adds A1. The seed already includes it.
    Write-SpillBook $Job $Template "$result-$a" {
        param($writer,$anchor)
        if($sheetSource){
            $writer.Write('<row r="1">'+$anchor+'<c r="D1"><v>1</v></c></row>')
            $writer.Write('<row r="'+$m+'"><c r="D'+$m+'"><v>'+$m+'</v></c></row>')
        }else{$writer.Write('<row r="1">'+$anchor+'</row>')}
    }
}
