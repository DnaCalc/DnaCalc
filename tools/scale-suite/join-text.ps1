# Vary the position and grouping of the same text in an & expression.
function Test-JoinTextShape($Shape){
    if($Shape -cnotmatch '^join-(front|last|even|at[1-9][0-9]{0,2})-(cells|vector)-k([1-9][0-9]{0,2})(-once|-tree|-group[1-9][0-9]{0,2})?(-empty|-tail[1-9][0-9]{0,4})?$'){
        throw "Unknown text join shape $Shape"
    }
    $place=$Matches[1]
    $k=[int]$Matches[3]
    if($k -gt 512 -or ($k -eq 1 -and ($place -ne 'front' -or !$Shape.EndsWith('-k1'))) -or
       ($place -eq 'even' -and $Shape.EndsWith('-empty'))){
        throw "Invalid text join shape $Shape"
    }
    if($Shape.Contains('-tail') -and ($place -ne 'front' -or $k -lt 3)){
        throw "Invalid text join tail $Shape"
    }
    if($place.StartsWith('at')){
        $p=[int]$place.Substring(2)
        if($p -lt 2 -or $p -ge $k){throw "Invalid text join position $Shape"}
    }
    if($Shape -match '-group([0-9]+)'){
        $g=[int]$Matches[1]
        if($g -lt 2 -or $g -ge $k -or $k%$g){throw "Invalid text join group $Shape"}
    }
}

function Test-JoinTextSize($Shape,[int]$N,[int]$M){
    Test-JoinTextShape $Shape
    $k=[int]$Shape.Split('-')[3].Substring(1)
    $tail=if($Shape -match '-tail([0-9]+)$'){[int]$Matches[1]}else{0}
    if($N -lt 4 -or $N -gt 8192 -or $M -lt 1 -or $M -gt (32767-([string]($N+2)).Length) -or
       ($tail -ge $M -or (!$tail -and !$Shape.EndsWith('-empty') -and $M -lt $k)) -or ($Shape.StartsWith('join-even-') -and $M%$k) -or
       [long]$N*$M -gt 4194304 -or $N*$k -gt 131072 -or [long]$N*$M*$k -gt 134217728){
        throw "Invalid text join sizes $Shape, $N outputs of $M units"
    }
}

function New-JoinTextBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $shape=$Job.shape
    Test-JoinTextSize $shape $n $m
    $family,$place,$form,$count,$rest=$shape.Split('-')
    $k=[int]$count.Substring(1)
    $position=switch($place){
        'last' {$k}
        'front' {1}
        'even' {1}
        default {[int]$place.Substring(2)}
    }
    $small=if($shape.EndsWith('-empty')){0}elseif($place -eq 'even'){[int]($m/$k)}else{1}
    $tail=if($shape -match '-tail([0-9]+)$'){[int]$Matches[1]}else{0}
    if($tail){
        # Keep the final length fixed while varying the intermediate length.
        $small=$tail
        $large=$m-$tail
    }else{$large=$m-($k-1)*$small}
    $parts=@(for($i=1;$i -le $k;$i++){
        if($i -eq $position){'$C$1'}elseif($small -and (!$tail -or $i -eq $k)){'$C$2'}else{'""'}
    })
    $expr='ID&'+($parts -join '&')
    if($shape.Contains('-tree')){
        $nodes=@('ID')+$parts
        while($nodes.Count -gt 1){
            $nodes=@(for($i=0;$i -lt $nodes.Count;$i+=2){
                if($i+1 -lt $nodes.Count){'('+$nodes[$i]+'&'+$nodes[$i+1]+')'}else{$nodes[$i]}
            })
        }
        $expr=$nodes[0]
    }elseif($shape -match '-(once|group([0-9]+))'){
        $g=if($Matches[1] -eq 'once'){$k}else{[int]$Matches[2]}
        $groups=for($i=0;$i -lt $k;$i+=$g){
            '('+($parts[$i..($i+$g-1)] -join '&')+')'
        }
        $expr='ID&'+($groups -join '&')
    }
    # Both sides must include the edited row ID. A failed comparison returns zero.
    $formula=[Security.SecurityElement]::Escape('('+$expr+'=(ID&$D$1))*ID')
    $vector=$form -eq 'vector'
    $metadata=if($vector){$Template}
    Write-FanBook $Job {
        param($xml)
        for($r=1;$r -le $n;$r++){
            $null=$xml.Append('<row r="'+$r+'">')
            if($r -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if(!$vector){
                $f=$formula.Replace('ID','(E'+$r+'+$A$1)')
                $null=$xml.Append('<c r="B'+$r+'"><f>'+$f+'</f></c>')
            }elseif($r -eq 1){
                $f=$formula.Replace('ID','(E1:E'+$n+'+$A$1)')
                $null=$xml.Append('<c r="B1" cm="1"><f t="array" ref="B1">'+$f+'</f></c>')
            }
            if($r -eq 1){
                $null=$xml.Append('<c r="C1" t="inlineStr"><is><t>'+('q'*$large)+'</t></is></c>')
                $null=$xml.Append('<c r="D1" t="inlineStr"><is><t>'+('q'*$m)+'</t></is></c>')
            }elseif($r -eq 2 -and $small){
                $null=$xml.Append('<c r="C2" t="inlineStr"><is><t>'+('q'*$small)+'</t></is></c>')
            }
            $null=$xml.Append('<c r="E'+$r+'"><v>'+$r+'</v></c></row>')
        }
    } '' @() $metadata
}
