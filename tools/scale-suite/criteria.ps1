. "$PSScriptRoot/product.ps1"
# C has a single 1 and otherwise contains 2. D contains fixed-width
# text IDs, E contains amounts 7,8,... . Only the first row can qualify.
$CriteriaShapes=foreach($op in 'count','sum','mean','counts','sums','means'){
    foreach($kind in 'eq','lt','ne','flip'){"$op-$kind"}
    if($op.EndsWith('s')){
        foreach($kind in 'wild','reverse','exact','negative'){
            foreach($suffix in '','-k1','-k4','-k16','-k64','-k256','-k1024'){"$op-$kind$suffix"}
        }
        "$op-number"
        if($op -ne 'means'){
            "$op-none"
            foreach($suffix in '','-k1','-k4','-k16','-k64','-k256','-k1024'){"$op-eight$suffix"}
            foreach($kind in 'miss','change','pattern','four','numeric','text'){
                foreach($suffix in '','-k1'){"$op-$kind$suffix"}
            }
        }
    }
}

function New-CriteriaBook($Job){
    if($Job.shape.StartsWith('product-')){New-ProductBook $Job;return}
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $op,$kind,$level=$Job.shape.Split('-')
    $groups=if($level){[Math]::Min($m,[int]$level.Substring(1))}else{$m}
    $select='$C$1:$C$'+$m
    $ids='$D$1:$D$'+$m
    $amount='$E$1:$E$'+$m
    $criterion=switch($kind){
        'lt'       {'"<2"'}
        'ne'       {'"<>2"'}
        'negative' {'"<>2"'}
        'flip'     {'IF($A$1=1,1,"<>2")'}
        {$_ -in 'none','miss','four','eight','numeric','text'} {'3'}
        'change'   {'IF($A$1=1,1,3)'}
        default    {'1'}
    }
    $first="$select,$criterion"
    $other=switch($kind){
        'numeric' {$ids+',1'}
        'text'    {$ids+',"absent"'}
        'exact'   {$ids+',"item00001x"'}
        'number'  {$amount+',">0"'}
        'pattern' {$ids+',IF($A$1=1,"item*x","missing*x")'}
        default   {$ids+',"item*x"'}
    }
    $pairs=switch($kind){
        {$_ -in 'eq','lt','ne','flip','none'} {$first}
        'reverse' {"$other,$first"}
        default {"$first,$other"}
    }
    # Test whether more predicates matter once the first has rejected every row.
    if($kind -in 'four','eight'){
        $patterns='*x','item*','item?????x','?tem*x','it*m*x','*?????x','item?????*'
        $extra=if($kind -eq 'four'){3}else{7}
        for($j=0;$j -lt $extra;$j++){$pairs+=','+$ids+',"'+$patterns[$j]+'"'}
    }
    $test=switch($op){
        'count'  {"COUNTIF($first)"}
        'sum'    {"SUMIF($first,$amount)"}
        'mean'   {"AVERAGEIF($first,$amount)"}
        'counts' {"COUNTIFS($pairs)"}
        'sums'   {"SUMIFS($amount,$pairs)"}
        'means'  {"AVERAGEIFS($amount,$pairs)"}
    }
    $want=if($op.StartsWith('count')){1}else{7}
    if($kind -in 'none','miss','four','eight','numeric','text'){$want=0}
    if($kind -in 'change','pattern'){$want='IF($A$1=1,'+$want+',0)'}
    $formula=[Security.SecurityElement]::Escape('IF('+$test+'='+$want+',$A$1+ROW(),0)')
    Write-FanBook $Job {
        param($xml)
        $end=[Math]::Max($m,$n)
        for($i=1;$i -le $end;$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c>')}
            if($i -le $m){
                $flag=if($i -eq 1){1}else{2}
                $key=(($i-1)%$groups+1).ToString('D5',[Globalization.CultureInfo]::InvariantCulture)
                $null=$xml.Append('<c r="C'+$i+'"><v>'+$flag+'</v></c>')
                $null=$xml.Append('<c r="D'+$i+'" t="inlineStr"><is><t>item'+$key+'x</t></is></c>')
                $null=$xml.Append('<c r="E'+$i+'"><v>'+($i+6)+'</v></c>')
            }
            $null=$xml.Append('</row>')
        }
    }
}
