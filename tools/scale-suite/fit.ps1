# One shared history C:D on the line y=2x+4. Normalize predictions
# back to the query so every B cell must equal its row plus A1.
function Test-FitShape($Shape){
    if($Shape -ceq 'split-cached' -or $Shape -cmatch '^(linear|forecast)-(vector|once)-(first|last|xfirst|xlast|short|flat|x?p[1-9][0-9]{0,4})$'){return}
    if($Shape -cnotmatch '^(linear|forecast|split)-(vector|once|repeat|cells|map|shift|array)(-two|-sparse)?$'){
        throw "Unknown fit shape $Shape"
    }
}

function Test-FitSize($Shape,$N,$M){
    if($Shape -match '-(shift|array)-sparse$'){throw 'Use unmodified ranges for sparse history'}
    if($Shape -match '-x?p([0-9]+)$' -and [int]$Matches[1] -gt $M){throw 'Error row exceeds history'}
    if($Shape.EndsWith('-two') -and $M%2){throw 'Use an even number of rows for balanced pairs'}
    if($N -lt 4 -or $N -gt 16384 -or $M -lt 2 -or $M -gt 65536 -or $N*$M -gt 1048576){
        throw "Fit requires 4..16384 predictions, 2..65536 pairs and N*M <= 1048576"
    }
}

function New-FitBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $method,$mode,$history=$Job.shape.Split('-')
    $xs='$C$1:$C$'+$m
    $ys='$D$1:$D$'+$m
    $errorRow=switch($history){
        {$_ -in 'first','xfirst'} {1}
        {$_ -in 'last','xlast'} {$m}
        {$_ -match '^x?p([0-9]+)$'} {[int]($history -replace '^x?p','')}
        default {0}
    }
    if($history -eq 'short'){$xs='$C$1:$C$'+($m-1)}
    $seq="_xlfn.SEQUENCE($n)"
    $q=switch($mode){
        'cells'  {'ROW()+$A$1'}
        'map'    {'_xlpm.idx+$A$1'}
        'once'   {'$A$1'}
        'repeat' {'0*'+$seq+'+$A$1'}
        'shift'  {$ys+='+2*$A$1';$seq}
        default  {$seq+'+$A$1'}
    }
    if($mode -eq 'array'){$ys+='+0'}
    $line=switch($method){
        'linear'   {"_xlfn.FORECAST.LINEAR($q,$ys,$xs)"}
        'forecast' {"FORECAST($q,$ys,$xs)"}
        'split'    {"SLOPE($ys,$xs)*($q)+INTERCEPT($ys,$xs)"}
    }
    $expr="($line-4)/2"
    if($mode -in 'once','repeat'){$expr+="+$seq"}
    if($mode -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}

    if($mode -eq 'cached'){
        $expr="_xlfn.LET(_xlpm.rate,SLOPE($ys,$xs),_xlpm.base,INTERCEPT($ys,$xs),"+
            "_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,(_xlpm.rate*(_xlpm.idx+"+'$A$1)+_xlpm.base-4)/2)))'
    }

    if($errorRow -or $history -in 'short','flat'){
        # ERROR.TYPE yields 2 for #DIV/0! and 7 for #N/A.
        $code=if($history -eq 'short'){7}else{2}
        $expr="ERROR.TYPE($line)-$code+$seq+"+'$A$1'
    }

    $cells=$mode -eq 'cells'
    $metadata=if(!$cells){$Template}
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le [math]::Max($n,$m);$i++){
            $pair=$i -le $m -and ($history -ne 'sparse' -or $i -in 1,$m)
            if(!$pair -and (!$cells -or $i -gt $n)){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){
                $null=$xml.Append('<c r="A1"><v>1</v></c>')
                if(!$cells){$null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')}
            }
            if($cells -and $i -le $n){$null=$xml.Append('<c r="B'+$i+'"><f>'+$expr+'</f></c>')}
            if($pair){
                $x=if($history -eq 'two'){1-2*($i%2)}else{2*$i-$m-1}
                if($history -eq 'flat'){$x=1}
                $left='<c r="C'+$i+'"><v>'+$x+'</v></c>'
                $right='<c r="D'+$i+'"><v>'+(2*$x+4)+'</v></c>'
                if($i -eq $errorRow){
                    if($history.StartsWith('x')){$left='<c r="C'+$i+'" t="e"><v>#DIV/0!</v></c>'}
                    else{$right='<c r="D'+$i+'" t="e"><v>#DIV/0!</v></c>'}
                }
                $null=$xml.Append($left+$right)
            }
            $null=$xml.Append('</row>')
        }
    } '' @() $metadata
}
