# M possible lookup keys and N results. Each spill has its own name reads.
$TraceShapes=foreach($kind in 'keys','alias','address','miss','empty','early','late','pulse','reverse',
                               'flip','flop','found','switch','rotate','index','direct','bare','first','last'){
    "trace-$kind"
    "trace-$kind-rows"
    if($kind -in 'miss','empty','keys','address','alias'){
        foreach($b in 2,8,32,128,512,2048,4096){"trace-$kind-b$b"}
    }
}
$NameShapes+=$TraceShapes
$NameArrayShapes+=@($TraceShapes|Where-Object {!$_.EndsWith('-rows')})

function Get-TraceBlock($Shape,[int]$N){
    if($Shape -match '-b([0-9]+)$'){return [int]$Matches[1]}
    if($Shape.EndsWith('-rows')){return 1}
    return $N
}

function Test-TraceSize($Shape,[int]$N,[int]$M){
    $block=Get-TraceBlock $Shape $N
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M -gt 8192 -or $block -gt $N -or
       ($block -gt 1 -and [Math]::Ceiling($N/$block) -gt 256)){
        throw "Invalid trace sizes, $N outputs and $M keys for $Shape"
    }
}

function New-TraceBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $kind=$Job.shape.Split('-')[1]
    Test-TraceSize $Job.shape $n $m
    $block=Get-TraceBlock $Job.shape $n
    $defs=[Text.StringBuilder]::new()
    if($kind -ne 'empty'){
        $null=$defs.Append('<definedNames>')
        for($i=1;$i -le $m;$i++){
            $ref=if($kind -eq 'alias'){1}else{$i}
            $null=$defs.Append('<definedName name="Key_'+(10000+$i)+'">Sheet1!$C$'+$ref+'</definedName>')
        }
        $null=$defs.Append('</definedNames>')
    }
    # Fixed-width suffixes keep the text length constant even for the first key.
    $idx=if($block -eq 1){'ROW()'}else{'_xlpm.idx'}
    $pos=switch($kind){
        'rotate'  {'(1+MOD('+$idx+'+$A$1-2,'+$m+'))'}
        'early'   {'IF('+$idx+'&lt;='+$m+','+$idx+',1)'}
        'late'    {'IF('+$idx+'&lt;='+$m+','+$idx+','+$m+')'}
        'flip'    {'IF('+$idx+'&lt;='+$m+',IF($A$1=1,'+$idx+','+($m+1)+'-'+$idx+'),1)'}
        'flop'    {'IF('+$idx+'&lt;='+$m+',IF($A$1=1,'+$idx+','+($m+1)+'-'+$idx+'),'+$m+')'}
        'found'   {'IF('+$idx+'&lt;='+$m+',IF($A$1=1,'+$idx+','+($m+1)+'-'+$idx+'),1)'}
        'pulse'   {'IF($A$1=1,1+MOD('+$idx+'-1,'+$m+'),1)'}
        'reverse' {'IF($A$1=2,1+MOD('+$idx+'-1,'+$m+'),1)'}
        default   {'(1+MOD('+$idx+'-1,'+$m+'))'}
    }
    $key='&amp;(10000+'+$pos+')'
    $term=switch($kind){
        'keys'    {'INDIRECT("Key_"'+$key+')-'+$pos}
        'found'   {'INDIRECT("Key_"'+$key+')-'+$pos}
        'rotate'  {'INDIRECT("Key_"'+$key+')-'+$pos}
        'alias'   {'INDIRECT("Key_"'+$key+')-1'}
        'address' {'INDIRECT("C"&amp;'+$pos+')-'+$pos}
        'switch'  {'IFERROR(INDIRECT(IF($A$1=1,"Key_","Bad_")'+$key+'),-1)-IF($A$1=1,'+$pos+',-1)'}
        'first'   {'INDIRECT("Key_10001")-1'}
        'last'    {'INDIRECT("Key_'+(10000+$m)+'")-'+$m}
        'direct'  {'Key_'+(10000+$m)+'-'+$m}
        'bare'    {'$C$1-1'}
        'index'   {'INDEX($C$1:$C$'+$m+','+$pos+')-'+$pos}
        default   {'IFERROR(INDIRECT("Bad_"'+$key+'),-1)+1'}
    }
    $check=$idx+'+('+$term+')'
    $metadata=if($block -gt 1){$Template}
    Write-FanBook $Job {
        param($xml)
        $end=if($kind -eq 'empty'){$n}else{[Math]::Max($n,$m)}
        for($i=1;$i -le $end;$i++){
            if(($kind -eq 'empty' -or $i -gt $m) -and ($i-1)%$block){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n -and ($i-1)%$block -eq 0){
                if($block -eq 1){
                    $null=$xml.Append('<c r="B'+$i+'"><f>'+$check+'+$A$1</f></c>')
                }else{
                    $height=[Math]::Min($block,$n-$i+1)
                    $expr='_xlfn.MAP(_xlfn.SEQUENCE('+$height+',1,'+$i+'),_xlfn.LAMBDA(_xlpm.idx,'+$check+'))+$A$1'
                    $null=$xml.Append('<c r="B'+$i+'" cm="1"><f t="array" ref="B'+$i+'">'+$expr+'</f></c>')
                }
            }
            if($i -le $m -and $kind -ne 'empty'){$null=$xml.Append('<c r="C'+$i+'"><v>'+$i+'</v></c>')}
            $null=$xml.Append('</row>')
        }
    } $defs.ToString() @() $metadata
}
