# The sorted input is always 1..M. Move every requested position by one
# on an edit, so a stale value cannot satisfy the output check.
$OrderShapes=foreach($method in 'small','large','rank','equal','average','binary','percent','exclusive','aggregate','sort','index'){
    foreach($order in 'shuffled','ascending','descending','swap','rotate','pairs'){
        foreach($variant in 'vector','head','middle','tail','map','cells','array','shift','once','cycle','edit','cached'){
            if($variant -eq 'cached' -and $method -ne 'sort'){continue}
            if($variant -in 'array','shift','edit' -and $method -in 'rank','equal','average','binary','index'){continue}
            if($method -eq 'binary' -and $variant -in 'map','cells'){continue}
            if($variant -eq 'cells' -and $method -eq 'sort'){continue}
            "$method-$order-$variant"
        }
    }
}

function New-OrderBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $method,$order,$variant=$Job.shape.Split('-')
    [int[]]$values=1..$m
    $mid=[int][math]::Floor($m/2)
    switch($order){
        'ascending' {}
        'descending' {[array]::Reverse($values)}
        'swap' {$values[$mid-1],$values[$mid]=$values[$mid],$values[$mid-1]}
        'rotate' {$values=(2..$m)+1}
        'pairs' {
            for($i=1;$i -lt $m;$i+=2){$values[$i-1],$values[$i]=$values[$i],$values[$i-1]}
        }
        'shuffled' {
            # Fixed seed and arithmetic for the same permutation on every run.
            [long]$seed=7301
            for($i=$m-1;$i -gt 0;$i--){
                $seed=($seed*48271)%2147483647
                $j=$seed%($i+1)
                $values[$j],$values[$i]=$values[$i],$values[$j]
            }
        }
    }
    $ref='$C$1:$C$'+$m
    $seq="_xlfn.SEQUENCE($n)"
    $idx=switch($variant){
        {$_ -in 'map','cached'} {'_xlpm.idx'}
        'cells' {'ROW()'}
        default {$seq}
    }
    $base=switch($variant){
        'once'   {'1'}
        'cycle'  {"MOD($idx-1,2)+1"}
        'head'   {"0*$idx+1"}
        'middle' {"0*$idx+$mid"}
        'tail'   {"0*$idx+$($m-1)"}
        default  {$idx}
    }
    $source=switch($variant){
        'edit'  {'$A$1:$A$'+$m}
        'array' {"$ref+0"}
        'shift' {$ref+'+$A$1'}
        default {$ref}
    }
    $k=if($variant -in 'shift','edit'){$idx}else{$base+'+$A$1-1'}
    $result=switch($method){
        'small'     {"SMALL($source,$k)"}
        'large'     {"$($m+1)-LARGE($source,$k)"}
        'rank'      {"RANK($k,$source,1)"}
        'equal'     {"_xlfn.RANK.EQ($k,$source,1)"}
        'average'   {"_xlfn.RANK.AVG($k,$source,1)"}
        'binary'    {"_xlfn.XMATCH($k,_xlfn._xlws.SORT($source),0,2)"}
        'percent'   {"PERCENTILE($source,($k-1)/$($m-1))"}
        'exclusive' {"_xlfn.PERCENTILE.EXC($source,($k)/$($m+1))"}
        'aggregate' {"_xlfn.AGGREGATE(15,4,$source,$k)"}
        'sort'      {"INDEX(_xlfn._xlws.SORT($source),$k)"}
        'index'     {"INDEX("+('$D$1:$D$'+$m)+",$k)"}
    }
    # The k-th largest in 1..M shifted by A1 is M+1-k+A1.
    if($variant -eq 'edit'){
        # A is 1,3,..,M+1 (then 2,3,..,M+1) in permuted order after A1.
        if($method -eq 'large'){$result="LARGE($source,$($m+1)-$idx)"}
        $result+="+IF($idx=1,1,"+'$A$1-1)'
    }elseif($variant -eq 'shift'){
        if($method -eq 'large'){$result+='+2*$A$1'}
    }else{
        $result+='+1'
        if($variant -in 'head','middle','tail','cycle','once'){$result+="+$idx-($base)"}
    }
    if($variant -eq 'map'){$result="_xlfn.MAP($seq,_xlfn.LAMBDA($idx,$result))"}
    if($variant -eq 'cached'){
        $result="_xlfn.LET(_xlpm.tbl,_xlfn._xlws.SORT($source),_xlfn.MAP($seq,_xlfn.LAMBDA($idx,INDEX(_xlpm.tbl,$k)+1)))"
    }
    $cells=$variant -eq 'cells'
    Write-SpillBook $Job $Template $null {
        param($writer,$anchor)
        for($i=1;$i -le $m;$i++){
            $writer.Write('<row r="'+$i+'">')
            if($i -eq 1){$writer.Write($anchor)}
            elseif($variant -eq 'edit'){
                $x=if($values[$i-1] -eq 1){$values[0]}else{$values[$i-1]}
                $writer.Write('<c r="A'+$i+'"><v>'+($x+1)+'</v></c>')
            }
            if(!$cells -and $i -eq 1){$writer.Write('<c r="B1" cm="1"><f t="array" ref="B1">'+$result+'</f></c>')}
            if($cells -and $i -le $n){$writer.Write('<c r="B'+$i+'"><f>'+$result+'</f></c>')}
            $writer.Write('<c r="C'+$i+'"><v>'+$values[$i-1]+'</v></c>')
            $writer.Write('<c r="D'+$i+'"><v>'+$i+'</v></c></row>')
        }
    }
}
