# Weeks use whole Monday-to-Monday intervals. List cases vary the
# holiday table while asking for just the next working day.
$CalendarWeeks='weeks','reverse','offset','on','off'
$CalendarEdges='edge','invalid','below','limit','over','toggle','swap','low','lower'
$CalendarLive='live','copies','numeric','iso','isocopies','convert','coerce','cached'
$CalendarLists=@('future','past','repeat','sparse')+$CalendarLive
$CalendarShapes=foreach($form in 'cells','vector','map','once'){
    foreach($op in 'work','intl','one','seven','net','netintl','jump'){
        foreach($pattern in $CalendarWeeks){
            if($op -eq 'jump' -and $pattern -ne 'weeks'){continue}
            "$op-$pattern-$form"
        }
    }
    foreach($op in 'work','intl','net','netintl','zero'){
        foreach($pattern in $CalendarLists){
            if($op -eq 'zero' -and $pattern -in $CalendarLive){continue}
            if($pattern -in 'convert','coerce','cached' -and $form -eq 'cells'){continue}
            "$op-$pattern-$form"
        }
    }
    foreach($op in 'work','intl'){
        foreach($pattern in $CalendarEdges){"$op-$pattern-$form"}
    }
    foreach($op in 'work','net','jump'){
        foreach($length in 1,4,16,64,256,1024,4096){
            "$op-weeks-$form-h$length"
        }
    }
}

