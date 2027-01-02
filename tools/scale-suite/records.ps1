$RecordMethods='field','span','pick','whole','address','text','local','map','once','let','row','this','point','line'
$RecordTall='row','this','point','line'
$RecordSpill='map','once','let'
$RecordPlaces='first','middle','last','flip','reverse','cycle','live'
$RecordLayouts='wide','split','solo','early','late'
function Test-RecordShape($Shape){
    $op,$place,$layout,$extra,$other=$Shape.Split('-')
    if($op -cnotin $RecordMethods -or $place -cnotin $RecordPlaces -or $layout -cnotin $RecordLayouts -or
       ($null -ne $extra -and ($extra -cnotmatch '^(id|p[1-9][0-9]{0,3})$' -or $op -in $RecordSpill -or ($op -eq 'this' -and $extra -eq 'id'))) -or
       $null -ne $other -or ($op -in $RecordTall -and $place -notin 'first','middle','last') -or
       ($place -in 'flip','reverse','cycle' -and ($layout -eq 'solo' -or $op -notin 'text','map','whole','local'))){
        throw "Unknown record shape $Shape"
    }
}

function Test-RecordSize($Shape,$N,$M){
    $op,$place,$layout,$extra=$Shape.Split('-')
    if($extra -match '^p([0-9]+)$' -and [int]$Matches[1] -gt ($N-[int]($op -in $RecordTall))){
        throw 'More formula patterns than data readers'
    }
    $limit=if($layout -in 'early','late'){262144}else{1048576}
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M -gt 4096 -or
        ($place -in 'flip','reverse' -and $M -lt 2) -or
        ($layout -eq 'split' -and $M -gt 256) -or [long]$N*$M -gt $limit){
        throw "Invalid record sizes, $N readers and $M fields"
    }
}

