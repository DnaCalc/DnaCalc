# Move just the callback definition across M LET bindings. The last
# binding is used once outside the callback and depends on all earlier ones.
function Test-CaptureShape($Shape){
    if($Shape -cnotmatch '^(map|identity|make|scan|reduce|fold|sum|rows|cols|vector)-(first|last|inline|after[1-9][0-9]{0,2})(-(text|block[1-9][0-9]{0,3}))?$'){
        throw "Unknown capture shape $Shape"
    }
}

function Test-CaptureSize($Shape,$N,$M){
    $after=if($Shape -match '-after([0-9]+)'){[int]$Matches[1]}else{0}
    $block=if($Shape -match '-block([0-9]+)'){[int]$Matches[1]}else{1}
    if($N -lt 4 -or $N -gt 32768 -or $M -lt 1 -or $M -gt 248 -or
        $after -ge $M -or $block -gt 4096 -or $block*$M -gt 131072 -or
        ($Shape.StartsWith('cols-') -and $N -gt 16384)){
        throw "Invalid capture sizes, $N outputs and $M bindings"
    }
}

function New-CaptureBook($Job,$Template){
    $n=$Job.rows
    $m=$Job.cols
    $method,$where,$payload=$Job.shape.Split('-')
    $after=switch($where){
        'first' {0}
        'last' {$m}
        'inline' {-1}
        default {[int]$where.Substring(5)}
    }
    $seed='_xlpm.seed'
    $item='_xlpm.item'
    $acc='_xlpm.acc'
    $seq="_xlfn.SEQUENCE($n)"
    $argsAndBody=switch($method){
        'identity' {"$item,$item"}
        'make' {"$item,_xlpm.col,$item+$seed"}
        {$_ -in 'scan','reduce','fold'} {"$acc,$item,$acc+$seed"}
        default {"$item,$item+$seed"}
    }
    $lambda="_xlfn.LAMBDA($argsAndBody)"
    $call=if($where -eq 'inline'){$lambda}else{'_xlpm.fn'}
    $result=switch($method){
        'map'      {"_xlfn.MAP($seq,$call)-$seed"}
        'identity' {"_xlfn.MAP($seq,$call)"}
        'make'     {"_xlfn.MAKEARRAY($n,1,$call)-$seed"}
        'scan'     {"_xlfn.SCAN(0,$seq,$call)/$seed"}
        'fold'     {"_xlfn.SEQUENCE(4)+_xlfn.REDUCE(0,$seq,$call)-$n*$seed"}
        'sum'      {"_xlfn.SEQUENCE(4)+SUM(_xlfn.MAP($seq,$call))-$n*$seed-"+[int]($n*($n+1)/2)}
        'reduce'   {"$seq+_xlfn.REDUCE(0,$seq,$call)-$n*$seed"}
        'rows'     {"_xlfn.BYROW($seq,$call)-$seed"}
        'cols'     {"TRANSPOSE(_xlfn.BYCOL(_xlfn.SEQUENCE(1,$n),$call))-$seed"}
        'vector'   {"$call($seq)-$seed"}
    }
    $text=$payload -eq 'text'
    $block=if($payload -match '^block([0-9]+)$'){[int]$Matches[1]}else{0}
    $bindings=[Collections.Generic.List[string]]::new()
    $outer='_xlfn.LET('
    $bindings.Add($seed+',$A$1')
    $prev=$seed
    for($i=0;$i -le $m;$i++){
        # Leave room for seed and fn in the first LET. Keep the same
        # boundary for every placement of fn.
        if($i -eq 124 -and $m -gt 124){
            $outer+=($bindings -join ',')+',_xlfn.LET('
            $bindings.Clear()
        }
        if($i -eq $after){$bindings.Add("_xlpm.fn,$lambda")}
        if($i -eq $m){break}
        $name='_xlpm.v_'+($i+1)
        $value=if($text){
            if(!$i){'REPT("x",'+$seed+')&amp;"x"'}else{$prev+'&amp;"x"'}
        }elseif($block -and !$i){"_xlfn.SEQUENCE($block,1,$seed+1)"}
        else{"$prev+1"}
        $bindings.Add("$name,$value")
        $prev=$name
    }
    $tail=if($text){"LEN($prev)"}elseif($block){"INDEX($prev,1)"}else{$prev}
    $formula=$outer+($bindings -join ',')+",$result+$tail-$seed-$m)"
    if($m -gt 124){$formula+=')'}
    Write-SpillBook $Job $Template $formula {
        param($writer,$anchor)
        $writer.Write('<row r="1">'+$anchor+'</row>')
    }
}
