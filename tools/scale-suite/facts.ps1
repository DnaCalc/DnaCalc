# N checked outputs inspect M positions in C. Compare formula metadata
# with ordinary reads through the same references.
function Test-FactShape($Shape){
    if($Shape -cmatch '^fact-(kind|blank|value|raw|by|byblank|bycell)-(spill|shrink)(-b(32|128|512|2048|4096))?$'){return}
    if($Shape -cnotmatch '^fact-(kind|text|pair|twice|double|pulse|reverse|turn|value|row|blank|type|address|raw|by|byblank|bytext|bytwo|byboth|bycell)-(empty|numbers|live|mixed)(-rows|-b(32|128|512|2048|4096))?$' -or
       $Shape -match '^fact-(raw|by[a-z]*)-.+-rows$'){
        throw "Invalid fact shape $Shape"
    }
}

function Get-FactBlock($Shape,$N){
    if($Shape.EndsWith('-rows')){return 1}
    if($Shape -match '-b([0-9]+)$'){return [int]$Matches[1]}
    return $N
}

function Test-FactSize($Shape,[int]$N,[int]$M){
    Test-FactShape $Shape
    $b=Get-FactBlock $Shape $N
    $readers=[Math]::Ceiling($N/$b)
    if($N -lt 4 -or $N -gt 32768 -or $M -lt 2 -or $M -gt 32768 -or $b -gt $N -or
       ($b -gt 1 -and $readers -gt 256) -or
       ($b -eq 1 -and $N -gt 8192) -or
       ($Shape -match '-(spill|shrink)' -and $M -gt 8192) -or
       ($Shape -match '^fact-(pair|twice|double|turn|bytwo|byboth)-' -and $N -gt 16384) -or
       ($Shape -match '-(live|mixed)' -and ($M -gt 8192 -or $readers*$M -gt 1048576)) -or
       ($Shape -match '^fact-(raw|by[a-z]*)-' -and $N -ne $M)){
        throw "Invalid fact sizes for $Shape with $N outputs and $M cells"
    }
}

function Get-FactCount($Shape,$N,$M){
    $readers=[int][Math]::Ceiling($N/(Get-FactBlock $Shape $N))
    $live=if($Shape -match '-(spill|shrink)'){1}elseif($Shape -match '-live'){$M}elseif($Shape -match '-mixed'){[int][Math]::Floor($M/2)}else{0}
    return $readers+$live
}

