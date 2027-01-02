. "$PSScriptRoot/delimited.ps1"

# M is the number of candidate starts before the first hit. K is the
# width of the literal or wildcard pattern, independent of reader count.
$TextScanShape='^(find|search)-(last|first|exact|skip|vary|gone|flip|swap|static|fold|any|cut|spot|stripe|grow|shrink|fill|toggle|reverse)-(cells|map|vector|once)-k([1-9][0-9]{0,3})(?:-u(97|121|122|123|124|125|163|233|8211))?$'

function Test-TextScanShape($Shape){
    if($Shape -cmatch '^(before|after)-'){Test-DelimitedShape $Shape;return}
    if($Shape -cnotmatch $TextScanShape){throw "Unknown text scan shape $Shape"}
    $pattern=$Matches[2]
    $width=[int]$Matches[4]
    $unit=[int]$Matches[5]
    if(($pattern -in 'grow','shrink' -and ($Matches[1] -ne 'search' -or $width -ne 255)) -or
       $width -gt 1024 -or ($Matches[1] -eq 'find' -and $pattern -in 'fold','any','cut') -or
       ($pattern -in 'any','cut' -and $width -lt 2) -or ($pattern -eq 'fill' -and !$unit) -or
       ($unit -and $pattern -in 'toggle','reverse','spot','stripe') -or ($unit -eq 97 -and $pattern -ne 'fill')){
        throw "Invalid text scan shape $Shape"
    }
}

function Test-TextScanSize($Shape,$N,$M){
    if($Shape -cmatch '^(before|after)-'){Test-DelimitedSize $Shape $N $M;return}
    $null=$Shape -cmatch $TextScanShape
    $k=[int]$Matches[4]
    $slow=[int]$Matches[5] -gt 122 -or $Matches[2] -in 'toggle','reverse','spot','stripe'
    $limit=if($slow -and $Matches[1] -eq 'search'){1048576}else{33554432}
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M+$k -gt 32766 -or
       ($Matches[2] -eq 'static' -and $M -lt $k) -or [long]$N*$M*$k -gt $limit){
        throw "Invalid text scan sizes, $N readers and $M offsets for $Shape"
    }
}

function New-TextScanBook($Job,$Template){
    $n=$Job.rows
    $m=$Job.cols
    $form=$Job.shape.Split('-')[2]
    $seq="_xlfn.SEQUENCE($n)"
    $i=switch($form){'cells' {'ROW()'} 'map' {'_xlpm.idx'} 'vector' {$seq} 'once' {'0'}}
    if($Job.shape -cmatch '^(before|after)-'){
        $expr,$sourceCells=Get-DelimitedParts $Job.shape $n $m $i
        if($form -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}
        if($form -eq 'once'){$expr="$seq+$expr"}
        Write-TextScanBook $Job $Template $form $expr $sourceCells
        return
    }
    $null=$Job.shape -cmatch $TextScanShape
    $fun=$Matches[1].ToUpperInvariant()
    $pattern=$Matches[2]
    $form=$Matches[3]
    $k=[int]$Matches[4]
    $marker=if($Matches[5]){[string][char][int]$Matches[5]}else{'b'}
    $fill='a'
    if($pattern -eq 'fill'){$fill=$marker;$marker='b'}
    if($pattern -in 'toggle','reverse'){$marker='z'}
    $prefix=$fill*($k-1)
    $word=if($pattern -eq 'first'){$marker+$prefix}else{$prefix+$marker}
    $needle=switch($pattern){
        'any'  {'?'*($k-1)+$marker}
        'cut'  {'a'*($k-2)+'?'+$marker}
        'fold' {$word.ToUpperInvariant()}
        default {$word}
    }
    $start="1+0*$i"
    $offset="$m+"+'$A$1-1'
    $match='$D$1'
    $query='<c r="E1" t="inlineStr"><is><t>'+$needle+'</t></is></c>'
    switch($pattern){
        'exact'  {$start="$m+"+'$A$1'+"+0*$i"}
        'skip'   {$start="$m+1+0*$i"}
        'vary'   {$start="1+MOD($i-1,$m)"}
        {$_ -in 'grow','shrink'} {
            $extra=if($pattern -eq 'grow'){'$A$1-1'}else{'2-$A$1'}
            $query='<c r="E1"><f>$D$1&amp;REPT("x",'+$extra+')</f></c>'
        }
        'gone'   {$match='IF($A$1=1,$D$1,REPT("a",'+$k+'))'}
        'flip'   {$offset="$m*"+'($A$1-1)'}
        'swap'   {$offset="$m*"+'(2-$A$1)'}
        'static' {$start='$A$1'+"+0*$i"}
        {$_ -in 'toggle','reverse'} {
            $when=if($pattern -eq 'toggle'){1}else{2}
            $query='<c r="E1"><f>IF($A$1='+$when+',$D$1,REPT("a",'+($k-1)+')&amp;"{")</f></c>'
            $match='$E$1'
        }
    }
    $padCell=''
    $before='REPT("'+$fill+'",'+$offset+')'
    if($pattern -in 'spot','stripe'){
        # Place one brace, or one every 16 positions, in the prefix only.
        $pad=if($pattern -eq 'spot'){'a'*([int][math]::Floor($m/2))+'{'}
             else{('{'+'a'*15)*([int][math]::Ceiling($m/16))}
        $padCell='<c r="F1" t="inlineStr"><is><t>'+$pad.PadRight($m,'a').Substring(0,$m)+'</t></is></c>'
        $before='$F$1&amp;REPT("a",$A$1-1)'
    }
    $hayCell=if($pattern -eq 'static'){
        '<c r="C1" t="inlineStr"><is><t>'+$word+($fill*($m-$k))+$word+'</t></is></c>'
    }else{
        '<c r="C1"><f>'+$before+'&amp;'+$match+'</f></c>'
    }
    $call=$fun+'($E$1,$C$1,'+$start+')'
    $answer=switch($pattern){
        'shrink' {"IFERROR($call-$m,1)"}
        {$_ -in 'gone','grow'} {"IFERROR($call-$m,2)"}
        'swap' {"2-($call-1)/$m"}
        {$_ -in 'flip','static'} {"1+($call-1)/$m"}
        default {"$call-$m"}
    }
    if($fun -eq 'SEARCH' -and $k -gt 255){
        # SEARCH rejects patterns above 255 units even when FIND accepts them.
        $answer="ERROR.TYPE($call)-3+"+'$A$1'
    }
    $expr="$answer+$i"
    if($form -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}
    if($form -eq 'once'){$expr="$seq+$answer"}
    Write-TextScanBook $Job $Template $form $expr ($hayCell+'<c r="D1" t="inlineStr"><is><t>'+$word+'</t></is></c>'+$query+$padCell)
}

function Write-TextScanBook($Job,$Template,$form,$expr,$sourceCells){
    $n=$Job.rows
    $cells=$form -eq 'cells'
    $rows=if($cells){$n}else{1}
    $metadata=if(!$cells){$Template}
    Write-FanBook $Job {
        param($xml)
        for($r=1;$r -le $rows;$r++){
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($cells){$null=$xml.Append('<c r="B'+$r+'"><f>'+$expr+'</f></c>')}
            else{$null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')}
            if($r -eq 1){
                $null=$xml.Append($sourceCells)
            }
            $null=$xml.Append('</row>')
        }
    } '' @() $metadata
}
