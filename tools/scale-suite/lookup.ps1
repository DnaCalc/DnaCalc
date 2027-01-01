# Exact lookups on one fixed table. Each reader switches to the next key
# when A1 is edited. The answer checks require that it actually follows.
$LookupShapes=foreach($method in 'match','xmatch','vlookup','xlookup','reverse','binary','smaller','larger'){
    foreach($kind in 'plain','pipe','head','headplain','many','manyplain'){"$method-$kind"}
    if($method -in 'match','xmatch','vlookup','xlookup','reverse'){
        foreach($kind in 'key','other','enter','leave','one','quarter','dash','brace','accent','close','suffix','suffixplain'){"$method-$kind"}
    }
}

function New-LookupBook($Job){
    $m=[int]$Job.cols
    $n=[int]$Job.rows
    $method,$kind=$Job.shape.Split('-')
    $head=$kind -in 'head','headplain'
    $many=$kind -in 'many','manyplain'
    $prefix=switch ($kind){
        'dash'   {'-'}
        'brace'  {'{'}
        'close'  {'}'}
        'accent' {[char]0xE9}
        {$_ -in 'plain','headplain','manyplain','key','enter','leave','one','quarter','suffixplain'} {'z'}
        default  {'|'}
    }
    $keys='$C$1:$C$'+$m
    $table='$C$1:$D$'+$m
    $values='$D$1:$D$'+$m
    # Store each key only once in memory. Prefixes are fixed XML-safe characters.
    $ids=[string[]]::new($m+1)
    for($i=1;$i -le $m;$i++){
        $sep=$prefix
        if($kind -eq 'key' -and $i -gt $m-2){$sep='|'}
        if($kind -eq 'enter' -and $i -eq $m){$sep='|'}
        if($kind -eq 'leave' -and $i -eq $m-1){$sep='|'}
        if($kind -eq 'other' -and $i -gt $m-2){$sep='z'}
        if($kind -eq 'one' -and $i -eq 1){$sep='|'}
        if($kind -eq 'quarter' -and $i%4 -eq 0 -and $i -le $m-2){$sep='|'}
        $number=$i.ToString('D5')
        $ids[$i]=if($kind.StartsWith('suffix')){'K'+$number+$sep}else{'K'+$sep+$number}
    }

    Write-FanBook $Job {
        param($xml)
        $end=[math]::Max($n,$m)
        $band=[math]::Floor($m/2)
        for($i=1;$i -le $end;$i++){
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){
                $base=if($head){0}elseif($many){$m-2-(($i-1)%$band)}else{$m-2}
                $q='IF($A$1=1,E'+$i+',F'+$i+')'
                $expression=switch ($method){
                    'match'   {"MATCH($q,$keys,0)"}
                    'xmatch'  {"_xlfn.XMATCH($q,$keys,0,1)"}
                    'reverse' {"_xlfn.XMATCH($q,$keys,0,-1)"}
                    'binary'  {"_xlfn.XMATCH($q,$keys,0,2)"}
                    'smaller' {"_xlfn.XMATCH($q,$keys,-1,1)"}
                    'larger'  {"_xlfn.XMATCH($q,$keys,1,1)"}
                    'vlookup' {"VLOOKUP($q,$table,2,0)/3"}
                    'xlookup' {"_xlfn.XLOOKUP($q,$keys,$values,,0,1)/3"}
                }
                $null=$xml.Append('<c r="B'+$i+'"><f>'+$expression+'-'+$base+'+ROW()</f></c>')
            }
            if($i -le $m){
                $null=$xml.Append('<c r="C'+$i+'" t="inlineStr"><is><t>'+$ids[$i]+'</t></is></c>')
                $null=$xml.Append('<c r="D'+$i+'"><v>'+($i*3)+'</v></c>')
            }
            if($i -le $n){
                $null=$xml.Append('<c r="E'+$i+'" t="inlineStr"><is><t>'+$ids[$base+1]+'</t></is></c>')
                $null=$xml.Append('<c r="F'+$i+'" t="inlineStr"><is><t>'+$ids[$base+2]+'</t></is></c>')
            }
            $null=$xml.Append('</row>')
        }
    }
}
