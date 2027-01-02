# M records with N fields. Only the two end records ever match.
function Test-ScreenShape($Shape){
    if($Shape -cnotmatch '^screen-(rows|cols)-(first|last|flip|miss|index|direct|copy|sort|hash|fields|pulse|reverse|narrow|none|memo|points|project|via|plus|bind|hold|fresh|built)-(ends|full|away|fill[1-9][0-9]{0,3}|spill[1-9][0-9]{0,2})$' -or
       (($Shape -match '-(hash|via|fresh|built)-') -and !$Shape.EndsWith('-spill1'))){
        throw "Unknown screen shape $Shape"
    }
}

function Get-ScreenSpills($Shape){
    if($Shape -match '-spill([0-9]+)$'){return [int]$Matches[1]}
    return 0
}

function Test-ScreenSize($Shape,[int]$N,[int]$M){
    Test-ScreenShape $Shape
    $k=Get-ScreenSpills $Shape
    $filled=if($Shape -match '-fill([0-9]+)$'){[int]$Matches[1]}else{0}
    $limit=if($k -or $Shape.EndsWith('-ends')){262144}else{65536}
    $byField=$Shape -match '-(fields|pulse|reverse|narrow|none|memo|points|project|via|plus|bind|hold|fresh|built)-'
    if($N -lt 4 -or $N -gt 4096 -or $M -lt 4 -or $M -gt 4096 -or
       [long]$N*$M -gt $limit -or ($byField -and [long]$N*$M*$N -gt 524288) -or $k -gt 128 -or ($k -and $M%$k) -or $filled -ge $M-2){
        throw "Invalid screen sizes $Shape, $N fields and $M records"
    }
}

