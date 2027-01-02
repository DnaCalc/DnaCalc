# INDEX takes a vector of positions, optionally crossed with another vector.
function Test-PickShape($Shape){
    if($Shape -cmatch '^pick-(index|trim|flip|rows|cols)-w[1-9][0-9]{0,3}-tile[1-9][0-9]{0,3}(-(ref|array))?$'){return}
    if($Shape -cmatch '^pick-(index|rows|cols)-w[1-9][0-9]{0,3}-tile[1-9][0-9]{0,3}-sweep$'){return}
    if($Shape -cnotmatch '^pick-((index|trim|flip|cut|both)(-w[1-9][0-9]{0,3})?(-row)?|(index|choose)(-same|-tail|-sweep)?(-row)?|(index|choose|trim|flip|omit)-(ref|array)|omit)$'){
        throw "Unknown carry shape $Shape"
    }
}

function Get-PickSize($Shape){
    $width=if($Shape -match '-w([0-9]+)'){[int]$Matches[1]}else{1}
    $tile=if($Shape -match '-tile([0-9]+)'){[int]$Matches[1]}else{1}
    $width,$tile
}

function Test-PickSize($Shape,$N,$M){
    $w,$q=Get-PickSize $Shape
    if($N -lt 4 -or $N -gt 32768 -or $M -lt 4 -or $M -gt 65536 -or
        ($Shape.EndsWith('-row') -and ($M -gt 16384 -or $N -gt 16384)) -or
        ($Shape.Contains('-tile') -and ($w -lt 2 -or $q -lt 2)) -or
        $N*$q -gt 32768 -or $M*$w -gt 65536 -or [long]$N*$q*$M*$w -gt 67108864){
        throw "Invalid carry dimensions for $Shape"
    }
}

function New-PickBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $shape=$Job.shape
    $op=$shape.Split('-')[1]
    $w,$q=Get-PickSize $shape
    $horizontal=$shape.EndsWith('-row')
    $sheet=$shape -match '-(ref|array)$'
    $last=Get-ScaleColumn ($w+3)
    $seed=if($sheet){"D1:$last$m"}elseif($horizontal){"_xlfn.SEQUENCE($w,$m)"}else{"_xlfn.SEQUENCE($m,$w)"}
    if($shape.EndsWith('-array')){$seed+='+0'}
    $steps=if($horizontal){"_xlfn.SEQUENCE(1,$n)"}else{"_xlfn.SEQUENCE($n)"}
    $a='$A$1'
    $positions=if($shape.Contains('-sweep')){"MOD($steps-1,$($m-1))+$a"}
        elseif($shape.Contains('-same')){"$steps*0+$a"}
        elseif($shape.Contains('-tail')){"MOD($steps-1,2)+$a+$($m-3)"}
        else{"MOD($steps-1,2)+$a"}
    $src='_xlpm.src'
    $r='_xlpm.pos'
    $c='_xlpm.across'
    $bindings="$src,$seed,$r,$positions"
    $other=if($q -gt 1){
        $period=if($shape.EndsWith('-sweep')){$w}else{2}
        $bindings+=",$c,MOD(_xlfn.SEQUENCE(1,$q)-1,$period)+1"
        $c
    }elseif($op -eq 'both'){"$steps*0+1"}else{'1'}
    $coord=if($horizontal){"$other,$r"}else{"$r,$other"}
    $target=if($horizontal){$r}elseif($q -gt 1){"($r-1)*$w+$c"}else{"($r-1)*$w+1"}
    $side=if($q -gt 1){2}else{1}
    $small=if($horizontal){"$side,3"}else{"3,$side"}
    $line=if($horizontal){"1,$m"}else{"$m,1"}
    $raw="INDEX($src,$coord)"
    $trim="INDEX(_xlfn.TAKE($src,$small),$coord)"
    $read=switch($op){
        'index'  {$raw}
        'both'   {$raw}
        'trim'   {$trim}
        'cut'    {"INDEX(_xlfn.TAKE($src,$line),$coord)"}
        'flip'   {"IF($a=1,$trim,$raw)"}
        'omit'   {"INDEX($src,$r)"}
        'choose' {if($horizontal){"_xlfn.CHOOSECOLS($src,$r)"}else{"_xlfn.CHOOSEROWS($src,$r)"}}
        'rows'   {"_xlfn.CHOOSECOLS(_xlfn.CHOOSEROWS($src,$r),$c)"}
        'cols'   {"_xlfn.CHOOSEROWS(_xlfn.CHOOSECOLS($src,$c),$r)"}
    }
    $delta="$read-($target)"
    if($horizontal){$delta="TRANSPOSE($delta)"}
    if($q -gt 1){$delta="_xlfn.TOCOL($delta)"}
    $formula="_xlfn.LET($bindings,_xlfn.SEQUENCE($($n*$q))+$delta)"
    Write-SpillBook $Job $Template $formula {
        param($writer,$anchor)
        if($sheet -and $q -gt 1){
            foreach($i in 1..3){
                $writer.Write('<row r="'+$i+'">')
                if($i -eq 1){$writer.Write($anchor)}
                $writer.Write('<c r="D'+$i+'"><v>'+(($i-1)*$w+1)+'</v></c>')
                $writer.Write('<c r="E'+$i+'"><v>'+(($i-1)*$w+2)+'</v></c></row>')
            }
            $writer.Write('<row r="'+$m+'"><c r="'+$last+$m+'"><v>'+($m*$w)+'</v></c></row>')
        }elseif($sheet){
            $writer.Write('<row r="1">'+$anchor+'<c r="D1"><v>1</v></c></row>')
            foreach($i in 2,3,$m){$writer.Write('<row r="'+$i+'"><c r="D'+$i+'"><v>'+$i+'</v></c></row>')}
        }else{$writer.Write('<row r="1">'+$anchor+'</row>')}
    }
}