function New-CalendarBook($Job,$Template){
    $n=$Job.rows
    $m=$Job.cols
    $op,$pattern,$form,$suffix=$Job.shape.Split('-')
    $list=$pattern -in $CalendarLists
    $live=$pattern -in $CalendarLive
    $h=if($list){$m}elseif($suffix){[int]$suffix.Substring(1)}else{0}
    $holiday=if($h){',$C$1:$C$'+$h}else{''}
    $seq="_xlfn.SEQUENCE($n)"
    $i=switch($form){'cells' {'ROW()'} 'map' {'_xlpm.idx'} 'vector' {$seq} 'once' {'0'}}
    $inputCell='$A$1'
    $pos="($i+$inputCell)"
    $net=$op -in 'net','netintl'
    $fun=switch($op){
        'net' {'NETWORKDAYS'}
        'netintl' {'_xlfn.NETWORKDAYS.INTL'}
        {$_ -in 'intl','one','seven'} {'_xlfn.WORKDAY.INTL'}
        default {'WORKDAY'}
    }
    $weekend=switch($op){
        {$_ -in 'intl','netintl'} {',1'}
        'one' {',"0111111"'}
        'seven' {',"0000000"'}
        default {''}
    }
    $perWeek=switch($op){'one' {1} 'seven' {7} default {5}}
    if($pattern -in 'convert','coerce'){$holiday+='+0'}
    if($pattern -eq 'cached'){$holiday=',_xlpm.holidays'}
    if($pattern -in $CalendarEdges){
        # The maximum serial is a Friday. K weeks earlier plus 5K workdays
        # lands exactly on it. Both 7K and 7K+1 must give #NUM!.
        $k="($m+$i)"
        $start="2958465-7*$k"
        $days=switch($pattern){
            'edge' {"5*$k"}
            'invalid' {"5*$k+1"}
            'below' {"7*$k-1"}
            'limit' {"7*$k"}
            'over' {"7*$k+1"}
            'toggle' {"7*$k+$inputCell-1"}
            'swap' {"7*$k+2-$inputCell"}
            'low' {"-7*$k"}
            'lower' {"-7*$k-1"}
        }
        if($pattern -in 'low','lower'){$start="7*$k"}
        $call="$fun($start,$days$weekend)"
        $expr=if($pattern -eq 'edge'){"$call-2958465+$pos"}else{"ERROR.TYPE($call)-6+$pos"}
    }elseif($live){
        # The first holiday moves from Tuesday to Monday. The remaining
        # dates are outside the interval. Only C1 transmits the edit.
        if($net){
            $arg="42003+0*$i"
            $expr="$fun($arg,42003$weekend$holiday)+1+$i"
        }else{
            $arg="42002+0*$i"
            $expr="42005-$fun($arg,1$weekend$holiday)+$i"
        }
    }elseif($list){
        $start="42002+7*$pos"
        if($net){
            $expr="$fun($start,$start+1$weekend$holiday)-2+$pos"
        }elseif($op -eq 'zero'){
            $expr="(WORKDAY($start,0$holiday)-42002)/7"
        }else{
            $expr="($fun($start,1$weekend$holiday)-42003)/7"
        }
    }else{
        $start="42002+7*$pos"
        $weeks="$m"
        $base=42002+7*$m
        switch($pattern){
            'reverse' {$start="$base+7*$pos";$weeks="(-$m)";$base=42002}
            'offset'  {$start="42002+7*$i";$weeks="($m+$inputCell)"}
            'on'      {$weeks="IF($inputCell=1,0,$m)"}
            'off'     {$weeks="IF($inputCell=1,$m,0)"}
        }
        if($op -eq 'jump'){
            $expr="(WORKDAY($start+$($base-42009),5$holiday)-$base)/7"
        }elseif($net){
            # Count complete weeks, including the first and last day.
            # On and off use one week for the shorter interval.
            if($pattern -in 'on','off'){$weeks="($weeks+1)"}
            $span=if($pattern -eq 'reverse'){"$start+7*$weeks+1"}else{"$start+7*$weeks-1"}
            $expr="$fun($start,$span$weekend$holiday)-5*$weeks+$pos"
        }else{
            if($pattern -in 'on','off'){$base="42002+7*$weeks"}
            $expr="($fun($start,$perWeek*$weeks$weekend$holiday)-($base))/7"
        }
    }
    if($form -eq 'map'){$expr="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$expr))"}
    if($form -eq 'once'){$expr="$seq+$expr"}
    if($pattern -eq 'cached'){
        $expr='_xlfn.LET(_xlpm.holidays,$C$1:$C$'+$h+'+0,'+$expr+')'
    }
    $cells=$form -eq 'cells'
    $rows=if($cells){$n}else{1}
    $metadata=if(!$cells){$Template}
    Write-FanBook $Job {
        param($xml)
        for($r=1;$r -le [math]::Max($rows,$h);$r++){
            $filled=$r -le $h -and ($pattern -ne 'sparse' -or $r -eq 1 -or $r -eq $h)
            if(!$filled -and $r -gt $rows){continue}
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($cells -and $r -le $n){$null=$xml.Append('<c r="B'+$r+'"><f>'+$expr+'</f></c>')}
            if(!$cells -and $r -eq 1){$null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')}
            if($filled){
                if($live -and $r -eq 1){
                    $source=switch($pattern){
                        {$_ -in 'numeric','coerce','cached'} {'IF($A$1=1,"42003","42002")'}
                        {$_ -in 'iso','isocopies','convert'} {'IF($A$1=1,"2014-12-30","2014-12-29")'}
                        default {'42004-$A$1'}
                    }
                    $null=$xml.Append('<c r="C1"><f>'+$source+'</f></c>')
                }
                else{
                    $day=if($pattern -eq 'past'){100+$r}elseif($pattern -in 'repeat','copies','isocopies'){2500000}else{2500000+$r}
                    if($pattern -in 'numeric','iso','isocopies','convert','coerce','cached'){
                        $text=if($pattern -in 'numeric','coerce','cached'){"$day"}
                            else{[datetime]::FromOADate($day).ToString('yyyy-MM-dd',[cultureinfo]::InvariantCulture)}
                        $null=$xml.Append('<c r="C'+$r+'" t="inlineStr"><is><t>'+$text+'</t></is></c>')
                    }else{$null=$xml.Append('<c r="C'+$r+'"><v>'+$day+'</v></c>')}
                }
            }
            $null=$xml.Append('</row>')
        }
    } '' @() $metadata
}
