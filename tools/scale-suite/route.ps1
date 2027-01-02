# One extra formula, checked by B1, sits outside the N by M graph.
function Test-RouteShape($Shape){
    if($Shape -cnotmatch '^route-(plain|array|cse)-(flat|line|fan|block[1-9][0-9]{0,3}|mesh(2|4|8|16|32))-(cold|live)(-up)?(-far)?(-delay[1-9][0-9]{0,4})?$' -or
        $Shape -match '-(flat|block[0-9]+)-.*-up' -or ($Shape.Contains('-delay') -and !$Shape.Contains('-line-'))){
        throw "Unknown route shape $Shape"
    }
}

function Test-RouteSize($Shape,[int]$N,[int]$M){
    Test-RouteShape $Shape
    $degree=if($Shape -match 'mesh([0-9]+)'){[int]$Matches[1]}else{1}
    $delay=if($Shape -match '-delay([0-9]+)$'){[int]$Matches[1]}else{0}
    $cut=if($Shape -match 'block([0-9]+)'){[int]$Matches[1]}else{0}
    if($cut -ge $M -or $delay -gt $N -or ($delay -and $M -lt 2) -or $N -lt 2 -or $N -gt 16384 -or $M -lt $degree -or $M -gt 4096 -or
        [long]$N*$M -gt 16384 -or [long]$N*$M*$degree -gt 131072){
        throw "Invalid route sizes $Shape, $N levels of width $M"
    }
}

function New-RouteBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $shape=$Job.shape
    Test-RouteSize $shape $n $m
    $family,$kind,$layout,$mode=$shape.Split('-')
    $width=if($layout.StartsWith('mesh')){[int]$layout.Substring(4)}else{1}
    $step=if($shape.Contains('-up')){-1}else{1}
    $delay=if($shape -match '-delay([0-9]+)$'){[int]$Matches[1]}else{0}
    $markRow=if($layout.StartsWith('block')){1+$n*[int]$layout.Substring(5)}else{1}
    $marker=if($shape.Contains('-far')){'ZZ'+$markRow}else{'D'+$markRow}
    $check=if($mode -eq 'cold'){'$A$1+'+$marker+'-1'}else{$marker}
    $value=if($mode -eq 'cold'){'1+1'}else{'$A$1+1'}
    $tag=switch($kind){
        'plain' {'><f>'}
        'array' {' cm="1"><f t="array" ref="'+$marker+'">'}
        'cse'   {'><f t="array" ref="'+$marker+'">'}
    }
    $metadata=if($kind -eq 'array'){$Template}
    Write-FanBook $Job {
        param($xml)
        $markCell='<c r="'+$marker+'"'+$tag+$value+'</f></c>'
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>'+$check+'</f></c>')
        if($markRow -eq 1){$null=$xml.Append($markCell)}
        $null=$xml.Append('</row>')
        if($layout.StartsWith('block')){
            # Store each chain contiguously. Place the marker after K chains.
            for($r=2;$r -le $n*$m+1;$r++){
                $formula=if(($r-2)%$n -eq 0){'$A$1+'+$r}else{'B'+($r-1)+'-'+($r-1)+'+'+$r}
                $null=$xml.Append('<row r="'+$r+'"><c r="B'+$r+'"><f>'+$formula+'</f></c>')
                if($r -eq $markRow){$null=$xml.Append($markCell)}
                $null=$xml.Append('</row>')
            }
            return
        }
        for($level=0;$level -lt $n;$level++){
            $prev=2+($level-$step)*$m
            for($j=0;$j -lt $m;$j++){
                $r=2+$level*$m+$j
                if($layout -eq 'flat' -or $level-$step -lt 0 -or $level-$step -ge $n){
                    if($delay -and $j -eq $m-1){
                        # Start just the last chain from link D of the first.
                        $p=2+($level+$step*($delay-1))*$m
                        $formula='B'+$p+'-'+$p+'+'+$r
                    }else{$formula='$A$1+'+$r}
                }elseif($width -eq 1){
                    $p=if($layout -eq 'fan'){$prev}else{$prev+$j}
                    $formula='B'+$p+'-'+$p+'+'+$r
                }else{
                    # Subtract the source row from each value, leaving A1.
                    $terms=for($t=0;$t -lt $width;$t++){
                        $p=$prev+(($j+$t)%$m)
                        'B'+$p+'-'+$p
                    }
                    $formula='('+($terms -join '+')+')/'+$width+'+'+$r
                }
                $null=$xml.Append('<row r="'+$r+'"><c r="B'+$r+'"><f>'+$formula+'</f></c></row>')
            }
        }
    } '' @() $metadata
}
