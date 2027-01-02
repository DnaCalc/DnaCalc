# N outputs, M characters on the far side of the requested delimiter(s).
$DelimitedShape='^(before|after)-(edge|dense|fold|cut|flip|vary|direct|series|offset|fields|plain|locate)-(cells|vector|map|once)-d([1-9][0-9]?)(-last)?$'

function Test-DelimitedShape($Shape){
    if($Shape -cnotmatch $DelimitedShape){throw "Unknown delimiter shape $Shape"}
    $side,$mode,$form,$k=$Matches[1],$Matches[2],$Matches[3],[int]$Matches[4]
    if($k -gt 64 -or ($Matches[5] -and $k -eq 1) -or
        ($mode -in 'offset','direct','locate' -and $k -ne 1) -or
        ($mode -eq 'fields' -and $form -ne 'vector') -or
        ($mode -in 'series','offset','vary' -and $form -eq 'once') -or
        ($mode -in 'plain','locate' -and ($side -ne 'before' -or $form -eq 'vector'))){
        throw "Invalid delimiter shape $Shape"
    }
}

function Test-DelimitedSize($Shape,$N,$M){
    $null=$Shape -cmatch $DelimitedShape
    $mode=$Matches[2]
    $k=[int]$Matches[4]
    $size=if($mode -in 'series','offset','fields'){$M+5*$N}
        elseif($mode -eq 'vary'){$M+3}else{$M+2}
    if($N -lt 4 -or $N -gt 4096 -or $M -lt 1 -or $size -gt 32767 -or
        [long]$N*$size*$k -gt 16777216){throw "Invalid delimiter sizes for $Shape"}
}

function Get-DelimitedParts($Shape,$N,$M,$Index){
    $null=$Shape -cmatch $DelimitedShape
    $before=$Matches[1] -eq 'before'
    $mode=$Matches[2]
    $k=[int]$Matches[4]
    $delim='":"'
    if($k -gt 1){
        $others=(1..($k-1)|ForEach-Object {'"z'+$_+'"'}) -join ','
        $delim=if($Matches[5]){"{$others,$delim}"}else{"{$delim,$others}"}
    }
    $fun=if($before){'_xlfn.TEXTBEFORE'}else{'_xlfn.TEXTAFTER'}
    $read=if($before){'LEFT'}else{'RIGHT'}
    $part=if($before){'RIGHT'}else{'LEFT'}
    $src='$C$1'
    $pad=if($mode -eq 'dense'){':'*$M}else{'x'*$M}
    $helpers=''
    if($mode -in 'series','fields','offset'){
        # Distinct four-digit fields. Change the entire list on every edit.
        foreach($v in 1,2){
            $col=if($v -eq 1){'E'}else{'F'}
            $list=(1..$N|ForEach-Object {($_+$v).ToString('D4')}) -join ':'
            $helpers+='<c r="'+$col+'1" t="inlineStr"><is><t>'+$list+'</t></is></c>'
        }
        $value='IF($A$1=1,$E$1,$F$1)'
        $pos=if($before){$Index}else{"$Index-$($N+1)"}
        $start=if($before){1}else{$M+2}
        $count=if($before){$N}else{-$N}
        $expr=switch($mode){
            'series' {"--$part($fun($src,$delim,$pos),4)"}
            'fields' {"--_xlfn.TAKE(_xlfn.TEXTSPLIT($src,,$delim),$count)"}
            'offset' {"--MID($src,$start+5*($Index-1),4)"}
        }
    }else{
        $value='$A$1'
        $pos=if($mode -eq 'vary'){"1+MOD($Index-1,2)"}else{"1+0*$Index"}
        $inst=if($before){$pos}else{"-($pos)"}
        $flag=if($mode -eq 'fold'){',1'}else{''}
        $text=switch($mode){
            'cut'  {"$read($src,2)"}
            'flip' {'IF($A$1=1,'+"$read($src,2),$src)"}
            default {$src}
        }
        $call=switch($mode){
            'direct' {"$read($src,$pos)"}
            'locate' {"LEFT($src,FIND($delim,$src)-1)"}
            'plain'  {"$fun($src,$delim)"}
            'vary'   {"$read($fun($src,$delim,$inst),1)"}
            default  {"$fun($text,$delim,$inst$flag)"}
        }
        $expr="$Index+--$call"
    }
    $sep=if($mode -eq 'vary'){'&amp;"::"&amp;'}else{'&amp;":"&amp;'}
    $inputFormula=if($before){$value+$sep+'$D$1'}else{'$D$1'+$sep+$value}
    $source='<c r="C1"><f>'+$inputFormula+'</f></c><c r="D1" t="inlineStr"><is><t>'+$pad+'</t></is></c>'+$helpers
    $expr,$source
}