function New-RecordBook($Job,$Template){
    $n=$Job.rows
    $m=$Job.cols
    $op,$place,$layout,$extra=$Job.shape.Split('-')
    $tall=$op -in $RecordTall
    $spill=$op -in $RecordSpill
    $last=if($tall){$n}else{2}
    $k=switch($place){'first' {1} 'middle' {[int][math]::Ceiling($m/2)} default {$m}}
    $split=$layout -eq 'split'
    $solo=$layout -eq 'solo'
    $cols=@(foreach($j in 1..$m){Get-ScaleColumn ($j+2)})
    $labels=@(foreach($j in 1..$m){
        $digits=$j.ToString('D4')
        switch($layout){
            'early' {'Key'+$digits+'x'*96}
            'late'  {'Key'+'x'*96+$digits}
            default {'Key'+$digits}
        }
    })
    function Get-RecordName($Index){
        if($split){'Ledger_'+$Index.ToString('D4')}else{'Ledger'}
    }
    function Get-FieldRef($Index){
        (Get-RecordName $Index)+'['+$labels[$Index-1]+']'
    }
    $tables=@(foreach($j in 1..$(if($split){$m}else{1})){
        $a=if($solo){$k}else{$j}
        $b=if($solo -or $split){$a}else{$m}
        $caption=Get-RecordName $a
        $range=$cols[$a-1]+'1:'+$cols[$b-1]+$last
        $fields=foreach($p in $a..$b){
            '<tableColumn id="'+($p-$a+1)+'" name="'+$labels[$p-1]+'"/>'
        }
        '<table xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" id="'+$j+'" name="'+$caption+
            '" displayName="'+$caption+'" ref="'+$range+'" totalsRowShown="0"><tableColumns count="'+($b-$a+1)+'">'+
            ($fields -join '')+'</tableColumns></table>'
    })
    $letter=$cols[$k-1]
    $label=$labels[$k-1]
    $table=Get-RecordName $k
    $ref=Get-FieldRef $k
    $addr='$'+$letter+'$2'
    $key='$A$1'
    $seq="_xlfn.SEQUENCE($n)"
    $i=if($op -eq 'map'){'_xlpm.idx'}elseif($spill){$seq}else{'ROW()'}
    $word='"'+$ref+'"'
    $local='"'+$letter+'2"'
    $position=if($solo -or $split){1}else{$k}
    if($place -in 'flip','reverse','cycle'){
        $position=switch($place){
            'flip'    {"1+($key-1)*"+($m-1)}
            'reverse' {"1+(2-$key)*"+($m-1)}
            'cycle'   {"1+MOD($i+$key-2,$m)"}
        }
        $header='INDEX($C$1:$'+$cols[-1]+'$1,1,'+$position+')'
        $name=if($split){'"Ledger_"&amp;RIGHT('+$header+',4)'}else{'"Ledger"'}
        $word=$name+'&amp;"["&amp;'+$header+'&amp;"]"'
        $local='ADDRESS(2,2+'+$position+',1)'
    }
    $value=switch($op){
        'address' {"SUM($addr)"}
        'field' {"SUM($ref)"}
        'span'    {"SUM($table"+'[['+$label+']:['+$label+']])'}
        'pick'    {"INDEX($ref,1)"}
        'whole'   {
            if($split -and $place -in 'flip','reverse','cycle'){
                'INDEX($C$2:$'+$cols[-1]+'$2,1,'+$position+')'
            }else{"INDEX($table[#Data],1,$position)"}
        }
        'local'   {"SUM(INDIRECT($local))"}
        'row'     {"INDEX($ref,ROW()-1)"}
        'point'   {'INDEX('+$addr+':$'+$letter+'$'+$last+',ROW()-1)'}
        'line'    {"INDEX($table[#Data],ROW()-1,$position)"}
        'this'    {$table+'[[#This Row],['+$label+']]'}
        default   {"SUM(INDIRECT($word))"}
    }
    $expr=switch($place){
        'flip'    {"($value-1)/"+($m-1)+"+1+$i"}
        'reverse' {"2-($value-1)/"+($m-1)+"+$i"}
        'cycle'   {"$value+$m*INT(($i+$key-2)/$m)+1"}
        'live'    {"$value-$k+$i"}
        default   {if($tall){"$value-$k+$key"}else{"$value-$k+$i+$key"}}
    }
    if($op -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}
    if($op -eq 'let'){
        $result=$expr.Replace($value,'_xlpm.val')
        $expr="_xlfn.LET(_xlpm.val,$value,$result)"
    }
    $metadata=if($spill){$Template}
    Write-FanBook $Job {
        param($xml)
        $rows=if($spill){2}else{$n}
        for($r=1;$r -le $rows;$r++){
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($spill){
                if($r -eq 1){$null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')}
            }else{
                $f=if($tall -and $r -eq 1){'1+$A$1'}else{$expr}
                if($extra -eq 'id'){$f=$f.Replace('ROW()',[string]$r)}
                if($extra -like 'p*' -and (!$tall -or $r -gt 1)){
                    # Vary formula text without varying its length or the answer.
                    $tag=10000+(($r-1)%[int]$extra.Substring(1))
                    $f+="+$tag-$tag"
                }
                $null=$xml.Append('<c r="B'+$r+'"><f>'+$f+'</f></c>')
            }
            if($r -eq 1){
                for($j=0;$j -lt $m;$j++){
                    $null=$xml.Append('<c r="'+$cols[$j]+'1" t="inlineStr"><is><t>'+$labels[$j]+'</t></is></c>')
                }
            }elseif($r -eq 2){
                for($j=1;$j -le $m;$j++){
                    $cell=if($place -eq 'live' -and $j -eq $k){'<f>$A$1+'+$k+'</f>'}
                        elseif($tall -and $j -eq $k){'<v>'+($k+$r)+'</v>'}
                        else{'<v>'+$j+'</v>'}
                    $null=$xml.Append('<c r="'+$cols[$j-1]+'2">'+$cell+'</c>')
                }
            }elseif($tall){
                $null=$xml.Append('<c r="'+$letter+$r+'"><v>'+($k+$r)+'</v></c>')
            }
            $null=$xml.Append('</row>')
        }
    } '' @() $metadata $tables
}
