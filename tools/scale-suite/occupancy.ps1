# A1 changes K one-cell drivers. Each B cell also checks a formula in C
# that reads a fixed rectangle of literals, independent of A1.
function Test-OccupancyShape($Shape){
    if($Shape -cnotmatch '^(dyn|one|plain|cse|past)-(sum|count|max|size|index|once|split|unused|literal)-(full|gap|zero|first|last|empty)(-k[1-9][0-9]{0,2})?(-w[1-9][0-9]{0,3})?(-r(0|[1-9][0-9]{0,5}))?$'){
        throw "Unknown occupancy shape $Shape"
    }
}

function Get-OccupancyLayout($Shape){
    $k=if($Shape -match '-k([0-9]+)'){[int]$Matches[1]}else{1}
    $w=if($Shape -match '-w([0-9]+)'){[int]$Matches[1]}else{1}
    $r=if($Shape -match '-r([0-9]+)'){257+[int]$Matches[1]}else{1}
    [pscustomobject]@{drivers=$k;width=$w;row=$r}
}

function Test-OccupancySize($Shape,$N,$M){
    $layout=Get-OccupancyLayout $Shape
    if($N -lt 4 -or $N -gt 4096 -or $M -lt 2 -or $M -gt 131072 -or
        $layout.width -gt 1024 -or $M%$layout.width -or $layout.drivers -gt 256 -or
        $layout.row -gt 257+$M/$layout.width -or [long]$N*$M*$layout.drivers -gt 33554432 -or
        ($Shape -match '-split-' -and $M -eq $layout.width)){
        throw "Invalid occupancy dimensions for $Shape"
    }
}

function New-OccupancyBook($Job,$Template){
    $n=[int]$Job.rows
    $m=[int]$Job.cols
    $kind,$op,$fill,$rest=$Job.shape.Split('-')
    $layout=Get-OccupancyLayout $Job.shape
    $k=$layout.drivers
    $w=$layout.width
    $firstRow=$layout.row
    $lastRow=$firstRow+$k-1
    $h=[int]($m/$w)
    $end=256+$h
    $cols=for($j=1;$j -le $w;$j++){Get-ScaleColumn ($j+4)}
    $endCol=$cols[-1]
    $driver=if($kind -eq 'past'){Get-ScaleColumn ($w+5)}else{'D'}
    $ref='$'+$driver+'$'+$firstRow
    $allDrivers='SUM('+$ref+':$'+$driver+'$'+$lastRow+')-'+($k-1)+'*$A$1'
    $range='$E$257:$'+$endCol+'$'+$end
    $middle=[int][math]::Floor($m/2)
    $hole=switch($fill){
        'first' {0}
        'last'  {$m-1}
        'gap'   {$middle}
        default {-1}
    }
    $total=if($fill -eq 'empty'){0}elseif($fill -eq 'full'){$m}else{$m-1}
    $want=$total
    $formula=switch($op){
        'count' {if($fill -eq 'zero'){$want=$m};"COUNT($range)"}
        'max'   {$want=[int]($total -gt 0);"MAX($range)"}
        'size'  {$want=$m;"ROWS($range)*COLUMNS($range)"}
        'index' {$want=[int]($fill -notin 'first','empty');"INDEX($range,1,1)"}
        'split' {
            $mid=256+[int][math]::Floor($h/2)
            'SUM($E$257:$'+$endCol+'$'+$mid+')+SUM($E$'+($mid+1)+':$'+$endCol+'$'+$end+')'
        }
        'unused' {"IF(0,SUM($range),$total)"}
        'literal' {"$total"}
        default {"SUM($range)"}
    }
    $dynamic=$kind -in 'dyn','past','one'
    $metadata=if($dynamic){$Template}
    $body=if($kind -in 'dyn','past'){'_xlfn.SEQUENCE(1,1,$A$1)'}else{'$A$1+0'}
    $high=if($fill -eq 'empty'){[math]::Max($n,$lastRow)}else{[math]::Max([math]::Max($n,$lastRow),$end)}
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $high;$i++){
            $data=$fill -ne 'empty' -and $i -ge 257 -and $i -le $end
            $active=$i -ge $firstRow -and $i -le $lastRow
            if(!$data -and !$active -and $i -gt $n){continue}
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            if($i -le $n){
                $inputRef=if($i -eq 1 -and $k -gt 1){$allDrivers}else{$ref}
                $passive=if($op -eq 'once' -and $i -gt 1){'$C$1'}else{$formula}
                $null=$xml.Append('<c r="B'+$i+'"><f>ROW()+'+$inputRef+'+C'+$i+'-'+$want+'</f></c>')
                $null=$xml.Append('<c r="C'+$i+'"><f>'+$passive+'</f></c>')
            }
            if($active){
                $addr=$driver+$i
                $mark=if($dynamic){' cm="1"'}else{''}
                $attr=if($kind -eq 'plain'){''}else{' t="array" ref="'+$addr+'"'}
                $item='<c r="'+$addr+'"'+$mark+'><f'+$attr+'>'+$body+'</f></c>'
                if($kind -ne 'past'){$null=$xml.Append($item)}
            }
            if($data){
                $at=($i-257)*$w
                for($j=0;$j -lt $w;$j++){
                    if($at+$j -eq $hole){continue}
                    $value=if($fill -eq 'zero' -and $at+$j -eq $middle){0}else{1}
                    $null=$xml.Append('<c r="'+$cols[$j]+$i+'"><v>'+$value+'</v></c>')
                }
            }
            if($active -and $kind -eq 'past'){$null=$xml.Append($item)}
            $null=$xml.Append('</row>')
        }
    } '' @() $metadata
}