function New-ScreenBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    Test-ScreenSize $Job.shape $n $m
    $family,$axis,$op,$layout=$Job.shape.Split('-')
    $rows=$axis -eq 'rows'
    $k=Get-ScreenSpills $Job.shape
    $block=if($k){[int]($m/$k)}else{0}
    $filled=switch -Regex ($layout){
        '^(full|away)$' {$m-2}
        '^fill' {[int]$layout.Substring(4)}
        default {0}
    }
    $width=if($rows){$n}else{$m}
    $height=if($rows){$m}else{$n}
    $letters=for($c=0;$c -le 2*$width;$c++){Get-ScaleColumn (4+$c)}
    $last=$letters[$width-1]
    $area='D2:'+$last+($height+1)
    $mask=if($rows){'C2:C'+($m+1)}else{'D1:'+$last+'1'}
    $first=if($rows){'D2:'+$last+'2'}else{'D2:D'+($n+1)}
    # In pulse and reverse, matching record one and falling back to it
    # alternate within a single workbook. Both yield exactly the same line.
    $id=switch($op){
        'last' {'2'}
        'miss' {'3'}
        'none' {'3'}
        'flip' {'$A$1'}
        'pulse' {'(2*$A$1-1)'}
        'reverse' {'(5-2*$A$1)'}
        default {'1'}
    }
    # Reconstruct the same rectangle from the first value for fresh and built.
    $generate="_xlfn.SEQUENCE($m,$n,D2)"
    if(!$rows){$generate="TRANSPOSE($generate)"}
    $source=switch -Regex ($op){
        '^(copy|plus)$' {$area+'+0'}
        '^(hash|via)$' {'_xlfn.ANCHORARRAY(D2)'}
        '^(bind|hold|built)$' {'_xlpm.data'}
        '^fresh$' {$generate}
        default {$area}
    }
    $expr=switch($op){
        'direct' {$first}
        'index' {if($rows){"INDEX($area,1,0)"}else{"INDEX($area,0,1)"}}
        default {"_xlfn._xlws.FILTER($source,$mask=$id,$first)"}
    }
    if($op -in 'fields','pulse','reverse','narrow','none','memo','points','project','via','plus','bind','hold','fresh','built'){
        $seq="_xlfn.SEQUENCE($n)"
        $pos=if($op -eq 'project'){$seq}else{'_xlpm.idx'}
        $slice=if($rows){"INDEX($area,0,$pos)"}else{"INDEX($area,$pos,0)"}
        $table=switch($op){'memo' {'_xlpm.kept'} 'points' {$area} default {$expr}}
        $pick=if($op -eq 'narrow'){"INDEX(_xlfn._xlws.FILTER($slice,$mask=1),1,1)"}
              elseif($rows){"INDEX($table,1,$pos)"}else{"INDEX($table,$pos,1)"}
        $map="_xlfn.MAP($seq,_xlfn.LAMBDA(_xlpm.idx,$pick))"
        $expr=switch($op){
            'memo' {"_xlfn.LET(_xlpm.kept,$expr,$map)"}
            'bind' {"_xlfn.LET(_xlpm.data,$area,$map)"}
            'hold' {"_xlfn.LET(_xlpm.data,$area+0,$map)"}
            'built' {"_xlfn.LET(_xlpm.data,$generate,$map)"}
            'project' {$pick}
            default {$map}
        }
    }elseif($rows){$expr="TRANSPOSE($expr)"}
    if($op -eq 'sort'){$expr="_xlfn._xlws.SORT($expr)"}
    if($op -eq 'last'){$expr+='-'+(($m-1)*$n)}
    if($op -eq 'flip'){$expr+='-($A$1-1)*'+(($m-1)*$n)}
    if(!$k){$expr+='+$A$1'}

    Write-FanBook $Job {
        param($xml)
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c><c r="B1" cm="1"><f t="array" ref="B1">'+$expr+'</f></c>')
        if(!$rows){$null=$xml.Append('<c r="D1"><v>1</v></c><c r="'+$last+'1"><v>2</v></c>')}
        $null=$xml.Append('</row>')
        $end=if($rows){2*$m+2}else{$n+2}
        for($r=2;$r -lt $end;$r++){
            $record=$r-2
            if($rows -and $record -gt 0 -and $record -ne $m-1){
                if($k){if($record -ge $m -or $record%$block){continue}}
                elseif($layout -eq 'away'){if($record -le $m -or $record -gt $m+$filled){continue}}
                elseif($record -gt $filled){continue}
            }
            $null=$xml.Append('<row r="'+$r+'">')
            if($rows -and $r -eq 2){$null=$xml.Append('<c r="C2"><v>1</v></c>')}
            if($rows -and $r -eq $m+1){$null=$xml.Append('<c r="C'+$r+'"><v>2</v></c>')}
            if($k){
                if(($rows -and $record%$block -eq 0) -or $r -eq 2){
                    $from=if($rows){$record}else{0}
                    $until=if($rows){$record+$block}else{$m}
                    for($j=$from;$j -lt $until;$j+=$block){
                        $cell=if($rows){'D'+$r}else{$letters[$j]+'2'}
                        $seq='_xlfn.SEQUENCE('+$block+','+$n+','+(1+$j*$n)+'+$A$1)'
                        if(!$rows){$seq="TRANSPOSE($seq)"}
                        $null=$xml.Append('<c r="'+$cell+'" cm="1"><f t="array" ref="'+$cell+'">'+$seq+'</f></c>')
                    }
                }
            }elseif($rows){
                $start=($record%$m)*$n
                for($c=0;$c -lt $n;$c++){
                    $null=$xml.Append('<c r="'+$letters[$c]+$r+'"><v>'+($start+$c+1)+'</v></c>')
                }
            }else{
                $null=$xml.Append('<c r="D'+$r+'"><v>'+($r-1)+'</v></c>')
                if($layout -eq 'away'){$null=$xml.Append('<c r="'+$last+$r+'"><v>'+(($m-1)*$n+$r-1)+'</v></c>')}
                for($j=1;$j -le $filled;$j++){
                    $col=if($layout -eq 'away'){$letters[$m+$j]}else{$letters[$j]}
                    $null=$xml.Append('<c r="'+$col+$r+'"><v>'+($j*$n+$r-1)+'</v></c>')
                }
                if($layout -ne 'away'){$null=$xml.Append('<c r="'+$last+$r+'"><v>'+(($m-1)*$n+$r-1)+'</v></c>')}
            }
            $null=$xml.Append('</row>')
        }
        # Same used extent with the rejected cells inside or outside the range.
        $null=$xml.Append('<row r="'+$end+'"><c r="'+$letters[2*$width]+$end+'"><v>-1</v></c></row>')
    } '' @() $Template
}
