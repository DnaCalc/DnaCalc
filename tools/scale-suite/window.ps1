. "$PSScriptRoot/padded-window.ps1"

# M seed formulas and N readers. Every B cell, including each seed, must
# equal its row number plus A1. C is the same row sequence as literals.
$WindowShapes=@('direct','point','fixed','growing','sliding','first','literals',
    'extent','extent-fixed','extent-literals','skipped','skipped-fixed','skipped-literals',
    'reverse','reverse-direct','reverse-growing','indirect','indirect-point',
    'indirect-fixed','relative','offset','block2','block4','block8','block16','block64','block256')
$PlacementShapes=foreach($method in 'rows','index','skip'){
    foreach($column in 'c','d','e','f'){"$method-$column"}
}
$WindowShapes+=$PlacementShapes

function New-WindowBook($Job){
    if($Job.shape.StartsWith('pad-')){New-PaddedWindowBook $Job;return}
    $m=[int]$Job.cols
    $n=[int]$Job.rows
    $end=$m+$n
    $kind=$Job.shape
    $placement=$kind -cin $PlacementShapes
    $columns=if($placement){'C','D','E','F'}else{'C'}
    $letter='C'
    if($placement){
        $method,$letter=$kind.Split('-')
        $letter=$letter.ToUpperInvariant()
        $kind=switch($method){
            'rows'  {'extent-literals'}
            'index' {'literals'}
            'skip'  {'skipped-literals'}
        }
    }
    $reverse=$kind.StartsWith('reverse')
    $base='$A$1+ROW()'
    $fixed='$B$1:$B$'+$m
    if($kind.StartsWith('block')){$size=[int]$kind.Substring(5)}
    Write-FanBook $Job {
        param($xml)
        for($i=1;$i -le $end;$i++){
            $formula=$base
            if($reverse -and $i -le $n){
                $next=$i+1
                $formula=switch($kind){
                    'reverse'         {"INDEX(B${next}:B$($i+$m),1)-1"}
                    'reverse-direct'  {"B$next-1"}
                    'reverse-growing' {'INDEX(B'+$next+':$B$'+$end+',1)-1'}
                }
            }elseif(!$reverse -and $i -gt $m){
                $j=$i-$m
                $prev=$i-1
                $range="B${j}:B$prev"
                $literal="$letter${j}:$letter$prev"
                $formula=switch($kind){
                    'direct'          {"B$prev+1"}
                    'point'           {"INDEX(B${prev}:B$prev,1)+1"}
                    'fixed'           {"INDEX($fixed,$m)+$j"}
                    'growing'         {'INDEX($B$1:B'+$prev+','+$prev+')+1'}
                    'sliding'         {"INDEX($range,$m)+1"}
                    'first'           {"INDEX($range,1)+$m"}
                    'literals'        {"INDEX($literal,$m)+1+"+'$A$1'}
                    'extent'          {"$base+ROWS($range)-$m"}
                    'extent-fixed'    {"$base+ROWS($fixed)-$m"}
                    'extent-literals' {"$base+ROWS($literal)-$m"}
                    'skipped'         {"$base+IF(0,SUM($range),0)"}
                    'skipped-fixed'   {"$base+IF(0,SUM($fixed),0)"}
                    'skipped-literals' {"$base+IF(0,SUM($literal),0)"}
                    'indirect'        {'INDEX(INDIRECT("'+$range+'"),'+$m+')+1'}
                    'indirect-point'  {'INDIRECT("B'+$prev+'")+1'}
                    'indirect-fixed'  {'INDEX(INDIRECT("B1:B'+$m+'"),'+$m+')+'+$j}
                    'relative'        {'INDEX(INDIRECT("R[-'+$m+']C:R[-1]C",0),'+$m+')+1'}
                    'offset'          {"INDEX(OFFSET(B$j,0,0,$m,1),$m)+1"}
                    default {
                        # Hold the start still for a block of readers, then
                        # move it. The selected cell is always the preceding B.
                        $start=$j-(($j-1)%$size)
                        "INDEX(B${start}:B$prev,$($i-$start))+1"
                    }
                }
            }
            $null=$xml.Append('<row r="'+$i+'">')
            if($i -eq 1){$null=$xml.Append('<c r="A1"><v>1</v></c>')}
            $null=$xml.Append('<c r="B'+$i+'"><f>'+$formula+'</f></c>')
            foreach($column in $columns){
                $null=$xml.Append('<c r="'+$column+$i+'"><v>'+$i+'</v></c>')
            }
            $null=$xml.Append('</row>')
        }
    }
}
