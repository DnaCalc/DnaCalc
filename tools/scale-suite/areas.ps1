# A comma builds a list of areas. A space intersects the operands.
$AreaShapes=foreach($op in 'range','list','same','reverse','one','none','half','wide','edge','first','last','areas','count','empty','idle','pick','direct'){
    foreach($form in 'inline','named'){"$op-$form"}
}
$AreaShapes+='args-inline'

function New-AreaBook($Job){
    if($Job.shape -cin $BandShapes){New-BandBook $Job;return}
    $n=$Job.rows
    $m=$Job.cols
    $op,$form,$period=$Job.shape.Replace('-tree','').Split('-')
    # Either cycle through K distinct addresses or cover M cells in P blocks.
    $k=if($period -like 'k*'){[int]$period.Substring(1)}else{$m}
    $parts=if($period -like 'p*'){[int]$period.Substring(1)}else{$m}
    $length=[int]($m/$parts)
    $last=1+$m-$length
    $left=foreach($i in 1..$parts){1+(($i-1)*$length)%$k}
    $right=switch($op){
        'reverse' {$m..1}
        'none' {($m+1)..(2*$m)}
        'empty' {($m+1)..(2*$m)}
        'one' {1;($m+2)..(2*$m)}
        'half' {foreach($i in $left){if($i%2){$i}else{$i+$m}}}
        default {$left}
    }
    $defs=''
    if($form -eq 'named'){
        $defL=($left|ForEach-Object {'Sheet1!$A$'+$_}) -join ','
        $defR=($right|ForEach-Object {'Sheet1!$A$'+$_}) -join ','
        $defs='<definedNames><definedName name="LeftSet">'+$defL+'</definedName><definedName name="RightSet">'+$defR+'</definedName></definedNames>'
        $a='LeftSet'
        $b='RightSet'
    }else{
        $argsList=($left|ForEach-Object {
            if($length -eq 1){"A$_"}else{"A$($_):A$($_+$length-1)"}
        }) -join ','
        $a="($argsList)"
        if($Job.shape.EndsWith('-tree')){
            # Keep the order and duplicates. Pair neighbors until one union remains.
            $terms=$argsList.Split(',')
            while($terms.Count -gt 1){
                $terms=@(for($i=0;$i -lt $terms.Count;$i+=2){
                    if($i+1 -eq $terms.Count){$terms[$i]}
                    else{"($($terms[$i]),$($terms[$i+1]))"}
                })
            }
            $a=$terms[0]
        }
        $b='('+(($right|ForEach-Object {"A$_"}) -join ',')+')'
    }
    $offset=($m*($m+1)/2)-1
    $copies=$m/$k
    $subtotal=$k*($k+1)/2-1
    $body=switch($op){
        'range'   {"SUM(A1:A$m)-$offset"}
        'args'    {"SUM($argsList)/$copies-$subtotal"}
        'list'    {"SUM($a)/$copies-$subtotal"}
        'wide'    {"SUM($a A1:A$m)-$offset"}
        'edge'    {"SUM($a A1)"}
        'idle'    {"IF(A1=3,SUM($a),0)+A1"}
        'areas'   {"AREAS($a)-$parts+A1"}
        'count'   {"AREAS($a $b)-$m+A1"}
        'empty'   {"ERROR.TYPE(AREAS($a $b))-1+A1"}
        'pick'    {"INDEX($a,1,1,IF(A1=1,1,$parts))-IF(A1=1,0,$($last-2))"}
        'direct'  {"INDEX(A1:A$m,IF(A1=1,1,$last))-IF(A1=1,0,$($last-2))"}
        'first'   {"INDEX($a,1,1,1)"}
        'last'    {"INDEX($a,1,1,$parts)-$last+A1"}
        'none'    {"ERROR.TYPE(SUM($a $b))-1+A1"}
        'one'     {"SUM($a $b)"}
        'half'    {"SUM($a $b)-$([math]::Ceiling($m/2)*[math]::Ceiling($m/2)-1)"}
        default   {"SUM($a $b)-$offset"}
    }
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le [math]::Max($n,2*$m);$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -le 2*$m){$null=$xml.Append('<c r="A'+$i+'"><v>'+$i+'</v></c>')}
            if($i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$body+'+ROW()</f></c>')}
            $null=$xml.Append('</row>')
        }
    } $defs
}

# Two sets of row bands and two sets of column bands. Pair the same
# operands in different orders, keeping every selected cell the same.
$BandShapes=foreach($pair in 'cross','group','left','right'){
    foreach($kind in 'all','half','one','none'){
        foreach($use in 'size','sum'){"$pair-$kind-$use"}
    }
}

function New-BandBook($Job){
    $n=$Job.rows
    $m=$Job.cols
    $pair,$kind,$use=$Job.shape.Split('-')
    $keep=switch($kind){'all' {$m} 'half' {[math]::Ceiling($m/2)} 'one' {1} 'none' {0}}
    $end=Get-ScaleColumn (2*$m+2)
    $defs='<definedNames>'
    foreach($set in 'ColsA','RowsA','ColsB','RowsB'){
        $areas=foreach($i in 1..$m){
            $j=if($set.EndsWith('B') -and $i -gt $keep){$m+$i}else{$i}
            if($set.StartsWith('Cols')){
                $col=Get-ScaleColumn ($j+2)
                'Sheet1!$'+$col+'$1:$'+$col+'$'+(2*$m)
            }else{
                'Sheet1!$C$'+$j+':$'+$end+'$'+$j
            }
        }
        $defs+='<definedName name="'+$set+'">'+($areas -join ',')+'</definedName>'
    }
    $defs+='</definedNames>'
    $ref=switch($pair){
        'cross' {'(ColsA RowsA) (ColsB RowsB)'}
        'group' {'(ColsA ColsB) (RowsA RowsB)'}
        'left'  {'((ColsA RowsA) ColsB) RowsB'}
        'right' {'ColsA (RowsA (ColsB RowsB))'}
    }
    $body=if(!$keep){
        $test=if($use -eq 'sum'){"SUM($ref)"}else{"AREAS($ref)"}
        "ERROR.TYPE($test)-1+A1"
    }elseif($use -eq 'size'){
        "AREAS($ref)-$($keep*$keep)+A1"
    }else{
        "SUM($ref)-$($keep*($keep+1)/2)+A1"
    }
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le [math]::Max($n,2*$m);$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$body+'+ROW()</f></c>')}
            if($i -le 2*$m){
                $null=$xml.Append('<c r="'+(Get-ScaleColumn ($i+2))+$i+'"><v>'+$i+'</v></c>')
            }
            $null=$xml.Append('</row>')
        }
    } $defs
}