function New-FactBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    Test-FactSize $Job.shape $n $m
    $family,$op,$data,$suffix=$Job.shape.Split('-')
    $block=Get-FactBlock $Job.shape $n
    $idx=if($block -eq 1){'ROW()'}else{'_xlpm.idx'}
    $seq="_xlfn.SEQUENCE($n)"
    $range='$C$1:$C$'+$m
    $pos=if($op -match '^(raw|by)'){$seq}else{"(1+MOD($idx-1,$m))"}
    $at="INDEX($range,$pos)"
    $flag=switch($data){'live' {'1'} 'mixed' {"(1-MOD($pos,2))"} default {'0'}}
    $want=if($data -eq 'empty'){'0'}else{'('+$pos+'+'+$flag+'*$A$1)'}
    $missing=[int]($data -eq 'empty')
    $fromSpill=$data -in 'spill','shrink'
    if($fromSpill){
        $heightExpr=if($data -eq 'spill'){"$m"}else{'IF($A$1=1,'+$m+','+[Math]::Floor($m/2)+')'}
        $flag="IF($pos=1,1,0)"
        if($data -eq 'shrink'){$missing="IF($pos&gt;$heightExpr,1,0)"}
        $want='(1-'+$missing+')*('+$pos+'+$A$1)'
    }
    $kind="IF(_xlfn.ISFORMULA($at),1,0)-$flag"
    $text="_xlfn.IFNA(LEN(_xlfn.FORMULATEXT($at)),0)-$flag*(6+LEN($pos))"
    $blank="IF(ISBLANK($at),1,0)-"+$missing
    $lineKind='IF(_xlfn.ISFORMULA(_xlpm.line),1,0)'
    $lineText='_xlfn.IFNA(LEN(_xlfn.FORMULATEXT(_xlpm.line)),0)'
    $term=switch($op){
        'kind'    {$kind}
        'text'    {$text}
        'pair'    {"128*($kind)+($text)"}
        'twice'   {"128*($kind)+($kind)"}
        'double'  {"128*($text)+($text)"}
        'pulse'   {'IF($A$1=1,'+$kind+','+$blank+')'}
        'reverse' {'IF($A$1=2,'+$kind+','+$blank+')'}
        'turn'    {'IF($A$1=1,128*('+$kind+')+('+$text+'),128*('+$kind+')+('+$kind+'))'}
        'value'   {"$at-$want"}
        'row'     {"SUM(ROW($at))-$pos"}
        'blank'   {$blank}
        'type'    {'IF(CELL("type",'+$at+')="'+$(if($data -eq 'empty'){'b'}else{'v'})+'",0,1)'}
        'address' {'IF(CELL("address",'+$at+')=("$C$"&amp;'+$pos+'),0,1)'}
        'raw'     {"IF(_xlfn.ISFORMULA($range),1,0)-$flag"}
        'by'      {"_xlfn.BYROW($range,_xlfn.LAMBDA(_xlpm.line,$lineKind))-$flag"}
        'bycell'  {"_xlfn.BYROW($range,_xlfn.LAMBDA(_xlpm.line,SUM(_xlpm.line)))-$want"}
        'byblank' {"_xlfn.BYROW($range,_xlfn.LAMBDA(_xlpm.line,IF(ISBLANK(_xlpm.line),1,0)))-"+$missing}
        'bytext'  {"_xlfn.BYROW($range,_xlfn.LAMBDA(_xlpm.line,$lineText))-$flag*(6+LEN($pos))"}
        'bytwo'   {"_xlfn.BYROW($range,_xlfn.LAMBDA(_xlpm.line,128*$lineKind+$lineKind))-129*$flag"}
        'byboth'  {"_xlfn.BYROW($range,_xlfn.LAMBDA(_xlpm.line,128*$lineKind+$lineText))-$flag*(134+LEN($pos))"}
    }
    Write-FanBook $Job {
        param($xml)
        $end=if($data -eq 'empty'){$n}else{[Math]::Max($n,$m)}
        for($i=1;$i -le $end;$i++){
            if(($fromSpill -or $data -eq 'empty' -or $i -gt $m) -and ($i-1)%$block){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n -and ($i-1)%$block -eq 0){
                if($block -eq 1){
                    $null=$xml.Append('<c r="B'+$i+'"><f>ROW()+('+$term+')+$A$1</f></c>')
                }else{
                    $height=[Math]::Min($block,$n-$i+1)
                    $part="_xlfn.SEQUENCE($height,1,$i)"
                    if($op -match '^(raw|by)'){
                        $area='$C$'+$i+':$C$'+($i+$height-1)
                        $expr=$part+'+('+$term.Replace($range,$area).Replace($seq,$part)+')+$A$1'
                    }else{
                        $expr='_xlfn.MAP('+$part+',_xlfn.LAMBDA(_xlpm.idx,_xlpm.idx+('+$term+')))+$A$1'
                    }
                    $null=$xml.Append('<c r="B'+$i+'" cm="1"><f t="array" ref="B'+$i+'">'+$expr+'</f></c>')
                }
            }
            if($fromSpill){
                if($i -eq 1){$null=$xml.Append('<c r="C1" cm="1"><f t="array" ref="C1">_xlfn.SEQUENCE('+$heightExpr+',1,1+$A$1)</f></c>')}
            }elseif($i -le $m -and $data -ne 'empty'){
                $body=if($data -eq 'live' -or ($data -eq 'mixed' -and $i%2 -eq 0)){'<f>'+$i+'+$A$1</f>'}else{'<v>'+$i+'</v>'}
                $null=$xml.Append('<c r="C'+$i+'">'+$body+'</c>')
            }
            $null=$xml.Append('</row>')
        }
    } '' @() $Template
}
