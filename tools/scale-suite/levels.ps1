. "$PSScriptRoot/route.ps1"
# M seed formulas precede N rows of C, D and E inputs checked through B.
function Test-LevelShape($Shape){
    if($Shape -clike 'route-*'){Test-RouteShape $Shape;return}
    if($Shape -cnotmatch '^(mix|flat|deep|climb|swap)-(plain|array|cse|one|spill)(-(stride|pack|front)[1-9][0-9]{0,3})?(-cut[1-9][0-9]{0,4})?(-work[1-9][0-9]{0,3})?$' -or
        $Shape -match '-plain-(stride|pack|front)'){
        throw "Unknown level shape $Shape"
    }
}

function Test-LevelSize($Shape,$N,$M){
    if($Shape -clike 'route-*'){Test-RouteSize $Shape $N $M;return}
    $spacing=if($Shape -match '-(stride|pack|front)([0-9]+)'){[int]$Matches[2]}else{1}
    $work=if($Shape -match '-work([0-9]+)'){[int]$Matches[1]}else{0}
    $span=if($Shape.StartsWith('climb-')){$N+$M}else{$M}
    $cut=if($Shape -match '-cut([0-9]+)'){[int]$Matches[1]}else{0}
    if($cut -ge $M -or $N -lt 4 -or $N -gt 4096 -or $M -lt 1 -or $M -gt 16384 -or
       $spacing -gt $N -or $work -gt 4096 -or $N*$work -gt 1048576 -or
       [long]$N*$span -gt 33554432){
        throw "Invalid level sizes, $N rows and $M seeds"
    }
}

function New-LevelBook($Job,$Template){
    if($Job.shape -clike 'route-*'){New-RouteBook $Job $Template;return}
    $n=$Job.rows
    $m=$Job.cols
    $shape=$Job.shape
    $layout,$kind,$rest=$shape.Split('-')
    $pattern='stride'
    $spacing=1
    if($shape -match '-(stride|pack|front)([0-9]+)'){
        $pattern=$Matches[1]
        $spacing=[int]$Matches[2]
    }
    $count=[int][math]::Ceiling($n/$spacing)
    $work=if($shape -match '-work([0-9]+)'){[int]$Matches[1]}else{0}
    $load=if($work){'+SUM(_xlfn.SEQUENCE('+$work+'))-'+[int]($work*($work+1)/2)}else{''}
    $restart=if($shape -match '-cut([0-9]+)'){$m-[int]$Matches[1]+1}else{0}
    $near='ROW()+$A$1'
    $far='ROW()+$B$'+$m+'-'+$m
    $c=if($layout -in 'flat','swap'){$near}else{$far}
    $d=if($layout -in 'deep','swap'){$far}else{$near}
    $e=if($layout -eq 'deep'){$far}else{$near}
    $metadata=if($kind -in 'array','one','spill'){$Template}
    Write-FanBook $Job {
        param($xml)
        $null=$xml.Append('<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>1+$A$1</f></c></row>')
        for($r=2;$r -le $m;$r++){
            $seed=if($r -eq $restart){$near}else{'B'+($r-1)+'+1'}
            $null=$xml.Append('<row r="'+$r+'"><c r="B'+$r+'"><f>'+$seed+'</f></c></row>')
        }
        for($i=1;$i -le $n;$i++){
            $r=$m+$i
            $selected=switch($pattern){
                'pack'  {$i -gt $n-$count}
                'front' {$i -le $count}
                default {($i-1)%$spacing -eq 0}
            }
            $array=$selected -and $kind -ne 'plain'
            $child=$array -and $kind -eq 'spill'
            $eq=if($child){",F$r=C$r+1"}else{''}
            $check="IF(AND(C$r=D$r,D$r=E$r$eq),C$r,0)"
            if($layout -eq 'climb' -and $i -gt 1){$c='C'+($r-1)+'+1'}
            $null=$xml.Append('<row r="'+$r+'"><c r="B'+$r+'"><f>'+$check+'</f></c>')
            $null=$xml.Append('<c r="C'+$r+'"><f>'+$c+$load+'</f></c><c r="D'+$r+'"><f>'+$d+'</f></c>')
            $tag=if($array){
                $cm=if($kind -eq 'cse'){''}else{' cm="1"'}
                $cm+'><f t="array" ref="E'+$r+'">'
            }else{'><f>'}
            $formula=if($child){"_xlfn.SEQUENCE(1,2,$e)"}
                elseif($array -and $kind -eq 'one'){"_xlfn.SEQUENCE(1,1,$e)"}
                else{$e}
            $null=$xml.Append('<c r="E'+$r+'"'+$tag+$formula+'</f></c></row>')
        }
    } '' @() $metadata
}
